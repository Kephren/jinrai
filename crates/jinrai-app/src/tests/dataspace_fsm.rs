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

        // Alt+Right selects top-level # Strategy; Alt+Down descends in true document order to
        // `strategy.para[1]` (Intro.), then Alt+Right steps sibling `## Risks` (`strategy.risks`)!
        window.press("alt-right", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, Some(0));
        window.press("alt-down", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(false).as_deref(),
            Some("strategy.para[1]")
        );
        window.press("alt-right", cx);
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
            "Review strategy.risks"
        );
        app_entity.update(cx, |app, cx| {
            let draft = "Compare".to_string();
            app.set_prompt_text_at(draft.clone(), draft.len(), true, window, cx);
        });
        window.press("alt-shift-.", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "Compare notes.md::strategy.risks"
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

        // Column header click -> Alt+Right steps columns cleanly (column[item] -> column[revenue])!
        window.click("table-col-hdr-0", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("column[item]")
        );
        window.press(nav_right, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("column[revenue]")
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
            Some("plan")
        );
        assert!(window.try_find("md-crumb-0").is_none());
        assert!(window.find("md-section-select").visible());

        // Alt+Down reveals Level 1 in true document order (`plan.para[1]` -> Alt+Right -> `plan.summary`)!
        window.press(nav_down, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("para[1]")
        );
        window.press(nav_right, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, Some(1)); // ## Summary
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("summary")
        );
        assert!(window.find("md-crumb-0").visible());
        assert!(window.find("md-section-select").visible());

        // Alt+Down reveals Level 2 (`plan.summary.para[1]` -> Alt+Right -> `plan.summary.milestones`)!
        window.press(nav_down, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("para[1]")
        );
        window.press(nav_right, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, Some(2)); // ### Milestones
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("milestones")
        );
        assert!(window.find("md-crumb-0").visible());
        assert!(window.find("md-crumb-1").visible());
        assert!(window.find("md-section-select").visible());

        // Clicking `md-crumb-1` (## Summary) opens ONLY siblings under # Plan (NOT # Plan or ### Milestones)!
        window.click("md-crumb-1", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::MarkdownLevel(1))
        );
        {
            let items = &app_entity.read(cx).overlays.picker_all_items;
            assert!(items.iter().any(|s| s.contains("Summary")));
            assert!(items.iter().any(|s| s.contains("Risks")));
            assert!(
                !items.iter().any(|s| s.contains("Plan") || s.contains("Milestones")),
                "Level-1 picker must contain ONLY direct children of # Plan: {items:?}"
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

        // 4. Multi-sheet Excel: verify Sheet, unified Columns+Rows Depth-2 dropdown, symmetric
        //    Column-down & Row-across Depth-3 cell drilling, 1-based `col[1]`/`col[2]` yank/go,
        //    and clear 1-based hint + autocomplete filtering for `col[0]`!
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
        window.press(nav_down, cx); // Depth 2: Row (default axis)
        window.render_frame(cx);
        assert!(window.find("table-sheet-select").visible());
        assert!(window.find("table-row-select").visible());
        assert!(window.try_find("table-cell-select").is_none());
        window.press(nav_down, cx); // Depth 3: Cell (Row-anchored)
        window.render_frame(cx);
        assert!(window.find("table-sheet-select").visible());
        assert!(window.find("table-row-select").visible());
        assert!(window.find("table-cell-select").visible());

        // Click `table-row-select` -> opens unified TableAxis picker containing BOTH Columns AND Rows!
        window.click("table-row-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::TableAxis)
        );
        {
            let items = &app_entity.read(cx).overlays.picker_all_items;
            assert!(
                items.iter().any(|s| s.starts_with("column[item]")),
                "Depth-2 TableAxis picker must include columns as peers: {items:?}"
            );
            assert!(
                items.iter().any(|s| s.starts_with("column[revenue]")),
                "Depth-2 TableAxis picker must include column[revenue]: {items:?}"
            );
            assert!(
                items.iter().any(|s| s.starts_with("row[1]")),
                "Depth-2 TableAxis picker must include rows as peers: {items:?}"
            );
        }
        // Pick `column[revenue]` from the unified Depth-2 picker while at Depth 3 ->
        // flips cleanly to Column-anchored Depth 3 (`Q1 ▾ . column[revenue] ▾ . [cell[B2] | ▾]`)!
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input.update(cx, |inp, cx| {
                inp.set_value("column[revenue]", window, cx);
            });
            app.recompute_picker_matches(cx);
        });
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).doc.active_table_axis_is_col);
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 3);
        assert_eq!(app_entity.read(cx).doc.active_table_selected_cell, Some((0, 1)));
        assert!(window.find("table-col-select").visible());
        assert!(window.find("table-cell-select").visible());
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("cell[B2]")
        );

        // Symmetric Column-anchored Depth 3: Alt+Right steps DOWN column B (`B2` -> `B3`)!
        window.press(nav_right, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_table_selected_cell, Some((1, 1)));
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("cell[B3]")
        );

        // Click `table-cell-select` -> lists cells DOWN column B (`B2`, `B3`)!
        window.click("table-cell-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::TableCell)
        );
        {
            let items = &app_entity.read(cx).overlays.picker_all_items;
            assert!(
                items.iter().any(|s| s.starts_with("cell[B2]"))
                    && items.iter().any(|s| s.starts_with("cell[B3]")),
                "Column-anchored TableCell picker must list cells down column B: {items:?}"
            );
            assert!(
                !items.iter().any(|s| s.starts_with("cell[A")),
                "Column-anchored TableCell picker must NOT mix column A cells: {items:?}"
            );
        }
        window.press("escape", cx);
        window.render_frame(cx);

        // Alt+Up from Column-anchored Cell drops Cell and keeps `column[revenue]` at Depth 2!
        window.press(nav_up, cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 2);
        assert!(app_entity.read(cx).doc.active_table_axis_is_col);
        assert!(window.try_find("table-cell-select").is_none());
        assert!(window.find("table-col-select").visible());
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("column[revenue]")
        );
        // Alt+Up 2x more drops Col -> Sheet -> File cleanly!
        window.press(nav_up, cx);
        window.render_frame(cx);
        assert!(window.try_find("table-col-select").is_none());
        assert!(window.find("table-sheet-select").visible());
        window.press(nav_up, cx);
        window.render_frame(cx);
        assert!(window.try_find("table-sheet-select").is_none());
        assert_eq!(app_entity.read(cx).workspace.dataspace_depth, 0);

        // 5. 1-based numeric indexing works (`/yank budget.xlsx::Q1.column[2]` -> Revenue column),
        //    while `column[0]` gives a clear 1-based hint and never pollutes history autocomplete!
        app_entity.update(cx, |app, cx| {
            let cmd = "/yank budget.xlsx::Q1.column[0]".to_string();
            app.set_prompt_text_at(cmd.clone(), cmd.len(), true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).workspace.editing_file.is_none(),
            "column[0] must be rejected cleanly"
        );
        assert!(
            app_entity
                .read(cx)
                .status_text
                .contains("1-based"),
            "column[0] must explain 1-based column indexing, got: {}",
            app_entity.read(cx).status_text
        );
        // Typing `/yank budget.xlsx::Q1.column[` must NOT ghost-suggest the failed `column[0]` from history!
        app_entity.update(cx, |app, cx| {
            let partial = "/yank budget.xlsx::Q1.column[".to_string();
            app.set_prompt_text_at(partial.clone(), partial.len(), true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        if let Some(g) = app_entity.read(cx).prompt.ghost_suggestion.as_ref() {
            assert!(
                !g.full_text.contains("column[0]"),
                "history autocomplete must not recycle invalid column[0]: {g:?}"
            );
        }
        // `/yank budget.xlsx::Q1.column[2]` yanks column 2 (Revenue) cleanly!
        app_entity.update(cx, |app, cx| {
            let cmd = "/yank budget.xlsx::Q1.column[2]".to_string();
            app.set_prompt_text_at(cmd.clone(), cmd.len(), true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.editing_file.as_deref(),
            Some("budget.xlsx")
        );
        assert!(app_entity.read(cx).doc.active_table_axis_is_col);
        assert!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .value()
                .contains("100")
                && app_entity
                    .read(cx)
                    .prompt
                    .input
                    .read(cx)
                    .value()
                    .contains("200"),
            "column[2] must yank Revenue values (100, 200)"
        );

        // 6. Keyboard-First Navigation: Alt+/ opens the active breadcrumb dropdown at every depth,
        //    Ctrl+Tab / F6 jumps regions out of Prompt (keeping plain Tab in Prompt!),
        //    Tab / Shift+Tab walks single-stop breadcrumb crumbs & switches, Space activates, Esc -> Prompt!
        app_entity.update(cx, |app, cx| {
            app.cancel_edit_ws_file(window, cx);
            app.set_prompt_text_at("hello".to_string(), 5, true, window, cx);
            app.workspace.dataspace_depth = 1;
            app.doc.active_table_selected_col = None;
            app.doc.active_table_selected_row = None;
            app.doc.active_table_selected_cell = None;
            app.doc.active_table_axis_is_col = false;
            app.open_workspace_doc("budget.xlsx", Some(window), cx);
        });
        window.render_frame(cx);

        let open_crumb = if cfg!(target_os = "macos") {
            "cmd-alt-/"
        } else {
            "alt-/"
        };
        // Depth 1 (Sheet): Alt+/ opens TableSheet
        window.press(open_crumb, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::TableSheet)
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // Depth 2 (Row/Col): Alt+Down then Alt+/ opens unified TableAxis
        window.press(nav_down, cx);
        window.render_frame(cx);
        window.press(open_crumb, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::TableAxis)
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // Depth 3 (Cell): Alt+Down then Alt+/ opens TableCell
        window.press(nav_down, cx);
        window.render_frame(cx);
        window.press(open_crumb, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::TableCell)
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // Prompt focus invariant: plain Tab while in Prompt MUST NOT jump into UI chrome!
        assert!(app_entity.read(cx).overlays.kbd_focus.is_none());
        window.press("tab", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).overlays.kbd_focus.is_none(),
            "Plain Tab inside Prompt must stay in Prompt for autocomplete/indent"
        );

        // Ctrl+Tab jumps out of Prompt -> TopBar; Ctrl+Tab again -> DocBar (first stop: DocInsertPathBtn)!
        window.press("ctrl-tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.kbd_focus,
            Some(KbdFocusTarget::ToggleSidebarBtn)
        );
        window.press("ctrl-tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.kbd_focus,
            Some(KbdFocusTarget::DocInsertPathBtn)
        );

        // Tab steps single-stop across EVERY active breadcrumb crumb:
        // DocInsertPathBtn -> WorkspaceDoc -> TableSheet -> TableAxis -> TableCell!
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.kbd_focus,
            Some(KbdFocusTarget::DocCrumb(PickerKind::WorkspaceDoc))
        );
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.kbd_focus,
            Some(KbdFocusTarget::DocCrumb(PickerKind::TableSheet))
        );
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.kbd_focus,
            Some(KbdFocusTarget::DocCrumb(PickerKind::TableAxis))
        );
        // Pressing Space on the focused breadcrumb opens its scoped dropdown without typing into Prompt!
        let prompt_before_space = app_entity.read(cx).prompt.input.read(cx).value().to_string();
        window.press("space", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::TableAxis)
        );
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            prompt_before_space.as_str(),
            "Space on a focused breadcrumb must NOT insert a space into Prompt!"
        );
        // Esc closes dropdown AND restores keyboard focus right back to that breadcrumb crumb!
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.active_picker.is_none());
        assert_eq!(
            app_entity.read(cx).overlays.kbd_focus,
            Some(KbdFocusTarget::DocCrumb(PickerKind::TableAxis))
        );

        // F6 hops to PromptBar -> Space toggles Markdown switch without mutating Prompt!
        window.press("f6", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.kbd_focus,
            Some(KbdFocusTarget::ToggleMarkdownBtn)
        );
        let md_before = app_entity.read(cx).results.markdown_formatted;
        window.press("space", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).results.markdown_formatted, !md_before);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            prompt_before_space.as_str()
        );
        // Restore markdown toggle and press Esc -> returns cleanly to Prompt!
        window.press("space", cx);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).overlays.kbd_focus.is_none());
        assert!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window),
            "Esc from chrome focus must return native focus directly to Prompt"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn linkify_workspace_doc_refs_preserves_code_links_and_urls() {
    let ws_files = vec![
        WorkspaceFileEntry {
            rel: "budget.xlsx".into(),
            size_bytes: 120,
            est_tokens: 30,
        },
        WorkspaceFileEntry {
            rel: "assumptions.yaml".into(),
            size_bytes: 80,
            est_tokens: 20,
        },
        WorkspaceFileEntry {
            rel: "chapters/01.md".into(),
            size_bytes: 64,
            est_tokens: 16,
        },
    ];

    let sample = concat!(
        "See assumptions.yaml and `budget.xlsx::Q1.column[revenue]` or `@chapters/01.md`.\n",
        "Compare [A] with assumptions.yaml and [site](https://example.com/assumptions.yaml).\n",
        "External https://example.com/budget.xlsx and unknown.yaml stay plain.\n",
        "```yaml\n",
        "source: assumptions.yaml\n",
        "```\n",
    );
    let out = linkify_workspace_doc_refs(sample, &ws_files);

    assert!(
        out.contains("[`assumptions.yaml`](jinrai://open-doc/assumptions.yaml)"),
        "bare workspace filename should be linkified: {out}"
    );
    let expected_enc = jinrai_core::encode_guide_uri_component("budget.xlsx::Q1.column[revenue]");
    assert!(
        out.contains(&format!(
            "[`budget.xlsx::Q1.column[revenue]`](jinrai://open-doc/{expected_enc})"
        )),
        "backticked canonical address should be linkified: {out}"
    );
    assert!(
        out.contains(&format!(
            "[`chapters/01.md`](jinrai://open-doc/{})",
            jinrai_core::encode_guide_uri_component("chapters/01.md")
        )),
        "backticked @-prefixed rel path should be linkified: {out}"
    );
    assert!(
        out.contains("Compare [A] with [`assumptions.yaml`](jinrai://open-doc/assumptions.yaml) and [site](https://example.com/assumptions.yaml)."),
        "bracketed prose before filename must not swallow linkification, while existing Markdown links stay untouched: {out}"
    );
    assert!(
        out.contains("External https://example.com/budget.xlsx and unknown.yaml stay plain."),
        "URLs and unknown filenames must stay untouched: {out}"
    );
    assert!(
        out.contains("```yaml\nsource: assumptions.yaml\n```"),
        "fenced code blocks must stay untouched: {out}"
    );
}

#[gpui_kit::test]
fn option4_discussed_doc_momentum_and_results_links(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-option4-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // Seed an Excel workbook and a YAML file
    let mut wb = jinrai_core::load_delimited_str(
        "budget.xlsx",
        "Month,Revenue\nJan,100\nFeb,150\n",
        TableFileKind::Xlsx,
        None,
    )
    .unwrap();
    wb.sheets[0].name = "Q1".to_string();
    wb.delimited = None;
    write_workbook_file_with_backup(&ws_dir, "budget.xlsx", &wb, false).unwrap();
    std::fs::write(
        ws_dir.join("assumptions.yaml"),
        "milestones:\n  q1:\n    initial_skus: 12\n    target_margin: 0.42\n",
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

    let send_key = if cfg!(target_os = "macos") {
        "cmd-enter"
    } else {
        "ctrl-enter"
    };

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
            app.layout.doc_col_open = false;
            app.workspace.active_doc = None;
            // Point LLM endpoint to an unreachable localhost port with a dummy model so send proceeds cleanly
            app.llm.api_base = "http://127.0.0.1:1".into();
            app.llm.selected_model = "test-model".into();
            cx.notify();
        });
        window.render_frame(cx);

        // 1. Empty/closed Doc panel auto-opens on first prompt mentioning `budget.xlsx::Q1.column[revenue]`!
        app_entity.update(cx, |app, cx| {
            let p = "Explain the trend in budget.xlsx::Q1.column[revenue]".to_string();
            app.set_prompt_text_at(p.clone(), p.len(), true, window, cx);
        });
        window.press(send_key, cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.stop_generation(cx);
            app.llm.busy = false;
        });
        window.render_frame(cx);

        assert!(
            app_entity.read(cx).layout.doc_col_open,
            "First prompt mentioning a workspace doc must auto-open closed Doc panel"
        );
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("budget.xlsx")
        );
        assert!(
            app_entity.read(cx).doc.active_table_axis_is_col,
            "Auto-open must navigate straight to the addressed column"
        );
        assert!(window.try_find("doc-discussed-back-btn").is_none());

        // Verify Results markdown linkified the workspace reference into `jinrai://open-doc/`
        let transcript = app_entity.read(cx).build_transcript_markdown();
        assert!(
            transcript.contains("jinrai://open-doc/"),
            "Transcript markdown must linkify workspace doc references: {transcript}"
        );

        // 2. Mentioning a DIFFERENT doc (even by natural stem `"assumptions"` or `assumptions.yaml::...`)
        //    immediately switches Column 2 to it AND places `[↩ budget.xlsx] |` to the LEFT of breadcrumbs!
        app_entity.update(cx, |app, cx| {
            let p = "Compare with assumptions.yaml::milestones.q1.initial_skus".to_string();
            app.set_prompt_text_at(p.clone(), p.len(), true, window, cx);
        });
        window.press(send_key, cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.stop_generation(cx);
            app.llm.busy = false;
        });
        window.render_frame(cx);

        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("assumptions.yaml"),
            "Prompt mentioning another doc must immediately show it in Column 2"
        );
        assert!(
            app_entity.read(cx).doc.active_table.is_none()
                && app_entity.read(cx).doc.active_structured.is_some(),
            "Column 2 must actually render the structured YAML doc, not stale table state"
        );
        let back_b = window.find("doc-discussed-back-btn").bounds();
        let div_b = window.find("doc-discussed-divider").bounds();
        let icon_b = window.find("jinrai-doc-breadcrumb-icon").bounds();
        let crumb_b = window.find("ws-doc-select").bounds();
        assert!(
            back_b.right() <= div_b.left() + px(2.0) && div_b.right() <= icon_b.left() + px(2.0)
                && icon_b.right() <= crumb_b.left() + px(4.0),
            "Backlink chip ({back_b:?}) and divider ({div_b:?}) must sit strictly to the LEFT of breadcrumbs ({icon_b:?}, {crumb_b:?})"
        );

        // Pressing `Alt+B` (`⌘⌥B` on macOS) returns straight back to `budget.xlsx`!
        let back_key = if cfg!(target_os = "macos") {
            "cmd-alt-b"
        } else {
            "alt-b"
        };
        window.press(back_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("budget.xlsx"),
            "Alt+B shortcut must return straight back to previous document"
        );
        assert!(window.try_find("doc-discussed-back-btn").is_none());

        // 3. Natural-language stem mention ("assumptions") also switches & clicking backlink returns!
        app_entity.update(cx, |app, cx| {
            let p = "What do our assumptions say about initial_skus?".to_string();
            app.set_prompt_text_at(p.clone(), p.len(), true, window, cx);
        });
        window.press(send_key, cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.stop_generation(cx);
            app.llm.busy = false;
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("assumptions.yaml")
        );
        assert!(window.find("doc-discussed-back-btn").visible());
        window.click("doc-discussed-back-btn", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("budget.xlsx")
        );
        assert!(window.try_find("doc-discussed-back-btn").is_none());

        // 4. LLM reply focusing on another doc (even with Doc panel closed & window=None!) opens & displays it!
        app_entity.update(cx, |app, cx| {
            app.layout.doc_col_open = false;
            let reply = "Based on `assumptions.yaml::milestones.q1.target_margin`, the target margin is 42%.";
            let detected = app.detect_llm_discussed_workspace_target(reply);
            assert_eq!(
                detected,
                Some((
                    "assumptions.yaml".to_string(),
                    "assumptions.yaml::milestones.q1.target_margin".to_string()
                ))
            );
            let (rel, target) = detected.unwrap();
            app.focus_discussed_workspace_doc(&rel, &target, None, cx);
        });
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).layout.doc_col_open,
            "LLM reply focusing on a doc must open Column 2 if it was closed"
        );
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("assumptions.yaml")
        );
        assert!(app_entity.read(cx).doc.active_table.is_none());
        assert!(app_entity.read(cx).doc.active_structured.is_some());
        assert!(window.find("doc-discussed-back-btn").visible());

        // 5. YOLO write to `assumptions.yaml` while `budget.xlsx` table is open MUST clear stale table
        //    and display `assumptions.yaml` with `[↩ budget.xlsx]`!
        window.press(back_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("budget.xlsx")
        );
        assert!(app_entity.read(cx).doc.active_table.is_some());
        app_entity.update(cx, |app, cx| {
            app.workspace.mode = WorkspaceMode::Yolo;
            app.propose_or_apply_ws_writes(
                vec![ProposedFileWrite {
                    rel_path: "assumptions.yaml".into(),
                    new_content: "milestones:\n  q1:\n    initial_skus: 15\n    target_margin: 0.45\n".into(),
                }],
                cx,
            );
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("assumptions.yaml")
        );
        assert!(
            app_entity.read(cx).doc.active_table.is_none()
                && app_entity.read(cx).doc.active_structured.is_some(),
            "YOLO write to YAML while table was open must clear stale table and show YAML in Column 2"
        );
        assert!(window.find("doc-discussed-back-btn").visible());

        // 6. Safety guard: active editing MUST block auto-switching!
        app_entity.update(cx, |app, cx| {
            app.workspace.editing_file = Some("assumptions.yaml".into());
            let p = "Check budget.xlsx::Q1.column[revenue]".to_string();
            app.set_prompt_text_at(p.clone(), p.len(), true, window, cx);
            app.send_prompt_from_text(p, false, window, cx);
            app.stop_generation(cx);
            app.llm.busy = false;
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("assumptions.yaml"),
            "Active file editing must never be interrupted by auto-switch"
        );
        app_entity.update(cx, |app, _| {
            app.workspace.editing_file = None;
        });

        // 7. Clicking a `jinrai://open-doc/...` link in Results opens & jumps straight to target!
        let url = format!(
            "jinrai://open-doc/{}",
            jinrai_core::encode_guide_uri_component("budget.xlsx::Q1.column[revenue]")
        );
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click_with_event(&url, 1, false, None, window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).workspace.active_doc.as_deref(),
            Some("budget.xlsx")
        );
        assert!(app_entity.read(cx).doc.active_table_axis_is_col);
        assert_eq!(
            app_entity.read(cx).workspace.discussed_doc_return.as_deref(),
            Some("assumptions.yaml")
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase_1_2_global_search_scope_tabs_tab_cycling_and_exact_title_ranking(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-test-p12-gsearch-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    std::fs::write(
        ws_dir.join("budget.md"),
        "# Budget\n\nAnnual overview notes.\n",
    )
    .unwrap();
    std::fs::write(
        ws_dir.join("notes.md"),
        "# General Notes\n\nMentioning budget once in passing inside notes.\n",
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

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
            let _ = app.store.sync_workspace_index(&ws_dir);
            app.open_global_search(window, cx);
            app.results.global_search_input.update(cx, |inp, cx| {
                inp.set_value("budget", window, cx);
            });
            app.recompute_global_search(cx);
        });
        window.render_frame(cx);

        // Scope tab strip visible and exact filename `budget.md` ranks above `notes.md`
        assert!(window.find("gsearch-scope-tabs").visible());
        assert!(window.find("gsearch-scope-workspace").visible());
        assert_eq!(
            app_entity.read(cx).results.global_search_scope,
            GlobalSearchScope::All
        );
        let ws_hits = &app_entity.read(cx).results.global_search_ws_hits;
        assert!(
            ws_hits.len() >= 2 && ws_hits[0].rel_path == "budget.md",
            "Exact filename match `budget.md` should rank #1, got: {ws_hits:?}"
        );

        // Real Tab key cycles scope tabs (All -> Guides -> Workspace) without leaking into Prompt
        let prompt_before = app_entity.read(cx).prompt.input.read(cx).value().to_string();
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).results.global_search_scope,
            GlobalSearchScope::Guides
        );
        assert!(app_entity.read(cx).results.global_search_ws_hits.is_empty());

        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).results.global_search_scope,
            GlobalSearchScope::Workspace
        );
        assert!(!app_entity.read(cx).results.global_search_ws_hits.is_empty());
        assert!(app_entity.read(cx).results.global_search_guide_hits.is_empty());

        // Real Shift+Tab steps backward cleanly (Workspace -> Guides)
        window.press("shift-tab", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).results.global_search_scope,
            GlobalSearchScope::Guides
        );

        // Negative invariant: Tab inside Global Search never mutated Prompt text
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().to_string(),
            prompt_before
        );

        // Clicking `All` scope chip restores all scopes
        window.click("gsearch-scope-all", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).results.global_search_scope,
            GlobalSearchScope::All
        );
        assert!(!app_entity.read(cx).results.global_search_ws_hits.is_empty());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase_1_2_typed_command_signature_strip_live_completions_and_validated_llm_actions(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-test-p12-cmdide-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    std::fs::write(
        ws_dir.join("sales.csv"),
        "Region,Revenue,Cost\nUS,1200,400\nEU,900,300\n",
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

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
            app.open_workspace_doc("sales.csv", Some(window), cx);
            // 1. Typing `/export ` computes live typed signature metadata with ZERO Prompt height
            //    shift, and Ctrl+Space stays strictly autocomplete/spell (never legacy slash popup);
            //    arming `/export` via unified command header exposes live format dropdown (`pdf`, `docx`)!
            let h_before = app.effective_prompt_panel_height();
            app.set_prompt_text_at("/export ".into(), 8, true, window, cx);
            app.on_prompt_changed(cx);
            assert_eq!(
                app.effective_prompt_panel_height(),
                h_before,
                "Typing a /command must NEVER resize the Prompt panel"
            );
            let sig = app
                .prompt
                .active_signature_help
                .as_ref()
                .expect("signature help active for /export");
            assert_eq!(sig.cmd, "/export");
            assert!(sig.completions.iter().any(|c| c.label == "pdf"));
            assert!(sig.completions.iter().any(|c| c.label == "docx"));
            app.open_floating_completions(window, cx);
            assert!(!app.prompt.predictive_popup_open);
            app.set_prompt_text_at(String::new(), 0, true, window, cx);
            app.arm_command_in_action_row("/export", true, window, cx);
            app.open_armed_action_dropdown(0, "", window, cx);
        });
        window.render_frame(cx);
        assert!(
            !app_entity.read(cx).prompt.predictive_popup_open,
            "Ctrl+Space on `/export ` must NEVER open legacy predictive popup"
        );
        assert!(window.find("jinrai-armed-function-bar").visible());
        {
            let act = app_entity
                .read(cx)
                .prompt
                .armed_action
                .as_ref()
                .expect("/export must be armed in docked command header");
            assert_eq!(act.cmd, "/export");
            assert!(act.dropdown_open, "Parameter dropdown must be open for /export");
            assert!(act.dropdown_items.iter().any(|v| v == "pdf"));
            assert!(act.dropdown_items.iter().any(|v| v == "docx"));
        }

        // 2. Picking `docx` from the unified command header dropdown populates slot 0 cleanly
        let docx_idx = app_entity
            .read(cx)
            .prompt
            .armed_action
            .as_ref()
            .and_then(|a| a.dropdown_items.iter().position(|v| v == "docx"))
            .expect("docx option in /export dropdown");
        app_entity.update(cx, |app, cx| {
            app.commit_armed_action_dropdown(Some(docx_idx), window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .prompt
                .armed_action
                .as_ref()
                .and_then(|a| a.params.first())
                .and_then(|p| p.value.as_deref()),
            Some("docx")
        );

        // 3. Arming `/chart` with `bar` selected resolves live CSV columns (`region`, `revenue`, `cost`)
        //    in the X-axis parameter dropdown!
        app_entity.update(cx, |app, cx| {
            app.prompt.armed_action = None;
            app.arm_command_in_action_row("/chart", true, window, cx);
            if let Some(ref mut act) = app.prompt.armed_action {
                act.params[0].value = Some("bar".to_string());
            }
            app.open_armed_action_dropdown(1, "", window, cx);
        });
        window.render_frame(cx);
        assert!(!app_entity.read(cx).prompt.predictive_popup_open);
        {
            let app = app_entity.read(cx);
            let act = app.prompt.armed_action.as_ref().expect("/chart must be armed");
            assert_eq!(act.cmd, "/chart");
            assert_eq!(act.params[0].value.as_deref(), Some("bar"));
            assert_eq!(act.focused_slot, Some(1));
            assert!(act.dropdown_open);
            let labels = &act.dropdown_items;
            assert!(
                labels.iter().any(|l| l.eq_ignore_ascii_case("region"))
                    && labels.iter().any(|l| l.eq_ignore_ascii_case("revenue")),
                "Expected live CSV columns in /chart dropdown, got: {labels:?}"
            );
        }
        app_entity.update(cx, |app, _| {
            app.prompt.armed_action = None;
        });
        window.render_frame(cx);

        // 4. Rust-validated LLM `jinrai-action` block:
        //    - `/filter region=US` auto-executes safely
        //    - `/export html` queues in `jinrai-llm-actions-bar` (never silently writes files!)
        //    - `/create-image hack` is strictly rejected
        let llm_reply =
            "Here you go:\n```jinrai-action\n/filter region=US\n/export html\n/create-image hack\n```\n";
        app_entity.update(cx, |app, cx| {
            app.apply_validated_llm_actions_from_reply(llm_reply, Some(window), cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.table_filter_query, "region=US");
        assert!(window.find("jinrai-llm-actions-bar").visible());
        assert_eq!(app_entity.read(cx).results.pending_llm_actions.len(), 1);
        assert_eq!(
            app_entity.read(cx).results.pending_llm_actions[0].command_line,
            "/export html"
        );
        // Dismiss button clears pending action bar cleanly
        window.click("llm-actions-dismiss-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).results.pending_llm_actions.is_empty());

        // 5. Full parity in the floating `Alt+I` AI / Prompt Popover (`ai_drawer`):
        //    Typed command signature help, clickable quick chips, live Ctrl+Space CSV column
        //    completions, and auto-triggered `file::` Dataspace completions + Esc isolation!
        app_entity.update(cx, |app, cx| {
            app.ai_drawer.open = true;
            app.ai_drawer.input.update(cx, |inp, cx| {
                inp.set_value("/export ", window, cx);
                inp.set_selections(vec![(8..8, false)], cx);
                inp.focus(window, cx);
            });
            app.on_ai_drawer_changed(cx);
        });
        window.render_frame(cx);
        assert!(window.find("ai-drawer-cmd-sig-bar").visible());
        assert!(window.find("ai-drawer-sig-chip-0").visible());
        window.click("ai-drawer-sig-chip-0", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .ai_drawer
                .input
                .read(cx)
                .value()
                .starts_with("/export docx"),
            "Clicking quick chip in AI Drawer must insert `/export docx`"
        );

        // Live Dataspace `sales.csv::` completions auto-open inside AI Drawer with full-word `column[...]`
        app_entity.update(cx, |app, cx| {
            let v = "Summarize sales.csv::";
            app.ai_drawer.input.update(cx, |inp, cx| {
                inp.set_value(v, window, cx);
                inp.set_selections(vec![(v.len()..v.len(), false)], cx);
                inp.focus(window, cx);
            });
            app.on_ai_drawer_changed(cx);
        });
        window.render_frame(cx);
        assert!(window.find("ai-drawer-completions-menu").visible());
        {
            let labels: Vec<String> = app_entity
                .read(cx)
                .ai_drawer
                .completion_items
                .iter()
                .map(|i| i.label.clone())
                .collect();
            assert!(
                labels.iter().any(|l| l.contains("column[revenue]") || l.contains("row[1]")),
                "AI Drawer `file::` completions must expose full-word Dataspace paths: {labels:?}"
            );
        }
        // First Esc dismisses the completion list WITHOUT closing the AI Drawer!
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).ai_drawer.open,
            "First Esc in AI Drawer must close completions only, keeping AI Drawer open"
        );
        assert!(!app_entity.read(cx).ai_drawer.completion_open);

        // Ctrl+Space inside `/chart bar ` in AI Drawer surfaces live CSV columns & Enter accepts cleanly!
        app_entity.update(cx, |app, cx| {
            let v = "/chart bar ";
            app.ai_drawer.input.update(cx, |inp, cx| {
                inp.set_value(v, window, cx);
                inp.set_selections(vec![(v.len()..v.len(), false)], cx);
                inp.focus(window, cx);
            });
            app.on_ai_drawer_changed(cx);
            app.open_ai_drawer_completions(window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("ai-drawer-completions-menu").visible());
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).ai_drawer.open,
            "Enter with AI Drawer completions open must accept the completion, not prematurely close/submit"
        );
        let drawer_after_enter = app_entity.read(cx).ai_drawer.input.read(cx).value().to_string();
        assert!(
            drawer_after_enter.starts_with("/chart bar ") && drawer_after_enter.len() > "/chart bar ".len(),
            "Enter must insert selected CSV column into AI Drawer input, got: {drawer_after_enter:?}"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase_1_2_dataspace_v2_para_sent_navigation_breadcrumbs_and_range_yank_splice(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-test-p12-dataspace-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    let story_path = ws_dir.join("story.md");
    std::fs::write(
        &story_path,
        "# Opening\n\nFirst sentence here. Second sentence follows!\n\nSecond paragraph stands alone.\n\n# Ending\n\nClosing line.\n",
    )
    .unwrap();
    let csv_path = ws_dir.join("budget.csv");
    std::fs::write(
        &csv_path,
        "Item,Q1,Q2\nAlpha,10,20\nBeta,30,40\nGamma,50,60\n",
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

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
            app.open_workspace_doc("story.md", Some(window), cx);
            app.workspace.dataspace_depth = 0;
            app.doc.active_md_section = None;
            app.doc.active_md_para = None;
            app.doc.active_md_sent = None;
            app.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        });
        window.render_frame(cx);

        let down_key = if cfg!(target_os = "macos") { "cmd-alt-down" } else { "alt-down" };
        let up_key = if cfg!(target_os = "macos") { "cmd-alt-up" } else { "alt-up" };
        let right_key = if cfg!(target_os = "macos") { "cmd-alt-right" } else { "alt-right" };
        let slash_key = if cfg!(target_os = "macos") { "cmd-alt-/" } else { "alt-/" };

        // Depth 0 -> Alt+Down -> opening
        window.press(down_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("story.md::opening")
        );

        // Alt+Down -> opening.para[1]
        window.press(down_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("story.md::opening.para[1]")
        );

        // Alt+Down -> opening.para[1].sentence[1]
        window.press(down_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("story.md::opening.para[1].sentence[1]")
        );

        // Alt+Right -> sentence[2]
        window.press(right_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("story.md::opening.para[1].sentence[2]")
        );

        // Alt+Down -> opening.para[1].sentence[2].word[1], Alt+Right -> word[2]
        window.press(down_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("story.md::opening.para[1].sentence[2].word[1]")
        );
        window.press(right_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("story.md::opening.para[1].sentence[2].word[2]")
        );

        // Alt+/ opens MarkdownWord breadcrumb picker cleanly!
        window.press(slash_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::MarkdownWord)
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // Alt+Up ascends word -> sentence[2], then Alt+/ opens MarkdownSent
        window.press(up_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("story.md::opening.para[1].sentence[2]")
        );
        window.press(slash_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::MarkdownSent)
        );
        window.press("escape", cx);
        window.render_frame(cx);

        // Alt+Up ascends sentence -> para[1], then Alt+Right -> para[2]
        window.press(up_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("story.md::opening.para[1]")
        );
        window.press(right_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("story.md::opening.para[2]")
        );

        // `/yank story.md::section[opening].paragraph[1..2]` yanks both paragraphs & splices surgically!
        app_entity.update(cx, |app, cx| {
            let ok = app.navigate_to_dataspace_address(
                "story.md::section[opening].paragraph[1..2]",
                true,
                Some(window),
                cx,
            );
            assert!(ok);
        });
        window.render_frame(cx);
        let yanked = app_entity.read(cx).prompt.input.read(cx).value().to_string();
        assert!(
            yanked.contains("First sentence here.")
                && yanked.contains("Second paragraph stands alone.")
                && !yanked.contains("Closing line."),
            "para[1..2] yank must contain exact 2-paragraph slice, got: {yanked:?}"
        );
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(
                "Rewritten opening paragraph.\n\nRewritten second paragraph.".into(),
                57,
                true,
                window,
                cx,
            );
            app.save_ws_file_from_prompt(true, false, window, cx);
        });
        window.render_frame(cx);
        let on_disk = std::fs::read_to_string(&story_path).unwrap();
        assert!(
            on_disk.contains("# Opening\n\nRewritten opening paragraph.\n\nRewritten second paragraph.\n\n# Ending\n\nClosing line."),
            "Surgical prose range splice must preserve surrounding headings & sections, got:\n{on_disk}"
        );

        // `/yank budget.csv::row[1..2]` yanks multi-row range cleanly!
        app_entity.update(cx, |app, cx| {
            let ok = app.navigate_to_dataspace_address(
                "budget.csv::row[1..2]",
                true,
                Some(window),
                cx,
            );
            assert!(ok);
        });
        window.render_frame(cx);
        let csv_yanked = app_entity.read(cx).prompt.input.read(cx).value().to_string();
        assert!(
            csv_yanked.contains("Alpha\t10\t20")
                && csv_yanked.contains("Beta\t30\t40")
                && !csv_yanked.contains("Gamma"),
            "row[1..2] yank must contain exact 2-row slice, got: {csv_yanked:?}"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn hierarchical_markdown_tree_doc_order_nested_lists_breadcrumbs_and_splice(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gpui-md-tree-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    let arch_path = ws_dir.join("architecture.md");
    std::fs::write(
        &arch_path,
        concat!(
            "# Architecture\n\n",
            "Top-level overview paragraph.\n\n",
            "- Primary goal\n",
            "  - First nested detail. Second nested sentence.\n",
            "  - Second nested detail\n",
            "- Secondary goal\n\n",
            "## Storage\n\n",
            "### Cache\n\n",
            "```rust\nfn hit() -> bool { true }\n```\n\n",
            "| Layer | Latency |\n",
            "| --- | --- |\n",
            "| L1 | 1ns |\n",
            "| L2 | 4ns |\n",
        ),
    )
    .unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    cfg.comfyui.output_dir = tmp_dir.join("out").to_string_lossy().to_string();
    cfg.ollama.default_url = "http://127.0.0.1:1".to_string();
    let store = JinraiStore::open(&tmp_dir.join("jinrai.db")).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app_entity: Option<Entity<JinraiApp>> = None;

    let window_handle = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    let down_key = if cfg!(target_os = "macos") { "cmd-alt-down" } else { "alt-down" };
    let up_key = if cfg!(target_os = "macos") { "cmd-alt-up" } else { "alt-up" };
    let right_key = if cfg!(target_os = "macos") { "cmd-alt-right" } else { "alt-right" };

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
            app.open_workspace_doc("architecture.md", Some(window), cx);
            app.workspace.dataspace_depth = 0;
            app.select_md_node(None, Some(window), cx);
            app.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        });
        window.render_frame(cx);

        // Document-order descent:
        // Depth 0 -> # Architecture -> para[1] -> list[1] -> item[1] -> nested item[1] -> sentence[2]
        window.press(down_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("architecture.md::architecture")
        );

        window.press(down_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("architecture.md::architecture.para[1]")
        );

        window.press(right_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("architecture.md::architecture.list[1]")
        );

        // Direct item-to-subitem descent (no redundant nested list wrapper!)
        window.press(down_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("architecture.md::architecture.list[1].item[1]")
        );
        window.press(down_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("architecture.md::architecture.list[1].item[1].item[1]")
        );
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("item[1]")
        );

        // Leaf nested list item descends cleanly into sentences!
        window.press(down_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("architecture.md::architecture.list[1].item[1].item[1].sentence[1]")
        );
        window.press(right_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("architecture.md::architecture.list[1].item[1].item[1].sentence[2]")
        );

        // Ascend back to nested item[1], step right to item[2], yank & splice-back surgically!
        window.press(up_key, cx);
        window.render_frame(cx);
        window.press(right_key, cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("architecture.md::architecture.list[1].item[1].item[2]")
        );

        // Clicking md-crumb-1 (`list[1]`) opens siblings under `# Architecture` (para[1], list[1], ## Storage)
        window.click("md-crumb-1", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::MarkdownLevel(1))
        );
        {
            let items = &app_entity.read(cx).overlays.picker_all_items;
            assert!(items.iter().any(|s| s.contains("para[1]")));
            assert!(items.iter().any(|s| s.contains("list[1]")));
            assert!(items.iter().any(|s| s.contains("Storage")));
            assert!(
                !items.iter().any(|s| s.contains("Cache")),
                "Level-1 picker under # Architecture must NOT leak grandchildren like ### Cache: {items:?}"
            );
        }
        window.press("escape", cx);
        window.render_frame(cx);

        // Yank nested item[2] via Alt+Shift+E (or start_edit_ws_snippet_in_prompt), edit, Ctrl+Enter splice!
        app_entity.update(cx, |app, cx| {
            app.start_edit_ws_snippet_in_prompt(None, window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "  - Second nested detail"
        );
        app_entity.update(cx, |app, cx| {
            let next = "  - Updated nested detail".to_string();
            app.set_prompt_text_at(next.clone(), next.len(), true, window, cx);
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        let on_disk = std::fs::read_to_string(&arch_path).unwrap();
        assert!(
            on_disk.contains("- Primary goal\n  - First nested detail. Second nested sentence.\n  - Updated nested detail\n- Secondary goal"),
            "Nested list item splice must preserve exact indentation & surrounding items, got:\n{on_disk}"
        );

        // `/go` dotted path to code block & GFM table row + legacy `#cache` fallback!
        app_entity.update(cx, |app, cx| {
            assert!(app.navigate_to_dataspace_address(
                "architecture.storage.cache.table[1].row[2]",
                false,
                Some(window),
                cx,
            ));
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("architecture.md::architecture.storage.cache.table[1].row[2]")
        );
        app_entity.update(cx, |app, cx| {
            assert!(app.navigate_to_dataspace_address(
                "#cache",
                false,
                Some(window),
                cx,
            ));
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).focused_dataspace_address(true).as_deref(),
            Some("architecture.md::architecture.storage.cache")
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

