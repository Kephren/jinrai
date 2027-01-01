use super::*;

#[gpui_kit::test]
fn phase9_csv_delimited_config_excel_sheets_surgical_patch_and_pagination(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-phase9-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // 1. Pipe-delimited headerless CSV + caret-delimited custom CSV + 450-row CSV for pagination
    std::fs::write(
        ws_dir.join("deals.csv"),
        "101|Acme Corp|$12,500\n102|Beta LLC|$8,400\n",
    )
    .unwrap();
    std::fs::write(
        ws_dir.join("caret.csv"),
        "Region^Units^Revenue\nNorth^40^8000\nSouth^65^13000\n",
    )
    .unwrap();
    let mut big_csv = String::from("id,label,amount\n");
    for i in 1..=450 {
        big_csv.push_str(&format!("{i},item_{i},{}\n", i * 10));
    }
    std::fs::write(ws_dir.join("large.csv"), big_csv).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Planning", DEFAULT_OLLAMA_URL, "gemma4:latest")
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
        // 1. Open pipe-delimited headerless CSV -> auto-detects `|` and generates col_1, col_2, col_3
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("deals.csv", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-table-viewer").visible());
        assert!(window.find("jinrai-table-delim-bar").visible());
        assert!(window.find("jinrai-table-summary-bar").visible());
        {
            let app = app_entity.read(cx);
            let wb = app.doc.active_table.as_ref().unwrap();
            assert_eq!(wb.delimited.unwrap().delimiter, b'|');
            assert!(!wb.delimited.unwrap().has_header);
            let cols = &wb.sheets[0].columns;
            assert_eq!(cols[0].key, "col_1");
            assert_eq!(cols[1].key, "col_2");
            assert_eq!(cols[2].key, "col_3");
            assert_eq!(cols[2].col_type, ColumnType::Currency);
        }

        // Toggle Header ON / OFF and Quotes / Write policy via UI buttons
        window.click("table-toggle-header-btn", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .doc.active_table
                .as_ref()
                .unwrap()
                .delimited
                .unwrap()
                .has_header
        );
        window.click("table-toggle-header-btn", cx);
        window.render_frame(cx);
        assert!(
            !app_entity
                .read(cx)
                .doc.active_table
                .as_ref()
                .unwrap()
                .delimited
                .unwrap()
                .has_header
        );
        window.click("table-write-quote-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::TableWriteQuotes)
        );
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input
                .update(cx, |inp, cx| inp.set_value("All", window, cx));
            app.recompute_picker_matches(cx);
        });
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .doc.active_table
                .as_ref()
                .unwrap()
                .delimited
                .unwrap()
                .quote_on_write,
            QuoteWritePolicy::Always
        );

        // 2. Custom delimiter `^` on caret.csv via Delimiter dropdown picker
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("caret.csv", Some(window), cx);
        });
        window.render_frame(cx);
        window.click("table-delim-select", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).overlays.active_picker, Some(PickerKind::TableDelimiter));
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input
                .update(cx, |inp, cx| inp.set_value("^", window, cx));
            app.recompute_picker_matches(cx);
        });
        window.press("enter", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            let wb = app.doc.active_table.as_ref().unwrap();
            assert_eq!(wb.delimited.unwrap().delimiter, b'^');
            assert_eq!(wb.sheets[0].columns.len(), 3);
            assert_eq!(wb.sheets[0].columns[2].key, "revenue");
        }

        // 3. Rich toggle (Ctrl+Shift+R) flips Table Grid <-> Raw CSV cleanly (no separate button!)
        assert!(window.find("jinrai-table-viewer").visible());
        window.press("ctrl-shift-r", cx);
        window.render_frame(cx);
        assert!(
            window.try_find("jinrai-table-viewer").is_none(),
            "Turning Markdown toggle OFF must show Raw view for CSV"
        );
        window.press("ctrl-shift-r", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-table-viewer").visible());

        // 4. Unified Export dropdown handles CSV -> Excel (.xlsx) and Excel -> CSV (.csv) alongside PDF/HTML!
        assert!(window.find("ws-doc-export-btn").visible());
        {
            let (exp_items, _) = app_entity.read(cx).picker_items_and_current(PickerKind::ExportDoc);
            assert!(
                exp_items.iter().any(|it| it.as_ref().starts_with("Excel (.xlsx)")),
                "Unified Export picker must offer Excel (.xlsx) for CSV tables: {exp_items:?}"
            );
        }
        app_entity.update(cx, |app, cx| {
            app.confirm_picker_item(
                PickerKind::ExportDoc,
                SharedString::from("Excel (.xlsx) — caret.xlsx"),
                window,
                cx,
            );
        });
        window.render_frame(cx);
        assert!(ws_dir.join("caret.xlsx").is_file());

        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("caret.xlsx", Some(window), cx);
        });
        window.render_frame(cx);
        {
            let (exp_items, _) = app_entity.read(cx).picker_items_and_current(PickerKind::ExportDoc);
            assert!(
                exp_items.iter().any(|it| it.as_ref().starts_with("CSV (.csv)")),
                "Unified Export picker must offer CSV (.csv) for Excel tables: {exp_items:?}"
            );
        }
        assert_eq!(
            app_entity.read(cx).doc.active_table.as_ref().unwrap().kind,
            TableFileKind::Xlsx
        );

        let llm_reply = r#"```jinrai-table path="caret.xlsx" sheet="caret"
{"ops": [
  {"op": "add_column", "header": "Avg Price", "values": ["=C2/B2", "=C3/B3"]},
  {"op": "add_row", "values": ["West", 50, 10500, "=C4/B4"]},
  {"op": "add_sheet", "name": "Summary", "headers": ["Metric", "Value"], "rows": [["Total Regions", 3]]}
]}
```"#;
        let patches = extract_table_patches(llm_reply, Some("caret.xlsx"));
        assert_eq!(patches.len(), 1);
        app_entity.update(cx, |app, cx| {
            app.propose_or_apply_table_patches(patches, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.pending_approvals.len(), 1);
        assert!(window.find("jinrai-ws-approval-bar").visible());
        assert!(app_entity.read(cx).doc.content.contains("```diff"));

        // Approve with Alt+Y -> writes real .xlsx with backup and reloads both sheets!
        window.press("alt-y", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.pending_approvals.is_empty());
        assert!(window.find("jinrai-table-viewer").visible());
        {
            let app = app_entity.read(cx);
            let wb = app.doc.active_table.as_ref().unwrap();
            assert_eq!(wb.sheets.len(), 2);
            assert_eq!(wb.sheets[0].rows.len(), 3);
            assert_eq!(wb.sheets[0].columns[3].key, "avg_price");
            assert_eq!(wb.sheets[1].name, "Summary");
        }
        // Switch to 2nd sheet via breadcrumb worksheet dropdown (`caret.xlsx / Summary`)
        window.click("table-sheet-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::TableSheet)
        );
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input
                .update(cx, |inp, cx| inp.set_value("Summary", window, cx));
            app.recompute_picker_matches(cx);
        });
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_table_sheet, 1);

        // 4. Windowed pagination on 450-row CSV (200 rows per page)
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("large.csv", Some(window), cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_table_page, 0);
        assert!(window.find("table-page-next-btn").visible());
        window.click("table-page-next-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_table_page, 1);

        // 5. `/table` slash command prints summary report to Results
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/table".to_string(), 6, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .turns
                .last()
                .unwrap()
                .content
                .contains("Active Table File: `large.csv`")
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn phase10_structured_dataspace_breadcrumb_validation_formatting_and_splicing(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-phase10-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    let model_json = r#"{
  "company": "Jinrai Labs",
  "pricing": {
"currency": "USD",
"tiers": [
  { "name": "Starter", "price": 19 },
  { "name": "Pro", "price": 49 }
]
  }
}
"#;
    let order_xml = r#"<order id="42">
  <customer>
<name>Ada Lovelace</name>
  </customer>
  <shipping>
<method>Ground</method>
<cost>9.99</cost>
  </shipping>
</order>
"#;
    let broken_json = "{\n  \"name\": \"Jinrai\",\n  \"broken\": [1, 2,\n}\n";
    let compact_json = "{\"b\":2,\"a\":{\"x\":1,\"y\":2}}";
    let mut big_yaml = String::from("entries:\n");
    for i in 1..=340 {
        big_yaml.push_str(&format!("  item_{i}: {i}\n"));
    }

    std::fs::write(ws_dir.join("model.json"), model_json).unwrap();
    std::fs::write(ws_dir.join("order.xml"), order_xml).unwrap();
    std::fs::write(ws_dir.join("broken.json"), broken_json).unwrap();
    std::fs::write(ws_dir.join("compact.json"), compact_json).unwrap();
    std::fs::write(ws_dir.join("large.yaml"), big_yaml).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let db_path = tmp_dir.join("jinrai.db");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Structured", DEFAULT_OLLAMA_URL, "gemma4:latest")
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
        // 1. Open valid JSON -> line-numbered viewer, Valid JSON badge, Dataspace Breadcrumb picker
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("model.json", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-structured-viewer").visible());
        assert!(window.find("structured-validation-badge").visible());
        assert!(window.find("structured-path-select").visible());
        {
            let app = app_entity.read(cx);
            let doc = app.doc.active_structured.as_ref().unwrap();
            assert_eq!(doc.format, StructuredFormat::Json);
            assert!(doc.validation.is_valid());
            assert!(doc.find_node_by_target("pricing.tiers[1]").is_some());
        }

        // Open Level-0 Dataspace Breadcrumb picker, pick top-level `pricing`, then descend
        // `pricing` -> `tiers` -> `tiers[0]` and switch to sibling `tiers[1]` via its scoped level-2 dropdown!
        window.click("structured-path-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::StructuredLevel(0))
        );
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input.update(cx, |inp, cx| {
                inp.set_value("pricing", window, cx);
            });
            app.recompute_picker_matches(cx);
        });
        window.press("enter", cx);
        window.render_frame(cx);
        let nav_down = if cfg!(target_os = "macos") {
            "cmd-alt-down"
        } else {
            "alt-down"
        };
        let nav_right = if cfg!(target_os = "macos") {
            "cmd-alt-right"
        } else {
            "alt-right"
        };
        // Descend `pricing` -> `pricing.currency`, step sibling -> `pricing.tiers`, descend -> `pricing.tiers[0]`
        window.press(nav_down, cx);
        window.press(nav_right, cx);
        window.press(nav_down, cx);
        window.render_frame(cx);
        // Active tail dropdown at level 2 contains ONLY siblings `[0]` and `[1]`!
        window.click("structured-path-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::StructuredLevel(2))
        );
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input.update(cx, |inp, cx| {
                inp.set_value("[1]", window, cx);
            });
            app.recompute_picker_matches(cx);
        });
        window.press("enter", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            let doc = app.doc.active_structured.as_ref().unwrap();
            let sel = doc.nodes[app.doc.active_structured_node.unwrap()].path.as_str();
            assert_eq!(sel, "pricing.tiers[1]");
        }

        // 2. Unified Rich toggle (Ctrl+Shift+R) flips Structured Viewer <-> Raw Textarea
        window.press("ctrl-shift-r", cx);
        window.render_frame(cx);
        assert!(
            window.try_find("jinrai-structured-viewer").is_none(),
            "Turning Markdown toggle OFF must show Raw view for structured files"
        );
        window.press("ctrl-shift-r", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-structured-viewer").visible());

        // 3. Surgical jinrai-splice on JSON target="pricing.tiers[1]" -> Approval Queue -> Alt+Y -> auto-jumps to target!
        //    First move selection away to node 0 so we verify post-approval auto-jump!
        app_entity.update(cx, |app, cx| {
            app.doc.active_structured_node = Some(0);
            cx.notify();
        });
        let json_splice_reply = r#"```jinrai-splice path="model.json" target="pricing.tiers[1]"
{ "name": "Pro", "price": 69, "annual": 690 }
```"#;
        let splices = extract_structured_splices(json_splice_reply, Some("model.json"));
        assert_eq!(splices.len(), 1);
        app_entity.update(cx, |app, cx| {
            app.propose_or_apply_structured_splices(splices, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.pending_approvals.len(), 1);
        assert!(window.find("jinrai-ws-approval-bar").visible());
        window.press("alt-y", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.pending_approvals.is_empty());
        assert!(window.find("jinrai-structured-viewer").visible());
        {
            let app = app_entity.read(cx);
            let doc = app.doc.active_structured.as_ref().unwrap();
            let sel_path = doc.nodes[app.doc.active_structured_node.unwrap()].path.as_str();
            assert_eq!(
                sel_path, "pricing.tiers[1]",
                "Approving a structured splice must auto-jump & highlight the updated node"
            );
        }
        let updated_json = std::fs::read_to_string(ws_dir.join("model.json")).unwrap();
        assert!(updated_json.contains("\"price\": 69"));
        assert!(updated_json.contains("\"Starter\""));
        assert!(app_entity.read(cx).doc.active_structured.as_ref().unwrap().validation.is_valid());

        // 3b. No-op splice guard: repeating identical edit MUST NOT queue empty diff — confirms Already up to date!
        let noop_splices = extract_structured_splices(json_splice_reply, Some("model.json"));
        app_entity.update(cx, |app, cx| {
            app.propose_or_apply_structured_splices(noop_splices, cx);
        });
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).workspace.pending_approvals.is_empty(),
            "No-op splice must not open an empty Approval Queue diff"
        );
        assert!(
            app_entity.read(cx).status_text.contains("Already up to date"),
            "No-op splice must inform the user the target is already up to date"
        );

        // 4. Surgical jinrai-splice on XML target="<shipping>" -> Approval Queue -> Alt+Y
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("order.xml", Some(window), cx);
        });
        window.render_frame(cx);
        let xml_splice_reply = r#"```jinrai-splice path="order.xml" target="<shipping>"
<shipping>
  <method>Express</method>
  <cost>24.99</cost>
</shipping>
```"#;
        let xml_splices = extract_structured_splices(xml_splice_reply, Some("order.xml"));
        assert_eq!(xml_splices.len(), 1);
        app_entity.update(cx, |app, cx| {
            app.propose_or_apply_structured_splices(xml_splices, cx);
        });
        window.render_frame(cx);
        window.press("alt-y", cx);
        window.render_frame(cx);
        let updated_xml = std::fs::read_to_string(ws_dir.join("order.xml")).unwrap();
        assert!(updated_xml.contains("<method>Express</method>"));
        assert!(updated_xml.contains("<name>Ada Lovelace</name>"));

        // 5. Invalid JSON detection + `/validate` posts exact line error into Results
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("broken.json", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(
            !app_entity
                .read(cx)
                .doc.active_structured
                .as_ref()
                .unwrap()
                .validation
                .is_valid()
        );
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/validate".to_string(), 9, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        let last_reply = app_entity.read(cx).turns.last().unwrap().content.clone();
        assert!(last_reply.contains("JSON syntax error at L"));

        // 6. `/format` on minified JSON queues clean formatted diff -> Alt+Y writes to disk
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("compact.json", Some(window), cx);
        });
        window.render_frame(cx);
        window.click("structured-format-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).workspace.pending_approvals.len(), 1);
        window.press("alt-y", cx);
        window.render_frame(cx);
        let formatted_json = std::fs::read_to_string(ws_dir.join("compact.json")).unwrap();
        assert!(formatted_json.lines().count() >= 5);

        // 7. `/path` jumps cleanly by key path and by line number + pagination on 340-line YAML
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("large.yaml", Some(window), cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_structured_page, 0);
        assert!(window.find("structured-page-next-btn").visible());
        window.click("structured-page-next-btn", cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_structured_page, 1);

        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/go L15".to_string(), 7, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_structured_page, 0);
        assert!(app_entity.read(cx).status_text.contains("Jumped to L15"));

        // 8. Focus-scoped structural autopredict: English-first progressive ghost + clears on file switch & Alt+D!
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("model.json", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .prompt.cached_doc_structures
                .iter()
                .any(|s| s == "pricing.tiers[1]"),
            "Focused model.json must populate cached_doc_structures"
        );
        // English word `pricing` -> next progressive ghost offers `pricing.currency` or `pricing.tiers`
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("Update pricing".to_string(), 14, true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        {
            let ghost = app_entity.read(cx).prompt.ghost_suggestion.clone().unwrap();
            assert_eq!(ghost.source, SuggestionSource::DocStructure);
            assert!(ghost.label.starts_with("pricing."));
        }
        // Switching to order.xml purges model.json paths and loads `<shipping>`
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("order.xml", Some(window), cx);
        });
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert!(
                !app.prompt.cached_doc_structures
                    .iter()
                    .any(|s| s.starts_with("pricing.")),
                "Switching away from model.json must purge its structural symbols"
            );
            assert!(app.prompt.cached_doc_structures.iter().any(|s| s == "<shipping>"));
            assert!(
                app.prompt.ghost_suggestion.is_none(),
                "Old model.json ghost must clear immediately on file switch"
            );
        }
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("Update <shi".to_string(), 11, true, window, cx);
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .prompt.ghost_suggestion
                .as_ref()
                .map(|g| g.label.as_str()),
            Some("<shipping>")
        );
        // Closing Document Column (Alt+D) clears all doc structures immediately
        window.press("alt-d", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).prompt.cached_doc_structures.is_empty());
        assert!(app_entity.read(cx).prompt.ghost_suggestion.is_none());

        // 9. Pluck highlighted structured snippet (`Alt+Shift+E` / `/edit <path>`) -> validate & splice back on Ctrl+Enter!
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("model.json", Some(window), cx);
            app.jump_to_structured_target("pricing.tiers[1]", cx);
            app.set_prompt_text_at("my saved draft".to_string(), 14, true, window, cx);
        });
        window.render_frame(cx);
        assert!(window.find("structured-pluck-btn").visible());
        window.press("alt-shift-e", cx);
        window.render_frame(cx);
        {
            let app = app_entity.read(cx);
            assert_eq!(
                app.workspace.editing_snippet.as_ref().and_then(|s| s.as_structured_path()),
                Some("pricing.tiers[1]")
            );
            let pval = app.prompt.input.read(cx).value().to_string();
            assert!(pval.contains("\"price\": 69"));
            assert!(
                !pval.contains("\"Starter\""),
                "Plucked snippet must contain ONLY pricing.tiers[1], not the whole file"
            );
        }
        // Quick-undo on second Alt+Shift+E when untouched restores saved draft
        window.press("alt-shift-e", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.editing_snippet.is_none());
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "my saved draft"
        );

        // Pluck via `/edit pricing.tiers[1]`, test syntax-error guard, then valid splice back with Ctrl+Enter
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("/edit pricing.tiers[1]".to_string(), 22, true, window, cx);
            app.send_prompt(window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .workspace.editing_snippet
                .as_ref()
                .and_then(|s| s.as_structured_path()),
            Some("pricing.tiers[1]")
        );
        // Invalid JSON must be blocked without closing snippet editor or corrupting disk
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at("{ broken json".to_string(), 13, true, window, cx);
            app.save_ws_file_from_prompt(true, false, window, cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .workspace.editing_snippet
                .as_ref()
                .and_then(|s| s.as_structured_path()),
            Some("pricing.tiers[1]")
        );
        assert!(
            app_entity
                .read(cx)
                .status_text
                .contains("Snippet splice blocked")
        );
        // Valid edit splices cleanly into disk, preserves untouched keys, and re-highlights target
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(
                "{ \"name\": \"Pro\", \"price\": 79, \"annual\": 790 }".to_string(),
                45,
                true,
                window,
                cx,
            );
            app.save_ws_file_from_prompt(true, false, window, cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.editing_snippet.is_none());
        let final_json = std::fs::read_to_string(ws_dir.join("model.json")).unwrap();
        assert!(final_json.contains("\"price\": 79"));
        assert!(final_json.contains("\"Starter\""));
        assert!(
            app_entity
                .read(cx)
                .doc.active_structured
                .as_ref()
                .unwrap()
                .validation
                .is_valid()
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn unified_dataspace_markdown_and_excel_snippet_editing(cx: &mut TestAppContext) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-unified-dataspace-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // 1. Markdown fixture with headings + fenced code block containing `# fake`
    let md_src = "\
# Design Concept

High-level vision.

## Visual Themes

Palette overview.

```bash
# not a heading
echo ok
```

### Dark Mode

Deep navy surfaces.

## Roadmap

Launch Q3.
";
    std::fs::write(ws_dir.join("design_concept.md"), md_src).unwrap();

    // 2. Real Excel .xlsx fixture with live formulas (=B2-C2)
    let csv_seed = "Month,Revenue,COGS,Gross Profit\n2026-01,42000,14700,=B2-C2\n2026-02,46500,16275,=B3-C3\n";
    let mut wb = jinrai_core::load_delimited_str(
        "budget.xlsx",
        csv_seed,
        TableFileKind::Xlsx,
        None,
    )
    .unwrap();
    wb.sheets[0].name = "Projections".to_string();
    wb.delimited = None;
    write_workbook_file_with_backup(&ws_dir, "budget.xlsx", &wb, false).unwrap();

    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("Dataspace", DEFAULT_OLLAMA_URL, "gemma4:latest")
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
                app.open_workspace_doc("design_concept.md", Some(window), cx);
            });
            window.render_frame(cx);

            // Markdown Breadcrumb is visible and ignores `# not a heading` inside ```bash
            assert!(window.find("md-section-select").visible());
            {
                let app = app_entity.read(cx);
                assert_eq!(app.doc.active_md_sections.len(), 4);
                assert!(
                    app.prompt
                        .cached_doc_structures
                        .iter()
                        .any(|s| s == "design-concept.visual-themes"),
                    "Expected hierarchical dotted path in cached_doc_structures, got: {:?}",
                    app.prompt.cached_doc_structures
                );
                assert!(
                    !app.prompt
                        .cached_doc_structures
                        .iter()
                        .any(|s| s.contains("not-a-heading"))
                );
            }

            // `/go section[visual-themes]` focuses the section & shows Pluck + Show All
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("/go section[visual-themes]".to_string(), 26, true, window, cx);
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).doc.active_md_section, Some(1));
            assert!(window.find("jinrai-md-section-viewer").visible());
            assert!(window.find("md-pluck-btn").visible());
            assert!(window.find("md-show-all-btn").visible());

            // `/edit #dark-mode` plucks ONLY `### Dark Mode`, commits splice cleanly without touching other sections!
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("/edit #dark-mode".to_string(), 16, true, window, cx);
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            {
                let app = app_entity.read(cx);
                assert!(
                    matches!(
                        &app.workspace.editing_snippet,
                        Some(ActiveSnippetEdit::MarkdownNode { path, .. })
                            if path == "design-concept.visual-themes.dark-mode"
                    ),
                    "Expected MarkdownNode edit for dark-mode, got: {:?}",
                    app.workspace.editing_snippet
                );
                assert_eq!(
                    app.prompt.input.read(cx).value().as_ref(),
                    "### Dark Mode\n\nDeep navy surfaces."
                );
            }
            app_entity.update(cx, |app, cx| {
                let next = "### Dark Mode\n\nObsidian surfaces with cyan accents.".to_string();
                app.set_prompt_text_at(next.clone(), next.len(), true, window, cx);
                app.save_ws_file_from_prompt(true, false, window, cx);
            });
            window.render_frame(cx);
            assert!(app_entity.read(cx).workspace.editing_snippet.is_none());
            let updated_md = std::fs::read_to_string(ws_dir.join("design_concept.md")).unwrap();
            assert!(updated_md.contains("Obsidian surfaces with cyan accents.\n\n## Roadmap\n"));
            assert!(updated_md.contains("High-level vision."));

            // `/go all` restores full Markdown view
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("/go all".to_string(), 7, true, window, cx);
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).doc.active_md_section, None);

            // Now test Excel `.xlsx` unified `/go`, row selection, `Pluck`, cell/row/col snippet editing!
            app_entity.update(cx, |app, cx| {
                app.open_workspace_doc("budget.xlsx", Some(window), cx);
            });
            window.render_frame(cx);
            assert!(window.find("jinrai-table-viewer").visible());
            assert!(window.find("table-pluck-btn").visible());

            // Verify canonical dot-delimited worksheet structure/path symbols (`Projections`, `Projections.revenue`)!
            {
                let app = app_entity.read(cx);
                assert!(app.prompt.cached_doc_structures.iter().any(|s| s == "Projections"));
                assert!(
                    app.prompt.cached_doc_structures
                        .iter()
                        .any(|s| s == "Projections.revenue")
                );
            }

            // `/go Projections.cell[D2]` highlights cell D2 and previews its live formula `=B2-C2` with worksheet path!
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("/go Projections.cell[D2]".to_string(), 24, true, window, cx);
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).doc.active_table_selected_row, Some(0));
            assert_eq!(app_entity.read(cx).doc.active_table_selected_col, Some(3));
            assert!(app_entity.read(cx).status_text.contains("Projections/D2"));
            assert!(app_entity.read(cx).status_text.contains("=B2-C2"));

            // `/edit Projections/D2` plucks raw formula `=B2-C2`, edits to `=B2-C2-250`, writes real `.xlsx` with backup!
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("/edit Projections/D2".to_string(), 20, true, window, cx);
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
                "=B2-C2"
            );
            app_entity.update(cx, |app, cx| {
                let f = "=B2-C2-250".to_string();
                app.set_prompt_text_at(f.clone(), f.len(), true, window, cx);
                app.save_ws_file_from_prompt(true, false, window, cx);
            });
            window.render_frame(cx);
            assert!(app_entity.read(cx).workspace.editing_snippet.is_none());
            assert!(ws_dir.join(".jinrai-backups").exists());

            // Scroll back to row-number column `#`, click row 2 (`table-row-num-1`) -> press `Alt+Shift+E` -> plucks `row 2` as `key: value`!
            app_entity.update(cx, |app, cx| {
                app.doc.table_h_scroll.set_offset(point(px(0.), px(0.)));
                cx.notify();
            });
            window.render_frame(cx);
            window.click("table-row-num-1", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).doc.active_table_selected_row, Some(1));
            window.press("alt-shift-e", cx);
            window.render_frame(cx);
            {
                let app = app_entity.read(cx);
                let val = app.prompt.input.read(cx).value().to_string();
                assert!(val.contains("month: 2026-02"));
                assert!(val.contains("revenue: 46500"));
                assert!(val.contains("gross_profit: =B3-C3"));
            }
            app_entity.update(cx, |app, cx| {
                let edited = app
                    .prompt.input
                    .read(cx)
                    .value()
                    .to_string()
                    .replace("46500", "51000");
                app.set_prompt_text_at(edited.clone(), edited.len(), true, window, cx);
                app.save_ws_file_from_prompt(true, false, window, cx);
            });
            window.render_frame(cx);

            // Verify both `.xlsx` edits persisted cleanly on disk!
            let disk_wb = load_workbook_file(&ws_dir.join("budget.xlsx"), "budget.xlsx", None)
                .unwrap();
            assert!(matches!(
                disk_wb.sheets[0].rows[0][3],
                CellValue::Formula { ref expr, .. } if expr == "=B2-C2-250"
            ));
            assert_eq!(disk_wb.sheets[0].rows[1][1].as_number(), Some(51000.0));
        })
        .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn phase14_prompt_table_editor_delimited_paste_ctrl_i_and_results_tables(
    cx: &mut TestAppContext,
) {
    let _ = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-gpui-phase14-table-{}",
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

    let db_path = tmp_dir.join("jinrai-test.db");
    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&db_path).unwrap();
    let s1 = store
        .create_session("TableEdit", DEFAULT_OLLAMA_URL, "gemma4:latest")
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
        // 1. Open budget.csv -> Document Column preview is Copy-Only
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("budget.csv", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-table-viewer").visible());
        assert!(window.find("table-copy-btn").visible());
        let initial_prompt_h = app_entity.read(cx).layout.prompt_height;

        // 2. Press Alt+E -> Prompt swaps into interactive Table Editor while Document Column stays preview!
        window.press("alt-e", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-prompt-table-editor").visible());
        assert!(window.find("jinrai-table-viewer").visible());
        assert!(app_entity.read(cx).layout.prompt_height >= 280.0);

        // 3. Enable Vim Normal mode + focus cell (row 1, col 1 = 46500):
        // verify real Backspace & Enter keystrokes edit and commit the individual cell!
        app_entity.update(cx, |app, cx| {
            app.prompt.vim_enabled = true;
            app.prompt.vim.mode = VimMode::Normal;
            app.table_editor_select_cell(Some(1), 1, true, Some(window), cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc.table_editor_cell_input.read(cx).value().as_ref(),
            "46500"
        );
        // Press Backspace inside focused cell input while Vim is in Normal mode -> deletes trailing '0' ("4650")!
        window.press("backspace", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc.table_editor_cell_input.read(cx).value().as_ref(),
            "4650"
        );
        // Press Enter -> commits "4650" into the live sheet!
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .doc.active_table
                .as_ref()
                .unwrap()
                .sheets[0]
                .rows[1][1]
                .as_number(),
            Some(4650.0)
        );
        // Update cell value to 50000 and commit via Enter
        app_entity.update(cx, |app, cx| {
            app.table_editor_select_cell(Some(1), 1, true, Some(window), cx);
            app.doc.table_editor_cell_input
                .update(cx, |inp, cx| inp.set_value("50000", window, cx));
        });
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .doc.active_table
                .as_ref()
                .unwrap()
                .sheets[0]
                .rows[1][1]
                .as_number(),
            Some(50000.0)
        );

        // 4. Universal delimited paste (Excel TSV + +Col) & Undo!
        app_entity.update(cx, |app, cx| {
            app.table_editor_select_cell(Some(2), 0, false, Some(window), cx);
            app.table_editor_add_row(window, cx);
            app.table_editor_paste_text("2026-03\t54000\t18100\n2026-04\t58000\t19000", Some(window), cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc.active_table.as_ref().unwrap().sheets[0].rows.len(),
            4
        );
        // Undo reverts the paste cleanly
        app_entity.update(cx, |app, cx| {
            app.table_editor_undo(Some(window), cx);
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc.active_table.as_ref().unwrap().sheets[0].rows.len(),
            3
        );
        // Re-paste Markdown pipe table into row 2!
        app_entity.update(cx, |app, cx| {
            app.table_editor_paste_text(
                "| 2026-03 | 54000 | 18100 |\n| --- | --- | --- |",
                Some(window),
                cx,
            );
        });
        window.render_frame(cx);
        assert_eq!(
            app_entity
                .read(cx)
                .doc.active_table
                .as_ref()
                .unwrap()
                .sheets[0]
                .rows[2][1]
                .as_number(),
            Some(54000.0)
        );

        // 5. Upgraded Alt+I Command & AI Popup while Table Editor stays open!
        window.press(if cfg!(target_os = "macos") { "cmd-alt-i" } else { "alt-i" }, cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).ai_drawer.open);
        assert_eq!(app_entity.read(cx).ai_drawer.mode, AiDrawerMode::Session);
        assert!(window.find("jinrai-ai-drawer-panel").visible());

        // Live `/` slash menu inside Ctrl+I + execute `/table` into Session Results WITHOUT closing Table Editor!
        app_entity.update(cx, |app, cx| {
            app.ai_drawer.input
                .update(cx, |inp, cx| inp.set_value("/tab", window, cx));
        });
        window.render_frame(cx);
        assert!(window.find("ai-drawer-slash-menu").visible());

        app_entity.update(cx, |app, cx| {
            app.run_ai_drawer_command("/table".to_string(), window, cx);
        });
        window.render_frame(cx);
        // Ctrl+I closed cleanly, Table Editor stayed open, AND `/table` output landed in Session Results!
        assert!(!app_entity.read(cx).ai_drawer.open);
        assert!(app_entity.read(cx).doc.active_table_editor.is_some());
        assert!(app_entity.read(cx).results.cached_transcript_raw.contains("budget.csv"));

        // 6. Ctrl+Enter commits live grid to disk with backup and restores prompt height!
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).doc.active_table_editor.is_none());
        assert!((app_entity.read(cx).layout.prompt_height - initial_prompt_h).abs() < 1.0);
        let disk_csv = std::fs::read_to_string(ws_dir.join("budget.csv")).unwrap();
        assert!(disk_csv.contains("50000"));
        assert!(disk_csv.contains("2026-03,54000,18100"));

        // 7. Results turn with LLM Markdown table exposes Copy CSV & Save .csv links!
        let asst_id = app_entity.update(cx, |app, cx| {
            let sid = app.active_session_id.clone();
            app.store
                .append_turn(&sid, "user", "Compare tiers", "", "")
                .unwrap();
            let a = app
                .store
                .append_turn(
                    &sid,
                    "assistant",
                    "| Tier | Price |\n| --- | ---: |\n| Starter | $19 |\n| Pro | $49 |",
                    "",
                    "gemma4:latest",
                )
                .unwrap();
            app.turns = app.store.list_turns(&sid).unwrap();
            app.sync_results_views(Some(window), cx);
            a.id
        });
        window.render_frame(cx);
        let transcript = app_entity.read(cx).results.cached_transcript_raw.clone();
        assert!(transcript.contains(&format!("jinrai://copy-csv/{asst_id}")));
        assert!(transcript.contains(&format!("jinrai://save-csv/{asst_id}")));

        // Clicking Save .csv creates a real CSV file in the Workspace and opens it!
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click(&format!("jinrai://save-csv/{asst_id}"), window, cx);
        });
        window.render_frame(cx);
        let saved_rel = app_entity
            .read(cx)
            .workspace.active_doc
            .clone()
            .unwrap();
        assert!(saved_rel.starts_with("table-") && saved_rel.ends_with(".csv"));
        let saved_disk = std::fs::read_to_string(ws_dir.join(&saved_rel)).unwrap();
        assert!(saved_disk.contains("Tier,Price"));
        assert!(saved_disk.contains("Pro,$49"));
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}


#[gpui_kit::test]
fn document_panel_autoscroll_and_long_doc_snippet_preservation(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-autoscroll-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("workspace");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // 1. Long Structured XML file (~482 lines spanning 2 pages of STRUCTURED_PAGE_SIZE = 300)
    let mut xml = String::from("<channels>\n");
    for i in 1..=80 {
        xml.push_str(&format!(
            "  <channel id=\"CH-{i:03}\">\n    <name>Channel {i}</name>\n    <freq>{}.5</freq>\n    <mode>FM</mode>\n    <note>Long line entry number {i}</note>\n  </channel>\n",
            140 + i
        ));
    }
    xml.push_str("</channels>\n");
    std::fs::write(ws_dir.join("channels.xml"), &xml).unwrap();

    // 2. Long & Wide CSV table (250 rows spanning 2 pages of TABLE_PAGE_SIZE = 200, 16 columns)
    let mut csv = String::new();
    let headers: Vec<String> = (1..=16).map(|c| format!("col_{c:02}_metric")).collect();
    csv.push_str(&headers.join(","));
    csv.push('\n');
    for r in 1..=250 {
        let cells: Vec<String> = (1..=16)
            .map(|c| format!("r{r:03}_c{c:02}_val"))
            .collect();
        csv.push_str(&cells.join(","));
        csv.push('\n');
    }
    std::fs::write(ws_dir.join("ledger.csv"), &csv).unwrap();

    // 3. Long Multi-Section Markdown file (6 long sections)
    let mut md = String::new();
    for s in 1..=6 {
        md.push_str(&format!("# Sec {s}\n\n"));
        for p in 1..=12 {
            md.push_str(&format!(
                "Section {s} paragraph {p}: detailed prose content to ensure vertical overflow inside Column 2.\n\n"
            ));
        }
    }
    std::fs::write(ws_dir.join("guide.md"), &md).unwrap();

    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");
    let store = JinraiStore::open(&db_path).unwrap();
    let cfg = JinraiConfig::default();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1200.), px(640.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.run_until_parked();
    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
            app.open_workspace_doc("channels.xml", Some(window), cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);

        // --- A. Structured XML: Alt+Down / Alt+Right autoscrolls & crosses 300-line page ---
        assert!(window.try_find("doc-header-double-border").is_some());
        assert!(window.try_find("jinrai-doc-breadcrumb-bar").is_some());
        assert!(window.try_find("jinrai-doc-breadcrumb-icon").is_some());
        {
            let (addr, _) = app_entity.read(cx).doc_breadcrumb_address();
            assert!(
                addr.starts_with("channels.xml::"),
                "expected canonical /go syntax in breadcrumb, got: {addr}"
            );
        }
        let xml_max_y: f32 = app_entity.read(cx).doc.structured_scroll.max_offset().y.into();
        assert!(
            xml_max_y > 200.0,
            "expected overflowing structured viewer, max_y={xml_max_y}"
        );

        app_entity.update(cx, |app, cx| {
            // Descend from <channels> root into first <channel> (depth 2)
            app.dataspace_step_depth(false, window, cx);
            // Step breadth right 25 times (past visible viewport on Page 0)
            for _ in 0..25 {
                app.dataspace_step_breadth(1, window, cx);
            }
        });
        window.render_frame(cx);
        window.render_frame(cx);

        let xml_off_y: f32 = app_entity.read(cx).doc.structured_scroll.offset().y.into();
        assert!(
            xml_off_y < -100.0,
            "Alt+Right must autoscroll Structured XML viewer downward, got off_y={xml_off_y}"
        );

        // Yank a deep node on Page 1 (CH-062 starts around line 368 -> page 1, local ~67)
        app_entity.update(cx, |app, cx| {
            app.start_edit_ws_snippet_in_prompt(
                Some(r#"channels.channel[id="CH-062"]"#),
                window,
                cx,
            );
        });
        window.render_frame(cx);
        window.render_frame(cx);

        assert_eq!(app_entity.read(cx).doc.active_structured_page, 1);
        let deep_xml_y_before: f32 = app_entity.read(cx).doc.structured_scroll.offset().y.into();
        assert!(
            deep_xml_y_before < -100.0,
            "/yank on Page 1 must autoscroll to deep node, got y={deep_xml_y_before}"
        );

        // Edit in place (:w) and commit (Ctrl+Enter) -> must stay on Page 1 and keep scrolled!
        app_entity.update(cx, |app, cx| {
            let updated = app
                .prompt.input
                .read(cx)
                .value()
                .to_string()
                .replace("Channel 62", "Channel 62 Edited");
            app.prompt.input
                .update(cx, |ed, cx| ed.set_value(updated, window, cx));
            app.save_ws_file_from_prompt(false, false, window, cx);
            app.save_ws_file_from_prompt(true, false, window, cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_structured_page, 1);
        let deep_xml_y_commit: f32 = app_entity.read(cx).doc.structured_scroll.offset().y.into();
        assert!(
            deep_xml_y_commit < -100.0,
            "committing snippet on Page 1 must preserve scroll offset, got y={deep_xml_y_commit}"
        );

        // Yank again + cancel (Ctrl+L) -> must still preserve Page 1 and scroll position!
        app_entity.update(cx, |app, cx| {
            app.start_edit_ws_snippet_in_prompt(
                Some(r#"channels.channel[id="CH-062"]"#),
                window,
                cx,
            );
            app.cancel_edit_ws_file(window, cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_structured_page, 1);
        let deep_xml_y_cancel: f32 = app_entity.read(cx).doc.structured_scroll.offset().y.into();
        assert!(
            deep_xml_y_cancel < -100.0,
            "cancelling snippet on Page 1 must preserve scroll offset, got y={deep_xml_y_cancel}"
        );

        // --- B. Long & Wide CSV Table: Vertical + Horizontal autoscroll + Page 1 yank/commit/cancel ---
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("ledger.csv", Some(window), cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);

        let tbl_max_y: f32 = app_entity.read(cx).doc.table_scroll.max_offset().y.into();
        let tbl_max_x: f32 = app_entity.read(cx).doc.table_h_scroll.max_offset().x.into();
        assert!(
            tbl_max_y > 200.0,
            "table rows container must have bounded viewport height and overflow vertically, max_y={tbl_max_y}"
        );
        assert!(
            tbl_max_x > 100.0,
            "wide table must overflow horizontally, max_x={tbl_max_x}"
        );

        // Step down into rows (Depth 2) and Alt+Right 45 rows -> vertical autoscroll!
        app_entity.update(cx, |app, cx| {
            app.workspace.dataspace_depth = 2;
            app.doc.active_table_selected_row = Some(0);
            for _ in 0..45 {
                app.dataspace_step_breadth(1, window, cx);
            }
        });
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_table_selected_row, Some(45));
        let tbl_off_y: f32 = app_entity.read(cx).doc.table_scroll.offset().y.into();
        assert!(
            tbl_off_y < -100.0,
            "Alt+Right across table rows must autoscroll downward, got off_y={tbl_off_y}"
        );

        // Descend into cells (Depth 3) and Alt+Right 14 columns -> horizontal autoscroll!
        app_entity.update(cx, |app, cx| {
            app.dataspace_step_depth(false, window, cx);
            for _ in 0..14 {
                app.dataspace_step_breadth(1, window, cx);
            }
        });
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_table_selected_col, Some(14));
        {
            let (addr, _) = app_entity.read(cx).doc_breadcrumb_address();
            assert!(
                addr.starts_with("ledger.csv::cell["),
                "expected canonical /go cell syntax in breadcrumb, got: {addr}"
            );
        }
        let tbl_off_x: f32 = app_entity.read(cx).doc.table_h_scroll.offset().x.into();
        assert!(
            tbl_off_x < -100.0,
            "Alt+Right across table columns at Depth 3 must autoscroll horizontally, got off_x={tbl_off_x}"
        );

        // /go row 235 (Page 1, 0-based index 234 -> local_idx 34) -> must switch to Page 1 & scroll!
        app_entity.update(cx, |app, cx| {
            assert!(app.jump_to_structured_target("row[235]", cx));
        });
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_table_page, 1);
        assert_eq!(app_entity.read(cx).doc.active_table_selected_row, Some(234));
        let tbl_p1_y: f32 = app_entity.read(cx).doc.table_scroll.offset().y.into();
        assert!(
            tbl_p1_y < -100.0,
            "/go row[235] on Page 1 must autoscroll to row 235, got y={tbl_p1_y}"
        );

        // /yank row 235 -> edit -> save (:w) -> commit (Ctrl+Enter) -> must stay on Page 1 & scrolled!
        app_entity.update(cx, |app, cx| {
            app.start_edit_ws_snippet_in_prompt(Some("row[235]"), window, cx);
            let updated = app
                .prompt.input
                .read(cx)
                .value()
                .to_string()
                .replace("r235_c01_val", "r235_EDITED");
            app.prompt.input
                .update(cx, |ed, cx| ed.set_value(updated, window, cx));
            app.save_ws_file_from_prompt(false, false, window, cx);
            app.save_ws_file_from_prompt(true, false, window, cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_table_page, 1);
        assert_eq!(app_entity.read(cx).doc.active_table_selected_row, Some(234));
        let tbl_commit_y: f32 = app_entity.read(cx).doc.table_scroll.offset().y.into();
        assert!(
            tbl_commit_y < -100.0,
            "committing table row snippet on Page 1 must preserve scroll offset, got y={tbl_commit_y}"
        );

        // /yank row 235 + cancel (Ctrl+L) -> must still preserve Page 1, row 234 & scroll offset!
        app_entity.update(cx, |app, cx| {
            app.start_edit_ws_snippet_in_prompt(Some("row[235]"), window, cx);
            app.cancel_edit_ws_file(window, cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_table_page, 1);
        assert_eq!(app_entity.read(cx).doc.active_table_selected_row, Some(234));
        let tbl_cancel_y: f32 = app_entity.read(cx).doc.table_scroll.offset().y.into();
        assert!(
            tbl_cancel_y < -100.0,
            "cancelling table row snippet on Page 1 must preserve scroll offset, got y={tbl_cancel_y}"
        );

        // --- C. Long Markdown: Section switching resets scroll to top; yank/commit/cancel preserves section ---
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("guide.md", Some(window), cx);
            app.workspace.dataspace_depth = 1;
        });
        window.render_frame(cx);
        window.render_frame(cx);

        // Simulate user scrolling down in All Sections, then stepping Alt+Right to Section 1
        app_entity.update(cx, |app, cx| {
            app.doc.md_state.update(cx, |st, _| {
                st.list_state().scroll_by(px(400.));
            });
            app.dataspace_step_breadth(1, window, cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(app_entity.read(cx).doc.active_md_section, Some(0));
        let md_top = app_entity
            .read(cx)
            .doc.md_state
            .read(cx)
            .list_state()
            .logical_scroll_top();
        assert_eq!(
            md_top.item_ix, 0,
            "switching Markdown section with Alt+Right must reset Document Panel scroll to top"
        );

        // Yank section 4, commit, then yank + cancel -> stays focused on section 4!
        app_entity.update(cx, |app, cx| {
            app.start_edit_ws_snippet_in_prompt(Some("sec-4"), window, cx);
            assert_eq!(app.doc.active_md_section, Some(3));
            let updated = format!("{}\nExtra appended line.", app.prompt.input.read(cx).value());
            app.prompt.input
                .update(cx, |ed, cx| ed.set_value(updated, window, cx));
            app.save_ws_file_from_prompt(true, false, window, cx);
            assert_eq!(app.doc.active_md_section, Some(3));

            app.start_edit_ws_snippet_in_prompt(Some("sec-4"), window, cx);
            app.cancel_edit_ws_file(window, cx);
            assert_eq!(app.doc.active_md_section, Some(3));

            // `/go L<line>` inside section 5 jumps straight to the exact paragraph in section 5!
            let sec5_line = app.doc.active_md_sections[4].line_start + 2;
            assert!(app.jump_to_structured_target(&format!("L{sec5_line}"), cx));
            assert_eq!(app.doc.active_md_section, Some(4));
            let (addr, _) = app.doc_breadcrumb_address();
            assert_eq!(addr, "guide.md::sec-5.para[1]");

            // --- D. Option 1B: Collapsible 1-line Prompt Bar below rendered ComfyUI images ---
            let sid = app.active_session_id.clone();
            let long_prompt = "A weathered brass lighthouse perched on wet basalt cliffs during a dramatic storm, glowing warm amber lantern light cutting through heavy fog and wind-swept ocean spray, moody twilight sky, 35mm cinema lens";
            let comfy_md = format!(
                "[![render.png](file:///tmp/render.png)](file:///tmp/render.png)\n\n*moss-quality • 1344×768 • 16:9 • seed 42 • 18.4s*\n\n```prompt\n{long_prompt}\n```\n"
            );
            let comfy_turn = app
                .store
                .append_turn(&sid, "assistant", &comfy_md, "", "ComfyUI (moss-quality)")
                .unwrap();
            app.turns.push(comfy_turn.clone());

            // Collapsed by default: image + metadata + clean quoted 1-line preview (no `+ Prompt` prefix!)
            let md_collapsed = app.build_transcript_markdown();
            assert!(md_collapsed.contains("moss-quality • 1344×768 • 16:9 • seed 42 • 18.4s"));
            assert!(md_collapsed.contains(&format!(
                "> [\"A weathered brass lighthouse"
            )));
            assert!(md_collapsed.contains(&format!(
                "…\"](jinrai://toggle-render-prompt/{})",
                comfy_turn.id
            )));
            assert!(!md_collapsed.contains("[+ Prompt"));
            assert!(md_collapsed.contains(&format!("jinrai://pull-card/{}", comfy_turn.id)));
            assert!(md_collapsed.contains(&format!("jinrai://copy-card/{}", comfy_turn.id)));
            assert!(md_collapsed.contains(&format!("jinrai://render-card/{}", comfy_turn.id)));
            assert!(
                !md_collapsed.contains("```prompt\nA weathered brass lighthouse"),
                "Rendered image prompt must stay collapsed by default so the image stays in view"
            );

            // Pull works even while collapsed
            app.handle_markdown_link_click(
                &format!("jinrai://pull-card/{}", comfy_turn.id),
                window,
                cx,
            );
            assert_eq!(app.prompt.input.read(cx).value().as_ref(), long_prompt);

            // Clicking toggle expands full ```prompt block in place, second click collapses it back
            app.handle_markdown_link_click(
                &format!("jinrai://toggle-render-prompt/{}", comfy_turn.id),
                window,
                cx,
            );
            let md_expanded = app.build_transcript_markdown();
            assert!(md_expanded.contains(&format!(
                "> [Hide](jinrai://toggle-render-prompt/{})",
                comfy_turn.id
            )));
            assert!(md_expanded.contains(&format!("```prompt\n{long_prompt}\n```")));

            app.handle_markdown_link_click(
                &format!("jinrai://toggle-render-prompt/{}", comfy_turn.id),
                window,
                cx,
            );
            let md_recollapsed = app.build_transcript_markdown();
            assert!(!md_recollapsed.contains("```prompt\nA weathered brass lighthouse"));
        });
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::test]
fn phase22_charts_diagrams_table_filter_sort_and_backup_history(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-phase22-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();
    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");

    std::fs::write(
        ws_dir.join("sales.csv"),
        "Region,Product,Revenue,Units\nWest,Espresso,1200,40\nEast,Latte,450,15\nWest,Mocha,800,25\nNorth,ColdBrew,1600,55\n",
    )
    .unwrap();

    std::fs::write(
        ws_dir.join("architecture.md"),
        "# Architecture\n\n```mermaid\nflowchart LR\n  Input[Prompt] --> Core[Jinrai Core]\n  Core --> UI[GPUI View]\n```\n\n```chart\ntype: bar\ntitle: Quarterly\nQ1: 120\nQ2: 185\n```\n",
    )
    .unwrap();

    let store = JinraiStore::open(&db_path).unwrap();
    let cfg = JinraiConfig::default();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.run_until_parked();
    cx.update_window(window_handle.into(), |_, window, cx| {
        // 1. Attach workspace and open sales.csv
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
            app.open_workspace_doc("sales.csv", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.try_find("jinrai-table-viewer").is_some());

        // 2. Non-destructive Sort (Asc) + Filter (`/filter region=west revenue > 500`)
        app_entity.update(cx, |app, cx| {
            app.toggle_table_sort_col(2, cx); // Revenue Asc
            assert_eq!(
                app.doc.table_sort,
                Some(TableSortSpec {
                    col_idx: 2,
                    dir: TableSortDir::Asc
                })
            );
            app.set_table_filter_query("region=west revenue > 500", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.try_find("jinrai-table-filter-bar").is_some());
        assert!(window.try_find("jinrai-table-filter-count").is_some());

        // 3. Interactive Chart Panel across ALL 5 chart types (`Bar`, `Line`, `Area`, `Pie`, `Scatter`)
        app_entity.update(cx, |app, cx| {
            app.run_chart_command("bar Product Revenue", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.try_find("jinrai-table-chart-panel").is_some());
        assert!(window.try_find("jinrai-table-bar-chart-wrap").is_some());

        for (kind, wrap_id) in [
            (ChartKind::Line, "jinrai-table-line-chart-wrap"),
            (ChartKind::Area, "jinrai-table-area-chart-wrap"),
            (ChartKind::Pie, "jinrai-table-pie-chart-wrap"),
            (ChartKind::Scatter, "jinrai-table-scatter-chart-wrap"),
        ] {
            app_entity.update(cx, |app, cx| {
                app.doc.table_chart_kind = kind;
                cx.notify();
            });
            window.render_frame(cx);
            assert!(
                window.try_find(wrap_id).is_some(),
                "expected chart container {wrap_id} for {kind:?}"
            );
        }

        // Save SVG + PNG & Moodboard pin
        app_entity.update(cx, |app, cx| {
            app.save_active_table_chart_to_workspace(false, false, cx);
            app.save_active_table_chart_to_workspace(true, true, cx);
        });
        assert!(ws_dir.join("charts/sales_scatter.svg").is_file());
        assert!(ws_dir.join("charts/sales_scatter.png").is_file());
        assert!(ws_dir.join(MOODBOARD_FILENAME).is_file());

        // 4. Open architecture.md (inline Mermaid + Chart) and export HTML (vector SVG) & PDF
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("architecture.md", Some(window), cx);
            let html_res = app.run_unified_export_command("html", Some(window), cx);
            assert!(html_res.is_ok(), "HTML export failed: {html_res:?}");
            let pdf_res = app.run_unified_export_command("pdf", Some(window), cx);
            assert!(pdf_res.is_ok(), "PDF export failed: {pdf_res:?}");
        });
        let exported_html = std::fs::read_to_string(ws_dir.join("architecture.html")).unwrap();
        assert!(exported_html.contains("<svg") && exported_html.contains("Jinrai Core"));
        assert!(ws_dir.join("architecture.pdf").is_file());

        // 5. Time-Travel Backup History: edit file with backup -> /history -> Restore -> /undo-edit
        write_workspace_file_with_source(
            &ws_dir,
            "architecture.md",
            "# Architecture v2\nUpdated body\n",
            true,
            BackupSource::AiEdit,
        )
        .unwrap();
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("architecture.md", Some(window), cx);
            app.open_doc_history(Some(window), cx);
        });
        window.render_frame(cx);
        assert!(app_entity.read(cx).doc.history_open);
        assert!(window.try_find("jinrai-doc-history-view").is_some());
        assert!(window.try_find("doc-history-restore-btn").is_some());

        // Restore snapshot -> reverts to v1 and creates Pre-Restore snapshot!
        app_entity.update(cx, |app, cx| {
            app.restore_selected_doc_history(Some(window), cx);
        });
        window.render_frame(cx);
        assert!(!app_entity.read(cx).doc.history_open);
        let after_restore = std::fs::read_to_string(ws_dir.join("architecture.md")).unwrap();
        assert!(after_restore.contains("flowchart LR"));

        // /undo-edit toggles cleanly back to v2 via the Pre-Restore snapshot!
        app_entity.update(cx, |app, cx| {
            app.undo_last_doc_edit(Some(window), cx);
        });
        let after_undo = std::fs::read_to_string(ws_dir.join("architecture.md")).unwrap();
        assert!(after_undo.contains("Architecture v2"));
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[gpui_kit::gpui::test]
fn xlsx_rendering_breadcrumbs_and_edit_yank_regression(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
    });
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let _guard = rt.enter();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai_xlsx_mac_reg_{}_{}",
        std::process::id(),
        ts
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // Build a real multi-sheet .xlsx with a sheet name containing spaces and `/` plus live formulas
    let wb = LoadedWorkbook {
        rel_path: "budget.xlsx".to_string(),
        kind: TableFileKind::Xlsx,
        delimited: None,
        sheets: vec![
            TableSheet::from_raw_rows(
                "Q1 2026 Budget".to_string(),
                vec![
                    vec![
                        CellValue::Text("Item".into()),
                        CellValue::Text("Cost".into()),
                        CellValue::Text("Revenue".into()),
                        CellValue::Text("Profit".into()),
                    ],
                    vec![
                        CellValue::Text("Alpha".into()),
                        CellValue::Number(1200.0),
                        CellValue::Number(3500.0),
                        CellValue::Formula {
                            expr: "=C2-B2".into(),
                            cached: "2300".into(),
                        },
                    ],
                    vec![
                        CellValue::Text("Beta".into()),
                        CellValue::Number(800.0),
                        CellValue::Number(2400.0),
                        CellValue::Formula {
                            expr: "=C3-B3".into(),
                            cached: "1600".into(),
                        },
                    ],
                ],
                true,
            ),
            TableSheet::from_raw_rows(
                "Summary".to_string(),
                vec![
                    vec![CellValue::Text("Metric".into()), CellValue::Text("Value".into())],
                    vec![CellValue::Text("Status".into()), CellValue::Text("Green".into())],
                ],
                true,
            ),
        ],
        total_bytes: 0,
        parse_ms: 0.0,
    };
    let xlsx_bytes = jinrai_core::write_workbook_xlsx_bytes(&wb).unwrap();
    std::fs::write(ws_dir.join("budget.xlsx"), xlsx_bytes).unwrap();
    std::fs::write(ws_dir.join("broken.xlsx"), b"not-a-valid-zip-xlsx").unwrap();

    let db_path = tmp_dir.join("jinrai.db");
    let cfg_path = tmp_dir.join("config.toml");
    let store = JinraiStore::open(&db_path).unwrap();
    let cfg = JinraiConfig::default();

    let mut app_entity: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1280.), px(800.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity.unwrap();

    cx.run_until_parked();
    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
            app.open_workspace_doc("budget.xlsx", Some(window), cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);

        // 1. XLSX viewer renders with real non-zero geometry, even when Rich is toggled OFF
        assert!(window.find("jinrai-table-viewer").visible());
        let rows_bounds = window.find("jinrai-table-rows").bounds();
        assert!(
            f32::from(rows_bounds.size.height) > 100.0 && f32::from(rows_bounds.size.width) > 200.0,
            "XLSX table grid must have non-zero viewport bounds, got {rows_bounds:?}"
        );
        window.press("ctrl-shift-r", cx);
        window.render_frame(cx);
        assert!(
            !app_entity.read(cx).results.markdown_formatted,
            "Rich toggle should now be OFF"
        );
        assert!(
            window.find("jinrai-table-viewer").visible(),
            "Binary .xlsx must remain rendered in Table Viewer even when Rich is OFF"
        );
        assert!(
            window.try_find("table-pluck-btn").is_some(),
            "Table Yank button must remain visible for .xlsx even when Rich is OFF"
        );
        window.press("ctrl-shift-r", cx);
        window.render_frame(cx);

        // 2. Interactive `::` Breadcrumb on Row 1 + Polarized Action Strip on Row 2:
        //    Pickers (`ws-doc-select`, `table-sheet-select`) & pane controls (`doc-expand-btn`) live
        //    on Row 1 (`jinrai-doc-breadcrumb-bar`); Prompt-transfer (`doc-breadcrumb-pin-btn`) sits
        //    left and Doc utilities (`ws-doc-history-btn`) sit right on Row 2 (`jinrai-doc-header-bar`).
        let bar_b = window.find("jinrai-doc-breadcrumb-bar").bounds();
        let trig_b = window.find("jinrai-doc-breadcrumb-trigger").bounds();
        let ws_sel_b = window.find("ws-doc-select").bounds();
        let sheet_sel_b = window.find("table-sheet-select").bounds();
        let expand_b = window.find("doc-expand-btn").bounds();
        let hdr2_b = window.find("jinrai-doc-header-bar").bounds();
        let pin_b = window.find("doc-breadcrumb-pin-btn").bounds();
        let hist_b = window.find("ws-doc-history-btn").bounds();
        assert!(
            f32::from(trig_b.size.width) >= 120.0 && trig_b.right() <= bar_b.right() + px(1.0),
            "Header breadcrumb trigger must have readable width inside bar: trig={trig_b:?}, bar={bar_b:?}"
        );
        assert!(
            ws_sel_b.origin.y >= bar_b.origin.y - px(1.0)
                && ws_sel_b.bottom() <= bar_b.bottom() + px(1.0)
                && sheet_sel_b.origin.y >= bar_b.origin.y - px(1.0)
                && expand_b.origin.y >= bar_b.origin.y - px(1.0),
            "Interactive pickers and expand control must sit on Row 1 breadcrumb bar: bar={bar_b:?}, ws={ws_sel_b:?}, sheet={sheet_sel_b:?}, expand={expand_b:?}"
        );
        assert!(
            pin_b.origin.y >= hdr2_b.origin.y - px(1.0)
                && hist_b.origin.y >= hdr2_b.origin.y - px(1.0)
                && pin_b.origin.x < hist_b.origin.x,
            "Prompt-transfer actions must sit left of Doc utilities on Row 2: hdr2={hdr2_b:?}, pin={pin_b:?}, hist={hist_b:?}"
        );
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_address().0,
            r#"budget.xlsx::["Q1 2026 Budget"]"#
        );
        // At sheet depth (1), no phantom column chip should appear, and Row 1 stays single-line
        assert!(
            window.try_find("jinrai-doc-subfocus-chip").is_none(),
            "Sheet-level focus must not display a stale column chip"
        );
        assert!(
            trig_b.size.height <= px(32.0)
                && (f32::from(ws_sel_b.origin.y) - f32::from(sheet_sel_b.origin.y)).abs() <= 1.0,
            "Tightened Row 1 breadcrumb trigger must stay single-line (no wrapping): trig={trig_b:?}, ws={ws_sel_b:?}, sheet={sheet_sel_b:?}"
        );

        // Click row #1 -> breadcrumb must immediately reflect row[1] and show sub-focus chip!
        window.click("table-row-num-0", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-doc-subfocus-chip").visible());
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_address().0,
            r#"budget.xlsx::["Q1 2026 Budget"].row[1]"#
        );

        // Clicking Waypoints icon inserts the exact canonical `@` address into the Prompt!
        window.click("jinrai-doc-breadcrumb-icon", cx);
        window.render_frame(cx);
        assert!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .value()
                .contains(r#"budget.xlsx::["Q1 2026 Budget"].row[1]"#),
            "Clicking Waypoints icon must insert canonical focused dataspace path into Prompt"
        );
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(String::new(), 0, false, window, cx);
        });

        // Click column header Cost -> breadcrumb must reflect column[cost] AND clicking the leaf
        // chip inserts the FULL leaf address (`...column[cost]`), never truncated to its parent!
        window.click("table-col-hdr-1", cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-doc-subfocus-chip").visible());
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_address().0,
            r#"budget.xlsx::["Q1 2026 Budget"].column[cost]"#
        );
        window.click("jinrai-doc-subfocus-chip", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            r#"budget.xlsx::["Q1 2026 Budget"].column[cost]"#,
            "Clicking column[cost] leaf chip must insert the exact column leaf address into Prompt"
        );
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(String::new(), 0, false, window, cx);
        });

        // Even if dataspace_depth was 0, clicking a row immediately restores breadcrumb visibility
        app_entity.update(cx, |app, _| {
            app.workspace.dataspace_depth = 0;
        });
        window.click("table-row-num-0", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_address().0,
            r#"budget.xlsx::["Q1 2026 Budget"].row[1]"#
        );

        // 3. Bare `/yank` yanks the currently focused row into Prompt!
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("/yank", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).workspace.editing_snippet.is_some(),
            "Bare `/yank` must yank the focused table row into Prompt"
        );
        assert!(
            app_entity.read(cx).prompt.input.read(cx).value().contains("Alpha"),
            "Yanked row must contain Alpha"
        );
        // Clicking `Commit & Ask…` commits to disk, exits edit mode, pre-fills the canonical
        // structural address with trailing space, and places the cursor at the end ready to type!
        window.click("ws-edit-discuss-btn", cx);
        window.render_frame(cx);
        assert!(app_entity.read(cx).workspace.editing_snippet.is_none());
        let ask_val = app_entity.read(cx).prompt.input.read(cx).value().to_string();
        assert_eq!(ask_val, r#"budget.xlsx::["Q1 2026 Budget"].row[1] "#);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).cursor(),
            ask_val.len()
        );
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(String::new(), 0, false, window, cx);
        });
        window.render_frame(cx);

        // 4. Binary `.xlsx` guard: a rogue `jinrai-file` XML proposal targeting `budget.xlsx`
        //    MUST be blocked (never staged as a diff or written as raw text over the binary ZIP!).
        let xlsx_bytes_before = std::fs::read(ws_dir.join("budget.xlsx")).unwrap();
        app_entity.update(cx, |app, cx| {
            app.propose_or_apply_ws_writes(
                vec![ProposedFileWrite {
                    rel_path: "budget.xlsx".to_string(),
                    new_content: "<?xml version=\"1.0\"?><Workbook/>".to_string(),
                }],
                cx,
            );
        });
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).workspace.pending_approvals.is_empty(),
            "Rogue jinrai-file targeting binary .xlsx must NEVER stage an approval diff"
        );
        assert_eq!(
            std::fs::read(ws_dir.join("budget.xlsx")).unwrap(),
            xlsx_bytes_before,
            "Binary budget.xlsx bytes must remain untouched"
        );

        // 5. 1-Click Error Card Restore + Zero-LLM Natural-Language Rollback + Structured AI Fix button:
        //    Corrupt budget.xlsx on disk (an intact backup already exists from the Commit & Ask step!)
        std::fs::write(ws_dir.join("budget.xlsx"), b"<Workbook>corrupt</Workbook>").unwrap();
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("budget.xlsx", Some(window), cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-table-error").visible());
        assert!(window.find("table-error-restore-btn").visible());
        assert!(
            window.try_find("table-error-ai-fix-btn").is_none(),
            "Binary .xlsx error card must NOT offer AI syntax fix"
        );

        // Click `Restore Last Backup` -> restores valid binary XLSX and re-renders Table Viewer!
        window.click("table-error-restore-btn", cx);
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(window.find("jinrai-table-viewer").visible());

        // Corrupt again, then type natural-language `"roll back budget.xlsx"` -> 0-token Rust restore!
        std::fs::write(ws_dir.join("budget.xlsx"), b"<Workbook>corrupt2</Workbook>").unwrap();
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("budget.xlsx", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-table-error").visible());
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at_end("roll back budget.xlsx".to_string(), true, window, cx);
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(!app_entity.read(cx).llm.busy);
        assert!(window.find("jinrai-table-viewer").visible());
        assert!(
            app_entity
                .read(cx)
                .turns
                .last()
                .is_some_and(|t| t.content.contains("Rolled back `budget.xlsx`")),
            "Natural-language rollback must post a 0-token confirmation turn in Results"
        );

        // Broken structured JSON shows 1-click `Ask AI to Fix` button beside invalid badge
        std::fs::write(ws_dir.join("broken.json"), "{\n  \"a\" 1\n}\n").unwrap();
        app_entity.update(cx, |app, cx| {
            app.refresh_workspace_files();
            app.open_workspace_doc("broken.json", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.find("structured-error-ai-fix-btn").visible());

        // History sanitizer MUST strip poisonous `jinrai-file path="...xlsx"` XML dumps so
        // earlier broken turns can never few-shot-contaminate subsequent LLM edits!
        let poisoned = "I bumped B8.\n\n```jinrai-file path=\"business_plan_budget.xlsx\"\n<?xml version=\"1.0\"?>\n<Workbook/>\n```\n";
        let cleaned_hist = sanitize_historical_assistant_turn(poisoned);
        assert!(!cleaned_hist.contains("<Workbook"), "got: {cleaned_hist}");
        assert!(cleaned_hist.contains("jinrai-table"));

        // 6. Universal Double-Click-to-Yank across ALL editable document types (XLSX, JSON, Markdown):
        let dispatch_dbl = |id: &str, window: &mut Window, cx: &mut App| {
            let b = window.find(SharedString::from(id.to_string())).bounds();
            let pt = point(
                b.origin.x + b.size.width * 0.5,
                b.origin.y + b.size.height * 0.5,
            );
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: pt,
                    modifiers: Default::default(),
                    click_count: 2,
                    first_mouse: false,
                }),
                cx,
            );
            window.render_frame(cx);
        };

        // 6a. XLSX cell & column header double-click yanks directly into Prompt editor!
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("budget.xlsx", Some(window), cx);
        });
        window.render_frame(cx);
        dispatch_dbl("doc-tbl-c-0-1", window, cx);
        assert!(
            matches!(
                app_entity.read(cx).workspace.editing_snippet,
                Some(ActiveSnippetEdit::Table(TableSnippetTarget::Cell { .. }))
            ),
            "Double-clicking an XLSX cell must yank that cell for editing"
        );
        window.press("ctrl-l", cx);
        window.render_frame(cx);

        dispatch_dbl("table-col-hdr-1", window, cx);
        assert!(
            matches!(
                app_entity.read(cx).workspace.editing_snippet,
                Some(ActiveSnippetEdit::Table(TableSnippetTarget::Column { .. }))
            ),
            "Double-clicking an XLSX column header must yank that column for editing"
        );
        window.press("ctrl-l", cx);
        window.render_frame(cx);

        // 6b. Structured JSON line double-click yanks the node/key for surgical splice editing!
        std::fs::write(
            ws_dir.join("cfg.json"),
            "{\n  \"port\": 8080,\n  \"host\": \"localhost\"\n}\n",
        )
        .unwrap();
        app_entity.update(cx, |app, cx| {
            app.refresh_workspace_files();
            app.open_workspace_doc("cfg.json", Some(window), cx);
        });
        window.render_frame(cx);
        dispatch_dbl("structured-line-2", window, cx);
        assert!(
            matches!(
                app_entity.read(cx).workspace.editing_snippet,
                Some(ActiveSnippetEdit::Structured(_))
            ),
            "Double-clicking a structured JSON line must yank that node for editing"
        );
        assert!(app_entity.read(cx).prompt.input.read(cx).value().contains("8080"));
        window.press("ctrl-l", cx);
        window.render_frame(cx);

        // 6c. Markdown document double-click yanks full doc (or focused section) into Prompt!
        std::fs::write(
            ws_dir.join("note.md"),
            "# Intro\n\nHello double click world.\n",
        )
        .unwrap();
        app_entity.update(cx, |app, cx| {
            app.refresh_workspace_files();
            app.open_workspace_doc("note.md", Some(window), cx);
        });
        window.render_frame(cx);
        dispatch_dbl("jinrai-doc-text-surface", window, cx);
        assert_eq!(
            app_entity.read(cx).workspace.editing_file.as_deref(),
            Some("note.md"),
            "Double-clicking a Markdown document must yank it into Prompt for editing"
        );
        assert!(
            app_entity
                .read(cx)
                .prompt
                .input
                .read(cx)
                .value()
                .contains("Hello double click world.")
        );
        window.press("ctrl-l", cx);
        window.render_frame(cx);

        // 4. `/yank budget.xlsx` (bare filename without `::`) opens the Prompt Table Editor!
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("/yank budget.xlsx", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).doc.active_table_editor.is_some(),
            "`/yank budget.xlsx` must open the Prompt Table Editor"
        );
        app_entity.update(cx, |app, cx| {
            app.cancel_table_editor(Some(window), cx);
        });
        window.render_frame(cx);

        // 5. `/edit ["Q1 / Q2 Budget"]` (quoted sheet name containing `/`) opens Table Editor instead of failing!
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(r#"/edit ["Q1 2026 Budget"]"#, window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).doc.active_table_editor.is_some(),
            "`/edit [\"Q1 / Q2 Budget\"]` must recognize quoted sheet name with `/` and open Table Editor"
        );
        app_entity.update(cx, |app, cx| {
            app.cancel_table_editor(Some(window), cx);
        });
        window.render_frame(cx);

        // 6. `/yank budget.xlsx::["Q1 / Q2 Budget"].row[2]` jumps & yanks row 2 cleanly!
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(r#"/yank budget.xlsx::["Q1 2026 Budget"].row[2]"#, window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).workspace.editing_snippet.is_some()
                && app_entity.read(cx).prompt.input.read(cx).value().contains("Beta"),
            "`/yank budget.xlsx::[\"Q1 / Q2 Budget\"].row[2]` must yank row 2 (Beta)"
        );
        window.press("ctrl-l", cx);
        window.render_frame(cx);

        // 7. Corrupt `.xlsx` shows a visible diagnostic error banner instead of blank/stale doc!
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("broken.xlsx", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(
            window.try_find("jinrai-table-error").is_some(),
            "Corrupt .xlsx must show visible jinrai-table-error banner"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn xlsx_history_purges_poisoned_and_hollow_turns_and_missing_patch_triggers_repair() {
    let mk_turn = |id: &str, role: &str, content: &str| TurnRecord {
        id: id.to_string(),
        session_id: "s1".to_string(),
        seq: 0,
        role: role.to_string(),
        content: content.to_string(),
        thinking: String::new(),
        model: "qwen3.6".to_string(),
        kind: TurnKind::Chat,
        images: Vec::new(),
        created_at: String::new(),
    };

    let turns = vec![
        // Good normal chat turn — MUST be kept
        mk_turn("u0", "user", "What is this workbook about?"),
        mk_turn("a0", "assistant", "It tracks 12-month revenue projections."),
        // Poisoned XML `jinrai-file` turn for `.xlsx` — BOTH user and assistant MUST be dropped
        mk_turn("u1", "user", "business_plan_budget.xlsx::Projections.cell[B8] add 1"),
        mk_turn(
            "a1",
            "assistant",
            "I've bumped **Projections → B8** from 0 to 1.\n```jinrai-file path=\"business_plan_budget.xlsx\"\n<?xml version=\"1.0\"?><Workbook></Workbook>\n```",
        ),
        // Hollow bare-prose reply (no patch block at all!) — BOTH user and assistant MUST be dropped
        mk_turn("u2", "user", "business_plan_budget.xlsx::Projections.cell[B6] add 2"),
        mk_turn(
            "a2",
            "assistant",
            "I've bumped **Projections → B6** from 0 to 2.",
        ),
        // Clarifying question from assistant — MUST be kept
        mk_turn("u3", "user", "business_plan_budget.xlsx::Projections.cell[B7] update it"),
        mk_turn(
            "a3",
            "assistant",
            "What value would you like me to set for Projections!B7?",
        ),
        // Current active prompt
        mk_turn("u4", "user", "business_plan_budget.xlsx::Projections.cell[B6] add 2"),
    ];

    let msgs = build_llm_context_messages(&turns, None);
    let contents: Vec<&str> = msgs.iter().map(|m| m.content.as_str()).collect();
    assert_eq!(
        contents.len(),
        5,
        "Expected good chat (2) + clarifying Q (2) + current prompt (1), got: {contents:#?}"
    );
    assert!(contents.contains(&"What is this workbook about?"));
    assert!(contents.contains(&"What value would you like me to set for Projections!B7?"));
    assert!(
        !contents.iter().any(|c| c.contains("from 0 to 1") || c.contains("from 0 to 2") || c.contains("<Workbook")),
        "Poisoned XML and hollow prose turns MUST NOT leak into LLM context history!"
    );

    // Verify slice-only table context injects exact live Projections!B6 = 69500
    let sheet = TableSheet::from_raw_rows(
        "Projections".to_string(),
        vec![
            vec![CellValue::Text("Month".into()), CellValue::Text("Revenue".into())],
            vec![CellValue::Text("2026-01".into()), CellValue::Number(42000.0)],
            vec![CellValue::Text("2026-02".into()), CellValue::Number(46500.0)],
            vec![CellValue::Text("2026-03".into()), CellValue::Number(53800.0)],
            vec![CellValue::Text("2026-04".into()), CellValue::Number(61200.0)],
            vec![CellValue::Text("2026-05".into()), CellValue::Number(69500.0)],
            vec![CellValue::Text("2026-06".into()), CellValue::Number(78400.0)],
        ],
        true,
    );
    let wb = LoadedWorkbook {
        rel_path: "business_plan_budget.xlsx".into(),
        kind: TableFileKind::Xlsx,
        delimited: None,
        sheets: vec![sheet],
        total_bytes: 0,
        parse_ms: 0.0,
    };
    let live_ctx = build_table_context_for_llm(
        &wb,
        0,
        "business_plan_budget.xlsx::Projections.cell[B6] add 2",
        60,
        true,
    );
    assert!(live_ctx.contains("Projections!B6"));
    assert!(live_ctx.contains("69500"));
    assert!(
        !live_ctx.contains("#### Full Data"),
        "Addressed :: cell prompt must stay strictly slice-only"
    );

    // Missing patch on writable table MUST trigger ValidatorRepair instead of being silently swallowed
    let repair = crate::llm::detect_missing_edit_patch_repair(
        Some("business_plan_budget.xlsx"),
        Some("Projections".into()),
        "business_plan_budget.xlsx::Projections.cell[B6] add 2",
        "I've bumped **Projections → B6** from 0 to 2.",
        Some(&live_ctx),
        None,
    )
    .expect("bare-prose reply on armed table edit must trigger PendingValidatorRepair");
    assert_eq!(repair.kind, ValidatorRepairKind::TablePatch);
    assert_eq!(repair.rel_path, "business_plan_budget.xlsx");
    assert_eq!(repair.target.as_deref(), Some("Projections"));
    assert_eq!(
        repair.user_prompt.as_deref(),
        Some("business_plan_budget.xlsx::Projections.cell[B6] add 2")
    );
    assert!(repair.live_context.as_deref().unwrap().contains("69500"));

    // Repair prompt for `jinrai-table` must use `sheet="Projections"`, NOT `target="Projections"`
    let rp = build_validator_repair_prompt(
        &repair.rel_path,
        repair.target.as_deref(),
        repair.kind.block_tag(),
        &repair.error_msg,
        &repair.failed_block,
    );
    assert!(rp.contains(r#"path="business_plan_budget.xlsx" sheet="Projections""#));

    // Missing patch on structured JSON MUST trigger StructuredSplice repair
    let json_repair = crate::llm::detect_missing_edit_patch_repair(
        Some("config.json"),
        None,
        "config.json::server.port change to 8080",
        "Updated server.port to 8080.",
        None,
        Some("live json ctx"),
    )
    .expect("bare-prose reply on armed JSON edit must trigger PendingValidatorRepair");
    assert_eq!(json_repair.kind, ValidatorRepairKind::StructuredSplice);
    assert_eq!(json_repair.live_context.as_deref(), Some("live json ctx"));

    // Negative invariants: clarifying question or explicit no-change must NOT trigger repair
    assert!(
        crate::llm::detect_missing_edit_patch_repair(
            Some("business_plan_budget.xlsx"),
            Some("Projections".into()),
            "business_plan_budget.xlsx::Projections.cell[B6] update it",
            "Which value should B6 be updated to?",
            Some(&live_ctx),
            None,
        )
        .is_none()
    );
    assert!(
        crate::llm::detect_missing_edit_patch_repair(
            Some("business_plan_budget.xlsx"),
            Some("Projections".into()),
            "business_plan_budget.xlsx::Projections.cell[B6] set to 69500",
            "B6 is already 69500, so no changes needed.",
            Some(&live_ctx),
            None,
        )
        .is_none()
    );
}

#[test]
fn collapsible_edit_blocks_pretty_format_and_token_highlighting() {
    let mut expanded = std::collections::HashSet::new();

    // 1. `jinrai-table` starts collapsed with compact non-pretty summary + toggle link
    let table_reply = "Updated Projections!B6.\n\n```jinrai-table path=\"business_plan_budget.xlsx\" sheet=\"Projections\"\n{\"ops\":[{\"op\":\"set_cell\",\"cell\":\"B6\",\"value\":69502}]}\n```";
    let collapsed = format_turn_data_blocks_for_display("t42", table_reply, &expanded);
    assert!(
        collapsed.contains(
            "> [+ Table Patch · business_plan_budget.xlsx (Projections) · set B6 = 69502](jinrai://toggle-edit-block/t42:0)"
        ),
        "Collapsed table patch must show compact summary toggle, got:\n{collapsed}"
    );
    assert!(
        collapsed.contains("`{\"ops\":[{\"op\":\"set_cell\",\"cell\":\"B6\",\"value\":69502}]}`"),
        "Collapsed state must show compact non-pretty inline preview"
    );
    assert!(
        !collapsed.contains("```json"),
        "Collapsed table patch must NOT render the expanded code fence yet"
    );

    // 2. When expanded, renders pretty-formatted multi-line JSON inside ```json for Tree-Sitter color coding
    expanded.insert("t42:0".to_string());
    let exp_out = format_turn_data_blocks_for_display("t42", table_reply, &expanded);
    assert!(
        exp_out.contains(
            "> [- Hide Table Patch · business_plan_budget.xlsx (Projections) · set B6 = 69502](jinrai://toggle-edit-block/t42:0)"
        ),
        "Expanded table patch must show Hide toggle, got:\n{exp_out}"
    );
    assert!(
        exp_out.contains("```json\n{\n  \"ops\": ["),
        "Expanded table patch must be pretty-formatted JSON inside ```json fence, got:\n{exp_out}"
    );

    // 3. `jinrai-splice` for YAML starts collapsed and expands as ```yaml
    let splice_reply = "```jinrai-splice path=\"settings.yaml\" target=\"server.port\"\nport: 8080\ntls: true\n```";
    let sp_collapsed = format_turn_data_blocks_for_display("t99", splice_reply, &expanded);
    assert!(sp_collapsed.contains("[+ Splice · settings.yaml → server.port](jinrai://toggle-edit-block/t99:0)"));
    expanded.insert("t99:0".to_string());
    let sp_expanded = format_turn_data_blocks_for_display("t99", splice_reply, &expanded);
    assert!(sp_expanded.contains("```yaml\nport: 8080\ntls: true\n```"));

    // 4. Standalone minified ```json block stays inline and auto-pretty-formats
    let raw_json = "Here is the payload:\n```json\n{\"region\":\"West\",\"revenue\":69502,\"active\":true}\n```";
    let pretty_json = format_turn_data_blocks_for_display("t5", raw_json, &expanded);
    assert!(
        pretty_json.contains("```json\n{\n  \"active\": true,\n  \"region\": \"West\",\n  \"revenue\": 69502\n}\n```")
            || pretty_json.contains("```json\n{\n  \"region\": \"West\""),
        "Standalone minified JSON fence must auto-pretty-format, got:\n{pretty_json}"
    );

    // 5. Unclosed streaming fence passes through untouched (zero flicker)
    let streaming = "Working...\n```jinrai-table path=\"budget.xlsx\"\n{\"ops\":[";
    assert_eq!(
        format_turn_data_blocks_for_display("t6", streaming, &expanded),
        streaming
    );

    // 6. Yanked minified JSON snippet auto-pretty-formats; multi-line stays untouched
    let yanked_min = maybe_pretty_format_yanked_snippet(
        "  \"server\": {\"host\":\"127.0.0.1\",\"port\":8080,\"tls\":true},",
        StructuredFormat::Json,
    );
    assert!(yanked_min.contains("  \"server\": {\n"));
    assert!(yanked_min.ends_with(','));
    let already_multi = "{\n  \"a\": 1\n}";
    assert_eq!(
        maybe_pretty_format_yanked_snippet(already_multi, StructuredFormat::Json),
        already_multi
    );

    // 7. Token-level structured line highlighter produces strictly ordered non-overlapping in-bounds spans
    let c = gpui_kit::gpui::hsla(0.5, 0.5, 0.5, 1.0);
    for (fmt, sample) in [
        (StructuredFormat::Json, r#"  {"op": "set_cell", "cell": "B6", "value": 69502, "ok": true, "note": "café → 🚀"}"#),
        (StructuredFormat::Yaml, "  - port: 8080 # local port — café"),
        (StructuredFormat::Toml, "timeout = 30 # seconds — 🚀"),
        (StructuredFormat::Xml, r#"  <item id="42" active="true">Café → 🚀</item>"#),
    ] {
        let spans = compute_structured_line_highlights(sample, fmt, c, c, c, c, c, c);
        assert!(spans.len() >= 3, "Expected multi-token highlights for {fmt:?}");
        let mut prev_end = 0usize;
        for (r, _) in spans {
            assert!(r.start >= prev_end && r.start < r.end && r.end <= sample.len());
            prev_end = r.end;
        }
    }
}

/// Full end-to-end GPUI + live HTTP mock Ollama streaming test covering the entire document
/// editing lifecycle across `.xlsx`, `.json`, and `.md` through real `Ctrl+Enter` dispatch,
/// `StreamDelta::Done`, collapsed→expanded pretty edit toggles, missing-patch Validator Repair
/// retry, binary `.xlsx` protection against XML `jinrai-file`, `Alt+Y` approval with disk + ZIP
/// verification, and zero-LLM natural-language rollback!
#[gpui_kit::test]
fn e2e_doc_editing_xlsx_json_markdown_repair_and_rollback_pipeline(cx: &mut TestAppContext) {
    cx.background_executor.allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    // Queued replies strictly for POST /api/chat (background /api/tags, /api/ps, /api/show get {} 200 OK)
    let mock_replies: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::from([
            // 1. Valid surgical `jinrai-table` patch for Projections!B6 (69500 + 2 = 69502)
            "Updated **Projections!B6** to 69502.\n\n```jinrai-table path=\"budget.xlsx\" sheet=\"Projections\"\n{\"ops\":[{\"op\":\"set_cell\",\"cell\":\"B6\",\"value\":69502}]}\n```".to_string(),
            // 2. Hollow bare-prose reply (NO patch block!) for Projections!B7 -> triggers missing-patch ValidatorRepair!
            "I've bumped **Projections → B7** from 78400 to 78405.".to_string(),
            // 3. Clean 1-shot repair reply (using ```json fallback fence!) fixing Projections!B7
            "```json\n{\"sheet\":\"Projections\",\"ops\":[{\"op\":\"set_cell\",\"cell\":\"B7\",\"value\":78405}]}\n```".to_string(),
            // 4. Broken XML `jinrai-file` targeting binary `.xlsx` -> MUST be blocked & routed to ValidatorRepair!
            "Here is the updated workbook:\n```jinrai-file path=\"budget.xlsx\"\n<?xml version=\"1.0\"?><Workbook><Worksheet ss:Name=\"Projections\"/></Workbook>\n```".to_string(),
            // 5. Surgical `jinrai-splice` on `config.json` target="server.port"
            "Updated port to 9090.\n\n```jinrai-splice path=\"config.json\" target=\"server.port\"\n9090\n```".to_string(),
            // 6. Markdown `jinrai-file` edit on `notes.md`
            "Tightened the summary.\n\n```jinrai-file path=\"notes.md\"\n# Summary\nCrisp release plan.\n```".to_string(),
        ])));
    let captured_chat_requests: std::sync::Arc<std::sync::Mutex<Vec<String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mock_port = listener.local_addr().unwrap().port();
    let mock_url = format!("http://127.0.0.1:{mock_port}");
    let replies_srv = mock_replies.clone();
    let reqs_srv = captured_chat_requests.clone();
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
                        if expected_len.is_none() && header_end.is_some() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let req_line = header_end
                .map(|he| String::from_utf8_lossy(&buf[..he]).lines().next().unwrap_or("").to_string())
                .unwrap_or_default();
            if !req_line.contains("/api/chat") {
                let body = "{\"models\":[]}";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
                continue;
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
            let chunk2 = "{\"model\":\"mock-llm\",\"message\":{\"role\":\"assistant\",\"content\":\"\"},\"done\":true,\"prompt_eval_count\":42,\"eval_count\":18}";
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
        "jinrai-e2e-doc-edit-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // Seed real multi-sheet `.xlsx`, `.json`, and `.md` files on disk
    let projections = TableSheet::from_raw_rows(
        "Projections".to_string(),
        vec![
            vec![
                CellValue::Text("Month".into()),
                CellValue::Text("Revenue".into()),
                CellValue::Text("COGS".into()),
                CellValue::Text("Gross Profit".into()),
            ],
            vec![
                CellValue::Text("2026-01".into()),
                CellValue::Number(42000.0),
                CellValue::Number(15000.0),
                CellValue::Formula { expr: "=B2-C2".into(), cached: "27000".into() },
            ],
            vec![
                CellValue::Text("2026-02".into()),
                CellValue::Number(46500.0),
                CellValue::Number(17000.0),
                CellValue::Formula { expr: "=B3-C3".into(), cached: "29500".into() },
            ],
            vec![
                CellValue::Text("2026-03".into()),
                CellValue::Number(53800.0),
                CellValue::Number(19000.0),
                CellValue::Formula { expr: "=B4-C4".into(), cached: "34800".into() },
            ],
            vec![
                CellValue::Text("2026-04".into()),
                CellValue::Number(61200.0),
                CellValue::Number(21000.0),
                CellValue::Formula { expr: "=B5-C5".into(), cached: "40200".into() },
            ],
            vec![
                CellValue::Text("2026-05".into()),
                CellValue::Number(69500.0),
                CellValue::Number(23500.0),
                CellValue::Formula { expr: "=B6-C6".into(), cached: "46000".into() },
            ],
            vec![
                CellValue::Text("2026-06".into()),
                CellValue::Number(78400.0),
                CellValue::Number(25800.0),
                CellValue::Formula { expr: "=B7-C7".into(), cached: "52600".into() },
            ],
        ],
        true,
    );
    let assumptions = TableSheet::from_raw_rows(
        "Assumptions".to_string(),
        vec![
            vec![CellValue::Text("Metric".into()), CellValue::Text("Value".into())],
            vec![CellValue::Text("Bag Price".into()), CellValue::Number(14.5)],
        ],
        true,
    );
    let mut seed_wb = LoadedWorkbook {
        rel_path: "budget.xlsx".into(),
        kind: TableFileKind::Xlsx,
        delimited: None,
        sheets: vec![projections, assumptions],
        total_bytes: 0,
        parse_ms: 0.0,
    };
    seed_wb.recalculate_all_formulas();
    write_workbook_file_with_backup(&ws_dir, "budget.xlsx", &seed_wb, false).unwrap();

    std::fs::write(
        ws_dir.join("config.json"),
        "{\n  \"server\": {\n    \"host\": \"127.0.0.1\",\n    \"port\": 8080,\n    \"tls\": false\n  }\n}\n",
    )
    .unwrap();
    std::fs::write(
        ws_dir.join("notes.md"),
        "# Summary\nDraft release plan with extra filler words.\n",
    )
    .unwrap();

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
        .create_session("E2EDocEdit", &mock_url, "mock-llm")
        .unwrap();
    store
        .update_session_workspace(
            &sess.id,
            Some(&ws_dir.to_string_lossy()),
            false, // Approval mode (NOT YOLO)
            Some("budget.xlsx"),
        )
        .unwrap();
    // Seed poisoned historical turns (broken XML `jinrai-file` + hollow bare-prose reply)
    // to prove end-to-end that history contamination NEVER reaches the live LLM!
    store
        .append_turn(&sess.id, "user", "budget.xlsx::Projections.cell[B5] add 1", "", "")
        .unwrap();
    store
        .append_turn(
            &sess.id,
            "assistant",
            "I've bumped **Projections → B5** from 0 to 1.\n```jinrai-file path=\"budget.xlsx\"\n<?xml version=\"1.0\"?><Workbook/>\n```",
            "",
            "mock-llm",
        )
        .unwrap();
    store
        .append_turn(&sess.id, "user", "budget.xlsx::Projections.cell[B4] add 1", "", "")
        .unwrap();
    store
        .append_turn(
            &sess.id,
            "assistant",
            "I've bumped **Projections → B4** from 0 to 1.",
            "",
            "mock-llm",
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

    let wait_llm_idle = |cx: &mut TestAppContext| {
        for _ in 0..250 {
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(12));
            let busy = cx.read(|cx| app_entity.read(cx).llm.busy);
            if !busy {
                break;
            }
        }
        cx.run_until_parked();
    };

    // Wait for initial open_workspace_doc("budget.xlsx") async parse
    cx.run_until_parked();
    std::thread::sleep(std::time::Duration::from_millis(80));
    cx.run_until_parked();

    // ── SCENARIO 1: `.xlsx` surgical cell edit via `::` address, slice-only context, poisoned
    // history purged, collapsed -> expanded pretty JSON toggle, and `Alt+Y` approve to disk!
    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("budget.xlsx", Some(window), cx);
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("budget.xlsx::Projections.cell[B6] add 2", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("ctrl-enter", cx);
    })
    .unwrap();
    wait_llm_idle(cx);

    {
        let reqs = captured_chat_requests.lock().unwrap();
        assert_eq!(reqs.len(), 1, "Expected exactly 1 /api/chat request for scenario 1");
        assert!(
            reqs[0].contains("Projections!B6") && reqs[0].contains("69500"),
            "System prompt must inject exact live Projections!B6 = 69500"
        );
        assert!(
            !reqs[0].contains("#### Full Data"),
            "Addressed :: cell prompt must stay strictly slice-only"
        );
        assert!(
            !reqs[0].contains("<Workbook") && !reqs[0].contains("from 0 to 1"),
            "Poisoned XML and hollow bare-prose turns MUST be purged from LLM chat history!"
        );
    }

    cx.update_window(window_handle.into(), |_, window, cx| {
        let (pending_len, tid, md_collapsed) = app_entity.read_with(cx, |app, _| {
            let tid = app.turns.last().unwrap().id.clone();
            (
                app.workspace.pending_approvals.len(),
                tid,
                app.build_transcript_markdown(),
            )
        });
        assert_eq!(pending_len, 1, "Valid jinrai-table patch must queue 1 approval diff");
        assert!(
            md_collapsed.contains(&format!(
                "[+ Table Patch · budget.xlsx (Projections) · set B6 = 69502](jinrai://toggle-edit-block/{tid}:0)"
            )),
            "Edit snippet must start collapsed with compact summary toggle"
        );
        assert!(
            !md_collapsed.contains("```json\n{"),
            "Edit snippet must NOT render expanded pretty JSON before user clicks toggle"
        );

        // Expand edit snippet via real link handler -> pretty-formatted color-coded ```json!
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click(
                &format!("jinrai://toggle-edit-block/{tid}:0"),
                window,
                cx,
            );
        });
        let md_expanded = app_entity.read(cx).build_transcript_markdown();
        assert!(
            md_expanded.contains("```json\n{\n  \"ops\": ["),
            "Expanded edit snippet must render pretty-formatted ```json for Tree-Sitter color coding"
        );

        // Approve diff via real keyboard shortcut Alt+Y!
        window.press("alt-y", cx);
        window.render_frame(cx);
        assert!(
            app_entity.read(cx).workspace.pending_approvals.is_empty(),
            "Alt+Y must approve and clear the pending diff"
        );
    })
    .unwrap();

    // Verify on-disk `.xlsx` is still a real ZIP archive with B6 = 69502, D6 recalculated, Assumptions intact!
    let disk_bytes_1 = std::fs::read(ws_dir.join("budget.xlsx")).unwrap();
    assert!(
        disk_bytes_1.starts_with(b"PK\x03\x04"),
        "Approved budget.xlsx must remain a valid binary ZIP container"
    );
    let wb_after_1 = load_workbook_file(&ws_dir.join("budget.xlsx"), "budget.xlsx", None).unwrap();
    assert_eq!(wb_after_1.sheets.len(), 2, "Assumptions sheet must remain intact");
    assert_eq!(wb_after_1.sheets[0].rows[4][1].display(), "69502");
    assert_eq!(wb_after_1.sheets[0].rows[4][3].display(), "46002");

    // ── SCENARIO 2: Bare-prose reply on armed `.xlsx` edit MUST trigger ValidatorRepair
    // (NEVER silently swallowed!), and clicking [↻ Retry Repair] repairs via ```json fallback!
    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("budget.xlsx::Projections.cell[B7] add 5", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("ctrl-enter", cx);
    })
    .unwrap();
    wait_llm_idle(cx);

    let repair_tid = cx
        .update_window(window_handle.into(), |_, window, cx| {
            let (tid, has_repair, md) = app_entity.read_with(cx, |app, _| {
                let tid = app.turns.last().unwrap().id.clone();
                (
                    tid.clone(),
                    app.results.pending_validator_repairs.contains_key(&tid),
                    app.build_transcript_markdown(),
                )
            });
            assert!(
                has_repair,
                "Bare-prose reply on armed `.xlsx` edit must trigger PendingValidatorRepair (never silently swallowed!)"
            );
            assert!(
                md.contains(&format!("[↻ Retry Repair](jinrai://retry-repair/{tid})")),
                "Results must surface visible [↻ Retry Repair] action"
            );
            // Trigger 1-shot repair via real link handler!
            app_entity.update(cx, |app, cx| {
                app.handle_markdown_link_click(
                    &format!("jinrai://retry-repair/{tid}"),
                    window,
                    cx,
                );
            });
            tid
        })
        .unwrap();
    wait_llm_idle(cx);

    {
        let reqs = captured_chat_requests.lock().unwrap();
        assert_eq!(reqs.len(), 3, "Expected 3rd /api/chat request for 1-shot repair");
        assert!(
            reqs[2].contains("78400") && reqs[2].contains("sheet=\\\"Projections\\\""),
            "Repair prompt must carry live B7=78400 and sheet=Projections"
        );
    }

    cx.update_window(window_handle.into(), |_, window, cx| {
        assert!(
            !app_entity
                .read(cx)
                .results
                .pending_validator_repairs
                .contains_key(&repair_tid),
            "Successful repair must clear pending_validator_repairs"
        );
        assert_eq!(
            app_entity.read(cx).workspace.pending_approvals.len(),
            1,
            "Repaired ```json table patch must queue approval diff"
        );
        // Verify hollow prose turn in SQLite/turns was replaced with the clean repaired block!
        let repaired_turn = app_entity
            .read(cx)
            .turns
            .iter()
            .find(|t| t.id == repair_tid)
            .unwrap()
            .content
            .clone();
        assert!(repaired_turn.contains("78405"));
        window.press("alt-y", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let wb_after_2 = load_workbook_file(&ws_dir.join("budget.xlsx"), "budget.xlsx", None).unwrap();
    assert_eq!(wb_after_2.sheets[0].rows[5][1].display(), "78405");

    // ── SCENARIO 3: Broken XML `jinrai-file` targeting `.xlsx` is hard-blocked & routed to repair!
    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("budget.xlsx::Projections.cell[B6] set to 70000", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("ctrl-enter", cx);
    })
    .unwrap();
    wait_llm_idle(cx);

    cx.update_window(window_handle.into(), |_, _, cx| {
        assert!(
            app_entity.read(cx).workspace.pending_approvals.is_empty(),
            "Forbidden `jinrai-file` targeting `.xlsx` must NEVER queue a plain-text write approval"
        );
        let tid = app_entity.read(cx).turns.last().unwrap().id.clone();
        assert!(
            app_entity
                .read(cx)
                .results
                .pending_validator_repairs
                .contains_key(&tid),
            "Broken XML `jinrai-file` for `.xlsx` must route into TablePatch ValidatorRepair"
        );
    })
    .unwrap();
    assert!(
        std::fs::read(ws_dir.join("budget.xlsx"))
            .unwrap()
            .starts_with(b"PK\x03\x04"),
        "On-disk budget.xlsx must remain an intact ZIP archive"
    );

    // ── SCENARIO 4: Zero-LLM natural-language rollback (`roll back budget.xlsx`) — 0 HTTP calls!
    let chat_count_before_rollback = captured_chat_requests.lock().unwrap().len();
    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("roll back budget.xlsx", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        captured_chat_requests.lock().unwrap().len(),
        chat_count_before_rollback,
        "Natural-language rollback must execute in Rust with ZERO LLM calls"
    );
    let wb_rolled_back =
        load_workbook_file(&ws_dir.join("budget.xlsx"), "budget.xlsx", None).unwrap();
    assert_eq!(
        wb_rolled_back.sheets[0].rows[5][1].display(),
        "78400",
        "Rollback must restore B7 from 78405 back to 78400"
    );
    assert_eq!(
        wb_rolled_back.sheets[0].rows[4][1].display(),
        "69502",
        "Earlier B6 edit (69502) must still be intact after rolling back the latest edit"
    );

    // ── SCENARIO 5: Structured `.json` surgical splice + collapsed/expanded toggle + `Alt+Y` approve!
    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("config.json", Some(window), cx);
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("config.json::server.port change to 9090", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("ctrl-enter", cx);
    })
    .unwrap();
    wait_llm_idle(cx);

    cx.update_window(window_handle.into(), |_, window, cx| {
        assert_eq!(app_entity.read(cx).workspace.pending_approvals.len(), 1);
        let tid = app_entity.read(cx).turns.last().unwrap().id.clone();
        let md = app_entity.read(cx).build_transcript_markdown();
        assert!(md.contains(&format!(
            "[+ Splice · config.json → server.port](jinrai://toggle-edit-block/{tid}:0)"
        )));
        window.press("alt-y", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let cfg_disk = std::fs::read_to_string(ws_dir.join("config.json")).unwrap();
    assert!(cfg_disk.contains("\"port\": 9090"));
    assert!(cfg_disk.contains("\"host\": \"127.0.0.1\""));
    assert!(cfg_disk.contains("\"tls\": false"));

    // ── SCENARIO 6: Markdown `.md` edit + collapsed/expanded toggle + `Alt+Y` approve!
    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("notes.md", Some(window), cx);
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("notes.md::section[summary] tighten the wording", window, cx);
                ed.focus(window, cx);
            });
            app.on_prompt_changed(cx);
        });
        window.render_frame(cx);
        window.press("ctrl-enter", cx);
    })
    .unwrap();
    wait_llm_idle(cx);

    cx.update_window(window_handle.into(), |_, window, cx| {
        assert_eq!(app_entity.read(cx).workspace.pending_approvals.len(), 1);
        let tid = app_entity.read(cx).turns.last().unwrap().id.clone();
        let md = app_entity.read(cx).build_transcript_markdown();
        assert!(md.contains(&format!(
            "[+ File · notes.md (2 lines)](jinrai://toggle-edit-block/{tid}:0)"
        )));
        app_entity.update(cx, |app, cx| {
            app.handle_markdown_link_click(
                &format!("jinrai://toggle-edit-block/{tid}:0"),
                window,
                cx,
            );
        });
        assert!(
            app_entity
                .read(cx)
                .build_transcript_markdown()
                .contains("```markdown\n# Summary\nCrisp release plan.\n```")
        );
        window.press("alt-y", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let notes_disk = std::fs::read_to_string(ws_dir.join("notes.md")).unwrap();
    assert!(notes_disk.contains("Crisp release plan."));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// Full end-to-end GPUI real-input test for interactive document editing & recovery:
/// 1. Double-clicking an `.xlsx` cell yanks ONLY that cell -> editing + clicking `Commit & Ask…`
///    commits cleanly to disk (preserving ZIP + formulas + backup) and pre-fills canonical `::` path.
/// 2. Double-clicking a minified `.json` node auto-pretty-formats it into Prompt and splices back cleanly.
/// 3. Corrupting `.xlsx` on disk shows `jinrai-table-error` + `Restore Last Backup`; clicking it
///    restores the valid ZIP workbook and reloads the live table viewer.
/// 4. Corrupting `.json` on disk shows `structured-error-ai-fix-btn` + `structured-error-restore-btn`;
///    clicking `Restore Backup` restores valid JSON cleanly.
#[gpui_kit::test]
fn e2e_doc_yank_double_click_commit_and_ask_and_broken_file_recovery(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-e2e-doc-recovery-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    let sheet = TableSheet::from_raw_rows(
        "Projections".to_string(),
        vec![
            vec![
                CellValue::Text("Month".into()),
                CellValue::Text("Revenue".into()),
                CellValue::Text("COGS".into()),
                CellValue::Text("Profit".into()),
            ],
            vec![
                CellValue::Text("2026-01".into()),
                CellValue::Number(42000.0),
                CellValue::Number(15000.0),
                CellValue::Formula { expr: "=B2-C2".into(), cached: "27000".into() },
            ],
            vec![
                CellValue::Text("2026-02".into()),
                CellValue::Number(46500.0),
                CellValue::Number(17000.0),
                CellValue::Formula { expr: "=B3-C3".into(), cached: "29500".into() },
            ],
        ],
        true,
    );
    let mut wb = LoadedWorkbook {
        rel_path: "budget.xlsx".into(),
        kind: TableFileKind::Xlsx,
        delimited: None,
        sheets: vec![sheet],
        total_bytes: 0,
        parse_ms: 0.0,
    };
    wb.recalculate_all_formulas();
    write_workbook_file_with_backup(&ws_dir, "budget.xlsx", &wb, false).unwrap();

    // Seed minified JSON with a nested object to verify auto-pretty-format on yank + clean splice-back
    std::fs::write(
        ws_dir.join("config.json"),
        "{\n  \"server\": {\"host\":\"127.0.0.1\",\"port\":8080,\"tls\":false},\n  \"mode\": \"local\"\n}\n",
    )
    .unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&tmp_dir.join("jinrai.db")).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());

    let mut app_entity_opt: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity_opt = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity_opt.unwrap();
    cx.run_until_parked();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
            app.open_workspace_doc("budget.xlsx", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.find("jinrai-table-viewer").visible());

        // 1. Double-click cell (row 1, col 1 -> B3 = 46500) -> yanks ONLY "46500"
        window.double_click("doc-tbl-c-1-1", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().trim(),
            "46500",
            "Double-clicking table cell B3 must yank ONLY the cell value"
        );

        // Edit to 47000 and click real `Commit & Ask…` button (`ws-edit-discuss-btn`)
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("47000", window, cx);
            });
        });
        window.render_frame(cx);
        window.click("ws-edit-discuss-btn", cx);
        window.render_frame(cx);

        let after_commit_prompt = app_entity.read(cx).prompt.input.read(cx).value().to_string();
        assert!(
            after_commit_prompt.starts_with("budget.xlsx::Projections.")
                && after_commit_prompt.ends_with(' '),
            "Commit & Ask… must pre-fill canonical structural address ending with space, got: {after_commit_prompt:?}"
        );
        let wb_disk = load_workbook_file(&ws_dir.join("budget.xlsx"), "budget.xlsx", None).unwrap();
        assert_eq!(wb_disk.sheets[0].rows[1][1].display(), "47000");
        assert_eq!(wb_disk.sheets[0].rows[1][3].display(), "30000");

        // 2. Open minified JSON, double-click `server` line -> auto-pretty-formatted in Prompt -> edit & commit
        // Also verify clicking a leaf key in JSON displays the clickable tail leaf chip (`jinrai-doc-subfocus-chip`)
        // matching XLSX behavior, and clicking the chip drops the full canonical address into Prompt!
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("config.json", Some(window), cx);
        });
        window.render_frame(cx);
        window.click("structured-line-3", cx); // `"mode": "local"`
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("mode"),
            "Clicking a JSON key must surface its leaf name at the tail of the breadcrumb"
        );
        assert!(
            window.find("jinrai-doc-subfocus-chip").visible(),
            "Structured leaf chip must be visible at the tail of the breadcrumb just like XLSX"
        );
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(String::new(), 0, false, window, cx);
        });
        window.click("jinrai-doc-subfocus-chip", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
            "config.json::mode",
            "Clicking structured leaf chip must insert canonical file::key address into Prompt"
        );
        app_entity.update(cx, |app, cx| {
            app.set_prompt_text_at(String::new(), 0, false, window, cx);
        });

        window.double_click("structured-line-2", cx);
        window.render_frame(cx);
        let yanked_json = app_entity.read(cx).prompt.input.read(cx).value().to_string();
        assert!(
            yanked_json.contains("\"server\": {\n") && yanked_json.contains("\"port\": 8080"),
            "Double-clicking minified JSON object node must auto-pretty-format into Prompt, got:\n{yanked_json}"
        );
        let edited_json = yanked_json.replace("8080", "9001");
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value(edited_json, window, cx);
                ed.focus(window, cx);
            });
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        let disk_json = std::fs::read_to_string(ws_dir.join("config.json")).unwrap();
        assert!(disk_json.contains("\"port\": 9001") && disk_json.contains("\"mode\": \"local\""));

        // 2b. Deliberately enter invalid JSON in snippet edit -> MUST show actionable recovery banner
        // (Ask AI to Fix, Open Full File, Revert Snippet) instead of a dead-end "NOPE!" blocker!
        window.double_click("structured-line-2", cx);
        window.render_frame(cx);
        let orig_yanked = app_entity.read(cx).prompt.input.read(cx).value().to_string();
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("\"server\": { broken syntax !!!", window, cx);
                ed.focus(window, cx);
            });
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(
            window.try_find("jinrai-edit-commit-error").is_some(),
            "Blocked snippet splice MUST display inline jinrai-edit-commit-error recovery banner"
        );
        assert!(window.try_find("ws-edit-err-ai-fix-btn").is_some());
        assert!(window.try_find("ws-edit-err-full-file-btn").is_some());
        assert!(window.try_find("ws-edit-err-revert-btn").is_some());
        // Click Revert Snippet -> restores original snippet & clears error banner cleanly!
        window.click("ws-edit-err-revert-btn", cx);
        window.render_frame(cx);
        assert!(
            window.try_find("jinrai-edit-commit-error").is_none(),
            "Revert Snippet must clear the error banner"
        );
        assert_eq!(
            app_entity.read(cx).prompt.input.read(cx).value().to_string(),
            orig_yanked
        );
        window.press("ctrl-l", cx);
        window.render_frame(cx);

        // 3. Corrupt `budget.xlsx` externally -> open -> click `Restore Last Backup` -> valid ZIP restored!
        std::fs::write(ws_dir.join("budget.xlsx"), "<?xml version=\"1.0\"?><Broken/>").unwrap();
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("budget.xlsx", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(
            window.try_find("jinrai-table-error").is_some(),
            "Corrupt .xlsx must show jinrai-table-error diagnostic card"
        );
        assert!(
            window.try_find("table-error-restore-btn").is_some(),
            "Corrupt .xlsx with valid backups must show 1-click Restore Last Backup button"
        );
        window.click("table-error-restore-btn", cx);
        window.render_frame(cx);
        assert!(
            window.try_find("jinrai-table-viewer").is_some()
                && window.try_find("jinrai-table-error").is_none(),
            "Clicking Restore Last Backup must recover budget.xlsx and reload live table viewer"
        );
        let recovered_wb =
            load_workbook_file(&ws_dir.join("budget.xlsx"), "budget.xlsx", None).unwrap();
        // Backup was captured right before the 46500 -> 47000 write, so Restore Last Backup recovers 46500!
        assert_eq!(recovered_wb.sheets[0].rows[1][1].display(), "46500");

        // 4. Corrupt `config.json` externally -> open -> verify recovery buttons -> click `Restore Backup`!
        std::fs::write(ws_dir.join("config.json"), "{ \"server\": broken json ").unwrap();
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("config.json", Some(window), cx);
        });
        window.render_frame(cx);
        assert!(window.try_find("structured-error-ai-fix-btn").is_some());
        assert!(window.try_find("structured-error-restore-btn").is_some());
        window.click("structured-error-restore-btn", cx);
        window.render_frame(cx);
        let recovered_json = std::fs::read_to_string(ws_dir.join("config.json")).unwrap();
        assert!(
            serde_json::from_str::<serde_json::Value>(&recovered_json).is_ok()
                && recovered_json.contains("8080"),
            "Clicking Restore Backup on broken JSON must restore last valid snapshot"
        );
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// All-formats consistency E2E GPUI test across `.xlsx`, `.csv`, `.yaml`, `.json`, `.toml`,
/// `.xml`, and `.md` verifying that EVERY format consistently supports:
/// 1. Clicking a leaf/field/cell/section surfaces the tail leaf pill (`jinrai-doc-subfocus-chip`)
/// 2. Clicking that leaf pill inserts the exact canonical `file::...` address into Prompt
/// 3. Double-clicking yanks the exact leaf/field/cell/section into Prompt
/// 4. Editing + `Ctrl+Enter` commits valid syntax cleanly to disk without dead-end blocks
#[gpui_kit::test]
fn e2e_all_formats_breadcrumb_leaf_click_double_click_yank_and_commit(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_jinrai_theme(true, false, 14.0, None, cx);
        bind_keys(cx);
    });

    let tmp_dir = std::env::temp_dir().join(format!(
        "jinrai-all-formats-consistency-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ws_dir = tmp_dir.join("ws");
    std::fs::create_dir_all(&ws_dir).unwrap();

    // 1. XLSX
    let sh = TableSheet::from_raw_rows(
        "Projections".into(),
        vec![
            vec![CellValue::Text("Month".into()), CellValue::Text("Revenue".into())],
            vec![CellValue::Text("2026-01".into()), CellValue::Number(1000.0)],
        ],
        true,
    );
    let wb = LoadedWorkbook {
        rel_path: "budget.xlsx".into(),
        kind: TableFileKind::Xlsx,
        delimited: None,
        sheets: vec![sh],
        total_bytes: 0,
        parse_ms: 0.0,
    };
    write_workbook_file_with_backup(&ws_dir, "budget.xlsx", &wb, false).unwrap();

    // 2. CSV
    std::fs::write(ws_dir.join("sales.csv"), "Region,Revenue\nWest,500\nEast,800\n").unwrap();

    // 3. YAML (including mid-line `- name:`, scalar list `- specialty`, AND a long leaf key)
    std::fs::write(
        ws_dir.join("assumptions.yaml"),
        "company:\n  name: Aether\ntags:\n  - specialty\n  - direct\nchannels:\n  - name: DTC Subscription\n    share_pct: 50\nunit_economics:\n  landed_green_bean_usd_per_lb: 4.10\n",
    )
    .unwrap();

    // 4. JSON
    std::fs::write(
        ws_dir.join("config.json"),
        "{\n  \"server\": {\n    \"host\": \"127.0.0.1\",\n    \"port\": 8080\n  }\n}\n",
    )
    .unwrap();

    // 5. TOML
    std::fs::write(
        ws_dir.join("app.toml"),
        "title = \"Jinrai\"\n\n[server]\nhost = \"127.0.0.1\"\nport = 8080\n",
    )
    .unwrap();

    // 6. XML
    std::fs::write(
        ws_dir.join("order.xml"),
        "<order id=\"ORD-1\">\n  <shipping>\n    <method>standard</method>\n  </shipping>\n</order>\n",
    )
    .unwrap();

    // 7. Markdown
    std::fs::write(
        ws_dir.join("guide.md"),
        "# Plan\nIntro text.\n\n## Summary\nOld summary line.\n",
    )
    .unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
    let store = JinraiStore::open(&tmp_dir.join("jinrai.db")).unwrap();
    let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());

    let mut app_entity_opt: Option<Entity<JinraiApp>> = None;
    let window_handle = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
        let view = cx.new(|cx| {
            JinraiApp::new(rt.clone(), cfg, Some(cfg_path.clone()), store, false, window, cx)
        });
        app_entity_opt = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app_entity = app_entity_opt.unwrap();
    cx.run_until_parked();

    cx.update_window(window_handle.into(), |_, window, cx| {
        app_entity.update(cx, |app, _cx| {
            app.workspace.dir = Some(ws_dir.clone());
            app.refresh_workspace_files();
        });

        let assert_leaf_pill_inserts =
            |app_entity: &Entity<JinraiApp>,
             window: &mut Window,
             cx: &mut App,
             expected_leaf: &str,
             expected_addr: &str| {
                assert_eq!(
                    app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
                    Some(expected_leaf),
                    "Expected tail leaf pill {expected_leaf:?}"
                );
                assert!(window.find("jinrai-doc-subfocus-chip").visible());
                app_entity.update(cx, |app, cx| {
                    app.set_prompt_text_at(String::new(), 0, false, window, cx);
                });
                window.click("jinrai-doc-subfocus-chip", cx);
                window.render_frame(cx);
                assert_eq!(
                    app_entity.read(cx).prompt.input.read(cx).value().as_ref(),
                    expected_addr,
                    "Clicking leaf pill must insert canonical address {expected_addr:?}"
                );
                app_entity.update(cx, |app, cx| {
                    app.set_prompt_text_at(String::new(), 0, false, window, cx);
                });
            };

        // 1. XLSX: cell B2
        app_entity.update(cx, |app, cx| app.open_workspace_doc("budget.xlsx", Some(window), cx));
        window.render_frame(cx);
        window.click("doc-tbl-c-0-1", cx);
        window.render_frame(cx);
        assert_leaf_pill_inserts(&app_entity, window, cx, "cell[B2]", "budget.xlsx::Projections.cell[B2]");
        window.double_click("doc-tbl-c-0-1", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("1250", window, cx);
                ed.focus(window, cx);
            });
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert_eq!(
            load_workbook_file(&ws_dir.join("budget.xlsx"), "budget.xlsx", None)
                .unwrap()
                .sheets[0]
                .rows[0][1]
                .display(),
            "1250"
        );

        // 2. CSV: cell B2
        app_entity.update(cx, |app, cx| app.open_workspace_doc("sales.csv", Some(window), cx));
        window.render_frame(cx);
        window.click("doc-tbl-c-0-1", cx);
        window.render_frame(cx);
        assert_leaf_pill_inserts(&app_entity, window, cx, "cell[B2]", "sales.csv::cell[B2]");
        window.double_click("doc-tbl-c-0-1", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("625", window, cx);
                ed.focus(window, cx);
            });
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(std::fs::read_to_string(ws_dir.join("sales.csv")).unwrap().contains("West,625"));

        // 3. YAML: mid-line `- name:` (L7) AND scalar list `- specialty` (L4)
        app_entity.update(cx, |app, cx| app.open_workspace_doc("assumptions.yaml", Some(window), cx));
        window.render_frame(cx);
        window.click("structured-line-7", cx);
        window.render_frame(cx);
        assert_leaf_pill_inserts(&app_entity, window, cx, "name", "assumptions.yaml::channels[0].name");
        window.double_click("structured-line-7", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("name: DTC: Premier", window, cx);
                ed.focus(window, cx);
            });
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-edit-commit-error").is_none());
        let yaml_disk = std::fs::read_to_string(ws_dir.join("assumptions.yaml")).unwrap();
        assert!(yaml_disk.contains("  - name: \"DTC: Premier\"\n    share_pct: 50"));

        window.double_click("structured-line-4", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("espresso", window, cx);
                ed.focus(window, cx);
            });
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-edit-commit-error").is_none());
        assert!(
            std::fs::read_to_string(ws_dir.join("assumptions.yaml"))
                .unwrap()
                .contains("tags:\n  - espresso\n  - direct")
        );

        // 3b. Long YAML leaf key (`landed_green_bean_usd_per_lb`, L10) MUST NOT be artificially
        // truncated at 148px when space is available, and wraps cleanly within the breadcrumb bar!
        window.click("structured-line-10", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_subfocus_label().as_deref(),
            Some("landed_green_bean_usd_per_lb")
        );
        let chip_b = window.find("jinrai-doc-subfocus-chip").bounds();
        let bar_b = window.find("jinrai-doc-breadcrumb-bar").bounds();
        assert!(
            chip_b.size.width > px(160.0),
            "Long leaf label must not be artificially capped at 148px when room exists: chip={chip_b:?}"
        );
        assert!(
            chip_b.origin.x + chip_b.size.width <= bar_b.origin.x + bar_b.size.width + px(2.0),
            "Wrapped breadcrumb leaf pill must stay inside breadcrumb bar: chip={chip_b:?}, bar={bar_b:?}"
        );

        // 4. JSON: nested leaf `server.port` (L4)
        app_entity.update(cx, |app, cx| app.open_workspace_doc("config.json", Some(window), cx));
        window.render_frame(cx);
        window.click("structured-line-4", cx);
        window.render_frame(cx);
        assert_leaf_pill_inserts(&app_entity, window, cx, "port", "config.json::server.port");
        window.double_click("structured-line-4", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("9090", window, cx);
                ed.focus(window, cx);
            });
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(std::fs::read_to_string(ws_dir.join("config.json")).unwrap().contains("\"port\": 9090"));

        // 5. TOML: `server.host` (L4) with bare unquoted string auto-quoted!
        app_entity.update(cx, |app, cx| app.open_workspace_doc("app.toml", Some(window), cx));
        window.render_frame(cx);
        window.click("structured-line-4", cx);
        window.render_frame(cx);
        assert_leaf_pill_inserts(&app_entity, window, cx, "host", "app.toml::server.host");
        window.double_click("structured-line-4", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("localhost", window, cx);
                ed.focus(window, cx);
            });
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-edit-commit-error").is_none());
        assert!(std::fs::read_to_string(ws_dir.join("app.toml")).unwrap().contains("host = \"localhost\""));

        // 6. XML: nested leaf `<method>` (L3) given bare text `overnight`!
        app_entity.update(cx, |app, cx| app.open_workspace_doc("order.xml", Some(window), cx));
        window.render_frame(cx);
        window.click("structured-line-3", cx);
        window.render_frame(cx);
        assert_leaf_pill_inserts(&app_entity, window, cx, "method", "order.xml::order.shipping.method");
        window.double_click("structured-line-3", cx);
        window.render_frame(cx);
        app_entity.update(cx, |app, cx| {
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("overnight", window, cx);
                ed.focus(window, cx);
            });
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(window.try_find("jinrai-edit-commit-error").is_none());
        assert!(std::fs::read_to_string(ws_dir.join("order.xml")).unwrap().contains("<method>overnight</method>"));

        // 7. Markdown: nested section `## Summary` -> leaf pill `summary` + dotted canonical address `guide.md::plan.summary`
        app_entity.update(cx, |app, cx| {
            app.open_workspace_doc("guide.md", Some(window), cx);
            app.select_md_section(Some(1), Some(window), cx);
        });
        window.render_frame(cx);
        assert_leaf_pill_inserts(&app_entity, window, cx, "summary", "guide.md::plan.summary");
        app_entity.update(cx, |app, cx| {
            app.start_edit_ws_snippet_in_prompt(None, window, cx);
            app.prompt.input.update(cx, |ed, cx| {
                ed.set_value("## Summary\nUpdated summary line.", window, cx);
                ed.focus(window, cx);
            });
        });
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert!(std::fs::read_to_string(ws_dir.join("guide.md")).unwrap().contains("Updated summary line."));
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
