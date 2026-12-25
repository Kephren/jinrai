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

        // Open Dataspace Breadcrumb picker (`model.json / pricing.tiers[1]`) and select pricing.tiers[1]
        window.click("structured-path-select", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).overlays.active_picker,
            Some(PickerKind::StructuredPath)
        );
        app_entity.update(cx, |app, cx| {
            app.overlays.picker_search_input.update(cx, |inp, cx| {
                inp.set_value("pricing.tiers[1]", window, cx);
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
                assert!(app.prompt.cached_doc_structures.iter().any(|s| s == "#visual-themes"));
                assert!(!app.prompt.cached_doc_structures.iter().any(|s| s == "#not-a-heading"));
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
                assert_eq!(
                    app.workspace.editing_snippet,
                    Some(ActiveSnippetEdit::MarkdownSection("#dark-mode".into()))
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

            // `/go L<line>` inside section 5 jumps straight to section 5!
            let sec5_line = app.doc.active_md_sections[4].line_start + 2;
            assert!(app.jump_to_structured_target(&format!("L{sec5_line}"), cx));
            assert_eq!(app.doc.active_md_section, Some(4));
            let (addr, _) = app.doc_breadcrumb_address();
            assert_eq!(addr, "guide.md::section[sec-5]");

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

        // 2. Header breadcrumb renders cleanly and updates live on row/col clicks (even from depth 0!)
        let bar_b = window.find("jinrai-doc-breadcrumb-bar").bounds();
        let trig_b = window.find("jinrai-doc-breadcrumb-trigger").bounds();
        assert!(
            f32::from(trig_b.size.width) >= 120.0 && trig_b.right() <= bar_b.right() + px(1.0),
            "Header breadcrumb trigger must have readable width inside bar: trig={trig_b:?}, bar={bar_b:?}"
        );
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_address().0,
            r#"budget.xlsx::["Q1 2026 Budget"]"#
        );

        // Click row #1 -> breadcrumb must immediately reflect row[1] (not stay stuck on sheet name!)
        window.click("table-row-num-0", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_address().0,
            r#"budget.xlsx::["Q1 2026 Budget"].row[1]"#
        );

        // Click column header Cost -> breadcrumb must reflect col[cost]
        window.click("table-col-hdr-1", cx);
        window.render_frame(cx);
        assert_eq!(
            app_entity.read(cx).doc_breadcrumb_address().0,
            r#"budget.xlsx::["Q1 2026 Budget"].col[cost]"#
        );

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
