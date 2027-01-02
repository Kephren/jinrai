use super::*;

#[gpui_kit::test]
fn switches_find_bar_and_global_fts5_search(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_p2_test_{}", std::process::id()));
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
    let s1 = store
        .create_session("Alpha", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .append_turn(&s1.id, "assistant", "Alpha builds fast Rust GUIs.", "", "gemma4:latest")
        .unwrap();
    let s2 = store
        .create_session("MOSS", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .append_turn(&s2.id, "assistant", "Generated thunderclap portrait with moss-turbo.", "", "ComfyUI")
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

        // Switch toggles work and keep Markdown width stable
        let brief_left_before = window.find("toggle-brief").bounds().left();
        window.click("toggle-images", cx);
        assert!(!app_entity.read(cx).results.images_enabled);
        window.click("toggle-markdown", cx);
        assert!(!app_entity.read(cx).results.markdown_formatted);
        assert_eq!(window.find("toggle-brief").bounds().left(), brief_left_before);
        window.click("toggle-markdown", cx);
        assert!(app_entity.read(cx).results.markdown_formatted);

        // Prompt header Switch toggles (Thinking & Diffusion default ON; Online defaults OFF)
        assert!(app_entity.read(cx).comfy.diffusion_enabled);
        window.click("toggle-thinking", cx);
        window.click("toggle-diffusion", cx);
        window.click("toggle-online", cx);
        assert!(!app_entity.read(cx).llm.thinking_enabled);
        assert!(!app_entity.read(cx).comfy.diffusion_enabled);
        assert!(app_entity.read(cx).llm.online_enabled);

        // Find-in-Results bar (Ctrl+F / button)
        window.click("toggle-find", cx);
        assert!(window.find("jinrai-find-bar").visible());
        app_entity.update(cx, |app, cx| {
            app.results.find_input
                .update(cx, |inp, cx| inp.set_value("Rust", window, cx));
            app.recompute_find_matches(cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).results.find_match_count, 1);

        // Global FTS5 Search across all sessions (Ctrl+Shift+F / Find bar's All Sessions)
        window.click("find-open-global", cx);
        assert!(window.find("jinrai-global-search").visible());
        app_entity.update(cx, |app, cx| {
            app.results.global_search_input
                .update(cx, |inp, cx| inp.set_value("thunderclap", window, cx));
            app.recompute_global_search(cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).results.global_search_hits.len(), 1);
        assert_eq!(app_entity.read(cx).results.global_search_hits[0].session_name, "MOSS");

        window.click("gsearch-hit-0", cx);
        assert_eq!(app_entity.read(cx).active_session_name(), "MOSS");
        assert!(!app_entity.read(cx).results.global_search_open);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn large_130kb_session_renders_and_toggles_without_hitch(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_perf_test_{}", std::process::id()));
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
    let big = store
        .create_session("BIG", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    let chunk = "## Section\n\nHere is a realistic planning response with **bold**, `code`, and lists.\n- Item 1\n- Item 2\n\n```rust\nfn fast() -> usize { 42 }\n```\n\n".repeat(20);
    for i in 0..20 {
        store
            .append_turn(&big.id, "user", &format!("Prompt {i}"), "", "")
            .unwrap();
        store
            .append_turn(&big.id, "assistant", &chunk, "short thinking", "gemma4:latest")
            .unwrap();
    }

    let t0 = std::time::Instant::now();
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        Root::new(view, window, cx)
    });
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let startup_ms = t0.elapsed().as_millis();
        assert!(startup_ms < 2000, "startup took too long: {startup_ms}ms");

        // Flip Images OFF -> ON
        let t_img = std::time::Instant::now();
        window.click("toggle-images", cx);
        window.click("toggle-images", cx);
        let img_ms = t_img.elapsed().as_millis();
        assert!(img_ms < 500, "Images toggle hitched: {img_ms}ms");

        // Flip Markdown OFF -> ON
        let t_md = std::time::Instant::now();
        window.click("toggle-markdown", cx);
        window.click("toggle-markdown", cx);
        let md_ms = t_md.elapsed().as_millis();
        assert!(md_ms < 1000, "Markdown toggle hitched: {md_ms}ms");
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn model_params_edit_last_clear_undo_copy_and_delete(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_p2_actions_{}", std::process::id()));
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
    let sess = store
        .create_session("Work", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .append_turn(&sess.id, "user", "First question", "", "")
        .unwrap();
    store
        .append_turn(&sess.id, "assistant", "First answer", "", "gemma4:latest")
        .unwrap();
    store
        .append_turn(&sess.id, "user", "Second question", "", "")
        .unwrap();
    store
        .append_turn(&sess.id, "assistant", "Second answer", "", "gemma4:latest")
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

        // 1. Model Bar dropdowns, cycling, SQLite persistence, symbol reset-to-Auto, and Context Bar
        assert!(window.find("jinrai-ctx-bar").visible());
        assert!(window.find("gpu-telemetry-btn").visible());
        app_entity.update(cx, |app, cx| {
            app.cycle_ctx(cx);
            app.cycle_temp(cx);
            app.cycle_repeat(cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).llm.ctx_override, Some(2048));
        assert_eq!(app_entity.read(cx).llm.temp_override, Some(0.0));
        assert_eq!(app_entity.read(cx).llm.repeat_penalty, Some(1.0));
        assert_eq!(
            app_entity
                .read(cx)
                .llm.ctx_select
                .read(cx)
                .selected_value()
                .map(|s| s.as_ref()),
            Some("2048")
        );

        let saved_sess = app_entity
            .read(cx)
            .store
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|s| s.id == sess.id)
            .unwrap();
        assert_eq!(saved_sess.ctx_override, Some(2048));
        assert_eq!(saved_sess.temp_override, Some(0.0));
        assert_eq!(saved_sess.repeat_penalty, Some(1.0));

        // Clicking the symbol buttons resets each dropdown to its starred default
        // (for `gemma4:latest`, Auto ✦ reflects Gemma 4's recommended Temp 1.0 and Rep 1.0)
        window.click("ctx-auto-btn", cx);
        window.click("temp-auto-btn", cx);
        window.click("rep-auto-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).llm.ctx_override, None);
        assert_eq!(app_entity.read(cx).llm.temp_override, None);
        assert_eq!(app_entity.read(cx).llm.repeat_penalty, None);
        assert_eq!(
            app_entity
                .read(cx)
                .llm.ctx_select
                .read(cx)
                .selected_value()
                .map(|s| s.as_ref()),
            Some("65536 ✦")
        );
        assert_eq!(
            app_entity
                .read(cx)
                .llm.temp_select
                .read(cx)
                .selected_value()
                .map(|s| s.as_ref()),
            Some("1.0 ✦")
        );
        assert_eq!(
            app_entity
                .read(cx)
                .llm.rep_select
                .read(cx)
                .selected_value()
                .map(|s| s.as_ref()),
            Some("1.0 ✦")
        );

        // 2. Ctrl+L undoable prompt clear
        app_entity.update(cx, |app, cx| {
            app.prompt.input
                .update(cx, |inp, cx| inp.set_value("My unsent draft", window, cx));
            app.clear_prompt_undoable(window, cx);
        });
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            ""
        );
        app_entity.update(cx, |app, cx| {
            app.clear_prompt_undoable(window, cx);
        });
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "My unsent draft"
        );

        // 3. Edit Last Entry (Alt+E) preserves draft, shows Cancel button, and restores draft on Cancel
        app_entity.update(cx, |app, cx| {
            app.start_edit_last_entry(window, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.editing_turn.is_some());
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Second question"
        );
        assert!(window.find("cancel-edit-btn").visible());
        window.click("cancel-edit-btn", cx);
        assert!(app_entity.read(cx).prompt.editing_turn.is_none());
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "My unsent draft"
        );

        // 4. Copy latest assistant reply (Ctrl+Shift+C) & Pull into Prompt (Ctrl+Shift+Up)
        app_entity.update(cx, |app, cx| {
            app.copy_last_reply(cx);
        });
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()),
            Some("Second answer".to_string())
        );
        // Pull into empty prompt via real Ctrl+Shift+Up
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end(String::new(), true, window, cx);
        });
        window.render_frame(cx);
        window.press("ctrl-shift-up", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Second answer"
        );
        // Pull into non-empty prompt inserts at cursor (e.g. `/create-image ` + Ctrl+Shift+Up)
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("/create-image ".into(), true, window, cx);
        });
        window.render_frame(cx);
        window.press("ctrl-shift-up", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "/create-image Second answer"
        );

        // 5. Delete last entry pair removes both "Second question" & "Second answer"
        app_entity.update(cx, |app, cx| {
            app.delete_last_entry(window, cx);
        });
        assert_eq!(app_entity.read(cx).turns.len(), 2);
        assert_eq!(app_entity.read(cx).turns[1].content, "First answer");
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn collapsible_thinking_and_code_block_copy(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_p2_rich_{}", std::process::id()));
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
    let sess = store
        .create_session("Rich", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    let code_body = "fn zap() -> u32 { 42 }";
    let asst_turn = store
        .append_turn(
            &sess.id,
            "assistant",
            &format!("Try this:\n\n```rust\n{code_body}\n```\n"),
            "secret reasoning chain",
            "gemma4:latest",
        )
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

        // Fenced code-block badge + actions sit lifted at the top of the block, strictly
        // above the reserved top-padding clearance for line 1 of fenced/expanded text,
        // and clicking Copy works through real mouse dispatch!
        let hash = fnv1a_hash(code_body);
        let bar_id = SharedString::from(format!("code-actions-bar-{hash:016x}"));
        let badge_id = SharedString::from(format!("code-lang-badge-{hash:016x}"));
        let copy_id = SharedString::from(format!("code-copy-{hash:016x}"));
        let bar_el = window.find(bar_id);
        let badge_el = window.find(badge_id);
        let copy_el = window.find(copy_id.clone());
        assert!(bar_el.visible() && badge_el.visible() && copy_el.visible());
        let bar_b = bar_el.bounds();
        let badge_b = badge_el.bounds();
        let copy_b = copy_el.bounds();
        let ui_px = f32::from(cx.theme().font_size);
        let (btn_h, pill_h, top_pad) = code_block_header_metrics(ui_px);
        assert!(
            (f32::from(copy_b.size.height) - btn_h).abs() <= 1.5
                && (f32::from(badge_b.size.height) - pill_h).abs() <= 1.5,
            "unexpected fenced header heights: copy={:?} (expected {btn_h}), badge={:?} (expected {pill_h})",
            copy_b.size.height,
            badge_b.size.height
        );
        // The lifted action bar sits at `y = 0.5*ui_px - 4` inside the code block while line 1
        // starts at `y = top_pad`, guaranteeing >= 8px of clean vertical clearance above text.
        let lifted_bar_bottom_rel = (0.5 * ui_px - 4.0) + f32::from(bar_b.size.height);
        assert!(
            lifted_bar_bottom_rel + 8.0 <= top_pad,
            "fenced header bar must clear line 1 of block text by >=8px: bar_bottom_rel={lifted_bar_bottom_rel}, top_pad={top_pad}"
        );
        // Badge sits directly to the left of Copy on the same horizontal header row (no wrap/overlap)
        assert!(
            badge_b.right() < copy_b.origin.x
                && (f32::from(badge_b.center().y) - f32::from(copy_b.center().y)).abs() <= 2.0,
            "badge and Copy must share a single aligned header row: badge={badge_b:?}, copy={copy_b:?}"
        );
        window.click(copy_id, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).status_text.as_ref(),
            "Copied code block to clipboard"
        );
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()),
            Some(code_body.to_string())
        );

        // Thinking starts expanded when Brief is OFF
        assert!(
            app_entity
                .read(cx)
                .results.cached_transcript_raw
                .contains("secret reasoning chain")
        );
        assert!(
            app_entity
                .read(cx)
                .results.cached_transcript_raw
                .contains("- Thinking")
        );

        // Clicking the per-turn toggle link collapses only that turn's thinking
        let link = format!("jinrai://toggle-think/{}", asst_turn.id);
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click(&link, window, cx);
        });
        window.render_frame(cx);
        assert!(
            !app_entity
                .read(cx)
                .results.cached_transcript_raw
                .contains("secret reasoning chain")
        );
        assert!(
            app_entity
                .read(cx)
                .results.cached_transcript_raw
                .contains("+ Thinking")
        );

        // Clicking again expands it back (completed entry shows word + token count)
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click(&link, window, cx);
        });
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .results.cached_transcript_raw
                .contains("secret reasoning chain")
        );
        assert!(
            app_entity
                .read(cx)
                .results.cached_transcript_raw
                .contains("tk)")
        );

        // While actively processing in Brief mode, show looping spinner + elapsed seconds (not word count!)
        // — including when models stream inline `<think>...</think>` inside content!
        app_entity.update(cx, |app, cx| {
            app.results.brief_mode = true;
            app.llm.busy = true;
            app.llm.streaming_thinking = "Evaluating options deeply".into();
            app.llm.streaming_content = "<think>hidden inline reasoning</think>Visible answer".into();
            app.llm.thinking_started_at = Some(Instant::now() - Duration::from_millis(2400));
            app.llm.thinking_tick = 1;
            app.sync_results_views(Some(window), cx);
        });
        window.render_frame(cx);
        let live_md = app_entity.read(cx).results.cached_transcript_raw.clone();
        assert!(live_md.contains("`[/]` *Thinking — 2s*"), "live_md={live_md}");
        assert!(!live_md.contains("hidden inline reasoning"));
        assert!(live_md.contains("Visible answer"));
        assert!(!live_md.contains("*Thinking… (3 words)*"));

        // Non-thinking / Thinking-OFF models still show immediate animated waiting feedback
        // in Results until the first token arrives so cloud/slow responses never look stuck.
        app_entity.update(cx, |app, cx| {
            app.llm.thinking_enabled = false;
            app.llm.streaming_thinking.clear();
            app.llm.streaming_content.clear();
            app.llm.thinking_started_at = Some(Instant::now() - Duration::from_millis(2400));
            app.llm.thinking_tick = 1;
            app.sync_results_views(Some(window), cx);
        });
        window.render_frame(cx);
        let waiting_md = app_entity.read(cx).results.cached_transcript_raw.clone();
        assert!(
            waiting_md.contains("`[/]` *Waiting for gemma4:latest — 2s…*"),
            "waiting_md={waiting_md}"
        );
        app_entity.update(cx, |app, cx| {
            app.llm.busy = false;
            app.llm.thinking_enabled = true;
            app.sync_results_views(Some(window), cx);
        });

        // Top-bar Skills button opens Skills Manager modal cleanly
        window.click("skills-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.skills_modal_open);
        assert!(window.find("jinrai-skills-panel").visible());
        window.click("skills-btn", cx);
        window.render_frame(cx);

        // Compact button is disabled when fewer than 6 messages exist
        assert!(app_entity.read(cx).turns.len() < 6);
    })
    .unwrap();

    // Real Brief switch + label + shortcut on a >5KB transcript while scrolled up (`autoscroll = false`):
    // async >4KB Markdown parse MUST notify JinraiApp so expanded thinking repaints immediately!
    let big_thinking = format!("LONG_TRACE_MARKER {}", "reasoning step detail ".repeat(260));
    let notify_count = std::rc::Rc::new(std::cell::Cell::new(0usize));
    let notify_clone = notify_count.clone();
    let _obs = cx.update(|cx| {
        cx.observe(&app_entity, move |_, _| {
            notify_clone.set(notify_clone.get() + 1);
        })
    });

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.llm.busy = false;
            app.llm.streaming_thinking.clear();
            app.llm.streaming_content.clear();
            let sid = app.active_session_id.clone();
            let t = app
                .store
                .append_turn(
                    &sid,
                    "assistant",
                    "Final concise reply.",
                    &big_thinking,
                    "gemma4:latest",
                )
                .unwrap();
            app.turns.push(t);
            app.results.brief_mode = true;
            app.results.thinking_overrides.clear();
            app.results.autoscroll = false;
            app.sync_results_views(Some(window), cx);
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();

    // 1. Uncheck real Brief switch -> must expand thinking AND notify JinraiApp when async >4KB parse finishes!
    let notifies_after_click = cx
        .update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(app_entity.read(cx).results.brief_mode);
            assert!(
                !app_entity
                    .read(cx)
                    .results
                    .cached_transcript_raw
                    .contains("LONG_TRACE_MARKER")
            );
            window.click("toggle-brief", cx);
            notify_count.get()
        })
        .unwrap();
    cx.run_until_parked();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            !app_entity.read(cx).results.brief_mode,
            "Clicking toggle-brief must uncheck Brief"
        );
        assert!(
            app_entity
                .read(cx)
                .results
                .cached_transcript_raw
                .contains("LONG_TRACE_MARKER"),
            "Unchecking Brief must expand completed thinking traces"
        );
        assert!(
            notify_count.get() > notifies_after_click,
            "Async >4KB Markdown parse must notify JinraiApp even when autoscroll == false!"
        );

        // 2. Click real Brief label -> collapses back to Brief ON
        window.click("toggle-brief-label", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(app_entity.read(cx).results.brief_mode);
        assert!(
            !app_entity
                .read(cx)
                .results
                .cached_transcript_raw
                .contains("LONG_TRACE_MARKER")
        );

        // 3. Real keyboard shortcut (Ctrl+Shift+H / Cmd+Shift+H) -> expands back!
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-shift-h"
            } else {
                "ctrl-shift-h"
            },
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(!app_entity.read(cx).results.brief_mode);
        assert!(
            app_entity
                .read(cx)
                .results
                .cached_transcript_raw
                .contains("LONG_TRACE_MARKER")
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn phase6_theme_accent_skills_and_help_modals(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        // Verify dark mode primary button is a colored accent (not stark white!)
        let theme = cx.theme();
        assert!(theme.colors.button_primary.s > 0.25);
        assert!(theme.colors.button_primary.l < 0.85);
        // Verify muted_foreground is bright enough so 0.5-opacity Fish ghost text is legible
        assert!(theme.colors.muted_foreground.l > 0.55);
        // Verify full ThemeConfig + Theme::update consistency across ALL button variants,
        // PopupMenu tokens, and Editor DiagnosticPopover status colors (zero token drift!)
        assert_eq!(theme.tokens.popover.color, theme.colors.popover);
        assert_eq!(theme.tokens.accent.color, theme.colors.accent);
        assert_eq!(theme.tokens.primary.color, theme.colors.primary);
        assert_eq!(theme.tokens.button_primary.color, theme.colors.button_primary);
        assert_eq!(theme.tokens.button_secondary.color, theme.colors.button_secondary);
        assert_eq!(theme.tokens.button_danger.color, theme.colors.button_danger);
        assert_eq!(theme.tokens.button_danger_hover.color, theme.colors.button_danger_hover);
        assert_eq!(theme.tokens.button_danger_active.color, theme.colors.button_danger_active);
        // Danger buttons use subtle translucent tint (20% -> 30% hover -> 40% active) with crisp
        // danger foreground icon/text—never opaque solid red-on-red!
        assert!(
            theme.colors.button_danger.a < 0.35,
            "button_danger should be a subtle translucent tint, got alpha {}",
            theme.colors.button_danger.a
        );
        assert!(theme.colors.button_danger_hover.a > theme.colors.button_danger.a);
        assert!(theme.colors.button_danger_active.a > theme.colors.button_danger_hover.a);
        assert_eq!(theme.colors.button_danger_foreground, theme.colors.danger);
        // Primary & default/outline buttons have distinct normal -> hover -> active states
        assert_ne!(theme.colors.button_primary, theme.colors.button_primary_hover);
        assert_ne!(theme.colors.button_primary_hover, theme.colors.button_primary_active);
        assert_ne!(theme.colors.button, theme.colors.button_hover);
        assert_ne!(theme.colors.button_hover, theme.colors.button_active);
        // Editor DiagnosticPopover uses active theme panel/fg (never gpui-component's `#0059D1` blue!)
        assert_eq!(
            theme.highlight_theme.style.status.info_background(cx),
            theme.colors.secondary
        );
        assert_eq!(
            theme.highlight_theme.style.status.info(cx),
            theme.colors.foreground
        );
        assert_eq!(
            theme.highlight_theme.style.status.warning_background(cx),
            theme.colors.secondary
        );
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_p6_{}", std::process::id()));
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
    store
        .create_session("Main", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .create_session("Second", DEFAULT_OLLAMA_URL, "gemma4:latest")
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

        // 1. Clicking top-right jinr.ai brand opens clean About modal (with MIT License & Shortcuts link)
        window.click("brand-shortcuts", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.about_modal_open);
        assert!(window.find("jinrai-about-modal").visible());

        // Clicking Escape closes About modal; bottom-right bordered `?` button opens Shortcuts modal (Ctrl+/)
        app_entity.update(cx, |app, cx| app.close_overlays(window, cx));
        window.render_frame(cx);
        assert!(!app_entity.read(cx).overlays.about_modal_open);

        window.click("app-help-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.help_modal,
            Some(HelpModalKind::Shortcuts)
        );
        assert!(window.find("jinrai-help-panel").visible());
        assert!(window.find("jinrai-help-search-wrap").visible());
        assert!(window.find("jinrai-help-match-count").visible());

        // Compact-key query ("ctrl+alt+z") filters to Zen Mode and hides unrelated rows
        app_entity.update(cx, |app, cx| {
            app.overlays.help_search_input.update(cx, |inp, cx| {
                inp.set_value("ctrl+alt+z", window, cx);
            });
        });
        window.render_frame(cx);
        assert!(window.find("help-row-Focus, Zoom & App-0").visible());
        assert!(window.try_find("help-row-Sessions, Search & Timeline-0").is_none());

        // Compact-key query ("ctrl+shift+z") filters to Redo in Prompt
        app_entity.update(cx, |app, cx| {
            app.overlays.help_search_input.update(cx, |inp, cx| {
                inp.set_value("ctrl+shift+z", window, cx);
            });
        });
        window.render_frame(cx);
        assert!(window.find("help-row-Prompt, Send & History-17").visible());
        assert!(window.try_find("help-row-Focus, Zoom & App-0").is_none());

        // Fuzzy & misspelled queries ("thesauras", "pluk", "csz") match cleanly!
        assert!(help_row_matches_fuzzy(
            "Model Bar, Server & Modals  (Alt)",
            "Alt + L",
            "Dictionary & Thesaurus (Vim Normal: K)",
            "thesauras"
        ));
        assert!(help_row_matches_fuzzy(
            "Workspace, Docs & Help",
            "Alt + Shift + E",
            "Pluck focused snippet (MD section, Table row/col/cell, or node)",
            "pluk snipet"
        ));
        assert!(help_row_matches_fuzzy(
            "Focus, Zoom & App  (Ctrl)",
            "Ctrl + Shift + Z",
            "Toggle Shosai (書斎) Writing Mode (or F11)",
            "csz"
        ));
        assert!(help_row_matches_fuzzy(
            "Edits, Clipboard & Text Objects",
            "yy",
            "Yank line to system clipboard",
            "clipbord"
        ));
        assert!(help_row_matches_fuzzy(
            "Ex Commands (:)",
            ":%s/a/b/g",
            "Regex substitute entire prompt",
            "subtitute"
        ));
        app_entity.update(cx, |app, cx| {
            app.overlays.help_search_input.update(cx, |inp, cx| {
                inp.set_value("thesauras", window, cx);
            });
        });
        window.render_frame(cx);
        assert!(
            window
                .find("help-row-Model Bar, Kōbō & Modals-11")
                .visible()
        );

        // Vim-only query ("ciw") shows empty state on Shortcuts tab with 1-click cross-tab switch to Vim!
        app_entity.update(cx, |app, cx| {
            app.overlays.help_search_input.update(cx, |inp, cx| {
                inp.set_value("ciw", window, cx);
            });
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-help-empty").visible());
        assert!(window.find("help-empty-switch").visible());
        window.click("help-empty-switch", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::Vim));
        assert!(window.find("help-row-Edits, Clipboard & Text Objects-12").visible());

        // Clear button resets filter cleanly, and close button dismisses modal
        window.click("help-search-clear", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.help_search_input.read(cx).value().as_str(),
            ""
        );
        assert!(window.find("help-row-Modes & Entry-0").visible());
        window.click("help-modal-close", cx);
        assert!(app_entity.read(cx).overlays.help_modal.is_none());

        // F1 cycles cleanly through all 6 help tabs: Shortcuts -> Vim -> Lexicon -> Commands -> Guides -> WhatsNew -> Shortcuts
        app_entity.update(cx, |app, cx| app.cycle_help_modal(window, cx));
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::Shortcuts));
        app_entity.update(cx, |app, cx| app.cycle_help_modal(window, cx));
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::Vim));
        app_entity.update(cx, |app, cx| app.cycle_help_modal(window, cx));
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::Lexicon));
        window.render_frame(cx);
        assert!(window.find("help-row-Quick Dictionary & Synonyms  (Alt + L)-0").visible());
        app_entity.update(cx, |app, cx| app.cycle_help_modal(window, cx));
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::Commands));
        window.render_frame(cx);
        assert!(window.find("help-commands-scroll").visible());
        app_entity.update(cx, |app, cx| app.cycle_help_modal(window, cx));
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::Guides));
        window.render_frame(cx);
        assert!(window.find("help-guides-scroll").visible());
        app_entity.update(cx, |app, cx| app.cycle_help_modal(window, cx));
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::WhatsNew));
        window.render_frame(cx);
        assert!(window.find("help-whats-new-scroll").visible());
        assert!(window.try_find("whats-new-release-0.28.248").is_some());
        app_entity.update(cx, |app, cx| app.cycle_help_modal(window, cx));
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::Shortcuts));
        app_entity.update(cx, |app, cx| app.close_overlays(window, cx));
        assert!(app_entity.read(cx).overlays.help_modal.is_none());

        // About modal exposes clickable "What's New" entry with live changelog filtering and Esc isolation
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("draft stays intact", window, cx);
            });
            app.overlays.about_modal_open = true;
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("about-open-whats-new").visible());
        window.click("about-open-whats-new", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).overlays.about_modal_open);
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::WhatsNew));
        assert!(window.find("help-whats-new-scroll").visible());

        // Live search filters What's New cards cleanly
        app_entity.update(cx, |app, cx| {
            app.overlays.help_search_input.update(cx, |inp, cx| {
                inp.set_value("playhead", window, cx);
            });
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("whats-new-release-0.28.248").visible());
        assert!(window.try_find("whats-new-release-0.1.0").is_none());

        // Unmatched query displays empty state
        app_entity.update(cx, |app, cx| {
            app.overlays.help_search_input.update(cx, |inp, cx| {
                inp.set_value("zzznomatch999", window, cx);
            });
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-help-empty").visible());

        // Esc closes What's New cleanly without mutating the underlying prompt draft
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.help_modal.is_none());
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_str(),
            "draft stays intact"
        );

        // 2. Floating Skills modal (Alt+K): structured bordered checkbox list, live filter & Clear
        app_entity.update(cx, |app, cx| {
            app.toggle_skills_modal_in_window(Some(window), cx);
            app.overlays.discovered_skills = vec![
                SkillEntry {
                    name: "moss-image-prompt-enhancer".to_string(),
                    description: "Craft lean natural-language prompts for MOSS-Image.".to_string(),
                    body: String::new(),
                    path: std::path::PathBuf::from("/tmp/jinrai-test-skills/moss/SKILL.md"),
                    est_tokens: 850,
                    auto_feature: None,
                },
                SkillEntry {
                    name: "qwen-image-prompt-enhancer".to_string(),
                    description: "Typography-accurate prompts for Qwen-Image.".to_string(),
                    body: String::new(),
                    path: std::path::PathBuf::from("/tmp/jinrai-test-skills/qwen/SKILL.md"),
                    est_tokens: 1120,
                    auto_feature: None,
                },
            ];
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-skills-panel").visible());
        assert!(window.find("skills-open-folder-btn").visible());
        assert!(window.find("skill-toggle-0").visible());
        assert!(window.find("skill-toggle-1").visible());

        // Clicking the 2nd checkbox row checks it, pins it above row 0, and surfaces it in Active strip!
        window.click("skill-toggle-1", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.manual_skills.len(), 1);
        assert!(window.find("skills-clear-btn").visible());
        assert!(window.find("skill-active-pill-1").visible());
        assert!(
            window.find("skill-toggle-1").bounds().origin.y
                < window.find("skill-toggle-0").bounds().origin.y,
            "Active skill must sort to the top of the list"
        );

        // Live filter narrows rows cleanly without losing checked state
        app_entity.update(cx, |app, cx| {
            app.overlays.skills_filter_input.update(cx, |inp, cx| {
                inp.set_value("qwen", window, cx);
            });
        });
        window.render_frame(cx);
        assert!(window.try_find("skill-toggle-0").is_none());
        assert!(window.find("skill-toggle-1").visible());

        // Clicking active pill removes it cleanly
        window.click("skill-active-pill-1", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.manual_skills.is_empty());

        // Modal drag & 8-edge resize: moving shifts origin 1:1, BR resize keeps top-left pinned, double-click resets
        assert!(window.find("modal-drag-hdr-skills").visible());
        assert!(window.find("modal-resize-skills-br").visible());
        assert!(window.find("modal-resize-skills-left").visible());
        assert!(window.find("modal-resize-skills-top").visible());
        let before_b = window.find("jinrai-skills-panel").bounds();
        let before_x: f32 = before_b.origin.x.into();
        let before_y: f32 = before_b.origin.y.into();
        let before_w: f32 = before_b.size.width.into();
        let before_h: f32 = before_b.size.height.into();
        app_entity.update(cx, |app, cx| {
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position: point(px(500.0), px(200.0)),
                modifiers: Default::default(),
                click_count: 1,
                first_mouse: false,
            };
            app.start_modal_drag(ModalKind::Skills, ModalDragMode::Move, &down, cx);
            let mv = MouseMoveEvent {
                position: point(px(590.0), px(255.0)),
                pressed_button: Some(MouseButton::Left),
                modifiers: Default::default(),
            };
            assert!(app.handle_modal_drag_move(&mv, cx));
            app.finish_modal_drag(cx);
        });
        window.render_frame(cx);
        let moved_b = window.find("jinrai-skills-panel").bounds();
        assert!((f32::from(moved_b.origin.x) - (before_x + 90.0)).abs() < 1.5);
        assert!((f32::from(moved_b.origin.y) - (before_y + 55.0)).abs() < 1.5);

        // Resize from bottom-right (+100w, +80h) -> top-left stays pinned!
        let moved_x: f32 = moved_b.origin.x.into();
        let moved_y: f32 = moved_b.origin.y.into();
        app_entity.update(cx, |app, cx| {
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position: point(px(700.0), px(500.0)),
                modifiers: Default::default(),
                click_count: 1,
                first_mouse: false,
            };
            app.start_modal_drag(ModalKind::Skills, ModalDragMode::ResizeBottomRight, &down, cx);
            let mv = MouseMoveEvent {
                position: point(px(800.0), px(580.0)),
                pressed_button: Some(MouseButton::Left),
                modifiers: Default::default(),
            };
            assert!(app.handle_modal_drag_move(&mv, cx));
            app.finish_modal_drag(cx);
        });
        window.render_frame(cx);
        let resized_b = window.find("jinrai-skills-panel").bounds();
        assert!((f32::from(resized_b.size.width) - (before_w + 100.0)).abs() < 1.5);
        assert!((f32::from(resized_b.size.height) - (before_h + 80.0)).abs() < 1.5);
        assert!(
            (f32::from(resized_b.origin.x) - moved_x).abs() < 1.5,
            "BR resize must keep left edge pinned"
        );
        assert!(
            (f32::from(resized_b.origin.y) - moved_y).abs() < 1.5,
            "BR resize must keep top edge pinned"
        );

        // Double-click title bar resets to centered default
        app_entity.update(cx, |app, cx| {
            let dbl = MouseDownEvent {
                button: MouseButton::Left,
                position: point(px(500.0), px(200.0)),
                modifiers: Default::default(),
                click_count: 2,
                first_mouse: false,
            };
            app.start_modal_drag(ModalKind::Skills, ModalDragMode::Move, &dbl, cx);
        });
        window.render_frame(cx);
        let reset_b = window.find("jinrai-skills-panel").bounds();
        assert!((f32::from(reset_b.origin.x) - before_x).abs() < 1.5);
        assert!((f32::from(reset_b.size.width) - before_w).abs() < 1.5);

        app_entity.update(cx, |app, cx| {
            app.close_overlays(window, cx);
        });
        assert!(!app_entity.read(cx).overlays.skills_modal_open);

        // 3. Session cycling (Ctrl+Shift+] / Ctrl+Shift+[) + Zoom + Theme toggle
        let initial_name = app_entity.read(cx).active_session_name();
        window.press("ctrl-shift-]", cx);
        window.render_frame(cx);
        assert_ne!(app_entity.read(cx).active_session_name(), initial_name);
        window.press("ctrl-shift-[", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).active_session_name(), initial_name);

        app_entity.update(cx, |app, cx| {
            app.adjust_font_size(Some(2.0), window, cx);
        });
        assert_eq!(app_entity.read(cx).config.ui.font_size, 16.0);
        app_entity.update(cx, |app, cx| {
            app.adjust_font_size(None, window, cx);
        });
        assert_eq!(app_entity.read(cx).config.ui.font_size, 14.0);

        window.click("toggle-theme", cx);
        assert!(!app_entity.read(cx).layout.dark_mode);
        {
            let th = cx.theme();
            assert!(!th.highlight_theme.appearance.is_dark());
            let ed_bg = th.highlight_theme.style.editor_background.unwrap();
            assert_eq!(ed_bg, th.colors.background);
            assert!(
                ed_bg.l > 0.65,
                "Light mode editor background must be light, got l={}",
                ed_bg.l
            );
        }
        window.click("toggle-theme", cx);
        assert!(app_entity.read(cx).layout.dark_mode);
        {
            let th = cx.theme();
            assert!(th.highlight_theme.appearance.is_dark());
            let ed_bg = th.highlight_theme.style.editor_background.unwrap();
            assert_eq!(ed_bg, th.colors.background);
            assert!(
                ed_bg.l < 0.35,
                "Dark mode editor background after Dark->Light->Dark must be dark (never stuck white), got l={}",
                ed_bg.l
            );
        }

        // 4. Direct action buttons left of Send appear when Diffusion (default ON) / Online are enabled
        assert!(app_entity.read(cx).comfy.diffusion_enabled);
        assert!(window.find("direct-comfy-btn").visible());
        app_entity.update(cx, |app, cx| {
            app.toggle_online(cx);
        });
        window.render_frame(cx);
        assert!(window.find("direct-comfy-btn").visible());
        assert!(window.find("direct-search-btn").visible());

        // 5. Vim mode paints real solid block cursor in Normal, bar in Insert, and Escape restores block
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("hello world", window, cx);
                ed.focus(window, cx);
            });
            app.toggle_vim_mode(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Normal);
        assert!(window.find("jinrai-vim-block-cursor").visible());
        // Line numbers are active in Vim mode (shifting caret X right for the gutter)
        let vim_caret_x: f32 = app_entity
            .read(cx)
            .prompt.input
            .read(cx)
            .cursor_layout()
            .map(|(b, _)| b.origin.x.into())
            .unwrap_or(0.0);

        app_entity.update(cx, |app, cx| {
            app.prompt.vim.mode = VimMode::Insert;
            app.sync_vim_cursor(cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Insert);

        // Escape exits Insert -> Normal and restores block cursor!
        app_entity.update(cx, |app, cx| {
            app.close_overlays(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.vim.mode, VimMode::Normal);
        assert!(window.find("jinrai-vim-block-cursor").visible());
        app_entity.update(cx, |app, cx| {
            app.toggle_vim_mode(window, cx);
        });
        window.render_frame(cx);
        let non_vim_caret_x: f32 = app_entity
            .read(cx)
            .prompt.input
            .read(cx)
            .cursor_layout()
            .map(|(b, _)| b.origin.x.into())
            .unwrap_or(0.0);
        assert!(
            vim_caret_x > non_vim_caret_x + 15.0,
            "Vim mode line-number gutter must offset prompt text right (vim_x={vim_caret_x}, non_vim_x={non_vim_caret_x})"
        );

        // 5b. Wide interactive floating Predictive popup (Ctrl+Space): arrow selection + click insert
        app_entity.update(cx, |app, cx| {
            app.prompt.history.push("Explain Rust lifetimes in detail".into());
            app.prompt.history.push("Explain GPUI rendering pipeline".into());
            app.set_prompt_text_at_end("Exp".into(), true, window, cx);
            app.open_floating_completions(window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-predictive-popup").visible());
        assert!(app_entity.read(cx).prompt.predictive_items.len() >= 2);
        // Click second item directly to verify mouse selection works cleanly
        window.click("pred-hit-1", cx);
        assert!(!app_entity.read(cx).prompt.predictive_popup_open);
        assert!(
            app_entity
                .read(cx)
                .prompt.input
                .read(cx)
                .value()
                .starts_with("Explain ")
        );

        // 6. Per-entry [prompt] / [<model>] headers + in-place Edit & Delete confirmation modal
        let u1_id = app_entity.update(cx, |app, cx| {
            let sid = app.active_session_id.clone();
            let u1 = app.store.append_turn(&sid, "user", "First prompt", "", "").unwrap();
            let _a1 = app
                .store
                .append_turn(&sid, "assistant", "First reply", "", "gemma4:latest")
                .unwrap();
            let _u2 = app.store.append_turn(&sid, "user", "Second prompt", "", "").unwrap();
            let _a2 = app
                .store
                .append_turn(&sid, "assistant", "Second reply", "", "gemma4:latest")
                .unwrap();
            app.turns = app.store.list_turns(&sid).unwrap();
            app.sync_results_views(Some(window), cx);
            u1.id
        });
        let md = app_entity.read(cx).results.cached_transcript_raw.clone();
        assert!(md.contains("`[prompt]`"));
        assert!(md.contains("`[gemma4:latest]`"));
        assert!(!md.contains("### You"));
        assert!(md.contains(&format!("jinrai://edit-turn/{u1_id}")));
        assert!(md.contains(&format!("jinrai://delete-turn/{u1_id}")));

        // Clicking Edit link loads Entry #1 into Prompt; in-place reply replacement keeps Entry #2 intact
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click(&format!("jinrai://edit-turn/{u1_id}"), window, cx);
        });
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "First prompt"
        );
        app_entity.update(cx, |app, _cx| {
            let sid = app.active_session_id.clone();
            app.store.update_turn_content(&u1_id, "Edited first").unwrap();
            app.store
                .replace_assistant_reply_for_user_turn(
                    &sid,
                    &u1_id,
                    "Updated first reply",
                    "",
                    "gemma4:latest",
                )
                .unwrap();
            app.turns = app.store.list_turns(&sid).unwrap();
            app.prompt.editing_turn = None;
        });
        assert_eq!(app_entity.read(cx).turns.len(), 4);
        assert_eq!(app_entity.read(cx).turns[1].content, "Updated first reply");
        assert_eq!(app_entity.read(cx).turns[2].content, "Second prompt");

        // Clicking Delete link opens confirmation modal and deletes ONLY Entry #1 pair!
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click(&format!("jinrai://delete-turn/{u1_id}"), window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-del-turn-panel").visible());
        window.click("del-turn-confirm", cx);
        assert_eq!(app_entity.read(cx).turns.len(), 2);
        assert_eq!(app_entity.read(cx).turns[0].content, "Second prompt");
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn per_session_panel_layout_and_visibility_persistence(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_panels_{}", std::process::id()));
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
    let s2 = store
        .create_session("Beta", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt.clone(), cfg.clone(), Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // Customize Alpha: hide sidebar, open doc col, custom sizes
        app_entity.update(cx, |app, cx| {
            assert_eq!(app.active_session_id, s1.id);
            app.layout.sidebar_open = false;
            app.layout.sidebar_width = 185.0;
            app.layout.doc_col_open = true;
            app.layout.doc_width = 580.0;
            app.layout.prompt_height = 310.0;
            app.persist_session_layout();
            cx.notify();
        });
        window.render_frame(cx);

        // Switch to Beta: Beta should STILL have clean default visibility & sizes (not Alpha's!)
        app_entity.update(cx, |app, cx| {
            app.select_session(s2.id.clone(), window, cx);
        });
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.layout.sidebar_open);
            assert!(!app.layout.doc_col_open);
            assert!((app.layout.prompt_height - cfg.ui.prompt_height).abs() < 1.0);
        }

        // Give Beta its own distinct layout AND a saved workspace doc while Document panel stays HIDDEN!
        let beta_ws = tmp_dir.join("beta_ws");
        std::fs::create_dir_all(&beta_ws).unwrap();
        std::fs::write(beta_ws.join("notes.md"), "# Beta Notes\nHidden by default.").unwrap();
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(beta_ws.clone());
            app.workspace.active_doc = Some("notes.md".into());
            app.layout.sidebar_open = true;
            app.layout.sidebar_width = 320.0;
            app.layout.doc_col_open = false;
            app.layout.doc_width = 390.0;
            app.layout.prompt_height = 160.0;
            app.persist_active_workspace();
            app.persist_session_layout();
            cx.notify();
        });

        // Switch back to Alpha: Alpha's exact visibility & sizes are restored!
        app_entity.update(cx, |app, cx| {
            app.select_session(s1.id.clone(), window, cx);
        });
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(!app.layout.sidebar_open);
            assert!((app.layout.sidebar_width - 185.0).abs() < 0.5);
            assert!(app.layout.doc_col_open);
            assert!((app.layout.doc_width - 580.0).abs() < 0.5);
            assert!((app.layout.prompt_height - 310.0).abs() < 0.5);
        }
    })
    .unwrap();

    // Simulate full app restart by reopening SQLite and instantiating JinraiApp fresh
    let reopened_store = JinraiStore::open(&db_path).unwrap();
    let reopened_cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let mut app2: Option<Entity<JinraiApp>> = None;
    let win2 = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, reopened_cfg, Some(cfg_path.clone()), reopened_store, false, window, cx)
        });
        app2 = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app2 = app2.unwrap();

    cx.update_window(win2.into(), |_, window, cx| {
        window.render_frame(cx);
        // Alpha loads first with its persisted layout
        {
            let app = app2.read(cx);
            assert_eq!(app.active_session_id, s1.id);
            assert!(!app.layout.sidebar_open);
            assert!((app.layout.sidebar_width - 185.0).abs() < 0.5);
            assert!(app.layout.doc_col_open);
            assert!((app.layout.doc_width - 580.0).abs() < 0.5);
            assert!((app.layout.prompt_height - 310.0).abs() < 0.5);
        }
        // Switch to Beta -> Beta's persisted layout loads intact AND doc panel stays HIDDEN even with saved workspace doc!
        app2.update(cx, |app, cx| {
            app.select_session(s2.id.clone(), window, cx);
        });
        window.render_frame(cx);
        {
            let app = app2.read(cx);
            assert!(app.layout.sidebar_open);
            assert!((app.layout.sidebar_width - 320.0).abs() < 0.5);
            assert!(!app.layout.doc_col_open);
            assert_eq!(app.doc.title.as_ref(), "notes.md");
            assert!((app.layout.doc_width - 390.0).abs() < 0.5);
            assert!((app.layout.prompt_height - 160.0).abs() < 0.5);
        }
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn results_autoscroll_manual_scroll_and_jump_to_bottom_button(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_autoscroll_{}", std::process::id()));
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
    let sess = store
        .create_session("ScrollTest", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    for i in 1..=28 {
        store
            .append_turn(
                &sess.id,
                if i % 2 == 1 { "user" } else { "assistant" },
                &format!("Entry #{i}\n\nParagraph line 1 for turn {i}.\n\nParagraph line 2 for turn {i}."),
                "",
                "gemma4:latest",
            )
            .unwrap();
    }

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1200.), px(640.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    // Wait for async TextViewState background Markdown parse to finish and notify JinraiApp!
    cx.run_until_parked();
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);

        // 1. Starts in autoscroll mode pinned to the exact bottom, with jump button hidden!
        let max_y_1: f32 = app_entity.read(cx).results.scroll.max_offset().y.into();
        let off_y_1: f32 = app_entity.read(cx).results.scroll.offset().y.into();
        assert!(max_y_1 > 200.0, "expected overflowing Results, max_y={max_y_1}");
        assert!(app_entity.read(cx).results.autoscroll);
        assert!(
            (max_y_1 + off_y_1).abs() < 2.0,
            "expected pinned at bottom: max_y={max_y_1} off_y={off_y_1}"
        );
        assert!(window.try_find("scroll-to-bottom-btn").is_none());

        // 2. Append new updates while in autoscroll mode
        app_entity.update(cx, |app, cx| {
            for j in 29..=34 {
                let t = app
                    .store
                    .append_turn(
                        &sess.id,
                        "assistant",
                        &format!("Fresh update #{j}\n\nMore lines added dynamically {j}."),
                        "",
                        "gemma4:latest",
                    )
                    .unwrap();
                app.turns.push(t);
            }
            app.sync_results_views(Some(window), cx);
            cx.notify();
        });
    })
    .unwrap();

    cx.run_until_parked();
    let (max_y_2, manual_y) = cx
        .update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let max_y_2: f32 = app_entity.read(cx).results.scroll.max_offset().y.into();
            let off_y_2: f32 = app_entity.read(cx).results.scroll.offset().y.into();
            assert!(app_entity.read(cx).results.autoscroll);
            assert!(
                (max_y_2 + off_y_2).abs() < 2.0,
                "autoscroll must track async Markdown updates: max_y={max_y_2} off_y={off_y_2}"
            );

            // 3. Scrolling UP manually switches to manual scroll & shows ArrowDownToLine button!
            let manual_y = -(max_y_2 - 220.0);
            app_entity.update(cx, |app, cx| {
                app.results.scroll.set_offset(point(px(0.), px(manual_y)));
                cx.notify();
            });
            window.render_frame(cx);
            assert!(!app_entity.read(cx).results.autoscroll);
            assert!(window.find("scroll-to-bottom-btn").visible());

            // Append more updates while in manual scroll mode -> must NOT snap down!
            app_entity.update(cx, |app, cx| {
                for j in 35..=38 {
                    let t = app
                        .store
                        .append_turn(
                            &sess.id,
                            "assistant",
                            &format!("Background stream #{j}\n\nArrived while reading earlier text."),
                            "",
                            "gemma4:latest",
                        )
                        .unwrap();
                    app.turns.push(t);
                }
                app.sync_results_views(Some(window), cx);
                cx.notify();
            });
            (max_y_2, manual_y)
        })
        .unwrap();
    let _ = max_y_2;

    cx.run_until_parked();
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let off_y_manual: f32 = app_entity.read(cx).results.scroll.offset().y.into();
        assert!(!app_entity.read(cx).results.autoscroll);
        assert!(
            (off_y_manual - manual_y).abs() < 2.0,
            "manual scroll must NOT snap down on new updates: expected {manual_y}, got {off_y_manual}"
        );

        // 4. Clicking the down-arrow-to-floor button jumps to the bottom & resumes autoscroll!
        window.click("scroll-to-bottom-btn", cx);
        window.render_frame(cx);
        window.render_frame(cx);
        let max_y_3: f32 = app_entity.read(cx).results.scroll.max_offset().y.into();
        let off_y_3: f32 = app_entity.read(cx).results.scroll.offset().y.into();
        assert!(app_entity.read(cx).results.autoscroll);
        assert!((max_y_3 + off_y_3).abs() < 2.0);
        assert!(window.try_find("scroll-to-bottom-btn").is_none());

        // 5. Scroll UP again -> manual mode -> manually scroll DOWN to bottom -> autoscroll re-engages!
        app_entity.update(cx, |app, cx| {
            app.results.scroll
                .set_offset(point(px(0.), px(-(max_y_3 - 180.0))));
            cx.notify();
        });
        window.render_frame(cx);
        assert!(!app_entity.read(cx).results.autoscroll);
        assert!(window.find("scroll-to-bottom-btn").visible());

        app_entity.update(cx, |app, cx| {
            app.results.scroll
                .set_offset(point(px(0.), px(-(max_y_3 - 4.0))));
            cx.notify();
        });
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).results.autoscroll,
            "manually scrolling down to bottom must re-engage autoscroll!"
        );
        assert!(window.try_find("scroll-to-bottom-btn").is_none());

        // 6. Scroll UP again -> Ctrl+Shift+Down jumps back to bottom & re-engages autoscroll!
        app_entity.update(cx, |app, cx| {
            app.results.scroll
                .set_offset(point(px(0.), px(-(max_y_3 - 200.0))));
            cx.notify();
        });
        window.render_frame(cx);
        assert!(!app_entity.read(cx).results.autoscroll);
        window.press("ctrl-shift-down", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).results.autoscroll);
        assert!(window.try_find("scroll-to-bottom-btn").is_none());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn sessions_sort_last_accessed_reopen_and_inline_rename(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_sess_sort_{}", std::process::id()));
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
    let zeta = store
        .create_session("Zeta", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    let alpha = store
        .create_session("Alpha", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    let middle = store
        .create_session("Middle", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(
                rt.clone(),
                cfg.clone(),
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

        // 1. Sort by Name Asc -> Alpha, Middle, Zeta; click again -> Name Desc -> Zeta, Middle, Alpha
        window.click("session-sort-name-btn", cx);
        window.render_frame(cx);
        let names_asc: Vec<String> = app_entity
            .read(cx)
            .sessions
            .iter()
            .map(|s| s.name.clone())
            .collect();
        assert_eq!(names_asc, vec!["Alpha", "Middle", "Zeta"]);

        window.click("session-sort-name-btn", cx);
        window.render_frame(cx);
        let names_desc: Vec<String> = app_entity
            .read(cx)
            .sessions
            .iter()
            .map(|s| s.name.clone())
            .collect();
        assert_eq!(names_desc, vec!["Zeta", "Middle", "Alpha"]);

        // 2. Access Middle, then Alpha -> Last Accessed Desc puts Alpha first, Middle second!
        app_entity.update(cx, |app, cx| {
            app.select_session(middle.id.clone(), window, cx);
            app.select_session(alpha.id.clone(), window, cx);
        });
        window.click("session-sort-recent-btn", cx);
        window.render_frame(cx);
        let recent_desc: Vec<String> = app_entity
            .read(cx)
            .sessions
            .iter()
            .map(|s| s.name.clone())
            .collect();
        assert_eq!(recent_desc[0], "Alpha");
        assert_eq!(recent_desc[1], "Middle");
        assert_eq!(recent_desc[2], "Zeta");

        // Toggle Last Accessed Asc -> Zeta (oldest), Middle, Alpha (newest)
        window.click("session-sort-recent-btn", cx);
        window.render_frame(cx);
        let recent_asc: Vec<String> = app_entity
            .read(cx)
            .sessions
            .iter()
            .map(|s| s.name.clone())
            .collect();
        assert_eq!(recent_asc[0], "Zeta");
        assert_eq!(recent_asc[2], "Alpha");

        // 3. Inline rename via F2: replaces the active session row in place, steals focus, commits on Enter!
        // First select Middle (so Middle becomes the last-accessed session before we reopen!)
        app_entity.update(cx, |app, cx| {
            app.select_session(middle.id.clone(), window, cx);
        });
        window.render_frame(cx);
        let sess_btn_top: f32 = window
            .find(SharedString::from(format!("sess-{}", middle.id)))
            .bounds()
            .origin
            .y
            .into();
        window.press("f2", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).renaming_session);
        let inline_top: f32 = window.find("inline-rename-row").bounds().origin.y.into();
        assert!(
            (inline_top - sess_btn_top).abs() < 6.0,
            "inline rename must appear in the exact same row as the session name: btn_y={sess_btn_top} inline_y={inline_top}"
        );
        assert!(
            gpui_kit::Focusable::focus_handle(
                app_entity.read(cx).rename_input.read(cx),
                cx
            )
            .is_focused(window)
        );
        app_entity.update(cx, |app, cx| {
            app.rename_input
                .update(cx, |inp, cx| inp.set_value("RenamedMid", window, cx));
        });
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).renaming_session);
        assert_eq!(app_entity.read(cx).active_session_name(), "RenamedMid");

        // Also works by clicking the Pencil edit button (`rename-session`)
        window.click("rename-session", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).renaming_session);
        assert!(window.find("inline-rename-row").visible());
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).renaming_session);

        // Switch sidebar sort to Name Asc so "Alpha" is first in sidebar, while "RenamedMid" was last accessed
        window.click("session-sort-name-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).sessions[0].name, "Alpha");
        let _ = zeta.id;
    })
    .unwrap();

    // 4. Reopening Jinrai on the same DB MUST open "RenamedMid" (last accessed!) even though sidebar is sorted A→Z!
    let reloaded_cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let reloaded_store = JinraiStore::open(&db_path).unwrap();
    let mut reopened_entity: Option<Entity<JinraiApp>> = None;
    let _w2 = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(
                rt,
                reloaded_cfg,
                Some(cfg_path.clone()),
                reloaded_store,
                false,
                window,
                cx,
            )
        });
        reopened_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let reopened = reopened_entity.unwrap();
    reopened.read_with(cx, |app, _| {
        assert_eq!(
            app.active_session_id, middle.id,
            "App launch must open the last accessed session!"
        );
        assert_eq!(app.session_sort_by, SessionSortBy::Name);
        assert!(app.session_sort_asc);
        assert_eq!(app.sessions[0].name, "Alpha");
    });

    // 5. Creating a new session enters inline rename focused; Esc keeps `Session <#>`, Enter applies typed name
    cx.update_window(_w2.into(), |_, window, cx| {
        window.press("ctrl-shift-n", cx);
        window.render_frame(cx);
        assert!(reopened.read(cx).renaming_session);
        assert!(window.find("inline-rename-row").visible());
        assert!(
            gpui_kit::Focusable::focus_handle(reopened.read(cx).rename_input.read(cx), cx)
                .is_focused(window)
        );
        let default_name = reopened.read(cx).active_session_name();
        assert!(default_name.starts_with("Session "));
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!reopened.read(cx).renaming_session);
        assert_eq!(reopened.read(cx).active_session_name(), default_name);

        // Second new session: type custom name + Enter
        window.press("ctrl-shift-n", cx);
        window.render_frame(cx);
        assert!(reopened.read(cx).renaming_session);
        reopened.update(cx, |app, cx| {
            app.rename_input
                .update(cx, |inp, cx| inp.set_value("Novel Book 1", window, cx));
        });
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(!reopened.read(cx).renaming_session);
        assert_eq!(reopened.read(cx).active_session_name(), "Novel Book 1");
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn global_search_results_are_spaced_scrollable_and_non_overlapping(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gsearch-layout-{}",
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
    let s1 = store
        .create_session("Storm Lab", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    let s2 = store
        .create_session("Cloud Notes", DEFAULT_OLLAMA_URL, "qwen3:latest")
        .unwrap();
    // Seed 15 multi-line turns across both sessions matching "zephyr"
    for i in 0..15 {
        let sid = if i % 2 == 0 { &s1.id } else { &s2.id };
        let role = if i % 3 == 0 { "user" } else { "assistant" };
        let model = if role == "assistant" { "gemma4:latest" } else { "" };
        store
            .append_turn(
                sid,
                role,
                &format!("Entry #{i}\n\nMulti-line markdown heading\nThe zephyr wind sweeps across ridge {i} cleanly."),
                "",
                model,
            )
            .unwrap();
    }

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

    // Open Find bar first, then switch via "All Sessions" — must close Find bar cleanly
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("ctrl-f", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).results.find_bar_open);
        window.click("find-open-global", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).results.find_bar_open);
        assert!(app_entity.read(cx).results.global_search_open);
        app_entity.update(cx, |app, cx| {
            app.results.global_search_input
                .update(cx, |inp, cx| inp.set_value("zephyr", window, cx));
            app.recompute_global_search(cx);
        });
        window.render_frame(cx);

        assert_eq!(app_entity.read(cx).results.global_search_hits.len(), 15);

        // Every search result row displays its compact local YYYY-MM-DD HH:MM timestamp cleanly
        let ts0 = window.find("gsearch-ts-0");
        assert!(ts0.visible());
        let ts0_b = ts0.bounds();
        let b0 = window.find("gsearch-hit-0").bounds();
        assert!(
            ts0_b.origin.x > b0.origin.x && ts0_b.right() <= b0.right(),
            "Timestamp must stay inside its search row cleanly: ts0={ts0_b:?}, row0={b0:?}"
        );

        // Clicking the Search Sort toggle flips Relevance <-> Newest first without closing Search
        assert!(!app_entity.read(cx).results.global_search_sort_newest);
        window.click("global-search-sort", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).results.global_search_sort_newest);
        assert!(app_entity.read(cx).results.global_search_open);
        assert_eq!(app_entity.read(cx).results.global_search_hits.len(), 15);
        // Under Newest sort, created_at timestamps are monotonically non-increasing
        let hits_newest = app_entity.read(cx).results.global_search_hits.clone();
        for pair in hits_newest.windows(2) {
            assert!(
                pair[0].created_at >= pair[1].created_at,
                "Newest sort must order hits descending by created_at: {} vs {}",
                pair[0].created_at,
                pair[1].created_at
            );
        }
        // Toggle back to Relevance
        window.click("global-search-sort", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).results.global_search_sort_newest);

        // Option B Results transcript: `[prompt]` turns include `*YYYY-MM-DD HH:MM*`,
        // while paired assistant replies right below a prompt stay uncluttered (no duplicate timestamp)
        let raw_transcript = app_entity.read(cx).results.cached_transcript_raw.clone();
        let prompt_line = raw_transcript
            .lines()
            .find(|l| l.starts_with("`[prompt]`"))
            .expect("expected `[prompt]` turn header in transcript");
        assert!(
            prompt_line.contains(" · *20") && prompt_line.contains("* · [✎ Edit]"),
            "Prompt header must show compact italic timestamp: {prompt_line}"
        );
        let paired_asst_line = raw_transcript
            .lines()
            .skip_while(|l| !l.starts_with("`[prompt]`"))
            .skip(1)
            .find(|l| l.starts_with("`[gemma4:latest]`"))
            .expect("expected paired assistant header after prompt");
        assert!(
            !paired_asst_line.contains(" · *20"),
            "Paired assistant header must NOT repeat timestamp: {paired_asst_line}"
        );

        // Results container must clamp to <= 345px and scroll instead of squashing cards
        let list_bounds = window.find("global-search-results").bounds();
        let list_h: f32 = list_bounds.size.height.into();
        assert!(
            list_h <= 345.0 && list_h >= 200.0,
            "Expected scrollable list clamped near 340px, got {list_h}px"
        );

        // Adjacent hit cards must each have generous height (>= 44px) and NEVER overlap!
        let b1 = window.find("gsearch-hit-1").bounds();
        let b2 = window.find("gsearch-hit-2").bounds();
        let h0: f32 = b0.size.height.into();
        let h1: f32 = b1.size.height.into();
        let y0: f32 = b0.origin.y.into();
        let y1: f32 = b1.origin.y.into();
        let y2: f32 = b2.origin.y.into();
        assert!(
            h0 >= 44.0 && h1 >= 44.0,
            "Search result cards must not be squashed: h0={h0}, h1={h1}"
        );
        assert!(
            y1 >= y0 + h0 + 4.0,
            "Hit 1 must sit cleanly below Hit 0 with gap (y0={y0}, h0={h0}, y1={y1})"
        );
        assert!(
            y2 >= y1 + h1 + 4.0,
            "Hit 2 must sit cleanly below Hit 1 with gap (y1={y1}, h1={h1}, y2={y2})"
        );

        // Arrow navigation can traverse past the old 12-item limit to hit 14
        for _ in 0..14 {
            window.press("down", cx);
        }
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).results.global_search_selected_idx, 14);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn typography_modal_mono_zoom_sync_and_font_persistence(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-typography-ui-{}",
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
    let _ = store
        .create_session("Writing", DEFAULT_OLLAMA_URL, "gemma4:latest")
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
        // Default context label is 65536 ✦ when no model is loaded in VRAM
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .llm.ctx_select
                .read(cx)
                .selected_value()
                .map(|s| s.as_ref()),
            Some("65536 ✦")
        );

        // Global zoom scales UI, Prompt, and Document sizes together cleanly (no 0.94x shrink!)
        app_entity.update(cx, |app, cx| {
            app.adjust_font_size(Some(4.0), window, cx);
        });
        window.render_frame(cx);
        assert_eq!(cx.theme().font_size, px(18.0));
        assert_eq!(cx.theme().mono_font_size, px(18.0));
        assert_eq!(app_entity.read(cx).config.ui.doc_font_size, 18.0);

        // /font opens Typography modal; adjust each of the 3 independent sizes & pick custom fonts
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/font".to_string(), 5, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.font_modal_open);
        assert!(window.find("jinrai-font-panel").visible());

        window.click("doc-font-size-inc", cx);
        window.click("doc-font-size-inc", cx);
        window.click("prompt-font-size-dec", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).config.ui.font_size, 18.0);
        assert_eq!(app_entity.read(cx).config.ui.prompt_font_size, 17.0);
        assert_eq!(app_entity.read(cx).config.ui.doc_font_size, 20.0);
        assert_eq!(cx.theme().mono_font_size, px(17.0));

        app_entity.update(cx, |app, cx| {
            app.confirm_picker_item(
                PickerKind::DocFont,
                SharedString::from("iA Writer Quattro S"),
                window,
                cx,
            );
            app.confirm_picker_item(
                PickerKind::MonoFont,
                SharedString::from("JetBrainsMono Nerd Font"),
                window,
                cx,
            );
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).config.ui.doc_font, "iA Writer Quattro S");
        assert_eq!(app_entity.read(cx).config.ui.mono_font, "JetBrainsMono Nerd Font");

        // Esc closes Typography modal cleanly
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).overlays.font_modal_open);
    })
    .unwrap();

    // Reload config.toml from disk to verify persistence of all 3 independent font sizes
    let reloaded = JinraiConfig::load_or_create(&cfg_path).unwrap();
    assert_eq!(reloaded.ui.font_size, 18.0);
    assert_eq!(reloaded.ui.prompt_font_size, 17.0);
    assert_eq!(reloaded.ui.doc_font_size, 20.0);
    assert_eq!(reloaded.ui.doc_font, "iA Writer Quattro S");
    assert_eq!(reloaded.ui.mono_font, "JetBrainsMono Nerd Font");

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase23_app_guide_fts_slash_guide_f1_tab_and_global_search(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    // 1. Drift-guard: harvested shortcuts and CONTROL_REGISTRY populate SQLite FTS5 cleanly
    let harvested = crate::keybindings::harvest_all_shortcuts();
    assert!(
        harvested.len() >= 40,
        "expected >= 40 harvested shortcuts from keybindings.rs, got {}",
        harvested.len()
    );
    let (fp, entries) = build_app_guide_catalog(&harvested);
    assert!(!fp.is_empty());
    assert!(entries.len() >= PLAYBOOKS.len() + jinrai_core::CONTROL_REGISTRY.len());

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-phase23-guide-{}",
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

    let window_handle = cx.open_window(size(px(1440.), px(960.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 2. Startup sync already populated SQLite app_guide_fts
            let init_hits = app_entity
                .read(cx)
                .store
                .search_app_guide("rollback ai edit backup", 5)
                .unwrap();
            assert!(
                init_hits.iter().any(|h| h.id == "playbook-time-travel-history"),
                "expected time-travel playbook on natural query, got {:?}",
                init_hits.iter().map(|h| &h.id).collect::<Vec<_>>()
            );

            // 3. /guide --fast runs instant 0-tk FTS5 guide card straight into Results with deep links
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at(
                    "/guide --fast rollback ai edit".to_string(),
                    31,
                    true,
                    window,
                    cx,
                );
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            let last_reply = app_entity
                .read(cx)
                .turns
                .last()
                .map(|t| t.content.clone())
                .unwrap_or_default();
            assert!(
                last_reply.contains("Time-Travel Backup History")
                    && last_reply.contains("jinrai://guide-yank/"),
                "expected grounded guide card with deep links, got:\n{last_reply}"
            );

            // 4. Deep-link execution: jinrai://guide-yank/ enters command mode (docked header);
            //    jinrai://guide-open/ jumps UI
            app_entity.update(cx, |app, cx| {
                let uri = format!(
                    "jinrai://guide-yank/{}",
                    jinrai_core::encode_guide_uri_component("/undo-edit")
                );
                app.handle_markdown_link_click(&uri, window, cx);
            });
            window.render_frame(cx);
            assert_eq!(
                app_entity
                    .read(cx)
                    .prompt
                    .armed_action
                    .as_ref()
                    .map(|a| a.cmd),
                Some("/history"),
                "expected guide-yank deep link for /undo-edit alias to prime canonical /history in command mode"
            );
            assert!(
                app_entity.read(cx).prompt.input.read(cx).value().is_empty(),
                "guide-yank must keep Prompt clean of raw /undo-edit text"
            );

            app_entity.update(cx, |app, cx| {
                app.handle_markdown_link_click("jinrai://guide-open/font", window, cx);
            });
            window.render_frame(cx);
            assert!(
                app_entity.read(cx).overlays.font_modal_open,
                "expected guide-open/font to open Typography modal"
            );
            app_entity.update(cx, |app, cx| app.close_overlays(window, cx));

            // 5. F1 -> Guides tab renders Journey filter pills (Visual filters cleanly to Comfy/Deck/Timeline),
            // live-filters via FTS5, and executes action chip
            app_entity.update(cx, |app, cx| {
                app.overlays.help_modal = Some(HelpModalKind::Guides);
                app.overlays.help_search_input.update(cx, |inp, cx| {
                    inp.set_value("", window, cx);
                });
                cx.notify();
            });
            window.render_frame(cx);
            assert!(window.find("help-guide-journey-visual").visible());
            window.click("help-guide-journey-visual", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).overlays.help_guide_journey, GuideJourney::Visual);
            assert!(window
                .find("help-guide-card-playbook-comfy-active-prompt")
                .visible());
            assert!(window
                .find("help-guide-card-playbook-vision-multimodal")
                .visible());
            assert!(
                window
                    .try_find("help-guide-card-playbook-comfy-matrix-compare")
                    .is_some(),
                "Visual journey must include the Matrix & Compare playbook"
            );
            assert!(
                window
                    .try_find("help-guide-card-playbook-timeline-render-queue")
                    .is_some(),
                "Visual journey must include the Timeline & Queue playbook"
            );
            assert!(
                window
                    .try_find("help-guide-card-playbook-table-filter-chart")
                    .is_none(),
                "Visual journey filter must hide Data playbooks"
            );
            window.click("help-guide-journey-all", cx);
            window.render_frame(cx);

            app_entity.update(cx, |app, cx| {
                app.overlays.help_search_input.update(cx, |inp, cx| {
                    inp.set_value("chart spreadsheet", window, cx);
                });
                cx.notify();
            });
            window.render_frame(cx);
            assert!(window
                .find("help-guide-card-playbook-table-filter-chart")
                .visible());
            window.click("guide-pb-act-playbook-table-filter-chart-1", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).overlays.help_modal.is_none());
            {
                let app = app_entity.read(cx);
                let act = app
                    .prompt
                    .armed_action
                    .as_ref()
                    .expect("Playbook action chip must prime /chart in command mode");
                assert_eq!(act.cmd, "/chart");
                assert_eq!(
                    act.params
                        .iter()
                        .find(|p| p.name == "type")
                        .and_then(|p| p.value.as_deref()),
                    Some("bar"),
                    "Playbook action chip must pre-fill `type=bar` in command mode"
                );
            }

            // 6. Ctrl+Shift+F Global Search surfaces compact App Guide group (both unified and `guide:` prefix)
            app_entity.update(cx, |app, cx| {
                app.open_global_search(window, cx);
                app.results.global_search_input.update(cx, |inp, cx| {
                    inp.set_value("guide:chart", window, cx);
                });
                app.recompute_global_search(cx);
            });
            window.render_frame(cx);
            assert!(
                !app_entity.read(cx).results.global_search_guide_hits.is_empty(),
                "expected guide:chart to return App Guide hits"
            );
            assert!(window.find("gsearch-guide-hit-0").visible());
        })
        .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn global_shortcuts_survive_popover_close_modal_close_and_focus_loss(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-focus-guard-{}",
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

        // 1. Explicit window.blur(cx) (simulates any unmounted popover/button/select dropping focus):
        //    on_focus_lost must automatically re-anchor focus inside JinraiApp on the very next frame
        //    so F1, Alt+D, and Ctrl+L keep working without requiring a mouse click!
        window.blur(cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .root_focus_handle
                .contains_focused(window, cx),
            "on_focus_lost must keep focus anchored inside JinraiApp"
        );

        // F1 opens Help immediately
        window.press("f1", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.help_modal,
            Some(HelpModalKind::Shortcuts)
        );
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.help_modal.is_none());

        // 2. Open Find bar, focus its input, click find-close -> Alt+D & Ctrl+L must still fire!
        window.press("ctrl-f", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).results.find_bar_open);
        window.click("find-close", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).results.find_bar_open);

        let doc_before = app_entity.read(cx).layout.doc_col_open;
        window.press("alt-d", cx);
        window.render_frame(cx);
        assert_ne!(
            app_entity.read(cx).layout.doc_col_open,
            doc_before,
            "Alt+D must fire immediately after closing Find bar"
        );

        // 3. Open Alt+L Lexicon popover, dismiss via Esc, verify Ctrl+L clears prompt immediately!
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("hello world".to_string(), 11, true, window, cx);
        });
        window.press("alt-l", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).lexicon.open);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).lexicon.open);

        window.press("ctrl-l", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_str(),
            "",
            "Ctrl+L must clear prompt immediately after leaving Alt+L popover"
        );

        // 4. Open Font modal, close via Done button -> F1 must still fire immediately!
        app_entity.update(cx, |app, cx| {
            app.toggle_font_modal(Some(window), cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.font_modal_open);
        window.click("font-modal-close", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).overlays.font_modal_open);

        window.press("f1", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.help_modal,
            Some(HelpModalKind::Shortcuts),
            "F1 must fire immediately after closing Font modal via X button"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn narrow_viewport_headers_wrap_without_overflow_and_comfy_server_dropdown_readable(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-narrow-wrap-{}",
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
    let _ = store
        .create_session("LaptopWidth", DEFAULT_OLLAMA_URL, "qwen3:latest")
        .unwrap();

    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_w = 1024.0_f32;
    let window_handle = cx.open_window(size(px(window_w), px(768.)), |window, cx| {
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
            app.layout.sidebar_open = false;
            app.layout.doc_col_open = true;
            app.layout.doc_width = 420.0;
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let _app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Main top bar & LLM bar stay strictly within the 1024px window without right-edge overflow.
        let top_bar_b = window.find("jinrai-top-bar").bounds();
        assert!(top_bar_b.right() <= px(window_w + 1.0));
        assert!(window.find("toggle-theme").bounds().right() <= px(window_w + 1.0));
        assert!(window.find("model-bar-mode-btn").bounds().right() <= px(window_w + 1.0));

        // 2. Results header wraps cleanly within its narrow column when Document Column is open.
        let res_hdr_b = window.find("jinrai-results-header").bounds();
        let ctx_bar_b = window.find("jinrai-ctx-bar").bounds();
        assert!(
            ctx_bar_b.right() <= res_hdr_b.right() + px(1.0),
            "Results header right cluster ({:?}) must wrap inside Results header ({:?}) instead of overflowing",
            ctx_bar_b.right(),
            res_hdr_b.right()
        );

        // 3. Switch to Comfy bar: server dropdown is wide enough to read (>= 185px) and controls wrap
        //    onto multiple rows instead of overflowing off the right edge of a 1024px screen!
        window.click("model-bar-mode-btn", cx);
        window.render_frame(cx);

        let comfy_bar_b = window.find("jinrai-comfy-bar").bounds();
        let comfy_srv_b = window.find("comfy-bar-select-wrap").bounds();
        let comfy_neg_b = window.find("comfy-neg-btn").bounds();
        let swap_btn_b = window.find("model-bar-mode-btn").bounds();

        assert!(
            comfy_srv_b.size.width >= px(185.0),
            "ComfyUI server dropdown must be readable (>= 185px), got {:?}",
            comfy_srv_b.size.width
        );
        assert!(
            comfy_bar_b.size.height > px(44.0),
            "Comfy bar should wrap onto a second line at 1024px wide (height={:?})",
            comfy_bar_b.size.height
        );
        assert!(
            comfy_neg_b.right() <= px(window_w + 1.0),
            "Wrapped Comfy controls must stay inside window width (neg right={:?})",
            comfy_neg_b.right()
        );
        assert!(
            swap_btn_b.right() <= px(window_w + 1.0),
            "Swap button must stay visible inside window width (swap right={:?})",
            swap_btn_b.right()
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase29_shortcuts_trimmed_slash_help_tab_nav_and_platform_combos(cx: &mut TestAppContext) {
    // 1. Platform-native shortcut formatter maps macOS badges cleanly without Linux/Windows drift
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Alt + X", false),
        "Alt + X"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Alt + X", true),
        "⌘⌥X"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Alt + Shift + N", true),
        "⌘⌥⇧N"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Ctrl + Shift + B", true),
        "⌘⇧B"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Ctrl + Space", true),
        "⌘⇧Space"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Alt + Enter", true),
        "⌥Enter"
    );
    // Inline tooltip/label/status shortcut localization (Linux/Windows passthrough, macOS glyphs)
    assert_eq!(
        crate::keybindings::localize_shortcut_hint_for_platform(
            "Send prompt (Ctrl+Enter)",
            false
        ),
        "Send prompt (Ctrl+Enter)"
    );
    assert_eq!(
        crate::keybindings::localize_shortcut_hint_for_platform(
            "Send prompt (Ctrl+Enter)",
            true
        ),
        "Send prompt (⌘Enter)"
    );
    assert_eq!(
        crate::keybindings::localize_shortcut_hint_for_platform(
            "Toggle Dark / Light theme (Ctrl+Shift+L)",
            true
        ),
        "Toggle Dark / Light theme (⌃⇧L)"
    );
    assert_eq!(
        crate::keybindings::localize_shortcut_hint_for_platform(
            "Toggle Document (Alt+D) • Collage (Alt+Shift+D) • Zen (Ctrl+Alt+Z) • Undo (Ctrl+Z) • Redo (Ctrl+Shift+Z) • Vim (Alt+Shift+V) • Yank (Ctrl+Shift+Y)",
            true
        ),
        "Toggle Document (⌃⇧D) • Collage (⌘⌥⇧D) • Zen (⌘⌥Z) • Undo (⌘Z) • Redo (⌘⇧Z) • Vim (⌃⇧V) • Yank (⌃⇧Y)"
    );
    assert_eq!(
        crate::keybindings::localize_shortcut_hint_for_platform(
            "Toggle Document (Alt+D) • Zen (Ctrl+Alt+Z) • Fix (Ctrl+Space)",
            false
        ),
        "Toggle Document (Alt+D) • Zen (Ctrl+Alt+Z) • Fix (Ctrl+Space)"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Ctrl + Z", true),
        "⌘Z"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Ctrl + Shift + Z / Ctrl + Y", true),
        "⌘⇧Z"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Ctrl + Alt + Z", true),
        "⌘⌥Z"
    );
    assert_eq!(
        crate::keybindings::localize_shortcut_hint_for_platform(
            "Direct ComfyUI (Alt+Enter) • Negative (Alt+Shift+N) • Fix (Ctrl+Space) • History (Ctrl+R)",
            true
        ),
        "Direct ComfyUI (⌥Enter) • Negative (⌘⌥⇧N) • Fix (⌘⇧Space / ⌃Space) • History (⌘R / ⌃R)"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Alt + D", true),
        "⌃⇧D"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Alt + Shift + V", true),
        "⌃⇧V"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Ctrl + ↑ / ↓", true),
        "⌃⇧P / ⌃⇧N"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Ctrl + Space", true),
        "⌘⇧Space"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Ctrl + Shift + Z", true),
        "⌘⇧Z"
    );
    assert_eq!(
        crate::keybindings::format_combo_for_platform("Ctrl + Alt + Z", true),
        "⌘⌥Z"
    );
    assert_eq!(
        crate::keybindings::localize_shortcut_hint_for_platform(
            "Open Command & AI Popup (Alt+I • macOS: Cmd+Opt+I)",
            true
        ),
        "Open Command & AI Popup (⌘⌥I)"
    );

    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-phase29-test-{}",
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
    let _ = store
        .create_session("Phase29", DEFAULT_OLLAMA_URL, "qwen3:latest")
        .unwrap();

    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.0), px(820.0)), |window, cx| {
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

            // Seed prompt draft to assert negative invariant (shortcuts never mutate prompt text)
            app_entity.update(cx, |app, cx| {
                app.prompt.input.update(cx, |ed, cx| {
                    ed.set_value("keep my prompt intact", window, cx);
                    ed.focus(window, cx);
                });
                cx.notify();
            });
            window.render_frame(cx);

            // 2. Real Alt+X swaps LLM <-> ComfyUI top config bar while Prompt stays intact
            assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::Llm);
            #[cfg(target_os = "macos")]
            window.press("cmd-alt-x", cx);
            #[cfg(not(target_os = "macos"))]
            window.press("alt-x", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::Comfy);
            assert!(window.find("jinrai-comfy-bar").visible());
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).value().as_str(),
                "keep my prompt intact"
            );

            // 3. Real Alt+Shift+N opens Negative Prompt popover in Workflow scope (Comfy bar active)
            //    and toggles closed cleanly on repeat press
            #[cfg(target_os = "macos")]
            window.press("cmd-alt-shift-n", cx);
            #[cfg(not(target_os = "macos"))]
            window.press("alt-shift-n", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).comfy.negative_popover_open,
                Some(NegativePromptScope::Workflow)
            );
            assert!(window.find("jinrai-negative-prompt-popover").visible());

            #[cfg(target_os = "macos")]
            window.press("cmd-alt-shift-n", cx);
            #[cfg(not(target_os = "macos"))]
            window.press("alt-shift-n", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).comfy.negative_popover_open.is_none());

            // Cycle Comfy Create -> Comfy Edit -> Comfy Pose -> Comfy Inpaint -> Comfy Cutout -> Comfy Upscale -> back to LLM bar (7-way Alt+X)
            for expected in [
                ModelBarMode::ComfyEdit,
                ModelBarMode::ComfyPose,
                ModelBarMode::ComfyInpaint,
                ModelBarMode::ComfyCutout,
                ModelBarMode::ComfyUpscale,
                ModelBarMode::Llm,
            ] {
                #[cfg(target_os = "macos")]
                window.press("cmd-alt-x", cx);
                #[cfg(not(target_os = "macos"))]
                window.press("alt-x", cx);
                window.render_frame(cx);
                assert_eq!(app_entity.read(cx).layout.model_bar_mode, expected);
            }

            #[cfg(target_os = "macos")]
            window.press("cmd-alt-shift-n", cx);
            #[cfg(not(target_os = "macos"))]
            window.press("alt-shift-n", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).comfy.negative_popover_open,
                Some(NegativePromptScope::Session)
            );
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).comfy.negative_popover_open.is_none());
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).value().as_str(),
                "keep my prompt intact"
            );

            // 4. Help modal Tab / Shift+Tab cycles across all 5 tabs and Esc closes immediately
            //    even when a search filter is non-empty!
            window.press("ctrl-/", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).overlays.help_modal,
                Some(HelpModalKind::Shortcuts)
            );
            app_entity.update(cx, |app, cx| {
                app.overlays.help_search_input.update(cx, |inp, cx| {
                    inp.set_value("playhead", window, cx);
                    inp.focus(window, cx);
                });
                cx.notify();
            });
            window.render_frame(cx);

            window.press("tab", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::Vim));
            assert_eq!(
                app_entity.read(cx).overlays.help_search_input.read(cx).value().as_str(),
                "playhead"
            );

            window.press("shift-tab", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).overlays.help_modal,
                Some(HelpModalKind::Shortcuts)
            );

            window.press("shift-tab", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).overlays.help_modal,
                Some(HelpModalKind::WhatsNew)
            );
            assert!(window.find("whats-new-release-0.28.248").visible());

            // Immediate Esc closes Help even with non-empty filter, leaving Prompt untouched
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).overlays.help_modal.is_none());
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).value().as_str(),
                "keep my prompt intact"
            );

            // 5. `/` opens the unified cursor command popover (`↓` lists all 42 canonical commands A–Z, aliases hidden)
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end(String::new(), true, window, cx);
            });
            window.render_frame(cx);
            window.press("/", cx);
            window.render_frame(cx);
            window.press("down", cx);
            window.render_frame(cx);
            assert!(window.find("jinrai-command-palette-modal").visible());
            assert!(window.find(("jinrai-palette-row", 0usize)).visible());
            {
                let app = app_entity.read(cx);
                assert_eq!(app.prompt.command_palette_matches.len(), 49);
                assert!(!app.prompt.command_palette_matches.iter().any(|s| s.cmd == "/unpin"));
                assert!(!app.prompt.command_palette_matches.iter().any(|s| s.cmd == "/undo-edit"));
                assert!(!app.prompt.command_palette_matches.iter().any(|s| s.cmd == "/edit"));
                assert!(!app.prompt.command_palette_matches.iter().any(|s| s.cmd == "/draw-image"));
                assert!(!app.prompt.command_palette_matches.iter().any(|s| s.cmd == "/draft-prompt"));
                assert!(app.prompt.command_palette_matches.iter().any(|s| s.cmd == "/edit-file"));
                assert!(app.prompt.command_palette_matches.iter().any(|s| s.cmd == "/render-image-prompt"));
                assert!(app.prompt.command_palette_matches.iter().any(|s| s.cmd == "/draft-image-prompt"));
                assert!(app.prompt.command_palette_matches.iter().any(|s| s.cmd == "/render-image-edit"));
                assert!(app.prompt.command_palette_matches.iter().any(|s| s.cmd == "/draft-image-edit"));
                assert!(app.prompt.command_palette_matches.iter().any(|s| s.cmd == "/erase-image"));
            }
            window.press("escape", cx);
            window.render_frame(cx);

            app_entity.update(cx, |app, cx| {
                app.send_prompt_from_text("/guide --fast timeline".to_string(), true, window, cx);
            });
            window.render_frame(cx);
            let latest_reply = app_entity
                .read(cx)
                .turns
                .last()
                .map(|t| t.content.clone())
                .unwrap_or_default();
            assert!(
                latest_reply.contains("Timeline") && latest_reply.contains("Ctrl+Shift+B"),
                "expected /guide --fast timeline to mention Timeline & Ctrl+Shift+B, got: {latest_reply}"
            );
        })
        .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn all_modals_help_whats_new_and_popovers_fit_viewport_and_scroll_immediately(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_modal_scroll_geom_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let _ = store
        .create_session("ModalGeom", DEFAULT_OLLAMA_URL, "qwen3:latest")
        .unwrap();

    // Tight laptop viewport (1280x720) where unbounded auto-height modals previously overflowed
    // off-screen and refused to scroll until manually dragged/resized.
    let vp_w: f32 = 1280.0;
    let vp_h: f32 = 720.0;
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_opt: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(vp_w), px(vp_h)), |window, cx| {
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
        app_opt = Some(view.clone());
        Root::new(view, window, cx)
    });

    let app_entity = app_opt.unwrap();

    let assert_inside_vp = |label: &str, b: Bounds<Pixels>| {
        let x: f32 = b.origin.x.into();
        let y: f32 = b.origin.y.into();
        let w: f32 = b.size.width.into();
        let h: f32 = b.size.height.into();
        assert!(
            w > 12.0 && h > 12.0,
            "{label} has collapsed dimensions: {w}x{h}"
        );
        assert!(
            x >= -1.0 && y >= -1.0 && x + w <= vp_w + 1.0 && y + h <= vp_h + 1.0,
            "{label} overflows {vp_w}x{vp_h} viewport: origin=({x:.1},{y:.1}) size=({w:.1}x{h:.1})"
        );
    };

    cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. Open About modal -> verify it fits cleanly inside 1280x720 -> click What's New
            app_entity.update(cx, |app, cx| {
                app.overlays.about_modal_open = true;
                cx.notify();
            });
            window.render_frame(cx);
            assert_inside_vp("About modal", window.find("jinrai-about-modal").bounds());
            assert_inside_vp("About What's New link", window.find("about-open-whats-new").bounds());

            window.click("about-open-whats-new", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).overlays.help_modal,
                Some(HelpModalKind::WhatsNew)
            );

            // What's New must fit strictly inside viewport with header, footer, and scrollable body on Frame 1!
            let help_bounds = window.find("jinrai-help-panel").bounds();
            assert_inside_vp("What's New modal", help_bounds);
            assert_inside_vp("Help close header btn", window.find("help-modal-close").bounds());
            assert_inside_vp("Help close footer btn", window.find("help-footer-close").bounds());

            let scroll_bounds = window.find("jinrai-help-body-scroll").bounds();
            let scroll_h: f32 = scroll_bounds.size.height.into();
            assert!(
                scroll_h >= 300.0 && scroll_h < vp_h,
                "What's New scroll viewport must be bounded & usable on Frame 1 (got {scroll_h:.1}px)"
            );
            let max_y: f32 = app_entity.read(cx).overlays.help_scroll.max_offset().y.into();
            assert!(
                max_y > 200.0,
                "What's New body must have real scrollable overflow without needing resize (max_offset.y={max_y:.1})"
            );

            // Scroll down, then switch tabs to Guides and Shortcuts -> scroll resets cleanly to 0 & fits viewport!
            app_entity.read(cx).overlays.help_scroll.set_offset(point(px(0.), px(-180.)));
            window.render_frame(cx);
            let after_scroll: f32 = app_entity.read(cx).overlays.help_scroll.offset().y.into();
            assert!(after_scroll < -10.0, "What's New scroll offset must move (got {after_scroll:.1})");

            window.click("help-tab-Guides", cx);
            window.render_frame(cx);
            assert_inside_vp("Guides modal", window.find("jinrai-help-panel").bounds());
            let reset_y: f32 = app_entity.read(cx).overlays.help_scroll.offset().y.into();
            assert!(reset_y.abs() < 1.0, "Switching Help tabs must reset scroll to top (got {reset_y:.1})");

            window.click("help-tab-Shortcuts", cx);
            window.render_frame(cx);
            assert_inside_vp("Shortcuts modal", window.find("jinrai-help-panel").bounds());
            window.click("help-modal-close", cx);
            window.render_frame(cx);

            // 2. Providers & Credentials modal (LLM tab + ComfyUI tab) on tight 720px viewport
            app_entity.update(cx, |app, cx| {
                app.open_providers_modal(ProvidersModalTab::Llm, Some(window), cx);
                app.stop_provider_discovery(cx);
            });
            window.render_frame(cx);
            assert_inside_vp("Providers LLM modal", window.find("jinrai-comfy-panel").bounds());
            assert_inside_vp("Providers close btn", window.find("comfy-modal-close").bounds());
            assert_inside_vp("Providers Save footer btn", window.find("provider-save-close").bounds());
            assert!(window.find("jinrai-providers-body-scroll").visible());

            window.click("providers-tab-comfy", cx);
            window.render_frame(cx);
            app_entity.update(cx, |app, cx| {
                app.stop_provider_discovery(cx);
                // Expand Auth fields so the ComfyUI form genuinely exceeds a 720px laptop viewport!
                app.config.comfyui.auth_mode = ComfyAuthMode::Basic;
                if let Some(p) = app.config.providers.find_comfy_by_id_mut(&app.comfy.edit_id.clone()) {
                    p.auth_mode = ComfyAuthMode::Basic;
                }
                cx.notify();
            });
            window.render_frame(cx);
            let comfy_panel_b = window.find("jinrai-comfy-panel").bounds();
            let comfy_max_y: f32 = app_entity.read(cx).llm.providers_scroll.max_offset().y.into();
            assert_inside_vp("Providers ComfyUI modal", comfy_panel_b);
            assert_inside_vp("ComfyUI Save footer btn", window.find("comfy-save-close").bounds());
            assert!(
                comfy_max_y > 20.0,
                "ComfyUI Providers tab with Auth expanded must scroll inside 720px viewport (max_offset.y={comfy_max_y:.1})"
            );
            window.click("comfy-modal-close", cx);
            window.render_frame(cx);

            // 3. Skills, Workspace, Fonts, and Negative Prompt modals all fit strictly inside 1280x720
            app_entity.update(cx, |app, cx| {
                app.overlays.skills_modal_open = true;
                cx.notify();
            });
            window.render_frame(cx);
            assert_inside_vp("Skills modal", window.find("jinrai-skills-panel").bounds());
            app_entity.update(cx, |app, cx| {
                app.overlays.skills_modal_open = false;
                app.workspace.panel_open = true;
                cx.notify();
            });
            window.render_frame(cx);
            assert_inside_vp("Workspace modal", window.find("jinrai-ws-panel").bounds());
            app_entity.update(cx, |app, cx| {
                app.workspace.panel_open = false;
                app.overlays.font_modal_open = true;
                cx.notify();
            });
            window.render_frame(cx);
            assert_inside_vp("Fonts modal", window.find("jinrai-font-panel").bounds());
            app_entity.update(cx, |app, cx| {
                app.overlays.font_modal_open = false;
                app.open_negative_prompt_popover(NegativePromptScope::Workflow, window, cx);
            });
            window.render_frame(cx);
            assert_inside_vp(
                "Negative Prompt popover",
                window.find("jinrai-negative-prompt-popover").bounds(),
            );
        })
        .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn global_search_surfaces_guides_help_and_app_meta_above_noisy_sessions(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gsearch-guides-{}",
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
        .create_session("Noisy Session", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    for i in 0..20 {
        store
            .append_turn(
                &sess.id,
                "user",
                &format!("Turn {i}: discussing guides, help, setup, shortcuts, about, and what's new"),
                "",
                "",
            )
            .unwrap();
    }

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

        // 1. Open Global Search via real Ctrl+Shift+F shortcut and search "guides" with NO prefix
        window.press("ctrl-shift-f", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).results.global_search_open);

        app_entity.update(cx, |app, cx| {
            app.results.global_search_input.update(cx, |inp, cx| {
                inp.set_value("guides", window, cx);
            });
            app.recompute_global_search(cx);
        });
        window.render_frame(cx);

        let guide_hits = app_entity.read(cx).results.global_search_guide_hits.clone();
        let chat_hits = app_entity.read(cx).results.global_search_hits.clone();
        assert!(!guide_hits.is_empty(), "expected Help & Guides hits for 'guides'");
        assert_eq!(guide_hits[0].id, "ctl:help-guides");
        assert!(!chat_hits.is_empty(), "expected noisy session hits to also exist");

        // Help & Guides row 0 must render ABOVE session hits and strictly visible inside results viewport
        let results_b = window.find("global-search-results").bounds();
        let guide0_b = window.find("gsearch-guide-hit-0").bounds();
        let chat0_b = window.find("gsearch-hit-0").bounds();
        assert!(
            guide0_b.origin.y >= results_b.origin.y && guide0_b.bottom() <= results_b.bottom(),
            "gsearch-guide-hit-0 must be visible at top of Global Search without scrolling: guide0={guide0_b:?}, results={results_b:?}"
        );
        assert!(
            guide0_b.origin.y < chat0_b.origin.y,
            "Help & Guides must render above noisy session hits: guide0={guide0_b:?}, chat0={chat0_b:?}"
        );

        // Pressing Enter accepts selected row 0 -> opens F1 -> Guides (resetting Journey to All)
        app_entity.update(cx, |app, _| {
            app.overlays.help_guide_journey = GuideJourney::Visual;
        });
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).results.global_search_open);
        assert_eq!(
            app_entity.read(cx).overlays.help_modal,
            Some(HelpModalKind::Guides)
        );
        assert_eq!(
            app_entity.read(cx).overlays.help_guide_journey,
            GuideJourney::All
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // 2. Search "about" -> Enter opens About modal directly
        window.press("ctrl-shift-f", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.results.global_search_input.update(cx, |inp, cx| {
                inp.set_value("about", window, cx);
            });
            app.recompute_global_search(cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).results.global_search_guide_hits[0].id,
            "ctl:about-jinrai"
        );
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.about_modal_open);
        window.press("escape", cx);
        window.render_frame(cx);

        // 3. Search "what's new" -> Enter opens What's New directly
        window.press("ctrl-shift-f", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.results.global_search_input.update(cx, |inp, cx| {
                inp.set_value("what's new", window, cx);
            });
            app.recompute_global_search(cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).results.global_search_guide_hits[0].id,
            "ctl:help-whats-new"
        );
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.help_modal,
            Some(HelpModalKind::WhatsNew)
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // 4. Empty `guide:` / `help:` prefixes browse featured guides immediately, and `meta:` includes app meta
        window.press("ctrl-shift-f", cx);
        window.render_frame(cx);
        for prefix in ["guide:", "help:", "meta: guides"] {
            app_entity.update(cx, |app, cx| {
                app.results.global_search_input.update(cx, |inp, cx| {
                    inp.set_value(prefix, window, cx);
                });
                app.recompute_global_search(cx);
            });
            window.render_frame(cx);
            assert!(
                !app_entity.read(cx).results.global_search_guide_hits.is_empty(),
                "expected Help & Guides hits for '{prefix}'"
            );
            assert!(window.find("gsearch-guide-hit-0").visible());
        }
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn dropdown_popovers_auto_size_for_long_labels_and_resize_smoothly(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-picker-autosize-{}",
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

        // 1. Long model IDs auto-expand Model dropdown past old 460px ceiling (zero truncation!)
        let long_model = "anthropic/claude-sonnet-4-20250514:thinking-extended-context-preview";
        app_entity.update(cx, |app, cx| {
            app.llm.models = vec![
                OllamaModelInfo {
                    name: long_model.to_string(),
                    size_bytes: 0,
                    parameter_size: None,
                    quantization_level: None,
                    is_cloud: false,
                    supports_thinking: None,
                    supports_vision: None,
                },
                OllamaModelInfo {
                    name: "gemma4:latest".to_string(),
                    size_bytes: 0,
                    parameter_size: None,
                    quantization_level: None,
                    is_cloud: false,
                    supports_thinking: None,
                    supports_vision: None,
                },
            ];
            app.open_picker(PickerKind::Model, window, cx);
        });
        window.render_frame(cx);
        let pop_b = window.find("jinrai-picker-popup").bounds();
        assert!(
            pop_b.size.width > px(500.),
            "Model dropdown must auto-expand for 68-char model name (got width={:?})",
            pop_b.size.width
        );
        assert!(
            pop_b.right() <= px(1280.) && pop_b.bottom() <= px(820.),
            "Auto-sized Model dropdown must fit inside viewport: {pop_b:?}"
        );
        assert!(window.find("picker-resize-right").visible());
        assert!(window.find("picker-resize-v").visible());
        assert!(window.find("picker-resize-corner").visible());

        // 2. Dragging bottom-right resize corner smoothly resizes wider & taller; double-click resets
        let corner_pt = window.find("picker-resize-corner").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: corner_pt,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: point(corner_pt.x + px(90.), corner_pt.y + px(95.)),
                pressed_button: Some(MouseButton::Left),
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: point(corner_pt.x + px(90.), corner_pt.y + px(95.)),
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        let resized_b = window.find("jinrai-picker-popup").bounds();
        assert!(
            resized_b.size.width > pop_b.size.width + px(80.)
                && resized_b.size.height > pop_b.size.height + px(60.),
            "Dragging picker-resize-corner must resize dropdown wider and taller: before={pop_b:?}, after={resized_b:?}"
        );
        // Double-click right edge resets back to auto-fit width
        let right_pt = window.find("picker-resize-right").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: right_pt,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 2,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .overlays
                .picker_custom_sizes
                .get(&PickerKind::Model)
                .is_none(),
            "Double-clicking resize edge must reset custom picker size back to auto-fit"
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // 3. ProviderTimeout dropdown auto-sizes wide enough for full title + count + Unlimited option
        app_entity.update(cx, |app, cx| {
            app.open_providers_modal(ProvidersModalTab::Llm, Some(window), cx);
            app.open_picker(PickerKind::ProviderTimeout, window, cx);
        });
        window.render_frame(cx);
        let timeout_b = window.find("jinrai-picker-popup").bounds();
        assert!(
            timeout_b.size.width >= px(380.),
            "ProviderTimeout dropdown must auto-size for header + Unlimited label (got {:?})",
            timeout_b.size.width
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // 4. Upward-opening Session dropdown fits cleanly inside viewport and scales with font size
        app_entity.update(cx, |app, cx| {
            app.comfy.modal_open = false;
            app.config.ui.font_size = 18.0;
            app.open_picker(PickerKind::Session, window, cx);
        });
        window.render_frame(cx);
        let sess_b = window.find("jinrai-picker-popup").bounds();
        assert!(
            sess_b.origin.x >= px(0.)
                && sess_b.origin.y >= px(0.)
                && sess_b.right() <= px(1280.)
                && sess_b.bottom() <= px(820.),
            "Session dropdown must stay inside viewport at 18px font: {sess_b:?}"
        );
        let scaled_menu = app_entity.read(cx).select_menu_width(140.0);
        assert!(
            scaled_menu > px(170.),
            "select_menu_width must scale up proportionally at 18px font (got {scaled_menu:?})"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn inline_markdown_help_parser_and_fenced_markdown_results_unwrapping() {
    // 1. Help & What's New inline markdown parser strips backticks/bold/italic cleanly into spans
    let (clean, spans) = parse_inline_markdown_spans(
        "Toggle **Global `Online`** ON, run `ollama pull qwen3:8b`, and press *Esc* (2 * 3 = 6).",
    );
    assert_eq!(
        clean,
        "Toggle Global Online ON, run ollama pull qwen3:8b, and press Esc (2 * 3 = 6)."
    );
    assert!(!clean.contains('`'), "No raw backticks should remain: {clean}");
    assert!(spans.iter().any(|(r, k)| *k == InlineMdKind::Code && &clean[r.clone()] == "Online"));
    assert!(spans.iter().any(|(r, k)| *k == InlineMdKind::Code && &clean[r.clone()] == "ollama pull qwen3:8b"));
    assert!(spans.iter().any(|(r, k)| *k == InlineMdKind::Bold && &clean[r.clone()] == "Global Online"));
    assert!(spans.iter().any(|(r, k)| *k == InlineMdKind::Italic && &clean[r.clone()] == "Esc"));

    // 2. Results formatter unwraps ```markdown / ```md blocks with preamble, postscript & nested code fences
    let reply = "Here is the guide you requested:\n\n```markdown\n# Setup Guide\n\nRun this:\n\n```bash\ncargo test --workspace\n```\n\n| Step | Status |\n| --- | --- |\n| Build | **Ready** |\n```\n\nLet me know if you want changes!";
    let empty_exp = std::collections::HashSet::new();
    let formatted = format_turn_data_blocks_for_display("t1", reply, &empty_exp);
    assert!(
        !formatted.contains("```markdown"),
        "Outer ```markdown fence must unwrap cleanly for Results rendering: {formatted}"
    );
    assert!(formatted.contains("# Setup Guide"));
    assert!(
        formatted.contains("```bash\ncargo test --workspace\n```"),
        "Nested code block inside ```markdown must stay intact: {formatted}"
    );
    assert!(formatted.contains("| Build | **Ready** |"));
    assert!(formatted.contains("Let me know if you want changes!"));

    // 3. Non-markdown code blocks (rust/json/etc.) stay fenced verbatim
    let code_reply = "Snippet:\n\n```rust\nfn main() {}\n```";
    let code_fmt = format_turn_data_blocks_for_display("t2", code_reply, &empty_exp);
    assert!(code_fmt.contains("```rust\nfn main() {}\n```"));

    // 4. Live streaming unwraps an opening ```markdown fence immediately while tokens arrive
    let partial = "```markdown\n## Streaming Title\n\n- **Point 1**";
    let live = format_streaming_markdown_for_display(partial);
    assert!(live.starts_with("## Streaming Title"));
    assert!(!live.contains("```markdown"));
}

#[gpui_kit::test]
fn customizable_keybindings_live_rebind_conflict_persist_and_reset(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-custom-keys-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&tmp_dir.join("jinrai.db")).unwrap();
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

        // 1. Open Keyboard Shortcuts modal via real Ctrl+/ keystroke
        window.press("ctrl-/", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.help_modal,
            Some(HelpModalKind::Shortcuts)
        );

        // 2. Click the Toggle Document panel shortcut badge to start recording
        window.click("help-rebind-toggle_doc_panel", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-help-rebind-banner").visible());
        assert_eq!(
            app_entity.read(cx).overlays.recording_shortcut.as_deref(),
            Some("toggle_doc_panel")
        );

        // 3. Negative invariants during recording:
        //    - Bare letter 'a' must NOT leak into help_search_input and keeps recording active
        //    - Esc cancels recording WITHOUT closing the Help modal!
        window.press("a", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert_eq!(app.overlays.help_search_input.read(cx).value(), "");
            assert_eq!(
                app.overlays.recording_shortcut.as_deref(),
                Some("toggle_doc_panel")
            );
            assert!(app.overlays.shortcut_hint_note.is_some());
        }
        window.press("escape", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.overlays.recording_shortcut.is_none());
            assert_eq!(
                app.overlays.help_modal,
                Some(HelpModalKind::Shortcuts),
                "Esc while recording must cancel recording without closing Shortcuts modal"
            );
        }

        // 4. Rebind toggle_doc_panel to F9 via click + real keystroke
        window.click("help-rebind-toggle_doc_panel", cx);
        window.render_frame(cx);
        window.press("f9", cx);
        window.render_frame(cx);
        assert!(window.find("help-reset-toggle_doc_panel").visible());
        assert!(window.find("help-reset-tab-keybindings").visible());
        assert!(
            window.try_find("help-reset-all-keybindings").is_none(),
            "When only the active tab has overrides, only per-tab Reset should be shown"
        );
        assert!(
            window.try_find("jinrai-help-conflict-count").is_none(),
            "Non-conflicting F9 rebind must show zero conflicts"
        );
        {
            let app = app_entity.read(cx);
            assert!(app.overlays.recording_shortcut.is_none());
            assert_eq!(
                app.config
                    .keybindings
                    .get("toggle_doc_panel")
                    .map(String::as_str),
                Some("f9")
            );
        }
        // Verify persisted to config.toml on disk
        let reloaded = JinraiConfig::load_or_create(&cfg_path).unwrap();
        assert_eq!(
            reloaded
                .keybindings
                .get("toggle_doc_panel")
                .map(String::as_str),
            Some("f9")
        );

        // 5. Verify formerly fixed chord rows (Ctrl+W, Ctrl+J, Ctrl+[) are now rebindable
        //    and Lexicon-scoped Alt+R does NOT false-positive conflict with global Alt+R!
        assert!(window.find("help-rebind-delete_word_backward").visible());
        assert!(window.find("help-rebind-popup_nav_down").visible());
        assert!(window.find("help-rebind-close_overlay_alt").visible());
        assert!(
            crate::keybindings::compute_all_conflicts(&std::collections::BTreeMap::new(), false)
                .is_empty(),
            "Default Linux/Win bindings (including scoped Lexicon Alt+R) must have 0 conflicts"
        );
        assert!(
            crate::keybindings::compute_all_conflicts(&std::collections::BTreeMap::new(), true)
                .is_empty(),
            "Default macOS Rectangle-safe bindings must have 0 conflicts"
        );

        // 6. Close Help modal and verify LIVE hot-reload:
        //    - Old default keystroke no longer toggles Document panel
        //    - New F9 keystroke immediately toggles Document panel!
        window.press("escape", cx);
        window.render_frame(cx);
        let doc_initial = app_entity.read(cx).layout.doc_col_open;
        let default_doc_key = if cfg!(target_os = "macos") {
            "ctrl-shift-d"
        } else {
            "alt-d"
        };
        window.press(default_doc_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.doc_col_open,
            doc_initial,
            "Old default keystroke must be freed after rebinding"
        );
        window.press("f9", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.doc_col_open,
            !doc_initial,
            "New custom F9 keystroke must fire ToggleDocColumn live without restart"
        );

        // 7. Full conflict detection + 1-click Undo + 1-click Swap + live swapped execution:
        let sidebar_before = app_entity.read(cx).layout.sidebar_open;
        window.press("ctrl-/", cx);
        window.render_frame(cx);
        window.click("help-rebind-toggle_doc_panel", cx);
        window.render_frame(cx);
        window.press("ctrl-b", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-help-conflict-count").visible());
        assert!(window.find("help-conflict-swap").visible());
        assert!(window.find("help-conflict-rebind-other").visible());
        assert!(window.find("help-conflict-undo").visible());
        {
            let app = app_entity.read(cx);
            assert_eq!(
                app.layout.sidebar_open, sidebar_before,
                "Pressing ctrl-b while recording must not fire ToggleSidebar"
            );
            let conflict = app
                .overlays
                .shortcut_conflict
                .as_ref()
                .expect("Conflict state must be populated");
            assert!(
                conflict.message.contains("Toggle Sessions sidebar"),
                "Expected conflict warning naming Toggle Sessions sidebar, got: {}",
                conflict.message
            );
        }

        // 7a. Click Undo -> reverts toggle_doc_panel back to F9 and clears conflicts!
        window.click("help-conflict-undo", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-help-conflict-count").is_none());
        assert_eq!(
            app_entity
                .read(cx)
                .config
                .keybindings
                .get("toggle_doc_panel")
                .map(String::as_str),
            Some("f9")
        );

        // 7b. Re-trigger ctrl-b conflict and click Swap -> doc gets ctrl-b, sidebar gets F9!
        window.click("help-rebind-toggle_doc_panel", cx);
        window.render_frame(cx);
        window.press("ctrl-b", cx);
        window.render_frame(cx);
        window.click("help-conflict-swap", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-help-conflict-count").is_none());
        {
            let app = app_entity.read(cx);
            assert_eq!(
                app.config
                    .keybindings
                    .get("toggle_doc_panel")
                    .map(String::as_str),
                Some("ctrl-b")
            );
            assert_eq!(
                app.config
                    .keybindings
                    .get("toggle_sidebar")
                    .map(String::as_str),
                Some("f9")
            );
        }

        // Close Help and verify BOTH swapped shortcuts work live via real keystrokes!
        window.press("escape", cx);
        window.render_frame(cx);
        let doc_before_swap_test = app_entity.read(cx).layout.doc_col_open;
        let sb_before_swap_test = app_entity.read(cx).layout.sidebar_open;
        window.press("ctrl-b", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.doc_col_open,
            !doc_before_swap_test,
            "Swapped ctrl-b must now toggle Document panel"
        );
        assert_eq!(
            app_entity.read(cx).layout.sidebar_open,
            sb_before_swap_test,
            "Swapped ctrl-b must no longer toggle Sessions sidebar"
        );
        window.press("f9", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.sidebar_open,
            !sb_before_swap_test,
            "Swapped F9 must now toggle Sessions sidebar"
        );

        // 7c. Reopen Ctrl+/, trigger conflict, verify Rebind Other jumps straight to recording it
        window.press("ctrl-/", cx);
        window.render_frame(cx);
        window.click("help-rebind-toggle_doc_panel", cx);
        window.render_frame(cx);
        window.press("f9", cx);
        window.render_frame(cx);
        window.click("help-conflict-rebind-other", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.recording_shortcut.as_deref(),
            Some("toggle_sidebar")
        );
        // Bind toggle_sidebar to F10 so the global conflict resolves cleanly!
        window.press("f10", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-help-conflict-count").is_none());

        // 8. Prompt Vim tab: click-to-rebind single-key Vim Normal commands + case-sensitive
        //    conflict detection + 1-click Swap + live remapped Vim navigation in Prompt!
        window.click("help-tab-Prompt Vim", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.help_modal,
            Some(HelpModalKind::Vim)
        );
        assert!(window.find("help-rebind-vim_move_right").visible());
        assert!(window.find("help-rebind-vim_move_left").visible());
        assert!(window.find("help-rebind-vim_insert_before").visible());
        // Rebind vim_move_right ('l') to 'h' -> collides with vim_move_left ('h'), then click Swap!
        window.click("help-rebind-vim_move_right", cx);
        window.render_frame(cx);
        window.press("h", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-help-conflict-count").visible());
        assert!(window.find("help-conflict-swap").visible());
        window.click("help-conflict-swap", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-help-conflict-count").is_none());
        {
            let app = app_entity.read(cx);
            assert_eq!(
                app.config
                    .keybindings
                    .get("vim_move_right")
                    .map(String::as_str),
                Some("h")
            );
            assert_eq!(
                app.config
                    .keybindings
                    .get("vim_move_left")
                    .map(String::as_str),
                Some("l")
            );
        }
        // Close Help, enable Prompt Vim Normal mode on "abcd" at cursor 1, and verify swapped h/l!
        window.press("escape", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.prompt.vim_enabled = true;
            app.prompt.vim.mode = VimMode::Normal;
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("abcd", window, cx);
                ed.set_selections(vec![(1..1, false)], cx);
                ed.focus(window, cx);
            });
            cx.notify();
        });
        window.render_frame(cx);
        // Swapped 'h' now moves RIGHT (1 -> 2)
        window.press("h", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).selected_range().start,
            2,
            "Swapped Vim 'h' must move cursor right from 1 to 2"
        );
        // Swapped 'l' now moves LEFT (2 -> 1)
        window.press("l", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).selected_range().start,
            1,
            "Swapped Vim 'l' must move cursor left from 2 to 1"
        );

        // 9. Lexicon tab: click-to-rebind Lexicon, Deck, Lightbox, and Spark shortcuts + conflict!
        window.press("ctrl-/", cx);
        window.render_frame(cx);
        window.click("help-tab-Lexicon", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.help_modal,
            Some(HelpModalKind::Lexicon)
        );
        assert!(window.find("help-rebind-lexicon_cycle_register").visible());
        assert!(window.find("help-rebind-lexicon_expand_defs").visible());
        assert!(window.find("help-rebind-deck_favorite").visible());
        assert!(window.find("help-rebind-spark_reroll").visible());
        // Rebind deck_favorite ('f') to 'i' -> collides with deck_inspect ('i'), then Undo!
        window.click("help-rebind-deck_favorite", cx);
        window.render_frame(cx);
        window.press("i", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-help-conflict-count").visible());
        assert!(window.find("help-conflict-undo").visible());
        window.click("help-conflict-undo", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-help-conflict-count").is_none());

        // 9b. Per-tab reset vs Reset All: with overrides in BOTH Shortcuts (f9/f10) and Prompt Vim (h/l),
        //     switching to Prompt Vim shows BOTH "Reset Prompt Vim (2)" AND "Reset All (4)".
        //     Clicking per-tab reset clears ONLY Prompt Vim overrides while preserving Shortcuts overrides!
        window.click("help-tab-Prompt Vim", cx);
        window.render_frame(cx);
        assert!(window.find("help-reset-tab-keybindings").visible());
        assert!(window.find("help-reset-all-keybindings").visible());
        window.click("help-reset-tab-keybindings", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(
                !app.config.keybindings.contains_key("vim_move_right")
                    && !app.config.keybindings.contains_key("vim_move_left"),
                "Per-tab reset on Prompt Vim must clear Prompt Vim overrides"
            );
            assert_eq!(
                app.config
                    .keybindings
                    .get("toggle_doc_panel")
                    .map(String::as_str),
                Some("f9"),
                "Per-tab reset on Prompt Vim must NOT wipe Shortcuts tab overrides"
            );
        }
        assert!(
            window.try_find("help-reset-tab-keybindings").is_none(),
            "Per-tab reset button hides once active tab has 0 overrides"
        );
        assert!(
            window.find("help-reset-all-keybindings").visible(),
            "Reset All remains visible while other tabs still have overrides"
        );

        // 10. Reset All restores every remaining default cleanly and frees F9
        window.click("help-reset-all-keybindings", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).config.keybindings.is_empty());
        assert!(window.try_find("jinrai-help-conflict-count").is_none());
        window.press("escape", cx);
        window.render_frame(cx);
        let doc_after_reset = app_entity.read(cx).layout.doc_col_open;
        window.press("f9", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.doc_col_open,
            doc_after_reset,
            "F9 must no longer toggle Document panel after Reset All"
        );
        window.press(default_doc_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.doc_col_open,
            !doc_after_reset,
            "Default keystroke must work immediately after Reset All"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn tooltip_wrapping_bounds_long_prompts_paths_and_line_count() {
    // 1. Short tooltip passes through unchanged
    let short = "Clear Active Image";
    assert_eq!(compact_tooltip(short), short);

    // 2. Ultra-long single-line Active Image Prompt wraps strictly within TOOLTIP_MAX_COLS and max_lines
    let long_prompt = "A sun-drenched Japanese coastal train station at golden hour with weathered cedar timber eaves, vintage enamel signage, dramatic cumulus clouds reflecting off wet asphalt, intricate architectural details, warm Kodak Portra 400 grain, shallow depth of field, cinematic composition, soft atmospheric haze across distant mountain silhouettes and fishing boats in the harbor.";
    let wrapped = wrap_tooltip_text(long_prompt, TOOLTIP_MAX_COLS, 4);
    let lines: Vec<&str> = wrapped.lines().collect();
    assert_eq!(lines.len(), 4, "expected 4-line cap, got: {wrapped}");
    for line in &lines {
        assert!(
            line.chars().count() <= TOOLTIP_MAX_COLS,
            "line exceeded {TOOLTIP_MAX_COLS} chars: {line:?}"
        );
    }
    assert!(
        lines.last().unwrap().ends_with('…'),
        "truncated tooltip must end with ellipsis: {wrapped}"
    );

    // 3. Long unbroken file path breaks cleanly without exceeding column limit
    let long_path = "~/.local/share/jinrai/sessions/2026-12-29/renders/comfyui_qwen_edit_quality_00042_upscaled_4x_final_output.png";
    let wrapped_path = compact_tooltip(long_path);
    assert!(
        wrapped_path.lines().count() >= 2,
        "long path must wrap onto multiple lines: {wrapped_path}"
    );
    for line in wrapped_path.lines() {
        assert!(
            line.chars().count() <= TOOLTIP_MAX_COLS,
            "wrapped path line exceeded {TOOLTIP_MAX_COLS} chars: {line:?}"
        );
    }

    // 4. Paragraph separation preserved when combining Active Prompt + Negative
    let combined = format!(
        "Active Prompt (Edited):\n{}\n\nNegative (Session):\n{}",
        wrap_tooltip_text(long_prompt, TOOLTIP_MAX_COLS, 4),
        wrap_tooltip_text("blurry, low quality, watermark, oversaturated neon glare, cropped limbs", TOOLTIP_MAX_COLS, 2),
    );
    let final_tip = compact_tooltip(&combined);
    assert!(
        final_tip.contains("\n\nNegative (Session):\n"),
        "expected blank line before Negative section: {final_tip}"
    );
    assert!(
        final_tip.lines().count() <= TOOLTIP_MAX_LINES,
        "tooltip exceeded max line cap: {final_tip}"
    );
    for line in final_tip.lines() {
        assert!(
            line.chars().count() <= TOOLTIP_MAX_COLS,
            "combined tooltip line exceeded {TOOLTIP_MAX_COLS} chars: {line:?}"
        );
    }
}

#[gpui_kit::test]
fn slash_commands_help_popover_filters_categories_and_yanks_multiline_examples(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-slash-help-{}",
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

        // 1. Typing "/" opens unified cursor command popover with the `?` Slash Commands Help trigger
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end(String::new(), true, window, cx);
        });
        window.render_frame(cx);
        window.press("/", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-command-palette-modal").visible());
        assert!(window.find("slash-help-btn").visible());

        // 2. Clicking `?` inside `/` popup opens the dedicated Slash Commands Help popover
        window.click("slash-help-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.help_modal,
            Some(HelpModalKind::Commands)
        );
        assert!(window.find("help-commands-scroll").visible());
        assert!(window.find("help-cmd-cat-kobo").visible());

        // 3. Filtering by category narrows cards to Kōbō only
        window.click("help-cmd-cat-kobo", cx);
        window.render_frame(cx);
        assert!(window.find("help-cmd-card-edit-image").visible());
        assert!(window.try_find("help-cmd-card-export").is_none());

        // 4. Clicking an example card closes the popover and enters command mode (docked `/edit-image`
        //    header + clean plain-text body in Prompt, never raw `/edit-image` text in Prompt!)
        window.click("help-cmd-ex-edit-image-0", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.help_modal.is_none());
        assert!(window.find("jinrai-armed-function-bar").visible());
        assert_eq!(
            app_entity
                .read(cx)
                .prompt
                .armed_action
                .as_ref()
                .map(|a| a.cmd),
            Some("/edit-image")
        );
        let yanked = app_entity.read(cx).prompt.input.read(cx).value().to_string();
        assert!(
            !yanked.starts_with('/') && yanked.contains("weathered olive canvas"),
            "expected clean /edit-image body in Prompt (command primed in header), got: {yanked:?}"
        );
        // Pressing Esc disarms command mode cleanly before step 5
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.armed_action.is_none());

        // 5. Typing `/commands` and submitting via Ctrl+Enter opens Commands Help directly
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("/commands upscale", window, cx);
                ed.focus(window, cx);
            });
        });
        window.render_frame(cx);
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.help_modal,
            Some(HelpModalKind::Commands)
        );
        assert!(window.find("help-cmd-card-upscale-image").visible());
        assert!(window.try_find("help-cmd-card-web").is_none());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn gallery_multi_import_and_external_drops_across_deck_prompt_and_doc(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-import-drop-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let renders_dir = tmp_dir.join("renders");
    let drop_src = tmp_dir.join("external_imgs");
    let ws_drop = tmp_dir.join("ws_folder");
    let ext_doc = tmp_dir.join("extra_notes.md");
    std::fs::create_dir_all(&renders_dir).unwrap();
    std::fs::create_dir_all(&drop_src).unwrap();
    std::fs::create_dir_all(&ws_drop).unwrap();
    let img_a = drop_src.join("scene_a.png");
    let img_b = drop_src.join("scene_b.webp");
    let img_c = drop_src.join("portrait_c.png");
    let ignored = drop_src.join("readme.txt");
    std::fs::write(&img_a, b"pngA").unwrap();
    std::fs::write(&img_b, b"webpB").unwrap();
    std::fs::write(&img_c, b"pngC").unwrap();
    std::fs::write(&ignored, b"ignore").unwrap();
    std::fs::write(ws_drop.join("intro.md"), "# Intro\nHello workspace.\n").unwrap();
    std::fs::write(&ext_doc, "# Extra\nDropped note.\n").unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = renders_dir.to_string_lossy().to_string();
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
        // 1. Empty Deck Gallery shows both header `deck-import-btn` and empty-state `deck-empty-import-btn`
        app_entity.update(cx, |app, cx| {
            app.layout.collage_mode = true;
            app.comfy.diffusion_enabled = true;
            app.deck.view = DeckViewMode::Grid;
            app.deck.scope = DeckScope::Session;
            app.refresh_deck_items();
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("deck-import-btn").visible());
        assert!(window.find("deck-empty-import-btn").visible());

        // 2. Dropping multiple files onto Deck imports only valid images & sets last as Active Image
        app_entity.update(cx, |app, cx| {
            app.handle_external_drop_on_deck(
                &[img_a.clone(), ignored.clone(), img_b.clone()],
                window,
                cx,
            );
        });
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert_eq!(app.deck.items.len(), 2);
            let active = app
                .comfy
                .active_image
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str());
            assert_eq!(active, Some("scene_b.webp"));
        }
        assert!(window.find("jinrai-active-image-chip").visible());

        // 3a. Mode-aware Prompt drop in default LLM mode attaches image for Vision chat (with 1-click Edit flip)
        app_entity.update(cx, |app, cx| {
            app.layout.model_bar_mode = ModelBarMode::Llm;
            app.handle_external_drop_on_prompt(std::slice::from_ref(&img_c), window, cx);
        });
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert_eq!(app.deck.items.len(), 3);
            assert_eq!(app.prompt.vision_images.len(), 1);
            assert!(app.comfy.editing_source_image.is_none());
            let attached = app.prompt.vision_images[0]
                .file_name()
                .and_then(|s| s.to_str());
            assert_eq!(attached, Some("portrait_c.png"));
        }
        assert!(window.find("jinrai-vision-attach-bar").visible());
        assert!(window.try_find("jinrai-edit-image-bar").is_none());

        // 3b. Mode-aware Prompt drop while top bar is in ComfyEdit mode arms chained Image Edit directly
        app_entity.update(cx, |app, cx| {
            app.clear_vision_images(cx);
            app.layout.model_bar_mode = ModelBarMode::ComfyEdit;
            app.handle_external_drop_on_prompt(std::slice::from_ref(&img_c), window, cx);
        });
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.prompt.vision_images.is_empty());
            let editing = app
                .comfy
                .editing_source_image
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str());
            assert!(
                editing.is_some_and(|n| n.starts_with("portrait_c")),
                "expected portrait_c* edit source, got {editing:?}"
            );
        }
        assert!(window.find("jinrai-edit-image-bar").visible());

        // 4. Dropping a folder onto Document column attaches it as Workspace; dropping external .md imports & opens it
        app_entity.update(cx, |app, cx| {
            app.layout.collage_mode = false;
            app.layout.doc_col_open = true;
            app.handle_external_drop_on_doc(std::slice::from_ref(&ws_drop), window, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.dir.is_some());
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("intro.md")
        );

        app_entity.update(cx, |app, cx| {
            app.handle_external_drop_on_doc(std::slice::from_ref(&ext_doc), window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("extra_notes.md")
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::gpui::test]
fn phase_1_3b_multimodal_vision_strip_flip_paste_active_eye_and_256k_ctx(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-vision-13b-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let renders_dir = tmp_dir.join("renders");
    std::fs::create_dir_all(&renders_dir).unwrap();

    // Valid minimal 1x1 blue PNG bytes (no external image crate needed in jinrai-app tests)
    let png_bytes: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
        0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
        0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08,
        0xD7, 0x63, 0x60, 0x60, 0xF8, 0x0F, 0x00, 0x01, 0x04, 0x01, 0x00, 0x2F, 0xDE, 0x78,
        0x2D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let sample_img = renders_dir.join("sample_vision.png");
    std::fs::write(&sample_img, &png_bytes).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = renders_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1280.), px(860.)), |window, cx| {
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
            app.comfy.diffusion_enabled = true;
            app.llm.models = vec![
                OllamaModelInfo {
                    name: "llama3.2:latest".into(),
                    size_bytes: 0,
                    parameter_size: None,
                    quantization_level: None,
                    is_cloud: false,
                    supports_thinking: Some(false),
                    supports_vision: Some(false),
                },
                OllamaModelInfo {
                    name: "qwen3.5-9b-custom:Q8_0".into(),
                    size_bytes: 0,
                    parameter_size: Some("9B".into()),
                    quantization_level: Some("Q8_0".into()),
                    is_cloud: false,
                    supports_thinking: Some(true),
                    supports_vision: Some(true),
                },
            ];
            app.llm.selected_model = "llama3.2:latest".to_string();
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        // 1. 256K Context ceiling is present in CTX_PRESETS and selectable
        assert!(
            CTX_PRESETS.iter().any(|v| *v == Some(262144)),
            "256K (262144) context preset must exist in CTX_PRESETS"
        );
        app_entity.update(cx, |app, cx| {
            app.set_active_comfy_image(Some(sample_img.clone()), cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-active-image-chip").visible());
        assert!(window.find("active-image-vision-btn").visible());
        assert!(window.find("rail-attach-image-btn").visible());

        // 2. Clicking Active Image `👁` button attaches it for Vision chat (explicit attach only)
        app_entity.update(cx, |app, cx| {
            app.set_active_comfy_prompt(
                Some("Dramatic portrait under amber streetlamp".into()),
                ActivePromptSource::User,
                cx,
            );
        });
        window.click("active-image-vision-btn", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-vision-attach-bar").visible());
        assert!(window.find("jinrai-vision-status-badge").visible());
        assert!(window.find("vision-attach-chip-0").visible());
        assert!(window.find("vision-action-describe-btn").visible());
        assert!(window.find("vision-action-critique-btn").visible());
        assert!(window.find("vision-action-reverse-btn").visible());
        assert!(window.find("vision-flip-to-edit-btn").visible());
        assert!(window.find("vision-attach-clear-btn").visible());
        // Geometry alignment across Vision, Active Image, and Active Directive pinned rows:
        // - Leading heading icons share identical x coordinate
        // - Active Image thumbnail sits AFTER heading icon and directly BEFORE filename
        // - Far-right close (`X`) buttons share identical right edge with breathing room from action buttons
        {
            let v_icon = window.find("vision-heading-icon").bounds();
            let ai_icon = window.find("active-image-heading-icon").bounds();
            let ap_icon = window.find("active-prompt-heading-icon").bounds();
            assert!(
                (v_icon.origin.x - ai_icon.origin.x).abs() <= px(1.0)
                    && (ai_icon.origin.x - ap_icon.origin.x).abs() <= px(1.0),
                "Pinned row heading icons must align vertically: vision={v_icon:?}, active_img={ai_icon:?}, active_dir={ap_icon:?}"
            );
            let ai_thumb = window.find("active-image-thumb").bounds();
            let ai_fname = window.find("active-image-filename").bounds();
            assert!(
                ai_icon.right() < ai_thumb.origin.x && ai_thumb.right() <= ai_fname.origin.x + px(1.0),
                "Active Image thumbnail must sit after heading and directly before filename: icon={ai_icon:?}, thumb={ai_thumb:?}, fname={ai_fname:?}"
            );
            let v_close = window.find("vision-attach-clear-btn").bounds();
            let ai_close = window.find("active-image-clear-btn").bounds();
            let ap_close = window.find("active-prompt-clear-btn").bounds();
            assert!(
                (v_close.right() - ai_close.right()).abs() <= px(1.0)
                    && (ai_close.right() - ap_close.right()).abs() <= px(1.0),
                "Pinned row far-right close buttons must align vertically: vision={v_close:?}, active_img={ai_close:?}, active_dir={ap_close:?}"
            );
            let ai_up = window.find("active-image-upscale-btn").bounds();
            assert!(
                ai_close.origin.x - ai_up.right() >= px(8.0),
                "Close button must have visible breathing room after action buttons: upscale={ai_up:?}, close={ai_close:?}"
            );
        }
        {
            let app = app_entity.read(cx);
            assert_eq!(app.prompt.vision_images.len(), 1);
            assert!(app.comfy.editing_source_image.is_none());
            // Non-vision model reports supports_vision == false without silently switching models
            assert_eq!(app.llm.selected_model, "llama3.2:latest");
            assert!(!app.active_provider_capabilities().supports_vision);
        }

        // 3. Switching to vision-capable model flips capabilities to vision-ready
        app_entity.update(cx, |app, cx| {
            app.llm.selected_model = "qwen3.5-9b-custom:Q8_0".to_string();
            cx.notify();
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).active_provider_capabilities().supports_vision);

        // 4. 1-click Vision ↔ ComfyUI Image Edit flip buttons work both ways via real clicks
        window.click("vision-flip-to-edit-btn", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-edit-image-bar").visible());
        assert!(window.find("edit-flip-to-vision-btn").visible());
        assert!(window.try_find("jinrai-vision-attach-bar").is_none());
        assert!(app_entity.read(cx).prompt.vision_images.is_empty());
        assert!(app_entity.read(cx).comfy.editing_source_image.is_some());

        window.click("edit-flip-to-vision-btn", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-vision-attach-bar").visible());
        assert!(window.try_find("jinrai-edit-image-bar").is_none());
        assert_eq!(app_entity.read(cx).prompt.vision_images.len(), 1);
        assert!(app_entity.read(cx).comfy.editing_source_image.is_none());

        // 5. Clicking remove `×` clears the chip cleanly
        window.click("vision-attach-remove-0", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.vision_images.is_empty());
        assert!(window.try_find("jinrai-vision-attach-bar").is_none());

        // 6. Image Context Menu `Ask Vision` attaches image and closes menu
        app_entity.update(cx, |app, cx| {
            app.open_image_context_menu(
                sample_img.clone(),
                point(px(220.), px(220.)),
                false,
                window,
                cx,
            );
        });
        window.render_frame(cx);
        assert!(window.find("img-ctx-sec-studio").visible());
        assert!(window.find("img-ctx-sec-vision").visible());
        assert!(window.find("img-ctx-sec-compare").visible());
        assert!(window.find("img-ctx-sec-file").visible());
        assert!(
            window.find("img-ctx-sec-studio").bounds().origin.y
                < window.find("img-ctx-edit-image").bounds().origin.y
                && window.find("img-ctx-edit-image").bounds().origin.y
                    < window.find("img-ctx-sec-vision").bounds().origin.y
                && window.find("img-ctx-sec-vision").bounds().origin.y
                    < window.find("img-ctx-ask-vision").bounds().origin.y
        );
        assert!(window.find("img-ctx-ask-vision").visible());
        assert!(window.find("img-ctx-vision-describe").visible());
        assert!(window.find("img-ctx-vision-critique").visible());
        assert!(window.find("img-ctx-vision-reverse").visible());
        window.click("img-ctx-ask-vision", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_context_menu.is_none());
        assert_eq!(app_entity.read(cx).prompt.vision_images.len(), 1);

        // 7. Lightbox `👁` Vision button attaches image and closes Lightbox
        app_entity.update(cx, |app, cx| {
            app.clear_vision_images(cx);
            app.open_image_lightbox(sample_img.clone(), window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("lightbox-vision-btn").visible());
        window.click("lightbox-vision-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_lightbox.is_none());
        assert_eq!(app_entity.read(cx).prompt.vision_images.len(), 1);

        // 8. Real clipboard image paste (`Ctrl+V` / `⌘V`) attaches PNG; negative invariant: plain text paste does NOT attach an image
        app_entity.update(cx, |app, cx| {
            app.clear_vision_images(cx);
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("", window, cx);
                ed.focus(window, cx);
            });
            cx.notify();
        });
        window.render_frame(cx);

        let paste_key = if cfg!(target_os = "macos") {
            "cmd-v"
        } else {
            "ctrl-v"
        };
        cx.write_to_clipboard(ClipboardItem {
            entries: vec![ClipboardEntry::Image(gpui_kit::Image {
                format: ImageFormat::Png,
                bytes: png_bytes.clone(),
                id: 9001,
            })],
        });
        window.press(paste_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.vision_images.len(),
            1,
            "pasting a clipboard image via {paste_key} must attach it to vision_images"
        );
        assert!(window.find("jinrai-vision-attach-bar").visible());
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().to_string(),
            "",
            "negative invariant: clipboard image paste must not inject garbage text into Prompt"
        );

        // Negative invariant: pasting plain text must insert text and leave vision_images unchanged
        cx.write_to_clipboard(ClipboardItem::new_string("Describe the lighting".to_string()));
        window.press(paste_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.vision_images.len(),
            1,
            "negative invariant: plain text paste must not add vision attachments"
        );
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().to_string(),
            "Describe the lighting"
        );

        // 9. Persisting a user turn with vision images stores them in SQLite and renders Markdown thumbnails in Results
        let persisted_path = app_entity.read(cx).prompt.vision_images[0]
            .to_string_lossy()
            .to_string();
        let md = app_entity.update(cx, |app, cx| {
            let sid = app.active_session_id.clone();
            app.store
                .append_turn_with_kind_and_images(
                    &sid,
                    "user",
                    "Describe the lighting",
                    "",
                    "",
                    TurnKind::Chat,
                    std::slice::from_ref(&persisted_path),
                )
                .unwrap();
            app.turns = app.store.list_turns(&sid).unwrap();
            cx.notify();
            app.build_transcript_markdown()
        });
        assert_eq!(app_entity.read(cx).turns.last().unwrap().images, vec![persisted_path.clone()]);
        let expected_uri = path_to_file_uri(std::path::Path::new(&persisted_path));
        assert!(
            md.contains(&format!("]({expected_uri})]({expected_uri})")),
            "Results transcript Markdown must emit linked image [![fname](uri)](uri) for context menu & Lightbox: {md}"
        );
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click_with_event(
                &expected_uri,
                1,
                true,
                Some(point(px(260.), px(260.))),
                window,
                cx,
            );
        });
        window.render_frame(cx);
        assert!(
            window.find("img-ctx-ask-vision").visible(),
            "Right-clicking persisted user vision image in Results must open full image context menu"
        );
        app_entity.update(cx, |app, cx| {
            app.close_image_context_menu(window, cx);
        });

        // 10. Slash commands `/describe`, `/critique`, `/reverse-prompt` handle missing image safely,
        //     auto-fallback to Active Image, and prepare DrawPrompt + consume_vision_images
        app_entity.update(cx, |app, cx| {
            app.clear_vision_images(cx);
            app.set_active_comfy_image(None, cx);
            let mut p = "/describe".to_string();
            assert!(
                app.try_dispatch_slash_or_direct(&mut p, true, window, cx)
                    .is_none(),
                "/describe with no image or Active Image must not dispatch"
            );
            assert!(app.status_text.contains("/describe"));

            app.set_active_comfy_image(Some(sample_img.clone()), cx);
            let mut rev = "/reverse-prompt qwen moody neon".to_string();
            let prep = app
                .try_dispatch_slash_or_direct(&mut rev, false, window, cx)
                .expect("/reverse-prompt must auto-attach Active Image and prepare LLM turn");
            assert_eq!(rev, "/reverse-prompt qwen moody neon");
            assert!(prep.consume_vision_images);
            assert_eq!(prep.reply_turn_kind, TurnKind::DrawPrompt);
            assert!(prep
                .extra_system_prompt
                .as_deref()
                .is_some_and(|s| s.contains("Qwen-Image") && s.contains("```prompt")));
            assert_eq!(app.prompt.vision_images.len(), 1);
            app.clear_vision_images(cx);
        });

        // 11. Searchable App Guide metadata indexes Vision actions/commands AND Slash Commands Help hub
        let (has_cmd_hub, has_rev_cmd, has_vision_pb) = app_entity.read_with(cx, |app, _| {
            let h1 = app
                .store
                .search_app_guide("slash commands examples", 8)
                .unwrap_or_default();
            let h2 = app
                .store
                .search_app_guide("reverse prompt", 8)
                .unwrap_or_default();
            let h3 = app
                .store
                .search_app_guide("vision critique describe", 8)
                .unwrap_or_default();
            (
                h1.iter().any(|h| h.id == "ctl:help-commands"),
                h2.iter().any(|h| h.id == "cmd:/reverse-prompt"),
                h3.iter()
                    .any(|h| h.id == "playbook-vision-multimodal" || h.id == "cmd:/critique"),
            )
        });
        assert!(has_cmd_hub, "Slash Commands help hub must be searchable in app_guide_fts");
        assert!(has_rev_cmd, "/reverse-prompt must be searchable in app_guide_fts");
        assert!(has_vision_pb, "Vision playbook/commands must be searchable in app_guide_fts");

        // Opening `help:commands` via deep-link opens HelpModalKind::Commands with Vision category pill
        app_entity.update(cx, |app, cx| {
            app.execute_guide_open_action("help:commands", window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.help_modal,
            Some(HelpModalKind::Commands)
        );
        assert!(window.find("help-cmd-cat-vision").visible());

        // 12. Standard Prompt Undo/Redo (`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y`, macOS `⌘Z` / `⌘⇧Z`)
        //     works through real key dispatch and `Ctrl+Shift+Z` does NOT trigger Zen Mode!
        app_entity.update(cx, |app, cx| {
            app.overlays.help_modal = None;
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("", window, cx);
                ed.focus(window, cx);
            });
            cx.notify();
        });
        window.render_frame(cx);

        window.input("Hello world", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().to_string(),
            "Hello world"
        );

        let undo_key = if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" };
        let redo_key = if cfg!(target_os = "macos") { "cmd-shift-z" } else { "ctrl-shift-z" };
        let zen_key = if cfg!(target_os = "macos") { "cmd-alt-z" } else { "ctrl-alt-z" };

        window.press(undo_key, cx);
        window.render_frame(cx);
        assert_ne!(
            app_entity.read(cx).prompt.input.read(cx).value().to_string(),
            "Hello world",
            "{undo_key} must undo typed text in Prompt"
        );

        window.press(redo_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().to_string(),
            "Hello world",
            "{redo_key} must redo undone text in Prompt"
        );
        assert!(
            !app_entity.read(cx).layout.zen_mode,
            "negative invariant: {redo_key} must NOT toggle Zen Mode"
        );

        #[cfg(not(target_os = "macos"))]
        {
            window.press("ctrl-z", cx);
            window.render_frame(cx);
            assert_ne!(
                app_entity.read(cx).prompt.input.read(cx).value().to_string(),
                "Hello world"
            );
            window.press("ctrl-y", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).value().to_string(),
                "Hello world",
                "ctrl-y must also redo on Linux/Windows"
            );
        }

        // Zen Mode now toggles cleanly via `Ctrl+Alt+Z` (macOS `⌘⌥Z`)
        window.press(zen_key, cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).layout.zen_mode,
            "{zen_key} must toggle Zen Mode"
        );
        window.press(zen_key, cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).layout.zen_mode);

        // 13. Deck A/B Compare 1-click Vision button (`deck-compare-vision-btn`), Vision strip
        //     `vision-action-compare-btn` (visible only at 2+ images), & `/compare` slash command
        let sample_img_b = renders_dir.join("sample_vision_b.png");
        std::fs::write(&sample_img_b, &png_bytes).unwrap();
        app_entity.update(cx, |app, cx| {
            app.clear_vision_images(cx);
            app.layout.collage_mode = true;
            app.deck.view = DeckViewMode::Compare;
            app.deck.compare_a = Some(sample_img.clone());
            app.deck.compare_b = Some(sample_img_b.clone());
            app.refresh_deck_items();
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("deck-compare-vision-btn").visible());

        // `/compare` auto-pulls Deck Compare A & B into vision_images in order
        app_entity.update(cx, |app, cx| {
            let mut cmp = "/compare lighting and framing".to_string();
            let prep = app
                .try_dispatch_slash_or_direct(&mut cmp, false, window, cx)
                .expect("/compare must auto-load Deck Compare A & B");
            assert_eq!(cmp, "/compare lighting and framing");
            assert!(prep.consume_vision_images);
            assert!(prep
                .extra_system_prompt
                .as_deref()
                .is_some_and(|s| s.contains("Image 1 = A, Image 2 = B") && s.contains("lighting and framing")));
            assert_eq!(app.prompt.vision_images.len(), 2);
            assert_eq!(app.prompt.vision_images[0], sample_img);
            assert_eq!(app.prompt.vision_images[1], sample_img_b);
        });
        window.render_frame(cx);
        assert!(window.find("vision-action-compare-btn").visible());

        // Negative invariant: `cmd:/compare` is indexed in searchable app_guide_fts
        let has_cmp_cmd = app_entity.read_with(cx, |app, _| {
            app.store
                .search_app_guide("compare ab images side by side", 8)
                .unwrap_or_default()
                .iter()
                .any(|h| h.id == "cmd:/compare")
        });
        assert!(has_cmp_cmd, "/compare must be searchable in app_guide_fts");
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase_1_4a_unified_pane_focus_alt_f_shadowed_shortcuts_and_perf_caches(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gpui-p14a-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::create_dir_all(&tmp_dir);
    let db_path = tmp_dir.join("jinrai.db");

    let cfg_path = tmp_dir.join("config.toml");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = tmp_dir.join("out").to_string_lossy().to_string();
    cfg.ollama.default_url = "http://127.0.0.1:1".to_string();
    for p in &mut cfg.providers.llm {
        p.base_url = "http://127.0.0.1:1".to_string();
    }
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(860.)), |window, cx| {
        let view = cx.new(|cx| JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx));
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.create_new_session(window, cx);
            app.layout.doc_col_open = true;
            app.layout.collage_mode = true;
            app.layout.sidebar_open = true;
            app.layout.timeline_open = true;
            app.session_sort_by = SessionSortBy::Manual;
            app.reload_sessions_sorted();
            cx.notify();
        });
        window.render_frame(cx);

        let alt_f = if cfg!(target_os = "macos") {
            "cmd-alt-f"
        } else {
            "alt-f"
        };
        let stop_key = if cfg!(target_os = "macos") {
            "cmd-."
        } else {
            "ctrl-."
        };
        let move_up_key = if cfg!(target_os = "macos") {
            "cmd-alt-shift-up"
        } else {
            "alt-shift-up"
        };
        let find_key = if cfg!(target_os = "macos") {
            "cmd-f"
        } else {
            "ctrl-f"
        };
        let ws_key = if cfg!(target_os = "macos") {
            "cmd-alt-w"
        } else {
            "alt-w"
        };

        // 1. Unified active_pane focus + deterministic Alt+F expand/restore across panes
        app_entity.update(cx, |app, cx| {
            app.focus_pane(ActivePane::Results, window, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.active_pane, ActivePane::Results);
        window.press(alt_f, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.maximized_pane,
            Some(MaximizedPane::Results)
        );
        window.press(alt_f, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.maximized_pane, None);

        app_entity.update(cx, |app, cx| {
            app.focus_pane(ActivePane::Document, window, cx);
        });
        window.render_frame(cx);
        window.press(alt_f, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.maximized_pane,
            Some(MaximizedPane::Document)
        );
        window.press(alt_f, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.maximized_pane, None);

        // 2. Esc in Deck returns focus to Prompt cleanly
        app_entity.update(cx, |app, cx| {
            app.focus_pane(ActivePane::Deck, window, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).deck.focus_handle.is_focused(window));
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
        );

        // 3. Shadowed shortcuts from Prompt: Ctrl+. stops generation, Alt+Shift+Up moves session
        let cancel = Arc::new(AtomicBool::new(false));
        app_entity.update(cx, |app, cx| {
            app.llm.busy = true;
            app.llm.cancel_flag = Some(cancel.clone());
            cx.notify();
        });
        window.press(stop_key, cx);
        window.render_frame(cx);
        assert!(cancel.load(Ordering::Relaxed));
        app_entity.update(cx, |app, _| {
            app.llm.busy = false;
            app.llm.cancel_flag = None;
        });

        let before_id = app_entity.read(cx).active_session_id.clone();
        let before_pos = app_entity
            .read(cx)
            .sessions
            .iter()
            .position(|s| s.id == before_id)
            .unwrap();
        if before_pos > 0 {
            window.press(move_up_key, cx);
            window.render_frame(cx);
            let after_pos = app_entity
                .read(cx)
                .sessions
                .iter()
                .position(|s| s.id == before_id)
                .unwrap();
            assert_eq!(after_pos, before_pos - 1);
        }

        // 4. Focus-on-open for Find & Workspace modal
        window.press(find_key, cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).results.find_bar_open);
        assert!(
            app_entity
                .read(cx)
                .results
                .find_input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
        );
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).results.find_bar_open);

        window.press(ws_key, cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.panel_open);
        assert!(
            app_entity
                .read(cx)
                .workspace
                .dir_input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
        );
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).workspace.panel_open);

        // 5. Streaming transcript static prefix cache matches full rebuild byte-for-byte
        app_entity.update(cx, |app, _| {
            let sid = app.active_session_id.clone();
            let t = app
                .store
                .append_turn(&sid, "user", "Hello static prefix", "", "")
                .unwrap();
            app.turns.push(t);
            app.llm.busy = true;
            app.llm.streaming_content = "Streaming token 1".to_string();
            let cached1 = app.build_transcript_markdown_cached();
            let full1 = app.build_transcript_markdown();
            assert_eq!(cached1, full1);
            let sig1 = app.results.cached_static_prefix_sig;
            assert_ne!(sig1, 0);

            app.llm.streaming_content.push_str(" token 2");
            let cached2 = app.build_transcript_markdown_cached();
            let full2 = app.build_transcript_markdown();
            assert_eq!(cached2, full2);
            assert_eq!(app.results.cached_static_prefix_sig, sig1);
            app.llm.busy = false;
            app.llm.streaming_content.clear();
        });
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase_1_4b_command_palette_and_hairline_action_row(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gpui-p14b-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::create_dir_all(&tmp_dir);
    let db_path = tmp_dir.join("jinrai.db");

    let cfg_path = tmp_dir.join("config.toml");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = tmp_dir.join("out").to_string_lossy().to_string();
    cfg.ollama.default_url = "http://127.0.0.1:1".to_string();
    for p in &mut cfg.providers.llm {
        p.base_url = "http://127.0.0.1:1".to_string();
    }
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(860.)), |window, cx| {
        let view = cx.new(|cx| JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx));
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("alpha/beta hello", window, cx);
                ed.set_selections(vec![(16..16, false)], cx);
                ed.focus(window, cx);
            });
        });
        window.render_frame(cx);

        // 1. Plain text with `/` never hijacks or opens Command Palette
        assert!(!app_entity.read(cx).prompt.command_palette_open);

        // Prompt header alignment invariant: Session dropdown right edge aligns flush with the
        // Prompt editor box right edge, and Maximize button aligns squarely over the options rail!
        let prompt_b = window.find("jinrai-prompt-wrap").bounds();
        let session_b = window.find("session-select").bounds();
        let rail_b = window.find("jinrai-prompt-rail").bounds();
        let expand_b = window.find("prompt-expand-btn").bounds();
        assert!(
            (f32::from(session_b.right()) - f32::from(prompt_b.right())).abs() <= 1.5,
            "Session dropdown right edge ({:?}) must align with Prompt box right edge ({:?})",
            session_b.right(),
            prompt_b.right()
        );
        assert!(
            expand_b.left() >= rail_b.left() - px(1.5)
                && expand_b.right() <= rail_b.right() + px(1.5),
            "Maximize button ({:?}..{:?}) must align within the options rail column ({:?}..{:?})",
            expand_b.left(),
            expand_b.right(),
            rail_b.left(),
            rail_b.right()
        );

        // 2. Ctrl+Space mid-word (`"hello|"`) must NOT open Command Palette
        let open_pred = if cfg!(target_os = "macos") {
            "cmd-shift-space"
        } else {
            "ctrl-space"
        };
        window.press(open_pred, cx);
        window.render_frame(cx);
        assert!(
            !app_entity.read(cx).prompt.command_palette_open,
            "Ctrl+Space mid-word must keep Quick-Fix/completions instead of opening Command Palette"
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // 3. Ctrl+Space after whitespace stays strictly autocomplete/spelling (NEVER hijacking into
        //    Command Popover), while Ctrl+K (and `/` at whitespace boundary) opens cursor-anchored
        //    Command Popover in instruction-only mode (ZERO 42-command noise dump when empty!)
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("alpha/beta hello ", window, cx);
                ed.set_selections(vec![(17..17, false)], cx);
                ed.focus(window, cx);
            });
        });
        window.render_frame(cx);
        let prompt_h_before = app_entity.read(cx).effective_prompt_panel_height();
        window.press(open_pred, cx);
        window.render_frame(cx);
        assert!(
            !app_entity.read(cx).prompt.command_palette_open,
            "Option A: Ctrl+Space must stay strictly autocomplete/spell and never open Command Popover"
        );
        let open_palette = if cfg!(target_os = "macos") {
            "cmd-k"
        } else {
            "ctrl-k"
        };
        window.press(open_palette, cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).prompt.command_palette_open,
            "Ctrl+K must open cursor-anchored Command Popover"
        );
        assert!(
            app_entity.read(cx).prompt.command_palette_matches.is_empty(),
            "Empty Command Popover must show instructions only, never dump all 42 commands"
        );
        assert!(window.find("jinrai-command-palette-hint").visible());
        let anchor_at_open = app_entity
            .read(cx)
            .prompt
            .command_palette_anchor
            .expect("anchor must be frozen on open");

        // 4. Negative invariant: Down opens browse-on-demand, Ctrl+J/Ctrl+K navigate, anchor NEVER jumps, and Prompt text never mutates
        window.press("down", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.command_palette_anchor,
            Some(anchor_at_open),
            "Popover anchor must remain frozen while results expand/shrink"
        );
        assert!(
            !app_entity.read(cx).prompt.command_palette_matches.is_empty(),
            "Explicit Down must allow browsing commands on demand"
        );
        assert_eq!(app_entity.read(cx).prompt.command_palette_idx, 0);
        window.press("ctrl-j", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.command_palette_idx, 1);
        window.press("ctrl-k", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.command_palette_idx, 0);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "alpha/beta hello ",
            "Popover navigation must never mutate underlying Prompt text"
        );

        // Verify flat alphabetical (A -> Z) sorting by canonical `/cmd` when browsing with Down arrow
        assert!(window.find("jinrai-command-palette-slash-prefix").visible());
        {
            let cmds: Vec<&str> = app_entity
                .read(cx)
                .prompt
                .command_palette_matches
                .iter()
                .map(|s| s.cmd)
                .collect();
            let mut sorted = cmds.clone();
            sorted.sort();
            assert_eq!(
                cmds, sorted,
                "Unified `/` + Ctrl+K browse-all list must be strictly flat alphabetical (A -> Z) by /cmd"
            );
            assert!(cmds.contains(&"/edit-file"));
            assert!(cmds.contains(&"/new-file"));
            assert!(cmds.contains(&"/open-file"));
            assert!(cmds.contains(&"/save-file"));
            assert!(cmds.contains(&"/write-file"));
        }

        // Esc closes Command Popover and returns focus to Prompt
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).prompt.command_palette_open);
        assert!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window),
            "Esc from Command Popover must return focus to Prompt"
        );

        // 4b. Typing `/` at whitespace boundary opens the exact same popover; Esc with empty query
        //     drops a literal `/` cleanly into Prompt! And Space after `create` autocompletes `create-`!
        window.press("/", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).prompt.command_palette_open,
            "Typing `/` at whitespace boundary must open unified command popover"
        );
        assert!(app_entity.read(cx).prompt.command_palette_opened_by_slash);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).prompt.command_palette_open);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "alpha/beta hello /",
            "Esc on an empty `/`-opened popover must drop a literal `/` into Prompt"
        );
        // Clean trailing `/` and verify Space -> `-` hyphen autocomplete inside the popover
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("alpha/beta hello ", window, cx);
                ed.set_selections(vec![(17..17, false)], cx);
            });
        });
        window.press("/", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.prompt.command_palette_input.update(cx, |inp, cx| {
                inp.set_value("create ", window, cx);
            });
            app.on_command_palette_input_changed(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .prompt
                .command_palette_input
                .read(cx)
                .value()
                .as_ref(),
            "create-",
            "Pressing Space after a hyphenated command prefix must visibly autocomplete `-`"
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // 5. Option A: Ctrl+K opens cursor search popover -> type "create-image" -> Enter closes
        //    search popover AND docks the Horizontal Function Bar inside the top of Prompt (0 px CLS)!
        window.press("ctrl-k", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).prompt.command_palette_open,
            "Ctrl+K when no popup is open must open cursor Command Popover"
        );
        app_entity.update(cx, |app, cx| {
            app.prompt.command_palette_input.update(cx, |inp, cx| {
                inp.set_value("create-image", window, cx);
            });
            app.recompute_command_palette_matches(cx);
        });
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);

        assert!(
            !app_entity.read(cx).prompt.command_palette_open,
            "Enter must hand off from search popover to the docked Prompt function bar"
        );
        assert!(window.find("jinrai-armed-function-bar").visible());
        assert!(window.find("jinrai-command-param-list").visible());
        assert!(window.find("command-params-run-btn").visible());
        assert_eq!(
            app_entity.read(cx).effective_prompt_panel_height(),
            prompt_h_before,
            "Docking the horizontal function bar inside Prompt must cause 0 px height shift"
        );
        {
            let app = app_entity.read(cx);
            let act = app
                .prompt
                .armed_action
                .as_ref()
                .expect("Enter in Popover must arm the horizontal function bar");
            assert_eq!(act.cmd, "/create-image");
            assert_eq!(act.label, "/create-image");
            assert_eq!(act.focused_slot, Some(0));
            assert!(
                app.prompt.armed_action_focus.is_focused(window),
                "Enter in Popover must focus Parameter 1 in the docked function bar"
            );
        }

        // 6. Verify HORIZONTAL function + parameter signature geometry, move horizontally with
        //    Right, open vertical single-column dropdown under slot 1 with Enter, pick 16:9,
        //    verify Enter commits AND auto-advances to slot 2, Left + Backspace resets slot 1!
        let s0_bounds = window.find(("jinrai-action-param-slot", 0usize)).bounds();
        let s1_bounds = window.find(("jinrai-action-param-slot", 1usize)).bounds();
        let bar_h_before = window.find("jinrai-armed-function-bar").bounds().size.height;
        assert!(
            s1_bounds.origin.x > s0_bounds.origin.x,
            "Parameters must be organized HORIZONTALLY (s1.x={:?} > s0.x={:?})",
            s1_bounds.origin.x,
            s0_bounds.origin.x
        );
        assert!(
            (f32::from(s1_bounds.origin.y) - f32::from(s0_bounds.origin.y)).abs() < 4.0,
            "Parameters must sit on the same horizontal row (s0.y={:?}, s1.y={:?})",
            s0_bounds.origin.y,
            s1_bounds.origin.y
        );

        window.press("right", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .prompt
                .armed_action
                .as_ref()
                .unwrap()
                .focused_slot,
            Some(1),
            "Right arrow must advance horizontally to slot 1 (aspect)"
        );

        window.press("space", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .prompt
                .armed_action
                .as_ref()
                .unwrap()
                .dropdown_open,
            "Space on focused horizontal parameter must open its vertical single-column dropdown"
        );
        let dd_bounds = window.find("jinrai-action-param-dropdown").bounds();
        assert!(
            (f32::from(dd_bounds.origin.x) - f32::from(s1_bounds.origin.x)).abs() < 4.0,
            "Parameter dropdown must align directly with its own horizontal parameter (dd.x={:?}, s1.x={:?})",
            dd_bounds.origin.x,
            s1_bounds.origin.x
        );
        assert_eq!(
            window.find("jinrai-armed-function-bar").bounds().size.height,
            bar_h_before,
            "Opening a parameter dropdown must NOT resize the horizontal function bar"
        );
        window.press("down", cx);
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            let act = app.prompt.armed_action.as_ref().unwrap();
            assert!(!act.dropdown_open);
            assert_eq!(
                act.focused_slot,
                Some(2),
                "Committing a parameter choice must automatically advance right to the next slot"
            );
            assert_eq!(
                act.params[1].value.as_deref(),
                Some("16:9"),
                "Enter in parameter choice list must commit selected value (16:9)"
            );
            assert_eq!(
                JinraiApp::synthesize_armed_action_command(act, "A brass lighthouse at dusk"),
                "/create-image 16:9\nA brass lighthouse at dusk"
            );
        }

        // 7. Enter on the horizontal bar (dropdown closed, even mid-bar on slot 2!) NEVER traps you:
        //    it immediately drops focus into Prompt AND collapses unset `✦` parameters while keeping
        //    chosen `16:9` + `+ params` visibly pinned!
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).prompt.command_palette_open);
        assert!(
            window.find("jinrai-armed-function-bar").visible(),
            "Option A: horizontal function bar MUST stay visibly pinned inside Prompt while typing!"
        );
        assert!(
            window.try_find(("jinrai-action-param-slot", 0usize)).is_none(),
            "Unset `✦` parameters must collapse away once focus drops into Prompt"
        );
        assert!(
            window.find(("jinrai-action-param-slot", 1usize)).visible(),
            "Explicitly set parameters (aspect: 16:9) must remain visible in the collapsed header"
        );
        assert!(window.find("command-params-expand-btn").visible());
        assert!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window),
            "Enter on the bar must focus Prompt right beneath the pinned function bar"
        );

        // Shift+Tab from Prompt expands all parameter slots again; Left to slot 1 + Backspace resets it
        window.press("shift-tab", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .prompt
                .armed_action_focus
                .is_focused(window),
            "Shift+Tab from Prompt must jump focus up into the docked horizontal function bar"
        );
        assert!(window.find(("jinrai-action-param-slot", 0usize)).visible());
        window.press("right", cx);
        window.render_frame(cx);
        window.press("backspace", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .prompt
                .armed_action
                .as_ref()
                .unwrap()
                .params[1]
                .value,
            None,
            "Backspace on focused slot must reset parameter back to default"
        );

        // Esc while focused in the bar unambiguously cancels & removes the bar!
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).prompt.armed_action.is_none(),
            "Esc on the docked function bar must unambiguously cancel & remove it"
        );
        assert!(window.try_find("jinrai-armed-function-bar").is_none());

        // 8. Pure exact -> prefix -> alphabetical sorting: typing "edit" orders `/edit-file` then
        //    `/edit-image`, and priming `/edit-file` without a Workspace exits cleanly!
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = None;
            app.open_command_palette(window, cx);
            app.prompt.command_palette_input.update(cx, |inp, cx| {
                inp.set_value("edit", window, cx);
            });
            app.recompute_command_palette_matches(cx);
        });
        window.render_frame(cx);
        let top_two: Vec<&str> = app_entity
            .read(cx)
            .prompt
            .command_palette_matches
            .iter()
            .take(2)
            .map(|s| s.cmd)
            .collect();
        assert_eq!(
            top_two,
            vec!["/edit-file", "/edit-image"],
            "Typing 'edit' must sort strictly by match tier then alphabetically (/edit-file, /edit-image)"
        );
        assert_eq!(jinrai_core::command_display_label("/edit-file"), "Edit File");
        app_entity.update(cx, |app, cx| {
            app.arm_command_in_action_row("/edit-file", true, window, cx);
        });
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).prompt.armed_action.is_none(),
            "Arming /edit with no Workspace must NOT trap in an empty required target: dropdown"
        );
        assert!(
            app_entity
                .read(cx)
                .status_text
                .contains("Attach a Workspace"),
            "Expected clear Workspace hint, got: {}",
            app_entity.read(cx).status_text
        );

        // 9. Pose Image exposes `image:` as a real readable first parameter slot (not a tiny icon)!
        let pose_img = tmp_dir.join("henry cavill 2.jpg");
        std::fs::write(&pose_img, b"jpg").unwrap();
        app_entity.update(cx, |app, cx| {
            app.set_active_comfy_image(Some(pose_img.clone()), cx);
            app.arm_command_in_action_row("/pose-image", true, window, cx);
        });
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            let act = app.prompt.armed_action.as_ref().unwrap();
            assert_eq!(act.params[0].name, "image");
            assert_eq!(act.params[0].kind, ParamKind::ComfyImage);
            assert_eq!(act.params[0].value.as_deref(), Some("henry-cavill-2"));
            assert_eq!(
                JinraiApp::synthesize_armed_action_command(act, "SUBJECT on a motorcycle"),
                "/pose-image (henry-cavill-2)\nSUBJECT on a motorcycle"
            );
            assert!(
                app.compute_prompt_placeholder().contains("SUBJECT in ALL CAPS"),
                "Primed Pose Image must update empty Prompt ghost placeholder with Pose hint"
            );
        }
        window.press("space", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-action-param-dropdown").visible());
        assert!(
            window.find(("jinrai-action-dropdown-filename", 0usize)).visible(),
            "Image dropdown row must show the actual filename on the second row under the slug"
        );
        window.press("escape", cx);
        window.render_frame(cx);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.armed_action.is_none());
        assert!(
            app_entity
                .read(cx)
                .compute_prompt_placeholder()
                .starts_with("Type a prompt"),
            "Cancelling a primed command must restore default Prompt placeholder"
        );

        // 6b. Recalling a slash command from Ctrl+R History enters command mode (docked header
        //     with parsed parameters + clean plain-text body in Prompt, never raw inline `/cmd`).
        app_entity.update(cx, |app, cx| {
            app.prompt
                .history
                .insert(0, "/create-image 16:9 2mp\nFoggy basalt sea stacks at blue hour".into());
            app.prompt.history_matches = app.prompt.history.clone();
            app.prompt.history_popup_open = true;
            app.accept_history_item(0, window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-armed-function-bar").visible());
        {
            let app = app_entity.read(cx);
            let act = app.prompt.armed_action.as_ref().expect("history command primed");
            assert_eq!(act.cmd, "/create-image");
            assert_eq!(
                act.params.iter().find(|p| p.name == "aspect").and_then(|p| p.value.as_deref()),
                Some("16:9")
            );
            assert_eq!(
                act.params.iter().find(|p| p.name == "mp").and_then(|p| p.value.as_deref()),
                Some("2mp")
            );
            assert_eq!(
                app.prompt.input.read(cx).value().as_ref(),
                "Foggy basalt sea stacks at blue hour"
            );
        }
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.armed_action.is_none());

        // 7. Regression guard (Option A): Ctrl+Space NEVER opens legacy slash autocomplete AND
        //    NEVER opens/hijacks the Command Popover (commands live strictly on `/`, `Ctrl+K`, `:`).
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end(String::new(), true, window, cx);
        });
        window.render_frame(cx);
        window.press("/", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-command-palette-modal").visible());
        // Pressing Ctrl+Space while the unified popover is open does not drop out to predictive popup
        window.press("ctrl-space", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-command-palette-modal").visible());
        assert!(!app_entity.read(cx).prompt.predictive_popup_open);

        // Esc on empty `/`-opened popover inserts literal `/`; then typing `edit` + Ctrl+Space
        // must NOT open legacy slash autocomplete and must NOT hijack into Command Popover.
        window.press("escape", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).value().as_str(), "/");
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("/edit".into(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        assert!(
            app_entity.read(cx).prompt.ghost_suggestion.is_none(),
            "Typing `/edit` must never show legacy inline slash ghost text"
        );
        window.press("ctrl-space", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).prompt.predictive_popup_open);
        assert!(!app_entity.read(cx).prompt.command_palette_open);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase_1_4c_unified_turn_route_chat_lock_trace_and_fence_folding(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gpui-p14c-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    let _ = std::fs::create_dir_all(&ws_dir);
    std::fs::write(ws_dir.join("notes.md"), "# Notes\nOriginal text.\n").unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = tmp_dir.join("out").to_string_lossy().to_string();
    cfg.ollama.default_url = "http://127.0.0.1:1".to_string();
    for p in &mut cfg.providers.llm {
        p.base_url = "http://127.0.0.1:1".to_string();
    }
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(860.)), |window, cx| {
        let view = cx.new(|cx| JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx));
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.layout.doc_col_open = true;
            app.refresh_workspace_files();
            app.open_workspace_doc("notes.md", Some(window), cx);
            app.comfy.diffusion_enabled = true;
            app.llm.online_enabled = true;
            app.comfy.active_prompt = Some("A brass lighthouse in fog".to_string());
            cx.notify();
        });
        window.render_frame(cx);

        // 1. IntentOverride::Chat strictly locks off Web Search, Rollback, and Diffusion!
        let locked_plan = app_entity.read(cx).route_live_turn(
            "search the web for latest news",
            IntentOverride::Chat,
        );
        assert_eq!(locked_plan.mode, TurnMode::Chat);
        assert!(!locked_plan.run_web_search);
        assert!(!locked_plan.image_context_active);
        assert!(locked_plan.trace.contains("Locked to Chat"));

        // 2. Rollback & Pure Re-render are directly visible in route_live_turn + Intent Pill!
        let rb_plan = app_entity
            .read(cx)
            .route_live_turn("undo the last change to notes.md", IntentOverride::Auto);
        assert!(matches!(rb_plan.mode, TurnMode::RollbackDirect { .. }));
        assert!(rb_plan.pill_label(false).starts_with("↺ Undo"));

        let rerender_plan = app_entity
            .read(cx)
            .route_live_turn("render it 16:9", IntentOverride::Auto);
        assert_eq!(rerender_plan.mode, TurnMode::ComfyRerenderDirect);
        assert_eq!(rerender_plan.pill_label(false), "◈ Re-render");

        // 3. 4-backtick & tilde prompt fences are detected & folded cleanly
        let quad = "Intro\n````prompt\nA glass lighthouse\n````\nOutro";
        assert!(has_prompt_card_fence(quad));
        let folded_quad = fold_prompt_card_fences(quad, 1);
        assert!(folded_quad.contains("[prompt draft #1 superseded]"));
        assert!(!folded_quad.contains("A glass lighthouse"));

        let tilde = "Intro\n~~~image\nA red fox\n~~~\nOutro";
        assert!(has_prompt_card_fence(tilde));
        let folded_tilde = fold_prompt_card_fences(tilde, 2);
        assert!(folded_tilde.contains("[prompt draft #2 superseded]"));
        assert!(!folded_tilde.contains("A red fox"));

        // 4. Active Image Vision coherence: "Describe the active image." auto-attaches Active Image
        //    for Vision models (suppressing stale Active Directive & web search), warns upfront on
        //    text-only models, and respects IntentOverride::Chat lock!
        let sample_png = tmp_dir.join("qwen-pose-turbo_20261230_213005_01.png");
        std::fs::write(&sample_png, b"png").unwrap();
        app_entity.update(cx, |app, cx| {
            app.comfy.active_image = Some(sample_png.clone());
            app.llm.selected_model = "qwen3.5-9b-custom:Q8_0".to_string();
            cx.notify();
        });
        window.render_frame(cx);
        let vis_plan = app_entity
            .read(cx)
            .route_live_turn("Describe the active image.", IntentOverride::Auto);
        assert!(vis_plan.attach_active_image);
        assert!(!vis_plan.image_context_active);
        assert!(!vis_plan.run_web_search);
        assert!(vis_plan.pill_label(false).starts_with("👁 Vision"));

        app_entity.update(cx, |app, cx| {
            app.llm.selected_model = "llama3.2:latest".to_string();
            cx.notify();
        });
        window.render_frame(cx);
        let novis_plan = app_entity
            .read(cx)
            .route_live_turn("Describe the active image.", IntentOverride::Auto);
        assert!(!novis_plan.attach_active_image);
        assert!(novis_plan.vision_model_missing);
        assert_eq!(novis_plan.pill_label(false), "⚠ No Vision");

        let chat_locked_vis = app_entity
            .read(cx)
            .route_live_turn("Describe the active image.", IntentOverride::Chat);
        assert!(!chat_locked_vis.attach_active_image);
        assert!(!chat_locked_vis.vision_model_missing);

        // 5. UI Intent Pill reflects live plan cleanly
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("undo the last change to notes.md".into(), true, window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-intent-pill").visible());
        assert!(window.find("send-btn").visible());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase_1_4c_non_sticky_pose_edit_and_layer3_image_resolution(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gpui-layer3-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let out_dir = tmp_dir.join("out");
    let sess_dir = out_dir.join("Default");
    let _ = std::fs::create_dir_all(&sess_dir);
    let sunflower_png = sess_dir.join("moss-turbo_20261230_222600_01.png");
    let cavill_jpg = sess_dir.join("henry cavill 2.jpg");
    let pose1_png = sess_dir.join("qwen-pose-turbo_20261230_231527_01.png");
    let pose2_png = sess_dir.join("qwen-pose-turbo_20261230_231841_01.png");
    for p in [&sunflower_png, &cavill_jpg, &pose1_png, &pose2_png] {
        std::fs::write(p, b"png").unwrap();
    }

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(860.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.comfy.diffusion_enabled = true;
            app.comfy.queue_paused = true;
            app.llm.selected_model = "qwen3.5-9b-custom:Q8_0".to_string();
            app.comfy.active_prompt =
                Some("Henry Cavill performing an overhead barbell press in modern gym".to_string());
            app.comfy.active_image = Some(pose1_png.clone());
            app.deck.compare_a = Some(pose1_png.clone());
            app.deck.compare_b = Some(sunflower_png.clone());
            app.prompt.session_images = vec![
                SessionImageDescriptor {
                    path: pose2_png.to_string_lossy().to_string(),
                    filename: "qwen-pose-turbo_20261230_231841_01.png".into(),
                    slug: "cavill-barbell-press-2".into(),
                    prompt_text: "{SUBJECT} performing an overhead barbell press in modern gym".into(),
                    workflow: "qwen-pose-turbo".into(),
                    role: "pose".into(),
                    time_hhmm: Some("23:18".into()),
                    mtime_secs: 400,
                    is_active: false,
                    is_compare_a: false,
                    is_compare_b: false,
                    is_favorite: false,
                },
                SessionImageDescriptor {
                    path: pose1_png.to_string_lossy().to_string(),
                    filename: "qwen-pose-turbo_20261230_231527_01.png".into(),
                    slug: "cavill-barbell-press".into(),
                    prompt_text: "{SUBJECT} performing an overhead barbell press in modern gym".into(),
                    workflow: "qwen-pose-turbo".into(),
                    role: "pose".into(),
                    time_hhmm: Some("23:15".into()),
                    mtime_secs: 300,
                    is_active: true,
                    is_compare_a: true,
                    is_compare_b: false,
                    is_favorite: false,
                },
                SessionImageDescriptor {
                    path: sunflower_png.to_string_lossy().to_string(),
                    filename: "moss-turbo_20261230_222600_01.png".into(),
                    slug: "golden-sunflower-field".into(),
                    prompt_text: "A vast golden sunflower field at sunset with dramatic clouds".into(),
                    workflow: "moss-turbo".into(),
                    role: "create".into(),
                    time_hhmm: Some("22:26".into()),
                    mtime_secs: 200,
                    is_active: false,
                    is_compare_a: false,
                    is_compare_b: true,
                    is_favorite: true,
                },
                SessionImageDescriptor {
                    path: cavill_jpg.to_string_lossy().to_string(),
                    filename: "henry cavill 2.jpg".into(),
                    slug: "henry-cavill-2".into(),
                    prompt_text: String::new(),
                    workflow: String::new(),
                    role: "import".into(),
                    time_hhmm: Some("21:10".into()),
                    mtime_secs: 100,
                    is_active: false,
                    is_compare_a: false,
                    is_compare_b: false,
                    is_favorite: false,
                },
            ];
            cx.notify();
        });
        window.render_frame(cx);

        // 1. Non-sticky Pose: stage Pose, dispatch with real Ctrl+Enter, verify Pose auto-clears
        //    so the VERY NEXT prompt ("describe moss-turbo_20261230_222600_01.png") routes to
        //    Vision instead of being hijacked into ComfyUI Pose!
        app_entity.update(cx, |app, cx| {
            app.start_pose_images_from_paths(&[cavill_jpg.clone()], window, cx);
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("SUBJECT leaning on a vintage motorcycle", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-pose-image-bar").visible());
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.posing_source_images.is_empty());
        assert!(window.try_find("jinrai-pose-image-bar").is_none());

        // Restore session_images with rich prompt text (refresh ran on import) and verify Turn 28
        // phrasing resolves cleanly to Vision for the non-active sunflower PNG!
        app_entity.update(cx, |app, cx| {
            app.prompt.session_images = vec![
                SessionImageDescriptor {
                    path: pose2_png.to_string_lossy().to_string(),
                    filename: "qwen-pose-turbo_20261230_231841_01.png".into(),
                    slug: "cavill-barbell-press-2".into(),
                    prompt_text: "{SUBJECT} performing an overhead barbell press in modern gym".into(),
                    workflow: "qwen-pose-turbo".into(),
                    role: "pose".into(),
                    time_hhmm: Some("23:18".into()),
                    mtime_secs: 400,
                    is_active: false,
                    is_compare_a: false,
                    is_compare_b: false,
                    is_favorite: false,
                },
                SessionImageDescriptor {
                    path: pose1_png.to_string_lossy().to_string(),
                    filename: "qwen-pose-turbo_20261230_231527_01.png".into(),
                    slug: "cavill-barbell-press".into(),
                    prompt_text: "{SUBJECT} performing an overhead barbell press in modern gym".into(),
                    workflow: "qwen-pose-turbo".into(),
                    role: "pose".into(),
                    time_hhmm: Some("23:15".into()),
                    mtime_secs: 300,
                    is_active: true,
                    is_compare_a: true,
                    is_compare_b: false,
                    is_favorite: false,
                },
                SessionImageDescriptor {
                    path: sunflower_png.to_string_lossy().to_string(),
                    filename: "moss-turbo_20261230_222600_01.png".into(),
                    slug: "golden-sunflower-field".into(),
                    prompt_text: "A vast golden sunflower field at sunset with dramatic clouds".into(),
                    workflow: "moss-turbo".into(),
                    role: "create".into(),
                    time_hhmm: Some("22:26".into()),
                    mtime_secs: 200,
                    is_active: false,
                    is_compare_a: false,
                    is_compare_b: true,
                    is_favorite: true,
                },
                SessionImageDescriptor {
                    path: cavill_jpg.to_string_lossy().to_string(),
                    filename: "henry cavill 2.jpg".into(),
                    slug: "henry-cavill-2".into(),
                    prompt_text: String::new(),
                    workflow: String::new(),
                    role: "import".into(),
                    time_hhmm: Some("21:10".into()),
                    mtime_secs: 100,
                    is_active: false,
                    is_compare_a: false,
                    is_compare_b: false,
                    is_favorite: false,
                },
            ];
            cx.notify();
        });

        let r_exact = app_entity
            .read(cx)
            .route_live_turn("describe moss-turbo_20261230_222600_01.png", IntentOverride::Auto);
        assert_eq!(r_exact.mode, TurnMode::Chat);
        assert!(r_exact.attach_active_image);
        assert_eq!(
            r_exact.attach_vision_images,
            vec![sunflower_png.to_string_lossy().to_string()]
        );
        assert_eq!(r_exact.pill_label(false), "👁 Vision · golden-sunflower-field");

        // 2. Natural-language prompt keyword ("describe the sunflower image") & Compare A and B
        let r_fuzzy = app_entity
            .read(cx)
            .route_live_turn("describe the sunflower image", IntentOverride::Auto);
        assert_eq!(
            r_fuzzy.attach_vision_images,
            vec![sunflower_png.to_string_lossy().to_string()]
        );

        let r_cmp = app_entity
            .read(cx)
            .route_live_turn("Compare A and B", IntentOverride::Auto);
        assert_eq!(r_cmp.attach_vision_images.len(), 2);

        // 3. Ambiguous tie ("describe the barbell image" matches 2 poses) -> NEVER silently guesses!
        let r_ambig = app_entity
            .read(cx)
            .route_live_turn("describe the barbell image", IntentOverride::Auto);
        assert!(!r_ambig.attach_active_image);
        assert_eq!(r_ambig.ambiguous_image_candidates.len(), 2);
        assert_eq!(r_ambig.pill_label(false), "👁 2 matches");

        // 4. Turn 24 natural-language Pin + Pose with Active Prompt resolves to ComfyPoseLlm!
        let r_pose = app_entity.read(cx).route_live_turn(
            "Pin the image henry cavill 2.jpg and use that as the anchor for pose image with the active prompt.",
            IntentOverride::Auto,
        );
        assert!(matches!(
            r_pose.mode,
            TurnMode::ComfyPoseLlm {
                use_active_prompt: true,
                ref target_slug,
                ..
            } if target_slug == "henry-cavill-2"
        ));
        assert_eq!(r_pose.pill_label(false), "◎ Pose · henry-cavill-2");

        // 5. Direct Pin ("Pin henry cavill 2.jpg") pins Active Image in 0 tokens via real Ctrl+Enter!
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("Pin henry cavill 2.jpg", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).comfy.active_image.as_ref(),
            Some(&cavill_jpg),
            "Direct Pin via Ctrl+Enter must update Active Image with 0 LLM tokens"
        );
        assert!(!app_entity.read(cx).llm.busy);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn vision_inspection_isolates_history_and_armed_action_clears_cleanly(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-vis-arm-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let sample_png = tmp_dir.join("subject.png");
    std::fs::write(&sample_png, b"png").unwrap();

    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = tmp_dir.join("out").to_string_lossy().to_string();
    cfg.ollama.default_url = "http://127.0.0.1:1".to_string();
    for p in &mut cfg.providers.llm {
        p.base_url = "http://127.0.0.1:1".to_string();
    }
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(860.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Vision inspection isolation: prior Gemma4 /describe reply must NOT leak into a fresh
        //    /describe context (preventing cross-model copy/anchoring when switching models).
        app_entity.update(cx, |app, cx| {
            let sid = app.active_session_id.clone();
            let img_str = sample_png.to_string_lossy().to_string();
            let _ = app.store.append_turn_with_kind_and_images(
                &sid,
                "user",
                "/describe",
                "",
                "",
                TurnKind::Chat,
                std::slice::from_ref(&img_str),
            );
            let _ = app.store.append_turn(
                &sid,
                "assistant",
                "SENTINEL_GEMMA4_DESCRIPTION: olive-green polo shirt",
                "",
                "gemma4-12B-heretic:Q8_0",
            );
            let _ = app.store.append_turn_with_kind_and_images(
                &sid,
                "user",
                "/describe",
                "",
                "",
                TurnKind::Chat,
                std::slice::from_ref(&img_str),
            );
            app.turns = app.store.list_turns(&sid).unwrap_or_default();

            let fresh = build_fresh_vision_context_messages(&app.turns, None, "/describe", &[img_str.clone()]);
            assert_eq!(fresh.len(), 1, "Fresh vision inspection must send only the current user turn");
            assert_eq!(fresh[0].role, "user");
            assert_eq!(fresh[0].content, "/describe");
            assert_eq!(fresh[0].images, vec![img_str.clone()]);
            assert!(
                !fresh.iter().any(|m| m.content.contains("SENTINEL_GEMMA4_DESCRIPTION")),
                "Prior model description must never bleed into fresh /describe context"
            );

            // Regular follow-up chat still sees full history including prior descriptions.
            let full = build_llm_context_messages(&app.turns, None);
            assert!(
                full.iter().any(|m| m.content.contains("SENTINEL_GEMMA4_DESCRIPTION")),
                "Normal chat turns must retain full session history"
            );

            // Slash dispatch marks /describe as fresh_vision_context = true.
            app.prompt.vision_images = vec![sample_png.clone()];
            let mut p = "/describe".to_string();
            let prep = app
                .try_dispatch_slash_or_direct(&mut p, true, window, cx)
                .expect("/describe returns SlashPromptPrep");
            assert!(prep.fresh_vision_context);
            assert!(prep.consume_vision_images);
        });
        window.render_frame(cx);

        // 2. Ctrl+L clears both prompt text AND any primed armed_action (/search-picture).
        app_entity.update(cx, |app, cx| {
            app.prime_command_mode(
                "/search-picture",
                &[],
                "Olympic weightlifting".to_string(),
                true,
                window,
                cx,
            );
            assert_eq!(
                app.prompt.armed_action.as_ref().map(|a| a.cmd),
                Some("/search-picture")
            );
        });
        window.render_frame(cx);
        window.press("ctrl-l", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).prompt.armed_action.is_none(),
            "Ctrl+L must disarm any primed command so subsequent plain chat never re-runs it"
        );
        assert!(app_entity.read(cx).prompt.input.read(cx).value().is_empty());

        // 3. Direct context-menu Vision action clears any primed /search-picture command underneath.
        app_entity.update(cx, |app, cx| {
            app.prime_command_mode("/search-picture", &[], String::new(), true, window, cx);
            assert!(app.prompt.armed_action.is_some());
            app.llm.selected_model.clear(); // stop before network while still verifying disarm
            app.run_vision_action_on_image(sample_png.clone(), VisionActionKind::Describe, window, cx);
            assert!(
                app.prompt.armed_action.is_none(),
                "Running a direct context-menu Vision action must disarm any lingering command"
            );
        });
        window.render_frame(cx);

        // 4. Switching / creating a session clears any primed armed_action.
        app_entity.update(cx, |app, cx| {
            app.prime_command_mode("/search-picture", &[], String::new(), true, window, cx);
            assert!(app.prompt.armed_action.is_some());
            app.create_new_session(window, cx);
            assert!(
                app.prompt.armed_action.is_none(),
                "Creating or switching sessions must disarm any primed command"
            );
        });
        window.render_frame(cx);

        // 5. execute_armed_action must not drop a primed command while llm.busy is true.
        app_entity.update(cx, |app, cx| {
            app.prime_command_mode("/search-picture", &[], "snow leopard".to_string(), true, window, cx);
            app.llm.busy = true;
            app.execute_armed_action(window, cx);
            assert_eq!(
                app.prompt.armed_action.as_ref().map(|a| a.cmd),
                Some("/search-picture"),
                "Pressing Ctrl+Enter while LLM is busy must preserve armed_action instead of dropping it"
            );
            app.llm.busy = false;
        });
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn reasoning_effort_picker_persists_per_session_and_hides_when_thinking_off(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-effort-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");

    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = tmp_dir.join("out").to_string_lossy().to_string();
    cfg.ollama.default_url = "http://127.0.0.1:1".to_string();
    for p in &mut cfg.providers.llm {
        p.base_url = "http://127.0.0.1:1".to_string();
    }
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(860.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.llm.selected_model = "muse-glimmer-30b-uncensored:IQ3_S_RCO".to_string();
            app.llm.session_thinking_pref = true;
            app.sync_thinking_to_active_model();
            cx.notify();
        });
        window.render_frame(cx);

        // 1. Effort dropdown is visible beside Thinking switch when Thinking is ON on a thinking model
        assert!(window.find("reasoning-effort-select").visible());
        assert_eq!(app_entity.read(cx).llm.reasoning_effort, ReasoningEffort::Auto);

        // 2. Drive real mouse click + keyboard nav (Down -> Enter) to pick "Low"
        window.click("reasoning-effort-select", cx);
        window.render_frame(cx);
        window.press("down", cx);
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).llm.reasoning_effort, ReasoningEffort::Low);

        let prov = app_entity.read(cx).active_llm_provider();
        assert_eq!(
            app_entity.read(cx).effective_chat_options(&prov).reasoning_effort,
            Some(ReasoningEffort::Low)
        );

        // 3. Per-session persistence: new session defaults to Auto, switching back restores Low
        let first_sid = app_entity.read(cx).active_session_id.clone();
        app_entity.update(cx, |app, cx| app.create_new_session(window, cx));
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).llm.reasoning_effort, ReasoningEffort::Auto);

        app_entity.update(cx, |app, cx| app.select_session(first_sid.clone(), window, cx));
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).llm.reasoning_effort, ReasoningEffort::Low);

        // Also verify SQLite persistence directly
        let persisted = app_entity
            .read(cx)
            .store
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|s| s.id == first_sid)
            .unwrap();
        assert_eq!(persisted.reasoning_effort, ReasoningEffort::Low);

        // 4. Toggling Thinking OFF via real Ctrl+Shift+T hides the Effort picker cleanly
        window.press("ctrl-shift-t", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).llm.thinking_enabled);
        assert!(window.try_find("reasoning-effort-select").is_none());

        // Toggling Thinking back ON shows the Effort picker again with Low preserved
        window.press("ctrl-shift-t", cx);
        window.render_frame(cx);
        assert!(window.find("reasoning-effort-select").visible());
        assert_eq!(app_entity.read(cx).llm.reasoning_effort, ReasoningEffort::Low);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}



