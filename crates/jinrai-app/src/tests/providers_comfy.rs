use super::*;

#[gpui_kit::test]
fn phase5_comfy_modal_workflow_persistence_and_online_gates(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_p5_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let wf_dir = tmp_dir.join("comfy-workflows");
    std::fs::create_dir_all(&wf_dir).unwrap();
    let sample_wf = r#"{
        "30": { "inputs": { "aspect_ratio": "1:1 (Square)", "megapixels": 1, "multiple": 32 }, "class_type": "ResolutionSelector" },
        "174": { "inputs": { "seed": 42 }, "class_type": "SeedNode" },
        "18:4": { "inputs": { "text": "test", "clip": ["18:2", 0] }, "class_type": "CLIPTextEncode" },
        "18:6": { "inputs": { "width": ["30", 0], "height": ["30", 1] }, "class_type": "EmptyFlux2LatentImage" },
        "18:7": { "inputs": { "seed": ["174", 0], "steps": 4, "cfg": 1, "sampler_name": "euler", "scheduler": "simple", "positive": ["18:4", 0], "latent_image": ["18:6", 0] }, "class_type": "KSampler" }
    }"#;
    std::fs::write(wf_dir.join("moss-turbo.json"), sample_wf).unwrap();
    std::fs::write(wf_dir.join("moss-quality.json"), sample_wf).unwrap();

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
        .create_session("Art", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    store
        .append_turn(
            &sess.id,
            "assistant",
            "Here is your caption:\n```prompt\nMist rising over pine ridges at dawn\n```",
            "",
            "gemma4:latest",
        )
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            let mut app =
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx);
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Default LLM bar has unified mode switcher on far left & refresh between Provider and Model
        assert!(window.find("jinrai-llm-bar").visible());
        assert!(window.try_find("comfy-bar-select").is_none());
        let mode_btn_b = window.find("model-bar-mode-btn").bounds();
        let prov_b = window.find("provider-select").bounds();
        let refresh_b = window.find("refresh-models").bounds();
        let model_b = window.find("model-select").bounds();
        assert!(
            mode_btn_b.right() <= prov_b.origin.x + px(1.0),
            "Unified bar mode switcher must sit on far left before Provider ({mode_btn_b:?} vs {prov_b:?})"
        );
        assert!(
            prov_b.right() <= refresh_b.origin.x + px(1.0)
                && refresh_b.right() <= model_b.origin.x + px(1.0),
            "Model refresh button must sit between Provider and Model ({prov_b:?} -> {refresh_b:?} -> {model_b:?})"
        );
        let mode_btn_x_before = mode_btn_b.origin.x;
        window.click("model-bar-mode-btn", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-comfy-bar").visible());
        assert!(window.find("comfy-bar-select").visible());
        assert!(window.try_find("comfy-bar-settings-btn").is_none());
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::Comfy);
        let comfy_mode_b = window.find("model-bar-mode-btn").bounds();
        let comfy_srv_b = window.find("comfy-bar-select").bounds();
        let comfy_reload_b = window.find("comfy-bar-reload-btn").bounds();
        let comfy_wf_b = window.find("comfy-wf-select").bounds();
        assert!(
            comfy_srv_b.right() <= comfy_reload_b.origin.x + px(1.0)
                && comfy_reload_b.right() <= comfy_wf_b.origin.x + px(1.0),
            "Workflow refresh button must sit between ComfyUI server and Workflow ({comfy_srv_b:?} -> {comfy_reload_b:?} -> {comfy_wf_b:?})"
        );
        let mode_btn_x_after = comfy_mode_b.origin.x;
        assert!(
            (mode_btn_x_before - mode_btn_x_after).abs() <= px(1.0),
            "Mode flip button must stay pinned at identical x coordinate ({mode_btn_x_before:?} vs {mode_btn_x_after:?})"
        );
        assert_eq!(
            app_entity
                .read(cx)
                .comfy.mp_select
                .read(cx)
                .selected_value()
                .map(|s| s.as_ref()),
            Some("1.0 ✦")
        );
        assert_eq!(
            app_entity
                .read(cx)
                .comfy.steps_select
                .read(cx)
                .selected_value()
                .map(|s| s.as_ref()),
            Some("4 ✦")
        );
        assert_eq!(
            app_entity
                .read(cx)
                .comfy.cfg_select
                .read(cx)
                .selected_value()
                .map(|s| s.as_ref()),
            Some("1.0 ✦")
        );
        assert_eq!(
            app_entity
                .read(cx)
                .picker_display_label(PickerKind::ComfySampler)
                .as_ref(),
            "euler ✦"
        );
        assert_eq!(
            app_entity
                .read(cx)
                .picker_display_label(PickerKind::ComfyAspect)
                .as_ref(),
            "1:1 ✦"
        );

        // Tune Sampler & Aspect Ratio live on the Comfy Bar via real click + keyboard search + Enter
        window.click("comfy-sampler-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::ComfySampler)
        );
        window.input("dpmpp_2m", cx);
    })
    .unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, None);
        assert_eq!(
            app_entity.read(cx).config.comfyui.sampler_name.as_deref(),
            Some("dpmpp_2m")
        );
        assert!(
            app_entity.read(cx).prompt.input.read(cx).value().is_empty(),
            "Typing in Comfy Bar picker must never bleed into Prompt"
        );

        window.click("comfy-ar-select", cx);
        window.render_frame(cx);
        window.input("16:9", cx);
    })
    .unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).picker_display_label(PickerKind::ComfyAspect).as_ref(),
            "16:9"
        );

        // Open ComfyUI Server/Auth modal via Alt+G, verify clean modal separation
        window.press("alt-g", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-comfy-panel").visible());
        app_entity.update(cx, |app, cx| {
            app.comfy.url_input.update(cx, |inp, cx| {
                inp.set_value("http://192.168.1.50:8188", window, cx);
            });
            // Select explicit "1.0MP" (index 3 in ["1.0MP ✦", "0.5MP", "0.75MP", "1.0MP", ...]) and Batch "×2" (index 1)
            app.comfy.mp_select.update(cx, |sel, cx| {
                sel.set_selected_index(Some(IndexPath::new(3)), window, cx);
            });
            app.comfy.batch_select.update(cx, |sel, cx| {
                sel.set_selected_index(Some(IndexPath::new(1)), window, cx);
            });
        });
        window.click("comfy-save-close", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).comfy.modal_open);
        assert_eq!(
            app_entity.read(cx).config.comfyui.url,
            "http://192.168.1.50:8188"
        );
        assert_eq!(app_entity.read(cx).config.comfyui.megapixels, Some(1.0));
        assert_eq!(app_entity.read(cx).config.comfyui.batch_count, 2);

        // 2. Per-workflow saved profiles: switching to moss-quality resets to moss-quality's defaults,
        // and switching back to moss-turbo restores moss-turbo's saved overrides!
        let first_wf = app_entity
            .read(cx)
            .comfy
            .active_workflow
            .clone()
            .expect("initial workflow");
        let other_wf = if first_wf == "moss-quality" {
            "moss-turbo"
        } else {
            "moss-quality"
        };
        app_entity.update(cx, |app, cx| {
            app.prompt.input
                .update(cx, |ed, cx| ed.set_value(format!("/workflow {other_wf}"), window, cx));
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).comfy.active_workflow.as_deref(),
            Some(other_wf)
        );
        assert_eq!(
            app_entity.read(cx).config.comfyui.sampler_name,
            None,
            "Switching to another workflow without saved profile must start at ✦ defaults"
        );
        assert_eq!(app_entity.read(cx).config.comfyui.batch_count, 1);

        // Switch back to first_wf -> saved overrides restore automatically!
        app_entity.update(cx, |app, cx| {
            app.set_session_comfy_workflow(&first_wf, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).config.comfyui.sampler_name.as_deref(),
            Some("dpmpp_2m")
        );
        assert_eq!(app_entity.read(cx).config.comfyui.megapixels, Some(1.0));
        assert_eq!(app_entity.read(cx).config.comfyui.batch_count, 2);

        // Clicking each leading parameter icon resets ONLY that setting to ✦ Auto (no right-side reset button!)
        assert!(window.try_find("comfy-bar-reset-btn").is_none());
        window.click("comfy-ar-auto-btn", cx);
        window.click("comfy-mp-auto-btn", cx);
        window.click("comfy-batch-auto-btn", cx);
        window.click("comfy-sampler-auto-btn", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).config.comfyui.has_any_render_override());
        assert_eq!(
            app_entity.read(cx).comfy.mp_select.read(cx).selected_value().map(|s| s.as_ref()),
            Some("1.0 ✦")
        );
        assert_eq!(
            app_entity.read(cx).comfy.batch_select.read(cx).selected_value().map(|s| s.as_ref()),
            Some("×1")
        );
        assert_eq!(
            app_entity.read(cx).picker_display_label(PickerKind::ComfyAspect).as_ref(),
            "1:1 ✦"
        );
        assert_eq!(
            app_entity.read(cx).picker_display_label(PickerKind::ComfySampler).as_ref(),
            "euler ✦"
        );

        // Cycle Create -> Edit -> Pose -> Inpaint -> Cutout -> Upscale -> back to LLM bar via exact same button!
        for expected in [
            ModelBarMode::ComfyEdit,
            ModelBarMode::ComfyPose,
            ModelBarMode::ComfyInpaint,
            ModelBarMode::ComfyCutout,
            ModelBarMode::ComfyUpscale,
            ModelBarMode::Llm,
        ] {
            window.click("model-bar-mode-btn", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).layout.model_bar_mode, expected);
        }
        assert!(window.find("jinrai-llm-bar").visible());

        // Restore moss-quality active workflow for remaining session persistence assertions below
        app_entity.update(cx, |app, cx| {
            app.prompt.input
                .update(cx, |ed, cx| ed.set_value("/workflow moss-quality", window, cx));
            app.send_prompt(window, cx);
        });
        assert_eq!(
            app_entity.read(cx).comfy.active_workflow.as_deref(),
            Some("moss-quality")
        );
        let persisted = app_entity
            .read(cx)
            .store
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|s| s.name == "Art")
            .unwrap();
        assert_eq!(persisted.comfy_workflow.as_deref(), Some("moss-quality"));

        // 3. Private-by-default gates block /search-web, /search-picture, /create-image, /render when toggles are OFF
        app_entity.update(cx, |app, cx| {
            app.prompt.input
                .update(cx, |ed, cx| ed.set_value("/search-web rust gpui", window, cx));
            app.send_prompt(window, cx);
        });
        assert!(app_entity.read(cx).status_text.contains("Enable Search"));
        assert!(!app_entity.read(cx).llm.busy);

        app_entity.update(cx, |app, cx| {
            app.prompt.input
                .update(cx, |ed, cx| ed.set_value("/search-picture snow leopard", window, cx));
            app.send_prompt(window, cx);
        });
        assert!(app_entity.read(cx).status_text.contains("Enable Search"));
        assert!(!app_entity.read(cx).llm.busy);

        app_entity.update(cx, |app, cx| {
            app.comfy.diffusion_enabled = false;
            app.prompt.input
                .update(cx, |ed, cx| ed.set_value("/render 2mp", window, cx));
            app.send_prompt(window, cx);
        });
        assert!(app_entity.read(cx).status_text.contains("Enable Diffusion"));
        assert!(!app_entity.read(cx).llm.busy);

        // 4. /copy prefers latest ```prompt card
        app_entity.update(cx, |app, cx| {
            app.prompt.input
                .update(cx, |ed, cx| ed.set_value("/copy", window, cx));
            app.send_prompt(window, cx);
        });
        assert!(app_entity.read(cx).status_text.contains("snippet"));
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn edit_entry_reexecutes_comfy_in_place_and_updates_llm_context(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_edit_reexec_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let wf_dir = tmp_dir.join("comfy-workflows");
    std::fs::create_dir_all(&wf_dir).unwrap();
    let sample_wf = r#"{
        "30": { "inputs": { "aspect_ratio": "1:1 (Square)", "megapixels": 1, "multiple": 32 }, "class_type": "ResolutionSelector" },
        "174": { "inputs": { "seed": 42 }, "class_type": "SeedNode" },
        "18:4": { "inputs": { "text": "test", "clip": ["18:2", 0] }, "class_type": "CLIPTextEncode" },
        "18:6": { "inputs": { "width": ["30", 0], "height": ["30", 1] }, "class_type": "EmptyFlux2LatentImage" },
        "18:7": { "inputs": { "seed": ["174", 0], "steps": 4, "cfg": 1, "sampler_name": "euler", "scheduler": "simple", "positive": ["18:4", 0], "latent_image": ["18:6", 0] }, "class_type": "KSampler" }
    }"#;
    std::fs::write(wf_dir.join("moss-turbo.json"), sample_wf).unwrap();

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
        .create_session("MOSS", DEFAULT_OLLAMA_URL, "")
        .unwrap();
    // Entry #1: raw-text ComfyUI render (like migrated MOSS turns)
    let u1 = store
        .append_turn(&sess.id, "user", "Wide shot of a misty cedar lake", "", "")
        .unwrap();
    store
        .append_turn(
            &sess.id,
            "assistant",
            "![old1](file:///tmp/old1.png)",
            "",
            "ComfyUI (moss-turbo)",
        )
        .unwrap();
    // Entry #2: /create-image direct command
    let u2 = store
        .append_turn(&sess.id, "user", "/create-image\nRed maple leaves in rain", "", "")
        .unwrap();
    store
        .append_turn(
            &sess.id,
            "assistant",
            "![old2](file:///tmp/old2.png)",
            "",
            "ComfyUI (moss-turbo)",
        )
        .unwrap();
    // Entry #3: trailing turn to verify in-place updates never touch later turns
    store
        .append_turn(&sess.id, "user", "Later chat prompt", "", "")
        .unwrap();
    store
        .append_turn(&sess.id, "assistant", "Later chat reply", "", "gemma4:latest")
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            let mut app =
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx);
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.config.comfyui.url = "http://127.0.0.1:1".into(); // unreachable fast-fail
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Edit Entry #1 (raw-text ComfyUI entry): recognized as ComfyUI, blocked when Diffusion is OFF
        app_entity.update(cx, |app, cx| {
            app.comfy.diffusion_enabled = false;
            app.start_edit_turn_by_id(&u1.id, window, cx);
        });
        assert!(app_entity.read(cx).status_text.contains("ComfyUI Entry #1"));
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("Wide shot of a golden autumn lake".into(), true, window, cx);
            app.send_prompt(window, cx);
        });
        // Must NOT route to Ollama — Diffusion gate triggers and preserves editing_turn!
        assert!(app_entity.read(cx).status_text.contains("Enable Diffusion"));
        assert!(app_entity.read(cx).prompt.editing_turn.is_some());
        assert_eq!(app_entity.read(cx).turns.len(), 6);

        // 2. Enable Diffusion & re-run Entry #1 with Ctrl+Enter (send_prompt) even with empty Ollama model!
        app_entity.update(cx, |app, cx| {
            app.comfy.diffusion_enabled = true;
            app.send_prompt(window, cx);
        });
        // User turn #1 updated IN PLACE (still 6 turns, no duplicate appended!), routed straight to ComfyUI
        assert!(app_entity.read(cx).prompt.editing_turn.is_none());
        assert_eq!(app_entity.read(cx).turns.len(), 6);
        assert_eq!(
            app_entity.read(cx).turns[0].content,
            "Wide shot of a golden autumn lake"
        );
        assert!(app_entity.read(cx).status_text.contains("ComfyUI"));
        assert_eq!(app_entity.read(cx).turns[4].content, "Later chat prompt");

        // Cancel busy state from unreachable test ComfyUI port so we can test Entry #2 (/create-image)
        app_entity.update(cx, |app, cx| {
            app.stop_generation(cx);
            app.llm.busy = false;
        });

        // 3. Edit Entry #2 (/create-image\n...) enters command mode (`/create-image` docked header
        //    + clean plain-text body in Prompt); editing body & pressing Ctrl+Enter updates Entry #2
        //    IN PLACE & routes to ComfyUI!
        app_entity.update(cx, |app, cx| {
            app.start_edit_turn_by_id(&u2.id, window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-armed-function-bar").visible());
        assert_eq!(
            app_entity
                .read(cx)
                .prompt
                .armed_action
                .as_ref()
                .map(|a| a.cmd),
            Some("/create-image")
        );
        assert!(
            !app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .value()
                .starts_with('/'),
            "Editing a /create-image turn must put clean plain-text body in Prompt, not raw /create-image"
        );
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end(
                "Crimson maple leaves on wet stone".into(),
                true,
                window,
                cx,
            );
            app.send_prompt(window, cx);
        });
        assert!(app_entity.read(cx).prompt.editing_turn.is_none());
        assert!(app_entity.read(cx).prompt.armed_action.is_none());
        assert_eq!(app_entity.read(cx).turns.len(), 6);
        assert_eq!(
            app_entity.read(cx).turns[2].content,
            "/create-image\nCrimson maple leaves on wet stone"
        );
        assert!(app_entity.read(cx).status_text.contains("ComfyUI"));

        // Verify in-place replacement of ComfyUI assistant turn preserves Entry #1 and Entry #3 intact
        app_entity.update(cx, |app, _cx| {
            let sid = app.active_session_id.clone();
            app.store
                .replace_assistant_reply_for_user_turn(
                    &sid,
                    &u2.id,
                    "![new2](file:///tmp/new2.png)",
                    "",
                    "ComfyUI (moss-turbo)",
                )
                .unwrap();
            app.turns = app.store.list_turns(&sid).unwrap();
        });
        assert_eq!(app_entity.read(cx).turns.len(), 6);
        assert_eq!(app_entity.read(cx).turns[1].content, "![old1](file:///tmp/old1.png)");
        assert_eq!(app_entity.read(cx).turns[3].content, "![new2](file:///tmp/new2.png)");
        assert_eq!(app_entity.read(cx).turns[5].content, "Later chat reply");

        // 4. ComfyUI image turns (and their /comfy prompts) stay in session history & Deck
        //    but are strictly EXCLUDED from LLM context (`build_llm_context_messages`)!
        let ctx_msgs = build_llm_context_messages(&app_entity.read(cx).turns, None);
        assert_eq!(
            ctx_msgs.len(),
            2,
            "ComfyUI turns must be excluded from LLM context; got: {ctx_msgs:?}"
        );
        assert_eq!(ctx_msgs[0].content, "Later chat prompt");
        assert_eq!(ctx_msgs[1].content, "Later chat reply");

        // 5. Standalone / orphaned ComfyUI image turns have a [✕ Delete] link and delete cleanly!
        let orphan_id = app_entity.update(cx, |app, _cx| {
            let sid = app.active_session_id.clone();
            let orphan = app
                .store
                .append_turn_with_kind(
                    &sid,
                    "assistant",
                    "![orphan](file:///tmp/orphan.png)",
                    "",
                    "ComfyUI (moss-turbo)",
                    TurnKind::ComfyRender,
                )
                .unwrap();
            let oid = orphan.id.clone();
            app.turns.push(orphan);
            oid
        });
        let md_orphan = app_entity.read(cx).build_transcript_markdown();
        assert!(md_orphan.contains(&format!("jinrai://delete-turn/{orphan_id}")));
        app_entity.update(cx, |app, cx| {
            app.stop_generation(cx);
            app.llm.busy = false;
            app.request_delete_entry_by_id(&orphan_id, cx);
            assert!(app.overlays.pending_delete_turn.is_some());
            app.confirm_delete_entry(window, cx);
        });
        assert!(
            app_entity
                .read(cx)
                .turns
                .iter()
                .all(|t| t.id != orphan_id),
            "standalone ComfyUI image turn must be deletable"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn session_assets_predict_and_natural_asset_update_commands(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!("jinrai_assets_pred_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    std::fs::write(ws_dir.join("roadmap.md"), "# Old Title\nBody").unwrap();
    std::fs::write(ws_dir.join("notes.md"), "# Notes\nDetails").unwrap();

    let wf_dir = tmp_dir.join("comfy-workflows");
    std::fs::create_dir_all(&wf_dir).unwrap();
    let sample_wf = r#"{
        "30": { "inputs": { "aspect_ratio": "1:1 (Square)", "megapixels": 1, "multiple": 32 }, "class_type": "ResolutionSelector" },
        "174": { "inputs": { "seed": 42 }, "class_type": "SeedNode" },
        "18:4": { "inputs": { "text": "test", "clip": ["18:2", 0] }, "class_type": "CLIPTextEncode" },
        "18:6": { "inputs": { "width": ["30", 0], "height": ["30", 1] }, "class_type": "EmptyFlux2LatentImage" },
        "18:7": { "inputs": { "seed": ["174", 0], "steps": 4, "cfg": 1, "sampler_name": "euler", "scheduler": "simple", "positive": ["18:4", 0], "latent_image": ["18:6", 0] }, "class_type": "KSampler" }
    }"#;
    std::fs::write(wf_dir.join("moss-turbo.json"), sample_wf).unwrap();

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
        .create_session("MOSS", DEFAULT_OLLAMA_URL, "")
        .unwrap();
    store
        .append_turn(&sess.id, "user", "A quiet pine forest", "", "")
        .unwrap();
    store
        .append_turn(
            &sess.id,
            "assistant",
            "[![moss-turbo](file:///tmp/moss-turbo_20261217_091533_01.png)](file:///tmp/moss-turbo_20261217_091533_01.png)",
            "",
            "ComfyUI (moss-turbo)",
        )
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            let mut app =
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx);
            app.workspace.dir = Some(ws_dir.clone());
            app.layout.doc_col_open = true;
            app.comfy.diffusion_enabled = true;
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.refresh_workspace_files();
            app.refresh_predictive_sources();
            app.config.comfyui.url = "http://127.0.0.1:1".into();
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Trailing whitespace + Ctrl+Space stays strictly autocomplete (never opens Command
        //    Palette), while mid-word "Update the title in ro" + Ctrl+Space lists workspace docs
        //    and Right completes roadmap.md!
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("Update the title in ".into(), true, window, cx);
            app.open_floating_completions(window, cx);
        });
        assert!(!app_entity.read(cx).prompt.command_palette_open);
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("Update the title in ro".into(), true, window, cx);
            app.open_floating_completions(window, cx);
        });
        assert!(app_entity.read(cx).prompt.predictive_popup_open);
        assert!(
            app_entity
                .read(cx)
                .prompt.predictive_items
                .iter()
                .any(|i| i.source == SuggestionSource::WorkspaceDoc && i.label == "roadmap.md")
        );
        app_entity.update(cx, |app, cx| {
            app.prompt.predictive_popup_open = false;
            app.set_prompt_text_at_end("Update the title in road".into(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("right", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Update the title in roadmap.md"
        );
        // Named workspace file detection + write intent works cleanly for "Update the title in roadmap.md to new title."
        assert_eq!(
            find_mentioned_workspace_file(
                "Update the title in roadmap.md to new title.",
                &app_entity.read(cx).workspace.files
            )
            .as_deref(),
            Some("roadmap.md")
        );
        assert!(detect_workspace_write_intent(
            "Update the title in roadmap.md to new title.",
            true,
            Some("notes.md")
        ));

        // 2. Trailing space + Ctrl+Space stays strictly autocomplete, while "Update the prompt for mo"
        //    lists session images from turns and typing "moss" + Right completes the filename!
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("Update the prompt for ".into(), true, window, cx);
            app.open_floating_completions(window, cx);
        });
        assert!(!app_entity.read(cx).prompt.command_palette_open);
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("Update the prompt for mo".into(), true, window, cx);
            app.open_floating_completions(window, cx);
        });
        assert!(app_entity.read(cx).prompt.predictive_popup_open);
        assert!(app_entity.read(cx).prompt.predictive_items.iter().any(|i| {
            i.source == SuggestionSource::ComfyImage
                && i.label == "moss-turbo_20261217_091533_01.png"
        }));
        app_entity.update(cx, |app, cx| {
            app.prompt.predictive_popup_open = false;
            app.set_prompt_text_at_end("Update the prompt for moss".into(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("right", cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Update the prompt for moss-turbo_20261217_091533_01.png"
        );

        // 3. Submitting "Update the prompt for <image_name> to tree in the clouds." updates that turn IN PLACE & calls ComfyUI!
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end(
                "Update the prompt for moss-turbo_20261217_091533_01.png to tree in the clouds."
                    .into(),
                true,
                window,
                cx,
            );
            app.send_prompt(window, cx);
        });
        assert_eq!(app_entity.read(cx).turns.len(), 2);
        assert_eq!(app_entity.read(cx).turns[0].content, "tree in the clouds.");
        assert!(app_entity.read(cx).status_text.contains("ComfyUI"));
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn phase16_global_online_privacy_warning_providers_modal_and_search_independence(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gpui-phase16-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let db_path = tmp_dir.join("jinrai-test.db");
    let cfg_path = tmp_dir.join("config.toml");
    let secrets_path = tmp_dir.join("secrets.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let _s1 = store
        .create_session("Phase16", DEFAULT_OLLAMA_URL, "gemma4:latest")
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
        window.render_frame(cx);

        // 1. Default: Global Online is OFF (Local-Only), and per-session Search is independent!
        assert!(!app_entity.read(cx).config.providers.global_online);
        assert!(window.find("global-online-switch").visible());
        assert!(window.find("providers-btn").visible());
        assert!(window.find("model-bar-mode-btn").visible());
        assert!(window.try_find("comfy-bar-select").is_none());
        // Local Ollama shows Ollama-specific controls (Preload, Ctx, Rep)
        assert!(window.find("preload-model").visible());
        assert!(window.find("ctx-auto-btn").visible());
        assert!(window.find("rep-auto-btn").visible());

        // Toggling per-session Search (Ctrl+Shift+W) works while Global Online remains OFF!
        window.press("ctrl-shift-w", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).llm.online_enabled);
        assert!(!app_entity.read(cx).config.providers.global_online);
        assert!(app_entity.read(cx).status_text.contains("Search ON"));

        // 2. Open Unified Providers modal (Alt+A -> LLM tab), pick OpenAI from searchable Preset dropdown & save key to 0600 secrets.toml!
        window.press("alt-a", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-comfy-panel").visible());
        assert_eq!(app_entity.read(cx).llm.providers_modal_tab, ProvidersModalTab::Llm);
        assert!(window.find("provider-profile-select").visible());
        assert!(window.find("provider-protocol-select").visible());
        window.click("provider-add-preset-select", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input.update(cx, |inp, cx| {
                inp.set_value("OpenAI (api".to_string(), window, cx);
            });
            app.recompute_picker_matches(cx);
        });
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).llm.provider_edit_id, "openai");
        assert!(window.find("provider-console-key-btn").visible());
        app_entity.update(cx, |app, cx| {
            app.llm.provider_key_input.update(cx, |inp, cx| {
                inp.set_value("sk-phase16-secret".to_string(), window, cx);
            });
            app.save_current_provider_edit(cx);
        });
        window.render_frame(cx);

        // Add OpenRouter from Preset dropdown -> verify native Browser Sign-In button is visible & gated behind Global Online!
        window.click("provider-add-preset-select", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input.update(cx, |inp, cx| {
                inp.set_value("OpenRouter".to_string(), window, cx);
            });
            app.recompute_picker_matches(cx);
        });
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).llm.provider_edit_id, "openrouter");
        assert!(window.find("provider-browser-signin-btn").visible());
        window.click("provider-browser-signin-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).llm.provider_test_status.contains("Global Online is OFF"));

        // Verify API key is stored in secrets.toml (0600) and NEVER leaked into config.toml!
        let cfg_raw = std::fs::read_to_string(&cfg_path).unwrap();
        assert!(!cfg_raw.contains("sk-phase16-secret"));
        let sec_raw = std::fs::read_to_string(&secrets_path).unwrap();
        assert!(sec_raw.contains("sk-phase16-secret"));

        // Switching to external OpenAI while Global Online is OFF is blocked!
        app_entity.update(cx, |app, cx| {
            app.switch_active_session_provider("openai", cx);
        });
        window.render_frame(cx);
        assert_ne!(app_entity.read(cx).llm.active_provider_id, "openai");
        assert!(app_entity.read(cx).status_text.contains("Global Online is OFF"));

        // Switch to ComfyUI tab inside the same unified modal -> add a Remote preset via dropdown WITHOUT losing local ComfyUI setup!
        window.click("providers-tab-comfy", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).llm.providers_modal_tab,
            ProvidersModalTab::ComfyUi
        );
        assert!(window.find("comfy-profile-select").visible());
        assert!(window.find("comfy-add-preset-select").visible());
        let orig_local_comfy_url = app_entity.read(cx).config.comfyui.url.clone();
        window.click("comfy-add-preset-select", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input.update(cx, |inp, cx| {
                inp.set_value("Remote HTTPS + Bearer".to_string(), window, cx);
            });
            app.recompute_picker_matches(cx);
        });
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).comfy.edit_id, "comfy-remote");
        assert_eq!(
            app_entity.read(cx).config.comfyui.auth_mode,
            ComfyAuthMode::Bearer
        );
        // Switch back to Local ComfyUI via Server dropdown -> local setup is 100% preserved!
        window.click("comfy-profile-select", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input.update(cx, |inp, cx| {
                inp.set_value("ComfyUI (Local)".to_string(), window, cx);
            });
            app.recompute_picker_matches(cx);
        });
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).comfy.edit_id, "comfy-local");
        assert_eq!(app_entity.read(cx).config.comfyui.url, orig_local_comfy_url);
        assert_eq!(
            app_entity.read(cx).config.comfyui.auth_mode,
            ComfyAuthMode::None
        );
        window.click("comfy-save-close", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).comfy.modal_open);

        // 3. Clicking the Global Online label OR switch opens Privacy Confirmation modal; Esc stays Local; Confirm unlocks & persists!
        window.click("global-online-label", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.global_online_confirm_open);
        assert!(window.find("jinrai-global-online-modal").visible());

        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).overlays.global_online_confirm_open);
        assert!(!app_entity.read(cx).config.providers.global_online);

        window.click("global-online-switch", cx);
        window.render_frame(cx);
        window.click("global-online-confirm", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).config.providers.global_online);
        let reloaded_cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        assert!(reloaded_cfg.providers.global_online);

        // Now switching to external OpenAI succeeds, and hides Ollama-only controls (Preload/Ctx/Rep) while keeping Temp!
        app_entity.update(cx, |app, cx| {
            app.switch_active_session_provider("openai", cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).llm.active_provider_id, "openai");
        assert!(window.try_find("preload-model").is_none());
        assert!(window.try_find("ctx-auto-btn").is_none());
        assert!(window.try_find("rep-auto-btn").is_none());
        assert!(window.find("temp-auto-btn").visible());

        // Toggling Global Online switch OFF locks immediately without modal friction & keeps session Search independent!
        window.click("global-online-switch", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).config.providers.global_online);
        assert!(app_entity.read(cx).llm.online_enabled);
        assert!(window.try_find("provider-locked-badge").is_none());
        assert!(window.find("provider-select-online-icon").visible());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn phase16b_output_normalization_prompt_card_links_and_validator_repair(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gpui-phase16b-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    std::fs::write(
        ws_dir.join("config.json"),
        "{\n  \"server\": {\n    \"timeout\": 15\n  }\n}\n",
    )
    .unwrap();

    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.providers.global_online = true;
    cfg.providers.normalize(&cfg.ollama.default_url);
    cfg.providers.llm.push(LlmProviderConfig::preset_openai());
    cfg.providers.llm.push(LlmProviderConfig::preset_gemini());
    cfg.save(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let _s1 = store
        .create_session("Phase16B", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();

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
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
            app.open_workspace_doc("config.json", Some(window), cx);
        });
        window.render_frame(cx);

        // 1. Pre-SQLite normalization + Prompt Card inline action links + Pull/Copy dispatch
        let messy_reply = "<think>Check lighting</think>\nHere is the refined image prompt:\n````jinrai-prompt\n**Prompt:**\n- **Subject:** \"A lone lantern-lit tea house on a misty cliff\"\n- **Lighting:** warm golden glow at twilight\n````";
        let norm = normalize_assistant_output(messy_reply, "");
        assert_eq!(norm.thinking, "Check lighting");
        assert!(norm.content.contains("````prompt\n"));

        let card_turn_id = app_entity.update(cx, |app, cx| {
            let sid = app.active_session_id.clone();
            let turn = app
                .store
                .append_turn_with_kind(
                    &sid,
                    "assistant",
                    &norm.content,
                    &norm.thinking,
                    "gemini-2.5-flash",
                    TurnKind::DrawPrompt,
                )
                .unwrap();
            let tid = turn.id.clone();
            app.turns.push(turn);
            app.sync_results_views(Some(window), cx);
            tid
        });

        let md = app_entity.read(cx).build_transcript_markdown();
        assert!(md.contains(&format!("jinrai://render-card/{card_turn_id}")));
        assert!(md.contains(&format!("jinrai://pull-card/{card_turn_id}")));
        assert!(md.contains(&format!("jinrai://copy-card/{card_turn_id}")));

        // Clicking Pull Card puts the cleaned single-paragraph caption into Prompt
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click(
                &format!("jinrai://pull-card/{card_turn_id}"),
                window,
                cx,
            );
        });
        let pulled = app_entity
            .read(cx)
            .prompt.input
            .read(cx)
            .value()
            .to_string();
        assert!(pulled.contains("A lone lantern-lit tea house on a misty cliff"));
        assert!(pulled.contains("warm golden glow at twilight"));
        assert!(!pulled.contains("**Subject:**"));

        // 2. Local validator failure on an External provider surfaces [↻ Retry Repair] without auto-spending
        let bad_turn_id = app_entity.update(cx, |app, cx| {
            app.switch_active_session_provider("openai", cx);
            assert_eq!(app.llm.active_provider_id, "openai");
            let sid = app.active_session_id.clone();
            let bad_reply = "```jinrai-splice path=\"config.json\" target=\"server.timeout\"\n{invalid json\n```";
            let turn = app
                .store
                .append_turn(&sid, "assistant", bad_reply, "", "gpt-4.1")
                .unwrap();
            let tid = turn.id.clone();
            app.turns.push(turn);

            let splices = extract_structured_splices(bad_reply, Some("config.json"));
            let repair = app
                .propose_or_apply_structured_splices(splices, cx)
                .expect("invalid JSON splice should produce a PendingValidatorRepair");
            assert_eq!(repair.rel_path, "config.json");
            assert_eq!(repair.target.as_deref(), Some("server.timeout"));
            assert_eq!(repair.kind, ValidatorRepairKind::StructuredSplice);

            app.handle_turn_validator_repair(repair, Some(tid.clone()), cx);
            assert!(!app.llm.busy, "External provider must never auto-retry");
            assert!(app.results.pending_validator_repairs.contains_key(&tid));
            tid
        });

        let md_after = app_entity.read(cx).build_transcript_markdown();
        assert!(md_after.contains(&format!("jinrai://retry-repair/{bad_turn_id}")));
        assert!(md_after.contains("Validation error (`jinrai-splice` → `config.json`)"));

        // 3. Switching providers inside a session remembers each provider's last selected model
        //    and stays independent across different sessions!
        app_entity.update(cx, |app, cx| {
            // Currently on `openai` in session 1: pick gpt-4.1-mini
            app.llm.selected_model = "gpt-4.1-mini".to_string();
            app.persist_active_session_model();

            // Switch to local Ollama -> restores initial `gemma4:latest`!
            app.switch_active_session_provider(DEFAULT_LOCAL_PROVIDER_ID, cx);
            assert_eq!(app.llm.selected_model, "gemma4:latest");

            // Pick a different Ollama model, switch to Gemini, pick a Gemini model
            app.llm.selected_model = "qwen3:32b".to_string();
            app.persist_active_session_model();
            app.switch_active_session_provider("gemini", cx);
            assert_eq!(app.llm.selected_model, "");
            app.llm.selected_model = "gemini-2.5-pro".to_string();
            app.persist_active_session_model();

            // Round-trip back through OpenAI -> Ollama -> Gemini: every provider recalls its model!
            app.switch_active_session_provider("openai", cx);
            assert_eq!(app.llm.selected_model, "gpt-4.1-mini");
            app.switch_active_session_provider(DEFAULT_LOCAL_PROVIDER_ID, cx);
            assert_eq!(app.llm.selected_model, "qwen3:32b");
            app.switch_active_session_provider("gemini", cx);
            assert_eq!(app.llm.selected_model, "gemini-2.5-pro");

            // Create a second session and pick a different Gemini model; switching back to session 1
            // preserves session 1's per-provider selections independently!
            let s1_id = app.active_session_id.clone();
            app.create_new_session(window, cx);
            app.llm.selected_model = "gemini-2.5-flash".to_string();
            app.persist_active_session_model();
            app.switch_active_session_provider("openai", cx);
            assert_eq!(
                app.llm.selected_model, "",
                "Session 2 must not inherit Session 1's openai model"
            );
            app.select_session(s1_id, window, cx);
            assert_eq!(app.llm.active_provider_id, "gemini");
            assert_eq!(app.llm.selected_model, "gemini-2.5-pro");
            app.switch_active_session_provider("openai", cx);
            assert_eq!(app.llm.selected_model, "gpt-4.1-mini");

            // 4. Failed calls show an "unavailable" note in Results with [↻ Retry] while
            //    consuming ZERO LLM context tokens on subsequent turns!
            let sid = app.active_session_id.clone();
            let u_ok = app
                .store
                .append_turn(&sid, "user", "Healthy question", "", "")
                .unwrap();
            let a_ok = app
                .store
                .append_turn(&sid, "assistant", "Healthy answer", "", "gpt-4.1-mini")
                .unwrap();
            let u_fail = app
                .store
                .append_turn(&sid, "user", "Prompt that errored out", "", "")
                .unwrap();
            let e_fail = app
                .store
                .append_turn(
                    &sid,
                    "error",
                    "Provider unavailable (HTTP 503)",
                    "",
                    "gpt-4.1-mini",
                )
                .unwrap();
            let u_next = app
                .store
                .append_turn(&sid, "user", "Follow-up question", "", "")
                .unwrap();
            app.turns.extend([u_ok, a_ok, u_fail.clone(), e_fail.clone(), u_next]);

            let ctx_msgs = build_llm_context_messages(&app.turns, None);
            assert!(ctx_msgs.iter().any(|m| m.content == "Healthy question"));
            assert!(ctx_msgs.iter().any(|m| m.content == "Healthy answer"));
            assert!(ctx_msgs.iter().any(|m| m.content == "Follow-up question"));
            assert!(
                !ctx_msgs
                    .iter()
                    .any(|m| m.content == "Prompt that errored out"
                        || m.content.contains("Provider unavailable")),
                "Failed prompt and error note must never consume LLM context tokens"
            );

            // Retrying the failed turn explicitly includes it as the target prompt
            let retry_msgs = build_llm_context_messages(&app.turns, Some(&u_fail.id));
            assert_eq!(
                retry_msgs.last().map(|m| m.content.as_str()),
                Some("Prompt that errored out")
            );

            let md_err = app.build_transcript_markdown();
            assert!(md_err.contains("Provider timed out or temporarily overloaded"));
            assert!(md_err.contains("not included in context"));
            assert!(md_err.contains(&format!("jinrai://retry-turn/{}", u_fail.id)));
            assert!(md_err.contains(&format!("jinrai://retry-local/{}", u_fail.id)));
            assert!(md_err.contains(&format!("jinrai://dismiss-err/{}", u_fail.id)));
            assert!(md_err.contains(&format!("jinrai://toggle-err-details/{}", e_fail.id)));
            assert!(
                !md_err.contains("`Provider unavailable (HTTP 503)`"),
                "Raw details must stay collapsed until clicked"
            );

            // Toggle technical details ON -> raw error payload becomes visible
            app.handle_markdown_link_click(
                &format!("jinrai://toggle-err-details/{}", e_fail.id),
                window,
                cx,
            );
            let md_err_expanded = app.build_transcript_markdown();
            assert!(md_err_expanded.contains("Provider unavailable (HTTP 503)"));

            // ComfyUI OOM error card surfaces [↻ Retry Render] + [↻ Retry at 1mp] + [✕ Dismiss]
            let u_comfy = app
                .store
                .append_turn(&sid, "user", "/create-image\ndramatic volcano", "", "")
                .unwrap();
            let e_comfy = app
                .store
                .append_turn(
                    &sid,
                    "error",
                    "ComfyUI node 14 (KSampler): CUDA out of memory",
                    "",
                    "ComfyUI (moss-quality)",
                )
                .unwrap();
            app.turns.extend([u_comfy.clone(), e_comfy]);
            let md_comfy = app.build_transcript_markdown();
            assert!(md_comfy.contains("ComfyUI ran out of GPU VRAM"));
            assert!(md_comfy.contains(&format!("jinrai://retry-comfy-1mp/{}", u_comfy.id)));
            assert!(md_comfy.contains(&format!("jinrai://dismiss-err/{}", u_comfy.id)));

            // Clicking Dismiss removes BOTH the failed ComfyUI prompt and its error card in 1 click
            app.handle_markdown_link_click(
                &format!("jinrai://dismiss-err/{}", u_comfy.id),
                window,
                cx,
            );
            assert!(!app.turns.iter().any(|t| t.id == u_comfy.id));

            // 5. Monotonic Option A build version is non-zero and formatted `jinrai-v0.<phase>.<build>-<date>`
            let ver = env!("JINRAI_BUILD_VERSION");
            let pkg_parts: Vec<&str> = env!("CARGO_PKG_VERSION").split('.').collect();
            let expected_prefix = format!("jinrai-v{}.{}.", pkg_parts[0], pkg_parts[1]);
            assert!(
                ver.starts_with(&expected_prefix),
                "expected version starting with {expected_prefix}, got: {ver}"
            );
            assert!(!ver.contains(".0-"), "monotonic build number must never be 0: {ver}");
        });
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase18_model_profiles_stream_guard_fork_and_compacting_note(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-phase18-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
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
    let window_handle = cx.open_window(size(px(1200.), px(680.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.run_until_parked();
    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // 1. Per-Model Sampling Profiles (Option 1A): switching models isolates params and recalls saved profiles
        app_entity.update(cx, |app, cx| {
            app.llm.selected_model = "qwen3:32b".to_string();
            app.persist_active_session_model();
            app.llm.ctx_override = Some(32768);
            app.llm.temp_override = Some(0.6);
            app.llm.repeat_penalty = Some(1.15);
            app.persist_model_params();

            // Switch to Gemma 4 via Model picker -> must NOT leak qwen3's repeat_penalty = 1.15!
            app.confirm_picker_item(
                PickerKind::Model,
                SharedString::from("gemma4-26b-a4b:IQ4_XS"),
                window,
                cx,
            );
            assert_eq!(app.llm.selected_model, "gemma4-26b-a4b:IQ4_XS");
            assert_eq!(app.llm.ctx_override, None);
            assert_eq!(app.llm.temp_override, None);
            assert_eq!(app.llm.repeat_penalty, None);
            // Auto (✦) on Gemma 4 MUST send Temp 1.0 & Rep 1.0 (never Ollama's 1.1 default!)
            let ollama_prov = app.active_llm_provider();
            let auto_opts = app.effective_chat_options(&ollama_prov);
            assert_eq!(auto_opts.temperature, Some(1.0));
            assert_eq!(auto_opts.repeat_penalty, Some(1.0));

            // Save Gemma 4's explicit profile (Ctx 16384, Temp 1.0, Rep 1.0), then round-trip
            // across models AND across a brand-new session to confirm per-model (not per-session) memory!
            app.llm.ctx_override = Some(16384);
            app.llm.temp_override = Some(1.0);
            app.llm.repeat_penalty = Some(1.0);
            app.persist_model_params();

            app.confirm_picker_item(
                PickerKind::Model,
                SharedString::from("qwen3:32b"),
                window,
                cx,
            );
            assert_eq!(app.llm.ctx_override, Some(32768));
            assert_eq!(app.llm.temp_override, Some(0.6));
            assert_eq!(app.llm.repeat_penalty, Some(1.15));

            app.confirm_picker_item(
                PickerKind::Model,
                SharedString::from("gemma4-26b-a4b:IQ4_XS"),
                window,
                cx,
            );
            assert_eq!(app.llm.ctx_override, Some(16384));
            assert_eq!(app.llm.temp_override, Some(1.0));
            assert_eq!(app.llm.repeat_penalty, Some(1.0));

            // Switching to another session that also uses Gemma 4 must keep Gemma 4's saved profile!
            let orig_sid = app.active_session_id.clone();
            let other_sess = app
                .store
                .create_session("Other Gemma Session", DEFAULT_OLLAMA_URL, "gemma4-26b-a4b:IQ4_XS")
                .unwrap();
            app.reload_sessions_sorted();
            app.select_session(other_sess.id.clone(), window, cx);
            assert_eq!(app.llm.ctx_override, Some(16384));
            assert_eq!(app.llm.temp_override, Some(1.0));
            assert_eq!(app.llm.repeat_penalty, Some(1.0));
            // Switch back to original session
            app.select_session(orig_sid, window, cx);
            assert_eq!(app.llm.ctx_override, Some(16384));
            assert_eq!(app.llm.temp_override, Some(1.0));
            assert_eq!(app.llm.repeat_penalty, Some(1.0));

            // 2. StreamGuard zero-context recovery card (Option 2A) + 1-click actions
            let sid = app.active_session_id.clone();
            let u1 = app
                .store
                .append_turn(&sid, "user", "Tropical frog concept", "", "")
                .unwrap();
            let a1 = app
                .store
                .append_turn(
                    &sid,
                    "assistant",
                    "Great starting concept.",
                    "",
                    "gemma4-26b-a4b:IQ4_XS",
                )
                .unwrap();
            let u2 = app
                .store
                .append_turn(&sid, "user", "Try a wilder paint job", "", "")
                .unwrap();
            let guard_err = GuardTripReason::RepetitionLoop {
                in_thinking: true,
                sample: "Final".to_string(),
            }
            .to_error_string();
            let e2 = app
                .store
                .append_turn(&sid, "error", &guard_err, "", "gemma4-26b-a4b:IQ4_XS")
                .unwrap();
            app.turns.extend([u1.clone(), a1.clone(), u2.clone(), e2]);

            let md = app.build_transcript_markdown();
            assert!(md.contains("Stopped runaway repetition loop"));
            assert!(md.contains(&format!("jinrai://retry-no-think/{}", u2.id)));
            assert!(md.contains(&format!("jinrai://retry-rep-1/{}", u2.id)));
            assert!(md.contains(&format!("jinrai://dismiss-err/{}", u2.id)));
            assert!(md.contains(&format!("jinrai://fork-turn/{}", a1.id)));
            assert!(
                !md.contains(&format!("jinrai://fork-turn/{}", u1.id)),
                "Option 3A: Fork link must appear on assistant replies, not user prompts"
            );

            // Context excludes the StreamGuard-stopped prompt/error pair completely
            let ctx_msgs = build_llm_context_messages(&app.turns, None);
            assert_eq!(ctx_msgs.len(), 2);
            assert_eq!(ctx_msgs[0].content, "Tropical frog concept");
            assert_eq!(ctx_msgs[1].content, "Great starting concept.");

            // 3. Clicking [⑂ Fork] on assistant turn a1 opens confirmation modal; Cancel preserves
            //    original session untouched, Confirm creates a clean branch up through a1!
            let orig_sid = app.active_session_id.clone();
            app.handle_markdown_link_click(&format!("jinrai://fork-turn/{}", a1.id), window, cx);
            assert_eq!(
                app.active_session_id, orig_sid,
                "Fork must wait for explicit confirmation before switching sessions"
            );
            assert!(app.overlays.pending_fork_turn.is_some());
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-fork-turn-panel").visible());
        window.click("fork-turn-cancel", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-fork-turn-panel").is_none());
        let (orig_sid, a1_id) = {
            let a = app_entity.read(cx);
            (a.active_session_id.clone(), a.turns[1].id.clone())
        };
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click(&format!("jinrai://fork-turn/{a1_id}"), window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-fork-turn-panel").visible());
        window.click("fork-turn-confirm", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, _cx| {
            assert_ne!(app.active_session_id, orig_sid);
            assert!(app.active_session_name().contains("(branch)"));
            assert_eq!(app.turns.len(), 2);
            assert_eq!(app.turns[0].content, "Tropical frog concept");
            assert_eq!(app.turns[1].content, "Great starting concept.");
            // Original session still has all 4 turns untouched
            assert_eq!(app.store.list_turns(&orig_sid).unwrap().len(), 4);
        });

        // 4. Subtle Compacting… note appears next to ctx bar only while compacting
        window.render_frame(cx);
        assert!(window.try_find("jinrai-compacting-note").is_none());
        app_entity.update(cx, |app, cx| {
            app.llm.compacting = true;
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.try_find("jinrai-compacting-note").is_some());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase20_collage_layout_deck_gallery_compare_trash_and_matrix(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-phase20-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");
    let out_dir = tmp_dir.join("comfy_out");
    let sess_out = out_dir.join("Default");
    std::fs::create_dir_all(&sess_out).unwrap();

    // Helper: write a minimal valid PNG with IHDR + ComfyUI tEXt prompt chunk
    let write_comfy_png = |path: &std::path::Path, prompt_text: &str, seed: u64, steps: u32| {
        let mut png = vec![137u8, 80, 78, 71, 13, 10, 26, 10];
        let push_chunk = |buf: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]| {
            buf.extend_from_slice(&(data.len() as u32).to_be_bytes());
            buf.extend_from_slice(tag);
            buf.extend_from_slice(data);
            buf.extend_from_slice(&0u32.to_be_bytes());
        };
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&1024u32.to_be_bytes());
        ihdr.extend_from_slice(&768u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        push_chunk(&mut png, b"IHDR", &ihdr);
        let graph = format!(
            r#"{{"1":{{"class_type":"CLIPTextEncode","inputs":{{"text":"{prompt_text}"}}}},"2":{{"class_type":"KSampler","inputs":{{"seed":{seed},"steps":{steps},"cfg":4.5,"sampler_name":"euler","scheduler":"simple"}}}}}}"#
        );
        let mut text_chunk = b"prompt\0".to_vec();
        text_chunk.extend_from_slice(graph.as_bytes());
        push_chunk(&mut png, b"tEXt", &text_chunk);
        push_chunk(&mut png, b"IEND", &[]);
        std::fs::write(path, png).unwrap();
    };

    let img_a = sess_out.join("moss_20261220_01.png");
    let img_b = sess_out.join("moss_20261220_02.png");
    write_comfy_png(&img_a, "Brass astrolabe in golden harbor fog", 101, 20);
    write_comfy_png(&img_b, "Brass astrolabe in moonlit harbor mist", 202, 28);

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    cfg.save(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(760.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.run_until_parked();
    cx.update_window(window_handle.into(), |_, window, cx| {
        // 1. Starts in Conversation layout (Deck hidden)
        window.render_frame(cx);
        assert!(window.try_find("jinrai-deck-pane").is_none());

        // 2. Toggle Deck independently -> renders full-height Deck; opening Document too enters 2×2 Collage!
        app_entity.update(cx, |app, cx| {
            app.toggle_collage_layout(cx);
            assert!(app.layout.collage_mode);
            assert!(!app.layout.doc_col_open);
            assert_eq!(app.deck.items.len(), 2);
        });
        window.render_frame(cx);
        assert!(window.try_find("jinrai-deck-pane").is_some());
        assert!(window.try_find("jinrai-deck-header-bar").is_some());
        assert!(window.try_find("jinrai-deck-grid").is_some());
        assert!(window.try_find("jinrai-collage-doc-breadcrumb-bar").is_none());

        // Now open Document independently alongside Deck -> 2×2 Collage with Collage Document breadcrumb!
        window.click("toggle-doc", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.collage_mode);
        assert!(app_entity.read(cx).layout.doc_col_open);
        assert!(window.try_find("jinrai-collage-doc-breadcrumb-bar").is_some());
        assert!(window.try_find("jinrai-collage-doc-breadcrumb").is_none());
        assert!(window.try_find("jinrai-doc-breadcrumb-bar").is_none());
        let count_el = window.try_find("jinrai-deck-count").expect("Deck header count");
        assert_eq!(count_el.label(), Some("[1-2]/2"));

        // 3. Star first image, switch Scope -> Starred (1 item) -> Session (2 items)
        app_entity.update(cx, |app, cx| {
            let first_key = app.deck.items[0].rel_key.clone();
            app.toggle_deck_star_by_key(&first_key, cx);
            app.set_deck_scope(DeckScope::Starred, cx);
            assert_eq!(app.deck.items.len(), 1);
            assert!(app.deck.items[0].starred);

            app.set_deck_scope(DeckScope::Session, cx);
            assert_eq!(app.deck.items.len(), 2);

            // 4. Inspect & Pull Prompt into Prompt editor
            app.select_deck_item_inspect(0, cx);
            assert_eq!(app.deck.view, DeckViewMode::Inspect);
            let inspected = app.deck.items[0].clone();
            app.pull_deck_item_prompt(&inspected, window, cx);
            assert!(app
                .prompt
                .input
                .read(cx)
                .value()
                .contains("Brass astrolabe"));
        });
        window.render_frame(cx);
        assert!(window.try_find("jinrai-deck-inspect").is_some());

        // 5. A/B Compare & focused metadata diff strip + Swap A <-> B
        app_entity.update(cx, |app, cx| {
            app.set_deck_compare_slot(false, img_a.clone(), false, cx);
            app.set_deck_compare_slot(true, img_b.clone(), true, cx);
            assert_eq!(app.deck.view, DeckViewMode::Compare);
            let a_it = app.resolve_deck_item_by_path(&img_a).unwrap();
            let b_it = app.resolve_deck_item_by_path(&img_b).unwrap();
            let diffs = diff_deck_items(&a_it, &b_it);
            assert!(diffs.iter().any(|d| d.field == "seed"));
            assert!(diffs.iter().any(|d| d.field == "steps"));
            assert!(diffs.iter().any(|d| d.field == "prompt"));
            assert!(!diffs.iter().any(|d| d.field == "cfg"));

            app.swap_deck_compare(cx);
            assert_eq!(app.deck.compare_a.as_deref(), Some(img_b.as_path()));
            assert_eq!(app.deck.compare_b.as_deref(), Some(img_a.as_path()));
        });
        window.render_frame(cx);
        assert!(window.try_find("jinrai-deck-compare").is_some());
        assert!(window.try_find("jinrai-deck-compare-diff").is_some());
        assert!(window.try_find("deck-cmp-pick-a").is_some());
        assert!(window.try_find("deck-cmp-pick-b").is_some());

        // Maximizing the Deck pane scales BOTH A & B image viewports to fill available space!
        let split_a = window.find("deck-cmp-img-A").bounds();
        let split_b = window.find("deck-cmp-img-B").bounds();
        app_entity.update(cx, |app, cx| {
            app.toggle_maximize_pane(MaximizedPane::Deck, window, cx);
        });
        window.render_frame(cx);
        let max_a = window.find("deck-cmp-img-A").bounds();
        let max_b = window.find("deck-cmp-img-B").bounds();
        assert!(
            max_a.size.height > split_a.size.height + px(120.0)
                && max_a.size.width > split_a.size.width + px(150.0),
            "Maximizing Deck must scale Compare slot A fluidly (split={split_a:?}, max={max_a:?})"
        );
        assert!(
            max_b.size.height > split_b.size.height + px(120.0)
                && max_b.size.width > split_b.size.width + px(150.0),
            "Maximizing Deck must scale Compare slot B fluidly (split={split_b:?}, max={max_b:?})"
        );
        app_entity.update(cx, |app, cx| {
            app.toggle_maximize_pane(MaximizedPane::Deck, window, cx);
        });
        window.render_frame(cx);

        // Switching slot A directly from Compare's searchable dropdown works!
        app_entity.update(cx, |app, cx| {
            let (items, _) = app.picker_items_and_current(PickerKind::DeckCompareA);
            assert_eq!(items.len(), 2);
            app.confirm_picker_item(PickerKind::DeckCompareA, items[1].clone(), window, cx);
            assert_eq!(app.deck.compare_a.as_deref(), Some(app.deck.items[1].path.as_path()));
        });
        window.render_frame(cx);

        // 5b. Unassigning Compare A & B works via Compare slot `×` buttons, Gallery `a`/`b` toggle buttons,
        //     and right-click Image Context Menu!
        assert!(window.find("deck-cmp-clear-A").visible());
        assert!(window.find("deck-cmp-clear-B").visible());
        window.click("deck-cmp-clear-A", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).deck.compare_a.is_none());
        assert!(app_entity.read(cx).deck.compare_b.is_some());
        window.click("deck-cmp-clear-B", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).deck.compare_b.is_none());

        app_entity.update(cx, |app, cx| {
            app.set_deck_view(DeckViewMode::Grid, cx);
        });
        window.render_frame(cx);
        window.click("deck-set-a-0", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).deck.compare_a.is_some());
        // Clicking `a` again on the same card unassigns A!
        window.click("deck-set-a-0", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).deck.compare_a.is_none(),
            "Clicking already-assigned Gallery `a` button must unassign Compare slot A"
        );
        // Assign B alone, then click `b` again -> unassigns B without switching to Compare!
        window.click("deck-set-b-1", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).deck.compare_b.is_some());
        assert_eq!(app_entity.read(cx).deck.view, DeckViewMode::Grid);
        window.click("deck-set-b-1", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).deck.compare_b.is_none(),
            "Clicking already-assigned Gallery `b` button must unassign Compare slot B"
        );
        assert_eq!(app_entity.read(cx).deck.view, DeckViewMode::Grid);

        // Right-click menu toggles off an already-assigned slot and surfaces Clear Compare even with 1 slot set
        window.click("deck-set-a-0", cx);
        window.render_frame(cx);
        let assigned_a_path = app_entity.read(cx).deck.compare_a.clone().unwrap();
        app_entity.update(cx, |app, cx| {
            app.open_image_context_menu(assigned_a_path.clone(), point(px(320.), px(260.)), false, window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("img-ctx-cmp-clear").visible());
        let cmp_a_center = window.find("img-ctx-cmp-a").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: cmp_a_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).deck.compare_a.is_none(),
            "Clicking `Unassign Compare A ✓` in image context menu must unassign slot A"
        );
        assert_eq!(app_entity.read(cx).deck.view, DeckViewMode::Grid);

        // 6. Recoverable Trash lifecycle + Individual Permanent Delete (Grid 2-click flame,
        //    Inspect Delete/Cancel, right-click Delete Permanently, and Empty Trash)
        let img_c = img_b.parent().unwrap().join("render_c.png");
        let img_d = img_b.parent().unwrap().join("render_d.png");
        std::fs::copy(&img_b, &img_c).unwrap();
        std::fs::copy(&img_b, &img_d).unwrap();
        app_entity.update(cx, |app, cx| {
            app.trash_deck_item_path(&img_b, cx);
            assert!(!img_b.exists());
            assert_eq!(app.deck.trash_count, 1);

            app.handle_deck_slash_command("trash", Some(window), cx);
            assert_eq!(app.deck.scope, DeckScope::Trash);
            assert_eq!(app.deck.items.len(), 1);
            assert!(app.deck.items[0].in_trash);
        });
        window.render_frame(cx);
        assert!(window.try_find("jinrai-deck-trash-bar").is_some());

        app_entity.update(cx, |app, cx| {
            let trashed_path = app.deck.items[0].path.clone();
            app.restore_deck_item_path(&trashed_path, cx);
            assert!(img_b.exists());
            assert_eq!(app.deck.trash_count, 0);

            // Trash 3 items: img_c (2-click card flame), img_d (Inspect Cancel + ctx Delete Permanently),
            // and img_b (Empty Trash).
            app.trash_deck_item_path(&img_b, cx);
            app.trash_deck_item_path(&img_c, cx);
            app.trash_deck_item_path(&img_d, cx);
            assert_eq!(app.deck.trash_count, 3);
            assert_eq!(app.deck.items.len(), 3);
        });
        window.render_frame(cx);

        // 6a. Trash Grid card: 1st click on flame arms confirmation WITHOUT deleting;
        //     2nd click permanently deletes ONLY that item!
        let first_trashed = app_entity.read(cx).deck.items[0].path.clone();
        let second_trashed = app_entity.read(cx).deck.items[1].path.clone();
        assert!(window.find("deck-perm-delete-0").visible());
        window.click("deck-perm-delete-0", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert_eq!(app.deck.confirm_delete_trash_path.as_ref(), Some(&first_trashed));
            assert_eq!(app.deck.trash_count, 3, "1st click must only arm confirmation");
            assert!(first_trashed.is_file());
        }
        window.click("deck-perm-delete-0", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.deck.confirm_delete_trash_path.is_none());
            assert!(!first_trashed.exists(), "2nd click must permanently delete target from disk");
            assert!(second_trashed.is_file(), "sibling trashed items must remain intact");
            assert_eq!(app.deck.trash_count, 2);
        }

        // 6b. Deck Inspect: Delete -> Cancel keeps item; right-click `Delete Permanently` deletes immediately
        app_entity.update(cx, |app, cx| {
            app.select_deck_item_inspect(0, cx);
        });
        window.render_frame(cx);
        let inspected_trashed = app_entity.read(cx).deck.items[0].path.clone();
        assert!(window.find("deck-inspect-perm-delete").visible());
        window.click("deck-inspect-perm-delete", cx);
        window.render_frame(cx);
        assert!(window.find("deck-inspect-confirm-perm-delete").visible());
        assert!(window.find("deck-inspect-cancel-perm-delete").visible());
        assert!(inspected_trashed.is_file());

        window.click("deck-inspect-cancel-perm-delete", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).deck.confirm_delete_trash_path.is_none());
        assert!(inspected_trashed.is_file());

        app_entity.update(cx, |app, cx| {
            app.open_image_context_menu(
                inspected_trashed.clone(),
                point(px(320.), px(260.)),
                true,
                window,
                cx,
            );
        });
        window.render_frame(cx);
        assert!(window.find("img-ctx-restore").visible());
        assert!(window.find("img-ctx-perm-delete").visible());
        let perm_del_center = window.find("img-ctx-perm-delete").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: perm_del_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(!inspected_trashed.exists(), "Right-click Delete Permanently must remove file");
            assert_eq!(app.deck.trash_count, 1);
        }

        // 6c. Empty Trash clears the remaining item cleanly
        app_entity.update(cx, |app, cx| {
            app.empty_deck_trash_confirmed(cx);
            assert_eq!(app.deck.trash_count, 0);
            assert!(!img_b.exists());
            assert_eq!(app.deck.view, DeckViewMode::Grid);

            // 7. `/deck matrix` view: inline Seeds stepper + inline multi-select dropdown for AR/Workflows
            app.handle_deck_slash_command("matrix", Some(window), cx);
            assert_eq!(app.deck.view, DeckViewMode::Matrix);
            assert_eq!(app.deck.matrix_axis, MatrixAxis::Seeds);
        });
        window.render_frame(cx);
        assert!(window.try_find("jinrai-deck-matrix").is_some());
        assert!(window.try_find("deck-matrix-seed-stepper").is_some());
        assert!(window.try_find("deck-matrix-multiselect-trigger").is_none());
        assert!(window.find("deck-matrix-prompt-wrap").visible());

        // Matrix dedicated editable prompt overrides main Prompt / Prompt Card, supports Pull & Clear!
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("Main chat prompt fallback".into(), false, window, cx);
            assert_eq!(
                app.deck_matrix_prompt_source(cx),
                Some(("Main chat prompt fallback".to_string(), "Prompt"))
            );
        });
        window.render_frame(cx);
        // Yank button copies fallback into Matrix prompt editor
        window.click("deck-matrix-yank-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .deck
                .matrix_prompt_input
                .read(cx)
                .value()
                .as_ref(),
            "Main chat prompt fallback"
        );
        // Editing Matrix prompt overrides main Prompt without touching main Prompt!
        app_entity.update(cx, |app, cx| {
            app.deck.matrix_prompt_input.update(cx, |ta, cx| {
                ta.set_value("Custom neon pagoda in rain".to_string(), window, cx);
            });
            assert_eq!(
                app.deck_matrix_prompt_source(cx),
                Some(("Custom neon pagoda in rain".to_string(), "Matrix Prompt"))
            );
            assert_eq!(
                app.prompt.input.read(cx).value().as_ref(),
                "Main chat prompt fallback"
            );
        });
        window.render_frame(cx);
        // Clear button clears Matrix editor and falls back to main Prompt cleanly
        window.click("deck-matrix-clear-btn", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            assert_eq!(app.deck.matrix_prompt_input.read(cx).value().as_ref(), "");
            assert_eq!(
                app.deck_matrix_prompt_source(cx),
                Some(("Main chat prompt fallback".to_string(), "Prompt"))
            );
        });

        app_entity.update(cx, |app, cx| {
            app.deck.matrix_axis = MatrixAxis::AspectRatios;
            app.deck.matrix_menu_open = true;
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.try_find("deck-matrix-seed-stepper").is_none());
        assert!(window.try_find("deck-matrix-multiselect-trigger").is_some());
        assert!(window.try_find("deck-matrix-multiselect-popover").is_some());

        app_entity.update(cx, |app, cx| {
            app.deck.matrix_menu_open = false;
            // Duplicating session preserves Deck/Collage open state
            app.duplicate_active_session(window, cx);
            assert!(app.layout.collage_mode);
            // Start with Deck open & Document closed -> Full-height Deck!
            app.layout.doc_col_open = false;
            cx.notify();
        });
        window.render_frame(cx);
        {
            let body_h: f32 = window.find("jinrai-workspace-body").bounds().size.height.into();
            let deck_h: f32 = window.find("jinrai-deck-pane").bounds().size.height.into();
            assert!(
                deck_h >= body_h - 4.0,
                "Deck-only mode must fill full workspace height (deck_h={deck_h}, body_h={body_h})"
            );
            assert!(window.try_find("jinrai-doc-header-bar").is_none());
            assert!(window.try_find("jinrai-collage-workspace").is_none());
        }

        // Opening Document independently while Deck is open switches to 2×2 Collage (both visible!)
        window.click("toggle-doc", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.collage_mode);
        assert!(app_entity.read(cx).layout.doc_col_open);
        assert!(window.find("jinrai-collage-workspace").visible());
        assert!(window.find("jinrai-deck-pane").visible());
        assert!(window.find("jinrai-doc-header-bar").visible());
        {
            let body_h: f32 = window.find("jinrai-workspace-body").bounds().size.height.into();
            let deck_h: f32 = window.find("jinrai-deck-pane").bounds().size.height.into();
            assert!(
                deck_h < body_h - 80.0,
                "When both Deck & Document are open, Deck sits in the top-right quadrant (deck_h={deck_h}, body_h={body_h})"
            );
        }

        // Closing Document while in Deck Inspect must immediately expand `deck-inspect-img` on a
        // SINGLE frame (zero extra wrapper lag!), matching Compare's direct flex scaling!
        app_entity.update(cx, |app, cx| {
            app.set_deck_scope(DeckScope::All, cx);
            app.set_deck_view(DeckViewMode::Inspect, cx);
        });
        window.render_frame(cx);
        let inspect_h_collage: f32 = window.find("deck-inspect-img").bounds().size.height.into();
        window.click("close-doc", cx);
        window.render_frame(cx);
        let inspect_h_full: f32 = window.find("deck-inspect-img").bounds().size.height.into();
        assert!(
            inspect_h_full > inspect_h_collage + 100.0,
            "Closing Document must expand Deck Inspect stage immediately on the first frame (collage={inspect_h_collage}, full={inspect_h_full})"
        );
        // Re-open Document and switch back to Grid for the remaining checks
        window.click("toggle-doc", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.set_deck_view(DeckViewMode::Grid, cx);
        });
        window.render_frame(cx);

        // Closing Deck via its `close-deck` button leaves Document open at full height!
        window.click("close-deck", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).layout.collage_mode);
        assert!(app_entity.read(cx).layout.doc_col_open);
        assert!(window.try_find("jinrai-deck-pane").is_none());
        assert!(window.find("jinrai-doc-header-bar").visible());

        // Closing Document via `close-doc` returns to Chat-only!
        window.click("close-doc", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).layout.collage_mode);
        assert!(!app_entity.read(cx).layout.doc_col_open);
        assert!(window.try_find("jinrai-deck-pane").is_none());
        assert!(window.try_find("jinrai-doc-header-bar").is_none());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase21_creative_diverge_spark_word_web_mood_strip_and_board(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-phase21-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");
    let lex_db_path = tmp_dir.join("lexicon.db");

    // Seed an offline mini lexicon.db for Associative Word-Web testing
    {
        let mut lex = LexiconStore::create_fresh(&lex_db_path).unwrap();
        let oewn = r#"<?xml version="1.0" encoding="UTF-8"?>
<LexicalResource>
  <Lexicon id="oewn" language="en">
    <LexicalEntry id="e1">
      <Lemma writtenForm="storm" partOfSpeech="n"/>
      <Sense id="s1" synset="ss-storm"/>
    </LexicalEntry>
    <LexicalEntry id="e2">
      <Lemma writtenForm="lantern" partOfSpeech="n"/>
      <Sense id="s2" synset="ss-lantern"/>
    </LexicalEntry>
    <LexicalEntry id="e3">
      <Lemma writtenForm="salt" partOfSpeech="n"/>
      <Sense id="s3" synset="ss-salt"/>
    </LexicalEntry>
    <Synset id="ss-storm" partOfSpeech="n">
      <Definition>A violent wind and rain tempest across dark sea</Definition>
    </Synset>
    <Synset id="ss-lantern" partOfSpeech="n">
      <Definition>A warm glowing brass light carried in shadow</Definition>
    </Synset>
    <Synset id="ss-salt" partOfSpeech="n">
      <Definition>Coarse crystalline mineral grit with rough coastal texture</Definition>
    </Synset>
  </Lexicon>
</LexicalResource>"#;
        lex.import_oewn_reader(oewn.as_bytes()).unwrap();
        lex.import_moby_reader("storm,gale,beacon\nbeacon,lantern,salt\n".as_bytes())
            .unwrap();
        lex.create_indexes().unwrap();
    }

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(760.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.run_until_parked();
    cx.update_window(window_handle.into(), |_, window, cx| {
        // Attach Workspace + point Lexicon at our temp lexicon.db
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
            app.lexicon.db_path = lex_db_path.clone();
            app.lexicon.store = LexiconStore::open_readonly(&lex_db_path).ok();

            // 1. Offline `/spark visual` creates a 0-token Spark card with inline action links
            app.run_offline_spark_turn(SparkCategory::Visual, Some(window), cx);
            let md = app.build_transcript_markdown();
            assert!(md.contains("jinrai://spark-reroll/visual"));
            assert!(md.contains("jinrai://spark-pull/"));
            assert!(md.contains("jinrai://board-add-turn/"));

            let spark_tid = app.turns.last().unwrap().id.clone();
            app.handle_markdown_link_click(&format!("jinrai://spark-pull/{spark_tid}"), window, cx);
            assert!(!app.prompt.input.read(cx).value().trim().is_empty());

            // 2. Lexicon Synonyms + scroll-hydrated glosses + Help guide + 2D Radial Constellation Word-Web
            app.prompt.input.update(cx, |ed, cx| ed.set_value("storm", window, cx));
            app.open_lexicon_at_cursor(window, cx);
        });
        window.render_frame(cx);
        assert!(window.try_find("lexicon-hero-header").is_some());
        assert!(window.try_find("lexicon-definitions").is_some());
        assert!(window.try_find("lexicon-ai-fit-link").is_some());
        assert!(window.try_find("lexicon-help-btn").is_some());
        assert!(window.try_find("lexicon-resize-corner-br").is_none());
        assert!(window.try_find("lexicon-resize-top").is_some());
        assert!(window.try_find("lexicon-resize-right").is_some());
        assert!(window.try_find("lexicon-resize-tr").is_some());
        assert!(window.try_find("lexicon-open-deck-web").is_some());

        // Verify Alt+L top-right resize works smoothly with bottom-left locked
        app_entity.update(cx, |app, cx| {
            let orig_w = app.lexicon.width;
            let orig_h = app.lexicon.height;
            app.lexicon.resize_drag = Some((
                LexiconResizeEdge::TopRight,
                point(px(400.0), px(300.0)),
                orig_w,
                orig_h,
            ));
            let ev = MouseMoveEvent {
                position: point(px(480.0), px(240.0)),
                pressed_button: Some(MouseButton::Left),
                modifiers: Default::default(),
            };
            assert!(app.handle_lexicon_resize_move(&ev, cx));
            assert!((app.lexicon.width - (orig_w + 80.0)).abs() < 0.5);
            assert!((app.lexicon.height - (orig_h + 60.0)).abs() < 0.5);
            app.finish_lexicon_resize(cx);
            assert!(app.lexicon.resize_drag.is_none());
        });

        // Toggle in-popover Lexicon Guide via bordered bottom-right `?` icon & F1
        assert!(app_entity.read(cx).lexicon_search_focused(window, cx));
        assert!(app_entity.read(cx).has_blocking_modal_overlay());
        app_entity.update(cx, |app, cx| app.cycle_help_modal(window, cx));
        window.render_frame(cx);
        assert!(app_entity.read(cx).lexicon.help_open);
        assert!(window.try_find("lexicon-help-sheet").is_some());
        assert!(
            window
                .try_find("lexicon-help-row-Quick Dictionary & Synonyms  (Alt + L)-0")
                .is_some()
        );
        window.click("lexicon-help-btn", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).lexicon.help_open);

        // Handoff from Alt+L -> Deck Word-Web Constellation (full pane!) + Texture + Fresh Leaps
        app_entity.update(cx, |app, cx| {
            app.open_word_in_deck_web("storm".to_string(), Some(window), cx);
            assert!(!app.lexicon.open);
            assert!(app.layout.collage_mode);
            assert_eq!(app.deck.view, DeckViewMode::WordWeb);
            assert!(!app.lexicon.web_constellation.spokes.is_empty());
            assert!(app.lexicon.web_nodes.iter().any(|n| n.word == "lantern"));

            // Cycle to Visual texture -> "lantern" matches Visual texture cleanly!
            app.cycle_lexicon_web_texture(cx);
            assert_eq!(app.lexicon.web_texture, SensoryTexture::Visual);
            assert!(
                app.lexicon
                    .web_nodes
                    .iter()
                    .any(|n| n.word == "lantern" && n.texture_match)
            );

            // Fresh leaps increments shuffle seed cleanly
            app.reshuffle_lexicon_word_web(cx);
            assert_eq!(app.lexicon.web_shuffle_seed, 1);
        });
        window.render_frame(cx);
        assert!(window.try_find("jinrai-deck-word-web").is_some());
        assert!(window.try_find("deck-constellation-canvas").is_some());
        assert!(window.try_find("deck-web-trail").is_some());
        assert!(window.try_find("deck-web-reshuffle").is_some());
        assert!(window.try_find("deck-web-inspector").is_some());

        // Switch Deck to 2×2 Multi-Category Spark Board (`Spark` view): 4 categories + Pin/Unpin icon
        app_entity.update(cx, |app, cx| {
            app.set_deck_view(DeckViewMode::Spark, cx);
            assert_eq!(app.deck.view, DeckViewMode::Spark);
            assert_eq!(app.lexicon.spark_board.len(), 4);
            assert_eq!(app.lexicon.spark_board[0].category, SparkCategory::Constraint);
            assert_eq!(app.lexicon.spark_board[1].category, SparkCategory::Visual);
            assert_eq!(app.lexicon.spark_board[2].category, SparkCategory::Story);
            assert_eq!(app.lexicon.spark_board[3].category, SparkCategory::Palette);

            let pinned_title = app.lexicon.spark_board[1].title.clone();
            app.toggle_lexicon_spark_pin(1, cx);
            app.roll_lexicon_spark_board(SparkCategory::All, true, cx);
            assert_eq!(app.lexicon.spark_board[1].title, pinned_title);
        });
        window.render_frame(cx);
        assert!(window.try_find("jinrai-deck-spark").is_some());
        assert!(window.try_find("deck-spark-card-0").is_some());
        assert!(window.try_find("deck-spark-card-1").is_some());
        assert!(window.try_find("deck-spark-card-2").is_some());
        assert!(window.try_find("deck-spark-card-3").is_some());
        assert!(window.try_find("deck-help-btn").is_some());

        // Alt+Shift+] / Alt+Shift+[ cycle Deck views cleanly through real keybindings (Spark -> Gallery -> Spark -> Word-Web)
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-alt-shift-]"
            } else {
                "alt-shift-]"
            },
            cx,
        );
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).deck.view, DeckViewMode::Grid);
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-alt-shift-["
            } else {
                "alt-shift-["
            },
            cx,
        );
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).deck.view, DeckViewMode::Spark);
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-alt-shift-["
            } else {
                "alt-shift-["
            },
            cx,
        );
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).deck.view, DeckViewMode::WordWeb);
        window.render_frame(cx);
        window.click("deck-help-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.help_modal, Some(HelpModalKind::Lexicon));
        app_entity.update(cx, |app, cx| app.close_overlays(window, cx));

        // 3. Divergent Perspective Cards + Mood Strip links + Living Mood Board (`/board`)
        app_entity.update(cx, |app, cx| {
            app.lexicon.open = false;
            let sid = app.active_session_id.clone();

            // Regression guard: an ordinary Q&A reply with numbered headings + follow-up section
            // ("Why is the sky blue?") must NEVER get misclassified as a /diverge card wall or
            // show noisy Yank/Branch/Draw rows!
            let qa_md = "### 1. Sunlight and Wavelengths\nBlue light has shorter waves.\n\n\
                         ### 2. Rayleigh Scattering\nMolecules scatter blue light more strongly.\n\n\
                         ## Two Common Follow-up Questions\n* **Why isn't the sky violet?** Human eyes are less sensitive to violet.";
            let _qu = app
                .store
                .append_turn(&sid, "user", "Why is the sky blue?", "", "")
                .unwrap();
            let qa = app
                .store
                .append_turn(&sid, "assistant", qa_md, "", "gemma4:latest")
                .unwrap();
            app.turns.push(_qu);
            app.turns.push(qa.clone());
            let md_qa = app.build_transcript_markdown();
            assert!(
                !md_qa.contains(&format!("jinrai://turn-actions/{}", qa.id)),
                "regular Q&A must not trigger diverge turn-actions"
            );
            assert!(
                !md_qa.contains("jinrai://diverge-"),
                "regular Q&A must not emit noisy inline diverge links"
            );

            // Seed a real /diverge turn with explicit TurnKind::Diverge and verify quiet single turn-actions trigger
            let diverge_md = "### 1. Unconventional — Tidal Clockwork\nThe lighthouse only glows at low tide.\n\n\
                              ### 2. Minimal / Grounded — Wet Slate\nOne oil wick behind cracked salt glass.\n\n\
                              ### 3. Contrarian / Subversive — Wreckers' Lure\nBuilt to draw ships onto the reef.\n\n\
                              ### 4. Visual / Sensory — Amber Spray\nSodium light slicing salt mist.";
            let _du = app.store.append_turn(&sid, "user", "/diverge lighthouse", "", "").unwrap();
            let da = app
                .store
                .append_turn_with_kind(&sid, "assistant", diverge_md, "", "gemma4:latest", TurnKind::Diverge)
                .unwrap();
            app.turns.push(_du);
            app.turns.push(da.clone());
            let md = app.build_transcript_markdown();
            assert!(md.contains(&format!("jinrai://turn-actions/{}", da.id)));
            assert!(
                !md.contains(&format!("jinrai://diverge-draw/{}", da.id)),
                "diverge cards must live inside the quiet actions popover, not as noisy inline walls"
            );

            // Opening the quiet turn-actions popover binds cleanly to the turn AND actually paints visibly!
            app.comfy.diffusion_enabled = true;
            app.handle_markdown_link_click(
                &format!("jinrai://turn-actions/{}", da.id),
                window,
                cx,
            );
            assert_eq!(
                app.results.turn_actions_popover.as_deref(),
                Some(da.id.as_str())
            );
            // Non-visual TurnKind::Diverge must NEVER expose Draw!
            assert!(!app.turn_is_visual_diverge(&da.id));
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-turn-actions-popover").visible());
        assert!(
            window.try_find("turn-div-draw-1").is_none(),
            "non-visual /diverge must NOT render a Draw button inside the Turn Actions popover"
        );
        app_entity.update(cx, |app, cx| {
            let sid = app.active_session_id.clone();
            let da = app
                .turns
                .iter()
                .find(|t| t.kind == TurnKind::Diverge)
                .unwrap()
                .clone();

            // Click Pull on Angle #2
            app.prompt.input.update(cx, |ed, cx| ed.set_value("", window, cx));
            app.handle_markdown_link_click(
                &format!("jinrai://diverge-pull/{}/2", da.id),
                window,
                cx,
            );
            assert!(app.prompt.input.read(cx).value().contains("Wet Slate"));

            // Click + Board on Angle #1 -> creates moodboard.md with snippet
            app.handle_markdown_link_click(
                &format!("jinrai://diverge-board/{}/1", da.id),
                window,
                cx,
            );
            let board_txt = std::fs::read_to_string(ws_dir.join(MOODBOARD_FILENAME)).unwrap();
            assert!(board_txt.contains("Tidal Clockwork"));

            // Seed a Mood Strip turn with explicit TurnKind::Mood and verify Render All 3 + quiet turn-actions trigger
            let mood_md = "### Frame 1 — Establishing\n```prompt\nWide misty harbor at dawn.\n```\n\n\
                           ### Frame 2 — Focal Detail\n```prompt\nMacro brass astrolabe crusted with salt.\n```\n\n\
                           ### Frame 3 — Atmosphere\n```prompt\nDiagonal golden shaft through coastal spray.\n```";
            let _mu = app.store.append_turn(&sid, "user", "/storyboard harbor", "", "").unwrap();
            let ma = app
                .store
                .append_turn_with_kind(&sid, "assistant", mood_md, "", "gemma4:latest", TurnKind::Mood)
                .unwrap();
            app.turns.push(_mu);
            app.turns.push(ma.clone());
            let md2 = app.build_transcript_markdown();
            assert!(md2.contains(&format!("jinrai://mood-render-all/{}", ma.id)));
            assert!(md2.contains(&format!("jinrai://turn-actions/{}", ma.id)));

            // Adversarial no-bleed checks:
            // 1. Writing prompt prose (`**Prompt:** > ...`) must NOT trigger [◈ Render] or prompt card extraction
            let writing_qa = "Try this exercise:\n\n**Prompt:**\n> Write about a clockmaker who forgets time.";
            let _wu = app.store.append_turn(&sid, "user", "Give me a writing prompt", "", "").unwrap();
            let wa = app.store.append_turn(&sid, "assistant", writing_qa, "", "gemma4:latest").unwrap();
            app.turns.push(_wu);
            app.turns.push(wa.clone());
            let md_w = app.build_transcript_markdown();
            assert!(
                !md_w.contains(&format!("jinrai://render-card/{}", wa.id)),
                "prose '**Prompt:** > ...' must never trigger [◈ Render]"
            );
            // 2. latest_result_text() MUST return the actual latest assistant turn (writing_qa),
            //    NEVER bleeding back to the earlier Mood Strip ```prompt``` card!
            let (latest_txt, _) = app.latest_result_text().unwrap();
            assert!(
                latest_txt.contains("clockmaker"),
                "latest_result_text bled back to an older prompt card instead of latest reply: {latest_txt:?}"
            );
            // 3. TurnKind persists cleanly across SQLite reload & session fork
            let reloaded = app.store.list_turns(&sid).unwrap();
            assert_eq!(
                reloaded.iter().find(|t| t.id == da.id).map(|t| t.kind),
                Some(TurnKind::Diverge)
            );
            assert_eq!(
                reloaded.iter().find(|t| t.id == ma.id).map(|t| t.kind),
                Some(TurnKind::Mood)
            );
            assert_eq!(
                reloaded.iter().find(|t| t.id == wa.id).map(|t| t.kind),
                Some(TurnKind::Chat)
            );

            app.prompt.input.update(cx, |ed, cx| ed.set_value("", window, cx));
            app.handle_markdown_link_click(&format!("jinrai://mood-pull/{}/2", ma.id), window, cx);
            assert!(app.prompt.input.read(cx).value().contains("Macro brass astrolabe"));

            // 4. `/board add`, `/board palette`, `/board pin`
            app.handle_board_slash_command("add Keep sodium amber highlights", Some(window), cx);
            app.handle_board_slash_command("palette #1e2a32,#c89b3c Harbor", Some(window), cx);
            app.handle_board_slash_command("pin", Some(window), cx);
            assert_eq!(app.workspace.active_doc.as_deref(), Some(MOODBOARD_FILENAME));
            assert!(
                app.workspace
                    .pinned_context
                    .iter()
                    .any(|p| p.rel_path == MOODBOARD_FILENAME)
            );
            let board_txt2 = std::fs::read_to_string(ws_dir.join(MOODBOARD_FILENAME)).unwrap();
            assert!(board_txt2.contains("Keep sodium amber highlights"));
            assert!(board_txt2.contains("`#1E2A32` · `#C89B3C`"));

            // 5. Clicking Diverge Branch opens Fork confirmation modal; confirming creates a new
            //    session seeded with Angle #3!
            let orig_sid = app.active_session_id.clone();
            app.handle_markdown_link_click(
                &format!("jinrai://diverge-branch/{}/3", da.id),
                window,
                cx,
            );
            assert_eq!(app.active_session_id, orig_sid);
            assert!(app.overlays.pending_fork_turn.is_some());
        });
        let orig_sid = app_entity.read(cx).active_session_id.clone();
        window.render_frame(cx);
        assert!(window.find("jinrai-fork-turn-panel").visible());
        window.click("fork-turn-confirm", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            assert_ne!(app.active_session_id, orig_sid);
            assert!(app.prompt.input.read(cx).value().contains("Wreckers' Lure"));
        });
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn meta_aware_multi_card_draw_renders_sequentially_and_supports_stop(cx: &mut TestAppContext) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    cx.background_executor.allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_meta_draw_multi_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let wf_dir = tmp_dir.join("comfy-workflows");
    let out_dir = tmp_dir.join("pictures");
    std::fs::create_dir_all(&wf_dir).unwrap();
    std::fs::create_dir_all(&out_dir).unwrap();

    let sample_wf = r#"{
        "30": { "inputs": { "aspect_ratio": "1:1 (Square)", "megapixels": 1, "multiple": 32 }, "class_type": "ResolutionSelector" },
        "174": { "inputs": { "seed": 42 }, "class_type": "SeedNode" },
        "18:4": { "inputs": { "text": "test", "clip": ["18:2", 0] }, "class_type": "CLIPTextEncode" },
        "18:6": { "inputs": { "width": ["30", 0], "height": ["30", 1] }, "class_type": "EmptyFlux2LatentImage" },
        "18:7": { "inputs": { "seed": ["174", 0], "steps": 4, "cfg": 1, "sampler_name": "euler", "scheduler": "simple", "positive": ["18:4", 0], "latent_image": ["18:6", 0] }, "class_type": "KSampler" },
        "200": { "inputs": { "clean_cache": false }, "class_type": "CleanVRAM" }
    }"#;
    std::fs::write(wf_dir.join("moss-quality.json"), sample_wf).unwrap();
    std::fs::write(wf_dir.join("qwen-turbo.json"), sample_wf).unwrap();

    // Valid minimal 1x1 RGB PNG bytes for mock `/view` endpoint
    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
        0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
        0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08,
        0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D,
        0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let recorded_payloads: Arc<std::sync::Mutex<Vec<String>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded_clone = recorded_payloads.clone();

    let server_url: String = rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let mut prompt_seq = 0usize;
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let rec = recorded_clone.clone();
                prompt_seq += 1;
                let seq = prompt_seq;
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 65536];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let first_line = req.lines().next().unwrap_or("");
                    if first_line.starts_with("POST /prompt") {
                        let header_end = req.find("\r\n\r\n").unwrap_or(req.len());
                        let body_str = if header_end + 4 <= req.len() {
                            req[header_end + 4..].to_string()
                        } else {
                            String::new()
                        };
                        rec.lock().unwrap().push(body_str);
                        let pid = format!("mock-pid-{seq}");
                        let resp_body = format!(r#"{{"prompt_id":"{pid}"}}"#);
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            resp_body.len(),
                            resp_body
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                    } else if first_line.starts_with("GET /history/") {
                        let pid = first_line
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/history/x")
                            .trim_start_matches("/history/");
                        let fname = format!("render_{pid}.png");
                        let resp_body = format!(
                            r#"{{"{pid}":{{"outputs":{{"9":{{"images":[{{"filename":"{fname}","subfolder":"","type":"output"}}]}}}}}}}}"#
                        );
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            resp_body.len(),
                            resp_body
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                    } else if first_line.starts_with("GET /view") {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            TINY_PNG.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes()).await;
                        let _ = sock.write_all(TINY_PNG).await;
                    } else {
                        let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        let _ = sock.write_all(resp.as_bytes()).await;
                    }
                });
            }
        });
        format!("http://{addr}")
    });

    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.url = server_url.clone();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    cfg.comfyui.aspect_ratio = Some("3:2 (Photo)".to_string());
    cfg.comfyui.megapixels = Some(2.0);
    cfg.comfyui.max_mp = 4.0;
    let store = JinraiStore::open(&db_path).unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            let mut app =
                JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx);
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.comfy.diffusion_enabled = true;
            app.comfy.active_workflow = Some("qwen-turbo".to_string());
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    // 1. Live draw system prompt reflects active & installed workflows + defaults.
    let manifest = cx
        .update_window(window_handle.into(), |_, window, cx| {
            app_entity.update(cx, |app, cx| {
                app.comfy.url_input.update(cx, |ed, cx| {
                    ed.set_value(server_url.clone(), window, cx);
                });
                app.build_live_draw_system_prompt()
            })
        })
        .unwrap();
    assert!(manifest.contains("Active workflow: qwen-turbo"));
    assert!(manifest.contains("moss-quality"));
    assert!(manifest.contains("qwen-turbo"));
    assert!(manifest.contains("aspect_ratio=3:2 (Photo)"));
    assert!(manifest.contains("megapixels=2.0mp (max 4.0mp)"));

    // 2. Multi-card structured reply auto-queues both cards sequentially with per-card directives!
    let llm_reply = r#"```prompt
workflow: moss-quality
aspect_ratio: 16:9
megapixels: 1.5
---
A dramatic wide-angle storm sky with indigo clouds and bright white lightning.
```

```prompt
workflow: qwen-turbo
aspect_ratio: 1:1
megapixels: 1.0
---
A serene golden-hour sunset with fiery vermillion horizon.
```"#;

    cx.update_window(window_handle.into(), |_, _, cx| {
        app_entity.update(cx, |app, cx| {
            let cards = sanitize_draw_render_cards(llm_reply, &app.comfy.workflows);
            assert_eq!(cards.len(), 2);
            app.render_prompt_cards_in_comfy(cards, RenderOverrides::default(), None, cx);
            assert!(app.comfy.busy);
            assert!(!app.llm.busy, "ComfyUI render must not lock LLM busy state");
        });
    })
    .unwrap();

    // Wait for both sequential cards to finish on the mock server
    for _ in 0..200 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(25));
        let busy = cx.read(|cx| app_entity.read(cx).comfy.busy);
        if !busy {
            break;
        }
    }

    cx.read(|cx| {
        let app = app_entity.read(cx);
        assert!(!app.comfy.busy, "multi-card render should complete");
        let comfy_turns: Vec<&TurnRecord> = app
            .turns
            .iter()
            .filter(|t| t.kind == TurnKind::ComfyRender)
            .collect();
        assert_eq!(
            comfy_turns.len(),
            2,
            "expected 2 streamed ComfyRender turns; got: {:?}",
            app.turns
        );
        assert_eq!(comfy_turns[0].model, "ComfyUI (moss-quality)");
        assert_eq!(comfy_turns[1].model, "ComfyUI (qwen-turbo)");
        assert!(comfy_turns[0].content.contains("dramatic wide-angle storm sky"));
        assert!(comfy_turns[1].content.contains("serene golden-hour sunset"));
        assert!(!comfy_turns[0].content.contains("workflow:"));
        assert!(!comfy_turns[1].content.contains("megapixels:"));
        assert!(app.status_text.contains("rendered 2 images"));

        // Both ComfyRender turns stay excluded from LLM context
        let ctx_msgs = build_llm_context_messages(&app.turns, None);
        assert!(ctx_msgs.is_empty());
    });

    // Inspect exact payloads sent to the mock ComfyUI server!
    let payloads = recorded_payloads.lock().unwrap().clone();
    assert_eq!(payloads.len(), 2);
    assert!(payloads[0].contains("dramatic wide-angle storm sky"));
    assert!(!payloads[0].contains("moss-quality"));
    assert!(payloads[0].contains("\"megapixels\":1.5"));
    assert!(payloads[0].contains("\"clean_cache\":true"));
    assert!(payloads[1].contains("serene golden-hour sunset"));
    assert!(!payloads[1].contains("qwen-turbo"));
    assert!(
        payloads[1].contains("\"megapixels\":1.0")
            || payloads[1].contains("\"megapixels\":1,")
            || payloads[1].contains("\"megapixels\":1}"),
        "expected 1mp in card 2 payload: {}",
        payloads[1]
    );
    assert!(payloads[1].contains("\"clean_cache\":true"));

    // 3. Stop button cancels a multi-card run cleanly and releases busy state.
    cx.update_window(window_handle.into(), |_, _, cx| {
        app_entity.update(cx, |app, cx| {
            let cards = sanitize_draw_render_cards(llm_reply, &app.comfy.workflows);
            app.render_prompt_cards_in_comfy(cards, RenderOverrides::default(), None, cx);
            assert!(app.comfy.busy);
            app.stop_generation(cx);
        });
    })
    .unwrap();
    for _ in 0..200 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let busy = cx.read(|cx| app_entity.read(cx).comfy.busy);
        if !busy {
            break;
        }
    }
    cx.read(|cx| {
        assert!(
            !app_entity.read(cx).comfy.busy,
            "cancelled multi-card render must release busy state"
        );
    });

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn image_lightbox_double_click_results_gallery_inspect_zoom_pan_and_dismiss(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gpui-lightbox-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let out_dir = tmp_dir.join("comfy_out");
    std::fs::create_dir_all(&out_dir).unwrap();
    let img_path = out_dir.join("lighthouse_render.png");
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="160" viewBox="0 0 320 160"><rect width="320" height="160" fill="#1e293b"/><circle cx="160" cy="80" r="48" fill="#38bdf8"/></svg>"##;
    let (png_bytes, _, _) = rasterize_svg_to_png_bytes(svg, 1.0).unwrap();
    std::fs::write(&img_path, &png_bytes).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    cfg.save(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("LightboxTest", DEFAULT_OLLAMA_URL, "gemma4:latest")
        .unwrap();
    let img_url = format!("file://{}", img_path.display());
    store
        .append_turn_with_kind(
            &s1.id,
            "assistant",
            &format!("[![lighthouse_render.png]({img_url})]({img_url})"),
            "",
            "ComfyUI (qwen-turbo)",
            TurnKind::ComfyRender,
        )
        .unwrap();

    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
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
            app.layout.collage_mode = true;
            app.layout.doc_col_open = true;
            app.deck.scope = DeckScope::All;
            app.deck.view = DeckViewMode::Grid;
            app.deck.items = vec![DeckItem {
                path: img_path.clone(),
                thumb_path: Some(img_path.clone()),
                rel_key: "lighthouse_render.png".to_string(),
                filename: "lighthouse_render.png".to_string(),
                session_folder: String::new(),
                mtime_secs: 1,
                size_bytes: png_bytes.len() as u64,
                starred: false,
                in_trash: false,
                meta_loaded: true,
                meta: PngComfyMeta {
                    workflow: "qwen-turbo".to_string(),
                    prompt_text: "Coastal lighthouse at dusk".to_string(),
                    width: 320,
                    height: 160,
                    ..PngComfyMeta::default()
                },
            }];
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Single left-click on Gallery card image OR caption does NOTHING (never navigates to Inspect or conflicts with double-click).
        let card_bounds = window.find("deck-card-img-0").bounds();
        let card_center = card_bounds.center();
        let caption_center = window.find("deck-card-inspect-0").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: card_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: card_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: caption_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: caption_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).deck.view, DeckViewMode::Grid);
        assert_eq!(app_entity.read(cx).deck.selected_idx, None);
        assert!(app_entity.read(cx).overlays.image_lightbox.is_none());
        assert!(app_entity.read(cx).overlays.image_context_menu.is_none());

        // 2. Double-click on Gallery card opens centered Image Lightbox at Fit (1.0x, pan 0,0),
        //    and Fullscreen button expands it to full viewport and toggles back cleanly.
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: card_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 2,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-image-lightbox").visible());
        assert!(window.find("jinrai-image-lightbox-zoom-label").visible());
        assert!(
            window.find("jinrai-image-lightbox-zoom-label").bounds().origin.y
                > window.find("jinrai-image-lightbox-stage").bounds().origin.y,
            "lightbox zoom cluster should be in the bottom info bar below the stage"
        );
        {
            let app = app_entity.read(cx);
            let lb = app.overlays.image_lightbox.as_ref().expect("lightbox open");
            assert_eq!(lb.path, img_path);
            assert_eq!(lb.natural_size, Some((320, 160)));
            assert!((lb.zoom - 1.0).abs() < 0.001);
            assert_eq!(lb.pan, (0.0, 0.0));
            assert!(!lb.fullscreen, "Lightweight Preview Lightbox opens windowed by default");
        }
        let lb_bounds = window.find("jinrai-image-lightbox").bounds();
        let lb_cx: f32 = lb_bounds.center().x.into();
        let lb_cy: f32 = lb_bounds.center().y.into();
        assert!((lb_cx - 720.0).abs() < 4.0, "expected centered x≈720, got {lb_cx}");
        assert!((lb_cy - 450.0).abs() < 4.0, "expected centered y≈450, got {lb_cy}");

        // Toggle Fullscreen ON -> fills full 1440x900 window; toggle OFF -> back to centered popover
        window.click("lightbox-fullscreen-btn", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .overlays
                .image_lightbox
                .as_ref()
                .unwrap()
                .fullscreen
        );
        let fs_bounds = window.find("jinrai-image-lightbox").bounds();
        let fs_w: f32 = fs_bounds.size.width.into();
        let fs_h: f32 = fs_bounds.size.height.into();
        assert!((fs_w - 1440.0).abs() < 2.0, "expected fullscreen width 1440, got {fs_w}");
        assert!((fs_h - 900.0).abs() < 2.0, "expected fullscreen height 900, got {fs_h}");

        window.click("lightbox-fullscreen-btn", cx);
        window.render_frame(cx);
        assert!(
            !app_entity
                .read(cx)
                .overlays
                .image_lightbox
                .as_ref()
                .unwrap()
                .fullscreen
        );
        let restored_w: f32 = window.find("jinrai-image-lightbox").bounds().size.width.into();
        assert!(restored_w < 1400.0, "expected non-fullscreen width < 1400, got {restored_w}");

        // 3. Pressing Esc closes lightbox cleanly.
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_lightbox.is_none());
        assert!(window.try_find("jinrai-image-lightbox").is_none());

        // 4. Right-click on Gallery card opens cursor-anchored context menu with Inspect, Popover,
        //    Favorite, Yank, Compare A/B, Open Externally, Copy Path, Trash; clicking Inspect opens Deck Inspect!
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: card_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("jinrai-image-context-menu").visible());
        assert!(window.find("img-ctx-lightbox").visible());
        assert!(window.find("img-ctx-inspect").visible());
        assert!(window.find("img-ctx-star").visible());
        assert!(window.find("img-ctx-yank").visible());
        assert!(window.find("img-ctx-cmp-a").visible());
        assert!(window.find("img-ctx-cmp-b").visible());
        assert!(window.find("img-ctx-open-ext").visible());
        assert!(window.find("img-ctx-copy-image").visible());
        assert!(window.find("img-ctx-trash").visible());
        // Click "Copy Image" and verify actual image bytes land in the clipboard!
        let copy_img_center = window.find("img-ctx-copy-image").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: copy_img_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_context_menu.is_none());
        let copied_item = cx
            .read_from_clipboard()
            .expect("Copy Image must write an image entry to clipboard");
        let has_png_image = copied_item.entries().iter().any(|entry| {
            matches!(
                entry,
                gpui_kit::ClipboardEntry::Image(img)
                    if img.format == gpui_kit::ImageFormat::Png && !img.bytes.is_empty()
            )
        });
        assert!(
            has_png_image,
            "Copy Image must place non-empty PNG ClipboardEntry::Image on clipboard"
        );
        // Re-open context menu to click "Inspect in Deck"
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: card_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        // Click "Inspect in Deck" from the right-click context menu!
        let inspect_item_center = window.find("img-ctx-inspect").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: inspect_item_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_context_menu.is_none());
        assert_eq!(app_entity.read(cx).deck.view, DeckViewMode::Inspect);

        // 4b. Deck Inspect supports inline mouse-wheel zoom, click-drag pan, Reset Fit, and right-click context menu!
        assert!(window.find("deck-inspect-zoom-label").visible());
        assert!(
            window.find("deck-inspect-zoom-label").bounds().origin.y
                > window.find("deck-inspect-img").bounds().origin.y,
            "inspect zoom cluster should be in the info bar below the image"
        );
        let inspect_center = window.find("deck-inspect-img").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::Scroll(ScrollEvent {
                position: inspect_center,
                delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(140.))),
                modifiers: gpui_kit::Modifiers::default(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                ..ScrollEvent::default()
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).deck.inspect_zoom > 1.4,
            "expected Inspect wheel-up to zoom in > 1.4x, got {}",
            app_entity.read(cx).deck.inspect_zoom
        );
        // Drag pan on zoomed Inspect image
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: inspect_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        let inspect_dragged = Point::new(inspect_center.x + px(60.), inspect_center.y + px(30.));
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: inspect_dragged,
                pressed_button: Some(MouseButton::Left),
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: inspect_dragged,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).deck.inspect_pan.0.abs() > 10.0,
            "expected Inspect pan after drag, got {:?}",
            app_entity.read(cx).deck.inspect_pan
        );
        // Reset Fit button in Inspect resets zoom & pan cleanly
        window.click("deck-inspect-fit", cx);
        window.render_frame(cx);
        assert!((app_entity.read(cx).deck.inspect_zoom - 1.0).abs() < 0.001);
        assert_eq!(app_entity.read(cx).deck.inspect_pan, (0.0, 0.0));

        // Right-click on Inspect preview opens cursor-anchored context menu (and Esc closes it)
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: inspect_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("jinrai-image-context-menu").visible());
        assert!(window.try_find("img-ctx-inspect").is_none());
        assert!(window.find("img-ctx-lightbox").visible());
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_context_menu.is_none());

        // Double-click on Inspect image opens Lightbox popover
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: inspect_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 2,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-image-lightbox").visible());
        assert!(window.find("jinrai-image-lightbox-zoom-label").visible());
        assert!(
            window.find("jinrai-image-lightbox-zoom-label").bounds().origin.y
                > window.find("jinrai-image-lightbox-stage").bounds().origin.y,
            "lightbox zoom cluster should be in the bottom info bar below the stage"
        );

        // 5. Mouse wheel zooms IN smoothly without scrolling background Results pane!
        let results_scroll_before = app_entity.read(cx).results.scroll.offset().y;
        let stage_bounds = window.find("jinrai-image-lightbox-stage").bounds();
        let stage_center = stage_bounds.center();
        window.dispatch_event(
            gpui_kit::PlatformInput::Scroll(ScrollEvent {
                position: stage_center,
                delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(140.))),
                modifiers: gpui_kit::Modifiers::default(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                ..ScrollEvent::default()
            }),
            cx,
        );
        window.render_frame(cx);
        let zoom_after_scroll = app_entity
            .read(cx)
            .overlays
            .image_lightbox
            .as_ref()
            .unwrap()
            .zoom;
        assert!(
            zoom_after_scroll > 1.4,
            "expected scroll-up to zoom in > 1.4x, got {zoom_after_scroll}"
        );
        assert_eq!(
            app_entity.read(cx).results.scroll.offset().y,
            results_scroll_before,
            "scroll inside lightbox must not bleed to Results"
        );

        // 6. Click-drag on zoomed stage pans the image cleanly.
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: stage_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        let dragged = Point::new(stage_center.x + px(90.), stage_center.y + px(45.));
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: dragged,
                pressed_button: Some(MouseButton::Left),
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: dragged,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        {
            let lb = app_entity
                .read(cx)
                .overlays
                .image_lightbox
                .as_ref()
                .unwrap();
            assert!(
                lb.pan.0.abs() > 10.0,
                "expected horizontal pan after dragging zoomed image, got {:?}",
                lb.pan
            );
            assert!(lb.drag.is_none());
        }

        // 7. Fit button resets zoom to 1.0x and pan to (0, 0).
        window.click("lightbox-fit-btn", cx);
        window.render_frame(cx);
        {
            let lb = app_entity
                .read(cx)
                .overlays
                .image_lightbox
                .as_ref()
                .unwrap();
            assert!((lb.zoom - 1.0).abs() < 0.001);
            assert_eq!(lb.pan, (0.0, 0.0));
        }

        // 8. Double-clicking stage toggles 2.5x zoom <-> Fit.
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: stage_center,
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
                .image_lightbox
                .as_ref()
                .unwrap()
                .zoom
                >= 2.4
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: stage_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 2,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            (app_entity
                .read(cx)
                .overlays
                .image_lightbox
                .as_ref()
                .unwrap()
                .zoom
                - 1.0)
                .abs()
                < 0.001
        );

        // 9. Clicking outside the card (backdrop unfocus) closes the lightweight Preview Lightbox!
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: point(px(10.), px(10.)),
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_lightbox.is_none());

        // 10. Results image consistency:
        //     - Right-click opens cursor-anchored context menu at cursor with Deck actions
        //     - Single left-click is a silent no-op (no status text, no lightbox)
        //     - Double-click over Results opens the lightbox directly!
        let results_pt = window
            .find("jinrai-results-markdown-wrap")
            .bounds()
            .center();
        let status_before = app_entity.read(cx).status_text.clone();
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click_with_event(
                &img_url,
                1,
                true,
                Some(results_pt),
                window,
                cx,
            );
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-image-context-menu").visible());
        assert!(window.find("img-ctx-inspect").visible());
        assert!(window.find("img-ctx-yank").visible());
        assert!(window.find("img-ctx-cmp-a").visible());
        let menu_origin = window.find("jinrai-image-context-menu").bounds().origin;
        let mx: f32 = menu_origin.x.into();
        let rx: f32 = results_pt.x.into();
        assert!((mx - rx).abs() < 24.0, "expected context menu anchored near cursor x={rx}, got {mx}");
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_context_menu.is_none());

        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click_with_event(
                &img_url,
                1,
                false,
                Some(results_pt),
                window,
                cx,
            );
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_lightbox.is_none());
        assert_eq!(app_entity.read(cx).status_text, status_before);
        assert!(app_entity.read(cx).overlays.last_image_click.is_some());
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: results_pt,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 2,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("jinrai-image-lightbox").visible());
        assert!(window.find("jinrai-image-lightbox-zoom-label").visible());
        assert!(
            window.find("jinrai-image-lightbox-zoom-label").bounds().origin.y
                > window.find("jinrai-image-lightbox-stage").bounds().origin.y,
            "lightbox zoom cluster should be in the bottom info bar below the stage"
        );
        assert_eq!(
            app_entity
                .read(cx)
                .overlays
                .image_lightbox
                .as_ref()
                .unwrap()
                .path,
            img_path
        );

        // Esc closes cleanly again
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_lightbox.is_none());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase27_active_prompt_context_folding_negative_prompt_matrix_yank_and_alt_preview(
    cx: &mut gpui_kit::TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_phase27_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let wf_dir = tmp_dir.join("workflows");
    let out_dir = tmp_dir.join("renders");
    std::fs::create_dir_all(&wf_dir).unwrap();
    std::fs::create_dir_all(&out_dir).unwrap();

    // Seed two real workflow JSONs: one with a built-in negative node, one without (like Flux).
    let wf_with_neg = wf_dir.join("sdxl-base.json");
    std::fs::write(
        &wf_with_neg,
        serde_json::json!({
            "3": {
                "class_type": "KSampler",
                "inputs": {
                    "positive": ["6", 0],
                    "negative": ["7", 0],
                    "steps": 24,
                    "cfg": 6.0,
                    "seed": 42
                }
            },
            "6": { "class_type": "CLIPTextEncode", "inputs": { "text": "" } },
            "7": { "class_type": "CLIPTextEncode", "inputs": { "text": "bad anatomy, blurry" } }
        })
        .to_string(),
    )
    .unwrap();
    let wf_no_neg = wf_dir.join("flux-no-neg.json");
    std::fs::write(
        &wf_no_neg,
        serde_json::json!({
            "3": {
                "class_type": "KSampler",
                "inputs": {
                    "positive": ["6", 0],
                    "steps": 8,
                    "cfg": 1.0,
                    "seed": 42
                }
            },
            "6": { "class_type": "CLIPTextEncode", "inputs": { "text": "" } }
        })
        .to_string(),
    )
    .unwrap();

    // Seed a real PNG render for right-click "Set as Active Prompt" testing.
    let img_path = out_dir.join("phase27_sample.png");
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 128 128"><rect width="128" height="128" fill="#1e293b"/><circle cx="64" cy="64" r="36" fill="#f59e0b"/></svg>"##;
    let (png_bytes, _, _) = rasterize_svg_to_png_bytes(svg, 1.0).unwrap();
    std::fs::write(&img_path, &png_bytes).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    cfg.save(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let _s1 = store
        .create_session("Phase27Flow", DEFAULT_OLLAMA_URL, "qwen3:latest")
        .unwrap();

    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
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
            app.deck.items = vec![DeckItem {
                path: img_path.clone(),
                thumb_path: Some(img_path.clone()),
                rel_key: "phase27_sample.png".to_string(),
                filename: "phase27_sample.png".to_string(),
                session_folder: String::new(),
                mtime_secs: 1,
                size_bytes: png_bytes.len() as u64,
                starred: false,
                in_trash: false,
                meta_loaded: true,
                meta: PngComfyMeta {
                    workflow: "sdxl-base".to_string(),
                    prompt_text: "golden pagoda reflected in still pond".to_string(),
                    width: 128,
                    height: 128,
                    ..PngComfyMeta::default()
                },
            }];
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. Seed 5 DrawPrompt turns and verify 3-back context folding leaves Results/SQLite intact!
            let (first_turn_id, fifth_turn_id) = app_entity.update(cx, |app, cx| {
                app.comfy.workflows_dir = Some(wf_dir.clone());
                app.comfy.workflows = list_comfy_workflows(&wf_dir);
                app.comfy.active_workflow = Some("sdxl-base".to_string());
                app.comfy.diffusion_enabled = true;
                let sid = app.active_session_id.clone();
                let mut ids = Vec::new();
                for n in 1..=5 {
                    let _ = app.store.append_turn(
                        &sid,
                        "user",
                        &format!("Draft idea {n}"),
                        "",
                        "",
                    );
                    let content = format!(
                        "Here is revision {n}:\n```prompt\ndraft prompt number {n} with moody lantern glow\n```"
                    );
                    let turn = app
                        .store
                        .append_turn_with_kind(
                            &sid,
                            "assistant",
                            &content,
                            "",
                            "qwen3:latest",
                            TurnKind::DrawPrompt,
                        )
                        .unwrap();
                    ids.push(turn.id);
                }
                app.turns = app.store.list_turns(&sid).unwrap();
                app.set_active_comfy_prompt(
                    Some("draft prompt number 5 with moody lantern glow".to_string()),
                    ActivePromptSource::Llm,
                    cx,
                );
                (ids[0].clone(), ids[4].clone())
            });
            window.render_frame(cx);

            // Verify 3-back folding: drafts 1 & 2 folded, drafts 3, 4, 5 kept unfolded!
            let ctx_msgs = build_llm_context_messages(&app_entity.read(cx).turns, None);
            let assistant_msgs: Vec<&str> = ctx_msgs
                .iter()
                .filter(|m| m.role == "assistant")
                .map(|m| m.content.as_str())
                .collect();
            assert_eq!(assistant_msgs.len(), 5);
            assert!(assistant_msgs[0].contains("[prompt draft #1 superseded"));
            assert!(assistant_msgs[0].contains("Here is revision 1:"));
            assert!(!assistant_msgs[0].contains("draft prompt number 1 with moody lantern glow"));
            assert!(assistant_msgs[1].contains("[prompt draft #2 superseded"));
            assert!(!assistant_msgs[1].contains("draft prompt number 2 with moody lantern glow"));
            assert!(assistant_msgs[2].contains("draft prompt number 3 with moody lantern glow"));
            assert!(assistant_msgs[3].contains("draft prompt number 4 with moody lantern glow"));
            assert!(assistant_msgs[4].contains("draft prompt number 5 with moody lantern glow"));
            // Raw SQLite turns stay completely untouched!
            assert!(
                app_entity
                    .read(cx)
                    .turns
                    .iter()
                    .find(|t| t.id == first_turn_id)
                    .unwrap()
                    .content
                    .contains("draft prompt number 1 with moody lantern glow")
            );
            // Results transcript marks #5 as Active and #1 with a rewind link
            let md = app_entity.read(cx).results.cached_transcript_raw.clone();
            assert!(md.contains("**● Active**"));
            assert!(md.contains(&format!("jinrai://set-active-prompt/{first_turn_id}")));
            assert!(!md.contains(&format!("jinrai://set-active-prompt/{fifth_turn_id}")));

            // 2. Active Prompt Strip (1A): Yank, hand-edit, Sync/Pin without rendering, Rewind, Clear!
            assert!(window.find("jinrai-active-prompt-bar").visible());
            window.click("active-prompt-yank-btn", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
                "draft prompt number 5 with moody lantern glow"
            );

            // Hand-edit prompt and sync directly into Active Prompt without rendering first
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end(
                    "custom alley in silver rain".to_string(),
                    false,
                    window,
                    cx,
                );
            });
            window.render_frame(cx);
            // Single-home Compass button in the Prompt footer updates Active Directive even when one is already set
            assert!(window.try_find("active-prompt-sync-btn").is_none());
            window.click("prompt-set-active-btn", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).comfy.active_prompt.as_deref(),
                Some("custom alley in silver rain")
            );
            assert_eq!(
                app_entity.read(cx).comfy.active_prompt_source,
                ActivePromptSource::User
            );

            // Verify canonical system message carries user edits + negative prompt
            let sys_msg = build_active_comfy_prompt_system_message(
                "custom alley in silver rain",
                ActivePromptSource::User,
                Some("watermark, blurry"),
            );
            assert_eq!(sys_msg.role, "system");
            assert!(sys_msg.content.contains("manually edited by the user"));
            assert!(sys_msg.content.contains("custom alley in silver rain"));
            assert!(sys_msg.content.contains("[Current Negative Prompt]"));
            assert!(sys_msg.content.contains("watermark, blurry"));

            // Rewind via Results link to draft #1
            app_entity.update(cx, |app, cx| {
                app.handle_markdown_link_click(
                    &format!("jinrai://set-active-prompt/{first_turn_id}"),
                    window,
                    cx,
                );
            });
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).comfy.active_prompt.as_deref(),
                Some("draft prompt number 1 with moody lantern glow")
            );

            // Persistence gate: hallucinated DALL-E JSON unwraps cleanly, while arbitrary raw JSON
            // NEVER overwrites a valid Active Image Prompt!
            app_entity.update(cx, |app, cx| {
                app.set_active_comfy_prompt(
                    Some(r#"{"action":"dalle.text2im","action_input":"{\"prompt\":\"pixel art chicken soaring\"}"}"#.to_string()),
                    ActivePromptSource::Llm,
                    cx,
                );
            });
            assert_eq!(
                app_entity.read(cx).comfy.active_prompt.as_deref(),
                Some("pixel art chicken soaring")
            );
            app_entity.update(cx, |app, cx| {
                app.set_active_comfy_prompt(
                    Some(r#"{"unrelated":"json"}"#.to_string()),
                    ActivePromptSource::Llm,
                    cx,
                );
            });
            assert_eq!(
                app_entity.read(cx).comfy.active_prompt.as_deref(),
                Some("pixel art chicken soaring")
            );
            // Restore draft #1 before continuing negative-prompt checks
            app_entity.update(cx, |app, cx| {
                app.set_active_comfy_prompt(
                    Some("draft prompt number 1 with moody lantern glow".to_string()),
                    ActivePromptSource::Llm,
                    cx,
                );
            });

            // 3. Dual-layer Negative Prompt (N3): Workflow baseline + Session override + unsupported banner!
            window.click("model-bar-mode-btn", cx);
            window.render_frame(cx);
            assert!(window.find("comfy-neg-btn").visible());
            window.click("comfy-neg-btn", cx);
            window.render_frame(cx);
            assert!(window.find("jinrai-negative-prompt-popover").visible());
            assert!(window.try_find("neg-unsupported-banner").is_none());
            // Pre-filled with workflow JSON built-in default negative
            assert_eq!(
                app_entity
                    .read(cx)
                    .comfy
                    .negative_input
                    .read(cx)
                    .value()
                    .as_ref(),
                "bad anatomy, blurry"
            );
            // Save a custom workflow baseline
            app_entity.update(cx, |app, cx| {
                app.comfy.negative_input.update(cx, |ta, cx| {
                    ta.set_value("watermark, text, lowres".to_string(), window, cx);
                });
            });
            window.click("neg-popover-save-btn", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).comfy.negative_popover_open.is_none());
            assert_eq!(
                app_entity.read(cx).config.comfyui.negative_prompt.as_deref(),
                Some("watermark, text, lowres")
            );

            // Open Session override from Active Prompt strip and save session-specific negative
            window.click("active-prompt-neg-btn", cx);
            window.render_frame(cx);
            assert!(window.find("jinrai-negative-prompt-popover").visible());
            app_entity.update(cx, |app, cx| {
                app.comfy.negative_input.update(cx, |ta, cx| {
                    ta.set_value("rain, fog".to_string(), window, cx);
                });
            });
            window.click("neg-popover-save-btn", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).comfy.active_negative.as_deref(),
                Some("rain, fog")
            );

            // Assert exact N3 precedence: Card directive > Session > Workflow > JSON Default
            {
                let app = app_entity.read(cx);
                assert_eq!(
                    app.effective_negative_prompt_for_workflow("sdxl-base", Some("card neg"))
                        .as_deref(),
                    Some("card neg")
                );
                assert_eq!(
                    app.effective_negative_prompt_for_workflow("sdxl-base", None)
                        .as_deref(),
                    Some("rain, fog")
                );
            }
            // Reset session override -> falls back to workflow baseline
            window.click("active-prompt-neg-btn", cx);
            window.render_frame(cx);
            window.click("neg-popover-reset-btn", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).comfy.active_negative, None);
            assert_eq!(
                app_entity
                    .read(cx)
                    .effective_negative_prompt_for_workflow("sdxl-base", None)
                    .as_deref(),
                Some("watermark, text, lowres")
            );
            // Esc closes popover cleanly without altering main Prompt editor text
            let prompt_before_esc = app_entity.read(cx).prompt.input.read(cx).value().to_string();
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).comfy.negative_popover_open.is_none());
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
                prompt_before_esc.as_str()
            );

            // Switch to workflow WITHOUT negative node -> banner warns clearly!
            app_entity.update(cx, |app, cx| {
                app.comfy.active_workflow = Some("flux-no-neg".to_string());
                app.apply_active_comfy_workflow_profile();
                cx.notify();
            });
            window.render_frame(cx);
            window.click("comfy-neg-btn", cx);
            window.render_frame(cx);
            assert!(window.find("neg-unsupported-banner").visible());
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).comfy.negative_popover_open.is_none());

            // 4. Right-click "Set as Active Prompt" from image context menu + Matrix Yank prioritizes Active Prompt!
            app_entity.update(cx, |app, cx| {
                app.open_image_context_menu(
                    img_path.clone(),
                    point(px(300.), px(240.)),
                    false,
                    window,
                    cx,
                );
            });
            window.render_frame(cx);
            assert!(window.find("img-ctx-set-active").visible());
            window.click("img-ctx-set-active", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).comfy.active_prompt.as_deref(),
                Some("golden pagoda reflected in still pond")
            );

            // Switch to Collage + Deck Matrix -> Yank button pulls Active Prompt (overriding main Prompt!)
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end(
                    "different draft in main prompt".into(),
                    false,
                    window,
                    cx,
                );
                app.set_collage_mode(true, cx);
                app.deck.view = DeckViewMode::Matrix;
                cx.notify();
            });
            window.render_frame(cx);
            assert!(window.find("deck-matrix-yank-btn").visible());
            window.click("deck-matrix-yank-btn", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity
                    .read(cx)
                    .deck
                    .matrix_prompt_input
                    .read(cx)
                    .value()
                    .as_ref(),
                "golden pagoda reflected in still pond"
            );

            // Clear Active Prompt hides the strip cleanly and reveals the footer Pin button
            app_entity.update(cx, |app, cx| {
                app.set_collage_mode(false, cx);
            });
            window.render_frame(cx);
            window.click("active-prompt-clear-btn", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).comfy.active_prompt.is_none());
            assert!(window.try_find("jinrai-active-prompt-bar").is_none());
            assert!(window.find("prompt-set-active-btn").visible());

            // 4b. Direct-to-Comfy Pin before rendering + `/comfy` turn Set Active + ComfyRender LLM context status!
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end(
                    "direct comfy lantern street in mist".into(),
                    false,
                    window,
                    cx,
                );
            });
            window.render_frame(cx);
            window.click("prompt-set-active-btn", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).comfy.active_prompt.as_deref(),
                Some("direct comfy lantern street in mist")
            );
            assert!(window.find("jinrai-active-prompt-bar").visible());
            assert!(
                window.find("prompt-set-active-btn").visible(),
                "Set Active Directive button must stay permanently anchored in Prompt bar (never teleport or disappear)"
            );

            // Append a direct `/comfy` user turn + ComfyRender turn and verify Set Active & context status
            let comfy_user_tid = app_entity.update(cx, |app, cx| {
                let sid = app.active_session_id.clone();
                let u = app
                    .store
                    .append_turn(&sid, "user", "/create-image\nbronze astrolabe on velvet", "", "")
                    .unwrap();
                let _a = app
                    .store
                    .append_turn_with_kind(
                        &sid,
                        "assistant",
                        "[![img.png](file:///tmp/x.png)](file:///tmp/x.png)\n\n```prompt\nbronze astrolabe on velvet\n```",
                        "",
                        "ComfyUI (sdxl-base)",
                        TurnKind::ComfyRender,
                    )
                    .unwrap();
                app.turns = app.store.list_turns(&sid).unwrap();
                app.sync_results_views(None, cx);
                u.id
            });
            window.render_frame(cx);
            {
                let md = app_entity.read(cx).results.cached_transcript_raw.clone();
                assert!(md.contains(&format!("jinrai://set-active-prompt/{comfy_user_tid}")));
                assert!(md.contains("*(excluded from LLM context)*"));
            }
            app_entity.update(cx, |app, cx| {
                app.handle_markdown_link_click(
                    &format!("jinrai://set-active-prompt/{comfy_user_tid}"),
                    window,
                    cx,
                );
            });
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).comfy.active_prompt.as_deref(),
                Some("bronze astrolabe on velvet")
            );
            {
                let md = app_entity.read(cx).results.cached_transcript_raw.clone();
                assert!(md.contains("**● Active** *(in LLM context)*"));
                assert!(md.contains("*(in Chat context as Active Directive)*"));
            }
            // Clear again before Alt-held check
            window.click("active-prompt-clear-btn", cx);
            window.render_frame(cx);

            // 5. Live Alt-held Comfy preview via real ModifiersChangedEvent (zero layout shift!)
            let prompt_bounds_before = window.find("jinrai-prompt-wrap").bounds();
            window.dispatch_event(
                gpui_kit::PlatformInput::ModifiersChanged(gpui_kit::ModifiersChangedEvent {
                    modifiers: gpui_kit::Modifiers {
                        alt: true,
                        ..Default::default()
                    },
                    capslock: Default::default(),
                }),
                cx,
            );
            window.render_frame(cx);
            assert!(app_entity.read(cx).prompt.alt_held);
            assert!(window.find("direct-comfy-btn").visible());
            assert!(window.find("send-btn").visible());
            let prompt_bounds_alt = window.find("jinrai-prompt-wrap").bounds();
            assert_eq!(prompt_bounds_before.origin.x, prompt_bounds_alt.origin.x);
            assert_eq!(prompt_bounds_before.origin.y, prompt_bounds_alt.origin.y);

            window.dispatch_event(
                gpui_kit::PlatformInput::ModifiersChanged(gpui_kit::ModifiersChangedEvent {
                    modifiers: gpui_kit::Modifiers::default(),
                    capslock: Default::default(),
                }),
                cx,
            );
            window.render_frame(cx);
            assert!(!app_entity.read(cx).prompt.alt_held);
        })
        .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn online_only_models_gray_out_when_offline_show_globe_and_unlock_online(
    cx: &mut gpui_kit::TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-online-models-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");

    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.providers.global_online = false;
    cfg.save(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let _ = store
        .create_session("CloudModels", DEFAULT_OLLAMA_URL, "gemma4:26b")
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
            app.llm.models = vec![
                OllamaModelInfo {
                    name: "gemma4:26b".into(),
                    size_bytes: 16_000_000_000,
                    parameter_size: Some("26B".into()),
                    quantization_level: Some("Q4_K_M".into()),
                    is_cloud: false,
                    supports_thinking: None,
                    supports_vision: None,
                },
                OllamaModelInfo {
                    name: "qwen3-coder:480b-cloud".into(),
                    size_bytes: 0,
                    parameter_size: Some("480B".into()),
                    quantization_level: None,
                    is_cloud: true,
                    supports_thinking: None,
                    supports_vision: None,
                },
            ];
            app.llm.selected_model = "gemma4:26b".to_string();
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // Local model selected: no online globe on trigger, no Online OFF badge
        assert!(window.try_find("model-select-online-icon").is_none());
        assert!(window.try_find("provider-locked-badge").is_none());

        // Open Model dropdown: local model has NO globe; cloud model has Globe icon & is blocked offline!
        window.click("model-select", cx);
        window.render_frame(cx);
        assert!(window.try_find("picker-online-icon-0").is_none());
        assert!(window.find("picker-online-icon-1").visible());

        // Clicking grayed-out online-only model while Global Online is OFF keeps local model active
        window.click("picker-hit-1", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).llm.selected_model, "gemma4:26b");
        assert!(app_entity.read(cx).status_text.contains("Global Online is OFF"));

        // Enable Global Online -> cloud model stays marked with Globe and can now be selected!
        app_entity.update(cx, |app, cx| {
            app.confirm_global_online(cx);
        });
        window.render_frame(cx);
        window.click("model-select", cx);
        window.render_frame(cx);
        assert!(window.find("picker-online-icon-1").visible());
        window.click("picker-hit-1", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).llm.selected_model,
            "qwen3-coder:480b-cloud"
        );
        assert!(window.find("model-select-online-icon").visible());
        assert!(window.try_find("provider-locked-badge").is_none());

        // Flip Global Online OFF while cloud model is selected -> trigger shows Globe + grayed label (no orange Online OFF pill!)
        app_entity.update(cx, |app, cx| {
            app.config.providers.global_online = false;
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("model-select-online-icon").visible());
        assert!(window.try_find("provider-locked-badge").is_none());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase28_panel_expand_full_resize_unified_deck_menus_and_shortcuts(
    cx: &mut gpui_kit::TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_phase28_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("workspace");
    let out_dir = tmp_dir.join("renders");
    std::fs::create_dir_all(&ws_dir).unwrap();
    std::fs::create_dir_all(&out_dir).unwrap();
    std::fs::write(ws_dir.join("notes.md"), "# Notes\n\nDraft scene notes.\n").unwrap();
    std::fs::write(
        ws_dir.join(MOODBOARD_FILENAME),
        "# Moodboard\n\nVisual references.\n",
    )
    .unwrap();

    let svg1 = r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 128 128"><rect width="128" height="128" fill="#1e293b"/><circle cx="64" cy="64" r="36" fill="#f59e0b"/></svg>"##;
    let svg2 = r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 128 128"><rect width="128" height="128" fill="#0f172a"/><rect x="24" y="24" width="80" height="80" fill="#38bdf8"/></svg>"##;
    let (png1, _, _) = rasterize_svg_to_png_bytes(svg1, 1.0).unwrap();
    let (png2, _, _) = rasterize_svg_to_png_bytes(svg2, 1.0).unwrap();
    let img1 = out_dir.join("phase28_a.png");
    let img2 = out_dir.join("phase28_b.png");
    std::fs::write(&img1, &png1).unwrap();
    std::fs::write(&img2, &png2).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    cfg.save(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let _s1 = store
        .create_session("Phase28Flow", DEFAULT_OLLAMA_URL, "qwen3:latest")
        .unwrap();

    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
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
            app.layout.sidebar_open = false;
            app.workspace.dir_input.update(cx, |inp, cx| {
                inp.set_value(ws_dir.to_string_lossy().to_string(), window, cx);
            });
            app.attach_workspace_from_input(window, cx);
            app.set_collage_mode(true, cx);
            app.deck.scope = DeckScope::All;
            app.layout.doc_col_open = true;
            app.open_workspace_doc("notes.md", Some(window), cx);
            app.deck.items = vec![
                DeckItem {
                    path: img1.clone(),
                    thumb_path: Some(img1.clone()),
                    rel_key: "phase28_a.png".to_string(),
                    filename: "phase28_a.png".to_string(),
                    session_folder: String::new(),
                    mtime_secs: 2,
                    size_bytes: png1.len() as u64,
                    starred: false,
                    in_trash: false,
                    meta_loaded: true,
                    meta: PngComfyMeta {
                        workflow: "sdxl-base".to_string(),
                        prompt_text: "golden lantern over misty harbor".to_string(),
                        width: 128,
                        height: 128,
                        ..PngComfyMeta::default()
                    },
                },
                DeckItem {
                    path: img2.clone(),
                    thumb_path: Some(img2.clone()),
                    rel_key: "phase28_b.png".to_string(),
                    filename: "phase28_b.png".to_string(),
                    session_folder: String::new(),
                    mtime_secs: 1,
                    size_bytes: png2.len() as u64,
                    starred: false,
                    in_trash: false,
                    meta_loaded: true,
                    meta: PngComfyMeta {
                        workflow: "sdxl-base".to_string(),
                        prompt_text: "cobalt lighthouse in rain".to_string(),
                        width: 128,
                        height: 128,
                        ..PngComfyMeta::default()
                    },
                },
            ];
            app.deck.selected_idx = Some(0);
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);

        // 1. Expand / Contract Deck, Results, Document, Prompt + Alt+F restore with zero drift
        let orig_doc_w = app_entity.read(cx).layout.doc_width;
        let orig_prompt_h = app_entity.read(cx).layout.prompt_height;
        let body_bounds = window.find("jinrai-workspace-body").bounds();

        window.click("deck-expand-btn", cx);
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.maximized_pane,
            Some(MaximizedPane::Deck)
        );
        let deck_max_bounds = window.find("jinrai-deck-pane").bounds();
        assert!(
            f32::from(deck_max_bounds.size.width) >= f32::from(body_bounds.size.width) - 4.0,
            "Expanded Deck should fill workspace body width"
        );
        assert!(
            app_entity.read(cx).deck_grid_cols() >= 4,
            "Expanded Deck should reflow to 4+ columns"
        );

        // Alt+F restores exact split widths without drift
        window.press("alt-f", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.maximized_pane, None);
        assert!((app_entity.read(cx).layout.doc_width - orig_doc_w).abs() < 0.5);
        assert!((app_entity.read(cx).layout.prompt_height - orig_prompt_h).abs() < 0.5);

        // Expand & restore Results, Document, and Prompt
        window.click("results-expand-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.maximized_pane,
            Some(MaximizedPane::Results)
        );
        window.press("alt-f", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.maximized_pane, None);

        window.click("doc-expand-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.maximized_pane,
            Some(MaximizedPane::Document)
        );
        window.press("alt-f", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.maximized_pane, None);

        window.click("prompt-expand-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.maximized_pane,
            Some(MaximizedPane::Prompt)
        );
        window.click("prompt-expand-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.maximized_pane, None);

        // 2. Full-area drag resize past old 920px (doc_width) and 560px (prompt_height) caps
        let doc_bar = window.find("doc-resize-bar").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: doc_bar,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: point(body_bounds.origin.x + px(140.), doc_bar.y),
                pressed_button: Some(MouseButton::Left),
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: point(body_bounds.origin.x + px(140.), doc_bar.y),
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).layout.doc_width > 1000.0,
            "doc_width should resize past old 920px cap, got {}",
            app_entity.read(cx).layout.doc_width
        );

        // Restore comfortable width before testing Prompt vertical resize
        app_entity.update(cx, |app, cx| {
            app.layout.doc_width = 520.0;
            cx.notify();
        });
        window.render_frame(cx);

        let prompt_bar = window.find("prompt-resize-bar").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: prompt_bar,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: point(prompt_bar.x, body_bounds.origin.y + px(100.)),
                pressed_button: Some(MouseButton::Left),
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: point(prompt_bar.x, body_bounds.origin.y + px(100.)),
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).layout.prompt_height > 580.0,
            "prompt_height should resize past old 560px cap, got {}",
            app_entity.read(cx).layout.prompt_height
        );

        app_entity.update(cx, |app, cx| {
            app.layout.prompt_height = 170.0;
            cx.notify();
        });
        window.render_frame(cx);

        // 3. Streamlined Inspect `⋯` opens unified image context menu (with Copy Image, Set Active, Open Moodboard)
        app_entity.update(cx, |app, cx| {
            app.set_deck_view(DeckViewMode::Inspect, cx);
        });
        window.render_frame(cx);
        window.click("deck-inspect-more", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-image-context-menu").visible());
        assert!(window.find("img-ctx-copy-image").visible());
        assert!(window.find("img-ctx-set-active").visible());
        assert!(window.find("img-ctx-open-moodboard").visible());

        // Click "Open Moodboard" -> opens moodboard.md in Document pane
        window.click("img-ctx-open-moodboard", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_context_menu.is_none());
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some(MOODBOARD_FILENAME)
        );

        // Compare Swap A ↔ B in unified context menu
        app_entity.update(cx, |app, cx| {
            app.deck.compare_a = Some(img1.clone());
            app.deck.compare_b = Some(img2.clone());
            app.set_deck_view(DeckViewMode::Compare, cx);
            app.open_image_context_menu(img1.clone(), point(px(700.), px(260.)), false, window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("img-ctx-cmp-swap").visible());
        window.click("img-ctx-cmp-swap", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).deck.compare_a.as_ref(), Some(&img2));
        assert_eq!(app_entity.read(cx).deck.compare_b.as_ref(), Some(&img1));

        // Matrix recent renders strip supports right-click unified context menu
        app_entity.update(cx, |app, cx| {
            app.set_deck_view(DeckViewMode::Matrix, cx);
        });
        window.render_frame(cx);
        let matrix_thumb_pt = window.find("deck-matrix-recent-0").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: matrix_thumb_pt,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("jinrai-image-context-menu").visible());
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_context_menu.is_none());

        // 4. Word-Web right-click context menu inserts word into Prompt
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| ed.set_value("", window, cx));
            app.open_word_in_deck_web("storm".to_string(), Some(window), cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);
        let seed_pt = window.find("deck-web-seed-node").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: seed_pt,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("jinrai-wordweb-context-menu").visible());
        window.click("ww-ctx-insert", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.word_web_context_menu.is_none());
        assert!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .value()
                .to_lowercase()
                .contains("storm"),
            "ww-ctx-insert should insert the Word-Web word into Prompt"
        );

        // 5. Spark right-click context menu + Spark Deck-focused keyboard shortcuts (no bleed into Prompt!)
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| ed.set_value("", window, cx));
            app.set_deck_view(DeckViewMode::Spark, cx);
        });
        window.render_frame(cx);
        let spark_pt = window.find("deck-spark-card-0").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: spark_pt,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("jinrai-spark-context-menu").visible());
        window.click("spark-ctx-pin", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).lexicon.spark_pinned[0]);

        // Focus Deck pane and press `2` -> pins Spark card 1 without leaking '2' into Prompt
        app_entity.update(cx, |app, cx| {
            app.deck.focus_handle.focus(window, cx);
        });
        window.render_frame(cx);
        window.press("2", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).lexicon.spark_pinned[1]);
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).value(), "");

        // 6. Gallery & Lightbox single-key shortcuts (`f`, `right`, `enter`, `left`, `escape`)
        app_entity.update(cx, |app, cx| {
            app.set_deck_view(DeckViewMode::Grid, cx);
            app.deck.selected_idx = Some(0);
            app.deck.focus_handle.focus(window, cx);
        });
        window.render_frame(cx);
        window.press("f", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).deck.stars.contains("phase28_a.png"));
        assert_eq!(app_entity.read(cx).prompt.input.read(cx).value(), "");

        let idx_before_right = app_entity.read(cx).deck.selected_idx.unwrap();
        let len_items = app_entity.read(cx).deck.items.len();
        assert_eq!(len_items, 2);
        let expected_next_idx = (idx_before_right + 1) % len_items;
        let expected_prev_path = app_entity.read(cx).deck.items[idx_before_right].path.clone();
        let expected_next_path = app_entity.read(cx).deck.items[expected_next_idx].path.clone();

        window.press("right", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).deck.selected_idx,
            Some(expected_next_idx)
        );

        window.press("enter", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-image-lightbox").visible());
        assert_eq!(
            app_entity
                .read(cx)
                .overlays
                .image_lightbox
                .as_ref()
                .unwrap()
                .path,
            expected_next_path
        );

        // Step to previous image inside Lightbox via `left`
        window.press("left", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .overlays
                .image_lightbox
                .as_ref()
                .unwrap()
                .path,
            expected_prev_path
        );

        // Esc closes Lightbox
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_lightbox.is_none());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn comfy_render_queue_keeps_prompt_menus_matrix_active_and_drains_fifo(
    cx: &mut gpui_kit::TestAppContext,
) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    cx.background_executor.allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_comfy_queue_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let wf_dir = tmp_dir.join("workflows");
    let out_dir = tmp_dir.join("renders");
    std::fs::create_dir_all(&wf_dir).unwrap();
    std::fs::create_dir_all(&out_dir).unwrap();

    let wf_json = serde_json::json!({
        "3": { "class_type": "KSampler", "inputs": { "positive": ["6", 0], "seed": 1, "steps": 4, "cfg": 1.0 } },
        "6": { "class_type": "CLIPTextEncode", "inputs": { "text": "" } },
        "9": { "class_type": "SaveImage", "inputs": { "images": ["3", 0] } }
    })
    .to_string();
    std::fs::write(wf_dir.join("qwen-turbo.json"), &wf_json).unwrap();

    let seed_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><rect width="64" height="64" fill="#1e293b"/><circle cx="32" cy="32" r="20" fill="#38bdf8"/></svg>"##;
    let (seed_png, _, _) = rasterize_svg_to_png_bytes(seed_svg, 1.0).unwrap();
    let seed_img = out_dir.join("seed_render.png");
    std::fs::write(&seed_img, &seed_png).unwrap();

    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let recorded_payloads: Arc<std::sync::Mutex<Vec<String>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let gate_released = Arc::new(AtomicBool::new(false));
    let first_started = Arc::new(AtomicBool::new(false));

    let recorded_clone = recorded_payloads.clone();
    let gate_clone = gate_released.clone();
    let first_started_clone = first_started.clone();
    let png_for_server = seed_png.clone();

    let server_url = rt.block_on(async move {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let mut prompt_seq = 0usize;
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let rec = recorded_clone.clone();
                let gate = gate_clone.clone();
                let started = first_started_clone.clone();
                let png_bytes = png_for_server.clone();
                prompt_seq += 1;
                let seq = prompt_seq;
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 65536];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let first_line = req.lines().next().unwrap_or("");
                    if first_line.starts_with("POST /prompt") {
                        let header_end = req.find("\r\n\r\n").unwrap_or(req.len());
                        let body_str = if header_end + 4 <= req.len() {
                            req[header_end + 4..].to_string()
                        } else {
                            String::new()
                        };
                        rec.lock().unwrap().push(body_str);
                        let pid = format!("q-pid-{seq}");
                        let resp_body = format!(r#"{{"prompt_id":"{pid}"}}"#);
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            resp_body.len(),
                            resp_body
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                    } else if first_line.starts_with("GET /history/") {
                        started.store(true, Ordering::Relaxed);
                        while !gate.load(Ordering::Relaxed) {
                            tokio::time::sleep(Duration::from_millis(10)).await;
                        }
                        let pid = first_line
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/history/x")
                            .trim_start_matches("/history/");
                        let fname = format!("queued_{pid}.png");
                        let resp_body = format!(
                            r#"{{"{pid}":{{"outputs":{{"9":{{"images":[{{"filename":"{fname}","subfolder":"","type":"output"}}]}}}}}}}}"#
                        );
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            resp_body.len(),
                            resp_body
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                    } else if first_line.starts_with("GET /view") {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            png_bytes.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes()).await;
                        let _ = sock.write_all(&png_bytes).await;
                    } else {
                        let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        let _ = sock.write_all(resp.as_bytes()).await;
                    }
                });
            }
        });
        format!("http://{addr}")
    });

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.url = server_url.clone();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
        let view = cx.new(|cx| {
            let mut app =
                JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx);
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.comfy.diffusion_enabled = true;
            app.comfy.active_workflow = Some("qwen-turbo".to_string());
            app.set_collage_mode(true, cx);
            app.deck.scope = DeckScope::All;
            app.deck.items = vec![DeckItem {
                path: seed_img.clone(),
                thumb_path: Some(seed_img.clone()),
                rel_key: "seed_render.png".to_string(),
                filename: "seed_render.png".to_string(),
                session_folder: String::new(),
                mtime_secs: 1,
                size_bytes: seed_png.len() as u64,
                starred: false,
                in_trash: false,
                meta_loaded: true,
                meta: PngComfyMeta {
                    workflow: "qwen-turbo".to_string(),
                    prompt_text: "queued-from-context-menu copper owl".to_string(),
                    width: 64,
                    height: 64,
                    ..PngComfyMeta::default()
                },
            }];
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    // 1. Kick off render #1 via Prompt direct-comfy button
    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.comfy.url_input.update(cx, |ed, cx| {
                ed.set_value(server_url.clone(), window, cx);
            });
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("render-one amber dragon", window, cx);
            });
        });
        window.render_frame(cx);
        window.click("direct-comfy-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.busy);
        assert!(!app_entity.read(cx).llm.busy);

        // Prompt buttons STAY visible while ComfyUI is rendering (never removed!)
        assert!(window.find("direct-comfy-btn").visible());
        assert!(window.find("jinrai-intent-pill").visible());
        assert!(window.find("send-btn").visible());
        assert!(window.find("stop-btn").visible());

        // 2. Queue render #2 directly from Prompt while render #1 is in flight!
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("render-two silver wolf", window, cx);
            });
        });
        window.render_frame(cx);
        window.click("direct-comfy-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).comfy.queue.len(), 1);
        assert!(window.find("comfy-queue-badge").visible());

        // 3. Queue render #3 from Image Context Menu ("Queue Re-render") while busy!
        app_entity.update(cx, |app, cx| {
            app.open_image_context_menu(seed_img.clone(), point(px(640.), px(240.)), false, window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("img-ctx-rerender").visible());
        window.click("img-ctx-rerender", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).comfy.queue.len(), 2);

        // 4. Queue render #4 from Spark Context Menu ("Queue in ComfyUI") while busy!
        app_entity.update(cx, |app, cx| {
            app.set_deck_view(DeckViewMode::Spark, cx);
        });
        window.render_frame(cx);
        let spark_pt = window.find("deck-spark-card-0").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: spark_pt,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            window.find("spark-ctx-render").visible(),
            "Spark context menu must keep Render/Queue in ComfyUI visible while rendering"
        );
        window.click("spark-ctx-render", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).comfy.queue.len(), 3);

        // 5. Matrix Run button stays enabled while ComfyUI is busy ("Queue Matrix")
        app_entity.update(cx, |app, cx| {
            app.set_deck_view(DeckViewMode::Matrix, cx);
        });
        window.render_frame(cx);
        assert!(window.find("deck-matrix-run-btn").visible());
    })
    .unwrap();

    // Release mock server gate and let all 4 renders drain strictly sequentially in FIFO order!
    gate_released.store(true, Ordering::Relaxed);
    for _ in 0..300 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let done = cx.read(|cx| {
            let app = app_entity.read(cx);
            !app.comfy.busy && app.comfy.queue.is_empty()
        });
        if done {
            break;
        }
    }

    cx.read(|cx| {
        let app = app_entity.read(cx);
        assert!(!app.comfy.busy, "queue should finish draining");
        assert!(app.comfy.queue.is_empty());
        let comfy_turns: Vec<&TurnRecord> = app
            .turns
            .iter()
            .filter(|t| t.kind == TurnKind::ComfyRender)
            .collect();
        assert_eq!(
            comfy_turns.len(),
            4,
            "all 4 renders (1 active + 3 queued) should complete; got {}",
            comfy_turns.len()
        );
    });

    // Verify exact FIFO payload order received by the mock ComfyUI server!
    let payloads = recorded_payloads.lock().unwrap().clone();
    assert_eq!(payloads.len(), 4);
    assert!(payloads[0].contains("render-one amber dragon"));
    assert!(payloads[1].contains("render-two silver wolf"));
    assert!(payloads[2].contains("queued-from-context-menu copper owl"));

    // 6. Verify clicking `comfy-queue-badge` opens Timeline strip (non-destructive!) and `timeline-clear-queue-btn` clears ONLY waiting queue items!
    gate_released.store(false, Ordering::Relaxed);
    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.render_in_comfy("batch-a".to_string(), RenderOverrides::default(), None, cx);
            app.render_in_comfy("batch-b-clear-me".to_string(), RenderOverrides::default(), None, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.busy);
        assert_eq!(app_entity.read(cx).comfy.queue.len(), 1);
        assert!(!app_entity.read(cx).layout.timeline_open, "Timeline must stay folded when queueing (zero CLS)");
        assert!(window.find("comfy-queue-badge").visible());
        window.click("comfy-queue-badge", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.timeline_open, "Clicking +N queued opens Timeline & Queue strip");
        assert_eq!(app_entity.read(cx).comfy.queue.len(), 1, "Opening Timeline must not wipe the queue");
        assert!(window.find("jinrai-timeline-strip").visible());
        window.click("timeline-clear-queue-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.busy, "clearing queue must keep active render running");
        assert!(app_entity.read(cx).comfy.queue.is_empty());
    })
    .unwrap();

    gate_released.store(true, Ordering::Relaxed);
    for _ in 0..200 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
        if cx.read(|cx| !app_entity.read(cx).comfy.busy) {
            break;
        }
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase28b_foldable_timeline_strip_granular_queue_and_fork_branching(
    cx: &mut gpui_kit::TestAppContext,
) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    cx.background_executor.allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_phase28b_timeline_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let wf_dir = tmp_dir.join("workflows");
    let out_dir = tmp_dir.join("renders");
    std::fs::create_dir_all(&wf_dir).unwrap();
    std::fs::create_dir_all(&out_dir).unwrap();

    let wf_json = serde_json::json!({
        "3": { "class_type": "KSampler", "inputs": { "positive": ["6", 0], "seed": 1, "steps": 4, "cfg": 1.0 } },
        "6": { "class_type": "CLIPTextEncode", "inputs": { "text": "" } },
        "9": { "class_type": "SaveImage", "inputs": { "images": ["3", 0] } }
    })
    .to_string();
    std::fs::write(wf_dir.join("qwen-turbo.json"), &wf_json).unwrap();

    let seed_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><rect width="64" height="64" fill="#1e293b"/><circle cx="32" cy="32" r="20" fill="#f59e0b"/></svg>"##;
    let (seed_png, _, _) = rasterize_svg_to_png_bytes(seed_svg, 1.0).unwrap();

    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let recorded_payloads: Arc<std::sync::Mutex<Vec<String>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let gate_released = Arc::new(AtomicBool::new(false));

    let recorded_clone = recorded_payloads.clone();
    let gate_clone = gate_released.clone();
    let png_for_server = seed_png.clone();

    let server_url = rt.block_on(async move {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let mut prompt_seq = 0usize;
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let rec = recorded_clone.clone();
                let gate = gate_clone.clone();
                let png_bytes = png_for_server.clone();
                prompt_seq += 1;
                let seq = prompt_seq;
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 65536];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let first_line = req.lines().next().unwrap_or("");
                    if first_line.starts_with("POST /prompt") {
                        let header_end = req.find("\r\n\r\n").unwrap_or(req.len());
                        let body_str = if header_end + 4 <= req.len() {
                            req[header_end + 4..].to_string()
                        } else {
                            String::new()
                        };
                        rec.lock().unwrap().push(body_str);
                        let pid = format!("tl-pid-{seq}");
                        let resp_body = format!(r#"{{"prompt_id":"{pid}"}}"#);
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            resp_body.len(),
                            resp_body
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                    } else if first_line.starts_with("GET /history/") {
                        while !gate.load(Ordering::Relaxed) {
                            tokio::time::sleep(Duration::from_millis(10)).await;
                        }
                        let pid = first_line
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/history/x")
                            .trim_start_matches("/history/");
                        let fname = format!("tl_{pid}.png");
                        let resp_body = format!(
                            r#"{{"{pid}":{{"outputs":{{"9":{{"images":[{{"filename":"{fname}","subfolder":"","type":"output"}}]}}}}}}}}"#
                        );
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            resp_body.len(),
                            resp_body
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                    } else if first_line.starts_with("GET /view") {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            png_bytes.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes()).await;
                        let _ = sock.write_all(&png_bytes).await;
                    } else {
                        let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        let _ = sock.write_all(resp.as_bytes()).await;
                    }
                });
            }
        });
        format!("http://{addr}")
    });

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.url = server_url.clone();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
        let view = cx.new(|cx| {
            let mut app =
                JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx);
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.comfy.diffusion_enabled = true;
            app.comfy.active_workflow = Some("qwen-turbo".to_string());
            let sid = app.active_session_id.clone();
            let _ = app.store.append_turn(&sid, "user", "Draw an amber fox in mist", "", "");
            let _ = app.store.append_turn_with_kind(
                &sid,
                "assistant",
                "```prompt\namber fox standing on mossy stone in mist\n```",
                "",
                "qwen3:latest",
                TurnKind::DrawPrompt,
            );
            app.turns = app.store.list_turns(&sid).unwrap_or_default();
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("toggle-timeline").visible());
        assert!(!app_entity.read(cx).layout.timeline_open);
        assert!(window.try_find("jinrai-timeline-strip").is_none());

        // 1. Queue 3 renders (1 active + 2 waiting) while Timeline stays folded (zero CLS!)
        let (q1_id, q2_id) = app_entity.update(cx, |app, cx| {
            app.comfy.url_input.update(cx, |ed, cx| {
                ed.set_value(server_url.clone(), window, cx);
            });
            app.render_in_comfy("active-render-alpha".to_string(), RenderOverrides::default(), None, cx);
            app.render_in_comfy("queued-render-beta".to_string(), RenderOverrides::default(), None, cx);
            app.render_in_comfy("queued-render-gamma".to_string(), RenderOverrides::default(), None, cx);
            (app.comfy.queue[0].id, app.comfy.queue[1].id)
        });
        window.render_frame(cx);
        assert!(!app_entity.read(cx).layout.timeline_open);
        assert!(window.find("comfy-queue-badge").visible());
        let results_md = app_entity.read(cx).build_transcript_markdown();
        assert!(results_md.contains("Up Next (2):"));
        assert!(results_md.contains(&format!("jinrai://comfy-queue-drop/{q1_id}")));
        assert!(results_md.contains(&format!("jinrai://comfy-queue-bump/{q2_id}")));

        // 2. Toggle open via real keyboard shortcut Ctrl+Shift+B!
        window.press("ctrl-shift-b", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.timeline_open);
        assert!(window.find("jinrai-timeline-strip").visible());
        assert!(window.find("timeline-scroll-left-btn").visible());
        assert!(window.find("timeline-jump-now-btn").visible());
        assert!(window.find("timeline-scroll-right-btn").visible());
        assert!(window.find("jinrai-timeline-playhead").visible());
        assert!(window.find(SharedString::from(format!("timeline-queue-{q1_id}"))).visible());
        assert!(window.find(SharedString::from(format!("timeline-queue-{q2_id}"))).visible());

        // Vertical bounds check: cards & playhead must fit cleanly inside track above the horizontal scrollbar
        let track_b = window.find("jinrai-timeline-track").bounds();
        let ph_b = window.find("jinrai-timeline-playhead").bounds();
        let q1_b = window
            .find(SharedString::from(format!("timeline-queue-{q1_id}")))
            .bounds();
        assert!(
            ph_b.size.height >= px(80.) && ph_b.bottom() <= track_b.bottom() - px(8.),
            "Playhead card must fit vertically inside track above scrollbar (card={ph_b:?}, track={track_b:?})"
        );
        assert!(
            q1_b.size.height >= px(80.) && q1_b.bottom() <= track_b.bottom() - px(8.),
            "Queue card must fit vertically inside track above scrollbar (card={q1_b:?}, track={track_b:?})"
        );

        // 3. Per-item Bump to Next (#2 -> #1) via real button click!
        window.click(SharedString::from(format!("timeline-q-bump-{q2_id}")), cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).comfy.queue[0].id, q2_id);
        assert_eq!(app_entity.read(cx).comfy.queue[1].id, q1_id);

        // 4. Per-item Drop removes ONLY q1_id (leaves q2_id & active render intact!)
        window.click(SharedString::from(format!("timeline-q-drop-{q1_id}")), cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).comfy.queue.len(), 1);
        assert_eq!(app_entity.read(cx).comfy.queue[0].id, q2_id);
        assert!(app_entity.read(cx).comfy.busy);

        // 5. Filter pills filter Past Milestones cleanly
        window.click("timeline-filter-queue", cx);
        window.render_frame(cx);
        assert!(window.try_find("timeline-past-0").is_none());
        assert!(window.find(SharedString::from(format!("timeline-queue-{q2_id}"))).visible());

        window.click("timeline-filter-all", cx);
        window.render_frame(cx);
        assert!(window.find("timeline-past-0").visible());
        assert!(window.find("timeline-past-1").visible());

        // 6. Pause queue toggle
        window.click("timeline-pause-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.queue_paused);
        window.click("timeline-pause-btn", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).comfy.queue_paused);

        // 7. Right-click past milestone -> non-destructive Restore Prompt & Fork Session!
        let orig_sid = app_entity.read(cx).active_session_id.clone();
        let orig_session_count = app_entity.read(cx).sessions.len();
        let past_pt = window.find("timeline-past-1").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: past_pt,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("jinrai-timeline-context-menu").visible());
        window.click("tl-ctx-restore-prompt", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .value()
                .contains("amber fox standing on mossy stone")
        );

        // Right-click again and Fork Session from Here (non-destructive branch!)
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: past_pt,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.click("tl-ctx-fork", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-fork-turn-panel").visible());
        assert_eq!(app_entity.read(cx).sessions.len(), orig_session_count);
        window.click("fork-turn-confirm", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).sessions.len(), orig_session_count + 1);
        assert_ne!(app_entity.read(cx).active_session_id, orig_sid);

        // 8. Horizontal scrolling + click-to-jump (scrolls Results & opens Deck/Doc without clobbering Prompt!)
        let render_img_path = out_dir.join("timeline_jump_render.png");
        std::fs::write(&render_img_path, &seed_png).unwrap();
        let render_md = format!(
            "![render](file://{})\n\n> *lantern in winter fog*",
            render_img_path.to_string_lossy()
        );
        app_entity.update(cx, |app, cx| {
            app.layout.collage_mode = false;
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("my unsent draft — do not clobber", window, cx);
            });
            let sid = app.active_session_id.clone();
            for n in 1..=12 {
                let _ = app.store.append_turn(
                    &sid,
                    "user",
                    &format!("Milestone turn #{n} with several words of context for scrolling"),
                    "",
                    "",
                );
            }
            let _ = app.store.append_turn_with_kind(
                &sid,
                "assistant",
                &render_md,
                "",
                "ComfyUI (qwen-turbo)",
                TurnKind::ComfyRender,
            );
            app.turns = app.store.list_turns(&sid).unwrap_or_default();
            app.sync_results_views(Some(window), cx);
            app.layout.timeline_scroll_to_end.set(true);
            cx.notify();
        });
        window.render_frame(cx);
        window.render_frame(cx);
        let max_x: f32 = app_entity.read(cx).layout.timeline_scroll.max_offset().x.into();
        assert!(
            max_x > 100.0,
            "12+ timeline cards in 1440px window must have horizontal scroll range (got max_x={max_x})"
        );
        let x_at_end: f32 = app_entity.read(cx).layout.timeline_scroll.offset().x.into();
        assert!(
            x_at_end < -50.0,
            "Opening/updating timeline should auto-scroll near NOW playhead (got x={x_at_end})"
        );

        // Click the ComfyRender milestone (last past card) -> opens Collage + Deck Inspect automatically
        // AND preserves the unsent Prompt draft!
        let render_card_idx = app_entity.read(cx).turns.len() - 1;
        window.click(SharedString::from(format!("timeline-past-{render_card_idx}")), cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).layout.collage_mode,
            "Clicking a render milestone must open Collage / Deck automatically"
        );
        assert_eq!(app_entity.read(cx).deck.view, DeckViewMode::Inspect);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "my unsent draft — do not clobber",
            "Clicking a timeline card must never clobber the Prompt editor"
        );

        window.click("timeline-scroll-left-btn", cx);
        window.render_frame(cx);
        let x_after_left: f32 = app_entity.read(cx).layout.timeline_scroll.offset().x.into();
        assert!(
            x_after_left > x_at_end,
            "Clicking scroll-left button should move offset toward 0 (was {x_at_end}, now {x_after_left})"
        );
        window.press("home", cx);
        window.render_frame(cx);
        let x_home: f32 = app_entity.read(cx).layout.timeline_scroll.offset().x.into();
        assert!(x_home.abs() < 1.0, "Home key should jump to oldest milestone (x=0), got {x_home}");

        // Click Milestone #0 (oldest turn) -> scrolls Results to top without clobbering Prompt!
        window.click("timeline-past-0", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "my unsent draft — do not clobber"
        );
        assert!(
            f32::from(app_entity.read(cx).results.scroll.offset().y).abs() < 2.0,
            "Clicking Turn #1 milestone must scroll Results to the top"
        );

        window.click("timeline-jump-now-btn", cx);
        window.render_frame(cx);
        let x_jump_now: f32 = app_entity.read(cx).layout.timeline_scroll.offset().x.into();
        assert!(
            x_jump_now < -50.0,
            "Jump-to-NOW button should scroll back to NOW & Queue (got {x_jump_now})"
        );

        // 9. Expand & restore Timeline strip + fold with Ctrl+Shift+B
        window.click("timeline-expand-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.maximized_pane,
            Some(MaximizedPane::Timeline)
        );
        window.press("alt-f", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.maximized_pane, None);

        window.press("ctrl-shift-b", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).layout.timeline_open);
    })
    .unwrap();

    // Release gate so alpha + gamma (bumped, beta dropped!) drain cleanly in order
    gate_released.store(true, Ordering::Relaxed);
    for _ in 0..300 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
        if cx.read(|cx| {
            let app = app_entity.read(cx);
            !app.comfy.busy && app.comfy.queue.is_empty()
        }) {
            break;
        }
    }

    let payloads = recorded_payloads.lock().unwrap().clone();
    assert_eq!(payloads.len(), 2, "beta was dropped; only alpha & gamma should render");
    assert!(payloads[0].contains("active-render-alpha"));
    assert!(payloads[1].contains("queued-render-gamma"));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase29b_frictionless_setup_human_auth_key_mismatch_and_preflight(cx: &mut TestAppContext) {
    cx.background_executor.allow_parking();
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-phase29b-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");

    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.providers.global_online = false;
    cfg.providers.llm.push(LlmProviderConfig::preset_openai());
    let store = JinraiStore::open(&db_path).unwrap();
    let _ = store
        .create_session("FreshUser", DEFAULT_OLLAMA_URL, "")
        .unwrap();

    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.0), px(820.0)), |window, cx| {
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
            app.llm.models.clear();
            app.llm.selected_model.clear();
            app
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // 1. Calm first-run setup card appears when session is empty and no models are connected
        assert!(window.find("jinrai-empty-setup-card").visible());
        assert!(window.find("welcome-open-providers-btn").visible());

        // Clicking Configure Providers opens the modal cleanly
        window.click("welcome-open-providers-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.modal_open);

        // 2. Load OpenAI preset: Protocol & Base URL stay collapsed behind Advanced toggle
        app_entity.update(cx, |app, cx| {
            app.load_provider_into_editor("openai", window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("provider-advanced-toggle").visible());
        assert!(window.try_find("provider-url-input").is_none());

        // Clicking Advanced expands Base URL & Name cleanly
        window.click("provider-advanced-toggle", cx);
        window.render_frame(cx);
        assert!(window.find("provider-url-input").visible());

        // 3. Pasting an Anthropic key into OpenAI surfaces mismatch banner + 1-click Move button
        app_entity.update(cx, |app, cx| {
            app.llm.provider_key_input.update(cx, |inp, cx| {
                inp.set_value("  \"sk-ant-api03-phase29b-test\"  ".to_string(), window, cx);
            });
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("provider-key-mismatch-banner").visible());
        window.click("provider-key-mismatch-switch", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).llm.provider_edit_id, "anthropic");
        assert_eq!(
            app_entity.read(cx).llm.secrets.raw_llm_key("anthropic"),
            "sk-ant-api03-phase29b-test"
        );
        assert!(window.try_find("provider-key-mismatch-banner").is_none());

        // 4. Testing Anthropic while Global Online is OFF shows 4-step Preflight Card + inline Unlock button
        window.click("provider-test-btn", cx);
        window.render_frame(cx);
    })
    .unwrap();

    for _ in 0..80 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(15));
        if cx.read(|cx| app_entity.read(cx).llm.provider_preflight.is_some()) {
            break;
        }
    }

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("provider-preflight-card").visible());
        assert!(window.find("provider-unlock-and-test-btn").visible());
        assert!(
            app_entity
                .read(cx)
                .llm
                .provider_preflight
                .as_ref()
                .unwrap()
                .needs_online_unlock
        );

        // 5. Deleting a provider via the top-row red Delete button opens a confirmation popup first;
        // Cancel / Esc keeps the provider & Providers modal open; Confirm permanently removes it!
        assert!(window.find("provider-delete-btn").visible());
        let count_before_del = app_entity.read(cx).config.providers.llm.len();
        window.click("provider-delete-btn", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-del-provider-panel").visible());
        assert_eq!(
            app_entity.read(cx).config.providers.llm.len(),
            count_before_del,
            "Provider must NOT be deleted before confirmation"
        );
        // Esc dismisses ONLY the confirmation popup, leaving Providers modal open and provider intact
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-del-provider-panel").is_none());
        assert!(app_entity.read(cx).comfy.modal_open);
        assert_eq!(app_entity.read(cx).config.providers.llm.len(), count_before_del);

        // Open again and click Cancel -> same safety invariant
        window.click("provider-delete-btn", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-del-provider-panel").visible());
        window.click("del-provider-cancel", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-del-provider-panel").is_none());
        assert_eq!(app_entity.read(cx).config.providers.llm.len(), count_before_del);

        // Open a third time and click red Delete confirm -> removes provider cleanly
        window.click("provider-delete-btn", cx);
        window.render_frame(cx);
        window.click("del-provider-confirm", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-del-provider-panel").is_none());
        assert!(app_entity.read(cx).comfy.modal_open);
        assert_eq!(
            app_entity.read(cx).config.providers.llm.len(),
            count_before_del - 1
        );

        // 6. Switching to ComfyUI tab exposes 1-click Import JSON & Open Folder controls
        window.click("providers-tab-comfy", cx);
        window.render_frame(cx);
        assert!(window.find("comfy-wf-import-btn").visible());
        assert!(window.find("comfy-wf-open-folder-btn").visible());
        assert!(window.find("comfy-out-open-btn").visible());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase30b_providers_reorder_default_local_presets_host_chips_and_discovery(
    cx: &mut TestAppContext,
) {
    cx.background_executor.allow_parking();
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-smart-providers-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&tmp_dir.join("jinrai.db")).unwrap();
    let _sess = store
        .create_session("SmartProviders", "http://127.0.0.1:11434", "")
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

    let alt_a = if cfg!(target_os = "macos") {
        "cmd-alt-a"
    } else {
        "alt-a"
    };

    cx.update_window(window_handle.into(), |_, window, cx| {
        // 1. Open Providers via Alt+A
        window.press(alt_a, cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.modal_open);
        assert!(window.find("provider-discovery-card").visible());

        // Seed deterministic subnet & add two local presets (`llama-server`, `lmstudio`)
        app_entity.update(cx, |app, cx| {
            app.stop_provider_discovery(cx);
            app.llm.local_subnet =
                LocalSubnetInfo::from_ipv4(std::net::Ipv4Addr::new(192, 168, 77, 12));
            app.add_provider_preset(LlmProviderConfig::preset_llama_server(), window, cx);
            app.add_provider_preset(LlmProviderConfig::preset_lmstudio(), window, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).config.providers.llm.len(), 3);
        assert_eq!(app_entity.read(cx).config.providers.llm[2].id, "lmstudio");
        assert_eq!(
            app_entity.read(cx).config.providers.llm[1].base_url,
            "http://127.0.0.1:8080/v1"
        );
        assert_eq!(
            app_entity.read(cx).config.providers.llm[2].base_url,
            "http://127.0.0.1:1234/v1"
        );

        // 2. Click real Move Up (`↑`) twice to promote `lmstudio` to #1, then Move Down (`↓`) once
        window.click("provider-move-up-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).config.providers.llm[1].id, "lmstudio");
        window.click("provider-move-up-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).config.providers.llm[0].id, "lmstudio");
        window.click("provider-move-down-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).config.providers.llm[1].id, "lmstudio");

        // 3. Click real Default (`★`) button -> sets default_llm_id to `lmstudio`
        window.click("provider-default-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).config.providers.default_llm_id,
            "lmstudio"
        );

        // 4. Click quick LAN subnet chip & localhost chip -> preserves `:1234/v1`!
        assert!(window.find("provider-host-lan-btn").visible());
        window.click("provider-host-lan-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).llm.provider_url_input.read(cx).value().as_str(),
            "http://192.168.77.:1234/v1"
        );
        window.click("provider-host-local-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).llm.provider_url_input.read(cx).value().as_str(),
            "http://127.0.0.1:1234/v1"
        );

        // 5. Discovery result row -> 1-click `+ Add` adds discovered LAN server cleanly
        app_entity.update(cx, |app, cx| {
            app.llm.discovery_kind = DiscoveryTargetKind::Llm;
            app.llm.discovery_busy = false;
            app.llm.discovery_results = vec![DiscoveredServer {
                kind: DiscoveryTargetKind::Llm,
                server_kind: "Ollama".to_string(),
                protocol: LlmProtocol::Ollama,
                base_url: "http://192.168.77.50:11434".to_string(),
                host: "192.168.77.50".to_string(),
                port: 11434,
                is_localhost: false,
                model_count: Some(4),
                sample_model: Some("gemma4:e4b".to_string()),
                detail: "4 models • gemma4:e4b".to_string(),
            }];
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("provider-disc-add-0").visible());
        window.click("provider-disc-add-0", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .config
                .providers
                .llm
                .iter()
                .any(|p| p.base_url == "http://192.168.77.50:11434" && p.protocol == LlmProtocol::Ollama),
            "1-click Add on discovered LAN Ollama must create provider profile"
        );

        // 5b. Per-provider Timeout dropdown + −/+ steppers are visible and persist per LLM provider
        assert!(window.find("provider-timeout-select").visible());
        assert!(window.find("provider-timeout-dec").visible());
        assert!(window.find("provider-timeout-inc").visible());
        // Local provider Auto is 180s -> clicking `+` steps to 300s immediately
        window.click("provider-timeout-inc", cx);
        window.render_frame(cx);
        let edited_llm_id = app_entity.read(cx).llm.provider_edit_id.clone();
        assert_eq!(
            app_entity
                .read(cx)
                .config
                .providers
                .find_by_id(&edited_llm_id)
                .and_then(|p| p.timeout_secs),
            Some(300),
            "LLM provider Timeout `+` stepper must advance from Auto (180s) to 300s and persist"
        );
        // Opening the searchable Timeout picker allows typing any custom second count (e.g. 420)
        window.click("provider-timeout-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::ProviderTimeout)
        );
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input.update(cx, |inp, cx| {
                inp.set_value("420".to_string(), window, cx);
            });
            app.recompute_picker_matches(cx);
        });
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .config
                .providers
                .find_by_id(&edited_llm_id)
                .and_then(|p| p.timeout_secs),
            Some(420),
            "LLM provider Timeout dropdown must accept custom numeric filter entries"
        );

        // 6. Switch to ComfyUI tab -> add LAN server, reorder (`↑`), pin Default (`★`), check discovery card & timeout
        window.click("providers-tab-comfy", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.stop_provider_discovery(cx);
            let mut lan = ComfyProviderConfig::preset_local("http://192.168.77.50:8188");
            lan.id = "comfy-lan".to_string();
            lan.name = "ComfyUI LAN".to_string();
            app.add_comfy_preset(lan, window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("comfy-discovery-card").visible());
        assert!(window.find("comfy-host-lan-btn").visible());
        assert!(window.find("comfy-timeout-select").visible());
        assert!(window.find("comfy-timeout-inc").visible());
        // ComfyUI Auto is 600s -> clicking `+` steps to 900s; picking `Unlimited (∞)` sets 0
        window.click("comfy-timeout-inc", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .config
                .providers
                .find_comfy_by_id("comfy-lan")
                .and_then(|p| p.timeout_secs),
            Some(900),
            "ComfyUI Timeout `+` stepper must advance from Auto (600s) to 900s"
        );
        window.click("comfy-timeout-select", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input.update(cx, |inp, cx| {
                inp.set_value("Unlimited".to_string(), window, cx);
            });
            app.recompute_picker_matches(cx);
        });
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .config
                .providers
                .find_comfy_by_id("comfy-lan")
                .and_then(|p| p.timeout_secs),
            Some(0),
            "ComfyUI Timeout dropdown Unlimited option must persist timeout_secs = 0"
        );
        window.click("comfy-move-up-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).config.providers.comfy[0].id, "comfy-lan");
        window.click("comfy-default-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).config.providers.default_comfy_id,
            "comfy-lan"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn thinking_auto_toggles_by_model_capability_and_saves_session_pref(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_thinking_caps_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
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
        .create_session("Main", DEFAULT_OLLAMA_URL, "gemma4:26b")
        .unwrap();
    let s2 = store
        .create_session("Other", DEFAULT_OLLAMA_URL, "gemma4:26b")
        .unwrap();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
        let view = cx.new(|cx| {
            let mut app = JinraiApp::new(
                rt,
                cfg,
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
                    name: "llama3.2:latest".into(),
                    size_bytes: 0,
                    parameter_size: None,
                    quantization_level: None,
                    is_cloud: false,
                    supports_thinking: None,
                    supports_vision: None,
                },
                OllamaModelInfo {
                    name: "custom-writer:latest".into(),
                    size_bytes: 0,
                    parameter_size: None,
                    quantization_level: None,
                    is_cloud: false,
                    supports_thinking: Some(false),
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
        // Select session s1 explicitly so we test deterministic persistence
        app_entity.update(cx, |app, cx| app.select_session(s1.id.clone(), window, cx));
        window.render_frame(cx);

        // 1. Starts on thinking-capable model (`gemma4:26b`) -> Thinking ON
        assert_eq!(app_entity.read(cx).llm.selected_model, "gemma4:26b");
        assert!(app_entity.read(cx).llm.thinking_enabled);
        assert!(app_entity.read(cx).llm.session_thinking_pref);

        // 2. Pick non-thinking model (`llama3.2:latest`) via real Model picker -> auto-turns OFF
        //    without clobbering saved session preference!
        window.click("model-select", cx);
        window.render_frame(cx);
        window.click("picker-hit-1", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).llm.selected_model, "llama3.2:latest");
        assert!(
            !app_entity.read(cx).llm.thinking_enabled,
            "Selecting non-thinking model must auto-disable Thinking"
        );
        assert!(
            app_entity.read(cx).llm.session_thinking_pref,
            "Auto-disabling for non-thinking model must NOT overwrite saved session pref"
        );

        // Negative invariant: pressing Ctrl+Shift+T on non-thinking model cannot force it ON
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-shift-t"
            } else {
                "ctrl-shift-t"
            },
            cx,
        );
        window.render_frame(cx);
        assert!(!app_entity.read(cx).llm.thinking_enabled);

        // Also test catalog/probed `supports_thinking: Some(false)` on custom model name
        window.click("model-select", cx);
        window.render_frame(cx);
        window.click("picker-hit-2", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).llm.selected_model, "custom-writer:latest");
        assert!(!app_entity.read(cx).llm.thinking_enabled);

        // 3. Switch back to `gemma4:26b` -> Thinking automatically turns back ON!
        window.click("model-select", cx);
        window.render_frame(cx);
        window.click("picker-hit-0", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).llm.selected_model, "gemma4:26b");
        assert!(
            app_entity.read(cx).llm.thinking_enabled,
            "Switching back to thinking model must restore saved Thinking ON pref"
        );

        // 4. User explicitly toggles Thinking OFF on `gemma4:26b` -> saved to SQLite session!
        window.click("toggle-thinking", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).llm.thinking_enabled);
        assert!(!app_entity.read(cx).llm.session_thinking_pref);

        // Round-trip via non-thinking model and via another session -> stays OFF for s1!
        window.click("model-select", cx);
        window.render_frame(cx);
        window.click("picker-hit-1", cx);
        window.render_frame(cx);
        window.click("model-select", cx);
        window.render_frame(cx);
        window.click("picker-hit-0", cx);
        window.render_frame(cx);
        assert!(
            !app_entity.read(cx).llm.thinking_enabled,
            "User-saved Thinking OFF must stay OFF when returning to thinking model"
        );

        // Switch to s2 (still ON) and back to s1 (persisted OFF in SQLite)
        app_entity.update(cx, |app, cx| app.select_session(s2.id.clone(), window, cx));
        window.render_frame(cx);
        assert!(app_entity.read(cx).llm.thinking_enabled);
        app_entity.update(cx, |app, cx| app.select_session(s1.id.clone(), window, cx));
        window.render_frame(cx);
        assert!(
            !app_entity.read(cx).llm.thinking_enabled,
            "Reloading session s1 must preserve user-saved Thinking OFF"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn deck_gallery_session_switch_favorites_trash_and_rename_isolation(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_deck_sess_iso_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let out_dir = tmp_dir.join("renders");
    let dir_a = out_dir.join("Session_Alpha");
    let dir_b = out_dir.join("Session_Beta");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();

    // Minimal valid 1x1 PNG
    let png_bytes: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8,
        6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 0, 1, 0, 0, 5, 0,
        1, 13, 10, 45, 180, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    let img_a1 = dir_a.join("alpha_1.png");
    let img_a2 = dir_a.join("alpha_2.png");
    let img_b1 = dir_b.join("beta_1.png");
    std::fs::write(&img_a1, png_bytes).unwrap();
    std::fs::write(&img_a2, png_bytes).unwrap();
    std::fs::write(&img_b1, png_bytes).unwrap();

    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let s_a = store
        .create_session("Session Alpha", DEFAULT_OLLAMA_URL, "gemma4:26b")
        .unwrap();
    let s_b = store
        .create_session("Session Beta", DEFAULT_OLLAMA_URL, "gemma4:26b")
        .unwrap();
    store
        .append_turn(
            &s_a.id,
            "assistant",
            &format!("![alpha]({})", img_a1.display()),
            "",
            "ComfyUI",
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
        // Select Session Alpha, star alpha_1, trash alpha_2, set Compare A + Scope=All
        app_entity.update(cx, |app, cx| {
            app.select_session(s_a.id.clone(), window, cx);
            assert_eq!(app.deck.scope, DeckScope::Session);
            assert_eq!(app.deck.items.len(), 2);
            app.toggle_deck_star_by_key("Session_Alpha/alpha_1.png", cx);
            app.trash_deck_item_path(&img_a2, cx);
            assert_eq!(app.deck.trash_count, 1);
            app.deck.compare_a = Some(img_a1.clone());
            app.set_deck_scope(DeckScope::All, cx);
            assert_eq!(app.deck.items.len(), 2); // alpha_1 + beta_1
        });
        window.render_frame(cx);

        // Switch to Session Beta -> Scope MUST reset to Session, Compare MUST clear,
        // Favorites & Trash MUST NOT leak Session Alpha's items!
        app_entity.update(cx, |app, cx| {
            app.select_session(s_b.id.clone(), window, cx);
            assert_eq!(app.deck.scope, DeckScope::Session);
            assert!(app.deck.compare_a.is_none());
            assert_eq!(app.deck.items.len(), 1);
            assert_eq!(app.deck.items[0].filename, "beta_1.png");
            assert_eq!(app.deck.trash_count, 0);

            app.set_deck_scope(DeckScope::Starred, cx);
            assert_eq!(
                app.deck.items.len(),
                0,
                "Session Beta Favorites must NOT include Session Alpha stars"
            );
            app.set_deck_scope(DeckScope::Trash, cx);
            assert_eq!(
                app.deck.items.len(),
                0,
                "Session Beta Trash must NOT include Session Alpha trash"
            );
        });

        // Switch back to Session Alpha and rename it -> renders, star, trash, and turn image path MUST survive!
        app_entity.update(cx, |app, cx| {
            app.select_session(s_a.id.clone(), window, cx);
            assert_eq!(app.deck.items.len(), 1);
            assert_eq!(app.deck.trash_count, 1);
            app.start_rename_session(window, cx);
            app.rename_input.update(cx, |st, cx| {
                st.set_value("Renamed Studio".to_string(), window, cx);
            });
            app.commit_rename_session(window, cx);

            assert_eq!(app.deck.items.len(), 1);
            assert_eq!(app.deck.items[0].filename, "alpha_1.png");
            assert!(app.deck.items[0].starred, "star must migrate on session rename");
            assert_eq!(app.deck.trash_count, 1, "trash must migrate on session rename");
            assert!(
                app.turns
                    .iter()
                    .any(|t| t.content.contains("Renamed_Studio") && t.content.contains("alpha_1.png")),
                "Results turn image path must rewrite to migrated folder on session rename"
            );

            // Creating a brand-new session MUST clear manual_skills (e.g. moss/qwen-image) and
            // active_comfy_prompt / active_comfy_negative so the previous session's image prompt
            // or prompt-rewriter skill NEVER leaks into a fresh session!
            app.toggle_manual_skill("/tmp/fake-moss/SKILL.md".to_string(), cx);
            app.set_active_comfy_prompt(
                Some("A dramatic brass astrolabe in moonlight".to_string()),
                ActivePromptSource::User,
                cx,
            );
            app.comfy.active_negative = Some("blurry, lowres".to_string());
            assert!(!app.overlays.manual_skills.is_empty());
            assert!(app.comfy.active_prompt.is_some());

            app.create_new_session(window, cx);
            assert!(
                app.overlays.manual_skills.is_empty(),
                "new session must start with empty manual_skills (never leak previous session's skills)"
            );
            assert!(
                app.comfy.active_prompt.is_none(),
                "new session must clear active_comfy_prompt"
            );
            assert!(
                app.comfy.active_negative.is_none(),
                "new session must clear active_comfy_negative"
            );
        });
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn comfy_modal_installs_bundled_sample_workflows_without_overwriting_existing(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-sample-wf-ui-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let wf_dir = tmp_dir.join("comfy-workflows");
    std::fs::create_dir_all(&wf_dir).unwrap();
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
        app_entity.update(cx, |app, cx| {
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.open_providers_modal(ProvidersModalTab::ComfyUi, Some(window), cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.workflows.is_empty());

        // Real click on the Install Sample Templates button installs all 12 bundled templates
        window.click("comfy-wf-samples-btn", cx);
        window.render_frame(cx);
        let stems: Vec<String> = app_entity
            .read(cx)
            .comfy
            .workflows
            .iter()
            .map(|w| w.stem.clone())
            .collect();
        assert_eq!(
            stems,
            vec![
                "birefnet-cutout",
                "lama-remove",
                "moss-quality",
                "moss-turbo",
                "qwen-create-quality",
                "qwen-create-turbo",
                "qwen-edit-quality",
                "qwen-edit-turbo",
                "qwen-pose-quality",
                "qwen-pose-turbo",
                "sdxl-fooocus-inpaint",
                "sdxl-fooocus-remove",
            ]
        );

        // Second click reports already installed and never overwrites a customized file
        let custom_file = wf_dir.join("moss-turbo.json");
        let custom_body = std::fs::read_to_string(&custom_file)
            .unwrap()
            .replace("\"steps\": 4", "\"steps\": 7");
        std::fs::write(&custom_file, &custom_body).unwrap();
        window.click("comfy-wf-samples-btn", cx);
        window.render_frame(cx);
        assert!(
            std::fs::read_to_string(&custom_file)
                .unwrap()
                .contains("\"steps\": 7"),
            "Install Sample Templates must never overwrite customized user workflows"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase_1_2_comfy_image_prompt_linter_prompt_triage_and_results_card_pill(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-comfy-lint-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let wf_dir = tmp_dir.join("comfy-workflows");
    std::fs::create_dir_all(&wf_dir).unwrap();
    let _ = install_sample_comfy_workflows(&wf_dir);
    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let out_dir = tmp_dir.join("out");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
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
        // Setup workflows (qwen-quality active) and turn OFF prose grammar + Diffusion to verify
        // zero false positives on ordinary prose!
        app_entity.update(cx, |app, cx| {
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.set_session_comfy_workflow("qwen-quality", cx);
            app.comfy.diffusion_enabled = false;
            app.prompt.grammar_enabled = false;
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(
                    "Please generate an image of no blur (sharp:1.3) in 8k masterpiece.",
                    window,
                    cx,
                );
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).prompt.grammar_issues.is_empty(),
            "Comfy linter must NOT fire on ordinary prose when Diffusion is OFF"
        );

        // 1. Typing a multiline `/create-image\n...` draft activates workflow-aware Qwen linting on Line 2+
        //    even with grammar OFF (never linting Line 1 settings)!
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(
                    "/create-image qwen-quality 2mp\nPlease generate an image of a pitch black night alley with bright midday sunlight, soft boke, (sharp:1.3), and a sign that says OPEN LATE.",
                    window,
                    cx,
                );
                ed.set_selections(vec![(0..0, false)], cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        {
            let issues = &app_entity.read(cx).prompt.grammar_issues;
            assert!(
                issues.iter().any(|i| i.rule_name == "ComfyFillerWaste"),
                "Expected ComfyFillerWaste, got: {issues:?}"
            );
            assert!(issues.iter().any(|i| i.rule_name == "ComfyContradiction"));
            assert!(issues.iter().any(|i| i.rule_name == "ComfyTokenTypo"));
            assert!(issues.iter().any(|i| i.rule_name == "ComfyWeightSyntax"));
            assert!(issues.iter().any(|i| i.rule_name == "ComfyQwenUnquotedText"));
        }
        assert!(window.find("prompt-grammar-pill").visible());

        // 2. Real F8 opens Triage Walk Bar on the first Comfy lint issue and pressing '1' applies
        //    the non-destructive quick-fix (strips "Please generate an image of ")!
        window.press("f8", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.triage_open);
        window.press("1", cx);
        window.render_frame(cx);
        let after_fix = app_entity
            .read(cx)
            .prompt
            .input
            .read(cx)
            .value()
            .to_string();
        assert!(
            !after_fix.contains("Please generate an image of"),
            "Triage key '1' must apply Comfy quick-fix cleanly, got: {after_fix}"
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // 3. Switching active workflow to `moss-quality` activates MOSS weak-adjective craft check!
        app_entity.update(cx, |app, cx| {
            app.set_session_comfy_workflow("moss-quality", cx);
            app.comfy.diffusion_enabled = true;
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("A stunning 35mm photograph of rain on cedar.", window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .prompt
                .grammar_issues
                .iter()
                .any(|i| i.rule_name == "ComfyMossWeakAdjective"),
            "MOSS workflow must flag vague weak adjective 'stunning'"
        );

        // 4. LLM-generated ```prompt cards in Results:
        //    - Clean prompt card -> NO lint pill rendered (zero clutter)
        //    - Dirty prompt card -> amber `⚠ N` pill rendered; clicking it Yanks into Prompt & opens F8 Triage!
        let clean_body = "A clean Swiss poster on matte cream paper. Centered at the top, bold lettering reads \"8K NO ENTRY\".";
        let dirty_body = "A portrait with soft boke, (sharp:1.3), and without watermark.";
        let clean_hash = fnv1a_hash(clean_body);
        let dirty_hash = fnv1a_hash(dirty_body);
        app_entity.update(cx, |app, cx| {
            app.set_session_comfy_workflow("qwen-quality", cx);
            app.comfy.diffusion_enabled = false;
            app.prompt.input.update(cx, |ed, cx| ed.set_value("", window, cx));
            app.on_prompt_changed(cx);
            let sid = app.active_session_id.clone();
            let reply = format!(
                "Clean card:\n\n```prompt\n{clean_body}\n```\n\nDirty card:\n\n```prompt\n{dirty_body}\n```"
            );
            let t = app.store.append_turn(&sid, "assistant", &reply, "", "test").unwrap();
            app.turns.push(t);
            app.sync_results_views(Some(window), cx);
        });
        window.render_frame(cx);

        assert!(
            window
                .try_find(SharedString::from(format!("code-lint-{clean_hash:016x}")))
                .is_none(),
            "Clean ```prompt card must NOT show a lint warning pill"
        );
        let dirty_pill_id = SharedString::from(format!("code-lint-{dirty_hash:016x}"));
        assert!(
            window.find(dirty_pill_id.clone()).visible(),
            "Dirty ```prompt card must show the amber lint warning pill"
        );

        // Clicking the dirty card's `⚠ N` pill enters `/create-image` command mode with clean
        // plain-text prompt body in Prompt and opens F8 Triage immediately!
        window.click(dirty_pill_id, cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-armed-function-bar").visible());
        {
            let app = app_entity.read(cx);
            assert_eq!(
                app.prompt.armed_action.as_ref().map(|a| a.cmd),
                Some("/create-image"),
                "Clicking Results card lint pill must prime /create-image in command mode"
            );
            let val = app.prompt.input.read(cx).value().to_string();
            assert!(
                !val.starts_with('/') && val.contains("soft boke"),
                "Clicking Results card lint pill must put clean prompt body in Prompt, got: {val}"
            );
            assert!(
                app.prompt.triage_open,
                "Clicking Results card lint pill must open F8 Triage Walk Bar on the first finding"
            );
            assert!(
                app.prompt
                    .grammar_issues
                    .iter()
                    .any(|i| i.rule_name == "ComfyTokenTypo")
            );
        }
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}








#[gpui_kit::test]
fn phase_1_3a_comfy_edit_upscale_4way_bar_providers_tabs_and_chained_strip(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-test-phase13a-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let wf_dir = tmp_dir.join("comfy-workflows");
    std::fs::create_dir_all(&wf_dir).unwrap();

    // Seed Create, Edit (2x), and Upscale (2x) workflows matching real ComfyUI schemas
    std::fs::write(
        wf_dir.join("qwen-quality.json"),
        r#"{
            "1": { "class_type": "CLIPTextEncode", "inputs": { "text": "hello" } },
            "2": { "class_type": "KSampler", "inputs": { "steps": 25, "cfg": 2.5, "sampler_name": "euler", "scheduler": "simple", "positive": ["1", 0] } },
            "3": { "class_type": "SaveImage", "inputs": { "images": ["2", 0] } }
        }"#,
    )
    .unwrap();
    let edit_wf_json = |steps: u32, cfg: f32| {
        format!(
            r#"{{
                "121": {{ "class_type": "LoadImage", "inputs": {{ "image": "input.png" }} }},
                "122": {{ "class_type": "TextEncodeQwenImage21", "inputs": {{ "prompt": "", "negative_prompt": "blurry", "resolution": 1024, "images.image_1": ["121", 0] }} }},
                "70": {{ "class_type": "KSampler", "inputs": {{ "steps": {steps}, "cfg": {cfg}, "denoise": 1, "sampler_name": "euler", "scheduler": "simple", "positive": ["122", 0], "negative": ["122", 1] }} }},
                "94": {{ "class_type": "SaveImage", "inputs": {{ "images": ["70", 0] }} }}
            }}"#
        )
    };
    std::fs::write(wf_dir.join("qwen-edit-quality.json"), edit_wf_json(25, 2.0)).unwrap();
    std::fs::write(wf_dir.join("qwen-edit-turbo.json"), edit_wf_json(6, 1.0)).unwrap();
    std::fs::write(
        wf_dir.join("seedvr2-upscale.json"),
        r#"{
            "1": { "class_type": "LoadImage", "inputs": { "image": "in.png" } },
            "66:57": { "class_type": "ResizeImageMaskNode", "inputs": { "resize_type.multiplier": 2, "input": ["1", 0] } },
            "66:54": { "class_type": "KSampler", "inputs": { "steps": 1, "cfg": 1, "sampler_name": "euler", "scheduler": "simple" } },
            "9": { "class_type": "SaveImage", "inputs": { "images": ["66:54", 0] } }
        }"#,
    )
    .unwrap();
    std::fs::write(
        wf_dir.join("hybrid-upscale.json"),
        r#"{
            "1": { "class_type": "LoadImage", "inputs": { "image": "in.png" } },
            "77": { "class_type": "ImageScaleBy", "inputs": { "scale_by": 4, "image": ["1", 0] } },
            "83": { "class_type": "KSampler", "inputs": { "steps": 1, "cfg": 1, "sampler_name": "euler", "scheduler": "simple" } },
            "89": { "class_type": "PreviewImage", "inputs": { "images": ["83", 0] } },
            "91": { "class_type": "SaveImage", "inputs": { "images": ["83", 0] } }
        }"#,
    )
    .unwrap();

    // Create a dummy PNG file on disk for context menu & edit strip testing
    let sample_img = tmp_dir.join("portrait_01.png");
    std::fs::write(&sample_img, b"\x89PNG\r\n\x1a\n").unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let out_dir = tmp_dir.join("out");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1360.), px(860.)), |window, cx| {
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
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
        });
        window.render_frame(cx);

        // 1. Real Alt+X (and clicking the matching LLM / Create / Edit / Upscale badge) cycles all 4 modes
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::Llm);
        assert!(window.find("jinrai-llm-bar").visible());
        assert!(window.find("llm-bar-mode-badge").visible());

        window.click("llm-bar-mode-badge", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::Comfy);
        assert!(window.find("jinrai-comfy-bar").visible());
        assert!(window.find("comfy-bar-mode-badge").visible());
        assert!(window.find("comfy-ar-select").visible());
        assert!(window.find("comfy-neg-btn").visible());
        assert!(window.try_find("comfy-edit-res-select").is_none());
        assert!(window.try_find("comfy-upscale-scale-select").is_none());

        #[cfg(target_os = "macos")]
        window.press("cmd-alt-x", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("alt-x", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::ComfyEdit);
        assert!(window.find("comfy-edit-res-select").visible());
        assert!(window.find("comfy-neg-btn").visible());
        assert!(window.try_find("comfy-ar-select").is_none());
        assert!(window.try_find("comfy-upscale-scale-select").is_none());

        #[cfg(target_os = "macos")]
        window.press("cmd-alt-x", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("alt-x", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::ComfyPose);
        assert!(window.find("comfy-ar-select").visible());
        assert!(window.find("comfy-neg-btn").visible());
        assert!(window.try_find("comfy-edit-res-select").is_none());
        assert!(window.try_find("comfy-upscale-scale-select").is_none());

        #[cfg(target_os = "macos")]
        window.press("cmd-alt-x", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("alt-x", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::ComfyInpaint);
        assert!(window.find("comfy-neg-btn").visible());
        assert!(window.try_find("comfy-ar-select").is_none());
        assert!(window.try_find("comfy-upscale-scale-select").is_none());

        #[cfg(target_os = "macos")]
        window.press("cmd-alt-x", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("alt-x", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::ComfyCutout);
        assert!(window.try_find("comfy-neg-btn").is_none());
        assert!(window.try_find("comfy-ar-select").is_none());
        assert!(window.try_find("comfy-upscale-scale-select").is_none());

        #[cfg(target_os = "macos")]
        window.press("cmd-alt-x", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("alt-x", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::ComfyUpscale);
        assert!(window.find("comfy-upscale-scale-select").visible());
        assert!(window.try_find("comfy-ar-select").is_none());
        assert!(window.try_find("comfy-edit-res-select").is_none());
        assert!(window.try_find("comfy-neg-btn").is_none());

        #[cfg(target_os = "macos")]
        window.press("cmd-alt-x", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("alt-x", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::Llm);
        assert!(window.find("jinrai-llm-bar").visible());

        // 2. Providers Modal has dedicated Image Edit, Image Pose & Image Upscale tabs
        #[cfg(target_os = "macos")]
        window.press("cmd-alt-g", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("alt-g", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.modal_open);
        let tab_bar_b = window.find("providers-modal-tab-bar").bounds();
        let tab_bar_right: f32 = (tab_bar_b.origin.x + tab_bar_b.size.width).into();
        let first_tab_y: f32 = window.find("providers-tab-llm").bounds().origin.y.into();
        for tid in [
            "providers-tab-llm",
            "providers-tab-comfy",
            "providers-tab-comfy-edit",
            "providers-tab-comfy-pose",
            "providers-tab-comfy-inpaint",
            "providers-tab-comfy-cutout",
            "providers-tab-comfy-upscale",
            "providers-tab-semantic",
        ] {
            let el = window.find(tid);
            assert!(el.visible(), "Providers tab {tid} must be visible");
            let tb = el.bounds();
            let tr: f32 = (tb.origin.x + tb.size.width).into();
            let ty: f32 = tb.origin.y.into();
            assert!(
                tr <= tab_bar_right + 1.0,
                "Providers tab {tid} overflows right edge ({tr} > {tab_bar_right})"
            );
            assert!(
                (ty - first_tab_y).abs() < 4.0,
                "Providers tab {tid} should fit cleanly on one row at default width (y={ty} vs {first_tab_y})"
            );
        }

        window.click("providers-tab-comfy-edit", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).llm.providers_modal_tab,
            ProvidersModalTab::ComfyEdit
        );
        assert!(window.find("providers-comfy-edit-panel").visible());

        window.click("providers-tab-comfy-pose", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).llm.providers_modal_tab,
            ProvidersModalTab::ComfyPose
        );
        assert!(window.find("providers-comfy-pose-panel").visible());

        window.click("providers-tab-comfy-upscale", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).llm.providers_modal_tab,
            ProvidersModalTab::ComfyUpscale
        );
        assert!(window.find("providers-comfy-upscale-panel").visible());

        // Close Providers modal via Esc
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).comfy.modal_open);

        // 3. Image context menu exposes Edit Image + the single active Upscale workflow (no clutter),
        //    and clicking Edit Image attaches the Option 1 strip WITHOUT switching top bar from LLM!
        app_entity.update(cx, |app, cx| {
            app.open_image_context_menu(sample_img.clone(), point(px(320.), px(260.)), false, window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("img-ctx-edit-image").visible());
        assert!(window.find("img-ctx-upscale-default").visible());
        assert!(window.try_find("img-ctx-upscale-alt-0").is_none());

        window.click("img-ctx-edit-image", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).comfy.editing_source_image.as_ref(),
            Some(&sample_img)
        );
        assert!(window.find("jinrai-edit-image-bar").visible());
        // Top bar auto-switches to Edit (`ModelBarMode::ComfyEdit`) to fit the active mode,
        // while `jinrai-intent-pill` stays hidden so there is ONLY ONE unmistakable `Edit Image`
        // submit button (`send-btn`).
        assert_eq!(
            app_entity.read(cx).layout.model_bar_mode,
            ModelBarMode::ComfyEdit,
            "Clicking Edit Image must auto-switch the top bar to ComfyEdit"
        );
        assert!(
            window.try_find("jinrai-intent-pill").is_none(),
            "Intent pill must be hidden during Image Edit mode so it can never be mistaken for the Edit Image submit button"
        );
        assert!(window.find("send-btn").visible());

        // Changing Edit Resolution inside the prompt strip sets a TEMPORARY per-staged-session
        // override WITHOUT mutating the saved top-bar workflow profile (or Create's profile)!
        // Presets: [0]=Default (Top Bar) ✦, [1]=Native (0), [2]=0.5 MP (704), [3]=1.0 MP (1024),
        //          [4]=1.5 MP (1216), [5]=2.0 MP (1408), [6]=3.0 MP (1728), [7]=4.0 MP (2048).
        window.click("edit-image-res-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::PromptEditRes)
        );
        for _ in 0..5 {
            window.press("down", cx);
        }
        window.press("enter", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            let edit_stem = app.active_comfy_edit_workflow_stem().unwrap();
            assert_eq!(
                app.comfy.edit_override_res,
                Some(1408),
                "Prompt strip 2.0 MP selection must set temporary edit_override_res = 1408"
            );
            assert_eq!(
                app.config.comfyui.profile_for(&edit_stem).edit_resolution,
                None,
                "Prompt strip override must NOT mutate saved Edit top-bar workflow profile ({edit_stem})"
            );
            assert_eq!(
                app.config.comfyui.profile_for("qwen-quality").edit_resolution,
                None,
                "Changing Edit resolution override must NEVER contaminate the Create workflow profile"
            );
        }

        // 4. Clicking the edit workflow override chip inside the strip opens a role-filtered
        //    PromptEditWorkflow picker (Default from Top Bar + Edit workflows only)
        window.click("edit-image-wf-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::PromptEditWorkflow)
        );
        {
            let items = &app_entity.read(cx).overlays.picker_all_items;
            assert_eq!(
                items.len(),
                3,
                "Edit override picker must list Top Bar Default + ONLY Edit workflows, got: {items:?}"
            );
            assert!(items[0].as_ref().contains("Default"));
            assert!(items.iter().any(|i| i.as_ref() == "qwen-edit-quality"));
            assert!(items.iter().any(|i| i.as_ref() == "qwen-edit-turbo"));
        }
        // Close picker with Esc, then verify:
        //  (a) typing `/create-image make sky sunset` opens the `/create-image` syntax signature help,
        //  (b) pressing normal Ctrl+Enter while Image Edit is active routes directly to ComfyUI
        //      (zero LLM call!) AND clears the `/create-image` syntax strip immediately!
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.active_picker.is_none());
        assert!(app_entity.read(cx).comfy.editing_source_image.is_some());

        app_entity.update(cx, |app, cx| {
            // Pause Comfy queue so submitting enqueues deterministically without hitting network!
            app.comfy.queue_paused = true;
            // Strict Line-1 validation: putting prose on Line 1 without pressing Enter is rejected!
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("/create-image make the sky golden hour", window, cx);
                ed.set_selections(vec![(38..38, false)], cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).comfy.queue.len(),
            0,
            "Single-line `/create-image <prose>` without newline must be strictly rejected"
        );
        assert!(
            app_entity.read(cx).status_text.contains("press Enter"),
            "Strict rejection must guide user to press Enter for Line 2 prompt"
        );

        // Now with proper Line 1 + newline + Line 2 prompt:
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("/create-image\nmake the sky golden hour", window, cx);
                ed.set_selections(vec![(38..38, false)], cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).prompt.active_signature_help.is_some(),
            "Typing `/create-image\\n...` should show syntax signature strip before submit"
        );

        // Press normal Ctrl+Enter (NOT Alt+Enter) — must enqueue Comfy Edit, NOT call LLM,
        // and MUST dismiss the `/create-image` syntax signature strip immediately!
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(
                !app.llm.busy,
                "Ctrl+Enter in Image Edit mode must NOT invoke the LLM"
            );
            assert!(
                app.prompt.active_signature_help.is_none(),
                "Submitting `/create-image` or Image Edit must clear the syntax signature strip immediately"
            );
            assert!(
                app.prompt.input.read(cx).value().is_empty(),
                "Prompt must clear after dispatching Image Edit"
            );
            assert_eq!(
                app.comfy.queue.len(),
                1,
                "Ctrl+Enter in Image Edit mode must enqueue an EditImage job directly"
            );
            assert!(matches!(
                app.comfy.queue.front().map(|e| &e.job),
                Some(QueuedComfyJob::EditImage {
                    prompt_text,
                    edit_resolution,
                    ..
                }) if prompt_text == "make the sky golden hour" && *edit_resolution == Some(1408)
            ));
            assert!(
                app.comfy.editing_source_image.is_none(),
                "Staged Edit mode must be one-shot and auto-clear after dispatch"
            );
            assert!(app.comfy.edit_override_res.is_none());
            assert!(app.comfy.edit_override_workflow.is_none());
        }

        // Re-staging Image Edit and clicking `send-btn` directly enqueues EditImage directly,
        // skips LLM, and auto-clears staged Edit immediately (non-sticky)!
        app_entity.update(cx, |app, cx| {
            app.start_edit_image_from_path(sample_img.clone(), window, cx);
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("add dramatic rim lighting", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.click("send-btn", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(!app.llm.busy, "Clicking Edit Image button must skip LLM");
            assert_eq!(app.comfy.queue.len(), 2);
            assert!(matches!(
                app.comfy.queue.back().map(|e| &e.job),
                Some(QueuedComfyJob::EditImage { prompt_text, .. }) if prompt_text == "add dramatic rim lighting"
            ));
            assert!(
                app.comfy.editing_source_image.is_none(),
                "Clicking send-btn in Edit mode must also auto-clear staged Edit"
            );
        }

        // Re-stage Edit to verify Esc dismisses it cleanly before dispatch, restores the
        // pre-Edit top bar mode (`Llm`), and preserves Active Image in the passive Active strip!
        app_entity.update(cx, |app, cx| {
            app.start_edit_image_from_path(sample_img.clone(), window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-edit-image-bar").visible());
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.editing_source_image.is_none());
        assert!(app_entity.read(cx).comfy.edit_override_res.is_none());
        assert!(app_entity.read(cx).comfy.edit_override_workflow.is_none());
        assert_eq!(
            app_entity.read(cx).layout.model_bar_mode,
            ModelBarMode::Llm,
            "Dismissing Edit strip must restore the previous top-bar mode (Llm)"
        );
        assert!(window.try_find("jinrai-edit-image-bar").is_none());
        assert_eq!(
            app_entity.read(cx).comfy.active_image.as_ref(),
            Some(&sample_img),
            "Active Image must persist in passive Active strip after exiting Editing mode"
        );
        assert!(window.find("jinrai-active-image-chip").visible());

        // 5. Typed `/edit-image` multiline command: Line 1 = optional settings, Line 2 = instruction
        //    First verify single-line `/edit-image qwen-edit-turbo add golden mist` is strictly rejected:
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("/edit-image qwen-edit-turbo add golden mist", window, cx);
                ed.set_selections(vec![(43..43, false)], cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).comfy.queue.len(),
            2,
            "Single-line `/edit-image <settings> <prose>` without newline must be strictly rejected"
        );

        // Now with proper Line 1 settings + newline + Line 2 instruction:
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("/edit-image qwen-edit-turbo 2mp x2\nadd golden mist", window, cx);
                ed.set_selections(vec![(50..50, false)], cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        {
            let sig = app_entity
                .read(cx)
                .prompt
                .active_signature_help
                .as_ref()
                .expect("Multiline `/edit-image` must show signature help");
            assert_eq!(sig.cmd, "/edit-image");
            assert!(
                sig.completions.is_empty(),
                "On Line 2+ body, setting completions must stay hidden so prose stays clean"
            );
        }
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.prompt.active_signature_help.is_none());
            assert_eq!(app.comfy.queue.len(), 3);
            assert!(matches!(
                app.comfy.queue.back().map(|e| &e.job),
                Some(QueuedComfyJob::EditImage {
                    prompt_text,
                    workflow,
                    edit_resolution,
                    batch_count,
                    ..
                }) if prompt_text == "add golden mist"
                    && workflow.as_deref() == Some("qwen-edit-turbo")
                    && *edit_resolution == Some(1408)
                    && *batch_count == 2
            ));
        }

        // 6. Typed `/upscale-image` command: signature help + live upscale workflow/scale + dispatch
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("/upscale-image hybrid-upscale 2x", window, cx);
                ed.set_selections(vec![(32..32, false)], cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .prompt
                .active_signature_help
                .as_ref()
                .map(|s| s.cmd),
            Some("/upscale-image")
        );
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.prompt.active_signature_help.is_none());
            assert_eq!(app.comfy.queue.len(), 4);
            assert!(matches!(
                app.comfy.queue.back().map(|e| &e.job),
                Some(QueuedComfyJob::UpscaleImage {
                    workflow,
                    scale_factor,
                    ..
                }) if workflow.as_deref() == Some("hybrid-upscale")
                    && *scale_factor == Some(2.0)
            ));
        }
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase_1_3c_comfy_pose_strip_subject_token_linter_flips_and_slash_command(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-test-phase13c-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let wf_dir = tmp_dir.join("comfy-workflows");
    std::fs::create_dir_all(&wf_dir).unwrap();
    // Install the real bundled qwen-pose-turbo workflow plus a Create & Edit workflow
    let (_, pose_json) = jinrai_core::SAMPLE_COMFY_WORKFLOWS
        .iter()
        .find(|(name, _)| *name == "qwen-pose-turbo.json")
        .expect("qwen-pose-turbo.json must be bundled");
    std::fs::write(wf_dir.join("qwen-pose-turbo.json"), pose_json).unwrap();
    std::fs::write(
        wf_dir.join("qwen-quality.json"),
        r#"{
            "1": { "class_type": "CLIPTextEncode", "inputs": { "text": "hello" } },
            "2": { "class_type": "KSampler", "inputs": { "steps": 25, "cfg": 2.5, "sampler_name": "euler", "scheduler": "simple", "positive": ["1", 0] } },
            "3": { "class_type": "SaveImage", "inputs": { "images": ["2", 0] } }
        }"#,
    )
    .unwrap();
    std::fs::write(
        wf_dir.join("qwen-edit-turbo.json"),
        r#"{
            "121": { "class_type": "LoadImage", "inputs": { "image": "input.png" } },
            "122": { "class_type": "TextEncodeQwenImage21", "inputs": { "prompt": "", "negative_prompt": "blurry", "resolution": 1024, "images.image_1": ["121", 0] } },
            "70": { "class_type": "KSampler", "inputs": { "steps": 6, "cfg": 1.0, "denoise": 1, "sampler_name": "euler", "scheduler": "simple", "positive": ["122", 0], "negative": ["122", 1] } },
            "94": { "class_type": "SaveImage", "inputs": { "images": ["70", 0] } }
        }"#,
    )
    .unwrap();

    let subject_img = tmp_dir.join("character_ref.png");
    std::fs::write(&subject_img, b"\x89PNG\r\n\x1a\n").unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let out_dir = tmp_dir.join("out");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1360.), px(860.)), |window, cx| {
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
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.comfy.queue_paused = true;
        });
        window.render_frame(cx);

        // 1. Right-click Image Context Menu exposes `Pose Subject`, arms Pose strip WITHOUT
        //    auto-switching top bar from LLM, and hides `jinrai-intent-pill` / `direct-comfy-btn`.
        app_entity.update(cx, |app, cx| {
            app.open_image_context_menu(
                subject_img.clone(),
                point(px(320.), px(260.)),
                false,
                window,
                cx,
            );
        });
        window.render_frame(cx);
        assert!(window.find("img-ctx-pose-image").visible());

        window.click("img-ctx-pose-image", cx);
        window.render_frame(cx);
        let staged_subject = {
            let staged = &app_entity.read(cx).comfy.posing_source_images;
            assert_eq!(staged.len(), 1);
            assert!(
                staged[0].starts_with(&out_dir) && staged[0].ends_with("character_ref.png"),
                "External subject image must be imported into session gallery ({:?})",
                staged[0]
            );
            staged[0].clone()
        };
        assert!(window.find("jinrai-pose-image-bar").visible());
        assert_eq!(
            app_entity.read(cx).layout.model_bar_mode,
            ModelBarMode::ComfyPose,
            "Clicking Pose Image must auto-switch the top bar to ComfyPose"
        );
        assert!(window.try_find("jinrai-intent-pill").is_none());
        assert!(window.try_find("direct-comfy-btn").is_none());

        // 1a. Right-clicking a second Gallery image offers `Add to Pose (1/4)` (appending instead
        //     of replacing), and right-clicking a staged image offers `Remove from Pose ✓`!
        let second_ref = tmp_dir.join("character_side.png");
        std::fs::copy(&subject_img, &second_ref).unwrap();
        app_entity.update(cx, |app, cx| {
            app.open_image_context_menu(
                second_ref.clone(),
                point(px(320.), px(260.)),
                false,
                window,
                cx,
            );
        });
        window.render_frame(cx);
        assert!(window.find("img-ctx-pose-add").visible());
        window.click("img-ctx-pose-add", cx);
        window.render_frame(cx);
        let staged_second = {
            let staged = &app_entity.read(cx).comfy.posing_source_images;
            assert_eq!(staged.len(), 2, "Add to Pose must append 2nd reference image");
            staged[1].clone()
        };
        assert!(window.find("pose-source-chip-0").visible());
        assert!(window.find("pose-source-chip-1").visible());

        app_entity.update(cx, |app, cx| {
            app.open_image_context_menu(
                staged_second.clone(),
                point(px(320.), px(260.)),
                false,
                window,
                cx,
            );
        });
        window.render_frame(cx);
        assert!(window.find("img-ctx-pose-remove").visible());
        assert!(window.try_find("img-ctx-pose-add").is_none());
        window.click("img-ctx-pose-remove", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).comfy.posing_source_images,
            vec![staged_subject.clone()]
        );

        // 1b. Pose LLM system prompt instructs the model to preserve `{SUBJECT}` and NOT
        //     re-describe subject appearance (person, animal, motorcycle/vehicle, object).
        {
            let app = app_entity.read(cx);
            let sys = app.build_live_draw_system_prompt();
            assert!(sys.contains("POSE MODE ACTIVE"));
            assert!(sys.contains("{SUBJECT}"));
            assert!(sys.contains("DO NOT describe the inherent physical identity traits"));
            assert!(sys.contains("Carry forward EVERY relevant visual detail"));
            assert!(app.is_pose_prompt_context_active("put it on a mountain road"));
        }

        // 2. Typing a prompt without `SUBJECT` triggers RULE_COMFY_POSE_MISSING_SUBJECT lint hint,
        //    and writing ALL-CAPS `SUBJECT` clears that hint cleanly (no `{SUBJECT}` pill button needed)!
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("standing on a rainy neon rooftop", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .prompt
                .grammar_issues
                .iter()
                .any(|i| i.rule_name == jinrai_core::RULE_COMFY_POSE_MISSING_SUBJECT),
            "Missing SUBJECT while Pose is armed must surface RULE_COMFY_POSE_MISSING_SUBJECT"
        );

        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("Wide shot of SUBJECT standing on a rainy neon rooftop", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        assert!(
            !app_entity
                .read(cx)
                .prompt
                .grammar_issues
                .iter()
                .any(|i| i.rule_name == jinrai_core::RULE_COMFY_POSE_MISSING_SUBJECT),
            "Once ALL-CAPS SUBJECT is present, RULE_COMFY_POSE_MISSING_SUBJECT must clear"
        );

        // 3. Pressing Ctrl+Enter dispatches QueuedComfyJob::PoseImage directly (zero LLM call!)
        //    AND even if user omits `{SUBJECT}`, auto-prepend safety net guarantees `{SUBJECT}`!
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("sitting at a quiet Paris cafe", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(!app.llm.busy, "Ctrl+Enter in Pose mode must NOT invoke LLM");
            assert_eq!(app.comfy.queue.len(), 1);
            assert!(matches!(
                app.comfy.queue.back().map(|e| &e.job),
                Some(QueuedComfyJob::PoseImage {
                    source_paths,
                    prompt_text,
                    ..
                }) if source_paths == &vec![staged_subject.clone()]
                    && prompt_text == "{SUBJECT}, sitting at a quiet Paris cafe"
            ));
            assert!(
                app.comfy.posing_source_images.is_empty(),
                "Staged Pose mode must be one-shot and auto-clear after dispatch"
            );
            assert_eq!(
                app.layout.model_bar_mode,
                ModelBarMode::Llm,
                "Auto-clearing staged Pose after dispatch must restore the previous top-bar mode"
            );
        }
        assert!(window.try_find("jinrai-pose-image-bar").is_none());

        // 4. Re-enter Pose from Active Image, then 1-click flip Pose -> Vision -> Pose syncs
        //    the top bar (`ComfyPose -> Llm -> ComfyPose`) and preserves the subject image!
        window.click("active-image-pose-btn", cx);
        window.render_frame(cx);
        window.click("pose-flip-to-vision-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.posing_source_images.is_empty());
        assert_eq!(app_entity.read(cx).prompt.vision_images.len(), 1);
        assert_eq!(
            app_entity.read(cx).layout.model_bar_mode,
            ModelBarMode::Llm,
            "Flipping Pose -> Vision must switch top bar to LLM"
        );
        assert!(window.find("vision-flip-to-pose-btn").visible());

        window.click("vision-flip-to-pose-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.vision_images.is_empty());
        assert_eq!(
            app_entity.read(cx).comfy.posing_source_images,
            vec![staged_subject.clone()]
        );
        assert_eq!(
            app_entity.read(cx).layout.model_bar_mode,
            ModelBarMode::ComfyPose,
            "Flipping Vision -> Pose must switch top bar back to ComfyPose"
        );

        // Esc dismisses Pose strip, restores previous top-bar mode (`Llm`), and keeps Active Image
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.posing_source_images.is_empty());
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::Llm);
        assert!(window.find("active-image-pose-btn").visible());

        // 4b. Dedicated Active Image row stacks cleanly ABOVE Active Prompt row with zero
        //     overlap, all buttons inside bounds, and real clicks work on Lightbox & Pose!
        app_entity.update(cx, |app, cx| {
            app.layout.collage_mode = true;
            app.set_active_comfy_prompt(
                Some("A vintage brass motorcycle parked on wet cobblestones".into()),
                ActivePromptSource::User,
                cx,
            );
        });
        window.render_frame(cx);
        {
            let img_row = window.find("jinrai-active-image-chip").bounds();
            let prompt_row = window.find("jinrai-active-prompt-bar").bounds();
            assert!(
                img_row.bottom() <= prompt_row.top() + px(1.0),
                "Active Image row ({img_row:?}) must stack cleanly above Active Prompt row ({prompt_row:?}) without vertical overlap"
            );
            for btn_id in [
                "active-image-open-btn",
                "active-image-vision-btn",
                "active-image-edit-btn",
                "active-image-pose-btn",
                "active-image-upscale-btn",
                "active-image-clear-btn",
            ] {
                let b = window.find(btn_id).bounds();
                assert!(
                    b.left() >= img_row.left() - px(1.0)
                        && b.right() <= img_row.right() + px(1.0)
                        && b.top() >= img_row.top() - px(1.0)
                        && b.bottom() <= img_row.bottom() + px(1.0),
                    "Button `{btn_id}` ({b:?}) must sit cleanly inside Active Image row ({img_row:?})"
                );
            }
        }
        // Clicking the Active Image row opens Lightbox cleanly, and Esc closes it
        window.click("active-image-open-btn", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).overlays.image_lightbox.is_some(),
            "Clicking Active Image row must open the Lightbox"
        );
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_lightbox.is_none());

        // Clicking active-image-pose-btn arms Pose & auto-switches top bar to ComfyPose!
        window.click("active-image-pose-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).comfy.posing_source_images,
            vec![staged_subject.clone()]
        );
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::ComfyPose);

        // 4c. Dropdown anchor isolation + Temporary Pose Override separation:
        //     Top bar shows ComfyPoseWorkflow (saved default) anchored at TOP bar;
        //     Prompt strip shows PromptPoseWorkflow / PromptPoseAspect (temporary overrides)
        //     anchored cleanly above the Prompt strip WITHOUT mutating saved defaults!
        let top_wf_bounds = window.find("comfy-wf-select").bounds();
        let strip_wf_bounds = window.find("pose-image-wf-select").bounds();
        assert!(
            top_wf_bounds.bottom() + px(120.0) < strip_wf_bounds.top(),
            "Top bar trigger ({top_wf_bounds:?}) must sit far above Prompt strip trigger ({strip_wf_bounds:?})"
        );

        window.click("comfy-wf-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::ComfyPoseWorkflow)
        );
        assert_eq!(
            app_entity.read(cx).overlays.active_picker_trigger_id,
            Some("comfy-wf-select")
        );
        let pop_top_bounds = window.find("jinrai-picker-popup").bounds();
        assert!(
            pop_top_bounds.top() < strip_wf_bounds.top() - px(100.0),
            "Clicking top-bar `comfy-wf-select` must anchor dropdown at the top bar ({pop_top_bounds:?}), NOT at the Prompt strip ({strip_wf_bounds:?})"
        );
        window.press("escape", cx);
        window.render_frame(cx);

        window.click("pose-image-wf-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::PromptPoseWorkflow)
        );
        assert_eq!(
            app_entity.read(cx).overlays.active_picker_trigger_id,
            Some("pose-image-wf-select")
        );
        let pop_strip_bounds = window.find("jinrai-picker-popup").bounds();
        assert!(
            pop_strip_bounds.bottom() > top_wf_bounds.bottom() + px(120.0),
            "Clicking Prompt strip `pose-image-wf-select` must anchor dropdown near the Prompt strip ({pop_strip_bounds:?}), NOT at the top bar ({top_wf_bounds:?})"
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // Selecting an AR override on the Prompt strip must NOT overwrite saved top-bar AR
        window.click("pose-image-ar-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::PromptPoseAspect)
        );
        window.press("down", cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.pose_override_ar.is_some());
        assert!(
            app_entity.read(cx).config.comfyui.aspect_ratio.is_none(),
            "Prompt strip Pose AR override must NOT overwrite saved top-bar aspect_ratio"
        );

        // Esc dismisses Pose strip, clears temporary Pose overrides, and restores top bar to LLM!
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.posing_source_images.is_empty());
        assert!(app_entity.read(cx).comfy.pose_override_ar.is_none());
        assert!(app_entity.read(cx).comfy.pose_override_workflow.is_none());
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::Llm);
        assert!(window.find("jinrai-active-image-chip").visible());

        // 4d. Diffusion toggle auto-switches top bar (`Llm <-> Create`), and arming Pose from
        //     `Create` restores `Create` cleanly on Esc!
        window.click("toggle-diffusion", cx); // currently ON -> OFF (stays LLM)
        window.render_frame(cx);
        assert!(!app_entity.read(cx).comfy.diffusion_enabled);
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::Llm);
        window.click("toggle-diffusion", cx); // OFF -> ON -> auto-switches to Create!
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.diffusion_enabled);
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::Comfy);
        window.click("active-image-pose-btn", cx); // Create -> Pose
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::ComfyPose);
        window.press("escape", cx); // Esc -> restores Create!
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).layout.model_bar_mode,
            ModelBarMode::Comfy,
            "Dismissing Pose armed from Create must restore top bar back to Create"
        );

        // 5. Multiline `/pose-image` slash command rejects single-line prose, NEVER flashes
        //    Line-1 option chips back up after hitting space, offers 1-click `↵ Move to Line 2`,
        //    and dispatches Line 1 + Line 2 with `{subject}` -> `{SUBJECT}` normalization!
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("/pose-image qwen-pose-turbo walking in snow ", window, cx);
                ed.set_selections(vec![(44..44, false)], cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        let newline_fix = {
            let sig = app_entity
                .read(cx)
                .prompt
                .active_signature_help
                .as_ref()
                .expect("Single-line prose on multiline command must compute Line-2 fix");
            assert!(sig.is_warning);
            assert!(
                sig.completions.is_empty(),
                "Hitting space after prose on Line 1 must NOT flash Line-1 setting chips back up!"
            );
            sig.newline_fix
                .clone()
                .expect("Single-line prose on multiline command must compute newline_fix")
        };
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).comfy.queue.len(),
            1,
            "Single-line `/pose-image <settings> <prose>` without newline must be strictly rejected"
        );

        // Applying `newline_fix` splits cleanly right before the prose while keeping Line 1 settings!
        app_entity.update(cx, |app, cx| {
            app.accept_completion_text(newline_fix.0, newline_fix.1, window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value(),
            "/pose-image qwen-pose-turbo\nwalking in snow "
        );
        assert!(
            !app_entity
                .read(cx)
                .prompt
                .active_signature_help
                .as_ref()
                .unwrap()
                .is_warning
        );

        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(
                    "/pose-image qwen-pose-turbo 16:9 2mp x2\n{subject} walking across a snowy mountain bridge",
                    window,
                    cx,
                );
                ed.set_selections(vec![(88..88, false)], cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .prompt
                .active_signature_help
                .as_ref()
                .map(|s| s.cmd),
            Some("/pose-image")
        );
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(app.prompt.active_signature_help.is_none());
            assert_eq!(app.comfy.queue.len(), 2);
            assert!(matches!(
                app.comfy.queue.back().map(|e| &e.job),
                Some(QueuedComfyJob::PoseImage {
                    source_paths,
                    prompt_text,
                    overrides,
                    ..
                }) if source_paths == &vec![staged_subject.clone()]
                    && prompt_text == "{SUBJECT} walking across a snowy mountain bridge"
                    && overrides.workflow.as_deref() == Some("qwen-pose-turbo")
                    && overrides.aspect_ratio.as_deref() == Some("16:9")
                    && overrides.megapixels == Some(2.0)
                    && overrides.batch_count == Some(2)
            ));
        }

        // 6. Mode-aware Re-render across ALL 4 ComfyUI modes (Pose, Edit, Upscale, Create):
        //    Seed an Upscale workflow too so all 4 roles exist simultaneously.
        std::fs::write(
            wf_dir.join("seedvr2-upscale.json"),
            r#"{
                "1": { "class_type": "LoadImage", "inputs": { "image": "in.png" } },
                "66:57": { "class_type": "ResizeImageMaskNode", "inputs": { "resize_type.multiplier": 2, "input": ["1", 0] } },
                "66:54": { "class_type": "KSampler", "inputs": { "steps": 1, "cfg": 1, "sampler_name": "euler", "scheduler": "simple" } },
                "9": { "class_type": "SaveImage", "inputs": { "images": ["66:54", 0] } }
            }"#,
        )
        .unwrap();
        let (pose_turn_id, edit_turn_id, upscale_turn_id) = app_entity.update(cx, |app, cx| {
            app.reload_comfy_workflows(cx);
            let sid = app.active_session_id.clone();
            let uri = jinrai_core::path_to_file_uri(&staged_subject);
            let t_pose = app
                .store
                .append_turn_with_kind(
                    &sid,
                    "assistant",
                    &format!("[![ref]({uri})]({uri})\n\n```prompt\n{{SUBJECT}}, leaning on a coastal cliff\n```"),
                    "",
                    "ComfyUI Pose (qwen-pose-turbo)",
                    TurnKind::ComfyRender,
                )
                .unwrap();
            let t_edit = app
                .store
                .append_turn_with_kind(
                    &sid,
                    "assistant",
                    &format!("[![ref]({uri})]({uri})\n\n```prompt\nmake the lighting dramatic dusk\n```"),
                    "",
                    "ComfyUI Edit (qwen-edit-turbo)",
                    TurnKind::ComfyRender,
                )
                .unwrap();
            let t_up = app
                .store
                .append_turn_with_kind(
                    &sid,
                    "assistant",
                    &format!("[![ref]({uri})]({uri})\n\n*Upscaled character_ref.png*"),
                    "",
                    "ComfyUI Upscale (seedvr2-upscale)",
                    TurnKind::ComfyRender,
                )
                .unwrap();
            let ids = (t_pose.id.clone(), t_edit.id.clone(), t_up.id.clone());
            app.turns.push(t_pose);
            app.turns.push(t_edit);
            app.turns.push(t_up);
            ids
        });

        // 6a. Clicking `[◈ Re-render]` (`jinrai://render-card/{id}`) on a Pose turn enters `/pose-image`
        //     command mode (leaving optional workflow/aspect/mp/batch unset so it uses current top-row
        //     settings), and pressing `Ctrl+Enter` dispatches PoseImage (NOT Create!)
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click(
                &format!("jinrai://render-card/{pose_turn_id}"),
                window,
                cx,
            );
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-armed-function-bar").visible());
        {
            let app = app_entity.read(cx);
            let act = app.prompt.armed_action.as_ref().expect("pose command primed");
            assert_eq!(act.cmd, "/pose-image");
            assert!(
                act.params.iter().find(|p| p.name == "workflow").unwrap().value.is_none(),
                "Re-render must leave workflow slot empty to inherit current top-row settings"
            );
            assert_eq!(
                app.prompt.input.read(cx).value().as_ref(),
                "{SUBJECT}, leaning on a coastal cliff"
            );
        }
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(matches!(
            app_entity.read(cx).comfy.queue.back().map(|e| &e.job),
            Some(QueuedComfyJob::PoseImage { prompt_text, overrides, .. })
                if prompt_text == "{SUBJECT}, leaning on a coastal cliff"
                    && overrides.workflow.is_none()
        ));

        // 6b. Clicking `[◈ Re-render]` on an Edit turn enters `/edit-image` command mode (inheriting
        //     current top-row settings), and pressing `Ctrl+Enter` dispatches EditImage (NOT Create!)
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click(
                &format!("jinrai://render-card/{edit_turn_id}"),
                window,
                cx,
            );
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-armed-function-bar").visible());
        {
            let app = app_entity.read(cx);
            let act = app.prompt.armed_action.as_ref().expect("edit command primed");
            assert_eq!(act.cmd, "/edit-image");
            assert!(
                act.params.iter().find(|p| p.name == "workflow").unwrap().value.is_none(),
                "Re-render must leave workflow slot empty to inherit current top-row settings"
            );
            assert_eq!(
                app.prompt.input.read(cx).value().as_ref(),
                "make the lighting dramatic dusk"
            );
        }
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(matches!(
            app_entity.read(cx).comfy.queue.back().map(|e| &e.job),
            Some(QueuedComfyJob::EditImage { prompt_text, workflow, .. })
                if prompt_text == "make the lighting dramatic dusk"
                    && workflow.as_deref() == Some("qwen-edit-turbo")
        ));

        // 6c. Clicking `[◈ Re-render]` on an Upscale turn enters `/upscale-image` command mode
        //     (inheriting current top-row settings), and pressing `Ctrl+Enter` dispatches UpscaleImage!
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click(
                &format!("jinrai://render-card/{upscale_turn_id}"),
                window,
                cx,
            );
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-armed-function-bar").visible());
        {
            let app = app_entity.read(cx);
            let act = app.prompt.armed_action.as_ref().expect("upscale command primed");
            assert_eq!(act.cmd, "/upscale-image");
            assert!(
                act.params.iter().find(|p| p.name == "workflow").unwrap().value.is_none(),
                "Re-render must leave workflow slot empty to inherit current top-row settings"
            );
        }
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(matches!(
            app_entity.read(cx).comfy.queue.back().map(|e| &e.job),
            Some(QueuedComfyJob::UpscaleImage { workflow, .. })
                if workflow.as_deref() == Some("seedvr2-upscale")
        ));

        // 6d. Top-bar mode awareness: when top bar is in ComfyEdit / ComfyPose / ComfyUpscale,
        //     `Alt+Enter` (`send_direct_comfy_from_prompt`) routes to that active Comfy mode!
        app_entity.update(cx, |app, cx| {
            app.layout.model_bar_mode = ModelBarMode::ComfyEdit;
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("turn headlights warm amber", window, cx);
                ed.focus(window, cx);
            });
            app.send_direct_comfy_from_prompt(window, cx);
        });
        assert!(matches!(
            app_entity.read(cx).comfy.queue.back().map(|e| &e.job),
            Some(QueuedComfyJob::EditImage { prompt_text, .. })
                if prompt_text == "turn headlights warm amber"
        ));

        app_entity.update(cx, |app, cx| {
            app.layout.model_bar_mode = ModelBarMode::ComfyUpscale;
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("", window, cx);
                ed.focus(window, cx);
            });
            app.send_direct_comfy_from_prompt(window, cx);
        });
        assert!(matches!(
            app_entity.read(cx).comfy.queue.back().map(|e| &e.job),
            Some(QueuedComfyJob::UpscaleImage { .. })
        ));
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn orphaned_comfy_commands_excluded_and_active_prompt_allows_fresh_multi_image() {
    let turns = vec![
        TurnRecord {
            id: "u1".into(),
            session_id: "s1".into(),
            seq: 1,
            role: "user".into(),
            content: "/edit-image qwen-turbo_20261230_144856_01.png: a happy puppy".into(),
            thinking: String::new(),
            model: String::new(),
            created_at: "2026-12-30T20:49:27Z".into(),
            kind: TurnKind::Chat,
            images: Vec::new(),
        },
        TurnRecord {
            id: "u2".into(),
            session_id: "s1".into(),
            seq: 2,
            role: "user".into(),
            content: "/pose-image qwen-pose-turbo\n{SUBJECT}, standing on a beach".into(),
            thinking: String::new(),
            model: String::new(),
            created_at: "2026-12-30T20:50:00Z".into(),
            kind: TurnKind::Chat,
            images: Vec::new(),
        },
        TurnRecord {
            id: "u3".into(),
            session_id: "s1".into(),
            seq: 3,
            role: "user".into(),
            content: "This is a test.".into(),
            thinking: String::new(),
            model: String::new(),
            created_at: "2026-12-31T00:25:30Z".into(),
            kind: TurnKind::Chat,
            images: Vec::new(),
        },
    ];
    let ctx_msgs = build_llm_context_messages(&turns, None);
    assert_eq!(ctx_msgs.len(), 1, "orphaned ComfyUI slash turns must be excluded");
    assert_eq!(ctx_msgs[0].content, "This is a test.");

    let active_msg = build_active_comfy_prompt_system_message(
        "A person sitting on a windowsill looking out at mountains.",
        ActivePromptSource::Llm,
        None,
    );
    assert!(active_msg.content.contains("IGNORE the Current Active Image Prompt"));
    assert!(active_msg.content.contains("one separate ```prompt block per distinct image"));

    // Verify bundled diffusion skills never mandate a single fenced block or unconditional lock
    for rel in [
        "../../skills/comfyui/SKILL.md",
        "../../skills/qwen-image/SKILL.md",
        "../../skills/moss/SKILL.md",
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
        let text = std::fs::read_to_string(&path).expect("skill file readable");
        assert!(
            !text.contains("inside a single fenced"),
            "{rel} must not hardcode single-block output"
        );
        assert!(
            !text.contains("locked baseline"),
            "{rel} must not force unconditional locked baseline"
        );
        assert!(
            text.contains("separate fenced"),
            "{rel} must explicitly document separate fenced blocks for multi-image requests"
        );
    }
}

/// Phase 1.5 (`Kōbō Mode`): End-to-end real-input GPUI verification covering:
/// 1. Bundled 13 templates auto-discovering `Inpaint` (`flux-inpaint-turbo`) & `Cutout` (`birefnet-cutout`)
///    in **Providers → Kōbō (ComfyUI)** (`Alt+G`) and 7-mode `Alt+X` cycling.
/// 2. Multi-Image Reference Edit (`Add to Edit (N/3)` / `Remove from Edit ✓`, numbered `1`/`2`/`3`
///    chips, max 3 cap, one-shot clear).
/// 3. Vision-row parity (**Upscale** + **Inpaint** quick actions on single attached Vision image).
/// 4. Unified full-window `Preview` ↔ `Kōbō` Stage: `←`/`→` gallery hopping (`1 / 2` ↔ `2 / 2`),
///    zoom preservation across `Preview` → `Mask` (`M`), brush sizing (`[`/`]`), Paint/Erase (`B`/`X`),
///    stroke undo (`Ctrl+Z`), `Outpaint` (`O`) `16:9` aspect padding, non-destructive Local `Crop` (`C`)
///    saving `<stem>-crop.png` + `Space` Before/After compare, and auto-checkerboard transparency
///    backdrop on an RGBA cutout PNG in both Kōbō and Deck Inspect (plus manual toggle).
/// 5. `/inpaint-image`, `/outpaint-image`, `/crop-image` slash commands & top-bar auto-switching.
#[gpui_kit::gpui::test]
fn phase_1_5_kobo_stage_mask_outpaint_crop_cutout_multi_edit_and_vision_parity(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });
    fn write_minimal_rgba_png(path: &std::path::Path, w: u32, h: u32, transparent_border: bool) {
        fn crc32(data: &[u8]) -> u32 {
            let mut crc = 0xffff_ffff_u32;
            for &b in data {
                crc ^= b as u32;
                for _ in 0..8 {
                    crc = if crc & 1 != 0 {
                        (crc >> 1) ^ 0xedb8_8320
                    } else {
                        crc >> 1
                    };
                }
            }
            !crc
        }
        fn adler32(data: &[u8]) -> u32 {
            let mut a = 1u32;
            let mut b = 0u32;
            for &byte in data {
                a = (a + byte as u32) % 65521;
                b = (b + a) % 65521;
            }
            (b << 16) | a
        }
        fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
            out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
            out.extend_from_slice(tag);
            out.extend_from_slice(payload);
            let mut crc_in = Vec::with_capacity(4 + payload.len());
            crc_in.extend_from_slice(tag);
            crc_in.extend_from_slice(payload);
            out.extend_from_slice(&crc32(&crc_in).to_be_bytes());
        }
        let mut raw = Vec::with_capacity((h * (1 + w * 4)) as usize);
        for y in 0..h {
            raw.push(0); // filter type None
            for x in 0..w {
                let is_border = x < 4 || y < 4 || x >= w.saturating_sub(4) || y >= h.saturating_sub(4);
                let a = if transparent_border && is_border { 0 } else { 255 };
                raw.extend_from_slice(&[200, 120, 60, a]);
            }
        }
        // Uncompressed zlib stream (single final stored block — raw.len() <= 65535 for 64x64)
        assert!(raw.len() <= 65535);
        let len = raw.len() as u16;
        let mut z = Vec::with_capacity(raw.len() + 11);
        z.extend_from_slice(&[0x78, 0x01, 0x01]);
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(&raw);
        z.extend_from_slice(&adler32(&raw).to_be_bytes());

        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
        push_chunk(&mut png, b"IHDR", &ihdr);
        push_chunk(&mut png, b"IDAT", &z);
        push_chunk(&mut png, b"IEND", &[]);
        std::fs::write(path, png).unwrap();
    }

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-test-p15-kobo-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let wf_dir = tmp_dir.join("workflows");
    let out_dir = tmp_dir.join("out");
    std::fs::create_dir_all(&wf_dir).unwrap();
    std::fs::create_dir_all(&out_dir).unwrap();

    // Install all 12 bundled sample workflows
    let installed = install_sample_comfy_workflows(&wf_dir).unwrap();
    assert_eq!(installed, 12, "expected all 12 bundled Kōbō templates");

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1360.), px(860.)), |window, cx| {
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
        // Seed 3 real valid PNGs inside the active session's output directory (img3 has RGBA transparency)
        let sess_dir = {
            let app = app_entity.read(cx);
            let sname = app.active_session_name();
            let slug = jinrai_core::prompt_engine::sanitize_session_folder(&sname);
            out_dir.join(slug)
        };
        std::fs::create_dir_all(&sess_dir).unwrap();
        let img1 = sess_dir.join("scene-alpha.png");
        let img2 = sess_dir.join("lamp-ref.png");
        let img3 = sess_dir.join("teapot-cutout.png");
        write_minimal_rgba_png(&img1, 64, 64, false);
        write_minimal_rgba_png(&img2, 64, 64, false);
        write_minimal_rgba_png(&img3, 64, 64, true);

        app_entity.update(cx, |app, cx| {
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.refresh_deck_items();
        });
        window.render_frame(cx);

        // 1. Verify bundled Inpaint & Cutout tabs in Providers → Kōbō (ComfyUI)
        #[cfg(target_os = "macos")]
        window.press("cmd-alt-g", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("alt-g", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).comfy.modal_open);

        window.click("providers-tab-comfy-inpaint", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).llm.providers_modal_tab,
            ProvidersModalTab::ComfyInpaint
        );
        assert!(window.find("providers-comfy-inpaint-panel").visible());
        assert_eq!(
            app_entity.read(cx).active_comfy_inpaint_workflow_stem().as_deref(),
            Some("sdxl-fooocus-inpaint"),
            "SDXL Fooocus Inpaint must be preferred default for generative Inpaint/Outpaint"
        );

        window.click("providers-tab-comfy-cutout", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).llm.providers_modal_tab,
            ProvidersModalTab::ComfyCutout
        );
        assert!(window.find("providers-comfy-cutout-panel").visible());
        assert_eq!(
            app_entity.read(cx).active_comfy_cutout_workflow_stem().as_deref(),
            Some("birefnet-cutout"),
            "birefnet-cutout must be discovered as Cutout default"
        );

        window.press("escape", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).comfy.modal_open);

        // 2. Multi-Image Reference Edit (1–3 staged images, Add/Remove toggle, max 3 cap, one-shot clear)
        app_entity.update(cx, |app, cx| {
            app.open_image_context_menu(img1.clone(), point(px(300.), px(240.)), false, window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("img-ctx-edit-image").visible());
        assert!(window.find("img-ctx-inpaint").visible());
        assert!(window.find("img-ctx-outpaint").visible());
        assert!(window.find("img-ctx-cutout").visible());
        assert!(window.find("img-ctx-crop").visible());

        window.click("img-ctx-edit-image", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::ComfyEdit);
        assert_eq!(app_entity.read(cx).all_staged_edit_images(), vec![img1.clone()]);
        assert!(window.find("jinrai-edit-image-bar").visible());
        assert!(window.find("edit-source-add-btn").visible());

        // Add image 2 via right-click context menu ("Add to Edit (1/3)")
        app_entity.update(cx, |app, cx| {
            app.open_image_context_menu(img2.clone(), point(px(320.), px(260.)), false, window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("img-ctx-edit-add").visible());
        window.click("img-ctx-edit-add", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).all_staged_edit_images(),
            vec![img1.clone(), img2.clone()]
        );

        // Clicking again toggles Remove from Edit ✓
        app_entity.update(cx, |app, cx| {
            app.open_image_context_menu(img2.clone(), point(px(320.), px(260.)), false, window, cx);
        });
        window.render_frame(cx);
        window.click("img-ctx-edit-remove", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).all_staged_edit_images(), vec![img1.clone()]);

        // Add img2 + img3 + img4 to hit max 4 refs — `+` button hides at 4/4
        let img4 = sess_dir.join("compass-ref.png");
        write_minimal_rgba_png(&img4, 64, 64, false);
        app_entity.update(cx, |app, cx| {
            app.add_edit_source_image(img2.clone(), window, cx);
            app.add_edit_source_image(img3.clone(), window, cx);
            app.add_edit_source_image(img4.clone(), window, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).all_staged_edit_images().len(), 4);
        assert!(
            window.try_find("edit-source-add-btn").is_none(),
            "Add-ref button must hide once 4/4 edit references are staged"
        );

        window.click("edit-image-clear-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).all_staged_edit_images().is_empty());

        // 3. Vision-row parity: single attached Vision image exposes Upscale & Inpaint quick actions
        app_entity.update(cx, |app, cx| {
            app.attach_vision_images(&[img1.clone()], Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-vision-attach-bar").visible());
        assert!(window.find("vision-action-upscale-btn").visible());
        assert!(window.find("vision-flip-to-inpaint-btn").visible());

        // Clicking Vision → Inpaint enters persistent Kōbō Mode directly in Mask tool & clears Vision attachment
        window.click("vision-flip-to-inpaint-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.vision_images.is_empty());
        assert!(app_entity.read(cx).layout.kobo_mode);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Mask);
        assert!(window.find("jinrai-kobo-workspace").visible());
        assert!(window.find("kobo-tool-rail").visible());
        assert!(window.find("kobo-options-ribbon").visible());
        assert!(window.find("kobo-inspector-dock").visible());

        // Negative invariant: pressing Esc inside Kōbō Mode NEVER nukes Kōbō!
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).layout.kobo_mode,
            "Esc inside persistent Kōbō Mode must NEVER close the workspace"
        );

        // Toggle back to Chat via top-bar Kōbō button
        window.click("top-bar-kobo-btn", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).layout.kobo_mode);

        // 4. Lightweight Preview Lightbox → Open in Kōbō handoff (preserving zoom) + Desktop Tool Rail + Dropdown Ribbon
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("keep prompt untouched".to_string(), false, window, cx);
            app.open_image_lightbox(img1.clone(), window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-image-lightbox-backdrop").visible());
        assert!(window.find("lightbox-gallery-counter").visible());
        assert!(window.find("lightbox-open-kobo-btn").visible());

        let initial_path = app_entity
            .read(cx)
            .overlays
            .image_lightbox
            .as_ref()
            .unwrap()
            .path
            .clone();
        window.press("right", cx);
        window.render_frame(cx);
        assert_ne!(
            app_entity.read(cx).overlays.image_lightbox.as_ref().unwrap().path,
            initial_path,
            "→ must step to next gallery image in Preview Lightbox"
        );
        window.press("left", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.image_lightbox.as_ref().unwrap().path,
            initial_path,
            "← must step back to previous gallery image"
        );

        // Zoom in during Preview Lightbox, then click Open in Kōbō — zoom MUST transfer cleanly!
        window.press("=", cx);
        window.render_frame(cx);
        let zoom_before = app_entity.read(cx).overlays.image_lightbox.as_ref().unwrap().zoom;
        assert!(zoom_before > 1.1, "expected zoom in to increase zoom above 1.0");
        window.click("lightbox-open-kobo-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.image_lightbox.is_none());
        assert!(app_entity.read(cx).layout.kobo_mode);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Mask);
        assert!(
            (app_entity.read(cx).kobo.zoom - zoom_before).abs() < 0.001,
            "Opening Kōbō from Preview Lightbox must preserve exact zoom"
        );
        assert!(window.find("jinrai-comfy-bar").visible());
        assert!(window.find("kobo-brush-size-select").visible());
        assert!(
            window.try_find("kobo-gallery-counter").is_none(),
            "Kōbō top ribbon should not duplicate gallery counter when Session Gallery is in Inspector"
        );
        let stage_bounds = window.find("kobo-canvas-stage").bounds();
        let timeline_bounds = window.find("kobo-timeline-bar").bounds();
        let footer_bounds = window.find("kobo-canvas-footer").bounds();
        assert!(
            timeline_bounds.origin.y >= stage_bounds.origin.y + stage_bounds.size.height - px(1.0)
                && footer_bounds.origin.y >= timeline_bounds.origin.y + timeline_bounds.size.height - px(1.0),
            "Fusion timeline bar must sit cleanly between canvas stage and Zoom/Fit footer"
        );
        assert!(window.find("kobo-undo-btn").visible());
        assert!(window.find("kobo-redo-btn").visible());
        assert!(window.find("kobo-zoom-label").visible());
        assert!(window.find("kobo-zoom-fit-btn").visible());
        let rail_btn_bounds = window.find("kobo-rail-mask").bounds();
        assert!(
            rail_btn_bounds.size.width >= px(32.0) && rail_btn_bounds.size.height >= px(32.0),
            "Left Tool Rail icons should use larger desktop sizing (got {rail_btn_bounds:?})"
        );

        // Brush cursor ring appears over the image and immediately hides when pointer leaves the image!
        let stage_center = stage_bounds.center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: stage_center,
                pressed_button: None,
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.brush_cursor_img_pos.is_some(),
            "Hovering over canvas image in Mask tool must track brush cursor"
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(10.0), px(10.0)),
                pressed_button: None,
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.brush_cursor_img_pos.is_none(),
            "Moving pointer outside the displayed image must hide the brush cursor ring immediately"
        );

        // Negative invariant: ZERO bare single-letter / bare printable shortcuts in Kōbō!
        // Even with canvas focus, pressing h/b/e/x/o/c/i/p/[/]/space/=/-/0 must NEVER switch tools,
        // change brush size/mode, or zoom (modified Ctrl+= / Ctrl+- / Ctrl+0 still zoom).
        let r0 = app_entity.read(cx).kobo.brush_radius_px;
        let z0 = app_entity.read(cx).kobo.zoom;
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Mask);
        for key in ["h", "e", "x", "o", "c", "i", "p", "[", "]", "=", "-", "0", "space"] {
            window.press(key, cx);
        }
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.tool,
            KoboTool::Mask,
            "Bare single-letter keys must never switch Kōbō tools"
        );
        assert_eq!(
            app_entity.read(cx).kobo.brush_radius_px,
            r0,
            "Bare [ / ] must not change Kōbō brush size"
        );
        assert!(
            (app_entity.read(cx).kobo.zoom - z0).abs() < 0.001,
            "Bare = / - / 0 must not zoom Kōbō canvas"
        );
        // Modified Ctrl+= / Ctrl+0 zoom canvas cleanly; picker open+Esc returns focus to kobo.focus_handle!
        window.press("ctrl-=", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).kobo.zoom > z0, "Ctrl+= must zoom Kōbō canvas in");
        window.press("ctrl-0", cx);
        window.render_frame(cx);
        assert!(
            (app_entity.read(cx).kobo.zoom - 1.0).abs() < 0.001,
            "Ctrl+0 must reset Kōbō canvas zoom to Fit"
        );
        window.click("kobo-brush-size-select", cx);
        window.render_frame(cx);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.focus_handle.is_focused(window),
            "Closing a Kōbō picker must restore focus to kobo.focus_handle (not unmounted prompt.input)"
        );

        // Switch tools via real Tool Rail button clicks + real mouse Paint -> Subtract -> Undo -> Invert!
        window.click("kobo-rail-erase", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Erase);
        window.click("kobo-rail-mask", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Mask);

        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: stage_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: stage_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.mask_strokes.len(), 1);
        assert!(
            !app_entity.read(cx).kobo.mask_preview_cache.2.is_empty(),
            "Painting on Kōbō canvas must populate composited mask preview rects"
        );

        // Toggle away from Kōbō Mode to Chat and back -> mask stroke & image MUST persist!
        window.press("ctrl-alt-k", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).layout.kobo_mode);
        window.press("ctrl-alt-k", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.kobo_mode);
        assert_eq!(
            app_entity.read(cx).kobo.mask_strokes.len(),
            1,
            "Switching Chat ↔ Kōbō must preserve mask strokes and state"
        );

        // Left Tool Rail separates Inpaint vs Erase Object (sdxl-fooocus-remove default, with
        // optional Gauge toggle for 1s LaMa spot-heal), while Mask Add/Remove and Clear are shared!
        window.click("kobo-rail-erase", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Erase);
        assert!(
            window.find("kobo-erase-info-note").visible(),
            "Erase Object tool must display 0-prompt removal guidance"
        );
        assert!(
            window.try_find("kobo-inspector-prompt-input").is_none(),
            "0-prompt Erase Object mode must not show an unnecessary prompt textarea"
        );
        assert!(window.find("kobo-mask-mode-paint").visible());
        assert!(window.find("kobo-mask-mode-erase").visible());
        assert!(window.find("kobo-mask-clear-btn").visible());
        // Erase Object has its own truthful top-bar workflow selector (ComfyEraseWorkflow) instead of
        // silently ignoring the Inpaint dropdown or hiding behind a separate Gauge button!
        assert!(window.try_find("kobo-erase-fast-lama-btn").is_none());
        assert!(
            window.try_find("kobo-intent-strength-wrap").is_none(),
            "Erase Object must not show a misleading Inpaint Strength bar"
        );
        assert_eq!(
            app_entity.read(cx).kobo_effective_erase_workflow_stem().as_deref(),
            Some("sdxl-fooocus-remove"),
            "Erase Object must default to generative sdxl-fooocus-remove"
        );
        // Open top-bar Erase workflow picker -> strictly lists removal workflows, switches cleanly to lama-remove
        window.click("comfy-wf-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::ComfyEraseWorkflow),
            "Erase Object top bar picker must open ComfyEraseWorkflow, not ComfyInpaintWorkflow"
        );
        {
            let items: Vec<String> = app_entity
                .read(cx)
                .overlays
                .picker_all_items
                .iter()
                .map(|s| s.to_string())
                .collect();
            assert!(items.iter().any(|s| s == "sdxl-fooocus-remove"));
            assert!(items.iter().any(|s| s == "lama-remove"));
            assert!(
                !items.iter().any(|s| s == "sdxl-fooocus-inpaint"),
                "Erase workflow picker must not mix in generative Inpaint workflows: {items:?}"
            );
        }
        window.press("escape", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.set_erase_comfy_workflow("lama-remove", cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo_effective_erase_workflow_stem().as_deref(),
            Some("lama-remove"),
            "Selecting lama-remove in top bar must switch Erase Object to lama-remove"
        );
        assert!(
            window.try_find("kobo-sliders-btn").is_none(),
            "Promptless/samplerless lama-remove must hide irrelevant sampler Sliders control"
        );
        app_entity.update(cx, |app, cx| {
            app.set_erase_comfy_workflow("sdxl-fooocus-remove", cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo_effective_erase_workflow_stem().as_deref(),
            Some("sdxl-fooocus-remove")
        );

        // Verify Inpaint (Mask) picker excludes removal workflows AND local tools show zero-CLS local bar!
        let stage_y_erase = f32::from(window.find("kobo-canvas-stage").bounds().origin.y);
        window.click("kobo-rail-mask", cx);
        window.render_frame(cx);
        window.click("comfy-wf-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::ComfyInpaintWorkflow)
        );
        {
            let items: Vec<String> = app_entity
                .read(cx)
                .overlays
                .picker_all_items
                .iter()
                .map(|s| s.to_string())
                .collect();
            assert!(items.iter().any(|s| s == "sdxl-fooocus-inpaint"));
            assert!(
                !items.iter().any(|s| s == "lama-remove" || s == "sdxl-fooocus-remove"),
                "Inpaint/Outpaint picker must exclude Erase workflows: {items:?}"
            );
        }
        window.press("escape", cx);
        window.render_frame(cx);

        // Local tools (Tone & Color, Crop) show calm 34px Local Context Bar with ZERO vertical layout shift!
        window.click("kobo-rail-tone-color", cx);
        window.render_frame(cx);
        assert!(window.find("kobo-local-context-bar").visible());
        assert!(window.find("kobo-local-vision-model-select").visible());
        assert!(
            window.try_find("comfy-wf-select").is_none(),
            "Local Tone & Color tool must not display ComfyUI Inpaint workflow picker"
        );
        let stage_y_local = f32::from(window.find("kobo-canvas-stage").bounds().origin.y);
        assert!(
            (stage_y_local - stage_y_erase).abs() <= 1.0,
            "Switching between ComfyUI Erase and Local Tone & Color must cause 0px vertical CLS (erase={stage_y_erase}, local={stage_y_local})"
        );
        // Switch back to Erase for the rest of this test
        window.click("kobo-rail-erase", cx);
        window.render_frame(cx);

        // Click kobo-mask-mode-erase to flip Mask Layer modifier (Paint -> Erase) WITHOUT switching active tool!
        assert_eq!(
            app_entity.read(cx).kobo.mask_brush_mode,
            jinrai_core::kobo_image::MaskBrushMode::Paint
        );
        window.click("kobo-mask-mode-erase", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.tool,
            KoboTool::Erase,
            "Switching mask add/remove modifier must not change active tool"
        );
        assert_eq!(
            app_entity.read(cx).kobo.mask_brush_mode,
            jinrai_core::kobo_image::MaskBrushMode::Erase
        );

        // Increase brush radius and subtract over the painted dot -> 0 rects left!
        app_entity.update(cx, |app, cx| app.kobo_mask_set_radius(r0 + 8.0, cx));
        window.render_frame(cx);
        let stage_center2 = window.find("kobo-canvas-stage").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: stage_center2,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: stage_center2,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.mask_strokes.len(), 2);
        assert!(
            app_entity.read(cx).kobo.mask_preview_cache.2.is_empty(),
            "Subtracting over a painted dot must completely remove all mask preview rects"
        );

        // Undo Subtract -> red mask reappears; Alt+drag while in Add mode subtracts on the fly!
        window.press("ctrl-z", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).kobo.mask_preview_cache.2.is_empty());
        window.click("kobo-mask-mode-paint", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.mask_brush_mode,
            jinrai_core::kobo_image::MaskBrushMode::Paint
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: stage_center2,
                modifiers: gpui_kit::Modifiers {
                    alt: true,
                    ..Default::default()
                },
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: stage_center2,
                modifiers: gpui_kit::Modifiers {
                    alt: true,
                    ..Default::default()
                },
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.mask_preview_cache.2.is_empty(),
            "Alt+drag in Add Mask mode must subtract from the mask cleanly"
        );

        // Explicit Clear button clears all strokes cleanly; switch back to Inpaint (B) for Invert!
        window.click("kobo-mask-clear-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).kobo.mask_strokes.is_empty());
        assert!(app_entity.read(cx).kobo.mask_preview_cache.2.is_empty());

        window.click("kobo-rail-mask", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Mask);
        window.click("kobo-mask-invert-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).kobo.mask_invert);
        assert!(!app_entity.read(cx).kobo.mask_preview_cache.2.is_empty());

        // Outpaint → Qwen warning shows if a user manually selects a custom Qwen workflow + 1-click Switch to SDXL Fooocus!
        window.click("kobo-rail-outpaint", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Outpaint);
        assert!(window.try_find("kobo-outpaint-qwen-warn").is_none());
        app_entity.update(cx, |app, cx| {
            app.kobo.workflow_override = Some("qwen-inpaint-custom".to_string());
            cx.notify();
        });
        window.render_frame(cx);
        assert!(
            window.find("kobo-outpaint-qwen-warn").visible(),
            "Selecting a Qwen workflow in Outpaint mode must show Qwen Outpaint warning"
        );
        window.click("kobo-outpaint-switch-flux-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).active_comfy_outpaint_workflow_stem().as_deref(),
            Some("sdxl-fooocus-inpaint")
        );
        assert!(app_entity.read(cx).kobo.workflow_override.is_none());
        assert!(window.try_find("kobo-outpaint-qwen-warn").is_none());
        assert!(window.find("kobo-outpaint-aspect-select").visible());
        // Direct real-input SE corner anchor drag outward expands BOTH right & bottom smoothly!
        let (se_x, se_y) = {
            let app = app_entity.read(cx);
            let sb = app.kobo.stage_bounds.get();
            let (l, t, dw, dh) = JinraiApp::kobo_image_disp_rect(&app.kobo);
            (f32::from(sb.origin.x) + l + dw, f32::from(sb.origin.y) + t + dh)
        };
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(se_x), px(se_y)),
                pressed_button: None,
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.outpaint_hover_handle,
            Some(OutpaintDragHandle::SE),
            "Hovering SE corner of Outpaint frame must highlight SE anchor"
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: point(px(se_x), px(se_y)),
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(se_x + 80.0), px(se_y + 80.0)),
                pressed_button: Some(MouseButton::Left),
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: point(px(se_x + 80.0), px(se_y + 80.0)),
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        {
            let pad = app_entity.read(cx).kobo.outpaint_pad;
            assert!(
                pad.right > 0 && pad.bottom > 0 && pad.left == 0 && pad.top == 0,
                "Dragging SE corner anchor must expand right & bottom simultaneously (got {pad:?})"
            );
        }
        assert!(window.find("kobo-outpaint-dim-badge").visible());
        window.click("kobo-outpaint-aspect-select", cx);
        window.render_frame(cx);
        window.press("down", cx); // 16:9 is item 1 (after Free)
        window.press("enter", cx);
        window.render_frame(cx);
        {
            let pad = app_entity.read(cx).kobo.outpaint_pad;
            assert!(
                pad.left > 0 && pad.right > 0 && pad.top == 0 && pad.bottom == 0,
                "16:9 outpaint on 64×64 square should pad left/right only (got {pad:?})"
            );
        }

        // Crop → pick 1:1 from Aspect dropdown + Save Crop in Inspector → creates <stem>-crop.png + Before/After!
        window.click("kobo-rail-crop", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Crop);
        assert!(window.find("kobo-crop-aspect-select").visible());
        assert!(window.find("kobo-crop-apply-select").visible());
        window.click("kobo-run-active-btn", cx);
        window.render_frame(cx);
        let cropped_path = app_entity.read(cx).kobo.path.clone().unwrap();
        assert_ne!(cropped_path, img1, "Local crop must save a non-destructive new PNG");
        assert!(cropped_path.is_file(), "Cropped PNG must exist on disk");
        assert!(img1.is_file(), "Original PNG must remain untouched on disk");
        assert!(
            cropped_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .contains("-crop")
        );
        assert_eq!(app_entity.read(cx).kobo.before_path.as_ref(), Some(&img1));
        assert!(window.find("kobo-before-after-btn").visible());
        // Newest branch tip stays Action Panel ONLY (not a historic milestone yet!)
        assert!(
            window.find("kobo-inspector-action-card").visible(),
            "Newest tip must keep Action Panel active"
        );
        assert!(
            window.try_find("kobo-milestone-inspector-card").is_none(),
            "Newest tip must NOT show Milestone Panel"
        );
        window.click("kobo-before-after-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).kobo.showing_before);
        window.click("kobo-before-after-btn", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).kobo.showing_before);

        // Undo-to-Fork ("missing frame in between"):
        // Clicking Undo from Crop -> Origin restores the Crop tool & live Action Panel with the
        // Forking banner IMMEDIATELY (never traps in a read-only Origin panel — tweak & Run to fork in 1 click!).
        window.click("kobo-undo-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.path.as_ref(),
            Some(&img1),
            "Undo button in Crop tool must roll timeline back to Origin in 0ms"
        );
        assert_eq!(
            app_entity.read(cx).kobo.tool,
            KoboTool::Crop,
            "Undo must restore the undone step's exact tool directly"
        );
        assert!(
            window.find("kobo-timeline-rollback-bar").visible(),
            "Rolling back must render the vertical rollback marker"
        );
        assert!(
            window.find("kobo-inspector-action-card").visible(),
            "Undo must keep live Action Panel open so the user can tweak and fork immediately"
        );
        assert!(window.try_find("kobo-milestone-inspector-card").is_none());
        assert!(
            window.find("kobo-branching-banner").visible(),
            "Undo onto a parent milestone must show the Forking banner in Action Panel"
        );
        // Perform a second Crop immediately WITHOUT clicking any toolbar button -> forks onto Row 1!
        // Stable chronological order: Row 0 keeps Branch A (`cropped_path`), Row 1 keeps Branch B (`cropped_branch_b`).
        window.click("kobo-run-active-btn", cx);
        window.render_frame(cx);
        let cropped_branch_b = app_entity.read(cx).kobo.path.clone().unwrap();
        assert_ne!(cropped_branch_b, cropped_path);
        assert!(window.find("kobo-timeline-lane-0").visible());
        assert!(
            window.find("kobo-timeline-lane-1").visible(),
            "Forking must render a 2nd multi-track swimlane in the Milestone Bar"
        );
        assert!(window.find("kobo-milestone-tile-1-0").visible());
        // Click Row 0's `kobo-milestone-pill-1` -> switches to Branch A (cropped_path) WITHOUT jumping rows!
        let lane0_pill1 = window.find("kobo-milestone-pill-1").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: lane0_pill1,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.path.as_ref(),
            Some(&cropped_path),
            "Clicking Row 0 tile must switch cleanly to Attempt A"
        );
        // Click Row 1's `kobo-milestone-tile-1-0` -> switches to Branch B in place (Row 1 stays Row 1)!
        let lane1_center = window.find("kobo-milestone-tile-1-0").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: lane1_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.path.as_ref(),
            Some(&cropped_branch_b),
            "Clicking Row 1 tile must switch to Attempt B without reordering swimlanes"
        );
        // Switch back to Row 0 (cropped_path) for downstream replay & delete-tip tests
        let lane0_pill1_again = window.find("kobo-milestone-pill-1").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: lane0_pill1_again,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.path.as_ref(), Some(&cropped_path));
        // Gallery Stacks (default Stacked = every branch tip visible, shared Origin collapsed!):
        assert!(window.find("kobo-gallery-stack-btn").visible());
        {
            let app = app_entity.read(cx);
            let live_items: Vec<_> = app.deck.items.iter().filter(|it| !it.in_trash).cloned().collect();
            let stacked = app.build_stacked_gallery_entries(&live_items);
            assert!(
                stacked.iter().any(|e| e.item.path == cropped_path && e.stack_count == 2 && e.has_forks),
                "Stacked Gallery must show Branch A tip with fork stack badge"
            );
            assert!(
                stacked.iter().any(|e| e.item.path == cropped_branch_b && e.stack_count == 2 && e.has_forks),
                "Stacked Gallery must show Branch B tip with fork stack badge"
            );
            assert!(
                !stacked.iter().any(|e| e.item.path == img1),
                "Stacked Gallery must hide intermediate ancestor Origin until expanded or Flat mode"
            );
        }
        // SQLite persistence check: reloading cropped_path restores all 3 nodes (Origin + 2 branches)!
        {
            let loaded = app_entity
                .read(cx)
                .store
                .load_kobo_timeline_for_path(&cropped_path.to_string_lossy())
                .unwrap()
                .expect("Kōbō timeline must persist in SQLite");
            assert_eq!(loaded.nodes.len(), 3);
        }

        // Swimlane Context Menu:
        // 1) Append a 2nd step on Branch A (`Origin -> Crop1 (cropped_path) -> Crop2 (tip)`),
        //    right-click Crop1 (historic) -> Replay -> Tip replays BOTH steps and lands back on Tip (Action Panel)!
        // 2) Right-click Tip (Crop2) -> `Delete Tip` deletes Crop2 and promotes Crop1 (`cropped_path`) back to Tip!
        // 3) Right-click Origin -> `Fork from Origin` opens Action Panel with Forking banner!
        window.click("kobo-run-active-btn", cx);
        window.render_frame(cx);
        let cropped_step2 = app_entity.read(cx).kobo.path.clone().unwrap();
        assert_ne!(cropped_step2, cropped_path);
        assert!(window.find("kobo-milestone-pill-2").visible());

        // Right-click historic milestone Crop1 (`kobo-milestone-pill-1`) -> open context menu & test Replay -> Tip!
        let pill1_center = window.find("kobo-milestone-pill-1").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: pill1_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            window.find("jinrai-kobo-ms-context-menu").visible(),
            "Right-clicking any swimlane tile must open the Milestone Swimlane context menu"
        );
        assert!(window.find("kobo-ms-ctx-edit").visible());
        assert!(window.find("kobo-ms-ctx-fork").visible());
        assert!(window.find("kobo-ms-ctx-replay").visible());
        assert!(window.find("kobo-ms-ctx-suppress").visible());
        assert!(window.find("kobo-ms-ctx-delete").visible());

        // Click `Replay → Tip` from context menu -> replays Crop1 + Crop2 cleanly and lands on updated Tip!
        let replay_ctx_center = window.find("kobo-ms-ctx-replay").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: replay_ctx_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: replay_ctx_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(window.try_find("jinrai-kobo-ms-context-menu").is_none());
        assert!(
            window.find("kobo-inspector-action-card").visible(),
            "Completing Replay → Tip must land cleanly back on the newest Tip (Action Panel)"
        );
        assert!(window.try_find("kobo-milestone-inspector-card").is_none());
        let replayed_tip_path = app_entity.read(cx).kobo.path.clone().unwrap();
        let replayed_crop1_path = app_entity
            .read(cx)
            .kobo
            .timeline
            .as_ref()
            .unwrap()
            .active_lineage()[1]
            .output_path
            .clone();
        assert_ne!(replayed_tip_path, cropped_step2, "Replay → Tip must generate fresh replayed tip output");

        // Right-click the Tip (`kobo-milestone-pill-2`) -> `Delete Tip` promotes Crop1 to be the new Tip!
        let pill2_center = window.find("kobo-milestone-pill-2").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: pill2_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("jinrai-kobo-ms-context-menu").visible());
        assert!(window.find("kobo-ms-ctx-fork-parent").visible());
        assert!(window.find("kobo-ms-ctx-delete").visible());
        let del_tip_center = window.find("kobo-ms-ctx-delete").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: del_tip_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: del_tip_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.path.as_ref().map(|p| p.to_string_lossy().to_string()),
            Some(replayed_crop1_path.clone()),
            "Deleting the Tip must promote the previous milestone to be the new Tip"
        );
        assert!(
            window.find("kobo-inspector-action-card").visible(),
            "Promoted previous milestone is now the newest Tip -> Action Panel must be active"
        );
        assert!(window.try_find("kobo-milestone-inspector-card").is_none());

        // Right-click Origin (`kobo-milestone-pill-0`) -> `Fork from Origin` arms Action Panel with Forking banner!
        let pill0_center = window.find("kobo-milestone-pill-0").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: pill0_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("kobo-ms-ctx-fork").visible());
        let fork_orig_center = window.find("kobo-ms-ctx-fork").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: fork_orig_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: fork_orig_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("kobo-inspector-action-card").visible());
        assert!(
            window.find("kobo-branching-banner").visible(),
            "Fork from Origin via context menu must arm Action Panel with Forking banner"
        );

        // Undo-to-Fork & Context-Menu "Restore Tool/Mask & Fork" on an Inpaint step with real mask strokes:
        // Verify Undo restores the exact KoboTool::Mask, mask strokes, live mask preview cache, and prompt
        // onto the parent (before) image in Action Panel (never trapping on a read-only Milestone Panel),
        // and verify Redo -> right-click Tip -> "Restore Tool/Mask & Fork" restores the exact same mask/prompt!
        let inpaint_out = img1.parent().unwrap().join("inpaint_step_undo_test.png");
        std::fs::copy(&img1, &inpaint_out).unwrap();
        let saved_strokes = vec![jinrai_core::kobo_image::MaskStroke {
            mode: jinrai_core::kobo_image::MaskBrushMode::Paint,
            radius_px: 28.0,
            points: vec![(12.0, 14.0), (48.0, 44.0)],
        }];
        let saved_prompt = "antique brass compass on weathered oak".to_string();
        let inpaint_node_id = app_entity.update(cx, |app, cx| {
            let parent_id = app
                .kobo
                .timeline
                .as_ref()
                .unwrap()
                .active_node_id
                .clone();
            let nid = app.kobo.timeline.as_mut().unwrap().append_child(
                &parent_id,
                jinrai_core::kobo_timeline::MilestoneOp::Inpaint {
                    prompt: saved_prompt.clone(),
                    negative_prompt: None,
                    workflow: Some("sdxl-fooocus-inpaint".to_string()),
                    seed: Some(42),
                    strokes: saved_strokes.clone(),
                    invert: true,
                },
                inpaint_out.to_string_lossy().to_string(),
            );
            app.kobo_swap_canvas_image(inpaint_out.clone(), Some(img1.clone()), false, cx);
            app.kobo.tool = KoboTool::Pan;
            app.kobo.inspected_milestone_id = None;
            app.kobo.milestone_panel_active = false;
            cx.notify();
            nid
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.path.as_ref(), Some(&inpaint_out));
        assert!(app_entity.read(cx).kobo.mask_strokes.is_empty());

        // 1) Real-input Undo button click -> steps back to Origin AND restores Inpaint tool, mask strokes,
        //    invert flag, mask_preview_cache, and prompt text live in Action Panel!
        window.click("kobo-undo-btn", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert_eq!(app.kobo.path.as_ref(), Some(&img1));
            assert_eq!(app.kobo.tool, KoboTool::Mask);
            assert_eq!(app.kobo.mask_strokes, saved_strokes);
            assert!(app.kobo.mask_invert);
            assert!(
                !app.kobo.mask_preview_cache.2.is_empty(),
                "Undo of an Inpaint step must rebuild live mask_preview_cache on the canvas"
            );
            assert_eq!(app.kobo.prompt_input.read(cx).value(), saved_prompt);
        }
        assert!(window.find("kobo-inspector-action-card").visible());
        assert!(window.try_find("kobo-milestone-inspector-card").is_none());
        assert!(window.find("kobo-branching-banner").visible());

        // 2) Real-input Redo jumps cleanly back forward to the Inpaint tip (and clears draft mask overlay),
        //    then opening the Tip's context menu and clicking "Restore Tool/Mask & Fork" restores it again!
        window.click("kobo-redo-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.path.as_ref(), Some(&inpaint_out));
        assert!(
            app_entity.read(cx).kobo.mask_strokes.is_empty(),
            "Redo forward onto rendered output must clear draft mask strokes"
        );
        app_entity.update(cx, |app, cx| {
            app.open_kobo_milestone_context_menu(
                inpaint_node_id.clone(),
                point(px(260.), px(260.)),
                cx,
            );
        });
        window.render_frame(cx);
        assert!(window.find("kobo-ms-ctx-fork-parent").visible());
        let restore_ctx_center = window.find("kobo-ms-ctx-fork-parent").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: restore_ctx_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: restore_ctx_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert_eq!(app.kobo.path.as_ref(), Some(&img1));
            assert_eq!(app.kobo.tool, KoboTool::Mask);
            assert_eq!(app.kobo.mask_strokes, saved_strokes);
            assert!(app.kobo.mask_invert);
            assert!(!app.kobo.mask_preview_cache.2.is_empty());
            assert_eq!(app.kobo.prompt_input.read(cx).value(), saved_prompt);
        }
        assert!(window.find("kobo-inspector-action-card").visible());
        assert!(window.find("kobo-branching-banner").visible());
        // Reload original `cropped_path` branch cleanly for the rest of the test
        app_entity.update(cx, |app, cx| {
            app.kobo_load_image(PathBuf::from(&replayed_crop1_path), false, cx);
        });
        window.render_frame(cx);
        let cropped_path = PathBuf::from(&replayed_crop1_path);

        // Cutout tool exposes Trimmed <-> Full-Frame mode toggle & single Run Cutout button in Right Inspector!
        window.click("kobo-rail-cutout", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Cutout);
        assert!(window.find("kobo-cutout-mode-btn").visible());
        assert!(window.find("kobo-run-active-btn").visible());
        assert_eq!(app_entity.read(cx).kobo.cutout_output_mode, CutoutOutputMode::Trimmed);
        window.click("kobo-cutout-mode-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.cutout_output_mode, CutoutOutputMode::FullFrame);

        // Resizable Kōbō panes: drag Left Tool Rail wider (into 2-column mode!) & drag Right Inspector wider!
        let rail_bar_center = window.find("kobo-rail-resize-bar").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: rail_bar_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: point(rail_bar_center.x + px(44.0), rail_bar_center.y),
                pressed_button: Some(MouseButton::Left),
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: point(rail_bar_center.x + px(44.0), rail_bar_center.y),
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.rail_width >= 74.0,
            "Dragging kobo-rail-resize-bar right must snap Tool Rail into tight 2-column layout (76px)"
        );
        // Zero dead right-side whitespace on 2-column tool rail!
        let rail_b = window.find("kobo-tool-rail").bounds();
        let erase_b = window.find("kobo-rail-erase").bounds();
        let right_margin = f32::from(rail_b.right() - erase_b.right());
        assert!(
            right_margin >= 1.0 && right_margin <= 5.0,
            "2-col tool rail must have tight symmetric right margin (got {right_margin}px)"
        );
        // Trailing 5th icon (`kobo-rail-crop`) in 2-column mode must be LEFT-justified with `kobo-rail-pan`!
        let pan_x = window.find("kobo-rail-pan").bounds().origin.x;
        let crop_x = window.find("kobo-rail-crop").bounds().origin.x;
        assert!(
            (f32::from(pan_x) - f32::from(crop_x)).abs() <= 1.0,
            "Expanded 2-column tool rail must left-justify trailing icons (pan_x={pan_x:?}, crop_x={crop_x:?})"
        );

        // Moving the active cropped milestone PNG to Deck Trash must sync Kōbō's timeline & canvas
        // cleanly back to Origin, switching Gallery dropdown -> Trash shows the trashed item +
        // Empty Trash flow, and Restoring from Trash brings the milestone right back!
        app_entity.update(cx, |app, cx| {
            app.kobo_load_image(cropped_path.clone(), false, cx);
            app.trash_deck_item_path(&cropped_path, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.path.as_ref(),
            Some(&img1),
            "Trashing active cropped milestone must cleanly step Kōbō back to live Origin"
        );
        // Navigate to Trash via Kōbō's Gallery Scope dropdown -> see Restore + Empty Trash controls!
        assert!(window.find("kobo-gallery-scope-select").visible());
        window.click("kobo-gallery-scope-select", cx);
        window.render_frame(cx);
        window.press("down", cx); // Favorites
        window.press("down", cx); // All Galleries
        window.press("down", cx); // Trash
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).deck.scope, DeckScope::Trash);
        assert!(window.find("kobo-empty-trash-btn").visible());
        assert!(window.find("kobo-trash-restore-0").visible());
        // Click Empty Trash -> shows red 2-step confirmation bar -> Cancel cleanly
        window.click("kobo-empty-trash-btn", cx);
        window.render_frame(cx);
        assert!(window.find("kobo-empty-trash-confirm-bar").visible());
        window.click("kobo-empty-trash-cancel-btn", cx);
        window.render_frame(cx);
        assert!(window.try_find("kobo-empty-trash-confirm-bar").is_none());
        // Click Restore directly on the trashed thumbnail -> restores file & SQLite milestone!
        window.click("kobo-trash-restore-0", cx);
        window.render_frame(cx);
        {
            let restored_tl = app_entity
                .read(cx)
                .store
                .load_kobo_timeline_for_path(&cropped_path.to_string_lossy())
                .unwrap()
                .expect("Restoring trashed PNG must restore its SQLite milestone lookup");
            assert!(restored_tl.active_lineage().len() >= 2);
        }
        // Switch Gallery dropdown back to Session Gallery
        app_entity.update(cx, |app, cx| {
            app.deck.scope = DeckScope::Session;
            app.refresh_deck_items();
            cx.notify();
        });
        window.render_frame(cx);
        let insp_bar_center = window.find("kobo-inspector-resize-bar").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: insp_bar_center,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: point(insp_bar_center.x - px(120.0), insp_bar_center.y),
                pressed_button: Some(MouseButton::Left),
                modifiers: gpui_kit::Modifiers::default(),
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: point(insp_bar_center.x - px(120.0), insp_bar_center.y),
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.inspector_width >= 430.0,
            "Dragging kobo-inspector-resize-bar left must widen Right Inspector & Gallery dock"
        );

        // Right Inspector Dock toggles cleanly via Alt+D
        assert!(window.find("kobo-inspector-dock").visible());
        #[cfg(target_os = "macos")]
        window.press("ctrl-shift-d", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("alt-d", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).kobo.inspector_open);
        assert!(window.try_find("kobo-inspector-dock").is_none());
        #[cfg(target_os = "macos")]
        window.press("ctrl-shift-d", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("alt-d", cx);
        window.render_frame(cx);
        assert!(window.find("kobo-inspector-dock").visible());

        // Auto-checkerboard transparency backdrop on RGBA cutout PNG inside Kōbō AND Deck Inspect
        app_entity.update(cx, |app, cx| {
            app.kobo_load_image(img3.clone(), false, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).kobo.has_alpha, "RGBA cutout PNG must auto-detect alpha");
        window.click("kobo-checkerboard-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.checkerboard_override, Some(false));

        // Exit Kōbō Mode cleanly back to Chat -> negative invariant: prompt draft untouched!
        window.click("top-bar-kobo-btn", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).layout.kobo_mode);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_str(),
            "keep prompt untouched"
        );

        // Inspecting RGBA PNG in Deck Inspect auto-enables checkerboard & shows Kōbō + checkerboard buttons
        app_entity.update(cx, |app, cx| {
            app.inspect_image_in_deck(img3.clone(), cx);
        });
        window.render_frame(cx);
        assert!(window.find("deck-inspect-checkerboard-btn").visible());
        assert!(window.find("deck-inspect-kobo-btn").visible());
        assert_eq!(app_entity.read(cx).deck.alpha_cache.get(&img3), Some(&true));

        // 5. Slash commands (/crop-image, /outpaint-image) enter persistent Kōbō Mode directly
        app_entity.update(cx, |app, cx| {
            app.comfy.active_image = Some(img1.clone());
            app.send_prompt_from_text("/crop-image".to_string(), true, window, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.kobo_mode);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Crop);

        app_entity.update(cx, |app, cx| {
            app.send_prompt_from_text("/outpaint-image 16:9".to_string(), true, window, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.kobo_mode);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Outpaint);
        assert_eq!(app_entity.read(cx).layout.model_bar_mode, ModelBarMode::ComfyInpaint);

        // /erase-image enters Kōbō directly in Erase Object (LaMa) mode (no Wand enhance button needed)
        app_entity.update(cx, |app, cx| {
            app.send_prompt_from_text("/erase-image".to_string(), true, window, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.kobo_mode);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Erase);
        assert!(window.try_find("kobo-enhance-prompt-btn").is_none());

        // Switching to Edit via Tool Rail exposes inline Kōbō Wand Enhance button,
        // Gallery dropdown (`kobo-edit-gallery-ref-select`), AND separate external file button (`kobo-edit-add-ref-btn`)!
        window.click("kobo-rail-edit", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Edit);
        assert!(window.find("kobo-edit-gallery-ref-select").visible());
        assert!(window.find("kobo-edit-add-ref-btn").visible());
        let refs_before = app_entity.read(cx).all_staged_edit_images().len();
        window.click("kobo-edit-gallery-ref-select", cx);
        window.render_frame(cx);
        window.press("down", cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).all_staged_edit_images().len() > refs_before,
            "Selecting an image from Kōbō Edit Gallery dropdown must add it cleanly"
        );
        app_entity.update(cx, |app, cx| {
            app.comfy.editing_extra_images.clear();
            cx.notify();
        });
        // Pose tool also exposes Gallery dropdown + separate external file button!
        window.click("kobo-rail-pose", cx);
        window.render_frame(cx);
        assert!(window.find("kobo-pose-gallery-ref-select").visible());
        assert!(window.find("kobo-pose-add-ref-btn").visible());
        window.click("kobo-rail-edit", cx);
        window.render_frame(cx);
        assert!(window.find("kobo-enhance-prompt-btn").visible());
        assert!(window.try_find("kobo-enhance-undo-btn").is_none());
        app_entity.update(cx, |app, cx| {
            app.kobo.pre_enhance_prompt = Some("make her pants olive green".to_string());
            app.kobo.prompt_input.update(cx, |inp, cx| {
                inp.set_value("Change her pants to olive utility cargo pants keeping pose identical.".to_string(), window, cx);
            });
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.find("kobo-enhance-undo-btn").visible());
        window.click("kobo-enhance-undo-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.prompt_input.read(cx).value().as_str(),
            "make her pants olive green"
        );
        assert!(window.try_find("kobo-enhance-undo-btn").is_none());

        // 6. /draft-image-edit & /render-image-edit dispatch prep + TurnKind::EditPrompt card handoff
        window.click("top-bar-kobo-btn", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).layout.kobo_mode);
        app_entity.update(cx, |app, cx| {
            app.comfy.active_image = Some(img1.clone());
            app.comfy.diffusion_enabled = true;
            let mut draft_cmd = "/draft-image-edit\nMake her pants olive green and add coastal props".to_string();
            let prep_draft = app
                .try_dispatch_slash_or_direct(&mut draft_cmd, false, window, cx)
                .expect("/draft-image-edit must prep Vision LLM turn");
            assert_eq!(prep_draft.reply_turn_kind, TurnKind::EditPrompt);
            assert!(!prep_draft.auto_render_after_draw);
            assert!(prep_draft.fresh_vision_context);
            assert_eq!(app.prompt.vision_images, vec![img1.clone()]);

            let mut render_cmd = "/render-image-edit qwen-edit-turbo 2mp\nChange jacket to red leather".to_string();
            let prep_render = app
                .try_dispatch_slash_or_direct(&mut render_cmd, false, window, cx)
                .expect("/render-image-edit must prep Vision LLM + auto-Edit turn");
            assert_eq!(prep_render.reply_turn_kind, TurnKind::EditPrompt);
            assert!(prep_render.auto_render_after_draw);
            assert_eq!(prep_render.forced_comfy_role, Some(WorkflowRole::Edit));
            assert_eq!(prep_render.forced_comfy_source, Some(img1.clone()));
            assert_eq!(prep_render.draw_render_overrides.workflow.as_deref(), Some("qwen-edit-turbo"));
            assert_eq!(prep_render.edit_resolution_override, Some(1408));

            // Seed a TurnKind::EditPrompt card and verify `Open in Kōbō` handoff loads Edit + prompt!
            let sid = app.active_session_id.clone();
            let u_turn = app
                .store
                .append_turn_with_kind_and_images(
                    &sid,
                    "user",
                    "/draft-image-edit\nMake her pants navy",
                    "",
                    "",
                    TurnKind::Chat,
                    &[img1.to_string_lossy().to_string()],
                )
                .unwrap();
            let a_turn = app
                .store
                .append_turn_with_kind(
                    &sid,
                    "assistant",
                    "```prompt\nChange her pants to dark navy tailored denim keeping her pose, face, and sunlit beach identical.\n```",
                    "",
                    "gemma4",
                    TurnKind::EditPrompt,
                )
                .unwrap();
            let a_id = a_turn.id.clone();
            app.turns.push(u_turn);
            app.turns.push(a_turn);
            app.sync_results_views(Some(window), cx);
            assert!(
                app.results.cached_transcript_raw.contains("jinrai://run-edit-card/"),
                "EditPrompt card must expose Run Edit action"
            );
            assert!(
                app.results.cached_transcript_raw.contains("jinrai://kobo-edit-card/"),
                "EditPrompt card must expose Open in Kōbō action"
            );
            app.run_edit_prompt_card_by_turn_id(&a_id, true, window, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.kobo_mode);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Edit);
        assert_eq!(
            app_entity.read(cx).kobo.prompt_input.read(cx).value().as_str(),
            "Change her pants to dark navy tailored denim keeping her pose, face, and sunlit beach identical."
        );

        // 6b. Real-input typing, Commit & Replay controls, and focus isolation inside BOTH
        // `milestone_prompt_input` (historic Milestone Panel) and `kobo.prompt_input` (Action Panel):
        // Create a historic prompted milestone (Inpaint followed by downstream Crop tip), scrub to the
        // historic Inpaint step -> Milestone Panel exclusively replaces Action Panel!
        let ms_node_id = app_entity.update(cx, |app, cx| {
            let p_str = img1.to_string_lossy().to_string();
            let mut tl = app
                .kobo
                .timeline
                .clone()
                .unwrap_or_else(|| jinrai_core::KoboTimeline::new_origin(&p_str));
            let parent_id = tl.active_node_id.clone();
            let nid = tl.append_child(
                &parent_id,
                jinrai_core::MilestoneOp::Inpaint {
                    prompt: "orig".to_string(),
                    negative_prompt: None,
                    workflow: Some("sdxl-fooocus-inpaint".to_string()),
                    seed: Some(42),
                    strokes: Vec::new(),
                    invert: false,
                },
                &p_str,
            );
            let _tip_id = tl.append_child(
                &nid,
                jinrai_core::MilestoneOp::Crop {
                    rect: jinrai_core::kobo_image::CropRectPx {
                        x: 0,
                        y: 0,
                        width: 64,
                        height: 64,
                    },
                },
                &p_str,
            );
            app.kobo.timeline = Some(tl);
            app.kobo_timeline_scrub(&nid, window, cx);
            nid
        });
        window.render_frame(cx);
        assert!(
            window.find("kobo-milestone-inspector-card").visible(),
            "Scrubbing a historic prompted milestone must focus Milestone Panel exclusively"
        );
        assert!(
            window.try_find("kobo-inspector-action-card").is_none(),
            "Action Panel must be hidden while Milestone Panel has exclusive focus"
        );
        assert!(
            window.find("kobo-ms-commit-replay-btn").visible(),
            "Milestone Panel must expose Commit & Replay directly"
        );
        assert!(
            window.find("kobo-milestone-prompt-input").visible(),
            "Scrubbing a historic prompted milestone must display kobo-milestone-prompt-input"
        );
        window.click("kobo-milestone-prompt-input", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .kobo
                .milestone_prompt_input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window),
            "Clicking kobo-milestone-prompt-input must focus milestone_prompt_input"
        );
        assert!(
            !app_entity.read(cx).kobo.focus_handle.is_focused(window),
            "Strict allowlist: kobo.focus_handle.is_focused must be false while a child Textarea is focused"
        );
        let tool_before_typing = app_entity.read(cx).kobo.tool;
        let zoom_before_typing = app_entity.read(cx).kobo.zoom;
        let active_node_before_typing = app_entity
            .read(cx)
            .kobo
            .timeline
            .as_ref()
            .unwrap()
            .active_node_id
            .clone();
        for ch in [" ", "h", "b", "e", "x", "o", "c", "i", "p", "[", "]", "=", "-", "0"] {
            window.press(if ch == " " { "space" } else { ch }, cx);
        }
        window.render_frame(cx);
        let typed_ms_val = app_entity
            .read(cx)
            .kobo
            .milestone_prompt_input
            .read(cx)
            .value()
            .to_string();
        assert_eq!(
            typed_ms_val,
            "orig hbexocip[]=-0",
            "Every typed letter including former shortcuts must land verbatim in milestone_prompt_input"
        );
        assert_eq!(
            app_entity.read(cx).kobo.tool,
            tool_before_typing,
            "Typing in milestone_prompt_input must NEVER switch Kōbō tools"
        );
        assert!(
            (app_entity.read(cx).kobo.zoom - zoom_before_typing).abs() < 0.001,
            "Typing = / - / 0 in milestone_prompt_input must NEVER zoom Kōbō canvas"
        );
        // Ctrl+Z inside milestone_prompt_input must NOT roll back the Kōbō Milestone Timeline!
        window.press("ctrl-z", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .kobo
                .timeline
                .as_ref()
                .unwrap()
                .active_node_id,
            active_node_before_typing,
            "Ctrl+Z while typing in milestone_prompt_input must NEVER hijack focus to roll back the Kōbō timeline"
        );
        // Type one more word and press Ctrl+Enter -> saves edited milestone prompt cleanly!
        window.press("b", cx);
        window.press("o", cx);
        window.press("x", cx);
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        {
            let tl = app_entity.read(cx).kobo.timeline.as_ref().unwrap();
            let saved_prompt = tl.node(&ms_node_id).unwrap().op.prompt_text().unwrap();
            assert!(
                saved_prompt.ends_with("box"),
                "Ctrl+Enter inside milestone_prompt_input must save edited milestone prompt (got {saved_prompt:?})"
            );
        }
        // Esc blurs milestone_prompt_input back to kobo.focus_handle WITHOUT closing Kōbō!
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.kobo_mode, "Esc from milestone input must never exit Kōbō");
        assert!(
            app_entity.read(cx).kobo.focus_handle.is_focused(window),
            "Esc from milestone_prompt_input must return focus cleanly to kobo.focus_handle"
        );

        // 6c. Prompt, Milestone Prompt, and Gallery are ALL vertically resizable in Kōbō via real mouse drags
        // + double-click reset, with verified rendered geometry changes!
        macro_rules! drag_vertical {
            ($bar_id:expr, $dy:expr) => {{
                let start = window.find($bar_id).bounds().center();
                let end = point(start.x, start.y + px($dy));
                window.dispatch_event(
                    gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                        button: MouseButton::Left,
                        position: start,
                        modifiers: gpui_kit::Modifiers::default(),
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
                window.dispatch_event(
                    gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                        position: end,
                        pressed_button: Some(MouseButton::Left),
                        modifiers: gpui_kit::Modifiers::default(),
                    }),
                    cx,
                );
                window.dispatch_event(
                    gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                        button: MouseButton::Left,
                        position: end,
                        modifiers: gpui_kit::Modifiers::default(),
                        click_count: 1,
                    }),
                    cx,
                );
                window.render_frame(cx);
            }};
        }

        // 1) Milestone prompt resize bar (while Milestone Panel has exclusive focus!)
        let ms_h0: f32 = window.find("kobo-milestone-prompt-input").bounds().size.height.into();
        drag_vertical!("kobo-milestone-prompt-resize-bar", 54.0);
        let ms_h1: f32 = window.find("kobo-milestone-prompt-input").bounds().size.height.into();
        assert!(
            ms_h1 >= ms_h0 + 44.0,
            "Dragging kobo-milestone-prompt-resize-bar down must grow milestone prompt height ({ms_h0} -> {ms_h1})"
        );
        assert!(
            (app_entity.read(cx).config.ui.kobo_milestone_prompt_height
                - app_entity.read(cx).kobo.milestone_prompt_height)
                .abs()
                < 0.5,
            "Finishing Kōbō milestone prompt resize must persist kobo_milestone_prompt_height"
        );
        let mbar_c = window.find("kobo-milestone-prompt-resize-bar").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: mbar_c,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 2,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!((app_entity.read(cx).kobo.milestone_prompt_height - 76.0).abs() < 0.5);

        // Return to newest tip via Milestone Panel's X button -> switches exclusively back to Action Panel!
        window.click("kobo-ms-exit-btn", cx);
        window.render_frame(cx);
        assert!(window.find("kobo-inspector-action-card").visible());
        assert!(window.try_find("kobo-milestone-inspector-card").is_none());

        // Verify typing in `kobo-inspector-prompt-input` never switches tools!
        window.click("kobo-inspector-prompt-input", cx);
        window.render_frame(cx);
        let edit_tool_before = app_entity.read(cx).kobo.tool;
        for ch in [" ", "h", "b", "e", "x", "o", "c", "i", "p"] {
            window.press(if ch == " " { "space" } else { ch }, cx);
        }
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, edit_tool_before);
        assert!(
            app_entity
                .read(cx)
                .kobo
                .prompt_input
                .read(cx)
                .value()
                .ends_with(" hbexocip"),
            "Typing in kobo.prompt_input must insert all letters cleanly"
        );

        // 2) Prompt resize bar (drag down -> taller rendered prompt height; NEVER expands under Gallery;
        //    persists to config.ui; double-click -> resets to 92px and persists!)
        let prompt_h0: f32 = window.find("kobo-inspector-prompt-input").bounds().size.height.into();
        drag_vertical!("kobo-prompt-resize-bar", 60.0);
        let prompt_h1: f32 = window.find("kobo-inspector-prompt-input").bounds().size.height.into();
        assert!(
            prompt_h1 >= prompt_h0 + 50.0,
            "Dragging kobo-prompt-resize-bar down must grow rendered prompt height ({prompt_h0} -> {prompt_h1})"
        );
        assert!(
            (app_entity.read(cx).config.ui.kobo_prompt_height - app_entity.read(cx).kobo.prompt_height).abs() < 0.5,
            "Finishing Kōbō prompt resize must persist kobo_prompt_height into config.ui"
        );
        // Attempt to drag Prompt 500px downward -> must clamp strictly ABOVE kobo-gallery-resize-bar!
        drag_vertical!("kobo-prompt-resize-bar", 500.0);
        let prompt_bottom: f32 = window.find("kobo-prompt-resize-bar").bounds().bottom().into();
        let gallery_bar_top: f32 = window.find("kobo-gallery-resize-bar").bounds().top().into();
        assert!(
            prompt_bottom <= gallery_bar_top + 1.0,
            "Prompt resize bar must NEVER expand underneath Gallery ({prompt_bottom} > {gallery_bar_top})"
        );
        let pbar_c = window.find("kobo-prompt-resize-bar").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: pbar_c,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 2,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!((app_entity.read(cx).kobo.prompt_height - 92.0).abs() < 0.5);
        assert!((app_entity.read(cx).config.ui.kobo_prompt_height - 92.0).abs() < 0.5);

        // 3) Gallery resize bar (drag up -> taller gallery section + persists; double-click -> resets to auto)
        let gal_h0: f32 = window.find("kobo-gallery-section").bounds().size.height.into();
        drag_vertical!("kobo-gallery-resize-bar", -70.0);
        let gal_h1: f32 = window.find("kobo-gallery-section").bounds().size.height.into();
        assert!(
            app_entity.read(cx).kobo.gallery_height.is_some(),
            "Dragging kobo-gallery-resize-bar must store explicit gallery_height"
        );
        assert_eq!(
            app_entity.read(cx).config.ui.kobo_gallery_height,
            app_entity.read(cx).kobo.gallery_height,
            "Finishing Kōbō gallery resize must persist kobo_gallery_height"
        );
        assert!(
            gal_h1 >= gal_h0 + 50.0,
            "Dragging kobo-gallery-resize-bar up must grow rendered gallery height ({gal_h0} -> {gal_h1})"
        );
        let gbar_c = window.find("kobo-gallery-resize-bar").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: gbar_c,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 2,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.gallery_height.is_none(),
            "Double-clicking kobo-gallery-resize-bar must reset gallery height to auto"
        );

        // 7. Kōbō live status strip + Vision Edit Advisor (no prompt box by default) + Trash/Restore/Delete ↔ Chat Results sync
        assert!(window.find("kobo-status-strip").visible());
        window.click("kobo-rail-vision", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Vision);
        assert!(
            window.try_find("kobo-prompt-input").is_none(),
            "Kōbō Vision Advisor must have NO prompt textarea by default"
        );
        assert!(window.find("kobo-vision-critique-btn").visible());
        assert!(window.find("kobo-vision-reverse-btn").visible());
        assert!(window.find("kobo-vision-continue-chat-btn").visible());

        // Seed a ComfyRender turn for img2, verify Trash hides it from Chat Results, Restore brings it
        // back, and Permanent Delete prunes the orphaned turn from SQLite + memory!
        let img2_uri = jinrai_core::path_to_file_uri(&img2);
        let render_turn_id = app_entity.update(cx, |app, cx| {
            let sid = app.active_session_id.clone();
            let t = app
                .store
                .append_turn_with_kind(
                    &sid,
                    "assistant",
                    &format!("[![lamp-ref.png]({img2_uri})]({img2_uri})\n\n*lamp render*"),
                    "",
                    "ComfyUI (sdxl-fooocus-inpaint)",
                    TurnKind::ComfyRender,
                )
                .unwrap();
            let id = t.id.clone();
            app.turns.push(t);
            app.sync_results_views(Some(window), cx);
            assert!(app.results.cached_transcript_raw.contains("lamp-ref.png"));

            // Trash img2 -> hidden from Chat Results immediately (still recoverable!)
            app.trash_deck_item_path(&img2, cx);
            assert!(
                !app.results.cached_transcript_raw.contains("lamp-ref.png"),
                "Trashing a render must hide its ComfyRender card from Chat Results immediately"
            );

            // Restore img2 -> reappears cleanly in Chat Results!
            let trashed_p = scan_deck_items(
                &app.config.comfyui.output_dir,
                &app.active_session_name(),
                DeckScope::Trash,
                &std::collections::HashSet::new(),
                None,
                320,
                &mut std::collections::HashMap::new(),
            )
            .into_iter()
            .find(|it| it.filename.contains("lamp-ref"))
            .expect("lamp-ref.png in Deck Trash")
            .path;
            app.restore_deck_item_path(&trashed_p, cx);
            assert!(
                app.results.cached_transcript_raw.contains("lamp-ref.png"),
                "Restoring a trashed render must bring its Chat Results card back"
            );

            // Trash + Permanent Delete -> prunes orphaned ComfyRender turn from memory & SQLite!
            app.trash_deck_item_path(&img2, cx);
            let trashed_p2 = scan_deck_items(
                &app.config.comfyui.output_dir,
                &app.active_session_name(),
                DeckScope::Trash,
                &std::collections::HashSet::new(),
                None,
                320,
                &mut std::collections::HashMap::new(),
            )
            .into_iter()
            .find(|it| it.filename.contains("lamp-ref"))
            .expect("lamp-ref.png back in Deck Trash")
            .path;
            app.delete_trashed_deck_item_path(&trashed_p2, cx);
            assert!(
                !app.turns.iter().any(|turn| turn.id == id),
                "Permanently deleting a trashed render must prune its orphaned ComfyRender turn"
            );
            id
        });
        assert!(
            !app_entity
                .read(cx)
                .store
                .list_turns(&app_entity.read(cx).active_session_id)
                .unwrap()
                .iter()
                .any(|t| t.id == render_turn_id),
            "Pruned ComfyRender turn must also be deleted from SQLite"
        );

        // 8. Rich 2-row Thumbnail + Derived Alt-Text + Filename Gallery Picker in Kōbō Edit,
        //    switching sessions while in Kōbō & Shosai, and per-session saved layout mode (Chat / Kōbō / Shosai)!
        let sess1_id = app_entity.read(cx).active_session_id.clone();
        let sess1_name = app_entity.read(cx).active_session_name();
        app_entity.update(cx, |app, cx| {
            app.enter_kobo_mode(window, cx);
            app.set_kobo_tool(KoboTool::Edit, window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("kobo-edit-gallery-ref-select").visible());
        window.click("kobo-edit-gallery-ref-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::EditGalleryRef)
        );
        assert!(
            window.find("picker-gallery-alt-0").visible(),
            "Kōbō Edit Gallery picker must display derived alt-text on row 1"
        );
        assert!(
            window.find("picker-gallery-filename-0").visible(),
            "Kōbō Edit Gallery picker must display filename on row 2"
        );
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.active_picker.is_none());

        // Sidebar toggle works inside Kōbō (lets you switch sessions from sidebar too!)
        app_entity.update(cx, |app, cx| {
            app.layout.sidebar_open = false;
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.try_find("kobo-sidebar-resize-bar").is_none());
        window.click("toggle-sidebar", cx);
        window.render_frame(cx);
        assert!(
            window.find("kobo-sidebar-resize-bar").visible(),
            "Toggling Sessions sidebar inside Kōbō must render the sidebar beside Kōbō"
        );

        // Create Session 2 (Shosai) and Session 3 (Chat), then verify session switching while
        // in Kōbō & Shosai via `kobo-session-select` & `zen-session-select` restores each session's saved mode!
        let (sess2_id, sess2_name, sess3_id, sess3_name) = app_entity.update(cx, |app, cx| {
            let s2 = app
                .store
                .create_session("Shosai Drafts", "http://127.0.0.1:11434", "gemma4")
                .unwrap();
            app.store
                .update_session_workspace_layout_mode(&s2.id, WorkspaceLayoutMode::Shosai)
                .unwrap();
            let s3 = app
                .store
                .create_session("Chat Notes", "http://127.0.0.1:11434", "gemma4")
                .unwrap();
            app.reload_sessions_sorted();
            cx.notify();
            (s2.id, s2.name, s3.id, s3.name)
        });
        window.render_frame(cx);
        // Session 1 is currently in Kōbō -> confirm SQLite saved WorkspaceLayoutMode::Kobo!
        assert_eq!(
            app_entity
                .read(cx)
                .store
                .list_sessions()
                .unwrap()
                .into_iter()
                .find(|s| s.id == sess1_id)
                .unwrap()
                .workspace_layout_mode,
            WorkspaceLayoutMode::Kobo
        );

        // Switch from Kōbō (Session 1) -> Session 2 ("Shosai Drafts") via `kobo-session-select`!
        assert!(window.find("kobo-session-select").visible());
        window.click("kobo-session-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::Session)
        );
        let s2_row_idx = app_entity
            .read(cx)
            .overlays
            .picker_filtered
            .iter()
            .position(|it| it.as_ref() == sess2_name.as_str())
            .expect("Shosai Drafts in session picker");
        let s2_hit_id = SharedString::from(format!("picker-hit-{s2_row_idx}"));
        let s2_hit_pos = window.find(s2_hit_id).bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: s2_hit_pos,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: s2_hit_pos,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).active_session_id, sess2_id);
        assert!(
            app_entity.read(cx).layout.zen_mode && !app_entity.read(cx).layout.kobo_mode,
            "Switching from Kōbō to a Shosai session must enter Shosai Mode automatically"
        );
        assert!(window.find("zen-session-select").visible());

        // Switch from Shosai (Session 2) -> Session 3 ("Chat Notes") via `zen-session-select`!
        window.click("zen-session-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::Session)
        );
        let s3_row_idx = app_entity
            .read(cx)
            .overlays
            .picker_filtered
            .iter()
            .position(|it| it.as_ref() == sess3_name.as_str())
            .expect("Chat Notes in session picker");
        let s3_hit_id = SharedString::from(format!("picker-hit-{s3_row_idx}"));
        let s3_hit_pos = window.find(s3_hit_id).bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: s3_hit_pos,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: s3_hit_pos,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).active_session_id, sess3_id);
        assert!(
            !app_entity.read(cx).layout.zen_mode && !app_entity.read(cx).layout.kobo_mode,
            "Switching from Shosai to a Chat session must return cleanly to Chat Mode"
        );

        // Switch back from Chat -> Session 1 ("Default", saved as Kōbō) -> restores Kōbō Mode!
        window.click("session-select", cx);
        window.render_frame(cx);
        let s1_row_idx = app_entity
            .read(cx)
            .overlays
            .picker_filtered
            .iter()
            .position(|it| it.as_ref() == sess1_name.as_str())
            .expect("Session 1 in session picker");
        let s1_hit_id = SharedString::from(format!("picker-hit-{s1_row_idx}"));
        let s1_hit_pos = window.find(s1_hit_id).bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: s1_hit_pos,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: s1_hit_pos,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).active_session_id, sess1_id);
        assert!(
            app_entity.read(cx).layout.kobo_mode && !app_entity.read(cx).layout.zen_mode,
            "Returning to Session 1 must restore its saved Kōbō Mode automatically"
        );

        // 9. Running a command in Kōbō clears the Kōbō prompt box (and pre_enhance_prompt)
        //    so it's ready for the next edit immediately!
        app_entity.update(cx, |app, cx| {
            app.set_kobo_tool(KoboTool::Crop, window, cx);
            app.kobo.pre_enhance_prompt = Some("before enhance".to_string());
            app.kobo
                .prompt_input
                .update(cx, |ed, cx| ed.set_value("leftover edit prompt", window, cx));
        });
        window.render_frame(cx);
        window.click("kobo-run-active-btn", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.prompt_input.read(cx).value().is_empty(),
            "Running a Kōbō command must clear the Kōbō prompt box"
        );
        assert!(app_entity.read(cx).kobo.pre_enhance_prompt.is_none());

        // 10. Full-width Gallery dropdown in Kōbō Edit + Read-only collapsible "Last Prompt"
        //     provenance strip (shows what produced the active Tip without carrying into prompt box!)
        let prov_prompt = "Make the sailboat crimson red with warm golden sunset reflections";
        app_entity.update(cx, |app, cx| {
            app.set_kobo_tool(KoboTool::Edit, window, cx);
            let p_str = img1.to_string_lossy().to_string();
            let mut tl = jinrai_core::KoboTimeline::new_origin(&p_str);
            let root = tl.active_node_id.clone();
            tl.append_child(
                &root,
                jinrai_core::MilestoneOp::Edit {
                    prompt: prov_prompt.to_string(),
                    negative_prompt: None,
                    workflow: Some("qwen-edit-turbo".to_string()),
                    seed: Some(77),
                    extra_refs: Vec::new(),
                },
                &p_str,
            );
            app.kobo.timeline = Some(tl);
            app.kobo.path = Some(img1.clone());
            app.kobo.milestone_panel_active = false;
            app.kobo.last_prompt_expanded = false;
            app.kobo_clear_prompt(window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        let gal_w: f32 = window.find("kobo-edit-gallery-ref-select").bounds().size.width.into();
        assert!(
            gal_w > 180.0,
            "Kōbō Edit Gallery dropdown must fill prompt panel width (got {gal_w}px)"
        );
        assert!(
            window.find("kobo-last-prompt-strip").visible(),
            "Read-only Last Prompt provenance strip must appear above Kōbō prompt box"
        );
        assert!(
            app_entity.read(cx).kobo.prompt_input.read(cx).value().is_empty(),
            "Last Prompt strip must NOT carry over text into the editable prompt box"
        );
        assert!(window.try_find("kobo-last-prompt-body").is_none());
        // Click strip to expand full read-only prompt body, then click Yank to drop into prompt box!
        let toggle_pos = window.find("kobo-last-prompt-toggle").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: toggle_pos,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            window.find("kobo-last-prompt-body").visible(),
            "Clicking Last Prompt strip must expand full read-only prompt body"
        );
        window.click("kobo-last-prompt-yank-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.prompt_input.read(cx).value().as_str(),
            prov_prompt,
            "Clicking Yank on Last Prompt strip must load exact prompt into Kōbō prompt box"
        );

        // 11. Holding Alt in Kōbō Mask / Erase tools live-flips the cursor & options ribbon to minus (−)
        //     and releasing Alt flips back to plus (+) without mutating the sticky brush mode!
        app_entity.update(cx, |app, cx| {
            app.set_kobo_tool(KoboTool::Mask, window, cx);
            app.kobo_mask_set_brush_mode(jinrai_core::kobo_image::MaskBrushMode::Paint, cx);
        });
        window.render_frame(cx);
        assert!(!app_entity.read(cx).kobo_effective_mask_subtract_mode());
        window.dispatch_event(
            gpui_kit::PlatformInput::ModifiersChanged(gpui_kit::ModifiersChangedEvent {
                modifiers: gpui_kit::Modifiers {
                    alt: true,
                    ..Default::default()
                },
                capslock: Default::default(),
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo_effective_mask_subtract_mode(),
            "Holding Alt in Inpaint/Erase must flip cursor & options ribbon live to minus (−)"
        );
        assert_eq!(
            app_entity.read(cx).kobo.mask_brush_mode,
            jinrai_core::kobo_image::MaskBrushMode::Paint,
            "Holding Alt must be a live modifier without overwriting the user's sticky brush mode"
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::ModifiersChanged(gpui_kit::ModifiersChangedEvent {
                modifiers: gpui_kit::Modifiers::default(),
                capslock: Default::default(),
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(!app_entity.read(cx).kobo_effective_mask_subtract_mode());

        // 12. Queued Kōbō tasks stay chained in the SAME lane (never creating a fork per queued task!)
        //     — BOTH when queuing from a fresh tip AND when queuing follow-ups inside an explicit fork!
        let q_out1 = img1.parent().unwrap().join("kobo_queue_step1.png");
        let q_out2 = img1.parent().unwrap().join("kobo_queue_step2.png");
        let q_out3 = img1.parent().unwrap().join("kobo_queue_step3.png");
        let q_fork1 = img1.parent().unwrap().join("kobo_queue_fork1.png");
        let q_fork2 = img1.parent().unwrap().join("kobo_queue_fork2.png");
        for p in [&q_out1, &q_out2, &q_out3, &q_fork1, &q_fork2] {
            std::fs::copy(&img1, p).unwrap();
        }
        app_entity.update(cx, |app, cx| {
            let orig_str = img1.to_string_lossy().to_string();
            let tl = jinrai_core::KoboTimeline::new_origin(&orig_str);
            app.kobo.timeline = Some(tl);
            app.kobo.path = Some(img1.clone());
            app.kobo.active_chain_anchor = None;
            app.kobo.last_chain_output = None;
            app.kobo.pending_milestone_op = None;
            app.kobo.staged_milestone_op = None;
            app.comfy.queue.clear();

            // Task 1 starts directly on Origin (simulate running Comfy job)
            app.kobo.staged_milestone_op = Some(jinrai_core::MilestoneOp::Edit {
                prompt: "step 1".to_string(),
                negative_prompt: None,
                workflow: Some("qwen-edit-turbo".to_string()),
                seed: Some(1),
                extra_refs: Vec::new(),
            });
            app.begin_kobo_direct_job(&img1);
            app.comfy.busy = true;

            // While Task 1 is running, queue Task 2 (Edit) and Task 3 (Upscale) on the same lane!
            app.kobo.staged_milestone_op = Some(jinrai_core::MilestoneOp::Edit {
                prompt: "step 2".to_string(),
                negative_prompt: None,
                workflow: Some("qwen-edit-turbo".to_string()),
                seed: Some(2),
                extra_refs: Vec::new(),
            });
            app.push_comfy_queue_job(QueuedComfyJob::EditImage {
                session_id: app.active_session_id.clone(),
                session_name: app.active_session_name(),
                source_path: img1.clone(),
                extra_source_paths: Vec::new(),
                prompt_text: "step 2".to_string(),
                workflow: Some("qwen-edit-turbo".to_string()),
                edit_resolution: None,
                batch_count: 1,
                session_negative: None,
            });
            app.push_comfy_queue_job(QueuedComfyJob::UpscaleImage {
                session_id: app.active_session_id.clone(),
                session_name: app.active_session_name(),
                source_path: img1.clone(),
                workflow: None,
                scale_factor: Some(2.0),
            });

            // Task 1's pending_milestone_op must NOT have been overwritten by queued Task 2!
            assert_eq!(
                app.kobo.pending_milestone_op.as_ref().and_then(|o| o.prompt_text()),
                Some("step 1")
            );

            // Task 1 finishes -> records Origin -> q_out1
            app.notify_kobo_stage_result_with_milestone(
                &img1,
                q_out1.clone(),
                Some(1),
                jinrai_core::MilestoneOp::Edit {
                    prompt: "fallback".to_string(),
                    negative_prompt: None,
                    workflow: None,
                    seed: None,
                    extra_refs: Vec::new(),
                },
                cx,
            );
            // Pop Task 2 & rebase -> MUST rebase source_path from img1 -> q_out1!
            let mut e2 = app.comfy.queue.pop_front().expect("Task 2 queued");
            app.rebase_queued_kobo_entry(&mut e2);
            let e2_src = match &e2.job {
                QueuedComfyJob::EditImage { source_path, .. } => source_path.clone(),
                _ => panic!("expected EditImage"),
            };
            assert_eq!(
                e2_src, q_out1,
                "Queued Task 2 must rebase onto Task 1's output so it stays in the same lane"
            );
            app.notify_kobo_stage_result_with_milestone(
                &e2_src,
                q_out2.clone(),
                Some(2),
                jinrai_core::MilestoneOp::Edit {
                    prompt: "step 2".to_string(),
                    negative_prompt: None,
                    workflow: None,
                    seed: None,
                    extra_refs: Vec::new(),
                },
                cx,
            );
            // Pop Task 3 & rebase -> MUST rebase source_path from img1 -> q_out2!
            let mut e3 = app.comfy.queue.pop_front().expect("Task 3 queued");
            app.rebase_queued_kobo_entry(&mut e3);
            let e3_src = match &e3.job {
                QueuedComfyJob::UpscaleImage { source_path, .. } => source_path.clone(),
                _ => panic!("expected UpscaleImage"),
            };
            assert_eq!(
                e3_src, q_out2,
                "Queued Task 3 must rebase onto Task 2's output so all queued tasks share 1 lane"
            );
            app.notify_kobo_stage_result_with_milestone(
                &e3_src,
                q_out3.clone(),
                None,
                jinrai_core::MilestoneOp::Upscale {
                    workflow: None,
                    scale_factor: Some(2.0),
                },
                cx,
            );

            // Result: 1 single swimlane (Origin -> step1 -> step2 -> step3), ZERO spurious forks!
            let lanes = app.kobo.timeline.as_ref().unwrap().swimlane_rows();
            assert_eq!(
                lanes.len(),
                1,
                "Sequential queued Kōbō tasks must stay in 1 swimlane (got {} lanes)",
                lanes.len()
            );
            assert_eq!(lanes[0].nodes.len(), 4);

            // Now explicitly scrub back to Origin (intentional fork!) and queue 2 tasks on that fork:
            // Must create EXACTLY ONE new lane (Row 1: Origin -> fork1 -> fork2), NOT two forks!
            let root_id = app.kobo.timeline.as_ref().unwrap().root_id.clone();
            app.kobo.timeline.as_mut().unwrap().scrub_to(&root_id);
            app.kobo.path = Some(img1.clone());
            app.begin_kobo_direct_job(&img1);
            app.push_comfy_queue_job(QueuedComfyJob::EditImage {
                session_id: app.active_session_id.clone(),
                session_name: app.active_session_name(),
                source_path: img1.clone(),
                extra_source_paths: Vec::new(),
                prompt_text: "fork step 2".to_string(),
                workflow: None,
                edit_resolution: None,
                batch_count: 1,
                session_negative: None,
            });
            app.notify_kobo_stage_result_with_milestone(
                &img1,
                q_fork1.clone(),
                Some(10),
                jinrai_core::MilestoneOp::Edit {
                    prompt: "fork step 1".to_string(),
                    negative_prompt: None,
                    workflow: None,
                    seed: None,
                    extra_refs: Vec::new(),
                },
                cx,
            );
            let mut ef2 = app.comfy.queue.pop_front().expect("Fork Task 2 queued");
            app.rebase_queued_kobo_entry(&mut ef2);
            let ef2_src = match &ef2.job {
                QueuedComfyJob::EditImage { source_path, .. } => source_path.clone(),
                _ => panic!("expected EditImage"),
            };
            assert_eq!(ef2_src, q_fork1);
            app.notify_kobo_stage_result_with_milestone(
                &ef2_src,
                q_fork2.clone(),
                Some(11),
                jinrai_core::MilestoneOp::Edit {
                    prompt: "fork step 2".to_string(),
                    negative_prompt: None,
                    workflow: None,
                    seed: None,
                    extra_refs: Vec::new(),
                },
                cx,
            );
            let lanes_after_fork = app.kobo.timeline.as_ref().unwrap().swimlane_rows();
            assert_eq!(
                lanes_after_fork.len(),
                2,
                "Forking + queuing follow-up tasks must create exactly 1 fork lane (got {} lanes)",
                lanes_after_fork.len()
            );
            assert_eq!(lanes_after_fork[1].nodes.len(), 2);
            app.comfy.busy = false;
        });

        // 13. Deleting a Tip NEVER loses its prompt or mask + Ctrl+↑/↓ recalls Kōbō prompt history!
        let del_tip_img = img1.parent().unwrap().join("kobo_deleted_tip_recovery.png");
        std::fs::copy(&img1, &del_tip_img).unwrap();
        let del_strokes = vec![jinrai_core::kobo_image::MaskStroke {
            mode: jinrai_core::kobo_image::MaskBrushMode::Paint,
            radius_px: 22.0,
            points: vec![(10.0, 10.0), (40.0, 40.0)],
        }];
        let del_prompt = "replace wooden chair with vintage brass telescope";
        app_entity.update(cx, |app, cx| {
            let orig_str = img1.to_string_lossy().to_string();
            let mut tl = jinrai_core::KoboTimeline::new_origin(&orig_str);
            let root = tl.root_id.clone();
            let tip_id = tl.append_child(
                &root,
                jinrai_core::MilestoneOp::Inpaint {
                    prompt: del_prompt.to_string(),
                    negative_prompt: None,
                    workflow: Some("sdxl-fooocus-inpaint".to_string()),
                    seed: Some(99),
                    strokes: del_strokes.clone(),
                    invert: false,
                },
                del_tip_img.to_string_lossy().to_string(),
            );
            app.kobo.timeline = Some(tl);
            app.kobo.path = Some(del_tip_img.clone());
            app.kobo.prompt_history.clear();
            app.kobo.last_deleted_tip_op = None;
            app.kobo_record_submitted_prompt("Edit", "older kobo edit prompt");
            app.kobo_clear_prompt(window, cx);
            // Delete the Tip -> rolls back to Origin, preserves deleted Tip op & prompt!
            app.kobo_timeline_delete(&tip_id, window, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.path.as_ref(), Some(&img1));
        assert!(
            window.find("kobo-last-prompt-strip").visible(),
            "Deleting a Tip must keep its prompt visible in the Last Prompt strip"
        );
        assert!(
            window.find("kobo-last-prompt-restore-btn").visible(),
            "Deleting a Tip must expose 1-click Restore Tool/Mask & Prompt button"
        );
        // Click 1-click Restore -> brings back the deleted Tip's exact Inpaint tool, mask strokes, and prompt!
        window.click("kobo-last-prompt-restore-btn", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert_eq!(app.kobo.tool, KoboTool::Mask);
            assert_eq!(app.kobo.mask_strokes, del_strokes);
            assert_eq!(app.kobo.prompt_input.read(cx).value().as_str(), del_prompt);
            assert!(app.kobo.last_deleted_tip_op.is_none());
        }
        // Ctrl+↑ / Ctrl+↓ steps through Kōbō's prompt history & returns to unsent draft!
        app_entity.update(cx, |app, cx| {
            app.kobo
                .prompt_input
                .update(cx, |ed, cx| ed.set_value("unsent new draft", window, cx));
            app.kobo.prompt_history_idx = None;
        });
        window.render_frame(cx);
        window.press("ctrl-up", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.prompt_input.read(cx).value().as_str(),
            del_prompt
        );
        window.press("ctrl-up", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.prompt_input.read(cx).value().as_str(),
            "older kobo edit prompt"
        );
        window.press("ctrl-down", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.prompt_input.read(cx).value().as_str(),
            del_prompt
        );
        window.press("ctrl-down", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.prompt_input.read(cx).value().as_str(),
            "unsent new draft"
        );

        // 14. Milestone tile tooltips show a clean dedicated prompt snippet line + settings line
        //     (for prompted steps, Erase 0-prompt steps, Crop settings, and Origin metadata)!
        {
            let app = app_entity.read(cx);
            let p_str = img1.to_string_lossy().to_string();
            let mut tl = jinrai_core::KoboTimeline::new_origin(&p_str);
            let root = tl.root_id.clone();
            let edit_id = tl.append_child(
                &root,
                jinrai_core::MilestoneOp::Edit {
                    prompt: "Change her jacket to deep emerald leather with warm rim light".to_string(),
                    negative_prompt: None,
                    workflow: Some("qwen-edit-turbo".to_string()),
                    seed: Some(12345),
                    extra_refs: vec![img2.to_string_lossy().to_string()],
                },
                &p_str,
            );
            let erase_id = tl.append_child(
                &edit_id,
                jinrai_core::MilestoneOp::Inpaint {
                    prompt: String::new(),
                    negative_prompt: None,
                    workflow: Some("sdxl-fooocus-remove".to_string()),
                    seed: Some(777),
                    strokes: del_strokes.clone(),
                    invert: false,
                },
                &p_str,
            );
            let edit_tip = app.kobo_milestone_tooltip_text(1, tl.node(&edit_id).unwrap(), true, true);
            assert!(
                edit_tip.contains("#1 · Edit")
                    && edit_tip.contains("\"Change her jacket to deep emerald leather")
                    && edit_tip.contains("qwen-edit-turbo · 2 refs · seed 12345"),
                "Edit milestone tooltip must include dedicated prompt snippet + settings: {edit_tip}"
            );
            let erase_tip = app.kobo_milestone_tooltip_text(2, tl.node(&erase_id).unwrap(), false, true);
            assert!(
                erase_tip.contains("#2 · Erase (Tip)")
                    && erase_tip.contains("sdxl-fooocus-remove · 1 stroke · 0-prompt · seed 777"),
                "Erase milestone tooltip must label as Erase and show removal settings: {erase_tip}"
            );
            let orig_tip = app.kobo_milestone_tooltip_text(0, tl.node(&root).unwrap(), true, true);
            assert!(
                orig_tip.contains("#0 · Origin")
                    && orig_tip.contains(img1.file_name().unwrap().to_str().unwrap()),
                "Origin milestone tooltip must include filename/metadata: {orig_tip}"
            );
        }

        // 15. End-to-end Milestone Prompt Recall, Tip Edit/Replay/Re-roll & Top-Bar Override Parity:
        //     - Re-roll Seed & Replay on a Tip MUST preserve the Tip's exact prompt (never wipe to ""
        //       or clobber with stale milestone_prompt_input!), clear seed, and respect live top-bar
        //       workflow overrides (`qwen-edit-turbo` -> `qwen-edit-quality`)!
        //     - Right-click Tip -> `Edit Step & Replay` opens Milestone Panel with Tip's exact prompt
        //       populated and syncs top bar to the step's role (`ComfyEdit`).
        let tip_replay_img = img1.parent().unwrap().join("kobo_tip_replay_override.png");
        std::fs::copy(&img1, &tip_replay_img).unwrap();
        let tip_orig_prompt = "Add warm golden sunset rim light across the sailboat sails";
        let tip_edit_node_id = app_entity.update(cx, |app, cx| {
            let p_str = img1.to_string_lossy().to_string();
            let mut tl = jinrai_core::KoboTimeline::new_origin(&p_str);
            let root = tl.root_id.clone();
            let eid = tl.append_child(
                &root,
                jinrai_core::MilestoneOp::Edit {
                    prompt: tip_orig_prompt.to_string(),
                    negative_prompt: None,
                    workflow: Some("qwen-edit-turbo".to_string()),
                    seed: Some(55555),
                    extra_refs: Vec::new(),
                },
                tip_replay_img.to_string_lossy().to_string(),
            );
            app.kobo.timeline = Some(tl);
            app.kobo.path = Some(tip_replay_img.clone());
            app.kobo.milestone_panel_active = false;
            app.kobo.inspected_milestone_id = None;
            // Deliberately seed stale unrelated text in milestone_prompt_input to prove Re-roll NEVER reads it!
            app.kobo
                .milestone_prompt_input
                .update(cx, |ed, cx| ed.set_value("STALE UNRELATED PROMPT", window, cx));
            // Switch live top-bar Edit workflow to `qwen-edit-quality` and verify replay respects it!
            app.set_edit_comfy_workflow("qwen-edit-quality", cx);
            // Put ComfyUI queue in paused mode so replay dispatches into `comfy.queue` synchronously for inspection!
            app.comfy.busy = false;
            app.comfy.queue.clear();
            app.comfy.queue_paused = true;
            cx.notify();
            eid
        });
        window.render_frame(cx);

        // A) Right-click Tip -> `Re-roll Seed & Replay` (`kobo-ms-ctx-reroll`)
        app_entity.update(cx, |app, cx| {
            app.open_kobo_milestone_context_menu(
                tip_edit_node_id.clone(),
                point(px(260.), px(260.)),
                cx,
            );
        });
        window.render_frame(cx);
        assert!(window.find("kobo-ms-ctx-edit").visible(), "Tip context menu must expose Edit Step & Replay");
        assert!(window.find("kobo-ms-ctx-replay").visible());
        assert!(window.find("kobo-ms-ctx-reroll").visible());
        let reroll_pos = window.find("kobo-ms-ctx-reroll").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: reroll_pos,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: reroll_pos,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            let node = app
                .kobo
                .timeline
                .as_ref()
                .unwrap()
                .node(&tip_edit_node_id)
                .unwrap();
            assert_eq!(
                node.op.prompt_text(),
                Some(tip_orig_prompt),
                "Re-roll Seed & Replay on a Tip MUST preserve its exact prompt (never wipe or use stale input!)"
            );
            assert_eq!(node.op.seed(), None, "Re-roll Seed must clear pinned seed");
            assert_eq!(
                app.comfy.queue.len(),
                1,
                "Re-roll Seed & Replay on a Tip must actually dispatch a ComfyUI render!"
            );
            match &app.comfy.queue.front().unwrap().job {
                QueuedComfyJob::EditImage {
                    prompt_text,
                    workflow,
                    batch_count,
                    ..
                } => {
                    assert_eq!(prompt_text, tip_orig_prompt);
                    assert_eq!(
                        workflow.as_deref(),
                        Some("qwen-edit-quality"),
                        "Replay must respect live top-bar workflow override instead of stale saved workflow"
                    );
                    assert_eq!(*batch_count, 1, "Single-step replay must run batch_count=1");
                }
                other => panic!("expected EditImage replay job, got {other:?}"),
            }
        }

        // B) Right-click Tip -> `Edit Step & Replay` (`kobo-ms-ctx-edit`) opens Milestone Panel
        //    with the Tip's exact prompt populated & top bar synced to ComfyEdit!
        app_entity.update(cx, |app, cx| {
            app.comfy.queue.clear();
            app.comfy.queue_paused = false;
            app.kobo.active_replay_node_id = None;
            app.kobo.replay_queue.clear();
            app.set_kobo_tool(KoboTool::Mask, window, cx);
            app.open_kobo_milestone_context_menu(
                tip_edit_node_id.clone(),
                point(px(260.), px(260.)),
                cx,
            );
        });
        window.render_frame(cx);
        let edit_tip_pos = window.find("kobo-ms-ctx-edit").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: edit_tip_pos,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: edit_tip_pos,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            window.find("kobo-milestone-inspector-card").visible(),
            "Right-click Tip -> Edit Step & Replay must open Milestone Panel for the Tip"
        );
        assert_eq!(
            app_entity.read(cx).kobo.milestone_prompt_input.read(cx).value().as_str(),
            tip_orig_prompt,
            "Opening Milestone Panel on a Tip must recall its exact prompt"
        );
        assert_eq!(
            app_entity.read(cx).layout.model_bar_mode,
            ModelBarMode::ComfyEdit,
            "Opening an Edit milestone must sync top bar to ComfyEdit so overrides are live"
        );
    })
    .unwrap();

    // Relaunch check: fresh JinraiApp::new on the same SQLite DB restores the last accessed session
    // (Session 1) straight into its saved Kōbō Mode!
    let cfg_relaunch = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store_relaunch = JinraiStore::open(&db_path).unwrap();
    let (relaunch_entity, relaunch_win) = cx.add_window_view(|window, cx| {
        JinraiApp::new(
            rt.clone(),
            cfg_relaunch,
            Some(cfg_path.clone()),
            store_relaunch,
            false,
            window,
            cx,
        )
    });
    relaunch_win.update(|_, cx| {
        let app = relaunch_entity.read(cx);
        assert!(
            app.layout.kobo_mode && !app.layout.zen_mode,
            "Relaunching Jinr.ai must restore the last active session's saved layout mode (Kōbō)"
        );
    });

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::gpui::test]
fn phase_1_6a_unified_3mode_switcher_intent_bar_sliders_popover_and_keep_warm(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-test-p16a-switcher-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let out_dir = tmp_dir.join("Pictures");
    let wf_dir = tmp_dir.join("workflows");
    std::fs::create_dir_all(&out_dir).unwrap();
    std::fs::create_dir_all(&wf_dir).unwrap();
    jinrai_core::install_sample_comfy_workflows(&wf_dir).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1360.), px(860.)), |window, cx| {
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
        let sess_dir = {
            let app = app_entity.read(cx);
            let slug = jinrai_core::prompt_engine::sanitize_session_folder(&app.active_session_name());
            out_dir.join(slug)
        };
        std::fs::create_dir_all(&sess_dir).unwrap();
        let img1 = sess_dir.join("studio-base.png");
        image::RgbaImage::from_pixel(128, 96, image::Rgba([140, 120, 95, 255]))
            .save(&img1)
            .unwrap();

        app_entity.update(cx, |app, cx| {
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.refresh_deck_items();
        });
        window.render_frame(cx);

        // 1. Unified 3-way Workspace Switcher visible in Chat mode
        assert!(window.find("workspace-mode-switcher").visible());
        assert!(window.find("top-bar-chat-btn").visible());
        assert!(window.find("ws-doc-zen-btn").visible());
        assert!(window.find("top-bar-kobo-btn").visible());

        // 2. Chat -> Shosai via real click -> Shosai displays unified 3-way switcher!
        window.click("ws-doc-zen-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.zen_mode);
        assert!(!app_entity.read(cx).layout.kobo_mode);
        assert!(window.find("shosai-workspace-mode-switcher").visible());
        assert!(window.find("zen-mode-kobo-btn").visible());

        // 3. Direct Shosai -> Kōbō jump in 1 click (never detouring via Chat!)
        window.click("zen-mode-kobo-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.kobo_mode);
        assert!(!app_entity.read(cx).layout.zen_mode);
        assert!(window.find("jinrai-kobo-workspace").visible());
        assert!(window.find("workspace-mode-switcher").visible());

        // 4. Intent-First Kōbō Bar exposes Strength, Seed Lock, Negative, and compact Sliders trigger
        assert!(window.find("kobo-intent-strength-wrap").visible());
        assert!(window.find("kobo-seed-lock-btn").visible());
        assert!(window.find("kobo-sliders-btn").visible());
        assert!(window.find("comfy-neg-btn").visible());

        // Scrub / wheel Strength bar -> updates active workflow denoise override (zero +/- buttons!)
        let before_denoise = app_entity.read(cx).config.comfyui.denoise;
        let strength_b = window.find("kobo-strength-control").bounds();
        window.dispatch_event(
            gpui_kit::PlatformInput::Scroll(ScrollEvent {
                position: strength_b.center(),
                delta: gpui_kit::ScrollDelta::Lines(point(0.0, 1.0)),
                modifiers: gpui_kit::Modifiers::default(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                ..ScrollEvent::default()
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).config.comfyui.denoise != before_denoise,
            "Scrolling kobo-strength-control scrub bar must update workflow denoise override"
        );

        // Click Seed Lock -> toggles seed_locked on & off
        assert!(!app_entity.read(cx).kobo.seed_locked);
        window.click("kobo-seed-lock-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).kobo.seed_locked);

        // 5. Open compact Sliders Popover -> ActivePopover::KoboSliders owns keys; Esc closes ONLY popover!
        window.click("kobo-sliders-btn", cx);
        window.render_frame(cx);
        assert!(window.find("kobo-sliders-popover").visible());
        assert_eq!(
            app_entity.read(cx).active_keyboard_popover(window, cx),
            Some(ActivePopover::KoboSliders)
        );
        // Negative invariant: arrow key inside Sliders popover does NOT leak to prompt/canvas
        let prompt_before = app_entity
            .read(cx)
            .kobo
            .prompt_input
            .read(cx)
            .value()
            .to_string();
        window.press("down", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).kobo.prompt_input.read(cx).value().as_str(),
            prompt_before.as_str()
        );
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            !app_entity.read(cx).kobo.sliders_popover_open,
            "Esc must close KoboSliders popover"
        );
        assert!(
            app_entity.read(cx).layout.kobo_mode,
            "Esc closing Sliders popover must NEVER exit Kōbō Mode"
        );

        // 6. Smart Keep-Warm VRAM flag returns Some(false) for LAN/local ComfyUI in Kōbō,
        //    and None for remote HTTPS or outside Kōbō!
        {
            let app = app_entity.read(cx);
            assert_eq!(
                app.kobo_effective_clean_cache_flag("http://192.168.80.170:8188", "sdxl-fooocus-inpaint"),
                Some(false)
            );
            assert_eq!(
                app.kobo_effective_clean_cache_flag("https://example.modal.run", "sdxl-fooocus-inpaint"),
                None
            );
        }

        // 7. Return Kōbō -> Chat cleanly via unified Chat segment button
        window.click("top-bar-chat-btn", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).layout.kobo_mode);
        assert!(!app_entity.read(cx).layout.zen_mode);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::gpui::test]
fn phase_1_6a_flat_tool_rail_local_finishing_gpu_textures_split_wipe_apply_undo_and_export(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-test-p16a-finish-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let out_dir = tmp_dir.join("Pictures");
    let wf_dir = tmp_dir.join("workflows");
    std::fs::create_dir_all(&out_dir).unwrap();
    std::fs::create_dir_all(&wf_dir).unwrap();
    jinrai_core::install_sample_comfy_workflows(&wf_dir).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1400.), px(900.)), |window, cx| {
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

    let sess_dir = cx.update_window(window_handle.into(), |_, window, cx| {
        let sdir = {
            let app = app_entity.read(cx);
            let slug = jinrai_core::prompt_engine::sanitize_session_folder(&app.active_session_name());
            out_dir.join(slug)
        };
        std::fs::create_dir_all(&sdir).unwrap();
        let img1 = sdir.join("portrait-orig.png");
        image::RgbaImage::from_pixel(160, 120, image::Rgba([160, 130, 100, 255]))
            .save(&img1)
            .unwrap();

        app_entity.update(cx, |app, cx| {
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.refresh_deck_items();
            app.open_kobo_studio(img1.clone(), KoboTool::Mask, None, None, None, window, cx);
        });
        window.render_frame(cx);

        // 1. Flat 3-category Tool Rail exposes all explicit tools + 1-col quick category filter chip
        assert!(window.find("kobo-rail-mask").visible());
        assert!(window.find("kobo-rail-tone-color").visible());
        assert!(window.find("kobo-rail-detail-optics").visible());
        assert!(window.find("kobo-rail-geometry").visible());
        assert!(window.find("kobo-rail-clone-stamp").visible());
        assert!(window.find("kobo-rail-dodge-burn").visible());
        assert!(window.find("kobo-rail-soften-sharpen").visible());
        assert!(window.try_find("kobo-rail-retouch").is_none());
        assert!(window.find("kobo-rail-crop").visible());
        assert!(window.find("kobo-rail-split-wipe").visible());
        assert!(window.find("kobo-rail-loupe").visible());
        assert!(window.find("kobo-rail-filter-chip").visible());

        // Cycle 1-col filter chip: All -> AI (hides local) -> Local (hides AI) -> All
        window.click("kobo-rail-filter-chip", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.rail_filter, KoboRailFilter::Ai);
        assert!(window.try_find("kobo-rail-tone-color").is_none());
        window.click("kobo-rail-filter-chip", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.rail_filter, KoboRailFilter::Local);
        assert!(window.find("kobo-rail-tone-color").visible());
        assert!(window.try_find("kobo-rail-mask").is_none());
        window.click("kobo-rail-filter-chip", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.rail_filter, KoboRailFilter::All);

        // 2. GPU Mask Texture verification + tight-focus mouse wheel on Strength & Brush Size!
        #[inline(never)]
        fn wheel_up_at(window: &mut Window, pos: Point<Pixels>, cx: &mut gpui_kit::App) {
            window.dispatch_event(
                gpui_kit::PlatformInput::Scroll(ScrollEvent {
                    position: pos,
                    delta: gpui_kit::ScrollDelta::Lines(point(0.0, 1.0)),
                    modifiers: gpui_kit::Modifiers::default(),
                    touch_phase: gpui_kit::TouchPhase::Moved,
                    ..ScrollEvent::default()
                }),
                cx,
            );
            window.render_frame(cx);
        }

        let zoom_before_wheel = app_entity.read(cx).kobo.zoom;
        let strength_pos = window.find("kobo-strength-control").bounds().center();
        wheel_up_at(window, strength_pos, cx);
        assert!(
            app_entity.read(cx).config.comfyui.denoise.is_some_and(|d| d > 0.75),
            "Mouse wheel up over Strength must increase denoise"
        );
        assert_eq!(
            app_entity.read(cx).kobo.zoom, zoom_before_wheel,
            "Negative invariant: wheeling Strength must NOT zoom the canvas"
        );

        let brush_before = app_entity.read(cx).kobo.brush_radius_px;
        let brush_pos = window.find("kobo-brush-size-wheel-wrap").bounds().center();
        wheel_up_at(window, brush_pos, cx);
        assert!(
            app_entity.read(cx).kobo.brush_radius_px > brush_before,
            "Mouse wheel up over Brush Size must increase radius"
        );
        assert_eq!(
            app_entity.read(cx).kobo.zoom, zoom_before_wheel,
            "Negative invariant: wheeling Brush Size must NOT zoom the canvas"
        );

        app_entity.update(cx, |app, cx| {
            app.kobo.mask_strokes.push(jinrai_core::kobo_image::MaskStroke {
                mode: MaskBrushMode::Paint,
                radius_px: 20.0,
                points: vec![(40.0, 40.0), (90.0, 40.0)],
            });
            app.rebuild_kobo_mask_preview(cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.mask_preview_image.is_some(),
            "Mask overlay must build a single cached GPU RenderImage texture"
        );
        window.click("kobo-mask-clear-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).kobo.mask_preview_image.is_none());

        // 3. Click explicit Tone & Color tool -> kicks off off-thread working proxy load
        window.click("kobo-rail-tone-color", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::ToneColor);
        assert!(window.find("kobo-finish-inspector").visible());
        assert!(window.find("kobo-finish-histogram").visible());
        sdir
    })
    .unwrap();

    // Pump async proxy decode (`spawn_blocking`)
    for _ in 0..40 {
        cx.run_until_parked();
        if app_entity.read_with(cx, |a, _| a.kobo.finish_proxy.is_some()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    assert!(
        app_entity.read_with(cx, |a, _| a.kobo.finish_proxy.is_some()),
        "Working proxy must finish loading off-thread"
    );

    let orig_path = cx.update_window(window_handle.into(), |_, window, cx| {
        let orig_p = app_entity.read(cx).kobo.path.clone().unwrap();
        window.render_frame(cx);

        // Scrub Exposure via real mouse-down on single-row scrubbable value bar + wheel on value readout!
        let exp_track_b = window.find("kobo-sl-exp-track").bounds();
        let scrub_pt = point(
            exp_track_b.origin.x + px(f32::from(exp_track_b.size.width) * 0.65),
            exp_track_b.center().y,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: scrub_pt,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position: scrub_pt,
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
        window.render_frame(cx);
        let exp_after_click = app_entity.read(cx).kobo.finish_recipe.exposure;
        assert!(exp_after_click > 0.01);
        let exp_val_b = window.find("kobo-sl-exp-val").bounds();
        let scroll_before = app_entity.read(cx).kobo.inspector_upper_scroll.offset();
        window.dispatch_event(
            gpui_kit::PlatformInput::Scroll(ScrollEvent {
                position: exp_val_b.center(),
                delta: gpui_kit::ScrollDelta::Lines(point(0.0, 1.0)),
                modifiers: gpui_kit::Modifiers::default(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                ..ScrollEvent::default()
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.finish_recipe.exposure > exp_after_click,
            "Mouse wheel up over Exposure value readout must step Exposure higher"
        );
        assert_eq!(
            app_entity.read(cx).kobo.inspector_upper_scroll.offset(),
            scroll_before,
            "Negative invariant: wheeling tight slider value pill must NOT scroll the inspector pane"
        );
        orig_p
    })
    .unwrap();

    // Pump async coalesced Finish preview render
    for _ in 0..40 {
        cx.run_until_parked();
        if app_entity.read_with(cx, |a, _| {
            !a.kobo.finish_preview_in_flight && a.kobo.finish_preview_image.is_some()
        }) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    cx.update_window(window_handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.finish_preview_image.is_some(),
            "Adjusting Exposure must produce a live GPU RenderImage preview"
        );
        assert!(app_entity.read(cx).kobo.finish_histogram.total_pixels > 0);

        // Toggle larger Inspect Magnifier Loupe & verify generous viewport (>= 180px)
        window.click("kobo-rail-loupe", cx);
        app_entity.update(cx, |app, cx| {
            app.kobo.loupe_cursor_img_pos = Some((128.0, 128.0));
            cx.notify();
        });
        window.render_frame(cx);
        let loupe_w: f32 = window.find("kobo-pixel-loupe").bounds().size.width.into();
        assert!(
            loupe_w >= 180.0,
            "Inspect Magnifier viewport must be enlarged (>= 180px), got {loupe_w}"
        );
        window.click("kobo-rail-loupe", cx);

        // Toggle Split-Wipe Before/After -> renders draggable split-wipe handle over live preview!
        window.click("kobo-rail-split-wipe", cx);
        window.render_frame(cx);
        assert!(window.find("kobo-split-wipe-container").visible());
        assert!(window.find("kobo-split-wipe-handle").visible());

        // Open stacked collapsible Tone Curve section (Basic stays open simultaneously!) & apply Filmic S-curve
        window.click("kobo-fin-sec-curve", cx);
        window.render_frame(cx);
        assert!(window.find("kobo-sl-exp-track").visible());
        assert!(window.find("kobo-tone-curve-graph").visible());
        window.click("kobo-curve-filmic", cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).kobo.finish_recipe.tone_curve.is_identity());

        // Switch to flat Clone Stamp rail tool -> zero hidden 8-brush sub-tool strip; wheel Size in Right Inspector!
        window.click("kobo-rail-clone-stamp", cx);
        window.render_frame(cx);
        assert!(window.try_find("kobo-retouch-kind-0").is_none());
        assert!(window.find("kobo-retouch-sz-val").visible());
        let rsz_before = app_entity.read(cx).kobo.retouch_radius_px;
        let rsz_b = window.find("kobo-retouch-sz-val").bounds();
        window.dispatch_event(
            gpui_kit::PlatformInput::Scroll(ScrollEvent {
                position: rsz_b.center(),
                delta: gpui_kit::ScrollDelta::Lines(point(0.0, 1.0)),
                modifiers: gpui_kit::Modifiers::default(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                ..ScrollEvent::default()
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.retouch_radius_px > rsz_before,
            "Mouse wheel over Clone Stamp Brush Size readout in Right Inspector must adjust brush size"
        );

        // Alt+Click source + paint incremental Clone Stamp stroke via O(dab) session!
        let stage_b = window.find("kobo-canvas-stage").bounds();
        let src_pt = point(stage_b.center().x - px(40.0), stage_b.center().y);
        let dst_pt0 = point(stage_b.center().x + px(20.0), stage_b.center().y);
        let dst_pt1 = point(stage_b.center().x + px(50.0), stage_b.center().y + px(15.0));
        app_entity.update(cx, |app, cx| {
            app.kobo_retouch_pointer_down(src_pt, true, cx);
            app.kobo_retouch_pointer_down(dst_pt0, false, cx);
            app.kobo_retouch_pointer_move(dst_pt1, cx);
            app.kobo_retouch_pointer_up(cx);
        });
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.retouch_live_session.is_some(),
            "Clone Stamp drag must use persistent O(dab) FinishLiveRetouchSession"
        );
        assert_eq!(app_entity.read(cx).kobo.finish_recipe.retouch_strokes.len(), 1);

        // Click explicit Apply Finish Milestone button (runs full-res commit off-thread)
        window.click("kobo-finish-apply-btn", cx);
        window.render_frame(cx);
    })
    .unwrap();

    // Pump async full-res Finish commit
    for _ in 0..60 {
        cx.run_until_parked();
        let done = app_entity.read_with(cx, |a, _| {
            !a.kobo.finish_applying && a.kobo.path.as_ref() != Some(&orig_path)
        });
        if done {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    cx.update_window(window_handle.into(), |_, window, cx| {
        let finished_path = app_entity.read(cx).kobo.path.clone().unwrap();
        assert_ne!(
            finished_path, orig_path,
            "Apply Finish must save a non-destructive new sibling PNG"
        );
        assert!(finished_path.is_file());
        {
            let app = app_entity.read(cx);
            let tl = app.kobo.timeline.as_ref().unwrap();
            assert!(
                matches!(tl.active_node().unwrap().op, MilestoneOp::Finish { .. }),
                "Milestone Timeline must record an editable MilestoneOp::Finish step"
            );
        }

        // Undo-to-Fork on Finish milestone must step back to orig_path AND restore exact FinishRecipe!
        window.render_frame(cx);
        window.click("kobo-undo-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.path.as_ref(), Some(&orig_path));
        assert!(
            app_entity.read(cx).kobo.finish_recipe.exposure > 0.01
                && !app_entity.read(cx).kobo.finish_recipe.tone_curve.is_identity(),
            "Undoing a Finish milestone must restore the exact editable FinishRecipe live on canvas"
        );

        // Smart Export popover -> JPEG 1024px -> Export!
        window.click("kobo-export-btn", cx);
        window.render_frame(cx);
        assert!(window.find("kobo-export-popover").visible());
        assert_eq!(
            app_entity.read(cx).active_keyboard_popover(window, cx),
            Some(ActivePopover::KoboExport)
        );
        window.click("kobo-exp-jpg", cx);
        window.click("kobo-exp-e-1024", cx);
        window.render_frame(cx);
        window.click("kobo-export-confirm-btn", cx);
        window.render_frame(cx);
    })
    .unwrap();

    // Pump async Smart Export
    for _ in 0..60 {
        cx.run_until_parked();
        if !app_entity.read_with(cx, |a, _| a.kobo.export_busy) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    let exported_jpg = sess_dir.join("portrait-orig-export.jpg");
    assert!(
        exported_jpg.is_file() && std::fs::metadata(&exported_jpg).unwrap().len() > 100,
        "Smart Export must write valid JPEG file to disk ({})",
        exported_jpg.display()
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::gpui::test]
fn kobo_outpaint_zero_runaway_and_crop_desktop_mouse_controls(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-test-outpaint-crop-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let out_dir = tmp_dir.join("Pictures");
    let wf_dir = tmp_dir.join("workflows");
    std::fs::create_dir_all(&out_dir).unwrap();
    std::fs::create_dir_all(&wf_dir).unwrap();
    jinrai_core::install_sample_comfy_workflows(&wf_dir).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1400.), px(900.)), |window, cx| {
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

    let _sess_dir = cx
        .update_window(window_handle.into(), |_, window, cx| {
            let sdir = {
                let app = app_entity.read(cx);
                let slug = jinrai_core::prompt_engine::sanitize_session_folder(
                    &app.active_session_name(),
                );
                out_dir.join(slug)
            };
            std::fs::create_dir_all(&sdir).unwrap();
            let src_img = sdir.join("scene.png");
            image::RgbaImage::from_pixel(1024, 768, image::Rgba([92, 134, 178, 255]))
                .save(&src_img)
                .unwrap();

            app_entity.update(cx, |app, cx| {
                app.comfy.workflows_dir = Some(wf_dir.clone());
                app.reload_comfy_workflows(cx);
                app.refresh_deck_items();
                app.open_kobo_studio(src_img.clone(), KoboTool::Pan, None, None, None, window, cx);
            });
            window.render_frame(cx);
            window.render_frame(cx);

            // ── 0. Zero CLS invariant across ALL Kōbō tools (especially Inpaint & Erase Object!) ──
            let base_stage_b = window.find("kobo-canvas-stage").bounds();
            for tool_btn_id in [
                "kobo-rail-mask",
                "kobo-rail-erase",
                "kobo-rail-outpaint",
                "kobo-rail-crop",
                "kobo-rail-tone-color",
                "kobo-rail-detail-optics",
                "kobo-rail-geometry",
                "kobo-rail-clone-stamp",
                "kobo-rail-dodge-burn",
                "kobo-rail-soften-sharpen",
                "kobo-rail-edit",
                "kobo-rail-pose",
                "kobo-rail-cutout",
                "kobo-rail-upscale",
                "kobo-rail-vision",
                "kobo-rail-pan",
            ] {
                window.click(tool_btn_id, cx);
                window.render_frame(cx);
                let cur_b = window.find("kobo-canvas-stage").bounds();
                assert!(
                    (f32::from(cur_b.origin.x) - f32::from(base_stage_b.origin.x)).abs() <= 0.5
                        && (f32::from(cur_b.origin.y) - f32::from(base_stage_b.origin.y)).abs()
                            <= 0.5
                        && (f32::from(cur_b.size.width) - f32::from(base_stage_b.size.width))
                            .abs()
                            <= 0.5
                        && (f32::from(cur_b.size.height) - f32::from(base_stage_b.size.height))
                            .abs()
                            <= 0.5,
                    "Clicking {tool_btn_id} must cause ZERO layout shift on canvas stage (before={:?}, after={:?})",
                    base_stage_b,
                    cur_b
                );
                // Panel-to-panel integrity invariants across ALL 14 Kōbō tools:
                // 1. Options Ribbon right controls (`kobo-session-select`) must NEVER overflow window!
                let sess_b = window.find("kobo-session-select").bounds();
                assert!(
                    f32::from(sess_b.right()) <= 1400.5,
                    "On {tool_btn_id}, kobo-session-select overflowed window right edge ({:?})",
                    sess_b
                );
                // 2. Gallery section must NEVER be crushed off-screen by tall upper inspectors!
                let gal_b = window.find("kobo-gallery-section").bounds();
                assert!(
                    f32::from(gal_b.size.height) >= 120.0,
                    "On {tool_btn_id}, kobo-gallery-section was crushed below 120px ({:?})",
                    gal_b
                );
            }

            // ── 1. Outpaint: 1:1 mouse tracking + ZERO runaway zoom when dragged repeatedly at canvas edge ──
            window.click("kobo-rail-outpaint", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Outpaint);

            let stage_b = window.find("kobo-canvas-stage").bounds();
            let (left0, top0, dw0, dh0) =
                JinraiApp::kobo_image_disp_rect(&app_entity.read(cx).kobo);
            let ox: f32 = stage_b.origin.x.into();
            let oy: f32 = stage_b.origin.y.into();

            // Grab the Left (W) edge midpoint handle
            let w_handle_pos = point(px(ox + left0), px(oy + top0 + dh0 * 0.5));
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                    position: w_handle_pos,
                    pressed_button: None,
                    modifiers: gpui_kit::Modifiers::default(),
                }),
                cx,
            );
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).kobo.outpaint_hover_handle,
                Some(OutpaintDragHandle::W),
                "Hovering Outpaint left border must highlight W handle"
            );

            window.dispatch_event(
                gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: w_handle_pos,
                    modifiers: gpui_kit::Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            window.render_frame(cx);
            assert!(
                window.find("kobo-drag-capture-overlay").visible(),
                "Starting Outpaint drag must mount window-wide kobo-drag-capture-overlay"
            );

            // Fast flick ALL THE WAY OUTSIDE kobo-canvas-stage directly over `kobo-tool-rail` (x = 6px, deadspace!)
            // and fire 25 high-Hz jitter ticks in rapid succession:
            // - MUST keep responding (expand pad.left to catch up to stage edge!)
            // - MUST stay strictly bounded by wall-clock rate (<= 720 img_px/s), NEVER event count!
            let over_tool_rail = point(px(6.0), px(oy + top0 + dh0 * 0.5));
            let jitter_t0 = std::time::Instant::now();
            let mut pad_first = 0u32;
            let mut dw_first = 0.0f32;
            for i in 0..25 {
                let jitter = if i % 2 == 0 { 0.0 } else { 1.0 };
                window.dispatch_event(
                    gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                        position: point(px(f32::from(over_tool_rail.x) + jitter), over_tool_rail.y),
                        pressed_button: Some(MouseButton::Left),
                        modifiers: gpui_kit::Modifiers::default(),
                    }),
                    cx,
                );
                window.render_frame(cx);
                let pad_l = app_entity.read(cx).kobo.outpaint_pad.left;
                let (_, _, dw_cur, _) =
                    JinraiApp::kobo_image_disp_rect(&app_entity.read(cx).kobo);
                if i == 0 {
                    pad_first = pad_l;
                    dw_first = dw_cur;
                } else {
                    let max_allowed = ((jitter_t0.elapsed().as_secs_f32() * 720.0) + 32.0) as i32;
                    assert!(
                        (pad_l as i32 - pad_first as i32) <= max_allowed,
                        "Edge expansion must be strictly bounded by wall-clock time, never event count (tick {i}: +{}/{max_allowed}px in {:.3}s)",
                        pad_l as i32 - pad_first as i32,
                        jitter_t0.elapsed().as_secs_f32()
                    );
                    assert!(
                        dw_cur > dw0 * 0.35 && (dw_cur - dw_first).abs() <= 80.0,
                        "Rapid sub-ms jitter must NEVER cause exponential zoom collapse (tick {i}: dw={dw_cur}, dw_first={dw_first}, dw0={dw0})"
                    );
                }
            }
            assert!(
                pad_first > 80,
                "Fast flick past left canvas edge into Tool Rail must immediately expand left padding (got {pad_first})"
            );

            // Wait 80ms of real wall-clock time while holding pointer over Tool Rail and fire edge tick ->
            // MUST continue expanding smoothly via wall-clock dt even while mouse is outside canvas!
            std::thread::sleep(std::time::Duration::from_millis(80));
            app_entity.update(cx, |app, cx| app.kobo_outpaint_edge_tick(cx));
            window.render_frame(cx);
            let pad_after_hold = app_entity.read(cx).kobo.outpaint_pad.left;
            assert!(
                pad_after_hold > pad_first,
                "Holding pointer past left canvas edge must keep smoothly expanding ({pad_first} -> {pad_after_hold})"
            );

            // Pull pointer BACK inside canvas (`stage_x = 120px`) -> MUST seamlessly resume 1:1 welded
            // tracking ($C^0$ continuous: displayed left border `ex0` tracks cursor within 8px)!
            let back_inside = point(px(ox + 120.0), px(oy + top0 + dh0 * 0.5));
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                    position: back_inside,
                    pressed_button: Some(MouseButton::Left),
                    modifiers: gpui_kit::Modifiers::default(),
                }),
                cx,
            );
            window.render_frame(cx);
            let pad_pulled_back = app_entity.read(cx).kobo.outpaint_pad.left;
            assert!(
                pad_pulled_back < pad_after_hold,
                "Pulling mouse back inside canvas must immediately shrink padding 1:1 ({pad_after_hold} -> {pad_pulled_back})"
            );
            {
                let k = &app_entity.read(cx).kobo;
                let (il, _, dw_now, _) = JinraiApp::kobo_image_disp_rect(k);
                let sc_now = dw_now / 1024.0;
                let ex0_now = il - (k.outpaint_pad.left as f32) * sc_now;
                assert!(
                    (ex0_now - 120.0).abs() <= 8.0,
                    "After pulling back inside stage, left border ex0 must stay 1:1 welded to cursor (ex0={ex0_now:.1} vs cursor=120.0)"
                );
            }

            // Drag right back to original image left edge -> restores 0 padding!
            let (il_now, _, _, _) =
                JinraiApp::kobo_image_disp_rect(&app_entity.read(cx).kobo);
            let back_to_zero = point(px(ox + il_now), px(oy + top0 + dh0 * 0.5));
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                    position: back_to_zero,
                    pressed_button: Some(MouseButton::Left),
                    modifiers: gpui_kit::Modifiers::default(),
                }),
                cx,
            );
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                    button: MouseButton::Left,
                    position: back_to_zero,
                    modifiers: gpui_kit::Modifiers::default(),
                    click_count: 1,
                }),
                cx,
            );
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).kobo.outpaint_pad.left, 0,
                "Returning Outpaint handle to image edge must restore 0 padding"
            );
            assert!(
                window.try_find("kobo-drag-capture-overlay").is_none(),
                "Releasing MouseUp must unmount kobo-drag-capture-overlay"
            );

            // ── 1b. Outpaint Top (N) handle dragged straight over `jinrai-top-bar` (`providers-btn`) ──
            // Proves dragging ABOVE `jinrai-kobo-workspace` into the Top Bar NEVER stalls or clicks toolbar buttons!
            let (nl, nt, ndw, _ndh) =
                JinraiApp::kobo_image_disp_rect(&app_entity.read(cx).kobo);
            let n_handle_pos = point(px(ox + nl + ndw * 0.5), px(oy + nt));
            let providers_btn_pos = window.find("providers-btn").bounds().center();
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: n_handle_pos,
                    modifiers: gpui_kit::Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            window.render_frame(cx);
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                    position: providers_btn_pos,
                    pressed_button: Some(MouseButton::Left),
                    modifiers: gpui_kit::Modifiers::default(),
                }),
                cx,
            );
            window.render_frame(cx);
            assert!(
                app_entity.read(cx).kobo.outpaint_pad.top > 40,
                "Dragging Outpaint N handle straight onto Top Bar (outside Kōbō workspace!) must expand top padding (got {})",
                app_entity.read(cx).kobo.outpaint_pad.top
            );
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                    button: MouseButton::Left,
                    position: providers_btn_pos,
                    modifiers: gpui_kit::Modifiers::default(),
                    click_count: 1,
                }),
                cx,
            );
            window.render_frame(cx);
            assert!(
                !app_entity.read(cx).comfy.modal_open,
                "Negative invariant: releasing Outpaint drag directly over providers-btn MUST NOT open Providers modal!"
            );
            assert!(app_entity.read(cx).kobo.outpaint_drag.is_none());
            window.click("kobo-outpaint-reset-btn", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).kobo.outpaint_pad.is_empty());

            // Wheel on Outpaint Options Ribbon `L` chip adjusts padding by +64px without zooming canvas!
            let zoom_before = app_entity.read(cx).kobo.zoom;
            let l_chip_pos = window.find("kobo-outpaint-side-l").bounds().center();
            window.dispatch_event(
                gpui_kit::PlatformInput::Scroll(ScrollEvent {
                    position: l_chip_pos,
                    delta: gpui_kit::ScrollDelta::Lines(point(0.0, 1.0)),
                    modifiers: gpui_kit::Modifiers::default(),
                    touch_phase: gpui_kit::TouchPhase::Moved,
                    ..ScrollEvent::default()
                }),
                cx,
            );
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).kobo.outpaint_pad.left, 64);
            assert_eq!(app_entity.read(cx).kobo.zoom, zoom_before);
            window.click("kobo-outpaint-side-l", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).kobo.outpaint_pad.left, 0);

            // ── 2. Crop: hover handle detection, exact 16:9 N-edge & SE-corner resize, NewMarquee & Reset ──
            window.click("kobo-rail-crop", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Crop);

            app_entity.update(cx, |app, cx| {
                app.kobo_crop_set_aspect_label("16:9", cx);
            });
            window.render_frame(cx);
            let (c_left, c_top, c_dw, c_dh) =
                JinraiApp::kobo_image_disp_rect(&app_entity.read(cx).kobo);
            let (x0, y0, x1, y1) = app_entity.read(cx).kobo.crop_rect;
            let n_edge_pos = point(
                px(ox + c_left + (x0 + x1) * 0.5 * c_dw),
                px(oy + c_top + y0 * c_dh),
            );
            // Hover N edge -> updates crop_hover_handle for OS resize cursor
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                    position: n_edge_pos,
                    pressed_button: None,
                    modifiers: gpui_kit::Modifiers::default(),
                }),
                cx,
            );
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).kobo.crop_hover_handle,
                Some(CropDragHandle::N),
                "Hovering Crop top border must detect N handle for row-resize cursor"
            );

            // Drag N edge downward with locked 16:9 -> MUST actually shrink AND preserve exact 16:9!
            let dragged_n = point(n_edge_pos.x, px(f32::from(n_edge_pos.y) + c_dh * 0.18));
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: n_edge_pos,
                    modifiers: gpui_kit::Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                    position: dragged_n,
                    pressed_button: Some(MouseButton::Left),
                    modifiers: gpui_kit::Modifiers::default(),
                }),
                cx,
            );
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                    button: MouseButton::Left,
                    position: dragged_n,
                    modifiers: gpui_kit::Modifiers::default(),
                    click_count: 1,
                }),
                cx,
            );
            window.render_frame(cx);
            let (nx0, ny0, nx1, ny1) = app_entity.read(cx).kobo.crop_rect;
            assert!(
                ny0 > y0 + 0.05 && (nx1 - nx0) < (x1 - x0) - 0.05,
                "Dragging N edge with locked 16:9 must resize both height and width ({:?} -> {:?})",
                (x0, y0, x1, y1),
                (nx0, ny0, nx1, ny1)
            );
            let (pw, ph) = app_entity.read(cx).kobo_crop_dimensions_px().unwrap();
            let got_ar = (pw as f32) / (ph.max(1) as f32);
            assert!(
                (got_ar - (16.0 / 9.0)).abs() < 0.03,
                "Locked 16:9 crop must stay exact after N-edge drag (got {pw}x{ph}, ar={got_ar:.3})"
            );

            // Reset Crop button restores full aspect-fitted box cleanly
            window.click("kobo-crop-reset-btn", cx);
            window.render_frame(cx);
            let (rx0, _ry0, rx1, _ry1) = app_entity.read(cx).kobo.crop_rect;
            assert!(
                rx0 <= 0.01 && rx1 >= 0.99,
                "Crop Reset must restore full-width 16:9 frame (got {rx0}..{rx1})"
            );
            sdir
        })
        .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::gpui::test]
fn kobo_vision_advisor_zero_prompt_fix_jumps_reader_and_chat_handoff(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_kobo_vision_advisor_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let out_dir = tmp_dir.join("outputs");
    let wf_dir = tmp_dir.join("workflows");
    let _ = std::fs::create_dir_all(&out_dir);
    let _ = std::fs::create_dir_all(&wf_dir);
    jinrai_core::install_sample_comfy_workflows(&wf_dir).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1400.), px(900.)), |window, cx| {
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

    let img1 = tmp_dir.join("vision-sample-a.png");
    let img2 = tmp_dir.join("vision-sample-b.png");
    image::RgbaImage::from_pixel(640, 480, image::Rgba([90, 140, 210, 255]))
        .save(&img1)
        .unwrap();
    image::RgbaImage::from_pixel(640, 480, image::Rgba([210, 120, 70, 255]))
        .save(&img2)
        .unwrap();

    let img1_c = img1.clone();
    let img2_c = img2.clone();
    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.open_kobo_studio(img1_c.clone(), KoboTool::Edit, None, None, None, window, cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);
        let stage_before = window.find("kobo-canvas-stage").bounds();

        // 1. Switch to Vision Advisor via Tool Rail -> NO prompt box + 0px canvas shift
        window.click("kobo-rail-vision", cx);
        window.render_frame(cx);
        let stage_after = window.find("kobo-canvas-stage").bounds();
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Vision);
        assert!(
            !app_entity.read(cx).kobo.tool_uses_prompt(),
            "Vision Advisor must not show the prompt textarea by default"
        );
        assert!(window.try_find("kobo-prompt-input").is_none());
        assert!(
            (f32::from(stage_after.origin.x) - f32::from(stage_before.origin.x)).abs() <= 1.0
                && (f32::from(stage_after.origin.y) - f32::from(stage_before.origin.y)).abs()
                    <= 1.0,
            "Switching to Vision Advisor must cause zero layout shift"
        );
        assert!(window.find("kobo-vision-critique-btn").visible());
        assert!(window.find("kobo-vision-reverse-btn").visible());
        assert!(window.find("kobo-vision-continue-chat-btn").visible());

        // 2. Seed parsed Critique & Reverse Prompt results on img1 (matches async completion)
        let critique = jinrai_core::parse_kobo_vision_critique(
            r#"{
              "summary": "Balanced subject pose, with a slight cool cast and distracting background cone.",
              "fixes": [
                {
                  "title": "Warm golden midtones",
                  "issue": "Grass and skin tones lean slightly cool.",
                  "target": "tone_color",
                  "prompt": "Warm late-afternoon sunlight, gentle S-curve contrast",
                  "severity": "high"
                },
                {
                  "title": "Replace stray marker cone",
                  "issue": "Bright orange cone left of subject pulls focus.",
                  "target": "inpaint",
                  "prompt": "Continuous sunlit fairway grass matching surrounding blades",
                  "severity": "medium"
                }
              ],
              "details_markdown": "- Horizon sits cleanly on the lower third."
            }"#,
        )
        .unwrap();
        let reverse = jinrai_core::parse_kobo_vision_reverse(
            r#"{
              "prompt": "Athletic golfer mid-swing on a sunlit coastal fairway overlooking calm blue ocean waves, 50mm natural light photography.",
              "negative": "seam, border, vignette",
              "style_notes": "- Medium-wide eye-level framing\n- Soft directional golden sun"
            }"#,
        )
        .unwrap();

        app_entity.update(cx, |app, cx| {
            app.kobo.vision_result_path = Some(img1_c.clone());
            app.kobo.vision_critique = Some(critique.clone());
            app.kobo.vision_reverse = Some(reverse.clone());
            app.kobo.vision_cache.insert(
                img1_c.clone(),
                KoboVisionImageCache {
                    critique: Some(critique),
                    reverse: Some(reverse),
                },
            );
            cx.notify();
        });
        window.render_frame(cx);

        assert!(window.find("kobo-vision-critique-section").visible());
        assert!(window.find("kobo-vision-reverse-section").visible());

        // 3. Open formatted Pop-out Reader -> ActivePopover::KoboVisionReader owns keys; Esc closes ONLY reader!
        window.click("kobo-vision-critique-reader-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).kobo.vision_reader_open);
        assert!(window.find("kobo-vision-reader-modal").visible());
        assert_eq!(
            app_entity.read(cx).active_keyboard_popover(window, cx),
            Some(ActivePopover::KoboVisionReader)
        );
        // Negative invariant: scroll on reader modal does not zoom Kōbō canvas underneath
        let zoom_before = app_entity.read(cx).kobo.zoom;
        let modal_center = window.find("kobo-vision-reader-modal").bounds().center();
        window.dispatch_event(
            gpui_kit::PlatformInput::Scroll(ScrollEvent {
                position: modal_center,
                delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-180.))),
                modifiers: gpui_kit::Modifiers::default(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                ..ScrollEvent::default()
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            (app_entity.read(cx).kobo.zoom - zoom_before).abs() < 1e-4,
            "Scrolling inside Vision Reader modal must never zoom Kōbō canvas underneath"
        );

        // Real Escape closes ONLY Vision Reader and keeps Kōbō Mode active
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            !app_entity.read(cx).kobo.vision_reader_open,
            "Esc must close Vision Reader modal"
        );
        assert!(
            app_entity.read(cx).layout.kobo_mode,
            "Esc closing Vision Reader must never exit Kōbō Mode"
        );

        // 4. 1-click Fix Card -> Tone & Color pre-loads Auto-Grade input cleanly
        window.click("kobo-vision-fix-card-0", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::ToneColor);
        let grade_txt = app_entity
            .read(cx)
            .kobo
            .finish_auto_grade_input
            .read(cx)
            .value()
            .to_string();
        assert!(
            grade_txt.contains("Warm late-afternoon sunlight"),
            "Tone & Color fix card must pre-fill Auto-Grade direction (got '{grade_txt}')"
        );

        // 5. Return to Vision -> 1-click Fix Card -> Inpaint pre-loads Kōbō prompt cleanly
        window.click("kobo-rail-vision", cx);
        window.render_frame(cx);
        window.click("kobo-vision-fix-card-1", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Mask);
        let mask_prompt = app_entity
            .read(cx)
            .kobo
            .prompt_input
            .read(cx)
            .value()
            .to_string();
        assert!(
            mask_prompt.contains("Continuous sunlit fairway grass"),
            "Inpaint fix card must pre-fill Kōbō prompt (got '{mask_prompt}')"
        );

        // 6. Reverse Prompt -> Send to Edit syncs Active Directive AND loads Kōbō Edit prompt
        window.click("kobo-rail-vision", cx);
        window.render_frame(cx);
        window.click("kobo-vision-reverse-edit-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::Edit);
        let active_p = app_entity
            .read(cx)
            .comfy
            .active_prompt
            .clone()
            .unwrap_or_default();
        let edit_p = app_entity
            .read(cx)
            .kobo
            .prompt_input
            .read(cx)
            .value()
            .to_string();
        assert!(active_p.contains("Athletic golfer mid-swing"));
        assert!(edit_p.contains("Athletic golfer mid-swing"));

        // 7. Per-image Vision cache isolation: loading img2 hides img1 results; returning to img1 restores them
        window.click("kobo-rail-vision", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.kobo_load_image(img2_c.clone(), false, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).kobo.vision_critique.is_none());
        assert!(window.try_find("kobo-vision-critique-section").is_none());
        app_entity.update(cx, |app, cx| {
            app.kobo_load_image(img1_c.clone(), false, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).kobo.vision_critique.is_some());
        assert!(window.find("kobo-vision-critique-section").visible());

        // 8. Continue in Chat -> switches to Chat Mode with active image attached in prompt.vision_images
        window.click("kobo-vision-continue-chat-btn", cx);
        window.render_frame(cx);
        assert!(
            !app_entity.read(cx).layout.kobo_mode,
            "Continue in Chat must exit Kōbō Mode into Chat Mode"
        );
        assert!(
            app_entity
                .read(cx)
                .prompt
                .vision_images
                .iter()
                .any(|p| p == &img1_c),
            "Continue in Chat must attach the active Kōbō image for immediate follow-up Q&A"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::gpui::test]
fn kobo_smart_canvas_cursor_hides_os_arrow_only_over_brush_image(cx: &mut TestAppContext) {
    use gpui_kit::CursorStyle;

    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_kobo_smart_cursor_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let out_dir = tmp_dir.join("outputs");
    let wf_dir = tmp_dir.join("workflows");
    let _ = std::fs::create_dir_all(&out_dir);
    let _ = std::fs::create_dir_all(&wf_dir);
    jinrai_core::install_sample_comfy_workflows(&wf_dir).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1400.), px(900.)), |window, cx| {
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

    // Tall portrait image guarantees wide left/right pasteboard margins inside 1400x900 canvas stage.
    let img_path = tmp_dir.join("portrait-cursor-test.png");
    image::RgbaImage::from_pixel(320, 640, image::Rgba([80, 120, 170, 255]))
        .save(&img_path)
        .unwrap();

    let move_mouse = |window: &mut Window,
                      cx: &mut App,
                      pos: Point<Pixels>,
                      alt: bool| {
        let mut mods = gpui_kit::Modifiers::default();
        mods.alt = alt;
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: pos,
                pressed_button: None,
                modifiers: mods,
            }),
            cx,
        );
        window.render_frame(cx);
    };

    let img_c = img_path.clone();
    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.open_kobo_studio(img_c.clone(), KoboTool::Mask, None, None, None, window, cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);

        let stage_b = window.find("kobo-canvas-stage").bounds();
        let (img_left, img_top, disp_w, disp_h) =
            JinraiApp::kobo_image_disp_rect(&app_entity.read(cx).kobo);
        let inside_img = point(
            stage_b.origin.x + px(img_left + disp_w * 0.5),
            stage_b.origin.y + px(img_top + disp_h * 0.5),
        );
        let pasteboard_pt = point(
            stage_b.origin.x + px((img_left * 0.5).max(4.0)),
            stage_b.origin.y + px(img_top + disp_h * 0.5),
        );
        assert!(
            img_left > 12.0,
            "Portrait image must leave visible left pasteboard margin (img_left={img_left})"
        );

        // 1. Mask tool over image -> custom brush cursor is active, OS arrow MUST be hidden (CursorStyle::None)
        move_mouse(window, cx, inside_img, false);
        assert!(app_entity.read(cx).kobo.brush_cursor_img_pos.is_some());
        assert_eq!(
            window.resolved_cursor_style(),
            Some(CursorStyle::None),
            "OS cursor must be hidden over the image when Mask brush cursor is active"
        );

        // 2. Mask tool moved into pasteboard margin -> brush hides, OS Arrow MUST return immediately
        move_mouse(window, cx, pasteboard_pt, false);
        assert!(app_entity.read(cx).kobo.brush_cursor_img_pos.is_none());
        assert_eq!(
            window.resolved_cursor_style(),
            Some(CursorStyle::Arrow),
            "OS Arrow must return immediately in pasteboard margin off the image"
        );

        // 3. Erase tool over image -> OS cursor hidden; opening Export popover restores OS cursor
        window.click("kobo-rail-erase", cx);
        window.render_frame(cx);
        move_mouse(window, cx, inside_img, false);
        assert_eq!(window.resolved_cursor_style(), Some(CursorStyle::None));
        window.click("kobo-export-btn", cx);
        window.render_frame(cx);
        assert_ne!(
            window.resolved_cursor_style(),
            Some(CursorStyle::None),
            "Opening a popover over Kōbō must never leave the OS cursor hidden"
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // 4. Flat Local Brushes: Dodge/Burn & Sharpen/Soften over image -> hidden; Clone Stamp + Alt -> Crosshair; pasteboard -> Arrow
        window.click("kobo-rail-dodge-burn", cx);
        window.render_frame(cx);
        move_mouse(window, cx, inside_img, false);
        assert!(app_entity.read(cx).kobo.retouch_cursor_img_pos.is_some());
        assert_eq!(
            window.resolved_cursor_style(),
            Some(CursorStyle::None),
            "OS cursor must be hidden over the image when Dodge/Burn brush cursor is active"
        );
        window.click("kobo-rail-soften-sharpen", cx);
        window.render_frame(cx);
        move_mouse(window, cx, inside_img, false);
        assert_eq!(
            window.resolved_cursor_style(),
            Some(CursorStyle::None),
            "OS cursor must be hidden over the image when Sharpen/Soften brush cursor is active"
        );
        window.click("kobo-rail-clone-stamp", cx);
        window.render_frame(cx);
        move_mouse(window, cx, inside_img, false);
        assert_eq!(window.resolved_cursor_style(), Some(CursorStyle::None));
        move_mouse(window, cx, inside_img, true);
        assert_eq!(
            window.resolved_cursor_style(),
            Some(CursorStyle::Crosshair),
            "Holding Alt with Clone Stamp must show precision OS Crosshair for source picking"
        );
        move_mouse(window, cx, pasteboard_pt, false);
        assert_eq!(window.resolved_cursor_style(), Some(CursorStyle::Arrow));

        // 5. Passive tools at 100% zoom -> OS Arrow (never PointingHand!); zoomed in -> OpenHand (grab)
        window.click("kobo-rail-pan", cx);
        window.render_frame(cx);
        move_mouse(window, cx, inside_img, false);
        assert_eq!(
            window.resolved_cursor_style(),
            Some(CursorStyle::Arrow),
            "Idle passive tool at 100% zoom must show OS Arrow, not pointing hand"
        );
        app_entity.update(cx, |app, cx| {
            app.kobo.zoom = 1.6;
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(
            window.resolved_cursor_style(),
            Some(CursorStyle::OpenHand),
            "Zoomed canvas on passive tool must show OpenHand grab cursor"
        );
        app_entity.update(cx, |app, cx| {
            app.kobo.zoom = 1.0;
            cx.notify();
        });
        window.render_frame(cx);

        // 6. Eyedropper & Cutout -> Crosshair; Outpaint away from handles -> Arrow, on E handle -> ResizeColumn
        window.click("kobo-rail-tone-color", cx);
        window.render_frame(cx);
        move_mouse(window, cx, inside_img, false);
        assert_eq!(window.resolved_cursor_style(), Some(CursorStyle::Arrow));
        app_entity.update(cx, |app, cx| {
            app.kobo.finish_eyedropper_active = true;
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(window.resolved_cursor_style(), Some(CursorStyle::Crosshair));
        app_entity.update(cx, |app, cx| {
            app.kobo.finish_eyedropper_active = false;
            cx.notify();
        });

        window.click("kobo-rail-cutout", cx);
        window.render_frame(cx);
        move_mouse(window, cx, inside_img, false);
        assert_eq!(window.resolved_cursor_style(), Some(CursorStyle::Crosshair));

        window.click("kobo-rail-outpaint", cx);
        window.render_frame(cx);
        let (op_left, op_top, op_w, op_h) =
            JinraiApp::kobo_image_disp_rect(&app_entity.read(cx).kobo);
        move_mouse(window, cx, inside_img, false);
        assert_eq!(
            window.resolved_cursor_style(),
            Some(CursorStyle::Arrow),
            "Outpaint away from handles at 100% zoom must show OS Arrow"
        );
        let east_handle = point(
            stage_b.origin.x + px(op_left + op_w),
            stage_b.origin.y + px(op_top + op_h * 0.5),
        );
        move_mouse(window, cx, east_handle, false);
        assert_eq!(
            window.resolved_cursor_style(),
            Some(CursorStyle::ResizeColumn),
            "Hovering Outpaint East handle must show ResizeColumn cursor"
        );

        // 7. Crop: inside box -> OpenHand; outside box -> Crosshair
        window.click("kobo-rail-crop", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.kobo.crop_rect = (0.2, 0.2, 0.8, 0.8);
            cx.notify();
        });
        window.render_frame(cx);
        move_mouse(window, cx, inside_img, false);
        assert_eq!(window.resolved_cursor_style(), Some(CursorStyle::OpenHand));
        move_mouse(window, cx, pasteboard_pt, false);
        assert_eq!(window.resolved_cursor_style(), Some(CursorStyle::Crosshair));
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::gpui::test]
fn kobo_dual_engine_inpaint_and_single_owner_right_inspector(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-test-dual-inpaint-inspector-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let out_dir = tmp_dir.join("Pictures");
    let wf_dir = tmp_dir.join("workflows");
    std::fs::create_dir_all(&out_dir).unwrap();
    std::fs::create_dir_all(&wf_dir).unwrap();
    jinrai_core::install_sample_comfy_workflows(&wf_dir).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1400.), px(900.)), |window, cx| {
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
        let sdir = {
            let app = app_entity.read(cx);
            let slug = jinrai_core::prompt_engine::sanitize_session_folder(
                &app.active_session_name(),
            );
            out_dir.join(slug)
        };
        std::fs::create_dir_all(&sdir).unwrap();
        let src_img = sdir.join("studio_subject.png");
        image::RgbaImage::from_pixel(512, 512, image::Rgba([115, 130, 150, 255]))
            .save(&src_img)
            .unwrap();

        app_entity.update(cx, |app, cx| {
            app.comfy.workflows_dir = Some(wf_dir.clone());
            app.reload_comfy_workflows(cx);
            app.refresh_deck_items();
            app.open_kobo_studio(src_img.clone(), KoboTool::Mask, None, None, None, window, cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);

        let stage_right: f32 = window.find("kobo-canvas-stage").bounds().right().into();
        let ribbon_b = window.find("kobo-options-ribbon").bounds();

        // 1. Inpaint defaults to SDXL Inpaint (Strength & Negative visible); settings live strictly in Right Inspector!
        assert_eq!(
            app_entity.read(cx).active_comfy_inpaint_workflow_stem().as_deref(),
            Some("sdxl-fooocus-inpaint")
        );
        assert!(window.find("kobo-strength-control").visible());
        assert!(window.find("comfy-neg-btn").visible());
        assert!(window.find("kobo-inpaint-engine-hint").visible());
        let mask_btn_b = window.find("kobo-mask-mode-paint").bounds();
        let brush_b = window.find("kobo-brush-size-wheel-wrap").bounds();
        assert!(
            f32::from(mask_btn_b.origin.x) >= stage_right - 1.0
                && f32::from(brush_b.origin.x) >= stage_right - 1.0,
            "Mask settings must live in Right Inspector, not Options Ribbon (stage_right={stage_right}, mask={mask_btn_b:?}, ribbon={ribbon_b:?})"
        );

        // 1b. SDXL Inpaint exposes Surface/Balanced/Replace Lock Presets inside the Right Inspector!
        assert!(window.find("kobo-inpaint-lock-strip").visible());
        let lock_b = window.find("kobo-inpaint-lock-surface").bounds();
        assert!(
            f32::from(lock_b.origin.x) >= stage_right - 1.0,
            "Inpaint Lock Presets must live in Right Inspector"
        );
        window.click("kobo-inpaint-lock-surface", cx);
        window.render_frame(cx);
        assert!(
            (app_entity.read(cx).config.comfyui.denoise.unwrap_or(0.0) - 0.72).abs() < 1e-4,
            "Surface Lock click must set denoise to 0.72"
        );
        window.click("kobo-inpaint-lock-replace", cx);
        window.render_frame(cx);
        assert!(
            (app_entity.read(cx).config.comfyui.denoise.unwrap_or(0.0) - 0.90).abs() < 1e-4,
            "Replace Lock click must set denoise to 0.90"
        );
        window.click("kobo-inpaint-lock-balanced", cx);
        window.render_frame(cx);
        assert!(
            (app_entity.read(cx).config.comfyui.denoise.unwrap_or(0.0) - 0.80).abs() < 1e-4,
            "Balanced Lock click must set denoise to 0.80"
        );

        // 2. Inpaint workflow pool strictly excludes raw full-frame Qwen Edit workflows,
        //    keeping the Inpaint selector clean and focused on real mask-conditioned Inpaint!
        let inpaint_pool = jinrai_core::workflows_for_masked_inpaint(&app_entity.read(cx).comfy.workflows);
        let inpaint_stems: Vec<&str> = inpaint_pool.iter().map(|w| w.stem.as_str()).collect();
        assert_eq!(inpaint_stems, vec!["sdxl-fooocus-inpaint"]);

        // 2b. Zoom & pan preservation: same-dimension render updates / Undo / Redo must NOT reset
        //     user zoom & pan, while a dimension-changing Crop/Outpaint resets cleanly to 1.0!
        let same_dim_out = tmp_dir.join("inpaint_same_dim.png");
        image::RgbaImage::from_pixel(512, 512, image::Rgba([90, 120, 150, 255]))
            .save(&same_dim_out)
            .unwrap();
        let diff_dim_out = tmp_dir.join("crop_diff_dim.png");
        image::RgbaImage::from_pixel(320, 240, image::Rgba([90, 120, 150, 255]))
            .save(&diff_dim_out)
            .unwrap();
        app_entity.update(cx, |app, cx| {
            app.kobo.zoom = 2.5;
            app.kobo.pan = (42.0, -28.0);
            app.kobo_swap_canvas_image(same_dim_out.clone(), Some(src_img.clone()), true, cx);
        });
        assert!(
            (app_entity.read(cx).kobo.zoom - 2.5).abs() < 1e-4
                && (app_entity.read(cx).kobo.pan.0 - 42.0).abs() < 1e-4
                && (app_entity.read(cx).kobo.pan.1 + 28.0).abs() < 1e-4,
            "Same-dimension Kōbō update must preserve zoom & pan"
        );
        app_entity.update(cx, |app, cx| {
            app.kobo_swap_canvas_image(diff_dim_out.clone(), Some(same_dim_out.clone()), true, cx);
        });
        assert!(
            (app_entity.read(cx).kobo.zoom - 1.0).abs() < 1e-4
                && app_entity.read(cx).kobo.pan == (0.0, 0.0),
            "Dimension-changing Crop/Outpaint update must reset zoom & pan to fit"
        );
        app_entity.update(cx, |app, cx| {
            app.kobo_load_image(src_img.clone(), false, cx);
        });
        window.render_frame(cx);

        // Switch to Outpaint -> stays cleanly on `sdxl-fooocus-inpaint` (zero Qwen bleed!) and settings live in Right Inspector!
        window.click("kobo-rail-outpaint", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).active_comfy_outpaint_workflow_stem().as_deref(),
            Some("sdxl-fooocus-inpaint")
        );
        assert!(window.try_find("kobo-outpaint-qwen-warn").is_none());
        assert!(window.find("kobo-strength-control").visible());
        assert!(
            f32::from(window.find("kobo-outpaint-side-l").bounds().origin.x) >= stage_right - 1.0,
            "Outpaint L/R/T/B controls must live in Right Inspector"
        );

        // 3. Crop & ToneColor: ZERO duplicate ribbon Apply/Crop buttons; Crop controls live in Right Inspector!
        window.click("kobo-rail-crop", cx);
        window.render_frame(cx);
        assert!(window.try_find("kobo-crop-ribbon-apply-btn").is_none());
        assert!(window.find("kobo-run-active-btn").visible());
        assert!(
            f32::from(window.find("kobo-crop-aspect-select").bounds().origin.x)
                >= stage_right - 1.0,
            "Crop controls must live in Right Inspector"
        );

        window.click("kobo-rail-tone-color", cx);
        window.render_frame(cx);
        assert!(window.try_find("kobo-opt-finish-apply").is_none());
        assert!(window.find("kobo-finish-apply-btn").visible());
        assert!(window.find("kobo-fin-sec-basic").visible());
        assert!(window.find("kobo-fin-sec-curve").visible());
        assert!(window.find("kobo-fin-sec-hsl").visible());
        assert!(window.find("kobo-fin-sec-look").visible());

        // 4. Flat Dodge/Burn Alt-inverse pair: Alt flips live mode cleanly!
        window.click("kobo-rail-dodge-burn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).kobo.tool, KoboTool::DodgeBurn);
        assert!(window.find("kobo-local-brush-mode-hint").visible());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::gpui::test]
fn kobo_unified_3d_transform_canvas_gizmo_and_inspector(cx: &mut TestAppContext) {
    use gpui_kit::CursorStyle;

    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-test-transform-gizmo-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let out_dir = tmp_dir.join("Pictures");
    std::fs::create_dir_all(&out_dir).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = out_dir.to_string_lossy().to_string();
    let store = JinraiStore::open(&db_path).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1400.), px(900.)), |window, cx| {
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
        let sdir = {
            let app = app_entity.read(cx);
            let slug = jinrai_core::prompt_engine::sanitize_session_folder(
                &app.active_session_name(),
            );
            out_dir.join(slug)
        };
        std::fs::create_dir_all(&sdir).unwrap();
        let src_img = sdir.join("plane_test.png");
        image::RgbaImage::from_pixel(640, 480, image::Rgba([95, 135, 175, 255]))
            .save(&src_img)
            .unwrap();

        app_entity.update(cx, |app, cx| {
            app.refresh_deck_items();
            app.open_kobo_studio(
                src_img.clone(),
                KoboTool::Geometry,
                None,
                None,
                None,
                window,
                cx,
            );
        });
        window.render_frame(cx);
        window.render_frame(cx);

        // Inspector sections & Framing toggle visible
        assert!(window.find("kobo-transform-frame-autocrop").visible());
        assert!(window.find("kobo-transform-frame-transparent").visible());
        assert!(window.find("kobo-sl-straighten").visible());
        assert!(window.find("kobo-sl-key-v").visible());
        assert!(window.find("kobo-sl-key-h").visible());
        assert!(window.find("kobo-sl-scale-x").visible());
        assert!(window.find("kobo-sl-skew-x").visible());
        assert!(window.find("kobo-sl-shift-x").visible());

        let sb = app_entity.read(cx).kobo.stage_bounds.get();
        let (verts, mids, center, roll_pt, _, _) =
            app_entity.read(cx).kobo_transform_stage_geometry().unwrap();
        let to_win = |p: (f32, f32)| point(sb.origin.x + px(p.0), sb.origin.y + px(p.1));

        let drag_seq = |window: &mut Window,
                        cx: &mut gpui_kit::App,
                        from: Point<Pixels>,
                        to: Point<Pixels>,
                        mods: gpui_kit::Modifiers| {
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                    position: from,
                    pressed_button: None,
                    modifiers: mods,
                }),
                cx,
            );
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: from,
                    modifiers: mods,
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            window.render_frame(cx);
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                    position: to,
                    pressed_button: Some(MouseButton::Left),
                    modifiers: mods,
                }),
                cx,
            );
            window.render_frame(cx);
        };
        let release_at = |window: &mut Window, cx: &mut gpui_kit::App, at: Point<Pixels>| {
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                    button: MouseButton::Left,
                    position: at,
                    modifiers: gpui_kit::Modifiers::default(),
                    click_count: 1,
                }),
                cx,
            );
            window.render_frame(cx);
        };

        // 1. Center 3D Orbit Puck -> simultaneous Pitch + Yaw + live HUD + double-click reset!
        let c_pt = to_win(center);
        let c_end = point(c_pt.x + px(48.0), c_pt.y - px(36.0));
        drag_seq(window, cx, c_pt, c_end, gpui_kit::Modifiers::default());
        assert_eq!(
            app_entity.read(cx).kobo.transform_hover_handle,
            Some(TransformDragHandle::Orbit3d)
        );
        assert!(window.find("kobo-transform-hud").visible());
        {
            let r = &app_entity.read(cx).kobo.finish_recipe;
            assert!(
                r.keystone_v > 5.0 && r.keystone_h > 5.0,
                "Dragging 3D Orbit Puck up-right must tilt Pitch+ and Yaw+ simultaneously (got pitch={}, yaw={})",
                r.keystone_v,
                r.keystone_h
            );
        }
        release_at(window, cx, c_end);

        // Double-click Center Orbit Puck -> instant Pitch/Yaw reset!
        let (_, _, c2, _, _, _) = app_entity.read(cx).kobo_transform_stage_geometry().unwrap();
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: to_win(c2),
                modifiers: gpui_kit::Modifiers::default(),
                click_count: 2,
                first_mouse: false,
            }),
            cx,
        );
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).kobo.finish_recipe.keystone_v.abs() < 1e-3
                && app_entity.read(cx).kobo.finish_recipe.keystone_h.abs() < 1e-3,
            "Double-clicking Center 3D Orbit Puck must reset Pitch & Yaw to 0"
        );

        // 2. Top Roll Lollipop Knob -> spins Roll (`straighten_deg`)!
        let r_pt = to_win(roll_pt);
        let r_end = point(r_pt.x + px(40.0), r_pt.y + px(4.0));
        drag_seq(window, cx, r_pt, r_end, gpui_kit::Modifiers::default());
        assert!(
            app_entity.read(cx).kobo.finish_recipe.straighten_deg > 3.0,
            "Dragging Top Roll knob right must increase Roll clockwise"
        );
        release_at(window, cx, r_end);
        app_entity.update(cx, |app, cx| {
            app.kobo.finish_recipe.reset_transform();
            cx.notify();
        });
        window.render_frame(cx);

        // 3. Shift + North Edge -> 2D parallel Skew X (leaving Pitch untouched!)
        let n_pt = to_win(mids[0]);
        let n_end = point(n_pt.x - px(40.0), n_pt.y);
        let shift_mods = gpui_kit::Modifiers {
            shift: true,
            ..Default::default()
        };
        drag_seq(window, cx, n_pt, n_end, shift_mods);
        assert!(app_entity.read(cx).kobo.finish_recipe.skew_x > 5.0);
        assert!(app_entity.read(cx).kobo.finish_recipe.keystone_v.abs() < 1e-3);
        release_at(window, cx, n_end);

        // 4. Corner NW normal inward drag -> scales down uniformly & auto-enables Keep Transparent + Checkerboard!
        let nw_pt = to_win(verts[0]);
        let nw_in = point(nw_pt.x + px(45.0), nw_pt.y + px(35.0));
        app_entity.update(cx, |app, cx| {
            app.kobo.finish_recipe.reset_transform();
            app.kobo.finish_recipe.auto_crop_straighten = true;
            cx.notify();
        });
        window.render_frame(cx);
        drag_seq(window, cx, nw_pt, nw_in, gpui_kit::Modifiers::default());
        {
            let k = &app_entity.read(cx).kobo;
            assert!(k.finish_recipe.scale_x < 0.92 && (k.finish_recipe.scale_x - k.finish_recipe.scale_y).abs() < 0.02);
            assert!(!k.finish_recipe.auto_crop_straighten);
            assert!(k.show_checkerboard(), "Keep Transparent transform must auto-enable checkerboard");
        }
        release_at(window, cx, nw_in);

        // 5. Ctrl + Corner NW -> Free 4-Corner Pin with Crosshair cursor + Esc cancels mid-drag!
        let (verts_now, _, _, _, _, _) =
            app_entity.read(cx).kobo_transform_stage_geometry().unwrap();
        let nw2 = to_win(verts_now[0]);
        let nw2_end = point(nw2.x - px(30.0), nw2.y + px(25.0));
        let ctrl_mods = gpui_kit::Modifiers {
            control: true,
            ..Default::default()
        };
        drag_seq(window, cx, nw2, nw2_end, ctrl_mods);
        assert!(app_entity.read(cx).kobo.finish_recipe.has_corner_pins());
        assert_eq!(window.resolved_cursor_style(), Some(CursorStyle::Crosshair));
        // Negative invariant: Escape mid-drag reverts the in-progress pin cleanly & stays in Kōbō!
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).layout.kobo_mode);
        assert!(!app_entity.read(cx).kobo.finish_recipe.has_corner_pins());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
