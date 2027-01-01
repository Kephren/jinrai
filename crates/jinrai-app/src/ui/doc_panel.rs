use crate::*;

impl JinraiApp {
    /// Header: Document dropdown (Alt+F, cycle Alt+[/]) + ONLY [Edit], [External], [Close]
    /// High-performance windowed GPUI table viewer for `.csv`, `.tsv`, `.xlsx`, `.xls`, and `.ods`.
    pub(crate) fn render_table_viewer(&self, doc_px: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let secondary = theme.secondary;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let warning = theme.warning;
        let mono_font = theme.mono_font_family.clone();

        let Some(wb) = self.doc.active_table.as_ref() else {
            return div()
                .id("jinrai-table-viewer")
                .test_support()
                .size_full()
                .p_4()
                .text_base()
                .text_color(muted_fg)
                .child("Loading table…")
                .into_any_element();
        };
        let Some(sheet) = wb.active_sheet(self.doc.active_table_sheet) else {
            return div()
                .id("jinrai-table-viewer")
                .test_support()
                .size_full()
                .p_4()
                .text_base()
                .text_color(muted_fg)
                .child("Empty workbook.")
                .into_any_element();
        };

        let filtered_indices = {
            static TABLE_FILTER_CACHE: std::sync::OnceLock<
                std::sync::Mutex<
                    Option<(
                        (String, String, usize, usize, String, Option<TableSortSpec>),
                        Vec<usize>,
                    )>,
                >,
            > = std::sync::OnceLock::new();
            let cache_key = (
                wb.rel_path.clone(),
                sheet.name.clone(),
                sheet.rows.len(),
                sheet.columns.len(),
                self.doc.table_filter_query.clone(),
                self.doc.table_sort,
            );
            let cache = TABLE_FILTER_CACHE.get_or_init(|| std::sync::Mutex::new(None));
            if let Ok(guard) = cache.lock()
                && let Some((ref k, ref v)) = *guard
                && *k == cache_key
            {
                v.clone()
            } else {
                let computed = compute_filtered_sorted_rows(
                    sheet,
                    &self.doc.table_filter_query,
                    self.doc.table_sort,
                );
                if let Ok(mut guard) = cache.lock() {
                    *guard = Some((cache_key, computed.clone()));
                }
                computed
            }
        };
        let raw_total_rows = sheet.rows.len();
        let total_rows = filtered_indices.len();
        let is_filtered = !self.doc.table_filter_query.trim().is_empty();
        let total_pages = total_rows.div_ceil(TABLE_PAGE_SIZE).max(1);
        let page = self.doc.active_table_page.min(total_pages - 1);
        let start_row = page * TABLE_PAGE_SIZE;
        let end_row = (start_row + TABLE_PAGE_SIZE).min(total_rows);
        let visible_indices = &filtered_indices[start_row..end_row];

        let selected_col_idx = self
            .doc.active_table_selected_col
            .filter(|&c| c < sheet.columns.len())
            .or_else(|| {
                sheet
                    .columns
                    .iter()
                    .find(|c| c.col_type.is_numeric())
                    .map(|c| c.index)
            })
            .or_else(|| (!sheet.columns.is_empty()).then_some(0));

        // Delimited Configuration Toolbar (CSV / TSV only): Delimiter Dropdown + Symbol Toggles with Hover Tooltips
        let delim_bar = wb.delimited.map(|cfg| {
            let header_tip = if cfg.has_header {
                "First row is header: ON\nClick to treat row 1 as data (col_1, col_2, …)"
            } else {
                "First row is header: OFF (col_1, col_2, …)\nClick to use row 1 as headers"
            };
            let quotes_tip = if cfg.double_quoted {
                "Double-quoted strings (\"): ON\nParses \"...\" as quoted fields"
            } else {
                "Double-quoted strings (\"): OFF\nTreats \" literally"
            };
            let write_quote_tip = match cfg.quote_on_write {
                QuoteWritePolicy::Minimal => {
                    "Quote on write: Minimal\nQuotes fields only when needed (All / Minimal / Never)"
                }
                QuoteWritePolicy::Always => {
                    "Quote on write: All\nDouble-quotes every field (All / Minimal / Never)"
                }
                QuoteWritePolicy::Never => {
                    "Quote on write: Never\nWrites fields unquoted (All / Minimal / Never)"
                }
            };

            let header_toggle = div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(
                    Switch::new("table-toggle-header-btn")
                        .xsmall()
                        .checked(cfg.has_header)
                        .tooltip(header_tip)
                        .accessibility_label("Header")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.update_active_table_delim_config(
                                |c| c.has_header = !c.has_header,
                                Some(window),
                                cx,
                            );
                        })),
                )
                .child(
                    div()
                        .id("table-header-icon-tip")
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .tooltip(move |window, cx| {
                            build_tooltip(header_tip, window, cx)
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.update_active_table_delim_config(
                                |c| c.has_header = !c.has_header,
                                Some(window),
                                cx,
                            );
                        }))
                        .child(
                            Icon::new(IconName::PanelTop)
                                .xsmall()
                                .text_color(if cfg.has_header { primary } else { muted_fg }),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(if cfg.has_header { fg } else { muted_fg })
                                .child("Header"),
                        ),
                );

            let quotes_toggle = div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(
                    Switch::new("table-toggle-quotes-btn")
                        .xsmall()
                        .checked(cfg.double_quoted)
                        .tooltip(quotes_tip)
                        .accessibility_label("Quotes")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.update_active_table_delim_config(
                                |c| c.double_quoted = !c.double_quoted,
                                Some(window),
                                cx,
                            );
                        })),
                )
                .child(
                    div()
                        .id("table-quotes-icon-tip")
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .tooltip(move |window, cx| {
                            build_tooltip(quotes_tip, window, cx)
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.update_active_table_delim_config(
                                |c| c.double_quoted = !c.double_quoted,
                                Some(window),
                                cx,
                            );
                        }))
                        .child(
                            Icon::new(IconName::Quote)
                                .xsmall()
                                .text_color(if cfg.double_quoted { primary } else { muted_fg }),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(if cfg.double_quoted { fg } else { muted_fg })
                                .child("Quotes"),
                        ),
                );

            let write_quote_dropdown = div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .id("table-write-quote-icon-tip")
                        .tooltip(move |window, cx| {
                            build_tooltip(write_quote_tip, window, cx)
                        })
                        .child(
                            Icon::new(IconName::TextQuote)
                                .xsmall()
                                .text_color(if cfg.quote_on_write == QuoteWritePolicy::Never {
                                    muted_fg
                                } else {
                                    primary
                                }),
                        ),
                )
                .child(
                    div()
                        .w(px(94.))
                        .flex_shrink_0()
                        .child(self.render_picker_trigger(
                            PickerKind::TableWriteQuotes,
                            "table-write-quote-select",
                            "Minimal",
                            false,
                            cx,
                        )),
                );

            div()
                .id("jinrai-table-delim-bar")
                .test_support()
                .w_full()
                .px_2()
                .py_1()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .bg(bg)
                .border_b_1()
                .border_color(border)
                .child(
                    div()
                        .w(px(126.))
                        .flex_shrink_0()
                        .child(self.render_picker_trigger(
                            PickerKind::TableDelimiter,
                            "table-delim-select",
                            "Delimiter…",
                            false,
                            cx,
                        )),
                )
                .child(header_toggle)
                .child(quotes_toggle)
                .child(write_quote_dropdown)
        });

        // Compute smart per-column pixel widths from header + first 40 visible rows (tighter Phase 14 density!)
        let cell_px = doc_px;
        let col_widths: Vec<f32> = sheet
            .columns
            .iter()
            .map(|col| {
                let mut max_ch = col.header.chars().count().max(col.key.chars().count() + 4);
                for &ri in visible_indices.iter().take(40) {
                    if let Some(cell) = sheet.rows.get(ri).and_then(|r| r.get(col.index)) {
                        max_ch = max_ch.max(cell.display().chars().count());
                    }
                }
                ((max_ch.min(28) as f32) * (cell_px * 0.60) + 16.0).clamp(72.0, 224.0)
            })
            .collect();
        {
            let mut spans = self.doc.table_col_x_spans.borrow_mut();
            spans.clear();
            let mut x = 42.0_f32;
            for &w in &col_widths {
                spans.push((x, x + w));
                x += w;
            }
        }

        // 3. Sticky Column Header Row (tight, copy-only preview + click-to-focus when Table Editor is open)
        let editor_on_this_sheet = self.doc.active_table_editor.as_ref().is_some_and(|te| {
            te.rel_path == wb.rel_path && te.sheet_idx == self.doc.active_table_sheet
        });
        let editor_active_coord = self
            .doc.active_table_editor
            .as_ref()
            .filter(|te| te.rel_path == wb.rel_path && te.sheet_idx == self.doc.active_table_sheet)
            .map(|te| (te.active_row, te.active_col));

        let mut header_row = div()
            .flex()
            .flex_row()
            .items_stretch()
            .bg(secondary)
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .w(px(42.))
                    .flex_shrink_0()
                    .px_1()
                    .py_0p5()
                    .border_r_1()
                    .border_color(border)
                    .flex()
                    .items_center()
                    .justify_end()
                    .text_base()
                    .font_family(mono_font.clone())
                    .text_color(muted_fg)
                    .child("#"),
            );

        for col in &sheet.columns {
            let ci = col.index;
            let w = col_widths[ci];
            let is_sel = selected_col_idx == Some(ci);
            let is_hdr_active = editor_active_coord == Some((None, ci));
            let type_glyph = match col.col_type {
                ColumnType::Currency => "$",
                ColumnType::Percent => "%",
                ColumnType::Number => "#",
                ColumnType::Bool => "✓",
                ColumnType::Date => "D",
                ColumnType::Text => "Aa",
                ColumnType::Empty => "·",
            };
            let sort_glyph = match self.doc.table_sort {
                Some(spec) if spec.col_idx == ci && spec.dir == TableSortDir::Asc => " ▲",
                Some(spec) if spec.col_idx == ci && spec.dir == TableSortDir::Desc => " ▼",
                _ => "",
            };
            let hdr_title = format!("{}{sort_glyph}", col.header);
            let can_yank_table = wb.kind.is_writable();
            let hdr_tip = if can_yank_table {
                format!(
                    "Click to sort by {} (▲ / ▼ / Reset)\nDouble-click to yank column into Prompt",
                    col.header
                )
            } else {
                format!(
                    "Click to sort by {} (▲ / ▼ / Reset) & inspect stats",
                    col.header
                )
            };
            let sub_key = format!("{} • {} • {type_glyph}", col.excel_col, col.key);
            header_row = header_row.child(
                div()
                    .id(SharedString::from(format!("table-col-hdr-{ci}")))
                    .test_support()
                    .w(px(w))
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .border_r_1()
                    .border_color(if is_hdr_active { primary } else { border })
                    .bg(if is_hdr_active {
                        primary.opacity(0.24)
                    } else if is_sel {
                        primary.opacity(0.16)
                    } else {
                        secondary
                    })
                    .hover(|s| s.bg(primary.opacity(0.12)))
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .gap(px(0.5))
                    .tooltip(move |window, cx| {
                        build_tooltip(&hdr_tip, window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.doc.active_table_selected_col = Some(ci);
                            this.doc.active_table_selected_row = None;
                            this.doc.active_table_selected_cell = None;
                            this.doc.active_table_axis_is_col = true;
                            this.workspace.dataspace_depth = 2;
                            if editor_on_this_sheet {
                                this.table_editor_select_cell(
                                    None,
                                    ci,
                                    ev.click_count >= 2,
                                    Some(window),
                                    cx,
                                );
                            } else if ev.click_count >= 2 && can_yank_table {
                                if ev.modifiers.shift {
                                    this.start_edit_ws_file_in_prompt(None, window, cx);
                                } else {
                                    this.start_edit_ws_snippet_in_prompt(None, window, cx);
                                }
                            } else {
                                this.toggle_table_sort_col(ci, cx);
                            }
                        }),
                    )
                    .child(
                        div()
                            .text_size(px(cell_px))
                            .font_semibold()
                            .whitespace_nowrap()
                            .text_color(if is_sel || is_hdr_active || !sort_glyph.is_empty() {
                                primary
                            } else {
                                fg
                            })
                            .truncate()
                            .child(hdr_title),
                    )
                    .child(
                        div()
                            .text_base()
                            .font_family(mono_font.clone())
                            .whitespace_nowrap()
                            .text_color(muted_fg)
                            .truncate()
                            .child(sub_key),
                    ),
            );
        }

        // 4. Windowed Data Rows (max TABLE_PAGE_SIZE = 200 rows per frame -> constant 60-120 fps!)
        let mut rows_col = div()
            .id("jinrai-table-rows")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.doc.table_scroll);

        if visible_indices.is_empty() {
            rows_col = rows_col.child(
                div()
                    .px_3()
                    .py_4()
                    .text_base()
                    .text_color(muted_fg)
                    .child(if is_filtered {
                        "No rows match the active filter. Clear the filter to view all rows."
                    } else {
                        "No data rows in this sheet yet. Populate it with `/write`."
                    }),
            );
        } else {
            let can_yank_table = wb.kind.is_writable();
            let selected_row_idx = self.doc.active_table_selected_row;
            let selected_cell = self.doc.active_table_selected_cell;
            for (offset, &data_row_idx) in visible_indices.iter().enumerate() {
                let row = &sheet.rows[data_row_idx];
                let r_num = data_row_idx + 1;
                let is_row_sel = selected_row_idx == Some(data_row_idx);
                let row_bg = if is_row_sel {
                    primary.opacity(0.12)
                } else if offset % 2 == 1 {
                    secondary.opacity(0.32)
                } else {
                    bg
                };
                let mut row_el = div()
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .bg(row_bg)
                    .border_b_1()
                    .border_color(border.opacity(0.45))
                    .child(
                        div()
                            .id(SharedString::from(format!("table-row-num-{data_row_idx}")))
                            .test_support()
                            .w(px(42.))
                            .flex_shrink_0()
                            .px_1()
                            .py_0p5()
                            .border_r_1()
                            .border_color(border.opacity(0.65))
                            .bg(if is_row_sel {
                                primary.opacity(0.22)
                            } else {
                                row_bg
                            })
                            .hover(|s| s.bg(primary.opacity(0.14)))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_end()
                            .text_base()
                            .font_family(mono_font.clone())
                            .text_color(if is_row_sel { primary } else { muted_fg })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                    if editor_on_this_sheet {
                                        let cur_c = this
                                            .doc.active_table_editor
                                            .as_ref()
                                            .map(|te| te.active_col)
                                            .unwrap_or(0);
                                        this.table_editor_select_cell(
                                            Some(data_row_idx),
                                            cur_c,
                                            ev.click_count >= 2,
                                            Some(window),
                                            cx,
                                        );
                                    } else if ev.click_count >= 2 && can_yank_table {
                                        if ev.modifiers.shift {
                                            this.start_edit_ws_file_in_prompt(None, window, cx);
                                        } else {
                                            this.doc.active_table_selected_row = Some(data_row_idx);
                                            this.doc.active_table_selected_col = None;
                                            this.doc.active_table_selected_cell = None;
                                            this.doc.active_table_axis_is_col = false;
                                            this.workspace.dataspace_depth = 2;
                                            this.start_edit_ws_snippet_in_prompt(None, window, cx);
                                        }
                                    } else {
                                        if this.doc.active_table_selected_row == Some(data_row_idx)
                                            && this.doc.active_table_selected_cell.is_none()
                                        {
                                            this.doc.active_table_selected_row = None;
                                            this.doc.active_table_selected_col = None;
                                        } else {
                                            this.doc.active_table_selected_row = Some(data_row_idx);
                                            this.doc.active_table_selected_col = None;
                                            this.doc.active_table_selected_cell = None;
                                            this.doc.active_table_axis_is_col = false;
                                            this.workspace.dataspace_depth = 2;
                                        }
                                        cx.notify();
                                    }
                                }),
                            )
                            .child(r_num.to_string()),
                    );

                for col in &sheet.columns {
                    let ci = col.index;
                    let w = col_widths[ci];
                    let is_sel = selected_col_idx == Some(ci);
                    let is_cell_sel = selected_cell == Some((data_row_idx, ci))
                        || editor_active_coord == Some((Some(data_row_idx), ci));
                    let cell = row.get(ci).unwrap_or(&CellValue::Empty);
                    let is_num = col.col_type.is_numeric() || cell.is_numeric_like();
                    let is_formula = matches!(cell, CellValue::Formula { .. });
                    let disp = cell.display();

                    let mut cell_div = div()
                        .id(SharedString::from(format!("doc-tbl-c-{data_row_idx}-{ci}")))
                        .test_support()
                        .w(px(w))
                        .flex_shrink_0()
                        .px_1p5()
                        .py_0p5()
                        .border_r_1()
                        .border_color(if is_cell_sel {
                            primary
                        } else {
                            border.opacity(0.45)
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(primary.opacity(0.10)))
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(cell_px))
                        .text_color(if is_formula { warning } else { fg })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                let same_spot_dbl = ev.click_count >= 2
                                    && this.doc.last_doc_click_pos.is_some_and(|(p, t)| {
                                        t.elapsed().as_millis() <= 600
                                            && (f32::from(p.x - ev.position.x)).abs() <= 6.0
                                            && (f32::from(p.y - ev.position.y)).abs() <= 6.0
                                    });
                                let (eff_row, eff_col) = if ev.click_count == 1 || !same_spot_dbl {
                                    this.doc.last_doc_click_pos =
                                        Some((ev.position, std::time::Instant::now()));
                                    if this.workspace.dataspace_depth <= 1 {
                                        this.doc.active_table_axis_is_col = false;
                                    }
                                    this.doc.active_table_selected_row = Some(data_row_idx);
                                    this.doc.active_table_selected_col = Some(ci);
                                    this.doc.active_table_selected_cell = Some((data_row_idx, ci));
                                    this.workspace.dataspace_depth = 3;
                                    (data_row_idx, ci)
                                } else {
                                    this.doc
                                        .active_table_selected_cell
                                        .unwrap_or((data_row_idx, ci))
                                };
                                if editor_on_this_sheet {
                                    this.table_editor_select_cell(
                                        Some(eff_row),
                                        eff_col,
                                        ev.click_count >= 2,
                                        Some(window),
                                        cx,
                                    );
                                } else if ev.click_count >= 2 && can_yank_table {
                                    if ev.modifiers.shift {
                                        this.start_edit_ws_file_in_prompt(None, window, cx);
                                    } else {
                                        this.start_edit_ws_snippet_in_prompt(None, window, cx);
                                    }
                                } else {
                                    cx.notify();
                                }
                            }),
                        );
                    if is_cell_sel {
                        cell_div = cell_div.bg(primary.opacity(0.20));
                    } else if is_sel {
                        cell_div = cell_div.bg(primary.opacity(0.07));
                    }
                    if is_num {
                        cell_div = cell_div
                            .justify_end()
                            .font_family(mono_font.clone());
                    }
                    cell_div = cell_div.child(
                        div()
                            .min_w_0()
                            .whitespace_nowrap()
                            .truncate()
                            .child(disp),
                    );
                    row_el = row_el.child(cell_div);
                }
                rows_col = rows_col.child(row_el);
            }
        }
        let can_yank_table_tail = wb.kind.is_writable();
        rows_col = rows_col.child(
            div()
                .id("jinrai-table-empty-tail")
                .test_support()
                .flex_1()
                .min_h(px(32.))
                .w_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        if this.has_open_dropdown(cx) || this.overlays.swallow_pointer_until_up {
                            return;
                        }
                        if ev.click_count >= 2
                            && can_yank_table_tail
                            && this.workspace.pending_approvals.is_empty()
                        {
                            this.start_edit_ws_file_in_prompt(None, window, cx);
                            cx.stop_propagation();
                        }
                    }),
                ),
        );

        // 5. Instant Column Summary Bar (recomputed over filtered rows!) + Filter/Chart Toggles + Copy/Pluck
        let filtered_prefix = if is_filtered {
            format!("[{total_rows}/{raw_total_rows}] ")
        } else {
            String::new()
        };
        let summary_text = if let Some((r, c)) = self.doc.active_table_selected_cell
            && let Some(col) = compute_column_stats_for_rows(sheet, c, &filtered_indices)
        {
            let coord = format!(
                "{}{}",
                col.excel_col,
                if sheet.has_header { r + 2 } else { r + 1 }
            );
            let raw_val = sheet.raw_cell_text(Some(r), c);
            format!("{filtered_prefix}{coord} = {raw_val}  |  {}", col.format_summary())
        } else {
            selected_col_idx
                .and_then(|ci| compute_column_stats_for_rows(sheet, ci, &filtered_indices))
                .map(|c| format!("{filtered_prefix}{}", c.format_summary()))
                .unwrap_or_else(|| {
                    "Click any column header to sort, or any cell/row # to inspect & copy"
                        .to_string()
                })
        };
        let summary_bar = div()
            .id("jinrai-table-summary-bar")
            .test_support()
            .w_full()
            .px_2()
            .py_1()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_1p5()
            .bg(secondary.opacity(0.75))
            .border_t_1()
            .border_color(border)
            .child(
                div()
                    .flex_1()
                    .min_w(px(100.))
                    .text_base()
                    .font_family(mono_font.clone())
                    .text_color(fg)
                    .truncate()
                    .child(summary_text),
            )
            .when(total_pages > 1, |bar| {
                bar.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .flex_shrink_0()
                        .child(
                            Button::new("table-page-prev-btn")
                                .large().h(px(28.)).px_2()
                                .outline()
                                .disabled(page == 0)
                                .label("«")
                                .tooltip("Previous 200 rows")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.doc.active_table_page > 0 {
                                        this.doc.active_table_page -= 1;
                                        this.doc.table_scroll.scroll_to_item(0);
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_family(mono_font.clone())
                                .text_color(muted_fg)
                                .child(format!(
                                    "{}–{} / {}",
                                    start_row + 1,
                                    end_row,
                                    total_rows
                                )),
                        )
                        .child(
                            Button::new("table-page-next-btn")
                                .large().h(px(28.)).px_2()
                                .outline()
                                .disabled(page + 1 >= total_pages)
                                .label("»")
                                .tooltip("Next 200 rows")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.doc.active_table_page + 1 < total_pages {
                                        this.doc.active_table_page += 1;
                                        this.doc.table_scroll.scroll_to_item(0);
                                        cx.notify();
                                    }
                                })),
                        ),
                )
            });

        let total_grid_w: f32 = 48.0 + col_widths.iter().sum::<f32>();

        let filter_bar = (self.doc.table_filter_open || is_filtered).then(|| {
            div()
                .id("jinrai-table-filter-bar")
                .test_support()
                .w_full()
                .px_2()
                .py_1()
                .bg(secondary.opacity(0.65))
                .border_b_1()
                .border_color(border)
                .flex()
                .items_center()
                .gap_1p5()
                .child(Icon::new(IconName::ListFilter).xsmall().text_color(primary))
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(&self.doc.table_filter_input)
                            .id("table-filter-input")
                            .aria_label("Filter table rows")
                            .text_base(),
                    ),
                )
                .child(
                    div()
                        .id("jinrai-table-filter-count")
                        .test_support()
                        .flex_shrink_0()
                        .text_base()
                        .font_family(mono_font.clone())
                        .text_color(muted_fg)
                        .child(format!("{total_rows} / {raw_total_rows}")),
                )
                .child(
                    Button::new("table-filter-clear-btn")
                        .outline()
                        .xsmall()
                        .icon(Icon::new(IconName::X))
                        .tooltip("Clear filter and close bar (/filter clear)")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.set_table_filter_query("clear", Some(window), cx);
                        })),
                )
        });

        let chart_panel = self.doc.table_chart_open.then(|| {
            self.render_table_chart_panel(sheet, &filtered_indices, cx)
        });

        div()
            .id("jinrai-table-viewer")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .when_some(delim_bar, |el, bar| el.child(bar))
            .when_some(filter_bar, |el, bar| el.child(bar))
            .when_some(chart_panel, |el, panel| el.child(panel))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .id("jinrai-table-hscroll")
                            .size_full()
                            .flex()
                            .flex_col()
                            .overflow_x_scroll()
                            .track_scroll(&self.doc.table_h_scroll)
                            .pb_2p5()
                            .child(
                                div()
                                    .min_w(px(total_grid_w))
                                    .flex_1()
                                    .min_h_0()
                                    .flex()
                                    .flex_col()
                                    .child(header_row)
                                    .child(
                                        div()
                                            .relative()
                                            .flex_1()
                                            .min_h_0()
                                            .w_full()
                                            .child(rows_col)
                                            .child(Scrollbar::vertical(&self.doc.table_scroll)),
                                    ),
                            ),
                    )
                    .child(Scrollbar::horizontal(&self.doc.table_h_scroll)),
            )
            .child(summary_bar)
            .into_any_element()
    }


    pub(crate) fn render_prompt_table_editor(&self, editor_h: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let secondary = theme.secondary;
        let title_bar = theme.title_bar;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let warning = theme.warning;
        let mono_font = theme.mono_font_family.clone();

        let Some(te) = self.doc.active_table_editor.as_ref() else {
            return div().into_any_element();
        };
        let Some(sheet) = self
            .doc.active_table
            .as_ref()
            .and_then(|wb| wb.sheets.get(te.sheet_idx))
        else {
            return div()
                .id("jinrai-prompt-table-editor")
                .test_support()
                .h(px(editor_h))
                .p_2()
                .text_base()
                .text_color(muted_fg)
                .child("Table sheet unavailable.")
                .into_any_element();
        };

        let coord_lbl = te.coord_label(sheet);
        let undo_count = te.undo_stack.len();
        let active_row = te.active_row;
        let active_col = te.active_col;
        let allow_truncate = self.results.markdown_formatted;
        let cell_px = self.config.ui.doc_font_size.clamp(10.0, 28.0);

        // Window around active row (up to 60 rows around cursor for instant 120 fps editing)
        let total_rows = sheet.rows.len();
        let focus_r = active_row.unwrap_or(0).min(total_rows.saturating_sub(1));
        let win_start = focus_r.saturating_sub(20);
        let win_end = (win_start + 60).min(total_rows);
        let visible_rows = &sheet.rows[win_start..win_end];

        let col_widths: Vec<f32> = sheet
            .columns
            .iter()
            .map(|col| {
                let mut max_ch = col.header.chars().count().max(6);
                for row in visible_rows.iter().take(40) {
                    if let Some(cell) = row.get(col.index) {
                        max_ch = max_ch.max(cell.display().chars().count());
                    }
                }
                if allow_truncate {
                    ((max_ch.min(22) as f32) * (cell_px * 0.60) + 14.0).clamp(64.0, 180.0)
                } else {
                    ((max_ch as f32) * (cell_px * 0.62) + 18.0).clamp(72.0, 640.0)
                }
            })
            .collect();

        // 1. Compact Header & Action Bar (with Ctrl+I AI/Cmd button!)
        let header_bar = div()
            .w_full()
            .px_2()
            .py_1()
            .bg(title_bar)
            .border_b_1()
            .border_color(primary.opacity(0.6))
            .flex()
            .items_center()
            .justify_between()
            .gap_1p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .min_w_0()
                    .child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(primary.opacity(0.18))
                            .border_1()
                            .border_color(primary.opacity(0.5))
                            .text_base()
                            .font_family(mono_font.clone())
                            .font_semibold()
                            .text_color(primary)
                            .child(coord_lbl),
                    )
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(fg)
                            .truncate()
                            .child(format!(
                                "{} ({}×{})",
                                te.rel_path,
                                sheet.rows.len(),
                                sheet.columns.len()
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_shrink_0()
                    .child(
                        Button::new("tbl-ed-add-row")
                            .large().h(px(28.)).px_2()
                            .outline()
                            .label("+Row")
                            .tooltip("Insert blank row below active row")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.table_editor_add_row(window, cx);
                            })),
                    )
                    .child(
                        Button::new("tbl-ed-del-row")
                            .large().h(px(28.)).px_2()
                            .outline()
                            .disabled(active_row.is_none())
                            .label("−Row")
                            .tooltip("Delete active row")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.table_editor_delete_row(window, cx);
                            })),
                    )
                    .child(
                        Button::new("tbl-ed-add-col")
                            .large().h(px(28.)).px_2()
                            .outline()
                            .label("+Col")
                            .tooltip("Append new column")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.table_editor_add_col(window, cx);
                            })),
                    )
                    .child(
                        Button::new("tbl-ed-paste")
                            .large().h(px(28.)).px_2()
                            .outline()
                            .label("Paste")
                            .tooltip(sc_hint("Paste delimited data at active cell (Ctrl+V)\nSupports TSV, CSV, |, ;, Markdown tables"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.table_editor_paste_delimited(window, cx);
                            })),
                    )
                    .child(
                        Button::new("tbl-ed-copy")
                            .xsmall()
                            .outline()
                            .icon(Icon::new(IconName::Copy))
                            .tooltip(sc_hint("Copy active cell (Ctrl+C)"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.table_editor_copy_selection(false, cx);
                            })),
                    )
                    .child(
                        Button::new("tbl-ed-undo")
                            .large().h(px(28.)).px_2()
                            .outline()
                            .disabled(undo_count == 0)
                            .label(if undo_count > 0 {
                                format!("Undo ({undo_count})")
                            } else {
                                "Undo".to_string()
                            })
                            .tooltip(sc_hint("Undo last grid edit (Ctrl+Z)"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.table_editor_undo(Some(window), cx);
                            })),
                    )
                    .child(
                        Button::new("tbl-ed-ai-popup")
                            .large().h(px(28.)).px_2()
                            .outline()
                            .icon(Icon::new(IconName::MessageSquareText))
                            .label(sc_hint("Smart (Alt+I)"))
                            .tooltip(sc_hint("Open Smart Command Popup (Alt+I)\nKeeps your table grid open"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_ai_drawer(window, cx);
                            })),
                    )
                    .when_some(self.latest_stashed_draft_rel(), |row, stashed_rel| {
                        let back_rel = stashed_rel.clone();
                        row.child(
                            Button::new("tbl-ed-stash-return")
                                .large().h(px(28.)).px_2()
                                .outline()
                                .label(format!("← {stashed_rel} ●"))
                                .tooltip(compact_tooltip(format!(
                                    "Stash table edits & return to draft:\n{stashed_rel}"
                                )))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.restore_stashed_draft(&back_rel, window, cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("tbl-ed-save")
                            .large().h(px(28.)).px_2()
                            .primary()
                            .icon(Icon::new(IconName::Save))
                            .label("Save")
                            .tooltip(sc_hint("Commit table edits to disk & return (Ctrl+Enter)\nCtrl+S saves in place"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.save_table_editor_to_disk(true, Some(window), cx);
                            })),
                    )
                    .child(
                        Button::new("tbl-ed-cancel")
                            .xsmall()
                            .outline()
                            .icon(Icon::new(IconName::X))
                            .tooltip(sc_hint("Discard unsaved table edits & exit (Ctrl+L)"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cancel_table_editor(Some(window), cx);
                            })),
                    ),
            );

        // 2. Full-Width Untruncated Active Cell / Formula Bar
        let formula_bar = div()
            .w_full()
            .px_2()
            .py_1()
            .bg(bg)
            .border_b_1()
            .border_color(border)
            .flex()
            .items_center()
            .gap_1p5()
            .capture_action(cx.listener(|this, ev: &InputEnter, window, cx| {
                if ev.secondary {
                    this.save_table_editor_to_disk(true, Some(window), cx);
                } else {
                    this.table_editor_commit_cell_input(cx);
                    let delta_r = if ev.shift { -1 } else { 1 };
                    this.table_editor_move(delta_r, 0, false, false, window, cx);
                }
                cx.stop_propagation();
            }))
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                if ks.key == "tab" && !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform {
                    this.table_editor_move(
                        0,
                        if ks.modifiers.shift { -1 } else { 1 },
                        true,
                        true,
                        window,
                        cx,
                    );
                    cx.stop_propagation();
                } else if ks.key == "escape" {
                    this.table_editor_commit_cell_input(cx);
                    if let Some(te) = this.doc.active_table_editor.as_mut() {
                        te.editing_cell = false;
                    }
                    window.focus(&this.doc.table_editor_focus, cx);
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .text_base()
                    .font_family(mono_font.clone())
                    .text_color(muted_fg)
                    .child("fx"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if let Some(te) = this.doc.active_table_editor.as_mut() {
                                te.editing_cell = true;
                            }
                            cx.notify();
                        }),
                    )
                    .child(
                        Input::new(&self.doc.table_editor_cell_input)
                            .id("tbl-ed-cell-input")
                            .aria_label("Active table cell value")
                            .text_base(),
                    ),
            );

        // 3. Compact Scrollable Interactive Grid (single-line nowrap, full keyboard nav)
        let mut grid_hdr = div()
            .flex_shrink_0()
            .flex()
            .flex_row()
            .items_stretch()
            .bg(secondary)
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .w(px(36.))
                    .flex_shrink_0()
                    .px_1()
                    .py_0p5()
                    .border_r_1()
                    .border_color(border)
                    .flex()
                    .items_center()
                    .justify_end()
                    .text_base()
                    .font_family(mono_font.clone())
                    .text_color(muted_fg)
                    .child("#"),
            );
        for col in &sheet.columns {
            let ci = col.index;
            let w = col_widths[ci];
            let is_active = active_row.is_none() && active_col == ci;
            let mut label_el = div()
                .min_w_0()
                .text_base()
                .font_semibold()
                .whitespace_nowrap()
                .text_color(if is_active { primary } else { fg });
            if allow_truncate {
                label_el = label_el.truncate();
            }
            grid_hdr = grid_hdr.child(
                div()
                    .id(SharedString::from(format!("tbl-ed-hdr-{ci}")))
                    .w(px(w))
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .border_r_1()
                    .border_color(if is_active { primary } else { border })
                    .bg(if is_active {
                        primary.opacity(0.24)
                    } else {
                        secondary
                    })
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.table_editor_select_cell(
                                None,
                                ci,
                                ev.click_count >= 2,
                                Some(window),
                                cx,
                            );
                        }),
                    )
                    .child(label_el.child(format!("{}: {}", col.excel_col, col.header))),
            );
        }

        let mut grid_rows = div()
            .id("tbl-ed-rows")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.doc.table_editor_scroll);

        for (off, row) in visible_rows.iter().enumerate() {
            let r_idx = win_start + off;
            let is_r_active = active_row == Some(r_idx);
            let r_bg = if is_r_active {
                primary.opacity(0.10)
            } else if off % 2 == 1 {
                secondary.opacity(0.28)
            } else {
                bg
            };
            let mut r_el = div()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_stretch()
                .bg(r_bg)
                .border_b_1()
                .border_color(border.opacity(0.4))
                .child(
                    div()
                        .w(px(36.))
                        .flex_shrink_0()
                        .px_1()
                        .py_0p5()
                        .border_r_1()
                        .border_color(border.opacity(0.6))
                        .flex()
                        .items_center()
                        .justify_end()
                        .text_base()
                        .font_family(mono_font.clone())
                        .text_color(if is_r_active { primary } else { muted_fg })
                        .child((r_idx + 1).to_string()),
                );
            for col in &sheet.columns {
                let ci = col.index;
                let w = col_widths[ci];
                let is_active = active_row == Some(r_idx) && active_col == ci;
                let cell = row.get(ci).unwrap_or(&CellValue::Empty);
                let is_num = col.col_type.is_numeric() || cell.is_numeric_like();
                let is_formula = matches!(cell, CellValue::Formula { .. });
                let disp = cell.display();
                let mut val_div = div().min_w_0().whitespace_nowrap();
                if allow_truncate {
                    val_div = val_div.truncate();
                }
                let mut c_el = div()
                    .id(SharedString::from(format!("tbl-ed-c-{r_idx}-{ci}")))
                    .w(px(w))
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .border_r_1()
                    .border_color(if is_active {
                        primary
                    } else {
                        border.opacity(0.4)
                    })
                    .bg(if is_active {
                        primary.opacity(0.24)
                    } else {
                        r_bg
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .text_size(px(cell_px))
                    .text_color(if is_formula { warning } else { fg })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.table_editor_select_cell(
                                Some(r_idx),
                                ci,
                                ev.click_count >= 2,
                                Some(window),
                                cx,
                            );
                        }),
                    );
                if is_num {
                    c_el = c_el.justify_end().font_family(mono_font.clone());
                }
                r_el = r_el.child(c_el.child(val_div.child(disp)));
            }
            grid_rows = grid_rows.child(r_el);
        }

        let total_w: f32 = 36.0 + col_widths.iter().sum::<f32>();

        div()
            .id("jinrai-prompt-table-editor")
            .test_support()
            .track_focus(&self.doc.table_editor_focus)
            .w_full()
            .h(px(editor_h.max(170.0)))
            .rounded_md()
            .overflow_hidden()
            .bg(bg)
            .border_1()
            .border_color(primary.opacity(0.7))
            .flex()
            .flex_col()
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                // Only handle grid navigation keys when focus is on the grid (not inside the cell text input)
                if this.doc.active_table_editor.as_ref().is_some_and(|te| te.editing_cell) {
                    return;
                }
                let ctrl = ks.modifiers.control || ks.modifiers.platform;
                let alt = ks.modifiers.alt;
                if ctrl && !alt {
                    match ks.key.as_str() {
                        "v" => {
                            this.table_editor_paste_delimited(window, cx);
                            cx.stop_propagation();
                        }
                        "c" => {
                            this.table_editor_copy_selection(ks.modifiers.shift, cx);
                            cx.stop_propagation();
                        }
                        "z" => {
                            this.table_editor_undo(Some(window), cx);
                            cx.stop_propagation();
                        }
                        _ => {}
                    }
                    return;
                }
                if !ctrl && !alt {
                    match ks.key.as_str() {
                        "up" | "k" => {
                            this.table_editor_move(-1, 0, false, false, window, cx);
                            cx.stop_propagation();
                        }
                        "down" | "j" => {
                            this.table_editor_move(1, 0, false, false, window, cx);
                            cx.stop_propagation();
                        }
                        "left" | "h" => {
                            this.table_editor_move(0, -1, false, false, window, cx);
                            cx.stop_propagation();
                        }
                        "right" | "l" => {
                            this.table_editor_move(0, 1, false, false, window, cx);
                            cx.stop_propagation();
                        }
                        "tab" => {
                            this.table_editor_move(
                                0,
                                if ks.modifiers.shift { -1 } else { 1 },
                                true,
                                false,
                                window,
                                cx,
                            );
                            cx.stop_propagation();
                        }
                        "enter" | "i" | "f2" => {
                            if let Some(te) = this.doc.active_table_editor.as_mut() {
                                te.editing_cell = true;
                            }
                            this.doc.table_editor_cell_input
                                .update(cx, |inp, cx| inp.focus(window, cx));
                            cx.notify();
                            cx.stop_propagation();
                        }
                        "u" => {
                            this.table_editor_undo(Some(window), cx);
                            cx.stop_propagation();
                        }
                        "backspace" | "delete" => {
                            this.doc.table_editor_cell_input
                                .update(cx, |inp, cx| inp.set_value("", window, cx));
                            this.table_editor_commit_cell_input(cx);
                            cx.stop_propagation();
                        }
                        _ => {
                            // Spreadsheet-style instant type-to-edit on a selected cell!
                            // (In Vim mode, `h/j/k/l/i/u` stay grid commands above while numbers/formulas/other chars edit right away.)
                            if let Some(ch_str) = ks.key_char.as_deref()
                                && ch_str.chars().count() == 1
                                && !ch_str.chars().next().unwrap().is_control()
                            {
                                let initial = ch_str.to_string();
                                if let Some(te) = this.doc.active_table_editor.as_mut() {
                                    te.editing_cell = true;
                                }
                                this.doc.table_editor_cell_input.update(cx, |inp, cx| {
                                    inp.set_value(initial, window, cx);
                                    inp.focus(window, cx);
                                });
                                cx.notify();
                                cx.stop_propagation();
                            }
                        }
                    }
                }
            }))
            .child(header_bar)
            .child(formula_bar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .id("tbl-ed-x-scroll")
                            .size_full()
                            .overflow_x_scroll()
                            .track_scroll(&self.doc.table_editor_h_scroll)
                            .pb_2p5()
                            .child(
                                div()
                                    .min_w(px(total_w))
                                    .h_full()
                                    .flex()
                                    .flex_col()
                                    .child(grid_hdr)
                                    .child(
                                        div()
                                            .relative()
                                            .flex_1()
                                            .min_h_0()
                                            .w_full()
                                            .child(grid_rows)
                                            .child(Scrollbar::vertical(
                                                &self.doc.table_editor_scroll,
                                            )),
                                    ),
                            ),
                    )
                    .child(Scrollbar::horizontal(&self.doc.table_editor_h_scroll)),
            )
            .into_any_element()
    }


    pub(crate) fn render_structured_viewer(&self, doc_px: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let secondary = theme.secondary;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let danger = theme.danger;
        let warning = theme.warning;
        let success = theme.success;
        let info = theme.info;
        let list_hover = theme.list_hover;
        let mono_font = theme.mono_font_family.clone();
        let code_px = doc_px;

        let Some(doc) = self.doc.active_structured.as_ref() else {
            return div()
                .id("jinrai-structured-viewer")
                .test_support()
                .size_full()
                .p_4()
                .text_base()
                .text_color(muted_fg)
                .child("No structured document open.")
                .into_any_element();
        };

        let all_lines: Vec<&str> = if doc.raw.is_empty() {
            vec![""]
        } else {
            doc.raw.split('\n').collect()
        };
        let total_lines = all_lines.len().max(1);
        let total_pages = total_lines.div_ceil(STRUCTURED_PAGE_SIZE).max(1);
        let page = self.doc.active_structured_page.min(total_pages - 1);
        let start_idx = page * STRUCTURED_PAGE_SIZE;
        let end_idx = (start_idx + STRUCTURED_PAGE_SIZE).min(total_lines);

        let selected_node = self
            .doc.active_structured_node
            .and_then(|i| doc.nodes.get(i));
        let sel_span = selected_node.map(|n| (n.line_start, n.line_end));
        let err_line = doc.validation.error_line();
        let is_valid = doc.validation.is_valid();
        let badge_text = doc.validation.badge(doc.format);
        let err_detail = match &doc.validation {
            StructuredValidation::Invalid { message, .. } => Some(message.clone()),
            StructuredValidation::Valid { .. } => None,
        };

        // Top utility strip: validation badge (click error to jump), selected path span, Format + pagination
        let mut toolbar = div()
            .w_full()
            .px_2()
            .py_1()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .bg(secondary.opacity(0.65))
            .border_b_1()
            .border_color(border);

        let left_strip = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .id("structured-validation-badge")
                    .test_support()
                    .px_2()
                    .py_0p5()
                    .rounded_sm()
                    .border_1()
                    .border_color(if is_valid {
                        primary.opacity(0.45)
                    } else {
                        danger.opacity(0.75)
                    })
                    .bg(if is_valid {
                        primary.opacity(0.12)
                    } else {
                        danger.opacity(0.16)
                    })
                    .text_base()
                    .font_semibold()
                    .text_color(if is_valid { primary } else { danger })
                    .cursor_pointer()
                    .tooltip({
                        let tip = if let Some(msg) = err_detail.clone() {
                            format!("{msg} — click to jump to error line")
                        } else {
                            format!(
                                "{} valid ({} indexed nodes) — click to post summary to Results",
                                doc.format.label(),
                                doc.nodes.len()
                            )
                        };
                        move |window, cx| {
                            build_tooltip(&tip, window, cx)
                        }
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(l) = err_line {
                            this.jump_to_structured_line(l, cx);
                        } else {
                            this.validate_active_structured_doc_to_results(Some(window), cx);
                        }
                    }))
                    .child(badge_text),
            )
            .when(!is_valid, |row| {
                let has_backups = self
                    .workspace
                    .dir
                    .as_ref()
                    .is_some_and(|root| !list_file_backups_cached(root, &doc.rel_path).is_empty());
                row.child(
                    Button::new("structured-error-ai-fix-btn")
                        .primary()
                        .large()
                        .h(px(26.))
                        .px_2()
                        .icon(Icon::new(IconName::Wand))
                        .label("Smart Fix")
                        .tooltip("Send syntax error location to active LLM\nto propose a surgical repair")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.ask_ai_to_fix_active_doc_syntax(window, cx);
                        })),
                )
                .when(has_backups, |r| {
                    r.child(
                        Button::new("structured-error-restore-btn")
                            .outline()
                            .large()
                            .h(px(26.))
                            .px_2()
                            .icon(Icon::new(IconName::RotateCcw))
                            .label("Restore Backup")
                            .tooltip("Roll back to latest backup (/history undo)\nFrom .jinrai-backups/")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.undo_last_doc_edit(Some(window), cx);
                            })),
                    )
                })
            })
            .when_some(selected_node, |row, node| {
                row.child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .text_base()
                        .font_family(mono_font.clone())
                        .text_color(muted_fg)
                        .truncate()
                        .child(format!(
                            "{} {}  {}",
                            node.kind.badge(),
                            node.path,
                            node.line_span_label()
                        )),
                )
            });

        let right_strip = div()
            .flex()
            .items_center()
            .gap_1()
            .flex_shrink_0()
            .when(total_pages > 1, |row| {
                row.child(
                    Button::new("structured-page-prev-btn")
                        .large().h(px(28.)).px_2()
                        .outline()
                        .disabled(page == 0)
                        .label("«")
                        .tooltip("Previous 300 lines")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.doc.active_structured_page > 0 {
                                this.doc.active_structured_page -= 1;
                                this.doc.structured_scroll.scroll_to_item(0);
                                cx.notify();
                            }
                        })),
                )
                .child(
                    div()
                        .px_1()
                        .text_base()
                        .font_family(mono_font.clone())
                        .text_color(muted_fg)
                        .child(format!("L{}–L{} / {}", start_idx + 1, end_idx, total_lines)),
                )
                .child(
                    Button::new("structured-page-next-btn")
                        .large().h(px(28.)).px_2()
                        .outline()
                        .disabled(page + 1 >= total_pages)
                        .label("»")
                        .tooltip("Next 300 lines")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.doc.active_structured_page + 1 < total_pages {
                                this.doc.active_structured_page += 1;
                                this.doc.structured_scroll.scroll_to_item(0);
                                cx.notify();
                            }
                        })),
                )
            })
            .child(
                Button::new("structured-format-btn")
                    .large().h(px(28.)).px_2()
                    .outline()
                    .icon(Icon::new(IconName::Code))
                    .label("Format")
                    .tooltip("Pretty-format active structured file (/format)\nRespects Approval / YOLO mode")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.format_active_structured_doc(cx);
                    })),
            );

        toolbar = toolbar.child(left_strip).child(right_strip);

        // Gutter width scales neatly with total line digit count
        let digits = total_lines.to_string().len().max(3);
        let gutter_w = (digits as f32 * (code_px * 0.62) + 18.0).clamp(42.0, 88.0);
        let format = doc.format;

        let mut lines_col = div()
            .id("jinrai-structured-lines")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.doc.structured_scroll)
            .flex()
            .flex_col()
            .py_1();

        for (offset, raw_line) in all_lines[start_idx..end_idx].iter().enumerate() {
            let line_no = start_idx + offset + 1;
            let line_text = raw_line.trim_end_matches('\r');
            let is_err = err_line == Some(line_no);
            let is_selected_start = sel_span.is_some_and(|(s, _)| s == line_no);
            let is_in_selected = sel_span.is_some_and(|(s, e)| line_no >= s && line_no <= e);

            let row_bg = if is_err {
                danger.opacity(0.18)
            } else if is_selected_start {
                primary.opacity(0.14)
            } else if is_in_selected {
                primary.opacity(0.06)
            } else {
                bg.opacity(0.0)
            };

            let gutter_color = if is_err {
                danger
            } else if is_selected_start || is_in_selected {
                primary
            } else {
                muted_fg.opacity(0.70)
            };

            let code_el = render_structured_code_line(
                line_text,
                format,
                fg,
                primary,
                muted_fg,
                warning,
                success,
                info,
            );

            lines_col = lines_col.child(
                div()
                    .id(SharedString::from(format!("structured-line-{line_no}")))
                    .test_support()
                    .w_full()
                    .min_h(px((code_px * 1.48).round()))
                    .px_2()
                    .flex()
                    .items_start()
                    .gap_2()
                    .bg(row_bg)
                    .hover(move |s| s.bg(list_hover.opacity(0.45)))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            let same_spot_dbl = ev.click_count >= 2
                                && this.doc.last_doc_click_pos.is_some_and(|(p, t)| {
                                    t.elapsed().as_millis() <= 600
                                        && (f32::from(p.x - ev.position.x)).abs() <= 6.0
                                        && (f32::from(p.y - ev.position.y)).abs() <= 6.0
                                });
                            if ev.click_count == 1 || !same_spot_dbl {
                                this.doc.last_doc_click_pos =
                                    Some((ev.position, std::time::Instant::now()));
                                this.jump_to_structured_line(line_no, cx);
                            }
                            if ev.click_count >= 2 && this.workspace.pending_approvals.is_empty() {
                                if ev.modifiers.shift {
                                    this.start_edit_ws_file_at_line_in_prompt(
                                        None,
                                        Some(line_no),
                                        window,
                                        cx,
                                    );
                                } else if this
                                    .doc
                                    .active_structured
                                    .as_ref()
                                    .is_some_and(|d| !d.validation.is_valid())
                                {
                                    if let Some(rel) = this
                                        .doc
                                        .active_structured
                                        .as_ref()
                                        .map(|d| d.rel_path.clone())
                                    {
                                        this.start_edit_ws_line_range_in_prompt(
                                            &rel, line_no, 15, window, cx,
                                        );
                                    }
                                } else {
                                    this.start_edit_ws_snippet_in_prompt(None, window, cx);
                                }
                                cx.stop_propagation();
                            }
                        }),
                    )
                    .child(
                        div()
                            .w(px(gutter_w))
                            .flex_shrink_0()
                            .pr_2()
                            .border_r_1()
                            .border_color(if is_err {
                                danger.opacity(0.6)
                            } else if is_in_selected {
                                primary.opacity(0.45)
                            } else {
                                border.opacity(0.55)
                            })
                            .flex()
                            .justify_end()
                            .font_family(mono_font.clone())
                            .text_size(px(code_px))
                            .when(is_selected_start || is_err, |d| d.font_semibold())
                            .text_color(gutter_color)
                            .child(format!("{line_no}")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(mono_font.clone())
                            .text_size(px(code_px))
                            .child(code_el),
                    ),
            );
        }

        lines_col = lines_col.child(
            div()
                .id("jinrai-structured-empty-tail")
                .test_support()
                .flex_1()
                .min_h(px(32.))
                .w_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                        if this.has_open_dropdown(cx) || this.overlays.swallow_pointer_until_up {
                            return;
                        }
                        if ev.click_count >= 2 && this.workspace.pending_approvals.is_empty() {
                            this.start_edit_ws_file_in_prompt(None, window, cx);
                            cx.stop_propagation();
                        }
                    }),
                ),
        );

        let err_rel_for_banner = doc.rel_path.clone();
        div()
            .id("jinrai-structured-viewer")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .child(toolbar)
            .when_some(err_detail, |el, msg| {
                let rel_click = err_rel_for_banner.clone();
                let focus_ln = err_line.unwrap_or(1);
                el.child(
                    div()
                        .id("jinrai-structured-error-banner")
                        .test_support()
                        .w_full()
                        .px_3()
                        .py_1()
                        .bg(danger.opacity(0.10))
                        .hover(move |s| s.bg(danger.opacity(0.18)))
                        .cursor_pointer()
                        .border_b_1()
                        .border_color(danger.opacity(0.45))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                if this.workspace.pending_approvals.is_empty() {
                                    this.start_edit_ws_line_range_in_prompt(
                                        &rel_click, focus_ln, 15, window, cx,
                                    );
                                    cx.stop_propagation();
                                }
                            }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_base()
                                .font_family(mono_font.clone())
                                .text_color(danger)
                                .child(msg),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_base()
                                .font_semibold()
                                .text_color(danger)
                                .child("Click to edit & fix"),
                        ),
                )
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(lines_col)
                    .child(Scrollbar::vertical(&self.doc.structured_scroll)),
            )
            .into_any_element()
    }


    pub(crate) fn render_pdf_viewer(
        &self,
        doc_px: f32,
        doc_view: gpui_kit::gpui::AnyElement,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let secondary = theme.secondary;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let mono_font = theme.mono_font_family.clone();

        let Some(pdf) = self.doc.active_pdf.as_ref() else {
            return div()
                .id("jinrai-pdf-viewer")
                .test_support()
                .size_full()
                .p_4()
                .text_base()
                .text_color(muted_fg)
                .child("No PDF loaded.")
                .into_any_element();
        };

        let total = pdf.page_count().max(1);
        let page_idx = self.doc.active_pdf_page.min(total - 1);
        let page = pdf.page(page_idx);
        let page_num = page.map(|p| p.page_num).unwrap_or(1);
        let hint = page.map(|p| p.title_hint.as_str()).unwrap_or("");
        let can_image = has_pdftoppm();
        let showing_image = self.doc.active_pdf_image_mode && can_image;
        let cached_png = self
            .doc.active_pdf_page_image
            .as_ref()
            .filter(|(idx, p)| *idx == page_idx && p.is_file())
            .map(|(_, p)| p.clone());

        let toolbar = div()
            .w_full()
            .px_2()
            .py_1()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .bg(secondary.opacity(0.65))
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .id("pdf-readonly-badge")
                            .px_2()
                            .py_0p5()
                            .rounded_sm()
                            .border_1()
                            .border_color(primary.opacity(0.45))
                            .bg(primary.opacity(0.12))
                            .text_base()
                            .font_semibold()
                            .text_color(primary)
                            .child("Read-Only PDF"),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .text_base()
                            .text_color(muted_fg)
                            .truncate()
                            .child(if hint.is_empty() {
                                pdf.title.clone()
                            } else {
                                hint.to_string()
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_shrink_0()
                    .when(can_image, |row| {
                        row.child(
                            Button::new("pdf-mode-toggle-btn")
                                .large().h(px(28.)).px_2()
                                .outline()
                                .icon(Icon::new(if showing_image {
                                    IconName::FileText
                                } else {
                                    IconName::Image
                                }))
                                .label(if showing_image { "Text" } else { "Image" })
                                .tooltip(if showing_image {
                                    "Switch to selectable extracted Markdown text"
                                } else {
                                    "Switch to rendered PDF page image"
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.doc.active_pdf_image_mode = !this.doc.active_pdf_image_mode;
                                    if this.doc.active_pdf_image_mode {
                                        this.request_pdf_page_raster(cx);
                                    } else {
                                        this.sync_doc_views(Some(window), cx);
                                    }
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        Button::new("pdf-page-prev-btn")
                            .large().h(px(28.)).px_2()
                            .outline()
                            .disabled(page_idx == 0)
                            .label("«")
                            .tooltip("Previous PDF page (/page prev)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.doc.active_pdf_page > 0 {
                                    this.select_pdf_page(this.doc.active_pdf_page - 1, Some(window), cx);
                                }
                            })),
                    )
                    .child(
                        div()
                            .px_1()
                            .text_base()
                            .font_family(mono_font)
                            .text_color(fg.opacity(0.85))
                            .child(format!("{page_num} / {total}")),
                    )
                    .child(
                        Button::new("pdf-page-next-btn")
                            .large().h(px(28.)).px_2()
                            .outline()
                            .disabled(page_idx + 1 >= total)
                            .label("»")
                            .tooltip("Next PDF page (/page next)")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if this.doc.active_pdf_page + 1 < total {
                                    this.select_pdf_page(this.doc.active_pdf_page + 1, Some(window), cx);
                                }
                            })),
                    ),
            );

        let body = if showing_image {
            if let Some(png_path) = cached_png {
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .id("jinrai-pdf-image-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.doc.pdf_scroll)
                            .p_3()
                            .pr_4()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child({
                                let pdf_lb = png_path.clone();
                                div()
                                    .id("doc-pdf-page-img")
                                    .w_full()
                                    .rounded_md()
                                    .overflow_hidden()
                                    .border_1()
                                    .border_color(border)
                                    .bg(gpui_kit::gpui::white())
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                            if ev.click_count >= 2 {
                                                this.open_image_lightbox(
                                                    pdf_lb.clone(),
                                                    window,
                                                    cx,
                                                );
                                                cx.stop_propagation();
                                            }
                                        }),
                                    )
                                    .child(img(png_path).w_full())
                            }),
                    )
                    .child(Scrollbar::vertical(&self.doc.pdf_scroll))
                    .into_any_element()
            } else {
                // While `pdftoppm` renders on background thread, show selectable extracted Markdown immediately!
                div()
                    .flex_1()
                    .min_h_0()
                    .p_4()
                    .text_size(px(doc_px))
                    .child(doc_view)
                    .into_any_element()
            }
        } else {
            div()
                .flex_1()
                .min_h_0()
                .p_4()
                .text_size(px(doc_px))
                .child(doc_view)
                .into_any_element()
        };

        div()
            .id("jinrai-pdf-viewer")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .child(toolbar)
            .child(body)
            .into_any_element()
    }


    pub(crate) fn render_deck_viewer(
        &self,
        doc_px: f32,
        doc_font_override: Option<SharedString>,
        doc_view: gpui_kit::gpui::AnyElement,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let secondary = theme.secondary;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let mono_font = theme.mono_font_family.clone();

        let Some(deck) = self.doc.active_deck.as_ref() else {
            return div()
                .id("jinrai-deck-viewer")
                .test_support()
                .size_full()
                .p_4()
                .text_base()
                .text_color(muted_fg)
                .child("No slide deck loaded.")
                .into_any_element();
        };

        let total = deck.slide_count().max(1);
        let slide_idx = self.doc.active_deck_slide.min(total - 1);
        let slide = deck.slide(slide_idx);
        let slide_num = slide.map(|s| s.slide_num).unwrap_or(1);
        let slide_title = slide
            .map(|s| s.title.as_str())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or(deck.title.as_str());
        let has_notes = slide.is_some_and(|s| !s.notes.trim().is_empty());
        let media_count = slide.map(|s| s.media.len()).unwrap_or(0);
        let show_notes = self.doc.active_deck_show_notes;

        let notes_btn = Button::new("deck-toggle-notes-btn")
            .large().h(px(28.)).px_2()
            .icon(Icon::new(IconName::FileText))
            .label(if has_notes { "Notes" } else { "Notes (0)" })
            .tooltip(if show_notes {
                "Hide speaker notes in slide viewer"
            } else {
                "Show speaker notes in slide viewer"
            })
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_deck_notes(Some(window), cx);
            }));

        let toolbar = div()
            .w_full()
            .px_2()
            .py_1()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .bg(secondary.opacity(0.65))
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .id("deck-readonly-badge")
                            .px_2()
                            .py_0p5()
                            .rounded_sm()
                            .border_1()
                            .border_color(primary.opacity(0.45))
                            .bg(primary.opacity(0.12))
                            .text_base()
                            .font_semibold()
                            .text_color(primary)
                            .child(format!("Read-Only {}", deck.kind.label())),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .text_base()
                            .text_color(muted_fg)
                            .truncate()
                            .child(slide_title.to_string()),
                    )
                    .when(media_count > 0, |row| {
                        row.child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .border_1()
                                .border_color(border)
                                .bg(bg.opacity(0.6))
                                .text_base()
                                .text_color(muted_fg)
                                .child(format!("{media_count} media")),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_shrink_0()
                    .child(if show_notes && has_notes {
                        notes_btn.primary()
                    } else {
                        notes_btn.outline()
                    })
                    .child(
                        Button::new("deck-slide-prev-btn")
                            .large().h(px(28.)).px_2()
                            .outline()
                            .disabled(slide_idx == 0)
                            .label("«")
                            .tooltip("Previous slide (/page prev)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.doc.active_deck_slide > 0 {
                                    this.select_deck_slide(
                                        this.doc.active_deck_slide - 1,
                                        Some(window),
                                        cx,
                                    );
                                }
                            })),
                    )
                    .child(
                        div()
                            .px_1()
                            .text_base()
                            .font_family(mono_font)
                            .text_color(fg.opacity(0.85))
                            .child(format!("{slide_num} / {total}")),
                    )
                    .child(
                        Button::new("deck-slide-next-btn")
                            .large().h(px(28.)).px_2()
                            .outline()
                            .disabled(slide_idx + 1 >= total)
                            .label("»")
                            .tooltip("Next slide (/page next)")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if this.doc.active_deck_slide + 1 < total {
                                    this.select_deck_slide(
                                        this.doc.active_deck_slide + 1,
                                        Some(window),
                                        cx,
                                    );
                                }
                            })),
                    ),
            );

        let mut body_wrap = div().flex_1().min_h_0().p_4().text_size(px(doc_px));
        if let Some(fam) = doc_font_override {
            body_wrap = body_wrap.font_family(fam);
        }

        div()
            .id("jinrai-deck-viewer")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .child(toolbar)
            .child(body_wrap.child(doc_view))
            .into_any_element()
    }


    pub(crate) fn render_doc_column(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bg = cx.theme().background;
        let secondary = cx.theme().secondary;
        let title_bar = cx.theme().title_bar;
        let border = cx.theme().border;
        let primary = cx.theme().primary;
        let fg = cx.theme().foreground;
        let stats = self.doc_stats_label();
        let thumbs_dir = self.thumbs_dir.clone();
        let thumb_px = self.config.comfyui.thumb_px;
        let has_ws = self.workspace.dir.is_some();
        let has_active_ws_doc = has_ws && self.workspace.active_doc.is_some();

        let doc_px = self.config.ui.doc_font_size.clamp(10.0, 28.0);
        let doc_font_override = {
            let trimmed = self.config.ui.doc_font.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(SharedString::from(trimmed.to_string()))
            }
        };

        let is_doc_readonly = self.doc.active_pdf.is_some()
            || self.doc.active_html.is_some()
            || self.doc.active_word.is_some()
            || self.doc.active_deck.is_some()
            || self
                .workspace
                .active_doc
                .as_deref()
                .is_some_and(|r| is_readonly_doc_path(std::path::Path::new(r)));

        let doc_view = if !self.results.markdown_formatted {
            div()
                .id("jinrai-doc-raw-surface")
                .test_support()
                .size_full()
                .capture_any_mouse_down(cx.listener(
                    move |this, ev: &MouseDownEvent, window, cx| {
                        if this.has_open_dropdown(cx) || this.overlays.swallow_pointer_until_up {
                            return;
                        }
                        if ev.button == MouseButton::Left
                            && ev.click_count >= 2
                            && !is_doc_readonly
                            && this.workspace.dir.is_some()
                            && this.workspace.active_doc.is_some()
                            && this.workspace.pending_approvals.is_empty()
                        {
                            if (this.doc.active_md_node.is_some()
                                || this.doc.active_md_section.is_some())
                                && !ev.modifiers.shift
                            {
                                this.start_edit_ws_snippet_in_prompt(None, window, cx);
                            } else {
                                this.start_edit_ws_file_in_prompt(None, window, cx);
                            }
                            cx.stop_propagation();
                        }
                    },
                ))
                .child(
                    Textarea::new(&self.doc.raw_state)
                        .readonly(true)
                        .appearance(false)
                        .bordered(false)
                        .h_full(),
                )
                .into_any_element()
        } else {
            let weak_for_copy = cx.weak_entity();
            let weak_for_link = cx.weak_entity();
            let tv = TextView::new(&self.doc.md_state)
                .style(compact_markdown_table_style(
                    doc_px,
                    Some(doc_px),
                    cx,
                ))
                .image_source(move |uri| resolve_markdown_image_source(uri, &thumbs_dir, thumb_px))
                .code_block_actions(move |block, _, cx| {
                    build_code_block_action_bar(weak_for_copy.clone(), block.lang(), block.code(), cx)
                })
                .on_link_click(move |url, ev, window, cx| {
                    if let Some(app) = weak_for_link.upgrade() {
                        let url_s = url.to_string();
                        let clicks = match ev {
                            ClickEvent::Mouse(m) => m.down.click_count,
                            _ => 1,
                        };
                        let right = ev.is_right_click();
                        let pos = ev.mouse_position().or_else(|| Some(ev.position()));
                        app.update(cx, |this, cx| {
                            this.handle_markdown_link_click_with_event(
                                &url_s, clicks, right, pos, window, cx,
                            );
                        });
                    }
                })
                .selectable(true)
                .scrollable(true)
                .size_full();
            div()
                .id("jinrai-doc-text-surface")
                .test_support()
                .size_full()
                .capture_any_mouse_down(cx.listener(
                    move |this, ev: &MouseDownEvent, window, cx| {
                        if this.has_open_dropdown(cx) || this.overlays.swallow_pointer_until_up {
                            return;
                        }
                        if this.maybe_open_lightbox_from_recent_image_click(ev, window, cx) {
                            cx.stop_propagation();
                            return;
                        }
                        if ev.button == MouseButton::Left
                            && ev.click_count >= 2
                            && !is_doc_readonly
                            && this.workspace.dir.is_some()
                            && this.workspace.active_doc.is_some()
                            && this.workspace.pending_approvals.is_empty()
                        {
                            if (this.doc.active_md_node.is_some()
                                || this.doc.active_md_section.is_some())
                                && !ev.modifiers.shift
                            {
                                this.start_edit_ws_snippet_in_prompt(None, window, cx);
                            } else {
                                this.start_edit_ws_file_in_prompt(None, window, cx);
                            }
                            cx.stop_propagation();
                        }
                    },
                ))
                .child(tv)
                .into_any_element()
        };

        let drop_primary = primary;
        div()
            .id("jinrai-doc-column")
            .test_support()
            .track_focus(&self.layout.doc_focus)
            .capture_any_mouse_down(cx.listener(|this, _, _, _| {
                this.layout.active_pane = ActivePane::Document;
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.layout.doc_focus.contains_focused(window, cx) {
                        this.layout.doc_focus.focus(window, cx);
                    }
                }),
            )
            .aria_label(self.doc.title.clone())
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .border_l_1()
            .border_color(border)
            .drag_over::<ExternalPaths>(move |style, _, _, _| {
                style
                    .border_2()
                    .border_color(drop_primary)
                    .bg(drop_primary.opacity(0.08))
            })
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.handle_external_drop_on_doc(paths.paths(), window, cx);
            }))
            .when(
                self.layout.collage_mode
                    && self.layout.maximized_pane != Some(MaximizedPane::Document),
                |el| {
                el.child(
                    div()
                        .id("jinrai-collage-doc-breadcrumb-bar")
                        .test_support()
                        .flex_shrink_0()
                        .min_h(px(32.))
                        .px_2()
                        .py_1()
                        .bg(secondary)
                        .border_b_1()
                        .border_color(border)
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap_1()
                        .child(self.render_doc_breadcrumb_indicator(cx))
                        .child(self.render_doc_pane_controls(cx)),
                )
            })
            .child(
                div()
                    .id("jinrai-doc-header-bar")
                    .test_support()
                    .flex_shrink_0()
                    .min_h(px(32.))
                    .px_2()
                    .py_1()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .bg(secondary.opacity(0.72))
                    .border_b_1()
                    .border_color(border)
                    .child(self.render_doc_breadcrumb_actions(
                        if self.layout.collage_mode {
                            "collage-doc-breadcrumb-pin-btn"
                        } else {
                            "doc-breadcrumb-pin-btn"
                        },
                        cx,
                    ))
                    .child(
                        div()
                            .id("jinrai-doc-header-spacer")
                            .test_support()
                            .flex_1()
                            .min_w(px(16.))
                            .h(px(24.))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                    if this.has_open_dropdown(cx)
                                        || this.overlays.swallow_pointer_until_up
                                    {
                                        return;
                                    }
                                    if ev.click_count >= 2
                                        && !is_doc_readonly
                                        && this.workspace.dir.is_some()
                                        && this.workspace.active_doc.is_some()
                                        && this.workspace.pending_approvals.is_empty()
                                    {
                                        this.start_edit_ws_file_in_prompt(None, window, cx);
                                        cx.stop_propagation();
                                    }
                                }),
                            ),
                    )
                    .child({
                        let show_table_tools = self.doc.active_table.as_ref().is_some_and(|wb| {
                            self.workspace.pending_approvals.is_empty()
                                && (self.results.markdown_formatted || wb.kind.is_excel())
                        });
                        let is_filtered = !self.doc.table_filter_query.trim().is_empty();
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1()
                            .flex_shrink_0()
                            .when(show_table_tools, |el| {
                                let filter_btn = Button::new("table-filter-toggle-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::ListFilter))
                                    .tooltip(sc_hint(control_tooltip("table-filter-toggle-btn")))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_table_filter_bar(Some(window), cx);
                                    }));
                                let chart_btn = Button::new("table-chart-toggle-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::ChartColumn))
                                    .tooltip(sc_hint(control_tooltip("table-chart-toggle-btn")))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_table_chart_panel(cx);
                                    }));
                                el.child(if self.doc.table_filter_open || is_filtered {
                                    filter_btn.primary()
                                } else {
                                    filter_btn
                                })
                                .child(if self.doc.table_chart_open {
                                    chart_btn.primary()
                                } else {
                                    chart_btn
                                })
                            })
                            .when(has_active_ws_doc, |el| {
                                let hist_btn = Button::new("ws-doc-history-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::RotateCcw))
                                    .tooltip(sc_hint(control_tooltip("ws-doc-history-btn")))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if this.doc.history_open {
                                            this.close_doc_history(cx);
                                        } else {
                                            this.open_doc_history(Some(window), cx);
                                        }
                                    }));
                                el.child(if self.doc.history_open {
                                    hist_btn.primary()
                                } else {
                                    hist_btn
                                })
                                .child({
                                    let bounds_cell = self
                                        .overlays.picker_trigger_bounds
                                        .get(&PickerKind::ExportDoc)
                                        .cloned()
                                        .unwrap_or_else(|| Rc::new(Cell::new(Bounds::default())));
                                    let is_open = self.overlays.active_picker == Some(PickerKind::ExportDoc);
                                    let exp_btn = Button::new("ws-doc-export-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Download))
                                        .tooltip(sc_hint(control_tooltip("ws-doc-export-btn")))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.toggle_picker(PickerKind::ExportDoc, window, cx);
                                        }));
                                    div()
                                        .on_prepaint(move |bounds, _, _| bounds_cell.set(bounds))
                                        .child(if is_open {
                                            exp_btn.primary()
                                        } else {
                                            exp_btn
                                        })
                                })
                                .child(
                                    Button::new("ws-doc-open-ext-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::ExternalLink))
                                        .tooltip("Open file in default OS app")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_active_ws_doc_external(cx);
                                        })),
                                )
                            })
                            .when(!has_active_ws_doc && self.doc.title.as_ref() == "No document open", |row| {
                                let target_path = default_session_workspace_dir_in(
                                    &self.resolved_workspaces_root(),
                                    &self.active_session_name(),
                                );
                                let create_tip = format!(
                                    "Create starter workspace at {} with example.md",
                                    target_path.display()
                                );
                                let select_btn = Button::new("doc-select-workspace-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::FolderOpen))
                                    .tooltip(if cfg!(target_os = "macos") {
                                        "Select a Workspace (⌘⌥W)"
                                    } else {
                                        "Select a Workspace (Alt+W)"
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_workspace_panel(Some(window), cx);
                                    }));
                                row.when(self.workspace.dir.is_none(), |r| {
                                    r.child(
                                        Button::new("doc-create-workspace-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::FolderPlus))
                                            .tooltip(compact_tooltip(&create_tip))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.create_default_session_workspace(window, cx);
                                            })),
                                    )
                                })
                                .child(if self.workspace.panel_open {
                                    select_btn.primary()
                                } else {
                                    select_btn
                                })
                            })
                    }),
            )
            .when_some(self.current_pending_ws_approval().cloned(), |el, pending| {
                let total = self.workspace.pending_approvals.len();
                let pos = self.workspace.pending_idx + 1;
                let is_prompt_rev = pending.is_prompt_draft();
                let redline_counts = pending.redline_counts();
                let count_suffix = match redline_counts {
                    Some((sel, ch)) => format!("{sel}/{ch} changes selected"),
                    None => format!("+{} / -{}", pending.diff.added, pending.diff.removed),
                };
                let title_lbl = if is_prompt_rev {
                    if total > 1 {
                        format!(
                            "Proposed revisions ({pos} of {total}): {} ({count_suffix})",
                            pending.rel_path
                        )
                    } else {
                        format!(
                            "Proposed revision: {} ({count_suffix})",
                            pending.rel_path
                        )
                    }
                } else if total > 1 {
                    format!(
                        "Proposed edits ({pos} of {total}): {} ({count_suffix})",
                        pending.rel_path
                    )
                } else {
                    format!("Proposed edit: {} ({count_suffix})", pending.rel_path)
                };
                let approve_label = match redline_counts {
                    Some((sel, ch)) if sel < ch => format!("Apply ({sel}/{ch})"),
                    _ => "Approve".to_string(),
                };
                let approve_disabled = matches!(redline_counts, Some((0, ch)) if ch > 0);
                let show_bulk_hunks = matches!(redline_counts, Some((_, ch)) if ch > 1);
                el.child(
                    div()
                        .id("jinrai-ws-approval-bar")
                        .w_full()
                        .px_3()
                        .py_2()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .bg(title_bar)
                        .border_b_1()
                        .border_color(primary)
                        .child(
                            div()
                                .min_w_0()
                                .text_base()
                                .font_semibold()
                                .text_color(fg)
                                .truncate()
                                .child(title_lbl),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .flex_shrink_0()
                                .when(show_bulk_hunks, |row| {
                                    row.child(
                                        Button::new("ws-hunks-all-btn")
                                            .outline()
                                            .large().h(px(28.)).px_2()
                                            .label("All")
                                            .tooltip("Include every suggested change")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.set_all_pending_approval_hunks(true, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("ws-hunks-none-btn")
                                            .outline()
                                            .large().h(px(28.)).px_2()
                                            .label("None")
                                            .tooltip("Uncheck all changes so you can pick individually")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.set_all_pending_approval_hunks(false, cx);
                                            })),
                                    )
                                })
                                .when(total > 1, |row| {
                                    row.child(
                                        Button::new("ws-approval-prev-btn")
                                            .outline()
                                            .large().h(px(28.)).px_2()
                                            .label("←")
                                            .tooltip("Previous queued file diff")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.step_pending_ws_approval(
                                                    -1,
                                                    Some(window),
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("ws-approval-next-btn")
                                            .outline()
                                            .large().h(px(28.)).px_2()
                                            .label("→")
                                            .tooltip("Next queued file diff")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.step_pending_ws_approval(
                                                    1,
                                                    Some(window),
                                                    cx,
                                                );
                                            })),
                                    )
                                })
                                .when_some(
                                    (!is_prompt_rev)
                                        .then(|| self.workspace.approval_return_doc.as_ref())
                                        .flatten()
                                        .filter(|ret| ret.as_str() != pending.rel_path.as_str())
                                        .cloned(),
                                    |row, ret_rel| {
                                        let target_rel = pending.rel_path.clone();
                                        row.child(
                                            Button::new("ws-approval-edit-target-btn")
                                                .outline()
                                                .large().h(px(28.)).px_2()
                                                .label(format!("Edit {target_rel}"))
                                                .tooltip(compact_tooltip(format!(
                                                    "Stash draft ({ret_rel} ●) & switch to {target_rel}"
                                                )))
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.clear_pending_ws_approvals();
                                                        this.workspace.approval_return_doc = None;
                                                        this.switch_to_edit_with_stash(
                                                            &target_rel,
                                                            window,
                                                            cx,
                                                        );
                                                    },
                                                )),
                                        )
                                    },
                                )
                                .child(
                                    Button::new("ws-reject-btn")
                                        .outline()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::X))
                                        .label("Reject")
                                        .tooltip(sc_hint(if is_prompt_rev {
                                            "Reject suggested prompt revision (Alt+N)"
                                        } else {
                                            "Reject proposed workspace edit (Alt+N)"
                                        }))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.resolve_pending_ws_approval(false, Some(window), cx);
                                        })),
                                )
                                .child(
                                    Button::new("ws-approve-btn")
                                        .primary()
                                        .large().h(px(28.)).px_2()
                                        .disabled(approve_disabled)
                                        .icon(Icon::new(IconName::Check))
                                        .label(approve_label)
                                        .tooltip(sc_hint(if is_prompt_rev {
                                            "Apply selected changes to prompt (Alt+Y)"
                                        } else {
                                            "Apply selected changes & save to disk (Alt+Y)"
                                        }))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.resolve_pending_ws_approval(true, Some(window), cx);
                                        })),
                                )
                                .when(total > 1, |row| {
                                    row.child(
                                        Button::new("ws-approve-all-btn")
                                            .primary()
                                            .large().h(px(28.)).px_2()
                                            .label(format!("All ({total})"))
                                            .tooltip(sc_hint(
                                                "Approve & write all queued files (Alt+Shift+Y)",
                                            ))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.approve_all_pending_ws_approvals(
                                                    Some(window),
                                                    cx,
                                                );
                                            })),
                                    )
                                }),
                        )
                        .test_support(),
                )
            })
            .when_some(self.workspace.disk_conflict_file.clone(), |el, rel| {
                let warn_col = cx.theme().warning;
                el.child(
                    div()
                        .id("jinrai-doc-disk-conflict")
                        .test_support()
                        .w_full()
                        .px_3()
                        .py_1p5()
                        .bg(warn_col.opacity(0.14))
                        .border_b_1()
                        .border_color(warn_col.opacity(0.55))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_base()
                                .font_medium()
                                .text_color(fg)
                                .truncate()
                                .child(format!("⚠ `{rel}` changed on disk while you have active edits")),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("doc-disk-reload-btn")
                                        .primary()
                                        .large().h(px(28.)).px_2()
                                        .label("Reload from Disk")
                                        .tooltip("Discard unsaved edits & reload from disk")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.reload_disk_conflict_file(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("doc-disk-keep-btn")
                                        .outline()
                                        .large().h(px(28.)).px_2()
                                        .label("Keep My Edits")
                                        .tooltip("Keep current in-app edits & ignore disk change")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.keep_my_edits_for_disk_conflict(cx);
                                        })),
                                ),
                        ),
                )
            })
            .child(
                div()
                    .id("jinrai-doc-body")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                            if this.has_open_dropdown(cx)
                                || this.overlays.swallow_pointer_until_up
                            {
                                return;
                            }
                            if let Some(rel) = this.workspace.active_doc.clone()
                                && this.workspace.dir.is_some()
                            {
                                this.open_workspace_context_menu(
                                    rel,
                                    None,
                                    ev.position,
                                    window,
                                    cx,
                                );
                                cx.stop_propagation();
                            }
                        }),
                    )
                    .child({
                if self.doc.active_table_loading && self.workspace.pending_approvals.is_empty() {
                    div()
                        .flex_1()
                        .min_h_0()
                        .p_4()
                        .text_base()
                        .text_color(fg.opacity(0.75))
                        .child("Parsing table off-thread…")
                        .into_any_element()
                } else if self.doc.active_pdf_loading && self.workspace.pending_approvals.is_empty() {
                    div()
                        .flex_1()
                        .min_h_0()
                        .p_4()
                        .text_base()
                        .text_color(fg.opacity(0.75))
                        .child("Extracting PDF pages off-thread…")
                        .into_any_element()
                } else if self.doc.history_open && self.workspace.pending_approvals.is_empty() {
                    self.render_doc_history_view(doc_px, cx).into_any_element()
                } else if self.doc.active_deck_loading && self.workspace.pending_approvals.is_empty() {
                    div()
                        .flex_1()
                        .min_h_0()
                        .p_4()
                        .text_base()
                        .text_color(fg.opacity(0.75))
                        .child("Parsing slide deck off-thread…")
                        .into_any_element()
                } else if let Some(err_msg) = self.doc.active_table_error.as_ref()
                    && self.workspace.pending_approvals.is_empty()
                {
                    let active_rel = self.workspace.active_doc.as_deref();
                    let has_backups = self
                        .workspace
                        .dir
                        .as_ref()
                        .zip(active_rel)
                        .is_some_and(|(root, rel)| !list_file_backups_cached(root, rel).is_empty());
                    let is_text_table = active_rel
                        .is_some_and(|rel| !is_binary_workspace_path(std::path::Path::new(rel)));
                    div()
                        .id("jinrai-table-error")
                        .test_support()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                if ev.click_count >= 2
                                    && is_text_table
                                    && this.workspace.pending_approvals.is_empty()
                                {
                                    this.start_edit_ws_file_at_line_in_prompt(
                                        None,
                                        Some(1),
                                        window,
                                        cx,
                                    );
                                    cx.stop_propagation();
                                }
                            }),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_semibold()
                                .text_color(cx.theme().danger)
                                .child("Could not render spreadsheet"),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(fg.opacity(0.85))
                                .child(err_msg.clone()),
                        )
                        .when(has_backups || is_text_table, |col| {
                            col.child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .when(has_backups, |row| {
                                        row.child(
                                            Button::new("table-error-restore-btn")
                                                .primary()
                                                .large()
                                                .h(px(28.))
                                                .px_2()
                                                .icon(Icon::new(IconName::RotateCcw))
                                                .label("Restore Last Backup")
                                                .tooltip("Restore latest backup (/history undo)\nFrom .jinrai-backups/")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.undo_last_doc_edit(Some(window), cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("table-error-history-btn")
                                                .outline()
                                                .large()
                                                .h(px(28.))
                                                .px_2()
                                                .label("Browse History…")
                                                .tooltip("Inspect all snapshots in .jinrai-backups/ (/history)")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.open_doc_history(Some(window), cx);
                                                })),
                                        )
                                    })
                                    .when(is_text_table, |row| {
                                        row.child(
                                            Button::new("table-error-edit-raw-btn")
                                                .primary()
                                                .large()
                                                .h(px(28.))
                                                .px_2()
                                                .icon(Icon::new(IconName::FilePen))
                                                .label("Edit Raw")
                                                .tooltip("Open raw delimited text in Prompt to fix syntax directly (Alt+E)")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.start_edit_ws_file_at_line_in_prompt(
                                                        None,
                                                        Some(1),
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                        )
                                        .child(
                                            Button::new("table-error-ai-fix-btn")
                                                .outline()
                                                .large()
                                                .h(px(28.))
                                                .px_2()
                                                .icon(Icon::new(IconName::Wand))
                                                .label("Smart Fix Syntax")
                                                .tooltip("Send the parser error to the active LLM to propose a repair")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.ask_ai_to_fix_active_doc_syntax(window, cx);
                                                })),
                                        )
                                    }),
                            )
                        })
                        .into_any_element()
                } else if self.doc.active_table.as_ref().is_some_and(|wb| {
                    self.workspace.pending_approvals.is_empty()
                        && (self.results.markdown_formatted || wb.kind.is_excel())
                }) {
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(self.render_table_viewer(doc_px, cx))
                        .into_any_element()
                } else if self.doc.active_structured.is_some()
                    && self.workspace.pending_approvals.is_empty()
                    && self.results.markdown_formatted
                {
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(self.render_structured_viewer(doc_px, cx))
                        .into_any_element()
                } else if self.doc.active_pdf.is_some()
                    && self.workspace.pending_approvals.is_empty()
                    && self.results.markdown_formatted
                {
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(self.render_pdf_viewer(doc_px, doc_view, cx))
                        .into_any_element()
                } else if self.doc.active_deck.is_some()
                    && self.workspace.pending_approvals.is_empty()
                    && self.results.markdown_formatted
                {
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(self.render_deck_viewer(doc_px, doc_font_override, doc_view, cx))
                        .into_any_element()
                } else if let Some(word) = self.doc.active_word.as_ref()
                    && self.workspace.pending_approvals.is_empty()
                    && self.results.markdown_formatted
                {
                    let badge_label = format!("Read-Only {}", word.kind.label());
                    let mut meta_parts = vec![word.title.clone()];
                    if let Some(ref author) = word.author
                        && !author.trim().is_empty()
                    {
                        meta_parts.push(author.trim().to_string());
                    }
                    let tracked = word.tracked_insertions + word.tracked_deletions;
                    if tracked > 0 {
                        meta_parts.push(format!("{tracked} tracked edits resolved"));
                    }
                    let title_meta = meta_parts.join(" • ");
                    let focused_sec = self.doc.active_word_section.is_some();
                    let comment_count = word.comments.len();
                    let show_comments = self.doc.active_word_show_comments;
                    let mut body_wrap = div().flex_1().min_h_0().p_4().text_size(px(doc_px));
                    if let Some(ref fam) = doc_font_override {
                        body_wrap = body_wrap.font_family(fam.clone());
                    }
                    div()
                        .id("jinrai-word-viewer")
                        .test_support()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .w_full()
                                .px_2()
                                .py_1()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .bg(secondary.opacity(0.65))
                                .border_b_1()
                                .border_color(border)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .min_w_0()
                                        .flex_1()
                                        .child(
                                            div()
                                                .px_2()
                                                .py_0p5()
                                                .rounded_sm()
                                                .border_1()
                                                .border_color(primary.opacity(0.45))
                                                .bg(primary.opacity(0.12))
                                                .text_base()
                                                .font_semibold()
                                                .text_color(primary)
                                                .child(badge_label),
                                        )
                                        .child(
                                            div()
                                                .min_w_0()
                                                .flex_1()
                                                .text_base()
                                                .text_color(cx.theme().muted_foreground)
                                                .truncate()
                                                .child(title_meta),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .flex_shrink_0()
                                        .when(comment_count > 0, |row| {
                                            let c_btn = Button::new("word-comments-toggle-btn")
                                                .outline()
                                                .xsmall()
                                                .icon(Icon::new(IconName::TextQuote))
                                                .tooltip(format!(
                                                    "{} {comment_count} document comment{}",
                                                    if show_comments { "Hide" } else { "Show" },
                                                    if comment_count == 1 { "" } else { "s" }
                                                ))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.toggle_word_comments(Some(window), cx);
                                                }));
                                            row.child(if show_comments {
                                                c_btn.primary()
                                            } else {
                                                c_btn
                                            })
                                        })
                                        .when(focused_sec, |row| {
                                            row.child(
                                                Button::new("word-show-all-btn")
                                                    .outline()
                                                    .xsmall()
                                                    .icon(Icon::new(IconName::FileText))
                                                    .tooltip("Show all document sections (/go all)")
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.select_word_section(None, Some(window), cx);
                                                    })),
                                            )
                                        })
                                        .child(
                                            Button::new("word-edit-md-copy-btn")
                                                .outline()
                                                .xsmall()
                                                .icon(Icon::new(IconName::Pencil))
                                                .tooltip("Create editable Markdown copy (.md) without modifying original")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.edit_word_doc_as_markdown_copy(
                                                        Some(window),
                                                        cx,
                                                    );
                                                })),
                                        ),
                                ),
                        )
                        .child(body_wrap.child(doc_view))
                        .into_any_element()
                } else if let Some(html) = self.doc.active_html.as_ref()
                    && self.workspace.pending_approvals.is_empty()
                    && self.results.markdown_formatted
                {
                    let title = html.title.clone();
                    let focused_sec = self.doc.active_html_section.is_some();
                    let mut body_wrap = div().flex_1().min_h_0().p_4().text_size(px(doc_px));
                    if let Some(ref fam) = doc_font_override {
                        body_wrap = body_wrap.font_family(fam.clone());
                    }
                    div()
                        .id("jinrai-html-viewer")
                        .test_support()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .w_full()
                                .px_2()
                                .py_1()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .bg(secondary.opacity(0.65))
                                .border_b_1()
                                .border_color(border)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .min_w_0()
                                        .flex_1()
                                        .child(
                                            div()
                                                .px_2()
                                                .py_0p5()
                                                .rounded_sm()
                                                .border_1()
                                                .border_color(primary.opacity(0.45))
                                                .bg(primary.opacity(0.12))
                                                .text_base()
                                                .font_semibold()
                                                .text_color(primary)
                                                .child("Read-Only HTML"),
                                        )
                                        .child(
                                            div()
                                                .min_w_0()
                                                .flex_1()
                                                .text_base()
                                                .text_color(cx.theme().muted_foreground)
                                                .truncate()
                                                .child(title),
                                        ),
                                )
                                .when(focused_sec, |row| {
                                    row.child(
                                        Button::new("html-show-all-btn")
                                            .large().h(px(28.)).px_2()
                                            .outline()
                                            .label("Show All")
                                            .tooltip("Show all HTML sections (/page all)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.select_html_section(None, Some(window), cx);
                                            })),
                                    )
                                }),
                        )
                        .child(body_wrap.child(doc_view))
                        .into_any_element()
                } else {
                    let focused_md_header = self
                        .doc
                        .active_md_node
                        .and_then(|id| self.doc.active_md_tree.get(id))
                        .map(|n| format!("{}  ({})", n.picker_label(), n.path))
                        .or_else(|| {
                            self.doc
                                .active_md_section
                                .and_then(|i| self.doc.active_md_sections.get(i))
                                .map(|sec| format!("{}  ({})", sec.picker_label(), sec.slug))
                        });
                    let mut body_wrap = div().flex_1().min_h_0().p_4().text_size(px(doc_px));
                    if let Some(ref fam) = doc_font_override {
                        body_wrap = body_wrap.font_family(fam.clone());
                    }
                    if let Some(header_label) = focused_md_header
                        && self.workspace.pending_approvals.is_empty()
                        && self.results.markdown_formatted
                    {
                        div()
                            .id("jinrai-md-section-viewer")
                            .test_support()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .w_full()
                                    .px_2()
                                    .py_1()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .bg(secondary.opacity(0.65))
                                    .border_b_1()
                                    .border_color(border)
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_1()
                                            .text_base()
                                            .text_color(fg)
                                            .truncate()
                                            .child(header_label),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .flex_shrink_0()
                                            .child(
                                                Button::new("md-show-all-btn")
                                                    .large().h(px(28.)).px_2()
                                                    .outline()
                                                    .label("Show All")
                                                    .tooltip("Show full Markdown document (/path all)")
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.select_md_node(
                                                            None,
                                                            Some(window),
                                                            cx,
                                                        );
                                                    })),
                                            ),
                                    ),
                            )
                            .child(body_wrap.child(doc_view))
                            .into_any_element()
                    } else if let Some(pending) = self
                        .current_pending_ws_approval()
                        .filter(|p| p.redline.is_some())
                        .cloned()
                    {
                        self.render_pending_approval_cherry_pick_view(
                            &pending,
                            doc_px,
                            doc_font_override,
                            cx,
                        )
                    } else {
                        body_wrap.child(doc_view).into_any_element()
                    }
                }
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .min_h(px(30.))
                    .px_3()
                    .py_1()
                    .gap_2()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .bg(secondary)
                    .border_t_1()
                    .border_color(border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_base()
                            .text_color(fg.opacity(0.80))
                            .truncate()
                            .child(stats),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when(has_ws, |el| {
                                let ctx_pack = self
                                    .workspace
                                    .manuscript_stats
                                    .as_ref()
                                    .map(|m| m.is_structured)
                                    .unwrap_or(false);
                                let mode_str = match self.workspace.mode {
                                    WorkspaceMode::Approval => "Approval / Diff",
                                    WorkspaceMode::Yolo => "YOLO",
                                };
                                el.child(
                                    div()
                                        .max_w(px(210.))
                                        .text_base()
                                        .text_color(fg.opacity(0.80))
                                        .truncate()
                                        .child(if ctx_pack {
                                            format!("Context Pack • {mode_str}")
                                        } else {
                                            mode_str.to_string()
                                        }),
                                )
                            })
                            .child(
                                Button::new("app-help-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::CircleQuestionMark))
                                    .tooltip(sc_hint("Help & Shortcuts (F1 • Ctrl+/)"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.show_shortcuts_doc(window, cx);
                                    })),
                            ),
                    ),
            )
    }

    pub(crate) fn render_table_chart_panel(
        &self,
        sheet: &TableSheet,
        filtered_indices: &[usize],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use gpui_kit::component::chart::{AreaChart, BarChart, LineChart, PieChart};

        let theme = cx.theme();
        let bg = theme.background;
        let secondary = theme.secondary;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let chart_colors = [
            theme.primary,
            theme.chart_2,
            theme.chart_3,
            theme.chart_4,
            theme.chart_5,
            theme.chart_1,
        ];

        #[derive(Clone)]
        struct PlotDatum {
            idx: usize,
            label: SharedString,
            y: f64,
        }

        let dataset = build_chart_dataset_from_sheet(
            sheet,
            filtered_indices,
            self.doc.table_chart_kind,
            self.doc.table_chart_x_col,
            self.doc.table_chart_y_col,
        );

        let body_el = if let Some(ds) = dataset.as_ref() {
            let points: Vec<PlotDatum> = ds
                .points
                .iter()
                .enumerate()
                .map(|(idx, p)| PlotDatum {
                    idx,
                    label: SharedString::from(p.label.clone()),
                    y: p.y,
                })
                .collect();
            let y_name = SharedString::from(ds.y_label.clone());
            match self.doc.table_chart_kind {
                ChartKind::Bar => div()
                    .id("jinrai-table-bar-chart-wrap")
                    .test_support()
                    .w_full()
                    .h(px(210.))
                    .px_2()
                    .py_1()
                    .child(
                        BarChart::new(points)
                            .id("jinrai-table-bar-chart")
                            .band(|p: &PlotDatum| p.label.clone())
                            .value(|p: &PlotDatum| p.y)
                            .name(y_name)
                            .value_axis(true)
                            .grid(true)
                            .corner_radii(gpui_kit::Corners::all(px(3.)))
                            .fill(move |p: &PlotDatum, _, _, _| {
                                chart_colors[p.idx % chart_colors.len()]
                            }),
                    )
                    .into_any_element(),
                ChartKind::Line => div()
                    .id("jinrai-table-line-chart-wrap")
                    .test_support()
                    .w_full()
                    .h(px(210.))
                    .px_2()
                    .py_1()
                    .child(
                        LineChart::new(points)
                            .id("jinrai-table-line-chart")
                            .x(|p: &PlotDatum| p.label.clone())
                            .y(|p: &PlotDatum| p.y)
                            .name(y_name)
                            .stroke(primary)
                            .dot()
                            .y_axis(true)
                            .grid(true),
                    )
                    .into_any_element(),
                ChartKind::Area => div()
                    .id("jinrai-table-area-chart-wrap")
                    .test_support()
                    .w_full()
                    .h(px(210.))
                    .px_2()
                    .py_1()
                    .child(
                        AreaChart::new(points)
                            .id("jinrai-table-area-chart")
                            .x(|p: &PlotDatum| p.label.clone())
                            .y(|p: &PlotDatum| p.y)
                            .name(y_name)
                            .stroke(primary)
                            .fill(primary.opacity(0.24))
                            .y_axis(true)
                            .grid(true),
                    )
                    .into_any_element(),
                ChartKind::Pie => div()
                    .id("jinrai-table-pie-chart-wrap")
                    .test_support()
                    .w_full()
                    .h(px(220.))
                    .px_2()
                    .py_1()
                    .child(
                        PieChart::new(points)
                            .id("jinrai-table-pie-chart")
                            .value(|p: &PlotDatum| p.y.max(0.0) as f32)
                            .color(move |p: &PlotDatum| chart_colors[p.idx % chart_colors.len()])
                            .inner_radius_ratio(0.42)
                            .pad_angle(0.02)
                            .label(|p: &PlotDatum| p.label.clone())
                            .label_color(fg)
                            .tooltip_name(|p: &PlotDatum| p.label.clone()),
                    )
                    .into_any_element(),
                ChartKind::Scatter => {
                    static SCATTER_PNG_CACHE: std::sync::OnceLock<
                        std::sync::Mutex<HashMap<(u64, bool), PathBuf>>,
                    > = std::sync::OnceLock::new();
                    let ds_sig = {
                        use std::hash::{Hash, Hasher};
                        let mut h = std::collections::hash_map::DefaultHasher::new();
                        ds.title.hash(&mut h);
                        ds.x_label.hash(&mut h);
                        ds.y_label.hash(&mut h);
                        ds.points.len().hash(&mut h);
                        for p in &ds.points {
                            p.label.hash(&mut h);
                            p.y.to_bits().hash(&mut h);
                        }
                        h.finish()
                    };
                    let cache = SCATTER_PNG_CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
                    let cached_path = cache
                        .lock()
                        .ok()
                        .and_then(|m| m.get(&(ds_sig, self.layout.dark_mode)).cloned())
                        .filter(|p| p.is_file());
                    let png_res = if let Some(p) = cached_path {
                        Ok(p)
                    } else {
                        let pal = diagram_palette_from_theme(theme);
                        let rsvg = render_chart_to_svg(ds, ChartKind::Scatter, &pal);
                        let res = ensure_cached_diagram_png(
                            &rsvg.svg,
                            &default_diagrams_cache_dir(),
                            1.5,
                        );
                        if let Ok(ref p) = res
                            && let Ok(mut m) = cache.lock()
                        {
                            if m.len() > 32 {
                                m.clear();
                            }
                            m.insert((ds_sig, self.layout.dark_mode), p.clone());
                        }
                        res
                    };
                    if let Ok(png_path) = png_res {
                        let chart_lb = png_path.clone();
                        div()
                            .id("jinrai-table-scatter-chart-wrap")
                            .test_support()
                            .w_full()
                            .h(px(220.))
                            .px_2()
                            .py_1()
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                    if ev.click_count >= 2 {
                                        this.open_image_lightbox(chart_lb.clone(), window, cx);
                                        cx.stop_propagation();
                                    }
                                }),
                            )
                            .child(
                                img(png_path)
                                    .size_full()
                                    .object_fit(gpui_kit::ObjectFit::Contain),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .p_3()
                            .text_base()
                            .text_color(muted_fg)
                            .child("Could not render scatter chart.")
                            .into_any_element()
                    }
                }
            }
        } else {
            div()
                .w_full()
                .h(px(120.))
                .px_3()
                .flex()
                .items_center()
                .justify_center()
                .text_base()
                .text_color(muted_fg)
                .child("Pick a numeric Y column to plot (or clear active filter).")
                .into_any_element()
        };

        div()
            .id("jinrai-table-chart-panel")
            .test_support()
            .w_full()
            .flex_shrink_0()
            .bg(bg)
            .border_b_1()
            .border_color(border)
            .flex()
            .flex_col()
            .child(
                div()
                    .w_full()
                    .px_2()
                    .py_1()
                    .bg(secondary.opacity(0.65))
                    .border_b_1()
                    .border_color(border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div().w(px(96.)).flex_shrink_0().child(
                                    self.render_picker_trigger(
                                        PickerKind::TableChartType,
                                        "table-chart-type-select",
                                        "Bar",
                                        false,
                                        cx,
                                    ),
                                ),
                            )
                            .child(
                                div().w(px(132.)).min_w_0().child(
                                    self.render_picker_trigger(
                                        PickerKind::TableChartX,
                                        "table-chart-x-select",
                                        "X col",
                                        false,
                                        cx,
                                    ),
                                ),
                            )
                            .child(
                                div().w(px(132.)).min_w_0().child(
                                    self.render_picker_trigger(
                                        PickerKind::TableChartY,
                                        "table-chart-y-select",
                                        "Y col",
                                        false,
                                        cx,
                                    ),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .flex_shrink_0()
                            .child(
                                Button::new("table-chart-save-svg-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Save))
                                    .tooltip("Save chart as SVG to workspace charts/ folder")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_active_table_chart_to_workspace(false, false, cx);
                                    })),
                            )
                            .child(
                                Button::new("table-chart-board-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::BookmarkPlus))
                                    .tooltip("Save chart PNG & pin to moodboard.md")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_active_table_chart_to_workspace(true, true, cx);
                                    })),
                            )
                            .child(
                                Button::new("table-chart-close-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Hide chart panel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.doc.table_chart_open = false;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(body_el)
    }

    pub(crate) fn render_doc_history_view(
        &self,
        doc_px: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let title_bar = theme.title_bar;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let mono_font = theme.mono_font_family.clone();

        let rel = self
            .doc
            .history_rel_path
            .as_deref()
            .unwrap_or(self.doc.title.as_ref());
        let diff_badge = self
            .doc
            .history_diff_preview
            .as_ref()
            .map(|p| format!("+{} / -{}", p.diff.added, p.diff.removed))
            .unwrap_or_default();
        let total = self.doc.history_entries.len();
        let can_restore = self.doc.history_selected < total;

        div()
            .id("jinrai-doc-history-view")
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .bg(bg)
            .child(
                div()
                    .id("jinrai-doc-history-bar")
                    .test_support()
                    .w_full()
                    .px_2()
                    .py_1p5()
                    .bg(title_bar)
                    .border_b_1()
                    .border_color(primary)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .flex_1()
                            .min_w_0()
                            .child(Icon::new(IconName::RotateCcw).xsmall().text_color(primary))
                            .child(
                                div().flex_1().min_w_0().max_w(px(280.)).child(
                                    self.render_picker_trigger(
                                        PickerKind::DocHistorySnapshot,
                                        "doc-history-snapshot-select",
                                        "Select snapshot…",
                                        false,
                                        cx,
                                    ),
                                ),
                            )
                            .when(!diff_badge.is_empty(), |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_base()
                                        .font_family(mono_font.clone())
                                        .text_color(muted_fg)
                                        .child(diff_badge),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .flex_shrink_0()
                            .child(
                                Button::new("doc-history-restore-btn")
                                    .primary()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .disabled(!can_restore)
                                    .label("Restore")
                                    .tooltip(compact_tooltip(format!(
                                        "Restore {rel} to selected snapshot\nSaves current state first (undoable)"
                                    )))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.restore_selected_doc_history(Some(window), cx);
                                    })),
                            )
                            .child(
                                Button::new("doc-history-close-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Close backup history (Esc)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_doc_history(cx);
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p_3()
                    .text_size(px(doc_px))
                    .text_color(fg)
                    .child(
                        TextView::new(&self.doc.history_diff_state)
                            .selectable(true)
                            .style(compact_markdown_table_style(doc_px, None, cx)),
                    ),
            )
    }

    /// Interactive per-change cherry-pick view for Normal Mode `/proofread` and text edits.
    /// Each change renders as its own scannable card with surrounding sentence context,
    /// red strikethrough old text → high-contrast new text, and 1-click Include (`✓`) / Skip (`×`)
    /// controls, plus a live materialized preview at the bottom.
    fn render_pending_approval_cherry_pick_view(
        &self,
        pending: &PendingWsApproval,
        doc_px: f32,
        doc_font_override: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(ref rl) = pending.redline else {
            return div().into_any_element();
        };
        let theme = cx.theme();
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let danger = theme.danger;
        let border = theme.border;
        let secondary = theme.secondary;
        let title_bar = theme.title_bar;
        let accent_hover = theme.accent;

        let tail_snippet = |s: &str, max_chars: usize| -> String {
            let clean = s.replace('\n', " ↵ ");
            let chars: Vec<char> = clean.chars().collect();
            if chars.len() <= max_chars {
                clean
            } else {
                format!("…{}", chars[chars.len() - max_chars..].iter().collect::<String>())
            }
        };
        let head_snippet = |s: &str, max_chars: usize| -> String {
            let clean = s.replace('\n', " ↵ ");
            let chars: Vec<char> = clean.chars().collect();
            if chars.len() <= max_chars {
                clean
            } else {
                format!("{}…", chars[..max_chars].iter().collect::<String>())
            }
        };

        let mut cards = div().w_full().flex().flex_col().gap_2();
        for (seg_idx, seg) in rl.segments.iter().enumerate() {
            let RedlineSegment::Change {
                id,
                old,
                new,
                decision,
            } = seg
            else {
                continue;
            };
            let change_id = *id;
            let is_accepted = *decision == RedlineDecision::Accepted;
            let ctx_before = seg_idx
                .checked_sub(1)
                .and_then(|pi| rl.segments.get(pi))
                .and_then(|s| match s {
                    RedlineSegment::Equal(t) => Some(tail_snippet(t, 44)),
                    _ => None,
                })
                .unwrap_or_default();
            let ctx_after = rl
                .segments
                .get(seg_idx + 1)
                .and_then(|s| match s {
                    RedlineSegment::Equal(t) => Some(head_snippet(t, 44)),
                    _ => None,
                })
                .unwrap_or_default();

            let old_disp = old.replace('\n', " ↵ ");
            let new_disp = new.replace('\n', " ↵ ");
            let has_old = !old_disp.is_empty();
            let has_new = !new_disp.is_empty();
            let change_num = change_id + 1;

            let card_border = if is_accepted {
                primary.opacity(0.65)
            } else {
                border
            };
            let card_bg = if is_accepted {
                secondary.opacity(0.75)
            } else {
                theme.background.opacity(0.65)
            };

            cards = cards.child(
                div()
                    .id(SharedString::from(format!("ws-approval-hunk-{change_id}")))
                    .test_support()
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(card_bg)
                    .border_1()
                    .border_color(card_border)
                    .hover(move |s| s.border_color(primary))
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .id(SharedString::from(format!(
                                "ws-approval-hunk-body-{change_id}"
                            )))
                            .flex_1()
                            .min_w_0()
                            .cursor_pointer()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_pending_approval_hunk(change_id, cx);
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(if is_accepted {
                                                primary
                                            } else {
                                                muted_fg
                                            })
                                            .child(format!(
                                                "Change #{change_num} · {}",
                                                if is_accepted { "Included" } else { "Skipped" }
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_1()
                                    .text_base()
                                    .when(!ctx_before.is_empty(), |el| {
                                        el.child(
                                            div().text_color(muted_fg).child(ctx_before),
                                        )
                                    })
                                    .when(has_old, |el| {
                                        el.child(
                                            div()
                                                .px_1p5()
                                                .py(px(1.))
                                                .rounded_sm()
                                                .bg(danger.opacity(0.16))
                                                .border_1()
                                                .border_color(danger.opacity(0.45))
                                                .line_through()
                                                .text_color(if is_accepted {
                                                    danger
                                                } else {
                                                    fg
                                                })
                                                .child(old_disp),
                                        )
                                    })
                                    .when(has_old && has_new, |el| {
                                        el.child(div().text_color(muted_fg).child("→"))
                                    })
                                    .when(has_new, |el| {
                                        el.child(
                                            div()
                                                .px_1p5()
                                                .py(px(1.))
                                                .rounded_sm()
                                                .bg(if is_accepted {
                                                    accent_hover
                                                } else {
                                                    secondary.opacity(0.5)
                                                })
                                                .border_1()
                                                .border_color(if is_accepted {
                                                    primary.opacity(0.85)
                                                } else {
                                                    border
                                                })
                                                .font_semibold()
                                                .text_color(if is_accepted {
                                                    fg
                                                } else {
                                                    muted_fg
                                                })
                                                .child(new_disp),
                                        )
                                    })
                                    .when(!ctx_after.is_empty(), |el| {
                                        el.child(
                                            div().text_color(muted_fg).child(ctx_after),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child({
                                let btn = Button::new(SharedString::from(format!(
                                    "ws-hunk-accept-{change_id}"
                                )))
                                .xsmall()
                                .icon(Icon::new(IconName::Check))
                                .tooltip("Include this change")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_pending_approval_hunk(change_id, true, cx);
                                }));
                                if is_accepted { btn.primary() } else { btn.outline() }
                            })
                            .child({
                                let btn = Button::new(SharedString::from(format!(
                                    "ws-hunk-reject-{change_id}"
                                )))
                                .xsmall()
                                .icon(Icon::new(IconName::X))
                                .tooltip("Skip this change (keep original)")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_pending_approval_hunk(change_id, false, cx);
                                }));
                                if !is_accepted { btn.primary() } else { btn.outline() }
                            }),
                    ),
            );
        }

        let live_preview = rl.materialize();
        let mut preview_text = div()
            .w_full()
            .p_3()
            .rounded_md()
            .bg(title_bar)
            .border_1()
            .border_color(border)
            .text_size(px(doc_px))
            .text_color(fg)
            .child(live_preview);
        if let Some(fam) = doc_font_override {
            preview_text = preview_text.font_family(fam);
        }

        div()
            .id("jinrai-ws-approval-cherry-pick")
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .p_3()
            .flex()
            .flex_col()
            .gap_3()
            .when_some(pending.notes.clone(), |el, notes_txt| {
                el.child(
                    div()
                        .w_full()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(title_bar)
                        .border_1()
                        .border_color(border)
                        .text_base()
                        .text_color(fg)
                        .child(notes_txt),
                )
            })
            .child(
                div()
                    .text_base()
                    .text_color(muted_fg)
                    .child("Click any change (or ✓ / ×) to pick exactly which edits to apply:"),
            )
            .child(cards)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(muted_fg)
                            .child("Live Result Preview"),
                    )
                    .child(preview_text),
            )
            .into_any_element()
    }
}
