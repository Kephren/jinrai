use crate::*;

impl JinraiApp {
    pub(crate) fn new(
        rt: Arc<tokio::runtime::Runtime>,
        config: JinraiConfig,
        config_path: Option<PathBuf>,
        store: JinraiStore,
        auto_fetch_models: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        window.set_rem_size(px(config.ui.font_size.clamp(10.0, 28.0)));
        // Sync compiled App Capability & Playbook Knowledge Index into SQLite FTS5
        // (0 ms skip when fingerprint matches current build; <2 ms on first launch of a new build).
        let (guide_fp, guide_entries) =
            build_app_guide_catalog(&crate::keybindings::harvest_all_shortcuts());
        let _ = store.sync_app_guide_index(&guide_fp, &guide_entries);
        let default_sess = store
            .ensure_default_session()
            .expect("failed to initialize default Jinrai session");
        let mut sessions = store
            .list_sessions()
            .unwrap_or_else(|_| vec![default_sess.clone()]);
        let session_sort_by = SessionSortBy::from_config_str(&config.ui.session_sort);
        let session_sort_asc = config.ui.session_sort_asc;
        // Always open the most recently accessed session on launch (falling back to sort_order ASC
        // when no session has been explicitly accessed yet).
        let active_session_id = sessions
            .iter()
            .max_by(|a, b| {
                a.last_accessed_at
                    .cmp(&b.last_accessed_at)
                    .then_with(|| b.sort_order.cmp(&a.sort_order))
            })
            .map(|s| s.id.clone())
            .unwrap_or(default_sess.id);
        sort_sessions_vec(&mut sessions, session_sort_by, session_sort_asc);
        let mut active = sessions
            .iter()
            .find(|s| s.id == active_session_id)
            .cloned()
            .unwrap();
        // Auto-create & attach `<OS Documents>/jinrai/<session>/` (mirroring `~/Pictures/jinrai/<session>/`)
        // when the active session has no workspace attached yet.
        if active
            .workspace_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_none()
        {
            let ws_root = Self::resolve_workspaces_root_for(&config, config_path.as_deref());
            let target = default_session_workspace_dir_in(&ws_root, &active.name);
            if std::fs::create_dir_all(&target).is_ok() {
                let canon = std::fs::canonicalize(&target).unwrap_or(target);
                let canon_str = canon.to_string_lossy().to_string();
                let _ = store.update_session_workspace(
                    &active.id,
                    Some(&canon_str),
                    active.workspace_pane_open,
                    active.workspace_active_doc.as_deref(),
                );
                active.workspace_dir = Some(canon_str.clone());
                if let Some(s) = sessions.iter_mut().find(|s| s.id == active.id) {
                    s.workspace_dir = Some(canon_str);
                }
            }
        }
        let turns = store.list_turns(&active_session_id).unwrap_or_default();

        let api_base = if !active.api_base.is_empty() {
            active.api_base.clone()
        } else if !config.ollama.default_url.is_empty() {
            config.ollama.default_url.clone()
        } else {
            DEFAULT_OLLAMA_URL.to_string()
        };

        let api_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("http://localhost:11434")
                .default_value(api_base.clone())
        });
        let rename_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("New session name…"));
        let find_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Find in Results…"));
        let global_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(
                "Search Help & Guides, workspace, sessions & metadata… (guide: / help: / ws: / chat: / meta:)",
            )
        });
        let history_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Reverse search prompt history (Ctrl+R)…")
        });
        let command_palette_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("command… (↓ to browse)")
        });
        let armed_action_dropdown_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Filter or type value…")
        });
        let init_ws_dir_str = active.workspace_dir.clone().unwrap_or_default();
        let ws_dir_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("~/Documents/jinrai/<session>")
                .default_value(init_ws_dir_str)
        });
        let ws_new_name_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("New empty file (e.g. notes/plan.md) — Enter to create…")
        });
        let picker_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Type to filter…"));
        let kobo_prompt_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Describe your edit, inpaint, outpaint, pose, or vision question (leave blank for pure fill; Ctrl+Enter to run)…")
        });
        let kobo_milestone_prompt_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Edit pass prompt (marks downstream passes stale for Replay)…")
        });
        let kobo_finish_auto_grade_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Auto-Grade (e.g. \"warm golden hour film, lift face shadows\")…")
        });
        let kobo_finish_preset_name_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Save current recipe as look preset…")
        });
        let kobo_user_presets = load_user_look_presets(&default_kobo_looks_path());
        let kobo_checkerboard_tile = {
            let bytes = build_checkerboard_bgra_bytes(256, 256, 14);
            image::RgbaImage::from_raw(256, 256, bytes).map(|rgba| {
                Arc::new(gpui_kit::gpui::RenderImage::new(smallvec::smallvec![
                    image::Frame::new(rgba)
                ]))
            })
        };
        let kobo_focus_handle = cx.focus_handle();
        let vim_cmd_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("w, q, wq, s/old/new/g, set spell, help…")
        });
        let lexicon_search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Word or description (e.g. sound a frog makes)…")
        });
        let help_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Filter shortcuts, keys, or commands…")
        });
        let skills_filter_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Filter skills by name or description…")
        });
        let ai_drawer_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Ask or run any /command (Enter to run • Tab completes /cmd)…")
        });
        let table_editor_cell_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Cell value or =formula… (Enter commits & moves down • Tab next col)")
        });
        let table_filter_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Filter rows… e.g. coffee, price > 20, region=west")
        });
        let table_editor_focus = cx.focus_handle();
        let ai_drawer_md_state = cx.new(|cx| TextViewState::markdown("", cx));
        let lexicon_ai_note_md = cx.new(|cx| TextViewState::markdown("", cx));
        let mut picker_trigger_bounds = HashMap::new();
        for kind in [
            PickerKind::Session,
            PickerKind::Provider,
            PickerKind::ComfyBar,
            PickerKind::ProviderEditProfile,
            PickerKind::ProviderAddPreset,
            PickerKind::ProviderProtocol,
            PickerKind::ProviderTimeout,
            PickerKind::ComfyEditProfile,
            PickerKind::ComfyAddPreset,
            PickerKind::ComfyAuthMode,
            PickerKind::ComfyTimeout,
            PickerKind::Model,
            PickerKind::ReasoningEffort,
            PickerKind::WorkspaceDoc,
            PickerKind::ZenReferenceDoc,
            PickerKind::ComfyWorkflow,
            PickerKind::ComfyEditWorkflow,
            PickerKind::ComfyPoseWorkflow,
            PickerKind::ComfyInpaintWorkflow,
            PickerKind::ComfyOutpaintWorkflow,
            PickerKind::ComfyEraseWorkflow,
            PickerKind::ComfyCutoutWorkflow,
            PickerKind::ComfyUpscaleWorkflow,
            PickerKind::ComfyEditRes,
            PickerKind::ComfyUpscaleScale,
            PickerKind::ComfyAspect,
            PickerKind::PromptEditWorkflow,
            PickerKind::PromptEditRes,
            PickerKind::PromptPoseWorkflow,
            PickerKind::PromptPoseAspect,
            PickerKind::ComfySampler,
            PickerKind::ComfyScheduler,
            PickerKind::UiFont,
            PickerKind::MonoFont,
            PickerKind::DocFont,
            PickerKind::TableDelimiter,
            PickerKind::TableWriteQuotes,
            PickerKind::TableSheet,
            PickerKind::TableAxis,
            PickerKind::TableCell,
            PickerKind::StructuredPath,
            PickerKind::PdfPage,
            PickerKind::HtmlSection,
            PickerKind::WordSection,
            PickerKind::DeckSlide,
            PickerKind::MarkdownSection,
            PickerKind::MarkdownPara,
            PickerKind::MarkdownSent,
            PickerKind::MarkdownWord,
            PickerKind::ExportDoc,
            PickerKind::DeckCompareA,
            PickerKind::DeckCompareB,
            PickerKind::TableChartType,
            PickerKind::TableChartX,
            PickerKind::TableChartY,
            PickerKind::DocHistorySnapshot,
            PickerKind::KoboBrushSize,
            PickerKind::KoboOutpaintAspect,
            PickerKind::KoboCropAspect,
            PickerKind::KoboCropApply,
            PickerKind::KoboGalleryScope,
            PickerKind::EditGalleryRef,
            PickerKind::PoseGalleryRef,
            PickerKind::VisionGalleryRef,
        ] {
            picker_trigger_bounds.insert(kind, Rc::new(Cell::new(Bounds::default())));
        }
        for lvl in 0..=12 {
            picker_trigger_bounds.insert(
                PickerKind::StructuredLevel(lvl),
                Rc::new(Cell::new(Bounds::default())),
            );
        }
        for lvl in 0..=16 {
            picker_trigger_bounds.insert(
                PickerKind::MarkdownLevel(lvl),
                Rc::new(Cell::new(Bounds::default())),
            );
        }
        for lvl in 0..=6 {
            picker_trigger_bounds.insert(
                PickerKind::HtmlLevel(lvl),
                Rc::new(Cell::new(Bounds::default())),
            );
            picker_trigger_bounds.insert(
                PickerKind::WordLevel(lvl),
                Rc::new(Cell::new(Bounds::default())),
            );
        }
        let secrets_path = config_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.join("secrets.toml")))
            .or_else(|| SecretsStore::default_path().ok());
        let secrets = secrets_path
            .as_deref()
            .map(SecretsStore::load_or_default)
            .unwrap_or_default();
        let mut config = config;
        config.providers.normalize(&config.ollama.default_url);
        config.providers.normalize_comfy(&config.comfyui);
        let initial_provider_id = if !active.provider_id.is_empty()
            && config.providers.find_by_id(&active.provider_id).is_some()
        {
            active.provider_id.clone()
        } else if let Some(found) = config.providers.llm.iter().find(|p| {
            p.base_url
                .trim_end_matches('/')
                .eq_ignore_ascii_case(active.api_base.trim_end_matches('/'))
        }) {
            found.id.clone()
        } else {
            config.providers.default_llm_id.clone()
        };
        let mut initial_provider_models = active.provider_models.clone();
        if !initial_provider_id.is_empty() && !active.model.trim().is_empty() {
            initial_provider_models
                .entry(initial_provider_id.clone())
                .or_insert_with(|| active.model.clone());
        }
        let initial_edit_prov = config
            .providers
            .find_by_id(&initial_provider_id)
            .cloned()
            .unwrap_or_default();
        let initial_edit_key = secrets.raw_llm_key(&initial_edit_prov.id);
        let provider_name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Provider display name (e.g. Ollama LAN, OpenAI)…")
                .default_value(initial_edit_prov.name.clone())
        });
        let provider_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Base URL (e.g. http://localhost:11434 or https://api.openai.com/v1)…")
                .default_value(initial_edit_prov.base_url.clone())
        });
        let provider_key_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("API key or env:OPENAI_API_KEY (saved in 0600 secrets.toml)…")
                .default_value(initial_edit_key)
                .masked(true)
        });
        let initial_oauth_cid = initial_edit_prov
            .oauth_client_id
            .clone()
            .unwrap_or_default();
        let initial_oauth_csec = secrets
            .oauth_record(&initial_edit_prov.id)
            .map(|r| r.client_secret.clone())
            .unwrap_or_default();
        let provider_oauth_client_id_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Google Cloud Desktop OAuth Client ID (optional)…")
                .default_value(initial_oauth_cid)
        });
        let provider_oauth_client_secret_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Desktop OAuth Client Secret (optional, saved in 0600 secrets.toml)…")
                .default_value(initial_oauth_csec)
                .masked(true)
        });
        let initial_comfy_prov = config
            .providers
            .active_comfy(&config.providers.default_comfy_id);
        let comfy_edit_id = initial_comfy_prov.id.clone();
        let comfy_name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("ComfyUI server name (e.g. Local GPU, LAN Box, RunPod)…")
                .default_value(initial_comfy_prov.name.clone())
        });
        let comfy_auth_user_val = match initial_comfy_prov.auth_mode {
            ComfyAuthMode::Header => initial_comfy_prov.auth_header_name.clone(),
            _ => initial_comfy_prov.auth_username.clone(),
        };
        let comfy_auth_user_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Username (Basic) or Header Name (e.g. X-API-Key)…")
                .default_value(comfy_auth_user_val)
        });
        let initial_comfy_tok = secrets.raw_comfy_token(&comfy_edit_id);
        let comfy_auth_token_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Bearer token / password / header secret (saved in 0600 secrets.toml)…")
                .default_value(initial_comfy_tok)
                .masked(true)
        });

        let comfy_workflows_dir = default_comfy_workflows_dir().ok();
        let comfy_workflows = comfy_workflows_dir
            .as_deref()
            .map(list_comfy_workflows)
            .unwrap_or_default();
        let comfy_active_workflow = active
            .comfy_workflow
            .clone()
            .filter(|w| !w.trim().is_empty())
            .or_else(|| {
                resolve_comfy_workflow(&comfy_workflows, "").map(|w| w.stem)
            });
        let init_comfy_url = config.comfyui.url.clone();
        let comfy_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("http://127.0.0.1:8188")
                .default_value(init_comfy_url)
        });
        let init_comfy_out = config.comfyui.output_dir.clone();
        let comfy_out_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("~/Pictures/jinrai")
                .default_value(init_comfy_out)
        });
        let init_max_mp = format!("{:.1}", config.comfyui.max_mp);
        let comfy_max_mp_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("3.0")
                .default_value(init_max_mp)
        });
        let init_wf_summary = resolve_comfy_workflow(
            &comfy_workflows,
            comfy_active_workflow.as_deref().unwrap_or(""),
        );
        if let Some(ref wf) = init_wf_summary
            && config.comfyui.workflow_profiles.contains_key(&wf.stem)
        {
            config.comfyui.apply_workflow_profile(&wf.stem);
        }
        let mut mp_items: Vec<SharedString> =
            vec![comfy_default_mp_label(init_wf_summary.as_ref())];
        mp_items.extend(COMFY_MP_PRESETS.iter().map(|s| format_comfy_mp_item(s)));
        let mp_idx = config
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
        let comfy_mp_select = cx.new(|cx| {
            SelectState::new(SearchableVec::new(mp_items), Some(IndexPath::new(mp_idx)), window, cx)
        });
        let batch_items: Vec<SharedString> = [1u8, 2, 3, 4]
            .iter()
            .map(|&n| format_comfy_batch_item(n))
            .collect();
        let batch_idx = (config.comfyui.batch_count.clamp(1, 4) - 1) as usize;
        let comfy_batch_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(batch_items),
                Some(IndexPath::new(batch_idx)),
                window,
                cx,
            )
        });
        let thumb_items: Vec<SharedString> = ["224", "320", "400", "512", "640", "768"]
            .iter()
            .map(|s| SharedString::from(*s))
            .collect();
        let thumb_idx = thumb_items
            .iter()
            .position(|s| s.parse::<u32>().ok() == Some(config.comfyui.thumb_px))
            .unwrap_or(1);
        let comfy_thumb_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(thumb_items),
                Some(IndexPath::new(thumb_idx)),
                window,
                cx,
            )
        });
        let mut steps_items: Vec<SharedString> =
            vec![comfy_default_steps_label(init_wf_summary.as_ref())];
        steps_items.extend(COMFY_STEPS_PRESETS.iter().map(|s| format_comfy_steps_item(s)));
        let steps_idx = config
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
        let comfy_steps_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(steps_items),
                Some(IndexPath::new(steps_idx)),
                window,
                cx,
            )
        });
        let mut cfg_items: Vec<SharedString> =
            vec![comfy_default_cfg_label(init_wf_summary.as_ref())];
        cfg_items.extend(COMFY_CFG_PRESETS.iter().map(|s| format_comfy_cfg_item(s)));
        let cfg_idx = config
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
        let comfy_cfg_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(cfg_items),
                Some(IndexPath::new(cfg_idx)),
                window,
                cx,
            )
        });
        let comfy_negative_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Enter negative prompt (e.g. blurry, watermark, extra fingers)…")
        });
        let workspace_dir = active
            .workspace_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let workspace_mode = if active.workspace_mode.eq_ignore_ascii_case("yolo") {
            WorkspaceMode::Yolo
        } else {
            WorkspaceMode::Approval
        };
        let workspace_active_doc = active.workspace_active_doc.clone();
        let db_prompt_history = store
            .list_prompt_history(&active_session_id, 200)
            .unwrap_or_default();
        let prompt_history = if store
            .is_prompt_history_seeded(&active_session_id)
            .unwrap_or(false)
        {
            db_prompt_history
        } else {
            merge_session_prompt_history(&turns, &db_prompt_history)
        };
        let session_vocab = extract_session_vocab(&turns, &prompt_history, 300);
        let spell_enabled = config.editor.spellcheck;
        let vim_enabled = config.editor.vim_mode;
        let grammar_enabled = config.editor.grammar;
        let autocorrect_enabled = config.editor.autocorrect;
        let grammar_mode = GrammarMode::from_config_str(&config.editor.grammar_mode);
        let grammar_dialect = GrammarDialect::from_config_str(&config.editor.grammar_dialect);
        let grammar_ignored_rules = config.editor.grammar_ignored_rules.clone();
        let learned_typo_pairs = Arc::new(Mutex::new(
            store.load_typo_pair_map().unwrap_or_default(),
        ));
        let spell_checker = Arc::new(Mutex::new(JinraiSpellChecker::load_default()));
        let initial_personal_words = spell_checker
            .lock()
            .map(|c| c.personal_words())
            .unwrap_or_default();
        let grammar_checker = Arc::new(Mutex::new(JinraiGrammarChecker::new(
            grammar_dialect,
            initial_personal_words,
        )));
        let grammar_issues_shared = Arc::new(Mutex::new(Vec::new()));
        let spell_for_ed = spell_checker.clone();
        let learned_for_ed = learned_typo_pairs.clone();
        let prompt_input = cx.new(|cx| {
            let mut ed = EditorState::new(window, cx)
                .placeholder("Type a prompt… (Ctrl+Enter to send · Ctrl+K commands · Tab accepts ghost predict)")
                .line_number(vim_enabled)
                .soft_wrap(true)
                .searchable(false)
                .auto_close(false)
                .smart_indent(false)
                .indent_with_tab(false);
            if spell_enabled {
                ed = ed.spell_checker(GpuSpellChecker {
                    inner: spell_for_ed,
                    learned_typos: learned_for_ed,
                });
            }
            ed
        });
        let (spell_decorations, grammar_decorations) = prompt_input.update(cx, |ed, cx| {
            (
                ed.create_decorations_collection(Vec::new(), cx),
                ed.create_decorations_collection(Vec::new(), cx),
            )
        });
        let initial_model = if !active.model.trim().is_empty() {
            active.model.clone()
        } else {
            initial_provider_models
                .get(&initial_provider_id)
                .cloned()
                .unwrap_or_default()
        };
        let initial_profile = if !initial_provider_id.trim().is_empty()
            && !initial_model.trim().is_empty()
        {
            match store.get_model_profile(&initial_provider_id, &initial_model) {
                Ok(Some(prof)) => prof,
                _ => {
                    let fallback = ModelSamplingProfile {
                        ctx_override: active.ctx_override,
                        temp_override: active.temp_override,
                        repeat_penalty: active.repeat_penalty,
                    };
                    if fallback.ctx_override.is_some()
                        || fallback.temp_override.is_some()
                        || fallback.repeat_penalty.is_some()
                    {
                        let _ = store.upsert_model_profile(
                            &initial_provider_id,
                            &initial_model,
                            &fallback,
                        );
                    }
                    fallback
                }
            }
        } else {
            ModelSamplingProfile {
                ctx_override: active.ctx_override,
                temp_override: active.temp_override,
                repeat_penalty: active.repeat_penalty,
            }
        };
        let ctx_items: Vec<SharedString> = CTX_PRESETS
            .iter()
            .map(|&v| ctx_to_label(v, None))
            .collect();
        let ctx_idx = CTX_PRESETS
            .iter()
            .position(|&p| p == initial_profile.ctx_override)
            .unwrap_or(0);
        let ctx_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(ctx_items),
                Some(IndexPath::new(ctx_idx)),
                window,
                cx,
            )
        });
        let temp_items: Vec<SharedString> = TEMP_PRESETS
            .iter()
            .map(|&v| temp_to_label_for_model(v, &initial_model))
            .collect();
        let temp_idx = TEMP_PRESETS
            .iter()
            .position(|&p| match (p, initial_profile.temp_override) {
                (None, None) => true,
                (Some(a), Some(b)) => (a - b).abs() < 0.01,
                _ => false,
            })
            .unwrap_or(0);
        let temp_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(temp_items),
                Some(IndexPath::new(temp_idx)),
                window,
                cx,
            )
        });
        let rep_items: Vec<SharedString> = REP_PRESETS
            .iter()
            .map(|&v| rep_to_label_for_model(v, &initial_model))
            .collect();
        let rep_idx = REP_PRESETS
            .iter()
            .position(|&p| match (p, initial_profile.repeat_penalty) {
                (None, None) => true,
                (Some(a), Some(b)) => (a - b).abs() < 0.01,
                _ => false,
            })
            .unwrap_or(0);
        let rep_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(rep_items),
                Some(IndexPath::new(rep_idx)),
                window,
                cx,
            )
        });
        let results_md_images = cx.new(|cx| TextViewState::markdown("", cx));
        let results_md_links = cx.new(|cx| TextViewState::markdown("", cx));
        let results_raw_state = cx.new(|cx| TextareaState::new(window, cx).soft_wrap(true));
        let doc_md_state = cx.new(|cx| TextViewState::markdown(DEFAULT_WELCOME_DOC, cx));
        let doc_raw_state = cx.new(|cx| TextareaState::new(window, cx).soft_wrap(true));
        let history_diff_state = cx.new(|cx| TextViewState::markdown("", cx));
        let kobo_vision_reader_md = cx.new(|cx| TextViewState::markdown("", cx));
        let discovered_skills = discover_user_skills();
        let manual_skills = active.manual_skills.clone();
        let thumbs_dir = default_thumbs_cache_dir().ok();
        let brand_logo = Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../../assets/jinrai-64.png").to_vec(),
        ));

        let mut subs = Vec::new();
        subs.push(cx.subscribe_in(
            &api_input,
            window,
            |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } => {
                    this.save_api_base(true, window, cx);
                }
                InputEvent::Blur => {
                    let cur = this
                        .llm.api_input
                        .read(cx)
                        .value()
                        .trim()
                        .trim_end_matches('/')
                        .to_string();
                    if !cur.is_empty() && cur != this.llm.api_base {
                        this.save_api_base(true, window, cx);
                    }
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &rename_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.commit_rename_session(window, cx);
                }
            },
        ));
        subs.push(cx.subscribe(
            &find_input,
            |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. }) {
                    this.recompute_find_matches(cx);
                }
            },
        ));
        subs.push(cx.subscribe(
            &global_search_input,
            |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.results.global_search_debounce_seq =
                        this.results.global_search_debounce_seq.wrapping_add(1);
                    let seq = this.results.global_search_debounce_seq;
                    if cfg!(test) {
                        this.recompute_global_search(cx);
                    } else {
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(120))
                                .await;
                            let _ = this.update(cx, |app, cx| {
                                if app.results.global_search_debounce_seq == seq
                                    && app.results.global_search_open
                                {
                                    app.recompute_global_search(cx);
                                }
                            });
                        })
                        .detach();
                    }
                }
            },
        ));
        subs.push(cx.subscribe(
            &lexicon_search_input,
            |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.on_lexicon_search_input_changed(cx);
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &history_search_input,
            window,
            |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => this.recompute_history_matches(cx),
                InputEvent::PressEnter { .. } => this.accept_selected_history(window, cx),
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &command_palette_input,
            window,
            |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => this.on_command_palette_input_changed(window, cx),
                InputEvent::PressEnter { .. } => {
                    if this.prompt.command_palette_open && !this.prompt.command_palette_in_params {
                        this.accept_command_palette_item(
                            this.prompt.command_palette_idx,
                            true,
                            window,
                            cx,
                        );
                    }
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &armed_action_dropdown_input,
            window,
            |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => this.recompute_armed_action_dropdown(cx),
                InputEvent::PressEnter { .. } => {
                    if this
                        .prompt
                        .armed_action
                        .as_ref()
                        .is_some_and(|a| a.dropdown_open)
                    {
                        this.commit_armed_action_dropdown(None, window, cx);
                    }
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &ws_dir_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.attach_workspace_from_input(window, cx);
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &ws_new_name_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.create_ws_file_from_input(window, cx);
                }
            },
        ));
        subs.push(cx.subscribe(
            &picker_search_input,
            |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.recompute_picker_matches(cx);
                }
            },
        ));
        subs.push(cx.subscribe(
            &help_search_input,
            |_this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe(
            &skills_filter_input,
            |_this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe(
            &vim_cmd_input,
            |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.prompt.vim.cmdline = this.prompt.vim_cmd_input.read(cx).value().to_string();
                    if !this.prompt.vim_cmd_tab_applying {
                        this.prompt.vim_cmd_tab_seed = None;
                        this.prompt.vim_cmd_tab_matches.clear();
                        this.prompt.vim_cmd_tab_idx = 0;
                    }
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &ai_drawer_input,
            window,
            |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } => {
                    this.submit_ai_drawer(window, cx);
                }
                InputEvent::Change => {
                    this.on_ai_drawer_changed(cx);
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &table_filter_input,
            window,
            |this, state, ev: &InputEvent, _window, cx| match ev {
                InputEvent::Change => {
                    this.doc.table_filter_query = state.read(cx).value().to_string();
                    this.doc.active_table_page = 0;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    cx.notify();
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &table_editor_cell_input,
            window,
            |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { secondary, shift } => {
                    if *secondary {
                        this.save_table_editor_to_disk(true, Some(window), cx);
                    } else {
                        this.table_editor_commit_cell_input(cx);
                        let delta_r = if *shift { -1 } else { 1 };
                        this.table_editor_move(delta_r, 0, false, false, window, cx);
                    }
                }
                InputEvent::Blur => {
                    this.table_editor_commit_cell_input(cx);
                }
                _ => {}
            },
        ));
        subs.push(cx.observe(&results_md_images, |this, _, cx| {
            if this.results.autoscroll {
                this.results.scroll.scroll_to_bottom();
            }
            // Always notify parent view when async >4KB Markdown parsing commits,
            // even when scrolled up (`autoscroll == false`), so Brief / [+ Thinking]
            // toggles immediately repaint newly parsed blocks!
            cx.notify();
        }));
        subs.push(cx.observe(&results_md_links, |this, _, cx| {
            if this.results.autoscroll {
                this.results.scroll.scroll_to_bottom();
            }
            cx.notify();
        }));
        subs.push(cx.observe(&doc_md_state, |_, _, cx| cx.notify()));
        subs.push(cx.observe(&ai_drawer_md_state, |_, _, cx| cx.notify()));
        subs.push(cx.observe(&history_diff_state, |_, _, cx| cx.notify()));
        subs.push(cx.observe(&lexicon_ai_note_md, |_, _, cx| cx.notify()));
        subs.push(cx.observe(&kobo_vision_reader_md, |_, _, cx| cx.notify()));
        subs.push(cx.subscribe_in(
            &comfy_url_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. }) {
                    let url = this.comfy.url_input.read(cx).value().trim().to_string();
                    if !url.is_empty() {
                        this.config.comfyui.url = url;
                        if matches!(ev, InputEvent::PressEnter { .. }) {
                            this.persist_config();
                            this.test_comfy_connection(window, cx);
                        }
                    }
                }
            },
        ));
        subs.push(cx.subscribe(
            &comfy_max_mp_input,
            |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. })
                    && let Ok(val) = this.comfy.max_mp_input.read(cx).value().trim().parse::<f32>()
                {
                    this.config.comfyui.max_mp = val.clamp(0.5, 16.0);
                    this.persist_config();
                }
            },
        ));
        subs.push(cx.subscribe(
            &comfy_mp_select,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    this.config.comfyui.megapixels = parse_comfy_mp_label(chosen.as_ref());
                    this.persist_active_comfy_workflow_profile();
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe(
            &comfy_batch_select,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev
                    && let Some(n) = parse_comfy_batch_label(chosen.as_ref())
                {
                    this.config.comfyui.batch_count = n;
                    this.persist_active_comfy_workflow_profile();
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe(
            &comfy_thumb_select,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev
                    && let Ok(px_v) = chosen.as_ref().trim().parse::<u32>()
                {
                    this.config.comfyui.thumb_px = px_v.clamp(120, 1200);
                    this.persist_config();
                    this.sync_results_views(None, cx);
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe(
            &comfy_steps_select,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    this.config.comfyui.steps = parse_comfy_steps_label(chosen.as_ref());
                    this.persist_active_comfy_workflow_profile();
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe(
            &comfy_cfg_select,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    this.config.comfyui.cfg = parse_comfy_cfg_label(chosen.as_ref());
                    this.persist_active_comfy_workflow_profile();
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe(
            &prompt_input,
            |this, _, ev: &InputEvent, cx| match ev {
                InputEvent::Focus => {
                    // Airtight focus invariant: Prompt gaining focus MUST dismiss the transient
                    // Ctrl+K search popover and any open parameter dropdown, while keeping the
                    // docked horizontal function bar visibly pinned inside the top of Prompt!
                    let mut changed = false;
                    if this.prompt.command_palette_open {
                        this.prompt.command_palette_open = false;
                        this.prompt.command_palette_in_params = false;
                        this.prompt.command_palette_browse_all = false;
                        this.prompt.command_palette_anchor = None;
                        this.prompt.command_palette_matches.clear();
                        changed = true;
                    }
                    if let Some(ref mut act) = this.prompt.armed_action
                        && (act.dropdown_open || act.focused_slot.is_some())
                    {
                        act.dropdown_open = false;
                        act.focused_slot = None;
                        changed = true;
                    }
                    if changed {
                        cx.notify();
                    }
                }
                InputEvent::Change => {
                    if this.prompt.command_palette_open {
                        this.prompt.command_palette_open = false;
                        this.prompt.command_palette_in_params = false;
                        this.prompt.command_palette_browse_all = false;
                        this.prompt.command_palette_anchor = None;
                        this.prompt.command_palette_matches.clear();
                    }
                    if let Some(ref mut act) = this.prompt.armed_action
                        && act.dropdown_open
                    {
                        act.dropdown_open = false;
                        act.focused_slot = None;
                    }
                    this.on_prompt_changed(cx);
                }
                _ => {}
            },
        ));
        // Observe `prompt_input` directly (non-window observer fires synchronously on every edit)
        // so real typing, right-click `CorrectSpelling`, `LearnSpelling`, programmatic replace,
        // and Vim edits all resync underlines, grammar checks, and opt-in safe auto-correct.
        subs.push(cx.observe(&prompt_input, |this, ed, cx| {
            let (text, cursor, sel_empty) = {
                let r = ed.read(cx);
                (r.value(), r.cursor(), r.selected_range().is_empty())
            };
            if this.prompt.ghost_suggestion.is_some()
                && (cursor < text.len() || !sel_empty)
            {
                this.prompt.ghost_suggestion = None;
                cx.notify();
            }
            let personal_cnt = this
                .prompt
                .spell_checker
                .lock()
                .map(|c| {
                    c.personal_word_count()
                        + c.workspace_word_count()
                        + c.session_ignored_count()
                        + c.project_term_count()
                })
                .unwrap_or(this.prompt.last_personal_word_count);
            if text.as_ref() != this.prompt.last_observed_prompt_text.as_str() {
                let prev_text = std::mem::replace(
                    &mut this.prompt.last_observed_prompt_text,
                    text.to_string(),
                );
                this.detect_pending_autocorrect(
                    &prev_text,
                    text.as_ref(),
                    cursor,
                    sel_empty,
                    cx,
                );
            }
            if text.as_ref() != this.prompt.last_underline_text.as_str()
                || personal_cnt != this.prompt.last_personal_word_count
            {
                this.sync_editor_underlines(cx);
                this.schedule_grammar_check(cx);
            } else if cursor != this.prompt.last_underline_cursor {
                if this.workspace.editing_file.is_none() && text.trim_start().starts_with('/') {
                    let next_sig = this.inspect_active_command_signature(text.as_ref(), cursor);
                    let changed = next_sig.as_ref().map(|s| (&s.cmd, &s.active_hint, s.is_warning))
                        != this
                            .prompt
                            .active_signature_help
                            .as_ref()
                            .map(|s| (&s.cmd, &s.active_hint, s.is_warning));
                    if changed {
                        this.prompt.active_signature_help = next_sig;
                        cx.notify();
                    }
                }
                if this.prompt.spell_enabled {
                    this.sync_editor_underlines(cx);
                } else {
                    this.prompt.last_underline_cursor = cursor;
                }
            }
        }));
        subs.push(cx.subscribe_in(
            &ctx_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    this.llm.ctx_override = parse_ctx_label(chosen.as_ref());
                    this.persist_model_params();
                    let suffix = this.model_param_target_suffix();
                    this.status_text = SharedString::from(match this.llm.ctx_override {
                        Some(c) => format!("Context size: {c} tk — {suffix}"),
                        None => format!("Context size: Auto (✦) — {suffix}"),
                    });
                    this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &temp_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    this.llm.temp_override = parse_temp_label(chosen.as_ref());
                    this.persist_model_params();
                    let suffix = this.model_param_target_suffix();
                    this.status_text = SharedString::from(match this.llm.temp_override {
                        Some(t) => format!("Temperature: {t:.1} — {suffix}"),
                        None => format!(
                            "Temperature: {} — {suffix}",
                            temp_to_label_for_model(None, &this.llm.selected_model)
                        ),
                    });
                    this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &rep_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    this.llm.repeat_penalty = parse_rep_label(chosen.as_ref());
                    this.persist_model_params();
                    let suffix = this.model_param_target_suffix();
                    let mut msg = match this.llm.repeat_penalty {
                        Some(r) => format!("Repeat penalty: {} — {suffix}", rep_to_label(Some(r))),
                        None => format!(
                            "Repeat penalty: {} — {suffix}",
                            rep_to_label_for_model(None, &this.llm.selected_model)
                        ),
                    };
                    if let Some(warn) =
                        repeat_penalty_warning(&this.llm.selected_model, this.llm.repeat_penalty)
                    {
                        msg = format!("{msg} • ⚠ {warn}");
                    }
                    this.status_text = SharedString::from(msg);
                    this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.notify();
                }
            },
        ));

        let deck_stars = store.list_deck_stars().unwrap_or_default();
        let deck_web_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Seed word for constellation… (Enter)")
        });
        let deck_matrix_prompt_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .soft_wrap(true)
                .placeholder("Type your own Matrix prompt here (leave blank to use main Prompt or latest Prompt Card)…")
        });
        subs.push(cx.subscribe_in(
            &deck_matrix_prompt_input,
            window,
            |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &provider_key_input,
            window,
            |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &deck_web_search_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.submit_deck_web_search(window, cx);
                }
            },
        ));
        let deck_view_items: Vec<SharedString> = [
            DeckViewMode::Grid.label(),
            DeckViewMode::Inspect.label(),
            DeckViewMode::Compare.label(),
            DeckViewMode::Matrix.label(),
            DeckViewMode::WordWeb.label(),
            DeckViewMode::Spark.label(),
        ]
        .into_iter()
        .map(SharedString::from)
        .collect();
        let deck_view_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(deck_view_items),
                Some(IndexPath::new(0)),
                window,
                cx,
            )
        });
        let deck_scope_items: Vec<SharedString> = vec![
            SharedString::from("Session"),
            SharedString::from("Favorites"),
            SharedString::from("All"),
            SharedString::from("Trash"),
        ];
        let deck_scope_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(deck_scope_items),
                Some(IndexPath::new(0)),
                window,
                cx,
            )
        });
        let deck_matrix_axis_items: Vec<SharedString> = [
            MatrixAxis::Seeds.label(),
            MatrixAxis::Workflows.label(),
            MatrixAxis::AspectRatios.label(),
        ]
        .into_iter()
        .map(SharedString::from)
        .collect();
        let deck_matrix_axis_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(deck_matrix_axis_items),
                Some(IndexPath::new(0)),
                window,
                cx,
            )
        });
        subs.push(cx.subscribe_in(
            &deck_view_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    let mode = DeckViewMode::from_label(chosen.as_ref());
                    this.set_deck_view(mode, cx);
                    cx.defer_in(window, |this, window, cx| {
                        this.focus_pane(ActivePane::Deck, window, cx);
                    });
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &deck_scope_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    let s = chosen.as_ref().trim().to_ascii_lowercase();
                    let scope = if s.starts_with("fav") || s.starts_with("star") {
                        DeckScope::Starred
                    } else if s.starts_with("all") {
                        DeckScope::All
                    } else if s.starts_with("trash") {
                        DeckScope::Trash
                    } else {
                        DeckScope::Session
                    };
                    this.set_deck_scope(scope, cx);
                    cx.defer_in(window, |this, window, cx| {
                        this.focus_pane(ActivePane::Deck, window, cx);
                    });
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &deck_matrix_axis_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    let s = chosen.as_ref().trim().to_ascii_lowercase();
                    let axis = if s.starts_with("work") {
                        MatrixAxis::Workflows
                    } else if s.starts_with("aspect") || s.starts_with("ar") {
                        MatrixAxis::AspectRatios
                    } else {
                        MatrixAxis::Seeds
                    };
                    this.deck.matrix_axis = axis;
                    this.deck.matrix_menu_open = false;
                    if axis == MatrixAxis::Workflows {
                        this.ensure_default_matrix_workflows();
                    }
                    this.deck.selects_dirty = true;
                    cx.notify();
                    cx.defer_in(window, |this, window, cx| {
                        this.focus_pane(ActivePane::Deck, window, cx);
                    });
                }
            },
        ));

        let lexicon_mode_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(vec![
                    SharedString::from("Synonyms"),
                    SharedString::from("Word-Web"),
                    SharedString::from("Spark"),
                ]),
                Some(IndexPath::new(0)),
                window,
                cx,
            )
        });
        let lexicon_register_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(vec![
                    SharedString::from("Prose"),
                    SharedString::from("Ideation"),
                    SharedString::from("Literary"),
                    SharedString::from("Technical"),
                ]),
                Some(IndexPath::new(0)),
                window,
                cx,
            )
        });
        let lexicon_texture_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(vec![
                    SharedString::from("All"),
                    SharedString::from("Visual"),
                    SharedString::from("Tactile"),
                    SharedString::from("Atmospheric"),
                    SharedString::from("Archaic"),
                ]),
                Some(IndexPath::new(0)),
                window,
                cx,
            )
        });
        let lexicon_spark_cat_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(vec![
                    SharedString::from("All (4-up)"),
                    SharedString::from("Constraint"),
                    SharedString::from("Visual"),
                    SharedString::from("Story"),
                    SharedString::from("Palette"),
                ]),
                Some(IndexPath::new(0)),
                window,
                cx,
            )
        });
        subs.push(cx.subscribe_in(
            &lexicon_mode_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    this.set_lexicon_mode(LexiconMode::from_label(chosen.as_ref()), cx);
                    cx.defer_in(window, |this, window, cx| {
                        if this.lexicon.open {
                            this.refocus_lexicon_popover(window, cx);
                        }
                    });
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &lexicon_register_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    let reg = match chosen.as_ref().trim().to_ascii_lowercase().as_str() {
                        "ideation" => LexiconRegister::Ideation,
                        "literary" => LexiconRegister::Literary,
                        "technical" => LexiconRegister::Technical,
                        _ => LexiconRegister::Prose,
                    };
                    this.set_lexicon_register(reg, cx);
                    cx.defer_in(window, |this, window, cx| {
                        if this.lexicon.open {
                            this.refocus_lexicon_popover(window, cx);
                        }
                    });
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &lexicon_texture_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    this.set_lexicon_web_texture(SensoryTexture::from_label(chosen.as_ref()), cx);
                    cx.defer_in(window, |this, window, cx| {
                        if this.lexicon.open {
                            this.refocus_lexicon_popover(window, cx);
                        }
                    });
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &lexicon_spark_cat_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    this.set_lexicon_spark_category(SparkCategory::parse(chosen.as_ref()), cx);
                    cx.defer_in(window, |this, window, cx| {
                        if this.lexicon.open {
                            this.refocus_lexicon_popover(window, cx);
                        }
                    });
                }
            },
        ));
        // Observe every `gpui_kit::SelectState` so `JinraiApp::render` immediately mounts/unmounts
        // the priority-99 occluding backdrop (`jinrai-select-backdrop`) the instant any Select
        // dropdown opens or closes, completely isolating the Results bar and panes behind it.
        for sel in [
            &comfy_mp_select,
            &comfy_batch_select,
            &comfy_thumb_select,
            &comfy_steps_select,
            &comfy_cfg_select,
            &ctx_select,
            &temp_select,
            &rep_select,
            &deck_view_select,
            &deck_scope_select,
            &deck_matrix_axis_select,
            &lexicon_mode_select,
            &lexicon_register_select,
            &lexicon_texture_select,
            &lexicon_spark_cat_select,
        ] {
            subs.push(cx.observe(sel, |_, _, cx| cx.notify()));
        }
        // Architectural focus-invariant guards:
        // 1. Recover immediately whenever ANY focused element (popover/modal/bar/button/select) unmounts or blurs.
        // 2. Recover whenever the OS/compositor (e.g. Hyprland) activates the window while focus is lost.
        subs.push(cx.on_focus_lost(window, |this, window, cx| {
            this.restore_focus_if_lost(window, cx);
        }));
        subs.push(cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.restore_focus_if_lost(window, cx);
            } else {
                let mut changed = false;
                if this.overlays.image_context_menu.take().is_some() {
                    changed = true;
                }
                if this.overlays.image_lightbox.take().is_some() {
                    changed = true;
                }
                if this.prompt.alt_held {
                    this.prompt.alt_held = false;
                    changed = true;
                }
                if changed {
                    cx.notify();
                }
            }
        }));

        let dark_mode = if config.ui.follow_omarchy_theme {
            load_omarchy_palette()
                .map(|p| p.is_dark)
                .unwrap_or_else(|| !config.ui.theme_mode.eq_ignore_ascii_case("light"))
        } else {
            !config.ui.theme_mode.eq_ignore_ascii_case("light")
        };
        let sidebar_open = active.sidebar_open.unwrap_or(config.ui.sidebar_open);
        let markdown_formatted = config.ui.markdown_formatted;
        let brief_mode = config.ui.brief_mode;
        let sidebar_width = active
            .sidebar_width
            .unwrap_or(config.ui.sidebar_width)
            .clamp(160.0, 1400.0);
        let doc_width = active
            .doc_width
            .unwrap_or(config.ui.doc_column_width)
            .clamp(240.0, 3200.0);
        let prompt_height = active
            .prompt_height
            .unwrap_or(config.ui.prompt_height)
            .clamp(96.0, 2200.0);
        let lexicon_width = config.ui.lexicon_width.clamp(480.0, 1120.0);
        let lexicon_height = config.ui.lexicon_height.clamp(320.0, 760.0);
        let kobo_rail_width = if config.ui.kobo_rail_width >= 62.0 {
            76.0
        } else {
            40.0
        };
        let kobo_inspector_width = config.ui.kobo_inspector_width.clamp(240.0, 680.0);
        let kobo_prompt_height = config.ui.kobo_prompt_height.clamp(56.0, 520.0);
        let kobo_milestone_prompt_height = config.ui.kobo_milestone_prompt_height.clamp(48.0, 480.0);
        let kobo_gallery_height = config.ui.kobo_gallery_height.map(|h| h.clamp(96.0, 680.0));

        let comfy_default_edit_wf = config.comfyui.default_edit_workflow.clone();
        let comfy_default_pose_wf = config.comfyui.default_pose_workflow.clone();
        let comfy_default_inpaint_wf = config.comfyui.default_inpaint_workflow.clone();
        let comfy_default_outpaint_wf = config.comfyui.default_outpaint_workflow.clone();
        let comfy_default_erase_wf = config.comfyui.default_erase_workflow.clone();
        let comfy_default_cutout_wf = config.comfyui.default_cutout_workflow.clone();
        let comfy_default_upscale_wf = config.comfyui.default_upscale_workflow.clone();
        let local_models_dir = default_local_models_dir()
            .unwrap_or_else(|_| std::env::temp_dir().join("jinrai-models"));
        let initial_layout_mode = active.workspace_layout_mode;
        let kobo_timelines_cache = store.load_all_kobo_timelines().unwrap_or_default();
        let mut app = Self {
            rt,
            config,
            config_path,
            store,
            sessions,
            session_sort_by,
            session_sort_asc,
            active_session_id,
            turns,
            renaming_session: false,
            rename_input,
            root_focus_handle: cx.focus_handle(),
            thumbs_dir,
            brand_logo,
            status_text: SharedString::from("Ready — local & private"),
            _subscriptions: subs,
            layout: LayoutState {
                sidebar_open,
                doc_col_open: active.workspace_pane_open,
                collage_mode: active.collage_mode,
                dark_mode,
                model_bar_mode: ModelBarMode::Llm,
                pre_staged_bar_mode: None,
                sidebar_width,
                doc_width,
                prompt_height,
                active_resize: None,
                maximized_pane: None,
                active_pane: ActivePane::Prompt,
                results_focus: cx.focus_handle(),
                doc_focus: cx.focus_handle(),
                sidebar_focus: cx.focus_handle(),
                zen_ref_focus: cx.focus_handle(),
                workspace_body_bounds: Rc::new(Cell::new(Bounds::default())),
                zen_body_bounds: Rc::new(Cell::new(Bounds::default())),
                zen_mode: false,
                kobo_mode: false,
                zen_preview_open: false,
                zen_auto_opened_doc: false,
                zen_companion_width: 560.0,
                zen_ref_width: 560.0,
                timeline_open: false,
                timeline_height: 176.0,
                timeline_filter: TimelineFilter::All,
                timeline_scroll: ScrollHandle::new(),
                sidebar_scroll: ScrollHandle::new(),
                timeline_scroll_to_end: Rc::new(Cell::new(false)),
                timeline_focus: cx.focus_handle(),
                timeline_selected_key: None,
            },
            results: ResultsState {
                markdown_formatted,
                brief_mode,
                images_enabled: active.images,
                scroll: ScrollHandle::new(),
                autoscroll: true,
                last_metrics: Rc::new(Cell::new((0.0, 0.0))),
                md_images: results_md_images,
                md_links: results_md_links,
                raw_state: results_raw_state,
                images_dirty: true,
                links_dirty: true,
                raw_dirty: true,
                find_bar_open: false,
                find_regex: false,
                find_case: false,
                find_match_count: 0,
                find_error: None,
                find_input,
                global_search_open: false,
                global_search_scope: GlobalSearchScope::All,
                global_search_scope_counts: [0; 4],
                global_search_sort_newest: false,
                global_search_hits: Vec::new(),
                global_search_ws_hits: Vec::new(),
                global_search_ws_semantic_hits: Vec::new(),
                global_search_guide_hits: Vec::new(),
                global_search_selected_idx: 0,
                global_search_scroll: ScrollHandle::new(),
                global_search_input,
                global_search_debounce_seq: 0,
                thinking_overrides: HashMap::new(),
                error_details_expanded: std::collections::HashSet::new(),
                render_prompt_expanded: std::collections::HashSet::new(),
                edit_blocks_expanded: std::collections::HashSet::new(),
                pending_validator_repairs: HashMap::new(),
                pending_llm_actions: Vec::new(),
                turn_actions_popover: None,
                cached_transcript_raw: String::new(),
                cached_static_prefix_sig: 0,
                cached_static_prefix_md: String::new(),
                streaming_flush_scheduled: false,
            },
            prompt: PromptState {
                input: prompt_input,
                history: prompt_history,
                history_cursor: None,
                history_saved_draft: String::new(),
                history_popup_open: false,
                history_search_input,
                history_matches: Vec::new(),
                history_selected_idx: 0,
                history_scroll: ScrollHandle::new(),
                history_size: (560.0, 320.0),
                slash_matches: Vec::new(),
                slash_selected_idx: 0,
                slash_scroll: ScrollHandle::new(),
                predictive_popup_open: false,
                predictive_items: Vec::new(),
                predictive_selected_idx: 0,
                predictive_scroll: ScrollHandle::new(),
                predictive_size: (440.0, 320.0),
                ghost_suggestion: None,
                session_vocab,
                cached_workspace_docs: Vec::new(),
                cached_doc_structures: Vec::new(),
                cached_file_structures: HashMap::new(),
                cached_comfy_images: Vec::new(),
                session_images: Vec::new(),
                spell_enabled,
                last_personal_word_count: spell_checker
                    .lock()
                    .map(|c| c.personal_word_count())
                    .unwrap_or(0),
                spell_checker,
                spell_decorations,
                grammar_decorations,
                last_underline_count: 0,
                last_underline_text: String::new(),
                last_underline_cursor: usize::MAX,
                last_spell_ranges: Vec::new(),
                last_grammar_ranges: Vec::new(),
                last_underline_dark_mode: dark_mode,
                editor_bounds: Rc::new(Cell::new(Bounds::default())),
                doc_preview_debounce_seq: 0,
                grammar_enabled,
                grammar_mode,
                grammar_dialect,
                grammar_ignored_rules,
                grammar_issues: Vec::new(),
                grammar_issues_shared,
                grammar_checker,
                grammar_debounce_seq: 0,
                grammar_nav_idx: 0,
                grammar_hover: None,
                grammar_hover_card_bounds: Rc::new(Cell::new(Bounds::default())),
                grammar_hover_leave_seq: 0,
                autocorrect_enabled,
                last_autocorrect: None,
                pending_autocorrect: None,
                suppress_next_autocorrect: false,
                last_observed_prompt_text: String::new(),
                learned_typo_pairs,
                workspace_style_baseline: None,
                style_guide_rules: None,
                triage_open: false,
                triage_focused: false,
                triage_idx: 0,
                triage_focus: cx.focus_handle(),
                preflight_open: false,
                preflight_report: None,
                preflight_target_is_prompt: true,
                active_signature_help: None,
                command_palette_open: false,
                command_palette_browse_all: false,
                command_palette_opened_by_slash: false,
                command_palette_in_params: false,
                command_palette_anchor: None,
                command_palette_input,
                command_palette_matches: Vec::new(),
                command_palette_idx: 0,
                command_palette_scroll: ScrollHandle::new(),
                armed_action: None,
                armed_action_focus: cx.focus_handle(),
                armed_action_dropdown_input,
                vim_enabled,
                vim: VimEngine::default(),
                vim_cmd_input,
                vim_cmd_tab_seed: None,
                vim_cmd_tab_matches: Vec::new(),
                vim_cmd_tab_idx: 0,
                vim_cmd_tab_applying: false,
                vim_undo_stack: Vec::new(),
                vim_redo_stack: Vec::new(),
                editing_turn: None,
                in_place_streaming_turn_id: None,
                edit_saved_draft: String::new(),
                last_cleared_prompt: String::new(),
                intent_override: IntentOverride::Auto,
                alt_held: false,
                vision_images: Vec::new(),
            },
            lexicon: LexiconState {
                db_path: default_lexicon_db_path()
                .unwrap_or_else(|_| PathBuf::from("lexicon.db")),
                store: None,
                open: false,
                mode: LexiconMode::Synonyms,
                tab_full_def: false,
                web_mode: false,
                web_texture: SensoryTexture::All,
                web_nodes: Vec::new(),
                web_constellation: WordWebConstellation::default(),
                web_shuffle_seed: 0,
                web_hover_word: None,
                syn_visible_limit: 16,
                gloss_cache: HashMap::new(),
                help_open: false,
                list_viewport_h: Rc::new(Cell::new(0.0)),
                list_row_offset: Rc::new(Cell::new(0)),
                spark_category: SparkCategory::All,
                spark_card: None,
                spark_board: Vec::new(),
                spark_pinned: [false; 4],
                spark_counter: 0,
                register: LexiconRegister::Prose,
                span: None,
                replace_span: false,
                scratch_word: None,
                history: Vec::new(),
                search_input: lexicon_search_input,
                mode_select: lexicon_mode_select,
                register_select: lexicon_register_select,
                texture_select: lexicon_texture_select,
                spark_cat_select: lexicon_spark_cat_select,
                selects_dirty: true,
                width: lexicon_width,
                height: lexicon_height,
                resize_drag: None,
                sentence: String::new(),
                entry: None,
                candidates: Vec::new(),
                suggestions: Vec::new(),
                reverse_query: None,
                reverse_hits: Vec::new(),
                selected_idx: 0,
                scroll: ScrollHandle::new(),
                ai_busy: false,
                ai_picks: Vec::new(),
                ai_note: None,
                ai_note_md: lexicon_ai_note_md,
                install_progress: None,
                install_error: None,
                last_install_pack: LexiconPack::Full,
                live_search_seq: 0,
            },
            ai_drawer: AiDrawerState {
                open: false,
                mode: AiDrawerMode::Session,
                target_override: None,
                zen_tab: ZenCompanionTab::Assistant,
                input: ai_drawer_input,
                slash_matches: Vec::new(),
                slash_idx: 0,
                slash_scroll: ScrollHandle::new(),
                active_signature_help: None,
                completion_items: Vec::new(),
                completion_idx: 0,
                completion_scroll: ScrollHandle::new(),
                completion_open: false,
                reply_raw: String::new(),
                history: Vec::new(),
                pending_prompt: None,
                md_state: ai_drawer_md_state,
                scroll: ScrollHandle::new(),
                busy: false,
                cancel: None,
            },
            llm: LlmState {
                models: Vec::new(),
                selected_model: initial_model,
                api_base,
                api_input,
                thinking_enabled: active.thinking,
                session_thinking_pref: active.thinking,
                reasoning_effort: active.reasoning_effort,
                online_enabled: active.online,
                ctx_override: initial_profile.ctx_override,
                temp_override: initial_profile.temp_override,
                repeat_penalty: initial_profile.repeat_penalty,
                gpu_pct: None,
                gpu_badge: SharedString::from("GPU --"),
                gpu_tooltip: SharedString::from("No model loaded in Ollama — click to refresh (/api/ps)"),
                running_model_ctx: None,
                last_tok_per_sec: None,
                last_prompt_tokens: None,
                ctx_select,
                temp_select,
                rep_select,
                param_selects_dirty: false,
                busy: false,
                compacting: false,
                stream_guard_warning: None,
                streaming_thinking: String::new(),
                streaming_content: String::new(),
                thinking_started_at: None,
                thinking_finished_elapsed: None,
                thinking_tick: 0,
                cancel_flag: None,
                secrets_path,
                secrets,
                active_provider_id: initial_provider_id,
                session_provider_models: initial_provider_models,
                providers_modal_tab: ProvidersModalTab::Llm,
                provider_edit_id: initial_edit_prov.id,
                provider_name_input,
                provider_url_input,
                provider_key_input,
                provider_key_revealed: false,
                provider_oauth_client_id_input,
                provider_oauth_client_secret_input,
                provider_oauth_cancel: None,
                provider_oauth_in_flight: false,
                provider_advanced_open: false,
                provider_preflight: None,
                provider_test_status: SharedString::default(),
                local_subnet: None,
                discovery_busy: false,
                discovery_kind: DiscoveryTargetKind::Llm,
                discovery_results: Vec::new(),
                discovery_status: SharedString::default(),
                discovery_cancel: None,
                discovery_scroll: ScrollHandle::new(),
                providers_scroll: ScrollHandle::new(),
                unavailable_models: std::collections::HashSet::new(),
                thinking_caps_cache: HashMap::new(),
                vision_caps_cache: HashMap::new(),
            },
            comfy: ComfyState {
                diffusion_enabled: active.comfy_enabled,
                busy: false,
                cancel_flag: None,
                next_queue_id: 1,
                queue: std::collections::VecDeque::new(),
                queue_paused: false,
                skip_current_only: false,
                edit_id: comfy_edit_id,
                name_input: comfy_name_input,
                auth_user_input: comfy_auth_user_input,
                auth_token_input: comfy_auth_token_input,
                auth_revealed: false,
                modal_open: false,
                workflows_dir: comfy_workflows_dir,
                workflows: comfy_workflows.clone(),
                active_workflow: comfy_active_workflow,
                active_edit_workflow: resolve_comfy_workflow_for_role(
                    &comfy_workflows,
                    WorkflowRole::Edit,
                    comfy_default_edit_wf.as_deref(),
                )
                .map(|w| w.stem),
                active_pose_workflow: resolve_comfy_workflow_for_role(
                    &comfy_workflows,
                    WorkflowRole::Pose,
                    comfy_default_pose_wf.as_deref(),
                )
                .map(|w| w.stem),
                active_inpaint_workflow: {
                    let masked_inp = workflows_for_masked_inpaint(&comfy_workflows);
                    comfy_default_inpaint_wf
                        .as_deref()
                        .and_then(|req| {
                            masked_inp
                                .iter()
                                .find(|w| w.stem.eq_ignore_ascii_case(req))
                                .map(|w| w.stem.clone())
                        })
                        .or_else(|| {
                            resolve_comfy_workflow_for_role(
                                &workflows_for_generative_inpaint(&comfy_workflows),
                                WorkflowRole::Inpaint,
                                None,
                            )
                            .map(|w| w.stem)
                        })
                        .or_else(|| masked_inp.first().map(|w| w.stem.clone()))
                },
                active_outpaint_workflow: {
                    let op_wfs = workflows_for_outpaint(&comfy_workflows);
                    resolve_comfy_workflow_for_role(
                        &op_wfs,
                        WorkflowRole::Inpaint,
                        comfy_default_outpaint_wf.as_deref(),
                    )
                    .map(|w| w.stem)
                },
                active_erase_workflow: resolve_comfy_erase_workflow(
                    &comfy_workflows,
                    comfy_default_erase_wf.as_deref(),
                )
                .map(|w| w.stem),
                active_cutout_workflow: resolve_comfy_workflow_for_role(
                    &comfy_workflows,
                    WorkflowRole::Cutout,
                    comfy_default_cutout_wf.as_deref(),
                )
                .map(|w| w.stem),
                active_upscale_workflow: resolve_comfy_workflow_for_role(
                    &comfy_workflows,
                    WorkflowRole::Upscale,
                    comfy_default_upscale_wf.as_deref(),
                )
                .map(|w| w.stem),
                editing_source_image: None,
                editing_extra_images: Vec::new(),
                edit_override_workflow: None,
                edit_override_res: None,
                posing_source_images: Vec::new(),
                pose_override_workflow: None,
                pose_override_ar: None,
                server_info: ComfyServerInfo::default(),
                conn_status: SharedString::default(),
                progress: None,
                started_at: None,
                is_remote: false,
                url_input: comfy_url_input,
                out_input: comfy_out_input,
                max_mp_input: comfy_max_mp_input,
                mp_select: comfy_mp_select,
                batch_select: comfy_batch_select,
                thumb_select: comfy_thumb_select,
                steps_select: comfy_steps_select,
                cfg_select: comfy_cfg_select,
                params_dirty: false,
                active_prompt: active
                    .active_comfy_prompt
                    .as_deref()
                    .and_then(sanitize_active_comfy_prompt),
                active_prompt_source: ActivePromptSource::parse(
                    active.active_comfy_prompt_source.as_deref(),
                ),
                active_negative: active.active_comfy_negative.clone(),
                active_image: active
                    .active_comfy_image
                    .as_deref()
                    .map(PathBuf::from)
                    .filter(|p| p.is_file()),
                negative_popover_open: None,
                negative_input: comfy_negative_input,
                keep_warm_enabled: true,
                warm_server_url: None,
                warm_workflow_stem: None,
                warm_last_used: None,
                warm_flush_seq: 0,
                vram_flushing: false,
            },
            workspace: WorkspaceState {
                dir: workspace_dir,
                mode: workspace_mode,
                files: Vec::new(),
                trash_view: false,
                trash_items: Vec::new(),
                trash_count: 0,
                empty_trash_confirm: false,
                active_doc: workspace_active_doc,
                panel_open: false,
                panel_scroll: ScrollHandle::new(),
                dir_input: ws_dir_input,
                new_name_input: ws_new_name_input,
                pending_approvals: Vec::new(),
                pending_idx: 0,
                approval_return_doc: None,
                approval_prev_doc: None,
                draft_stash: HashMap::new(),
                dataspace_depth: 1,
                editing_file: None,
                editing_snippet: None,
                edit_saved_draft: String::new(),
                edit_original_content: String::new(),
                edit_commit_error: None,
                manuscript_stats: None,
                manuscript_baseline_words: None,
                manuscript_style_register: None,
                target_words: None,
                pinned_context: active.pinned_context.clone(),
                pinned_resolved: Vec::new(),
                index_busy: false,
                index_seq: 0,
                file_stamps: HashMap::new(),
                self_write_guards: HashMap::new(),
                disk_conflict_file: None,
                zen_redline: None,
                zen_redline_focus: cx.focus_handle(),
                zen_ref_tabs: Vec::new(),
                zen_ref_active: None,
                discussed_doc_return: None,
            },
            doc: DocViewState {
                title: SharedString::from("shortcuts.md"),
                content: SharedString::from(DEFAULT_WELCOME_DOC),
                md_state: doc_md_state,
                raw_state: doc_raw_state,
                raw_dirty: true,
                active_table: None,
                active_table_error: None,
                pending_table_action: None,
                active_table_sheet: 0,
                active_table_selected_col: None,
                active_table_selected_row: None,
                active_table_selected_cell: None,
                active_table_axis_is_col: false,
                active_table_page: 0,
                active_table_loading: false,
                active_table_load_seq: 0,
                table_delim_configs: HashMap::new(),
                table_scroll: ScrollHandle::new(),
                table_h_scroll: ScrollHandle::new(),
                table_col_x_spans: Rc::new(RefCell::new(Vec::new())),
                pending_table_scroll: None,
                pending_table_h_col: None,
                active_table_editor: None,
                table_editor_cell_input,
                table_editor_focus,
                table_editor_scroll: ScrollHandle::new(),
                table_editor_h_scroll: ScrollHandle::new(),
                table_filter_open: false,
                table_filter_input,
                table_filter_query: String::new(),
                table_sort: None,
                table_chart_open: false,
                table_chart_kind: ChartKind::Bar,
                table_chart_x_col: 0,
                table_chart_y_col: 1,
                history_open: false,
                history_rel_path: None,
                history_entries: Vec::new(),
                history_selected: 0,
                history_diff_preview: None,
                history_diff_state,
                active_structured: None,
                active_structured_node: None,
                active_structured_page: 0,
                structured_scroll: ScrollHandle::new(),
                pending_structured_scroll: None,
                active_md_tree: MarkdownTree::default(),
                active_md_node: None,
                active_md_sections: Vec::new(),
                active_md_section: None,
                active_md_para: None,
                active_md_sent: None,
                active_md_word: None,
                active_pdf: None,
                active_pdf_page: 0,
                active_pdf_loading: false,
                active_pdf_load_seq: 0,
                active_pdf_image_mode: has_pdftoppm(),
                active_pdf_page_image: None,
                active_pdf_image_seq: 0,
                pdf_scroll: ScrollHandle::new(),
                active_html: None,
                active_html_section: None,
                active_word: None,
                active_word_section: None,
                active_word_show_comments: true,
                active_deck: None,
                active_deck_slide: 0,
                active_deck_show_notes: true,
                active_deck_loading: false,
                active_deck_load_seq: 0,
                last_doc_click_pos: None,
            },
            deck: DeckState {
                view: DeckViewMode::Grid,
                scope: DeckScope::Session,
                items: Vec::new(),
                gallery_stacked: true,
                expanded_stack_tips: std::collections::HashSet::new(),
                kobo_timelines_cache,
                trash_count: 0,
                stars: deck_stars,
                meta_cache: HashMap::new(),
                selected_idx: None,
                compare_a: None,
                compare_b: None,
                confirm_empty_trash: false,
                confirm_delete_trash_path: None,
                visible_limit: 24,
                loading: false,
                scan_seq: 0,
                grid_viewport_h: Rc::new(Cell::new(0.0)),
                scroll: ScrollHandle::new(),
                matrix_axis: MatrixAxis::Seeds,
                matrix_seed_count: 3,
                matrix_workflows: Vec::new(),
                matrix_ars: vec!["1:1".to_string(), "3:2".to_string(), "16:9".to_string()],
                matrix_menu_open: false,
                inspect_zoom_path: None,
                inspect_zoom: 1.0,
                inspect_pan: (0.0, 0.0),
                inspect_drag: None,
                inspect_stage_bounds: Rc::new(Cell::new(Bounds::default())),
                inspect_natural_size: None,
                inspect_checkerboard: None,
                alpha_cache: HashMap::new(),
                matrix_trigger_bounds: Rc::new(Cell::new(Bounds::default())),
                view_select: deck_view_select,
                scope_select: deck_scope_select,
                matrix_axis_select: deck_matrix_axis_select,
                matrix_prompt_input: deck_matrix_prompt_input,
                selects_dirty: true,
                web_search_input: deck_web_search_input,
                web_viewport_size: Rc::new(Cell::new((0.0, 0.0))),
                grid_viewport_w: Rc::new(Cell::new(0.0)),
                focus_handle: cx.focus_handle(),
                collage_scroll: ScrollHandle::new(),
                view_scroll: ScrollHandle::new(),
            },
            kobo: KoboState {
                path: None,
                filename: String::new(),
                natural_size: None,
                zoom: 1.0,
                pan: (0.0, 0.0),
                drag: None,
                stage_bounds: Rc::new(Cell::new(Bounds::default())),
                tool: KoboTool::Mask,
                has_alpha: false,
                checkerboard_override: None,
                before_path: None,
                showing_before: false,
                mask_brush_mode: MaskBrushMode::Paint,
                brush_radius_px: 36.0,
                mask_strokes: Vec::new(),
                mask_redo: Vec::new(),
                mask_invert: false,
                mask_painting: false,
                mask_preview_cache: (0, 0, Vec::new()),
                mask_preview_image: None,
                mask_live_surface: None,
                mask_last_upload: None,
                checkerboard_tile_image: kobo_checkerboard_tile,
                brush_cursor_img_pos: None,
                finish_proxy_path: None,
                finish_proxy: None,
                finish_proxy_loading: false,
                finish_preview_image: None,
                finish_preview_dims: None,
                finish_preview_in_flight: false,
                finish_preview_dirty: false,
                finish_preview_seq: 0,
                finish_histogram: Histogram256::default(),
                finish_recipe: FinishRecipe::default(),
                finish_lut_cache: None,
                finish_seam_mask_cache: None,
                finish_applying: false,
                finish_auto_grading: false,
                finish_auto_grade_rationale: None,
                finish_auto_grade_input: kobo_finish_auto_grade_input,
                finish_open_basic: true,
                finish_open_curve: false,
                finish_open_hsl: false,
                finish_open_look: false,
                transform_open_3d: true,
                transform_open_plane: true,
                transform_open_pins: false,
                transform_drag: None,
                transform_hover_handle: None,
                finish_hsl_band: 0,
                finish_eyedropper_active: false,
                finish_user_presets: kobo_user_presets,
                finish_preset_name_input: kobo_finish_preset_name_input,
                retouch_kind: RetouchBrushKind::Dodge,
                retouch_radius_px: 32.0,
                retouch_strength: 0.45,
                retouch_hardness: 0.35,
                retouch_painting: false,
                retouch_redo: Vec::new(),
                retouch_clone_source: None,
                retouch_cursor_img_pos: None,
                retouch_live_session: None,
                retouch_last_upload: None,
                active_slider_drag: None,
                last_inpaint_seam_mask: None,
                rail_filter: KoboRailFilter::All,
                split_wipe_enabled: false,
                split_wipe_ratio: 0.5,
                split_wipe_dragging: false,
                loupe_enabled: false,
                loupe_cursor_img_pos: None,
                seed_locked: false,
                locked_seed: None,
                sliders_popover_open: false,
                sliders_trigger_bounds: Rc::new(Cell::new(Bounds::default())),
                export_popover_open: false,
                export_trigger_bounds: Rc::new(Cell::new(Bounds::default())),
                export_opts: SmartExportOptions::default(),
                export_busy: false,
                prep_busy: false,
                outpaint_pad: OutpaintPadding::default(),
                outpaint_aspect_preset: None,
                outpaint_drag: None,
                outpaint_hover_handle: None,
                cutout_output_mode: CutoutOutputMode::Trimmed,
                cutout_drag: None,
                crop_rect: (0.05, 0.05, 0.95, 0.95),
                crop_aspect: None,
                crop_drag: None,
                crop_hover_handle: None,
                timeline: None,
                timeline_scroll: ScrollHandle::new(),
                inspected_milestone_id: None,
                milestone_panel_active: false,
                milestone_prompt_input: kobo_milestone_prompt_input,
                replay_queue: std::collections::VecDeque::new(),
                active_replay_node_id: None,
                pending_milestone_op: None,
                staged_milestone_op: None,
                active_chain_anchor: None,
                last_chain_output: None,
                next_dispatch_seed: None,
                workflow_override: None,
                pre_kobo_bar_mode: None,
                rail_width: kobo_rail_width,
                inspector_open: true,
                inspector_width: kobo_inspector_width,
                prompt_height: kobo_prompt_height,
                milestone_prompt_height: kobo_milestone_prompt_height,
                gallery_height: kobo_gallery_height,
                inspector_bounds: Rc::new(Cell::new(Bounds::default())),
                upper_content_bounds: Rc::new(Cell::new(Bounds::default())),
                gallery_bounds: Rc::new(Cell::new(Bounds::default())),
                inspector_upper_scroll: ScrollHandle::new(),
                active_resize: None,
                gallery_scroll: ScrollHandle::new(),
                prompt_input: kobo_prompt_input,
                enhancing_prompt: false,
                pre_enhance_prompt: None,
                last_prompt_expanded: false,
                prompt_history: Vec::new(),
                prompt_history_idx: None,
                prompt_history_draft: String::new(),
                last_deleted_tip_op: None,
                vision_busy: false,
                vision_action: None,
                vision_cancel: Arc::new(AtomicBool::new(false)),
                vision_status: None,
                vision_error: None,
                vision_result_path: None,
                vision_critique: None,
                vision_reverse: None,
                vision_cache: HashMap::new(),
                vision_reader_open: false,
                vision_reader_title: SharedString::default(),
                vision_reader_raw: String::new(),
                vision_reader_md: kobo_vision_reader_md,
                focus_handle: kobo_focus_handle,
            },
            semantic: SemanticState {
                models_dir: local_models_dir,
                cache: Arc::new(LocalSemanticCache::new()),
                dl_fast_busy: false,
                dl_fast_status: SharedString::default(),
                dl_fast_error: None,
                dl_prec_busy: false,
                dl_prec_status: SharedString::default(),
                dl_prec_error: None,
                ws_busy: false,
                ws_status: SharedString::default(),
                ws_cancel: Arc::new(AtomicBool::new(false)),
                lex_busy: false,
                lex_status: SharedString::default(),
                lex_cancel: Arc::new(AtomicBool::new(false)),
                ws_query_seq: 0,
                ws_query_busy: false,
                ws_query_error: None,
                lex_query_seq: 0,
                lex_query_busy: false,
                last_ws_fast_stats: (0, 0),
                last_ws_prec_stats: (0, 0),
                last_lex_fast_stats: (0, 0),
                last_lex_prec_stats: (0, 0),
                last_ws_stats: (0, 0),
                last_lex_stats: (0, 0),
            },
            overlays: OverlaysState {
                active_picker: None,
                picker_search_input,
                picker_all_items: Vec::new(),
                picker_filtered: Vec::new(),
                picker_selected_idx: 0,
                picker_scroll: ScrollHandle::new(),
                picker_trigger_bounds,
                active_picker_anchor_bounds: None,
                active_picker_trigger_id: None,
                picker_custom_sizes: HashMap::new(),
                popover_resize_drag: None,
                swallow_pointer_until_up: false,
                modal_rects: HashMap::new(),
                modal_bounds: [
                    ModalKind::Workspace,
                    ModalKind::Providers,
                    ModalKind::Skills,
                    ModalKind::Fonts,
                    ModalKind::Help,
                    ModalKind::About,
                    ModalKind::AiDrawer,
                ]
                .into_iter()
                .map(|k| (k, Rc::new(Cell::new(Bounds::default()))))
                .collect(),
                modal_drag: None,
                image_lightbox: None,
                image_context_menu: None,
                word_web_context_menu: None,
                spark_context_menu: None,
                timeline_context_menu: None,
                kobo_milestone_context_menu: None,
                workspace_context_menu: None,
                last_image_click: None,
                global_online_confirm_open: false,
                skills_modal_open: false,
                font_modal_open: false,
                installed_fonts: Vec::new(),
                discovered_skills,
                manual_skills,
                skills_filter_input,
                skills_scroll: ScrollHandle::new(),
                help_modal: None,
                help_guide_journey: GuideJourney::All,
                help_commands_category: None,
                help_search_input,
                help_scroll: ScrollHandle::new(),
                recording_shortcut: None,
                shortcut_conflict: None,
                shortcut_hint_note: None,
                swallow_next_keydown: false,
                about_modal_open: false,
                pending_delete_turn: None,
                pending_fork_turn: None,
                pending_delete_session: None,
                pending_delete_provider: None,
                pending_clear_history: None,
                kbd_focus: None,
                kbd_focus_return: None,
            },
        };

        // Track active pane automatically whenever GPUI focus enters any primary pane handle
        // (via click, Tab, Ctrl+Tab, Alt+E, or Alt+F) so Alt+F and focus handoffs never drift.
        {
            let prompt_fh = app.prompt.input.read(cx).focus_handle(cx);
            let ai_fh = app.ai_drawer.input.read(cx).focus_handle(cx);
            let tbl_fh = app.doc.table_editor_focus.clone();
            let results_fh = app.layout.results_focus.clone();
            let doc_fh = app.layout.doc_focus.clone();
            let deck_fh = app.deck.focus_handle.clone();
            let timeline_fh = app.layout.timeline_focus.clone();
            let sidebar_fh = app.layout.sidebar_focus.clone();
            let zen_ref_fh = app.layout.zen_ref_focus.clone();
            for (fh, pane) in [
                (prompt_fh, ActivePane::Prompt),
                (tbl_fh, ActivePane::Prompt),
                (results_fh, ActivePane::Results),
                (doc_fh, ActivePane::Document),
                (deck_fh, ActivePane::Deck),
                (timeline_fh, ActivePane::Timeline),
                (sidebar_fh, ActivePane::Sidebar),
                (ai_fh, ActivePane::ZenCompanion),
                (zen_ref_fh, ActivePane::ZenReference),
            ] {
                app._subscriptions
                    .push(cx.on_focus_in(&fh, window, move |this, _, _| {
                        if pane == ActivePane::ZenCompanion && !this.layout.zen_mode {
                            return;
                        }
                        this.layout.active_pane = pane;
                    }));
            }
        }

        let weak_for_rebind = cx.entity().downgrade();
        app._subscriptions
            .push(cx.intercept_keystrokes(move |ev, window, cx| {
                let Some(entity) = weak_for_rebind.upgrade() else {
                    return;
                };
                let handled = entity.update(cx, |this, cx| {
                    if this.handle_shortcut_recording_keystroke(&ev.keystroke, cx) {
                        return true;
                    }
                    let ks = &ev.keystroke;
                    // Intercept shortcuts shadowed by gpui-base's `Some("Input")` actions
                    // (`ToggleCodeActions` on Ctrl+., `Outdent` on Ctrl+[, `AddCursorAbove/Below`
                    // on Alt+Shift+Up/Down) so they work identically from Prompt and every pane.
                    if !this.has_open_dropdown(cx) {
                        if crate::keybindings::keystroke_matches_action(
                            "stop_generation",
                            ks,
                            &this.config.keybindings,
                        ) {
                            this.stop_generation(cx);
                            return true;
                        }
                        // Intercept Ctrl+K (Cmd+K on macOS) before gpui-base's `DeleteToEndOfLine`
                        // swallows it inside Prompt/Input! Navigates up inside open popovers, or
                        // opens the cursor-anchored Command Popover when idle.
                        if crate::keybindings::keystroke_matches_action(
                            "popup_nav_up",
                            ks,
                            &this.config.keybindings,
                        ) {
                            if this.route_popover_nav(false, window, cx) {
                                return true;
                            }
                            if !this.has_blocking_modal_overlay() {
                                this.open_command_palette(window, cx);
                                return true;
                            }
                        }
                        if crate::keybindings::keystroke_matches_action(
                            "close_overlay_alt",
                            ks,
                            &this.config.keybindings,
                        ) {
                            let has_anything_to_close = this.has_blocking_modal_overlay()
                                || this.overlays.active_picker.is_some()
                                || this.lexicon.open
                                || this.ai_drawer.open
                                || this.prompt.command_palette_open
                                || this.prompt.armed_action.is_some()
                                || this.prompt.history_popup_open
                                || this.prompt.predictive_popup_open
                                || !this.prompt.slash_matches.is_empty()
                                || this.results.global_search_open
                                || this.results.find_bar_open
                                || this.prompt.grammar_hover.is_some()
                                || this.prompt.triage_open
                                || this.prompt.preflight_open
                                || this.renaming_session
                                || this.overlays.kbd_focus.is_some()
                                || this.comfy.editing_source_image.is_some()
                                || !this.comfy.posing_source_images.is_empty()
                                || this.prompt.editing_turn.is_some()
                                || (this.prompt.vim_enabled && this.prompt.vim.mode != VimMode::Normal)
                                || this.deck.focus_handle.is_focused(window)
                                || this.layout.timeline_focus.is_focused(window);
                            if has_anything_to_close {
                                this.close_overlays(window, cx);
                                return true;
                            }
                        }
                        if !this.has_blocking_modal_overlay() {
                            if crate::keybindings::keystroke_matches_action(
                                "move_session_up",
                                ks,
                                &this.config.keybindings,
                            ) {
                                this.move_active_session(-1, cx);
                                return true;
                            }
                            if crate::keybindings::keystroke_matches_action(
                                "move_session_down",
                                ks,
                                &this.config.keybindings,
                            ) {
                                this.move_active_session(1, cx);
                                return true;
                            }
                        }
                    }
                    if this.prompt.history_popup_open
                        && !this.has_blocking_modal_overlay()
                        && !this.has_open_dropdown(cx)
                        && ks.modifiers.shift
                        && !ks.modifiers.control
                        && !ks.modifiers.alt
                        && !ks.modifiers.platform
                        && matches!(ks.key.as_str(), "delete" | "backspace")
                    {
                        if !this.prompt.history_matches.is_empty() {
                            this.delete_history_item_at(
                                this.prompt.history_selected_idx,
                                window,
                                cx,
                            );
                        }
                        return true;
                    }
                    false
                });
                if handled {
                    cx.stop_propagation();
                }
            }));

        app.sync_thinking_to_active_model();
        app.refresh_workspace_files();
        app.refresh_pinned_context_cache();
        app.refresh_deck_items_async(cx);
        app.trigger_workspace_index_sync(cx);
        app.start_workspace_disk_watcher(cx);
        app.ensure_lexicon_loaded();
        if let Some(rel) = app.workspace.active_doc.clone() {
            app.restore_workspace_doc(&rel, Some(window), cx);
        }
        app.refresh_predictive_sources();
        app.sync_results_views(Some(window), cx);
        app.results.scroll.scroll_to_bottom();
        app.apply_session_workspace_layout_mode(initial_layout_mode, window, cx);
        if auto_fetch_models {
            app.refresh_models(cx);
            app.refresh_gpu_telemetry(cx);
            app.probe_active_model_thinking_async(cx);
        }
        app
    }

}
