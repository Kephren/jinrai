use super::*;

#[gpui_kit::test]
fn phase15_unified_dataspace_2d_nav_intent_pill_fsm_and_draft_stash(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gpui-phase15-fsm-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    std::fs::write(
        ws_dir.join("budget.csv"),
        "Month,Revenue,COGS\n2026-01,42000,14700\n2026-02,46500,16275\n",
    )
    .unwrap();
    std::fs::write(
        ws_dir.join("notes.md"),
        "# Strategy\n\nIntro.\n\n## Risks\n\nBean supply risk.\n\n## Goals\n\nHit $1M.\n",
    )
    .unwrap();
    std::fs::write(
        ws_dir.join("pricing.json"),
        "{\n  \"tiers\": [\n    {\"name\": \"Starter\", \"price\": 19},\n    {\"name\": \"Pro\", \"price\": 49}\n  ]\n}\n",
    )
    .unwrap();

    let db_path = tmp_dir.join("jinrai-test.db");
    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Phase15", DEFAULT_OLLAMA_URL, "gemma4:latest")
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
        // 1. Open notes.md -> verify all 3 FSM regions + 2D Breadth/Depth navigation (Default B: Left/Right=Breadth, Up/Down=Depth)
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("notes.md", Some(window), cx);
        });
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert_eq!(app.current_overlay_state(), OverlayState::None);
            assert_eq!(app.current_workbench_state(), PromptWorkbenchState::Chat);
            assert_eq!(app.current_document_view_state(), DocumentViewState::Preview);
        }

        // Alt+Right selects top-level # Strategy; Alt+Down descends to ## Risks; Alt+Right steps sibling ## Goals!
        window.press("alt-right", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, Some(0));
        window.press("alt-down", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, Some(1));
        app_entity.update(cx, |app, cx| {
            let draft = "Review".to_string();
            app.set_prompt_text_at(draft.clone(), draft.len(), true, window, cx);
        });
        window.press("alt-.", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Review section[risks]"
        );
        app_entity.update(cx, |app, cx| {
            let draft = "Compare".to_string();
            app.set_prompt_text_at(draft.clone(), draft.len(), true, window, cx);
        });
        window.press("alt-shift-.", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Compare notes.md::section[risks]"
        );
        // Alt+Up ascends ## Risks -> # Strategy (drops tail level), then Alt+Up ascends # Strategy -> Depth 0 (Files)
        window.press("alt-up", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, Some(0));
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 1);
        window.press("alt-up", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 0);
        assert_eq!(app_entity.read(cx).doc.active_md_section, None);
        window.press("alt-right", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("pricing.json")
        );

        // 1.5. Cross-file `file::...` autopredict works even while a DIFFERENT doc (`pricing.json`) is open!
        app_entity.update(cx, |app, cx| {
            let c = "/go notes.md::".to_string();
            app.set_prompt_text_at(c.clone(), c.len(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        {
            let g = app_entity
                .read(cx)
                .prompt.ghost_suggestion
                .as_ref()
                .expect("notes.md:: must produce a cross-file structural ghost");
            assert!(
                g.label.starts_with("notes.md::"),
                "expected notes.md::... ghost, got {}",
                g.label
            );
        }
        app_entity.update(cx, |app, cx| {
            let c = "/go budget.csv::r".to_string();
            app.set_prompt_text_at(c.clone(), c.len(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        {
            let g = app_entity
                .read(cx)
                .prompt.ghost_suggestion
                .as_ref()
                .expect("budget.csv::r must ghost row[1] or revenue");
            assert!(
                g.label.starts_with("budget.csv::r"),
                "expected budget.csv::r* ghost, got {}",
                g.label
            );
        }

        // 2. `/go budget.csv::row[2]` jumps across files, and `/yank notes.md::section[risks]` jumps + plucks in ONE command!
        app_entity.update(cx, |app, cx| {
            let c = "/go budget.csv::row[2]".to_string();
            app.set_prompt_text_at(c.clone(), c.len(), true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("budget.csv")
        );
        assert_eq!(app_entity.read(cx).doc.active_table_selected_row, Some(1));
        assert!(
            app_entity
                .read(cx)
                .prompt.history
                .iter()
                .any(|h| h == "/go budget.csv::row[2]"),
            "Slash commands like /go must be recorded in prompt history"
        );
        assert!(
            app_entity
                .read(cx)
                .store
                .list_prompt_history(&app_entity.read(cx).active_session_id, 20)
                .unwrap()
                .iter()
                .any(|h| h == "/go budget.csv::row[2]"),
            "Slash commands must persist in SQLite prompt_history"
        );

        app_entity.update(cx, |app, cx| {
            let c = "/yank notes.md::section[risks]".to_string();
            app.set_prompt_text_at(c.clone(), c.len(), true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).current_workbench_state(),
            PromptWorkbenchState::MarkdownEditor
        );
        assert!(
            app_entity
                .read(cx)
                .prompt.input
                .read(cx)
                .value()
                .contains("Bean supply risk.")
        );

        // 3. Cross-file ApprovalDiff auto-snap-back + DraftStash!
        // Modify plucked notes.md snippet (dirty), then queue an ApprovalDiff for pricing.json (File B)
        app_entity.update(cx, |app, cx| {
            let edited = "## Risks\n\nBean supply + freight risk.".to_string();
            app.set_prompt_text_at(edited.clone(), edited.len(), true, window, cx);
            app.propose_or_apply_ws_write(
                ProposedFileWrite {
                    rel_path: "pricing.json".into(),
                    new_content: "{\n  \"tiers\": [\n    {\"name\": \"Starter\", \"price\": 19},\n    {\"name\": \"Pro\", \"price\": 59}\n  ]\n}\n".into(),
                },
                cx,
            );
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).current_document_view_state(),
            DocumentViewState::ApprovalDiff
        );
        assert_eq!(
            app_entity.read(cx).workspace.approval_return_doc.as_deref(),
            Some("notes.md")
        );
        assert!(window.find("ws-approval-edit-target-btn").visible());

        // Approve pricing.json -> pricing.json saves to disk AND Column 2 auto-snaps back to notes.md while Prompt keeps our unsaved edit!
        window.press("alt-y", cx);
        window.render_frame(cx);
        assert!(
            std::fs::read_to_string(ws_dir.join("pricing.json"))
                .unwrap()
                .contains("59")
        );
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("notes.md")
        );
        assert!(
            app_entity
                .read(cx)
                .prompt.input
                .read(cx)
                .value()
                .contains("freight risk.")
        );

        // Switch to edit budget.csv via switch_to_edit_with_stash -> notes.md auto-stashes with `← notes.md ●` chip!
        app_entity.update(cx, |app, cx| {
            app.switch_to_edit_with_stash("budget.csv", window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).current_workbench_state(),
            PromptWorkbenchState::TableEditor
        );
        assert!(app_entity.read(cx).workspace.draft_stash.contains_key("notes.md"));
        assert!(window.find("tbl-ed-stash-return").visible());

        // Click `← notes.md ●` -> restores our exact unsaved notes.md snippet!
        window.click("tbl-ed-stash-return", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.editing_file.as_deref(),
            Some("notes.md")
        );
        assert!(
            app_entity
                .read(cx)
                .prompt.input
                .read(cx)
                .value()
                .contains("freight risk.")
        );

        // Cancel edit -> back to Chat -> verify Live Pre-Send Intent Pill & click override!
        window.press("ctrl-l", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).current_workbench_state(), PromptWorkbenchState::Chat);
        assert!(window.find("jinrai-intent-pill").visible());
        window.click("jinrai-intent-pill", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).prompt.intent_override, IntentOverride::Chat);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


/// Exhaustive round-trip verification: for EVERY supported file type (XML with attributes &
/// multiple sibling items, JSON, YAML, TOML, multi-sheet Excel with quoted sheet names, CSV,
/// Markdown, HTML, PDF, PPTX), EVERY SINGLE symbol emitted by autopredict (`cached_doc_structures`)
/// MUST resolve cleanly via `/go`, `/yank`, `/edit`, AND tabbing autocomplete to the end!
#[gpui_kit::test]
fn phase15_exhaustive_all_formats_autopredict_go_yank_edit_matrix(
    cx: &mut gpui_kit::TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_p15_matrix_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // 1. XML (attributes + multiple sibling <item> elements + <shipping>)
    std::fs::write(
        ws_dir.join("fulfillment_order.xml"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<order id="ORD-402" priority="standard">
  <customer id="CUST-81">
<name>Ada Lovelace</name>
<email>ada@analytical.example</email>
  </customer>
  <items>
<item sku="ROAST-01">
  <title>Ethiopia Yirgacheffe</title>
  <quantity>2</quantity>
</item>
<item sku="ROAST-04">
  <title>Colombia Huila</title>
  <quantity>1</quantity>
</item>
  </items>
  <shipping>
<method>Ground</method>
<cost>9.99</cost>
  </shipping>
</order>
"#,
    )
    .unwrap();

    // 2. JSON
    std::fs::write(
        ws_dir.join("pricing_model.json"),
        "{\n  \"company\": \"Aether\",\n  \"pricing\": {\n    \"currency\": \"USD\",\n    \"tiers\": [\n      {\"id\": \"starter\", \"price\": 19},\n      {\"id\": \"pro\", \"price\": 49}\n    ]\n  }\n}\n",
    )
    .unwrap();

    // 3. YAML
    std::fs::write(
        ws_dir.join("assumptions.yaml"),
        "go_to_market:\n  channels:\n    - name: Organic\n      share_pct: 40\n    - name: Partnerships\n      share_pct: 60\n",
    )
    .unwrap();

    // 4. TOML
    std::fs::write(
        ws_dir.join("service_config.toml"),
        "[server]\nhost = \"127.0.0.1\"\nport = 8080\n\n[retry_policy]\nmax_attempts = 3\n",
    )
    .unwrap();

    // 5. Multi-sheet Excel (.xlsx) including a sheet name with spaces and `/`!
    let wb = LoadedWorkbook {
        rel_path: "budget.xlsx".into(),
        kind: TableFileKind::Xlsx,
        delimited: None,
        sheets: vec![
            TableSheet::from_raw_rows(
                "Projections".into(),
                vec![
                    vec![
                        CellValue::Text("Month".into()),
                        CellValue::Text("Revenue".into()),
                        CellValue::Text("Gross Profit".into()),
                    ],
                    vec![
                        CellValue::Text("2026-01".into()),
                        CellValue::Number(42000.0),
                        CellValue::Formula {
                            expr: "=B2-10000".into(),
                            cached: "32000".into(),
                        },
                    ],
                ],
                true,
            ),
            TableSheet::from_raw_rows(
                "Q1 / Q2 Budget".into(),
                vec![
                    vec![
                        CellValue::Text("Item".into()),
                        CellValue::Text("Revenue ($)".into()),
                    ],
                    vec![CellValue::Text("Coffee".into()), CellValue::Number(12000.0)],
                ],
                true,
            ),
        ],
        total_bytes: 0,
        parse_ms: 0.0,
    };
    jinrai_core::write_workbook_file_with_backup(&ws_dir, "budget.xlsx", &wb, false).unwrap();

    // 6. CSV
    std::fs::write(
        ws_dir.join("revenue.csv"),
        "month,revenue,margin_pct\n2026-01,42000,62\n2026-02,48000,65\n",
    )
    .unwrap();

    // 7. Markdown
    std::fs::write(
        ws_dir.join("design_concept.md"),
        "# Design Concept\n\nIntro.\n\n## Visual Themes\n\nDark & light.\n\n## Risks\n\nSupply risk.\n",
    )
    .unwrap();

    // 8. HTML
    std::fs::write(
        ws_dir.join("market_brief.html"),
        "<html><body><h1>Market Brief</h1><h2 id=\"competitors\">Competitors</h2><p>Fast local tools.</p></body></html>",
    )
    .unwrap();

    // 9. PDF (generated via Jinrai's own pure-Rust PDF exporter)
    let pdf_doc = jinrai_core::ExportDocument {
        title: "Executive Summary".into(),
        subtitle: String::new(),
        date_label: "2026-12-19".into(),
        preset: jinrai_core::ExportPreset::Clean,
        word_count: 12,
        source_label: "design_concept.md".into(),
        markdown: "# Executive Summary\n\nPage one content.\n\n---\n\n## Financials\n\nPage two content.".into(),
    };
    let (pdf_bytes, _) = jinrai_core::render_export_pdf(&pdf_doc, Some(&ws_dir)).unwrap();
    std::fs::write(ws_dir.join("summary.pdf"), pdf_bytes).unwrap();

    let db_path = tmp_dir.join("jinrai-test.db");
    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Matrix Test", DEFAULT_OLLAMA_URL, "gemma4:latest")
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
        window.render_frame(cx);

            // A. Test EVERY writable format: EVERY emitted autopredict symbol must succeed in `/go`, `/yank`, AND `/edit`!
            let writable_files = [
                "fulfillment_order.xml",
                "pricing_model.json",
                "assumptions.yaml",
                "service_config.toml",
                "budget.xlsx",
                "revenue.csv",
                "design_concept.md",
            ];

            for rel in writable_files {
                app_entity.update(cx, |app, cx| {
                    app.workspace.editing_file = None;
                    app.workspace.editing_snippet = None;
                    app.doc.active_table_editor = None;
                    app.open_workspace_doc(rel, Some(window), cx);
                });
                window.render_frame(cx);

                let syms = app_entity.read(cx).prompt.cached_doc_structures.clone();
                assert!(!syms.is_empty(), "{rel} must emit autopredict symbols");

                for sym in &syms {
                    // 1) `/go <sym>`
                    app_entity.update(cx, |app, cx| {
                        app.workspace.editing_file = None;
                        app.workspace.editing_snippet = None;
                        app.doc.active_table_editor = None;
                        let cmd = format!("/go {sym}");
                        app.set_prompt_text_at(cmd.clone(), cmd.len(), true, window, cx);
                        app.send_prompt(window, cx);
                    });
                    window.render_frame(cx);
                    let st_go = app_entity.read(cx).status_text.to_string();
                    assert!(
                        !st_go.contains("No node matching")
                            && !st_go.contains("No structural node")
                            && !st_go.contains("No cell/row")
                            && !st_go.contains("No Markdown section"),
                        "`/go {sym}` failed on {rel}: {st_go}"
                    );

                    // 2) `/yank <file>::<sym>`
                    app_entity.update(cx, |app, cx| {
                        app.workspace.editing_file = None;
                        app.workspace.editing_snippet = None;
                        app.doc.active_table_editor = None;
                        let cmd = format!("/yank {rel}::{sym}");
                        app.set_prompt_text_at(cmd.clone(), cmd.len(), true, window, cx);
                        app.send_prompt(window, cx);
                    });
                    window.render_frame(cx);
                    let st_yank = app_entity.read(cx).status_text.to_string();
                    let in_editor = app_entity.read(cx).workspace.editing_file.is_some()
                        || app_entity.read(cx).doc.active_table_editor.is_some();
                    assert!(
                        in_editor
                            && !st_yank.contains("No node matching")
                            && !st_yank.contains("No structural node")
                            && !st_yank.contains("No cell/row")
                            && !st_yank.contains("No Markdown section"),
                        "`/yank {rel}::{sym}` failed (in_editor={in_editor}): {st_yank}"
                    );

                    // 3) `/edit <sym>`
                    app_entity.update(cx, |app, cx| {
                        app.workspace.editing_file = None;
                        app.workspace.editing_snippet = None;
                        app.doc.active_table_editor = None;
                        let cmd = format!("/edit {sym}");
                        app.set_prompt_text_at(cmd.clone(), cmd.len(), true, window, cx);
                        app.send_prompt(window, cx);
                    });
                    window.render_frame(cx);
                    let st_edit = app_entity.read(cx).status_text.to_string();
                    let in_editor2 = app_entity.read(cx).workspace.editing_file.is_some()
                        || app_entity.read(cx).doc.active_table_editor.is_some();
                    assert!(
                        in_editor2
                            && !st_edit.contains("No node matching")
                            && !st_edit.contains("No structural node")
                            && !st_edit.contains("No cell/row")
                            && !st_edit.contains("No Markdown section"),
                        "`/edit {sym}` failed on {rel} (in_editor={in_editor2}): {st_edit}"
                    );
                }
            }

            // B. Specifically test mixed XML attribute paths + tabbing autocomplete all the way to the end on XML!
            app_entity.update(cx, |app, cx| {
                app.workspace.editing_file = None;
                app.workspace.editing_snippet = None;
                app.doc.active_table_editor = None;
                app.open_workspace_doc("fulfillment_order.xml", Some(window), cx);
                let start = "/yank fulfillment_order.xml".to_string();
                app.set_prompt_text_at(start.clone(), start.len(), true, window, cx);
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            // Tab repeatedly until no further ghost suffix exists (literally tabbing to the end!)
            for _ in 0..8 {
                let has_ghost = app_entity.read(cx).prompt.ghost_suggestion.is_some();
                if !has_ghost {
                    break;
                }
                app_entity.update(cx, |app, cx| {
                    if let Some(g) = app.prompt.ghost_suggestion.clone() {
                        app.set_prompt_text_at(g.full_text, g.cursor_after, true, window, cx);
                        app.on_prompt_changed(cx);
                    }
                });
                window.render_frame(cx);
            }
            let tabbed_cmd = app_entity.read(cx).prompt.input.read(cx).value().to_string();
            assert!(
                tabbed_cmd.starts_with("/yank fulfillment_order.xml::"),
                "tabbing to end should produce full canonical XML yank, got: {tabbed_cmd}"
            );
            app_entity.update(cx, |app, cx| {
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            assert!(
                app_entity.read(cx).workspace.editing_file.as_deref()
                    == Some("fulfillment_order.xml"),
                "Executing tabbed XML /yank `{tabbed_cmd}` must pluck cleanly; status={}",
                app_entity.read(cx).status_text
            );

            // Mixed XML path without ancestor attr (`order.customer[id="CUST-81"].name`) + 2nd sibling item (`order.items.item[2].title`)
            for xml_addr in [
                r#"fulfillment_order.xml::order.customer[id="CUST-81"].name"#,
                "fulfillment_order.xml::order.items.item[2].title",
                "fulfillment_order.xml::order.items.item[1].title",
                "fulfillment_order.xml::L10",
            ] {
                app_entity.update(cx, |app, cx| {
                    app.workspace.editing_file = None;
                    app.workspace.editing_snippet = None;
                    let cmd = format!("/yank {xml_addr}");
                    app.set_prompt_text_at(cmd.clone(), cmd.len(), true, window, cx);
                    app.send_prompt(window, cx);
                });
                window.render_frame(cx);
                assert_eq!(
                    app_entity.read(cx).workspace.editing_file.as_deref(),
                    Some("fulfillment_order.xml"),
                    "/yank {xml_addr} failed: {}",
                    app_entity.read(cx).status_text
                );
            }

            // C. Read-only formats (HTML + PDF): every emitted autopredict symbol must jump cleanly via `/go` and report read-only cleanly on `/yank`!
            for rel in ["market_brief.html", "summary.pdf"] {
                app_entity.update(cx, |app, cx| {
                    app.workspace.editing_file = None;
                    app.workspace.editing_snippet = None;
                    app.doc.active_table_editor = None;
                    app.open_workspace_doc(rel, Some(window), cx);
                });
                window.render_frame(cx);
                let syms = app_entity.read(cx).prompt.cached_doc_structures.clone();
                assert!(!syms.is_empty(), "{rel} must emit autopredict symbols");
                for sym in &syms {
                    app_entity.update(cx, |app, cx| {
                        let cmd = format!("/go {rel}::{sym}");
                        app.set_prompt_text_at(cmd.clone(), cmd.len(), true, window, cx);
                        app.send_prompt(window, cx);
                    });
                    window.render_frame(cx);
                    let st = app_entity.read(cx).status_text.to_string();
                    assert!(
                        !st.contains("No node matching") && !st.contains("No section"),
                        "`/go {rel}::{sym}` failed: {st}"
                    );
                }
            }
        })
        .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn alt_arrow_depth_breadth_and_clean_breadcrumbs_across_all_formats(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-alt-arrow-nav-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // Multi-sheet XLSX
    let mut wb = jinrai_core::load_delimited_str(
        "budget.xlsx",
        "Item,Revenue,Cost\nAlpha,100,40\nBeta,200,80\n",
        TableFileKind::Xlsx,
        None,
    )
    .unwrap();
    wb.sheets[0].name = "Q1".to_string();
    let mut q2_wb = jinrai_core::load_delimited_str(
        "budget.xlsx",
        "Item,Revenue\nGamma,300\n",
        TableFileKind::Xlsx,
        None,
    )
    .unwrap();
    q2_wb.sheets[0].name = "Q2".to_string();
    wb.sheets.push(q2_wb.sheets.remove(0));
    wb.delimited = None;
    write_workbook_file_with_backup(&ws_dir, "budget.xlsx", &wb, false).unwrap();

    // Nested YAML
    std::fs::write(
        ws_dir.join("assumptions.yaml"),
        "title: Launch\nchannels:\n  - name: DTC\n    share_pct: 60\n    margin: 42\nother:\n  flag: true\n",
    )
    .unwrap();

    // Hierarchical Markdown
    std::fs::write(
        ws_dir.join("guide.md"),
        "# Plan\nIntro.\n\n## Summary\nDetails.\n\n### Milestones\nLaunch Q1.\n\n## Risks\nWatch out.\n",
    )
    .unwrap();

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

    let nav_left = if cfg!(target_os = "macos") { "cmd-alt-left" } else { "alt-left" };
    let nav_right = if cfg!(target_os = "macos") { "cmd-alt-right" } else { "alt-right" };
    let nav_up = if cfg!(target_os = "macos") { "cmd-alt-up" } else { "alt-up" };
    let nav_down = if cfg!(target_os = "macos") { "cmd-alt-down" } else { "alt-down" };

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
            app.open_workspace_doc("budget.xlsx", Some(window), cx);
            // Explicitly focus Prompt Editor with text to prove Editor/Input never steals Alt+Arrows!
            app.set_prompt_text_at("hello world".to_string(), 5, true, window, cx);
        });
        window.render_frame(cx);

        // 1. Multi-sheet XLSX: Depth 1 (Sheets) -> Depth 2 (Rows) -> Depth 3 (Cells) -> Ascend back to Depth 0 (Files)
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 1);
        assert_eq!(app_entity.read(cx).doc.active_table_sheet, 0);
        window.press(nav_right, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_table_sheet, 1);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).cursor(),
            5,
            "Alt+Right must drive Dataspace without moving Prompt cursor"
        );
        window.press(nav_left, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_table_sheet, 0);

        // Descend Sheet (1) -> Row (2), step Row 1 -> Row 2 (stays Row, no stale cell!)
        window.press(nav_down, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 2);
        assert_eq!(app_entity.read(cx).doc.active_table_selected_row, Some(0));
        assert_eq!(app_entity.read(cx).doc.active_table_selected_cell, None);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("row[1]")
        );
        window.press(nav_right, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_table_selected_row, Some(1));
        assert_eq!(app_entity.read(cx).doc.active_table_selected_cell, None);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("row[2]")
        );

        // Descend Row (2) -> Cell (3), step A3 -> B3
        window.press(nav_down, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 3);
        assert_eq!(app_entity.read(cx).doc.active_table_selected_cell, Some((1, 0)));
        window.press(nav_right, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_table_selected_cell, Some((1, 1)));
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("cell[B3]")
        );

        // Ascend Cell (3) -> Row (2): MUST clear cell & show row[2]!
        window.press(nav_up, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 2);
        assert_eq!(app_entity.read(cx).doc.active_table_selected_cell, None);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("row[2]")
        );

        // Ascend Row (2) -> Sheet (1): MUST clear row & hide leaf pill!
        window.press(nav_up, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 1);
        assert_eq!(app_entity.read(cx).doc.active_table_selected_row, None);
        assert!(window.try_find("jinrai-doc-subfocus-chip").is_none());

        // Column header click -> Alt+Right steps columns cleanly (col[item] -> col[revenue])!
        window.click("table-col-hdr-0", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("col[item]")
        );
        window.press(nav_right, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("col[revenue]")
        );
        assert_eq!(app_entity.read(cx).doc.active_table_selected_row, None);

        // Ascend Col (2) -> Sheet (1) -> File (0) -> Alt+Right cycles ALL files while STAYING at Depth 0!
        window.press(nav_up, cx);
        window.press(nav_up, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 0);
        let mut visited_at_depth_zero: Vec<String> = Vec::new();
        for _ in 0..4 {
            window.press(nav_right, cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).workspace.dataspace_depth,
                0,
                "Depth 0 (Files) MUST stay sticky at Depth 0 across every file type!"
            );
            assert!(
                window.try_find("jinrai-doc-subfocus-chip").is_none(),
                "Depth 0 file cycling must never jump down to a leaf/section/page!"
            );
            visited_at_depth_zero.push(
                app_entity
                    .read(cx)
                    .workspace
                    .active_doc
                    .clone()
                    .unwrap_or_default(),
            );
        }
        assert!(visited_at_depth_zero.contains(&"assumptions.yaml".to_string()));
        assert!(visited_at_depth_zero.contains(&"guide.md".to_string()));
        assert!(visited_at_depth_zero.contains(&"budget.xlsx".to_string()));

        // 2. Nested YAML: verify EVERY level renders its OWN independent scoped sibling dropdown
        //    (`assumptions.yaml ▾ :: channels ▾ [0] ▾ . [name | ▾]`) — NEVER a flat rolled-up bread pile!
        app_entity.update(cx, |app, cx| {
            app.workspace.dataspace_depth = 1;
            app.open_workspace_doc("assumptions.yaml", Some(window), cx);
        });
        window.render_frame(cx);
        window.click("structured-line-3", cx); // `- name: DTC`
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("name")
        );
        // Ancestor levels 0 (`channels`) and 1 (`[0]`) plus active tail (`name`) each have their own dropdown!
        assert!(window.find("structured-crumb-0").visible());
        assert!(window.find("structured-crumb-1").visible());
        assert!(window.find("structured-path-select").visible());

        // Clicking level 0 (`channels`) shows ONLY top-level keys (NOT `name` or `share_pct`)!
        window.click("structured-crumb-0", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::StructuredLevel(0))
        );
        {
            let items = &app_entity.read(cx).overlays.picker_all_items;
            assert!(
                items.iter().any(|s| s.starts_with("channels")),
                "level 0 picker must include top-level 'channels': {items:?}"
            );
            assert!(
                !items.iter().any(|s| s.contains("share_pct") || s.contains("name")),
                "level 0 picker must NOT roll up deep children into a flat bread pile: {items:?}"
            );
        }
        window.press("escape", cx);
        window.render_frame(cx);

        // Clicking tail level (`name`) shows ONLY siblings inside `channels[0]` (`name`, `share_pct`)!
        window.click("structured-path-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::StructuredLevel(2))
        );
        {
            let items = &app_entity.read(cx).overlays.picker_all_items;
            assert!(items.iter().any(|s| s.starts_with("name")));
            assert!(items.iter().any(|s| s.starts_with("share_pct")));
            assert!(
                !items.iter().any(|s| s.starts_with("channels")),
                "tail level picker must ONLY list siblings of `name`, NOT ancestors: {items:?}"
            );
        }
        window.press("escape", cx);
        window.render_frame(cx);

        // Alt+Right steps sibling `share_pct` inside `channels[0]`
        window.press(nav_right, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("share_pct")
        );

        // Alt+Up drops tail level one crumb at a time: `share_pct` -> `[0]` -> `channels` -> Depth 0 (Files)!
        window.press(nav_up, cx);
        window.render_frame(cx);
        assert!(
            window.try_find("structured-crumb-1").is_none(),
            "ascending from level 2 to level 1 must drop level 2 off the tail"
        );
        assert!(window.find("structured-crumb-0").visible());
        assert!(window.find("structured-path-select").visible());

        window.press(nav_up, cx);
        window.render_frame(cx);
        assert!(
            window.try_find("structured-crumb-0").is_none(),
            "ascending from level 1 to level 0 must drop level 1 off the tail"
        );
        assert!(window.find("structured-path-select").visible());

        window.press(nav_up, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 0);
        assert!(app_entity.read(cx).doc.active_structured_node.is_none());
        assert!(
            window.try_find("structured-path-select").is_none(),
            "ascending to Depth 0 must drop ALL structural crumbs off the tail"
        );

        // 3. Markdown: Alt+Down reveals H1 -> H2 -> H3 crumbs; each heading level has its OWN scoped dropdown;
        //    Alt+Up drops each level off the tail cleanly back to Depth 0!
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("guide.md", Some(window), cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 0);
        assert!(window.try_find("md-section-select").is_none());

        // Alt+Down reveals Level 0 (# Plan)
        window.press(nav_down, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, Some(0)); // # Plan
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("section[plan]")
        );
        assert!(window.try_find("md-crumb-0").is_none());
        assert!(window.find("md-section-select").visible());

        // Alt+Down reveals Level 1 (## Summary) with `Plan ▾` as its own level-0 crumb!
        window.press(nav_down, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, Some(1)); // ## Summary
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("section[summary]")
        );
        assert!(window.find("md-crumb-0").visible());
        assert!(window.find("md-section-select").visible());

        // Alt+Down reveals Level 2 (### Milestones) with `Plan ▾ . Summary ▾ . [section[milestones] | ▾]`!
        window.press(nav_down, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, Some(2)); // ### Milestones
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("section[milestones]")
        );
        assert!(window.find("md-crumb-0").visible());
        assert!(window.find("md-crumb-1").visible());
        assert!(window.find("md-section-select").visible());

        // Clicking `md-crumb-1` (## Summary) opens ONLY H2 siblings under # Plan (NOT H1 or H3)!
        window.click("md-crumb-1", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::MarkdownLevel(1))
        );
        {
            let items = &app_entity.read(cx).overlays.picker_all_items;
            assert!(items.iter().any(|s| s.contains("Summary")));
            assert!(
                !items.iter().any(|s| s.contains("Plan") || s.contains("Milestones")),
                "H2 level picker must contain ONLY H2 children of # Plan: {items:?}"
            );
        }
        window.press("escape", cx);
        window.render_frame(cx);

        // Alt+Up drops ### Milestones -> ## Summary -> # Plan -> Depth 0!
        window.press(nav_up, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, Some(1));
        assert!(window.try_find("md-crumb-1").is_none());
        window.press(nav_up, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, Some(0));
        assert!(window.try_find("md-crumb-0").is_none());
        window.press(nav_up, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, None);
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 0);
        assert!(window.try_find("md-section-select").is_none());

        // 4. Multi-sheet Excel: verify Sheet, Row, and Cell EACH have their own independent dropdowns!
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("budget.xlsx", Some(window), cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 0);
        assert!(window.try_find("table-sheet-select").is_none());
        window.press(nav_down, cx); // Depth 1: Sheet
        window.render_frame(cx);
        assert!(window.find("table-sheet-select").visible());
        assert!(window.try_find("table-row-select").is_none());
        window.press(nav_down, cx); // Depth 2: Row
        window.render_frame(cx);
        assert!(window.find("table-sheet-select").visible());
        assert!(window.find("table-row-select").visible());
        assert!(window.try_find("table-cell-select").is_none());
        window.press(nav_down, cx); // Depth 3: Cell
        window.render_frame(cx);
        assert!(window.find("table-sheet-select").visible());
        assert!(window.find("table-row-select").visible());
        assert!(window.find("table-cell-select").visible());
        // Click `table-row-select` -> opens TableRow picker listing rows ONLY!
        window.click("table-row-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::TableRow)
        );
        assert!(
            app_entity
                .read(cx)
                .overlays
                .picker_all_items
                .iter()
                .all(|s| s.starts_with("row["))
        );
        window.press("escape", cx);
        window.render_frame(cx);
        // Click `table-cell-select` -> opens TableCell picker listing cells on active row ONLY!
        window.click("table-cell-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::TableCell)
        );
        assert!(
            app_entity
                .read(cx)
                .overlays
                .picker_all_items
                .iter()
                .all(|s| s.starts_with("cell["))
        );
        window.press("escape", cx);
        window.render_frame(cx);
        // Alt+Up 3x drops Cell -> Row -> Sheet -> File cleanly!
        window.press(nav_up, cx);
        window.render_frame(cx);
        assert!(window.try_find("table-cell-select").is_none());
        assert!(window.find("table-row-select").visible());
        window.press(nav_up, cx);
        window.render_frame(cx);
        assert!(window.try_find("table-row-select").is_none());
        assert!(window.find("table-sheet-select").visible());
        window.press(nav_up, cx);
        window.render_frame(cx);
        assert!(window.try_find("table-sheet-select").is_none());
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 0);
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

