use super::*;

#[gpui_kit::test]
fn phase4_workspace_manager_inline_diff_and_file_editor(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_p4_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_root = tmp_dir.join("planning");
    std::fs::create_dir_all(&ws_root).unwrap();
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
        .create_session("Plan", DEFAULT_OLLAMA_URL, "gemma4:latest")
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

        // 1. Open floating Workspace modal (Alt+W), attach folder, create empty file, and tag into prompt
        window.click("workspace-btn", cx);
        assert!(window.find("jinrai-ws-panel").visible());
        app_entity.update(cx, |app, cx| {
            app.workspace.dir_input.update(cx, |inp, cx| {
                inp.set_value(ws_root.to_string_lossy().to_string(), window, cx)
            });
            app.attach_workspace_from_input(window, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.dir.is_some());
        // Selecting a workspace directory drops cleanly back to the main window
        assert!(!app_entity.read(cx).workspace.panel_open);
        // Attaching an empty workspace empties and auto-closes the Document column
        assert!(!app_entity.read(cx).layout.doc_col_open);
        assert!(app_entity.read(cx).doc.content.is_empty());

        // Reopen Workspace modal to create a new file
        window.click("workspace-btn", cx);
        assert!(window.find("jinrai-ws-panel").visible());
        app_entity.update(cx, |app, cx| {
            app.workspace.new_name_input
                .update(cx, |inp, cx| inp.set_value("notes/plan", window, cx));
        });
        window.click("ws-new-file-btn", cx);
        assert!(ws_root.join("notes/plan.md").is_file());
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("notes/plan.md")
        );
        // 1-click @ Tag inserts `notes/plan.md` into prompt, closes modal, and preloads in Column 2
        window.click("ws-file-tag-0", cx);
        assert!(!app_entity.read(cx).workspace.panel_open);
        assert!(
            app_entity
                .read(cx)
                .prompt.input
                .read(cx)
                .value()
                .contains("`notes/plan.md`")
        );

        // 2. Inline Approval / Diff workflow -> Approve writes to disk & returns to formatted doc
        app_entity.update(cx, |app, cx| {
            app.propose_or_apply_ws_write(
                ProposedFileWrite {
                    rel_path: "notes/plan.md".into(),
                    new_content: "# Plan\n- Ship Phase 4\n".into(),
                },
                cx,
            );
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-ws-approval-bar").visible());
        assert!(app_entity.read(cx).doc.content.contains("```diff"));
        window.click("ws-approve-btn", cx);
        assert!(app_entity.read(cx).workspace.pending_approvals.is_empty());
        assert_eq!(
            std::fs::read_to_string(ws_root.join("notes/plan.md")).unwrap(),
            "# Plan\n- Ship Phase 4\n"
        );

        // 3. Prompt File-Editor mode: live preview, Save (:w), Commit (Ctrl+Enter), and Ctrl+L discard
        app_entity.update(cx, |app, cx| {
            app.prompt.input
                .update(cx, |ed, cx| ed.set_value("My chat draft", window, cx));
        });
        window.click("ws-doc-edit-btn", cx);
        assert!(window.find("jinrai-ws-edit-bar").visible());
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("# Plan\n- Ship Phase 4\n- Verified live\n", window, cx)
            });
            app.on_prompt_changed(cx);
        });
        assert!(app_entity.read(cx).doc.content.contains("Verified live"));
        // Save without exiting (:w)
        window.click("ws-edit-save-btn", cx);
        assert!(app_entity.read(cx).workspace.editing_file.is_some());
        assert!(
            std::fs::read_to_string(ws_root.join("notes/plan.md"))
                .unwrap()
                .contains("Verified live")
        );
        // Commit & exit via Commit button (restores saved chat draft!)
        window.click("send-btn", cx);
        assert!(app_entity.read(cx).workspace.editing_file.is_none());
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "My chat draft"
        );

        // Ctrl+L force-discards unsaved edits back to disk content
        window.click("ws-doc-edit-btn", cx);
        app_entity.update(cx, |app, cx| {
            app.prompt.input
                .update(cx, |ed, cx| ed.set_value("GARBAGE", window, cx));
            app.clear_prompt_undoable(window, cx);
        });
        assert!(app_entity.read(cx).workspace.editing_file.is_none());
        assert!(
            app_entity
                .read(cx)
                .doc.content
                .contains("Verified live")
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}



#[gpui_kit::test]
fn manuscript_scaffold_prose_radar_continuity_export_and_footer(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-manuscript-ui-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("novel");
    std::fs::create_dir_all(&ws_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");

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
        // 1. /manuscript init scaffolds bible/, outline/, chapters/ and opens chapters/01-opening.md
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/manuscript init".to_string(), 16, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert!(ws_dir.join("bible/style-guide.md").exists());
        assert!(ws_dir.join("outline/summaries.md").exists());
        assert!(ws_dir.join("chapters/01-opening.md").exists());
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("chapters/01-opening.md")
        );
        assert!(app_entity.read(cx).workspace.manuscript_stats.is_some());
        assert!(app_entity.read(cx).doc_stats_label().contains("Book:"));

        // 2. Style-guide Register: Literary syncs lexicon_register on workspace refresh
        std::fs::write(
            ws_dir.join("bible/style-guide.md"),
            "# Style Guide\n\n- Register: Literary\n- Banned words: suddenly, orbs\n",
        )
        .unwrap();
        std::fs::write(
            ws_dir.join("bible/characters.md"),
            "# Characters\n\n## Mara Vance\nArchivist of Storm Harbor carrying a brass astrolabe.\n",
        )
        .unwrap();
        std::fs::write(
            ws_dir.join("chapters/01-opening.md"),
            concat!(
                "# Chapter 1: Storm Harbor\n\n",
                "Mara saw the lantern gleam. She felt the lantern sway suddenly across the lantern pier. ",
                "Quickly she checked the brass astrolabe. \"Hold fast,\" Mara whispered softly.\n"
            ),
        )
        .unwrap();
        app_entity.update(cx, |app, cx| {
            app.refresh_workspace_files();
            app.open_workspace_doc("chapters/01-opening.md", Some(window), cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).lexicon.register, LexiconRegister::Literary);
        let footer = app_entity.read(cx).doc_stats_label();
        assert!(footer.contains("Book:"), "footer was: {footer}");
        assert!(footer.contains("(+"), "expected positive session delta in footer: {footer}");

        // 3. /radar runs instant zero-token Prose Radar on active chapter
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/radar".to_string(), 6, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        let last_turn = app_entity.read(cx).turns.last().unwrap().content.clone();
        assert!(last_turn.contains("Prose Radar"));
        assert!(last_turn.contains("lantern"), "expected echo 'lantern': {last_turn}");
        assert!(last_turn.contains("suddenly"), "expected banned word 'suddenly': {last_turn}");

        // 4. /continuity Mara finds mentions across bible/ and chapters/
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/continuity Mara".to_string(), 16, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        let cont_turn = app_entity.read(cx).turns.last().unwrap().content.clone();
        assert!(cont_turn.contains("Continuity"));
        assert!(cont_turn.contains("bible/characters.md"));
        assert!(cont_turn.contains("chapters/01-opening.md"));

        // 5. /export stitches chapters into manuscript-export.md
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/export".to_string(), 7, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        let export_path = ws_dir.join("manuscript-export.md");
        assert!(export_path.exists());
        let exported = std::fs::read_to_string(&export_path).unwrap();
        assert!(exported.contains("# Chapter 1: Storm Harbor"));
        assert!(exported.contains("brass astrolabe"));
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}



#[gpui_kit::test]
fn zen_mode_preview_split_ai_drawer_radar_diff_and_save(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-zen-ui-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("novel");
    std::fs::create_dir_all(&ws_dir).unwrap();
    let _ = scaffold_manuscript_workspace(&ws_dir).unwrap();
    std::fs::write(
        ws_dir.join("chapters/01-opening.md"),
        "# Chapter 1\n\nMara saw the lantern gleam. She felt the lantern sway suddenly.\n",
    )
    .unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");

    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Novel", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .update_session_workspace(
            &s1.id,
            Some(&ws_dir.to_string_lossy()),
            true,
            Some("chapters/01-opening.md"),
        )
        .unwrap();

    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1920.), px(900.)), |window, cx| {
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
        assert!(!app_entity.read(cx).layout.zen_mode);

        // 1. Ctrl+Shift+Z enters Zen Mode & auto-loads chapters/01-opening.md
        window.press("ctrl-alt-z", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.zen_mode);
        assert!(window.find("jinrai-zen-view").visible());
        assert_eq!(
            app_entity.read(cx).workspace.editing_file.as_deref(),
            Some("chapters/01-opening.md")
        );
        assert!(app_entity
            .read(cx)
            .prompt.input
            .read(cx)
            .value()
            .contains("Mara saw the lantern"));

        // 2. Alt+D toggles side-by-side live Markdown preview inside Zen Mode
        assert!(!app_entity.read(cx).layout.zen_preview_open);
        window.press("alt-d", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.zen_preview_open);
        assert!(window.find("jinrai-zen-preview").visible());

        // 3. Edit prose & press Ctrl+S -> saves in place while staying in Zen Mode
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(
                "# Chapter 1\n\nMara gripped the lantern as the lantern swung suddenly beside the lantern post in the gale.\n"
                    .to_string(),
                0,
                true,
                window,
                cx,
            );
        });
        window.press("ctrl-s", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.zen_mode);
        let on_disk = std::fs::read_to_string(ws_dir.join("chapters/01-opening.md")).unwrap();
        assert!(on_disk.contains("beside the lantern post in the gale"));

        // 4. Alt+I opens docked right-side AI Companion; /radar runs zero-token check right in pane
        window.press(if cfg!(target_os = "macos") { "cmd-alt-i" } else { "alt-i" }, cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).ai_drawer.open);
        assert!(window.find("jinrai-ai-drawer-panel").visible());

        window.click("ai-drawer-radar-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).ai_drawer.reply_raw.contains("Prose Radar"));
        assert!(app_entity.read(cx).ai_drawer.reply_raw.contains("lantern"));

        // Creative tabs (Web & Spark) are 1 click away inside the docked Companion
        window.click("zen-comp-tab-spark", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).ai_drawer.zen_tab,
            ZenCompanionTab::Spark
        );
        window.click("zen-comp-tab-assistant", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).ai_drawer.zen_tab,
            ZenCompanionTab::Assistant
        );

        // Esc from AI Companion returns focus to writing editor while KEEPING results visible beside draft;
        // a second Esc (or Ctrl+I while AI input is focused) closes the Companion without exiting Zen Mode!
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).ai_drawer.open,
            "first Esc from Zen Companion should return focus to draft while keeping results visible"
        );
        assert!(app_entity.read(cx).layout.zen_mode);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).ai_drawer.open);
        assert!(app_entity.read(cx).layout.zen_mode);

        // 4b. Strictly Zero-CLS 1:2:1 Symmetric Grid Check (Companion, Preview, AND Both!):
        //     `jinrai-zen-column` MUST stay at the exact same x & width (0.0px shift!) whether
        //     alone, with Companion (Ctrl+I), with Preview (Alt+D), or with BOTH open — AND
        //     both side panes must sit FLUSH against the writing column (0.0px dead gray gap!).
        window.press("alt-d", cx); // close preview so we measure clean Zen -> Companion -> Both
        window.render_frame(cx);
        assert!(!app_entity.read(cx).layout.zen_preview_open);
        let col_before = window.find("jinrai-zen-column").bounds();
        let before_x: f32 = col_before.origin.x.into();
        let before_w: f32 = col_before.size.width.into();
        let before_mid_x = before_x + before_w * 0.5;
        assert!(
            (before_mid_x - 960.0).abs() < 1.0 && before_w >= 950.0,
            "Zen column should be dead-centered at ~50% on 1920px display: {col_before:?}"
        );
        let doc_center = window.find("jinrai-zen-doc-center").bounds();
        let doc_mid_x: f32 = (doc_center.origin.x + doc_center.size.width * 0.5).into();
        assert!(
            (doc_mid_x - 960.0).abs() < 4.0,
            "Zen file dropdown should be centered above writing space: {doc_center:?}"
        );

        // Open Companion (Alt+I) -> 0.0px shift & flush-left in right slot!
        window.press(if cfg!(target_os = "macos") { "cmd-alt-i" } else { "alt-i" }, cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).ai_drawer.open);
        let col_with_comp = window.find("jinrai-zen-column").bounds();
        let comp_bounds = window.find("jinrai-ai-drawer-panel").bounds();
        let dx_origin: f32 = (col_before.origin.x - col_with_comp.origin.x).into();
        let dw_width: f32 = (col_before.size.width - col_with_comp.size.width).into();
        assert!(
            dx_origin.abs() < 0.5 && dw_width.abs() < 0.5,
            "opening Zen Companion must have 0.0px CLS: before={:?} after={:?}",
            col_before,
            col_with_comp
        );
        let col_right: f32 = (col_with_comp.origin.x + col_with_comp.size.width).into();
        let comp_left: f32 = comp_bounds.origin.x.into();
        assert!(
            (comp_left - col_right).abs() <= 1.0,
            "Companion must dock flush against writing column right edge: col_right={col_right} comp_left={comp_left}"
        );

        // ALSO open Preview (Alt+D) simultaneously -> STILL 0.0px shift & flush-right in left slot!
        window.press("alt-d", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.zen_preview_open);
        let col_with_both = window.find("jinrai-zen-column").bounds();
        let prev_bounds = window.find("jinrai-zen-preview").bounds();
        let dx_both: f32 = (col_before.origin.x - col_with_both.origin.x).into();
        let dw_both: f32 = (col_before.size.width - col_with_both.size.width).into();
        assert!(
            dx_both.abs() < 0.5 && dw_both.abs() < 0.5,
            "opening Preview alongside Companion must STILL have 0.0px CLS: before={:?} after={:?}",
            col_before,
            col_with_both
        );
        let prev_right: f32 = (prev_bounds.origin.x + prev_bounds.size.width).into();
        let col_left: f32 = col_with_both.origin.x.into();
        assert!(
            (col_left - prev_right).abs() <= 1.0,
            "Preview must dock flush against writing column left edge: prev_right={prev_right} col_left={col_left}"
        );
        window.press("alt-d", cx); // close Preview back down
        window.render_frame(cx);

        // Return focus to writing editor while keeping docked Companion open (the exact case that
        // previously caused MoveDown/MoveUp/Enter to bleed into the document!)
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).ai_drawer.open);

        // 4c. Real-Key Popover Isolation Contract (WITH docked Companion open AND multiline doc!):
        //     Pressing real Down/Up/Left/Right/Enter through GPUI's dispatch pipeline must ONLY
        //     act on the popover — NEVER move the document caret, NEVER jump the popover, and
        //     NEVER insert a stray newline on Enter!
        let has_dict = app_entity
            .read(cx)
            .prompt
            .spell_checker
            .lock()
            .map(|c| c.has_dictionary())
            .unwrap_or(false);
        if has_dict {
            let multiline = "Line one above\nI definitly want to \nLine three below".to_string();
            let line2_end = "Line one above\nI definitly want to ".len();
            app_entity.update(cx, |app, cx| {
                if !app.prompt.spell_enabled {
                    app.toggle_spellcheck(cx);
                }
                app.set_prompt_text_at(multiline.clone(), line2_end, true, window, cx);
            });
            window.render_frame(cx);

            // Trigger Ctrl+Space via real keystroke
            window.press("ctrl-space", cx);
            window.render_frame(cx);
            assert!(
                app_entity.read(cx).prompt.predictive_popup_open,
                "Ctrl+Space should auto-target recent misspelling on line 2"
            );
            assert!(app_entity.read(cx).prompt.predictive_items.len() >= 2);
            let popup_bounds_before = window.find("jinrai-predictive-popup").bounds();
            assert_eq!(app_entity.read(cx).prompt.predictive_selected_idx, 0);

            // Real Down, Down, Up, Left, Right keypresses must NOT touch editor caret or text or jump popup!
            window.press("down", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).prompt.predictive_selected_idx,
                1,
                "Down must step exactly 1 item (no double-fire)"
            );
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).cursor(),
                line2_end,
                "Down in popover MUST NOT move document caret!"
            );
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
                multiline.as_str(),
                "Down in popover MUST NOT edit document!"
            );
            let popup_bounds_after = window.find("jinrai-predictive-popup").bounds();
            let pop_dx: f32 = (popup_bounds_before.origin.x - popup_bounds_after.origin.x).into();
            let pop_dy: f32 = (popup_bounds_before.origin.y - popup_bounds_after.origin.y).into();
            assert!(
                pop_dx.abs() < 1.0 && pop_dy.abs() < 1.0,
                "popover jumped on arrow key! before={:?} after={:?}",
                popup_bounds_before,
                popup_bounds_after
            );

            window.press("left", cx);
            window.press("right", cx);
            window.press("up", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).prompt.predictive_selected_idx, 0);
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).cursor(),
                line2_end,
                "Left/Right/Up in popover MUST NOT move document caret!"
            );

            // Real Enter keypress must apply top fix cleanly WITHOUT inserting a newline!
            window.press("enter", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).prompt.predictive_popup_open);
            let (after_val, after_cur) = app_entity.read(cx).prompt.input.read_with(cx, |ed, _| {
                (ed.value().to_string(), ed.cursor())
            });
            assert_eq!(
                after_val,
                "Line one above\nI definitely want to \nLine three below",
                "Enter in Quick-Fix MUST NOT insert a stray newline into the document!"
            );
            assert_eq!(after_cur, line2_end + 1);

            // F8 jumps cleanly to a misspelling from offset 0 & enters focused Triage Mode
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("The teh lantern".to_string(), 0, true, window, cx);
            });
            window.press("f8", cx);
            window.render_frame(cx);
            let sel = app_entity.read(cx).prompt.input.read(cx).selected_range();
            assert_eq!(&"The teh lantern"[sel.start..sel.end], "teh");
            assert!(app_entity.read(cx).prompt.triage_open);
            // First Esc exits focused Triage Mode back to editor without closing Companion
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).prompt.triage_open);
        }
        // Close docked Companion before step 5
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).ai_drawer.open);

        // 5. Approving a proposed AI diff in Zen Mode updates the Zen editor live & writes to disk
        app_entity.update(cx, |app, cx| {
            app.propose_or_apply_ws_write(
                ProposedFileWrite {
                    rel_path: "chapters/01-opening.md".to_string(),
                    new_content: "# Chapter 1\n\nMara braced against the salt wind.\n"
                        .to_string(),
                },
                cx,
            );
        });
        window.render_frame(cx);
        assert!(!app_entity.read(cx).workspace.pending_approvals.is_empty());
        window.press("alt-y", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.pending_approvals.is_empty());
        assert!(app_entity
            .read(cx)
            .prompt.input
            .read(cx)
            .value()
            .contains("braced against the salt wind"));

        // 6. F11 exits Zen Mode cleanly
        window.press("f11", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).layout.zen_mode);
        assert!(window.try_find("jinrai-zen-view").is_none());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}



#[gpui_kit::test]
fn phase8_lexicon_workbench_multifile_approval_queue_and_scaffolds(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-phase8-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_story = tmp_dir.join("story-ws");
    let ws_biz = tmp_dir.join("biz-ws");
    std::fs::create_dir_all(&ws_story).unwrap();
    std::fs::create_dir_all(&ws_biz).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let lex_path = tmp_dir.join("lexicon.db");

    // Seed lexicon DB with two interlinked words ("bright" <-> "luminous") for search & hopping
    {
        let mut lstore = LexiconStore::create_fresh(&lex_path).unwrap();
        let wn_xml = r#"<LexicalResource><Lexicon id="oewn">
          <LexicalEntry id="e1"><Lemma writtenForm="bright" partOfSpeech="a"/><Sense id="s1" synset="syn1"/></LexicalEntry>
          <LexicalEntry id="e2"><Lemma writtenForm="luminous" partOfSpeech="a"/><Sense id="s2" synset="syn1"/></LexicalEntry>
          <LexicalEntry id="e3"><Lemma writtenForm="radiant" partOfSpeech="a"/><Sense id="s3" synset="syn2"/></LexicalEntry>
          <Synset id="syn1" partOfSpeech="a"><Definition>emitting abundant light</Definition></Synset>
          <Synset id="syn2" partOfSpeech="a"><Definition>shining brightly</Definition></Synset>
        </Lexicon></LexicalResource>"#;
        lstore.import_oewn_reader(wn_xml.as_bytes()).unwrap();
        lstore
            .import_moby_reader(b"bright,luminous,radiant\nluminous,glowing,bright\n".as_slice())
            .unwrap();
        lstore.create_indexes().unwrap();
        lstore.set_meta("pack", "core").unwrap();
    }

    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Story", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .update_session_workspace(&s1.id, Some(&ws_story.to_string_lossy()), false, None)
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
        // 1. Standalone Lexicon Popover: Alt+L on empty prompt focuses search input; Enter looks up word;
        //    clicking `→` hops to synonym and records history; clicking `← Back` returns!
        app_entity.update(cx, |app, cx| {
            app.lexicon.db_path = lex_path.clone();
            app.lexicon.store = None;
            app.set_prompt_text_at(String::new(), 0, true, window, cx);
        });
        window.press("alt-l", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).lexicon.open);
        assert!(app_entity.read(cx).lexicon_search_focused(window, cx));
        assert!(window.find("lexicon-search-input").visible());

        app_entity.update(cx, |app, cx| {
            app.lexicon.search_input
                .update(cx, |inp, cx| inp.set_value("bright", window, cx));
        });
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).active_lexicon_word().as_deref(),
            Some("bright")
        );
        assert!(!app_entity.read(cx).lexicon.candidates.is_empty());

        let hopped_word = app_entity.read(cx).lexicon.candidates[0].word.clone();
        window.click("lexicon-hop-0", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).active_lexicon_word().as_deref(),
            Some(hopped_word.as_str())
        );
        assert_eq!(app_entity.read(cx).lexicon.history, vec!["bright".to_string()]);

        // Go back to "bright" via clickable history link
        window.click("lexicon-back-link", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).active_lexicon_word().as_deref(),
            Some("bright")
        );
        assert!(app_entity.read(cx).lexicon.history.is_empty());

        // Pressing Enter again in scratch mode inserts the selected originating headword ("bright") into prompt!
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).lexicon.open);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_str(),
            "bright"
        );

        // 2. `/scaffold story` creates short story files, opens draft.md, and displays reading time + Target words
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/scaffold story".to_string(), 15, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert!(ws_story.join("style-guide.md").is_file());
        assert!(ws_story.join("premise.md").is_file());
        assert!(ws_story.join("characters.md").is_file());
        assert!(ws_story.join("beats.md").is_file());
        assert!(ws_story.join("draft.md").is_file());
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("draft.md")
        );
        let footer = app_entity.read(cx).doc_stats_label();
        assert!(footer.contains("min read"), "footer missing read time: {footer}");
        assert!(
            footer.contains("Target:") && footer.contains("/3500"),
            "footer missing target word count: {footer}"
        );

        // 3. Batch `/new` creates multiple files in one command
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(
                "/new notes/pitch.md financials.csv".to_string(),
                34,
                true,
                window,
                cx,
            );
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert!(ws_story.join("notes/pitch.md").is_file());
        assert!(ws_story.join("financials.csv").is_file());

        // 4. Multi-file Approval Queue: 3 proposed edits -> next -> Alt+Y approves #2 -> Alt+Shift+Y approves remaining 2!
        app_entity.update(cx, |app, cx| {
            app.propose_or_apply_ws_writes(
                vec![
                    ProposedFileWrite {
                        rel_path: "a.md".to_string(),
                        new_content: "# Alpha\n".to_string(),
                    },
                    ProposedFileWrite {
                        rel_path: "b.md".to_string(),
                        new_content: "# Beta\n".to_string(),
                    },
                    ProposedFileWrite {
                        rel_path: "c.md".to_string(),
                        new_content: "# Gamma\n".to_string(),
                    },
                ],
                cx,
            );
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.pending_approvals.len(), 3);
        assert_eq!(app_entity.read(cx).workspace.pending_idx, 0);
        assert!(app_entity.read(cx).doc.title.contains("1 of 3"));

        // Navigate to 2 of 3
        window.click("ws-approval-next-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.pending_idx, 1);
        assert!(app_entity.read(cx).doc.title.contains("2 of 3"));

        // Alt+Y approves b.md and advances to remaining 2
        window.press("alt-y", cx);
        window.render_frame(cx);
        assert!(ws_story.join("b.md").is_file());
        assert!(!ws_story.join("a.md").is_file());
        assert_eq!(app_entity.read(cx).workspace.pending_approvals.len(), 2);

        // Alt+Shift+Y approves all remaining (a.md and c.md)
        window.press("alt-shift-y", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.pending_approvals.is_empty());
        assert_eq!(std::fs::read_to_string(ws_story.join("a.md")).unwrap(), "# Alpha\n");
        assert_eq!(std::fs::read_to_string(ws_story.join("b.md")).unwrap(), "# Beta\n");
        assert_eq!(std::fs::read_to_string(ws_story.join("c.md")).unwrap(), "# Gamma\n");

        // 5. `/scaffold business` on a fresh workspace creates all business planning files & opens executive summary
        app_entity.update(cx, |app, cx| {
            let biz_str = ws_biz.to_string_lossy().to_string();
            app.workspace.dir_input
                .update(cx, |inp, cx| inp.set_value(biz_str, window, cx));
            app.attach_workspace_from_input(window, cx);
            app.set_prompt_text_at("/scaffold business".to_string(), 18, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert!(ws_biz.join("01-executive-summary.md").is_file());
        assert!(ws_biz.join("05-financials.csv").is_file());
        assert!(ws_biz.join("assumptions.yaml").is_file());
        assert!(ws_biz.join("glossary.md").is_file());
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("01-executive-summary.md")
        );

        // 6. Lexicon search: Backspace works cleanly inside search box, and misspellings show
        //    selectable "Did you mean…" list -> Enter picks word -> lists & navigates synonyms!
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(String::new(), 0, true, window, cx);
        });
        window.press("alt-l", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).lexicon_search_focused(window, cx));
        app_entity.update(cx, |app, cx| {
            app.lexicon.search_input
                .update(cx, |inp, cx| inp.set_value("brghtx", window, cx));
        });
        window.press("backspace", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).lexicon.open,
            "Backspace inside search box must not close or accept synonym"
        );
        assert_eq!(
            app_entity.read(cx).lexicon.search_input.read(cx).value().as_str(),
            "brght"
        );
        // Submit misspelled "brght" -> shows fuzzy suggestions with "bright" at index 0
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .lexicon.suggestions
                .first()
                .map(String::as_str),
            Some("bright")
        );
        assert!(window.find("lexicon-didyoumean-0").visible());
        // Press Enter to pick "bright" -> clears suggestions and lists synonyms to navigate!
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).lexicon.suggestions.is_empty());
        assert_eq!(
            app_entity.read(cx).active_lexicon_word().as_deref(),
            Some("bright")
        );
        assert!(app_entity.read(cx).lexicon.candidates.len() >= 2);
        window.press("down", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).lexicon.selected_idx, 1);
        let picked_syn = app_entity.read(cx).lexicon.candidates[0].word.clone();
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).lexicon.open);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_str(),
            picked_syn.as_str()
        );

        // 7. Alt+E quick-undo toggle: unchanged Alt+E clears/restores prompt; edited Alt+E warns & keeps edits
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(String::new(), 0, true, window, cx);
        });
        window.press("alt-e", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.editing_file.as_deref(),
            Some("01-executive-summary.md")
        );
        assert!(!app_entity.read(cx).prompt.input.read(cx).value().is_empty());
        // Pressing Alt+E again with NO edits clears prompt & exits editor mode cleanly
        window.press("alt-e", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.editing_file.is_none());
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).value().as_str(), "");

        // Open again with Alt+E, make an edit, then press Alt+E -> warns & suggests Ctrl+L!
        window.press("alt-e", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.editing_file.is_some());
        app_entity.update(cx, |app, cx| {
            let mut cur = app.prompt.input.read(cx).value().to_string();
            cur.push_str("\n- Edited line\n");
            app.set_prompt_text_at(cur, 0, true, window, cx);
        });
        window.press("alt-e", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).workspace.editing_file.is_some(),
            "Alt+E must NOT discard unsaved edits"
        );
        assert!(
            app_entity.read(cx).status_text.contains("Ctrl+L"),
            "Status warning should suggest Ctrl+L, got: {}",
            app_entity.read(cx).status_text
        );
        // Ctrl+L still discards cleanly
        window.press("ctrl-l", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.editing_file.is_none());

        // 8. Alt+L focus & Esc reliability: clicking buttons inside popover OR opening in Vim Insert/Normal
        //    must always close cleanly on Esc without needing the mouse!
        app_entity.update(cx, |app, cx| {
            app.prompt.vim_enabled = true;
            app.prompt.vim.mode = VimMode::Insert;
            app.set_prompt_text_at("bright".to_string(), 3, true, window, cx);
        });
        window.press("alt-l", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).lexicon.open);
        // Click interactive elements inside the popover (hop + back link), then press Esc -> must close!
        window.click("lexicon-hop-0", cx);
        window.render_frame(cx);
        window.click("lexicon-back-link", cx);
        window.render_frame(cx);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            !app_entity.read(cx).lexicon.open,
            "Esc must close Lexicon popover even after interacting in Vim Insert mode"
        );
        // Also verify Esc closes when opened on empty prompt (search input focused) after pressing Enter
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(String::new(), 0, true, window, cx);
        });
        window.press("alt-l", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.lexicon.search_input
                .update(cx, |inp, cx| inp.set_value("bright", window, cx));
        });
        window.press("enter", cx);
        window.render_frame(cx);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            !app_entity.read(cx).lexicon.open,
            "Esc must close Lexicon popover after Enter search"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}



#[gpui_kit::test]
fn phase11_readonly_pdf_and_html_viewers_breadcrumb_navigation_and_context(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-phase11-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // Build a valid 3-page PDF 1.4 fixture
    let pdf_bytes = {
        let pages = [
            "Executive Overview - Launch Plan 2026",
            "Financial Highlights: Year 1 Revenue $1,010,400",
            "Go-to-Market Roadmap: Q4 Holiday Campaign",
        ];
        let mut objs: Vec<Vec<u8>> = Vec::new();
        objs.push(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec());
        objs.push(
            b"2 0 obj\n<< /Type /Pages /Kids [4 0 R 6 0 R 8 0 R] /Count 3 >>\nendobj\n"
                .to_vec(),
        );
        objs.push(
            b"3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n"
                .to_vec(),
        );
        for (i, text) in pages.iter().enumerate() {
            let p_id = 4 + i * 2;
            let c_id = p_id + 1;
            let stream = format!("BT /F1 12 Tf 54 740 Td ({text}) Tj ET\n");
            objs.push(
                format!(
                    "{p_id} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {c_id} 0 R >>\nendobj\n"
                )
                .into_bytes(),
            );
            objs.push(
                format!(
                    "{c_id} 0 obj\n<< /Length {} >>\nstream\n{stream}endstream\nendobj\n",
                    stream.len()
                )
                .into_bytes(),
            );
        }
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0usize];
        for o in &objs {
            offsets.push(out.len());
            out.extend_from_slice(o);
        }
        let xref = out.len();
        out.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes(),
        );
        for off in &offsets[1..] {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                offsets.len()
            )
            .as_bytes(),
        );
        out
    };
    std::fs::write(ws_dir.join("summary.pdf"), pdf_bytes).unwrap();

    let html_doc = r#"<!DOCTYPE html>
<html>
<head><title>PNW Coffee Brief</title></head>
<body>
  <h1>Market Brief &mdash; 2026</h1>
  <section id="takeaways">
<h2>Executive Takeaways</h2>
<ul><li>Growth hit <strong>14.8% YoY</strong>.</li></ul>
  </section>
  <section id="competitors">
<h2>Competitor Snapshot</h2>
<table>
  <thead><tr><th>Roaster</th><th>Price</th></tr></thead>
  <tbody><tr><td>Aether</td><td>$21.00</td></tr></tbody>
</table>
  </section>
</body>
</html>"#;
    std::fs::write(ws_dir.join("brief.html"), html_doc).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Reader", DEFAULT_OLLAMA_URL, "gemma4:latest")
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
        // 1. Open read-only 3-page PDF -> viewer, Dataspace Breadcrumb, page navigation, read-only guard
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("summary.pdf", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-pdf-viewer").visible());
        assert!(window.find("pdf-page-select").visible());
        assert!(
            window.try_find("ws-doc-edit-btn").is_none(),
            "Read-only PDF must hide Edit button"
        );
        {
            let app = app_entity.read(cx);
            let pdf = app.doc.active_pdf.as_ref().unwrap();
            assert_eq!(pdf.page_count(), 3);
            assert_eq!(app.doc.active_pdf_page, 0);
            assert!(app.prompt.cached_doc_structures.iter().any(|s| s == "page[2]"));
        }

        // Next page button -> Page 2; `/go page[3]` -> Page 3
        window.click("pdf-page-next-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_pdf_page, 1);
        assert!(app_entity.read(cx).doc.content.contains("1,010,400"));

        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/go page[3]".to_string(), 11, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_pdf_page, 2);
        assert!(app_entity.read(cx).doc.content.contains("Go-to-Market"));

        // Dataspace Breadcrumb picker (`summary.pdf / Page 1 / 3`) jumps back to Page 1
        window.click("pdf-page-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::PdfPage)
        );
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input
                .update(cx, |inp, cx| inp.set_value("Page 1", window, cx));
            app.recompute_picker_matches(cx);
        });
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_pdf_page, 0);

        // Read-only guard blocks Alt+E and LLM write proposals on PDF
        window.press("alt-e", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.editing_file.is_none());
        app_entity.update(cx, |app, cx| {
            app.propose_or_apply_ws_write(
                ProposedFileWrite {
                    rel_path: "summary.pdf".into(),
                    new_content: "overwrite".into(),
                },
                cx,
            );
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.pending_approvals.is_empty());
        assert!(app_entity.read(cx).status_text.contains("read-only"));

        // 2. Open read-only HTML -> Rendered view, Dataspace Breadcrumb sections, Raw HTML flip
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("brief.html", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-html-viewer").visible());
        assert!(window.find("html-section-select").visible());
        assert!(window.try_find("ws-doc-edit-btn").is_none());
        {
            let app = app_entity.read(cx);
            let html = app.doc.active_html.as_ref().unwrap();
            assert_eq!(html.sections.len(), 3);
            assert!(app.doc.content.contains("| Roaster | Price |"));
            assert!(app.prompt.cached_doc_structures.iter().any(|s| s == "section[competitors]"));
            assert!(!app.prompt.cached_doc_structures.iter().any(|s| s == "page[2]"));
        }

        // `/go section[competitors]` focuses just Competitor Snapshot and reveals Show All button
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/go section[competitors]".to_string(), 24, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_html_section, Some(2));
        assert!(window.find("html-show-all-btn").visible());
        window.click("html-show-all-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_html_section, None);

        // Unified Rich toggle (`Ctrl+Shift+R`) flips Rendered HTML <-> Raw HTML source!
        window.press("ctrl-shift-r", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-html-viewer").is_none());
        assert!(
            app_entity
                .read(cx)
                .doc.raw_state
                .read(cx)
                .value()
                .contains("<!DOCTYPE html>")
        );
        window.press("ctrl-shift-r", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-html-viewer").visible());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}



#[gpui_kit::test]
fn phase12_polished_pdf_and_html_export_presets_and_preview(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-phase12-export-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(ws_dir.join("chapters")).unwrap();

    let biz_md = "\
# Aether Roasters — Growth Plan

> Direct-trade specialty coffee for the Pacific Northwest.

## Revenue Model

| Quarter | Revenue | Margin |
| --- | ---: | ---: |
| Q1 | $142,000 | 64.2% |
| Q2 | $188,500 | 67.8% |

## Key Milestones

- Launch Seattle roastery
- Wholesale cafe distribution
";
    std::fs::write(ws_dir.join("plan.md"), biz_md).unwrap();
    std::fs::write(
        ws_dir.join("chapters/01-opening.md"),
        "# Chapter 1: Harbor Mist\n\nOpening line.\n\nSecond indented prose paragraph.\n",
    )
    .unwrap();
    std::fs::write(
        ws_dir.join("chapters/02-crossing.md"),
        "# Chapter 2: Crossing\n\nThe ferry bells rang twice.\n",
    )
    .unwrap();

    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Export", DEFAULT_OLLAMA_URL, "gemma4:latest")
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
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("plan.md", Some(window), cx);
        });
        window.render_frame(cx);

        // 1. Export dropdown button is visible and opens PickerKind::ExportDoc
        assert!(window.find("ws-doc-export-btn").visible());
        window.click("ws-doc-export-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, Some(PickerKind::ExportDoc));
        window.press("escape", cx);
        window.render_frame(cx);

        // 2. `/export html business exports/plan.html` creates standalone HTML & opens it in HTML Viewer!
        app_entity.update(cx, |app, cx| {
            let cmd = "/export html business exports/plan.html".to_string();
            app.set_prompt_text_at(cmd.clone(), cmd.len(), true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert!(ws_dir.join("exports/plan.html").is_file());
        assert!(window.find("jinrai-html-viewer").visible());
        let html_out = std::fs::read_to_string(ws_dir.join("exports/plan.html")).unwrap();
        assert!(html_out.contains("class=\"cover\""));
        assert!(html_out.contains("$188,500"));

        // 3. `/export pdf business plan.md exports/plan.pdf` creates multi-page PDF & opens it in PDF Viewer!
        app_entity.update(cx, |app, cx| {
            let cmd = "/export pdf business plan.md exports/plan.pdf".to_string();
            app.set_prompt_text_at(cmd.clone(), cmd.len(), true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert!(ws_dir.join("exports/plan.pdf").is_file());
        assert!(window.find("jinrai-pdf-viewer").visible());
        assert!(window.find("pdf-page-select").visible());
        {
            let app = app_entity.read(cx);
            let pdf = app.doc.active_pdf.as_ref().unwrap();
            assert!(pdf.page_count() >= 2);
            assert!(pdf.pages[0].text.contains("EXECUTIVE DOCUMENT"));
            assert!(pdf.pages[1].text.contains("$188,500"));
        }

        // 4. `/export pdf all` compiles all `chapters/*.md` into Manuscript PDF with chapter page breaks!
        app_entity.update(cx, |app, cx| {
            let cmd = "/export pdf all".to_string();
            app.set_prompt_text_at(cmd.clone(), cmd.len(), true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert!(ws_dir.join("manuscript-export.pdf").is_file());
        {
            let app = app_entity.read(cx);
            let pdf = app.doc.active_pdf.as_ref().unwrap();
            assert!(pdf.page_count() >= 2);
            assert!(pdf.pages[0].text.contains("Harbor Mist"));
            assert!(pdf.pages[1].text.contains("Crossing"));
        }
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}



#[gpui_kit::test]
fn snippet_resave_raw_view_flush_and_md_section_approval_diff(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-commit-regressions-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    let xml_src = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<order id=\"ORD-402\">\n  <customer id=\"CUST-88\">\n    <name>Ada Lovelace</name>\n  </customer>\n</order>\n";
    std::fs::write(ws_dir.join("order.xml"), xml_src).unwrap();

    let md_src = "# Spec\n\nIntro.\n\n## Details\n\nOriginal details.\n";
    std::fs::write(ws_dir.join("spec.md"), md_src).unwrap();

    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Regress", DEFAULT_OLLAMA_URL, "gemma4:latest")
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
        // 1. XML snippet pluck -> Save-in-place renaming attribute CUST-88 -> CUST-80 -> second Commit updates name cleanly!
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("order.xml", Some(window), cx);
            app.start_edit_ws_snippet_in_prompt(Some("<customer>"), window, cx);
        });
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            let v1 = app
                .prompt.input
                .read(cx)
                .value()
                .to_string()
                .replace("CUST-88", "CUST-80");
            app.set_prompt_text_at(v1.clone(), v1.len(), true, window, cx);
            app.save_ws_file_from_prompt(false, false, window, cx);
        });
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            let v2 = app
                .prompt.input
                .read(cx)
                .value()
                .to_string()
                .replace("Ada Lovelace", "Grace Hopper");
            app.set_prompt_text_at(v2.clone(), v2.len(), true, window, cx);
            app.save_ws_file_from_prompt(true, false, window, cx);
        });
        window.render_frame(cx);
        let disk_xml = std::fs::read_to_string(ws_dir.join("order.xml")).unwrap();
        assert!(disk_xml.contains("<customer id=\"CUST-80\">"));
        assert!(disk_xml.contains("    <name>Grace Hopper</name>"));
        assert!(!disk_xml.contains("      <name>"), "XML re-indent must not double-indent");

        // 2. Focused Markdown section + LLM Approval diff (never sliced/corrupted!) + Raw view flush!
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("spec.md", Some(window), cx);
            app.jump_to_structured_target("#details", cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, Some(1));
        // Flip to Raw view (`Ctrl+Shift+R`) then queue an LLM proposal (simulating stream completion with window = None)
        window.press("ctrl-shift-r", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.propose_or_apply_ws_write(
                ProposedFileWrite {
                    rel_path: "spec.md".into(),
                    new_content: "# Spec\n\nIntro.\n\n## Details\n\nUpdated details via LLM.\n"
                        .into(),
                },
                cx,
            );
        });
        window.render_frame(cx);
        // Approval Queue MUST be visible AND Raw view MUST flush the diff immediately on render!
        assert_eq!(app_entity.read(cx).workspace.pending_approvals.len(), 1);
        assert!(
            app_entity
                .read(cx)
                .doc.raw_state
                .read(cx)
                .value()
                .contains("Updated details via LLM")
        );
        // Approve via Alt+Y -> disk updates, Raw view flushes, and Markdown section view refreshes cleanly!
        window.press("alt-y", cx);
        window.render_frame(cx);
        let disk_md = std::fs::read_to_string(ws_dir.join("spec.md")).unwrap();
        assert!(disk_md.contains("Updated details via LLM."));
        assert!(
            app_entity
                .read(cx)
                .doc.raw_state
                .read(cx)
                .value()
                .contains("Updated details via LLM.")
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}



#[gpui_kit::test]
fn phase13_readonly_pptx_and_odp_slide_deck_viewer_navigation_and_context(
    cx: &mut TestAppContext,
) {
    use std::io::Write;
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gpui-phase13-deck-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    let write_zip = |path: &std::path::Path, entries: &[(&str, &str)]| {
        let f = std::fs::File::create(path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, body) in entries {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(body.as_bytes()).unwrap();
        }
        zw.finish().unwrap();
    };

    // 3-slide PPTX deck with bullets, speaker notes, and media ref
    write_zip(
        &ws_dir.join("investor_deck.pptx"),
        &[
            (
                "ppt/presentation.xml",
                r#"<?xml version="1.0"?><p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId1"/><p:sldId id="257" r:id="rId2"/><p:sldId id="258" r:id="rId3"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide3.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                r#"<?xml version="1.0"?><p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Aether Coffee Roasters</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Seed pitch deck</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/hero.png"/></Relationships>"#,
            ),
            (
                "ppt/notesSlides/notesSlide1.xml",
                r#"<?xml version="1.0"?><p:notes xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Open with origin story.</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>"#,
            ),
            (
                "ppt/slides/slide2.xml",
                r#"<?xml version="1.0"?><p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Traction &amp; Margins</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>68.4% blended gross margin</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
            ),
            (
                "ppt/slides/slide3.xml",
                r#"<?xml version="1.0"?><p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>The Ask</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>$350k seed round</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
            ),
        ],
    );

    // 2-slide ODP deck with speaker notes
    write_zip(
        &ws_dir.join("roadmap.odp"),
        &[(
            "content.xml",
            r#"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:presentation><draw:page draw:name="S1"><draw:frame presentation:class="title"><draw:text-box><text:p>Q3 Roadmap</text:p></draw:text-box></draw:frame><draw:frame presentation:class="outline"><draw:text-box><text:p>Ship Jinrai Phase 13</text:p></draw:text-box></draw:frame><presentation:notes><draw:frame presentation:class="notes"><draw:text-box><text:p>Highlight zero-bloat Rust parser.</text:p></draw:text-box></draw:frame></presentation:notes></draw:page><draw:page draw:name="S2"><draw:frame presentation:class="title"><draw:text-box><text:p>Next Milestones</text:p></draw:text-box></draw:frame><draw:frame presentation:class="outline"><draw:text-box><text:p>Table Editor discussion</text:p></draw:text-box></draw:frame></draw:page></office:presentation></office:body></office:document-content>"#,
        )],
    );

    let db_path = tmp_dir.join("jinrai-test.db");
    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Decks", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .update_session_workspace(&s1.id, Some(&ws_dir.to_string_lossy()), false, None)
        .unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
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
        // 1. Open investor_deck.pptx
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("investor_deck.pptx", Some(window), cx);
        });
        window.render_frame(cx);

        assert!(window.find("jinrai-deck-viewer").visible());
        assert!(window.find("deck-slide-select").visible());
        assert!(window.find("deck-toggle-notes-btn").visible());
        assert!(
            window.try_find("ws-doc-edit-btn").is_none(),
            "Edit button must be hidden on read-only slide decks"
        );

        {
            let app = app_entity.read(cx);
            let deck = app.doc.active_deck.as_ref().unwrap();
            assert_eq!(deck.slide_count(), 3);
            assert_eq!(app.doc.active_deck_slide, 0);
            assert!(app.doc.content.contains("Aether Coffee Roasters"));
            assert!(app.doc.content.contains("Open with origin story."));
            assert!(app.doc.content.contains("hero.png"));
            assert!(app.prompt.cached_doc_structures.iter().any(|s| s == "slide[1]"));
            assert!(app.prompt.cached_doc_structures.iter().any(|s| s == "slide[3]"));
        }

        // 2. Toggle Speaker Notes OFF then ON
        window.click("deck-toggle-notes-btn", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).doc.active_deck_show_notes);
        assert!(!app_entity.read(cx).doc.content.contains("Open with origin story."));
        window.click("deck-toggle-notes-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).doc.active_deck_show_notes);
        assert!(app_entity.read(cx).doc.content.contains("Open with origin story."));

        // 3. Navigate slides via Next button -> Slide 2, `/path s.3` -> Slide 3, `/page prev` -> Slide 2
        window.click("deck-slide-next-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_deck_slide, 1);
        assert!(app_entity.read(cx).doc.content.contains("Traction & Margins"));

        app_entity.update(cx, |app, cx| {
            app.jump_to_structured_target("s.3", cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_deck_slide, 2);
        assert!(app_entity.read(cx).doc.content.contains("$350k seed round"));

        app_entity.update(cx, |app, cx| {
            app.jump_to_page_or_section("prev", Some(window), cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_deck_slide, 1);

        // 4. Ctrl+Shift+R flips Formatted Slide <-> Plain Text
        window.press("ctrl-shift-r", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).results.markdown_formatted);
        assert!(
            app_entity
                .read(cx)
                .doc.raw_state
                .read(cx)
                .value()
                .contains("=== Slide 2 / 3 ===")
        );
        window.press("ctrl-shift-r", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).results.markdown_formatted);

        // 5. Read-only guards block Alt+E and LLM write proposals on .pptx
        window.press("alt-e", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.editing_file.is_none());
        assert!(app_entity.read(cx).status_text.contains("read-only"));

        app_entity.update(cx, |app, cx| {
            app.propose_or_apply_ws_write(
                ProposedFileWrite {
                    rel_path: "investor_deck.pptx".into(),
                    new_content: "overwrite".into(),
                },
                cx,
            );
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.pending_approvals.is_empty());

        // 6. Open .odp deck + export deck handout to PDF!
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("roadmap.odp", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-deck-viewer").visible());
        assert_eq!(app_entity.read(cx).doc.active_deck.as_ref().unwrap().slide_count(), 2);
        assert!(
            app_entity
                .read(cx)
                .doc.content
                .contains("Highlight zero-bloat Rust parser.")
        );

        // Export ODP deck directly into a PDF handout via Phase 12 exporter!
        let export_res = app_entity.update(cx, |app, cx| {
            app.run_workspace_export(ExportFormat::Pdf, "", Some(window), cx)
        });
        window.render_frame(cx);
        let summary = export_res.expect("exporting .odp handout to PDF should succeed");
        let out_rel = summary.rsplit("→ ").next().unwrap().trim();
        assert!(out_rel.ends_with(".pdf"));
        assert!(ws_dir.join(out_rel).is_file());
        // Exported PDF automatically opens in Jinrai's PDF viewer with 2+ pages
        let pdf = app_entity.read(cx).doc.active_pdf.as_ref().unwrap().clone();
        assert!(pdf.page_count() >= 2);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn phase19_workspace_fts5_search_pin_tray_and_disk_watcher(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::base::init(cx);
        gpui_kit::component::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai-phase19-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_dir = tmp_dir.join("workspace");
    std::fs::create_dir_all(&ws_dir).unwrap();

    std::fs::write(
        ws_dir.join("spec.md"),
        "# Overview\nHigh-level architecture.\n\n## Security\nZero-trust cryptography and sandboxing.\n",
    )
    .unwrap();
    std::fs::write(
        ws_dir.join("budget.csv"),
        "Department,Quarterly\nEngineering,42500\nMarketing,19000\n",
    )
    .unwrap();
    std::fs::write(ws_dir.join("notes.md"), "# Notes\nInitial draft v1.\n").unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let sess = store
        .create_session("Phase19", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .update_session_workspace(
            &sess.id,
            Some(&ws_dir.to_string_lossy()),
            true,
            Some("notes.md"),
        )
        .unwrap();
    let _u1 = store
        .append_turn(&sess.id, "user", "Review architecture", "", "")
        .unwrap();
    let a1 = store
        .append_turn(
            &sess.id,
            "assistant",
            "Looks solid.",
            "",
            "gemma4:latest",
        )
        .unwrap();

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
        window.render_frame(cx);

        // 1. Pin Tray is hidden when empty
        assert!(window.try_find("jinrai-pin-tray").is_none());

        // 2. Ctrl+Shift+F searches Guides + Workspace + Sessions + Metadata together by default (`All` scope tab)
        app_entity.update(cx, |app, cx| {
            app.open_global_search(window, cx);
            app.results.global_search_input.update(cx, |inp, cx| {
                inp.set_value("cryptography", window, cx);
            });
            app.recompute_global_search(cx);
        });
        window.render_frame(cx);
        assert!(window.find("gsearch-scope-tabs").visible());
        assert_eq!(
            app_entity.read(cx).results.global_search_scope,
            GlobalSearchScope::All
        );
        assert_eq!(app_entity.read(cx).results.global_search_ws_hits.len(), 1);
        assert_eq!(
            app_entity.read(cx).results.global_search_ws_hits[0].canonical_address(),
            "spec.md::Security"
        );
        assert!(window.find("gsearch-ws-hit-0").visible());
        assert!(window.find("gsearch-ws-pin-0").visible());

        // Optional inline prefix `ws:` / `chat:` / `meta:` narrows on demand
        app_entity.update(cx, |app, cx| {
            app.results.global_search_input.update(cx, |inp, cx| {
                inp.set_value("meta: gemma4", window, cx);
            });
            app.recompute_global_search(cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).results.global_search_ws_hits.is_empty());
        assert_eq!(app_entity.read(cx).results.global_search_hits.len(), 1);
        assert_eq!(app_entity.read(cx).results.global_search_hits[0].role, "settings");

        // Restore unified workspace query and pin directly from search hit
        app_entity.update(cx, |app, cx| {
            app.results.global_search_input.update(cx, |inp, cx| {
                inp.set_value("cryptography", window, cx);
            });
            app.recompute_global_search(cx);
        });
        window.render_frame(cx);

        // Pin directly from search hit, then accept the hit to jump to spec.md::Security
        window.click("gsearch-ws-pin-0", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.pinned_context.len(), 1);
        assert_eq!(
            app_entity.read(cx).workspace.pinned_context[0].canonical_address(),
            "spec.md::Security"
        );
        assert!(window.find("jinrai-pin-tray").visible());
        assert!(window.find("jinrai-pin-chip-0").visible());

        app_entity.update(cx, |app, cx| {
            app.accept_workspace_search_hit(0, window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("spec.md")
        );
        assert!(app_entity.read(cx).doc.active_md_section.is_some());

        // 3. Slash commands `/pin` & `/unpin` + breadcrumb Pin button + fork inheritance
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/pin budget.csv".to_string(), 15, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.pinned_context.len(), 2);
        assert_eq!(
            app_entity.read(cx).workspace.pinned_context[1].canonical_address(),
            "budget.csv"
        );

        // Forking session inherits persisted pins cleanly!
        app_entity.update(cx, |app, cx| {
            app.fork_session_at_turn_by_id(&a1.id, window, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.pinned_context.len(), 2);

        // Switch back to original session and unpin via `/unpin`
        app_entity.update(cx, |app, cx| {
            app.select_session(sess.id.clone(), window, cx);
            app.set_prompt_text_at("/unpin spec.md::Security".to_string(), 24, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.pinned_context.len(), 1);
        assert_eq!(
            app_entity.read(cx).workspace.pinned_context[0].canonical_address(),
            "budget.csv"
        );

        // Clear pins hides the Pin Tray completely
        window.click("jinrai-pin-clear-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.pinned_context.is_empty());
        assert!(window.try_find("jinrai-pin-tray").is_none());

        // 4. Smart 1.5s Disk Watcher: silent reload in view-only mode vs conflict banner while editing!
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("notes.md", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).doc.content.contains("Initial draft v1."));

        // External write while viewing -> silent reload + status note
        std::fs::write(
            ws_dir.join("notes.md"),
            "# Notes\nExternally updated from Neovim v2!\n",
        )
        .unwrap();
        app_entity.update(cx, |app, cx| {
            let diff = app.check_workspace_disk_changes(Some(window), cx);
            assert_eq!(diff.modified, vec!["notes.md"]);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).doc.content.contains("Externally updated from Neovim v2!"));
        assert!(app_entity.read(cx).workspace.disk_conflict_file.is_none());
        assert!(app_entity.read(cx).status_text.contains("Reloaded notes.md from disk"));

        // Enter Prompt edit mode (Alt+E), then modify notes.md externally -> conflict banner!
        app_entity.update(cx, |app, cx| {
            app.start_edit_ws_file_in_prompt(None, window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.editing_file.as_deref(),
            Some("notes.md")
        );

        std::fs::write(
            ws_dir.join("notes.md"),
            "# Notes\nConflicting external write v3 with extra text!\n",
        )
        .unwrap();
        app_entity.update(cx, |app, cx| {
            app.check_workspace_disk_changes(Some(window), cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.disk_conflict_file.as_deref(),
            Some("notes.md")
        );
        assert!(window.find("jinrai-doc-disk-conflict").visible());
        assert!(window.find("doc-disk-reload-btn").visible());
        assert!(window.find("doc-disk-keep-btn").visible());

        // Click "Keep My Edits" -> dismisses conflict banner and keeps edit session alive
        window.click("doc-disk-keep-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.disk_conflict_file.is_none());
        assert_eq!(
            app_entity.read(cx).workspace.editing_file.as_deref(),
            Some("notes.md")
        );

        // External write v4 -> click "Reload from Disk" -> exits edit & loads v4!
        std::fs::write(
            ws_dir.join("notes.md"),
            "# Notes\nFinal authoritative external write v4 from disk!\n",
        )
        .unwrap();
        app_entity.update(cx, |app, cx| {
            app.check_workspace_disk_changes(Some(window), cx);
        });
        window.render_frame(cx);
        window.click("doc-disk-reload-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.disk_conflict_file.is_none());
        assert!(app_entity.read(cx).workspace.editing_file.is_none());
        assert!(
            app_entity
                .read(cx)
                .doc
                .content
                .contains("Final authoritative external write v4 from disk!")
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn zen_proofread_real_diffs_anti_hallucination_noop_and_yolo_sync(cx: &mut TestAppContext) {
    cx.background_executor.allow_parking();
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    // Spin up a real local mock Ollama server so `run_ai_drawer_command("/proofread")` runs
    // through the exact HTTP streaming, proposal extraction, diffing, and UI update pipeline!
    let mock_replies: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::from([
            // 1. Hallucinated commentary-only reply (claims edits, returns NO file block!)
            "I have proofread your document and fixed all spelling and grammar issues!".to_string(),
            // 2. No-op reply (returns exact unchanged draft verbatim inside jinrai-file)
            "Looks great!\n\n````jinrai-file path=\"notes.md\"\n# Draft\nThis is an test of the the prose.\n````\n".to_string(),
            // 3. Real proofread edit in Approval mode (2 distinct word changes via ```markdown fallback)
            "- Fixed `an test` -> `a test` and removed duplicate `the`.\n\n```markdown\n# Draft\nThis is a test of the prose.\n```\n".to_string(),
            // 4. Real proofread edit in YOLO mode (jinrai-file block)
            "- Sharpened opening sentence.\n\n````jinrai-file path=\"notes.md\"\n# Draft\nThis is a crisp test of the prose.\n````\n".to_string(),
        ])));
    let captured_requests: std::sync::Arc<std::sync::Mutex<Vec<String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mock_port = listener.local_addr().unwrap().port();
    let mock_url = format!("http://127.0.0.1:{mock_port}");
    let replies_srv = mock_replies.clone();
    let reqs_srv = captured_requests.clone();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            let mut expected_len: Option<usize> = None;
            let mut header_end: Option<usize> = None;
            loop {
                match stream.read(&mut tmp) {
                    Ok(0) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&tmp[..n]);
                        if header_end.is_none()
                            && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
                        {
                            header_end = Some(pos + 4);
                            let hdr = String::from_utf8_lossy(&buf[..pos]);
                            for line in hdr.lines() {
                                if let Some((k, v)) = line.split_once(':')
                                    && k.trim().eq_ignore_ascii_case("content-length")
                                {
                                    expected_len = v.trim().parse::<usize>().ok();
                                }
                            }
                        }
                        if let (Some(he), Some(cl)) = (header_end, expected_len)
                            && buf.len() >= he + cl
                        {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let body_str = header_end
                .map(|he| String::from_utf8_lossy(&buf[he..]).to_string())
                .unwrap_or_default();
            reqs_srv.lock().unwrap().push(body_str);

            let content = replies_srv
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_default();
            let esc_json = |s: &str| {
                let mut out = String::with_capacity(s.len() + 16);
                for ch in s.chars() {
                    match ch {
                        '\\' => out.push_str("\\\\"),
                        '"' => out.push_str("\\\""),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        c => out.push(c),
                    }
                }
                out
            };
            let chunk1 = format!(
                "{{\"model\":\"mock-llm\",\"message\":{{\"role\":\"assistant\",\"content\":\"{}\"}},\"done\":false}}",
                esc_json(&content)
            );
            let chunk2 = "{\"model\":\"mock-llm\",\"message\":{\"role\":\"assistant\",\"content\":\"\"},\"done\":true,\"prompt_eval_count\":20,\"eval_count\":12}";
            let payload = format!("{chunk1}\n{chunk2}\n");
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                payload.len(),
                payload
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-zen-proofread-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    let initial_draft = "# Draft\nThis is an test of the the prose.\n";
    std::fs::write(ws_dir.join("notes.md"), initial_draft).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.ollama.default_url = mock_url.clone();
    if let Some(p) = cfg
        .providers
        .llm
        .iter_mut()
        .find(|p| p.id == cfg.providers.default_llm_id)
    {
        p.base_url = mock_url.clone();
    }
    let store = JinraiStore::open(&tmp_dir.join("jinrai.db")).unwrap();
    let sess = store
        .create_session("ZenProofread", &mock_url, "mock-llm")
        .unwrap();
    store
        .update_session_workspace(
            &sess.id,
            Some(&ws_dir.to_string_lossy()),
            true,
            Some("notes.md"),
        )
        .unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity_opt: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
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
            app.llm.selected_model = "mock-llm".to_string();
            app
        });
        app_entity_opt = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity_opt.unwrap();

    let wait_drawer_idle = |cx: &mut TestAppContext| {
        for _ in 0..200 {
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(15));
            let busy = cx.read(|cx| app_entity.read(cx).ai_drawer.busy);
            if !busy {
                break;
            }
        }
    };

    // Enter Zen Mode, open AI Companion (`Ctrl+I`), capture center column anchor X for zero-CLS check
    let center_x_before = cx
        .update_window(window_handle.into(), |_, window, cx| {
            window.press("ctrl-alt-z", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).layout.zen_mode);
            assert_eq!(
                app_entity.read(cx).workspace.editing_file.as_deref(),
                Some("notes.md")
            );
            window.press(if cfg!(target_os = "macos") { "cmd-alt-i" } else { "alt-i" }, cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).ai_drawer.open);
            let b = window.find("jinrai-zen-column").bounds();
            // 1. Click real "Proofread" button -> mock #1 returns commentary-only hallucination!
            window.click("ai-drawer-proofread-btn", cx);
            window.render_frame(cx);
            b.origin.x
        })
        .unwrap();

    wait_drawer_idle(cx);

    // Assert #1: Anti-hallucination guardrail caught commentary-only reply cleanly!
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let app = app_entity.read(cx);
        assert!(
            app.workspace.pending_approvals.is_empty(),
            "commentary-only reply must NOT queue a fake approval"
        );
        assert!(
            app.ai_drawer
                .reply_raw
                .contains("No document changes were queued or applied"),
            "Companion must honestly warn when AI made no actual edit: {}",
            app.ai_drawer.reply_raw
        );
        assert_eq!(
            app.prompt.input.read(cx).value().as_str(),
            initial_draft,
            "editor content must remain untouched"
        );
        // Verify the request sent to LLM actually ran the editorial proofread prompt (NOT raw `/proofread`!)
        let reqs = captured_requests.lock().unwrap();
        assert_eq!(reqs.len(), 1);
        assert!(reqs[0].contains("PRESERVE THE WRITER'S VOICE"));
        assert!(reqs[0].contains("BE STRICTLY TRUTHFUL ABOUT EDITS"));
        assert!(reqs[0].contains("jinrai-file"));
        assert!(!reqs[0].contains("\"content\":\"/proofread\""));

        // 2. Click "Proofread" again -> mock #2 returns verbatim identical file (0-line no-op)!
        window.click("ai-drawer-proofread-btn", cx);
        window.render_frame(cx);
    })
    .unwrap();

    wait_drawer_idle(cx);

    // Assert #2: No-op honesty — 0-line diff is NOT queued and clearly reported!
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let app = app_entity.read(cx);
        assert!(
            app.workspace.pending_approvals.is_empty(),
            "verbatim identical proposal must NOT queue a phantom (+0/-0) diff"
        );
        assert!(
            app.ai_drawer
                .reply_raw
                .contains("No changes were applied"),
            "Companion must honestly report 0 lines changed: {}",
            app.ai_drawer.reply_raw
        );

        // 3. Click "Proofread" again -> mock #3 returns real edit via ```markdown fallback!
        window.click("ai-drawer-proofread-btn", cx);
        window.render_frame(cx);
    })
    .unwrap();

    wait_drawer_idle(cx);

    // Assert #3: In-place Editorial Redline opens right on the centered writing sheet (NO code diff!),
    // preserves 0px CLS, supports keyboard cherry-picking, updates live buffer only (user saves with Ctrl+S)!
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let app = app_entity.read(cx);
        assert!(
            app.workspace.pending_approvals.is_empty(),
            "Zen prose proofread must use in-place redline, NOT coder pending_approvals diff"
        );
        assert!(
            !app.layout.zen_preview_open,
            "In-place Zen redline must NOT pop open a left code-diff pane"
        );
        assert!(window.try_find("jinrai-zen-approval-bar").is_none());
        assert!(window.find("jinrai-zen-redline").visible());
        assert!(window.find("jinrai-zen-redline-bar").visible());
        assert!(window.find("jinrai-zen-redline-active-pill").visible());
        let rl = app.workspace.zen_redline.as_ref().unwrap();
        assert_eq!(rl.redline.change_count, 2);
        assert_eq!(rl.active_change, 0);
        assert!(
            app.ai_drawer.reply_raw.contains("Fixed `an test`"),
            "Companion must preserve the AI's editorial observations: {}",
            app.ai_drawer.reply_raw
        );
        assert!(
            app.ai_drawer
                .reply_raw
                .contains("2 inline suggestion(s) ready on your draft"),
            "Companion must confirm inline redline suggestions: {}",
            app.ai_drawer.reply_raw
        );
        let center_x_after_redline = window.find("jinrai-zen-column").bounds().origin.x;
        assert!(
            (center_x_after_redline - center_x_before).abs() <= px(1.0),
            "Entering in-place redline in Zen Mode must keep writing column at 0px CLS ({center_x_before:?} vs {center_x_after_redline:?})"
        );

        // Step via real keyboard (`down` -> #1, `up` -> #0), then cherry-pick:
        // Accept #0 (`an` -> `a`) with real `enter`, Reject #1 (duplicate `the`) with real `backspace`!
        window.press("down", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.zen_redline.as_ref().unwrap().active_change, 1);

        window.press("up", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.zen_redline.as_ref().unwrap().active_change, 0);

        window.press("enter", cx);
        window.render_frame(cx);
        let rl_mid = app_entity.read(cx).workspace.zen_redline.as_ref().unwrap();
        assert_eq!(rl_mid.redline.pending_count(), 1);
        assert_eq!(rl_mid.active_change, 1);

        window.press("backspace", cx);
        window.render_frame(cx);

        // Redline finished cleanly -> back in live Zen editor, ONLY accepted edit in buffer, disk untouched!
        let app_after = app_entity.read(cx);
        assert!(app_after.workspace.zen_redline.is_none());
        assert!(window.find("jinrai-zen-editor").visible());
        assert_eq!(
            app_after.prompt.input.read(cx).value().as_str(),
            "# Draft\nThis is a test of the the prose.\n",
            "Live draft buffer must reflect cherry-picked redline decisions"
        );
        assert_eq!(
            std::fs::read_to_string(ws_dir.join("notes.md")).unwrap(),
            initial_draft,
            "Accepting Zen redline suggestions must NOT auto-save to disk before user presses Ctrl+S"
        );

        // Now user explicitly saves with real Ctrl+S -> disk updates!
        window.press("ctrl-s", cx);
        window.render_frame(cx);
        assert_eq!(
            std::fs::read_to_string(ws_dir.join("notes.md")).unwrap(),
            "# Draft\nThis is a test of the the prose.\n"
        );

        // 4. Switch to YOLO mode and click "Proofread" -> mock #4 must update BOTH disk AND live Zen editor!
        app_entity.update(cx, |app, _cx| {
            app.workspace.mode = WorkspaceMode::Yolo;
        });
        window.click("ai-drawer-proofread-btn", cx);
        window.render_frame(cx);
    })
    .unwrap();

    wait_drawer_idle(cx);

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let app = app_entity.read(cx);
        assert!(app.workspace.pending_approvals.is_empty());
        assert_eq!(
            app.prompt.input.read(cx).value().as_str(),
            "# Draft\nThis is a crisp test of the prose.\n",
            "YOLO mode in Zen Mode must immediately sync the live editor buffer"
        );
        assert_eq!(
            std::fs::read_to_string(ws_dir.join("notes.md")).unwrap(),
            "# Draft\nThis is a crisp test of the prose.\n"
        );
        assert!(
            app.ai_drawer.reply_raw.contains("Applied in YOLO mode"),
            "Companion must confirm YOLO apply honestly: {}",
            app.ai_drawer.reply_raw
        );
        assert!(
            app.ai_drawer.reply_raw.contains("Sharpened opening sentence"),
            "Companion must keep editorial notes in YOLO mode: {}",
            app.ai_drawer.reply_raw
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn zen_theme_button_and_working_vs_reference_docs_with_ai_context(cx: &mut TestAppContext) {
    cx.background_executor.allow_parking();
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let mock_url = format!("http://{addr}");
    let captured_requests: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let cap_clone = captured_requests.clone();

    std::thread::spawn(move || {
        for _ in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(3)));
            let mut req_buf = Vec::new();
            let mut tmp = [0u8; 4096];
            let mut content_len: Option<usize> = None;
            let mut header_end: Option<usize> = None;
            loop {
                match stream.read(&mut tmp) {
                    Ok(0) => break,
                    Ok(n) => {
                        req_buf.extend_from_slice(&tmp[..n]);
                        if header_end.is_none()
                            && let Some(pos) = req_buf.windows(4).position(|w| w == b"\r\n\r\n")
                        {
                            header_end = Some(pos + 4);
                            let hdr = String::from_utf8_lossy(&req_buf[..pos]);
                            for line in hdr.lines() {
                                if let Some((k, v)) = line.split_once(':')
                                    && k.trim().eq_ignore_ascii_case("content-length")
                                {
                                    content_len = v.trim().parse::<usize>().ok();
                                }
                            }
                        }
                        if let (Some(he), Some(cl)) = (header_end, content_len)
                            && req_buf.len() >= he + cl
                        {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let body_str = if let Some(he) = header_end {
                String::from_utf8_lossy(&req_buf[he..]).to_string()
            } else {
                String::from_utf8_lossy(&req_buf).to_string()
            };
            cap_clone.lock().unwrap().push(body_str);

            let chunk1 = "{\"model\":\"mock-llm\",\"message\":{\"role\":\"assistant\",\"content\":\"Checked continuity cleanly.\"},\"done\":false}";
            let chunk2 = "{\"model\":\"mock-llm\",\"message\":{\"role\":\"assistant\",\"content\":\"\"},\"done\":true,\"prompt_eval_count\":20,\"eval_count\":10}";
            let payload = format!("{chunk1}\n{chunk2}\n");
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                payload.len(),
                payload
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-zen-ref-docs-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    let ext_dir = tmp_dir.join("external");
    std::fs::create_dir_all(&ws_dir).unwrap();
    std::fs::create_dir_all(&ext_dir).unwrap();

    let chapter_text = "# Chapter 1\nThe lantern flickered over the harbor.\n";
    let outline_text = "# Story Outline\nSECRET_OUTLINE_FACT: Mara carries a brass astrolabe.\n";
    let external_text = "# Field Notes\nEXTERNAL_ARCHIVE_NOTE: Tide turns at 04:15 sharp.\n";
    std::fs::write(ws_dir.join("chapter1.md"), chapter_text).unwrap();
    std::fs::write(ws_dir.join("outline.md"), outline_text).unwrap();
    let ext_file = ext_dir.join("field-notes.md");
    std::fs::write(&ext_file, external_text).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.ollama.default_url = mock_url.clone();
    if let Some(p) = cfg
        .providers
        .llm
        .iter_mut()
        .find(|p| p.id == cfg.providers.default_llm_id)
    {
        p.base_url = mock_url.clone();
    }
    let store = JinraiStore::open(&tmp_dir.join("jinrai.db")).unwrap();
    let sess = store
        .create_session("ZenRefs", &mock_url, "mock-llm")
        .unwrap();
    store
        .update_session_workspace(
            &sess.id,
            Some(&ws_dir.to_string_lossy()),
            true,
            Some("chapter1.md"),
        )
        .unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity_opt: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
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
            app.llm.selected_model = "mock-llm".to_string();
            app
        });
        app_entity_opt = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity_opt.unwrap();

    let wait_drawer_idle = |cx: &mut TestAppContext| {
        for _ in 0..200 {
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(15));
            let busy = cx.read(|cx| app_entity.read(cx).ai_drawer.busy);
            if !busy {
                break;
            }
        }
    };

    // 1. Enter Zen Mode, verify single-icon Theme button in Zen bar toggles theme cleanly with 0px CLS
    let center_x_before = cx
        .update_window(window_handle.into(), |_, window, cx| {
            window.press("ctrl-alt-z", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).layout.zen_mode);
            assert_eq!(
                app_entity.read(cx).workspace.editing_file.as_deref(),
                Some("chapter1.md")
            );
            let center_x = window.find("jinrai-zen-column").bounds().origin.x;
            assert!(window.find("zen-theme-btn").visible());
            let dark_before = app_entity.read(cx).layout.dark_mode;
            window.click("zen-theme-btn", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).layout.dark_mode,
                !dark_before,
                "Clicking Zen theme icon button must toggle dark/light mode"
            );
            {
                let th = cx.theme();
                let ed_bg = th.highlight_theme.style.editor_background.unwrap();
                assert_eq!(ed_bg, th.colors.background);
                assert_eq!(th.highlight_theme.appearance.is_dark(), !dark_before);
            }
            window.click("zen-theme-btn", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).layout.dark_mode, dark_before);
            {
                let th = cx.theme();
                let ed_bg = th.highlight_theme.style.editor_background.unwrap();
                assert_eq!(ed_bg, th.colors.background);
                assert_eq!(th.highlight_theme.appearance.is_dark(), dark_before);
                if dark_before {
                    assert!(
                        ed_bg.l < 0.35,
                        "Zen dark mode editor background must stay dark after toggling back from Light, got l={}",
                        ed_bg.l
                    );
                }
            }
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).value().as_str(),
                chapter_text,
                "Theme toggle must not mutate editor draft"
            );
            center_x
        })
        .unwrap();

    // 2. Open Reference picker via real Alt+Shift+P shortcut, filter & pick `outline.md` via keyboard!
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.press("alt-shift-p", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.zen_preview_open);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::ZenReferenceDoc)
        );
        // Items are: [0] Preview (Current), [1] chapter1.md, [2] outline.md, [3] + Open external file…
        // Navigate via real arrow keys + Enter through ActivePopover::Picker (must NOT leak to editor!).
        window.press("down", cx);
        window.render_frame(cx);
        window.press("down", cx);
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);

        let app = app_entity.read(cx);
        assert_eq!(app.overlays.active_picker, None);
        assert_eq!(
            app.workspace.editing_file.as_deref(),
            Some("chapter1.md"),
            "Picking a Reference doc must NOT replace the center Working Document"
        );
        assert_eq!(
            app.prompt.input.read(cx).value().as_str(),
            chapter_text,
            "Picker keys must not bleed into center editor"
        );
        assert_eq!(app.workspace.zen_ref_tabs.len(), 1);
        assert_eq!(app.workspace.zen_ref_active, Some(0));
        assert!(app.workspace.zen_ref_tabs[0].include_in_ai);
        assert!(window.find("jinrai-zen-ref-tabs").visible());

        // Zero-CLS check with left Reference pane open!
        let x_with_ref = window.find("jinrai-zen-column").bounds().origin.x;
        assert!(
            (x_with_ref - center_x_before).abs() <= px(1.0),
            "Opening Zen Reference pane must keep center column at 0px CLS ({center_x_before:?} vs {x_with_ref:?})"
        );

        // Open an external read-only reference file too (coexists as tab 1)
        app_entity.update(cx, |app, cx| {
            app.open_zen_reference_doc(ZenRefSource::External(ext_file.clone()), cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.zen_ref_tabs.len(), 2);
        assert_eq!(app_entity.read(cx).workspace.zen_ref_active, Some(1));

        // Flip to Preview tab via real click, then back to outline.md tab
        window.click("zen-ref-tab-preview", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.zen_ref_active, None);
        assert_eq!(app_entity.read(cx).workspace.zen_ref_tabs.len(), 2);

        window.click(("zen-ref-tab", 0usize), cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.zen_ref_active, Some(0));

        // Open right AI Companion (`Alt+I`) with left Reference pane ALSO open -> still 0px CLS!
        window.press(if cfg!(target_os = "macos") { "cmd-alt-i" } else { "alt-i" }, cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).ai_drawer.open);
        assert!(window.find("zen-comp-refs-strip").visible());
        let x_with_both = window.find("jinrai-zen-column").bounds().origin.x;
        assert!(
            (x_with_both - center_x_before).abs() <= px(1.0),
            "Center writing column must stay at 0px CLS with BOTH Reference & AI panes open ({center_x_before:?} vs {x_with_both:?})"
        );

        // Send a question in AI Companion -> verify both pinned reference docs are injected as READ-ONLY
        app_entity.update(cx, |app, cx| {
            app.run_ai_drawer_command(
                "Check continuity with my outline and field notes.".to_string(),
                window,
                cx,
            );
        });
        window.render_frame(cx);
    })
    .unwrap();

    wait_drawer_idle(cx);

    // 3. Verify request #1 included BOTH pinned reference docs cleanly tagged as READ-ONLY, then unpin outline.md!
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        {
            let reqs = captured_requests.lock().unwrap();
            assert_eq!(reqs.len(), 1);
            assert!(reqs[0].contains("READ-ONLY REFERENCE DOCUMENTS"));
            assert!(reqs[0].contains("SECRET_OUTLINE_FACT"));
            assert!(reqs[0].contains("EXTERNAL_ARCHIVE_NOTE"));
            assert!(reqs[0].contains("chapter1.md"));
        }

        // Unpin outline.md via real click on `zen-ref-pin-btn`
        window.click("zen-ref-pin-btn", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).workspace.zen_ref_tabs[0].include_in_ai);

        // Send request #2 -> outline.md must be excluded while still-pinned external doc remains!
        app_entity.update(cx, |app, cx| {
            app.run_ai_drawer_command("Check the tide timing.".to_string(), window, cx);
        });
        window.render_frame(cx);
    })
    .unwrap();

    wait_drawer_idle(cx);

    // 4. Verify request #2 respected unpin, then test lossless Swap Reference <-> Working + Tab Close!
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        {
            let reqs = captured_requests.lock().unwrap();
            assert_eq!(reqs.len(), 2);
            assert!(
                !reqs[1].contains("SECRET_OUTLINE_FACT"),
                "Unpinned reference doc must NOT be sent to AI Assistant"
            );
            assert!(
                reqs[1].contains("EXTERNAL_ARCHIVE_NOTE"),
                "Still-pinned external reference doc must remain in AI context"
            );
        }

        // Mutate Working Document (unsaved) and click Swap on `outline.md` -> lossless swap!
        let unsaved_ch1 = "# Chapter 1\nUnsaved line in progress.\n";
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(unsaved_ch1, window, cx);
            });
        });
        window.render_frame(cx);
        window.click("zen-ref-swap-btn", cx);
        window.render_frame(cx);

        let app = app_entity.read(cx);
        assert_eq!(
            app.workspace.editing_file.as_deref(),
            Some("outline.md"),
            "Swap must promote workspace reference doc into center Working Document"
        );
        assert_eq!(
            std::fs::read_to_string(ws_dir.join("chapter1.md")).unwrap(),
            unsaved_ch1,
            "Previous working doc's edits in Zen mode must be preserved cleanly on Swap"
        );
        let ch1_ref = app
            .workspace
            .zen_ref_tabs
            .iter()
            .find(|t| t.source.workspace_rel() == Some("chapter1.md"))
            .expect("Previous working doc must be opened as a Reference tab after Swap");
        assert!(
            ch1_ref.raw_text.contains("Unsaved line in progress."),
            "Swapped reference tab must reflect the latest saved draft text"
        );

        // Close a reference tab via real click on close icon
        let count_before = app.workspace.zen_ref_tabs.len();
        window.click(("zen-ref-tab-close", 0usize), cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.zen_ref_tabs.len(), count_before - 1);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn phase26_docx_odt_viewer_comments_navigation_md_copy_zen_ref_and_export(
    cx: &mut TestAppContext,
) {
    cx.background_executor.allow_parking();
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });
    use std::io::Write as _;
    use zip::write::SimpleFileOptions;

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-test-phase26-word-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("workspace");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // 1. Create a real `.docx` fixture with headings, formatting, table, comment & tracked changes
    {
        let f = std::fs::File::create(ws_dir.join("brief.docx")).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let opts = SimpleFileOptions::default();
        z.start_file("docProps/core.xml", opts).unwrap();
        z.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
            <cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">
              <dc:title>Launch Brief</dc:title>
              <dc:creator>Ada</dc:creator>
            </cp:coreProperties>"#,
        )
        .unwrap();
        z.start_file("word/document.xml", opts).unwrap();
        z.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
            <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
              <w:body>
                <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Executive Summary</w:t></w:r></w:p>
                <w:p>
                  <w:r><w:t xml:space="preserve">Status: </w:t></w:r>
                  <w:del><w:r><w:delText>OBSOLETE_DELETED_TEXT</w:delText></w:r></w:del>
                  <w:ins><w:r><w:rPr><w:b/></w:rPr><w:t>APPROVED_INSERTION</w:t></w:r></w:ins>
                </w:p>
                <w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Budget</w:t></w:r></w:p>
                <w:tbl>
                  <w:tr><w:tc><w:p><w:r><w:t>Item</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Cost</w:t></w:r></w:p></w:tc></w:tr>
                  <w:tr><w:tc><w:p><w:r><w:t>Cloud</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>$4,200</w:t></w:r></w:p></w:tc></w:tr>
                </w:tbl>
              </w:body>
            </w:document>"#,
        )
        .unwrap();
        z.start_file("word/comments.xml", opts).unwrap();
        z.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
            <w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
              <w:comment w:id="0" w:author="Grace" w:date="2026-12-22T10:00:00Z">
                <w:p><w:r><w:t>REVIEWER_COMMENT_MARKER</w:t></w:r></w:p>
              </w:comment>
            </w:comments>"#,
        )
        .unwrap();
        z.finish().unwrap();
    }

    // 2. Create a real `.odt` fixture with heading, annotation, and tracked deletion
    {
        let f = std::fs::File::create(ws_dir.join("notes.odt")).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let opts = SimpleFileOptions::default();
        z.start_file("content.xml", opts).unwrap();
        z.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
            <office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
              xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
              xmlns:dc="http://purl.org/dc/elements/1.1/">
              <office:body><office:text>
                <text:tracked-changes><text:changed-region text:id="c1"><text:deletion><text:p>ODT_DELETED_SECRET</text:p></text:deletion></text:changed-region></text:tracked-changes>
                <text:h text:outline-level="1">Field Notes</text:h>
                <text:p>ODT_VISIBLE_BODY<office:annotation><dc:creator>Linus</dc:creator><text:p>ODT_NOTE_MARKER</text:p></office:annotation></text:p>
              </office:text></office:body>
            </office:document-content>"#,
        )
        .unwrap();
        z.finish().unwrap();
    }

    // 3. Create a Markdown draft to test Export to `.docx` and Zen Mode Reference Pane
    let draft_md = "# Quarterly Report\n\nIntro with **bold** and *italic*.\n\n## Findings\n\n- Revenue up 30%\n- Latency down 40%\n";
    std::fs::write(ws_dir.join("draft.md"), draft_md).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&tmp_dir.join("jinrai.db")).unwrap();
    let sess = store
        .create_session("Phase26Word", "http://127.0.0.1:11434", "mock-llm")
        .unwrap();
    store
        .update_session_workspace(
            &sess.id,
            Some(&ws_dir.to_string_lossy()),
            true,
            Some("draft.md"),
        )
        .unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity_opt: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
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
        app_entity_opt = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity_opt.unwrap();
    let orig_docx_bytes = std::fs::read(ws_dir.join("brief.docx")).unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // When no document is open ("No document open"), verify symbol button to select a workspace appears & works!
        app_entity.update(cx, |app, cx| {
            app.layout.doc_col_open = true;
            app.detach_workspace(window, cx);
            app.layout.doc_col_open = true;
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.title.as_ref(), "No document open");
        assert!(
            window.find("doc-create-workspace-btn").visible(),
            "Symbol button to create a starter session workspace must be visible when 'No document open'"
        );
        assert!(
            window.find("doc-select-workspace-btn").visible(),
            "Symbol button to select a workspace must be visible when 'No document open'"
        );
        window.click("doc-select-workspace-btn", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).workspace.panel_open,
            "Clicking doc-select-workspace-btn must open the Workspace panel"
        );
        assert!(
            window.find("ws-create-session-btn").visible(),
            "Workspace modal must show the Create starter workspace button"
        );
        // Verify starter workspace creation seeds <root>/<slug>/example.md, attaches, and opens it!
        let starter_root = tmp_dir.join("starter_root");
        app_entity.update(cx, |app, cx| {
            app.create_session_workspace_in_dir(&starter_root, window, cx);
        });
        window.render_frame(cx);
        assert!(!app_entity.read(cx).workspace.panel_open);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("example.md")
        );
        assert!(
            app_entity.read(cx).doc.content.contains("## Quick Shortcuts"),
            "Starter example.md must open with Quick Shortcuts guide"
        );
        assert!(
            window.try_find("doc-create-workspace-btn").is_none(),
            "doc-create-workspace-btn must hide once a workspace document is open"
        );
        // Add a second file and verify Alt+] / Alt+[ cycle through workspace documents via real keybindings!
        std::fs::write(
            app_entity.read(cx).workspace.dir.as_ref().unwrap().join("second.md"),
            "# Second Doc\nBody\n",
        )
        .unwrap();
        app_entity.update(cx, |app, _| app.refresh_workspace_files());
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-alt-]"
            } else {
                "alt-]"
            },
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("second.md"),
            "Alt+] must advance to the next workspace document"
        );
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-alt-["
            } else {
                "alt-["
            },
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("example.md"),
            "Alt+[ must step back to the previous workspace document"
        );
        app_entity.update(cx, |app, cx| {
            app.workspace.panel_open = false;
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
            app.open_workspace_doc("brief.docx", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(
            window.try_find("doc-select-workspace-btn").is_none(),
            "doc-select-workspace-btn must hide once a workspace document is open"
        );

        assert!(window.find("jinrai-word-viewer").visible());
        {
            let app = app_entity.read(cx);
            let word = app.doc.active_word.as_ref().expect("brief.docx must be loaded");
            assert_eq!(word.kind, jinrai_core::WordDocKind::Docx);
            assert_eq!(word.sections.len(), 2);
            assert_eq!(word.comments.len(), 1);
            assert!(app.doc.content.contains("APPROVED_INSERTION"));
            assert!(!app.doc.content.contains("OBSOLETE_DELETED_TEXT"));
            assert!(app.doc.content.contains("REVIEWER_COMMENT_MARKER"));
            assert!(app.doc.content.contains("$4,200"));
        }

        // Real click on Comments toggle hides comments, second click restores them
        window.click("word-comments-toggle-btn", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).doc.active_word_show_comments);
        assert!(!app_entity.read(cx).doc.content.contains("REVIEWER_COMMENT_MARKER"));

        window.click("word-comments-toggle-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).doc.active_word_show_comments);
        assert!(app_entity.read(cx).doc.content.contains("REVIEWER_COMMENT_MARKER"));

        // Real click on WordLevel(0) picker -> Arrow Down + Enter navigates cleanly without leaking to Prompt
        window.click("word-section-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::WordLevel(0))
        );
        window.press("down", cx);
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, None);
        assert_eq!(app_entity.read(cx).doc.active_word_section, Some(0));
        // Alt+Down descends from H1 (Some(0)) -> H2 (Some(1))!
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-alt-down"
            } else {
                "alt-down"
            },
            cx,
        );
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_word_section, Some(1));
        assert!(app_entity.read(cx).prompt.input.read(cx).value().is_empty());
        assert!(window.find("word-show-all-btn").visible());

        // Real click on Show All sections returns to full doc
        window.click("word-show-all-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_word_section, None);

        // Real click on 1-click "Edit as .md copy" creates `brief.md` without modifying `brief.docx`
        window.click("word-edit-md-copy-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("brief.md")
        );
        assert!(app_entity.read(cx).doc.active_word.is_none());
        let md_copy = std::fs::read_to_string(ws_dir.join("brief.md")).unwrap();
        assert!(md_copy.contains("APPROVED_INSERTION"));
        assert!(!md_copy.contains("OBSOLETE_DELETED_TEXT"));
        assert_eq!(
            std::fs::read(ws_dir.join("brief.docx")).unwrap(),
            orig_docx_bytes,
            "Original .docx must remain completely untouched"
        );

        // Open `notes.odt` -> verifies pure-Rust ODT viewer + annotations + tracked deletion filtering
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("notes.odt", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-word-viewer").visible());
        {
            let app = app_entity.read(cx);
            let word = app.doc.active_word.as_ref().expect("notes.odt must be loaded");
            assert_eq!(word.kind, jinrai_core::WordDocKind::Odt);
            assert!(app.doc.content.contains("ODT_VISIBLE_BODY"));
            assert!(app.doc.content.contains("ODT_NOTE_MARKER"));
            assert!(!app.doc.content.contains("ODT_DELETED_SECRET"));
        }

        // Open `draft.md`, verify ExportDoc picker lists Word (.docx), and export via `/export docx`
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("draft.md", Some(window), cx);
            let (exp_items, _) = app.picker_items_and_current(PickerKind::ExportDoc);
            assert!(
                exp_items.iter().any(|s| s.as_ref().starts_with("Word (.docx)")),
                "Export picker must include Word (.docx) options"
            );
            let res = app.run_unified_export_command("docx business out/draft.docx", Some(window), cx);
            assert!(res.is_ok(), "DOCX export must succeed: {res:?}");
        });
        window.render_frame(cx);
        assert!(ws_dir.join("out/draft.docx").is_file());
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("out/draft.docx")
        );
        assert!(window.find("jinrai-word-viewer").visible());
        assert!(app_entity.read(cx).doc.content.contains("Revenue up 30%"));

        // Enter Zen Mode on `draft.md`, open `brief.docx` as Reference tab, verify AI context & read-only Swap guard!
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("draft.md", Some(window), cx);
            app.toggle_zen_mode(window, cx);
            app.open_zen_reference_doc(ZenRefSource::Workspace("brief.docx".to_string()), cx);
        });
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.layout.zen_mode);
            let ai_ctx = app
                .build_zen_reference_ai_context(Some("draft.md"))
                .expect("Pinned .docx reference must supply read-only AI context");
            assert!(ai_ctx.contains("APPROVED_INSERTION"));
            assert!(ai_ctx.contains("REVIEWER_COMMENT_MARKER"));
            assert!(!ai_ctx.contains("OBSOLETE_DELETED_TEXT"));
        }
        // Negative invariant: swapping a read-only `.docx` Reference tab must NOT overwrite working `draft.md`
        window.click("zen-ref-swap-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.editing_file.as_deref(),
            Some("draft.md"),
            "Read-only .docx reference must never clobber center Working Document on Swap"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn phase30b_smart_ai_drawer_prompt_selection_doc_approval_and_zen_scratchpad(
    cx: &mut TestAppContext,
) {
    cx.background_executor.allow_parking();
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    // Local mock Ollama server returning structured revisions for:
    // 1. Normal Mode Prompt `/proofread` (rejected via Alt+N)
    // 2. Normal Mode Prompt `/proofread` (approved via Alt+Y)
    // 3. Normal Mode Selection `"tighten this"` (approved via Alt+Y)
    // 4. Zen Mode Scratchpad (no workspace) `/proofread` (in-place Editorial Redline -> Alt+Shift+Y)
    let mock_replies: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::from([
            "- Fixed article `an prompt` -> `a prompt`.\n\n````jinrai-file path=\"draft.md\"\nWrite a clear prompt about coastal fog.\n````\n"
                .to_string(),
            "- Fixed article `an prompt` -> `a prompt`.\n\n````jinrai-file path=\"draft.md\"\nWrite a clear prompt about coastal fog.\n````\n"
                .to_string(),
            "- Tightened the second sentence.\n\n````jinrai-file path=\"selection.md\"\nThe harbor fell silent at dusk.\n````\n"
                .to_string(),
            "- Fixed duplicate `the`.\n\n````jinrai-file path=\"draft.md\"\nThe lantern flickered in the rain.\n````\n"
                .to_string(),
        ])));
    let captured_requests: std::sync::Arc<std::sync::Mutex<Vec<String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mock_port = listener.local_addr().unwrap().port();
    let mock_url = format!("http://127.0.0.1:{mock_port}");
    let replies_srv = mock_replies.clone();
    let reqs_srv = captured_requests.clone();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            let mut expected_len: Option<usize> = None;
            let mut header_end: Option<usize> = None;
            loop {
                match stream.read(&mut tmp) {
                    Ok(0) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&tmp[..n]);
                        if header_end.is_none()
                            && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
                        {
                            header_end = Some(pos + 4);
                            let hdr = String::from_utf8_lossy(&buf[..pos]);
                            for line in hdr.lines() {
                                if let Some((k, v)) = line.split_once(':')
                                    && k.trim().eq_ignore_ascii_case("content-length")
                                {
                                    expected_len = v.trim().parse::<usize>().ok();
                                }
                            }
                        }
                        if let (Some(he), Some(cl)) = (header_end, expected_len)
                            && buf.len() >= he + cl
                        {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let body_str = header_end
                .map(|he| String::from_utf8_lossy(&buf[he..]).to_string())
                .unwrap_or_default();
            reqs_srv.lock().unwrap().push(body_str);

            let content = replies_srv
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_default();
            let esc_json = |s: &str| {
                let mut out = String::with_capacity(s.len() + 16);
                for ch in s.chars() {
                    match ch {
                        '\\' => out.push_str("\\\\"),
                        '"' => out.push_str("\\\""),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        c => out.push(c),
                    }
                }
                out
            };
            let chunk1 = format!(
                "{{\"model\":\"mock-llm\",\"message\":{{\"role\":\"assistant\",\"content\":\"{}\"}},\"done\":false}}",
                esc_json(&content)
            );
            let chunk2 = "{\"model\":\"mock-llm\",\"message\":{\"role\":\"assistant\",\"content\":\"\"},\"done\":true,\"prompt_eval_count\":18,\"eval_count\":10}";
            let payload = format!("{chunk1}\n{chunk2}\n");
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                payload.len(),
                payload
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-smart-drawer-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    let doc_disk_text = "# Unrelated Doc\nKeep this workspace file untouched.\n";
    std::fs::write(ws_dir.join("notes.md"), doc_disk_text).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.ollama.default_url = mock_url.clone();
    if let Some(p) = cfg
        .providers
        .llm
        .iter_mut()
        .find(|p| p.id == cfg.providers.default_llm_id)
    {
        p.base_url = mock_url.clone();
    }
    let store = JinraiStore::open(&tmp_dir.join("jinrai.db")).unwrap();
    let sess = store
        .create_session("SmartDrawer", &mock_url, "mock-llm")
        .unwrap();
    store
        .update_session_workspace(
            &sess.id,
            Some(&ws_dir.to_string_lossy()),
            true,
            Some("notes.md"),
        )
        .unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity_opt: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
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
            app.llm.selected_model = "mock-llm".to_string();
            app
        });
        app_entity_opt = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity_opt.unwrap();

    let wait_drawer_idle = |cx: &mut TestAppContext| {
        for _ in 0..200 {
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(15));
            let busy = cx.read(|cx| app_entity.read(cx).ai_drawer.busy);
            if !busy {
                break;
            }
        }
    };

    let alt_i = if cfg!(target_os = "macos") { "cmd-alt-i" } else { "alt-i" };
    let alt_y = if cfg!(target_os = "macos") { "cmd-alt-y" } else { "alt-y" };
    let alt_n = if cfg!(target_os = "macos") { "cmd-alt-n" } else { "alt-n" };
    let alt_shift_y = if cfg!(target_os = "macos") {
        "cmd-alt-shift-y"
    } else {
        "alt-shift-y"
    };

    // --- 1. Normal Mode: Regular Prompt with an unrelated open doc (`notes.md`) and collapsed Doc panel ---
    let raw_prompt = "Write an prompt about coastal fog.";
    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("notes.md", Some(window), cx);
            app.layout.doc_col_open = false;
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(raw_prompt, window, cx);
                ed.set_selections(vec![(raw_prompt.len()..raw_prompt.len(), false)], cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);

        // Open Alt+I via real shortcut
        window.press(alt_i, cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.ai_drawer.open);
            assert_eq!(app.ai_drawer.mode, AiDrawerMode::Session);
            let target = app.resolve_ai_drawer_target(cx);
            assert_eq!(
                target.target,
                DrawerTarget::PromptDraft,
                "Non-empty Prompt must win over open workspace doc by default"
            );
            assert!(target.available.contains(&DrawerTarget::ActiveDoc));
        }

        // Click real Target pill to verify cycling PromptDraft -> ActiveDoc -> PromptDraft
        assert!(window.find("ai-drawer-target-pill").visible());
        window.click("ai-drawer-target-pill", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).resolve_ai_drawer_target(cx).target,
            DrawerTarget::ActiveDoc
        );
        window.click("ai-drawer-target-pill", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).resolve_ai_drawer_target(cx).target,
            DrawerTarget::PromptDraft
        );

        // Instant zero-token `/radar` in Session mode stays side-channel & targets PromptDraft (0 chat turns!)
        app_entity.update(cx, |app, cx| {
            app.ai_drawer.input.update(cx, |inp, cx| {
                inp.set_value("/radar", window, cx);
            });
        });
        window.press("enter", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.ai_drawer.reply_raw.contains("Prose Radar"));
            assert!(app.ai_drawer.reply_raw.contains("Prompt (6w)"));
            assert!(
                app.turns.is_empty(),
                "/radar via Alt+I must never pollute Session chat"
            );
        }

        // Run `/proofread` via real Enter while STILL in Session mode -> mock #1
        app_entity.update(cx, |app, cx| {
            app.ai_drawer.input.update(cx, |inp, cx| {
                inp.set_value("/proofread", window, cx);
            });
        });
        window.press("enter", cx);
        window.render_frame(cx);
    })
    .unwrap();

    wait_drawer_idle(cx);

    // Verify Document panel auto-opened with Prompt diff, floating Alt+I dismissed, Session chat untouched, then REJECT (Alt+N)
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(
                !app.ai_drawer.open,
                "Floating Alt+I should dismiss once Document diff is ready"
            );
            assert!(
                app.layout.doc_col_open,
                "Document panel should auto-open to show the prompt diff"
            );
            assert!(
                app.turns.is_empty(),
                "/proofread via Alt+I must NOT add turns to Session chat"
            );
            let pending = app
                .current_pending_ws_approval()
                .expect("Prompt revision must be queued in Document panel");
            assert!(pending.is_prompt_draft());
            assert_eq!(pending.rel_path, "Prompt draft");
            assert!(app.doc.content.contains("Fixed article"));
            assert!(app.doc.content.contains("Write a clear prompt about coastal fog."));
        }
        assert!(window.find("jinrai-ws-approval-bar").visible());
        assert_eq!(
            std::fs::read_to_string(ws_dir.join("notes.md")).unwrap(),
            doc_disk_text,
            "notes.md on disk must never be touched by Prompt proofread"
        );

        // Reject via real Alt+N -> prompt stays unchanged, Document panel collapses back cleanly!
        window.press(alt_n, cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.workspace.pending_approvals.is_empty());
            assert_eq!(app.prompt.input.read(cx).value().as_str(), raw_prompt);
            assert!(
                !app.layout.doc_col_open,
                "Rejecting Prompt diff must restore prior closed Document panel state"
            );
            assert_eq!(app.doc.title.as_str(), "notes.md");
        }

        // Re-run `/proofread` -> mock #2, then APPROVE via real Alt+Y!
        window.press(alt_i, cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.ai_drawer.input.update(cx, |inp, cx| {
                inp.set_value("/proofread", window, cx);
            });
        });
        window.press("enter", cx);
        window.render_frame(cx);
    })
    .unwrap();

    wait_drawer_idle(cx);

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("jinrai-ws-approval-bar").visible());
        window.press(alt_y, cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.workspace.pending_approvals.is_empty());
            assert_eq!(
                app.prompt.input.read(cx).value().as_str(),
                "Write a clear prompt about coastal fog."
            );
            assert!(!app.layout.doc_col_open);
            assert_eq!(
                std::fs::read_to_string(ws_dir.join("notes.md")).unwrap(),
                doc_disk_text,
                "Approving Prompt revision must never write to notes.md on disk"
            );
        }

        // --- 2. Normal Mode Selection-Aware natural rewrite (`tighten this`) ---
        let two_sent = "Keep this first sentence verbatim. The harbor became very quiet and completely silent when dusk finally arrived.";
        let sel_start = "Keep this first sentence verbatim. ".len();
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(two_sent, window, cx);
                ed.set_selections(vec![(sel_start..two_sent.len(), false)], cx);
            });
        });
        window.press(alt_i, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).resolve_ai_drawer_target(cx).target,
            DrawerTarget::PromptSelection
        );
        app_entity.update(cx, |app, cx| {
            app.ai_drawer.input.update(cx, |inp, cx| {
                inp.set_value("tighten this", window, cx);
            });
        });
        window.press("enter", cx);
        window.render_frame(cx);
    })
    .unwrap();

    wait_drawer_idle(cx);

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            let pending = app
                .current_pending_ws_approval()
                .expect("Selection rewrite must open Document approval diff");
            assert_eq!(pending.rel_path, "Prompt selection");
            assert!(app.turns.is_empty());
        }
        window.press(alt_y, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_str(),
            "Keep this first sentence verbatim. The harbor fell silent at dusk."
        );

        // --- 2b. Normal Mode Per-Change Cherry-Picking on `/proofread` (skip change #2, keep #1 & #3) ---
        let orig_multi = "The quick brown fox jumped over the lazy dog near the old barn.";
        let rev_multi = "The swift brown fox leaped over the sleepy dog near the old barn.";
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(orig_multi, window, cx);
            });
            app.propose_prompt_draft_diff(
                None,
                orig_multi.to_string(),
                rev_multi.to_string(),
                Some("Tightened three words for stronger imagery.".to_string()),
                Some(window),
                cx,
            );
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-ws-approval-cherry-pick").visible());
        assert!(window.find("ws-approval-hunk-0").visible());
        assert!(window.find("ws-approval-hunk-1").visible());
        assert!(window.find("ws-approval-hunk-2").visible());
        assert!(window.find("ws-hunks-none-btn").visible());
        assert!(window.find("ws-hunks-all-btn").visible());

        // Click `×` on change #1 ("jumped" -> "leaped") so ONLY #0 ("quick"->"swift") and #2 ("lazy"->"sleepy") apply!
        window.click("ws-hunk-reject-1", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .current_pending_ws_approval()
                .unwrap()
                .redline_counts(),
            Some((2, 3))
        );
        window.click("ws-approve-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_str(),
            "The swift brown fox jumped over the sleepy dog near the old barn.",
            "Cherry-picking must apply ONLY accepted changes (#0 and #2) and preserve skipped change #1 verbatim"
        );

        // Also test `None` -> pick single change #0 -> Approve!
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(orig_multi, window, cx);
            });
            app.propose_prompt_draft_diff(
                None,
                orig_multi.to_string(),
                rev_multi.to_string(),
                None,
                Some(window),
                cx,
            );
        });
        window.render_frame(cx);
        window.click("ws-hunks-none-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .current_pending_ws_approval()
                .unwrap()
                .redline_counts(),
            Some((0, 3))
        );
        window.click("ws-hunk-accept-0", cx);
        window.render_frame(cx);
        window.click("ws-approve-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_str(),
            "The swift brown fox jumped over the lazy dog near the old barn.",
            "Clicking None then accepting change #0 must apply ONLY change #0"
        );

        // --- 3. Zen Mode Scratchpad (NO workspace attached!) `/proofread` -> In-Place Editorial Redline ---
        let scratch_draft = "The lantern flickered in the the rain.";
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = None;
            app.workspace.active_doc = None;
            app.workspace.editing_file = None;
            app.workspace.files.clear();
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(scratch_draft, window, cx);
                ed.set_selections(vec![(scratch_draft.len()..scratch_draft.len(), false)], cx);
            });
        });
        window.press("ctrl-alt-z", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.zen_mode);
        assert!(app_entity.read(cx).workspace.dir.is_none());

        window.press(alt_i, cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.ai_drawer.input.update(cx, |inp, cx| {
                inp.set_value("/proofread", window, cx);
            });
        });
        window.press("enter", cx);
        window.render_frame(cx);
    })
    .unwrap();

    wait_drawer_idle(cx);

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(
                app.workspace.zen_redline.is_some(),
                "Zen scratchpad /proofread must enter in-place Editorial Redline (reply: {})",
                app.ai_drawer.reply_raw
            );
            let reqs = captured_requests.lock().unwrap();
            assert!(
                reqs.last().unwrap().contains("jinrai-file"),
                "Zen scratchpad /proofread must instruct LLM to return a jinrai-file block"
            );
        }
        window.press(alt_shift_y, cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.workspace.zen_redline.is_none());
            assert_eq!(
                app.prompt.input.read(cx).value().as_str(),
                "The lantern flickered in the rain."
            );
        }
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn auto_session_workspace_creation_rename_and_zero_file_write_warning(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_auto_ws_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");

    // Mock Ollama server that replies claiming it saved files WITHOUT emitting any `jinrai-file` blocks
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let (mock_url, captured_bodies) = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let addr = format!("127.0.0.1:{port}");
        let captured = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let captured_srv = captured.clone();
        rt.spawn(async move {
            let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
            while let Ok((mut stream, _)) = listener.accept().await {
                let cap = captured_srv.clone();
                tokio::spawn(async move {
                    use tokio::io::{AsyncReadExt, AsyncWriteExt};
                    let mut req_buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let mut header_end: Option<usize> = None;
                    let mut content_len: usize = 0;
                    while let Ok(n) = stream.read(&mut tmp).await {
                        if n == 0 {
                            break;
                        }
                        req_buf.extend_from_slice(&tmp[..n]);
                        if header_end.is_none()
                            && let Some(pos) = req_buf.windows(4).position(|w| w == b"\r\n\r\n")
                        {
                            let h_end = pos + 4;
                            header_end = Some(h_end);
                            let hdr = String::from_utf8_lossy(&req_buf[..h_end]);
                            for line in hdr.lines() {
                                if let Some(rest) = line.strip_prefix("content-length:").or_else(|| line.strip_prefix("Content-Length:")) {
                                    content_len = rest.trim().parse().unwrap_or(0);
                                }
                            }
                        }
                        if let Some(h_end) = header_end
                            && req_buf.len() >= h_end + content_len
                        {
                            break;
                        }
                    }
                    let req_str = String::from_utf8_lossy(&req_buf).to_string();
                    cap.lock().unwrap().push(req_str);
                    let body = "{\"message\":{\"role\":\"assistant\",\"content\":\"Done! I saved all the files to your workspace.\"},\"done\":true,\"eval_count\":12}\n";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                });
            }
        });
        (format!("http://127.0.0.1:{port}"), captured)
    };

    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.ollama.default_url = mock_url.clone();
    cfg.providers.normalize(&mock_url);
    if let Some(p) = cfg
        .providers
        .llm
        .iter_mut()
        .find(|p| p.id == cfg.providers.default_llm_id)
    {
        p.base_url = mock_url.clone();
    }
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Pose", &mock_url, "qwen3.5:27b")
        .unwrap();
    let _ = store.touch_session_accessed(&s1.id);

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    // 1. Startup auto-creates & attaches `<workspaces_root>/pose/` cleanly inside tmp_dir
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let ws_dir = app_entity
            .read(cx)
            .workspace
            .dir
            .clone()
            .expect("active session must auto-attach per-session workspace");
        assert!(ws_dir.is_dir(), "auto workspace folder must exist on disk");
        assert!(
            ws_dir.starts_with(tmp_dir.join("workspaces")),
            "tests must isolate auto workspaces inside tmp_dir, got {}",
            ws_dir.display()
        );
        assert_eq!(ws_dir.file_name().and_then(|n| n.to_str()), Some("pose"));
        assert!(!app_entity.read(cx).layout.doc_col_open);

        // 2. Creating a new session auto-creates its own folder & renaming migrates it
        app_entity.update(cx, |app, cx| {
            app.create_new_session(window, cx);
        });
        window.render_frame(cx);
        let new_ws = app_entity
            .read(cx)
            .workspace
            .dir
            .clone()
            .expect("new session must auto-create workspace");
        assert!(new_ws.is_dir());
        assert_ne!(new_ws, ws_dir);

        app_entity.update(cx, |app, cx| {
            app.rename_input.update(cx, |inp, cx| {
                inp.set_value("Bodybuilding Notes", window, cx);
            });
            app.commit_rename_session(window, cx);
        });
        window.render_frame(cx);
        let renamed_ws = app_entity.read(cx).workspace.dir.clone().unwrap();
        assert_eq!(
            renamed_ws.file_name().and_then(|n| n.to_str()),
            Some("bodybuilding-notes")
        );
        assert!(renamed_ws.is_dir());
        assert!(!new_ws.exists(), "old auto-created folder must migrate on rename");

        // 3. Natural-language multi-file creation routes to WorkspaceEdit + warns if LLM emits 0 blocks
        let prompt_text = "create a bunch of sample files xlsx, markdown, json, etc with topics of bodybuilding";
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(prompt_text, window, cx);
            });
        });
        window.render_frame(cx);
        let route = app_entity
            .read(cx)
            .route_live_turn(prompt_text, IntentOverride::Auto);
        assert!(
            matches!(route.mode, TurnMode::WorkspaceEdit { .. }),
            "plural sample file request must route to WorkspaceEdit, got {:?}",
            route.mode
        );
        assert!(route.include_workspace_write_skill);

        window.press("ctrl-enter", cx);
        window.render_frame(cx);
    })
    .unwrap();

    // Wait for mock LLM turn to finish
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        cx.run_until_parked();
        let busy = cx
            .update_window(window_handle.into(), |_, _, cx| app_entity.read(cx).llm.busy)
            .unwrap();
        if !busy {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let app = app_entity.read(cx);
        let bodies = captured_bodies.lock().unwrap();
        assert!(
            bodies.iter().any(|b| b.contains("jinrai-file") && b.contains("bodybuilding-notes")),
            "LLM request must include jinrai-file instructions and real workspace folder path when WorkspaceEdit is armed"
        );
        assert!(
            bodies.iter().all(|b| !b.contains("inside a local Planning Workspace")),
            "LLM request must not use fictional Planning Workspace label"
        );
        assert!(
            app.turns
                .iter()
                .any(|t| t.role == "error" && t.content.contains("0 files were written")),
            "Must warn explicitly when LLM replies without jinrai-file blocks"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn doc_double_click_broken_file_fallback_header_empty_tail_and_shift_yank(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_doc_dblclick_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // 1. Small broken JSON (<= 250 lines): missing comma on line 2
    let broken_small = "{\n  \"name\": \"Jinrai\"\n  \"version\": 1\n}\n";
    std::fs::write(ws_dir.join("broken_small.json"), broken_small).unwrap();

    // 2. Large broken JSON (> 250 lines): missing comma near line 280
    let mut big_lines: Vec<String> = vec!["{".to_string()];
    for i in 1..=300 {
        let comma = if i == 280 || i == 300 { "" } else { "," };
        big_lines.push(format!("  \"k{i}\": {i}{comma}"));
    }
    big_lines.push("}".to_string());
    std::fs::write(ws_dir.join("broken_large.json"), big_lines.join("\n") + "\n").unwrap();

    // 3. Markdown file with multiple sections
    let md_text = "# Intro\n\nOpening line.\n\n## Details\n\nDetailed section body.\n";
    std::fs::write(ws_dir.join("guide.md"), md_text).unwrap();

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
    let sess = store
        .create_session("Docs", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    let _ = store.update_session_workspace(
        &sess.id,
        Some(&ws_dir.to_string_lossy()),
        true,
        Some("broken_small.json"),
    );

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    let dbl_click_at = |window: &mut Window, pos: Point<Pixels>, shift: bool, cx: &mut App| {
        let mods = gpui_kit::Modifiers {
            shift,
            ..gpui_kit::Modifiers::default()
        };
        let _ = window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: pos,
                modifiers: mods,
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        let _ = window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: pos,
                modifiers: mods,
                click_count: 2,
                first_mouse: false,
            }),
            cx,
        );
    };

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // --- 1. Small broken JSON: red error banner click opens full raw file & commits fix ---
        assert!(
            app_entity
                .read(cx)
                .doc
                .active_structured
                .as_ref()
                .is_some_and(|d| !d.validation.is_valid())
        );
        assert!(window.find("jinrai-structured-error-banner").visible());
        window.click("jinrai-structured-error-banner", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert_eq!(app.workspace.editing_file.as_deref(), Some("broken_small.json"));
            assert!(
                app.workspace.editing_snippet.is_none(),
                "Small broken JSON must open full file in Prompt"
            );
            assert_eq!(app.prompt.input.read(cx).value().as_str(), broken_small);
        }
        // Cancel, then verify double-clicking a broken line also falls back to full raw file
        app_entity.update(cx, |app, cx| app.cancel_edit_ws_file(window, cx));
        window.render_frame(cx);
        let line3_pos = window.find("structured-line-3").bounds().center();
        dbl_click_at(window, line3_pos, false, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.editing_file.as_deref(),
            Some("broken_small.json")
        );
        assert!(app_entity.read(cx).workspace.editing_snippet.is_none());

        // Fix the missing comma & commit via Ctrl+Enter
        let fixed_small = "{\n  \"name\": \"Jinrai\",\n  \"version\": 1\n}\n";
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(fixed_small, window, cx);
            });
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .doc
                .active_structured
                .as_ref()
                .is_some_and(|d| d.validation.is_valid()),
            "Fixed small JSON must now validate cleanly"
        );

        // --- 2. Valid JSON: empty tail double-click & Shift+double-click yank FULL file ---
        assert!(window.find("jinrai-structured-empty-tail").visible());
        let tail_pos = window.find("jinrai-structured-empty-tail").bounds().center();
        dbl_click_at(window, tail_pos, false, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.editing_file.as_deref(),
            Some("broken_small.json")
        );
        assert!(
            app_entity.read(cx).workspace.editing_snippet.is_none(),
            "Double-clicking empty tail below lines must yank full file"
        );
        app_entity.update(cx, |app, cx| app.cancel_edit_ws_file(window, cx));
        window.render_frame(cx);

        let line2_pos = window.find("structured-line-2").bounds().center();
        dbl_click_at(window, line2_pos, true, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.editing_file.as_deref(),
            Some("broken_small.json")
        );
        assert!(
            app_entity.read(cx).workspace.editing_snippet.is_none(),
            "Shift+double-click on a structured line must yank full file"
        );
        app_entity.update(cx, |app, cx| app.cancel_edit_ws_file(window, cx));
        window.render_frame(cx);

        // --- 3. Large broken JSON (> 250 lines): opens ±15 raw LineRange window & splices cleanly ---
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("broken_large.json", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-structured-error-banner").visible());
        window.click("jinrai-structured-error-banner", cx);
        window.render_frame(cx);
        let (start_ln, end_ln) = match app_entity.read(cx).workspace.editing_snippet {
            Some(ActiveSnippetEdit::LineRange {
                start_line,
                end_line,
            }) => (start_line, end_line),
            ref other => panic!(
                "Large broken JSON must open LineRange raw window, got {:?}",
                other
            ),
        };
        assert!(end_ln - start_ln <= 32, "Window must be bounded ±15 lines");
        let patched_win = app_entity
            .read(cx)
            .prompt
            .input
            .read(cx)
            .value()
            .to_string()
            .replace("\"k280\": 280\n", "\"k280\": 280,\n");
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(patched_win, window, cx);
            });
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .doc
                .active_structured
                .as_ref()
                .is_some_and(|d| d.validation.is_valid()),
            "Splicing raw LineRange fix in large JSON must make full file valid"
        );
        let disk_large = std::fs::read_to_string(ws_dir.join("broken_large.json")).unwrap();
        assert!(disk_large.contains("\"k1\": 1,"));
        assert!(disk_large.contains("\"k280\": 280,"));
        assert!(disk_large.contains("\"k300\": 300\n"));

        // --- 4. Markdown with active section: header spacer, breadcrumb spacer & Shift+dbl-click yank full file ---
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("guide.md", Some(window), cx);
            app.doc.active_md_section = Some(1); // `#details`
            app.sync_doc_views(Some(window), cx);
        });
        window.render_frame(cx);

        // Plain double-click on Markdown body still yanks the focused section
        let md_pos = window.find("jinrai-doc-text-surface").bounds().center();
        dbl_click_at(window, md_pos, false, cx);
        window.render_frame(cx);
        assert!(
            matches!(
                app_entity.read(cx).workspace.editing_snippet,
                Some(ActiveSnippetEdit::MarkdownNode { .. })
            ),
            "Plain double-click with active section must still yank section"
        );
        app_entity.update(cx, |app, cx| app.cancel_edit_ws_file(window, cx));
        window.render_frame(cx);

        // Shift+double-click on Markdown body yanks full file even with active section
        app_entity.update(cx, |app, cx| {
            app.doc.active_md_section = Some(1);
            app.sync_doc_views(Some(window), cx);
        });
        window.render_frame(cx);
        dbl_click_at(window, md_pos, true, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.editing_file.as_deref(), Some("guide.md"));
        assert!(
            app_entity.read(cx).workspace.editing_snippet.is_none(),
            "Shift+double-click on Markdown must yank full file"
        );
        app_entity.update(cx, |app, cx| app.cancel_edit_ws_file(window, cx));
        window.render_frame(cx);

        // Double-click Document header spacer yanks full file
        let hdr_pos = window.find("jinrai-doc-header-spacer").bounds().center();
        dbl_click_at(window, hdr_pos, false, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.editing_file.as_deref(), Some("guide.md"));
        assert!(
            app_entity.read(cx).workspace.editing_snippet.is_none(),
            "Double-clicking Document header spacer must yank full file"
        );
        app_entity.update(cx, |app, cx| app.cancel_edit_ws_file(window, cx));
        window.render_frame(cx);

        // Double-click top Breadcrumb bar spacer yanks full file
        let crumb_pos = window.find("jinrai-doc-breadcrumb-spacer").bounds().center();
        dbl_click_at(window, crumb_pos, false, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.editing_file.as_deref(), Some("guide.md"));
        assert!(
            app_entity.read(cx).workspace.editing_snippet.is_none(),
            "Double-clicking top Breadcrumb bar spacer must yank full file"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn workspace_context_menu_and_recoverable_trash_flow(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_ws_ctx_trash_ui_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    std::fs::write(ws_dir.join("alpha.md"), "# Alpha\n\nFirst draft.").unwrap();
    std::fs::write(ws_dir.join("beta.md"), "# Beta\n\nSecond draft.").unwrap();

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
            let mut app = JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx);
            app.workspace.dir = Some(ws_dir.clone());
            app.layout.doc_col_open = true;
            app.refresh_workspace_files();
            app.open_workspace_doc("alpha.md", Some(window), cx);
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        let right_click_at = |window: &mut Window, pos: Point<Pixels>, cx: &mut App| {
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Right,
                    position: pos,
                    modifiers: gpui_kit::Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
        };

        window.render_frame(cx);

        // 1. Right-clicking inside the Document body opens the Document Context Menu (not header!)
        let doc_pos = window.find("jinrai-doc-text-surface").bounds().center();
        right_click_at(window, doc_pos, cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-ws-context-menu").visible());
        assert!(
            window.try_find("ws-ctx-open").is_none(),
            "Redundant 'Open Document' must be hidden when right-clicking the already-open document"
        );
        assert!(window.find("ws-ctx-edit").visible());
        assert!(window.find("ws-ctx-toggle-raw").visible());
        assert!(window.find("ws-ctx-zen").visible());
        assert!(window.find("ws-ctx-sec-context").visible());
        assert!(window.find("ws-ctx-pin").visible());
        assert!(window.find("ws-ctx-tag").visible());
        assert!(window.find("ws-ctx-sec-file").visible());
        assert!(window.find("ws-ctx-copy-content").visible());
        assert!(window.find("ws-ctx-copy-path").visible());
        assert!(window.find("ws-ctx-trash").visible());

        // Pin via context menu
        window.click("ws-ctx-pin", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-ws-context-menu").is_none());
        assert!(
            app_entity
                .read(cx)
                .workspace
                .pinned_context
                .iter()
                .any(|p| p.rel_path == "alpha.md")
        );

        // 2. Open Workspace modal, right-click alpha.md row, and Move to Trash
        app_entity.update(cx, |app, cx| {
            app.workspace.panel_open = true;
            cx.notify();
        });
        window.render_frame(cx);
        let row0_pt = window.find("ws-file-row-0").bounds().center();
        right_click_at(window, row0_pt, cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-ws-context-menu").visible());
        window.click("ws-ctx-trash", cx);
        window.render_frame(cx);

        assert!(!ws_dir.join("alpha.md").exists());
        assert_eq!(app_entity.read(cx).workspace.trash_count, 1);
        assert!(
            !app_entity
                .read(cx)
                .workspace
                .pinned_context
                .iter()
                .any(|p| p.rel_path == "alpha.md"),
            "Moving a pinned file to Trash must automatically clear its context pin"
        );
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("beta.md"),
            "Trashing the active doc must cleanly advance active_doc to the next available file"
        );

        // 3. Switch to Trash view inside Workspace modal, right-click trashed row, and Restore
        window.click("ws-trash-toggle-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.trash_view);
        assert!(window.find("ws-trash-row-0").visible());
        let trash_pt = window.find("ws-trash-row-0").bounds().center();
        right_click_at(window, trash_pt, cx);
        window.render_frame(cx);
        assert!(window.find("ws-ctx-restore").visible());
        assert!(window.find("ws-ctx-perm-delete").visible());

        window.click("ws-ctx-restore", cx);
        window.render_frame(cx);
        assert!(ws_dir.join("alpha.md").is_file());
        assert_eq!(app_entity.read(cx).workspace.trash_count, 0);
        assert!(!app_entity.read(cx).workspace.trash_view);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}






