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
        // Pull into non-empty prompt inserts at cursor (e.g. `/comfy ` + Ctrl+Shift+Up)
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("/comfy ".into(), true, window, cx);
        });
        window.render_frame(cx);
        window.press("ctrl-shift-up", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "/comfy Second answer"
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

        // Compact-key query ("ctrl+shift+z") filters to Zen Mode and hides unrelated rows
        app_entity.update(cx, |app, cx| {
            app.overlays.help_search_input.update(cx, |inp, cx| {
                inp.set_value("ctrl+shift+z", window, cx);
            });
        });
        window.render_frame(cx);
        assert!(window.find("help-row-Focus, Zoom & App-0").visible());
        assert!(window.try_find("help-row-Sessions, Search & Timeline-0").is_none());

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
            "Toggle Focus / Zen Mode (or F11)",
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
                .find("help-row-Model Bar, ComfyUI & Modals-11")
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

        // F1 cycles cleanly through all 5 help tabs: Shortcuts -> Vim -> Lexicon -> Guides -> WhatsNew -> Shortcuts
        app_entity.update(cx, |app, cx| app.cycle_help_modal(window, cx));
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::Shortcuts));
        app_entity.update(cx, |app, cx| app.cycle_help_modal(window, cx));
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::Vim));
        app_entity.update(cx, |app, cx| app.cycle_help_modal(window, cx));
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::Lexicon));
        window.render_frame(cx);
        assert!(window.find("help-row-Quick Dictionary & Synonyms  (Alt + L)-0").visible());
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

            // 4. Deep-link execution: jinrai://guide-yank/ loads command into Prompt; jinrai://guide-open/ jumps UI
            app_entity.update(cx, |app, cx| {
                let uri = format!(
                    "jinrai://guide-yank/{}",
                    jinrai_core::encode_guide_uri_component("/undo-edit")
                );
                app.handle_markdown_link_click(&uri, window, cx);
            });
            window.render_frame(cx);
            assert!(
                app_entity
                    .read(cx)
                    .prompt
                    .input
                    .read(cx)
                    .value()
                    .contains("/undo-edit"),
                "expected guide-yank deep link to yank /undo-edit into Prompt"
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
                .find("help-guide-card-playbook-comfy-matrix-compare")
                .visible());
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
            assert!(
                app_entity
                    .read(cx)
                    .prompt
                    .input
                    .read(cx)
                    .value()
                    .contains("/chart bar"),
                "expected Playbook action chip to yank /chart bar into Prompt"
            );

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
            app.toggle_font_modal(cx);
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
            "Toggle Document (Alt+D) • Collage (Alt+Shift+D) • Zen (Ctrl+Shift+Z) • Vim (Alt+Shift+V) • Yank (Ctrl+Shift+Y)",
            true
        ),
        "Toggle Document (⌃⇧D) • Collage (⌘⌥⇧D) • Zen (⌘⌥Z) • Vim (⌃⇧V) • Yank (⌃⇧Y)"
    );
    assert_eq!(
        crate::keybindings::localize_shortcut_hint_for_platform(
            "Toggle Document (Alt+D) • Zen (Ctrl+Shift+Z) • Fix (Ctrl+Space)",
            false
        ),
        "Toggle Document (Alt+D) • Zen (Ctrl+Shift+Z) • Fix (Ctrl+Space)"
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

            // Swap back to LLM bar -> Alt+Shift+N opens Session scope, Esc closes immediately
            #[cfg(target_os = "macos")]
            window.press("cmd-alt-x", cx);
            #[cfg(not(target_os = "macos"))]
            window.press("alt-x", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::Llm);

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

            // 5. `/` opens the trimmed categorized slash menu (34 canonical commands, aliases hidden)
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("/".into(), true, window, cx);
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            assert!(window.find("jinrai-slash-popup").visible());
            assert!(window.find("slash-hit-0").visible());
            {
                let app = app_entity.read(cx);
                assert_eq!(app.prompt.slash_matches.len(), 35);
                assert!(!app.prompt.slash_matches.iter().any(|s| s.cmd == "/unpin"));
                assert!(!app.prompt.slash_matches.iter().any(|s| s.cmd == "/undo-edit"));
            }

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
                },
                OllamaModelInfo {
                    name: "gemma4:latest".to_string(),
                    size_bytes: 0,
                    parameter_size: None,
                    quantization_level: None,
                    is_cloud: false,
                    supports_thinking: None,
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
                position: point(corner_pt.x + px(110.), corner_pt.y + px(95.)),
                pressed_button: Some(MouseButton::Left),
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: point(corner_pt.x + px(110.), corner_pt.y + px(95.)),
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

