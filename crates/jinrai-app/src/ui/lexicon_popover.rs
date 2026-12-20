use crate::*;

impl JinraiApp {
    /// Cursor-anchored, resizable Editorial Lexicon Popover (Option C + R1 + AI-1 + S1):
    /// - Zero labeled buttons (only `[×]` close icon once dictionary is installed)
    /// - Row 1: Search input (`Enter` submits & shifts focus to list) + Mode dropdown (`Synonyms` | `Word-Web` | `Spark`) + `[×]`
    /// - Body: Full-width unobstructed headword + IPA pronunciation, full multi-line definitions & etymology,
    ///   inline `Register` / `Texture` dropdown, and selectable Synonyms / Word-Web / Spark stream
    /// - Footer: Subtle clickable AI text links (`Rank for sentence (a) · Explain nuance (n)`) + resize handles on top/right/bottom/corners
    pub(crate) fn render_lexicon_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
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

        let mut body = div()
            .id("jinrai-lexicon-list")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.lexicon.scroll)
            .pr_3()
            .flex()
            .flex_col()
            .gap_2();

        if self.lexicon.mode == LexiconMode::Spark {
            // Dedicated offline Spark view (S1 — zero boxed buttons!)
            let spark_cat = self.lexicon.spark_category;
            let spark_bar = div()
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
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Category"),
                        )
                        .child(
                            div().w(px(136.)).child(
                                Select::new(&self.lexicon.spark_cat_select)
                                    .id("lexicon-spark-cat-select")
                                    .small()
                                    .text_base()
                                    .accessibility_label("Spark category")
                                    .menu_width(px(150.)),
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
                                .text_color(theme.primary)
                                .hover(|s| s.underline())
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        this.roll_lexicon_spark(spark_cat, cx);
                                        this.refocus_lexicon_popover(window, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("↻ Roll another (s)"),
                        )
                        .when_some(self.lexicon.spark_card.as_ref(), |row, spark| {
                            let pull_txt = spark.prompt_text();
                            row.child(
                                div()
                                    .id("lexicon-spark-pull")
                                    .test_support()
                                    .cursor_pointer()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.primary)
                                    .hover(|s| s.underline())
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
                                    .child("→ Pull into Prompt"),
                            )
                        }),
                );
            body = body.child(spark_bar);

            if let Some(ref spark) = self.lexicon.spark_card {
                let hexes = spark.hex_colors.clone();
                body = body.child(
                    div()
                        .id("lexicon-spark-card")
                        .test_support()
                        .flex_shrink_0()
                        .w_full()
                        .p_3()
                        .rounded_md()
                        .bg(theme.secondary.opacity(0.65))
                        .border_l_2()
                        .border_color(theme.primary)
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_base()
                                .font_semibold()
                                .text_color(theme.primary)
                                .child(format!("✦ {} — {}", spark.category.label(), spark.title)),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.foreground)
                                .child(spark.body.clone()),
                        )
                        .when(!hexes.is_empty(), |col| {
                            col.child(
                                div()
                                    .text_base()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_color(theme.muted_foreground)
                                    .child(hexes.join("  ·  ")),
                            )
                        }),
                );
            }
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
                                    .large().h(px(28.)).px_2()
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
                                    .large().h(px(28.)).px_2()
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
            } else {
                // ── Hero Word & IPA Pronunciation (100% full width, never truncated!) ──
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
                            let shown = if self.lexicon.tab_full_def || etym.chars().count() <= 160 {
                                etym.clone()
                            } else {
                                format!("{}…", etym.chars().take(160).collect::<String>())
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

                // Optional inline AI nuance note (formatted Markdown, never saved to disk)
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

                // ── Full Multi-Line Definitions (unclipped!) ──
                if !entry.senses.is_empty() {
                    let total_senses = entry.senses.len();
                    let visible_senses = if self.lexicon.tab_full_def {
                        total_senses
                    } else {
                        total_senses.min(3)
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
                    if total_senses > 3 {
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

                // ── Exploration Section (Synonyms or Word-Web) ──
                if self.lexicon.mode == LexiconMode::WordWeb {
                    let mut trail: Vec<String> = self.lexicon.history.clone();
                    if !entry.word.is_empty() {
                        trail.push(entry.word.clone());
                    }
                    body = body.child(
                        div()
                            .id("lexicon-web-trail")
                            .test_support()
                            .flex_shrink_0()
                            .w_full()
                            .pt_1()
                            .border_t_1()
                            .border_color(theme.border.opacity(0.55))
                            .flex()
                            .flex_wrap()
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
                                            .text_color(theme.foreground)
                                            .child("Word-Web"),
                                    )
                                    .when(!trail.is_empty(), |row| {
                                        row.child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_base()
                                                .text_color(theme.primary)
                                                .truncate()
                                                .child(trail.join(" › ")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_base()
                                            .text_color(theme.muted_foreground)
                                            .child("Texture"),
                                    )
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

                    if self.lexicon.web_nodes.is_empty() {
                        body = body.child(
                            div()
                                .flex_shrink_0()
                                .px_1()
                                .py_1()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("No associative web links found for this word."),
                        );
                    } else {
                        for (idx, node) in self.lexicon.web_nodes.iter().enumerate() {
                            let is_sel = idx == self.lexicon.selected_idx;
                            let badge = if let Some(ref via) = node.via {
                                format!("via {via}")
                            } else {
                                "direct".to_string()
                            };
                            let hop_word = node.word.clone();
                            body = body.child(
                                div()
                                    .id(SharedString::from(format!("lexicon-web-node-{idx}")))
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
                                            this.accept_lexicon_web_node(idx, window, cx);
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
                                                    .text_color(if node.texture_match {
                                                        theme.primary
                                                    } else {
                                                        theme.foreground
                                                    })
                                                    .child(node.word.clone()),
                                            )
                                            .when_some(node.gloss_hint.as_ref(), |el, g| {
                                                el.child(
                                                    div()
                                                        .min_w_0()
                                                        .text_base()
                                                        .text_color(theme.muted_foreground)
                                                        .truncate()
                                                        .child(format!("— {g}")),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .text_base()
                                                    .text_color(if node.texture_match {
                                                        theme.primary
                                                    } else {
                                                        theme.muted_foreground
                                                    })
                                                    .child(badge),
                                            )
                                            .child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "lexicon-web-step-{idx}"
                                                    )))
                                                    .test_support()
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
                                    ),
                            );
                        }
                    }
                } else {
                    // Synonyms section header with explicit "Register" dropdown (no cryptic "reg"!)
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
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child("Synonyms"),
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
                        for (idx, syn) in self.lexicon.candidates.iter().enumerate() {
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
        }

        // ── Footer (AI-1 clickable text links + clickable history trail + R1 resize grip) ──
        let ai_busy = self.lexicon.ai_busy;
        let show_ai_links = has_store && has_entry && self.lexicon.mode != LexiconMode::Spark;
        let show_history_back = !self.lexicon.history.is_empty() && self.lexicon.mode != LexiconMode::Spark;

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
                    .when(show_history_back, |row| {
                        let back_word = self
                            .lexicon
                            .history
                            .last()
                            .cloned()
                            .unwrap_or_default();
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
                                    "Rank for sentence (a)"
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
                                .child("Explain nuance (n)"),
                        )
                    })
                    .when(!show_ai_links && !show_history_back, |row| {
                        row.child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Enter look up • / search • Alt+W Web • Alt+S Spark"),
                        )
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child("Esc"),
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
                // Alt+ hotkeys work even while typing inside the Lexicon search input
                if ks.modifiers.alt && !ks.modifiers.control && !ks.modifiers.platform {
                    match ks.key.as_str() {
                        "w" => {
                            this.toggle_lexicon_web_mode(cx);
                            cx.stop_propagation();
                        }
                        "s" => {
                            this.roll_lexicon_spark(this.lexicon.spark_category, cx);
                            cx.stop_propagation();
                        }
                        "t" if this.lexicon.web_mode => {
                            this.cycle_lexicon_web_texture(cx);
                            cx.stop_propagation();
                        }
                        "r" => {
                            if this.lexicon.web_mode {
                                this.cycle_lexicon_web_texture(cx);
                            } else {
                                this.cycle_lexicon_register(cx);
                            }
                            cx.stop_propagation();
                        }
                        _ => {}
                    }
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.lexicon_search_focused(window, cx)
                        && !this.prompt.input.focus_handle(cx).is_focused(window)
                    {
                        this.refocus_lexicon_popover(window, cx);
                    }
                    cx.stop_propagation();
                }),
            )
            // Row 1: Search bar + Mode dropdown + Close icon (ZERO labeled buttons!)
            .child(
                div()
                    .flex_shrink_0()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(IconName::Search).xsmall().text_color(theme.muted_foreground))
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
                                this.lexicon.open = false;
                                this.prompt.input
                                    .update(cx, |ed, cx| ed.focus(window, cx));
                                cx.notify();
                            })),
                    ),
            )
            // Scrollable Editorial Stream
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
}
