use crate::*;

impl JinraiApp {
    /// Unified floating searchable picker popup used by ALL searchable dropdowns (`Session` Alt+S,
    /// `Model` Alt+M, `WorkspaceDoc` Alt+F, and ComfyUI `Workflow`/`Aspect Ratio`/`Sampler`/`Scheduler`).
    /// Identical keyboard UX to History/Predictive/Slash: steals focus immediately on open, filters
    /// live as you type, navigates with ↑/↓, confirms with Enter/Tab/Click, dismisses with Esc/Click-outside.
    pub(crate) fn render_active_picker_overlay(
        &self,
        kind: PickerKind,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let current_label = self.picker_display_label(kind);
        let bounds = self
            .overlays.picker_trigger_bounds
            .get(&kind)
            .map(|c| c.get())
            .unwrap_or_default();

        let popup_w = f32::from(bounds.size.width)
            .max(kind.min_popup_width())
            .min(460.0);

        let (anchor_pos, anchor) = if bounds.size.width > px(0.) && bounds.size.height > px(0.) {
            if kind.opens_above() {
                (
                    point(bounds.origin.x, (bounds.origin.y - px(4.)).max(px(8.))),
                    Anchor::BottomLeft,
                )
            } else {
                (
                    point(bounds.origin.x, bounds.bottom() + px(4.)),
                    Anchor::TopLeft,
                )
            }
        } else if kind.opens_above() {
            (point(px(320.), px(520.)), Anchor::BottomLeft)
        } else {
            (point(px(140.), px(96.)), Anchor::TopLeft)
        };

        let total = self.overlays.picker_filtered.len();

        let mut rows = div()
            .id("jinrai-picker-list")
            .w_full()
            .flex()
            .flex_col()
            .gap_0p5()
            .max_h(px(280.))
            .overflow_y_scroll()
            .track_scroll(&self.overlays.picker_scroll)
            .pr_3();

        if total == 0 {
            rows = rows.child(
                div()
                    .flex_shrink_0()
                    .px_2()
                    .py_2()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child("No matching items"),
            );
        } else {
            for (idx, item) in self.overlays.picker_filtered.iter().enumerate() {
                let item = item.clone();
                let item_click = item.clone();
                let selected = idx == self.overlays.picker_selected_idx;
                let is_current = !current_label.is_empty() && item == current_label;
                let row_bg = if selected {
                    theme.primary
                } else {
                    theme.background
                };
                let text_fg = if selected {
                    theme.primary_foreground
                } else {
                    theme.foreground
                };
                rows = rows.child(
                    div()
                        .id(SharedString::from(format!("picker-hit-{idx}")))
                        .test_support()
                        .flex_shrink_0()
                        .w_full()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .bg(row_bg)
                        .hover(|s| {
                            if selected {
                                s
                            } else {
                                s.bg(theme.list_hover)
                            }
                        })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.confirm_picker_item(kind, item_click.clone(), window, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_base()
                                .truncate()
                                .text_color(text_fg)
                                .child(item),
                        )
                        .when(is_current, |el| {
                            el.child(Icon::new(IconName::Check).xsmall().text_color(text_fg))
                        }),
                );
            }
        }

        let count_hint = if total == self.overlays.picker_all_items.len() {
            format!("{total} • ↑↓ Enter/Tab Esc")
        } else {
            format!("{total}/{} • ↑↓ Enter/Tab Esc", self.overlays.picker_all_items.len())
        };

        let popup_card = div()
            .id("jinrai-picker-popup")
            .test_support()
            .occlude()
            .w(px(popup_w))
            .max_w(px(460.))
            .p_2()
            .gap_1p5()
            .rounded_lg()
            .bg(theme.popover)
            .border_1()
            .border_color(theme.primary)
            .shadow_xl()
            .overflow_hidden()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_1()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.primary)
                            .child(kind.title()),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(count_hint),
                    ),
            )
            .child(
                Input::new(&self.overlays.picker_search_input)
                    .id("picker-search-input")
                    .aria_label(kind.search_placeholder())
                    .text_base(),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .child(rows)
                    .child(Scrollbar::vertical(&self.overlays.picker_scroll)),
            );

        div()
            .id("jinrai-picker-backdrop")
            .absolute()
            .inset_0()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_picker(window, cx);
                    cx.stop_propagation();
                }),
            )
            .child(
                deferred(
                    anchored()
                        .position(anchor_pos)
                        .anchor(anchor)
                        .snap_to_window_with_margin(px(8.0))
                        .child(popup_card),
                )
                .with_priority(2),
            )
    }


    pub(crate) fn render_history_popup(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let sess_name = self.active_session_name();
        let mut list = div()
            .id("jinrai-history-list")
            .flex()
            .flex_col()
            .gap_0p5()
            .max_h(px(230.))
            .overflow_y_scroll();
        if self.prompt.history_matches.is_empty() {
            list = list.child(
                div()
                    .px_2()
                    .py_1p5()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child("No matching prompts in this session's history"),
            );
        } else {
            for (idx, item) in self.prompt.history_matches.iter().enumerate() {
                let selected = idx == self.prompt.history_selected_idx;
                let row_bg = if selected {
                    theme.primary
                } else {
                    theme.background
                };
                let text_fg = if selected {
                    theme.primary_foreground
                } else {
                    theme.foreground
                };
                let single_line = item
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ↵ ");
                let preview = if single_line.chars().count() > 110 {
                    format!("{}…", single_line.chars().take(109).collect::<String>())
                } else {
                    single_line
                };
                list = list.child(
                    div()
                        .id(SharedString::from(format!("hist-hit-{idx}")))
                        .w_full()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .bg(row_bg)
                        .hover(|s| {
                            if selected {
                                s
                            } else {
                                s.bg(theme.list_hover)
                            }
                        })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.accept_history_item(idx, window, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_base()
                                .text_color(text_fg)
                                .child(preview),
                        )
                        .test_support(),
                );
            }
        }

        let ib = self.prompt.input.read(cx).input_bounds();
        let anchor_pos = point(ib.origin.x, (ib.origin.y - px(4.0)).max(px(8.0)));
        let popup_w = f32::from(ib.size.width).clamp(360.0, 620.0);

        let popup_card = div()
            .id("jinrai-history-popup")
            .test_support()
            .w(px(popup_w))
            .max_w(px(640.0))
            .p_2()
            .gap_1p5()
            .flex()
            .flex_col()
            .rounded_md()
            .bg(theme.background)
            .border_1()
            .border_color(theme.primary)
            .shadow_lg()
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.handle_history_keydown(ev, window, cx);
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(IconName::Clock).xsmall().text_color(theme.primary))
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.primary)
                            .child(format!("History ({sess_name}):")),
                    )
                    .child(
                        div().flex_1().child(
                            Input::new(&self.prompt.history_search_input)
                                .id("history-search-input")
                                .aria_label("Reverse prompt history search")
                                .text_base(),
                        ),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "{} matches • ↑/↓ • Enter",
                                self.prompt.history_matches.len()
                            )),
                    )
                    .child(
                        Button::new("history-close")
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip("Close (Esc)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.prompt.history_popup_open = false;
                                this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                                cx.notify();
                            })),
                    ),
            )
            .child(list);

        deferred(
            anchored()
                .position(anchor_pos)
                .anchor(Anchor::BottomLeft)
                .snap_to_window_with_margin(px(8.0))
                .child(popup_card),
        )
        .with_priority(10)
    }


    pub(crate) fn render_predictive_popup(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let mut rows = div()
            .id("jinrai-predictive-list")
            .flex()
            .flex_col()
            .gap_0p5()
            .max_h(px(300.))
            .overflow_y_scroll();
        for (idx, item) in self.prompt.predictive_items.iter().enumerate() {
            let selected = idx == self.prompt.predictive_selected_idx;
            let row_bg = if selected {
                theme.primary
            } else {
                theme.background
            };
            let text_fg = if selected {
                theme.primary_foreground
            } else {
                theme.foreground
            };
            let tag_fg = if selected {
                theme.primary_foreground.opacity(0.85)
            } else if item.source == SuggestionSource::Spelling {
                theme.warning
            } else if item.source == SuggestionSource::DocStructure {
                theme.primary
            } else {
                theme.muted_foreground
            };
            let display_label = item
                .label
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" ↵ ");
            let tag = format!("[{}]", item.source.tag());

            rows = rows.child(
                div()
                    .id(SharedString::from(format!("pred-hit-{idx}")))
                    .w_full()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(row_bg)
                    .hover(|s| {
                        if selected {
                            s
                        } else {
                            s.bg(theme.list_hover)
                        }
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.accept_predictive_item(idx, window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_base()
                            .text_color(text_fg)
                            .child(display_label),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(tag_fg)
                            .child(tag),
                    )
                    .test_support(),
            );
        }

        // Anchor directly at the live caret position in window coordinates (directly above the caret line)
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

        let popup_card = div()
            .id("jinrai-predictive-popup")
            .test_support()
            .w(px(380.0))
            .max_w(px(520.0))
            .p_2()
            .gap_1p5()
            .flex()
            .flex_col()
            .rounded_md()
            .bg(theme.background)
            .border_1()
            .border_color(theme.primary)
            .shadow_lg()
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                if ks.key == "escape"
                    || (ks.modifiers.control && !ks.modifiers.alt && ks.key == "[")
                {
                    this.close_overlays(window, cx);
                    cx.stop_propagation();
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(Icon::new(IconName::Sparkles).xsmall().text_color(theme.primary))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.primary)
                                    .child(format!("Suggestions ({})", self.prompt.predictive_items.len())),
                            ),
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
                                    .child("↑/↓ • Enter/Tab • Esc"),
                            )
                            .child(
                                Button::new("pred-close")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.prompt.predictive_popup_open = false;
                                        this.prompt.predictive_items.clear();
                                        this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(rows);

        deferred(
            anchored()
                .position(anchor_pos)
                .anchor(Anchor::BottomLeft)
                .snap_to_window_with_margin(px(8.0))
                .child(popup_card),
        )
        .with_priority(10)
    }


    /// Cursor-anchored offline English Dictionary & Thesaurus popover (Vim `K` / `Alt+L`).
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
        let has_store = self.lexicon.store.is_some();
        let installing = self.lexicon.install_progress.is_some();
        let query_word = self.active_lexicon_word().unwrap_or_default();
        let has_history = !self.lexicon.history.is_empty();
        let has_entry = self.lexicon.entry.as_ref().is_some_and(|e| !e.is_empty());

        let register_btn = if self.lexicon.web_mode {
            Button::new("lexicon-texture-btn")
                .large().h(px(28.)).px_2()
                .outline()
                .label(self.lexicon.web_texture.label())
                .tooltip("Sensory texture lens (All / Visual / Tactile / Atmospheric / Archaic) — press 't' or 'r' to cycle")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.cycle_lexicon_web_texture(cx);
                    this.refocus_lexicon_popover(window, cx);
                }))
        } else {
            Button::new("lexicon-register-btn")
                .large().h(px(28.)).px_2()
                .outline()
                .label(self.lexicon.register.label())
                .tooltip(format!(
                    "Register lens: {} — press 'r' to cycle",
                    self.lexicon.register.description()
                ))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.cycle_lexicon_register(cx);
                    this.refocus_lexicon_popover(window, cx);
                }))
        };

        let spark_btn = {
            let b = Button::new("lexicon-spark-btn")
                .xsmall()
                .icon(Icon::new(IconName::Sparkles))
                .tooltip("Roll offline Creative Spark (press 's' or Alt+S)")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.roll_lexicon_spark(SparkCategory::All, cx);
                    this.refocus_lexicon_popover(window, cx);
                }));
            if self.lexicon.spark_card.is_some() {
                b.primary()
            } else {
                b.outline()
            }
        };

        let web_btn = {
            let b = Button::new("lexicon-web-btn")
                .large().h(px(28.)).px_2()
                .label("Web")
                .tooltip("Toggle offline Associative Word-Web (press 'w' or Alt+W • → walk deeper • ← back • t texture)")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_lexicon_web_mode(cx);
                    this.refocus_lexicon_popover(window, cx);
                }));
            if self.lexicon.web_mode { b.primary() } else { b.outline() }
        };

        let tab_btn = Button::new("lexicon-tab-btn")
            .large().h(px(28.)).px_2()
            .outline()
            .label(if self.lexicon.tab_full_def {
                "Synonyms"
            } else {
                "Full Def"
            })
            .tooltip("Toggle Sense-Glossed Thesaurus / Full Definitions & Etymology (Tab)")
            .on_click(cx.listener(|this, _, window, cx| {
                this.lexicon.web_mode = false;
                this.lexicon.tab_full_def = !this.lexicon.tab_full_def;
                this.refocus_lexicon_popover(window, cx);
                cx.notify();
            }));

        let ask_ai_btn = Button::new("lexicon-ask-ai-btn")
            .large().h(px(28.)).px_2()
            .outline()
            .disabled(self.lexicon.ai_busy || !has_store || !has_entry)
            .label("Ask AI")
            .tooltip("Ask AI for tone, connotation & example usage (press 'n')")
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_lexicon_ask_ai(cx);
                this.refocus_lexicon_popover(window, cx);
            }));

        let ai_btn = Button::new("lexicon-ai-fit-btn")
            .large().h(px(28.)).px_2()
            .primary()
            .disabled(self.lexicon.ai_busy || !has_store || self.lexicon.candidates.is_empty())
            .label(if self.lexicon.ai_busy {
                "AI…"
            } else {
                "AI Fit"
            })
            .tooltip("Rank verified local synonyms for your active sentence with AI (press 'a')")
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_lexicon_ai_fit(cx);
                this.refocus_lexicon_popover(window, cx);
            }));

        let mut body = div()
            .id("jinrai-lexicon-list")
            .test_support()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .max_h(px(320.))
            .overflow_y_scroll()
            .track_scroll(&self.lexicon.scroll)
            .pr_3();

        // Optional inline offline Creative Spark card (triggered with 's' hotkey — zero tokens!)
        if let Some(ref spark) = self.lexicon.spark_card {
            let pull_txt = spark.prompt_text();
            let spark_cat = spark.category;
            let hexes = spark.hex_colors.clone();
            body = body.child(
                div()
                    .id("lexicon-spark-card")
                    .test_support()
                    .flex_shrink_0()
                    .w_full()
                    .px_2()
                    .py_1p5()
                    .rounded_sm()
                    .bg(theme.primary.opacity(0.10))
                    .border_1()
                    .border_color(theme.primary.opacity(0.45))
                    .flex()
                    .flex_col()
                    .gap_1()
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
                                    .text_color(theme.primary)
                                    .truncate()
                                    .child(format!("✦ {} — {}", spark.category.label(), spark.title)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .flex_shrink_0()
                                    .child(
                                        Button::new("lexicon-spark-reroll")
                                            .ghost()
                                            .xsmall()
                                            .icon(Icon::new(IconName::RefreshCw))
                                            .tooltip("Roll another Spark (press 's')")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.roll_lexicon_spark(spark_cat, cx);
                                                this.refocus_lexicon_popover(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("lexicon-spark-pull")
                                            .outline()
                                            .large().h(px(24.)).px_2()
                                            .label("Pull")
                                            .tooltip("Insert this Spark into Prompt")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.lexicon.open = false;
                                                this.pull_text_into_prompt(
                                                    pull_txt.clone(),
                                                    "Inserted Spark into Prompt",
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("lexicon-spark-close")
                                            .ghost()
                                            .xsmall()
                                            .icon(Icon::new(IconName::X))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.lexicon.spark_card = None;
                                                this.refocus_lexicon_popover(window, cx);
                                                cx.notify();
                                            })),
                                    ),
                            ),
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
                                .text_color(theme.muted_foreground)
                                .child(hexes.join("  ·  ")),
                        )
                    }),
            );
        }

        if !has_store {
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
                    .px_2()
                    .py_2()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child("Type any word above and press Enter to test meanings & synonyms, or open Alt+L / K on a prompt word."),
            );
        } else if let Some(entry) = self.lexicon.entry.as_ref() {
            // Optional in-popover AI nuance note (never written to disk)
            if let Some(ref note) = self.lexicon.ai_note {
                body = body.child(
                    div()
                        .id("lexicon-ai-note")
                        .test_support()
                        .flex_shrink_0()
                        .w_full()
                        .px_2()
                        .py_1p5()
                        .rounded_sm()
                        .bg(theme.warning.opacity(0.10))
                        .border_1()
                        .border_color(theme.warning.opacity(0.45))
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .text_base()
                                .font_semibold()
                                .text_color(theme.warning)
                                .child("AI Nuance & Usage (scratch — not saved)"),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.foreground)
                                .child(note.clone()),
                        ),
                );
            }
            // Optional Workspace glossary.md pin at top
            if let Some(ref gnote) = entry.glossary_note {
                body = body.child(
                    div()
                        .flex_shrink_0()
                        .w_full()
                        .px_2()
                        .py_1p5()
                        .rounded_sm()
                        .bg(theme.primary.opacity(0.12))
                        .border_1()
                        .border_color(theme.primary.opacity(0.45))
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .text_base()
                                .font_semibold()
                                .text_color(theme.primary)
                                .child("Project Glossary"),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.foreground)
                                .child(gnote.clone()),
                        ),
                );
            }

            if entry.is_empty() {
                if self.lexicon.suggestions.is_empty() {
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .py_2()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "No dictionary or thesaurus entry found for '{query_word}'."
                            )),
                    );
                } else {
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .py_1()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.warning)
                            .child(format!(
                                "No exact match for '{query_word}' — did you mean? (↑↓ select • Enter to look up)"
                            )),
                    );
                    for (idx, sugg) in self.lexicon.suggestions.iter().enumerate() {
                        let selected = idx == self.lexicon.selected_idx;
                        let row_bg = if selected {
                            theme.primary.opacity(0.18)
                        } else {
                            theme.background
                        };
                        let row_border = if selected {
                            theme.primary
                        } else {
                            theme.border.opacity(0.5)
                        };
                        body = body.child(
                            div()
                                .id(SharedString::from(format!("lexicon-didyoumean-{idx}")))
                                .test_support()
                                .flex_shrink_0()
                                .w_full()
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .border_1()
                                .border_color(row_border)
                                .bg(row_bg)
                                .hover(|s| {
                                    if selected {
                                        s
                                    } else {
                                        s.bg(theme.list_hover)
                                    }
                                })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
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
                }
            } else if self.lexicon.web_mode {
                // Phase 21: Offline Associative Word-Web (1-hop & 2-hop leaps + sensory texture lens)
                let mut trail: Vec<String> = self.lexicon.history.clone();
                if !entry.word.is_empty() {
                    trail.push(entry.word.clone());
                }
                if !trail.is_empty() {
                    let trail_text = trail.join(" → ");
                    body = body.child(
                        div()
                            .id("lexicon-web-trail")
                            .test_support()
                            .flex_shrink_0()
                            .w_full()
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(theme.secondary)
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
                                    .text_color(theme.primary)
                                    .truncate()
                                    .child(trail_text),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_base()
                                    .text_color(theme.muted_foreground)
                                    .child(format!("Texture: {}", self.lexicon.web_texture.label())),
                            ),
                    );
                }

                if self.lexicon.web_nodes.is_empty() {
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .py_2()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child("No associative web links found for this word — try another seed word."),
                    );
                } else {
                    for (idx, node) in self.lexicon.web_nodes.iter().enumerate() {
                        let is_sel = idx == self.lexicon.selected_idx;
                        let row_bg = if is_sel {
                            theme.primary.opacity(0.18)
                        } else {
                            theme.background
                        };
                        let badge = if let Some(ref via) = node.via {
                            format!("via {via}")
                        } else {
                            "1-hop".to_string()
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
                                .bg(row_bg)
                                .border_1()
                                .border_color(if is_sel {
                                    theme.primary
                                } else {
                                    theme.border.opacity(0.35)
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
                                        .gap_1()
                                        .child(
                                            div()
                                                .px_1()
                                                .py(px(1.))
                                                .rounded_sm()
                                                .bg(if node.texture_match {
                                                    theme.primary.opacity(0.18)
                                                } else {
                                                    theme.muted
                                                })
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
                                                .id(SharedString::from(format!("lexicon-web-step-{idx}")))
                                                .test_support()
                                                .px_1()
                                                .py(px(1.))
                                                .rounded_sm()
                                                .bg(theme.secondary)
                                                .hover(|s| s.bg(theme.primary.opacity(0.24)))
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
            } else if !self.lexicon.tab_full_def {
                // Default view: 1-line primary definition header + selectable synonyms
                if let Some(first) = entry.senses.first() {
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .w_full()
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(theme.secondary)
                            .text_base()
                            .text_color(theme.foreground.opacity(0.86))
                            .child(format!("({}) {}", first.pos, first.gloss)),
                    );
                }

                if self.lexicon.candidates.is_empty() {
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .py_2()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child("No synonyms listed for this word — press Tab for Full Def."),
                    );
                } else {
                    for (idx, syn) in self.lexicon.candidates.iter().enumerate() {
                        let selected = idx == self.lexicon.selected_idx;
                        let is_ai = syn.source == "ai";
                        let row_bg = if selected {
                            theme.primary.opacity(0.18)
                        } else if is_ai {
                            theme.warning.opacity(0.10)
                        } else {
                            theme.background
                        };
                        let row_border = if selected {
                            theme.primary
                        } else {
                            theme.border.opacity(0.5)
                        };
                        let badge = if is_ai {
                            "AI Fit".to_string()
                        } else if !syn.register_tags.is_empty() {
                            syn.register_tags[0].clone()
                        } else {
                            syn.source.clone()
                        };
                        let right_note = syn
                            .ai_note
                            .clone()
                            .or_else(|| syn.gloss_hint.clone())
                            .unwrap_or_default();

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
                                .border_color(row_border)
                                .bg(row_bg)
                                .hover(|s| {
                                    if selected {
                                        s
                                    } else {
                                        s.bg(theme.list_hover)
                                    }
                                })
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
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(theme.foreground)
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
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .flex_shrink_0()
                                        .child(
                                            div()
                                                .px_1()
                                                .py(px(1.))
                                                .rounded_sm()
                                                .bg(if is_ai {
                                                    theme.warning.opacity(0.24)
                                                } else {
                                                    theme.muted
                                                })
                                                .text_base()
                                                .text_color(if is_ai {
                                                    theme.warning
                                                } else {
                                                    theme.muted_foreground
                                                })
                                                .child(badge),
                                        )
                                        .child({
                                            let hop_word = syn.word.clone();
                                            div()
                                                .id(SharedString::from(format!("lexicon-hop-{idx}")))
                                                .test_support()
                                                .px_1()
                                                .py(px(1.))
                                                .rounded_sm()
                                                .bg(theme.secondary)
                                                .hover(|s| s.bg(theme.primary.opacity(0.24)))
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
                                                .child("→")
                                        }),
                                ),
                        );
                    }
                }

                if !entry.tucked_colloquial.is_empty() {
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .pt_1()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "{} colloquial/slang term(s) tucked aside in {} mode — press 'r' for Ideation",
                                entry.tucked_colloquial.len(),
                                self.lexicon.register.label()
                            )),
                    );
                }
            } else {
                // Full Def & Etymology tab
                if let Some(ref etym) = entry.etymology {
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .w_full()
                            .px_2()
                            .py_1p5()
                            .rounded_sm()
                            .bg(theme.secondary)
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.primary)
                                    .child("Etymology"),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .text_color(theme.foreground.opacity(0.86))
                                    .child(etym.clone()),
                            ),
                    );
                }
                for (i, sense) in entry.senses.iter().enumerate() {
                    let tags_str = if sense.register_tags.is_empty() {
                        String::new()
                    } else {
                        format!(" [{}]", sense.register_tags.join(", "))
                    };
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .w_full()
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .border_1()
                            .border_color(theme.border.opacity(0.45))
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_base()
                                    .text_color(theme.foreground)
                                    .child(format!(
                                        "{}. ({}){} {}",
                                        i + 1,
                                        sense.pos,
                                        tags_str,
                                        sense.gloss
                                    )),
                            )
                            .when_some(sense.example.as_ref(), |el, ex| {
                                el.child(
                                    div()
                                        .text_base()
                                        .italic()
                                        .text_color(theme.muted_foreground)
                                        .child(format!("\"{ex}\"")),
                                )
                            }),
                    );
                }
                if !entry.antonyms.is_empty() {
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .pt_1()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(format!("Antonyms: {}", entry.antonyms.join(", "))),
                    );
                }
            }
        }

        let header_word = self
            .lexicon.entry
            .as_ref()
            .map(|e| {
                if let Some(ref ipa) = e.ipa {
                    format!("{}  {ipa}", e.word)
                } else {
                    e.word.clone()
                }
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Lexicon".to_string());

        let popup_card = div()
            .id("jinrai-lexicon-popup")
            .test_support()
            .w(px(560.))
            .p_2()
            .gap_1p5()
            .flex()
            .flex_col()
            .rounded_md()
            .bg(theme.background)
            .border_1()
            .border_color(theme.primary)
            .shadow_lg()
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                if ks.key == "escape"
                    || (ks.modifiers.control && !ks.modifiers.alt && ks.key == "[")
                {
                    this.close_overlays(window, cx);
                    cx.stop_propagation();
                    return;
                }
                // Alt+ hotkeys work even while typing inside the Lexicon search input!
                if ks.modifiers.alt && !ks.modifiers.control && !ks.modifiers.platform {
                    match ks.key.as_str() {
                        "w" => {
                            this.toggle_lexicon_web_mode(cx);
                            cx.stop_propagation();
                        }
                        "s" => {
                            this.roll_lexicon_spark(SparkCategory::All, cx);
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_1()
                    .pb_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .min_w_0()
                            .child(Icon::new(IconName::BookOpen).xsmall().text_color(theme.primary))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .truncate()
                                    .child(header_word),
                            )
                            .when(has_entry && self.lexicon.scratch_word.is_some(), |row| {
                                let hw = self
                                    .lexicon.entry
                                    .as_ref()
                                    .map(|e| e.word.clone())
                                    .unwrap_or_else(|| query_word.clone());
                                let lbl = if self.lexicon.replace_span {
                                    "Replace"
                                } else {
                                    "Insert"
                                };
                                row.child(
                                    Button::new("lexicon-use-headword-btn")
                                        .large().h(px(28.)).px_2()
                                        .outline()
                                        .label(lbl)
                                        .tooltip(format!(
                                            "{lbl} '{hw}' directly into the prompt"
                                        ))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.apply_lexicon_word(&hw, window, cx);
                                        })),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .flex_shrink_0()
                            .child(register_btn)
                            .child(web_btn)
                            .child(spark_btn)
                            .child(tab_btn)
                            .child(ask_ai_btn)
                            .child(ai_btn)
                            .child(
                                Button::new("lexicon-close")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.lexicon.open = false;
                                        this.prompt.input
                                            .update(cx, |ed, cx| ed.focus(window, cx));
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .when(has_store, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .w_full()
                        .when(has_history, |row| {
                            row.child(
                                Button::new("lexicon-back-btn")
                                    .large().h(px(28.)).px_2()
                                    .outline()
                                    .label("← Back")
                                    .tooltip("Return to previous looked-up word (press 'b')")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.lexicon_go_back(window, cx);
                                        this.refocus_lexicon_popover(window, cx);
                                    })),
                            )
                        })
                        .child(
                            div()
                                .id("lexicon-search-input")
                                .test_support()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&self.lexicon.search_input).text_base()),
                        )
                        .child(
                            Button::new("lexicon-lookup-btn")
                                .large().h(px(28.)).px_2()
                                .outline()
                                .label("Lookup")
                                .tooltip("Look up the typed word (Enter)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let val = this
                                        .lexicon.search_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .to_string();
                                    if !val.is_empty() {
                                        this.lexicon.replace_span = false;
                                        this.lookup_lexicon_word_scratch(val, true, window, cx);
                                    }
                                    this.refocus_lexicon_popover(window, cx);
                                })),
                        ),
                )
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .child(body)
                    .child(Scrollbar::vertical(&self.lexicon.scroll)),
            )
            .child(
                div()
                    .px_1()
                    .pt_0p5()
                    .border_t_1()
                    .border_color(theme.border.opacity(0.6))
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child(if !self.lexicon.suggestions.is_empty() {
                        "↑↓ / Ctrl+J/K select spelling • Enter look up & list synonyms • Esc close"
                    } else if self.lexicon.web_mode {
                        "↑↓ select • Enter insert • → walk deeper • ←/b back • t texture • s Spark • w Synonyms • Esc close"
                    } else if !self.lexicon.replace_span {
                        "↑↓ select • Enter insert • → hop • w Web • s Spark • Tab Def/Syn • r reg • n Ask AI • a AI Fit • Esc close"
                    } else {
                        "↑↓ / Ctrl+J/K select • Enter replace • → hop • / search • Tab Def/Syn • r reg • n Ask AI • a AI Fit • Esc close"
                    }),
            );

        deferred(
            anchored()
                .position(anchor_pos)
                .anchor(Anchor::BottomLeft)
                .snap_to_window_with_margin(px(8.0))
                .child(popup_card),
        )
        .with_priority(10)
    }


    pub(crate) fn render_slash_popup(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let mut rows = div()
            .id("jinrai-slash-list")
            .flex()
            .flex_col()
            .gap_0p5()
            .max_h(px(230.))
            .overflow_y_scroll();
        for (idx, spec) in self.prompt.slash_matches.iter().enumerate() {
            let selected = idx == self.prompt.slash_selected_idx;
            let row_bg = if selected {
                theme.primary
            } else {
                theme.background
            };
            let cmd_fg = if selected {
                theme.primary_foreground
            } else {
                theme.primary
            };
            let desc_fg = if selected {
                theme.primary_foreground.opacity(0.9)
            } else {
                theme.foreground
            };
            rows = rows.child(
                div()
                    .id(SharedString::from(format!("slash-hit-{idx}")))
                    .w_full()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(row_bg)
                    .hover(|s| {
                        if selected {
                            s
                        } else {
                            s.bg(theme.list_hover)
                        }
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap_2()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.accept_slash_item(idx, true, window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .min_w(px(96.))
                            .text_base()
                            .font_family(theme.mono_font_family.clone())
                            .font_semibold()
                            .text_color(cmd_fg)
                            .child(spec.cmd),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_base()
                            .text_color(desc_fg)
                            .child(spec.description),
                    )
                    .test_support(),
            );
        }

        let ib = self.prompt.input.read(cx).input_bounds();
        let anchor_pos = point(ib.origin.x, (ib.origin.y - px(4.0)).max(px(8.0)));
        let popup_w = f32::from(ib.size.width).clamp(360.0, 620.0);

        let popup_card = div()
            .id("jinrai-slash-popup")
            .test_support()
            .w(px(popup_w))
            .max_w(px(640.0))
            .p_2()
            .gap_1p5()
            .flex()
            .flex_col()
            .rounded_md()
            .bg(theme.background)
            .border_1()
            .border_color(theme.primary)
            .shadow_lg()
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                if ks.key == "escape"
                    || (ks.modifiers.control && !ks.modifiers.alt && ks.key == "[")
                {
                    this.close_overlays(window, cx);
                    cx.stop_propagation();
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_1()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.primary)
                            .child(format!(
                                "Slash Commands ({} matching — ↑/↓ • Tab/Enter)",
                                self.prompt.slash_matches.len()
                            )),
                    )
                    .child(
                        Button::new("slash-close")
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.prompt.slash_matches.clear();
                                cx.notify();
                            })),
                    ),
            )
            .child(rows);

        deferred(
            anchored()
                .position(anchor_pos)
                .anchor(Anchor::BottomLeft)
                .snap_to_window_with_margin(px(8.0))
                .child(popup_card),
        )
        .with_priority(10)
    }


    /// Clean floating Workspace Modal (Alt+W / top-bar Workspace button) — never clutters Column 2!
    pub(crate) fn render_workspace_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let approval_btn = Button::new("ws-mode-approval")
            .large().h(px(28.)).px_2()
            .icon(Icon::new(IconName::ShieldCheck))
            .label("Approval / Diff")
            .tooltip("Review inline diff before writing LLM edits (Alt+Y / Alt+N)")
            .on_click(cx.listener(|this, _, _, cx| {
                this.set_workspace_mode(WorkspaceMode::Approval, cx);
            }));
        let approval_btn = if self.workspace.mode == WorkspaceMode::Approval {
            approval_btn.primary()
        } else {
            approval_btn.outline()
        };

        let yolo_btn = Button::new("ws-mode-yolo")
            .large().h(px(28.)).px_2()
            .icon(Icon::new(IconName::Flame))
            .label("YOLO")
            .tooltip("Write LLM edits directly to disk with rolling .jinrai-backups/")
            .on_click(cx.listener(|this, _, _, cx| {
                this.set_workspace_mode(WorkspaceMode::Yolo, cx);
            }));
        let yolo_btn = if self.workspace.mode == WorkspaceMode::Yolo {
            yolo_btn.primary()
        } else {
            yolo_btn.outline()
        };

        let mut file_rows = div()
            .id("ws-modal-files")
            .flex()
            .flex_col()
            .gap_0p5()
            .max_h(px(240.))
            .overflow_y_scroll();
        if self.workspace.dir.is_none() {
            file_rows = file_rows.child(
                div()
                    .px_2()
                    .py_2()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child("Click Browse… to pick a local folder (Markdown, text, JSON, YAML, TOML, CSV) for this session."),
            );
        } else if self.workspace.files.is_empty() {
            file_rows = file_rows.child(
                div()
                    .px_2()
                    .py_2()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child("Empty workspace — create a file below or via /new <file.md>."),
            );
        } else {
            let active_rel = self.workspace.active_doc.as_deref().unwrap_or("");
            for (idx, entry) in self.workspace.files.iter().take(24).enumerate() {
                let rel_open = entry.rel.clone();
                let rel_tag = entry.rel.clone();
                let rel_edit = entry.rel.clone();
                let is_active = entry.rel == active_rel;
                let open_btn = Button::new(SharedString::from(format!("ws-file-open-{idx}")))
                    .large().h(px(28.)).px_2()
                    .w_full()
                    .label(format!("{} (~{} tok)", entry.rel, entry.est_tokens))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.workspace.panel_open = false;
                        this.open_workspace_doc(&rel_open, Some(window), cx);
                    }));
                let open_btn = if is_active {
                    open_btn.primary()
                } else {
                    open_btn.ghost()
                };
                file_rows = file_rows.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().flex_1().min_w_0().child(open_btn))
                        .child(
                            Button::new(SharedString::from(format!("ws-file-tag-{idx}")))
                                .ghost()
                                .xsmall()
                                .icon(Icon::new(IconName::AtSign))
                                .tooltip("Tag file into Prompt & preload for LLM edit")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.workspace.panel_open = false;
                                    this.tag_workspace_file_into_prompt(&rel_tag, window, cx);
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("ws-file-edit-{idx}")))
                                .ghost()
                                .xsmall()
                                .icon(Icon::new(IconName::Pencil))
                                .tooltip("Edit in Prompt (Alt+E)")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.workspace.panel_open = false;
                                    this.start_edit_ws_file_in_prompt(
                                        Some(rel_edit.clone()),
                                        window,
                                        cx,
                                    );
                                })),
                        ),
                );
            }
        }

        div()
            .id("jinrai-ws-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.workspace.panel_open = false;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("jinrai-ws-panel")
                    .w(px(560.))
                    .max_w(px(620.))
                    .p_4()
                    .gap_3()
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::new(IconName::Folder)
                                            .small()
                                            .text_color(theme.primary),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child(format!(
                                                "Session Workspace — {}",
                                                self.active_session_name()
                                            )),
                                    ),
                            )
                            .child(
                                Button::new("ws-modal-close")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Close (Esc)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.workspace.panel_open = false;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.workspace.dir_input)
                                        .id("ws-dir-input")
                                        .aria_label("Workspace folder path")
                                        .text_base(),
                                ),
                            )
                            .child({
                                let btn = Button::new("ws-browse-btn")
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::FolderOpen))
                                    .label("Browse…")
                                    .tooltip("Pick a folder in native OS dialog (includes New Folder)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.browse_workspace_folder(window, cx);
                                    }));
                                if self.workspace.dir.is_none() {
                                    btn.primary()
                                } else {
                                    btn.outline()
                                }
                            })
                            .when(self.workspace.dir.is_some(), |el| {
                                el.child(
                                    Button::new("ws-detach-btn")
                                        .ghost()
                                        .small()
                                        .icon(Icon::new(IconName::X))
                                        .tooltip("Detach workspace from this session")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.detach_workspace(window, cx);
                                        })),
                                )
                            }),
                    )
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
                                    .gap_1p5()
                                    .child(approval_btn)
                                    .child(yolo_btn),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .text_color(theme.muted_foreground)
                                    .child(format!("{} files", self.workspace.files.len())),
                            ),
                    )
                    .when(self.workspace.dir.is_some(), |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.workspace.new_name_input)
                                            .id("ws-new-name-input")
                                            .aria_label("New empty file name")
                                            .text_base(),
                                    ),
                                )
                                .child(
                                    Button::new("ws-new-file-btn")
                                        .outline()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::FilePlus))
                                        .label("New File")
                                        .tooltip("Create new empty file (or press Enter / /new <file.md>)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.create_ws_file_from_input(window, cx);
                                        })),
                                ),
                        )
                    })
                    .child(file_rows)
                    .test_support(),
            )
    }


    /// Phase 16: Global Online Mode Privacy Confirmation Modal (inverse of Steam Offline Mode).
    pub(crate) fn render_global_online_confirm_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let online_amber: Hsla = rgb(0xf59e0b).into();
        let mut ext_list = self.config.providers.external_provider_names();
        if !is_local_or_lan_url(&self.config.comfyui.url) {
            ext_list.push(format!("ComfyUI ({})", self.config.comfyui.url));
        }
        let configured_summary = if ext_list.is_empty() {
            "No external providers configured yet — you can add OpenAI, OpenRouter, Anthropic, Gemini, or remote ComfyUI in Providers (Alt+A).".to_string()
        } else {
            format!("Configured external endpoints: {}", ext_list.join(" • "))
        };

        div()
            .id("jinrai-global-online-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui_kit::black().opacity(0.55))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.overlays.global_online_confirm_open = false;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("jinrai-global-online-modal")
                    .test_support()
                    .w(px(480.))
                    .p_4()
                    .gap_3()
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .bg(theme.background)
                    .border_1()
                    .border_color(online_amber.opacity(0.8))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(IconName::Globe).small().text_color(online_amber))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child("Enable Global Online Mode?"),
                            ),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.foreground.opacity(0.9))
                            .child(
                                "Jinr.ai defaults to Local-Network Only (loopback, LAN, and Tailscale). Going Online unlocks external cloud LLM and remote ComfyUI providers.",
                            ),
                    )
                    .child(
                        div()
                            .p_2()
                            .rounded_md()
                            .bg(online_amber.opacity(0.12))
                            .border_1()
                            .border_color(online_amber.opacity(0.45))
                            .text_base()
                            .text_color(theme.foreground)
                            .child(
                                "Privacy notice: When you select an external provider, your prompts, conversation history, and active workspace document excerpts will be sent to that provider outside your local network. (Per-session Search /web & /pic remains independent.)",
                            ),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(configured_summary),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .pt_1()
                            .child(
                                Button::new("global-online-cancel")
                                    .outline()
                                    .large().h(px(28.)).px_2()
                                    .label("Stay Local (Esc)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.overlays.global_online_confirm_open = false;
                                        this.status_text = SharedString::from(
                                            "Stayed Local-Only (Global Online remains OFF)",
                                        );
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("global-online-confirm")
                                    .primary()
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::Globe))
                                    .label("Go Online")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_global_online(cx);
                                    })),
                            ),
                    )
                    .test_support(),
            )
    }


    /// Unified Providers & Credentials Modal (Alt+A = LLM Providers tab, Alt+G = ComfyUI / Diffusion tab).
    pub(crate) fn render_comfy_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let prov_profile_trigger = self.render_picker_trigger(
            PickerKind::ProviderEditProfile,
            "provider-profile-select",
            "Select provider…",
            true,
            cx,
        );
        let prov_add_preset_trigger = self.render_picker_trigger(
            PickerKind::ProviderAddPreset,
            "provider-add-preset-select",
            "+ Add Preset…",
            false,
            cx,
        );
        let prov_protocol_trigger = self.render_picker_trigger(
            PickerKind::ProviderProtocol,
            "provider-protocol-select",
            "Select protocol…",
            true,
            cx,
        );
        let comfy_profile_trigger = self.render_picker_trigger(
            PickerKind::ComfyEditProfile,
            "comfy-profile-select",
            "Select ComfyUI server…",
            true,
            cx,
        );
        let comfy_add_preset_trigger = self.render_picker_trigger(
            PickerKind::ComfyAddPreset,
            "comfy-add-preset-select",
            "+ Add Preset…",
            false,
            cx,
        );
        let comfy_auth_trigger = self.render_picker_trigger(
            PickerKind::ComfyAuthMode,
            "comfy-auth-select",
            "None",
            true,
            cx,
        );
        let comfy_wf_trigger = self.render_picker_trigger(
            PickerKind::ComfyWorkflow,
            "comfy-wf-select",
            "Select workflow…",
            true,
            cx,
        );
        let comfy_ar_trigger = self.render_picker_trigger(
            PickerKind::ComfyAspect,
            "comfy-ar-select",
            AUTO_SYMBOL,
            true,
            cx,
        );
        let comfy_sampler_trigger = self.render_picker_trigger(
            PickerKind::ComfySampler,
            "comfy-sampler-select",
            AUTO_SYMBOL,
            true,
            cx,
        );
        let comfy_sched_trigger = self.render_picker_trigger(
            PickerKind::ComfyScheduler,
            "comfy-scheduler-select",
            AUTO_SYMBOL,
            true,
            cx,
        );
        let theme = cx.theme();
        let global_on = self.config.providers.global_online;
        let online_amber: Hsla = rgb(0xf59e0b).into();
        let is_llm_tab = self.llm.providers_modal_tab == ProvidersModalTab::Llm;

        let wf_summary = self
            .active_comfy_workflow_summary()
            .map(|w| format!("Defaults ({AUTO_SYMBOL}): {}", w.info.summary_line()))
            .unwrap_or_else(|| {
                "No API workflow JSON found in ~/.config/jinrai/comfy-workflows/".to_string()
            });
        let wf_dir_label = self
            .comfy.workflows_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "~/.config/jinrai/comfy-workflows".to_string());

        let edited_prov_live = {
            let mut p = self
                .config
                .providers
                .find_by_id(&self.llm.provider_edit_id)
                .cloned()
                .unwrap_or_default();
            let u = self.llm.provider_url_input.read(cx).value().trim().to_string();
            if !u.is_empty() {
                p.base_url = u;
            }
            p
        };
        let edited_auth_kind = provider_browser_auth_kind(&edited_prov_live);
        let edited_console_url = provider_console_key_url(&edited_prov_live);
        let edited_oauth_connected = self
            .llm.secrets
            .oauth_record(&self.llm.provider_edit_id)
            .map(|r| r.is_connected())
            .unwrap_or(false);
        let edited_is_local = is_local_or_lan_url(&edited_prov_live.base_url);
        let comfy_url_is_local = is_local_or_lan_url(self.comfy.url_input.read(cx).value().trim());
        let secrets_hint = self
            .llm.secrets_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "~/.config/jinrai/secrets.toml".to_string());

        div()
            .id("jinrai-comfy-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.save_comfy_settings(true, cx);
                }),
            )
            .child(
                div()
                    .id("jinrai-comfy-panel")
                    .w(px(620.))
                    .max_w(px(680.))
                    .p_4()
                    .gap_2p5()
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::new(IconName::Server)
                                            .small()
                                            .text_color(theme.primary),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child("Providers & Credentials"),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py_0p5()
                                            .rounded_sm()
                                            .text_base()
                                            .font_semibold()
                                            .border_1()
                                            .when(global_on, |el| {
                                                el.bg(online_amber.opacity(0.18))
                                                    .border_color(online_amber)
                                                    .text_color(online_amber)
                                            })
                                            .when(!global_on, |el| {
                                                el.bg(theme.secondary)
                                                    .border_color(theme.border)
                                                    .text_color(theme.muted_foreground)
                                            })
                                            .child(if global_on {
                                                "Global: ONLINE"
                                            } else {
                                                "Global: Local Only"
                                            }),
                                    ),
                            )
                            .child(
                                Button::new("comfy-modal-close")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Save & Close (Esc)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_comfy_settings(true, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .pb_1()
                            .border_b_1()
                            .border_color(theme.border)
                            .child({
                                let b = Button::new("providers-tab-llm")
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::Server))
                                    .label("LLM Providers")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.llm.providers_modal_tab = ProvidersModalTab::Llm;
                                        let eid = this.llm.provider_edit_id.clone();
                                        this.load_provider_into_editor(&eid, window, cx);
                                    }));
                                if is_llm_tab { b.primary() } else { b.outline() }
                            })
                            .child({
                                let b = Button::new("providers-tab-comfy")
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::Paintbrush))
                                    .label("ComfyUI / Diffusion")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_current_provider_edit(cx);
                                        this.llm.providers_modal_tab = ProvidersModalTab::ComfyUi;
                                        this.reload_comfy_workflows(cx);
                                    }));
                                if !is_llm_tab { b.primary() } else { b.outline() }
                            }),
                    )
                    .when(is_llm_tab, |el| {
                        el.child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child(format!(
                                    "Profiles in config.toml • API keys isolated in 0600 {secrets_hint} (supports env:VAR_NAME)"
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(90.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Provider"),
                                )
                                .child(div().flex_1().min_w_0().child(prov_profile_trigger))
                                .child(div().w(px(170.)).child(prov_add_preset_trigger)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(90.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Name"),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.llm.provider_name_input)
                                            .id("provider-name-input")
                                            .aria_label("Provider display name")
                                            .text_base(),
                                    ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(90.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Protocol"),
                                )
                                .child(div().flex_1().min_w_0().child(prov_protocol_trigger)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(90.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Base URL"),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.llm.provider_url_input)
                                            .id("provider-url-input")
                                            .aria_label("Provider Base URL")
                                            .text_base(),
                                    ),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_sm()
                                        .text_base()
                                        .bg(theme.secondary)
                                        .text_color(if edited_is_local {
                                            theme.primary
                                        } else {
                                            online_amber
                                        })
                                        .child(if edited_is_local {
                                            "Local/LAN"
                                        } else {
                                            "External"
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(90.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("API Key"),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.llm.provider_key_input)
                                            .id("provider-key-input")
                                            .aria_label("Provider API Key or env:VAR_NAME")
                                            .text_base(),
                                    ),
                                )
                                .child(
                                    Button::new("provider-key-reveal")
                                        .outline()
                                        .large().h(px(28.)).px_2()
                                        .label(if self.llm.provider_key_revealed {
                                            "Hide"
                                        } else {
                                            "Show"
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.llm.provider_key_revealed =
                                                !this.llm.provider_key_revealed;
                                            let masked = !this.llm.provider_key_revealed;
                                            this.llm.provider_key_input.update(cx, |inp, cx| {
                                                inp.set_masked(masked, window, cx);
                                            });
                                            cx.notify();
                                        })),
                                )
                                .when(edited_console_url.is_some(), |row| {
                                    row.child(
                                        Button::new("provider-console-key-btn")
                                            .ghost()
                                            .large().h(px(28.)).px_2()
                                            .icon(Icon::new(IconName::ExternalLink))
                                            .label("Get Key")
                                            .tooltip("Open this provider's API key console in your browser")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.open_provider_console_keys(cx);
                                            })),
                                    )
                                }),
                        )
                        .when(
                            matches!(
                                edited_auth_kind,
                                BrowserAuthKind::OpenRouterPkce | BrowserAuthKind::GoogleOAuth2Pkce
                            ),
                            |el2| {
                                let is_google =
                                    matches!(edited_auth_kind, BrowserAuthKind::GoogleOAuth2Pkce);
                                el2.when(is_google, |el3| {
                                    el3.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .w(px(90.))
                                                    .text_base()
                                                    .text_color(theme.muted_foreground)
                                                    .child("OAuth ID"),
                                            )
                                            .child(
                                                div().flex_1().min_w_0().child(
                                                    Input::new(&self.llm.provider_oauth_client_id_input)
                                                        .id("provider-oauth-cid-input")
                                                        .aria_label("Google Desktop OAuth Client ID")
                                                        .text_base(),
                                                ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .w(px(90.))
                                                    .text_base()
                                                    .text_color(theme.muted_foreground)
                                                    .child("Client Secret"),
                                            )
                                            .child(
                                                div().flex_1().min_w_0().child(
                                                    Input::new(
                                                        &self.llm.provider_oauth_client_secret_input,
                                                    )
                                                    .id("provider-oauth-csec-input")
                                                    .aria_label(
                                                        "Google Desktop OAuth Client Secret (optional)",
                                                    )
                                                    .text_base(),
                                                ),
                                            ),
                                    )
                                })
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .w(px(90.))
                                                .text_base()
                                                .text_color(theme.muted_foreground)
                                                .child("Browser Auth"),
                                        )
                                        .child(
                                            Button::new("provider-browser-signin-btn")
                                                .outline()
                                                .large().h(px(28.)).px_2()
                                                .icon(Icon::new(if self.llm.provider_oauth_in_flight {
                                                    IconName::X
                                                } else {
                                                    IconName::Globe
                                                }))
                                                .label(if self.llm.provider_oauth_in_flight {
                                                    "Cancel Sign-In"
                                                } else if is_google && edited_oauth_connected {
                                                    "Re-authenticate"
                                                } else {
                                                    "Sign in with Browser"
                                                })
                                                .tooltip(if is_google {
                                                    "Google OAuth 2.0 Desktop PKCE (127.0.0.1 callback; stores refresh token in 0600 secrets.toml)"
                                                } else {
                                                    "OpenRouter OAuth PKCE (127.0.0.1 callback; saves sk-or-v1 key straight to 0600 secrets.toml)"
                                                })
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.start_provider_browser_auth(cx);
                                                })),
                                        )
                                        .when(is_google && edited_oauth_connected, |row| {
                                            row.child(
                                                div()
                                                    .text_base()
                                                    .font_semibold()
                                                    .text_color(theme.primary)
                                                    .child("OAuth Connected ✓"),
                                            )
                                            .child(
                                                Button::new("provider-oauth-signout-btn")
                                                    .ghost()
                                                    .large().h(px(28.)).px_2()
                                                    .label("Sign Out")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.sign_out_provider_oauth(cx);
                                                    })),
                                            )
                                        })
                                        .when(!(is_google && edited_oauth_connected), |row| {
                                            row.child(
                                                div()
                                                    .text_base()
                                                    .text_color(theme.muted_foreground)
                                                    .child(if is_google {
                                                        "OAuth 2.0 PKCE (optional — or use AI Studio key)"
                                                    } else {
                                                        "Zero-config PKCE → saves key to 0600 secrets.toml"
                                                    }),
                                            )
                                        }),
                                )
                            },
                        )
                        .when(!self.llm.provider_test_status.is_empty(), |el2| {
                            el2.child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(theme.secondary)
                                    .text_base()
                                    .text_color(theme.foreground)
                                    .child(self.llm.provider_test_status.clone()),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .pt_1()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            Button::new("provider-test-btn")
                                                .outline()
                                                .large().h(px(28.)).px_2()
                                                .icon(Icon::new(IconName::RefreshCw))
                                                .label("Test")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.test_edited_provider_connection(cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("provider-use-btn")
                                                .outline()
                                                .large().h(px(28.)).px_2()
                                                .label("Use in Session")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.save_current_provider_edit(cx);
                                                    let eid = this.llm.provider_edit_id.clone();
                                                    this.switch_active_session_provider(&eid, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("provider-default-btn")
                                                .outline()
                                                .large().h(px(28.)).px_2()
                                                .label("Set Default")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.save_current_provider_edit(cx);
                                                    this.config.providers.default_llm_id =
                                                        this.llm.provider_edit_id.clone();
                                                    this.persist_config();
                                                    this.status_text = SharedString::from(format!(
                                                        "Default LLM provider: {}",
                                                        this.llm.provider_edit_id
                                                    ));
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new("provider-delete-btn")
                                                .ghost()
                                                .small()
                                                .icon(Icon::new(IconName::Trash))
                                                .tooltip("Delete this provider profile")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.delete_edited_provider(window, cx);
                                                })),
                                        ),
                                )
                                .child(
                                    Button::new("provider-save-close")
                                        .primary()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::Check))
                                        .label("Save")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.save_comfy_settings(true, cx);
                                        })),
                                ),
                        )
                    })
                    .when(!is_llm_tab, |el| {
                        el.child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child(format!("Workflows: {wf_dir_label}")),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(100.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Server"),
                                )
                                .child(div().flex_1().min_w_0().child(comfy_profile_trigger))
                                .child(div().w(px(160.)).child(comfy_add_preset_trigger))
                                .child(
                                    Button::new("comfy-delete-btn")
                                        .ghost()
                                        .small()
                                        .icon(Icon::new(IconName::Trash))
                                        .tooltip("Delete this ComfyUI server preset")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.delete_edited_comfy_profile(window, cx);
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(100.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Name"),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.comfy.name_input)
                                            .id("comfy-name-input")
                                            .aria_label("ComfyUI server display name")
                                            .text_base(),
                                    ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(100.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Server URL"),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.comfy.url_input)
                                            .id("comfy-url-input")
                                            .aria_label("ComfyUI Server URL")
                                            .text_base(),
                                    ),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_sm()
                                        .text_base()
                                        .bg(theme.secondary)
                                        .text_color(if comfy_url_is_local {
                                            theme.primary
                                        } else {
                                            online_amber
                                        })
                                        .child(if comfy_url_is_local {
                                            "Local/LAN"
                                        } else {
                                            "External"
                                        }),
                                )
                                .child(
                                    Button::new("comfy-test-btn")
                                        .outline()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::RefreshCw))
                                        .label("Test")
                                        .tooltip("Save URL, ping /system_stats & inspect GPU VRAM")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.save_comfy_settings(false, cx);
                                            this.test_comfy_connection(window, cx);
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(100.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Auth"),
                                )
                                .child(div().flex_1().min_w_0().child(comfy_auth_trigger)),
                        )
                        .when(self.config.comfyui.auth_mode != ComfyAuthMode::None, |el2| {
                            el2.when(
                                matches!(
                                    self.config.comfyui.auth_mode,
                                    ComfyAuthMode::Basic | ComfyAuthMode::Header
                                ),
                                |el3| {
                                    el3.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .w(px(100.))
                                                    .text_base()
                                                    .text_color(theme.muted_foreground)
                                                    .child(
                                                        if self.config.comfyui.auth_mode
                                                            == ComfyAuthMode::Header
                                                        {
                                                            "Header Name"
                                                        } else {
                                                            "Username"
                                                        },
                                                    ),
                                            )
                                            .child(
                                                div().flex_1().min_w_0().child(
                                                    Input::new(&self.comfy.auth_user_input)
                                                        .id("comfy-auth-user-input")
                                                        .aria_label("ComfyUI auth username or header name")
                                                        .text_base(),
                                                ),
                                            ),
                                    )
                                },
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .w(px(100.))
                                            .text_base()
                                            .text_color(theme.muted_foreground)
                                            .child("Secret Token"),
                                    )
                                    .child(
                                        div().flex_1().min_w_0().child(
                                            Input::new(&self.comfy.auth_token_input)
                                                .id("comfy-auth-token-input")
                                                .aria_label("ComfyUI auth secret token")
                                                .text_base(),
                                        ),
                                    )
                                    .child(
                                        Button::new("comfy-auth-reveal")
                                            .outline()
                                            .large().h(px(28.)).px_2()
                                            .label(if self.comfy.auth_revealed {
                                                "Hide"
                                            } else {
                                                "Show"
                                            })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.comfy.auth_revealed =
                                                    !this.comfy.auth_revealed;
                                                let masked = !this.comfy.auth_revealed;
                                                this.comfy.auth_token_input.update(
                                                    cx,
                                                    |inp, cx| {
                                                        inp.set_masked(masked, window, cx);
                                                    },
                                                );
                                                cx.notify();
                                            })),
                                    ),
                            )
                        })
                        .when(!self.comfy.conn_status.is_empty(), |el2| {
                            el2.child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(theme.secondary)
                                    .text_base()
                                    .text_color(theme.foreground)
                                    .child(self.comfy.conn_status.clone()),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(100.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Workflow"),
                                )
                                .child(div().flex_1().min_w_0().child(comfy_wf_trigger))
                                .child(
                                    Button::new("comfy-wf-reload")
                                        .ghost()
                                        .small()
                                        .icon(Icon::new(IconName::RefreshCw))
                                        .tooltip("Reload workflows from ~/.config/jinrai/comfy-workflows")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.reload_comfy_workflows(cx);
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(theme.secondary)
                                .border_1()
                                .border_color(theme.border)
                                .text_base()
                                .text_color(theme.foreground.opacity(0.84))
                                .child(wf_summary),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(100.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Megapixels"),
                                )
                                .child(
                                    div().w(px(140.)).child(
                                        Select::new(&self.comfy.mp_select)
                                            .small().text_base()
                                            .w_full()
                                            .placeholder(AUTO_SYMBOL),
                                    ),
                                )
                                .child(
                                    div()
                                        .ml_3()
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Max MP cap"),
                                )
                                .child(
                                    div().w(px(86.)).child(
                                        Input::new(&self.comfy.max_mp_input)
                                            .id("comfy-max-mp-input")
                                            .aria_label("Max MP cap")
                                            .text_base(),
                                    ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(100.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Aspect Ratio"),
                                )
                                .child(div().flex_1().min_w_0().child(comfy_ar_trigger)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(100.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Batch"),
                                )
                                .child(
                                    div().w(px(140.)).child(
                                        Select::new(&self.comfy.batch_select)
                                            .small().text_base()
                                            .w_full(),
                                    ),
                                )
                                .child(
                                    div()
                                        .ml_3()
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Thumb px"),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Select::new(&self.comfy.thumb_select)
                                            .small().text_base()
                                            .w_full(),
                                    ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(100.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Steps"),
                                )
                                .child(
                                    div().w(px(140.)).child(
                                        Select::new(&self.comfy.steps_select)
                                            .small().text_base()
                                            .w_full()
                                            .placeholder(AUTO_SYMBOL),
                                    ),
                                )
                                .child(
                                    div()
                                        .ml_3()
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("CFG"),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Select::new(&self.comfy.cfg_select)
                                            .small().text_base()
                                            .w_full()
                                            .placeholder(AUTO_SYMBOL),
                                    ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(100.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Sampler"),
                                )
                                .child(div().flex_1().min_w_0().child(comfy_sampler_trigger))
                                .child(
                                    div()
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Sched"),
                                )
                                .child(div().flex_1().min_w_0().child(comfy_sched_trigger)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(100.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Output Dir"),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.comfy.out_input)
                                            .id("comfy-out-input")
                                            .aria_label("ComfyUI Output Folder")
                                            .text_base(),
                                    ),
                                )
                                .child(
                                    Button::new("comfy-out-browse")
                                        .outline()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::FolderOpen))
                                        .label("Browse…")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.browse_comfy_output_dir(window, cx);
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_end()
                                .pt_1()
                                .child(
                                    Button::new("comfy-save-close")
                                        .primary()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::Check))
                                        .label("Save")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.save_comfy_settings(true, cx);
                                        })),
                                ),
                        )
                    })
                    .test_support(),
            )
    }


    /// Clean floating Skills Manager Modal (Alt+K): auto-enabled bundled skills + checkable user skills.
    pub(crate) fn render_skills_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let auto_skills = auto_feature_skills(
            self.llm.online_enabled,
            self.comfy.diffusion_enabled,
            self.workspace.dir.is_some(),
        );

        let mut auto_list = div().flex().flex_col().gap_1();
        if auto_skills.is_empty() {
            auto_list = auto_list.child(
                div()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child("None auto-active (enable Workspace, Diffusion, or Online toggles to auto-attach bundled skills)."),
            );
        } else {
            for s in &auto_skills {
                let feat = s.auto_feature.as_deref().unwrap_or("Auto");
                auto_list = auto_list.child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(theme.secondary)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_base()
                                .font_medium()
                                .text_color(theme.foreground)
                                .child(format!("{} (~{} tok)", s.name, s.est_tokens)),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.primary)
                                .child(format!("Auto • {feat}")),
                        ),
                );
            }
        }

        let mut user_list = div()
            .id("skills-modal-users")
            .flex()
            .flex_col()
            .gap_1()
            .max_h(px(240.))
            .overflow_y_scroll();
        if self.overlays.discovered_skills.is_empty() {
            user_list = user_list.child(
                div()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child("Drop SKILL.md files into ~/.config/jinrai/skills/ or ~/.agents/skills/ to attach per session."),
            );
        } else {
            for (idx, skill) in self.overlays.discovered_skills.iter().take(24).enumerate() {
                let path_str = skill.path.to_string_lossy().to_string();
                let is_on = self.overlays.manual_skills.iter().any(|p| p == &path_str);
                let path_for_click = path_str.clone();
                let btn = Button::new(SharedString::from(format!("skill-toggle-{idx}")))
                    .large().h(px(28.)).px_2()
                    .w_full()
                    .icon(Icon::new(if is_on {
                        IconName::Check
                    } else {
                        IconName::Plus
                    }))
                    .label(format!("{} (~{} tok)", skill.name, skill.est_tokens))
                    .tooltip(skill.description.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_manual_skill(path_for_click.clone(), cx);
                    }));
                user_list = user_list.child(if is_on { btn.primary() } else { btn.ghost() });
            }
        }

        div()
            .id("jinrai-skills-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.overlays.skills_modal_open = false;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("jinrai-skills-panel")
                    .w(px(540.))
                    .max_w(px(620.))
                    .p_4()
                    .gap_3()
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::new(IconName::Sparkles)
                                            .small()
                                            .text_color(theme.primary),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child(format!(
                                                "Session Skills — {}",
                                                self.active_session_name()
                                            )),
                                    ),
                            )
                            .child(
                                Button::new("skills-modal-close")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Close (Esc)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.overlays.skills_modal_open = false;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.muted_foreground)
                            .child("Auto-Enabled Bundled Skills"),
                    )
                    .child(auto_list)
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.muted_foreground)
                            .child("User Skills (~/.config/jinrai/skills & ~/.agents/skills)"),
                    )
                    .child(user_list)
                    .test_support(),
            )
    }


    /// Clean floating Typography & Font Settings Modal (`/font` or top-bar `Aa` button).
    pub(crate) fn render_font_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ui_font_trigger = self.render_picker_trigger(
            PickerKind::UiFont,
            "font-ui-select",
            "System Default ✦",
            true,
            cx,
        );
        let mono_font_trigger = self.render_picker_trigger(
            PickerKind::MonoFont,
            "font-mono-select",
            "System Mono ✦",
            true,
            cx,
        );
        let doc_font_trigger = self.render_picker_trigger(
            PickerKind::DocFont,
            "font-doc-select",
            "Match UI ✦",
            true,
            cx,
        );
        let theme = cx.theme();
        let ui_px = self.config.ui.font_size.clamp(10.0, 28.0);
        let prompt_px = self.config.ui.prompt_font_size.clamp(10.0, 28.0);
        let doc_px = self.config.ui.doc_font_size.clamp(10.0, 28.0);
        let doc_preview_font = {
            let trimmed = self.config.ui.doc_font.trim();
            if trimmed.is_empty() {
                theme.font_family.clone()
            } else {
                SharedString::from(trimmed.to_string())
            }
        };

        div()
            .id("jinrai-font-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.overlays.font_modal_open = false;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("jinrai-font-panel")
                    .w(px(620.))
                    .max_w(px(680.))
                    .p_4()
                    .gap_3()
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::new(IconName::ALargeSmall)
                                            .small()
                                            .text_color(theme.primary),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child("Typography & Fonts"),
                                    ),
                            )
                            .child(
                                Button::new("font-modal-close")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Close (Esc)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.overlays.font_modal_open = false;
                                        cx.notify();
                                    })),
                            ),
                    )
                    // 1. UI Font (Family + Size)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(92.))
                                    .text_base()
                                    .font_medium()
                                    .text_color(theme.muted_foreground)
                                    .child("UI"),
                            )
                            .child(div().flex_1().min_w_0().child(ui_font_trigger))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("ui-font-size-dec")
                                            .outline()
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .label("−")
                                            .tooltip("Decrease UI font size")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.adjust_ui_font_size(Some(-1.0), window, cx);
                                            })),
                                    )
                                    .child(
                                        div()
                                            .w(px(54.))
                                            .text_center()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child(format!("{ui_px:.0} px")),
                                    )
                                    .child(
                                        Button::new("ui-font-size-inc")
                                            .outline()
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .label("+")
                                            .tooltip("Increase UI font size")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.adjust_ui_font_size(Some(1.0), window, cx);
                                            })),
                                    ),
                            ),
                    )
                    // 2. Prompt Font (Family + Size)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(92.))
                                    .text_base()
                                    .font_medium()
                                    .text_color(theme.muted_foreground)
                                    .child("Prompt"),
                            )
                            .child(div().flex_1().min_w_0().child(mono_font_trigger))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("prompt-font-size-dec")
                                            .outline()
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .label("−")
                                            .tooltip("Decrease Prompt font size")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.adjust_prompt_font_size(
                                                    Some(-1.0),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        div()
                                            .w(px(54.))
                                            .text_center()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child(format!("{prompt_px:.0} px")),
                                    )
                                    .child(
                                        Button::new("prompt-font-size-inc")
                                            .outline()
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .label("+")
                                            .tooltip("Increase Prompt font size")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.adjust_prompt_font_size(Some(1.0), window, cx);
                                            })),
                                    ),
                            ),
                    )
                    // 3. Document Font (Family + Size)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(92.))
                                    .text_base()
                                    .font_medium()
                                    .text_color(theme.muted_foreground)
                                    .child("Document"),
                            )
                            .child(div().flex_1().min_w_0().child(doc_font_trigger))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("doc-font-size-dec")
                                            .outline()
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .label("−")
                                            .tooltip("Decrease Document font size")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.adjust_doc_font_size(Some(-1.0), cx);
                                            })),
                                    )
                                    .child(
                                        div()
                                            .w(px(54.))
                                            .text_center()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child(format!("{doc_px:.0} px")),
                                    )
                                    .child(
                                        Button::new("doc-font-size-inc")
                                            .outline()
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .label("+")
                                            .tooltip("Increase Document font size")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.adjust_doc_font_size(Some(1.0), cx);
                                            })),
                                    ),
                            ),
                    )
                    // Global Scale All row (mirrors Ctrl+= / Ctrl+- / Ctrl+0)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pt_1()
                            .border_t_1()
                            .border_color(theme.border.opacity(0.6))
                            .child(
                                div()
                                    .text_base()
                                    .text_color(theme.muted_foreground)
                                    .child("Scale All (Ctrl+= / − / 0)"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Button::new("font-size-dec")
                                            .outline()
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .label("− All")
                                            .tooltip("Decrease UI, Prompt & Document sizes (Ctrl+-)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.adjust_font_size(Some(-1.0), window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("font-size-inc")
                                            .outline()
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .label("+ All")
                                            .tooltip("Increase UI, Prompt & Document sizes (Ctrl+=)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.adjust_font_size(Some(1.0), window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("font-size-reset")
                                            .ghost()
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .label("Reset 14px")
                                            .tooltip("Reset all three sizes to 14px (Ctrl+0)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.adjust_font_size(None, window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .p_3()
                            .gap_1p5()
                            .rounded_md()
                            .bg(theme.secondary)
                            .border_1()
                            .border_color(theme.border)
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.primary)
                                    .child(format!(
                                        "UI {ui_px:.0}px — Status, Bars, Search, Menus & Buttons"
                                    )),
                            )
                            .child(
                                div()
                                    .font_family(doc_preview_font)
                                    .text_size(px(doc_px))
                                    .text_color(theme.foreground)
                                    .child(format!(
                                        "Document {doc_px:.0}px — The harbor lantern swung steady against the gale."
                                    )),
                            )
                            .child(
                                div()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_size(px(prompt_px))
                                    .text_color(theme.foreground.opacity(0.88))
                                    .child(format!(
                                        "Prompt {prompt_px:.0}px — /pin spec.md::Security • Ctrl+Enter send"
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pt_1()
                            .child(
                                div()
                                    .text_base()
                                    .text_color(theme.muted_foreground)
                                    .child("Saved automatically to ~/.config/jinrai/config.toml"),
                            )
                            .child(
                                Button::new("font-modal-done")
                                    .primary()
                                    .large()
                                    .h(px(30.))
                                    .px_3()
                                    .icon(Icon::new(IconName::Check))
                                    .label("Done")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.overlays.font_modal_open = false;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .test_support(),
            )
    }


    /// Filterable 3-column Cheatsheet Modal for Keyboard Shortcuts (Ctrl+/)
    /// and Prompt Vim Reference (? / :help), with live cross-tab search.
    pub(crate) fn render_help_modal(&self, kind: HelpModalKind, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::keybindings::{HelpCardSpec, SHORTCUTS_COLS, VIM_COLS};


        let query = self.overlays.help_search_input.read(cx).value().trim().to_string();
        let has_query = !query.is_empty();

        let row_matches = |card_title: &str, combo: &str, desc: &str| -> bool {
            if !has_query {
                return true;
            }
            help_row_matches_fuzzy(card_title, combo, desc, &query)
        };

        let count_cols = |cols: &[&[HelpCardSpec]; 3]| -> (usize, usize) {
            let mut matched = 0usize;
            let mut total = 0usize;
            for col in cols {
                for &(card_title, rows) in *col {
                    total += rows.len();
                    for &(combo, desc) in rows {
                        if row_matches(card_title, combo, desc) {
                            matched += 1;
                        }
                    }
                }
            }
            (matched, total)
        };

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
        let badge_w = (help_row_px * 13.2).round().max(178.0);

        let render_card = |card_title: &'static str, rows: &[(&'static str, &'static str)]| {
            let filtered: Vec<(usize, (&'static str, &'static str))> = rows
                .iter()
                .copied()
                .enumerate()
                .filter(|&(_, (combo, desc))| row_matches(card_title, combo, desc))
                .collect();
            if filtered.is_empty() {
                return None;
            }
            let mut body = div().flex().flex_col().gap(px(1.5));
            for (row_idx, (combo, desc)) in filtered {
                let tip = SharedString::from(format!("{combo} — {desc}"));
                body = body.child(
                    div()
                        .id(SharedString::from(format!("help-row-{card_title}-{row_idx}")))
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
                                .border_color(if has_query {
                                    accent.opacity(0.55)
                                } else {
                                    border
                                })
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
                                .truncate()
                                .child(desc),
                        ),
                );
            }
            Some(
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
            )
        };

        let (
            title,
            subtitle,
            icon,
            active_cols,
            other_cols,
            switch_base_label,
            other_tab_name,
            switch_target,
        ) = match kind {
            HelpModalKind::Shortcuts => (
                "Keyboard Shortcuts",
                "Unified keyboard layout — Ctrl, Ctrl+Shift, Alt & Vim",
                None,
                &SHORTCUTS_COLS,
                &VIM_COLS,
                "Vim Help (?)",
                "Prompt Vim Reference",
                HelpModalKind::Vim,
            ),
            HelpModalKind::Vim => (
                "Prompt Vim Reference",
                "Block cursor = Normal • Bar cursor = Insert • Ctrl+Enter always submits",
                Some(IconName::Terminal),
                &VIM_COLS,
                &SHORTCUTS_COLS,
                "All Shortcuts (Ctrl+/)",
                "Keyboard Shortcuts",
                HelpModalKind::Shortcuts,
            ),
        };

        let (active_matched, active_total) = count_cols(active_cols);
        let (other_matched, _) = count_cols(other_cols);

        let switch_label = if has_query && other_matched > 0 {
            format!("{switch_base_label} • {other_matched}")
        } else {
            switch_base_label.to_string()
        };

        let count_badge = if has_query {
            format!("{active_matched} / {active_total}")
        } else {
            format!("{active_total} keys")
        };

        let mut rendered_cols = Vec::new();
        for col_cards in active_cols {
            let cards: Vec<_> = col_cards
                .iter()
                .filter_map(|&(card_title, rows)| render_card(card_title, rows))
                .collect();
            if !cards.is_empty() {
                let mut col_div = div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2();
                for card in cards {
                    col_div = col_div.child(card);
                }
                rendered_cols.push(col_div);
            }
        }

        let body_el = if rendered_cols.is_empty() {
            div()
                .id("jinrai-help-empty")
                .test_support()
                .w_full()
                .py_8()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    div()
                        .text_base()
                        .text_color(muted_fg)
                        .child(format!("No matches for \"{query}\" in {title}.")),
                )
                .when(other_matched > 0, |el| {
                    el.child(
                        Button::new("help-empty-switch")
                            .primary()
                            .large().h(px(28.)).px_2()
                            .icon(Icon::new(IconName::Terminal))
                            .label(format!(
                                "Show {other_matched} match{} in {other_tab_name}",
                                if other_matched == 1 { "" } else { "es" }
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.overlays.help_modal = Some(switch_target);
                                this.overlays.help_search_input
                                    .update(cx, |inp, cx| inp.focus(window, cx));
                                cx.notify();
                            })),
                    )
                })
                .into_any_element()
        } else {
            let mut row = div()
                .w_full()
                .flex()
                .flex_row()
                .items_start()
                .gap_2();
            for col in rendered_cols {
                row = row.child(col);
            }
            row.into_any_element()
        };

        div()
            .id("jinrai-help-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui_kit::black().opacity(0.50))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.overlays.help_modal = None;
                    this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("jinrai-help-panel")
                    .w(gpui_kit::relative(0.95))
                    .max_w(px(1480.))
                    .p_2p5()
                    .gap_1p5()
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .bg(bg)
                    .border_1()
                    .border_color(border)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .pb_1p5()
                            .border_b_1()
                            .border_color(border)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .min_w_0()
                                    .child(match icon {
                                        Some(ic) => Icon::new(ic)
                                            .small()
                                            .text_color(accent)
                                            .into_any_element(),
                                        None => img(self.brand_logo.clone())
                                            .w(px(22.))
                                            .h(px(22.))
                                            .into_any_element(),
                                    })
                                    .child(
                                        div()
                                            .flex()
                                            .items_baseline()
                                            .gap_2()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_lg()
                                                    .font_semibold()
                                                    .text_color(fg)
                                                    .flex_shrink_0()
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .text_base()
                                                    .text_color(fg.opacity(0.78))
                                                    .truncate()
                                                    .child(subtitle),
                                            )
                                            .child(
                                                div()
                                                    .px_1p5()
                                                    .py_0p5()
                                                    .rounded_sm()
                                                    .bg(theme.secondary)
                                                    .text_base()
                                                    .text_color(muted_fg)
                                                    .flex_shrink_0()
                                                    .child(env!("JINRAI_BUILD_VERSION")),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .id("jinrai-help-search-wrap")
                                            .test_support()
                                            .w(px(290.))
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .px_2()
                                            .py(px(1.))
                                            .rounded_sm()
                                            .bg(panel)
                                            .border_1()
                                            .border_color(if has_query { accent } else { border })
                                            .child(
                                                Icon::new(IconName::Search)
                                                    .xsmall()
                                                    .text_color(if has_query {
                                                        accent
                                                    } else {
                                                        muted_fg
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .child(
                                                        Input::new(&self.overlays.help_search_input)
                                                            .text_base()
                                                            .appearance(false),
                                                    ),
                                            )
                                            .when(has_query, |wrap| {
                                                wrap.child(
                                                    Button::new("help-search-clear")
                                                        .ghost()
                                                        .xsmall()
                                                        .icon(Icon::new(IconName::X))
                                                        .tooltip("Clear filter")
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                this.overlays.help_search_input.update(
                                                                    cx,
                                                                    |inp, cx| {
                                                                        inp.set_value(
                                                                            "", window, cx,
                                                                        );
                                                                        inp.focus(window, cx);
                                                                    },
                                                                );
                                                                cx.notify();
                                                            },
                                                        )),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id("jinrai-help-match-count")
                                            .test_support()
                                            .px_1p5()
                                            .py(px(2.))
                                            .rounded_sm()
                                            .bg(panel)
                                            .border_1()
                                            .border_color(border)
                                            .text_base()
                                            .font_family(mono_font.clone())
                                            .text_color(if has_query && active_matched == 0 {
                                                theme.danger
                                            } else if has_query {
                                                accent
                                            } else {
                                                muted_fg
                                            })
                                            .child(count_badge),
                                    )
                                    .child(
                                        Button::new("help-modal-close")
                                            .ghost()
                                            .xsmall()
                                            .icon(Icon::new(IconName::X))
                                            .tooltip("Close (Esc)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.overlays.help_modal = None;
                                                this.prompt.input
                                                    .update(cx, |ed, cx| ed.focus(window, cx));
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .child(body_el)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pt_1()
                            .border_t_1()
                            .border_color(border)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Button::new("help-footer-close")
                                            .outline()
                                            .large().h(px(28.)).px_2()
                                            .icon(Icon::new(IconName::X))
                                            .label("Close")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.overlays.help_modal = None;
                                                this.prompt.input
                                                    .update(cx, |ed, cx| ed.focus(window, cx));
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("help-footer-switch")
                                            .outline()
                                            .large().h(px(28.)).px_2()
                                            .icon(Icon::new(IconName::Terminal))
                                            .label(switch_label)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.overlays.help_modal = Some(switch_target);
                                                this.overlays.help_search_input
                                                    .update(cx, |inp, cx| inp.focus(window, cx));
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .text_color(fg.opacity(0.80))
                                    .child("Type to filter • Hover any row for full description • Ctrl+= / - / 0 zooms • /font opens Typography"),
                            ),
                    )
                    .test_support(),
            )
    }


    pub(crate) fn render_delete_turn_modal(
        &self,
        entry_num: usize,
        preview: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .id("jinrai-del-turn-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.overlays.pending_delete_turn = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("jinrai-del-turn-panel")
                    .w(px(420.))
                    .p_4()
                    .gap_3()
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(IconName::Trash).small().text_color(theme.danger))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child(format!("Delete Entry #{entry_num}?")),
                            ),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1p5()
                            .rounded_md()
                            .bg(theme.secondary)
                            .text_base()
                            .text_color(theme.foreground.opacity(0.84))
                            .child(format!("\"{preview}\"")),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child("Removes this prompt and its paired reply from Results and live LLM context."),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("del-turn-cancel")
                                    .outline()
                                    .large().h(px(28.)).px_2()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.overlays.pending_delete_turn = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("del-turn-confirm")
                                    .danger()
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::Trash))
                                    .label("Delete")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_delete_entry(window, cx);
                                    })),
                            ),
                    )
                    .test_support(),
            )
    }


    pub(crate) fn render_delete_session_modal(
        &self,
        name: &str,
        turn_count: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .id("jinrai-del-session-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.overlays.pending_delete_session = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("jinrai-del-session-panel")
                    .w(px(420.))
                    .p_4()
                    .gap_3()
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(IconName::Trash).small().text_color(theme.danger))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child(format!("Delete Session \"{name}\"?")),
                            ),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "Permanently deletes this session and its {turn_count} {}. External Workspace files and saved ComfyUI images are NOT deleted.",
                                if turn_count == 1 { "message" } else { "messages" }
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("del-session-cancel")
                                    .outline()
                                    .large().h(px(28.)).px_2()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.overlays.pending_delete_session = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("del-session-confirm")
                                    .danger()
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::Trash))
                                    .label("Delete")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_delete_session(window, cx);
                                    })),
                            ),
                    )
                    .test_support(),
            )
    }

    /// Floating Inline AI Command Drawer (`Ctrl+I`) — works over both Zen Mode and Normal Mode.
    pub(crate) fn render_ai_drawer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let has_reply = !self.ai_drawer.reply_raw.trim().is_empty();
        let active_doc = self
            .doc.active_table_editor
            .as_ref()
            .map(|te| te.rel_path.clone())
            .or_else(|| self.workspace.editing_file.clone())
            .or_else(|| self.workspace.active_doc.clone());
        let ctx_tag = if let Some(te) = self.doc.active_table_editor.as_ref()
            && let Some(sh) = self
                .doc.active_table
                .as_ref()
                .and_then(|wb| wb.sheets.get(te.sheet_idx))
        {
            format!("Live Grid • {} ({})", te.rel_path, te.coord_label(sh))
        } else if let Some(ref rel) = active_doc {
            if self
                .workspace.manuscript_stats
                .as_ref()
                .map(|m| m.is_structured)
                .unwrap_or(false)
            {
                format!("Context Pack • {rel}")
            } else {
                rel.clone()
            }
        } else {
            "Active Draft".to_string()
        };
        let is_session_mode = self.ai_drawer.mode == AiDrawerMode::Session;
        let live_drawer_val = self.ai_drawer.input.read(cx).value().to_string();
        let slash_matches = filter_slash_commands(&live_drawer_val);
        let slash_idx = self
            .ai_drawer.slash_idx
            .min(slash_matches.len().saturating_sub(1));

        let thumbs_dir = self.thumbs_dir.clone();
        let thumb_px = self.config.comfyui.thumb_px;

        let bottom_clearance = if self.layout.zen_mode {
            96.0
        } else {
            (self.layout.prompt_height + 28.0).clamp(160.0, 340.0)
        };

        div()
            .id("jinrai-ai-drawer-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui_kit::black().opacity(0.28))
            .flex()
            .items_end()
            .justify_center()
            .px_4()
            .pt(px(48.))
            .pb(px(bottom_clearance))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.ai_drawer.open = false;
                    this.ai_drawer.slash_matches.clear();
                    this.focus_after_overlay(window, cx);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("jinrai-ai-drawer-panel")
                    .test_support()
                    .w(px(720.))
                    .max_w(px(800.))
                    .p_3()
                    .gap_2()
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.primary)
                    .shadow_xl()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                        let live_val = this.ai_drawer.input.read(cx).value().to_string();
                        let matches = filter_slash_commands(&live_val);
                        if matches.is_empty() {
                            return;
                        }
                        let ks = &ev.keystroke;
                        let n = matches.len();
                        if ks.key == "down" || (ks.modifiers.control && ks.key == "j") {
                            this.ai_drawer.slash_idx = (this.ai_drawer.slash_idx + 1) % n;
                            cx.notify();
                            cx.stop_propagation();
                        } else if ks.key == "up" || (ks.modifiers.control && ks.key == "k") {
                            this.ai_drawer.slash_idx = (this.ai_drawer.slash_idx + n - 1) % n;
                            cx.notify();
                            cx.stop_propagation();
                        } else if ks.key == "tab" {
                            let idx = this.ai_drawer.slash_idx.min(n - 1);
                            if let Some(spec) = matches.get(idx).copied() {
                                let fill = if spec.needs_arg {
                                    format!("{} ", spec.cmd)
                                } else {
                                    spec.cmd.to_string()
                                };
                                this.ai_drawer.input
                                    .update(cx, |inp, cx| inp.set_value(fill, window, cx));
                                this.ai_drawer.slash_matches.clear();
                                cx.notify();
                            }
                            cx.stop_propagation();
                        }
                    }))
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
                                    .min_w_0()
                                    .child(
                                        Icon::new(IconName::Sparkles)
                                            .small()
                                            .text_color(theme.primary),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child("Command & AI Popup"),
                                    )
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(theme.secondary)
                                            .text_base()
                                            .text_color(theme.muted_foreground)
                                            .truncate()
                                            .child(ctx_tag),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .flex_shrink_0()
                                    .child({
                                        let btn = Button::new("ai-drawer-mode-session")
                                            .large().h(px(28.)).px_2()
                                            .label("Session")
                                            .tooltip("Send prompt/command into main Session chat (Results) while keeping Table/Doc Editor open")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.ai_drawer.mode = AiDrawerMode::Session;
                                                cx.notify();
                                            }));
                                        if is_session_mode {
                                            btn.primary()
                                        } else {
                                            btn.outline()
                                        }
                                    })
                                    .child({
                                        let btn = Button::new("ai-drawer-mode-scratchpad")
                                            .large().h(px(28.)).px_2()
                                            .label("Scratchpad")
                                            .tooltip("Stream ephemeral sidecar reply inside this popup without adding to Session history")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.ai_drawer.mode = AiDrawerMode::Scratchpad;
                                                cx.notify();
                                            }));
                                        if !is_session_mode {
                                            btn.primary()
                                        } else {
                                            btn.outline()
                                        }
                                    })
                                    .child(
                                        Button::new("ai-drawer-radar-btn")
                                            .outline()
                                            .large().h(px(28.)).px_2()
                                            .label("Radar")
                                            .tooltip("Instant zero-token prose check (/radar)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.ai_drawer.mode = AiDrawerMode::Scratchpad;
                                                this.run_ai_drawer_command(
                                                    "/radar".to_string(),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("ai-drawer-close")
                                            .ghost()
                                            .xsmall()
                                            .icon(Icon::new(IconName::X))
                                            .tooltip("Close & return focus (Esc)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.ai_drawer.open = false;
                                                this.ai_drawer.slash_matches.clear();
                                                this.focus_after_overlay(window, cx);
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.ai_drawer.input)
                                        .id("ai-drawer-input")
                                        .aria_label("AI Drawer instruction")
                                        .text_base(),
                                ),
                            )
                            .child(if self.ai_drawer.busy {
                                Button::new("ai-drawer-stop")
                                    .danger()
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::Square))
                                    .label("Stop")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.stop_ai_drawer(cx);
                                    }))
                            } else {
                                Button::new("ai-drawer-run")
                                    .primary()
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::Send))
                                    .label(if is_session_mode { "Send" } else { "Run" })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_ai_drawer(window, cx);
                                    }))
                            }),
                    )
                    .when(!slash_matches.is_empty(), |el| {
                        let mut list = div()
                            .id("ai-drawer-slash-menu")
                            .test_support()
                            .w_full()
                            .max_h(px(180.))
                            .overflow_y_scroll()
                            .rounded_md()
                            .bg(theme.secondary)
                            .border_1()
                            .border_color(theme.border)
                            .p_1()
                            .flex()
                            .flex_col()
                            .gap(px(2.));
                        for (i, spec) in slash_matches.iter().take(8).enumerate() {
                            let is_sel = i == slash_idx;
                            let cmd_fill = if spec.needs_arg {
                                format!("{} ", spec.cmd)
                            } else {
                                spec.cmd.to_string()
                            };
                            list = list.child(
                                div()
                                    .id(SharedString::from(format!("ai-slash-item-{i}")))
                                    .px_2()
                                    .py_1()
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .bg(if is_sel {
                                        theme.primary.opacity(0.18)
                                    } else {
                                        theme.secondary
                                    })
                                    .hover(|s| s.bg(theme.primary.opacity(0.12)))
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            this.ai_drawer.input.update(cx, |inp, cx| {
                                                inp.set_value(cmd_fill.clone(), window, cx);
                                                inp.focus(window, cx);
                                            });
                                            this.ai_drawer.slash_matches.clear();
                                            cx.notify();
                                        }),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_family(theme.mono_font_family.clone())
                                            .font_semibold()
                                            .text_color(theme.primary)
                                            .child(spec.cmd),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_base()
                                            .text_color(theme.muted_foreground)
                                            .truncate()
                                            .child(spec.description),
                                    ),
                            );
                        }
                        el.child(list)
                    })
                    .when_some(self.current_pending_ws_approval().cloned(), |el, pending| {
                        let total = self.workspace.pending_approvals.len();
                        let pos = self.workspace.pending_idx + 1;
                        let title_lbl = if total > 1 {
                            format!(
                                "Diffs ready ({pos} of {total}): {} (+{} / -{})",
                                pending.rel_path, pending.diff.added, pending.diff.removed
                            )
                        } else {
                            format!(
                                "Diff ready for {} (+{} / -{})",
                                pending.rel_path, pending.diff.added, pending.diff.removed
                            )
                        };
                        el.child(
                            div()
                                .id("ai-drawer-diff-bar")
                                .test_support()
                                .p_2()
                                .rounded_md()
                                .bg(theme.secondary)
                                .border_1()
                                .border_color(theme.primary)
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .child(title_lbl),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            Button::new("ai-drawer-reject")
                                                .outline()
                                                .large().h(px(28.)).px_2()
                                                .icon(Icon::new(IconName::X))
                                                .label("Reject (Alt+N)")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.resolve_pending_ws_approval(
                                                        false,
                                                        Some(window),
                                                        cx,
                                                    );
                                                })),
                                        )
                                        .child(
                                            Button::new("ai-drawer-approve")
                                                .primary()
                                                .large().h(px(28.)).px_2()
                                                .icon(Icon::new(IconName::Check))
                                                .label("Approve (Alt+Y)")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.resolve_pending_ws_approval(
                                                        true,
                                                        Some(window),
                                                        cx,
                                                    );
                                                })),
                                        )
                                        .when(total > 1, |row| {
                                            row.child(
                                                Button::new("ai-drawer-approve-all")
                                                    .primary()
                                                    .large().h(px(28.)).px_2()
                                                    .label(format!("All ({total})"))
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.approve_all_pending_ws_approvals(
                                                            Some(window),
                                                            cx,
                                                        );
                                                    })),
                                            )
                                        }),
                                ),
                        )
                    })
                    .when(has_reply, |el| {
                        el.child(
                            div()
                                .relative()
                                .w_full()
                                .rounded_md()
                                .bg(theme.secondary)
                                .border_1()
                                .border_color(theme.border)
                                .child(
                                    div()
                                        .id("ai-drawer-reply-scroll")
                                        .w_full()
                                        .max_h(px(360.))
                                        .overflow_y_scroll()
                                        .track_scroll(&self.ai_drawer.scroll)
                                        .p_3()
                                        .pr_4()
                                        .child(
                                            TextView::new(&self.ai_drawer.md_state)
                                                .style(compact_markdown_table_style(
                                                    self.config.ui.font_size,
                                                    None,
                                                ))
                                                .image_source(move |uri| {
                                                    resolve_markdown_image_source(
                                                        uri,
                                                        &thumbs_dir,
                                                        thumb_px,
                                                    )
                                                })
                                                .selectable(true)
                                                .scrollable(false)
                                                .w_full(),
                                        ),
                                )
                                .child(Scrollbar::vertical(&self.ai_drawer.scroll)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Enter run • Esc return to writing"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            Button::new("ai-drawer-copy")
                                                .outline()
                                                .large().h(px(28.)).px_2()
                                                .icon(Icon::new(IconName::Copy))
                                                .label("Copy")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.copy_ai_drawer_reply(cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("ai-drawer-insert")
                                                .primary()
                                                .large().h(px(28.)).px_2()
                                                .icon(Icon::new(IconName::CornerDownLeft))
                                                .label("Insert at Cursor")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.insert_ai_drawer_at_cursor(window, cx);
                                                })),
                                        ),
                                ),
                        )
                    }),
            )
    }
}
