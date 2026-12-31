use super::*;

#[gpui_kit::test]
fn phase3a_history_slash_and_gated_predictive(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_p3a_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_dir = tmp_dir.join("ws");
    let comfy_dir = tmp_dir.join("pictures");
    let comfy_sess_dir = comfy_dir.join("Planner");
    std::fs::create_dir_all(&ws_dir).unwrap();
    std::fs::create_dir_all(&comfy_sess_dir).unwrap();
    std::fs::write(ws_dir.join("roadmap.md"), "# Roadmap\n").unwrap();
    std::fs::write(comfy_sess_dir.join("moss_01.png"), b"fakepng").unwrap();

    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = comfy_dir.to_string_lossy().to_string();

    let store = JinraiStore::open(&db_path).unwrap();
    let sess = store
        .create_session("Planner", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .update_session_workspace(&sess.id, Some(ws_dir.to_str().unwrap()), true, None)
        .unwrap();
    store
        .update_session_toggles(&sess.id, true, false, true, true)
        .unwrap();
    store
        .push_prompt_history(&sess.id, "Outline Rust architecture")
        .unwrap();
    store
        .push_prompt_history(&sess.id, "Draft GPU shader notes")
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Ctrl+Up / Ctrl+Down history stepping preserves unsent draft
        app_entity.update(cx, |app, cx| {
            app.prompt.input
                .update(cx, |inp, cx| inp.set_value("Unsent WIP", window, cx));
            app.step_history(true, window, cx);
        });
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Draft GPU shader notes"
        );
        app_entity.update(cx, |app, cx| {
            app.step_history(true, window, cx);
        });
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Outline Rust architecture"
        );
        app_entity.update(cx, |app, cx| {
            app.step_history(false, window, cx);
            app.step_history(false, window, cx);
        });
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Unsent WIP"
        );

        // 2. Ctrl+R reverse history search popup + click loads match
        window.click("rail-history-btn", cx);
        assert!(window.find("jinrai-history-popup").visible());
        // History popup sits directly above the prompt textarea itself (not above the outer frame/toggles)
        let hist_bottom: f32 = window.find("jinrai-history-popup").bounds().bottom().into();
        let wrap_top: f32 = window.find("jinrai-prompt-wrap").bounds().top().into();
        assert!(
            (wrap_top - hist_bottom).abs() <= 10.0,
            "expected history popup directly above prompt textarea: hist_bottom={hist_bottom}, wrap_top={wrap_top}"
        );
        app_entity.update(cx, |app, cx| {
            app.prompt.history_search_input
                .update(cx, |inp, cx| inp.set_value("Rust", window, cx));
            app.recompute_history_matches(cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.history_matches.len(), 1);
        window.click("hist-hit-0", cx);
        assert!(!app_entity.read(cx).prompt.history_popup_open);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Outline Rust architecture"
        );

        // 3. Live `/` unified command popover + Enter primes the docked horizontal command header
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end(String::new(), true, window, cx);
        });
        window.render_frame(cx);
        window.press("/", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-command-palette-modal").visible());
        app_entity.update(cx, |app, cx| {
            app.prompt.command_palette_input.update(cx, |inp, cx| {
                inp.set_value("co", window, cx);
            });
            app.on_command_palette_input_changed(window, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.command_palette_matches.len() >= 3);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).prompt.command_palette_open);

        // 4. Predictive gates Workspace docs on Doc column open & ComfyUI images on Diffusion ON
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("Check road".into(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .prompt.ghost_suggestion
                .as_ref()
                .map(|g| g.full_text.as_str()),
            Some("Check roadmap.md")
        );
        // Closing Doc column immediately removes roadmap.md from ghost suggestions!
        window.click("toggle-doc", cx);
        assert_ne!(
            app_entity
                .read(cx)
                .prompt.ghost_suggestion
                .as_ref()
                .map(|g| g.source),
            Some(SuggestionSource::WorkspaceDoc)
        );

        // ComfyUI image appears when Diffusion is ON, disappears immediately when OFF
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("Compare moss_".into(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .prompt.ghost_suggestion
                .as_ref()
                .map(|g| g.full_text.as_str()),
            Some("Compare moss_01.png")
        );
        window.click("toggle-diffusion", cx);
        assert!(app_entity.read(cx).prompt.ghost_suggestion.is_none());

        // 5. Prompt editor is multi-line and dragging prompt-resize-bar resizes it pixel-accurately!
        let bar_bounds = window.find("prompt-resize-bar").bounds();
        let wrap_h_before: f32 = window.find("jinrai-prompt-wrap").bounds().size.height.into();
        assert!(
            wrap_h_before >= 65.0,
            "prompt editor collapsed to single line: {wrap_h_before}px"
        );
        let h_before = app_entity.read(cx).layout.prompt_height;
        let start_pt = bar_bounds.center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: start_pt,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.active_resize.is_some());
        let dragged_pt = Point::new(start_pt.x, start_pt.y - px(100.));
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: dragged_pt,
                pressed_button: Some(MouseButton::Left),
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: dragged_pt,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.active_resize.is_none());
        assert!(
            (app_entity.read(cx).layout.prompt_height - (h_before + 100.0)).abs() < 1.0,
            "prompt_height did not grow by 100px: before={h_before}, after={}",
            app_entity.read(cx).layout.prompt_height
        );
        let wrap_h_after: f32 = window.find("jinrai-prompt-wrap").bounds().size.height.into();
        assert!(
            wrap_h_after > wrap_h_before + 80.0,
            "prompt editor height did not grow with resize: before={wrap_h_before}, after={wrap_h_after}"
        );
        // Verify custom Jinrai ghost overlay (wrapped-line accurate) renders instead of buggy LSP inline completion
        assert!(
            app_entity
                .read(cx)
                .prompt.input
                .read(cx)
                .lsp()
                .completion_provider
                .is_none()
        );

        // 6. Phase 3B: Spellcheck toggle, Modal Vim bar, 2dd + undo, and Vim Help doc
        let spell_before = app_entity.read(cx).prompt.spell_enabled;
        window.click("rail-spell-btn", cx);
        assert_eq!(app_entity.read(cx).prompt.spell_enabled, !spell_before);
        window.click("rail-spell-btn", cx);
        assert_eq!(app_entity.read(cx).prompt.spell_enabled, spell_before);

        assert!(!app_entity.read(cx).prompt.vim_enabled);
        window.click("rail-vim-btn", cx);
        assert!(app_entity.read(cx).prompt.vim_enabled);
        assert!(window.find("jinrai-vim-bar").visible());
        {
            let prompt_b = window.find("jinrai-prompt-wrap").bounds();
            let vim_b = window.find("jinrai-vim-bar").bounds();
            let rail_b = window.find("jinrai-prompt-rail").bounds();
            let help_b = window.find("vim-help-btn").bounds();
            assert!(
                (f32::from(vim_b.left()) - f32::from(prompt_b.left())).abs() <= 1.5
                    && (f32::from(vim_b.right()) - f32::from(prompt_b.right())).abs() <= 1.5,
                "Vim bar ({:?}..{:?}) must align flush with Prompt box ({:?}..{:?})",
                vim_b.left(),
                vim_b.right(),
                prompt_b.left(),
                prompt_b.right()
            );
            assert!(
                help_b.left() >= rail_b.left() - px(1.5)
                    && help_b.right() <= rail_b.right() + px(1.5),
                "Vim help button ({:?}..{:?}) must sit outside the Vim bar aligned with the vertical rail ({:?}..{:?})",
                help_b.left(),
                help_b.right(),
                rail_b.left(),
                rail_b.right()
            );
            assert!(
                help_b.left() >= vim_b.right(),
                "Vim help button must be outside (to the right of) jinrai-vim-bar"
            );
        }

        // ? Vim Help opens vim-help.md in the Document Column
        window.click("vim-help-btn", cx);
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::Vim));
        assert!(window.find("jinrai-help-panel").visible());
        app_entity.update(cx, |app, cx| {
            app.close_overlays(window, cx);
        });
        assert!(app_entity.read(cx).overlays.help_modal.is_none());

        // Floating completions trigger (Ctrl+Space) works cleanly
        app_entity.update(cx, |app, cx| {
            app.open_floating_completions(window, cx);
        });
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn popups_keyboard_navigation_delete_session_modal_and_comfy_dropdowns(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_ux_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Alpha", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .create_session("Beta", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .append_turn(&s1.id, "user", "Explain Rust ownership rules", "", "")
        .unwrap();
    store
        .append_turn(&s1.id, "assistant", "Ownership ensures memory safety.", "", "gemma4:latest")
        .unwrap();
    store
        .append_turn(&s1.id, "user", "Explain GPUI action dispatch", "", "")
        .unwrap();
    store
        .append_turn(&s1.id, "assistant", "Actions bubble through focus.", "", "gemma4:latest")
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Delete Session MUST go through the confirmation modal (Cancel keeps, Confirm deletes)
        let initial_sessions = app_entity.read(cx).sessions.len();
        assert_eq!(initial_sessions, 2);
        window.click("del-session", cx);
        assert!(window.find("jinrai-del-session-panel").visible());
        window.click("del-session-cancel", cx);
        assert!(app_entity.read(cx).overlays.pending_delete_session.is_none());
        assert_eq!(app_entity.read(cx).sessions.len(), 2);

        // Switch to Beta so we keep Alpha (with turns) for popup tests, then delete Beta via modal
        app_entity.update(cx, |app, cx| {
            let beta_id = app
                .sessions
                .iter()
                .find(|s| s.name == "Beta")
                .unwrap()
                .id
                .clone();
            app.select_session(beta_id, window, cx);
        });
        window.render_frame(cx);
        window.click("del-session", cx);
        assert!(window.find("jinrai-del-session-panel").visible());
        window.click("del-session-confirm", cx);
        assert_eq!(app_entity.read(cx).sessions.len(), 1);
        assert_eq!(app_entity.read(cx).active_session_name(), "Alpha");

        // 2. History popup (Ctrl+R): REAL key presses (down / up / enter) work while history_search_input has focus!
        app_entity.update(cx, |app, cx| {
            app.open_history_search(window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-history-popup").visible());
        // History popup sits directly above the prompt textarea itself (not above the outer frame/toggles)
        let hist_bottom: f32 = window.find("jinrai-history-popup").bounds().bottom().into();
        let wrap_top: f32 = window.find("jinrai-prompt-wrap").bounds().top().into();
        assert!(
            (wrap_top - hist_bottom).abs() <= 10.0,
            "expected history popup directly above prompt textarea: hist_bottom={hist_bottom}, wrap_top={wrap_top}"
        );
        assert_eq!(app_entity.read(cx).prompt.history_selected_idx, 0);
        assert_eq!(app_entity.read(cx).prompt.history_matches.len(), 2);
        window.press("down", cx);
        assert_eq!(app_entity.read(cx).prompt.history_selected_idx, 1);
        window.press("up", cx);
        assert_eq!(app_entity.read(cx).prompt.history_selected_idx, 0);
        window.press("down", cx);
        window.press("enter", cx);
        assert!(!app_entity.read(cx).prompt.history_popup_open);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Explain Rust ownership rules"
        );

        // 3. Predictive popup (Ctrl+Space): REAL key presses (down / tab) work while Editor has focus!
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("Exp".into(), true, window, cx);
            app.open_floating_completions(window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-predictive-popup").visible());
        assert!(app_entity.read(cx).prompt.predictive_items.len() >= 2);
        assert_eq!(app_entity.read(cx).prompt.predictive_selected_idx, 0);
        window.press("down", cx);
        assert_eq!(app_entity.read(cx).prompt.predictive_selected_idx, 1);
        let expected_second = app_entity.read(cx).prompt.predictive_items[1].full_text.clone();
        window.press("tab", cx);
        assert!(!app_entity.read(cx).prompt.predictive_popup_open);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            expected_second
        );

        // 4. Unified `/` command popover: REAL arrow keys (down / up / enter / escape) + fuzzy search!
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("", window, cx);
                ed.focus(window, cx);
            });
        });
        window.render_frame(cx);
        window.press("/", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-command-palette-modal").visible());
        window.press("down", cx);
        window.render_frame(cx);
        let total_slash = app_entity.read(cx).prompt.command_palette_matches.len();
        assert!(total_slash >= 20, "expected all slash commands listed on Down");
        window.press("down", cx);
        window.press("down", cx);
        assert_eq!(app_entity.read(cx).prompt.command_palette_idx, 2);
        window.press("up", cx);
        assert_eq!(app_entity.read(cx).prompt.command_palette_idx, 1);
        window.press("escape", cx);
        assert!(!app_entity.read(cx).prompt.command_palette_open);

        // Fuzzy query (`gmr` -> `/grammar`) + Enter primes `/grammar` cleanly and closes popover
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("", window, cx);
                ed.focus(window, cx);
            });
        });
        window.render_frame(cx);
        window.press("/", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.prompt.command_palette_input.update(cx, |inp, cx| {
                inp.set_value("gmr", window, cx);
            });
            app.on_command_palette_input_changed(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .prompt
                .command_palette_matches
                .first()
                .map(|s| s.cmd),
            Some("/grammar")
        );
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).prompt.command_palette_open);
        assert_eq!(
            app_entity
                .read(cx)
                .prompt
                .armed_action
                .as_ref()
                .map(|a| a.cmd),
            Some("/grammar")
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // 5. Real Escape key press exits Vim Insert -> Normal!
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("hello", window, cx);
                ed.focus(window, cx);
            });
            app.toggle_vim_mode(window, cx);
            app.prompt.vim.mode = VimMode::Insert;
            app.sync_vim_cursor(cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Insert);
        window.press("escape", cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Normal);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn predictive_right_arrow_cursor_position_spelling_and_strict_filtering(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_pred_ux_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s = store
        .create_session("Main", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .append_turn(&s.id, "user", "Explain Rust borrowing rules", "", "")
        .unwrap();
    store
        .append_turn(&s.id, "assistant", "Borrowing prevents races.", "", "gemma4:latest")
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            let mut app =
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx);
            app.layout.doc_col_open = true;
            app.prompt.cached_workspace_docs = vec!["roadmap.md".into(), "notes/spec.md".into()];
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Right arrow in Insert mode completes Fish ghost text AND keeps cursor at END (never jumps to 0!)
        app_entity.update(cx, |app, cx| {
            app.prompt.vim_enabled = true;
            app.prompt.vim.mode = VimMode::Insert;
            app.set_prompt_text_at_end("Expl".into(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.ghost_suggestion.is_some());
        window.press("right", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Explain Rust borrowing rules"
        );
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).cursor(),
            "Explain Rust borrowing rules".len()
        );
        // Typing right after Right-arrow completion appends at the end, NEVER at index 0!
        window.input("!", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Explain Rust borrowing rules!"
        );

        // 2. Option A strict separation: Ctrl+Space on empty prompt or trailing space NEVER opens
        //    the Command Popover AND never dumps unfiltered filenames/words into the Predictive popup!
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("".into(), true, window, cx);
            app.open_floating_completions(window, cx);
        });
        assert!(!app_entity.read(cx).prompt.predictive_popup_open);
        assert!(!app_entity.read(cx).prompt.command_palette_open);
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("Hello ".into(), true, window, cx);
            app.open_floating_completions(window, cx);
        });
        assert!(!app_entity.read(cx).prompt.predictive_popup_open);
        assert!(!app_entity.read(cx).prompt.command_palette_open);

        // 3. Spelling corrections appear in cursor-anchored Predictive popup & replace ONLY that word!
        let has_dict = app_entity
            .read(cx)
            .prompt.spell_checker
            .lock()
            .map(|c| c.has_dictionary())
            .unwrap_or(false);
        if has_dict {
            app_entity.update(cx, |app, cx| {
                app.prompt.spell_enabled = true;
                app.set_prompt_text_at(
                    "Please recieve this".into(),
                    "Please recieve".len(),
                    true,
                    window,
                    cx,
                );
                app.open_floating_completions(window, cx);
            });
            window.render_frame(cx);
            assert!(window.find("jinrai-predictive-popup").visible());
            let items = app_entity.read(cx).prompt.predictive_items.clone();
            assert!(
                items
                    .iter()
                    .any(|i| i.source == SuggestionSource::Spelling && i.label == "receive"),
                "expected [spell] 'receive' in predictive items: {items:?}"
            );
            let rec_idx = items
                .iter()
                .position(|i| i.source == SuggestionSource::Spelling && i.label == "receive")
                .unwrap();
            app_entity.update(cx, |app, cx| {
                app.accept_predictive_item(rec_idx, window, cx);
            });
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
                "Please receive this"
            );
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).cursor(),
                "Please receive".len()
            );
        }

        // 4. Plain Arrow Up only pulls from history when the prompt is BLANK (Insert mode / Vim OFF);
        //    once non-blank, arrows move inside the prompt instead of cycling history (Ctrl+Up/Down still cycles).
        app_entity.update(cx, |app, cx| {
            app.prompt.history = vec![
                "First historical prompt".into(),
                "Second historical prompt".into(),
            ];
            app.prompt.history_cursor = None;
            app.set_prompt_text_at_end("".into(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        // Down from blank does nothing (only Up starts history recall)
        window.press("down", cx);
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).value().as_ref(), "");
        assert!(app_entity.read(cx).prompt.history_cursor.is_none());

        // Blank prompt + Up recalls most recent prompt
        window.press("up", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Second historical prompt"
        );
        // Prompt is now non-blank: plain Up/Down MUST NOT hijack to older history!
        assert!(!app_entity.read(cx).can_arrow_navigate_history(cx));
        window.press("up", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Second historical prompt"
        );
        window.press("down", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Second historical prompt"
        );

        // Explicit Ctrl+Up / Ctrl+Down still cycles through full history
        window.press("ctrl-up", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "First historical prompt"
        );
        window.press("ctrl-down", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Second historical prompt"
        );
        window.press("ctrl-down", cx);
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).value().as_ref(), "");
        assert!(app_entity.read(cx).prompt.history_cursor.is_none());

        // 5. Vim Normal mode: arrows NEVER pull from history (even when blank!) and perform
        //    crisp single-step Vim motions without Editor double-move/flicker!
        app_entity.update(cx, |app, cx| {
            app.prompt.vim_enabled = true;
            app.prompt.vim.mode = VimMode::Normal;
            app.prompt.history_cursor = None;
            app.set_prompt_text_at_end("".into(), true, window, cx);
            app.sync_vim_cursor(cx);
        });
        window.render_frame(cx);
        assert!(!app_entity.read(cx).can_arrow_navigate_history(cx));
        window.press("up", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "",
            "Vim Normal Up on blank prompt must never pull from history"
        );
        window.press("down", cx);
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).value().as_ref(), "");

        // Multi-line prompt in Vim Normal mode: Up/Down/Left/Right move cleanly by 1 step (no double-move!)
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("line one\nline two".into(), 9, true, window, cx);
            app.prompt.vim.mode = VimMode::Normal;
            app.sync_vim_cursor(cx);
        });
        window.render_frame(cx);
        window.press("right", cx);
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).selected_range().start, 10);
        window.press("left", cx);
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).selected_range().start, 9);
        window.press("up", cx);
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).selected_range().start, 0);
        window.press("down", cx);
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).selected_range().start, 9);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "line one\nline two"
        );
    })
    .unwrap();
    cx.update(|cx| {
        assert!(app_entity.read(cx).prompt.history_cursor.is_none());
    });

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn unified_searchable_pickers_and_global_search_keyboard_nav(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_pickers_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let alpha = store
        .create_session("Alpha", DEFAULT_OLLAMA_URL, "gemma4:26b")
        .unwrap();
    let beta = store
        .create_session("Beta", DEFAULT_OLLAMA_URL, "gemma4:26b")
        .unwrap();
    let moss = store
        .create_session("MOSS", DEFAULT_OLLAMA_URL, "gemma4:26b")
        .unwrap();
    store
        .append_turn(&alpha.id, "user", "aurora over alpine lake", "", "")
        .unwrap();
    store
        .append_turn(&beta.id, "user", "aurora neon city skyline", "", "")
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
        let view = cx.new(|cx| {
            let mut app = JinraiApp::new(
                rt.clone(),
                cfg.clone(),
                Some(cfg_path.clone()),
                store,
                false,
                window,
                cx,
            );
            app.llm.models = vec![
                OllamaModelInfo {
                    name: "gemma4:26b".into(),
                    size_bytes: 0,
                    parameter_size: None,
                    quantization_level: None,
                    is_cloud: false,
                    supports_thinking: None,
                    supports_vision: None,
                },
                OllamaModelInfo {
                    name: "qwen3:32b".into(),
                    size_bytes: 0,
                    parameter_size: None,
                    quantization_level: None,
                    is_cloud: false,
                    supports_thinking: None,
                    supports_vision: None,
                },
                OllamaModelInfo {
                    name: "llama3.3:70b".into(),
                    size_bytes: 0,
                    parameter_size: None,
                    quantization_level: None,
                    is_cloud: false,
                    supports_thinking: None,
                    supports_vision: None,
                },
            ];
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.select_session(alpha.id.clone(), window, cx);
            app.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        });
        window.render_frame(cx);
    })
    .unwrap();

    // 1. Alt+S opens Session picker immediately, steals focus, and ↑/↓ navigate Sessions
    // WITHOUT leaking into blank-prompt history cycling!
    let start_idx = cx
        .update_window(window_handle.into(), |_, window, cx| {
            window.press("alt-s", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).overlays.active_picker, Some(PickerKind::Session));
            assert!(window.find("jinrai-picker-popup").visible());
            let start_idx = app_entity.read(cx).overlays.picker_selected_idx;
            window.press("down", cx);
            assert_eq!(
                app_entity.read(cx).overlays.picker_selected_idx,
                (start_idx + 1) % 3
            );
            window.press("up", cx);
            assert_eq!(app_entity.read(cx).overlays.picker_selected_idx, start_idx);
            assert!(
                app_entity.read(cx).prompt.input.read(cx).value().is_empty(),
                "Up/Down in Session picker must never leak into blank-prompt history!"
            );
            assert!(app_entity.read(cx).prompt.history_cursor.is_none());
            // Type filter into Session picker (focus belongs exclusively to picker_search_input!)
            window.input("mo", cx);
            start_idx
        })
        .unwrap();
    let _ = start_idx;

    // After the keystroke event flushes effects, picker_filtered is narrowed to ["MOSS"] and Prompt is untouched.
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.picker_filtered,
            vec![SharedString::from("MOSS")]
        );
        assert!(app_entity.read(cx).prompt.input.read(cx).value().is_empty());
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, None);
        assert_eq!(app_entity.read(cx).active_session_id, moss.id);
        window.input("hi", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "hi",
            "Confirming Session picker must return focus straight to Prompt!"
        );

        // 2. Esc cancels Alt+S without switching session and returns focus to Prompt
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end(String::new(), false, window, cx);
        });
        window.render_frame(cx);
        window.press("alt-s", cx);
        window.render_frame(cx);
        window.press("down", cx);
        window.press("escape", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, None);
        assert_eq!(app_entity.read(cx).active_session_id, moss.id);
        window.input("ok", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "ok"
        );

        // 3. Alt+M opens Model picker & filters live
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end(String::new(), false, window, cx);
        });
        window.render_frame(cx);
        window.press("alt-m", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, Some(PickerKind::Model));
        window.input("qwen", cx);
    })
    .unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.picker_filtered,
            vec![SharedString::from("qwen3:32b")]
        );
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, None);
        assert_eq!(app_entity.read(cx).llm.selected_model, "qwen3:32b");
        window.input("go", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "go"
        );

        // 4. ComfyUI modal searchable picker: Esc closes ONLY picker (modal stays open); Enter saves choice
        window.press("alt-g", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.modal_open);
        window.click("comfy-auth-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::ComfyAuthMode)
        );
        window.press("escape", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, None);
        assert!(
            app_entity.read(cx).comfy.modal_open,
            "First Esc inside a ComfyUI modal picker should keep the ComfyUI modal open!"
        );
        window.click("comfy-auth-select", cx);
        window.render_frame(cx);
        window.input("Bearer", cx);
    })
    .unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, None);
        assert!(app_entity.read(cx).comfy.modal_open);
        assert_eq!(
            app_entity.read(cx).config.comfyui.auth_mode,
            ComfyAuthMode::Bearer
        );
        // Second Esc closes ComfyUI modal and returns focus to Prompt
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).comfy.modal_open);

        // 5. Global Search (Ctrl+Shift+F): type query
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end(String::new(), false, window, cx);
        });
        window.render_frame(cx);
        window.press("ctrl-shift-f", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).results.global_search_open);
        window.input("aurora", cx);
    })
    .unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).results.global_search_hits.len(), 2);
        assert_eq!(app_entity.read(cx).results.global_search_selected_idx, 0);
        window.press("down", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).results.global_search_selected_idx, 1);
        let target_sid = app_entity.read(cx).results.global_search_hits[1].session_id.clone();
        assert!(target_sid == alpha.id || target_sid == beta.id);
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).results.global_search_open);
        assert_eq!(app_entity.read(cx).active_session_id, target_sid);
        window.input("done", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "done"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn ctrl_space_dictionary_prefix_completion_and_robustness(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_dict_pred_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    let has_dict = app_entity.read_with(cx, |app, _| {
        app.prompt.spell_checker
            .lock()
            .map(|c| c.has_dictionary())
            .unwrap_or(false)
    });
    if !has_dict {
        let _ = std::fs::remove_dir_all(&tmp_dir);
        return;
    }

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Real Ctrl+Space on "This is a wonderfu" -> picks up "wonderful" from full Hunspell dict!
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("This is a wonderfu".into(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("ctrl-space", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.predictive_popup_open);
        assert!(window.find("jinrai-predictive-popup").visible());
        assert_eq!(
            app_entity.read(cx).prompt.predictive_items[0].label,
            "wonderful"
        );
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).prompt.predictive_popup_open);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "This is a wonderful"
        );

        // 2. Leading punctuation + Title Case: "What a (Wonderfu" -> Ctrl+Space -> "What a (Wonderful"
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("What a (Wonderfu".into(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("ctrl-space", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.predictive_popup_open);
        assert_eq!(
            app_entity.read(cx).prompt.predictive_items[0].label,
            "Wonderful"
        );
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "What a (Wonderful"
        );

        // 3. Fish inline ghost text on "wonderfu" + Right arrow completes "wonderful" directly!
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("wonderfu".into(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("right", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "wonderful"
        );

        // 4. Mid-sentence completion & even with red-underline spellcheck toggled OFF
        app_entity.update(cx, |app, cx| {
            app.prompt.spell_enabled = false;
            app.set_prompt_text_at("A wonderfu day".into(), "A wonderfu".len(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("ctrl-space", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.predictive_popup_open);
        assert_eq!(
            app_entity.read(cx).prompt.predictive_items[0].label,
            "wonderful"
        );
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "A wonderful day"
        );
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).cursor(),
            "A wonderful".len()
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn vim_ex_command_bar_steals_focus_executes_on_enter_and_restores_focus(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_vim_ex_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            let mut app =
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx);
            app.prompt.vim_enabled = true;
            app.prompt.vim.mode = VimMode::Normal;
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("foo and foo".into(), 0, true, window, cx);
        });
        window.render_frame(cx);

        // 1. Pressing `:` in Vim Normal mode opens `vim-cmd-input` and steals focus out of prompt textarea!
        window.input(":", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Command);
        assert!(
            gpui_kit::Focusable::focus_handle(
                app_entity.read(cx).prompt.vim_cmd_input.read(cx),
                cx
            )
            .is_focused(window),
            "Vim `:` command input must steal focus!"
        );
        assert!(
            !gpui_kit::Focusable::focus_handle(
                app_entity.read(cx).prompt.input.read(cx),
                cx
            )
            .is_focused(window),
            "Prompt textarea must NOT keep focus during Vim `:` command mode!"
        );
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "foo and foo"
        );

        // 2. Typing `%s/foo/bar/g` + Enter executes the Ex substitution with zero newline leak and refocuses Prompt!
        window.input("%s/foo/bar/g", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.vim_cmd_input.read(cx).value().as_ref(),
            "%s/foo/bar/g"
        );
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "foo and foo"
        );
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Normal);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "bar and bar"
        );
        assert!(
            gpui_kit::Focusable::focus_handle(
                app_entity.read(cx).prompt.input.read(cx),
                cx
            )
            .is_focused(window)
        );

        // 3. `:q` + Enter clears prompt and returns focus to Prompt
        window.input(":", cx);
        window.render_frame(cx);
        window.input("q", cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Normal);
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).value().as_ref(), "");

        // 4. Backspace inside `:` edits the Ex command, and Backspace on empty `:` exits back to Normal!
        window.input(":", cx);
        window.render_frame(cx);
        window.input("x", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim_cmd_input.read(cx).value().as_ref(), "x");
        window.press("backspace", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Command);
        assert_eq!(app_entity.read(cx).prompt.vim_cmd_input.read(cx).value().as_ref(), "");
        window.press("backspace", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Normal);
        assert!(
            gpui_kit::Focusable::focus_handle(
                app_entity.read(cx).prompt.input.read(cx),
                cx
            )
            .is_focused(window)
        );

        // 5. `Esc` cancels `:` command mode and restores focus so `i` + typing works immediately!
        window.input(":", cx);
        window.render_frame(cx);
        window.input("help", cx);
        window.press("escape", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Normal);
        assert!(app_entity.read(cx).overlays.help_modal.is_none());
        window.input("i", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Insert);
        window.input("hello", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "hello"
        );

        // 6. Ctrl+Shift+V also pastes cleanly inside Prompt Editor (terminal muscle memory)
        cx.write_to_clipboard(ClipboardItem::new_string(" world".into()));
        window.press("ctrl-shift-v", cx);
        window.render_frame(cx);

        // 7. Vim `:` Ex Tab autocomplete & docked command header priming (`:edit-i` + Tab -> `:edit-image`,
        //    `:edit` + Tab cycles `edit-file` <-> `edit-image`, `:create-i` + Tab + Enter primes `/create-image`!)
        window.press("escape", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Normal);

        // `:edit-i` + Tab completes straight to `edit-image`
        window.input(":", cx);
        window.render_frame(cx);
        window.input("edit-i", cx);
        window.render_frame(cx);
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.vim_cmd_input.read(cx).value().as_ref(),
            "edit-image"
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // `:edit` + Tab cycles `edit-file` -> `edit-image` and Shift+Tab cycles back to `edit-file`
        window.input(":", cx);
        window.render_frame(cx);
        window.input("edit", cx);
        window.render_frame(cx);
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.vim_cmd_input.read(cx).value().as_ref(),
            "edit-file"
        );
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.vim_cmd_input.read(cx).value().as_ref(),
            "edit-image"
        );
        window.press("shift-tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.vim_cmd_input.read(cx).value().as_ref(),
            "edit-file"
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // `:create-i` + Tab + Enter primes docked `/create-image` header without wiping existing prompt draft!
        let draft_before = app_entity.read(cx).prompt.input.read(cx).value().to_string();
        window.input(":", cx);
        window.render_frame(cx);
        window.input("create-i", cx);
        window.render_frame(cx);
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.vim_cmd_input.read(cx).value().as_ref(),
            "create-image"
        );
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-armed-function-bar").visible());
        {
            let app = app_entity.read(cx);
            let act = app
                .prompt
                .armed_action
                .as_ref()
                .expect(":create-image must prime docked /create-image header");
            assert_eq!(act.cmd, "/create-image");
            assert!(act.focused_slot.is_some());
            assert_eq!(
                app.prompt.input.read(cx).value().as_ref(),
                draft_before,
                "Priming a command via Vim :ex must preserve existing prompt draft"
            );
        }
        // Pressing Enter on the primed bar drops into Prompt in Vim Insert mode!
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Insert);
        assert!(
            gpui_kit::Focusable::focus_handle(
                app_entity.read(cx).prompt.input.read(cx),
                cx
            )
            .is_focused(window)
        );
        // Clean up primed bar
        app_entity.update(cx, |app, _| {
            app.prompt.armed_action = None;
        });
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "hello world"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn unified_4_rule_shortcuts_and_vim_linux_ergonomics(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-unified-keys-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    std::fs::write(ws_dir.join("notes.md"), "# Notes\nBody text").unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");

    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Alpha", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    let _s2 = store
        .create_session("Beta", DEFAULT_OLLAMA_URL, "qwen3:latest")
        .unwrap();
    store
        .append_turn(&s1.id, "user", "Draft an image prompt", "", "")
        .unwrap();
    store
        .append_turn(
            &s1.id,
            "assistant",
            "Here is a prompt:\n```prompt\nglowing lightning over dark mountains\n```",
            "",
            "gemma4:latest",
        )
        .unwrap();
    store.push_prompt_history(&s1.id, "first history prompt").unwrap();
    store.push_prompt_history(&s1.id, "second history prompt").unwrap();
    store
        .update_session_workspace(&s1.id, Some(&ws_dir.to_string_lossy()), true, Some("notes.md"))
        .unwrap();
    store.touch_session_accessed(&s1.id).unwrap();

    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(
                rt.clone(),
                cfg,
                Some(cfg_path.clone()),
                store,
                false,
                window,
                cx,
            )
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Ctrl+B toggles sidebar; Ctrl+Shift+R toggles Rich view; Ctrl+Shift+L toggles theme
        assert!(app_entity.read(cx).layout.sidebar_open);
        window.press("ctrl-b", cx);
        assert!(!app_entity.read(cx).layout.sidebar_open);
        window.press("ctrl-b", cx);
        assert!(app_entity.read(cx).layout.sidebar_open);

        assert!(app_entity.read(cx).results.markdown_formatted);
        window.press("ctrl-shift-r", cx);
        assert!(!app_entity.read(cx).results.markdown_formatted);
        window.press("ctrl-shift-r", cx);
        assert!(app_entity.read(cx).results.markdown_formatted);

        let was_dark = app_entity.read(cx).layout.dark_mode;
        window.press("ctrl-shift-l", cx);
        assert_eq!(app_entity.read(cx).layout.dark_mode, !was_dark);

        // 2. Ctrl+P opens Workspace file switcher; Ctrl+J / Ctrl+K navigate; Ctrl+[ closes!
        window.press("ctrl-p", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, Some(PickerKind::WorkspaceDoc));
        window.press("ctrl-[", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, None);

        // 3. Alt+S picker navigated via Ctrl+J / Ctrl+K
        window.press("alt-s", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, Some(PickerKind::Session));
        let idx0 = app_entity.read(cx).overlays.picker_selected_idx;
        window.press("ctrl-j", cx);
        assert_ne!(app_entity.read(cx).overlays.picker_selected_idx, idx0);
        window.press("ctrl-k", cx);
        assert_eq!(app_entity.read(cx).overlays.picker_selected_idx, idx0);
        window.press("ctrl-[", cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, None);

        // 4. Alt+E edits active Workspace file; Ctrl+Shift+E edits last user entry
        window.press("alt-e", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.editing_file.as_deref(), Some("notes.md"));
        window.press("ctrl-l", cx); // discard file edit
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.editing_file.is_none());

        window.press("ctrl-shift-e", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.editing_turn.is_some());
        window.press("ctrl-[", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.editing_turn.is_none());

        // 5. Smart Ctrl+Shift+C (copies selection when selected, else latest card) + Ctrl+Shift+Y (always yanks latest card)
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("alpha beta gamma".to_string(), true, window, cx);
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_selections(vec![(6..10, false)], cx); // "beta"
            });
        });
        window.press("ctrl-shift-c", cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()),
            Some("beta".to_string())
        );
        // Ctrl+Shift+Y ALWAYS yanks latest prompt card even with a selection!
        window.press("ctrl-shift-y", cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()),
            Some("glowing lightning over dark mountains".to_string())
        );
        // With collapsed cursor (no selection), Ctrl+Shift+C also copies latest prompt card
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_selections(vec![(0..0, false)], cx);
            });
        });
        cx.write_to_clipboard(ClipboardItem::new_string("stale".to_string()));
        window.press("ctrl-shift-c", cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()),
            Some("glowing lightning over dark mountains".to_string())
        );

        // 6. Ctrl+W deletes previous word; Ctrl+U deletes to start of line
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("line one\nalpha beta gamma".to_string(), true, window, cx);
        });
        window.press("ctrl-w", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "line one\nalpha beta "
        );
        window.press("ctrl-u", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "line one\n"
        );

        // 7. Context-aware Ctrl+R: Vim Normal = Redo; Insert = Reverse History; Ctrl+[ leaves Insert!
        app_entity.update(cx, |app, cx| {
            app.prompt.vim_enabled = true;
            app.prompt.vim.mode = VimMode::Insert;
            app.prompt.vim_undo_stack.clear();
            app.prompt.vim_redo_stack.clear();
            app.set_prompt_text_at_end("hello world".to_string(), true, window, cx);
            app.prompt.vim_redo_stack.push(("hello redone world".to_string(), 18));
        });
        // In Insert mode, Ctrl+R opens Reverse Prompt History
        window.press("ctrl-r", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.history_popup_open);
        window.press("ctrl-[", cx);
        assert!(!app_entity.read(cx).prompt.history_popup_open);
        // Ctrl+[ in Vim Insert leaves Insert -> Normal!
        window.press("ctrl-[", cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Normal);
        // In Vim Normal mode, Ctrl+R performs Redo!
        window.press("ctrl-r", cx);
        assert!(!app_entity.read(cx).prompt.history_popup_open);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "hello redone world"
        );

        // 8. Esc stops active generation when no popup is open
        let cancel_flag = Arc::new(AtomicBool::new(false));
        app_entity.update(cx, |app, cx| {
            app.llm.busy = true;
            app.llm.cancel_flag = Some(cancel_flag.clone());
            cx.notify();
        });
        window.press("escape", cx);
        assert!(
            cancel_flag.load(Ordering::Relaxed),
            "Esc when busy with no popups open must trigger stop_generation"
        );
        assert_eq!(app_entity.read(cx).status_text.as_ref(), "Stopping generation…");

        // 9. ComfyUI live progress bar appears in status bar with proportional fill and hides on finish
        assert!(window.try_find("comfy-progress-bar").is_none());
        app_entity.update(cx, |app, cx| {
            let p = ComfyProgress {
                workflow: "moss-turbo".to_string(),
                batch_index: 1,
                batch_total: 1,
                stage: "KSampler".to_string(),
                step: Some(10),
                max_steps: Some(20),
                elapsed_secs: 4,
            };
            app.status_text = SharedString::from(p.format_status());
            app.comfy.progress = Some(p);
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("comfy-progress-bar").visible());
        let fill_w: f32 = window.find("comfy-progress-fill").bounds().size.width.into();
        assert!(
            (fill_w - 55.0).abs() <= 2.0,
            "Expected 50% fill (~55px of 110px), got {fill_w}px"
        );
        assert_eq!(
            app_entity.read(cx).status_text.as_ref(),
            "ComfyUI (moss-turbo): KSampler — step 10/20 (50%) • 4s"
        );

        app_entity.update(cx, |app, cx| {
            app.comfy.progress = None;
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.try_find("comfy-progress-bar").is_none());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn lexicon_popover_lookup_register_lenses_and_in_place_replacement(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-lexicon-ui-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    std::fs::write(
        ws_dir.join("glossary.md"),
        "- **Bright**: The cliffside beacon above Storm Harbor.\n",
    )
    .unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let lex_path = tmp_dir.join("lexicon.db");

    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Novel", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .update_session_workspace(&s1.id, Some(&ws_dir.to_string_lossy()), false, None)
        .unwrap();

    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(
                rt.clone(),
                cfg,
                Some(cfg_path.clone()),
                store,
                false,
                window,
                cx,
            )
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        // Point lexicon at nonexistent temp path first -> shows Core & Full install buttons
        app_entity.update(cx, |app, cx| {
            app.lexicon.db_path = lex_path.clone();
            app.lexicon.store = None;
            app.set_prompt_text_at("The Bright lantern glowed.".to_string(), 7, true, window, cx);
        });
        window.press("alt-l", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-lexicon-popup").visible());
        assert!(window.find("lexicon-install-core-btn").visible());
        assert!(window.find("lexicon-install-full-btn").visible());
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).lexicon.open);

        // Seed a real SQLite lexicon DB (WordNet + Moby + Wiktionary)
        {
            let mut lstore = LexiconStore::create_fresh(&lex_path).unwrap();
            let wn_xml = r#"<LexicalResource><Lexicon id="oewn">
              <LexicalEntry id="e1"><Lemma writtenForm="bright" partOfSpeech="a"/><Sense id="s1" synset="syn1"/></LexicalEntry>
              <LexicalEntry id="e2"><Lemma writtenForm="luminous" partOfSpeech="a"/><Sense id="s2" synset="syn1"/></LexicalEntry>
              <Synset id="syn1" partOfSpeech="a"><Definition>emitting abundant light</Definition></Synset>
            </Lexicon></LexicalResource>"#;
            lstore.import_oewn_reader(wn_xml.as_bytes()).unwrap();
            lstore.import_moby_reader(b"bright,radiant,gleaming\n".as_slice()).unwrap();
            let wk = concat!(
                r#"{"word":"bright","pos":"adj","sounds":[{"ipa":"/bɹaɪt/","tags":["US"]}],"etymology_text":"From Old English beorht.","senses":[{"glosses":["Full of light."],"tags":["literary"],"synonyms":[{"word":"lit","tags":["slang"]}]}]}"#,
                "\n"
            );
            lstore.import_kaikki_reader(wk.as_bytes()).unwrap();
            lstore.create_indexes().unwrap();
            lstore.set_meta("pack", "full").unwrap();
        }

        // Opening Alt+L on an empty prompt when DB IS installed must NOT show Install buttons!
        app_entity.update(cx, |app, cx| {
            app.lexicon.store = None;
            app.set_prompt_text_at(String::new(), 0, true, window, cx);
        });
        window.press("alt-l", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-lexicon-popup").visible());
        assert!(window.try_find("lexicon-install-core-btn").is_none());
        assert!(app_entity.read(cx).lexicon.store.is_some());
        window.press("escape", cx);
        window.render_frame(cx);

        // Restore word and open Lexicon via Alt+L on "Bright"
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("The Bright lantern glowed.".to_string(), 7, true, window, cx);
        });
        window.press("alt-l", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-lexicon-popup").visible());
        assert_eq!(app_entity.read(cx).lexicon.register, LexiconRegister::Prose);
        assert_eq!(
            app_entity.read(cx).lexicon.entry.as_ref().and_then(|e| e.glossary_note.as_deref()),
            Some("The cliffside beacon above Storm Harbor.")
        );
        // In Prose mode, slang "lit" is tucked aside (not in main candidates)
        assert!(!app_entity.read(cx).lexicon.candidates.iter().any(|s| s.word == "lit"));

        // Background Alt+W must NOT open Workspace modal behind open Lexicon!
        window.press("alt-w", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).workspace.panel_open);

        // Press Alt+R (macOS ⌘⌥R) -> Ideation mode surfaces slang "lit" (frees Ctrl+Tab globally!)
        let lex_reg_key = if cfg!(target_os = "macos") {
            "cmd-alt-r"
        } else {
            "alt-r"
        };
        window.press(lex_reg_key, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).lexicon.register, LexiconRegister::Ideation);
        assert!(app_entity.read(cx).lexicon.candidates.iter().any(|s| s.word == "lit"));

        // Ctrl+E toggles Full Def & Etymology and back; plain Tab now steps Lexicon controls!
        window.press("ctrl-e", cx);
        assert!(app_entity.read(cx).lexicon.tab_full_def);
        window.press("ctrl-e", cx);
        assert!(!app_entity.read(cx).lexicon.tab_full_def);

        // Tab steps through Lexicon focus stops (trapped inside Lexicon!) and Space activates them
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.kbd_focus,
            Some(KbdFocusTarget::LexiconRegisterCycle)
        );
        window.press("space", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).lexicon.register,
            LexiconRegister::Literary
        );
        // Step back to LexiconSearch via Shift+Tab so Enter replaces candidate cleanly
        window.press("shift-tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.kbd_focus,
            Some(KbdFocusTarget::LexiconSearch)
        );

        // Index 0 = originating headword ("bright"); Ctrl+J steps to synonyms (`1` = first, `2` = second)!
        let first_word = app_entity.read(cx).lexicon.candidates[0].word.clone();
        let second_word = app_entity.read(cx).lexicon.candidates[1].word.clone();
        assert_ne!(first_word, second_word);
        assert_eq!(app_entity.read(cx).lexicon.selected_idx, 0);
        window.press("ctrl-j", cx);
        assert_eq!(app_entity.read(cx).lexicon.selected_idx, 1);
        window.press("ctrl-j", cx);
        assert_eq!(app_entity.read(cx).lexicon.selected_idx, 2);
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).lexicon.open);
        let expected = format!("The {} lantern glowed.", match_word_case("Bright", &second_word));
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            expected.as_str()
        );

        // When lexicon is not installed and a TLS cert error occurs, popover surfaces both
        // Retry and Force Install (Ignore TLS Cert) override buttons cleanly!
        app_entity.update(cx, |app, cx| {
            app.lexicon.store = None;
            app.lexicon.db_path = tmp_dir.join("missing-lexicon.db");
            app.lexicon.install_error = Some(
                "error sending request: invalid peer certificate: UnknownIssuer".to_string(),
            );
            app.lexicon.open = true;
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-lexicon-install-error").visible());
        assert!(window.find("lexicon-install-retry-btn").visible());
        assert!(window.find("lexicon-install-insecure-btn").visible());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn lexicon_empty_search_arrow_nav_keeps_selected_row_visible_without_jumping(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-lexicon-scroll-nav-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let lex_path = tmp_dir.join("lexicon.db");

    // Seed a word ("clear") with 8 long definitions (fills viewport above synonyms!) and 26 synonyms
    {
        let mut lstore = LexiconStore::create_fresh(&lex_path).unwrap();
        let wk = concat!(
            r#"{"word":"clear","pos":"adj","sounds":[{"ipa":"/klɪəɹ/","tags":["US"]}],"etymology_text":"From Old French cler, from Latin clarus.","senses":["#,
            r#"{"glosses":["Readily apparent to the mind and easy to perceive without any ambiguity or haze whatsoever."]},"#,
            r#"{"glosses":["Free from cloudiness, mist, fog, smoke, or visual obstruction across the entire horizon."]},"#,
            r#"{"glosses":["Transparent and allowing light to pass cleanly through so distant objects appear sharp."]},"#,
            r#"{"glosses":["Easily heard and distinct in tone without background crackle or distortion."]}"#,
            r#"]}"#,
            "\n",
            r#"{"word":"clear","pos":"verb","senses":["#,
            r#"{"glosses":["Free of doubt, confusion, hesitation, or lingering uncertainty about next steps."]},"#,
            r#"{"glosses":["Unencumbered by debt, legal claim, obligation, or conflicting ownership."]},"#,
            r#"{"glosses":["Free of obstacles, debris, or traffic so passage remains wide open."]},"#,
            r#"{"glosses":["Net amount remaining after all deductions, fees, and expenses are subtracted."]}"#,
            r#"]}"#,
            "\n"
        );
        lstore.import_kaikki_reader(wk.as_bytes()).unwrap();
        let moby = "clear,lucid,pellucid,limpid,transparent,crystal,crystalline,plain,obvious,evident,apparent,manifest,distinct,unmistakable,sharp,crisp,vivid,bright,brightened,unclouded,cloudless,sunny,fair,pure,clean,open\n";
        lstore.import_moby_reader(moby.as_bytes()).unwrap();
        lstore.create_indexes().unwrap();
        lstore.set_meta("pack", "full").unwrap();
    }

    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&tmp_dir.join("jinrai.db")).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1400.), px(860.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.lexicon.db_path = lex_path.clone();
            app.lexicon.store = None;
            app.set_prompt_text_at(String::new(), 0, true, window, cx);
        });
        window.render_frame(cx);

        // 1. Open Lexicon empty, type "clear", press Enter twice -> inserts "clear" (NOT synonym 0!)
        window.press("alt-l", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).lexicon.open);
        assert!(app_entity.read(cx).lexicon_search_focused(window, cx));
        app_entity.update(cx, |app, cx| {
            app.lexicon
                .search_input
                .update(cx, |inp, cx| inp.set_value("clear", window, cx));
        });
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).active_lexicon_word().as_deref(),
            Some("clear")
        );
        assert_eq!(
            app_entity.read(cx).lexicon.selected_idx,
            0,
            "Initial selection must be the originating headword (index 0)"
        );
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).lexicon.open);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "clear",
            "Typing a word and hitting Enter twice must insert the originating word, not synonym 0!"
        );

        // Reopen empty, look up "clear" again to test arrow navigation across headword + 18 synonyms
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(String::new(), 0, true, window, cx);
        });
        window.press("alt-l", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.lexicon
                .search_input
                .update(cx, |inp, cx| inp.set_value("clear", window, cx));
        });
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).active_lexicon_word().as_deref(),
            Some("clear")
        );
        assert!(
            app_entity
                .read(cx)
                .lexicon
                .entry
                .as_ref()
                .is_some_and(|e| e.senses.len() >= 8),
            "Test fixture must include >= 8 long definitions so synonyms start below the fold"
        );
        assert!(app_entity.read(cx).lexicon.candidates.len() >= 20);

        let popup_bounds_initial = window.find("jinrai-lexicon-popup").bounds();
        let list_b = window.find("jinrai-lexicon-list").bounds();

        // 2. Press Down 18 times (`selected_idx` 1..=18 -> `lexicon-syn-0..=17`, crossing lazy hydration at 16!)
        //    and verify AFTER EVERY PRESS:
        //    - Popup card bounds never jump
        //    - Selected synonym row is 100% visible inside `jinrai-lexicon-list`
        //    - Scroll offset moves monotonically downward (never jumps back up!)
        let mut prev_scroll_down: f32 = 0.0;
        for step in 1..=18usize {
            window.press("down", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).lexicon.selected_idx, step);
            let popup_b = window.find("jinrai-lexicon-popup").bounds();
            assert_eq!(
                popup_b, popup_bounds_initial,
                "Lexicon popup must never jump position/size on Down step {step}"
            );
            let syn_idx = step - 1;
            let row_id = format!("lexicon-syn-{syn_idx}");
            let row_b = window.find(SharedString::from(row_id.clone())).bounds();
            let cur_off = app_entity.read(cx).lexicon.scroll.offset();
            let max_off = app_entity.read(cx).lexicon.scroll.max_offset();
            let child_ix = app_entity.read(cx).lexicon_scroll_child_index(step);
            let item_b = app_entity.read(cx).lexicon.scroll.bounds_for_item(child_ix);
            assert!(
                row_b.top() >= list_b.top() - px(1.0) && row_b.bottom() <= list_b.bottom() + px(1.0),
                "Selected row {row_id} ({row_b:?}) must be fully visible inside lexicon list ({list_b:?}) on Down step {step} (off={cur_off:?}, max={max_off:?}, child_ix={child_ix}, item_b={item_b:?})"
            );
            let cur_scroll_down = -f32::from(app_entity.read(cx).lexicon.scroll.offset().y);
            assert!(
                cur_scroll_down + 0.5 >= prev_scroll_down,
                "Scroll jumped backward on Down step {step}: prev={prev_scroll_down}, cur={cur_scroll_down}"
            );
            prev_scroll_down = cur_scroll_down;
        }

        // 3. Press Up 18 times back to row 0 (originating headword!) and verify every selected row
        //    stays 100% visible and scroll moves monotonically upward!
        let mut prev_scroll_up = prev_scroll_down;
        for step in (0..18usize).rev() {
            window.press("up", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).lexicon.selected_idx, step);
            let row_id = if step == 0 {
                "lexicon-hero-header".to_string()
            } else {
                format!("lexicon-syn-{}", step - 1)
            };
            let row_b = window.find(SharedString::from(row_id.clone())).bounds();
            assert!(
                row_b.top() >= list_b.top() - px(1.0) && row_b.bottom() <= list_b.bottom() + px(1.0),
                "Selected row {row_id} ({row_b:?}) must be fully visible inside lexicon list ({list_b:?}) on Up to {step}"
            );
            let cur_scroll_up = -f32::from(app_entity.read(cx).lexicon.scroll.offset().y);
            assert!(
                cur_scroll_up <= prev_scroll_up + 0.5,
                "Scroll jumped downward on Up to {step}: prev={prev_scroll_up}, cur={cur_scroll_up}"
            );
            prev_scroll_up = cur_scroll_up;
        }

        // 4. Expand full definitions (Ctrl+E) -> Down MUST still navigate to synonym 0 (`lexicon-syn-0`) & keep visible!
        window.press("ctrl-e", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).lexicon.tab_full_def);
        window.press("down", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).lexicon.selected_idx, 1);
        let row_b = window.find("lexicon-syn-0").bounds();
        assert!(
            row_b.top() >= list_b.top() - px(1.0) && row_b.bottom() <= list_b.bottom() + px(1.0),
            "Selected synonym must remain fully visible even when full definitions are expanded"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase24_quiet_grammar_toggle_modes_diagnostics_ctrl_space_and_commands(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-phase24-grammar-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");

    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(
                rt.clone(),
                cfg,
                Some(cfg_path.clone()),
                store,
                false,
                window,
                cx,
            )
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Quiet by default (grammar OFF, zero diagnostics)
        assert!(!app_entity.read(cx).prompt.grammar_enabled);
        assert_eq!(app_entity.read(cx).prompt.grammar_mode, GrammarMode::Standard);
        assert_eq!(app_entity.read(cx).prompt.grammar_dialect, GrammarDialect::American);

        // 2. Toggle ON via Alt+Shift+G shortcut -> catches both Hunspell misspellings AND Harper grammar
        //    as painted TextDecorations (wavy underlines) + native EditorState diagnostics!
        let sample = "This is an test of the the speling engine.";
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(sample.to_string(), sample.len(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        // Even with grammar OFF, spellcheck decoration underlines "speling" if a dict is loaded;
        // turning grammar ON via Alt+Shift+G adds amber grammar TextDecorations!
        window.press("alt-shift-g", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.grammar_enabled);
        assert!(
            app_entity.read(cx).prompt.grammar_issues.len() >= 2,
            "expected >=2 grammar issues, got {:?}",
            app_entity.read(cx).prompt.grammar_issues
        );
        let deco_count = app_entity.read(cx).prompt.last_underline_count;
        assert!(
            deco_count >= 2,
            "expected painted wavy TextDecorations for grammar/spell, got {deco_count}"
        );
        // Verify GPUI ACTUALLY paints both red spelling AND amber grammar wavy underlines together!
        let has_dict = app_entity
            .read(cx)
            .prompt
            .spell_checker
            .lock()
            .map(|c| c.has_dictionary())
            .unwrap_or(false);
        assert!(
            has_dict,
            "spellchecker must always have a dictionary via Hunspell or embedded curated FST"
        );
        let painted = window.painted_underlines();
        let warn_painted = painted
            .iter()
            .filter(|u| u.color == cx.theme().warning)
            .count();
        assert!(
            warn_painted >= 2,
            "expected >=2 painted amber grammar underlines alongside misspelling, got {warn_painted}"
        );
        let red_painted = painted
            .iter()
            .filter(|u| u.color == cx.theme().danger)
            .count();
        assert!(
            red_painted >= 1,
            "expected >=1 painted red spelling underline alongside grammar, got {red_painted}"
        );

        // Also verify macOS/Windows fallback (no Hunspell `.aff`/`.dic` on disk) paints real red underlines!
        app_entity.update(cx, |app, cx| {
            *app.prompt.spell_checker.lock().unwrap() =
                JinraiSpellChecker::from_parts(None, None);
            app.sync_editor_underlines(cx);
        });
        window.render_frame(cx);
        let fb_painted = window.painted_underlines();
        assert!(
            fb_painted.iter().any(|u| u.color == cx.theme().danger),
            "expected red spelling underlines even without system Hunspell files (macOS/Windows fallback)"
        );

        // Misspelled word inside a grammar clause (`He didnt went to school.`) must paint BOTH
        // red spelling (`didnt`) AND amber grammar (`went` -> `go`) simultaneously!
        let clause = "He didnt went to school.";
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(clause.to_string(), clause.len(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        let clause_painted = window.painted_underlines();
        assert!(
            clause_painted.iter().any(|u| u.color == cx.theme().danger),
            "expected red spelling underline for 'didnt'"
        );
        assert!(
            clause_painted.iter().any(|u| u.color == cx.theme().warning),
            "expected amber grammar underline for 'went' even when 'didnt' is misspelled"
        );

        // Alt+Shift+S toggles Spellcheck OFF (removes red underlines while keeping amber grammar!)
        window.press("alt-shift-s", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).prompt.spell_enabled);
        let spell_off_painted = window.painted_underlines();
        assert!(
            spell_off_painted
                .iter()
                .all(|u| u.color != cx.theme().danger),
            "expected Alt+Shift+S OFF to clear red spelling underlines"
        );
        // Alt+Shift+S toggles Spellcheck back ON (restores red underlines!)
        window.press("alt-shift-s", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.spell_enabled);
        let spell_on_painted = window.painted_underlines();
        assert!(
            spell_on_painted
                .iter()
                .any(|u| u.color == cx.theme().danger),
            "expected Alt+Shift+S ON to restore red spelling underlines"
        );

        // Alt+Shift+V toggles Vim mode ON / OFF directly
        let vim_before = app_entity.read(cx).prompt.vim_enabled;
        window.press("alt-shift-v", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim_enabled, !vim_before);
        window.press("alt-shift-v", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim_enabled, vim_before);

        // Restore sample for remaining test assertions
        app_entity.update(cx, |app, cx| {
            app.prompt.grammar_mode = GrammarMode::Standard;
            app.set_prompt_text_at(sample.to_string(), sample.len(), true, window, cx);
            app.run_grammar_check_now(false, cx);
        });
        window.render_frame(cx);
        let issue_count = app_entity.read(cx).prompt.grammar_issues.len();
        assert!(issue_count >= 2, "expected grammar issues, got {issue_count}");
        let diag_count = app_entity
            .read(cx)
            .prompt
            .input
            .read(cx)
            .diagnostics()
            .map(|d| d.len())
            .unwrap_or(0);
        assert_eq!(
            diag_count, 0,
            "native EditorState diagnostics must remain empty so in-flow DiagnosticPopover never shifts text"
        );
        assert!(window.find("prompt-grammar-pill").visible());

        // Alt+Shift+M cycles Grammar mode directly (Standard -> Strict -> Light -> Standard)
        window.press("alt-shift-m", cx);
        assert_eq!(app_entity.read(cx).prompt.grammar_mode, GrammarMode::Strict);
        window.press("alt-shift-m", cx);
        assert_eq!(app_entity.read(cx).prompt.grammar_mode, GrammarMode::Light);
        window.press("alt-shift-m", cx);
        assert_eq!(app_entity.read(cx).prompt.grammar_mode, GrammarMode::Standard);

        // 2b. Verify all popovers (History, Slash, AI Drawer) are resizable & AI Drawer / commands scroll past 8!
        app_entity.update(cx, |app, cx| {
            app.record_prompt_history_entry("earlier prompt entry");
            app.open_history_search(window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("history-resize-top").visible());
        assert!(window.find("history-resize-right").visible());
        window.press("escape", cx);
        window.render_frame(cx);

        app_entity.update(cx, |app, cx| app.toggle_ai_drawer(window, cx));
        app_entity.update(cx, |app, cx| {
            app.ai_drawer.input.update(cx, |inp, cx| {
                inp.set_value("/", window, cx);
                inp.focus(window, cx);
            });
            app.ai_drawer.slash_matches = filter_slash_commands("/");
            app.ai_drawer.slash_idx = 0;
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("modal-resize-ai-drawer-top").visible());
        assert!(window.find("modal-resize-ai-drawer-right").visible());
        for _ in 0..10 {
            window.press("down", cx);
        }
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).ai_drawer.slash_idx,
            10,
            "AI Drawer / menu must arrow smoothly past item 8"
        );
        window.press("escape", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(sample.to_string(), sample.len(), true, window, cx);
            app.run_grammar_check_now(false, cx);
        });

        // 3. Ctrl+Space on an underlined grammar span surfaces [grammar] fix at the top and applies it!
        let an_pos = sample.find("an test").unwrap() + 1;
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_selections(vec![(an_pos..an_pos, false)], cx);
            });
            app.open_floating_completions(window, cx);
        });
        window.render_frame(cx);
        let first_item = app_entity
            .read(cx)
            .prompt
            .predictive_items
            .first()
            .cloned()
            .expect("expected Ctrl+Space grammar suggestion");
        assert_eq!(first_item.source, SuggestionSource::Grammar);
        app_entity.update(cx, |app, cx| {
            app.accept_predictive_item(0, window, cx);
        });
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .value()
                .contains("a test"),
            "expected Ctrl+Space grammar fix to turn 'an test' into 'a test'"
        );

        // 4. Zen Mode mirrors the quiet Grammar toggle & pill cleanly
        app_entity.update(cx, |app, cx| app.toggle_zen_mode(window, cx));
        window.render_frame(cx);
        assert!(window.find("zen-grammar-btn").visible());
        assert!(window.find("zen-grammar-pill").visible());
        app_entity.update(cx, |app, cx| app.toggle_zen_mode(window, cx));
        window.render_frame(cx);

        // 5. /grammar light switches mode & persists; /grammar generates instant 0-tk report with deep links
        app_entity.update(cx, |app, cx| {
            app.doc.content = SharedString::from("This is an test for the the document report.");
            app.set_prompt_text_at("/grammar light".to_string(), 14, true, window, cx);
            app.send_prompt(window, cx);
        });
        assert_eq!(app_entity.read(cx).prompt.grammar_mode, GrammarMode::Light);

        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/grammar".to_string(), 8, true, window, cx);
            app.send_prompt(window, cx);
        });
        let report_md = app_entity
            .read(cx)
            .turns
            .last()
            .map(|t| t.content.clone())
            .unwrap_or_default();
        assert!(
            report_md.contains("Grammar Check") && report_md.contains("jinrai://grammar-ignore/"),
            "expected instant offline grammar report, got:\n{report_md}"
        );

        // 5b. Hovering over a grammar issue opens our truly floating `jinrai-grammar-hover-popover`
        //     with ZERO layout shift on the wrapped text block (never triggers gpui-component's
        //     in-flow DiagnosticPopover inside Editor's `h_flex().gap(gap_x)`).
        let wrapped_para = "This is an test of a long wrapped paragraph inside the prompt editor that spans multiple visual lines so any horizontal width squeeze would immediately reflow the trailing words at the bottom of the text block.";
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(wrapped_para.to_string(), wrapped_para.len(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .diagnostics()
                .map(|d| d.len())
                .unwrap_or(0),
            0,
            "native EditorState diagnostics must stay empty so gpui-component's in-flow DiagnosticPopover never shifts layout"
        );
        let issue_range = app_entity
            .read(cx)
            .prompt
            .grammar_issues
            .first()
            .expect("expected grammar issue on 'an test'")
            .byte_range
            .clone();
        let tail_start = wrapped_para.rfind("block.").unwrap();
        let tail_range = tail_start..wrapped_para.len();
        let wrap_before = window.find("jinrai-prompt-wrap").bounds();
        let (issue_bounds_before, tail_bounds_before) = {
            let ed = app_entity.read(cx).prompt.input.read(cx);
            (
                ed.range_to_bounds(&issue_range).expect("issue bounds"),
                ed.range_to_bounds(&tail_range).expect("tail bounds"),
            )
        };
        let hover_pt = point(
            issue_bounds_before.origin.x + issue_bounds_before.size.width / 2.0,
            issue_bounds_before.origin.y + issue_bounds_before.size.height / 2.0,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: hover_pt,
                pressed_button: None,
                modifiers: gpui_kit::Modifiers::none(),
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            window.try_find("jinrai-grammar-hover-popover").is_some(),
            "hovering over a grammar issue must show the floating jinrai-grammar-hover-popover"
        );
        let wrap_during = window.find("jinrai-prompt-wrap").bounds();
        let (issue_bounds_during, tail_bounds_during) = {
            let ed = app_entity.read(cx).prompt.input.read(cx);
            (
                ed.range_to_bounds(&issue_range).expect("issue bounds during"),
                ed.range_to_bounds(&tail_range).expect("tail bounds during"),
            )
        };
        assert_eq!(
            wrap_during, wrap_before,
            "prompt wrapper bounds must not shift when grammar hover popover opens"
        );
        assert_eq!(
            issue_bounds_during, issue_bounds_before,
            "grammar issue text bounds must not shift when hover popover opens"
        );
        assert_eq!(
            tail_bounds_during, tail_bounds_before,
            "trailing wrapped text must not reflow or shift when grammar hover popover opens"
        );
        // Moving pointer away dismisses hover popover with zero shift
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(12.), px(12.)),
                pressed_button: None,
                modifiers: gpui_kit::Modifiers::none(),
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            window.try_find("jinrai-grammar-hover-popover").is_none(),
            "moving mouse off the grammar issue must dismiss jinrai-grammar-hover-popover"
        );
        assert_eq!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .range_to_bounds(&tail_range),
            Some(tail_bounds_before),
            "trailing wrapped text must remain rock-steady after hover popover closes"
        );

        // 6. Toggle OFF clears diagnostics cleanly
        window.click("rail-grammar-btn", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).prompt.grammar_enabled);
        assert_eq!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .diagnostics()
                .map(|d| d.len())
                .unwrap_or(0),
            0
        );
    })
    .unwrap();

    // Reload config.toml to verify persistence of grammar_mode
    let reloaded = JinraiConfig::load_or_create(&cfg_path).unwrap();
    assert!(!reloaded.editor.grammar);
    assert_eq!(reloaded.editor.grammar_mode, "light");
    assert_eq!(reloaded.editor.grammar_dialect, "american");

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn prompt_stability_zero_layout_shift_across_vim_modes_ghosts_and_underlines(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gpui-prompt-stability-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.editor.vim_mode = true;
    cfg.editor.spellcheck = true;
    cfg.editor.grammar = true;
    cfg.save(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let _s1 = store
        .create_session("StabilityTest", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            let mut app = JinraiApp::new(
                rt.clone(),
                cfg,
                Some(cfg_path.clone()),
                store,
                false,
                window,
                cx,
            );
            app.prompt.history = vec!["photograph of a glowing lantern in rain".into()];
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let baseline_bounds = window.find("jinrai-prompt-wrap").bounds();

        // 1. Enter Insert mode -> zero layout shift on prompt wrap
        window.press("i", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Insert);
        assert_eq!(window.find("jinrai-prompt-wrap").bounds(), baseline_bounds);

        // 2. Typing a misspelled word mid-word ("speling") does NOT flash red underline while
        //    the cursor is still attached to the word being typed!
        window.input("speling", cx);
        window.render_frame(cx);
        assert_eq!(window.find("jinrai-prompt-wrap").bounds(), baseline_bounds);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window_handle.into(), |_, window, cx| {
        let baseline_bounds = window.find("jinrai-prompt-wrap").bounds();
        assert!(
            app_entity.read(cx).prompt.last_spell_ranges.is_empty(),
            "mid-word active typing must stay quiet and not flash red underlines"
        );

        // 3. Pressing Space finishes the word -> red underline appears cleanly, zero layout shift!
        window.input(" ", cx);
        window.render_frame(cx);
        assert_eq!(window.find("jinrai-prompt-wrap").bounds(), baseline_bounds);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window_handle.into(), |_, window, cx| {
        let baseline_bounds = window.find("jinrai-prompt-wrap").bounds();
        window.render_frame(cx);
        assert_eq!(window.find("jinrai-prompt-wrap").bounds(), baseline_bounds);
        assert!(
            !app_entity.read(cx).prompt.last_spell_ranges.is_empty(),
            "completed misspelled word should be underlined after Space"
        );

        // 4. Ghost prediction appears when typing prefix at end, then clears immediately when
        //    pressing Left arrow (never painting over existing text!), with zero layout shift!
        app_entity.update(cx, |app, cx| {
            app.replace_prompt_text_in_place("photo", 5, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.ghost_suggestion.is_some());
        assert_eq!(window.find("jinrai-prompt-wrap").bounds(), baseline_bounds);

        window.press("left", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window_handle.into(), |_, window, cx| {
        let baseline_bounds = window.find("jinrai-prompt-wrap").bounds();
        assert!(
            app_entity.read(cx).prompt.ghost_suggestion.is_none(),
            "moving cursor off end of buffer must clear ghost suggestion"
        );
        assert_eq!(window.find("jinrai-prompt-wrap").bounds(), baseline_bounds);

        // 5. Esc -> Normal mode, ':' -> Command mode, Esc -> Normal mode:
        //    `jinrai-vim-bar` stays constant height so `jinrai-prompt-wrap` has ZERO vertical shift!
        window.press("escape", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Normal);
        assert_eq!(window.find("jinrai-prompt-wrap").bounds(), baseline_bounds);

        window.press(":", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Command);
        assert_eq!(window.find("jinrai-prompt-wrap").bounds(), baseline_bounds);

        window.press("escape", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Normal);
        assert_eq!(window.find("jinrai-prompt-wrap").bounds(), baseline_bounds);

        // 6. Surgical Vim edit (`x` + `u`) edits cleanly in place with zero layout shift!
        //    Cursor was at 4 after Left, then Esc into Normal stepped onto 't' (offset 3), so `x` -> "phoo".
        window.press("x", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).value().as_ref(), "phoo");
        assert_eq!(window.find("jinrai-prompt-wrap").bounds(), baseline_bounds);

        window.press("u", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).value().as_ref(), "photo");
        assert_eq!(window.find("jinrai-prompt-wrap").bounds(), baseline_bounds);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase30b_editorial_consistency_confusables_echo_analytics_and_autocorrect(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_editorial_craft_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    // Seed a workspace file establishing "gray" as the project spelling majority
    std::fs::write(
        ws_dir.join("chapter1.md"),
        "The gray clouds gathered over the gray harbor and gray cliffs.",
    )
    .unwrap();
    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.editor.grammar = true;
    cfg.editor.grammar_mode = "standard".to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let sess = store
        .create_session("Craft", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    let _ = store.update_session_workspace(&sess.id, Some(&ws_dir.to_string_lossy()), true, None);

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Auto-Correct is opt-in (OFF by default): typing "teh " does NOT mutate
        assert!(!app_entity.read(cx).prompt.autocorrect_enabled);
        window.input("teh ", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "teh "
        );

        // 2. Turn Safe Auto-Correct ON via the Prompt vertical rail button (`rail-autocorrect-btn`)
        //    -> typing "teh " auto-fixes to "the ", and a single Backspace immediately reverts!
        assert!(window.find("rail-autocorrect-btn").visible());
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(String::new(), 0, true, window, cx);
        });
        window.click("rail-autocorrect-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.autocorrect_enabled);

        window.input("teh ", cx);
        window.render_frame(cx);
        let ed_r = app_entity.read(cx).prompt.input.read(cx);
        let cur_dbg = ed_r.cursor();
        let sel_dbg = ed_r.selected_range();
        let val_dbg = ed_r.value().to_string();
        let status_dbg = app_entity.read(cx).status_text.clone();
        let last_ac_dbg = app_entity.read(cx).prompt.last_autocorrect.clone();
        assert_eq!(
            val_dbg.as_str(),
            "the ",
            "Opt-in Safe Auto-Correct must fix unambiguous 'teh ' -> 'the ' (cur={cur_dbg}, sel={sel_dbg:?}, status={status_dbg:?}, last_ac={last_ac_dbg:?})"
        );

        // Immediate Backspace undoes auto-correct cleanly back to "teh "
        window.press("backspace", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "teh ",
            "Immediate Backspace must revert auto-correct without deleting the word"
        );
        // Second Backspace now deletes normally (removes trailing space)
        window.press("backspace", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "teh"
        );
        // Undone autocorrect must NOT have been recorded as a learned typo pair
        assert!(
            app_entity
                .read(cx)
                .store
                .preferred_typo_correction("teh")
                .unwrap()
                .is_none()
        );

        // Double-cap fix ("THis " -> "This ")
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(String::new(), 0, true, window, cx);
        });
        window.render_frame(cx);
        window.input("THis ", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "This "
        );

        // 3. #2 Consistency (against workspace majority "gray"), #4 Confusable ("heard form"),
        //    and #7 Inline Echo ("crimson" repeated within 40 words) all surface as real inline issues!
        let draft = "A crimson lantern swung softly above the grey harbor while a crimson banner heard form the captain.";
        app_entity.update(cx, |app, cx| {
            app.set_autocorrect(false, cx);
            app.set_prompt_text_at(draft.to_string(), draft.len(), true, window, cx);
            app.run_grammar_check_now(false, cx);
        });
        window.render_frame(cx);

        let issues = app_entity.read(cx).prompt.grammar_issues.clone();
        assert!(
            issues.iter().any(|i| i.rule_name == RULE_STYLE_CONSISTENCY
                && i.suggestions.first().map(|s| s.replacement.as_str()) == Some("gray")),
            "Expected workspace consistency issue grey->gray, got: {issues:?}"
        );
        assert!(
            issues.iter().any(|i| i.rule_name == RULE_CONFUSABLE_WORD
                && i.suggestions.first().map(|s| s.replacement.as_str()) == Some("from")),
            "Expected confusable issue form->from, got: {issues:?}"
        );
        let echo_issue = issues
            .iter()
            .find(|i| i.rule_name == RULE_WORD_ECHO)
            .expect("Expected inline WordEcho issue for repeated 'crimson'");

        // Ctrl+Space on the echoed word offers "Open in Lexicon for Synonyms (Alt+L)"!
        let echo_pos = echo_issue.byte_range.start + 1;
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(draft.to_string(), echo_pos, true, window, cx);
        });
        window.render_frame(cx);
        window.press("ctrl-space", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .prompt
                .predictive_items
                .iter()
                .any(|it| it.full_text == "__JINRAI_LEXICON__"),
            "Ctrl+Space on a WordEcho must offer direct Lexicon synonym jump"
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // 4. #14 Local Voice Analytics: accepting a fix records personal typo pair & promotes it
        //    to #1 in spelling suggestions, and /radar surfaces the Voice Fingerprint section!
        app_entity.update(cx, |app, cx| {
            app.record_accepted_typo_pair("teh", "the");
            app.record_accepted_typo_pair("teh", "the");
            app.record_accepted_typo_pair("teh", "the");
            let _ = app.store.record_voice_sample(
                "I just really think this draft is very clear. Really sharp.",
            );
            app.ignore_grammar_rule(RULE_WORD_ECHO, cx);
        });
        window.render_frame(cx);

        let snap = app_entity
            .read(cx)
            .store
            .load_writing_voice_snapshot()
            .unwrap();
        let md = format_voice_analytics_markdown(&snap);
        assert!(md.contains("auto-learned"), "md={md}");
        assert!(md.contains("WordEcho"), "md={md}");
        assert!(md.contains("`really` (2)"), "md={md}");
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn lexicon_reverse_lookup_fts5_drill_in_back_and_insert(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_rev_lex_ui_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");
    let lex_path = tmp_dir.join("lexicon.db");

    // Seed real offline lexicon DB with WordNet senses + FTS5 reverse index
    {
        let mut lstore = LexiconStore::create_fresh(&lex_path).unwrap();
        let wn_xml = r#"<LexicalResource>
<Lexicon id="oewn">
<LexicalEntry id="e1">
  <Lemma writtenForm="croak" partOfSpeech="n"/>
  <Sense id="s1" synset="syn1"/>
</LexicalEntry>
<LexicalEntry id="e2">
  <Lemma writtenForm="ribbit" partOfSpeech="n"/>
  <Sense id="s2" synset="syn2"/>
</LexicalEntry>
<LexicalEntry id="e3">
  <Lemma writtenForm="ice cream" partOfSpeech="n"/>
  <Sense id="s3" synset="syn3"/>
</LexicalEntry>
<Synset id="syn1" partOfSpeech="n">
  <Definition>a harsh hoarse utterance made by a frog</Definition>
</Synset>
<Synset id="syn2" partOfSpeech="n">
  <Definition>the characteristic sound made by a frog</Definition>
</Synset>
<Synset id="syn3" partOfSpeech="n">
  <Definition>frozen dessert containing cream and sugar</Definition>
</Synset>
</Lexicon>
</LexicalResource>"#;
        let imported = lstore.import_oewn_reader(wn_xml.as_bytes()).unwrap();
        assert_eq!(imported, 3);
        lstore.create_indexes().unwrap();
        lstore.set_meta("pack", "core").unwrap();
    }

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    store
        .create_session("ReverseTest", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.lexicon.db_path = lex_path.clone();
            app.lexicon.store = None;
            app.set_prompt_text_at("The pond echoed with a ".to_string(), 23, true, window, cx);
        });
        window.render_frame(cx);

        // 1. Open Lexicon via real Alt+L, type a tip-of-the-tongue description, and press Enter
        window.press("alt-l", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-lexicon-popup").visible());

        window.input("the sound a frog makes", cx);
        window.press("enter", cx);
        window.render_frame(cx);

        // Tier 1 Offline Reverse Lookup renders header, AI Reverse button, and matched rows
        assert!(window.find("lexicon-reverse-header").visible());
        assert!(window.find("lexicon-ai-reverse-btn").visible());
        assert!(window.find("lexicon-reverse-row-0").visible());
        let hit_words: Vec<String> = app_entity
            .read(cx)
            .lexicon
            .reverse_hits
            .iter()
            .map(|h| h.word.clone())
            .collect();
        assert!(
            hit_words.iter().any(|w| w == "croak") && hit_words.iter().any(|w| w == "ribbit"),
            "Expected croak and ribbit in reverse hits, got {hit_words:?}"
        );
        // Negative invariant: typing & navigating inside Lexicon must NOT mutate Prompt text
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "The pond echoed with a "
        );

        // 1b. Pressing real Alt+Enter inside Lexicon triggers Smart Lookup (never ComfyUI render!)
        //     and leaves underlying Prompt text untouched.
        window.press("alt-enter", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).lexicon.ai_busy
                || app_entity
                    .read(cx)
                    .status_text
                    .to_ascii_lowercase()
                    .contains("smart lookup"),
            "Alt+Enter inside Lexicon must invoke Smart Lookup, status={}",
            app_entity.read(cx).status_text
        );
        assert!(
            !app_entity.read(cx).comfy.busy,
            "Alt+Enter inside Lexicon must NOT trigger ComfyUI SendDirectComfy"
        );
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "The pond echoed with a "
        );

        // 2. Real Down/Up navigation moves selection across reverse hits without leaking to Prompt
        assert_eq!(app_entity.read(cx).lexicon.selected_idx, 0);
        window.press("down", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).lexicon.selected_idx, 1);
        window.press("up", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).lexicon.selected_idx, 0);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "The pond echoed with a "
        );

        // 3. Clicking `Define →` drills into full Definitions & Synonyms; `← Back` restores Reverse Lookup
        let first_word = hit_words[0].clone();
        window.click("lexicon-reverse-inspect-0", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).lexicon.reverse_query.is_none());
        assert_eq!(
            app_entity
                .read(cx)
                .lexicon
                .entry
                .as_ref()
                .map(|e| e.word.as_str()),
            Some(first_word.as_str())
        );
        assert!(window.find("lexicon-back-link").visible());

        window.click("lexicon-back-link", cx);
        window.render_frame(cx);
        assert!(window.find("lexicon-reverse-header").visible());
        assert!(window.find("lexicon-reverse-row-0").visible());

        // 4. Genuine multi-word dictionary headword ("ice cream") still opens normal entry (not reverse)
        app_entity.update(cx, |app, cx| {
            app.lookup_lexicon_word_scratch("ice cream".to_string(), true, window, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).lexicon.reverse_query.is_none());
        assert_eq!(
            app_entity
                .read(cx)
                .lexicon
                .entry
                .as_ref()
                .map(|e| e.word.as_str()),
            Some("ice cream")
        );
        window.click("lexicon-back-link", cx);
        window.render_frame(cx);
        assert!(window.find("lexicon-reverse-row-0").visible());

        // 5. Pressing real Enter inserts the selected reverse hit directly into the Prompt & closes Lexicon
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).lexicon.open);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            format!("The pond echoed with a {first_word}")
        );

        // 6. Unified spellcheck bridge: words served by Lexicon (like "ribbit", missing from
        //    system Hunspell en_US-large.dic) MUST NOT show red misspellings in the Prompt!
        {
            let sc = app_entity.read(cx).prompt.spell_checker.lock().unwrap();
            assert!(
                sc.is_word_correct("ribbit"),
                "Lexicon-backed word 'ribbit' must pass unified spellcheck"
            );
            assert!(
                sc.check_text("The pond echoed with a ribbit.").is_empty(),
                "Prompt containing 'ribbit' must have zero spelling underlines"
            );
            assert!(
                !sc.is_word_correct("teh"),
                "Real typo 'teh' must remain flagged"
            );
        }
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn all_llm_and_comfy_dropdowns_isolate_mouse_scroll_and_keyboard_from_results_bar(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_dropdown_iso_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    store
        .create_session("DropdownIso", DEFAULT_OLLAMA_URL, "gemma4:26b")
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    let click_at = |window: &mut Window, pos: Point<Pixels>, cx: &mut App| {
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                position: pos,
                modifiers: gpui_kit::Modifiers::default(),
                button: MouseButton::Left,
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                position: pos,
                modifiers: gpui_kit::Modifiers::default(),
                button: MouseButton::Left,
                click_count: 1,
            }),
            cx,
        );
    };

    cx.update_window(window_handle.into(), |_, window, cx| {
            // Seed models, prompt text, and long scrollable Results content
            app_entity.update(cx, |app, cx| {
                app.llm.models = vec![
                    OllamaModelInfo {
                        name: "gemma4:26b".to_string(),
                        size_bytes: 0,
                        parameter_size: Some("26B".to_string()),
                        quantization_level: None,
                        is_cloud: false,
                        supports_thinking: None,
                        supports_vision: None,
                    },
                    OllamaModelInfo {
                        name: "qwen3.6:35b".to_string(),
                        size_bytes: 0,
                        parameter_size: Some("35B".to_string()),
                        quantization_level: None,
                        is_cloud: false,
                        supports_thinking: None,
                        supports_vision: None,
                    },
                    OllamaModelInfo {
                        name: "llama3.2:latest".to_string(),
                        size_bytes: 0,
                        parameter_size: Some("3B".to_string()),
                        quantization_level: None,
                        is_cloud: false,
                        supports_thinking: None,
                        supports_vision: None,
                    },
                ];
                app.llm.selected_model = "gemma4:26b".to_string();
                app.set_prompt_text_at_end(
                    "Keep this prompt untouched".to_string(),
                    true,
                    window,
                    cx,
                );
                let sid = app.active_session_id.clone();
                let mut big = String::new();
                for i in 0..80 {
                    big.push_str(&format!("Paragraph {i}: long scrollable results body line.\n\n"));
                }
                let _ = app
                    .store
                    .append_turn(&sid, "user", "test prompt", "", "");
                let _ = app
                    .store
                    .append_turn(&sid, "assistant", &big, "", "");
                app.turns = app.store.list_turns(&sid).unwrap_or_default();
                app.sync_results_views(Some(window), cx);
                cx.notify();
            });
            window.render_frame(cx);

            let rich_center = window.find("toggle-markdown-label").bounds().center();
            let brief_center = window.find("toggle-brief-label").bounds().center();
            let images_center = window.find("toggle-images-label").bounds().center();

            let k_rich = if cfg!(target_os = "macos") { "cmd-shift-r" } else { "ctrl-shift-r" };
            let k_brief = if cfg!(target_os = "macos") { "cmd-shift-h" } else { "ctrl-shift-h" };
            let k_clear = if cfg!(target_os = "macos") { "cmd-l" } else { "ctrl-l" };
            let k_bar_swap = if cfg!(target_os = "macos") { "cmd-alt-x" } else { "alt-x" };
            let k_expand = if cfg!(target_os = "macos") { "cmd-alt-f" } else { "alt-f" };

            let md_init = app_entity.read(cx).results.markdown_formatted;
            let brief_init = app_entity.read(cx).results.brief_mode;
            let images_init = app_entity.read(cx).results.images_enabled;

            // --- 1. LLM Bar `gpui_kit::Select` (`ctx-select`) ---
            let ctx_trigger_center = window.find("ctx-select").bounds().center();
            click_at(window, ctx_trigger_center, cx);
            window.render_frame(cx);
            assert!(
                gpui_kit::base::GlobalState::is_in_deferred_context(cx),
                "opening ctx-select must register deferred Select context"
            );
            assert!(
                window.find("jinrai-select-backdrop").visible(),
                "opening ctx-select must mount priority-99 jinrai-select-backdrop"
            );

            // Keyboard negative invariants while ctx-select is open: Results bar & Prompt shortcuts MUST NOT fire!
            window.press(k_rich, cx);
            window.press(k_brief, cx);
            window.press(k_clear, cx);
            window.press(k_expand, cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).results.markdown_formatted, md_init);
            assert_eq!(app_entity.read(cx).results.brief_mode, brief_init);
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
                "Keep this prompt untouched"
            );
            assert!(app_entity.read(cx).layout.maximized_pane.is_none());

            // Scroll negative invariant while ctx-select is open: scrolling over Results must NOT scroll Results!
            let scroll_before = app_entity.read(cx).results.scroll.offset();
            let results_mid = window.find("jinrai-results-header").bounds().bottom() + px(80.);
            window.dispatch_event(
                gpui_kit::PlatformInput::Scroll(ScrollEvent {
                    position: point(rich_center.x, results_mid),
                    delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(240.))),
                    modifiers: gpui_kit::Modifiers::default(),
                    touch_phase: gpui_kit::TouchPhase::Moved,
                    ..ScrollEvent::default()
                }),
                cx,
            );
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).results.scroll.offset(),
                scroll_before,
                "scroll while ctx-select is open must not scroll Results behind it"
            );

            // Click directly on Results bar `Rich` toggle behind open ctx-select:
            // MUST close ctx-select AND MUST NOT toggle Rich!
            click_at(window, rich_center, cx);
            window.render_frame(cx);
            assert!(
                !gpui_kit::base::GlobalState::is_in_deferred_context(cx),
                "clicking outside ctx-select must close it"
            );
            assert_eq!(
                app_entity.read(cx).results.markdown_formatted,
                md_init,
                "clicking Results bar Rich switch while ctx-select was open MUST NOT toggle Rich!"
            );

            // --- 2. LLM Bar `PickerKind::Model` (`model-select`) ---
            window.click("model-select", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).overlays.active_picker,
                Some(PickerKind::Model)
            );
            assert!(window.find("jinrai-picker-backdrop").visible());
            assert!(window.find("jinrai-picker-popup").visible());

            // Keyboard negative invariants while Model picker is open
            window.press(k_rich, cx);
            window.press(k_brief, cx);
            window.press(k_clear, cx);
            window.press("ctrl-w", cx);
            window.press(k_expand, cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).results.markdown_formatted, md_init);
            assert_eq!(app_entity.read(cx).results.brief_mode, brief_init);
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
                "Keep this prompt untouched"
            );
            assert!(app_entity.read(cx).layout.maximized_pane.is_none());

            // Click directly on Results bar `Rich` toggle behind open Model picker:
            // MUST close picker AND MUST NOT toggle Rich!
            click_at(window, rich_center, cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).overlays.active_picker.is_none());
            assert_eq!(
                app_entity.read(cx).results.markdown_formatted,
                md_init,
                "clicking Results bar Rich switch while Model picker was open MUST NOT toggle Rich!"
            );

            // --- 3. Comfy Bar `gpui_kit::Select` (`comfy-bar-mp-select`) & `PickerKind::ComfyWorkflow` ---
            window.press(k_bar_swap, cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::Comfy);

            let mp_center = window.find("comfy-bar-mp-select").bounds().center();
            click_at(window, mp_center, cx);
            window.render_frame(cx);
            assert!(
                gpui_kit::base::GlobalState::is_in_deferred_context(cx),
                "opening comfy-bar-mp-select must register deferred Select context"
            );
            assert!(window.find("jinrai-select-backdrop").visible());

            // Clicking Results bar `Brief` behind open Comfy MP dropdown MUST only close dropdown
            click_at(window, brief_center, cx);
            window.render_frame(cx);
            assert!(!gpui_kit::base::GlobalState::is_in_deferred_context(cx));
            assert_eq!(
                app_entity.read(cx).results.brief_mode,
                brief_init,
                "clicking Results bar Brief switch while Comfy MP dropdown was open MUST NOT toggle Brief!"
            );

            // Open Comfy Workflow picker (`PickerKind::ComfyWorkflow`) & click Results bar `Images`
            window.click("comfy-wf-select", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).overlays.active_picker,
                Some(PickerKind::ComfyWorkflow)
            );
            window.press(k_brief, cx);
            click_at(window, images_center, cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).overlays.active_picker.is_none());
            assert_eq!(app_entity.read(cx).results.brief_mode, brief_init);
            assert_eq!(
                app_entity.read(cx).results.images_enabled,
                images_init,
                "clicking Results bar Images switch while Comfy Workflow picker was open MUST NOT toggle Images!"
            );
        })
        .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn breadcrumb_dropdowns_isolate_all_mouse_scroll_hover_and_click_from_document_panel(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_crumb_iso_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // 1. Scrollable CSV table
    let mut csv = String::from("item,revenue,notes\n");
    for i in 1..=60 {
        csv.push_str(&format!("Row {i},{},Note for row {i}\n", i * 100));
    }
    std::fs::write(ws_dir.join("budget.csv"), &csv).unwrap();

    // 2. Scrollable YAML structured doc
    let mut yaml = String::from("assumptions:\n");
    for i in 1..=60 {
        yaml.push_str(&format!("  metric_{i}: {}\n", i * 10));
    }
    std::fs::write(ws_dir.join("assumptions.yaml"), &yaml).unwrap();

    // 3. Scrollable Markdown doc (<3.5KB so TextView parses synchronously) with REAL working jinrai:// links!
    let mut md = String::from("# Overview\n\n");
    for i in 1..=18 {
        md.push_str(&format!(
            "## Section {i}\n\n[Open Providers {i}](jinrai://open-providers/llm) — [Open Providers {i}B](jinrai://open-providers/llm)\n\n"
        ));
    }
    std::fs::write(ws_dir.join("plan.md"), &md).unwrap();

    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    store
        .create_session("CrumbIso", DEFAULT_OLLAMA_URL, "gemma4:26b")
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    // Realistic human click: MouseMove -> MouseDown -> frame renders -> MouseUp!
    let human_click_at = |window: &mut Window, pos: Point<Pixels>, cx: &mut App| {
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: pos,
                pressed_button: None,
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                position: pos,
                modifiers: gpui_kit::Modifiers::default(),
                button: MouseButton::Left,
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                position: pos,
                modifiers: gpui_kit::Modifiers::default(),
                button: MouseButton::Left,
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
    };

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            let ws_str = ws_dir.to_string_lossy().to_string();
            app.workspace
                .dir_input
                .update(cx, |st, cx| st.set_value(ws_str, window, cx));
            app.attach_workspace_from_input(window, cx);
            app.open_workspace_doc("budget.csv", Some(window), cx);
            app.layout.doc_col_open = true;
            cx.notify();
        });
        window.render_frame(cx);

        // Verify CSV table cell is visible AND confirm scroll actually works when NO dropdown is open
        let cell_bounds = window.find("doc-tbl-c-0-0").bounds();
        assert!(cell_bounds.size.width > px(0.), "table cell must be visible");
        assert!(app_entity.read(cx).doc.active_table_selected_cell.is_none());
        window.dispatch_event(
            gpui_kit::PlatformInput::Scroll(ScrollEvent {
                position: cell_bounds.center(),
                delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-240.))),
                modifiers: gpui_kit::Modifiers::default(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                ..ScrollEvent::default()
            }),
            cx,
        );
        window.render_frame(cx);
        let scrolled_once = app_entity.read(cx).doc.table_scroll.offset();
        assert!(
            scrolled_once.y != px(0.),
            "sanity check: table MUST scroll when no dropdown is open (offset={:?})",
            scrolled_once
        );

        // Open Document Breadcrumb dropdown (`ws-doc-select`)
        let doc_crumb_pos = window.find("ws-doc-select").bounds().center();
        human_click_at(window, doc_crumb_pos, cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::WorkspaceDoc),
            "clicking ws-doc-select must open WorkspaceDoc breadcrumb picker"
        );
        let backdrop_bounds = window.find("jinrai-picker-backdrop").bounds();
        let popup_bounds = window.find("jinrai-picker-popup").bounds();
        assert!(
            backdrop_bounds.size.width >= px(1200.) && backdrop_bounds.size.height >= px(800.),
            "picker backdrop must cover full window, got {:?}",
            backdrop_bounds
        );

        // 1. Scroll directly over open popup AND over document cell behind it -> MUST NOT scroll table!
        let tbl_scroll_before = app_entity.read(cx).doc.table_scroll.offset();
        for &dy in &[-240.0_f32, 240.0_f32] {
            window.dispatch_event(
                gpui_kit::PlatformInput::Scroll(ScrollEvent {
                    position: popup_bounds.center(),
                    delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(dy))),
                    modifiers: gpui_kit::Modifiers::default(),
                    touch_phase: gpui_kit::TouchPhase::Moved,
                    ..ScrollEvent::default()
                }),
                cx,
            );
            window.dispatch_event(
                gpui_kit::PlatformInput::Scroll(ScrollEvent {
                    position: cell_bounds.center(),
                    delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(dy))),
                    modifiers: gpui_kit::Modifiers::default(),
                    touch_phase: gpui_kit::TouchPhase::Moved,
                    ..ScrollEvent::default()
                }),
                cx,
            );
        }
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc.table_scroll.offset(),
            tbl_scroll_before,
            "scrolling while breadcrumb dropdown is open must NOT scroll table behind it"
        );

        // 2. Click directly on table cell behind open breadcrumb dropdown -> MUST only close dropdown, NOT select cell!
        human_click_at(window, cell_bounds.center(), cx);
        assert!(app_entity.read(cx).overlays.active_picker.is_none());
        assert!(
            app_entity.read(cx).doc.active_table_selected_cell.is_none(),
            "clicking table cell behind breadcrumb dropdown must NOT select cell!"
        );

        // 3. Double-click on table cell behind open breadcrumb dropdown -> MUST NOT select OR yank into prompt!
        human_click_at(window, doc_crumb_pos, cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::WorkspaceDoc)
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                position: cell_bounds.center(),
                modifiers: gpui_kit::Modifiers::default(),
                button: MouseButton::Left,
                click_count: 2,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                position: cell_bounds.center(),
                modifiers: gpui_kit::Modifiers::default(),
                button: MouseButton::Left,
                click_count: 2,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.active_picker.is_none());
        assert!(
            app_entity.read(cx).doc.active_table_selected_cell.is_none(),
            "double-clicking behind breadcrumb dropdown must NOT select cell"
        );
        assert!(
            app_entity.read(cx).workspace.editing_file.is_none(),
            "double-clicking behind breadcrumb dropdown must NOT yank document into prompt!"
        );

        // 4. Switch to Markdown document (`plan.md`) with clickable links everywhere.
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("plan.md", Some(window), cx);
            cx.notify();
        });
        window.render_frame(cx);
        let md_crumb_pos = window.find("md-section-select").bounds().center();
        let doc_surface_bounds = window.find("jinrai-doc-text-surface").bounds();

        // SANITY CHECK: find an exact pixel on `plan.md` where a real click opens Providers modal!
        let mut live_link_pos: Option<Point<Pixels>> = None;
        for dy in (40..360).step_by(12) {
            let p = point(
                doc_surface_bounds.origin.x + px(55.),
                doc_surface_bounds.origin.y + px(dy as f32),
            );
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                    position: p,
                    pressed_button: None,
                    modifiers: gpui_kit::Modifiers::default(),
                }),
                cx,
            );
            window.render_frame(cx);
            human_click_at(window, p, cx);
            if app_entity.read(cx).comfy.modal_open {
                live_link_pos = Some(p);
                app_entity.update(cx, |app, cx| {
                    app.comfy.modal_open = false;
                    cx.notify();
                });
                window.render_frame(cx);
                break;
            }
        }
        let live_link_pos = live_link_pos.expect("sanity check: clicking a Markdown link in plan.md must open Providers modal");

        // Now open `md-section-select` and click on THAT EXACT live_link_pos!
        human_click_at(window, md_crumb_pos, cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::MarkdownLevel(0))
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: live_link_pos,
                pressed_button: None,
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.render_frame(cx);
        human_click_at(window, live_link_pos, cx);
        assert!(
            !app_entity.read(cx).comfy.modal_open,
            "LEAK! Clicking outside md-section-select directly on a Markdown link fired MouseUp link click behind it!"
        );

        // Now open `md-section-select`, hover & click a picker row (`picker-hit-0`) directly over `plan.md` links!
        human_click_at(window, md_crumb_pos, cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::MarkdownLevel(0))
        );
        // Find any picker-hit row that overlaps a live link y-coordinate!
        let mut clicked_row = false;
        for idx in 0..8 {
            if let Some(h) = window.try_find(format!("picker-hit-{idx}"))
                && h.visible()
            {
                let p = h.bounds().center();
                window.dispatch_event(
                    gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                        position: p,
                        pressed_button: None,
                        modifiers: gpui_kit::Modifiers::default(),
                    }),
                    cx,
                );
                window.render_frame(cx);
                human_click_at(window, p, cx);
                clicked_row = true;
                assert!(
                    !app_entity.read(cx).comfy.modal_open,
                    "LEAK! Clicking picker-hit-{idx} at {:?} fired MouseUp on Markdown link behind it!",
                    p
                );
                // Re-open for next row check (re-read live trigger position after crumb updates)
                let cur_md_crumb_pos = window.find("md-section-select").bounds().center();
                human_click_at(window, cur_md_crumb_pos, cx);
            }
        }
        assert!(clicked_row);
        // Close via Esc (after clicking inside picker search input) and verify pointer shield is NOT left stuck!
        let search_pos = window.find("picker-search-input").bounds().center();
        human_click_at(window, search_pos, cx);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.active_picker.is_none());
        assert!(
            !app_entity.read(cx).overlays.swallow_pointer_until_up,
            "closing picker via Esc after clicking search input must NOT leave pointer shield stuck"
        );
        // Return to full-doc view so `live_link_pos` aligns with the original full-doc link coordinate
        if let Some(show_all) = window.try_find("md-show-all-btn")
            && show_all.visible()
        {
            human_click_at(window, show_all.bounds().center(), cx);
        }

        // 5. Open a `gpui_kit::Select` (`ctx-select`) and click outside directly on `live_link_pos`
        //    (shifted below the open Select menu if it overlaps `ctx-select` horizontally) with
        //    realistic MouseMove -> MouseDown -> render_frame -> MouseUp: MUST close Select AND
        //    MUST NOT fire the Markdown link behind it!
        let ctx_pos = window.find("ctx-select").bounds().center();
        human_click_at(window, ctx_pos, cx);
        assert!(gpui_kit::base::GlobalState::is_in_deferred_context(cx));
        // If `ctx-select` opens over `live_link_pos`, click at `live_link_pos` first to verify
        // interacting inside the open Select menu never fires the Markdown link behind it, then
        // click an outside Markdown link position (y = doc_surface_bounds.bottom() - 80) or
        // directly on `live_link_pos` if outside.
        let outside_link_pos = if (live_link_pos.x - ctx_pos.x).abs() < px(140.)
            && live_link_pos.y < px(360.)
        {
            point(live_link_pos.x, px(520.))
        } else {
            live_link_pos
        };
        human_click_at(window, outside_link_pos, cx);
        assert!(
            !gpui_kit::base::GlobalState::is_in_deferred_context(cx),
            "clicking outside ctx-select at {:?} (ctx_pos={:?}) must close Select",
            outside_link_pos,
            ctx_pos
        );
        assert!(
            !app_entity.read(cx).overlays.swallow_pointer_until_up,
            "pointer shield must disarm immediately on MouseUp"
        );
        assert!(
            !app_entity.read(cx).comfy.modal_open,
            "clicking outside gpui_kit::Select directly on a Markdown link MUST NOT fire MouseUp link click behind it!"
        );

        // Confirm normal clicking STILL works once dropdown + pointer shield are closed!
        human_click_at(window, live_link_pos, cx);
        assert!(
            app_entity.read(cx).comfy.modal_open,
            "subsequent normal click on Markdown link after dropdown closed must work normally"
        );
        app_entity.update(cx, |app, cx| {
            app.comfy.modal_open = false;
            cx.notify();
        });
        window.render_frame(cx);

        // 6. Switch to YAML structured doc (`assumptions.yaml`) and test `structured-path-select`
        //    breadcrumb dropdown: scroll isolation (with sanity check) + click isolation!
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("assumptions.yaml", Some(window), cx);
            cx.notify();
        });
        window.render_frame(cx);
        let yaml_crumb_pos = window.find("structured-path-select").bounds().center();
        let yaml_scroll_target = point(
            doc_surface_bounds.center().x,
            doc_surface_bounds.center().y,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::Scroll(ScrollEvent {
                position: yaml_scroll_target,
                delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-240.))),
                modifiers: gpui_kit::Modifiers::default(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                ..ScrollEvent::default()
            }),
            cx,
        );
        window.render_frame(cx);
        let yaml_scrolled = app_entity.read(cx).doc.structured_scroll.offset();
        assert!(
            yaml_scrolled.y != px(0.),
            "sanity check: YAML structured doc must scroll when no dropdown is open"
        );

        human_click_at(window, yaml_crumb_pos, cx);
        assert!(
            matches!(
                app_entity.read(cx).overlays.active_picker,
                Some(PickerKind::StructuredLevel(_))
            ),
            "clicking YAML breadcrumb dropdown must open a scoped StructuredLevel picker"
        );
        let yaml_scroll_before = app_entity.read(cx).doc.structured_scroll.offset();
        let yaml_popup_center = window.find("jinrai-picker-popup").bounds().center();
        for &dy in &[-240.0_f32, 240.0_f32] {
            window.dispatch_event(
                gpui_kit::PlatformInput::Scroll(ScrollEvent {
                    position: yaml_popup_center,
                    delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(dy))),
                    modifiers: gpui_kit::Modifiers::default(),
                    touch_phase: gpui_kit::TouchPhase::Moved,
                    ..ScrollEvent::default()
                }),
                cx,
            );
            window.dispatch_event(
                gpui_kit::PlatformInput::Scroll(ScrollEvent {
                    position: yaml_scroll_target,
                    delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(dy))),
                    modifiers: gpui_kit::Modifiers::default(),
                    touch_phase: gpui_kit::TouchPhase::Moved,
                    ..ScrollEvent::default()
                }),
                cx,
            );
        }
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc.structured_scroll.offset(),
            yaml_scroll_before,
            "scrolling while YAML structured-path breadcrumb dropdown is open must NOT scroll YAML behind it"
        );
        human_click_at(window, yaml_scroll_target, cx);
        assert!(app_entity.read(cx).overlays.active_picker.is_none());
        assert!(app_entity.read(cx).workspace.editing_file.is_none());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase_1_1a_scoped_dict_project_typos_triage_bar_and_preflight_real_input(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_p11a_ui_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // Seed workspace with Story-Bible characters & live style-guide.md
    std::fs::write(
        ws_dir.join("characters.md"),
        "# Cast\n\n- **Kaelith**: Airship navigator\n",
    )
    .unwrap();
    std::fs::write(
        ws_dir.join("style-guide.md"),
        "# Style Guide\n\nPOV: Third-person\n\n## Avoid\n- suddenly\n",
    )
    .unwrap();

    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    store
        .create_session("Phase11A", DEFAULT_OLLAMA_URL, "gemma4:26b")
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            let ws_str = ws_dir.to_string_lossy().to_string();
            app.workspace
                .dir_input
                .update(cx, |st, cx| st.set_value(ws_str, window, cx));
            app.attach_workspace_from_input(window, cx);
            app.prompt.spell_enabled = true;
            app.prompt.grammar_enabled = true;
            app.prompt.grammar_mode = GrammarMode::Standard;
        });
        window.render_frame(cx);

        // Verify Kaelith is auto-harvested and style-guide.md rules loaded
        {
            let app = app_entity.read(cx);
            assert!(
                app.prompt.style_guide_rules.is_some(),
                "style-guide.md must be parsed on workspace attach"
            );
            let sc = app.prompt.spell_checker.lock().unwrap();
            assert!(
                sc.is_word_correct("Kaelith"),
                "Kaelith from characters.md must be accepted"
            );
        }

        // Seed a prompt with: Project Typo (Kaelit), Clarity bloat (utilize), Style-Guide (suddenly),
        // Undefined acronym (ZQX), and a fresh invented word (zorblax)
        let draft = "Kaelit will suddenly utilize ZQX near zorblax.";
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(draft.to_string(), 0, true, window, cx);
            app.run_grammar_check_now(false, cx);
        });
        window.render_frame(cx);

        let prompt_x_before = window.find("jinrai-prompt-wrap").bounds().origin.x;

        // 1. Real F8 keypress opens & FOCUSES compact Triage Walk Bar (Option A) on "Kaelit" -> "Kaelith"
        window.press("f8", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.triage_open);
        assert!(
            app_entity.read(cx).prompt.triage_focused,
            "Option A: F8 must focus Triage Walk Bar immediately so single-key triage works hands-free"
        );
        assert!(window.find("jinrai-triage-bar").visible());
        assert!(window.find("jinrai-triage-focus-pill").visible());
        assert_eq!(
            window.find("jinrai-prompt-wrap").bounds().origin.x,
            prompt_x_before,
            "Opening Triage Walk Bar must cause 0px horizontal CLS on Prompt editor"
        );
        let sel = app_entity.read(cx).prompt.input.read(cx).selected_range();
        assert_eq!(&draft[sel.start..sel.end], "Kaelit");

        // Hands-free single-key `1` (no mouse click!) applies Project Typo fix & stays in Triage Mode!
        window.press("1", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .value()
                .starts_with("Kaelith "),
            "Pressing '1' in focused Triage Mode must replace 'Kaelit' with 'Kaelith'"
        );
        assert!(
            app_entity.read(cx).prompt.triage_focused,
            "Triage Mode must remain focused after applying fix while more issues exist"
        );

        // 2. Step hands-free via real `n` key until we land on "zorblax" (Spelling), then press real `d` to save to .jinrai/dictionary.txt
        let mut found_zorblax = false;
        for _ in 0..8 {
            if let Some((_, _, cur)) = app_entity.read(cx).current_triage_issue(cx)
                && cur.word.eq_ignore_ascii_case("zorblax")
            {
                found_zorblax = true;
                break;
            }
            window.press("n", cx);
            window.render_frame(cx);
        }
        assert!(found_zorblax, "expected to reach spelling issue 'zorblax' via 'n' key in Triage Mode");

        window.press("d", cx);
        window.render_frame(cx);

        let ws_dict_path = ws_dir.join(".jinrai").join("dictionary.txt");
        assert!(
            ws_dict_path.exists(),
            "Pressing 'd' in focused Triage Mode must persist .jinrai/dictionary.txt"
        );
        assert!(
            std::fs::read_to_string(&ws_dict_path)
                .unwrap()
                .contains("zorblax"),
            "Expected 'zorblax' in workspace .jinrai/dictionary.txt"
        );

        // Pressing `e` exits Triage Mode cleanly and returns focus to Prompt editor so typing is NEVER stolen!
        window.press("e", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).prompt.triage_open);
        assert!(!app_entity.read(cx).prompt.triage_focused);
        assert!(window.try_find("jinrai-triage-bar").is_none());

        // Negative invariant: typing `d` after exiting Triage Mode MUST type into Prompt, NOT trigger triage!
        let before_type = app_entity.read(cx).prompt.input.read(cx).value().to_string();
        app_entity.update(cx, |app, cx| {
            let end = before_type.len();
            app.set_prompt_text_at(format!("{before_type} florbish"), end + 9, true, window, cx);
        });
        window.render_frame(cx);
        // Ctrl+Space on "florbish" MUST expose BOTH Project Dict and Session Ignore directly!
        window.press("ctrl-space", cx);
        window.render_frame(cx);
        let pred_items = app_entity.read(cx).prompt.predictive_items.clone();
        assert!(
            pred_items
                .iter()
                .any(|it| it.full_text == "__JINRAI_LEARN_WS__:florbish"),
            "Ctrl+Space must offer Add to Project Dict: {pred_items:?}"
        );
        assert!(
            pred_items
                .iter()
                .any(|it| it.full_text == "__JINRAI_IGNORE_SESSION__:florbish"),
            "Ctrl+Space must offer Ignore for Session: {pred_items:?}"
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // 3. Pre-Flight Proofread Checklist (`/preflight` button + clickable item jump!)
        window.click("prompt-preflight-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.preflight_open);
        assert!(window.find("jinrai-preflight-strip").visible());
        let report = app_entity
            .read(cx)
            .prompt
            .preflight_report
            .clone()
            .expect("Pre-Flight report must be populated");
        assert!(
            report.counts.style_guide >= 1
                && report.counts.acronyms >= 1
                && report.counts.clarity >= 1,
            "Expected style-guide, acronym, and clarity counts in Pre-Flight report: {:?}",
            report.counts
        );

        // Clicking first Pre-Flight item jumps caret directly to its span in Prompt!
        let target_range = report.items[0].byte_range.clone();
        window.click("preflight-item-0", cx);
        window.render_frame(cx);
        let jumped_sel = app_entity.read(cx).prompt.input.read(cx).selected_range();
        assert_eq!(jumped_sel, target_range);

        // Close Pre-Flight strip cleanly
        window.click("preflight-close-btn", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).prompt.preflight_open);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase_1_1b_semantic_settings_lexicon_tier3_and_workspace_concept_search(
    cx: &mut TestAppContext,
) {
    cx.background_executor.allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_p11b_ui_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    // Notice `notes.md` NEVER contains the literal words "pricing" or "risk"!
    std::fs::write(
        ws_dir.join("notes.md"),
        "# Supplier Margins\n\nIf raw material vendors raise tariffs we face an immediate margin squeeze.\n",
    )
    .unwrap();
    std::fs::write(
        ws_dir.join("garden.md"),
        "# Backyard\n\nPlant basil and rosemary near the sunny cedar fence.\n",
    )
    .unwrap();

    // Seed offline lexicon.db with "nostalgia" and "shovel"
    let lex_path = tmp_dir.join("lexicon.db");
    {
        let mut lstore = LexiconStore::create_fresh(&lex_path).unwrap();
        let wn_xml = r#"<LexicalResource>
<Lexicon id="oewn">
<LexicalEntry id="e1">
  <Lemma writtenForm="nostalgia" partOfSpeech="n"/>
  <Sense id="s1" synset="syn1"/>
</LexicalEntry>
<LexicalEntry id="e2">
  <Lemma writtenForm="shovel" partOfSpeech="n"/>
  <Sense id="s2" synset="syn2"/>
</LexicalEntry>
<Synset id="syn1" partOfSpeech="n">
  <Definition>sentimental longing for a period in the past</Definition>
</Synset>
<Synset id="syn2" partOfSpeech="n">
  <Definition>hand tool for lifting loose soil or snow</Definition>
</Synset>
</Lexicon>
</LexicalResource>"#;
        assert_eq!(lstore.import_oewn_reader(wn_xml.as_bytes()).unwrap(), 2);
        lstore.create_indexes().unwrap();
        lstore.set_meta("pack", "core").unwrap();
    }

    // Seed pure-Rust offline Model2Vec (Fast) + Candle CPU BERT (Precision) fixtures (0 HTTP, 0 VRAM!)
    let models_dir = tmp_dir.join("models");
    let synth_vocab: &[(&str, [f32; 4])] = &[
        ("pricing", [0.98, 0.05, 0.02, 0.0]),
        ("risk", [0.96, 0.06, 0.02, 0.0]),
        ("margin", [0.97, 0.05, 0.02, 0.0]),
        ("margins", [0.97, 0.05, 0.02, 0.0]),
        ("supplier", [0.95, 0.06, 0.02, 0.0]),
        ("tariffs", [0.94, 0.06, 0.02, 0.0]),
        ("nostalgia", [0.04, 0.98, 0.03, 0.0]),
        ("longing", [0.04, 0.97, 0.04, 0.0]),
        ("sentimental", [0.05, 0.96, 0.04, 0.0]),
        ("bittersweet", [0.04, 0.98, 0.03, 0.0]),
        ("missing", [0.05, 0.96, 0.04, 0.0]),
        ("home", [0.05, 0.95, 0.04, 0.0]),
        ("backyard", [0.02, 0.03, 0.98, 0.0]),
        ("basil", [0.02, 0.03, 0.97, 0.0]),
        ("shovel", [0.02, 0.03, 0.96, 0.0]),
        ("soil", [0.02, 0.03, 0.96, 0.0]),
    ];
    jinrai_core::write_synthetic_model2vec_fixture(&models_dir, synth_vocab).unwrap();
    jinrai_core::write_synthetic_candle_bert_fixture(&models_dir, synth_vocab).unwrap();

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );

    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.save(&cfg_path).unwrap();

    let store = JinraiStore::open(&db_path).unwrap();
    store
        .create_session("Phase11B", "http://127.0.0.1:11434", "gemma4:26b")
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.semantic.models_dir = models_dir.clone();
            app.lexicon.db_path = lex_path.clone();
            app.lexicon.store = None;
            app.ensure_lexicon_loaded();
            let ws_str = ws_dir.to_string_lossy().to_string();
            app.workspace
                .dir_input
                .update(cx, |st, cx| st.set_value(ws_str, window, cx));
            app.attach_workspace_from_input(window, cx);
            let _ = app.store.sync_workspace_index(&ws_dir);
            app.open_providers_modal(ProvidersModalTab::Llm, Some(window), cx);
        });
        window.render_frame(cx);

        // 1. Click dedicated Semantic Search tab inside Providers modal (ZERO scrolling needed!)
        assert!(window.find("providers-tab-semantic").visible());
        window.click("providers-tab-semantic", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-semantic-settings-card").visible());
        assert!(!app_entity.read(cx).config.embeddings.enabled);
        window.click("semantic-enable-switch", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).config.embeddings.enabled);
        // Enabling Semantic Search must NEVER auto-index in the background — user triggers manually!
        assert!(!app_entity.read(cx).semantic.ws_busy);
        assert!(window.find("semantic-mode-fast").visible());
        assert!(window.find("semantic-mode-hybrid").visible());
        assert!(window.find("semantic-mode-precision").visible());
        // Switch into Hybrid Cascade mode -> Hybrid indexes BOTH Fast (Stage 1) AND Precision (Stage 2)!
        window.click("semantic-mode-hybrid", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).config.embeddings.mode,
            SemanticEngineMode::Hybrid
        );
        assert!(window.find("semantic-ws-status-badge").visible());
        assert!(window.find("semantic-lex-status-badge").visible());
        // Verify non-wrapping horizontal alignment of badges and pinned-right action buttons
        let ws_badge_b = window.find("semantic-ws-status-badge").bounds();
        let ws_btn_b = window.find("semantic-ws-index-btn").bounds();
        let lex_badge_b = window.find("semantic-lex-status-badge").bounds();
        let lex_btn_b = window.find("semantic-lex-index-btn").bounds();
        assert!(
            (f32::from(ws_btn_b.center().y) - f32::from(ws_badge_b.center().y)).abs() < 8.0,
            "Index Workspace button must stay on the same row as its badge (no wrap): btn={ws_btn_b:?} badge={ws_badge_b:?}"
        );
        assert!(
            (f32::from(lex_btn_b.center().y) - f32::from(lex_badge_b.center().y)).abs() < 8.0,
            "Build Lexicon Index button must stay on the same row as its badge (no wrap): btn={lex_btn_b:?} badge={lex_badge_b:?}"
        );
        // Click Workspace index -> must NOT shift Build Lexicon Index vertically!
        window.click("semantic-ws-index-btn", cx);
        window.render_frame(cx);
        let lex_btn_after = window.find("semantic-lex-index-btn").bounds();
        assert_eq!(
            lex_btn_after.origin.y, lex_btn_b.origin.y,
            "Clicking Index Workspace must not shift Build Lexicon Index down"
        );
        window.click("semantic-lex-index-btn", cx);
        window.render_frame(cx);
    })
    .unwrap();

    // Let async local CPU Hybrid indexing (BOTH Fast + Precision!) complete cleanly
    cx.run_until_parked();
    std::thread::sleep(Duration::from_millis(220));
    cx.run_until_parked();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.refresh_semantic_index_stats(cx);
        });
        window.render_frame(cx);
        let ws_fast = app_entity.read(cx).semantic.last_ws_fast_stats;
        let ws_prec = app_entity.read(cx).semantic.last_ws_prec_stats;
        let lex_fast = app_entity.read(cx).semantic.last_lex_fast_stats;
        let lex_prec = app_entity.read(cx).semantic.last_lex_prec_stats;
        assert!(ws_fast.0 >= 2 && ws_fast.0 == ws_fast.1, "Hybrid must index Fast workspace: {ws_fast:?}");
        assert!(ws_prec.0 >= 2 && ws_prec.0 == ws_prec.1, "Hybrid must ALSO index Precision workspace: {ws_prec:?}");
        assert_eq!(lex_fast, (2, 2), "Hybrid must index Fast lexicon: {lex_fast:?}");
        assert_eq!(lex_prec, (2, 2), "Hybrid must ALSO index Precision lexicon: {lex_prec:?}");

        // Clear ONLY Precision cache -> Fast stays intact AND Hybrid self-warms Precision on search!
        window.click("semantic-clear-cache-precision-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).semantic.last_ws_prec_stats.0, 0);
        assert_eq!(app_entity.read(cx).semantic.last_lex_prec_stats.0, 0);
        assert!(app_entity.read(cx).semantic.last_ws_fast_stats.0 >= 2);
        assert_eq!(app_entity.read(cx).semantic.last_lex_fast_stats.0, 2);

        // Close Providers modal
        window.press("escape", cx);
        window.render_frame(cx);

        // 2. Workspace Concept Search (`Ctrl+Shift+F`): query "pricing risk" has 0 literal hits
        //    in `notes.md`, yet surfaces `notes.md` via Hybrid Cascade (Model2Vec + Candle CPU)!
        let k_gsearch = if cfg!(target_os = "macos") {
            "cmd-shift-f"
        } else {
            "ctrl-shift-f"
        };
        window.press(k_gsearch, cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.results
                .global_search_input
                .update(cx, |inp, cx| inp.set_value("ws: pricing risk", window, cx));
            app.recompute_global_search(cx);
        });
        window.render_frame(cx);
    })
    .unwrap();

    cx.run_until_parked();
    std::thread::sleep(Duration::from_millis(180));
    cx.run_until_parked();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| app.refresh_semantic_index_stats(cx));
        window.render_frame(cx);
        assert!(
            window.find("gsearch-ws-sem-hit-0").visible(),
            "Expected Workspace (By Meaning) hit for 'pricing risk'"
        );
        assert_eq!(
            app_entity
                .read(cx)
                .results
                .global_search_ws_semantic_hits[0]
                .0
                .rel_path,
            "notes.md"
        );
        // Verify Hybrid Cascade Stage 2 self-warmed the Precision Candle CPU cache!
        assert!(
            app_entity.read(cx).semantic.last_ws_prec_stats.0 >= 1,
            "Expected Hybrid Cascade to self-warm Precision workspace cache"
        );
        // Clicking semantic hit jumps Document panel straight to notes.md
        window.click("gsearch-ws-sem-hit-0", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("notes.md")
        );

        // 3. Lexicon Tier 3 Meaning Reverse Lookup (`Alt+L`):
        //    Query "bittersweet ache of missing home" has 0 literal FTS overlaps with "nostalgia",
        //    yet surfaces "nostalgia" via offline Hybrid Cascade and accepts on pure Enter!
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("A quiet wave of ".to_string(), 16, true, window, cx);
        });
        let k_lex = if cfg!(target_os = "macos") {
            "cmd-alt-l"
        } else {
            "alt-l"
        };
        window.press(k_lex, cx);
        window.render_frame(cx);
        window.input("bittersweet ache of missing home", cx);
        window.press("enter", cx);
        window.render_frame(cx);
    })
    .unwrap();

    cx.run_until_parked();
    std::thread::sleep(Duration::from_millis(180));
    cx.run_until_parked();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| app.refresh_semantic_index_stats(cx));
        window.render_frame(cx);
        let hits = app_entity.read(cx).lexicon.reverse_hits.clone();
        assert!(
            hits.iter()
                .any(|h| h.word == "nostalgia" && h.source == "semantic"),
            "Expected Tier 3 semantic hit 'nostalgia', got {hits:?}"
        );
        assert!(
            app_entity.read(cx).semantic.last_lex_prec_stats.0 >= 1,
            "Expected Hybrid Cascade to self-warm Precision lexicon cache"
        );
        // Pressing real Enter inserts 'nostalgia' straight into the Prompt without any mouse click!
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "A quiet wave of nostalgia"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn persistent_interactive_spelling_and_grammar_hover_popover(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-hover-card-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&tmp_dir.join("jinrai.db")).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        // 1. Spelling typo hover card: opens, survives moving pointer into the card & background
        //    grammar refresh, and applies fix in 1 click!
        app_entity.update(cx, |app, cx| {
            app.prompt.spell_enabled = true;
            app.prompt.grammar_enabled = true;
            let txt = "This is definately working well.".to_string();
            let end = txt.len();
            app.set_prompt_text_at(txt, end, true, window, cx);
            app.run_grammar_check_now(false, cx);
        });
        window.render_frame(cx);

        let typo_bounds = app_entity
            .read(cx)
            .prompt
            .input
            .read(cx)
            .range_to_bounds(&(8..18))
            .expect("bounds for misspelled word 'definately'");
        let word_center = point(
            typo_bounds.origin.x + typo_bounds.size.width / 2.0,
            typo_bounds.origin.y + typo_bounds.size.height / 2.0,
        );
        app_entity.update(cx, |app, cx| {
            app.update_grammar_hover(word_center, cx);
        });
        window.render_frame(cx);
        assert!(
            window.find("jinrai-grammar-hover-popover").visible(),
            "Hovering misspelled word must show persistent interactive hover card"
        );
        assert!(window.find("hover-spell-fix-0").visible());
        if let Some(fix1) = window.try_find("hover-spell-fix-1") {
            let b0 = window.find("hover-spell-fix-0").bounds();
            let b1 = fix1.bounds();
            assert!(
                b0.bottom() <= b1.top() + px(1.0),
                "Hover suggestions must each have their own vertical row (fix0={b0:?}, fix1={b1:?})"
            );
        }
        assert!(window.find("hover-spell-global-dict").visible());
        assert!(window.find("hover-spell-ignore-session").visible());

        // Moving pointer UP across the gap into the painted hover card MUST keep it open!
        let card_bounds = window.find("jinrai-grammar-hover-popover").bounds();
        let bridge_pos = point(
            word_center.x,
            (typo_bounds.origin.y + card_bounds.bottom()) / 2.0,
        );
        let card_center = point(
            card_bounds.origin.x + card_bounds.size.width / 2.0,
            card_bounds.origin.y + card_bounds.size.height / 2.0,
        );
        app_entity.update(cx, |app, cx| {
            app.update_grammar_hover(bridge_pos, cx);
            app.update_grammar_hover(card_center, cx);
            // Background grammar refresh while hovering MUST NOT wipe the open card!
            app.run_grammar_check_now(false, cx);
        });
        window.render_frame(cx);
        assert!(
            window.find("jinrai-grammar-hover-popover").visible(),
            "Hover card must stay open when pointer crosses bridge into card and across grammar refresh"
        );

        // Clicking fix #0 replaces `definately` -> `definitely` in-place and dismisses card!
        window.click("hover-spell-fix-0", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-grammar-hover-popover").is_none());
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "This is definitely working well."
        );

        // 2. Grammar issue hover card: opens, survives refresh & card hover, applies fix on click!
        app_entity.update(cx, |app, cx| {
            let txt = "This is an test sentence.".to_string();
            let end = txt.len();
            app.set_prompt_text_at(txt, end, true, window, cx);
            app.run_grammar_check_now(false, cx);
        });
        window.render_frame(cx);

        let issue_range = app_entity
            .read(cx)
            .prompt
            .grammar_issues
            .first()
            .expect("expected grammar issue on 'an test'")
            .byte_range
            .clone();
        let g_bounds = app_entity
            .read(cx)
            .prompt
            .input
            .read(cx)
            .range_to_bounds(&issue_range)
            .expect("bounds for grammar issue");
        let g_center = point(
            g_bounds.origin.x + g_bounds.size.width / 2.0,
            g_bounds.origin.y + g_bounds.size.height / 2.0,
        );
        app_entity.update(cx, |app, cx| {
            app.update_grammar_hover(g_center, cx);
            app.run_grammar_check_now(false, cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-grammar-hover-popover").visible());
        assert!(window.find("hover-fix-btn-0").visible());
        assert!(window.find("hover-mute-rule-btn").visible());

        window.click("hover-fix-btn-0", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-grammar-hover-popover").is_none());
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "This is a test sentence."
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn prompt_history_auto_prune_row_delete_and_clear_confirmation_modal(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gpui-hist-del-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let sess = store
        .create_session("HistoryClean", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    let t_secret = store
        .append_turn(&sess.id, "user", "Secret draft prompt", "", "")
        .unwrap();
    store
        .append_turn(&sess.id, "assistant", "Secret reply", "", "gemma4:latest")
        .unwrap();
    store
        .append_turn(&sess.id, "user", "Keep this architecture note", "", "")
        .unwrap();
    store
        .append_turn(&sess.id, "assistant", "Kept reply", "", "gemma4:latest")
        .unwrap();
    let t_render = store
        .append_turn_with_kind(
            &sess.id,
            "assistant",
            "```prompt\nNeon skyline render prompt\n```",
            "",
            "ComfyUI (qwen-turbo)",
            TurnKind::ComfyRender,
        )
        .unwrap();
    store
        .push_prompt_history(&sess.id, "Secret draft prompt")
        .unwrap();
    store
        .push_prompt_history(&sess.id, "Keep this architecture note")
        .unwrap();
    store
        .push_prompt_history(&sess.id, "Neon skyline render prompt")
        .unwrap();
    store
        .push_prompt_history(&sess.id, "Standalone slash prompt")
        .unwrap();

    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Deleting a user chat entry prunes its prompt from Ctrl+R history automatically
        app_entity.update(cx, |app, cx| {
            app.request_delete_entry_by_id(&t_secret.id, cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-del-turn-panel").visible());
        window.click("del-turn-confirm", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(
                !app.prompt.history.iter().any(|h| h == "Secret draft prompt"),
                "Deleting chat entry must prune its prompt from prompt_history"
            );
            assert!(
                app.prompt
                    .history
                    .iter()
                    .any(|h| h == "Keep this architecture note")
            );
        }

        // 2. Deleting a ComfyRender turn prunes its prompt card text from Ctrl+R history too
        app_entity.update(cx, |app, cx| {
            app.request_delete_entry_by_id(&t_render.id, cx);
        });
        window.render_frame(cx);
        window.click("del-turn-confirm", cx);
        window.render_frame(cx);
        assert!(
            !app_entity
                .read(cx)
                .prompt
                .history
                .iter()
                .any(|h| h == "Neon skyline render prompt"),
            "Deleting ComfyRender turn must prune its prompt card from prompt_history"
        );

        // 3. Individual deletion inside Ctrl+R: clicking row flame button removes ONLY that row
        //    without accepting it into the prompt box, and Shift+Delete removes the highlighted row!
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("My current draft".into(), true, window, cx);
            app.record_prompt_history_entry("Third entry to remove via Shift+Del");
            app.open_history_search(window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-history-popup").visible());
        assert_eq!(app_entity.read(cx).prompt.history_matches.len(), 3);
        let newest = app_entity.read(cx).prompt.history_matches[0].clone();
        assert_eq!(newest, "Third entry to remove via Shift+Del");

        // Click `hist-del-0` -> removes newest without closing Ctrl+R or mutating prompt draft
        window.click("hist-del-0", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.prompt.history_popup_open);
            assert_eq!(
                app.prompt.input.read(cx).value().as_ref(),
                "My current draft",
                "Clicking row delete button must NOT accept the row into the prompt editor"
            );
            assert_eq!(app.prompt.history_matches.len(), 2);
            assert!(!app.prompt.history.iter().any(|h| h == &newest));
        }

        // Shift+Delete removes the currently highlighted match in place
        let highlighted = app_entity.read(cx).prompt.history_matches[0].clone();
        window.press("shift-delete", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.prompt.history_popup_open);
            assert_eq!(app.prompt.history_matches.len(), 1);
            assert!(!app.prompt.history.iter().any(|h| h == &highlighted));
        }

        // 4. Clear All Session History goes through the confirmation popover:
        //    Esc cancels -> keeps history; Cancel button -> keeps history; Confirm -> wipes all
        //    and NEVER resurrects kept chat turns on reload!
        window.click("history-clear-btn", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-clear-history-panel").visible());
        assert_eq!(app_entity.read(cx).prompt.history.len(), 1);

        // Esc cancels confirmation popover and keeps Ctrl+R history intact
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-clear-history-panel").is_none());
        assert!(window.find("jinrai-history-popup").visible());
        assert_eq!(app_entity.read(cx).prompt.history.len(), 1);

        // Cancel button also keeps history intact
        window.click("history-clear-btn", cx);
        window.render_frame(cx);
        window.click("clear-history-cancel", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-clear-history-panel").is_none());
        assert!(window.find("jinrai-history-popup").visible());
        assert_eq!(app_entity.read(cx).prompt.history.len(), 1);

        // Confirm clears ALL history, closes both popovers, preserves chat turns, and stays empty on reload
        window.click("history-clear-btn", cx);
        window.render_frame(cx);
        window.click("clear-history-confirm", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-clear-history-panel").is_none());
        assert!(window.try_find("jinrai-history-popup").is_none());
        app_entity.update(cx, |app, _cx| {
            assert!(!app.prompt.history_popup_open);
            assert!(app.prompt.history.is_empty());
            assert!(
                app.turns
                    .iter()
                    .any(|t| t.content == "Keep this architecture note"),
                "Clearing prompt history must NOT delete chat Results turns"
            );
            app.reload_session_prompt_intelligence();
            assert!(
                app.prompt.history.is_empty(),
                "Cleared prompt history must NEVER resurrect old chat turns on reload"
            );
        });
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}



