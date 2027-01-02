use crate::*;

impl JinraiApp {
    pub(crate) fn render_find_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let count_text = if let Some(err) = &self.results.find_error {
            err.to_string()
        } else {
            let q = self.results.find_input.read(cx).value();
            if q.trim().is_empty() {
                String::new()
            } else if self.results.find_match_count == 1 {
                "1 match".to_string()
            } else {
                format!("{} matches", self.results.find_match_count)
            }
        };

        let regex_btn = Button::new("find-regex")
            .large().h(px(28.)).px_2()
            .label(".*")
            .tooltip("Regular expression")
            .on_click(cx.listener(|this, _, _, cx| {
                this.results.find_regex = !this.results.find_regex;
                this.recompute_find_matches(cx);
            }));
        let regex_btn = if self.results.find_regex {
            regex_btn.primary()
        } else {
            regex_btn.ghost()
        };

        let case_btn = Button::new("find-case")
            .large().h(px(28.)).px_2()
            .label("Aa")
            .tooltip("Match case")
            .on_click(cx.listener(|this, _, _, cx| {
                this.results.find_case = !this.results.find_case;
                this.recompute_find_matches(cx);
            }));
        let case_btn = if self.results.find_case {
            case_btn.primary()
        } else {
            case_btn.ghost()
        };

        div()
            .id("jinrai-find-bar")
            .test_support()
            .w_full()
            .h(px(36.))
            .px_3()
            .flex()
            .items_center()
            .gap_2()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(Icon::new(IconName::Search).xsmall().text_color(theme.muted_foreground))
            .child(
                div().w(px(260.)).child(
                    Input::new(&self.results.find_input)
                        .id("find-results-input")
                        .aria_label("Find in Results")
                        .text_base(),
                ),
            )
            .child(regex_btn)
            .child(case_btn)
            .child(
                div()
                    .id("find-match-count")
                    .test_support()
                    .aria_label(count_text.clone())
                    .flex_1()
                    .text_base()
                    .text_color(if self.results.find_error.is_some() {
                        theme.danger
                    } else {
                        theme.muted_foreground
                    })
                    .child(count_text),
            )
            .child(
                Button::new("find-open-global")
                    .outline()
                    .large().h(px(28.)).px_2()
                    .label("All Sessions")
                    .tooltip(sc_hint("Search across all sessions (Ctrl+Shift+F)"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let cur = this.results.find_input.read(cx).value().to_string();
                        this.results.find_bar_open = false;
                        this.overlays.active_picker = None;
                        this.prompt.history_popup_open = false;
                        this.prompt.predictive_popup_open = false;
                        this.prompt.slash_matches.clear();
                        this.results.global_search_open = true;
                        this.results.global_search_selected_idx = 0;
                        this.results.global_search_scroll.scroll_to_item(0);
                        this.results.global_search_input.update(cx, |inp, cx| {
                            if !cur.trim().is_empty() {
                                inp.set_value(cur, window, cx);
                            }
                            inp.focus(window, cx);
                        });
                        this.recompute_global_search(cx);
                    })),
            )
            .child(
                Button::new("find-close")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::X))
                    .tooltip("Close Find bar (Esc)")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.results.find_bar_open = false;
                        this.focus_after_overlay(window, cx);
                        cx.notify();
                    })),
            )
    }


    pub(crate) fn render_global_search_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let raw_query = self.results.global_search_input.read(cx).value().trim().to_string();
        let low_raw = raw_query.to_ascii_lowercase();
        let query_str = if let Some(rest) = low_raw
            .strip_prefix("ws:")
            .or_else(|| low_raw.strip_prefix("concept:"))
            .or_else(|| low_raw.strip_prefix("meaning:"))
            .or_else(|| low_raw.strip_prefix("chat:"))
            .or_else(|| low_raw.strip_prefix("meta:"))
            .or_else(|| low_raw.strip_prefix("guide:"))
            .or_else(|| low_raw.strip_prefix("help:"))
        {
            let offset = raw_query.len() - rest.len();
            raw_query[offset..].trim().to_string()
        } else {
            raw_query.clone()
        };

        let mut results_col = div()
            .id("global-search-results")
            .test_support()
            .flex()
            .flex_col()
            .gap_1p5()
            .w_full()
            .max_h(px(340.))
            .overflow_y_scroll()
            .track_scroll(&self.results.global_search_scroll)
            .pr_3();

        let total_hits = self.global_search_total_len();
        if total_hits == 0 {
            let msg = if self.workspace.index_busy && !query_str.is_empty() {
                "Indexing Workspace files with SQLite FTS5…"
            } else if query_str.is_empty() {
                "Type to search Help & Guides, Workspace files, sessions & metadata (prefixes: guide:, help:, ws:, chat:, meta:)…"
            } else {
                "No matches in Help & Guides, Workspace, or sessions"
            };
            results_col = results_col.child(
                div()
                    .flex_shrink_0()
                    .px_3()
                    .py_3()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child(msg),
            );
        } else {
            let match_highlight = HighlightStyle {
                color: Some(theme.foreground),
                font_weight: Some(FontWeight::BOLD),
                background_color: Some(theme.warning.opacity(0.28)),
                ..Default::default()
            };
            let ws_len = self.results.global_search_ws_hits.len();
            let ws_sem_len = self.results.global_search_ws_semantic_hits.len();
            let guide_len = self.results.global_search_guide_hits.len();
            let has_ws_hits = ws_len > 0;
            let has_ws_sem_hits = ws_sem_len > 0;
            let has_chat_hits = self
                .results
                .global_search_hits
                .iter()
                .any(|h| h.role != "settings");
            let has_meta_hits = self
                .results
                .global_search_hits
                .iter()
                .any(|h| h.role == "settings");
            let has_guide_hits = guide_len > 0;
            let show_group_headers = (usize::from(has_ws_hits)
                + usize::from(has_ws_sem_hits)
                + usize::from(has_chat_hits)
                + usize::from(has_meta_hits)
                + usize::from(has_guide_hits))
                > 1
                || has_ws_hits
                || has_ws_sem_hits
                || has_guide_hits;

            let section_hdr = |label: &'static str, count: usize| {
                div()
                    .flex_shrink_0()
                    .px_1()
                    .pt_1()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_base()
                    .font_semibold()
                    .text_color(theme.muted_foreground)
                    .child(format!("{label} ({count})"))
            };

            // Help, Guides, Controls, Commands & Shortcuts FTS5 hits (always surfaced at the top
            // so app meta & help are never buried below dozens of chat/workspace rows)
            if has_guide_hits {
                if show_group_headers {
                    results_col = results_col.child(section_hdr("Help & Guides", guide_len));
                }
                for (g_idx, hit) in self.results.global_search_guide_hits.iter().enumerate() {
                    let combined_idx = g_idx;
                    let selected = combined_idx == self.results.global_search_selected_idx;
                    let row_bg = if selected {
                        theme.primary.opacity(0.14)
                    } else {
                        theme.background
                    };
                    let row_border = if selected {
                        theme.primary
                    } else {
                        theme.border.opacity(0.65)
                    };
                    let pill = if !hit.command.is_empty() {
                        hit.command.clone()
                    } else if !hit.shortcut.is_empty() {
                        sc_hint(&hit.shortcut)
                    } else {
                        String::new()
                    };
                    let loc = sc_hint(&hit.ui_location);
                    let summary_str = if hit.summary.is_empty() {
                        hit.title.clone()
                    } else {
                        sc_hint(&hit.summary)
                    };
                    let (clean_sum, sum_ranges) = parse_search_snippet(&summary_str, &query_str);
                    let styled_sum = StyledText::new(clean_sum).with_highlights(
                        sum_ranges
                            .into_iter()
                            .map(|r| (r, match_highlight))
                            .collect::<Vec<_>>(),
                    );

                    results_col = results_col.child(
                        div()
                            .id(SharedString::from(format!("gsearch-guide-hit-{g_idx}")))
                            .test_support()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .w_full()
                            .flex_shrink_0()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .border_1()
                            .border_color(row_border)
                            .bg(row_bg)
                            .hover(|s| {
                                if selected {
                                    s
                                } else {
                                    s.bg(theme.list_hover).border_color(theme.border)
                                }
                            })
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.accept_guide_search_hit(g_idx, window, cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .w_full()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px_1p5()
                                                    .py_0p5()
                                                    .rounded_sm()
                                                    .bg(theme.primary.opacity(0.16))
                                                    .text_base()
                                                    .font_semibold()
                                                    .text_color(theme.primary)
                                                    .child(hit.kind.badge()),
                                            )
                                            .child(
                                                div()
                                                    .text_base()
                                                    .font_semibold()
                                                    .text_color(theme.foreground)
                                                    .truncate()
                                                    .child(hit.title.clone()),
                                            )
                                            .when(!pill.is_empty(), |el| {
                                                el.child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .px_1p5()
                                                        .py_0p5()
                                                        .rounded_sm()
                                                        .bg(theme.secondary)
                                                        .border_1()
                                                        .border_color(theme.border)
                                                        .text_base()
                                                        .font_family(theme.mono_font_family.clone())
                                                        .text_color(theme.foreground)
                                                        .child(pill),
                                                )
                                            })
                                            .when(!loc.is_empty(), |el| {
                                                el.child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .text_base()
                                                        .text_color(theme.muted_foreground)
                                                        .child(loc),
                                                )
                                            }),
                                    )
                                    .when(selected, |el| {
                                        el.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(theme.primary)
                                                .child("Enter ↵"),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .text_base()
                                    .line_height(px(20.))
                                    .text_color(theme.muted_foreground)
                                    .child(styled_sum),
                            ),
                    );
                }
            }

            if has_ws_hits && show_group_headers {
                results_col = results_col.child(section_hdr("Workspace", ws_len));
            }

            // Workspace FTS5 hits
            for (ws_idx, hit) in self.results.global_search_ws_hits.iter().enumerate() {
                let selected = (guide_len + ws_idx) == self.results.global_search_selected_idx;
                let row_bg = if selected {
                    theme.primary.opacity(0.14)
                } else {
                    theme.background
                };
                let row_border = if selected {
                    theme.primary
                } else {
                    theme.border.opacity(0.65)
                };
                let (clean_snippet, match_ranges) =
                    parse_search_snippet(&hit.snippet, &query_str);
                let display_snippet = if clean_snippet.is_empty() {
                    hit.title.clone()
                } else {
                    clean_snippet
                };
                let styled_snippet = StyledText::new(display_snippet).with_highlights(
                    match_ranges
                        .into_iter()
                        .map(|r| (r, match_highlight))
                        .collect::<Vec<_>>(),
                );
                let pin_target = hit.to_pin();
                let is_pinned = self
                    .workspace
                    .pinned_context
                    .iter()
                    .any(|p| p.same_target(&pin_target));
                let pin_btn_target = pin_target.clone();
                let pin_tip = if is_pinned {
                    "Pinned in Context Tray — click to unpin"
                } else {
                    "Pin this slice into the Context Pin Tray"
                };

                let ws_ts = format_local_iso_minute_from_ns(hit.mtime_ns);
                results_col = results_col.child(
                    div()
                        .id(SharedString::from(format!("gsearch-ws-hit-{ws_idx}")))
                        .test_support()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .flex_shrink_0()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .border_1()
                        .border_color(row_border)
                        .bg(row_bg)
                        .hover(|s| {
                            if selected {
                                s
                            } else {
                                s.bg(theme.list_hover).border_color(theme.border)
                            }
                        })
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.accept_workspace_search_hit(ws_idx, window, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .w_full()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .min_w_0()
                                        .child(
                                            Icon::new(IconName::FileText)
                                                .xsmall()
                                                .text_color(theme.primary),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(theme.foreground)
                                                .truncate()
                                                .child(hit.rel_path.clone()),
                                        )
                                        .when(!hit.node_addr.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px_1p5()
                                                    .py_0p5()
                                                    .rounded_sm()
                                                    .bg(theme.primary.opacity(0.16))
                                                    .text_base()
                                                    .font_family(theme.mono_font_family.clone())
                                                    .text_color(theme.primary)
                                                    .child(format!("::{}", hit.node_addr)),
                                            )
                                        })
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .text_base()
                                                .text_color(theme.muted_foreground)
                                                .child(format!(
                                                    "~{} tk",
                                                    format_compact_tokens(hit.est_tokens)
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .flex_shrink_0()
                                        .when(!ws_ts.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "gsearch-ws-ts-{ws_idx}"
                                                    )))
                                                    .test_support()
                                                    .flex_shrink_0()
                                                    .font_family(theme.mono_font_family.clone())
                                                    .text_base()
                                                    .text_color(theme.muted_foreground)
                                                    .child(ws_ts.clone()),
                                            )
                                        })
                                        .child(
                                            div()
                                                .id(SharedString::from(format!(
                                                    "gsearch-ws-pin-{ws_idx}"
                                                )))
                                                .test_support()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .p_1()
                                                .rounded_sm()
                                                .cursor_pointer()
                                                .bg(if is_pinned {
                                                    theme.primary.opacity(0.18)
                                                } else {
                                                    theme.transparent
                                                })
                                                .text_color(if is_pinned {
                                                    theme.primary
                                                } else {
                                                    theme.muted_foreground
                                                })
                                                .hover(|s| {
                                                    s.bg(theme.primary.opacity(0.14))
                                                        .text_color(theme.primary)
                                                })
                                                .tooltip(move |window, cx| {
                                                    build_tooltip(pin_tip, window, cx)
                                                })
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, _, cx| {
                                                        this.toggle_workspace_pin(
                                                            pin_btn_target.clone(),
                                                            cx,
                                                        );
                                                        cx.stop_propagation();
                                                    }),
                                                )
                                                .child(
                                                    Icon::new(if is_pinned {
                                                        IconName::PinOff
                                                    } else {
                                                        IconName::Pin
                                                    })
                                                    .xsmall(),
                                                ),
                                        )
                                        .when(selected, |el| {
                                            el.child(
                                                div()
                                                    .text_base()
                                                    .font_semibold()
                                                    .text_color(theme.primary)
                                                    .child("Enter ↵"),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .text_base()
                                .line_height(px(20.))
                                .text_color(theme.muted_foreground)
                                .child(styled_snippet),
                        ),
                );
            }

            if has_ws_sem_hits {
                results_col =
                    results_col.child(section_hdr("Workspace (By Meaning)", ws_sem_len));
                for (sem_idx, (hit, sim)) in
                    self.results.global_search_ws_semantic_hits.iter().enumerate()
                {
                    let selected =
                        (guide_len + ws_len + sem_idx) == self.results.global_search_selected_idx;
                    let row_bg = if selected {
                        theme.primary.opacity(0.14)
                    } else {
                        theme.background
                    };
                    let row_border = if selected {
                        theme.primary
                    } else {
                        theme.border.opacity(0.65)
                    };
                    let pct = (sim * 100.0).round().clamp(0.0, 100.0) as u32;
                    let pin_target = hit.to_pin();
                    let is_pinned = self
                        .workspace
                        .pinned_context
                        .iter()
                        .any(|p| p.same_target(&pin_target));
                    let pin_btn_target = pin_target.clone();
                    results_col = results_col.child(
                        div()
                            .id(SharedString::from(format!("gsearch-ws-sem-hit-{sem_idx}")))
                            .test_support()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .w_full()
                            .flex_shrink_0()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .border_1()
                            .border_color(row_border)
                            .bg(row_bg)
                            .hover(|s| {
                                if selected {
                                    s
                                } else {
                                    s.bg(theme.list_hover).border_color(theme.border)
                                }
                            })
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.accept_workspace_semantic_hit(sem_idx, window, cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .w_full()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px_1p5()
                                                    .py_0p5()
                                                    .rounded_sm()
                                                    .bg(theme.primary.opacity(0.16))
                                                    .text_base()
                                                    .font_semibold()
                                                    .text_color(theme.primary)
                                                    .child(format!("{pct}% match")),
                                            )
                                            .child(
                                                div()
                                                    .text_base()
                                                    .font_semibold()
                                                    .text_color(theme.foreground)
                                                    .truncate()
                                                    .child(hit.rel_path.clone()),
                                            )
                                            .when(!hit.node_addr.is_empty(), |el| {
                                                el.child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .px_1p5()
                                                        .py_0p5()
                                                        .rounded_sm()
                                                        .bg(theme.secondary)
                                                        .text_base()
                                                        .font_family(theme.mono_font_family.clone())
                                                        .text_color(theme.foreground)
                                                        .child(format!("::{}", hit.node_addr)),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .flex_shrink_0()
                                            .child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "gsearch-ws-sem-pin-{sem_idx}"
                                                    )))
                                                    .test_support()
                                                    .w(px(24.))
                                                    .h(px(24.))
                                                    .rounded_sm()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_color(if is_pinned {
                                                        theme.primary
                                                    } else {
                                                        theme.muted_foreground
                                                    })
                                                    .hover(|s| {
                                                        s.bg(theme.primary.opacity(0.14))
                                                            .text_color(theme.primary)
                                                    })
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |this, _, _, cx| {
                                                            this.toggle_workspace_pin(
                                                                pin_btn_target.clone(),
                                                                cx,
                                                            );
                                                            cx.stop_propagation();
                                                        }),
                                                    )
                                                    .child(
                                                        Icon::new(if is_pinned {
                                                            IconName::PinOff
                                                        } else {
                                                            IconName::Pin
                                                        })
                                                        .xsmall(),
                                                    ),
                                            )
                                            .when(selected, |el| {
                                                el.child(
                                                    div()
                                                        .text_base()
                                                        .font_semibold()
                                                        .text_color(theme.primary)
                                                        .child("Enter ↵"),
                                                )
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .text_base()
                                    .line_height(px(20.))
                                    .text_color(theme.muted_foreground)
                                    .child(hit.snippet.clone()),
                            ),
                    );
                }
            }

            // Session chat history & Metadata FTS5 hits
            let chat_count = self
                .results
                .global_search_hits
                .iter()
                .filter(|h| h.role != "settings")
                .count();
            let meta_count = self.results.global_search_hits.len() - chat_count;
            let mut emitted_chat_hdr = false;
            let mut emitted_meta_hdr = false;

            for (idx, hit) in self.results.global_search_hits.iter().enumerate() {
                if show_group_headers {
                    if hit.role != "settings" && !emitted_chat_hdr {
                        results_col = results_col.child(section_hdr("Sessions", chat_count));
                        emitted_chat_hdr = true;
                    } else if hit.role == "settings" && !emitted_meta_hdr {
                        results_col = results_col.child(section_hdr("Metadata", meta_count));
                        emitted_meta_hdr = true;
                    }
                }
                let combined_idx = guide_len + ws_len + ws_sem_len + idx;
                let selected = combined_idx == self.results.global_search_selected_idx;
                let is_current_session = hit.session_id == self.active_session_id;
                let row_bg = if selected {
                    theme.primary.opacity(0.14)
                } else {
                    theme.background
                };
                let row_border = if selected {
                    theme.primary
                } else {
                    theme.border.opacity(0.65)
                };
                let (role_label, role_bg, role_fg) = match hit.role.as_str() {
                    "user" => (
                        "prompt".to_string(),
                        theme.muted,
                        theme.muted_foreground,
                    ),
                    "assistant" => (
                        if !hit.model.trim().is_empty() {
                            hit.model.clone()
                        } else {
                            "reply".to_string()
                        },
                        theme.primary.opacity(0.16),
                        theme.primary,
                    ),
                    "settings" => (
                        "settings".to_string(),
                        theme.warning.opacity(0.18),
                        theme.warning,
                    ),
                    other => (
                        other.to_string(),
                        theme.muted,
                        theme.muted_foreground,
                    ),
                };

                let (clean_snippet, match_ranges) =
                    parse_search_snippet(&hit.snippet, &query_str);
                let display_snippet = if clean_snippet.is_empty() {
                    "(empty message)".to_string()
                } else {
                    clean_snippet
                };
                let styled_snippet = StyledText::new(display_snippet).with_highlights(
                    match_ranges
                        .into_iter()
                        .map(|r| (r, match_highlight))
                        .collect::<Vec<_>>(),
                );

                let hit_ts = format_local_iso_minute(&hit.created_at);
                results_col = results_col.child(
                    div()
                        .id(SharedString::from(format!("gsearch-hit-{idx}")))
                        .test_support()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .flex_shrink_0()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .border_1()
                        .border_color(row_border)
                        .bg(row_bg)
                        .hover(|s| {
                            if selected {
                                s
                            } else {
                                s.bg(theme.list_hover).border_color(theme.border)
                            }
                        })
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.accept_global_search_hit(idx, window, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .w_full()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(theme.foreground)
                                                .truncate()
                                                .child(hit.session_name.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded_sm()
                                                .bg(role_bg)
                                                .text_base()
                                                .text_color(role_fg)
                                                .child(role_label),
                                        )
                                        .when(is_current_session, |el| {
                                            el.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_base()
                                                    .text_color(theme.muted_foreground)
                                                    .child("current"),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .flex_shrink_0()
                                        .when(!hit_ts.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "gsearch-ts-{idx}"
                                                    )))
                                                    .test_support()
                                                    .flex_shrink_0()
                                                    .font_family(theme.mono_font_family.clone())
                                                    .text_base()
                                                    .text_color(theme.muted_foreground)
                                                    .child(hit_ts.clone()),
                                            )
                                        })
                                        .when(selected, |el| {
                                            el.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_base()
                                                    .font_semibold()
                                                    .text_color(theme.primary)
                                                    .child("Enter ↵"),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .text_base()
                                .line_height(px(20.))
                                .text_color(theme.muted_foreground)
                                .child(styled_snippet),
                        ),
                );
            }

        }

        let count_label = if self.workspace.index_busy {
            "Indexing…".to_string()
        } else if total_hits == 1 {
            "1 match • ↑↓ Enter/Tab Esc".to_string()
        } else {
            format!("{total_hits} matches • ↑↓ Enter/Tab Esc")
        };

        div()
            .id("jinrai-global-search")
            .test_support()
            .w_full()
            .flex_shrink_0()
            .p_3()
            .gap_2p5()
            .flex()
            .flex_col()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.primary)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(IconName::Search).xsmall().text_color(theme.primary))
                    .child(
                        div().flex_1().child(
                            Input::new(&self.results.global_search_input)
                                .id("global-search-input")
                                .aria_label("Global search across workspace files, sessions, and metadata")
                                .text_base(),
                        ),
                    )
                    .child({
                        let newest = self.results.global_search_sort_newest;
                        let btn = Button::new("global-search-sort")
                            .large()
                            .h(px(28.))
                            .px_2()
                            .icon(Icon::new(if newest {
                                IconName::ClockArrowDown
                            } else {
                                IconName::ListFilter
                            }))
                            .label(if newest { "Newest" } else { "Relevance" })
                            .tooltip(if newest {
                                "Sorted newest first — click to sort by Relevance (BM25)"
                            } else {
                                "Sorted by Relevance (BM25) — click to sort Newest first"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.results.global_search_sort_newest =
                                    !this.results.global_search_sort_newest;
                                this.recompute_global_search(cx);
                                this.results
                                    .global_search_input
                                    .update(cx, |inp, cx| inp.focus(window, cx));
                            }));
                        if newest { btn.primary() } else { btn.outline() }
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(count_label),
                    )
                    .child(
                        Button::new("global-search-close")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip("Close Global Search (Esc)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.results.global_search_open = false;
                                this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                                cx.notify();
                            })),
                    ),
            )
            .child({
                let [c_guide, c_ws_fts, c_chat, c_meta] = self.results.global_search_scope_counts;
                let c_ws = c_ws_fts + self.results.global_search_ws_semantic_hits.len();
                let c_all = c_guide + c_ws + c_chat + c_meta;
                let has_q = !query_str.is_empty();
                let mut tabs = div()
                    .id("gsearch-scope-tabs")
                    .test_support()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5();
                for scope in GlobalSearchScope::ALL {
                    let active = self.results.global_search_scope == scope;
                    let cnt = match scope {
                        GlobalSearchScope::All => c_all,
                        GlobalSearchScope::Guides => c_guide,
                        GlobalSearchScope::Workspace => c_ws,
                        GlobalSearchScope::Sessions => c_chat,
                        GlobalSearchScope::Meta => c_meta,
                    };
                    let lbl = if has_q {
                        format!("{} ({cnt})", scope.label())
                    } else {
                        scope.label().to_string()
                    };
                    let mut btn = Button::new(SharedString::from(format!(
                        "gsearch-scope-{}",
                        scope.id_suffix()
                    )))
                    .small()
                    .label(lbl)
                    .tooltip("Filter Global Search scope (Tab / Shift+Tab cycles)")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_global_search_scope(scope, window, cx);
                    }));
                    btn = if active { btn.primary() } else { btn.outline() };
                    tabs = tabs.child(btn);
                }
                tabs
            })
            .child(
                div()
                    .w_full()
                    .h(px(1.))
                    .bg(theme.border.opacity(0.6)),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .child(results_col)
                    .child(Scrollbar::vertical(&self.results.global_search_scroll)),
            )
    }


    pub(crate) fn render_results_pane(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bg = cx.theme().background;
        let busy = self.llm.busy;
        let thumbs_dir = self.thumbs_dir.clone();
        let thumb_px = self.config.comfyui.thumb_px;

        // Zero-hitch instant view swap: cached background-parsed TextViewState (with/without images)
        // vs rope-backed read-only Textarea for Raw view (never blocks the UI thread!).
        let results_view = if !self.results.markdown_formatted {
            Textarea::new(&self.results.raw_state)
                .readonly(true)
                .appearance(false)
                .bordered(false)
                .h_full()
                .into_any_element()
        } else {
            let state = if self.results.images_enabled {
                &self.results.md_images
            } else {
                &self.results.md_links
            };
            let weak_for_copy = cx.weak_entity();
            let weak_for_link = cx.weak_entity();
            let results_doc_px = self.config.ui.doc_font_size.clamp(10.0, 28.0);
            let tv = TextView::new(state)
                .style(compact_markdown_table_style(
                    results_doc_px,
                    Some(results_doc_px),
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
                .scrollable(false)
                .stream_fade(busy)
                .w_full();
            let mut results_wrap = div()
                .id("jinrai-results-markdown-wrap")
                .test_support()
                .w_full()
                .text_size(px(results_doc_px))
                .capture_any_mouse_down(cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    if this.has_open_dropdown(cx) || this.overlays.swallow_pointer_until_up {
                        return;
                    }
                    if this.maybe_open_lightbox_from_recent_image_click(ev, window, cx) {
                        cx.stop_propagation();
                    }
                }));
            let trimmed_doc_font = self.config.ui.doc_font.trim();
            if !trimmed_doc_font.is_empty() {
                results_wrap =
                    results_wrap.font_family(SharedString::from(trimmed_doc_font.to_string()));
            }
            results_wrap.child(tv).into_any_element()
        };

        let scroll_for_track = self.results.scroll.clone();
        let metrics_for_track = self.results.last_metrics.clone();
        let show_scroll_to_bottom = !self.results.autoscroll
            && f32::from(self.results.scroll.max_offset().y) > 1.0;

        div()
            .id("jinrai-results-pane")
            .track_focus(&self.layout.results_focus)
            .capture_any_mouse_down(cx.listener(|this, _, _, _| {
                this.layout.active_pane = ActivePane::Results;
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.layout.results_focus.contains_focused(window, cx) {
                        this.layout.results_focus.focus(window, cx);
                    }
                }),
            )
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .when(self.results.find_bar_open, |el| el.child(self.render_find_bar(cx)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .on_scroll(cx.listener(|this, ev: &ScrollEvent, window, cx| {
                        let dy: f32 = ev.delta.pixel_delta(window.line_height()).y.into();
                        let cur_max_y: f32 = this.results.scroll.max_offset().y.into();
                        let cur_off_y: f32 = this.results.scroll.offset().y.into();
                        if dy > 0.5 && cur_max_y > 1.0 {
                            if this.results.autoscroll {
                                this.results.autoscroll = false;
                                cx.notify();
                            }
                        } else if dy < -0.5 && !this.results.autoscroll {
                            let projected_off_y = (cur_off_y + dy).clamp(-cur_max_y, 0.0);
                            if cur_max_y <= 1.0 || (cur_max_y + projected_off_y) <= 16.0 {
                                this.results.autoscroll = true;
                                this.results.scroll.scroll_to_bottom();
                                cx.notify();
                            }
                        }
                    }))
                    .child({
                        let show_welcome_brand = self.results.markdown_formatted
                            && self.turns.is_empty()
                            && !self.llm.busy
                            && self.llm.streaming_content.is_empty()
                            && self.llm.streaming_thinking.is_empty();
                        let show_empty_setup = show_welcome_brand && self.llm.models.is_empty();
                        let results_fg = cx.theme().foreground;
                        let results_muted = cx.theme().muted_foreground;
                        let results_panel = cx.theme().secondary;
                        let results_border = cx.theme().border;
                        div()
                            .id("results-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.results.scroll)
                            .p_4()
                            .when(show_welcome_brand, |el| {
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .mb_2()
                                        .child(img(self.brand_logo.clone()).w(px(28.)).h(px(28.)))
                                        .child(
                                            div()
                                                .text_2xl()
                                                .font_bold()
                                                .text_color(results_fg)
                                                .child("jinr.ai"),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .text_color(results_fg.opacity(0.62))
                                                .child(env!("JINRAI_BUILD_VERSION")),
                                        ),
                                )
                            })
                            .when(show_empty_setup, |el| {
                                el.child(
                                    div()
                                        .id("jinrai-empty-setup-card")
                                        .test_support()
                                        .mb_3()
                                        .p_3()
                                        .max_w(px(640.))
                                        .rounded_md()
                                        .bg(results_panel.opacity(0.75))
                                        .border_1()
                                        .border_color(results_border)
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(results_fg)
                                                .child("Welcome to Jinr.ai — Connect an AI model to start"),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap_1()
                                                .text_base()
                                                .text_color(results_muted)
                                                .child("1. Local / LAN (no key): Start Ollama, LM Studio, or llama-server and click Check Local Models (or Scan LAN in Providers).")
                                                .child(sc_hint("2. Cloud APIs (opt-in): Toggle Global Online ON (top-left), open Configure Providers (Alt+A), pick OpenAI / Anthropic / Gemini / OpenRouter, paste your key, and click Test."))
                                                .child(sc_hint("3. Optional add-ons: ComfyUI workflows (Alt+G → Import…), Workspaces (Alt+W or /new), and offline Dictionary & Reverse Lookup (Alt+L).")),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .items_center()
                                                .gap_2()
                                                .pt_0p5()
                                                .child(
                                                    Button::new("welcome-open-providers-btn")
                                                        .primary()
                                                        .large().h(px(28.)).px_2()
                                                        .icon(Icon::new(IconName::PlugZap))
                                                        .label("Configure Providers")
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            this.open_providers_modal(
                                                                ProvidersModalTab::Llm,
                                                                Some(window),
                                                                cx,
                                                            );
                                                        })),
                                                )
                                                .child(
                                                    Button::new("welcome-refresh-local-btn")
                                                        .outline()
                                                        .large().h(px(28.)).px_2()
                                                        .icon(Icon::new(IconName::RefreshCw))
                                                        .label("Check Local Models")
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.refresh_models(cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new("welcome-get-ollama-btn")
                                                        .outline()
                                                        .large().h(px(28.)).px_2()
                                                        .icon(Icon::new(IconName::ExternalLink))
                                                        .label("Install Ollama")
                                                        .on_click(cx.listener(|_, _, _, _| {
                                                            open_external_target(
                                                                "https://ollama.com/download",
                                                            );
                                                        })),
                                                )
                                                .child(
                                                    Button::new("welcome-open-guides-btn")
                                                        .outline()
                                                        .large().h(px(28.)).px_2()
                                                        .icon(Icon::new(IconName::BookOpen))
                                                        .label("Setup Guide (F1)")
                                                        .tooltip("Open interactive First-Time Setup & Workflow Guides (F1)")
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            this.overlays.help_guide_journey = GuideJourney::Core;
                                                            this.overlays.help_modal = Some(HelpModalKind::Guides);
                                                            this.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
                                                            this.overlays.help_search_input.update(cx, |inp, cx| {
                                                                inp.set_value("", window, cx);
                                                                inp.focus(window, cx);
                                                            });
                                                            cx.notify();
                                                        })),
                                                ),
                                        ),
                                )
                            })
                            .child(results_view)
                    })
                    .child(Scrollbar::vertical(&self.results.scroll))
                    .child(
                        div()
                            .absolute()
                            .size_0()
                            .child(gpui_kit::canvas(
                                |_, _, _| (),
                                move |_, _, _, _| {
                                    let off_y: f32 = scroll_for_track.offset().y.into();
                                    let max_y: f32 = scroll_for_track.max_offset().y.into();
                                    metrics_for_track.set((off_y, max_y));
                                },
                            )),
                    )
                    .when(show_scroll_to_bottom, |el| {
                        el.child(
                            div()
                                .absolute()
                                .right(px(18.))
                                .bottom(px(12.))
                                .child(
                                    Button::new("scroll-to-bottom-btn")
                                        .primary()
                                        .small()
                                        .icon(Icon::new(IconName::ArrowDownToLine))
                                        .tooltip(sc_hint("Jump to most recent entry & resume autoscroll (Ctrl+Shift+↓)"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.jump_results_to_bottom(cx);
                                        })),
                                ),
                        )
                    })
                    .when_some(self.results.turn_actions_popover.clone(), |el, turn_id| {
                        let Some(turn) = self.turns.iter().find(|t| t.id == turn_id).cloned() else {
                            return el;
                        };
                        let is_mood = self.turn_is_mood_strip(&turn_id);
                        let is_visual_diverge = self.turn_is_visual_diverge(&turn_id);
                        let mood_frames = if is_mood {
                            extract_mood_frames(&turn.content)
                        } else {
                            Vec::new()
                        };
                        let diverge_cards = if !is_mood {
                            extract_diverge_cards(&turn.content)
                        } else {
                            Vec::new()
                        };
                        if mood_frames.is_empty() && diverge_cards.is_empty() {
                            return el;
                        }
                        let pop_bg = cx.theme().popover;
                        let pop_border = cx.theme().border;
                        let pop_fg = cx.theme().foreground;
                        let pop_muted = cx.theme().muted_foreground;
                        let pop_accent = cx.theme().primary;
                        let pop_panel = cx.theme().secondary;
                        let has_ws = self.workspace.dir.is_some();
                        let diff_on = self.comfy.diffusion_enabled;
                        let title = if !mood_frames.is_empty() {
                            format!("{} Mood Frames", mood_frames.len())
                        } else {
                            format!("{} Diverge Angles", diverge_cards.len())
                        };
                        let tid_close = turn_id.clone();

                        el.child(
                            div()
                                .id("jinrai-turn-actions-popover")
                                .test_support()
                                .occlude()
                                .absolute()
                                .right(px(18.))
                                .bottom(if show_scroll_to_bottom { px(52.) } else { px(14.) })
                                .w(self.select_menu_width(420.))
                                .max_w(gpui_kit::relative(0.92))
                                .max_h(gpui_kit::relative(0.75))
                                .flex()
                                .flex_col()
                                .rounded_lg()
                                .bg(pop_bg)
                                .border_1()
                                .border_color(pop_border)
                                .shadow_lg()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                                .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
                                .on_scroll(|_, _, cx| cx.stop_propagation())
                                .child(
                                    div()
                                        .px_2p5()
                                        .py_1p5()
                                        .border_b_1()
                                        .border_color(pop_border)
                                        .bg(pop_panel)
                                        .rounded_t_lg()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    Icon::new(IconName::Info)
                                                        .small()
                                                        .text_color(pop_accent),
                                                )
                                                .child(
                                                    div()
                                                        .text_base()
                                                        .font_semibold()
                                                        .text_color(pop_fg)
                                                        .child(title),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1()
                                                .when(!mood_frames.is_empty() && diff_on, |hdr| {
                                                    let tid_all = tid_close.clone();
                                                    hdr.child(
                                                        Button::new("turn-act-mood-render-all")
                                                            .outline()
                                                            .xsmall()
                                                            .icon(Icon::new(IconName::Paintbrush))
                                                            .tooltip("Render all frames in ComfyUI")
                                                            .on_click(cx.listener(
                                                                move |this, _, window, cx| {
                                                                    this.results.turn_actions_popover = None;
                                                                    this.handle_markdown_link_click(
                                                                        &format!("jinrai://mood-render-all/{tid_all}"),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                },
                                                            )),
                                                    )
                                                })
                                                .child(
                                                    Button::new("turn-act-close")
                                                        .outline()
                                                        .xsmall()
                                                        .icon(Icon::new(IconName::X))
                                                        .tooltip("Close actions (Esc)")
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.results.turn_actions_popover = None;
                                                            cx.notify();
                                                        })),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("turn-actions-list")
                                        .flex_1()
                                        .min_h_0()
                                        .overflow_y_scroll()
                                        .p_2()
                                        .flex()
                                        .flex_col()
                                        .gap_1p5()
                                        .children(mood_frames.into_iter().map(|f| {
                                            let tid = turn_id.clone();
                                            let tid_r = turn_id.clone();
                                            let tid_b = turn_id.clone();
                                            let fi = f.index;
                                            div()
                                                .px_2()
                                                .py_1()
                                                .rounded_md()
                                                .border_1()
                                                .border_color(pop_border)
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_base()
                                                        .text_color(pop_fg)
                                                        .truncate()
                                                        .child(format!("Frame {} — {}", f.index, f.title)),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .flex()
                                                        .items_center()
                                                        .gap_1()
                                                        .child(
                                                            Button::new(SharedString::from(format!("turn-mood-yank-{fi}")))
                                                                .outline()
                                                                .xsmall()
                                                                .icon(Icon::new(IconName::Hand))
                                                                .tooltip("Yank frame prompt into Prompt")
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    this.results.turn_actions_popover = None;
                                                                    this.handle_markdown_link_click(
                                                                        &format!("jinrai://mood-pull/{tid}/{fi}"),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                })),
                                                        )
                                                        .when(diff_on, |btns| {
                                                            btns.child(
                                                                Button::new(SharedString::from(format!("turn-mood-draw-{fi}")))
                                                                    .outline()
                                                                    .xsmall()
                                                                    .icon(Icon::new(IconName::Paintbrush))
                                                                    .tooltip("Render this frame in ComfyUI")
                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                        this.results.turn_actions_popover = None;
                                                                        this.handle_markdown_link_click(
                                                                            &format!("jinrai://mood-render/{tid_r}/{fi}"),
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    })),
                                                            )
                                                        })
                                                        .when(has_ws, |btns| {
                                                            btns.child(
                                                                Button::new(SharedString::from(format!("turn-mood-board-{fi}")))
                                                                    .outline()
                                                                    .xsmall()
                                                                    .icon(Icon::new(IconName::Grid2x2Plus))
                                                                    .tooltip("Send frame to Moodboard")
                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                        this.results.turn_actions_popover = None;
                                                                        this.handle_markdown_link_click(
                                                                            &format!("jinrai://mood-board/{tid_b}/{fi}"),
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    })),
                                                            )
                                                        }),
                                                )
                                        }))
                                        .children(diverge_cards.into_iter().map(|c| {
                                            let tid = turn_id.clone();
                                            let tid_br = turn_id.clone();
                                            let tid_d = turn_id.clone();
                                            let tid_b = turn_id.clone();
                                            let ci = c.index;
                                            div()
                                                .px_2()
                                                .py_1()
                                                .rounded_md()
                                                .border_1()
                                                .border_color(pop_border)
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_base()
                                                        .text_color(pop_fg)
                                                        .truncate()
                                                        .child(format!("{}. {}", c.index, c.heading)),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .flex()
                                                        .items_center()
                                                        .gap_1()
                                                        .child(
                                                            Button::new(SharedString::from(format!("turn-div-yank-{ci}")))
                                                                .outline()
                                                                .xsmall()
                                                                .icon(Icon::new(IconName::Hand))
                                                                .tooltip("Yank this angle into Prompt")
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    this.results.turn_actions_popover = None;
                                                                    this.handle_markdown_link_click(
                                                                        &format!("jinrai://diverge-pull/{tid}/{ci}"),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                })),
                                                        )
                                                        .child(
                                                            Button::new(SharedString::from(format!("turn-div-branch-{ci}")))
                                                                .outline()
                                                                .xsmall()
                                                                .icon(Icon::new(IconName::GitBranch))
                                                                .tooltip("Fork new session from this angle")
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    this.results.turn_actions_popover = None;
                                                                    this.handle_markdown_link_click(
                                                                        &format!("jinrai://diverge-branch/{tid_br}/{ci}"),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                })),
                                                        )
                                                        .when(is_visual_diverge && diff_on, |btns| {
                                                            btns.child(
                                                                Button::new(SharedString::from(format!("turn-div-draw-{ci}")))
                                                                    .outline()
                                                                    .xsmall()
                                                                    .icon(Icon::new(IconName::Paintbrush))
                                                                    .tooltip("Draw this visual angle in ComfyUI")
                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                        this.results.turn_actions_popover = None;
                                                                        this.handle_markdown_link_click(
                                                                            &format!("jinrai://diverge-draw/{tid_d}/{ci}"),
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    })),
                                                            )
                                                        })
                                                        .when(has_ws, |btns| {
                                                            btns.child(
                                                                Button::new(SharedString::from(format!("turn-div-board-{ci}")))
                                                                    .outline()
                                                                    .xsmall()
                                                                    .icon(Icon::new(IconName::Grid2x2Plus))
                                                                    .tooltip("Send angle to Moodboard")
                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                        this.results.turn_actions_popover = None;
                                                                        this.handle_markdown_link_click(
                                                                            &format!("jinrai://diverge-board/{tid_b}/{ci}"),
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    })),
                                                            )
                                                        }),
                                                )
                                        })),
                                )
                                .child(
                                    div()
                                        .px_2p5()
                                        .py_1()
                                        .border_t_1()
                                        .border_color(pop_border)
                                        .text_base()
                                        .text_color(pop_muted)
                                        .child("Esc to close"),
                                ),
                        )
                    }),
            )
    }

    pub(crate) fn render_prompt_resize_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let secondary = cx.theme().secondary;
        let border = cx.theme().border;
        let muted_fg = cx.theme().muted_foreground;
        div()
            .id("prompt-resize-bar")
            .w_full()
            .h(px(8.))
            .bg(secondary)
            .border_t_1()
            .border_color(border)
            .cursor_row_resize()
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    if ev.click_count >= 2 {
                        this.layout.prompt_height = 184.0;
                        this.layout.active_resize = None;
                        this.persist_session_layout();
                        cx.notify();
                        return;
                    }
                    this.layout.active_resize =
                        Some((ResizeKind::Prompt, ev.position, this.layout.prompt_height));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px(36.))
                    .h(px(3.))
                    .rounded_full()
                    .bg(muted_fg.opacity(0.45)),
            )
            .test_support()
    }

    /// Computes the minimum prompt-panel height required so every visible strip
    /// (Vim, Workspace Edit, Edit/Pose/Vision, Active Image, Active Prompt) plus the
    /// prompt editor and footer always stack cleanly without vertical clipping or overlap.
    pub(crate) fn effective_prompt_panel_height(&self) -> f32 {
        let base_h = self.layout.prompt_height;
        let in_ws_or_table =
            self.workspace.editing_file.is_some() || self.doc.active_table_editor.is_some();
        let mut bars_h = 0.0_f32;
        if self.prompt.vim_enabled {
            bars_h += 28.0;
        }
        if self.workspace.editing_file.is_some() {
            bars_h += 32.0;
        }
        if self.layout.collage_mode
            && self.layout.doc_col_open
            && !self.workspace.pinned_context.is_empty()
        {
            bars_h += 32.0;
        }
        if !in_ws_or_table && self.comfy.editing_source_image.is_some() {
            bars_h += 34.0;
        }
        if !in_ws_or_table && !self.comfy.posing_source_images.is_empty() {
            bars_h += 34.0;
        }
        if !in_ws_or_table && !self.prompt.vision_images.is_empty() {
            bars_h += 34.0;
        }
        if !in_ws_or_table
            && self.comfy.active_image.is_some()
            && self.comfy.editing_source_image.is_none()
            && self.comfy.posing_source_images.is_empty()
        {
            bars_h += 34.0;
        }
        if self.comfy.diffusion_enabled
            && !in_ws_or_table
            && (self.comfy.active_prompt.is_some() || self.comfy.active_negative.is_some())
        {
            bars_h += 34.0;
        }
        if !self.results.pending_llm_actions.is_empty() {
            bars_h += 40.0;
        }
        let min_needed = 144.0 + bars_h;
        base_h.max(min_needed)
    }

    pub(crate) fn render_prompt_panel_body(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let secondary = cx.theme().secondary;
        let border = cx.theme().border;
        let muted_fg = cx.theme().muted_foreground;
        let busy = self.llm.busy;
        let prompt_is_max = self.layout.maximized_pane == Some(MaximizedPane::Prompt);
        let prompt_h = if prompt_is_max {
            let body_h: f32 = self.layout.workspace_body_bounds.get().size.height.into();
            if body_h > 120.0 {
                body_h
            } else {
                self.effective_prompt_panel_height().max(480.0)
            }
        } else {
            self.effective_prompt_panel_height()
        };
        let vim_bar_h = if self.prompt.vim_enabled { 28.0 } else { 0.0 };
        let ws_edit_bar_h = if self.workspace.editing_file.is_some() {
            32.0
        } else {
            0.0
        };
        let pin_bar_h = if self.layout.collage_mode
            && self.layout.doc_col_open
            && !self.workspace.pinned_context.is_empty()
        {
            32.0
        } else {
            0.0
        };
        let show_edit_image_bar = self.comfy.editing_source_image.is_some()
            && self.workspace.editing_file.is_none()
            && self.doc.active_table_editor.is_none();
        let edit_image_bar_h = if show_edit_image_bar { 34.0 } else { 0.0 };
        let show_pose_image_bar = !self.comfy.posing_source_images.is_empty()
            && self.workspace.editing_file.is_none()
            && self.doc.active_table_editor.is_none();
        let pose_image_bar_h = if show_pose_image_bar { 34.0 } else { 0.0 };
        let show_vision_bar = !self.prompt.vision_images.is_empty()
            && self.workspace.editing_file.is_none()
            && self.doc.active_table_editor.is_none();
        let vision_bar_h = if show_vision_bar { 34.0 } else { 0.0 };
        let show_active_image_bar = self.comfy.active_image.is_some()
            && self.workspace.editing_file.is_none()
            && self.doc.active_table_editor.is_none()
            && self.comfy.editing_source_image.is_none()
            && self.comfy.posing_source_images.is_empty();
        let active_image_bar_h = if show_active_image_bar { 34.0 } else { 0.0 };
        let show_active_prompt_bar = self.comfy.diffusion_enabled
            && self.workspace.editing_file.is_none()
            && self.doc.active_table_editor.is_none()
            && (self.comfy.active_prompt.is_some() || self.comfy.active_negative.is_some());
        let active_prompt_bar_h = if show_active_prompt_bar { 34.0 } else { 0.0 };
        let editor_h = (prompt_h
            - 86.0
            - vim_bar_h
            - ws_edit_bar_h
            - pin_bar_h
            - edit_image_bar_h
            - pose_image_bar_h
            - vision_bar_h
            - active_image_bar_h
            - active_prompt_bar_h)
            .max(56.0);
        let drop_primary = cx.theme().primary;
        let prompt_panel = div()
            .id("jinrai-prompt-drop-zone")
            .test_support()
            .size_full()
            .px_3()
            .py_2()
            .gap_1p5()
            .drag_over::<ExternalPaths>(move |style, _, _, _| {
                style
                    .border_2()
                    .border_color(drop_primary)
                    .bg(drop_primary.opacity(0.08))
            })
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.handle_external_drop_on_prompt(paths.paths(), window, cx);
            }))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| {
                this.layout.active_pane = ActivePane::Prompt;
            }))
            .flex()
            .flex_col()
            .bg(secondary)
            .when_some(self.workspace.editing_file.clone(), |el, rel| {
                let primary = cx.theme().primary;
                let title_bar = cx.theme().title_bar;
                el.child(
                    div()
                        .id("jinrai-ws-edit-bar")
                        .flex_shrink_0()
                        .w_full()
                        .min_h(px(26.))
                        .px_2()
                        .py_0p5()
                        .rounded_sm()
                        .bg(title_bar)
                        .border_1()
                        .border_color(primary)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            Button::new("ws-edit-open-ext")
                                .ghost()
                                .large().h(px(28.)).px_2()
                                .icon(Icon::new(IconName::ExternalLink))
                                .label(if let Some(ref snip) = self.workspace.editing_snippet {
                                    let lbl = snip.display_label(self.doc.active_table.as_ref());
                                    format!("Editing snippet: {rel} :: {lbl}")
                                } else {
                                    format!("Editing {rel}")
                                })
                                .tooltip("Open file in default OS editor")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_active_ws_doc_external(cx);
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("ws-edit-save-btn")
                                        .outline()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::Save))
                                        .label("Save")
                                        .tooltip("Save to disk without exiting (:w)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.save_ws_file_from_prompt(
                                                false, false, window, cx,
                                            );
                                        })),
                                )
                                .when_some(self.latest_stashed_draft_rel(), |row, stashed_rel| {
                                    let back_rel = stashed_rel.clone();
                                    row.child(
                                        Button::new("ws-edit-stash-return-btn")
                                            .outline()
                                            .large().h(px(28.)).px_2()
                                            .label(format!("← {stashed_rel} ●"))
                                            .tooltip(compact_tooltip(format!(
                                                "Stash current edits & return to draft:\n{stashed_rel}"
                                            )))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.restore_stashed_draft(&back_rel, window, cx);
                                            })),
                                    )
                                })
                                .child(
                                    Button::new("ws-edit-discuss-btn")
                                        .outline()
                                        .large().h(px(28.)).px_2()
                                        .label("Commit & Ask…")
                                        .tooltip("Commit to disk & focus Prompt\nwith this reference ready to ask")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.save_ws_file_from_prompt(true, true, window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("ws-edit-cancel-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::X))
                                        .tooltip(sc_hint("Discard unsaved edits & exit (Ctrl+L / :q!)"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.cancel_edit_ws_file(window, cx);
                                        })),
                                ),
                        )
                        .test_support(),
                )
                .when_some(self.workspace.edit_commit_error.clone(), |el, err_msg| {
                    let is_snippet = self.workspace.editing_snippet.is_some();
                    let danger = cx.theme().danger;
                    el.child(
                        div()
                            .id("jinrai-edit-commit-error")
                            .test_support()
                            .flex_shrink_0()
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .bg(danger.opacity(0.12))
                            .border_1()
                            .border_color(danger.opacity(0.55))
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(danger)
                                            .child(format!("Couldn't apply edit cleanly: {err_msg}")),
                                    )
                                    .child(
                                        Button::new("ws-edit-err-dismiss-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::X))
                                            .tooltip("Dismiss error banner")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.workspace.edit_commit_error = None;
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Button::new("ws-edit-err-ai-fix-btn")
                                            .primary()
                                            .large()
                                            .h(px(26.))
                                            .px_2()
                                            .icon(Icon::new(IconName::Wand))
                                            .label("Smart Fix")
                                            .tooltip("Send your draft and this syntax error to propose a clean diff")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.ask_ai_to_fix_ws_snippet_edit(window, cx);
                                            })),
                                    )
                                    .when(is_snippet, |row| {
                                        row.child(
                                            Button::new("ws-edit-err-full-file-btn")
                                                .outline()
                                                .large()
                                                .h(px(26.))
                                                .px_2()
                                                .icon(Icon::new(IconName::FilePen))
                                                .label("Open Full File")
                                                .tooltip("Open Full File / Table Editor\nEdit with full surrounding context")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.promote_ws_snippet_edit_to_full_file(
                                                        window, cx,
                                                    );
                                                })),
                                        )
                                    })
                                    .child(
                                        Button::new("ws-edit-err-revert-btn")
                                            .outline()
                                            .large()
                                            .h(px(26.))
                                            .px_2()
                                            .icon(Icon::new(IconName::RotateCcw))
                                            .label("Revert Snippet")
                                            .tooltip("Restore the original snippet text so you can try again")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.revert_ws_snippet_edit_in_prompt(window, cx);
                                            })),
                                    ),
                            ),
                    )
                })
            })
            .child({
                let table_editor_open = self.doc.active_table_editor.is_some();
                let mk_expand_btn = |cx: &mut Context<Self>| {
                    let btn = Button::new("prompt-expand-btn")
                        .outline()
                        .xsmall()
                        .icon(Icon::new(if prompt_is_max {
                            IconName::Minimize2
                        } else {
                            IconName::Maximize2
                        }))
                        .tooltip(if prompt_is_max {
                            format!(
                                "Restore split layout ({})",
                                if cfg!(target_os = "macos") { "⌘⌥F" } else { "Alt+F" }
                            )
                        } else {
                            format!(
                                "Expand Prompt to full workspace ({})",
                                if cfg!(target_os = "macos") { "⌘⌥F" } else { "Alt+F" }
                            )
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_maximize_pane(MaximizedPane::Prompt, window, cx);
                        }));
                    if prompt_is_max { btn.primary() } else { btn }
                };

                let left_col = div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                div()
                    .flex_shrink_0()
                    .min_h(px(26.))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_x_2()
                    .gap_y_1()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_x_3()
                            .gap_y_1()
                            .child({
                                let caps = self.active_provider_capabilities();
                                let show_effort = caps.supports_thinking && self.llm.thinking_enabled;
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(self.render_toggle_switch(
                                        "toggle-thinking",
                                        IconName::Lightbulb,
                                        "Thinking",
                                        self.llm.thinking_enabled && caps.supports_thinking,
                                        !caps.supports_thinking,
                                        if caps.supports_thinking {
                                            "Enable/disable model thinking traces (Ctrl+Shift+T)"
                                        } else {
                                            "Selected model does not expose thinking traces"
                                        },
                                        |this, _, _, cx| this.toggle_thinking(cx),
                                        cx,
                                    ))
                                    .when(show_effort, |el| {
                                        let eff_w = self.picker_trigger_width(
                                            PickerKind::ReasoningEffort,
                                            74.0,
                                            116.0,
                                        );
                                        el.child(div().w(px(eff_w)).flex_shrink_0().child(
                                            self.render_picker_trigger(
                                                PickerKind::ReasoningEffort,
                                                "reasoning-effort-select",
                                                "Auto ✦",
                                                false,
                                                cx,
                                            ),
                                        ))
                                    })
                            })
                            .child(self.render_toggle_switch(
                                "toggle-diffusion",
                                IconName::Paintbrush,
                                "Diffusion",
                                self.comfy.diffusion_enabled,
                                false,
                                "Enable private LAN ComfyUI diffusion (Ctrl+Shift+G)",
                                |this, _, _, cx| this.toggle_diffusion(cx),
                                cx,
                            ))
                            .child(self.render_toggle_switch(
                                "toggle-online",
                                IconName::Compass,
                                "Search",
                                self.llm.online_enabled,
                                false,
                                "Per-session web & photo search (/search-web, /search-picture) — independent of Global Online (Ctrl+Shift+W)",
                                |this, _, _, cx| this.toggle_online(cx),
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when_some(self.prompt.editing_turn.as_ref(), |el, (_, _, num)| {
                                let primary = cx.theme().primary;
                                el.child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(primary)
                                        .child(format!("Editing Entry #{num}")),
                                )
                            })
                            .child(
                                div().w(px(176.)).child(self.render_picker_trigger(
                                    PickerKind::Session,
                                    "session-select",
                                    "Session (Alt+S)…",
                                    false,
                                    cx,
                                )),
                            )
                            .when(table_editor_open, |el| el.child(mk_expand_btn(cx))),
                    ),
            )
            .when(show_edit_image_bar, |el| {
                let primary = cx.theme().primary;
                let title_bar = cx.theme().title_bar;
                let fg = cx.theme().foreground;
                let edit_imgs = self.all_staged_edit_images();
                let count = edit_imgs.len();
                let chips: Vec<_> = edit_imgs
                    .iter()
                    .enumerate()
                    .map(|(idx, img_path)| {
                        let fname = img_path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("image")
                            .to_string();
                        let open_tip = format!(
                            "Edit <image{}>: {fname}\n{}\nClick to inspect in Kōbō • One-shot for next edit",
                            idx + 1,
                            display_tilde_path(img_path)
                        );
                        let p_thumb = img_path.clone();
                        let p_open = img_path.clone();
                        div()
                            .id(SharedString::from(format!("edit-source-chip-{idx}")))
                            .test_support()
                            .flex_shrink_0()
                            .pl_1()
                            .pr_0p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(secondary.opacity(0.8))
                            .border_1()
                            .border_color(primary.opacity(0.45))
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .id(SharedString::from(format!("edit-source-open-{idx}")))
                                    .cursor_pointer()
                                    .max_w(if count == 1 { px(240.) } else { px(146.) })
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .tooltip(move |window, cx| {
                                        build_tooltip(&open_tip, window, cx)
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            this.open_image_lightbox(p_open.clone(), window, cx);
                                            cx.stop_propagation();
                                        }),
                                    )
                                    .when(count > 1, |row| {
                                        row.child(
                                            div()
                                                .px_1()
                                                .rounded_sm()
                                                .bg(primary.opacity(0.18))
                                                .text_base()
                                                .font_semibold()
                                                .text_color(primary)
                                                .child(format!("{}", idx + 1)),
                                        )
                                    })
                                    .child(
                                        img(p_thumb)
                                            .id(if idx == 0 {
                                                SharedString::from("edit-image-thumb")
                                            } else {
                                                SharedString::from(format!("edit-image-thumb-{idx}"))
                                            })
                                            .size(px(20.))
                                            .flex_shrink_0()
                                            .rounded_sm()
                                            .object_fit(gpui_kit::gpui::ObjectFit::Cover)
                                            .test_support(),
                                    )
                                    .child(
                                        div()
                                            .id(if idx == 0 {
                                                SharedString::from("edit-image-filename")
                                            } else {
                                                SharedString::from(format!("edit-image-filename-{idx}"))
                                            })
                                            .test_support()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_base()
                                            .text_color(fg)
                                            .child(fname),
                                    ),
                            )
                            .when(count > 1, |row| {
                                row.child(
                                    Button::new(SharedString::from(format!(
                                        "edit-source-remove-{idx}"
                                    )))
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip(format!("Remove <image{}> from Edit", idx + 1))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.remove_edit_source_image(idx, Some(window), cx);
                                    })),
                                )
                            })
                    })
                    .collect();
                el.child(
                    div()
                        .id("jinrai-edit-image-bar")
                        .test_support()
                        .flex_shrink_0()
                        .w_full()
                        .min_h(px(32.))
                        .px_2p5()
                        .py_1()
                        .rounded_sm()
                        .bg(title_bar)
                        .border_1()
                        .border_color(primary)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_x_2()
                        .gap_y_1()
                        .child(
                            div()
                                .id("jinrai-edit-image-label")
                                .flex_1()
                                .min_w(px(120.))
                                .overflow_hidden()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .id("edit-image-heading-wrap")
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .tooltip(|window, cx| {
                                            build_tooltip(
                                                "Image Edit (1–4 refs): reference extra images as <image1>–<image4> • One-shot",
                                                window,
                                                cx,
                                            )
                                        })
                                        .child(
                                            div()
                                                .id("edit-image-heading-icon")
                                                .test_support()
                                                .flex_shrink_0()
                                                .flex()
                                                .items_center()
                                                .child(
                                                    Icon::new(IconName::Pencil)
                                                        .small()
                                                        .text_color(primary),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(primary)
                                                .child(if count > 1 {
                                                    format!("Editing ({count}/4):")
                                                } else {
                                                    "Editing:".to_string()
                                                }),
                                        ),
                                )
                                .children(chips)
                                .when(count < 4, |row| {
                                    let gal_trigger = self.render_picker_trigger(
                                        PickerKind::EditGalleryRef,
                                        "chat-edit-gallery-ref-select",
                                        "Gallery…",
                                        false,
                                        cx,
                                    );
                                    row.child(div().w(px(96.)).flex_shrink_0().child(gal_trigger))
                                        .child(
                                            Button::new("edit-source-add-btn")
                                                .outline()
                                                .xsmall()
                                                .icon(Icon::new(IconName::FolderOpen))
                                                .tooltip("Add external Edit reference image from disk (up to 4: <image1>–<image4>)")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.prompt_add_edit_reference_images(window, cx);
                                                })),
                                        )
                                }),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1()
                                .child({
                                    let edit_wf_w = self.picker_trigger_width(
                                        PickerKind::PromptEditWorkflow,
                                        180.0,
                                        300.0,
                                    );
                                    div()
                                        .id("edit-image-wf-chip-wrap")
                                        .w(px(edit_wf_w))
                                        .flex_shrink_0()
                                        .child(self.render_picker_trigger(
                                            PickerKind::PromptEditWorkflow,
                                            "edit-image-wf-select",
                                            "✦ Default",
                                            false,
                                            cx,
                                        ))
                                })
                                .child({
                                    let edit_res_w = self.picker_trigger_width(
                                        PickerKind::PromptEditRes,
                                        104.0,
                                        168.0,
                                    );
                                    div()
                                        .id("edit-image-res-chip-wrap")
                                        .w(px(edit_res_w))
                                        .flex_shrink_0()
                                        .child(self.render_picker_trigger(
                                            PickerKind::PromptEditRes,
                                            "edit-image-res-select",
                                            AUTO_SYMBOL,
                                            false,
                                            cx,
                                        ))
                                })
                                .child(
                                    Button::new("edit-flip-to-vision-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Eye))
                                        .tooltip("Switch to Vision LLM chat")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.flip_comfy_edit_to_vision(window, cx);
                                        })),
                                )
                                .child(
                                    div().ml_2p5().flex_shrink_0().child(
                                        Button::new("edit-image-clear-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::X))
                                            .tooltip("Dismiss Image Edit source (Esc)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.clear_edit_image_source(Some(window), cx);
                                            })),
                                    ),
                                ),
                        ),
                )
            })
            .when(show_pose_image_bar, |el| {
                let primary = cx.theme().primary;
                let title_bar = cx.theme().title_bar;
                let fg = cx.theme().foreground;
                let count = self.comfy.posing_source_images.len();
                let chips: Vec<_> = self
                    .comfy
                    .posing_source_images
                    .iter()
                    .enumerate()
                    .map(|(idx, img_path)| {
                        let fname = img_path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("image")
                            .to_string();
                        let open_tip = format!(
                            "Pose subject #{}: {fname}\n{}\nClick to inspect in Lightbox • One-shot for next pose",
                            idx + 1,
                            display_tilde_path(img_path)
                        );
                        let p_thumb = img_path.clone();
                        let p_open = img_path.clone();
                        div()
                            .id(SharedString::from(format!("pose-source-chip-{idx}")))
                            .test_support()
                            .flex_shrink_0()
                            .pl_1()
                            .pr_0p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(secondary.opacity(0.8))
                            .border_1()
                            .border_color(primary.opacity(0.45))
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .id(SharedString::from(format!("pose-source-open-{idx}")))
                                    .cursor_pointer()
                                    .max_w(if count == 1 { px(220.) } else { px(136.) })
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .tooltip(move |window, cx| {
                                        build_tooltip(&open_tip, window, cx)
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            this.open_image_lightbox(p_open.clone(), window, cx);
                                            cx.stop_propagation();
                                        }),
                                    )
                                    .child(
                                        img(p_thumb)
                                            .size(px(20.))
                                            .flex_shrink_0()
                                            .rounded_sm()
                                            .object_fit(gpui_kit::gpui::ObjectFit::Cover),
                                    )
                                    .child(
                                        div()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_base()
                                            .text_color(fg)
                                            .child(fname),
                                    ),
                            )
                            .child(
                                Button::new(SharedString::from(format!(
                                    "pose-source-remove-{idx}"
                                )))
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::X))
                                .tooltip("Remove Pose reference image")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.remove_pose_source_image(idx, cx);
                                })),
                            )
                    })
                    .collect();
                el.child(
                    div()
                        .id("jinrai-pose-image-bar")
                        .test_support()
                        .flex_shrink_0()
                        .w_full()
                        .min_h(px(32.))
                        .px_2p5()
                        .py_1()
                        .rounded_sm()
                        .bg(title_bar)
                        .border_1()
                        .border_color(primary)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_x_2()
                        .gap_y_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .id("pose-bar-label")
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .tooltip(|window, cx| {
                                            build_tooltip(
                                                "Pose mode: write SUBJECT in ALL CAPS where the reference belongs (replaced with {SUBJECT}, or auto-prepended if omitted)",
                                                window,
                                                cx,
                                            )
                                        })
                                        .child(
                                            div()
                                                .id("pose-image-heading-icon")
                                                .test_support()
                                                .flex_shrink_0()
                                                .flex()
                                                .items_center()
                                                .child(
                                                    pose_icon()
                                                        .small()
                                                        .text_color(primary),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(primary)
                                                .child("Pose:"),
                                        ),
                                )
                                .children(chips)
                                .when(count < 4, |row| {
                                    let gal_trigger = self.render_picker_trigger(
                                        PickerKind::PoseGalleryRef,
                                        "chat-pose-gallery-ref-select",
                                        "Gallery…",
                                        false,
                                        cx,
                                    );
                                    row.child(div().w(px(96.)).flex_shrink_0().child(gal_trigger))
                                        .child(
                                            Button::new("pose-source-add-btn")
                                                .outline()
                                                .xsmall()
                                                .icon(Icon::new(IconName::FolderOpen))
                                                .tooltip("Add external Pose reference image from disk (up to 4)")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.prompt_add_pose_reference_images(window, cx);
                                                })),
                                        )
                                }),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1()
                                .child({
                                    let pose_wf_w = self.picker_trigger_width(
                                        PickerKind::PromptPoseWorkflow,
                                        180.0,
                                        300.0,
                                    );
                                    div()
                                        .id("pose-image-wf-chip-wrap")
                                        .w(px(pose_wf_w))
                                        .flex_shrink_0()
                                        .child(self.render_picker_trigger(
                                            PickerKind::PromptPoseWorkflow,
                                            "pose-image-wf-select",
                                            "✦ Default",
                                            false,
                                            cx,
                                        ))
                                })
                                .child({
                                    let pose_ar_w = self.picker_trigger_width(
                                        PickerKind::PromptPoseAspect,
                                        88.0,
                                        160.0,
                                    );
                                    div()
                                        .id("pose-image-ar-chip-wrap")
                                        .w(px(pose_ar_w))
                                        .flex_shrink_0()
                                        .child(self.render_picker_trigger(
                                            PickerKind::PromptPoseAspect,
                                            "pose-image-ar-select",
                                            AUTO_SYMBOL,
                                            false,
                                            cx,
                                        ))
                                })
                                .child(
                                    Button::new("pose-flip-to-vision-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Eye))
                                        .tooltip("Switch Pose image(s) to Vision LLM chat")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.flip_comfy_pose_to_vision(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("pose-flip-to-edit-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Pencil))
                                        .tooltip("Switch primary subject to ComfyUI Image Edit")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.flip_comfy_pose_to_edit(window, cx);
                                        })),
                                )
                                .child(
                                    div().ml_2p5().flex_shrink_0().child(
                                        Button::new("pose-image-clear-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::X))
                                            .tooltip("Dismiss Image Pose subject(s) (Esc)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.clear_pose_source_images(Some(window), cx);
                                            })),
                                    ),
                                ),
                        ),
                )
            })
            .when(show_vision_bar, |el| {
                let primary = cx.theme().primary;
                let warning = cx.theme().warning;
                let title_bar = cx.theme().title_bar;
                let fg = cx.theme().foreground;
                let caps = self.active_provider_capabilities();
                let vision_ready = caps.supports_vision;
                let status_tip = if vision_ready {
                    format!(
                        "Vision ready ({})\nImages auto-downscaled to {}px max edge; last {} vision turns kept in history.",
                        self.llm.selected_model,
                        VISION_MAX_EDGE_PX,
                        VISION_HISTORY_IMAGE_TURNS,
                    )
                } else {
                    format!(
                        "Active model `{}` does not report Vision support.\nSwitch to a vision-capable model before sending, or send anyway if your server supports it.",
                        self.llm.selected_model
                    )
                };
                let count = self.prompt.vision_images.len();
                let can_flip_edit = count == 1 && self.comfy.diffusion_enabled;
                let chips: Vec<_> = self
                    .prompt
                    .vision_images
                    .iter()
                    .enumerate()
                    .map(|(idx, img_path)| {
                        let fname = img_path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("image")
                            .to_string();
                        let open_tip = format!(
                            "Vision image #{}: {fname}\n{}\nClick to inspect in Lightbox",
                            idx + 1,
                            display_tilde_path(img_path)
                        );
                        let p_thumb = img_path.clone();
                        let p_open = img_path.clone();
                        div()
                            .id(SharedString::from(format!("vision-attach-chip-{idx}")))
                            .test_support()
                            .flex_shrink_0()
                            .pl_1()
                            .pr_0p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(secondary.opacity(0.8))
                            .border_1()
                            .border_color(if vision_ready {
                                primary.opacity(0.45)
                            } else {
                                warning.opacity(0.55)
                            })
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .id(SharedString::from(format!("vision-attach-open-{idx}")))
                                    .cursor_pointer()
                                    .max_w(px(150.))
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .tooltip(move |window, cx| {
                                        build_tooltip(&open_tip, window, cx)
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            this.open_image_lightbox(p_open.clone(), window, cx);
                                            cx.stop_propagation();
                                        }),
                                    )
                                    .child(
                                        img(p_thumb)
                                            .size(px(20.))
                                            .flex_shrink_0()
                                            .rounded_sm()
                                            .object_fit(gpui_kit::gpui::ObjectFit::Cover),
                                    )
                                    .child(
                                        div()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_base()
                                            .text_color(fg)
                                            .child(fname),
                                    ),
                            )
                            .child(
                                Button::new(SharedString::from(format!(
                                    "vision-attach-remove-{idx}"
                                )))
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::X))
                                .tooltip("Remove attached image")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.remove_vision_image(idx, cx);
                                })),
                            )
                    })
                    .collect();
                el.child(
                    div()
                        .id("jinrai-vision-attach-bar")
                        .test_support()
                        .flex_shrink_0()
                        .w_full()
                        .min_h(px(32.))
                        .px_2p5()
                        .py_1()
                        .rounded_sm()
                        .bg(title_bar)
                        .border_1()
                        .border_color(if vision_ready { primary } else { warning })
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_x_2()
                        .gap_y_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .id("jinrai-vision-status-badge")
                                        .test_support()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .tooltip(move |window, cx| {
                                            build_tooltip(&status_tip, window, cx)
                                        })
                                        .child(
                                            div()
                                                .id("vision-heading-icon")
                                                .test_support()
                                                .flex_shrink_0()
                                                .flex()
                                                .items_center()
                                                .child(
                                                    Icon::new(if vision_ready {
                                                        IconName::Eye
                                                    } else {
                                                        IconName::Info
                                                    })
                                                    .small()
                                                    .text_color(if vision_ready {
                                                        primary
                                                    } else {
                                                        warning
                                                    }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(if vision_ready {
                                                    primary
                                                } else {
                                                    warning
                                                })
                                                .child(if vision_ready {
                                                    format!("Vision ({count}/{VISION_MAX_ATTACHMENTS_PER_TURN}):")
                                                } else {
                                                    "No Vision:".to_string()
                                                }),
                                        ),
                                )
                                .children(chips)
                                .when(count < VISION_MAX_ATTACHMENTS_PER_TURN, |row| {
                                    let gal_trigger = self.render_picker_trigger(
                                        PickerKind::VisionGalleryRef,
                                        "chat-vision-gallery-ref-select",
                                        "Gallery…",
                                        false,
                                        cx,
                                    );
                                    row.child(div().w(px(96.)).flex_shrink_0().child(gal_trigger))
                                        .child(
                                            Button::new("chat-vision-add-ext-btn")
                                                .outline()
                                                .xsmall()
                                                .icon(Icon::new(IconName::FolderOpen))
                                                .tooltip("Attach external image from disk for Vision chat")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.prompt_attach_vision_images(window, cx);
                                                })),
                                        )
                                }),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("vision-action-describe-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::FileText))
                                        .tooltip("Describe attached image(s) (/describe)\nUses any typed prompt text as optional focus")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.run_vision_quick_action(
                                                VisionActionKind::Describe,
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("vision-action-critique-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::ShieldCheck))
                                        .tooltip("Critique attached image(s) for flaws & fixes (/critique)\nUses any typed prompt text as optional focus")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.run_vision_quick_action(
                                                VisionActionKind::Critique,
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("vision-action-reverse-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Wand))
                                        .tooltip("Reverse-engineer image prompt (/reverse-prompt)\nAuto-syncs result to Active Directive")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.run_vision_quick_action(
                                                VisionActionKind::ReversePrompt,
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .when(count >= 2, |row| {
                                    row.child(
                                        Button::new("vision-action-compare-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Columns2))
                                            .tooltip("Compare attached images side-by-side (/compare)\nUses any typed prompt text as optional focus")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.run_vision_quick_action(
                                                    VisionActionKind::Compare,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                })
                                .when(can_flip_edit, |row| {
                                    row.child(
                                        Button::new("vision-flip-to-edit-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Pencil))
                                            .tooltip("Switch to ComfyUI Image Edit")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.flip_vision_image_to_comfy_edit(0, window, cx);
                                            })),
                                    )
                                })
                                .when(self.comfy.diffusion_enabled, |row| {
                                    row.child(
                                        Button::new("vision-flip-to-pose-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(pose_icon())
                                            .tooltip("Switch to Kōbō Image Pose ({SUBJECT})")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.flip_vision_images_to_comfy_pose(window, cx);
                                            })),
                                    )
                                })
                                .when(can_flip_edit, |row| {
                                    let vision_first = self.prompt.vision_images.first().cloned();
                                    let up_tip = self
                                        .active_comfy_upscale_workflow_stem()
                                        .map(|w| format!("Upscale attached image ({w})"))
                                        .unwrap_or_else(|| "Upscale attached image".to_string());
                                    let v_inpaint = vision_first.clone();
                                    let v_up = vision_first;
                                    row.child(
                                        Button::new("vision-flip-to-inpaint-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Brush))
                                            .tooltip("Inpaint attached image in Kōbō Mask Brush")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                if let Some(ref p) = v_inpaint {
                                                    this.clear_vision_images(cx);
                                                    this.open_kobo_studio(
                                                        p.clone(),
                                                        KoboTool::Mask,
                                                        None,
                                                        None,
                                                        None,
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new("vision-action-upscale-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Scaling))
                                            .tooltip(up_tip)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(ref p) = v_up {
                                                    this.upscale_image_in_comfy(
                                                        p.clone(),
                                                        None,
                                                        None,
                                                        cx,
                                                    );
                                                }
                                            })),
                                    )
                                })
                                .child(
                                    div().ml_2p5().flex_shrink_0().child(
                                        Button::new("vision-attach-clear-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::X))
                                            .tooltip(if count > 1 {
                                                "Clear all attached Vision images"
                                            } else {
                                                "Clear attached Vision image"
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.clear_vision_images(cx);
                                            })),
                                    ),
                                ),
                        ),
                )
            })
            .when(show_active_image_bar, |el| {
                let Some(active_img_path) = self.comfy.active_image.clone() else {
                    return el;
                };
                let primary = cx.theme().primary;
                let title_bar = cx.theme().title_bar;
                let fg = cx.theme().foreground;
                let img_fname = active_img_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image")
                    .to_string();
                let img_tip = format!(
                    "Active Image: {img_fname}\n{}\nClick to open Lightbox • /edit-image • /pose-image • /upscale-image",
                    display_tilde_path(&active_img_path)
                );
                let path_thumb = active_img_path.clone();
                let path_open = active_img_path.clone();
                let path_vision = active_img_path.clone();
                let path_edit = active_img_path.clone();
                let path_pose = active_img_path.clone();
                let path_inpaint = active_img_path.clone();
                let path_cutout = active_img_path.clone();
                let path_up = active_img_path.clone();
                let cut_tip = self
                    .active_comfy_cutout_workflow_stem()
                    .map(|w| format!("Cutout Active Image to transparent PNG ({w})"))
                    .unwrap_or_else(|| "Cutout Active Image (transparent PNG)".to_string());
                let up_tip = self
                    .active_comfy_upscale_workflow_stem()
                    .map(|w| format!("Upscale Active Image ({w})"))
                    .unwrap_or_else(|| "Upscale Active Image".to_string());
                el.child(
                    div()
                        .id("jinrai-active-image-chip")
                        .test_support()
                        .flex_shrink_0()
                        .w_full()
                        .min_h(px(32.))
                        .px_2p5()
                        .py_1()
                        .rounded_sm()
                        .bg(title_bar)
                        .border_1()
                        .border_color(primary.opacity(0.45))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .id("active-image-open-btn")
                                .test_support()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .tooltip(move |window, cx| build_tooltip(&img_tip, window, cx))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_image_lightbox(path_open.clone(), window, cx);
                                }))
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .id("active-image-heading-icon")
                                                .test_support()
                                                .flex_shrink_0()
                                                .flex()
                                                .items_center()
                                                .child(
                                                    Icon::new(IconName::Image)
                                                        .small()
                                                        .text_color(primary),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(primary)
                                                .child("Active Image:"),
                                        ),
                                )
                                .child(
                                    img(path_thumb)
                                        .id("active-image-thumb")
                                        .size(px(20.))
                                        .flex_shrink_0()
                                        .rounded_sm()
                                        .object_fit(gpui_kit::gpui::ObjectFit::Cover)
                                        .test_support(),
                                )
                                .child(
                                    div()
                                        .id("active-image-filename")
                                        .test_support()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_base()
                                        .text_color(fg)
                                        .child(img_fname),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("active-image-vision-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Eye))
                                        .tooltip("Attach Active Image for Vision chat")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.attach_vision_images(
                                                &[path_vision.clone()],
                                                Some(window),
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("active-image-edit-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Pencil))
                                        .tooltip("Edit Active Image (arm chained Image Edit mode)")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.start_edit_image_from_path(
                                                path_edit.clone(),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("active-image-pose-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(pose_icon())
                                        .tooltip("Pose Active Image in ComfyUI ({SUBJECT})")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.start_pose_images_from_paths(
                                                std::slice::from_ref(&path_pose),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("active-image-inpaint-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Brush))
                                        .tooltip("Inpaint Active Image in Kōbō Mask Brush")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.open_kobo_studio(
                                                path_inpaint.clone(),
                                                KoboTool::Mask,
                                                None,
                                                None,
                                                None,
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("active-image-cutout-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Scissors))
                                        .tooltip(cut_tip)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.cutout_image_in_comfy(
                                                path_cutout.clone(),
                                                None,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("active-image-upscale-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Scaling))
                                        .tooltip(up_tip)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.upscale_image_in_comfy(
                                                path_up.clone(),
                                                None,
                                                None,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    div().ml_2p5().flex_shrink_0().child(
                                        Button::new("active-image-clear-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::X))
                                            .tooltip("Clear Active Image")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.set_active_comfy_image(None, cx);
                                                this.status_text = SharedString::from(
                                                    "Cleared Active Image",
                                                );
                                                cx.notify();
                                            })),
                                    ),
                                ),
                        ),
                )
            })
            .when(show_active_prompt_bar, |el| {
                let primary = cx.theme().primary;
                let title_bar = cx.theme().title_bar;
                let fg = cx.theme().foreground;
                let (eff_neg, neg_src) = self.effective_negative_prompt_display();
                let neg_supported = self.active_comfy_workflow_summary().is_none()
                    || self.active_workflow_supports_negative();
                let has_session_neg = self.comfy.active_negative.is_some();
                let active_text = self.comfy.active_prompt.as_deref().unwrap_or("");
                let src_badge = if self.comfy.active_prompt.is_some() {
                    match self.comfy.active_prompt_source {
                        ActivePromptSource::Llm => "Active Directive:".to_string(),
                        ActivePromptSource::User => "Active Directive (edited):".to_string(),
                    }
                } else {
                    "Active Directive:".to_string()
                };
                let preview = if active_text.is_empty() {
                    sc_hint("No active directive yet — type & pin, or run Alt+Enter / /draw-image")
                } else {
                    let one_line: String = active_text
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    let chars: Vec<char> = one_line.chars().collect();
                    if chars.len() > 86 {
                        format!("{}…", chars[..85].iter().collect::<String>())
                    } else {
                        one_line
                    }
                };
                let bar_tip = {
                    let mut parts: Vec<String> = Vec::new();
                    if active_text.is_empty() {
                        parts.push("No Active Directive set yet.".to_string());
                    } else {
                        parts.push(format!(
                            "Active Directive ({}):\n{}",
                            self.comfy.active_prompt_source.badge_label(),
                            wrap_tooltip_text(active_text, TOOLTIP_MAX_COLS, 4)
                        ));
                    }
                    if let Some(ref neg) = eff_neg {
                        parts.push(format!(
                            "Negative ({neg_src}):\n{}",
                            wrap_tooltip_text(neg, TOOLTIP_MAX_COLS, 2)
                        ));
                    } else if !neg_supported {
                        parts.push("Negative: workflow has no negative input".to_string());
                    }
                    parts.join("\n\n")
                };
                let neg_tip = if !neg_supported {
                    "Workflow has no negative input — click to inspect".to_string()
                } else if let Some(ref neg) = eff_neg {
                    format!(
                        "Session Negative ({neg_src}):\n{}",
                        wrap_tooltip_text(neg, TOOLTIP_MAX_COLS, 3)
                    )
                } else {
                    sc_hint("Set session negative override (Alt+Shift+N)\nInherits workflow baseline when unset")
                };
                let has_active_prompt = self.comfy.active_prompt.is_some();
                let neg_btn = {
                    let b = Button::new("active-prompt-neg-btn")
                        .xsmall()
                        .icon(Icon::new(IconName::CircleMinus))
                        .tooltip(neg_tip)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_negative_prompt_popover(
                                NegativePromptScope::Session,
                                window,
                                cx,
                            );
                        }));
                    if has_session_neg {
                        b.primary()
                    } else {
                        b.outline()
                    }
                };
                el.child(
                    div()
                        .id("jinrai-active-prompt-bar")
                        .test_support()
                        .flex_shrink_0()
                        .w_full()
                        .min_h(px(32.))
                        .px_2p5()
                        .py_1()
                        .rounded_sm()
                        .bg(title_bar)
                        .border_1()
                        .border_color(if has_active_prompt {
                            primary.opacity(0.45)
                        } else {
                            border
                        })
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .id("jinrai-active-prompt-preview")
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .tooltip(move |window, cx| {
                                    build_tooltip(&bar_tip, window, cx)
                                })
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .id("active-prompt-heading-icon")
                                                .test_support()
                                                .flex_shrink_0()
                                                .flex()
                                                .items_center()
                                                .child(
                                                    Icon::new(IconName::Compass)
                                                        .small()
                                                        .text_color(if has_active_prompt {
                                                            primary
                                                        } else {
                                                            muted_fg
                                                        }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(if has_active_prompt {
                                                    primary
                                                } else {
                                                    muted_fg
                                                })
                                                .child(src_badge),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_base()
                                        .text_color(if has_active_prompt { fg } else { muted_fg })
                                        .child(preview),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("active-prompt-yank-btn")
                                        .outline()
                                        .xsmall()
                                        .disabled(!has_active_prompt)
                                        .icon(Icon::new(IconName::Hand))
                                        .tooltip("Yank Active Directive into Prompt editor")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.yank_active_comfy_prompt_to_editor(window, cx);
                                        })),
                                )
                                .child(div().opacity(if neg_supported { 1.0 } else { 0.5 }).child(neg_btn))
                                .child(
                                    div().ml_2p5().flex_shrink_0().child(
                                        Button::new("active-prompt-clear-btn")
                                            .outline()
                                            .xsmall()
                                            .disabled(!has_active_prompt)
                                            .icon(Icon::new(IconName::X))
                                            .tooltip("Clear Active Directive (start a fresh subject)")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.set_active_comfy_prompt(
                                                    None,
                                                    ActivePromptSource::User,
                                                    cx,
                                                );
                                                this.status_text = SharedString::from(
                                                    "Cleared Active Directive",
                                                );
                                                cx.notify();
                                            })),
                                    ),
                                ),
                        ),
                )
            })
            .when(self.prompt.triage_open, |el| {
                el.child(self.render_triage_walk_bar(cx))
            })
            .when(self.prompt.preflight_open, |el| {
                el.child(self.render_preflight_strip(cx))
            })
            .when(!self.results.pending_llm_actions.is_empty(), |el| {
                el.child(self.render_llm_actions_bar(cx))
            })
            .child(if table_editor_open {
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_prompt_table_editor(editor_h, cx))
                    .into_any_element()
            } else {
                {
                        let show_vim_block = self.prompt.vim_enabled && self.prompt.vim.mode == VimMode::Normal;
                        let primary = cx.theme().primary;
                        let prompt_for_block = self.prompt.input.clone();
                        let font_sz = self.config.ui.prompt_font_size.clamp(10.0, 28.0);

                        let is_armed = self.prompt.armed_action.is_some();
                        div()
                            .id("jinrai-prompt-wrap")
                            .test_support()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h(px(56.))
                            .w_full()
                            .when(is_armed, |d| {
                                d.rounded_md()
                                    .border_1()
                                    .border_color(primary.opacity(0.45))
                            })
                            .when(is_armed, |el| {
                                el.child(self.render_prompt_armed_function_header(cx))
                            })
                            .child(
                                div()
                                    .id("jinrai-prompt-editor-box")
                                    .relative()
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                                        let ks = &ev.keystroke;
                                        if this.handle_lexicon_prompt_keydown(ev, window, cx) {
                                            return;
                                        }
                                        if ks.key == "tab"
                                            && ks.modifiers.shift
                                            && !ks.modifiers.control
                                            && !ks.modifiers.alt
                                            && !ks.modifiers.platform
                                            && this.prompt.armed_action.is_some()
                                            && this.focus_armed_action_row(Some(0), window, cx)
                                        {
                                            cx.stop_propagation();
                                            return;
                                        }
                                        let is_plain_slash = !ks.modifiers.control
                                            && !ks.modifiers.alt
                                            && !ks.modifiers.platform
                                            && (ks.key == "/"
                                                || ks.key_char.as_deref() == Some("/"));
                                        if is_plain_slash
                                            && this.is_prompt_command_trigger_boundary(cx)
                                        {
                                            this.open_command_palette_with_slash(true, window, cx);
                                            cx.stop_propagation();
                                            return;
                                        }
                                        let is_completion_chord = crate::keybindings::keystroke_matches_action(
                                            "open_predictive",
                                            ks,
                                            &this.config.keybindings,
                                        );
                                        if is_completion_chord {
                                            this.open_floating_completions(window, cx);
                                            cx.stop_propagation();
                                            return;
                                        }
                                        if this.handle_predictive_keydown(ev, window, cx) {
                                            return;
                                        }
                                        this.handle_prompt_vim_keydown(ev, window, cx);
                                    }))
                                    .on_mouse_up(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            if this.prompt.vim_enabled {
                                                cx.notify();
                                            }
                                        }),
                                    )
                                    .on_prepaint({
                                        let bounds_cell = self.prompt.editor_bounds.clone();
                                        move |b, _, _| bounds_cell.set(b)
                                    })
                                    .child({
                                let prompt_for_menu = self.prompt.input.clone();
                                let grammar_for_menu = self.prompt.grammar_issues_shared.clone();
                                let grammar_on = self.prompt.grammar_enabled
                                    || !self.prompt.grammar_issues.is_empty();
                                let grammar_mode_lbl = self.prompt.grammar_mode.label();
                                let has_ws_for_menu = self.workspace.dir.is_some();
                                Editor::new(&self.prompt.input)
                                    .aria_label("Prompt input")
                                    .gutter_style(
                                        GutterStyle::default()
                                            .with_line_number_color(muted_fg.opacity(0.42))
                                            .with_active_line_number_color(cx.theme().foreground)
                                            .with_gap(px(10.)),
                                    )
                                    .context_menu(move |menu, _, cx| {
                                        let ed = prompt_for_menu.read(cx);
                                        let target_offset =
                                            ed.context_menu_offset().unwrap_or_else(|| ed.cursor());
                                        let mis = ed.context_menu_misspelling(cx);
                                        let mut menu = spelling_context_menu(menu, mis.as_ref());
                                        if let Some(ref m) = mis {
                                            if has_ws_for_menu {
                                                menu = menu.menu(
                                                    format!("Add “{}” to Project Dict", m.word),
                                                    Box::new(LearnWordProjectAtCursor),
                                                );
                                            }
                                            menu = menu
                                                .menu(
                                                    format!("Ignore “{}” for Session", m.word),
                                                    Box::new(IgnoreWordSessionAtCursor),
                                                )
                                                .separator();
                                        }
                                        if grammar_on
                                            && let Ok(issues) = grammar_for_menu.lock()
                                            && let Some(issue) = issues.iter().find(|i| {
                                                target_offset >= i.byte_range.start
                                                    && target_offset <= i.byte_range.end
                                            })
                                        {
                                            for (si, sg) in
                                                issue.suggestions.iter().take(3).enumerate()
                                            {
                                                let act: Box<dyn gpui_kit::Action> = match si {
                                                    0 => Box::new(ApplyGrammarFix0),
                                                    1 => Box::new(ApplyGrammarFix1),
                                                    _ => Box::new(ApplyGrammarFix2),
                                                };
                                                menu = menu.menu(
                                                    format!("Grammar: {}", sg.label),
                                                    act,
                                                );
                                            }
                                            if issue.rule_name == RULE_WORD_ECHO {
                                                menu = menu.menu(
                                                    sc_hint("Echo: Synonyms in Lexicon (Alt+L)"),
                                                    Box::new(OpenLexicon),
                                                );
                                            }
                                            menu = menu
                                                .menu(
                                                    format!("Mute rule `{}`", issue.rule_name),
                                                    Box::new(IgnoreGrammarRuleAtCursor),
                                                )
                                                .menu(
                                                    format!(
                                                        "Grammar mode: {grammar_mode_lbl} (cycle)"
                                                    ),
                                                    Box::new(CycleGrammarMode),
                                                )
                                                .separator();
                                        }
                                        menu.menu(
                                            sc_hint("Define & Synonyms (Alt+L)"),
                                            Box::new(OpenLexicon),
                                        )
                                        .separator()
                                        .menu("Cut", Box::new(InputCut))
                                        .menu("Copy", Box::new(InputCopy))
                                        .menu("Paste", Box::new(InputPaste))
                                        .separator()
                                        .menu("Select All", Box::new(InputSelectAll))
                                    })
                                    .h_full()
                            })
                            .when_some(
                                (!show_vim_block
                                    && self.workspace.editing_file.is_none()
                                    && self.prompt.slash_matches.is_empty()
                                    && !self.prompt.predictive_popup_open
                                    && !self.prompt.history_popup_open
                                    && self.prompt_at_end_unselected(cx))
                                    .then(|| {
                                        self.prompt.ghost_suggestion
                                            .as_ref()
                                            .map(|g| {
                                                g.ghost_suffix
                                                    .lines()
                                                    .next()
                                                    .unwrap_or("")
                                                    .to_string()
                                            })
                                            .filter(|s| !s.is_empty())
                                    })
                                    .flatten(),
                                |el, ghost_txt| {
                                    let prompt_for_ghost = self.prompt.input.clone();
                                    let ghost_color = muted_fg.opacity(0.55);
                                    let mono_family = cx.theme().mono_font_family.clone();
                                    let mono_size = cx.theme().mono_font_size;
                                    el.child(
                                        div()
                                            .id("jinrai-ghost-overlay")
                                            .absolute()
                                            .inset_0()
                                            .child(
                                                gpui_kit::canvas(
                                                    |_, _, _| (),
                                                    move |bounds, _, window, cx| {
                                                        let ed = prompt_for_ghost.read(cx);
                                                        if !ed.focus_handle(cx).is_focused(window)
                                                            || ed.cursor() < ed.value().len()
                                                            || !ed.selected_range().is_empty()
                                                        {
                                                            return;
                                                        }
                                                        let geom = ed
                                                            .prepaint_caret_geometry()
                                                            .map(|g| {
                                                                (g.cursor_bounds(), g.line_height())
                                                            })
                                                            .or_else(|| ed.cursor_layout());
                                                        if let Some((cb, line_h)) = geom {
                                                            // Paint directly on `cb.origin.y` (the exact wrapped
                                                            // visual sub-line!) — fixes upstream gpui-base painting
                                                            // inline completions at logical `cursor_row_y` above wraps.
                                                            let text = SharedString::from(ghost_txt.clone());
                                                            let run = gpui_kit::TextRun {
                                                                len: text.len(),
                                                                font: gpui_kit::font(mono_family.clone()),
                                                                color: ghost_color,
                                                                background_color: None,
                                                                underline: None,
                                                                strikethrough: None,
                                                            };
                                                            let shaped = window.text_system().shape_line(
                                                                text,
                                                                mono_size,
                                                                &[run],
                                                                None,
                                                            );
                                                            let origin = point(
                                                                cb.origin.x + px(1.),
                                                                cb.origin.y,
                                                            );
                                                            let mask_w =
                                                                (bounds.size.width - px(8.)).max(px(0.));
                                                            let mask_bounds = gpui_kit::Bounds::new(
                                                                bounds.origin,
                                                                size(mask_w, bounds.size.height),
                                                            );
                                                            window.with_content_mask(
                                                                Some(gpui_kit::ContentMask {
                                                                    bounds: mask_bounds,
                                                                }),
                                                                |window| {
                                                                    let _ = shaped.paint(
                                                                        origin,
                                                                        line_h,
                                                                        gpui_kit::TextAlign::Left,
                                                                        None,
                                                                        window,
                                                                        cx,
                                                                    );
                                                                },
                                                            );
                                                        }
                                                    },
                                                )
                                                .size_full(),
                                            )
                                            .test_support(),
                                    )
                                },
                            )
                            .when(show_vim_block, |el| {
                                el.child(
                                    div()
                                        .id("jinrai-vim-block-cursor")
                                        .absolute()
                                        .inset_0()
                                        .child(
                                            gpui_kit::canvas(
                                                |_, _, _| (),
                                                move |_, _, window, cx| {
                                                    let ed = prompt_for_block.read(cx);
                                                    let geom = ed
                                                        .prepaint_caret_geometry()
                                                        .map(|g| {
                                                            (g.cursor_bounds(), g.line_height())
                                                        })
                                                        .or_else(|| ed.cursor_layout());
                                                    if let Some((cb, line_h)) = geom {
                                                        let bw =
                                                            px((font_sz * 0.62).clamp(8.0, 14.0));
                                                        let bh = cb
                                                            .size
                                                            .height
                                                            .max(line_h * 0.88);
                                                        let rect = gpui_kit::Bounds::new(
                                                            cb.origin,
                                                            size(bw, bh),
                                                        );
                                                        window.paint_quad(gpui_kit::fill(
                                                            rect,
                                                            primary.opacity(0.58),
                                                        ));
                                                        window.paint_quad(gpui_kit::outline(
                                                            rect,
                                                            primary,
                                                            gpui_kit::BorderStyle::Solid,
                                                        ));
                                                    }
                                                },
                                            )
                                            .size_full(),
                                        )
                                        .test_support(),
                                )
                            })
                            )
                            .test_support()
                            .into_any_element()
                }
            })
            .when(self.prompt.vim_enabled && !table_editor_open, |el| {
                let primary = cx.theme().primary;
                let title_bar = cx.theme().title_bar;
                let is_cmd = self.prompt.vim.mode == VimMode::Command;
                let left_text = {
                    let pending = self.prompt.vim.pending_display();
                    if pending.is_empty() {
                        format!("-- {} --", self.prompt.vim.mode.label())
                    } else {
                        format!("-- {} --   {pending}", self.prompt.vim.mode.label())
                    }
                };
                el.child(
                    div()
                        .id("jinrai-vim-bar")
                        .flex_shrink_0()
                        .w_full()
                        .h(px(24.))
                        .px_2()
                        .gap_1p5()
                        .rounded_sm()
                        .bg(title_bar)
                        .border_1()
                        .border_color(if is_cmd { primary } else { border })
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(if is_cmd {
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_base()
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .font_bold()
                                        .text_color(primary)
                                        .child(":"),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.prompt.vim_cmd_input)
                                            .id("vim-cmd-input")
                                            .aria_label("Vim Ex command")
                                            .text_base(),
                                    ),
                                )
                                .into_any_element()
                        } else {
                            div()
                                .text_base()
                                .font_family(cx.theme().mono_font_family.clone())
                                .font_semibold()
                                .text_color(primary)
                                .child(left_text)
                                .into_any_element()
                        })
                        .when(is_cmd, |bar| {
                            let hint_txt = if self.prompt.vim_cmd_tab_matches.len() > 1 {
                                let total = self.prompt.vim_cmd_tab_matches.len();
                                let cur_n = self.prompt.vim_cmd_tab_idx + 1;
                                let preview = self
                                    .prompt
                                    .vim_cmd_tab_matches
                                    .iter()
                                    .take(3)
                                    .cloned()
                                    .collect::<Vec<_>>()
                                    .join(" · ");
                                let more = if total > 3 { " …" } else { "" };
                                format!("{cur_n}/{total}: {preview}{more}  •  Tab • Enter • Esc")
                            } else {
                                "Tab • Enter • Esc".to_string()
                            };
                            bar.child(
                                div()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .child(hint_txt),
                            )
                        })
                        .test_support(),
                )
            });

                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap_1p5()
                    .child(left_col)
                    .when(!table_editor_open, |row| {
                        row.child(
                            div()
                                .flex_shrink_0()
                                .h_full()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .w_full()
                                        .min_h(px(26.))
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(mk_expand_btn(cx)),
                                )
                                .child(
                                    div()
                                        .id("jinrai-prompt-rail")
                                        .test_support()
                                        .min_w(px(28.))
                                        .flex_1()
                                        .min_h_0()
                                        .flex()
                                        .flex_col()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_1()
                            .child({
                                let vim_key = if cfg!(target_os = "macos") {
                                    "⌃⇧V"
                                } else {
                                    "Alt+Shift+V"
                                };
                                let btn = Button::new("rail-vim-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Terminal))
                                    .tooltip(format!(
                                        "Prompt Vim mode ({vim_key} • /vim)\nEsc=Normal • i=Insert • ?=Help"
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_vim_mode(window, cx);
                                    }));
                                if self.prompt.vim_enabled {
                                    btn.primary()
                                } else {
                                    btn
                                }
                            })
                            .child({
                                let spell_key = if cfg!(target_os = "macos") {
                                    "⌘⌥⇧S"
                                } else {
                                    "Alt+Shift+S"
                                };
                                let btn = Button::new("rail-spell-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::SpellCheck))
                                    .tooltip(format!(
                                        "Live offline spellcheck ({spell_key} • /spell)\nRight-click for fixes"
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_spellcheck(cx);
                                    }));
                                if self.prompt.spell_enabled {
                                    btn.primary()
                                } else {
                                    btn
                                }
                            })
                            .child({
                                let (g_key, m_key) = if cfg!(target_os = "macos") {
                                    ("⌘⌥⇧G", "⌘⌥⇧M")
                                } else {
                                    ("Alt+Shift+G", "Alt+Shift+M")
                                };
                                let g_tip = if self.prompt.grammar_enabled {
                                    format!(
                                        "Grammar ON ({} • {})\n{g_key} toggle • {m_key} cycle mode",
                                        self.prompt.grammar_mode.label(),
                                        self.prompt.grammar_dialect.label()
                                    )
                                } else {
                                    format!(
                                        "Quiet local Grammar check (OFF • {})\n{g_key} toggle • {m_key} cycle mode",
                                        self.prompt.grammar_mode.label()
                                    )
                                };
                                let btn = Button::new("rail-grammar-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Feather))
                                    .tooltip(g_tip)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_grammar(cx);
                                    }));
                                if self.prompt.grammar_enabled {
                                    btn.primary()
                                } else {
                                    btn
                                }
                            })
                            .child({
                                let ac_tip = if self.prompt.autocorrect_enabled {
                                    "Safe Auto-Correct ON\nFixes typos on Space • Backspace undoes"
                                } else {
                                    "Safe Auto-Correct (OFF)\nFixes typos on Space • Backspace undoes"
                                };
                                let btn = Button::new("rail-autocorrect-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Replace))
                                    .tooltip(ac_tip)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_autocorrect(cx);
                                        this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                                    }));
                                if self.prompt.autocorrect_enabled {
                                    btn.primary()
                                } else {
                                    btn
                                }
                            })
                            .child({
                                let btn = Button::new("rail-history-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Clock))
                                    .tooltip(sc_hint("Reverse prompt history search — active session (Ctrl+R)"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_history_search(window, cx);
                                    }));
                                if self.prompt.history_popup_open {
                                    btn.primary()
                                } else {
                                    btn
                                }
                            })
                            .child({
                                let paste_key = if cfg!(target_os = "macos") {
                                    "⌘V"
                                } else {
                                    "Ctrl+V"
                                };
                                let count = self.prompt.vision_images.len();
                                let tip = if count > 0 {
                                    format!(
                                        "Attach image(s) for Vision chat ({count}/{VISION_MAX_ATTACHMENTS_PER_TURN} attached)\nOr paste ({paste_key}) / drag & drop"
                                    )
                                } else {
                                    format!(
                                        "Attach image(s) for Vision chat (up to {VISION_MAX_ATTACHMENTS_PER_TURN})\nOr paste ({paste_key}) / drag & drop"
                                    )
                                };
                                let btn = Button::new("rail-attach-image-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Image))
                                    .tooltip(tip)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.prompt_attach_vision_images(window, cx);
                                    }));
                                if count > 0 {
                                    btn.primary()
                                } else {
                                    btn
                                }
                            }),
                                )
                                .when(self.prompt.vim_enabled, |col| {
                                    col.child(
                                        div()
                                            .w_full()
                                            .h(px(24.))
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Button::new("vim-help-btn")
                                                    .outline()
                                                    .xsmall()
                                                    .icon(Icon::new(IconName::CircleQuestionMark))
                                                    .tooltip("Prompt Vim Reference (? in Normal mode or :help)")
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.show_vim_help_doc(window, cx);
                                                    })),
                                            ),
                                    )
                                }),
                        )
                    })
            })
            .child(
                div()
                    .flex_shrink_0()
                    .min_h(px(28.))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_x_2()
                    .gap_y_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when_some(
                                self.comfy.progress
                                    .as_ref()
                                    .map(|p| (p.fraction(), p.elapsed_secs))
                                    .or_else(|| {
                                        self.lexicon.install_progress
                                            .as_ref()
                                            .map(|p| (p.fraction, 0u64))
                                    }),
                                |el, (frac_opt, elapsed_secs)| {
                                    let track_w = 110.0_f32;
                                    let bar_fill = if let Some(frac) = frac_opt {
                                        div()
                                            .id("comfy-progress-fill")
                                            .test_support()
                                            .h_full()
                                            .w(px((track_w * frac).clamp(4.0, track_w)))
                                            .rounded_full()
                                            .bg(cx.theme().primary)
                                    } else {
                                        let phase = (elapsed_secs % 4) as f32;
                                        let seg_w = 34.0_f32;
                                        let offset = (phase / 3.0) * (track_w - seg_w);
                                        div()
                                            .id("comfy-progress-fill")
                                            .test_support()
                                            .h_full()
                                            .w(px(seg_w))
                                            .ml(px(offset))
                                            .rounded_full()
                                            .bg(cx.theme().primary.opacity(0.75))
                                    };
                                    el.child(
                                        div()
                                            .id("comfy-progress-bar")
                                            .test_support()
                                            .w(px(track_w))
                                            .h(px(6.))
                                            .flex_shrink_0()
                                            .rounded_full()
                                            .bg(border.opacity(0.65))
                                            .overflow_hidden()
                                            .child(bar_fill),
                                    )
                                },
                            )
                            .when(!self.comfy.queue.is_empty(), |el| {
                                let qlen = self.comfy.queue.len();
                                let paused = self.comfy.queue_paused;
                                let accent_col = if paused {
                                    cx.theme().warning
                                } else {
                                    cx.theme().primary
                                };
                                let badge_label = if paused {
                                    format!("+{qlen} paused")
                                } else {
                                    format!("+{qlen} queued")
                                };
                                el.child(
                                    div()
                                        .id("comfy-queue-badge")
                                        .test_support()
                                        .flex_shrink_0()
                                        .cursor_pointer()
                                        .px_1p5()
                                        .py(px(1.))
                                        .rounded_sm()
                                        .bg(accent_col.opacity(0.14))
                                        .border_1()
                                        .border_color(accent_col.opacity(0.45))
                                        .text_base()
                                        .font_semibold()
                                        .text_color(accent_col)
                                        .hover(move |s| s.bg(accent_col.opacity(0.24)))
                                        .tooltip(move |window, cx| {
                                            build_tooltip(
                                                format!(
                                                    "{qlen} ComfyUI {} queued\nClick to open Timeline & Queue ({})",
                                                    if qlen == 1 { "render" } else { "renders" },
                                                    if cfg!(target_os = "macos") {
                                                        "⌘⇧B"
                                                    } else {
                                                        "Ctrl+Shift+B"
                                                    }
                                                ),
                                                window,
                                                cx,
                                            )
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, window, cx| {
                                                this.open_timeline_to_queue(Some(window), cx);
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .child(badge_label),
                                )
                            })
                            .child(
                                div()
                                    .id("jinrai-status")
                                    .flex_1()
                                    .min_w_0()
                                    .text_base()
                                    .text_color(
                                        if self.comfy.progress.is_some()
                                            || self.lexicon.install_progress.is_some()
                                        {
                                            cx.theme().foreground
                                        } else {
                                            cx.theme().foreground.opacity(0.88)
                                        },
                                    )
                                    .truncate()
                                    .test_support()
                                    .aria_label(sc_hint(&self.status_text))
                                    .child(sc_hint(&self.status_text)),
                            )
                            .when(
                                self.prompt.grammar_enabled
                                    || self
                                        .prompt
                                        .grammar_issues
                                        .iter()
                                        .any(|i| is_comfy_lint_rule(&i.rule_name)),
                                |row| {
                                    let cnt = self.prompt.grammar_issues.len();
                                    let mode_lbl = if self.prompt.grammar_enabled {
                                        self.prompt.grammar_mode.label()
                                    } else {
                                        "Comfy"
                                    };
                                    let pill_txt = if cnt == 0 {
                                        mode_lbl.to_string()
                                    } else {
                                        format!("{mode_lbl} · {cnt}")
                                    };
                                let pill_color = if cnt > 0 {
                                    cx.theme().warning
                                } else {
                                    cx.theme().muted_foreground
                                };
                                row.child(
                                    div()
                                        .id("prompt-grammar-pill")
                                        .test_support()
                                        .flex_shrink_0()
                                        .cursor_pointer()
                                        .px_1p5()
                                        .py(px(1.))
                                        .rounded_sm()
                                        .border_1()
                                        .border_color(if cnt > 0 {
                                            cx.theme().warning.opacity(0.45)
                                        } else {
                                            border
                                        })
                                        .text_base()
                                        .text_color(pill_color)
                                        .hover(|s| s.border_color(cx.theme().primary))
                                        .tooltip({
                                            let is_prose_g = self.prompt.grammar_enabled;
                                            move |window, cx| {
                                                let tip = if is_prose_g {
                                                    sc_hint("Quiet Grammar active — click or F8 Triage\nRight-click or Alt+Shift+M mode • Alt+Shift+G toggle")
                                                } else {
                                                    sc_hint("ComfyUI Image-Prompt Linter\nClick or press F8 for Triage Walk Bar")
                                                };
                                                build_tooltip(tip, window, cx)
                                            }
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, window, cx| {
                                                this.jump_to_writing_issue(true, window, cx);
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .on_mouse_down(
                                            MouseButton::Right,
                                            cx.listener(|this, _, _, cx| {
                                                this.cycle_grammar_mode(cx);
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .child(pill_txt),
                                )
                            })
                            .child({
                                let mut btn = Button::new("prompt-preflight-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::ShieldCheck))
                                    .tooltip("Pre-Flight Proofread Checklist (/preflight — 0-tk local audit)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if this.prompt.preflight_open {
                                            this.prompt.preflight_open = false;
                                            cx.notify();
                                        } else {
                                            this.run_preflight_check(false, window, cx);
                                        }
                                    }));
                                if self.prompt.preflight_open {
                                    btn = btn.primary();
                                }
                                btn
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1p5()
                            .when(busy || self.comfy.busy || !self.comfy.queue.is_empty(), |el| {
                                let comfy_only = !busy && (self.comfy.busy || !self.comfy.queue.is_empty());
                                let stop_tip = sc_hint(&if comfy_only && !self.comfy.queue.is_empty() {
                                    format!(
                                        "Stop active ComfyUI render & clear {} queued (Ctrl+.)",
                                        self.comfy.queue.len()
                                    )
                                } else if comfy_only {
                                    "Stop active ComfyUI render (Ctrl+.)".to_string()
                                } else {
                                    "Stop LLM generation or ComfyUI render (Ctrl+.)".to_string()
                                });
                                el.child(
                                    Button::new("stop-btn")
                                        .danger()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::Square))
                                        .label("Stop")
                                        .tooltip(stop_tip)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.stop_generation(cx);
                                        })),
                                )
                            })
                            .when(!busy && self.prompt.editing_turn.is_some(), |el| {
                                el.child(
                                    Button::new("cancel-edit-btn")
                                        .outline()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::X))
                                        .label("Cancel")
                                        .tooltip("Cancel entry edit & restore draft (Esc)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.cancel_edit_last_entry(window, cx);
                                        })),
                                )
                            })
                            .when(
                                !busy
                                    && self.workspace.editing_file.is_none()
                                    && self.doc.active_table_editor.is_none()
                                    && self.comfy.diffusion_enabled,
                                |el| {
                                    let tip = if self.comfy.active_prompt.is_some() {
                                        "Replace Active Directive with current Prompt\nUpdates Chat context without rendering"
                                    } else {
                                        "Set Prompt as Active Directive\nUpdates Chat context without rendering"
                                    };
                                    el.child(
                                        Button::new("prompt-set-active-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Compass))
                                            .tooltip(tip)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.sync_prompt_editor_to_active_comfy(cx);
                                            })),
                                    )
                                },
                            )
                            .when(
                                self.workspace.editing_file.is_none()
                                    && self.comfy.diffusion_enabled
                                    && self.comfy.editing_source_image.is_none()
                                    && self.comfy.posing_source_images.is_empty(),
                                |el| {
                                    let alt_comfy = self.prompt.alt_held
                                        && self.doc.active_table_editor.is_none();
                                    let comfy_busy = self.comfy.busy;
                                    let btn = Button::new("direct-comfy-btn")
                                        .xsmall()
                                        .icon(Icon::new(IconName::Paintbrush))
                                        .tooltip(sc_hint(if comfy_busy {
                                            "Queue prompt for ComfyUI (Alt+Enter)\nRuns after current render"
                                        } else {
                                            "Render directly in ComfyUI (Alt+Enter)\nSkips LLM"
                                        }))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.send_direct_comfy_from_prompt(window, cx);
                                        }));
                                    el.child(if alt_comfy {
                                        btn.primary()
                                    } else {
                                        btn.outline()
                                    })
                                },
                            )
                            .when(
                                !busy && self.workspace.editing_file.is_none() && self.llm.online_enabled,
                                |el| {
                                    el.child(
                                        Button::new("direct-search-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Compass))
                                            .tooltip(sc_hint("Direct web search + Smart summary (Ctrl+Shift+Enter)"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.send_direct_search_from_prompt(window, cx);
                                            })),
                                    )
                                },
                            )
                            .when(
                                !busy
                                    && self.workspace.editing_file.is_none()
                                    && self.doc.active_table_editor.is_none()
                                    && self.comfy.editing_source_image.is_none()
                                    && self.comfy.posing_source_images.is_empty(),
                                |el| {
                                    if let Some(ref armed) = self.prompt.armed_action {
                                        let set_vals: Vec<&str> = armed
                                            .params
                                            .iter()
                                            .filter_map(|p| p.value.as_deref())
                                            .collect();
                                        let badge_lbl = if set_vals.is_empty() {
                                            format!("⌘ {}", armed.label)
                                        } else {
                                            format!("⌘ {} ({})", armed.label, set_vals.join(" · "))
                                        };
                                        let tip = format!(
                                            "Primed: {} ({})\nClick or Shift+Tab to edit parameters • Ctrl+Enter runs • Esc cancels",
                                            armed.label, armed.cmd
                                        );
                                        let has_params = !armed.params.is_empty();
                                        return el
                                            .child(
                                                Button::new("jinrai-armed-cmd-badge")
                                                    .primary()
                                                    .large()
                                                    .h(px(28.))
                                                    .px_2()
                                                    .label(badge_lbl)
                                                    .tooltip(tip)
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        if has_params {
                                                            this.focus_armed_action_row(
                                                                Some(0),
                                                                window,
                                                                cx,
                                                            );
                                                        } else {
                                                            this.open_command_palette(window, cx);
                                                        }
                                                    })),
                                            )
                                            .child(
                                                div()
                                                    .text_base()
                                                    .text_color(
                                                        cx.theme().muted_foreground.opacity(0.65),
                                                    )
                                                    .px(px(1.0))
                                                    .child("|"),
                                            );
                                    }
                                    let live_prompt = self.prompt.input.read(cx).value().to_string();
                                    let live_route = self
                                        .route_live_turn(&live_prompt, self.prompt.intent_override);
                                    let forced = self.prompt.intent_override != IntentOverride::Auto;
                                    let alt_comfy = self.prompt.alt_held && self.comfy.diffusion_enabled;
                                    let comfy_busy = self.comfy.busy;
                                    let lbl = if alt_comfy {
                                        if comfy_busy {
                                            "Queue Comfy".to_string()
                                        } else {
                                            "Comfy".to_string()
                                        }
                                    } else {
                                        live_route.pill_label(forced)
                                    };
                                    let pill_tip = if alt_comfy {
                                        if comfy_busy {
                                            "Alt held: press Enter to queue for ComfyUI\nRuns after current render".to_string()
                                        } else {
                                            "Alt held: press Enter to render in ComfyUI\nSkips LLM".to_string()
                                        }
                                    } else {
                                        format!(
                                            "{}\nClick to override: Auto → Chat → Edit → Render → Web",
                                            live_route.trace
                                        )
                                    };
                                    let btn = Button::new("jinrai-intent-pill")
                                        .large().h(px(28.)).px_2()
                                        .label(lbl)
                                        .tooltip(pill_tip)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.prompt.intent_override =
                                                this.prompt.intent_override.cycle_next(
                                                    this.workspace.dir.is_some()
                                                        && this.workspace.active_doc.is_some(),
                                                    this.comfy.diffusion_enabled,
                                                    this.llm.online_enabled,
                                                );
                                            cx.notify();
                                        }));
                                    el.child(if alt_comfy
                                        || forced
                                        || live_route.attach_active_image
                                        || live_route.vision_model_missing
                                        || !live_route.ambiguous_image_candidates.is_empty()
                                        || !matches!(live_route.mode, TurnMode::Chat)
                                    {
                                        btn.primary()
                                    } else {
                                        btn.outline()
                                    })
                                    .child(
                                        div()
                                            .text_base()
                                            .text_color(cx.theme().muted_foreground.opacity(0.65))
                                            .px(px(1.0))
                                            .child("|"),
                                    )
                                },
                            )
                            .child({
                                let live_prompt = self.prompt.input.read(cx).value().to_string();
                                let live_route = self
                                    .route_live_turn(&live_prompt, self.prompt.intent_override);
                                let alt_comfy = self.prompt.alt_held
                                    && self.comfy.diffusion_enabled
                                    && !busy
                                    && self.workspace.editing_file.is_none()
                                    && self.doc.active_table_editor.is_none();
                                let comfy_busy = self.comfy.busy;
                                let is_table_edit = self.doc.active_table_editor.is_some();
                                let is_editing_img = self.comfy.editing_source_image.is_some()
                                    && self.workspace.editing_file.is_none()
                                    && !is_table_edit;
                                let is_posing_img = !self.comfy.posing_source_images.is_empty()
                                    && self.workspace.editing_file.is_none()
                                    && !is_table_edit;
                                let is_rollback =
                                    matches!(live_route.mode, TurnMode::RollbackDirect { .. });
                                let is_zero_llm_rerender = matches!(
                                    live_route.mode,
                                    TurnMode::ComfyRerenderDirect
                                        | TurnMode::ComfyImageUpdateDirect { .. }
                                );
                                let send_tip = if is_table_edit {
                                    sc_hint("Commit table changes to disk & return (Ctrl+Enter)")
                                } else if is_editing_img {
                                    sc_hint(if comfy_busy {
                                        "Queue Image Edit in ComfyUI — skips LLM\nCtrl+Enter or Alt+Enter • Esc exits Edit mode"
                                    } else {
                                        "Run Image Edit in ComfyUI — skips LLM\nCtrl+Enter or Alt+Enter • Esc exits Edit mode"
                                    })
                                } else if is_posing_img {
                                    sc_hint(if comfy_busy {
                                        "Queue Image Pose in ComfyUI (auto-prepends {SUBJECT} if omitted)\nCtrl+Enter or Alt+Enter • Esc exits Pose mode"
                                    } else {
                                        "Run Image Pose in ComfyUI (auto-prepends {SUBJECT} if omitted)\nCtrl+Enter or Alt+Enter • Esc exits Pose mode"
                                    })
                                } else if alt_comfy {
                                    sc_hint(if comfy_busy {
                                        "Queue prompt for ComfyUI (Alt+Enter)\nRuns after current render"
                                    } else {
                                        "Render directly in ComfyUI (Alt+Enter)\nSkips LLM"
                                    })
                                } else if self.workspace.editing_file.is_some() {
                                    sc_hint("Commit file changes to disk & return (Ctrl+Enter)")
                                } else if self.prompt.editing_turn.is_some() {
                                    sc_hint("Update entry in place & re-run (Ctrl+Enter)")
                                } else {
                                    format!("{}\n{}", live_route.trace, sc_hint("Ctrl+Enter to send"))
                                };
                                Button::new("send-btn")
                                    .primary()
                                    .large().h(px(28.)).px_2()
                                    .disabled(busy && !is_editing_img && !is_posing_img)
                                    .icon(if is_table_edit {
                                        Icon::new(IconName::Save)
                                    } else if is_editing_img {
                                        Icon::new(IconName::Pencil)
                                    } else if is_posing_img {
                                        pose_icon()
                                    } else if alt_comfy || is_zero_llm_rerender {
                                        Icon::new(IconName::Paintbrush)
                                    } else if self.workspace.editing_file.is_some() {
                                        Icon::new(IconName::Save)
                                    } else if self.prompt.editing_turn.is_some() {
                                        Icon::new(IconName::Check)
                                    } else if is_rollback {
                                        Icon::new(IconName::RotateCcw)
                                    } else if matches!(live_route.mode, TurnMode::PinImageDirect { .. }) {
                                        Icon::new(IconName::Pin)
                                    } else if matches!(live_route.mode, TurnMode::ComfyPoseLlm { .. }) {
                                        pose_icon()
                                    } else if matches!(live_route.mode, TurnMode::ComfyEditDirect { .. }) {
                                        Icon::new(IconName::Pencil)
                                    } else if matches!(live_route.mode, TurnMode::ComfyUpscaleDirect { .. }) {
                                        Icon::new(IconName::Maximize2)
                                    } else if live_route.attach_active_image
                                        || !live_route.ambiguous_image_candidates.is_empty()
                                        || !self.prompt.vision_images.is_empty()
                                    {
                                        Icon::new(IconName::Eye)
                                    } else if live_route.run_web_search {
                                        Icon::new(IconName::Globe)
                                    } else {
                                        Icon::new(IconName::Send)
                                    })
                                    .label(if is_table_edit {
                                        "Commit Table"
                                    } else if is_editing_img {
                                        if comfy_busy { "Queue Edit" } else { "Edit Image" }
                                    } else if is_posing_img {
                                        if comfy_busy { "Queue Pose" } else { "Pose Subject" }
                                    } else if alt_comfy {
                                        if comfy_busy {
                                            "Queue Comfy"
                                        } else {
                                            "Comfy"
                                        }
                                    } else if self.workspace.editing_file.is_some() {
                                        "Commit"
                                    } else if self.prompt.editing_turn.is_some() {
                                        "Update"
                                    } else if is_rollback {
                                        "Undo"
                                    } else if matches!(live_route.mode, TurnMode::PinImageDirect { .. }) {
                                        "Pin"
                                    } else if matches!(live_route.mode, TurnMode::ComfyPoseLlm { .. }) {
                                        "Pose"
                                    } else if matches!(live_route.mode, TurnMode::ComfyEditDirect { .. }) {
                                        "Edit"
                                    } else if matches!(live_route.mode, TurnMode::ComfyUpscaleDirect { .. }) {
                                        "Upscale"
                                    } else if is_zero_llm_rerender {
                                        if comfy_busy { "Queue Render" } else { "Re-render" }
                                    } else {
                                        "Send"
                                    })
                                    .tooltip(send_tip)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if is_editing_img || is_posing_img || alt_comfy {
                                            this.send_direct_comfy_from_prompt(window, cx);
                                        } else {
                                            this.send_prompt(window, cx);
                                        }
                                    }))
                            })
                            .when(!self.layout.doc_col_open && !self.layout.collage_mode, |el| {
                                el.child(
                                    Button::new("app-help-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::CircleQuestionMark))
                                        .tooltip(sc_hint("Help & Shortcuts (F1 • Ctrl+/)"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.show_shortcuts_doc(window, cx);
                                        })),
                                )
                            }),
                    ),
            );

        div()
            .id("jinrai-prompt-action-scope")
            .size_full()
            .flex()
            .flex_col()
            // Popover/picker navigation (`MoveDown`, `MoveUp`, `InputEnter`, `IndentInline`) and
            // Vim Normal/Visual arrow motions are owned by root `capture_action` (`main.rs`).
            // Here we only handle blank-prompt Insert-mode `↑` history recall, Vim `:ex` guards,
            // and Fish ghost text.
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                if this.active_keyboard_popover(window, cx).is_some()
                    || this.doc.active_table_editor.is_some()
                    || this.ai_drawer.open
                    || !this.prompt.input.read(cx).focus_handle(cx).is_focused(window)
                    || (this.prompt.vim_enabled && this.prompt.vim.mode != VimMode::Insert)
                {
                    return;
                }
                if this.can_arrow_navigate_history(cx) {
                    this.step_history(true, window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, ev: &InputEnter, window, cx| {
                if this.active_keyboard_popover(window, cx).is_some()
                    || this.doc.active_table_editor.is_some()
                    || this.ai_drawer.open
                {
                    return;
                }
                if ev.secondary || ev.shift {
                    return;
                }
                if this.prompt.vim_enabled && this.prompt.vim.mode == VimMode::Command {
                    this.commit_vim_command(window, cx);
                    cx.stop_propagation();
                    return;
                }
                if this.prompt.vim_enabled && this.prompt.vim.mode != VimMode::Insert {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &InputBackspace, window, cx| {
                if this.overlays.active_picker.is_some()
                    || this.results.global_search_open
                    || this.doc.active_table_editor.is_some()
                    || this.ai_drawer.open
                {
                    return;
                }
                if this.lexicon.open {
                    if this.lexicon_search_focused(window, cx) {
                        // Let Backspace delete characters normally inside the Lexicon search box
                        return;
                    }
                    if !this.lexicon.history.is_empty() {
                        this.lexicon_go_back(window, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                if this.prompt.vim_enabled && this.prompt.vim.mode == VimMode::Command {
                    if this.prompt.vim_cmd_input.read(cx).value().is_empty() {
                        this.clear_vim_cmd_tab_state();
                        this.prompt.vim.mode = VimMode::Normal;
                        this.prompt.vim.cmdline.clear();
                        this.prompt.vim.reset_pending();
                        this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                        this.sync_vim_cursor(cx);
                        cx.stop_propagation();
                        cx.notify();
                    }
                    return;
                }
                if this.prompt.vim_enabled && this.prompt.vim.mode != VimMode::Insert {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &InputDelete, window, cx| {
                if this.overlays.active_picker.is_some()
                    || this.results.global_search_open
                    || this.doc.active_table_editor.is_some()
                    || this.ai_drawer.open
                    || (this.lexicon.open && this.lexicon_search_focused(window, cx))
                {
                    return;
                }
                if this.prompt.vim_enabled
                    && !matches!(this.prompt.vim.mode, VimMode::Insert | VimMode::Command)
                {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveRight, window, cx| {
                if this.overlays.active_picker.is_some()
                    || this.results.global_search_open
                    || this.doc.active_table_editor.is_some()
                    || this.ai_drawer.open
                    || (this.lexicon.open && this.lexicon_search_focused(window, cx))
                    || (this.prompt.vim_enabled && this.prompt.vim.mode == VimMode::Command)
                {
                    return;
                }
                if !this.prompt.history_popup_open
                    && !this.prompt.predictive_popup_open
                    && this.prompt.slash_matches.is_empty()
                    && (!this.prompt.vim_enabled || this.prompt.vim.mode == VimMode::Insert)
                    && this.prompt_at_end_unselected(cx)
                    && let Some(ghost) = this.prompt.ghost_suggestion.clone()
                {
                    this.accept_completion_text(ghost.full_text, ghost.cursor_after, window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                if this.active_keyboard_popover(window, cx).is_some()
                    || (this.prompt.vim_enabled && this.prompt.vim.mode == VimMode::Command)
                {
                    return;
                }
                if this.accept_active_suggestion(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(div().flex_1().min_h_0().w_full().child(prompt_panel))
    }

    /// Standard Conversation layout left column (Results over Prompt + Pin Tray).
    pub(crate) fn render_chat_column(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let prompt_h = self.effective_prompt_panel_height();
        let max_pane = self.layout.maximized_pane;
        let only_results = max_pane == Some(MaximizedPane::Results);
        let only_prompt = max_pane == Some(MaximizedPane::Prompt);
        div()
            .id("jinrai-chat-column")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .when(!only_prompt, |el| {
                el.child(div().flex_1().min_h_0().w_full().child(self.render_results_pane(cx)))
            })
            .when(!only_results && !only_prompt, |el| {
                el.child(self.render_prompt_resize_bar(cx))
            })
            .when(!only_results && !self.workspace.pinned_context.is_empty(), |el| {
                el.child(self.render_context_pin_tray(cx))
            })
            .when(!only_results, |el| {
                el.child(
                    div()
                        .w_full()
                        .map(|d| if only_prompt { d.flex_1().min_h_0() } else { d.h(px(prompt_h)) })
                        .child(self.render_prompt_panel_body(cx)),
                )
            })
            .when(
                !only_results && self.prompt.history_popup_open && !self.has_blocking_modal_overlay(),
                |el| el.child(self.render_history_popup(cx)),
            )
            .when(
                !only_results
                    && self.prompt.predictive_popup_open
                    && !self.prompt.history_popup_open
                    && !self.has_blocking_modal_overlay(),
                |el| el.child(self.render_predictive_popup(cx)),
            )
    }

    /// Phase 20 Collage layout ("Bottom Feeds Top"):
    /// Top row = Results (left) | Deck (right)
    /// Bottom row = Prompt + Pin Tray (left) | Document (right)
    /// Both rows share synchronized horizontal (`prompt_height`) & vertical (`doc_width`) splitters!
    pub(crate) fn render_collage_workspace(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bg = cx.theme().background;
        let border = cx.theme().border;
        let muted_fg = cx.theme().muted_foreground;
        let doc_w = self.layout.doc_width;
        let prompt_h = self.effective_prompt_panel_height();
        let max_pane = self.layout.maximized_pane;

        let mk_v_bar = |id: &'static str, cx: &mut Context<Self>| {
            div()
                .id(id)
                .test_support()
                .h_full()
                .w(px(6.))
                .bg(bg)
                .border_l_1()
                .border_color(border)
                .cursor_col_resize()
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                        if ev.click_count >= 2 {
                            this.layout.doc_width = 460.0;
                            this.layout.active_resize = None;
                            this.persist_session_layout();
                            cx.notify();
                            return;
                        }
                        this.layout.active_resize =
                            Some((ResizeKind::Doc, ev.position, this.layout.doc_width));
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .w(px(2.))
                        .h(px(28.))
                        .rounded_full()
                        .bg(muted_fg.opacity(0.35)),
                )
        };

        let body_content: AnyElement = match max_pane {
            Some(MaximizedPane::Results) => div()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(self.render_results_pane(cx))
                .into_any_element(),
            Some(MaximizedPane::Deck) => div()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(self.render_deck_pane(cx))
                .into_any_element(),
            Some(MaximizedPane::Document) => div()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(self.render_doc_column(cx))
                .into_any_element(),
            Some(MaximizedPane::Prompt) => div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .when(!self.workspace.pinned_context.is_empty(), |el| {
                    el.child(self.render_context_pin_tray(cx))
                })
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(self.render_prompt_panel_body(cx)),
                )
                .into_any_element(),
            _ => {
                let top_row = div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.render_results_pane(cx)),
                    )
                    .child(mk_v_bar("doc-resize-bar", cx))
                    .child(
                        div()
                            .w(px(doc_w))
                            .h_full()
                            .child(self.render_deck_pane(cx)),
                    );

                let bottom_row = div()
                    .w_full()
                    .h(px(prompt_h))
                    .flex()
                    .flex_row()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .when(!self.workspace.pinned_context.is_empty(), |el| {
                                el.child(self.render_context_pin_tray(cx))
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .child(self.render_prompt_panel_body(cx)),
                            ),
                    )
                    .child(mk_v_bar("doc-resize-bar-bottom", cx))
                    .child(
                        div()
                            .w(px(doc_w))
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .child(self.render_doc_column(cx)),
                            ),
                    );

                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(top_row)
                    .child(self.render_prompt_resize_bar(cx))
                    .child(bottom_row)
                    .into_any_element()
            }
        };

        div()
            .id("jinrai-collage-workspace")
            .test_support()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(body_content)
            .when(
                self.prompt.history_popup_open && !self.has_blocking_modal_overlay(),
                |el| el.child(self.render_history_popup(cx)),
            )
            .when(
                self.prompt.predictive_popup_open
                    && !self.prompt.history_popup_open
                    && !self.has_blocking_modal_overlay(),
                |el| el.child(self.render_predictive_popup(cx)),
            )
    }


    /// Slim 1-line Context Pin Tray directly above the Prompt box (hidden when empty).
    pub(crate) fn render_context_pin_tray(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.secondary;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let warning = theme.warning;
        let danger = theme.danger;
        let mono_font = theme.mono_font_family.clone();

        let total_tokens: usize = self
            .workspace
            .pinned_resolved
            .iter()
            .filter(|r| !r.missing)
            .map(|r| r.est_tokens)
            .sum();
        let effective_ctx = self
            .llm
            .ctx_override
            .or(self.llm.running_model_ctx)
            .unwrap_or(DEFAULT_OLLAMA_CTX) as usize;
        let warn_budget = (total_tokens as f32) > (effective_ctx as f32 * PIN_BUDGET_WARN_RATIO);

        let mut chips_row = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_1p5()
            .overflow_hidden();

        for (idx, pin) in self.workspace.pinned_context.iter().enumerate() {
            let resolved = self.workspace.pinned_resolved.get(idx);
            let is_missing = resolved.is_some_and(|r| r.missing);
            let tok = resolved.map(|r| r.est_tokens).unwrap_or(0);
            let full_addr = pin.canonical_address();
            let short = pin.short_label();
            let tip = if is_missing {
                format!(
                    "⚠ Missing on disk: {full_addr} ({}) — click × to remove",
                    resolved
                        .and_then(|r| r.error.as_deref())
                        .unwrap_or("not found")
                )
            } else {
                format!(
                    "Pinned: {full_addr} (~{} tk) — click to jump in Document",
                    format_compact_tokens(tok)
                )
            };
            let jump_addr = full_addr.clone();
            let chip_border = if is_missing {
                danger.opacity(0.75)
            } else {
                primary.opacity(0.45)
            };
            let chip_bg = if is_missing {
                danger.opacity(0.10)
            } else {
                primary.opacity(0.10)
            };

            chips_row = chips_row.child(
                div()
                    .id(SharedString::from(format!("jinrai-pin-chip-{idx}")))
                    .test_support()
                    .flex_shrink_0()
                    .max_w(px(230.))
                    .px_1p5()
                    .py_0p5()
                    .rounded_sm()
                    .border_1()
                    .border_color(chip_border)
                    .bg(chip_bg)
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .tooltip(move |window, cx| build_tooltip(&tip, window, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            if !this.layout.doc_col_open {
                                this.layout.doc_col_open = true;
                                this.persist_session_layout();
                            }
                            this.navigate_to_dataspace_address(&jump_addr, false, Some(window), cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .font_family(mono_font.clone())
                            .text_base()
                            .text_color(if is_missing { danger } else { fg })
                            .truncate()
                            .child(short),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_base()
                            .text_color(if is_missing { danger } else { muted_fg })
                            .child(if is_missing {
                                "missing".to_string()
                            } else {
                                format!("({} tk)", format_compact_tokens(tok))
                            }),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("jinrai-pin-remove-{idx}")))
                            .test_support()
                            .flex_shrink_0()
                            .px_0p5()
                            .rounded_sm()
                            .text_base()
                            .text_color(muted_fg)
                            .hover(|s| s.text_color(danger))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.unpin_workspace_index(idx, cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .child("×"),
                    ),
            );
        }

        let budget_label = if warn_budget {
            format!(
                "⚠ {} tk (>40% ctx)",
                format_compact_tokens(total_tokens)
            )
        } else {
            format!("{} tk", format_compact_tokens(total_tokens))
        };

        div()
            .id("jinrai-pin-tray")
            .test_support()
            .w_full()
            .px_3()
            .py_1()
            .bg(bg)
            .border_b_1()
            .border_color(border)
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .id("jinrai-pin-tray-icon")
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .text_color(primary)
                    .tooltip(|window, cx| {
                        build_tooltip(
                            "Context Pin Tray (/pin)\nPinned items are included in LLM prompts",
                            window,
                            cx,
                        )
                    })
                    .child(Icon::new(IconName::Pin).xsmall().text_color(primary)),
            )
            .child(chips_row)
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("jinrai-pin-budget")
                            .test_support()
                            .text_base()
                            .font_medium()
                            .text_color(if warn_budget { warning } else { muted_fg })
                            .child(budget_label),
                    )
                    .child(
                        Button::new("jinrai-pin-clear-btn")
                            .ghost()
                            .large().h(px(28.)).px_2()
                            .label("Clear")
                            .tooltip("Remove all pinned context items (/unpin all)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.clear_workspace_pins(cx);
                            })),
                    ),
            )
    }


    /// Distraction-free Focus / Zen Writing Mode (`Ctrl+Shift+Z` / `F11`).
    /// Keeps full Vim, Hunspell, offline Lexicon (`K`/`Alt+L`), Ghost/Predictive, live book word count,
    /// optional side-by-side Markdown preview (`Alt+D`), and the floating `Ctrl+I` AI Command Drawer.
    pub(crate) fn render_zen_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let bg = theme.background;
        let secondary = theme.secondary;
        let border = theme.border;
        let primary = theme.primary;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;

        let has_ws_files = self.workspace.dir.is_some() && !self.workspace.files.is_empty();
        let active_label = self
            .workspace.editing_file
            .clone()
            .or_else(|| self.workspace.active_doc.clone())
            .unwrap_or_else(|| "Shosai Scratchpad".to_string());
        let editor_text = self.prompt.input.read(cx).value().to_string();
        let is_dirty = self.workspace.editing_file.is_some() && editor_text != self.doc.content.as_ref();

        let live_words = editor_text.split_whitespace().count();
        let live_lines = editor_text.lines().count().max(1);
        let stats_str = if let Some(ref ms) = self.workspace.manuscript_stats
            && ms.is_structured
        {
            let saved_words = self.doc.content.split_whitespace().count();
            let live_book_words = ms
                .total_words
                .saturating_sub(saved_words)
                .saturating_add(live_words);
            let delta = self
                .workspace.manuscript_baseline_words
                .as_ref()
                .map(|(_, base)| live_book_words as isize - *base as isize)
                .unwrap_or(0);
            let delta_part = if delta > 0 {
                format!(" (+{delta})")
            } else if delta < 0 {
                format!(" ({delta})")
            } else {
                String::new()
            };
            format!("{live_words} words • Book: {live_book_words}{delta_part}")
        } else {
            format!("{live_words} words • {live_lines} lines")
        };

        let doc_px = self.config.ui.doc_font_size.clamp(10.0, 28.0);
        let doc_font_override = {
            let trimmed = self.config.ui.doc_font.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(SharedString::from(trimmed.to_string()))
            }
        };

        let show_vim_block = self.prompt.vim_enabled && self.prompt.vim.mode == VimMode::Normal;
        let prompt_for_block = self.prompt.input.clone();
        let prompt_for_ghost = self.prompt.input.clone();
        let prompt_for_menu = self.prompt.input.clone();
        let zen_ghost_suffix: Option<String> = self
            .prompt
            .ghost_suggestion
            .as_ref()
            .filter(|_| {
                !self.prompt.predictive_popup_open
                    && self.prompt.slash_matches.is_empty()
                    && (!self.prompt.vim_enabled || self.prompt.vim.mode == VimMode::Insert)
            })
            .and_then(|g| {
                let ed = self.prompt.input.read(cx);
                (ed.cursor() == ed.value().len()
                    && ed.selected_range().is_empty()
                    && !g.ghost_suffix.is_empty())
                    .then(|| g.ghost_suffix.clone())
            });

        let editor_widget = {
            let grammar_for_menu = self.prompt.grammar_issues_shared.clone();
            let grammar_on =
                self.prompt.grammar_enabled || !self.prompt.grammar_issues.is_empty();
            let grammar_mode_lbl = self.prompt.grammar_mode.label();
            let has_ws_for_menu = self.workspace.dir.is_some();
            let mut ed = Editor::new(&self.prompt.input)
                .aria_label("Shosai writing canvas")
                .text_size(px(doc_px))
                .gutter_style(
                    GutterStyle::default()
                        .with_line_number_color(muted_fg.opacity(0.35))
                        .with_active_line_number_color(fg.opacity(0.85))
                        .with_gap(px(14.)),
                )
                .context_menu(move |menu, _, cx| {
                    let ed = prompt_for_menu.read(cx);
                    let target_offset = ed.context_menu_offset().unwrap_or_else(|| ed.cursor());
                    let mis = ed.context_menu_misspelling(cx);
                    let mut menu = spelling_context_menu(menu, mis.as_ref());
                    if let Some(ref m) = mis {
                        if has_ws_for_menu {
                            menu = menu.menu(
                                format!("Add “{}” to Project Dict", m.word),
                                Box::new(LearnWordProjectAtCursor),
                            );
                        }
                        menu = menu
                            .menu(
                                format!("Ignore “{}” for Session", m.word),
                                Box::new(IgnoreWordSessionAtCursor),
                            )
                            .separator();
                    }
                    if grammar_on
                        && let Ok(issues) = grammar_for_menu.lock()
                        && let Some(issue) = issues.iter().find(|i| {
                            target_offset >= i.byte_range.start
                                && target_offset <= i.byte_range.end
                        })
                    {
                        for (si, sg) in issue.suggestions.iter().take(3).enumerate() {
                            let act: Box<dyn gpui_kit::Action> = match si {
                                0 => Box::new(ApplyGrammarFix0),
                                1 => Box::new(ApplyGrammarFix1),
                                _ => Box::new(ApplyGrammarFix2),
                            };
                            menu = menu.menu(format!("Grammar: {}", sg.label), act);
                        }
                        if issue.rule_name == RULE_WORD_ECHO {
                            menu = menu.menu(
                                sc_hint("Echo: Synonyms in Lexicon (Alt+L)"),
                                Box::new(OpenLexicon),
                            );
                        }
                        menu = menu
                            .menu(
                                format!("Mute rule `{}`", issue.rule_name),
                                Box::new(IgnoreGrammarRuleAtCursor),
                            )
                            .menu(
                                format!("Grammar mode: {grammar_mode_lbl} (cycle)"),
                                Box::new(CycleGrammarMode),
                            )
                            .separator();
                    }
                    menu.menu(sc_hint("Define & Synonyms (Alt+L)"), Box::new(OpenLexicon))
                        .separator()
                        .menu("Cut", Box::new(InputCut))
                        .menu("Copy", Box::new(InputCopy))
                        .menu("Paste", Box::new(InputPaste))
                        .separator()
                        .menu("Select All", Box::new(InputSelectAll))
                })
                .size_full();
            if let Some(fam) = doc_font_override.clone() {
                ed = ed.font_family(fam);
            }
            ed
        };

        let zen_editor_wrap = div()
            .id("jinrai-zen-editor")
            .test_support()
            .relative()
            .size_full()
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                if this.handle_lexicon_prompt_keydown(ev, window, cx) {
                    return;
                }
                if ks.key == "tab"
                    && ks.modifiers.shift
                    && !ks.modifiers.control
                    && !ks.modifiers.alt
                    && !ks.modifiers.platform
                    && this.prompt.armed_action.is_some()
                    && this.focus_armed_action_row(Some(0), window, cx)
                {
                    cx.stop_propagation();
                    return;
                }
                let is_plain_slash = !ks.modifiers.control
                    && !ks.modifiers.alt
                    && !ks.modifiers.platform
                    && (ks.key == "/" || ks.key_char.as_deref() == Some("/"));
                if is_plain_slash && this.is_prompt_command_trigger_boundary(cx) {
                    this.open_command_palette_with_slash(true, window, cx);
                    cx.stop_propagation();
                    return;
                }
                let is_completion_chord = (ks.modifiers.control
                    && !ks.modifiers.alt
                    && !ks.modifiers.platform
                    && !ks.modifiers.shift
                    && (ks.key == "space" || ks.key == " "))
                    || (cfg!(target_os = "macos")
                        && !ks.modifiers.control
                        && !ks.modifiers.shift
                        && ks.modifiers.alt
                        && ((!ks.modifiers.platform && ks.key == "escape")
                            || (ks.modifiers.platform && (ks.key == "space" || ks.key == " "))));
                if is_completion_chord {
                    this.open_floating_completions(window, cx);
                    cx.stop_propagation();
                    return;
                }
                if this.handle_predictive_keydown(ev, window, cx) {
                    return;
                }
                this.handle_prompt_vim_keydown(ev, window, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.prompt.vim_enabled {
                        cx.notify();
                    }
                }),
            )
            .on_prepaint({
                let bounds_cell = self.prompt.editor_bounds.clone();
                move |b, _, _| bounds_cell.set(b)
            })
            .child(editor_widget)
            .when(show_vim_block, |el| {
                el.child(
                    div()
                        .id("jinrai-zen-vim-block-cursor")
                        .absolute()
                        .inset_0()
                        .child(
                            gpui_kit::canvas(
                                |_, _, _| (),
                                move |_, _, window, cx| {
                                    let ed = prompt_for_block.read(cx);
                                    let geom = ed
                                        .prepaint_caret_geometry()
                                        .map(|g| (g.cursor_bounds(), g.line_height()))
                                        .or_else(|| ed.cursor_layout());
                                    if let Some((cb, line_h)) = geom {
                                        let bw = px((doc_px * 0.60).clamp(8.0, 16.0));
                                        let bh = cb.size.height.max(line_h * 0.88);
                                        let rect = gpui_kit::Bounds::new(cb.origin, size(bw, bh));
                                        window.paint_quad(gpui_kit::fill(
                                            rect,
                                            primary.opacity(0.58),
                                        ));
                                        window.paint_quad(gpui_kit::outline(
                                            rect,
                                            primary,
                                            gpui_kit::BorderStyle::Solid,
                                        ));
                                    }
                                },
                            )
                            .size_full(),
                        ),
                )
            })
            .when_some(zen_ghost_suffix, |el, suffix| {
                let ghost_color = muted_fg.opacity(0.52);
                let ghost_font = doc_font_override
                    .clone()
                    .unwrap_or_else(|| theme.font_family.clone());
                let prompt_for_ghost_paint = prompt_for_ghost.clone();
                el.child(
                    div()
                        .id("jinrai-zen-ghost-overlay")
                        .absolute()
                        .inset_0()
                        .child(
                            gpui_kit::canvas(
                                |_, _, _| (),
                                move |_, _, window, cx| {
                                    let ed = prompt_for_ghost_paint.read(cx);
                                    if ed.cursor() != ed.value().len()
                                        || !ed.selected_range().is_empty()
                                    {
                                        return;
                                    }
                                    let geom = ed
                                        .prepaint_caret_geometry()
                                        .map(|g| (g.cursor_bounds(), g.line_height()))
                                        .or_else(|| ed.cursor_layout());
                                    if let Some((cb, line_h)) = geom {
                                        let font_px = px(doc_px);
                                        let text_str = SharedString::from(suffix.clone());
                                        let run = gpui_kit::TextRun {
                                            len: text_str.len(),
                                            font: gpui_kit::Font {
                                                family: ghost_font.clone(),
                                                features: Default::default(),
                                                fallbacks: None,
                                                weight: FontWeight::NORMAL,
                                                style: Default::default(),
                                            },
                                            color: ghost_color,
                                            background_color: None,
                                            underline: None,
                                            strikethrough: None,
                                        };
                                        let shaped = window.text_system().shape_line(
                                            text_str,
                                            font_px,
                                            &[run],
                                            None,
                                        );
                                        let baseline_offset =
                                            ((line_h - shaped.ascent - shaped.descent) * 0.5)
                                                .max(px(0.));
                                        let origin = point(
                                            cb.origin.x + px(1.),
                                            cb.origin.y + baseline_offset,
                                        );
                                        let _ = shaped.paint(
                                            origin,
                                            line_h,
                                            gpui_kit::TextAlign::Left,
                                            None,
                                            window,
                                            cx,
                                        );
                                    }
                                },
                            )
                            .size_full(),
                        ),
                )
            });

        let preview_btn = {
            let btn = Button::new("zen-preview-btn")
                .outline()
                .xsmall()
                .icon(Icon::new(IconName::Columns2))
                .tooltip(sc_hint("Toggle Reference & Preview pane (Alt+D • Alt+Shift+P picks ref)"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.layout.zen_preview_open = !this.layout.zen_preview_open;
                    if this.layout.zen_preview_open {
                        this.refresh_active_zen_reference(cx);
                    } else {
                        cx.notify();
                    }
                }));
            if self.layout.zen_preview_open {
                btn.primary()
            } else {
                btn
            }
        };

        let theme_btn = Button::new("zen-theme-btn")
            .outline()
            .xsmall()
            .icon(Icon::new(if self.layout.dark_mode {
                IconName::Sun
            } else {
                IconName::Moon
            }))
            .tooltip(sc_hint("Toggle Dark / Light theme (Ctrl+Shift+L)"))
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_theme_mode(window, cx);
            }));

        let lexicon_btn = {
            let btn = Button::new("zen-lexicon-btn")
                .outline()
                .xsmall()
                .icon(Icon::new(IconName::BookOpen))
                .tooltip(sc_hint("Dictionary & Thesaurus for word at cursor (Alt+L • Vim: K)"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_lexicon_at_cursor(window, cx);
                }));
            if self.lexicon.open { btn.primary() } else { btn }
        };

        let ai_btn = {
            let btn = Button::new("zen-ai-btn")
                .outline()
                .xsmall()
                .icon(Icon::new(IconName::MessageSquareText))
                .tooltip(sc_hint("Toggle docked Smart Writing Companion & Creative tools (Alt+I)"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_ai_drawer(window, cx);
                }));
            if self.ai_drawer.open {
                btn.primary()
            } else {
                btn
            }
        };

        let is_vim_cmd = self.prompt.vim_enabled && self.prompt.vim.mode == VimMode::Command;
        let vim_badge_text = {
            let pending = self.prompt.vim.pending_display();
            if pending.is_empty() {
                format!("-- {} --", self.prompt.vim.mode.label())
            } else {
                format!("-- {} --  {pending}", self.prompt.vim.mode.label())
            }
        };

        // Strictly Zero-CLS 1:2:1 Symmetric Zen Grid (25% Left Slot | 50% Center Writing | 25% Right Slot):
        // - Left slot (`flex_1().min_w_0()`) holds on-demand Preview (`Alt+D`) flush-right against the page.
        // - Center writing column (`flex_grow(2.0)`, `max_w(1040px)`) is permanently anchored in the exact
        //   center and NEVER changes its `x` or `width` by even 0.1px at ANY window size when opening
        //   AI Companion (`Ctrl+I`), Preview (`Alt+D`), or both simultaneously!
        // - Right slot (`flex_1().min_w_0()`) holds the AI Companion / Web / Spark (`Ctrl+I`) flush-left
        //   against the page (zero dead gray gap between them).
        let comp_w = self.layout.zen_companion_width.clamp(280.0, 820.0);
        let ref_w = self.layout.zen_ref_width.clamp(280.0, 820.0);

        let writing_column = div()
            .id("jinrai-zen-column")
            .test_support()
            .flex_basis(px(0.))
            .flex_grow(2.0)
            .flex_shrink(1.0)
            .max_w(px(1040.))
            .min_w(px(360.))
            .h_full()
            .px_3()
            .py_5()
            .child(if self.workspace.zen_redline.is_some() {
                self.render_zen_redline_sheet(doc_px, doc_font_override.clone(), cx)
                    .into_any_element()
            } else {
                zen_editor_wrap.into_any_element()
            });

        let stage = {
            let mut left_slot = div()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .flex()
                .flex_row()
                .justify_end();

            if self.layout.zen_preview_open {
                let ref_drag_handle = div()
                    .id("zen-reference-resize")
                    .w(px(6.))
                    .h_full()
                    .flex_shrink_0()
                    .cursor_col_resize()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(border.opacity(0.2))
                    .hover(|s| s.bg(primary.opacity(0.35)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            if ev.click_count >= 2 {
                                this.layout.zen_ref_width = 560.0;
                                this.layout.active_resize = None;
                                cx.notify();
                                return;
                            }
                            this.layout.active_resize = Some((
                                ResizeKind::ZenReference,
                                ev.position,
                                this.layout.zen_ref_width,
                            ));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .w(px(2.))
                            .h(px(28.))
                            .rounded_full()
                            .bg(muted_fg.opacity(0.35)),
                    );

                left_slot = left_slot.child(ref_drag_handle).child(
                    div()
                        .flex_1()
                        .max_w(px(ref_w))
                        .min_w_0()
                        .h_full()
                        .child(self.render_zen_reference_pane(
                            doc_px,
                            doc_font_override.clone(),
                            cx,
                        )),
                );
            }

            let mut right_slot = div()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .flex()
                .flex_row()
                .justify_start();

            if self.ai_drawer.open {
                let drag_handle = div()
                    .id("zen-companion-resize")
                    .w(px(6.))
                    .h_full()
                    .flex_shrink_0()
                    .cursor_col_resize()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(border.opacity(0.2))
                    .hover(|s| s.bg(primary.opacity(0.35)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            if ev.click_count >= 2 {
                                this.layout.zen_companion_width = 560.0;
                                this.layout.active_resize = None;
                                cx.notify();
                                return;
                            }
                            this.layout.active_resize = Some((
                                ResizeKind::ZenCompanion,
                                ev.position,
                                this.layout.zen_companion_width,
                            ));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .w(px(2.))
                            .h(px(28.))
                            .rounded_full()
                            .bg(muted_fg.opacity(0.35)),
                    );
                right_slot = right_slot
                    .child(
                        div()
                            .flex_1()
                            .max_w(px(comp_w))
                            .min_w_0()
                            .h_full()
                            .child(self.render_zen_companion_pane(cx)),
                    )
                    .child(drag_handle);
            }

            let zen_bounds_cell = self.layout.zen_body_bounds.clone();
            let zen_max = self.layout.maximized_pane;
            if zen_max == Some(MaximizedPane::ZenReference) && self.layout.zen_preview_open {
                div()
                    .id("jinrai-zen-canvas")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .on_prepaint(move |b, _, _| zen_bounds_cell.set(b))
                    .child(self.render_zen_reference_pane(
                        doc_px,
                        doc_font_override.clone(),
                        cx,
                    ))
                    .into_any_element()
            } else if zen_max == Some(MaximizedPane::ZenCompanion) && self.ai_drawer.open {
                div()
                    .id("jinrai-zen-canvas")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .on_prepaint(move |b, _, _| zen_bounds_cell.set(b))
                    .child(self.render_zen_companion_pane(cx))
                    .into_any_element()
            } else {
                div()
                    .id("jinrai-zen-canvas")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .on_prepaint(move |b, _, _| zen_bounds_cell.set(b))
                    .child(left_slot)
                    .child(writing_column)
                    .child(right_slot)
                    .into_any_element()
            }
        };

        div()
            .id("jinrai-zen-view")
            .test_support()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .child(
                div()
                    .flex_shrink_0()
                    .min_h(px(36.))
                    .px_4()
                    .py_1()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x_3()
                    .gap_y_1()
                    .bg(secondary.opacity(0.45))
                    .border_b_1()
                    .border_color(border.opacity(0.5))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().w(px(164.)).flex_shrink_0().child(
                                self.render_picker_trigger(
                                    PickerKind::Session,
                                    "zen-session-select",
                                    "Session (Alt+S)…",
                                    false,
                                    cx,
                                ),
                            ))
                            .child(
                                div()
                                    .id("jinrai-zen-stats")
                                    .test_support()
                                    .text_base()
                                    .text_color(fg.opacity(0.72))
                                    .truncate()
                                    .child(stats_str),
                            ),
                    )
                    .child(
                        div()
                            .id("jinrai-zen-doc-center")
                            .test_support()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(if has_ws_files {
                                div()
                                    .w(px(280.))
                                    .child(self.render_picker_trigger(
                                        PickerKind::WorkspaceDoc,
                                        "zen-doc-select",
                                        "Select chapter…",
                                        false,
                                        cx,
                                    ))
                                    .into_any_element()
                            } else {
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(fg.opacity(0.85))
                                    .child(active_label)
                                    .into_any_element()
                            })
                            .when(is_dirty, |el| {
                                el.child(
                                    div()
                                        .id("zen-dirty-dot")
                                        .w(px(8.))
                                        .h(px(8.))
                                        .rounded_full()
                                        .bg(theme.warning)
                                        .tooltip(|window, cx| {
                                            build_tooltip(
                                                sc_hint("Unsaved changes — Ctrl+S or :w to save"),
                                                window,
                                                cx,
                                            )
                                        }),
                                )
                            })
                            .when(self.workspace.editing_file.is_some(), |el| {
                                el.child({
                                    let btn = Button::new("zen-save-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Save))
                                        .tooltip(sc_hint("Save in place (Ctrl+S / :w)"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.save_active_doc_shortcut(window, cx);
                                        }));
                                    if is_dirty { btn.primary() } else { btn }
                                })
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_1p5()
                            .child(ai_btn)
                            .child(lexicon_btn)
                            .child(preview_btn)
                            .child(theme_btn)
                            .child(div().w(px(1.)).h(px(18.)).bg(border.opacity(0.6)))
                            .child(
                                Button::new("zen-exit-btn")
                                    .outline()
                                    .primary()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Minimize2))
                                    .tooltip(sc_hint("Return from Shosai (書斎) Mode (Ctrl+Alt+Z / F11)"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_zen_mode(window, cx);
                                    })),
                            ),
                    ),
            )
            .children(self.render_zen_strips(cx))
            .child(stage)
            .child(self.render_zen_footer_bar(is_vim_cmd, vim_badge_text, cx))
            .when(
                self.prompt.history_popup_open && !self.has_blocking_modal_overlay(),
                |el| el.child(self.render_history_popup(cx)),
            )
            .when(
                self.prompt.predictive_popup_open
                    && !self.prompt.predictive_items.is_empty()
                    && !self.has_blocking_modal_overlay(),
                |el| el.child(self.render_predictive_popup(cx)),
            )
    }

    /// Left Zen Reference & Preview Pane (`Alt+D` • `Alt+Shift+P`):
    /// Shows either an on-demand Preview snapshot of the active Working Document (`zen_ref_active == None`)
    /// or one or more pinned read-only Reference Documents from the Workspace or disk, keeping each
    /// tab's scroll position independent and letting you pin/unpin individual references for the AI Assistant.
    fn render_zen_reference_pane(
        &self,
        doc_px: f32,
        doc_font_override: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let bg = theme.background;
        let secondary = theme.secondary;
        let border = theme.border;
        let muted_fg = theme.muted_foreground;

        let active_ref_idx = self
            .workspace
            .zen_ref_active
            .filter(|&i| i < self.workspace.zen_ref_tabs.len());
        let active_ref = active_ref_idx.and_then(|i| self.workspace.zen_ref_tabs.get(i));
        let has_ref_tabs = !self.workspace.zen_ref_tabs.is_empty();

        let header = div()
            .min_h(px(36.))
            .px_2p5()
            .py_1()
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_1p5()
            .bg(secondary.opacity(0.4))
            .border_b_1()
            .border_color(border.opacity(0.6))
            .child(
                div()
                    .flex_1()
                    .min_w(px(140.))
                    .child(self.render_picker_trigger(
                        PickerKind::ZenReferenceDoc,
                        "zen-ref-doc-select",
                        "Preview (Current)",
                        false,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_1()
                    .when_some(active_ref_idx, |row, idx| {
                        let tab = &self.workspace.zen_ref_tabs[idx];
                        let pinned = tab.include_in_ai;
                        let is_ws = tab.source.workspace_rel().is_some();
                        let pin_btn = {
                            let btn = Button::new("zen-ref-pin-btn")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(if pinned {
                                    IconName::Pin
                                } else {
                                    IconName::PinOff
                                }))
                                .tooltip(if pinned {
                                    "Pinned to Companion as read-only reference — click to unpin"
                                } else {
                                    "Not sent to Companion — click to pin as read-only reference"
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_zen_reference_ai_pin(idx, cx);
                                }));
                            if pinned { btn.primary() } else { btn }
                        };
                        row.child(pin_btn).when(is_ws, |r| {
                            r.child(
                                Button::new("zen-ref-swap-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::ArrowLeftRight))
                                    .tooltip(
                                        "Swap Reference ↔ Working document (edit in center canvas)",
                                    )
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.swap_active_zen_reference_to_working(window, cx);
                                    })),
                            )
                        })
                    })
                    .child(
                        Button::new("zen-ref-open-ext-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::FolderOpen))
                            .tooltip("Open external read-only reference file from disk")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.browse_external_zen_reference(window, cx);
                            })),
                    )
                    .child(
                        Button::new("zen-preview-refresh-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::RefreshCw))
                            .tooltip(sc_hint(if active_ref.is_some() {
                                "Reload reference document from disk"
                            } else {
                                "Refresh preview snapshot from editor (Ctrl+S also refreshes)"
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_active_zen_reference(cx);
                            })),
                    )
                    .child({
                        let ref_max =
                            self.layout.maximized_pane == Some(MaximizedPane::ZenReference);
                        let btn = Button::new("zen-ref-expand-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(if ref_max {
                                IconName::Minimize2
                            } else {
                                IconName::Maximize2
                            }))
                            .tooltip(if ref_max {
                                "Restore Shosai split layout"
                            } else {
                                "Expand Reference & Preview to full Shosai workspace"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_maximize_pane(MaximizedPane::ZenReference, window, cx);
                            }));
                        if ref_max { btn.primary() } else { btn }
                    })
                    .child(
                        Button::new("zen-ref-close-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip(sc_hint("Close Reference & Preview pane (Alt+D)"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.layout.maximized_pane == Some(MaximizedPane::ZenReference) {
                                    this.layout.maximized_pane = None;
                                }
                                this.layout.zen_preview_open = false;
                                cx.notify();
                            })),
                    ),
            );

        let tab_strip = if has_ref_tabs {
            let preview_tab_btn = {
                let btn = Button::new("zen-ref-tab-preview")
                    .large()
                    .h(px(26.))
                    .px_2()
                    .label("Preview")
                    .tooltip("Preview snapshot of current Working document")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.select_zen_reference_tab(None, cx);
                    }));
                if active_ref_idx.is_none() {
                    btn.primary()
                } else {
                    btn.ghost()
                }
            };

            let mut strip = div()
                .id("jinrai-zen-ref-tabs")
                .test_support()
                .flex_shrink_0()
                .px_2()
                .py_1()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .bg(secondary.opacity(0.25))
                .border_b_1()
                .border_color(border.opacity(0.5))
                .child(preview_tab_btn);

            for (idx, tab) in self.workspace.zen_ref_tabs.iter().enumerate() {
                let is_active = active_ref_idx == Some(idx);
                let label = if tab.include_in_ai {
                    format!("• {}", tab.source.short_label())
                } else {
                    tab.source.short_label()
                };
                let tip = format!(
                    "{} (read-only reference — {})",
                    tab.source.display_path(),
                    if tab.include_in_ai {
                        "pinned"
                    } else {
                        "visual only"
                    }
                );
                let tab_btn = {
                    let btn = Button::new(("zen-ref-tab", idx))
                        .large()
                        .h(px(26.))
                        .px_2()
                        .label(label)
                        .tooltip(compact_tooltip(sc_hint(tip)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_zen_reference_tab(Some(idx), cx);
                        }));
                    if is_active { btn.primary() } else { btn.ghost() }
                };
                let close_btn = Button::new(("zen-ref-tab-close", idx))
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::X))
                    .tooltip("Close reference tab")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_zen_reference_tab(idx, cx);
                    }));
                strip = strip.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_0p5()
                        .child(tab_btn)
                        .child(close_btn),
                );
            }

            strip = strip.child(
                Button::new("zen-ref-tab-add-btn")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::Plus))
                    .tooltip(sc_hint("Add Reference document (Alt+Shift+P)"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_picker(PickerKind::ZenReferenceDoc, window, cx);
                    })),
            );
            Some(strip)
        } else {
            None
        };

        let md_entity = active_ref
            .map(|t| &t.md_state)
            .unwrap_or(&self.doc.md_state);
        let thumbs_dir = self.thumbs_dir.clone();
        let thumb_px = self.config.comfyui.thumb_px;
        let weak_for_copy = cx.weak_entity();
        let weak_for_link = cx.weak_entity();
        let tv = TextView::new(md_entity)
            .style(compact_markdown_table_style(
                doc_px,
                Some(doc_px),
                cx,
            ))
            .image_source(move |uri| resolve_markdown_image_source(uri, &thumbs_dir, thumb_px))
            .code_block_actions(move |block, _, cx| {
                build_code_block_action_bar(
                    weak_for_copy.clone(),
                    block.lang(),
                    block.code(),
                    cx,
                )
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

        let mut content_wrap = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .px_5()
            .py_4()
            .text_size(px(doc_px))
            .capture_any_mouse_down(cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                if this.has_open_dropdown(cx) || this.overlays.swallow_pointer_until_up {
                    return;
                }
                if this.maybe_open_lightbox_from_recent_image_click(ev, window, cx) {
                    cx.stop_propagation();
                }
            }));
        if let Some(fam) = doc_font_override {
            content_wrap = content_wrap.font_family(fam);
        }

        div()
            .id("jinrai-zen-preview")
            .test_support()
            .track_focus(&self.layout.zen_ref_focus)
            .capture_any_mouse_down(cx.listener(|this, _, _, _| {
                this.layout.active_pane = ActivePane::ZenReference;
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.layout.zen_ref_focus.contains_focused(window, cx) {
                        this.layout.zen_ref_focus.focus(window, cx);
                    }
                }),
            )
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .border_l_1()
            .border_r_1()
            .border_color(border.opacity(0.6))
            .child(header)
            .when_some(tab_strip, |el, s| el.child(s))
            .when_some(active_ref, |el, tab| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .px_3()
                        .py_1()
                        .border_b_1()
                        .border_color(border.opacity(0.35))
                        .bg(secondary.opacity(0.18))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_base()
                                .text_color(muted_fg)
                                .truncate()
                                .child(format!("Read-only reference: {}", tab.source.display_path())),
                        ),
                )
            })
            .child(content_wrap.child(tv))
    }

    /// Docked right-side Zen Writing Companion (`Ctrl+I` in Zen Mode):
    /// Tab 1 (`Assistant`): Multi-turn LLM conversation + Results + Insert/Replace/Copy + quick actions.
    /// Tab 2 (`Web`): 2D radial Word-Web constellation seeded from the word under cursor.
    /// Tab 3 (`Spark`): Multi-category Creative Spark board.
    fn render_zen_companion_pane(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let bg = theme.background;
        let secondary = theme.secondary;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;

        let active_tab = self.ai_drawer.zen_tab;
        let resolved_target = self.resolve_ai_drawer_target(cx);
        let target_tag = format!("Target: {}", resolved_target.label);
        let can_cycle_target = resolved_target.available.len() > 1;
        let has_reply = !self.ai_drawer.reply_raw.trim().is_empty()
            || !self.ai_drawer.history.is_empty();
        let has_selection = {
            let sel = self.prompt.input.read(cx).selected_range();
            sel.end > sel.start
        };
        let live_drawer_val = self.ai_drawer.input.read(cx).value().to_string();
        let slash_matches = filter_slash_commands(&live_drawer_val);
        let slash_idx = self
            .ai_drawer
            .slash_idx
            .min(slash_matches.len().saturating_sub(1));

        let tab_pill = |id: &'static str,
                        label: &'static str,
                        tab: ZenCompanionTab,
                        tip: &'static str| {
            let is_active = active_tab == tab;
            let btn = Button::new(id)
                .large()
                .h(px(26.))
                .px_2()
                .label(label)
                .tooltip(sc_hint(tip))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.switch_zen_companion_tab(tab, window, cx);
                }));
            if is_active {
                btn.primary()
            } else {
                btn.ghost()
            }
        };

        let header = div()
            .min_h(px(36.))
            .px_2p5()
            .py_1()
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_1p5()
            .bg(secondary.opacity(0.4))
            .border_b_1()
            .border_color(border.opacity(0.6))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .child(tab_pill(
                        "zen-comp-tab-assistant",
                        "Assistant",
                        ZenCompanionTab::Assistant,
                        "LLM Writing Assistant & Results (Alt+I • macOS: Cmd+Opt+I)",
                    ))
                    .child(tab_pill(
                        "zen-comp-tab-web",
                        "Web",
                        ZenCompanionTab::WordWeb,
                        "Interactive Word-Web seeded from word at cursor",
                    ))
                    .child(tab_pill(
                        "zen-comp-tab-spark",
                        "Spark",
                        ZenCompanionTab::Spark,
                        "Creative Spark multi-category inspiration board",
                    ))
                    .when(active_tab == ZenCompanionTab::Assistant, |row| {
                        row.child(if can_cycle_target {
                            Button::new("zen-comp-target-pill")
                                .outline()
                                .large()
                                .h(px(26.))
                                .px_2()
                                .label(target_tag)
                                .tooltip("Click to switch command target (Selection / Full Draft)")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cycle_ai_drawer_target(cx);
                                }))
                                .into_any_element()
                        } else {
                            div()
                                .id("zen-comp-target-pill")
                                .test_support()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(secondary)
                                .text_base()
                                .text_color(muted_fg)
                                .truncate()
                                .child(target_tag)
                                .into_any_element()
                        })
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .when(
                        active_tab == ZenCompanionTab::Assistant && has_reply && !self.ai_drawer.busy,
                        |row| {
                            row.child(
                                Button::new("zen-comp-clear-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::RotateCcw))
                                    .tooltip("Clear Assistant conversation")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.clear_ai_drawer_history(cx);
                                    })),
                            )
                        },
                    )
                    .child({
                        let comp_max =
                            self.layout.maximized_pane == Some(MaximizedPane::ZenCompanion);
                        let btn = Button::new("zen-comp-expand-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(if comp_max {
                                IconName::Minimize2
                            } else {
                                IconName::Maximize2
                            }))
                            .tooltip(if comp_max {
                                "Restore Shosai split layout"
                            } else {
                                "Expand Writing Companion to full Shosai workspace"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_maximize_pane(MaximizedPane::ZenCompanion, window, cx);
                            }));
                        if comp_max { btn.primary() } else { btn }
                    })
                    .child(
                        Button::new("zen-comp-close-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip(sc_hint("Close Companion pane (Alt+I while focused here)"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.layout.maximized_pane == Some(MaximizedPane::ZenCompanion) {
                                    this.layout.maximized_pane = None;
                                }
                                this.ai_drawer.open = false;
                                this.ai_drawer.slash_matches.clear();
                                this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                                cx.notify();
                            })),
                    ),
            );

        let body = match active_tab {
            ZenCompanionTab::WordWeb => div()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(self.render_deck_word_web(cx))
                .into_any_element(),
            ZenCompanionTab::Spark => div()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(self.render_deck_spark(cx))
                .into_any_element(),
            ZenCompanionTab::Assistant => {
                let thumbs_dir = self.thumbs_dir.clone();
                let thumb_px = self.config.comfyui.thumb_px;
                let weak_for_copy = cx.weak_entity();
                let weak_for_link = cx.weak_entity();
                let ui_px = self.config.ui.font_size;

                let results_area = if has_reply {
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(
                            div()
                                .id("zen-comp-results-scroll")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&self.ai_drawer.scroll)
                                .px_3()
                                .pr_4()
                                .py_2p5()
                                .capture_any_mouse_down(cx.listener(
                                    |this, ev: &MouseDownEvent, window, cx| {
                                        if this.has_open_dropdown(cx)
                                            || this.overlays.swallow_pointer_until_up
                                        {
                                            return;
                                        }
                                        if this.maybe_open_lightbox_from_recent_image_click(
                                            ev, window, cx,
                                        ) {
                                            cx.stop_propagation();
                                        }
                                    },
                                ))
                                .child(
                                    TextView::new(&self.ai_drawer.md_state)
                                        .style(compact_markdown_table_style(ui_px, None, cx))
                                        .image_source(move |uri| {
                                            resolve_markdown_image_source(
                                                uri, &thumbs_dir, thumb_px,
                                            )
                                        })
                                        .code_block_actions(move |block, _, cx| {
                                            build_code_block_action_bar(
                                                weak_for_copy.clone(),
                                                block.lang(),
                                                block.code(),
                                                cx,
                                            )
                                        })
                                        .on_link_click(move |url, ev, window, cx| {
                                            if let Some(app) = weak_for_link.upgrade() {
                                                let url_s = url.to_string();
                                                let clicks = match ev {
                                                    ClickEvent::Mouse(m) => m.down.click_count,
                                                    _ => 1,
                                                };
                                                let right = ev.is_right_click();
                                                let pos = ev
                                                    .mouse_position()
                                                    .or_else(|| Some(ev.position()));
                                                app.update(cx, |this, cx| {
                                                    this.handle_markdown_link_click_with_event(
                                                        &url_s, clicks, right, pos, window, cx,
                                                    );
                                                });
                                            }
                                        })
                                        .selectable(true)
                                        .scrollable(false)
                                        .w_full(),
                                ),
                        )
                        .child(Scrollbar::vertical(&self.ai_drawer.scroll))
                        .into_any_element()
                } else {
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .p_4()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap_2()
                        .child(
                            div()
                                .text_base()
                                .font_semibold()
                                .text_color(fg.opacity(0.8))
                                .child("Writing Companion"),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(muted_fg)
                                .child("Ask about your draft, highlight a passage to reword or tighten, or run /proofread, /radar, /grammar, /diverge."),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(muted_fg.opacity(0.85))
                                .child("Esc returns to your draft while keeping results open beside you."),
                        )
                        .into_any_element()
                };

                let reply_actions = if !self.ai_drawer.reply_raw.trim().is_empty() && !self.ai_drawer.busy {
                    Some(
                        div()
                            .flex_shrink_0()
                            .px_2p5()
                            .py_1p5()
                            .border_t_1()
                            .border_color(border.opacity(0.5))
                            .bg(secondary.opacity(0.25))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("zen-comp-insert-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::CornerDownLeft))
                                            .tooltip("Insert latest reply at writing cursor")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.insert_ai_drawer_at_cursor(window, cx);
                                            })),
                                    )
                                    .when(has_selection, |row| {
                                        row.child(
                                            Button::new("zen-comp-replace-btn")
                                                .outline()
                                                .primary()
                                                .xsmall()
                                                .icon(Icon::new(IconName::Replace))
                                                .tooltip("Replace selected passage in draft with latest reply")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.replace_selection_with_ai_drawer(
                                                        window, cx,
                                                    );
                                                })),
                                        )
                                    })
                                    .child(
                                        Button::new("zen-comp-copy-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Copy))
                                            .tooltip("Copy latest reply to clipboard")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.copy_ai_drawer_reply(cx);
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .child(if has_selection {
                                        "Selection active"
                                    } else {
                                        "Latest reply"
                                    }),
                            ),
                    )
                } else {
                    None
                };

                let quick_row = div()
                    .flex_shrink_0()
                    .px_2p5()
                    .py_1()
                    .border_t_1()
                    .border_color(border.opacity(0.5))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("ai-drawer-proofread-btn")
                            .ghost()
                            .large()
                            .h(px(26.))
                            .px_1p5()
                            .label("Proofread")
                            .tooltip("Gentle voice-preserving flow & clarity check (/proofread)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_ai_drawer_command(
                                    "/proofread".to_string(),
                                    window,
                                    cx,
                                );
                            })),
                    )
                    .child(
                        Button::new("ai-drawer-tighten-btn")
                            .ghost()
                            .large()
                            .h(px(26.))
                            .px_1p5()
                            .label(if has_selection { "Reword" } else { "Tighten" })
                            .tooltip(if has_selection {
                                "Offer 3 crisp alternatives for the highlighted passage"
                            } else {
                                "Tighten prose and trim filler while keeping my voice"
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let cmd = if has_selection {
                                    "Offer 3 crisp, natural rewrites of my selected passage while keeping my voice."
                                } else {
                                    "Tighten the current draft for clarity and rhythm while preserving my voice."
                                };
                                this.run_ai_drawer_command(cmd.to_string(), window, cx);
                            })),
                    )
                    .child(
                        Button::new("ai-drawer-radar-btn")
                            .ghost()
                            .large()
                            .h(px(26.))
                            .px_1p5()
                            .label("Radar")
                            .tooltip("Run instant 0-tk Prose Radar (repetition, pacing, clichés)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_ai_drawer_command("/radar".to_string(), window, cx);
                            })),
                    )
                    .child(
                        Button::new("ai-drawer-continue-btn")
                            .ghost()
                            .large()
                            .h(px(26.))
                            .px_1p5()
                            .label("Continue")
                            .tooltip("Draft the next paragraph matching my draft's voice")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_ai_drawer_command(
                                    "Continue the draft naturally with one concise paragraph matching my tone and style."
                                        .to_string(),
                                    window,
                                    cx,
                                );
                            })),
                    );

                let slash_list = if !slash_matches.is_empty() {
                    Some(
                        div()
                            .relative()
                            .flex_shrink_0()
                            .w_full()
                            .border_t_1()
                            .border_color(border.opacity(0.6))
                            .bg(secondary.opacity(0.35))
                            .child(
                                div()
                                    .id("zen-comp-slash-list")
                                    .w_full()
                                    .max_h(px(176.))
                                    .overflow_y_scroll()
                                    .track_scroll(&self.ai_drawer.slash_scroll)
                                    .p_1()
                                    .pr_3()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .children(slash_matches.iter().enumerate().map(|(idx, spec)| {
                                        let selected = idx == slash_idx;
                                        let fill = if spec.needs_arg {
                                            format!("{} ", spec.cmd)
                                        } else {
                                            spec.cmd.to_string()
                                        };
                                        div()
                                            .id(SharedString::from(format!("zen-comp-slash-{idx}")))
                                            .cursor_pointer()
                                            .px_2()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(if selected {
                                                primary.opacity(0.18)
                                            } else {
                                                gpui_kit::transparent_black()
                                            })
                                            .hover(|s| s.bg(primary.opacity(0.12)))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, window, cx| {
                                                    let end_pos = fill.len();
                                                    this.ai_drawer.input.update(cx, |inp, cx| {
                                                        inp.set_value(fill.clone(), window, cx);
                                                        inp.set_selections(
                                                            vec![(end_pos..end_pos, false)],
                                                            cx,
                                                        );
                                                        inp.focus(window, cx);
                                                    });
                                                    this.on_ai_drawer_changed(cx);
                                                }),
                                            )
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_base()
                                                    .font_semibold()
                                                    .text_color(primary)
                                                    .child(spec.cmd),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_base()
                                                    .text_color(muted_fg)
                                                    .child(spec.description),
                                            )
                                    })),
                            )
                            .child(Scrollbar::vertical(&self.ai_drawer.slash_scroll)),
                    )
                } else {
                    None
                };

                let prompt_bar = div()
                    .flex_shrink_0()
                    .p_2()
                    .border_t_1()
                    .border_color(border.opacity(0.6))
                    .bg(secondary.opacity(0.3))
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                                let ks = &ev.keystroke;
                                let is_completion_chord = crate::keybindings::keystroke_matches_action(
                                    "open_predictive",
                                    ks,
                                    &this.config.keybindings,
                                );
                                if is_completion_chord {
                                    this.open_ai_drawer_completions(window, cx);
                                    cx.stop_propagation();
                                }
                            }))
                            .child(
                                Input::new(&self.ai_drawer.input)
                                    .id("zen-comp-input")
                                    .text_base(),
                            ),
                    )
                    .child(if self.ai_drawer.busy {
                        Button::new("zen-comp-stop-btn")
                            .danger()
                            .xsmall()
                            .icon(Icon::new(IconName::Square))
                            .tooltip("Stop Assistant generation (Esc)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.stop_ai_drawer(cx);
                            }))
                            .into_any_element()
                    } else {
                        Button::new("zen-comp-send-btn")
                            .outline()
                            .primary()
                            .xsmall()
                            .icon(Icon::new(IconName::Send))
                            .tooltip("Ask Assistant (Enter)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.submit_ai_drawer(window, cx);
                            }))
                            .into_any_element()
                    });

                let working_rel = self
                    .workspace
                    .editing_file
                    .as_deref()
                    .or(self.workspace.active_doc.as_deref());
                let pinned_ref_names: Vec<String> = self
                    .workspace
                    .zen_ref_tabs
                    .iter()
                    .filter(|t| {
                        t.include_in_ai
                            && !t.raw_text.trim().is_empty()
                            && !(working_rel.is_some() && t.source.workspace_rel() == working_rel)
                    })
                    .map(|t| t.source.short_label())
                    .collect();
                let pinned_refs_strip = if !pinned_ref_names.is_empty() {
                    let summary = format!("Pinned Refs (read-only): {}", pinned_ref_names.join(", "));
                    Some(
                        div()
                            .id("zen-comp-refs-strip")
                            .test_support()
                            .flex_shrink_0()
                            .px_2p5()
                            .py_1()
                            .border_t_1()
                            .border_color(border.opacity(0.4))
                            .bg(secondary.opacity(0.2))
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(Icon::new(IconName::Pin).size_3p5().text_color(primary))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .child(summary),
                            ),
                    )
                } else {
                    None
                };

                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(results_area)
                    .children(reply_actions)
                    .children(pinned_refs_strip)
                    .child(quick_row)
                    .children(slash_list)
                    .when(
                        self.ai_drawer.active_signature_help.is_some()
                            || (self.ai_drawer.completion_open
                                && !self.ai_drawer.completion_items.is_empty()),
                        |el| el.child(self.render_ai_drawer_syntax_and_completions("zen-comp", cx)),
                    )
                    .child(prompt_bar)
                    .into_any_element()
            }
        };

        div()
            .id("jinrai-ai-drawer-panel")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .border_l_1()
            .border_r_1()
            .border_color(border.opacity(0.6))
            .child(header)
            .child(body)
    }

    pub(crate) fn render_zen_redline_sheet(
        &self,
        doc_px: f32,
        doc_font_override: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let border = theme.border;
        let primary = theme.primary;
        let secondary = theme.secondary;
        let danger = theme.danger;
        let success = theme.success;

        let Some(ref st) = self.workspace.zen_redline else {
            return div().id("jinrai-zen-redline-empty").into_any_element();
        };

        let pending_ids = st.redline.pending_ids();
        let pending_total = pending_ids.len();
        let accepted_total = st.redline.accepted_count();
        let active_id = st.active_change;
        let active_pos = pending_ids
            .iter()
            .position(|&id| id == active_id)
            .map(|i| i + 1)
            .unwrap_or(1);
        let scroll = st.scroll.clone();

        // Split the lossless segment stream into visual lines/paragraphs so GPUI's StyledText
        // gives silky-smooth native word wrapping with inline strikethrough + tinted replacements.
        struct RedlinePara {
            text: String,
            highlights: Vec<(std::ops::Range<usize>, HighlightStyle)>,
            pending_ids: Vec<usize>,
            contains_active: bool,
        }

        let mut paras: Vec<RedlinePara> = vec![RedlinePara {
            text: String::new(),
            highlights: Vec::new(),
            pending_ids: Vec::new(),
            contains_active: false,
        }];

        let push_multiline_text = |paras: &mut Vec<RedlinePara>,
                                   chunk: &str,
                                   style: Option<HighlightStyle>,
                                   change_id: Option<usize>,
                                   is_active: bool| {
            for (idx, part) in chunk.split('\n').enumerate() {
                if idx > 0 {
                    paras.push(RedlinePara {
                        text: String::new(),
                        highlights: Vec::new(),
                        pending_ids: Vec::new(),
                        contains_active: false,
                    });
                }
                if !part.is_empty() {
                    let cur = paras.last_mut().unwrap();
                    let start = cur.text.len();
                    cur.text.push_str(part);
                    let end = cur.text.len();
                    if let Some(st_hl) = style {
                        cur.highlights.push((start..end, st_hl));
                    }
                    if let Some(cid) = change_id {
                        if !cur.pending_ids.contains(&cid) {
                            cur.pending_ids.push(cid);
                        }
                        if is_active {
                            cur.contains_active = true;
                        }
                    }
                }
            }
        };

        for seg in &st.redline.segments {
            match seg {
                RedlineSegment::Equal(s) => {
                    push_multiline_text(&mut paras, s, None, None, false);
                }
                RedlineSegment::Change {
                    id,
                    old,
                    new,
                    decision,
                } => match decision {
                    RedlineDecision::Accepted => {
                        push_multiline_text(&mut paras, new, None, None, false);
                    }
                    RedlineDecision::Rejected => {
                        push_multiline_text(&mut paras, old, None, None, false);
                    }
                    RedlineDecision::Pending => {
                        let is_active = *id == active_id;
                        if !old.is_empty() {
                            let del_style = HighlightStyle {
                                color: Some(muted_fg.opacity(if is_active { 0.9 } else { 0.7 })),
                                background_color: Some(
                                    danger.opacity(if is_active { 0.22 } else { 0.12 }),
                                ),
                                strikethrough: Some(StrikethroughStyle {
                                    thickness: px(1.5),
                                    color: Some(danger.opacity(0.9)),
                                }),
                                underline: if is_active {
                                    Some(UnderlineStyle {
                                        thickness: px(2.0),
                                        color: Some(primary),
                                        wavy: false,
                                    })
                                } else {
                                    None
                                },
                                ..Default::default()
                            };
                            push_multiline_text(
                                &mut paras,
                                old,
                                Some(del_style),
                                Some(*id),
                                is_active,
                            );
                        }
                        if !old.is_empty()
                            && !new.is_empty()
                            && !old.ends_with(char::is_whitespace)
                            && !new.starts_with(char::is_whitespace)
                        {
                            let cur = paras.last_mut().unwrap();
                            cur.text.push(' ');
                        }
                        if !new.is_empty() {
                            let ins_style = HighlightStyle {
                                color: Some(fg),
                                font_weight: Some(FontWeight::MEDIUM),
                                background_color: Some(
                                    success.opacity(if is_active { 0.30 } else { 0.16 }),
                                ),
                                underline: if is_active {
                                    Some(UnderlineStyle {
                                        thickness: px(2.0),
                                        color: Some(primary),
                                        wavy: false,
                                    })
                                } else {
                                    None
                                },
                                ..Default::default()
                            };
                            push_multiline_text(
                                &mut paras,
                                new,
                                Some(ins_style),
                                Some(*id),
                                is_active,
                            );
                        }
                    }
                },
            }
        }

        let active_summary = st.redline.get_change(active_id).map(|(o, n, _)| {
            let clip = |s: &str| {
                let single = s.replace('\n', " ↵ ");
                if single.chars().count() > 36 {
                    let head: String = single.chars().take(35).collect();
                    format!("{head}…")
                } else {
                    single
                }
            };
            (clip(o), clip(n))
        });

        let summary_label = if accepted_total > 0 {
            format!("Redline · {active_pos}/{pending_total} remaining ({accepted_total} accepted)")
        } else {
            format!("Redline · {active_pos}/{pending_total} remaining")
        };

        let header = div()
            .id("jinrai-zen-redline-bar")
            .test_support()
            .flex_shrink_0()
            .px_3()
            .py_1p5()
            .rounded_md()
            .bg(secondary.opacity(0.45))
            .border_1()
            .border_color(border.opacity(0.65))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(primary))
                    .child(
                        div()
                            .text_base()
                            .font_medium()
                            .text_color(fg)
                            .truncate()
                            .child(summary_label),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("zen-redline-prev-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::ArrowUp))
                            .tooltip("Previous suggestion (Shift+F8 / ↑)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.step_zen_redline(false, cx);
                            })),
                    )
                    .child(
                        Button::new("zen-redline-next-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::ArrowDown))
                            .tooltip("Next suggestion (F8 / ↓)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.step_zen_redline(true, cx);
                            })),
                    )
                    .child(
                        Button::new("zen-redline-accept-btn")
                            .outline()
                            .primary()
                            .xsmall()
                            .icon(Icon::new(IconName::Check))
                            .tooltip(sc_hint("Accept focused suggestion (Enter / Alt+Y)"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.resolve_zen_redline_active(true, window, cx);
                            })),
                    )
                    .child(
                        Button::new("zen-redline-reject-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip(sc_hint("Reject focused suggestion (Backspace / Alt+N)"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.resolve_zen_redline_active(false, window, cx);
                            })),
                    )
                    .child(
                        Button::new("zen-redline-accept-all-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::ShieldCheck))
                            .tooltip(sc_hint("Accept all remaining suggestions into draft buffer (Alt+Shift+Y)"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.accept_all_zen_redline(window, cx);
                            })),
                    )
                    .child(
                        Button::new("zen-redline-done-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::Pencil))
                            .tooltip("Return to writing, keeping accepted suggestions (Esc)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.finish_zen_redline(window, cx);
                            })),
                    ),
            );

        let mut prose_col = div()
            .id("jinrai-zen-redline-body")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .px_2()
            .py_2()
            .flex()
            .flex_col()
            .gap_2()
            .text_size(px(doc_px));
        if let Some(fam) = doc_font_override {
            prose_col = prose_col.font_family(fam);
        }

        for (p_idx, para) in paras.into_iter().enumerate() {
            if para.text.is_empty() {
                prose_col = prose_col.child(div().h(px((doc_px * 0.65).max(8.0))));
                continue;
            }
            let first_pending = para.pending_ids.first().copied();
            let is_active_para = para.contains_active;
            let styled = StyledText::new(para.text).with_highlights(para.highlights);

            let mut row = div()
                .id(("zen-redline-para", p_idx))
                .w_full()
                .px_2p5()
                .py_1()
                .rounded_md()
                .border_l_2()
                .border_color(if is_active_para {
                    primary
                } else {
                    bg
                })
                .bg(if is_active_para {
                    primary.opacity(0.05)
                } else {
                    bg
                })
                .text_color(fg)
                .line_height(px((doc_px * 1.65).max(22.0)))
                .child(styled);

            if let Some(cid) = first_pending {
                row = row.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        if let Some(ref mut rl) = this.workspace.zen_redline {
                            rl.active_change = cid;
                        }
                        window.focus(&this.workspace.zen_redline_focus, cx);
                        cx.notify();
                    }),
                );
            }
            prose_col = prose_col.child(row);

            if is_active_para && let Some((ref old_clip, ref new_clip)) = active_summary {
                let mut preview_spans = div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .overflow_hidden()
                    .text_base();
                if !old_clip.is_empty() {
                    preview_spans = preview_spans.child(
                        div()
                            .px_1p5()
                            .rounded_sm()
                            .bg(danger.opacity(0.14))
                            .text_color(muted_fg)
                            .line_through()
                            .truncate()
                            .child(old_clip.clone()),
                    );
                }
                if !old_clip.is_empty() && !new_clip.is_empty() {
                    preview_spans = preview_spans.child(
                        div().text_color(muted_fg).child("→"),
                    );
                }
                if !new_clip.is_empty() {
                    preview_spans = preview_spans.child(
                        div()
                            .px_1p5()
                            .rounded_sm()
                            .bg(success.opacity(0.20))
                            .text_color(fg)
                            .font_medium()
                            .truncate()
                            .child(new_clip.clone()),
                    );
                }

                let inline_pill = div()
                    .id("jinrai-zen-redline-active-pill")
                    .test_support()
                    .ml_3()
                    .px_2p5()
                    .py_1()
                    .rounded_md()
                    .bg(secondary.opacity(0.55))
                    .border_1()
                    .border_color(border.opacity(0.75))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(preview_spans)
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("zen-redline-pill-accept")
                                    .outline()
                                    .primary()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Check))
                                    .tooltip(sc_hint("Accept suggestion (Enter / Alt+Y)"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.resolve_zen_redline_change(active_id, true, window, cx);
                                    })),
                            )
                            .child(
                                Button::new("zen-redline-pill-reject")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip(sc_hint("Reject suggestion (Backspace / Alt+N)"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.resolve_zen_redline_change(active_id, false, window, cx);
                                    })),
                            ),
                    );
                prose_col = prose_col.child(inline_pill);
            }
        }

        div()
            .id("jinrai-zen-redline")
            .test_support()
            .track_focus(&self.workspace.zen_redline_focus)
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                if ks.modifiers.control || ks.modifiers.alt || ks.modifiers.platform {
                    return;
                }
                match ks.key.as_str() {
                    "down" | "j" => {
                        this.step_zen_redline(true, cx);
                        cx.stop_propagation();
                    }
                    "up" | "k" => {
                        this.step_zen_redline(false, cx);
                        cx.stop_propagation();
                    }
                    "enter" => {
                        this.resolve_zen_redline_active(true, window, cx);
                        cx.stop_propagation();
                    }
                    "backspace" | "delete" => {
                        this.resolve_zen_redline_active(false, window, cx);
                        cx.stop_propagation();
                    }
                    _ => {}
                }
            }))
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(prose_col)
                    .child(Scrollbar::vertical(&scroll)),
            )
            .into_any_element()
    }

    /// Truly floating (`deferred(anchored(...))`) persistent, interactive hover card for both
    /// Spelling misspellings and Grammar / Style notes.
    /// Mounted at the root overlay layer so it causes 0.0px layout shift, captures its own
    /// painted bounds so moving the pointer onto the card keeps it open, and provides 1-click
    /// fix / dictionary / mute actions directly inside the card.
    #[inline(never)]
    pub(crate) fn render_grammar_hover_popover(
        &self,
        hover: EditorHoverIssue,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let card_bounds_cell = self.prompt.grammar_hover_card_bounds.clone();
        let has_ws = self.workspace.dir.is_some();

        let pop_accent_hover = theme.accent;
        let pop_secondary = theme.secondary;
        let pop_bg = theme.background;
        let pop_border = theme.border;
        let pop_fg = theme.foreground;
        let pop_muted = theme.muted_foreground;

        let (accent, card_border, badge, tag_right, message, anchor_bounds, action_row) = match hover {
            EditorHoverIssue::Grammar {
                issue_idx,
                anchor_bounds,
                ..
            } => {
                let Some(issue) = self.prompt.grammar_issues.get(issue_idx).cloned() else {
                    return div().into_any_element();
                };
                let accent = match issue.severity {
                    GrammarSeverity::Grammar => theme.warning,
                    GrammarSeverity::Style => theme.primary,
                };
                let badge = if is_comfy_lint_rule(&issue.rule_name) {
                    issue.kind_label.clone()
                } else {
                    match issue.rule_name.as_str() {
                        RULE_PROJECT_TYPO => "Project Typo".to_string(),
                        RULE_STYLE_GUIDE => "Style Guide".to_string(),
                        RULE_ACRONYM_FIRST_USE => "Acronym".to_string(),
                        RULE_CLARITY_BLOAT => "Clarity".to_string(),
                        RULE_MARKDOWN_STRUCTURE => "Structure".to_string(),
                        RULE_WORD_ECHO => "Echo (Lexicon)".to_string(),
                        RULE_STYLE_CONSISTENCY => "Consistency".to_string(),
                        RULE_CONFUSABLE_WORD => "Confusable Word".to_string(),
                        _ => match issue.severity {
                            GrammarSeverity::Grammar => {
                                format!("Grammar ({})", self.prompt.grammar_mode.label())
                            }
                            GrammarSeverity::Style => {
                                format!("Style ({})", self.prompt.grammar_mode.label())
                            }
                        },
                    }
                };
                let mut suggestions_col = div().w_full().flex().flex_col().gap_1();
                let mut has_suggestions = false;
                for (si, sg) in issue.suggestions.iter().take(5).enumerate() {
                    has_suggestions = true;
                    let start = issue.byte_range.start;
                    let end = issue.byte_range.end;
                    let repl = sg.replacement.clone();
                    let is_primary = si == 0;
                    suggestions_col = suggestions_col.child(
                        div()
                            .id(SharedString::from(format!("hover-fix-btn-{si}")))
                            .test_support()
                            .w_full()
                            .px_2p5()
                            .py_1p5()
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(if is_primary {
                                pop_secondary
                            } else {
                                pop_bg.opacity(0.65)
                            })
                            .border_1()
                            .border_color(if is_primary {
                                accent.opacity(0.85)
                            } else {
                                pop_border
                            })
                            .hover(move |s| s.bg(pop_accent_hover).border_color(accent))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .tooltip(|window, cx| {
                                build_tooltip("Apply this suggestion", window, cx)
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.dismiss_grammar_hover(cx);
                                this.apply_grammar_replacement_range(
                                    start, end, &repl, window, cx,
                                );
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Icon::new(IconName::Check)
                                            .xsmall()
                                            .text_color(if is_primary {
                                                accent
                                            } else {
                                                pop_muted
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_base()
                                            .when(is_primary, |d| d.font_semibold())
                                            .text_color(pop_fg)
                                            .child(sg.label.clone()),
                                    ),
                            )
                            .when(is_primary, |el| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(accent)
                                        .child("Apply"),
                                )
                            }),
                    );
                }
                let mut util_row = div().flex().flex_wrap().items_center().gap_1p5();
                if issue.rule_name == RULE_WORD_ECHO {
                    let echo_pos = issue.byte_range.start;
                    util_row = util_row.child(
                        Button::new("hover-lexicon-btn")
                            .outline()
                            .small()
                            .label("Lexicon")
                            .tooltip(sc_hint("Open synonyms in Lexicon (Alt+L)"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.dismiss_grammar_hover(cx);
                                this.prompt.input.update(cx, |ed, cx| {
                                    ed.set_selections(vec![(echo_pos..echo_pos, false)], cx);
                                });
                                this.open_lexicon_at_cursor(window, cx);
                            })),
                    );
                }
                let mute_rule = issue.rule_name.clone();
                util_row = util_row.child(
                    Button::new("hover-mute-rule-btn")
                        .outline()
                        .small()
                        .label("Mute Rule")
                        .tooltip(format!("Mute grammar rule `{}`", issue.rule_name))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.dismiss_grammar_hover(cx);
                            this.ignore_grammar_rule(&mute_rule, cx);
                        })),
                );
                let mut body = div().w_full().flex().flex_col().gap_1p5();
                if has_suggestions {
                    body = body
                        .child(suggestions_col)
                        .child(div().w_full().h(px(1.)).bg(pop_border.opacity(0.65)));
                }
                body = body.child(util_row);
                (
                    accent,
                    accent.opacity(0.65),
                    badge,
                    issue.rule_name.clone(),
                    issue.message.clone(),
                    anchor_bounds,
                    body,
                )
            }
            EditorHoverIssue::Spelling {
                byte_range,
                word,
                suggestions,
                anchor_bounds,
            } => {
                // Keep only the Spelling title red (matching the red squiggle underline);
                // keep the card border, suggestion row border, check icon, and Apply label calm
                // so spelling fixes don't look like a destructive warning.
                let title_accent = theme.danger;
                let action_accent = theme.primary;
                let mut suggestions_col = div().w_full().flex().flex_col().gap_1();
                let mut has_suggestions = false;
                for (si, sugg) in suggestions.iter().take(5).enumerate() {
                    has_suggestions = true;
                    let start = byte_range.start;
                    let end = byte_range.end;
                    let repl = sugg.clone();
                    let is_primary = si == 0;
                    let tip = format!("Replace “{word}” with “{sugg}”");
                    suggestions_col = suggestions_col.child(
                        div()
                            .id(SharedString::from(format!("hover-spell-fix-{si}")))
                            .test_support()
                            .w_full()
                            .px_2p5()
                            .py_1p5()
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(if is_primary {
                                pop_secondary
                            } else {
                                pop_bg.opacity(0.65)
                            })
                            .border_1()
                            .border_color(if is_primary {
                                action_accent.opacity(0.55)
                            } else {
                                pop_border
                            })
                            .hover(move |s| s.bg(pop_accent_hover).border_color(action_accent))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .tooltip(move |window, cx| build_tooltip(&tip, window, cx))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.dismiss_grammar_hover(cx);
                                this.apply_grammar_replacement_range(
                                    start, end, &repl, window, cx,
                                );
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Icon::new(IconName::Check)
                                            .xsmall()
                                            .text_color(if is_primary {
                                                action_accent
                                            } else {
                                                pop_muted
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_base()
                                            .when(is_primary, |d| d.font_semibold())
                                            .text_color(pop_fg)
                                            .child(sugg.clone()),
                                    ),
                            )
                            .when(is_primary, |el| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(action_accent)
                                        .child("Apply"),
                                )
                            }),
                    );
                }
                let mut util_row = div().flex().flex_wrap().items_center().gap_1p5();
                if has_ws {
                    let w_proj = word.clone();
                    util_row = util_row.child(
                        Button::new("hover-spell-project-dict")
                            .outline()
                            .small()
                            .label("+ Project Dict")
                            .tooltip("Add word to Project Dictionary (.jinrai/dictionary.txt)")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.dismiss_grammar_hover(cx);
                                this.learn_workspace_word_string(&w_proj, cx);
                            })),
                    );
                }
                let w_glob = word.clone();
                util_row = util_row.child(
                    Button::new("hover-spell-global-dict")
                        .outline()
                        .small()
                        .label("+ Global Dict")
                        .tooltip("Add word to Global Dictionary")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.dismiss_grammar_hover(cx);
                            this.learn_word_string(&w_glob, cx);
                        })),
                );
                let w_ign = word.clone();
                util_row = util_row.child(
                    Button::new("hover-spell-ignore-session")
                        .outline()
                        .small()
                        .label("Ignore")
                        .tooltip("Ignore this word for the current session")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.dismiss_grammar_hover(cx);
                            this.ignore_session_word_string(&w_ign, cx);
                        })),
                );
                let mut body = div().w_full().flex().flex_col().gap_1p5();
                if has_suggestions {
                    body = body
                        .child(suggestions_col)
                        .child(div().w_full().h(px(1.)).bg(pop_border.opacity(0.65)));
                }
                body = body.child(util_row);
                let msg = if suggestions.is_empty() {
                    format!("“{word}” is not in your dictionary.")
                } else {
                    format!("Possible misspelling of “{word}”.")
                };
                (
                    title_accent,
                    pop_border,
                    "Spelling".to_string(),
                    word,
                    msg,
                    anchor_bounds,
                    body,
                )
            }
        };

        let anchor_pos = point(
            anchor_bounds.origin.x,
            (anchor_bounds.origin.y - px(4.)).max(px(8.)),
        );

        deferred(
            anchored()
                .position(anchor_pos)
                .anchor(Anchor::BottomLeft)
                .snap_to_window_with_margin(px(8.))
                .child(
                    div()
                        .id("jinrai-grammar-hover-popover")
                        .test_support()
                        .occlude()
                        .on_prepaint(move |bounds, _window, _cx| {
                            card_bounds_cell.set(bounds);
                        })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
                        .on_scroll(|_, _, cx| cx.stop_propagation())
                        .max_w(px(420.))
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(theme.popover)
                        .border_1()
                        .border_color(card_border)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(accent)
                                                .child(badge),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .text_color(theme.muted_foreground)
                                                .child(tag_right),
                                        ),
                                )
                                .child(
                                    Button::new("hover-popover-close-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::X))
                                        .tooltip("Dismiss (Esc)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.dismiss_grammar_hover(cx);
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.foreground)
                                .child(message),
                        )
                        .child(action_row),
                ),
        )
        .with_priority(3)
        .into_any_element()
    }

    #[inline(never)]
    pub(crate) fn render_zen_footer_bar(
        &self,
        is_vim_cmd: bool,
        vim_badge_text: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let secondary = theme.secondary;
        let border = theme.border;
        let primary = theme.primary;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        div()
            .flex_shrink_0()
            .min_h(px(32.))
            .px_4()
            .py_1()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x_3()
            .gap_y_1()
            .bg(secondary.opacity(0.55))
            .border_t_1()
            .border_color(border.opacity(0.55))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(self.prompt.vim_enabled, |el| {
                        el.child(if is_vim_cmd {
                            div()
                                .w(px(260.))
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_base()
                                        .font_family(theme.mono_font_family.clone())
                                        .font_bold()
                                        .text_color(primary)
                                        .child(":"),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.prompt.vim_cmd_input)
                                            .id("zen-vim-cmd-input")
                                            .aria_label("Vim Ex command")
                                            .text_base(),
                                    ),
                                )
                                .into_any_element()
                        } else {
                            div()
                                .flex_shrink_0()
                                .text_base()
                                .font_family(theme.mono_font_family.clone())
                                .font_semibold()
                                .text_color(primary)
                                .child(vim_badge_text)
                                .into_any_element()
                        })
                    })
                    .child(
                        div()
                            .id("jinrai-zen-status")
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .text_base()
                            .text_color(fg.opacity(0.84))
                            .truncate()
                            .child(sc_hint(&self.status_text)),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .when(self.prompt.last_underline_count > 0, |row| {
                        let total_notes = self.prompt.last_underline_count;
                        let note_lbl = if total_notes == 1 {
                            "1 note".to_string()
                        } else {
                            format!("{total_notes} notes")
                        };
                        row.child(
                            div()
                                .id("zen-issues-pill")
                                .test_support()
                                .cursor_pointer()
                                .px_1p5()
                                .py(px(1.))
                                .rounded_sm()
                                .border_1()
                                .border_color(theme.warning.opacity(0.45))
                                .text_base()
                                .text_color(theme.warning)
                                .hover(|s| s.border_color(primary))
                                .tooltip(|window, cx| {
                                    build_tooltip(
                                        sc_hint("Spelling & grammar notes\nF8 next • Shift+F8 prev • Ctrl+Space fix\nVim: ]s / [s / z= / zg"),
                                        window,
                                        cx,
                                    )
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.jump_to_writing_issue(true, window, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(|this, _, window, cx| {
                                        this.jump_to_writing_issue(false, window, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(note_lbl),
                        )
                    })
                    .when(self.prompt.grammar_enabled, |row| {
                        let mode_lbl = self.prompt.grammar_mode.label().to_string();
                        row.child(
                            div()
                                .id("zen-grammar-pill")
                                .test_support()
                                .cursor_pointer()
                                .px_1p5()
                                .py(px(1.))
                                .rounded_sm()
                                .border_1()
                                .border_color(border)
                                .text_base()
                                .text_color(muted_fg)
                                .hover(|s| s.border_color(primary))
                                .tooltip(|window, cx| {
                                    build_tooltip(
                                        sc_hint("Grammar mode — click or Alt+Shift+M\nLight • Standard • Strict"),
                                        window,
                                        cx,
                                    )
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.cycle_grammar_mode(cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(|this, _, _, cx| {
                                        this.cycle_grammar_mode(cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(mode_lbl),
                        )
                    })
                    .child({
                        let mut btn = Button::new("zen-preflight-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::ShieldCheck))
                            .tooltip("Pre-Flight Proofread Checklist (/preflight — 0-tk local audit)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.prompt.preflight_open {
                                    this.prompt.preflight_open = false;
                                    cx.notify();
                                } else {
                                    this.run_preflight_check(false, window, cx);
                                }
                            }));
                        if self.prompt.preflight_open {
                            btn = btn.primary();
                        }
                        btn
                    })
                    .child({
                        let btn = Button::new("zen-vim-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::Terminal))
                            .tooltip(sc_hint("Prompt Vim mode (Alt+Shift+V)\n]s/[s issues • z= fix • zg learn • K Lexicon"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_vim_mode(window, cx);
                            }));
                        if self.prompt.vim_enabled {
                            btn.primary()
                        } else {
                            btn
                        }
                    })
                    .child({
                        let btn = Button::new("zen-spell-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::SpellCheck))
                            .tooltip(sc_hint("Live Hunspell spellcheck (Alt+Shift+S)\nF8 jump • Ctrl+Space fix"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_spellcheck(cx);
                            }));
                        if self.prompt.spell_enabled {
                            btn.primary()
                        } else {
                            btn
                        }
                    })
                    .child({
                        let g_tip = sc_hint(&if self.prompt.grammar_enabled {
                            format!(
                                "Grammar ON ({} • {})\nAlt+Shift+G toggle • Alt+Shift+M cycle mode",
                                self.prompt.grammar_mode.label(),
                                self.prompt.grammar_dialect.label()
                            )
                        } else {
                            format!(
                                "Quiet local Grammar check (OFF • {})\nAlt+Shift+G toggle • Alt+Shift+M cycle mode",
                                self.prompt.grammar_mode.label()
                            )
                        });
                        let btn = Button::new("zen-grammar-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::Feather))
                            .tooltip(g_tip)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_grammar(cx);
                            }));
                        if self.prompt.grammar_enabled {
                            btn.primary()
                        } else {
                            btn
                        }
                    })
                    .child({
                        let ac_tip = if self.prompt.autocorrect_enabled {
                            "Safe Auto-Correct ON\nFixes typos on Space • Backspace undoes"
                        } else {
                            "Safe Auto-Correct (OFF)\nFixes typos on Space • Backspace undoes"
                        };
                        let btn = Button::new("zen-autocorrect-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::Replace))
                            .tooltip(ac_tip)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_autocorrect(cx);
                                this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                            }));
                        if self.prompt.autocorrect_enabled {
                            btn.primary()
                        } else {
                            btn
                        }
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
            )
            .into_any_element()
    }

    #[inline(never)]
    pub(crate) fn render_zen_strips(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut strips: Vec<AnyElement> = Vec::new();
        if let Some(pending) = self.current_pending_ws_approval().cloned() {
            let theme = cx.theme();
            let primary = theme.primary;
            let fg = theme.foreground;
            let total = self.workspace.pending_approvals.len();
            let pos = self.workspace.pending_idx + 1;
            let title_lbl = if total > 1 {
                format!(
                    "Proposed edits ({pos} of {total}): {} (+{} / -{})",
                    pending.rel_path, pending.diff.added, pending.diff.removed
                )
            } else {
                format!(
                    "Proposed edit: {} (+{} / -{})",
                    pending.rel_path, pending.diff.added, pending.diff.removed
                )
            };
            strips.push(
                div()
                    .id("jinrai-zen-approval-bar")
                    .test_support()
                    .flex_shrink_0()
                    .w_full()
                    .px_4()
                    .py_2()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .bg(theme.title_bar)
                    .border_b_1()
                    .border_color(primary)
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(fg)
                            .child(title_lbl),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("zen-reject-btn")
                                    .outline()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .icon(Icon::new(IconName::X))
                                    .label(sc_hint("Reject (Alt+N)"))
                                    .tooltip(sc_hint("Reject pending Workspace file edit (Alt+N)"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.resolve_pending_ws_approval(false, Some(window), cx);
                                    })),
                            )
                            .child(
                                Button::new("zen-approve-btn")
                                    .primary()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .icon(Icon::new(IconName::Check))
                                    .label(sc_hint("Approve (Alt+Y)"))
                                    .tooltip(sc_hint(
                                        "Apply pending Workspace file edit to disk (Alt+Y)",
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.resolve_pending_ws_approval(true, Some(window), cx);
                                    })),
                            )
                            .when(total > 1, |row| {
                                row.child(
                                    Button::new("zen-approve-all-btn")
                                        .primary()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .label(format!("Approve All ({total})"))
                                        .tooltip(sc_hint(
                                            "Approve and apply all queued Workspace file edits (Alt+Shift+Y)",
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
                    .into_any_element(),
            );
        }
        if self.prompt.triage_open {
            strips.push(self.render_triage_walk_bar(cx));
        }
        if self.prompt.preflight_open {
            strips.push(self.render_preflight_strip(cx));
        }
        strips
    }

    /// Phase 1.1A #15: Compact docked Triage Walk Bar (`F8` / `Shift+F8` / `]s` / `[s`).
    #[inline(never)]
    pub(crate) fn render_triage_walk_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let Some((idx, total, issue)) = self.current_triage_issue(cx) else {
            return div().into_any_element();
        };
        let badge = match issue.rule_name.as_str() {
            RULE_PROJECT_TYPO => "Project Typo",
            RULE_STYLE_GUIDE => "Style Guide",
            RULE_ACRONYM_FIRST_USE => "Acronym",
            RULE_CLARITY_BLOAT => "Clarity",
            RULE_MARKDOWN_STRUCTURE => "Structure",
            RULE_WORD_ECHO => "Echo",
            RULE_STYLE_CONSISTENCY => "Consistency",
            RULE_CONFUSABLE_WORD => "Confusable",
            "Spelling" => "Spelling",
            _ => "Grammar",
        };
        let accent = if issue.is_project_typo || issue.is_spelling {
            theme.danger
        } else {
            theme.warning
        };
        let has_ws = self.workspace.dir.is_some();
        let show_mute = issue.rule_name != "Spelling";
        let is_focused = self.prompt.triage_focused;

        let mut actions = div().flex().flex_wrap().items_center().gap_1();
        for (si, sug) in issue.suggestions.iter().take(3).enumerate() {
            let lbl = if sug.is_empty() {
                format!("[{}] Remove", si + 1)
            } else {
                format!("[{}] {sug}", si + 1)
            };
            actions = actions.child(
                Button::new(SharedString::from(format!("triage-fix-{si}")))
                    .outline()
                    .small()
                    .label(lbl)
                    .tooltip(format!("Apply suggestion {} (press {} in Triage mode)", si + 1, si + 1))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.triage_apply_suggestion(si, window, cx);
                    })),
            );
        }
        if issue.is_spelling {
            if has_ws {
                actions = actions.child(
                    Button::new("triage-dict-ws")
                        .outline()
                        .small()
                        .label("[d] Proj Dict")
                        .tooltip("Add to Workspace dictionary .jinrai/dictionary.txt (key d)")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.triage_learn_workspace(window, cx);
                        })),
                );
            }
            actions = actions
                .child(
                    Button::new("triage-dict-global")
                        .outline()
                        .small()
                        .label("[D] Global")
                        .tooltip("Add to Global personal dictionary (key Shift+D)")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.triage_learn_global(window, cx);
                        })),
                )
                .child(
                    Button::new("triage-ignore-session")
                        .outline()
                        .small()
                        .label("[i] Ignore")
                        .tooltip("Ignore for this session only (key i)")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.triage_ignore_session(window, cx);
                        })),
                );
        }
        if show_mute {
            actions = actions.child(
                Button::new("triage-mute-rule")
                    .outline()
                    .small()
                    .label("[r] Mute")
                    .tooltip(format!("Mute rule `{}` (key r)", issue.rule_name))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.triage_mute_rule(window, cx);
                    })),
            );
        }
        actions = actions
            .child(
                Button::new("triage-lexicon")
                    .outline()
                    .small()
                    .label("[l] Lexicon")
                    .tooltip(sc_hint("Open word in Lexicon (Alt+L / key l)"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.triage_open_lexicon(window, cx);
                    })),
            )
            .child(
                Button::new("triage-ask-ai")
                    .outline()
                    .small()
                    .label("[a] Smart Rewrite")
                    .tooltip("Open Companion to rewrite this sentence (key a)")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.triage_ask_ai_sentence(window, cx);
                    })),
            )
            .child(
                Button::new("triage-edit-btn")
                    .outline()
                    .small()
                    .label("[e] Edit")
                    .tooltip("Return cursor to editor to edit manually (key e / Enter / Esc)")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_triage_bar(window, cx);
                    })),
            );

        let bar_border = if is_focused {
            theme.primary
        } else {
            accent.opacity(0.55)
        };
        let mut bar = div()
            .id("jinrai-triage-bar")
            .test_support()
            .track_focus(&self.prompt.triage_focus)
            .flex_shrink_0()
            .w_full()
            .px_2p5()
            .py_1p5()
            .rounded_sm()
            .bg(if is_focused {
                theme.primary.opacity(0.08)
            } else {
                theme.title_bar
            })
            .border_color(bar_border)
            .flex()
            .flex_col()
            .gap_1()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.prompt.triage_focus, cx);
                    cx.notify();
                }),
            );
        bar = if is_focused { bar.border_2() } else { bar.border_1() };
        bar.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .id("jinrai-triage-focus-pill")
                                .test_support()
                                .flex_shrink_0()
                                .px_1p5()
                                .py(px(1.))
                                .rounded_sm()
                                .bg(if is_focused {
                                    theme.primary
                                } else {
                                    theme.secondary
                                })
                                .text_base()
                                .font_semibold()
                                .text_color(if is_focused {
                                    theme.primary_foreground
                                } else {
                                    theme.muted_foreground
                                })
                                .child(if is_focused {
                                    "TRIAGE KEYS"
                                } else {
                                    "F8 / Click for keys"
                                }),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .px_1p5()
                                .py(px(1.))
                                .rounded_sm()
                                .bg(accent.opacity(0.16))
                                .text_base()
                                .font_semibold()
                                .text_color(accent)
                                .child(format!("[{}/{}] {badge}", idx + 1, total)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_base()
                                .text_color(theme.foreground)
                                .child(issue.message.clone()),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("triage-prev-btn")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::ChevronUp))
                                .tooltip("Previous writing note (Shift+F8 / p / ←)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.triage_step(false, true, window, cx);
                                })),
                        )
                        .child(
                            Button::new("triage-next-btn")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::ChevronDown))
                                .tooltip("Next writing note (F8 / n / →)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.triage_step(true, true, window, cx);
                                })),
                        )
                        .child(
                            Button::new("triage-close-btn")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::X))
                                .tooltip("Close Triage Walk Bar & return to editor (Esc / e)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_triage_bar(window, cx);
                                })),
                        ),
                ),
        )
        .child(actions)
        .into_any_element()
    }

    /// Phase 1.1A #18: Compact instant 0-tk Pre-Flight Proofread Checklist strip (`/preflight`).
    #[inline(never)]
    pub(crate) fn render_preflight_strip(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let Some(ref report) = self.prompt.preflight_report else {
            return div().into_any_element();
        };
        let is_clean = report.counts.total() == 0;
        let border_col = if is_clean {
            theme.primary.opacity(0.6)
        } else {
            theme.warning.opacity(0.65)
        };
        let mut list = div()
            .id("jinrai-preflight-items")
            .flex()
            .flex_col()
            .gap_1()
            .max_h(px(148.))
            .overflow_y_scroll();

        if is_clean {
            list = list.child(
                div()
                    .px_2()
                    .py_1()
                    .text_base()
                    .text_color(theme.primary)
                    .child("All clear — 0 issues detected. Ready to publish or export!"),
            );
        } else {
            for (idx, item) in report.items.iter().take(24).enumerate() {
                let sug_txt = item
                    .suggestion
                    .as_deref()
                    .map(|s| format!(" → {s}"))
                    .unwrap_or_default();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("preflight-item-{idx}")))
                        .test_support()
                        .cursor_pointer()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border.opacity(0.65))
                        .hover(|s| s.bg(theme.list_hover).border_color(theme.primary))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.jump_to_preflight_item(idx, window, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_base()
                                .text_color(theme.foreground)
                                .child(format!(
                                    "L{} · [{}] {}{sug_txt}",
                                    item.line, item.category, item.message
                                )),
                        ),
                );
            }
        }

        div()
            .id("jinrai-preflight-strip")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .px_2p5()
            .py_1p5()
            .rounded_sm()
            .bg(theme.title_bar)
            .border_1()
            .border_color(border_col)
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child(format!(
                                "Pre-Flight ({}): {}",
                                report.doc_label,
                                report.counts.summary_strip()
                            )),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("preflight-refresh-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::RefreshCw))
                                    .tooltip("Re-run Pre-Flight Proofread Checklist")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.run_preflight_check(false, window, cx);
                                    })),
                            )
                            .child(
                                Button::new("preflight-close-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Close Pre-Flight Checklist (Esc)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.prompt.preflight_open = false;
                                        this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(list)
            .into_any_element()
    }

    /// Phase 1.2: Rust-Validated LLM Action Bar for 1-click confirmed assistant commands
    /// (such as file-writing `/export` or `/moodboard`).
    #[inline(never)]
    /// Option A: Horizontal Function Signature Bar docked inside the top border of Prompt.
    /// Zero Prompt panel height shift (0 px CLS) and NEVER vanishes while armed, so dropping into
    /// Line 1 of Prompt below it never feels like a cancel.
    pub(crate) fn render_prompt_armed_function_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(ref act) = self.prompt.armed_action else {
            return div().into_any_element();
        };
        let theme = cx.theme();
        let border = theme.border;
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let primary = theme.primary;
        let accent = theme.accent;

        let in_bar = act.focused_slot.is_some();
        let mut param_row = div()
            .id("jinrai-command-param-list")
            .test_support()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_1p5();

        let mut hidden_default_count = 0usize;
        for (slot_idx, param) in act.params.iter().enumerate() {
            let is_focused = act.focused_slot == Some(slot_idx);
            let has_val = param.value.is_some();
            // When focus has dropped to Prompt below, collapse unset `✦` parameters so skipped
            // defaults don't waste horizontal space or wrap onto a second line!
            if !in_bar && !has_val {
                hidden_default_count += 1;
                continue;
            }
            let val_display = param
                .value
                .as_deref()
                .unwrap_or(if param.required { "required" } else { "✦" })
                .to_string();
            let img_thumb_path: Option<PathBuf> = if param.kind == ParamKind::ComfyImage {
                param
                    .value
                    .as_deref()
                    .and_then(|hint| {
                        find_session_image_by_hint(hint, &self.prompt.session_images)
                            .map(|d| PathBuf::from(&d.path))
                            .filter(|p| p.is_file())
                    })
                    .or_else(|| self.resolve_target_active_image())
            } else {
                None
            };
            let tip = format!(
                "{}: {}\nSpace/↓/type pick · ←/→/Tab move · Backspace reset · Enter prompt/run · Esc cancel",
                param.name, param.hint
            );
            let bounds_cell = act.slot_bounds.get(slot_idx).cloned();

            let mut trigger = div()
                .id(("jinrai-action-param-slot", slot_idx))
                .test_support()
                .flex_shrink_0()
                .px_2()
                .py_0p5()
                .rounded_sm()
                .cursor_pointer()
                .border_1()
                .border_color(if is_focused {
                    primary
                } else if has_val {
                    border.opacity(0.85)
                } else {
                    border.opacity(0.32)
                })
                .bg(if is_focused {
                    accent.opacity(0.45)
                } else {
                    gpui_kit::gpui::transparent_black()
                })
                .hover(move |s| s.border_color(primary.opacity(0.6)))
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .whitespace_nowrap()
                .tooltip(move |window, cx| build_tooltip(&tip, window, cx))
                .on_prepaint(move |b, _, _| {
                    if let Some(ref cell) = bounds_cell {
                        cell.set(b);
                    }
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.open_armed_action_dropdown(slot_idx, "", window, cx);
                        cx.stop_propagation();
                    }),
                )
                .child(
                    div()
                        .text_base()
                        .text_color(muted)
                        .child(format!("{}:", param.name)),
                );

            if let Some(thumb) = img_thumb_path {
                trigger = trigger.child(
                    img(thumb)
                        .w(rems(1.35))
                        .h(rems(1.35))
                        .flex_shrink_0()
                        .rounded_sm()
                        .object_fit(gpui_kit::gpui::ObjectFit::Cover),
                );
            }

            trigger = trigger.child(
                div()
                    .text_base()
                    .font_medium()
                    .text_color(if has_val || is_focused {
                        fg
                    } else if param.required {
                        primary
                    } else {
                        muted.opacity(0.75)
                    })
                    .child(val_display),
            );

            param_row = param_row.child(trigger);
            if param.kind == ParamKind::ComfyImage {
                param_row = param_row.child(
                    Button::new(("jinrai-action-ext-img-btn", slot_idx))
                        .outline()
                        .xsmall()
                        .icon(Icon::new(IconName::FolderOpen))
                        .tooltip("Choose external image from disk")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.prompt_pick_external_image_for_armed_slot(slot_idx, window, cx);
                        })),
                );
            }
        }

        if !in_bar && hidden_default_count > 0 {
            param_row = param_row.child(
                div()
                    .id("command-params-expand-btn")
                    .test_support()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .border_1()
                    .border_color(border.opacity(0.35))
                    .hover(move |s| s.border_color(primary.opacity(0.6)))
                    .text_base()
                    .text_color(muted)
                    .tooltip(|window, cx| {
                        build_tooltip("Edit optional parameters (Shift+Tab)", window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.focus_armed_action_row(Some(0), window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child("+ params"),
            );
        }

        let confirm_focused = act.focused_slot == Some(act.params.len());
        let confirm_label = if !in_bar && act.takes_prompt_body {
            "Run · Ctrl+Enter"
        } else if act.takes_prompt_body {
            "Prompt ↵"
        } else {
            "Run ↵"
        };
        let confirm_tip = if !in_bar && act.takes_prompt_body {
            "Type your prompt below & press Ctrl+Enter (or click here to run · Shift+Tab edits params · Esc cancels)"
        } else if act.takes_prompt_body {
            "Move cursor to Prompt below (Enter here or Ctrl+Enter anywhere)"
        } else {
            "Run command now (Enter here or Ctrl+Enter anywhere)"
        };

        div()
            .id("jinrai-armed-function-bar")
            .test_support()
            .w_full()
            .flex_shrink_0()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(if in_bar {
                primary.opacity(0.5)
            } else {
                border.opacity(0.75)
            })
            .bg(if in_bar {
                accent.opacity(0.24)
            } else {
                accent.opacity(0.12)
            })
            .track_focus(&self.prompt.armed_action_focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.handle_armed_action_keydown(ev, window, cx);
            }))
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_family(theme.mono_font_family.clone())
                    .text_base()
                    .font_semibold()
                    .text_color(primary)
                    .child(act.cmd),
            )
            .child(param_row)
            .child(
                div()
                    .id("command-params-run-btn")
                    .test_support()
                    .flex_shrink_0()
                    .px_2()
                    .py_0p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .border_1()
                    .border_color(if confirm_focused {
                        primary
                    } else {
                        primary.opacity(0.55)
                    })
                    .bg(if confirm_focused {
                        primary
                    } else {
                        accent.opacity(0.35)
                    })
                    .hover(move |s| s.border_color(primary))
                    .whitespace_nowrap()
                    .text_base()
                    .font_semibold()
                    .text_color(if confirm_focused {
                        theme.primary_foreground
                    } else {
                        primary
                    })
                    .tooltip(move |window, cx| build_tooltip(confirm_tip, window, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            if !in_bar {
                                this.execute_armed_action(window, cx);
                            } else {
                                this.confirm_armed_action_bar(window, cx);
                            }
                            cx.stop_propagation();
                        }),
                    )
                    .child(confirm_label),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("command-params-back-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::ArrowLeft))
                            .tooltip("Switch command (Ctrl+K)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_command_palette(window, cx);
                            })),
                    )
                    .child(
                        Button::new("command-params-disarm-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip("Cancel command (Esc)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.disarm_action_row(window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    pub(crate) fn render_llm_actions_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.results.pending_llm_actions.is_empty() {
            return div().into_any_element();
        }
        let theme = cx.theme();
        let primary = theme.primary;
        let mut actions_row = div().flex().flex_wrap().items_center().gap_1p5().flex_1().min_w_0();
        for (idx, act) in self.results.pending_llm_actions.iter().enumerate() {
            let act_clone = act.clone();
            actions_row = actions_row.child(
                Button::new(SharedString::from(format!("llm-action-run-{idx}")))
                    .primary()
                    .small()
                    .icon(Icon::new(IconName::Play))
                    .label(format!("Run {}", act.command_line))
                    .tooltip("Execute this validated Jinrai command")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.execute_validated_llm_action(&act_clone, Some(window), cx);
                        if idx < this.results.pending_llm_actions.len() {
                            this.results.pending_llm_actions.remove(idx);
                        }
                        cx.notify();
                    })),
            );
        }

        div()
            .id("jinrai-llm-actions-bar")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .px_2p5()
            .py_1()
            .rounded_sm()
            .bg(theme.title_bar)
            .border_1()
            .border_color(primary.opacity(0.6))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex_shrink_0()
                    .text_base()
                    .font_semibold()
                    .text_color(primary)
                    .child("Smart Action:"),
            )
            .child(actions_row)
            .child(
                Button::new("llm-actions-dismiss-btn")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::X))
                    .tooltip("Dismiss suggested actions")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.results.pending_llm_actions.clear();
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// Phase 1.2: Shared Typed Command Signature Help Strip + Dataspace/Parameter Completions
    /// for both the floating `Alt+I` AI / Prompt Popover (`ai-drawer`) and Zen AI Companion (`zen-comp`).
    #[inline(never)]
    pub(crate) fn render_ai_drawer_syntax_and_completions(
        &self,
        id_prefix: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let primary = theme.primary;
        let border = theme.border;
        let muted = theme.muted_foreground;
        let fg = theme.foreground;

        let mut container = div()
            .flex_shrink_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_1();

        if let Some(ref sig) = self.ai_drawer.active_signature_help {
            let mut sig_row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .px_1p5()
                        .py_0p5()
                        .rounded_sm()
                        .bg(primary.opacity(0.16))
                        .text_base()
                        .font_semibold()
                        .text_color(primary)
                        .child(sig.cmd),
                );
            for (label, is_active, is_provided) in &sig.param_chips {
                let chip_text = if *is_provided {
                    format!("✓ {label}")
                } else {
                    label.clone()
                };
                sig_row = sig_row.child(
                    div()
                        .px_1p5()
                        .py_0p5()
                        .rounded_sm()
                        .border_1()
                        .border_color(if *is_active {
                            primary
                        } else {
                            border.opacity(0.6)
                        })
                        .bg(if *is_active {
                            primary.opacity(0.14)
                        } else {
                            theme.background
                        })
                        .text_base()
                        .text_color(if *is_active {
                            fg
                        } else if *is_provided {
                            muted.opacity(0.75)
                        } else {
                            muted
                        })
                        .child(chip_text),
                );
            }

            let mut quick_chips = div().flex().flex_wrap().items_center().gap_1();
            for (idx, item) in sig.completions.iter().take(5).enumerate() {
                let full = item.full_text.clone();
                let cur_after = item.cursor_after;
                let lbl = item.label.clone();
                quick_chips = quick_chips.child(
                    Button::new(SharedString::from(format!("{id_prefix}-sig-chip-{idx}")))
                        .outline()
                        .small()
                        .label(lbl)
                        .tooltip(sc_hint("Click or press Ctrl+Space to insert"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.accept_ai_drawer_completion_text(
                                full.clone(),
                                cur_after,
                                window,
                                cx,
                            );
                        })),
                );
            }

            container = container.child(
                div()
                    .id(SharedString::from(format!("{id_prefix}-cmd-sig-bar")))
                    .test_support()
                    .w_full()
                    .px_2p5()
                    .py_1()
                    .rounded_sm()
                    .bg(theme.title_bar)
                    .border_1()
                    .border_color(primary.opacity(0.55))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(sig_row)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_base()
                                    .text_color(muted)
                                    .child(sig.active_hint.clone()),
                            ),
                    )
                    .when(!sig.completions.is_empty(), |el| el.child(quick_chips)),
            );
        }

        if self.ai_drawer.completion_open && !self.ai_drawer.completion_items.is_empty() {
            let sel_idx = self
                .ai_drawer
                .completion_idx
                .min(self.ai_drawer.completion_items.len().saturating_sub(1));
            let mut list = div()
                .id(SharedString::from(format!("{id_prefix}-completions-menu")))
                .test_support()
                .w_full()
                .max_h(px(196.))
                .overflow_y_scroll()
                .track_scroll(&self.ai_drawer.completion_scroll)
                .p_1()
                .pr_3()
                .flex()
                .flex_col()
                .gap(px(2.));
            for (idx, item) in self.ai_drawer.completion_items.iter().enumerate() {
                let is_sel = idx == sel_idx;
                let badge = item.badge();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("{id_prefix}-comp-item-{idx}")))
                        .test_support()
                        .flex_shrink_0()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(if is_sel {
                            primary.opacity(0.18)
                        } else {
                            theme.secondary
                        })
                        .hover(|s| s.bg(primary.opacity(0.12)))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.accept_ai_drawer_completion(idx, window, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_base()
                                .font_family(theme.mono_font_family.clone())
                                .text_color(if is_sel { primary } else { fg })
                                .child(item.label.clone()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .px_1p5()
                                .py(px(0.5))
                                .rounded_sm()
                                .bg(theme.background)
                                .border_1()
                                .border_color(border)
                                .text_base()
                                .text_color(muted)
                                .child(badge),
                        ),
                );
            }
            container = container.child(
                div()
                    .relative()
                    .w_full()
                    .rounded_md()
                    .bg(theme.secondary)
                    .border_1()
                    .border_color(primary.opacity(0.55))
                    .child(list)
                    .child(Scrollbar::vertical(&self.ai_drawer.completion_scroll)),
            );
        }

        container.into_any_element()
    }

}
