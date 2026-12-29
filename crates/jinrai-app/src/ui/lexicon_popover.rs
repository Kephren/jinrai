use crate::keybindings::LEXICON_COLS;
use crate::*;

impl JinraiApp {
    /// Updates `Alt+L` popover dimensions during a top, right, or top-right resize drag
    /// while keeping the bottom-left corner locked above the prompt cursor.
    pub(crate) fn handle_lexicon_resize_move(
        &mut self,
        ev: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((edge, start_pos, start_w, start_h)) = self.lexicon.resize_drag else {
            return false;
        };
        if !ev.dragging() {
            self.finish_lexicon_resize(cx);
            return true;
        }
        let dx: f32 = (ev.position.x - start_pos.x).into();
        let dy: f32 = (ev.position.y - start_pos.y).into();
        match edge {
            LexiconResizeEdge::Right => {
                self.lexicon.width = (start_w + dx).clamp(480.0, 1120.0);
            }
            LexiconResizeEdge::Top => {
                self.lexicon.height = (start_h - dy).clamp(320.0, 760.0);
            }
            LexiconResizeEdge::TopRight => {
                self.lexicon.width = (start_w + dx).clamp(480.0, 1120.0);
                self.lexicon.height = (start_h - dy).clamp(320.0, 760.0);
            }
            LexiconResizeEdge::Bottom => {
                self.lexicon.height = (start_h + dy).clamp(320.0, 760.0);
            }
            LexiconResizeEdge::BottomRight => {
                self.lexicon.width = (start_w + dx).clamp(480.0, 1120.0);
                self.lexicon.height = (start_h + dy).clamp(320.0, 760.0);
            }
        }
        cx.notify();
        true
    }

    pub(crate) fn finish_lexicon_resize(&mut self, cx: &mut Context<Self>) {
        if self.lexicon.resize_drag.take().is_some() {
            self.config.ui.lexicon_width = self.lexicon.width;
            self.config.ui.lexicon_height = self.lexicon.height;
            self.persist_config();
            cx.notify();
        }
    }

    /// Cursor-anchored, resizable Dictionary & Synonyms Popover (`Alt+L`):
    /// - Focused strictly on fast editorial lookup (Definitions, IPA, Etymology, Register-filtered
    ///   scroll-hydrated Synonyms, Workspace Glossary, and AI Fit / Nuance)
    /// - Creative exploration (Word-Web Constellation, 2×2 Spark Board, Mixed-Media Collage) lives
    ///   spaciously inside the Deck (`Alt+Shift+D`) with 1-click `+ Collage` and `Word-Web ↗` handoffs
    /// - Search-first focus discipline: typing always searches cleanly with zero conflicting single-letter keys
    pub(crate) fn render_lexicon_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let anchor_pos = {
            let ed = self.prompt.input.read(cx);
            if let Some((cb, _line_h)) = ed
                .prepaint_caret_geometry()
                .map(|g| (g.cursor_bounds(), g.line_height()))
                .or_else(|| ed.cursor_layout())
            {
                point(cb.origin.x, (cb.origin.y - px(4.0)).max(px(8.0)))
            } else {
                let ib = ed.input_bounds();
                point(ib.origin.x + px(8.0), (ib.origin.y - px(4.0)).max(px(8.0)))
            }
        };

        let pop_w = self.lexicon.width.clamp(480.0, 1120.0);
        let pop_h = self.lexicon.height.clamp(320.0, 760.0);
        let has_store = self.lexicon.store.is_some();
        let installing = self.lexicon.install_progress.is_some();
        let query_word = self.active_lexicon_word().unwrap_or_default();
        let has_entry = self.lexicon.entry.as_ref().is_some_and(|e| !e.is_empty());

        let vp_cell = self.lexicon.list_viewport_h.clone();
        self.lexicon.list_row_offset.set(0);
        // NOTE: Do NOT attach `.on_prepaint(...)` directly to `body` — `ElementExt::on_prepaint`
        // appends a hidden absolute `canvas` as Child 0, which shifts `ScrollHandle::scroll_to_item`
        // indices by +1! Attach `.on_prepaint` to `body`'s same-size wrapper container instead.
        let mut body = div()
            .id("jinrai-lexicon-list")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.lexicon.scroll)
            .on_scroll(cx.listener(|this, _ev: &ScrollEvent, _, cx| {
                this.sync_lexicon_scroll_state();
                cx.notify();
            }))
            .pr_3()
            .flex()
            .flex_col()
            .gap_2();

        if self.lexicon.help_open {
            body = body.child(self.render_lexicon_help_sheet(cx));
        } else if !has_store {
            let db_display = self.lexicon.db_path.display().to_string();
            let last_pack = self.lexicon.last_install_pack;
            let install_err = self.lexicon.install_error.clone();
            body = body.child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_2()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child("Offline English Dictionary & Thesaurus not installed yet"),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "1-click install unlocks offline Definitions, Synonyms, Reverse Lookup, Word-Web, and expanded Spellcheck (saved to {db_display})."
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("lexicon-install-core-btn")
                                    .outline()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .disabled(installing)
                                    .label("Install Core (~22 MB)")
                                    .tooltip("Open English WordNet + Moby Thesaurus II")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_lexicon_install(LexiconPack::Core, cx);
                                    })),
                            )
                            .child(
                                Button::new("lexicon-install-full-btn")
                                    .primary()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .disabled(installing)
                                    .label("Install Full + Wiktionary (~75 MB)")
                                    .tooltip("WordNet + Moby + streamed English Wiktionary (IPA, etymology & register tags)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_lexicon_install(LexiconPack::Full, cx);
                                    })),
                            ),
                    )
                    .when_some(install_err, |el, err_msg| {
                        let is_cert = is_tls_cert_error(&err_msg);
                        el.child(
                            div()
                                .id("jinrai-lexicon-install-error")
                                .test_support()
                                .mt_1()
                                .p_2p5()
                                .rounded_md()
                                .bg(theme.secondary)
                                .border_1()
                                .border_color(theme.danger)
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(theme.danger)
                                        .child(if is_cert {
                                            "TLS certificate verification failed"
                                        } else {
                                            "Lexicon download failed"
                                        }),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .text_color(theme.foreground)
                                        .child(err_msg),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            Button::new("lexicon-install-retry-btn")
                                                .outline()
                                                .large()
                                                .h(px(28.))
                                                .px_2()
                                                .disabled(installing)
                                                .label("Retry")
                                                .tooltip("Retry downloading the selected lexicon pack")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.start_lexicon_install_with_tls(
                                                        last_pack, false, cx,
                                                    );
                                                })),
                                        )
                                        .child(
                                            Button::new("lexicon-install-insecure-btn")
                                                .danger()
                                                .large()
                                                .h(px(28.))
                                                .px_2()
                                                .disabled(installing)
                                                .label("Force Install (Ignore TLS Cert)")
                                                .tooltip(
                                                    "Retry download ignoring TLS certificate errors (for corporate proxies or custom Mac/Windows CAs; CLI: --insecure or JINRAI_INSECURE_TLS=1)",
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.start_lexicon_install_with_tls(
                                                        last_pack, true, cx,
                                                    );
                                                })),
                                        ),
                                ),
                        )
                    }),
            );
        } else if query_word.is_empty() {
            body = body.child(
                div()
                    .flex_shrink_0()
                    .px_1()
                    .py_3()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child("Type any word for definitions & synonyms, or a description (e.g. “sound a frog makes”) for instant Reverse Lookup."),
            );
        } else if let Some(rev_q) = self.lexicon.reverse_query.as_ref() {
            let ai_busy = self.lexicon.ai_busy;
            let sparse_local = self
                .lexicon
                .reverse_hits
                .iter()
                .filter(|h| h.source == "local")
                .count()
                < 3;
            let insert_verb = if self.lexicon.replace_span {
                "replace"
            } else {
                "insert"
            };
            body = body.child(
                div()
                    .id("lexicon-reverse-header")
                    .test_support()
                    .flex_shrink_0()
                    .w_full()
                    .px_1()
                    .pb_1p5()
                    .border_b_1()
                    .border_color(theme.border.opacity(0.55))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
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
                                    .child("Reverse Lookup"),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .italic()
                                    .text_color(theme.muted_foreground)
                                    .truncate()
                                    .child(format!("“{rev_q}”")),
                            ),
                    )
                    .child({
                        let btn = Button::new("lexicon-ai-reverse-btn")
                            .large()
                            .h(px(28.))
                            .px_2()
                            .disabled(ai_busy)
                            .label(if ai_busy {
                                "AI searching…"
                            } else {
                                "AI Reverse"
                            })
                            .tooltip(sc_hint(
                                "Ask the active LLM for tip-of-the-tongue matches and verify them against your local dictionary (Alt+Enter)",
                            ))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_lexicon_ai_reverse(cx);
                                this.refocus_lexicon_popover(window, cx);
                            }));
                        if sparse_local && !ai_busy {
                            btn.primary()
                        } else {
                            btn.outline()
                        }
                    }),
            );

            if self.lexicon.reverse_hits.is_empty() {
                let empty_msg = if self.semantic.lex_query_busy {
                    "Searching meaning index…"
                } else {
                    "No exact offline gloss match — click AI Reverse above to ask your active model."
                };
                body = body.child(
                    div()
                        .flex_shrink_0()
                        .px_2()
                        .py_3()
                        .rounded_md()
                        .bg(theme.secondary)
                        .border_1()
                        .border_color(theme.border.opacity(0.6))
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child(empty_msg),
                );
            } else {
                self.lexicon.list_row_offset.set(1);
                for (idx, hit) in self.lexicon.reverse_hits.iter().enumerate() {
                    let is_sel = idx == self.lexicon.selected_idx;
                    let is_semantic = hit.source == "semantic";
                    let is_ai_verified = hit.source == "ai-verified";
                    let is_ai_only = hit.source == "ai";
                    body = body.child(
                        div()
                            .id(SharedString::from(format!("lexicon-reverse-row-{idx}")))
                            .test_support()
                            .flex_shrink_0()
                            .w_full()
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .border_1()
                            .border_color(if is_sel {
                                theme.primary
                            } else {
                                theme.border.opacity(0.55)
                            })
                            .bg(if is_sel {
                                theme.primary.opacity(0.14)
                            } else {
                                theme.background
                            })
                            .hover(|s| {
                                if is_sel {
                                    s
                                } else {
                                    s.bg(theme.list_hover).border_color(theme.border)
                                }
                            })
                            .cursor_pointer()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.accept_lexicon_reverse_hit(idx, window, cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .items_baseline()
                                            .gap_1p5()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_base()
                                                    .font_bold()
                                                    .text_color(theme.foreground)
                                                    .child(hit.word.clone()),
                                            )
                                            .when(!hit.pos.is_empty(), |row| {
                                                row.child(
                                                    div()
                                                        .text_base()
                                                        .italic()
                                                        .text_color(theme.muted_foreground)
                                                        .child(format!("({})", hit.pos)),
                                                )
                                            })
                                            .when_some(hit.ipa.as_ref(), |row, ipa| {
                                                row.child(
                                                    div()
                                                        .text_base()
                                                        .text_color(theme.muted_foreground)
                                                        .child(ipa.clone()),
                                                )
                                            })
                                            .when(is_semantic, |row| {
                                                row.child(
                                                    div()
                                                        .px_1p5()
                                                        .rounded_sm()
                                                        .bg(theme.primary.opacity(0.16))
                                                        .text_base()
                                                        .font_semibold()
                                                        .text_color(theme.primary)
                                                        .child("Meaning"),
                                                )
                                            })
                                            .when(is_ai_verified, |row| {
                                                row.child(
                                                    div()
                                                        .px_1p5()
                                                        .rounded_sm()
                                                        .bg(theme.primary.opacity(0.16))
                                                        .text_base()
                                                        .font_semibold()
                                                        .text_color(theme.primary)
                                                        .child("AI ✓"),
                                                )
                                            })
                                            .when(is_ai_only, |row| {
                                                row.child(
                                                    div()
                                                        .px_1p5()
                                                        .rounded_sm()
                                                        .bg(theme.warning.opacity(0.18))
                                                        .text_base()
                                                        .font_semibold()
                                                        .text_color(theme.warning)
                                                        .child("AI"),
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
                                                        "lexicon-reverse-inspect-{idx}"
                                                    )))
                                                    .test_support()
                                                    .cursor_pointer()
                                                    .text_base()
                                                    .text_color(theme.primary)
                                                    .hover(|s| s.underline())
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |this, _, window, cx| {
                                                            this.inspect_lexicon_reverse_hit(
                                                                idx, window, cx,
                                                            );
                                                            cx.stop_propagation();
                                                        }),
                                                    )
                                                    .child("Define →"),
                                            )
                                            .when(is_sel, |row| {
                                                row.child(
                                                    div()
                                                        .text_base()
                                                        .font_semibold()
                                                        .text_color(theme.primary)
                                                        .child(format!("Enter ({insert_verb})")),
                                                )
                                            }),
                                    ),
                            )
                            .when(!hit.gloss.is_empty(), |col| {
                                col.child(
                                    div()
                                        .w_full()
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child(hit.gloss.clone()),
                                )
                            })
                            .when_some(hit.ai_note.as_ref(), |col, note| {
                                col.child(
                                    div()
                                        .w_full()
                                        .text_base()
                                        .italic()
                                        .text_color(theme.primary)
                                        .child(note.clone()),
                                )
                            }),
                    );
                }
            }
        } else if let Some(entry) = self.lexicon.entry.as_ref() {
            if !self.lexicon.suggestions.is_empty() {
                body = body.child(
                    div()
                        .flex_shrink_0()
                        .px_1()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child(format!(
                            "No exact entry for \"{}\". Did you mean:",
                            entry.query
                        )),
                );
                self.lexicon.list_row_offset.set(1);
                for (idx, sugg) in self.lexicon.suggestions.iter().enumerate() {
                    let is_sel = idx == self.lexicon.selected_idx;
                    body = body.child(
                        div()
                            .id(SharedString::from(format!("lexicon-didyoumean-{idx}")))
                            .test_support()
                            .flex_shrink_0()
                            .w_full()
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(if is_sel {
                                theme.primary.opacity(0.18)
                            } else {
                                theme.background
                            })
                            .hover(|s| s.bg(theme.list_hover))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.accept_lexicon_suggestion(idx, window, cx);
                                    this.refocus_lexicon_popover(window, cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child(sugg.clone()),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .text_color(theme.primary)
                                    .child("Look up →"),
                            ),
                    );
                }
            } else {
                // ── Hero Headword & IPA Pronunciation (100% full width; selectable index 0!) ──
                let mut prefix_children = 0usize;
                let headword = entry.word.clone();
                let hero_selected = self.lexicon.selected_idx == 0;
                let insert_verb = if self.lexicon.replace_span {
                    "Replace in prompt"
                } else {
                    "Insert into prompt"
                };
                let enter_badge = if self.lexicon.replace_span {
                    "Enter (replace)"
                } else {
                    "Enter (insert)"
                };
                prefix_children += 1;
                body = body.child(
                    div()
                        .id("lexicon-hero-header")
                        .test_support()
                        .flex_shrink_0()
                        .w_full()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .border_1()
                        .border_color(if hero_selected {
                            theme.primary.opacity(0.65)
                        } else {
                            theme.border.opacity(0.45)
                        })
                        .bg(if hero_selected {
                            theme.primary.opacity(0.14)
                        } else {
                            theme.background
                        })
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_baseline()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_baseline()
                                        .gap_2()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .id("lexicon-headword-insert")
                                                .test_support()
                                                .cursor_pointer()
                                                .text_base()
                                                .font_bold()
                                                .text_color(theme.foreground)
                                                .hover(|s| s.text_color(theme.primary).underline())
                                                .tooltip(move |window, cx| {
                                                    gpui_kit::component::tooltip::Tooltip::new(
                                                        format!("Click or press Enter to {insert_verb}"),
                                                    )
                                                    .build(window, cx)
                                                })
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, window, cx| {
                                                        this.apply_lexicon_word(
                                                            &headword, window, cx,
                                                        );
                                                        cx.stop_propagation();
                                                    }),
                                                )
                                                .child(entry.word.clone()),
                                        )
                                        .when_some(entry.ipa.as_ref(), |row, ipa| {
                                            row.child(
                                                div()
                                                    .id("lexicon-ipa")
                                                    .test_support()
                                                    .text_base()
                                                    .text_color(theme.muted_foreground)
                                                    .child(ipa.clone()),
                                            )
                                        }),
                                )
                                .when(hero_selected, |row| {
                                    row.child(
                                        div()
                                            .flex_shrink_0()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(theme.primary)
                                            .child(enter_badge),
                                    )
                                }),
                        )
                        .when_some(entry.etymology.as_ref(), |col, etym| {
                            let shown = if self.lexicon.tab_full_def || etym.chars().count() <= 200
                            {
                                etym.clone()
                            } else {
                                format!("{}…", etym.chars().take(200).collect::<String>())
                            };
                            col.child(
                                div()
                                    .text_base()
                                    .italic()
                                    .text_color(theme.muted_foreground)
                                    .child(shown),
                            )
                        }),
                );

                // Optional Workspace glossary.md note
                if let Some(ref gnote) = entry.glossary_note {
                    prefix_children += 1;
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .w_full()
                            .px_2()
                            .py_1p5()
                            .rounded_sm()
                            .bg(theme.primary.opacity(0.10))
                            .border_l_2()
                            .border_color(theme.primary)
                            .text_base()
                            .text_color(theme.foreground)
                            .child(format!("Workspace Glossary: {gnote}")),
                    );
                }

                // Optional inline AI nuance note (formatted Markdown via TextView)
                if self.lexicon.ai_note.is_some() {
                    prefix_children += 1;
                    body = body.child(
                        div()
                            .id("lexicon-ai-note")
                            .test_support()
                            .flex_shrink_0()
                            .w_full()
                            .px_2p5()
                            .py_2()
                            .rounded_sm()
                            .bg(theme.warning.opacity(0.10))
                            .border_l_2()
                            .border_color(theme.warning)
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.warning)
                                    .child("AI Nuance & Usage"),
                            )
                            .child(
                                TextView::new(&self.lexicon.ai_note_md)
                                    .style(compact_markdown_table_style(
                                        self.config.ui.font_size,
                                        None,
                                        cx,
                                    ))
                                    .selectable(true)
                                    .scrollable(false)
                                    .w_full(),
                            ),
                    );
                }

                // ── Multi-Line Definitions (generous default cap + Tab toggle for all) ──
                if !entry.senses.is_empty() {
                    let total_senses = entry.senses.len();
                    let default_cap = 6usize;
                    let visible_senses = if self.lexicon.tab_full_def {
                        total_senses
                    } else {
                        total_senses.min(default_cap)
                    };
                    let mut defs_col = div()
                        .id("lexicon-definitions")
                        .test_support()
                        .flex_shrink_0()
                        .w_full()
                        .px_1()
                        .flex()
                        .flex_col()
                        .gap_1();

                    for (i, sense) in entry.senses.iter().take(visible_senses).enumerate() {
                        let tags_str = if sense.register_tags.is_empty() {
                            String::new()
                        } else {
                            format!(" [{}]", sense.register_tags.join(", "))
                        };
                        defs_col = defs_col.child(
                            div()
                                .text_base()
                                .text_color(theme.foreground.opacity(0.92))
                                .child(format!(
                                    "{}. ({}){} {}",
                                    i + 1,
                                    sense.pos,
                                    tags_str,
                                    sense.gloss
                                )),
                        );
                    }
                    if total_senses > default_cap {
                        let toggle_lbl = if self.lexicon.tab_full_def {
                            "Show fewer definitions (Ctrl+E)".to_string()
                        } else {
                            format!("Show all {total_senses} definitions (Ctrl+E)")
                        };
                        let focus_full_def =
                            self.is_kbd_focused(KbdFocusTarget::LexiconToggleFullDef);
                        defs_col = defs_col.child(
                            div()
                                .id("lexicon-toggle-defs-link")
                                .test_support()
                                .px_1()
                                .rounded_sm()
                                .when(focus_full_def, |d| {
                                    d.border_2()
                                        .border_color(theme.primary)
                                        .bg(theme.primary.opacity(0.12))
                                })
                                .cursor_pointer()
                                .text_base()
                                .text_color(theme.primary)
                                .hover(|s| s.underline())
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.lexicon.tab_full_def = !this.lexicon.tab_full_def;
                                        this.refocus_lexicon_popover(window, cx);
                                        cx.notify();
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(toggle_lbl),
                        );
                    }
                    if !entry.antonyms.is_empty() {
                        defs_col = defs_col.child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child(format!("Antonyms: {}", entry.antonyms.join(", "))),
                        );
                    }
                    prefix_children += 1;
                    body = body.child(defs_col);
                }

                // ── Lazy Scroll-Hydrated Synonyms Section ──
                let total_syns = self.lexicon.candidates.len();
                let visible_syns = total_syns.min(self.lexicon.syn_visible_limit);
                let syn_count_lbl = if total_syns == 0 {
                    String::new()
                } else if visible_syns < total_syns {
                    format!("{visible_syns}/{total_syns}")
                } else {
                    format!("{total_syns}")
                };

                prefix_children += 1;
                self.lexicon.list_row_offset.set(prefix_children);
                body = body.child(
                    div()
                        .flex_shrink_0()
                        .w_full()
                        .pt_1()
                        .border_t_1()
                        .border_color(theme.border.opacity(0.55))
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
                                        .text_color(theme.foreground)
                                        .child("Synonyms"),
                                )
                                .when(!syn_count_lbl.is_empty(), |row| {
                                    row.child(
                                        div()
                                            .id("lexicon-syn-count")
                                            .test_support()
                                            .text_base()
                                            .text_color(theme.muted_foreground)
                                            .child(syn_count_lbl),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Register"),
                                )
                                .child(
                                    div()
                                        .id("lexicon-register-select-wrap")
                                        .w(px(124.))
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                sc_hint("Filter synonyms by Register: Prose • Ideation • Literary • Technical (Alt+R)"),
                                            )
                                            .build(window, cx)
                                        })
                                        .child(
                                            Select::new(&self.lexicon.register_select)
                                                .id("lexicon-register-select")
                                                .small()
                                                .text_base()
                                                .accessibility_label("Word register")
                                                .menu_width(self.select_menu_width(164.)),
                                        ),
                                ),
                        ),
                );

                if self.lexicon.candidates.is_empty() {
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .px_1()
                            .py_1()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child("No synonyms listed for this word."),
                    );
                } else {
                    for (idx, syn) in self.lexicon.candidates[..visible_syns].iter().enumerate() {
                        // `selected_idx == 0` is the originating headword; synonyms start at `1`!
                        let is_sel = self.lexicon.selected_idx == idx + 1;
                        let is_ai = syn.source == "ai";
                        let right_note = syn
                            .ai_note
                            .as_deref()
                            .or(syn.gloss_hint.as_deref())
                            .unwrap_or("");
                        let hop_word = syn.word.clone();
                        body = body.child(
                            div()
                                .id(SharedString::from(format!("lexicon-syn-{idx}")))
                                .test_support()
                                .flex_shrink_0()
                                .w_full()
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .border_1()
                                .border_color(if is_sel {
                                    theme.primary.opacity(0.65)
                                } else {
                                    gpui_kit::gpui::transparent_black()
                                })
                                .bg(if is_sel {
                                    theme.primary.opacity(0.16)
                                } else {
                                    theme.background
                                })
                                .hover(|s| s.bg(theme.list_hover))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        this.accept_lexicon_synonym(idx, window, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(if is_ai {
                                                    theme.warning
                                                } else {
                                                    theme.foreground
                                                })
                                                .child(syn.word.clone()),
                                        )
                                        .when(!right_note.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .min_w_0()
                                                    .text_base()
                                                    .text_color(theme.muted_foreground)
                                                    .truncate()
                                                    .child(format!("— {right_note}")),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("lexicon-hop-{idx}")))
                                        .test_support()
                                        .flex_shrink_0()
                                        .px_1()
                                        .rounded_sm()
                                        .hover(|s| s.bg(theme.primary.opacity(0.22)))
                                        .text_base()
                                        .text_color(theme.primary)
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, window, cx| {
                                                this.lookup_lexicon_word_scratch(
                                                    hop_word.clone(),
                                                    true,
                                                    window,
                                                    cx,
                                                );
                                                this.refocus_lexicon_popover(window, cx);
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .child("→"),
                                ),
                        );
                    }
                    if visible_syns < total_syns {
                        body = body.child(
                            div()
                                .flex_shrink_0()
                                .px_2()
                                .py_1()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child(format!(
                                    "Scroll for more definitions ({} remaining)…",
                                    total_syns - visible_syns
                                )),
                        );
                    }
                }

                if !entry.tucked_colloquial.is_empty() {
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .px_1()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "{} colloquial term(s) tucked aside in {} register — switch Register to Ideation to include them.",
                                entry.tucked_colloquial.len(),
                                self.lexicon.register.label()
                            )),
                    );
                }
            }
        }

        // ── Footer (history back · AI links · Deck handoffs · bordered ? guide · resize grip) ──
        let ai_busy = self.lexicon.ai_busy;
        let in_reverse = !self.lexicon.help_open && has_store && self.lexicon.reverse_query.is_some();
        let show_entry_links = !self.lexicon.help_open && has_store && has_entry && !in_reverse;
        let show_history_back = !self.lexicon.help_open && !self.lexicon.history.is_empty();
        let handoff_word = self
            .lexicon
            .entry
            .as_ref()
            .map(|e| e.word.clone())
            .filter(|w| !w.is_empty())
            .unwrap_or_else(|| query_word.clone());

        let footer = div()
            .flex_shrink_0()
            .pt_1p5()
            .border_t_1()
            .border_color(theme.border.opacity(0.6))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .when(self.lexicon.help_open, |row| {
                        row.child(
                            div()
                                .id("lexicon-help-back-footer")
                                .cursor_pointer()
                                .text_base()
                                .text_color(theme.primary)
                                .hover(|s| s.underline())
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.lexicon.help_open = false;
                                        this.refocus_lexicon_popover(window, cx);
                                        cx.notify();
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("← Back to Lexicon"),
                        )
                    })
                    .when(show_history_back, |row| {
                        let back_word = self.lexicon.history.last().cloned().unwrap_or_default();
                        row.child(
                            div()
                                .id("lexicon-back-link")
                                .test_support()
                                .cursor_pointer()
                                .text_base()
                                .text_color(theme.primary)
                                .hover(|s| s.underline())
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.lexicon_go_back(window, cx);
                                        this.refocus_lexicon_popover(window, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(format!("← {back_word}")),
                        )
                    })
                    .when(show_entry_links, |row| {
                        let hw_web = handoff_word.clone();
                        row.child(
                            div()
                                .id("lexicon-ai-fit-link")
                                .test_support()
                                .cursor_pointer()
                                .text_base()
                                .text_color(if ai_busy {
                                    theme.muted_foreground
                                } else {
                                    theme.primary
                                })
                                .hover(|s| s.underline())
                                .tooltip(|window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(
                                        "Rank synonyms for your active sentence using the selected LLM",
                                    )
                                    .build(window, cx)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        if !this.lexicon.ai_busy {
                                            this.run_lexicon_ai_fit(cx);
                                            this.refocus_lexicon_popover(window, cx);
                                        }
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(if ai_busy {
                                    "AI ranking…"
                                } else {
                                    "Rank for sentence"
                                }),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("·"),
                        )
                        .child(
                            div()
                                .id("lexicon-ask-ai-link")
                                .test_support()
                                .cursor_pointer()
                                .text_base()
                                .text_color(if ai_busy {
                                    theme.muted_foreground
                                } else {
                                    theme.primary
                                })
                                .hover(|s| s.underline())
                                .tooltip(|window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(
                                        "Ask the active LLM to explain subtle connotations and usage nuance",
                                    )
                                    .build(window, cx)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        if !this.lexicon.ai_busy {
                                            this.run_lexicon_ask_ai(cx);
                                            this.refocus_lexicon_popover(window, cx);
                                        }
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("Explain nuance"),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("·"),
                        )
                        .child({
                            let focus_web = self.is_kbd_focused(KbdFocusTarget::LexiconWordWeb);
                            div()
                                .id("lexicon-open-deck-web")
                                .test_support()
                                .px_1()
                                .rounded_sm()
                                .when(focus_web, |d| {
                                    d.border_2()
                                        .border_color(theme.primary)
                                        .bg(theme.primary.opacity(0.12))
                                })
                                .cursor_pointer()
                                .text_base()
                                .font_semibold()
                                .text_color(theme.primary)
                                .hover(|s| s.underline())
                                .tooltip(|window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(
                                        "Explore this word in the Deck Word-Web constellation",
                                    )
                                    .build(window, cx)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        this.open_word_in_deck_web(
                                            hw_web.clone(),
                                            Some(window),
                                            cx,
                                        );
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("Word-Web ↗")
                        })
                    })
                    .when(in_reverse, |row| {
                        row.child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("↑↓ select · Enter insert · Define → drill in · Esc close"),
                        )
                    })
                    .when(
                        !self.lexicon.help_open
                            && !in_reverse
                            && !show_entry_links
                            && !show_history_back,
                        |row| {
                            row.child(
                                div()
                                    .text_base()
                                    .text_color(theme.muted_foreground)
                                    .child(if cfg!(target_os = "macos") {
                                        "Type + Enter • ⌘⌥R Register • Tab Controls • F1 Help"
                                    } else {
                                        "Type + Enter • Alt+R Register • Tab Controls • F1 Help"
                                    }),
                            )
                        },
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .child(
                        Button::new("lexicon-help-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::CircleQuestionMark))
                            .tooltip("Lexicon Guide & Shortcuts (F1)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.lexicon.help_open = !this.lexicon.help_open;
                                this.refocus_lexicon_popover(window, cx);
                                cx.notify();
                            })),
                    ),
            );

        let start_edge_drag = |edge: LexiconResizeEdge| {
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    this.lexicon.width = 720.0;
                    this.lexicon.height = 480.0;
                    this.lexicon.resize_drag = None;
                    this.config.ui.lexicon_width = 720.0;
                    this.config.ui.lexicon_height = 480.0;
                    this.persist_config();
                } else {
                    this.lexicon.resize_drag = Some((
                        edge,
                        ev.position,
                        this.lexicon.width,
                        this.lexicon.height,
                    ));
                }
                cx.stop_propagation();
                cx.notify();
            })
        };

        let popup_card = div()
            .id("jinrai-lexicon-popup")
            .test_support()
            .relative()
            .occlude()
            .w(px(pop_w))
            .max_w(gpui_kit::relative(0.94))
            .h(px(pop_h))
            .max_h(gpui_kit::relative(0.85))
            .p_3()
            .gap_2()
            .flex()
            .flex_col()
            .rounded_md()
            .bg(theme.background)
            .border_1()
            .border_color(theme.primary)
            .shadow_lg()
            .on_scroll(|_, _, cx| {
                cx.stop_propagation();
            })
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.handle_lexicon_resize_move(ev, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.finish_lexicon_resize(cx);
                }),
            )
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                if ks.key == "escape"
                    || (ks.modifiers.control && !ks.modifiers.alt && ks.key == "[")
                {
                    this.close_overlays(window, cx);
                    cx.stop_propagation();
                    return;
                }
                if ks.key == "f1"
                    && !ks.modifiers.control
                    && !ks.modifiers.alt
                    && !ks.modifiers.platform
                {
                    this.cycle_help_modal(window, cx);
                    cx.stop_propagation();
                    return;
                }
                let lex_alt_mod = if cfg!(target_os = "macos") {
                    ks.modifiers.platform
                        && ks.modifiers.alt
                        && !ks.modifiers.control
                        && !ks.modifiers.shift
                } else {
                    ks.modifiers.alt
                        && !ks.modifiers.control
                        && !ks.modifiers.platform
                        && !ks.modifiers.shift
                };
                // Alt+R (macOS ⌘⌥R): Cycle Register inside Lexicon (frees Ctrl+Tab globally!)
                if lex_alt_mod && ks.key == "r" {
                    this.cycle_lexicon_register(cx);
                    this.refocus_lexicon_popover(window, cx);
                    cx.stop_propagation();
                    return;
                }
                // Ctrl+E (macOS ⌘E / ⌃E): Expand / collapse full definitions inside Lexicon
                let expand_def_mod = if cfg!(target_os = "macos") {
                    (ks.modifiers.platform || ks.modifiers.control)
                        && !ks.modifiers.alt
                        && !ks.modifiers.shift
                } else {
                    ks.modifiers.control
                        && !ks.modifiers.alt
                        && !ks.modifiers.platform
                        && !ks.modifiers.shift
                };
                if expand_def_mod && ks.key == "e" {
                    if this.lexicon.mode == LexiconMode::Synonyms {
                        this.lexicon.tab_full_def = !this.lexicon.tab_full_def;
                        cx.notify();
                    }
                    cx.stop_propagation();
                    return;
                }
                if lex_alt_mod && ks.key == "left" && !this.lexicon.history.is_empty() {
                    this.lexicon_go_back(window, cx);
                    this.refocus_lexicon_popover(window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.lexicon_search_focused(window, cx) {
                        this.refocus_lexicon_popover(window, cx);
                    }
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            // Row 1: Clean Search bar + Close icon (pure Dictionary & Synonyms!)
            .child(
                div()
                    .flex_shrink_0()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Icon::new(IconName::Search)
                            .xsmall()
                            .text_color(theme.muted_foreground),
                    )
                    .child(
                        div()
                            .id("lexicon-search-input")
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.lexicon.search_input).text_base()),
                    )
                    .child(self.wrap_kbd_focus(
                        KbdFocusTarget::LexiconClose,
                        Button::new("lexicon-close")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip("Close (Esc)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.lexicon.help_open = false;
                                this.lexicon.open = false;
                                this.overlays.kbd_focus = None;
                                this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                                cx.notify();
                            })),
                        cx,
                    )),
            )
            // Scrollable Editorial Stream / Guide
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .on_prepaint(move |bounds, _window, _cx| {
                        vp_cell.set(f32::from(bounds.size.height));
                    })
                    .child(body)
                    .child(Scrollbar::vertical(&self.lexicon.scroll)),
            )
            .child(footer)
            // Top, Right, and Top-Right Resize Handles (bottom-left stays locked above prompt cursor; double-click resets size)
            .child(
                div()
                    .id("lexicon-resize-top")
                    .test_support()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right(px(14.))
                    .h(px(7.))
                    .cursor_row_resize()
                    .on_mouse_down(MouseButton::Left, start_edge_drag(LexiconResizeEdge::Top)),
            )
            .child(
                div()
                    .id("lexicon-resize-right")
                    .test_support()
                    .absolute()
                    .top(px(14.))
                    .bottom_0()
                    .right_0()
                    .w(px(7.))
                    .cursor_col_resize()
                    .on_mouse_down(MouseButton::Left, start_edge_drag(LexiconResizeEdge::Right)),
            )
            .child(
                div()
                    .id("lexicon-resize-tr")
                    .test_support()
                    .absolute()
                    .top_0()
                    .right_0()
                    .w(px(12.))
                    .h(px(12.))
                    .cursor_nesw_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        start_edge_drag(LexiconResizeEdge::TopRight),
                    ),
            );

        div()
            .id("jinrai-lexicon-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .cursor_default()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.handle_lexicon_resize_move(ev, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.disarm_pointer_release_shield(cx);
                    this.finish_lexicon_resize(cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.arm_pointer_release_shield(cx);
                    this.lexicon.help_open = false;
                    this.lexicon.open = false;
                    this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, window, cx| {
                    this.arm_pointer_release_shield(cx);
                    this.lexicon.help_open = false;
                    this.lexicon.open = false;
                    this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, _, window, cx| {
                    this.arm_pointer_release_shield(cx);
                    this.lexicon.help_open = false;
                    this.lexicon.open = false;
                    this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.disarm_pointer_release_shield(cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, _, _, cx| {
                    this.disarm_pointer_release_shield(cx);
                    cx.stop_propagation();
                }),
            )
            .child(
                anchored()
                    .position(anchor_pos)
                    .anchor(Anchor::BottomLeft)
                    .snap_to_window_with_margin(px(8.0))
                    .child(popup_card),
            )
    }

    /// Unified Lexicon Guide & Shortcuts sheet matching the exact card + bordered monospace keycap
    /// styling of `render_help_modal` (`F1` / `Ctrl+/`), driven directly from `LEXICON_COLS`.
    fn render_lexicon_help_sheet(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let panel = theme.secondary;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let accent = theme.primary;
        let mono_font = theme.mono_font_family.clone();
        let help_row_px = self.config.ui.font_size;
        let help_row_lh = (help_row_px + 3.5).round();
        let badge_w = (help_row_px * 10.6).round().max(144.0);

        let mut cards_col = div()
            .id("lexicon-help-sheet")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pb_1()
                    .border_b_1()
                    .border_color(border)
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .child(
                                div()
                                    .text_base()
                                    .font_bold()
                                    .text_color(fg)
                                    .child("Lexicon & Creative Deck Guide"),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .child("F1 toggles • Esc closes"),
                            ),
                    )
                    .child(
                        div()
                            .id("lexicon-help-close-link")
                            .cursor_pointer()
                            .text_base()
                            .text_color(accent)
                            .hover(|s| s.underline())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.lexicon.help_open = false;
                                    this.refocus_lexicon_popover(window, cx);
                                    cx.notify();
                                    cx.stop_propagation();
                                }),
                            )
                            .child("Done"),
                    ),
            );

        for col_cards in LEXICON_COLS {
            for &(card_title, rows) in col_cards {
                let mut body = div().flex().flex_col().gap(px(1.5));
                for (row_idx, &(combo, desc)) in rows.iter().enumerate() {
                    let display_combo = crate::keybindings::format_platform_combo(combo);
                    let tip = SharedString::from(format!("{display_combo} — {desc}"));
                    body = body.child(
                        div()
                            .id(SharedString::from(format!(
                                "lexicon-help-row-{card_title}-{row_idx}"
                            )))
                            .test_support()
                            .w_full()
                            .rounded_sm()
                            .hover(|s| s.bg(bg.opacity(0.45)))
                            .tooltip(move |window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(tip.clone())
                                    .build(window, cx)
                            })
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .w(px(badge_w))
                                    .flex_shrink_0()
                                    .px_1p5()
                                    .py(px(0.5))
                                    .rounded_sm()
                                    .bg(bg)
                                    .border_1()
                                    .border_color(border)
                                    .text_size(px(help_row_px))
                                    .line_height(px(help_row_lh))
                                    .font_family(mono_font.clone())
                                    .font_semibold()
                                    .text_color(fg)
                                    .child(display_combo),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(help_row_px))
                                    .line_height(px(help_row_lh))
                                    .text_color(fg)
                                    .child(desc),
                            ),
                    );
                }
                cards_col = cards_col.child(
                    div()
                        .w_full()
                        .p_2()
                        .gap_1()
                        .flex()
                        .flex_col()
                        .rounded_md()
                        .bg(panel)
                        .border_1()
                        .border_color(border)
                        .child(
                            div()
                                .text_base()
                                .line_height(px(help_row_lh + 1.0))
                                .font_semibold()
                                .text_color(accent)
                                .child(card_title),
                        )
                        .child(body),
                );
            }
        }

        cards_col
    }
}
