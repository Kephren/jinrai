use std::f32::consts::PI;

use crate::keybindings::LEXICON_COLS;
use crate::*;

impl JinraiApp {
    /// Cursor-anchored, resizable Editorial Lexicon Popover (Option C + R1 + AI-1 + S1 + W1):
    /// - Zero labeled buttons (only `[×]` close icon + bordered `[?]` guide icon once installed)
    /// - Row 1: Search input (`Enter` submits & shifts focus to list) + Mode dropdown (`Synonyms` | `Word-Web` | `Spark`) + `[×]`
    /// - Body: Full-width unobstructed headword + IPA pronunciation, multi-line definitions & etymology,
    ///   scroll-hydrated Synonyms (infinite scroll like Deck Gallery), 2D Radial Constellation Word-Web (`W1`),
    ///   offline Creative Spark (`S1`), or in-popover Lexicon Guide (`?`)
    /// - Footer: Clickable history back link + AI text links (`Rank for sentence (a) · Explain nuance (n)`)
    ///   + bordered `?` guide icon + `◢` resize grip
    pub(crate) fn render_lexicon_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let anchor_pos = {
            let ed = self.prompt.input.read(cx);
            if let Some((cb, _line_h)) = ed.cursor_layout().or_else(|| {
                ed.prepaint_caret_geometry()
                    .map(|g| (g.cursor_bounds(), g.line_height()))
            }) {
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
        let mut body = div()
            .id("jinrai-lexicon-list")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.lexicon.scroll)
            .on_prepaint(move |bounds, _window, _cx| {
                vp_cell.set(f32::from(bounds.size.height));
            })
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
        } else if self.lexicon.mode == LexiconMode::Spark {
            body = body.child(self.render_lexicon_spark_board(cx));
        } else if !has_store {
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
                            .child("Downloads directly into ~/.local/share/jinrai/lexicon.db (or run `jinrai lexicon install --full`)."),
                    )
                    .child(
                        div()
                            .flex()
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
                    ),
            );
        } else if query_word.is_empty() {
            body = body.child(
                div()
                    .flex_shrink_0()
                    .px_1()
                    .py_3()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child("Type any word above and press Enter for full definitions, pronunciation, synonyms, and associative Word-Web."),
            );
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
            } else if self.lexicon.mode == LexiconMode::WordWeb {
                // ── Word-Web 2D Radial Constellation (W1) ──
                body = body.child(self.render_lexicon_constellation(entry, pop_w, pop_h, cx));
            } else {
                // ── Synonyms & Full Editorial Definition Stream ──
                let headword = entry.word.clone();
                let insert_verb = if self.lexicon.replace_span {
                    "Replace in prompt"
                } else {
                    "Insert into prompt"
                };
                body = body.child(
                    div()
                        .id("lexicon-hero-header")
                        .test_support()
                        .flex_shrink_0()
                        .w_full()
                        .px_1()
                        .pb_1()
                        .border_b_1()
                        .border_color(theme.border.opacity(0.55))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_baseline()
                                .gap_2()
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
                                            gpui_kit::component::tooltip::Tooltip::new(format!(
                                                "Click to {insert_verb}"
                                            ))
                                            .build(window, cx)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, window, cx| {
                                                this.apply_lexicon_word(&headword, window, cx);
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

                // Optional inline AI nuance note (formatted Markdown via TextView, never saved to disk)
                if self.lexicon.ai_note.is_some() {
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
                            "Show fewer definitions (Tab)".to_string()
                        } else {
                            format!("Show all {total_senses} definitions (Tab)")
                        };
                        defs_col = defs_col.child(
                            div()
                                .id("lexicon-toggle-defs-link")
                                .test_support()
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
                    body = body.child(defs_col);
                }

                // ── Scroll-Hydrated Synonyms Section ──
                let total_syns = self.lexicon.candidates.len();
                let visible_syns = total_syns.min(self.lexicon.syn_visible_limit);
                let syn_count_lbl = if total_syns == 0 {
                    String::new()
                } else if visible_syns < total_syns {
                    format!("{visible_syns}/{total_syns}")
                } else {
                    format!("{total_syns}")
                };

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
                                    div().w(px(124.)).child(
                                        Select::new(&self.lexicon.register_select)
                                            .id("lexicon-register-select")
                                            .small()
                                            .text_base()
                                            .accessibility_label("Word register")
                                            .menu_width(px(142.)),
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
                        let is_sel = idx == self.lexicon.selected_idx;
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

        // ── Footer (AI-1 clickable text links + history back + bordered ? guide + R1 resize grip) ──
        let ai_busy = self.lexicon.ai_busy;
        let show_ai_links =
            !self.lexicon.help_open && has_store && has_entry && self.lexicon.mode != LexiconMode::Spark;
        let show_history_back = !self.lexicon.help_open
            && !self.lexicon.history.is_empty()
            && self.lexicon.mode != LexiconMode::Spark;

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
                    .when(show_ai_links, |row| {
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
                    })
                    .when(
                        !self.lexicon.help_open && !show_ai_links && !show_history_back,
                        |row| {
                            row.child(
                                div()
                                    .text_base()
                                    .text_color(theme.muted_foreground)
                                    .child("Type + Enter • Ctrl+1/2/3 Modes • F1 Help"),
                            )
                        },
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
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
                    )
                    .child(
                        div()
                            .id("lexicon-resize-corner-br")
                            .test_support()
                            .cursor_nwse_resize()
                            .text_base()
                            .text_color(theme.muted_foreground.opacity(0.75))
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(
                                    "Drag edges or corners to resize • double-click to reset size",
                                )
                                .build(window, cx)
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                    if ev.click_count >= 2 {
                                        this.lexicon.width = 720.0;
                                        this.lexicon.height = 480.0;
                                        this.lexicon.resize_drag = None;
                                        this.config.ui.lexicon_width = 720.0;
                                        this.config.ui.lexicon_height = 480.0;
                                        this.persist_config();
                                    } else {
                                        this.lexicon.resize_drag = Some((
                                            LexiconResizeEdge::BottomRight,
                                            ev.position,
                                            this.lexicon.width,
                                            this.lexicon.height,
                                        ));
                                    }
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .child("◢"),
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
            .h(px(pop_h))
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
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                if ks.key == "escape"
                    || (ks.modifiers.control && !ks.modifiers.alt && ks.key == "[")
                {
                    this.close_overlays(window, cx);
                    cx.stop_propagation();
                    return;
                }
                if ks.key == "f1" && !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform {
                    this.cycle_help_modal(window, cx);
                    cx.stop_propagation();
                    return;
                }
                // L1 non-conflicting shortcuts (work cleanly while typing in Lexicon search box):
                // Ctrl+1/2/3 switch modes; Ctrl+Tab cycles Register/Texture/Roll; Alt+←/→ history/step.
                if ks.modifiers.control
                    && !ks.modifiers.alt
                    && !ks.modifiers.platform
                    && !ks.modifiers.shift
                {
                    match ks.key.as_str() {
                        "1" => {
                            this.lexicon.help_open = false;
                            this.set_lexicon_mode(LexiconMode::Synonyms, cx);
                            this.refocus_lexicon_popover(window, cx);
                            cx.stop_propagation();
                            return;
                        }
                        "2" => {
                            this.lexicon.help_open = false;
                            this.set_lexicon_mode(LexiconMode::WordWeb, cx);
                            this.refocus_lexicon_popover(window, cx);
                            cx.stop_propagation();
                            return;
                        }
                        "3" => {
                            this.lexicon.help_open = false;
                            this.set_lexicon_mode(LexiconMode::Spark, cx);
                            this.refocus_lexicon_popover(window, cx);
                            cx.stop_propagation();
                            return;
                        }
                        "tab" => {
                            this.cycle_lexicon_active_lens(cx);
                            this.refocus_lexicon_popover(window, cx);
                            cx.stop_propagation();
                            return;
                        }
                        _ => {}
                    }
                }
                if ks.modifiers.alt && !ks.modifiers.control && !ks.modifiers.platform && !ks.modifiers.shift {
                    match ks.key.as_str() {
                        "left" if !this.lexicon.history.is_empty() => {
                            this.lexicon_go_back(window, cx);
                            this.refocus_lexicon_popover(window, cx);
                            cx.stop_propagation();
                        }
                        "right" if this.lexicon.web_mode && !this.lexicon.web_nodes.is_empty() => {
                            this.step_into_lexicon_web_node(
                                this.lexicon.selected_idx,
                                window,
                                cx,
                            );
                            this.refocus_lexicon_popover(window, cx);
                            cx.stop_propagation();
                        }
                        _ => {}
                    }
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
            // Row 1: Search bar + Mode dropdown + Close icon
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
                    .child(
                        div().w(px(126.)).flex_shrink_0().child(
                            Select::new(&self.lexicon.mode_select)
                                .id("lexicon-mode-select")
                                .small()
                                .text_base()
                                .accessibility_label("Lexicon mode")
                                .menu_width(px(140.)),
                        ),
                    )
                    .child(
                        Button::new("lexicon-close")
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip("Close (Esc)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.lexicon.help_open = false;
                                this.lexicon.open = false;
                                this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                                cx.notify();
                            })),
                    ),
            )
            // Scrollable Editorial Stream / Constellation / Guide
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(body)
                    .child(Scrollbar::vertical(&self.lexicon.scroll)),
            )
            .child(footer)
            // Edge & Corner Resize Handles (R1: top, right, bottom, top-right)
            .child(
                div()
                    .id("lexicon-resize-top")
                    .absolute()
                    .top_0()
                    .left(px(8.))
                    .right(px(14.))
                    .h(px(6.))
                    .cursor_row_resize()
                    .on_mouse_down(MouseButton::Left, start_edge_drag(LexiconResizeEdge::Top)),
            )
            .child(
                div()
                    .id("lexicon-resize-right")
                    .absolute()
                    .top(px(14.))
                    .bottom(px(14.))
                    .right_0()
                    .w(px(6.))
                    .cursor_col_resize()
                    .on_mouse_down(MouseButton::Left, start_edge_drag(LexiconResizeEdge::Right)),
            )
            .child(
                div()
                    .id("lexicon-resize-bottom")
                    .absolute()
                    .bottom_0()
                    .left(px(8.))
                    .right(px(18.))
                    .h(px(6.))
                    .cursor_row_resize()
                    .on_mouse_down(MouseButton::Left, start_edge_drag(LexiconResizeEdge::Bottom)),
            )
            .child(
                div()
                    .id("lexicon-resize-tr")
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
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.lexicon.help_open = false;
                    this.lexicon.open = false;
                    this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.notify();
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

    /// 2D Interactive Radial Constellation for Word-Web (W1):
    /// Draws a center seed node radiating to up to 6 non-alphabetical 1-hop associative spokes
    /// and up to 3 outer 2-hop leaves per spoke, using `gpui_kit::canvas` vector edges and
    /// clickable/hoverable interactive node pills.
    fn render_lexicon_constellation(
        &self,
        entry: &LexiconEntry,
        pop_w: f32,
        pop_h: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let primary = theme.primary;
        let border_col = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let bg = theme.background;
        let secondary = theme.secondary;

        let constellation = &self.lexicon.web_constellation;
        let seed_word = if constellation.seed.is_empty() {
            entry.word.clone()
        } else {
            constellation.seed.clone()
        };

        // Clickable breadcrumb trail (click any ancestor to jump straight back)
        let mut trail_row = div()
            .id("lexicon-web-trail")
            .test_support()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1();

        for (hist_i, past_word) in self.lexicon.history.iter().enumerate() {
            trail_row = trail_row
                .child(
                    div()
                        .id(SharedString::from(format!("lexicon-trail-{hist_i}")))
                        .cursor_pointer()
                        .text_base()
                        .text_color(muted_fg)
                        .hover(|s| s.text_color(primary).underline())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.jump_lexicon_history(hist_i, window, cx);
                                this.refocus_lexicon_popover(window, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(past_word.clone()),
                )
                .child(div().text_base().text_color(muted_fg.opacity(0.6)).child("›"));
        }
        trail_row = trail_row.child(
            div()
                .text_base()
                .font_semibold()
                .text_color(primary)
                .child(seed_word.clone()),
        );

        let header = div()
            .flex_shrink_0()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(trail_row)
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(
                        div()
                            .id("lexicon-web-reshuffle")
                            .test_support()
                            .cursor_pointer()
                            .text_base()
                            .text_color(primary)
                            .hover(|s| s.underline())
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(
                                    "Sample fresh associative leaps without alphabetical bias",
                                )
                                .build(window, cx)
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.reshuffle_lexicon_word_web(cx);
                                    this.refocus_lexicon_popover(window, cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .child("↻ Fresh leaps"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(div().text_base().text_color(muted_fg).child("Texture"))
                            .child(
                                div().w(px(136.)).child(
                                    Select::new(&self.lexicon.texture_select)
                                        .id("lexicon-texture-select")
                                        .small()
                                        .text_base()
                                        .accessibility_label("Sensory texture")
                                        .menu_width(px(150.)),
                                ),
                            ),
                    ),
            );

        let mut container = div()
            .id("lexicon-constellation-wrap")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(header);

        if constellation.spokes.is_empty() {
            return container.child(
                div()
                    .px_2()
                    .py_4()
                    .text_base()
                    .text_color(muted_fg)
                    .child("No associative web links found for this word."),
            );
        }

        // Compute adaptive 2D radial layout inside the popover width/height
        let canvas_w = (pop_w - 42.0).max(430.0);
        let canvas_h = (pop_h - 196.0).clamp(240.0, 420.0);
        let cx_p = canvas_w * 0.5;
        let cy_p = canvas_h * 0.5;
        let rx1 = (canvas_w * 0.225).clamp(92.0, 210.0);
        let ry1 = (canvas_h * 0.245).clamp(56.0, 108.0);
        let rx2 = (canvas_w * 0.425).clamp(172.0, canvas_w * 0.44);
        let ry2 = (canvas_h * 0.435).clamp(96.0, canvas_h * 0.44);
        let max_leaves_per_spoke = if canvas_w < 580.0 { 2 } else { 3 };

        let selected_word = self
            .lexicon
            .web_nodes
            .get(self.lexicon.selected_idx)
            .map(|n| n.word.clone());
        let hovered_word = self.lexicon.web_hover_word.as_ref().map(|(w, _, _)| w.clone());
        let focus_word = hovered_word.clone().or_else(|| selected_word.clone());

        let est_pill_w = |w: &str, extra: f32| -> f32 {
            let chars = w.chars().count().min(18) as f32;
            (chars * 7.8 + extra).clamp(54.0, 156.0)
        };
        let clamp_xy = |x: f32, y: f32, pw: f32| -> (f32, f32) {
            let half = pw * 0.5 + 4.0;
            let cx_clamped = x.clamp(half, (canvas_w - half).max(half));
            let cy_clamped = y.clamp(16.0, (canvas_h - 16.0).max(16.0));
            (cx_clamped, cy_clamped)
        };

        struct SpokePos {
            word: String,
            gloss: Option<String>,
            texture_match: bool,
            flat_idx: usize,
            x: f32,
            y: f32,
            w: f32,
            highlighted: bool,
            leaves: Vec<LeafPos>,
        }
        struct LeafPos {
            word: String,
            via: String,
            gloss: Option<String>,
            texture_match: bool,
            flat_idx: usize,
            x: f32,
            y: f32,
            w: f32,
            highlighted: bool,
        }

        let n_spokes = constellation.spokes.len().max(1);
        let mut positioned_spokes: Vec<SpokePos> = Vec::with_capacity(n_spokes);
        let mut flat_cursor = 0usize;

        for (i, spoke) in constellation.spokes.iter().enumerate() {
            let spoke_flat_idx = flat_cursor;
            flat_cursor += 1;

            // Offset by +PI/6 for 6 spokes so pills form a balanced horizontal hexagon
            let angle = -PI / 2.0
                + (i as f32) * (2.0 * PI / (n_spokes as f32))
                + if n_spokes == 6 { PI / 6.0 } else { 0.0 };
            let sw = est_pill_w(&spoke.word, 22.0);
            let (sx, sy) = clamp_xy(cx_p + rx1 * angle.cos(), cy_p + ry1 * angle.sin(), sw);

            let shown_leaves = spoke.leaves.len().min(max_leaves_per_spoke);
            let mut leaves_pos = Vec::with_capacity(shown_leaves);
            let mut any_leaf_focused = false;

            for (j, leaf) in spoke.leaves.iter().enumerate() {
                let leaf_flat_idx = flat_cursor;
                flat_cursor += 1;
                if j >= shown_leaves {
                    continue;
                }
                let spread = match shown_leaves {
                    0 | 1 => 0.0,
                    2 => 0.28,
                    _ => 0.44,
                };
                let step = if shown_leaves <= 1 {
                    0.0
                } else {
                    spread / ((shown_leaves - 1) as f32)
                };
                let l_angle = angle + ((j as f32) - (shown_leaves as f32 - 1.0) * 0.5) * step;
                let lw = est_pill_w(&leaf.word, 18.0);
                let (lx, ly) =
                    clamp_xy(cx_p + rx2 * l_angle.cos(), cy_p + ry2 * l_angle.sin(), lw);
                let leaf_hi = focus_word
                    .as_deref()
                    .is_some_and(|fw| fw.eq_ignore_ascii_case(&leaf.word));
                if leaf_hi {
                    any_leaf_focused = true;
                }
                leaves_pos.push(LeafPos {
                    word: leaf.word.clone(),
                    via: spoke.word.clone(),
                    gloss: leaf.gloss_hint.clone(),
                    texture_match: leaf.texture_match,
                    flat_idx: leaf_flat_idx,
                    x: lx,
                    y: ly,
                    w: lw,
                    highlighted: leaf_hi,
                });
            }

            let spoke_hi = any_leaf_focused
                || focus_word
                    .as_deref()
                    .is_some_and(|fw| fw.eq_ignore_ascii_case(&spoke.word));

            positioned_spokes.push(SpokePos {
                word: spoke.word.clone(),
                gloss: spoke.gloss_hint.clone(),
                texture_match: spoke.texture_match,
                flat_idx: spoke_flat_idx,
                x: sx,
                y: sy,
                w: sw,
                highlighted: spoke_hi,
                leaves: leaves_pos,
            });
        }

        // Prepare vector edges for the GPUI canvas layer
        let edges: Vec<(f32, f32, f32, f32, bool, bool)> = {
            let mut v = Vec::new();
            for sp in &positioned_spokes {
                v.push((cx_p, cy_p, sp.x, sp.y, sp.highlighted, true));
                for lf in &sp.leaves {
                    v.push((sp.x, sp.y, lf.x, lf.y, lf.highlighted || sp.highlighted, false));
                }
            }
            v
        };

        let edge_layer = gpui_kit::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let ox: f32 = bounds.origin.x.into();
                let oy: f32 = bounds.origin.y.into();

                // Soft orbital guide rings
                for (rx, ry, alpha) in [(rx1, ry1, 0.22f32), (rx2, ry2, 0.14f32)] {
                    let mut ring = gpui_kit::PathBuilder::stroke(px(1.0));
                    let segs = 48usize;
                    for s in 0..=segs {
                        let a = (s as f32) * (2.0 * PI / segs as f32);
                        let p = point(px(ox + cx_p + rx * a.cos()), px(oy + cy_p + ry * a.sin()));
                        if s == 0 {
                            ring.move_to(p);
                        } else {
                            ring.line_to(p);
                        }
                    }
                    if let Ok(path) = ring.build() {
                        window.paint_path(path, border_col.opacity(alpha));
                    }
                }

                // Vector spokes (inner + outer)
                for &(x0, y0, x1, y1, hi, is_inner) in &edges {
                    let width = if hi {
                        if is_inner { 2.0 } else { 1.6 }
                    } else if is_inner {
                        1.4
                    } else {
                        1.0
                    };
                    let col = if hi {
                        primary.opacity(if is_inner { 0.85 } else { 0.72 })
                    } else {
                        border_col.opacity(if is_inner { 0.65 } else { 0.38 })
                    };
                    let mut pb = gpui_kit::PathBuilder::stroke(px(width));
                    pb.move_to(point(px(ox + x0), px(oy + y0)));
                    pb.line_to(point(px(ox + x1), px(oy + y1)));
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, col);
                    }
                }
            },
        )
        .size_full();

        let mut field = div()
            .id("lexicon-constellation-canvas")
            .test_support()
            .relative()
            .w(px(canvas_w))
            .h(px(canvas_h))
            .rounded_md()
            .bg(secondary.opacity(0.28))
            .border_1()
            .border_color(border_col.opacity(0.45))
            .overflow_hidden()
            .child(div().absolute().inset_0().child(edge_layer));

        // Render outer 2-hop leaf pills first (beneath spokes & center)
        for sp in &positioned_spokes {
            for lf in &sp.leaves {
                let is_sel = lf.flat_idx == self.lexicon.selected_idx;
                let word_click = lf.word.clone();
                let word_hover = lf.word.clone();
                let gloss_hover = lf.gloss.clone();
                let via_hover = lf.via.clone();
                let flat_idx = lf.flat_idx;
                field = field.child(
                    div()
                        .id(SharedString::from(format!("lexicon-web-node-{flat_idx}")))
                        .test_support()
                        .absolute()
                        .left(px(lf.x - lf.w * 0.5))
                        .top(px(lf.y - 13.0))
                        .w(px(lf.w))
                        .px_1p5()
                        .py_0p5()
                        .rounded_full()
                        .bg(if is_sel || lf.highlighted {
                            primary.opacity(0.20)
                        } else {
                            bg.opacity(0.94)
                        })
                        .border_1()
                        .border_color(if is_sel || lf.highlighted {
                            primary
                        } else if lf.texture_match {
                            primary.opacity(0.55)
                        } else {
                            border_col.opacity(0.70)
                        })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                            if *hovered {
                                let gloss = gloss_hover
                                    .clone()
                                    .or_else(|| this.lookup_lexicon_gloss_cached(&word_hover));
                                this.lexicon.web_hover_word =
                                    Some((word_hover.clone(), gloss, Some(via_hover.clone())));
                                cx.notify();
                            }
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                if ev.click_count >= 2 {
                                    this.apply_lexicon_word(&word_click, window, cx);
                                } else {
                                    this.lookup_lexicon_word_scratch(
                                        word_click.clone(),
                                        true,
                                        window,
                                        cx,
                                    );
                                    this.refocus_lexicon_popover(window, cx);
                                }
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(if lf.texture_match || is_sel || lf.highlighted {
                                    primary
                                } else {
                                    fg.opacity(0.88)
                                })
                                .truncate()
                                .child(lf.word.clone()),
                        ),
                );
            }
        }

        // Render inner 1-hop spoke pills
        for sp in &positioned_spokes {
            let is_sel = sp.flat_idx == self.lexicon.selected_idx;
            let word_click = sp.word.clone();
            let word_hover = sp.word.clone();
            let gloss_hover = sp.gloss.clone();
            let flat_idx = sp.flat_idx;
            field = field.child(
                div()
                    .id(SharedString::from(format!("lexicon-web-node-{flat_idx}")))
                    .test_support()
                    .absolute()
                    .left(px(sp.x - sp.w * 0.5))
                    .top(px(sp.y - 14.0))
                    .w(px(sp.w))
                    .px_2()
                    .py_0p5()
                    .rounded_full()
                    .bg(if is_sel || sp.highlighted {
                        primary.opacity(0.24)
                    } else {
                        secondary.opacity(0.95)
                    })
                    .border_1()
                    .border_color(if is_sel || sp.highlighted {
                        primary
                    } else if sp.texture_match {
                        primary.opacity(0.75)
                    } else {
                        border_col
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            let gloss = gloss_hover
                                .clone()
                                .or_else(|| this.lookup_lexicon_gloss_cached(&word_hover));
                            this.lexicon.web_hover_word = Some((word_hover.clone(), gloss, None));
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            if ev.click_count >= 2 {
                                this.apply_lexicon_word(&word_click, window, cx);
                            } else {
                                this.lookup_lexicon_word_scratch(
                                    word_click.clone(),
                                    true,
                                    window,
                                    cx,
                                );
                                this.refocus_lexicon_popover(window, cx);
                            }
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(if sp.texture_match || is_sel || sp.highlighted {
                                primary
                            } else {
                                fg
                            })
                            .truncate()
                            .child(sp.word.clone()),
                    ),
            );
        }

        // Render center seed pill on top
        let seed_w = est_pill_w(&seed_word, 28.0);
        let seed_insert = seed_word.clone();
        let seed_gloss = constellation
            .seed_gloss
            .clone()
            .or_else(|| entry.senses.first().map(|s| s.gloss.clone()));
        field = field.child(
            div()
                .id("lexicon-web-seed-node")
                .test_support()
                .absolute()
                .left(px(cx_p - seed_w * 0.5))
                .top(px(cy_p - 15.0))
                .w(px(seed_w))
                .px_2p5()
                .py_0p5()
                .rounded_full()
                .bg(primary.opacity(0.20))
                .border_2()
                .border_color(primary)
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .tooltip(|window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new("Click to insert into Prompt")
                        .build(window, cx)
                })
                .on_hover(cx.listener({
                    let sw = seed_word.clone();
                    let sg = seed_gloss.clone();
                    move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            this.lexicon.web_hover_word = Some((sw.clone(), sg.clone(), None));
                            cx.notify();
                        }
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.apply_lexicon_word(&seed_insert, window, cx);
                        cx.stop_propagation();
                    }),
                )
                .child(
                    div()
                        .text_base()
                        .font_bold()
                        .text_color(fg)
                        .truncate()
                        .child(seed_word.clone()),
                ),
        );

        // Inspector strip below the constellation: shows hovered or selected node's meaning
        let (insp_word, insp_gloss, insp_rel) =
            if let Some((ref w, ref g, ref via)) = self.lexicon.web_hover_word {
                (
                    w.clone(),
                    g.clone(),
                    via.as_ref()
                        .map(|v| format!("via {v}"))
                        .unwrap_or_else(|| {
                            if w.eq_ignore_ascii_case(&seed_word) {
                                "center".to_string()
                            } else {
                                "direct".to_string()
                            }
                        }),
                )
            } else if let Some(sel) = self.lexicon.web_nodes.get(self.lexicon.selected_idx) {
                (
                    sel.word.clone(),
                    sel.gloss_hint.clone(),
                    sel.via
                        .as_ref()
                        .map(|v| format!("via {v}"))
                        .unwrap_or_else(|| "direct".to_string()),
                )
            } else {
                (seed_word.clone(), seed_gloss, "center".to_string())
            };

        let inspector = div()
            .id("lexicon-web-inspector")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .px_2()
            .py_1()
            .rounded_sm()
            .bg(secondary.opacity(0.45))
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
                            .flex_shrink_0()
                            .text_base()
                            .font_semibold()
                            .text_color(fg)
                            .child(insp_word),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_base()
                            .text_color(primary)
                            .child(format!("({insp_rel})")),
                    )
                    .when_some(insp_gloss, |row, g| {
                        row.child(
                            div()
                                .min_w_0()
                                .text_base()
                                .text_color(muted_fg)
                                .truncate()
                                .child(format!("— {g}")),
                        )
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_base()
                    .text_color(muted_fg)
                    .child("Click re-center · 2× insert"),
            );

        container = container.child(field).child(inspector);
        container
    }

    /// 2×2 Live Multi-Category Spark Board (SP1):
    /// Shows all 4 categories (Constraint, Visual, Story, Palette) at once — or 4 variations of a single
    /// filtered category — with per-card Pin, single-card ↻ Roll, single-card → Pull, and Roll All / Pull All.
    fn render_lexicon_spark_board(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let border = theme.border;
        let secondary = theme.secondary;
        let mono_font = theme.mono_font_family.clone();

        let spark_cat = self.lexicon.spark_category;
        let pinned_count = self.lexicon.spark_pinned.iter().filter(|&&p| p).count();
        let pull_all_lbl = if pinned_count > 0 {
            format!("→ Pull Pinned ({pinned_count})")
        } else {
            "→ Pull All".to_string()
        };

        let header = div()
            .flex_shrink_0()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(div().text_base().text_color(muted_fg).child("Category"))
                    .child(
                        div().w(px(142.)).child(
                            Select::new(&self.lexicon.spark_cat_select)
                                .id("lexicon-spark-cat-select")
                                .small()
                                .text_base()
                                .accessibility_label("Spark category")
                                .menu_width(px(156.)),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .id("lexicon-spark-reroll")
                            .test_support()
                            .cursor_pointer()
                            .text_base()
                            .text_color(primary)
                            .hover(|s| s.underline())
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(
                                    "Roll all unpinned Spark cards (Ctrl+Tab)",
                                )
                                .build(window, cx)
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.roll_lexicon_spark_board(spark_cat, true, cx);
                                    this.refocus_lexicon_popover(window, cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .child("↻ Roll All"),
                    )
                    .when(!self.lexicon.spark_board.is_empty(), |row| {
                        row.child(
                            div()
                                .id("lexicon-spark-pull")
                                .test_support()
                                .cursor_pointer()
                                .text_base()
                                .font_semibold()
                                .text_color(primary)
                                .hover(|s| s.underline())
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.pull_lexicon_spark_selection(window, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(pull_all_lbl),
                        )
                    }),
            );

        let parse_hex_rgb = |hex: &str| -> Option<u32> {
            let trimmed = hex.trim().trim_start_matches('#');
            if trimmed.len() == 6 {
                u32::from_str_radix(trimmed, 16).ok()
            } else {
                None
            }
        };

        let render_card = |idx: usize, spark: &CreativeSpark| {
            let pinned = *self.lexicon.spark_pinned.get(idx).unwrap_or(&false);
            let pull_txt = spark.prompt_text();
            let hexes = spark.hex_colors.clone();
            div()
                .id(SharedString::from(format!("lexicon-spark-card-{idx}")))
                .test_support()
                .flex_1()
                .min_w_0()
                .p_2p5()
                .rounded_md()
                .bg(if pinned {
                    primary.opacity(0.10)
                } else {
                    secondary.opacity(0.62)
                })
                .border_1()
                .border_color(if pinned {
                    primary.opacity(0.85)
                } else {
                    border.opacity(0.70)
                })
                .border_l_2()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            div()
                                .min_w_0()
                                .text_base()
                                .font_semibold()
                                .text_color(primary)
                                .truncate()
                                .child(format!("✦ {}", spark.category.label())),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .id(SharedString::from(format!("lexicon-spark-pin-{idx}")))
                                        .test_support()
                                        .cursor_pointer()
                                        .text_base()
                                        .text_color(if pinned { primary } else { muted_fg })
                                        .hover(|s| s.text_color(primary).underline())
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "Keep this card locked when rolling the board",
                                            )
                                            .build(window, cx)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, window, cx| {
                                                this.toggle_lexicon_spark_pin(idx, cx);
                                                this.refocus_lexicon_popover(window, cx);
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .child(if pinned { "Pinned" } else { "Pin" }),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("lexicon-spark-roll-{idx}")))
                                        .test_support()
                                        .cursor_pointer()
                                        .text_base()
                                        .text_color(muted_fg)
                                        .hover(|s| s.text_color(primary))
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "Re-roll this card",
                                            )
                                            .build(window, cx)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, window, cx| {
                                                this.reroll_lexicon_spark_slot(idx, cx);
                                                this.refocus_lexicon_popover(window, cx);
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .child("↻"),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("lexicon-spark-pull-{idx}")))
                                        .test_support()
                                        .cursor_pointer()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(primary)
                                        .hover(|s| s.underline())
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "Pull just this card into Prompt",
                                            )
                                            .build(window, cx)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, window, cx| {
                                                this.lexicon.open = false;
                                                this.pull_text_into_prompt(
                                                    pull_txt.clone(),
                                                    "Inserted Spark into Prompt",
                                                    window,
                                                    cx,
                                                );
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .child("→"),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_base()
                        .font_semibold()
                        .text_color(fg)
                        .child(spark.title.clone()),
                )
                .child(
                    div()
                        .text_base()
                        .text_color(fg.opacity(0.88))
                        .child(spark.body.clone()),
                )
                .when(!hexes.is_empty(), |col| {
                    col.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .children(hexes.into_iter().map(|hx| {
                                let swatch_rgb = parse_hex_rgb(&hx);
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .when_some(swatch_rgb, |r, c| {
                                        r.child(
                                            div()
                                                .w(px(11.))
                                                .h(px(11.))
                                                .rounded_full()
                                                .bg(rgb(c))
                                                .border_1()
                                                .border_color(border),
                                        )
                                    })
                                    .child(
                                        div()
                                            .text_base()
                                            .font_family(mono_font.clone())
                                            .text_color(muted_fg)
                                            .child(hx),
                                    )
                            })),
                    )
                })
        };

        let mut grid = div()
            .id("lexicon-spark-card")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2();

        for (row_idx, pair) in self.lexicon.spark_board.chunks(2).enumerate() {
            let mut row = div().w_full().flex().flex_row().items_stretch().gap_2();
            for (col_idx, spark) in pair.iter().enumerate() {
                let idx = row_idx * 2 + col_idx;
                row = row.child(render_card(idx, spark));
            }
            grid = grid.child(row);
        }

        div()
            .flex_shrink_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(header)
            .child(grid)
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
                                    .child("Lexicon Guide"),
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
                    let tip = SharedString::from(format!("{combo} — {desc}"));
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
                                    .child(combo),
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
