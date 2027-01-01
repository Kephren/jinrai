use crate::*;

impl JinraiApp {
    pub(crate) fn load_table_workspace_doc(
        &mut self,
        rel: &str,
        open_column: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        let (canon, norm_rel) = match resolve_workspace_path(&root, rel, true) {
            Ok(pair) => pair,
            Err(err) => {
                self.status_text = SharedString::from(format!("Cannot open '{rel}': {err}"));
                cx.notify();
                return;
            }
        };

        let same_doc = self.workspace.active_doc.as_deref() == Some(norm_rel.as_str());
        self.doc.active_structured = None;
        self.doc.active_structured_node = None;
        self.doc.active_structured_page = 0;
        self.doc.active_md_tree = MarkdownTree::default();
        self.doc.active_md_node = None;
        self.doc.active_md_sections.clear();
        self.doc.active_md_section = None;
        self.doc.active_md_para = None;
        self.doc.active_md_sent = None;
        self.doc.active_md_word = None;
        self.doc.active_pdf = None;
        self.doc.active_pdf_loading = false;
        self.doc.active_pdf_page_image = None;
        self.doc.active_html = None;
        self.doc.active_html_section = None;
        self.doc.active_word = None;
        self.doc.active_word_section = None;
        self.doc.active_deck = None;
        self.doc.active_deck_loading = false;
        self.workspace.active_doc = Some(norm_rel.clone());
        self.doc.title = SharedString::from(norm_rel.clone());
        self.doc.active_table_error = None;
        if !same_doc && self.workspace.dataspace_depth > 1 {
            self.workspace.dataspace_depth = 1;
        }
        if open_column && !self.layout.zen_mode {
            self.layout.doc_col_open = true;
        }
        self.clear_pending_ws_approvals();
        if !same_doc {
            self.doc.active_table = None;
            self.doc.pending_table_action = None;
            self.doc.active_table_sheet = 0;
            self.doc.active_table_selected_col = None;
            self.doc.active_table_selected_row = None;
            self.doc.active_table_selected_cell = None;
            self.doc.active_table_axis_is_col = false;
            self.doc.table_filter_open = false;
            self.doc.table_filter_query.clear();
            self.doc.table_sort = None;
            self.doc.table_chart_open = false;
            self.doc.history_open = false;
            self.doc.history_diff_preview = None;
            if let Some(te) = self.doc.active_table_editor.take() {
                self.layout.prompt_height = te.saved_prompt_height;
            }
            self.doc.active_table_page = 0;
            self.doc.table_scroll.scroll_to_item(0);
            self.doc.table_h_scroll.set_offset(point(px(0.), px(0.)));
            self.doc.pending_table_scroll = None;
            self.doc.pending_table_h_col = None;
        }
        self.persist_active_workspace();

        let cfg_override = self.doc.table_delim_configs.get(&norm_rel).copied();
        let file_bytes = std::fs::metadata(&canon).map(|m| m.len()).unwrap_or(0);

        // Compact files (<= 256 KiB) parse in <2 ms synchronously for zero-flicker opening;
        // larger CSV/TSV/Excel files ALWAYS parse off the UI thread via spawn_blocking!
        if file_bytes <= 256 * 1024 {
            match load_workbook_file(&canon, &norm_rel, cfg_override) {
                Ok(wb) => {
                    self.apply_loaded_workbook(wb, &canon, window, cx);
                }
                Err(err) => {
                    let msg = format!("Table parse failed ({norm_rel}): {err}");
                    self.doc.active_table = None;
                    self.doc.active_table_loading = false;
                    self.doc.active_table_error = Some(msg.clone());
                    self.doc.pending_table_action = None;
                    self.doc.content = SharedString::from(msg.clone());
                    self.sync_doc_views(window, cx);
                    self.status_text = SharedString::from(msg);
                    cx.notify();
                }
            }
            return;
        }

        self.doc.active_table_load_seq = self.doc.active_table_load_seq.wrapping_add(1);
        let my_seq = self.doc.active_table_load_seq;
        self.doc.active_table_loading = true;
        self.status_text = SharedString::from(format!("Parsing {norm_rel} off-thread…"));
        cx.notify();

        let rt = self.rt.clone();
        let canon_bg = canon.clone();
        let rel_bg = norm_rel.clone();
        let handle = rt.spawn_blocking(move || load_workbook_file(&canon_bg, &rel_bg, cfg_override));

        if let Some(win) = window {
            cx.spawn_in(win, async move |this, cx| {
                let res = handle.await;
                let _ = this.update_in(cx, |app, win, cx| {
                    if app.doc.active_table_load_seq != my_seq {
                        return;
                    }
                    app.doc.active_table_loading = false;
                    match res {
                        Ok(Ok(wb)) => {
                            app.apply_loaded_workbook(wb, &canon, Some(win), cx);
                        }
                        Ok(Err(err)) => {
                            let msg = format!("Table parse failed ({norm_rel}): {err}");
                            app.doc.active_table = None;
                            app.doc.active_table_error = Some(msg.clone());
                            app.doc.pending_table_action = None;
                            app.doc.content = SharedString::from(msg.clone());
                            app.sync_doc_views(Some(win), cx);
                            app.status_text = SharedString::from(msg);
                        }
                        Err(e) => {
                            let msg = format!("Table worker error ({norm_rel}): {e}");
                            app.doc.active_table = None;
                            app.doc.active_table_error = Some(msg.clone());
                            app.doc.pending_table_action = None;
                            app.doc.content = SharedString::from(msg.clone());
                            app.sync_doc_views(Some(win), cx);
                            app.status_text = SharedString::from(msg);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        } else {
            cx.spawn(async move |this, cx| {
                let res = handle.await;
                let _ = this.update(cx, |app, cx| {
                    if app.doc.active_table_load_seq != my_seq {
                        return;
                    }
                    app.doc.active_table_loading = false;
                    match res {
                        Ok(Ok(wb)) => {
                            app.apply_loaded_workbook(wb, &canon, None, cx);
                        }
                        Ok(Err(err)) => {
                            let msg = format!("Table parse failed ({norm_rel}): {err}");
                            app.doc.active_table = None;
                            app.doc.active_table_error = Some(msg.clone());
                            app.doc.pending_table_action = None;
                            app.doc.content = SharedString::from(msg.clone());
                            app.sync_doc_views(None, cx);
                            app.status_text = SharedString::from(msg);
                        }
                        Err(e) => {
                            let msg = format!("Table worker error ({norm_rel}): {e}");
                            app.doc.active_table = None;
                            app.doc.active_table_error = Some(msg.clone());
                            app.doc.pending_table_action = None;
                            app.doc.content = SharedString::from(msg.clone());
                            app.sync_doc_views(None, cx);
                            app.status_text = SharedString::from(msg);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }


    pub(crate) fn apply_loaded_workbook(
        &mut self,
        wb: LoadedWorkbook,
        canon: &std::path::Path,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let rel = wb.rel_path.clone();
        self.doc.active_table_error = None;
        if let Some(cfg) = wb.delimited {
            self.doc.table_delim_configs.insert(rel.clone(), cfg);
        }
        if wb.kind.is_delimited() && wb.total_bytes <= 1_048_576 {
            if let Ok(raw) = std::fs::read_to_string(canon) {
                self.doc.content = SharedString::from(raw);
                self.sync_doc_views(window.as_deref_mut(), cx);
            }
        } else {
            let summary = build_table_context_for_llm(&wb, 0, "", 20, false);
            self.doc.content = SharedString::from(summary);
            self.sync_doc_views(window.as_deref_mut(), cx);
        }
        if self.doc.active_table_sheet >= wb.sheets.len() {
            self.doc.active_table_sheet = 0;
        }
        // Default selected column for the Column Summary Bar to first numeric col (or col 0)
        if let Some(sheet) = wb.active_sheet(self.doc.active_table_sheet) {
            let (def_x, def_y) = default_chart_columns(sheet);
            if self.doc.table_chart_x_col >= sheet.columns.len()
                || self.doc.table_chart_y_col >= sheet.columns.len()
                || (self.doc.table_chart_x_col == 0
                    && self.doc.table_chart_y_col == 1
                    && sheet.columns.len() > 1)
            {
                self.doc.table_chart_x_col = def_x;
                self.doc.table_chart_y_col = def_y;
            }
            if self
                .doc.active_table_selected_col
                .is_none_or(|c| c >= sheet.columns.len())
            {
                self.doc.active_table_selected_col = sheet
                    .columns
                    .iter()
                    .find(|c| c.col_type.is_numeric())
                    .map(|c| c.index)
                    .or_else(|| (!sheet.columns.is_empty()).then_some(0));
            }
            if let Some(r) = self.doc.active_table_selected_row {
                if sheet.rows.is_empty() {
                    self.doc.active_table_selected_row = None;
                    self.doc.active_table_selected_cell = None;
                    self.doc.active_table_page = 0;
                } else {
                    let clamped_r = r.min(sheet.rows.len() - 1);
                    self.doc.active_table_selected_row = Some(clamped_r);
                    if let Some((_, c)) = self.doc.active_table_selected_cell {
                        self.doc.active_table_selected_cell =
                            (!sheet.columns.is_empty()).then_some((clamped_r, c.min(sheet.columns.len() - 1)));
                    }
                    self.scroll_table_row_col_into_view(
                        Some(clamped_r),
                        self.doc.active_table_selected_col,
                        false,
                    );
                }
            }
        }
        let rows = wb
            .active_sheet(self.doc.active_table_sheet)
            .map_or(0, |s| s.rows.len());
        let cols = wb
            .active_sheet(self.doc.active_table_sheet)
            .map_or(0, |s| s.columns.len());
        let ms = wb.parse_ms;
        self.doc.active_table = Some(wb);
        self.doc.active_table_loading = false;
        self.doc.active_table_error = None;
        self.refresh_predictive_sources();
        if self.workspace.editing_file.is_none() {
            self.on_prompt_changed(cx);
        }
        self.status_text = SharedString::from(format!(
            "Loaded {rel} ({rows} rows × {cols} cols • {ms:.1} ms)"
        ));
        if let Some(pending) = self.doc.pending_table_action.take() {
            match pending {
                PendingTableAction::OpenEditor => {
                    if let Some(win) = window {
                        self.start_table_editor_in_prompt(&rel, win, cx);
                    }
                }
                PendingTableAction::Navigate { raw, pluck } => {
                    self.navigate_to_dataspace_address(&raw, pluck, window, cx);
                }
            }
        }
        cx.notify();
    }


    pub(crate) fn update_active_table_delim_config(
        &mut self,
        f: impl FnOnce(&mut DelimitedConfig),
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(wb) = self.doc.active_table.as_ref() else {
            return;
        };
        if !wb.kind.is_delimited() {
            return;
        }
        let rel = wb.rel_path.clone();
        let mut cfg = self
            .doc.table_delim_configs
            .get(&rel)
            .copied()
            .or(wb.delimited)
            .unwrap_or_default();
        f(&mut cfg);
        self.doc.table_delim_configs.insert(rel.clone(), cfg);
        self.doc.active_table_page = 0;
        self.load_table_workspace_doc(&rel, false, window, cx);
    }


    pub(crate) fn start_table_editor_in_prompt(
        &mut self,
        rel: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(wb) = self.doc.active_table.as_ref() else {
            return;
        };
        if !wb.kind.is_writable() {
            self.status_text = SharedString::from(format!(
                "{} is read-only ({}) — export to .xlsx or .csv first",
                wb.rel_path,
                wb.kind.label()
            ));
            cx.notify();
            return;
        }
        let sheet_idx = self
            .doc.active_table_sheet
            .min(wb.sheets.len().saturating_sub(1));
        let Some(sheet) = wb.sheets.get(sheet_idx).cloned() else {
            return;
        };
        let (init_row, init_col) = if let Some((r, c)) = self.doc.active_table_selected_cell {
            (
                if sheet.rows.is_empty() {
                    if sheet.has_header { None } else { Some(0) }
                } else {
                    Some(r.min(sheet.rows.len() - 1))
                },
                c.min(sheet.columns.len().saturating_sub(1)),
            )
        } else {
            let r = if sheet.rows.is_empty() {
                if sheet.has_header { None } else { Some(0) }
            } else {
                Some(
                    self.doc.active_table_selected_row
                        .unwrap_or(0)
                        .min(sheet.rows.len() - 1),
                )
            };
            let c = self
                .doc.active_table_selected_col
                .unwrap_or(0)
                .min(sheet.columns.len().saturating_sub(1));
            (r, c)
        };

        let saved_prompt_height = self.layout.prompt_height;
        if self.layout.prompt_height < 280.0 {
            self.layout.prompt_height = 280.0;
        }

        self.workspace.editing_file = None;
        self.workspace.editing_snippet = None;
        self.prompt.editing_turn = None;
        self.clear_pending_ws_approvals();
        self.workspace.panel_open = false;
        self.layout.doc_col_open = true;

        let initial_val = sheet.raw_cell_text(init_row, init_col);
        let editor = PromptTableEditor {
            rel_path: rel.to_string(),
            sheet_idx,
            active_row: init_row,
            active_col: init_col,
            editing_cell: false,
            original_sheet: sheet.clone(),
            undo_stack: Vec::new(),
            saved_prompt_height,
        };
        let coord = editor.coord_label(&sheet);
        self.doc.active_table_selected_col = Some(init_col);
        self.doc.active_table_selected_row = init_row;
        self.doc.active_table_selected_cell = init_row.map(|r| (r, init_col));
        self.scroll_table_row_col_into_view(init_row, Some(init_col), false);
        if let Some(r) = init_row {
            self.doc.table_editor_scroll.scroll_to_item(r.min(20));
        }
        self.doc.active_table_editor = Some(editor);
        self.doc.table_editor_cell_input.update(cx, |inp, cx| {
            inp.set_value(initial_val, window, cx);
        });
        window.focus(&self.doc.table_editor_focus, cx);
        self.status_text = SharedString::from(format!(
            "Table Editor: {rel} ({coord}) — Arrows/Tab/hjkl move • Enter/i edit • Ctrl+V paste delimited • Alt+I Smart/Cmd • Ctrl+Enter save"
        ));
        cx.notify();
    }


    pub(crate) fn table_editor_is_dirty(&self, cx: &App) -> bool {
        let Some(te) = self.doc.active_table_editor.as_ref() else {
            return false;
        };
        let Some(sheet) = self
            .doc.active_table
            .as_ref()
            .and_then(|wb| wb.sheets.get(te.sheet_idx))
        else {
            return false;
        };
        if !te.undo_stack.is_empty() {
            return true;
        }
        let cur_input = self.doc.table_editor_cell_input.read(cx).value().to_string();
        if cur_input != sheet.raw_cell_text(te.active_row, te.active_col) {
            return true;
        }
        sheet.rows != te.original_sheet.rows
            || sheet.columns.len() != te.original_sheet.columns.len()
            || sheet
                .columns
                .iter()
                .zip(te.original_sheet.columns.iter())
                .any(|(a, b)| a.header != b.header)
    }


    pub(crate) fn table_editor_sync_cell_input(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(te) = self.doc.active_table_editor.as_ref() else {
            return;
        };
        let val = self
            .doc.active_table
            .as_ref()
            .and_then(|wb| wb.sheets.get(te.sheet_idx))
            .map(|sh| sh.raw_cell_text(te.active_row, te.active_col))
            .unwrap_or_default();
        if let Some(win) = window {
            self.doc.table_editor_cell_input.update(cx, |inp, cx| {
                inp.set_value(val, win, cx);
            });
        }
    }


    pub(crate) fn table_editor_push_undo(&mut self) {
        let Some(te) = self.doc.active_table_editor.as_mut() else {
            return;
        };
        if let Some(sheet) = self
            .doc.active_table
            .as_ref()
            .and_then(|wb| wb.sheets.get(te.sheet_idx))
            .cloned()
        {
            if te.undo_stack.len() >= 64 {
                te.undo_stack.remove(0);
            }
            te.undo_stack.push(sheet);
        }
    }


    pub(crate) fn table_editor_sync_raw_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(wb) = self.doc.active_table.as_ref() {
            let sheet_idx = self
                .doc.active_table_editor
                .as_ref()
                .map(|te| te.sheet_idx)
                .unwrap_or(self.doc.active_table_sheet);
            if let Some(sh) = wb.active_sheet(sheet_idx) {
                let cfg = wb.delimited.unwrap_or_default();
                self.doc.content =
                    SharedString::from(serialize_sheet_delimited(sh, &cfg).unwrap_or_default());
                self.doc.raw_dirty = true;
                cx.notify();
            }
        }
    }


    pub(crate) fn table_editor_commit_cell_input(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((sheet_idx, active_row, active_col)) = self
            .doc.active_table_editor
            .as_ref()
            .map(|te| (te.sheet_idx, te.active_row, te.active_col))
        else {
            return false;
        };
        let new_val = self.doc.table_editor_cell_input.read(cx).value().to_string();
        let cur_val = self
            .doc.active_table
            .as_ref()
            .and_then(|wb| wb.sheets.get(sheet_idx))
            .map(|sh| sh.raw_cell_text(active_row, active_col))
            .unwrap_or_default();
        if new_val == cur_val {
            return false;
        }
        self.table_editor_push_undo();
        if let Some(wb) = self.doc.active_table.as_mut()
            && let Some(sh) = wb.sheets.get_mut(sheet_idx)
        {
            sh.set_cell_raw(active_row, active_col, &new_val);
        }
        self.table_editor_sync_raw_preview(cx);
        true
    }


    pub(crate) fn table_editor_select_cell(
        &mut self,
        row: Option<usize>,
        col: usize,
        enter_edit: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.table_editor_commit_cell_input(cx);
        let Some((sheet_idx, has_header, num_rows, num_cols)) =
            self.doc.active_table_editor.as_ref().and_then(|te| {
                let sh = self.doc.active_table.as_ref()?.sheets.get(te.sheet_idx)?;
                Some((te.sheet_idx, sh.has_header, sh.rows.len(), sh.columns.len()))
            })
        else {
            return;
        };
        let clamped_col = if num_cols == 0 {
            0
        } else {
            col.min(num_cols - 1)
        };
        let clamped_row = match row {
            None if has_header => None,
            None => (num_rows > 0).then_some(0),
            Some(r) if num_rows > 0 => Some(r.min(num_rows - 1)),
            Some(_) => {
                if has_header {
                    None
                } else {
                    Some(0)
                }
            }
        };
        if let Some(te) = self.doc.active_table_editor.as_mut() {
            te.active_row = clamped_row;
            te.active_col = clamped_col;
            te.editing_cell = enter_edit;
        }
        self.doc.active_table_selected_col = Some(clamped_col);
        self.doc.active_table_selected_row = clamped_row;
        self.doc.active_table_selected_cell = clamped_row.map(|r| (r, clamped_col));
        // Keep Document Column preview & Prompt Table Editor scrolled to the active cell
        self.scroll_table_row_col_into_view(clamped_row, Some(clamped_col), false);
        if let Some(r) = clamped_row {
            self.doc.table_editor_scroll.scroll_to_item(r.min(20));
        }
        let val = self
            .doc.active_table
            .as_ref()
            .and_then(|wb| wb.sheets.get(sheet_idx))
            .map(|sh| sh.raw_cell_text(clamped_row, clamped_col))
            .unwrap_or_default();
        if let Some(win) = window {
            self.doc.table_editor_cell_input.update(cx, |inp, cx| {
                inp.set_value(val, win, cx);
                if enter_edit {
                    inp.focus(win, cx);
                }
            });
            if !enter_edit {
                win.focus(&self.doc.table_editor_focus, cx);
            }
        }
        cx.notify();
    }


    pub(crate) fn table_editor_move(
        &mut self,
        d_row: i32,
        d_col: i32,
        wrap_row: bool,
        keep_edit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.table_editor_commit_cell_input(cx);
        let Some((cur_row, cur_col, has_header, num_rows, num_cols)) =
            self.doc.active_table_editor.as_ref().and_then(|te| {
                let sh = self.doc.active_table.as_ref()?.sheets.get(te.sheet_idx)?;
                Some((
                    te.active_row,
                    te.active_col,
                    sh.has_header,
                    sh.rows.len(),
                    sh.columns.len().max(1),
                ))
            })
        else {
            return;
        };

        let min_r: i32 = if has_header { -1 } else { 0 };
        let max_r: i32 = if num_rows == 0 {
            min_r
        } else {
            (num_rows - 1) as i32
        };
        let mut r_i: i32 = match cur_row {
            None => -1,
            Some(r) => r as i32,
        };
        let mut c_i: i32 = cur_col as i32 + d_col;

        if wrap_row {
            if c_i >= num_cols as i32 {
                c_i = 0;
                r_i += 1;
            } else if c_i < 0 {
                c_i = (num_cols - 1) as i32;
                r_i -= 1;
            }
        }
        r_i = (r_i + d_row).clamp(min_r, max_r);
        c_i = c_i.clamp(0, (num_cols - 1) as i32);

        let next_row = if r_i < 0 { None } else { Some(r_i as usize) };
        self.table_editor_select_cell(next_row, c_i as usize, keep_edit, Some(window), cx);
    }


    pub(crate) fn table_editor_undo(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some((sheet_idx, prev)) = self
            .doc.active_table_editor
            .as_mut()
            .and_then(|te| Some((te.sheet_idx, te.undo_stack.pop()?)))
        else {
            self.status_text = SharedString::from("Nothing to undo in table editor");
            cx.notify();
            return;
        };
        let (rows_len, cols_len) = (prev.rows.len(), prev.columns.len());
        if let Some(wb) = self.doc.active_table.as_mut()
            && let Some(sh) = wb.sheets.get_mut(sheet_idx)
        {
            *sh = prev;
        }
        if let Some(te) = self.doc.active_table_editor.as_mut() {
            if let Some(r) = te.active_row
                && rows_len > 0
                && r >= rows_len
            {
                te.active_row = Some(rows_len - 1);
            }
            if cols_len > 0 && te.active_col >= cols_len {
                te.active_col = cols_len - 1;
            }
        }
        self.table_editor_sync_raw_preview(cx);
        self.table_editor_sync_cell_input(window, cx);
        self.status_text = SharedString::from("Undid last table edit");
        cx.notify();
    }


    pub(crate) fn table_editor_add_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.table_editor_commit_cell_input(cx);
        let Some((sheet_idx, insert_at, col)) = self.doc.active_table_editor.as_ref().map(|te| {
            let at = match te.active_row {
                None => 0,
                Some(r) => r + 1,
            };
            (te.sheet_idx, at, te.active_col)
        }) else {
            return;
        };
        self.table_editor_push_undo();
        if let Some(wb) = self.doc.active_table.as_mut()
            && let Some(sh) = wb.sheets.get_mut(sheet_idx)
        {
            sh.insert_blank_row(insert_at);
        }
        self.table_editor_sync_raw_preview(cx);
        self.table_editor_select_cell(Some(insert_at), col, false, Some(window), cx);
        self.status_text = SharedString::from(format!("Inserted row {}", insert_at + 1));
        cx.notify();
    }


    pub(crate) fn table_editor_delete_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.table_editor_commit_cell_input(cx);
        let Some((sheet_idx, row_opt, col)) = self
            .doc.active_table_editor
            .as_ref()
            .map(|te| (te.sheet_idx, te.active_row, te.active_col))
        else {
            return;
        };
        let Some(r) = row_opt else {
            self.status_text = SharedString::from("Select a data row to delete");
            cx.notify();
            return;
        };
        self.table_editor_push_undo();
        let mut new_len = 0usize;
        if let Some(wb) = self.doc.active_table.as_mut()
            && let Some(sh) = wb.sheets.get_mut(sheet_idx)
        {
            sh.delete_row(r);
            new_len = sh.rows.len();
        }
        let next_row = if new_len == 0 {
            None
        } else {
            Some(r.min(new_len - 1))
        };
        self.table_editor_sync_raw_preview(cx);
        self.table_editor_select_cell(next_row, col, false, Some(window), cx);
        self.status_text = SharedString::from(format!("Deleted row {}", r + 1));
        cx.notify();
    }


    pub(crate) fn table_editor_add_col(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.table_editor_commit_cell_input(cx);
        let Some((sheet_idx, row)) = self
            .doc.active_table_editor
            .as_ref()
            .map(|te| (te.sheet_idx, te.active_row))
        else {
            return;
        };
        self.table_editor_push_undo();
        let mut new_col = 0usize;
        if let Some(wb) = self.doc.active_table.as_mut()
            && let Some(sh) = wb.sheets.get_mut(sheet_idx)
        {
            new_col = sh.add_column(None);
        }
        self.table_editor_sync_raw_preview(cx);
        self.table_editor_select_cell(row, new_col, false, Some(window), cx);
        self.status_text = SharedString::from(format!(
            "Added column {} (col_{})",
            excel_col_letter(new_col),
            new_col + 1
        ));
        cx.notify();
    }


    pub(crate) fn table_editor_paste_text(
        &mut self,
        raw_text: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let grid = parse_pasted_delimited_grid(raw_text);
        if grid.is_empty() {
            self.status_text = SharedString::from("Clipboard is empty — nothing to paste");
            cx.notify();
            return;
        }
        let Some((sheet_idx, active_row, active_col)) = self
            .doc.active_table_editor
            .as_ref()
            .map(|te| (te.sheet_idx, te.active_row, te.active_col))
        else {
            return;
        };
        self.table_editor_push_undo();
        let mut pasted = (0usize, 0usize);
        let mut coord = String::new();
        if let Some(wb) = self.doc.active_table.as_mut()
            && let Some(sh) = wb.sheets.get_mut(sheet_idx)
        {
            pasted = sh.paste_grid_at(active_row, active_col, &grid);
            if let Some(te) = self.doc.active_table_editor.as_ref() {
                coord = te.coord_label(sh);
            }
        }
        self.table_editor_sync_raw_preview(cx);
        self.table_editor_sync_cell_input(window, cx);
        self.status_text = SharedString::from(format!(
            "Pasted {}×{} cell(s) at {coord} (Ctrl+Z to undo)",
            pasted.0, pasted.1
        ));
        cx.notify();
    }


    pub(crate) fn table_editor_paste_delimited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = cx
            .read_from_clipboard()
            .and_then(|item| item.text().map(|s| s.to_string()))
            .unwrap_or_default();
        self.table_editor_paste_text(&text, Some(window), cx);
    }


    pub(crate) fn table_editor_copy_selection(&mut self, whole_row: bool, cx: &mut Context<Self>) {
        let Some(te) = self.doc.active_table_editor.as_ref() else {
            return;
        };
        let Some(wb) = self.doc.active_table.as_ref() else {
            return;
        };
        let Some(sh) = wb.sheets.get(te.sheet_idx) else {
            return;
        };
        let (text, desc) = if whole_row {
            let mut tsv_cfg = wb.delimited.unwrap_or_default();
            tsv_cfg.delimiter = b'\t';
            let row_str = sh.format_row_delimited(te.active_row, tsv_cfg);
            let lbl = match te.active_row {
                None => "header row".to_string(),
                Some(r) => format!("row {}", r + 1),
            };
            (row_str, lbl)
        } else {
            (sh.raw_cell_text(te.active_row, te.active_col), te.coord_label(sh))
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.status_text = SharedString::from(format!("Copied {desc}"));
        cx.notify();
    }


    /// Copy-Only action for the Document Column Table Preview (copies selected cell, row, or sheet as TSV).
    pub(crate) fn copy_doc_table_selection(&mut self, whole_sheet: bool, cx: &mut Context<Self>) {
        let Some(wb) = self.doc.active_table.as_ref() else {
            return;
        };
        let Some(sh) = wb.active_sheet(self.doc.active_table_sheet) else {
            return;
        };
        let mut tsv_cfg = wb.delimited.unwrap_or_default();
        tsv_cfg.delimiter = b'\t';
        let (text, desc) = if whole_sheet {
            (
                serialize_sheet_delimited(sh, &tsv_cfg).unwrap_or_default(),
                format!("sheet '{}' ({} rows as TSV)", sh.name, sh.rows.len()),
            )
        } else if let Some((r, c)) = self.doc.active_table_selected_cell {
            let coord = format!(
                "{}{}",
                excel_col_letter(c),
                if sh.has_header { r + 2 } else { r + 1 }
            );
            (sh.raw_cell_text(Some(r), c), format!("cell {coord}"))
        } else if let Some(r) = self.doc.active_table_selected_row {
            (
                sh.format_row_delimited(Some(r), tsv_cfg),
                format!("row {} (TSV)", r + 1),
            )
        } else {
            (
                serialize_sheet_delimited(sh, &tsv_cfg).unwrap_or_default(),
                format!("sheet '{}' ({} rows as TSV)", sh.name, sh.rows.len()),
            )
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.status_text = SharedString::from(format!("Copied {desc} from Document Preview"));
        cx.notify();
    }


    pub(crate) fn save_table_editor_to_disk(
        &mut self,
        close_after: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.table_editor_commit_cell_input(cx);
        let Some((rel, sheet_idx, saved_h)) = self
            .doc.active_table_editor
            .as_ref()
            .map(|te| (te.rel_path.clone(), te.sheet_idx, te.saved_prompt_height))
        else {
            return;
        };
        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        let Some(mut wb) = self.doc.active_table.clone() else {
            return;
        };
        wb.recalculate_all_formulas();
        self.doc.active_table = Some(wb.clone());
        match write_workbook_file_with_source(&root, &rel, &wb, true, BackupSource::TableEdit) {
            Ok((norm_rel, _)) => {
                self.mark_workspace_self_write(&norm_rel);
                if self.workspace.disk_conflict_file.as_deref() == Some(norm_rel.as_str()) {
                    self.workspace.disk_conflict_file = None;
                }
                self.refresh_workspace_files();
                self.refresh_pinned_context_cache();
                self.trigger_workspace_index_sync(cx);
                self.refresh_predictive_sources();
                if close_after {
                    self.doc.active_table_editor = None;
                    self.layout.prompt_height = saved_h;
                    if let Some(win) = window {
                        self.prompt.input.update(cx, |ed, cx| ed.focus(win, cx));
                    }
                    self.status_text = SharedString::from(format!(
                        "Saved table edits to {norm_rel} (backup in .jinrai-backups/)"
                    ));
                } else {
                    if let Some(te) = self.doc.active_table_editor.as_mut()
                        && let Some(sh) = wb.sheets.get(sheet_idx).cloned()
                    {
                        te.original_sheet = sh;
                        te.undo_stack.clear();
                    }
                    self.status_text = SharedString::from(format!(
                        "Saved {norm_rel} in place — keep editing or press Ctrl+Enter to finish"
                    ));
                }
                self.table_editor_sync_raw_preview(cx);
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Table save failed: {err}"));
                cx.notify();
            }
        }
    }


    pub(crate) fn cancel_table_editor(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some(te) = self.doc.active_table_editor.take() else {
            return;
        };
        if let Some(wb) = self.doc.active_table.as_mut()
            && let Some(sh) = wb.sheets.get_mut(te.sheet_idx)
        {
            *sh = te.original_sheet;
        }
        self.layout.prompt_height = te.saved_prompt_height;
        self.table_editor_sync_raw_preview(cx);
        if let Some(win) = window {
            self.prompt.input.update(cx, |ed, cx| ed.focus(win, cx));
        }
        self.status_text = SharedString::from(format!(
            "Closed table editor for {} (unsaved edits discarded)",
            te.rel_path
        ));
        cx.notify();
    }

    pub(crate) fn toggle_table_sort_col(&mut self, col_idx: usize, cx: &mut Context<Self>) {
        self.doc.table_sort = match self.doc.table_sort {
            Some(spec) if spec.col_idx == col_idx && spec.dir == TableSortDir::Asc => {
                Some(TableSortSpec {
                    col_idx,
                    dir: TableSortDir::Desc,
                })
            }
            Some(spec) if spec.col_idx == col_idx && spec.dir == TableSortDir::Desc => None,
            _ => Some(TableSortSpec {
                col_idx,
                dir: TableSortDir::Asc,
            }),
        };
        self.doc.active_table_page = 0;
        self.doc.table_scroll.scroll_to_item(0);
        if let Some(wb) = self.doc.active_table.as_ref()
            && let Some(sheet) = wb.active_sheet(self.doc.active_table_sheet)
            && let Some(col) = sheet.columns.get(col_idx)
        {
            self.status_text = match self.doc.table_sort {
                Some(spec) if spec.dir == TableSortDir::Asc => {
                    SharedString::from(format!("Sorted by '{}' ascending ▲", col.header))
                }
                Some(_) => SharedString::from(format!("Sorted by '{}' descending ▼", col.header)),
                None => SharedString::from("Cleared table sort (original row order)"),
            };
        }
        cx.notify();
    }

    pub(crate) fn toggle_table_filter_bar(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.doc.table_filter_open = !self.doc.table_filter_open;
        if self.doc.table_filter_open {
            if let Some(win) = window {
                self.doc
                    .table_filter_input
                    .update(cx, |inp, cx| inp.focus(win, cx));
            }
        } else if !self.doc.table_filter_query.is_empty() {
            self.doc.table_filter_query.clear();
            self.doc.active_table_page = 0;
            if let Some(win) = window {
                self.doc
                    .table_filter_input
                    .update(cx, |inp, cx| inp.set_value("", win, cx));
            }
        }
        cx.notify();
    }

    pub(crate) fn set_table_filter_query(
        &mut self,
        query: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let trimmed = query.trim();
        let clear = trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("clear")
            || trimmed.eq_ignore_ascii_case("off");
        if clear {
            self.doc.table_filter_query.clear();
            self.doc.table_filter_open = false;
            self.doc.active_table_page = 0;
            if let Some(win) = window {
                self.doc
                    .table_filter_input
                    .update(cx, |inp, cx| inp.set_value("", win, cx));
            }
            self.status_text = SharedString::from("Cleared table filter");
        } else {
            self.doc.table_filter_open = true;
            self.doc.table_filter_query = trimmed.to_string();
            self.doc.active_table_page = 0;
            if let Some(win) = window {
                let q = trimmed.to_string();
                self.doc
                    .table_filter_input
                    .update(cx, |inp, cx| inp.set_value(q, win, cx));
            }
            if let Some(wb) = self.doc.active_table.as_ref()
                && let Some(sheet) = wb.active_sheet(self.doc.active_table_sheet)
            {
                let matched = compute_filtered_sorted_rows(
                    sheet,
                    &self.doc.table_filter_query,
                    self.doc.table_sort,
                )
                .len();
                self.status_text = SharedString::from(format!(
                    "Filtered table: showing {matched} / {} rows",
                    sheet.rows.len()
                ));
            }
        }
        cx.notify();
    }

    pub(crate) fn toggle_table_chart_panel(&mut self, cx: &mut Context<Self>) {
        self.doc.table_chart_open = !self.doc.table_chart_open;
        if self.doc.table_chart_open
            && let Some(wb) = self.doc.active_table.as_ref()
            && let Some(sheet) = wb.active_sheet(self.doc.active_table_sheet)
            && (self.doc.table_chart_x_col >= sheet.columns.len()
                || self.doc.table_chart_y_col >= sheet.columns.len())
        {
            let (x, y) = default_chart_columns(sheet);
            self.doc.table_chart_x_col = x;
            self.doc.table_chart_y_col = y;
        }
        cx.notify();
    }

    pub(crate) fn active_table_chart_dataset(&self) -> Option<ChartDataset> {
        let wb = self.doc.active_table.as_ref()?;
        let sheet = wb.active_sheet(self.doc.active_table_sheet)?;
        let rows =
            compute_filtered_sorted_rows(sheet, &self.doc.table_filter_query, self.doc.table_sort);
        build_chart_dataset_from_sheet(
            sheet,
            &rows,
            self.doc.table_chart_kind,
            self.doc.table_chart_x_col,
            self.doc.table_chart_y_col,
        )
    }

    pub(crate) fn run_chart_command(
        &mut self,
        raw_args: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(wb) = self.doc.active_table.clone() else {
            self.status_text =
                SharedString::from("Open a .csv, .tsv, or .xlsx table first to run /chart");
            cx.notify();
            return;
        };
        let Some(sheet) = wb.active_sheet(self.doc.active_table_sheet) else {
            return;
        };
        let spec = parse_chart_command(raw_args);
        let (def_x, def_y) = default_chart_columns(sheet);
        let x_col = spec
            .x_col
            .as_deref()
            .and_then(|s| sheet.resolve_column_index(s))
            .unwrap_or(def_x);
        let y_col = spec
            .y_col
            .as_deref()
            .and_then(|s| sheet.resolve_column_index(s))
            .unwrap_or(def_y);

        self.doc.table_chart_kind = spec.kind;
        self.doc.table_chart_x_col = x_col;
        self.doc.table_chart_y_col = y_col;
        self.doc.table_chart_open = true;
        if !self.layout.zen_mode {
            self.layout.doc_col_open = true;
        }

        let Some(ds) = self.active_table_chart_dataset() else {
            self.status_text = SharedString::from(
                "No numeric values available in the selected Y column to chart",
            );
            cx.notify();
            return;
        };
        let pal = diagram_palette_from_theme(cx.theme());
        let rsvg = render_chart_to_svg(&ds, spec.kind, &pal);
        if let Ok(png_path) =
            ensure_cached_diagram_png(&rsvg.svg, &default_diagrams_cache_dir(), 1.5)
        {
            let uri = path_to_file_uri(&png_path);
            let body = format!(
                "### {} ({})\n\n![{}]({uri})\n",
                ds.title,
                spec.kind.label(),
                ds.title
            );
            if let Ok(turn) = self.store.append_turn(
                &self.active_session_id,
                "assistant",
                &body,
                "",
                "jinrai-chart",
            ) {
                self.turns.push(turn);
            }
            self.sync_results_views(window, cx);
            if self.results.autoscroll {
                self.results.scroll.scroll_to_bottom();
            }
        }
        self.status_text = SharedString::from(format!(
            "{} chart: {} by {} ({} pts)",
            spec.kind.label(),
            ds.y_label,
            ds.x_label,
            ds.points.len()
        ));
        cx.notify();
    }

    pub(crate) fn save_active_table_chart_to_workspace(
        &mut self,
        as_png: bool,
        add_to_board: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
            self.status_text = SharedString::from("Attach a Workspace (Alt+W) to save charts");
            cx.notify();
            return;
        };
        let Some(wb) = self.doc.active_table.as_ref() else {
            return;
        };
        let Some(ds) = self.active_table_chart_dataset() else {
            self.status_text = SharedString::from("No chart data to save");
            cx.notify();
            return;
        };
        let stem = std::path::Path::new(&wb.rel_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("table");
        let kind_slug = self.doc.table_chart_kind.label().to_ascii_lowercase();
        let pal = if as_png {
            diagram_palette_from_theme(cx.theme())
        } else {
            DiagramPalette::light_print()
        };
        let rsvg = render_chart_to_svg(&ds, self.doc.table_chart_kind, &pal);
        let out_dir = root.join("charts");
        let _ = std::fs::create_dir_all(&out_dir);
        let ext = if as_png { "png" } else { "svg" };
        let fname = format!("{stem}_{kind_slug}.{ext}");
        let out_path = out_dir.join(&fname);
        let write_res = if as_png {
            rasterize_svg_to_png_bytes(&rsvg.svg, 2.0)
                .and_then(|(bytes, _, _)| std::fs::write(&out_path, bytes).map_err(Into::into))
        } else {
            std::fs::write(&out_path, rsvg.svg.as_bytes()).map_err(Into::into)
        };
        match write_res {
            Ok(()) => {
                if add_to_board {
                    let _ = append_moodboard_visual(&root, &out_path, &ds.title, "");
                    self.status_text = SharedString::from(format!(
                        "Saved charts/{fname} & pinned to {MOODBOARD_FILENAME}"
                    ));
                } else {
                    self.status_text = SharedString::from(format!("Saved charts/{fname}"));
                }
                self.refresh_workspace_files();
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Chart save failed: {err}"));
                cx.notify();
            }
        }
    }

    // -----------------------------------------------------------------------
    // Phase 15: 3-Region Orthogonal FSM & Non-Disruptive In-Memory DraftStash
    // -----------------------------------------------------------------------

}
