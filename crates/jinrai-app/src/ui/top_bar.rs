use crate::*;

impl JinraiApp {
    /// Native spring-animated pill Switch + icon + fixed label (zero layout shift on toggle!)
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_toggle_switch(
        &self,
        id: &'static str,
        icon: IconName,
        label: &'static str,
        checked: bool,
        disabled: bool,
        tooltip: &'static str,
        on_toggle: impl Fn(&mut Self, &bool, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let icon_color = if disabled {
            theme.muted_foreground.opacity(0.4)
        } else if checked {
            theme.primary
        } else {
            theme.muted_foreground
        };
        let text_color = if disabled {
            theme.muted_foreground.opacity(0.45)
        } else if checked {
            theme.foreground
        } else {
            theme.muted_foreground
        };

        let on_toggle = Rc::new(on_toggle);
        let on_toggle_sw = on_toggle.clone();
        let on_toggle_lbl = on_toggle;

        div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(
                Switch::new(id)
                    .xsmall()
                    .checked(checked)
                    .disabled(disabled)
                    .tooltip(tooltip)
                    .accessibility_label(label)
                    .on_click(cx.listener(move |this, next, window, cx| {
                        (on_toggle_sw)(this, next, window, cx);
                    })),
            )
            .child(
                div()
                    .id(SharedString::from(format!("{id}-label")))
                    .test_support()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .tooltip(move |window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tooltip).build(window, cx)
                    })
                    .when(!disabled, |el| {
                        el.cursor_pointer().on_click(cx.listener(
                            move |this, _, window, cx| {
                                let next = !checked;
                                (on_toggle_lbl)(this, &next, window, cx);
                            },
                        ))
                    })
                    .child(Icon::new(icon).xsmall().text_color(icon_color))
                    .child(div().text_base().text_color(text_color).child(label)),
            )
    }


    /// Top bar: [Sidebar] [Local Only / ONLINE] [Providers] [Skills] ... [Font] [Theme] ⚡ jinr.ai
    pub(crate) fn render_top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let global_on = self.config.providers.global_online;
        let online_amber: Hsla = rgb(0xf59e0b).into();

        div()
            .id("jinrai-top-bar")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .min_h(px(44.))
            .px_3()
            .py_1p5()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x_3()
            .gap_y_1p5()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child({
                        let sidebar_btn = Button::new("toggle-sidebar")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::PanelLeft))
                            .tooltip(control_tooltip("toggle-sidebar"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_sidebar(cx);
                            }));
                        if self.layout.sidebar_open {
                            sidebar_btn.primary()
                        } else {
                            sidebar_btn
                        }
                    })
                    .child({
                        let q_cnt = self.comfy.queue.len();
                        let tl_tip = if q_cnt > 0 {
                            format!(
                                "Timeline & Render Queue ({q_cnt} queued) — {}",
                                if cfg!(target_os = "macos") {
                                    "⌘⇧B"
                                } else {
                                    "Ctrl+Shift+B"
                                }
                            )
                        } else {
                            format!(
                                "Toggle bottom Timeline & Render Queue strip ({})",
                                if cfg!(target_os = "macos") {
                                    "⌘⇧B"
                                } else {
                                    "Ctrl+Shift+B"
                                }
                            )
                        };
                        let tl_btn = Button::new("toggle-timeline")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::PanelBottom))
                            .tooltip(tl_tip)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_timeline(Some(window), cx);
                            }));
                        if self.layout.timeline_open || q_cnt > 0 {
                            tl_btn.primary()
                        } else {
                            tl_btn
                        }
                    })
                    .child({
                        let global_tip = if global_on {
                            "Global Online is ON — external LLM & ComfyUI providers unlocked (toggle OFF to lock back to Local-Only; independent of session Search)"
                        } else {
                            "Global Online is OFF — Local / LAN / Tailscale only (toggle ON to unlock external LLM & ComfyUI providers; independent of session Search)"
                        };
                        div()
                            .id("global-online-wrap")
                            .test_support()
                            .px_2()
                            .py_0p5()
                            .rounded_md()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .border_1()
                            .when(global_on, |el| {
                                el.bg(online_amber.opacity(0.20))
                                    .border_color(online_amber)
                            })
                            .when(!global_on, |el| {
                                el.border_color(gpui_kit::transparent_black())
                            })
                            .child(
                                Switch::new("global-online-switch")
                                    .xsmall()
                                    .checked(global_on)
                                    .tooltip(global_tip)
                                    .accessibility_label("Global Online mode")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.request_toggle_global_online(cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("global-online-label")
                                    .test_support()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .cursor_pointer()
                                    .tooltip(move |window, cx| {
                                        gpui_kit::component::tooltip::Tooltip::new(global_tip)
                                            .build(window, cx)
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.request_toggle_global_online(cx);
                                    }))
                                    .child(
                                        Icon::new(if global_on {
                                            IconName::Globe
                                        } else {
                                            IconName::Shield
                                        })
                                        .xsmall()
                                        .text_color(if global_on {
                                            online_amber
                                        } else {
                                            theme.muted_foreground
                                        }),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(if global_on {
                                                online_amber
                                            } else {
                                                theme.muted_foreground
                                            })
                                            .child(if global_on { "ONLINE" } else { "Online" }),
                                    ),
                            )
                    })
                    .child({
                        let btn = Button::new("providers-btn")
                            .large().h(px(28.)).px_2()
                            .icon(Icon::new(IconName::Server))
                            .label("Providers")
                            .tooltip(control_tooltip("providers-btn"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.comfy.modal_open {
                                    this.save_comfy_settings(true, cx);
                                } else {
                                    this.open_providers_modal(
                                        ProvidersModalTab::Llm,
                                        Some(window),
                                        cx,
                                    );
                                }
                            }));
                        if self.comfy.modal_open {
                            btn.primary()
                        } else {
                            btn.outline()
                        }
                    })
                    .child({
                        let btn = Button::new("skills-btn")
                            .large().h(px(28.)).px_2()
                            .icon(Icon::new(IconName::Sparkles))
                            .label("Skills")
                            .tooltip(control_tooltip("skills-btn"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_skills_modal(cx);
                            }));
                        if self.overlays.skills_modal_open {
                            btn.primary()
                        } else {
                            btn.outline()
                        }
                    })
                    .child({
                        let btn = Button::new("workspace-btn")
                            .large().h(px(28.)).px_2()
                            .icon(Icon::new(IconName::Folder))
                            .label("Workspace")
                            .tooltip(control_tooltip("workspace-btn"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_workspace_panel(cx);
                            }));
                        if self.workspace.panel_open {
                            btn.primary()
                        } else {
                            btn.outline()
                        }
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child({
                        let btn = Button::new("font-modal-btn")
                            .large().h(px(28.)).px_2()
                            .icon(Icon::new(IconName::ALargeSmall))
                            .label("Font")
                            .tooltip(control_tooltip("font-modal-btn"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_font_modal(cx);
                            }));
                        if self.overlays.font_modal_open {
                            btn.primary()
                        } else {
                            btn.outline()
                        }
                    })
                    .child(
                        Button::new("toggle-theme")
                            .outline()
                            .large().h(px(28.)).px_2()
                            .icon(Icon::new(if self.layout.dark_mode {
                                IconName::Sun
                            } else {
                                IconName::Moon
                            }))
                            .label(if self.layout.dark_mode { "Light" } else { "Dark" })
                            .tooltip("Toggle Dark / Light theme (Ctrl+Shift+L)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_theme_mode(window, cx);
                            })),
                    )
                    .child(div().w(px(1.)).h(px(18.)).bg(theme.border))
                    .child({
                        let zen_btn = Button::new("ws-doc-zen-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(if self.layout.zen_mode {
                                IconName::Minimize2
                            } else {
                                IconName::Maximize2
                            }))
                            .tooltip(if self.layout.zen_mode {
                                "Return from Zen Mode (Ctrl+Shift+Z / F11)"
                            } else {
                                "Focus / Zen Writing Mode (Ctrl+Shift+Z / F11)"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_zen_mode(window, cx);
                            }));
                        let doc_btn = Button::new("toggle-doc")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::FileText))
                            .tooltip(control_tooltip("toggle-doc"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_doc_column(cx);
                            }));
                        let collage_btn = Button::new("toggle-collage-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::Grid2x2))
                            .tooltip(control_tooltip("toggle-collage-btn"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_collage_layout(cx);
                            }));
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(if self.layout.zen_mode {
                                zen_btn.primary()
                            } else {
                                zen_btn
                            })
                            .child(if self.layout.doc_col_open && !self.layout.collage_mode {
                                doc_btn.primary()
                            } else {
                                doc_btn
                            })
                            .child(if self.layout.collage_mode {
                                collage_btn.primary()
                            } else {
                                collage_btn
                            })
                    })
                    .child(div().w(px(1.)).h(px(18.)).bg(theme.border))
                    .child(
                        div()
                            .id("brand-shortcuts")
                            .test_support()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.list_hover))
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(format!(
                                    "About jinr.ai • {}",
                                    env!("JINRAI_BUILD_VERSION")
                                ))
                                .build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.overlays.about_modal_open = !this.overlays.about_modal_open;
                                if this.overlays.about_modal_open {
                                    this.overlays.help_modal = None;
                                    this.overlays.skills_modal_open = false;
                                    this.overlays.font_modal_open = false;
                                    this.comfy.modal_open = false;
                                    this.workspace.panel_open = false;
                                }
                                cx.notify();
                            }))
                            .child(img(self.brand_logo.clone()).w(px(20.)).h(px(20.)))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child("jinr.ai"),
                            ),
                    ),
            )
    }


    /// Renders a compact searchable dropdown trigger button whose live window bounds are recorded
    /// during prepaint so the unified floating picker anchors cleanly above or below it.
    pub(crate) fn render_picker_trigger(
        &self,
        kind: PickerKind,
        trigger_id: &'static str,
        placeholder: &'static str,
        small: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let label = self.picker_display_label(kind);
        let is_empty = label.trim().is_empty();
        let is_open = self.overlays.active_picker == Some(kind);
        let bounds_cell = self
            .overlays.picker_trigger_bounds
            .get(&kind)
            .cloned()
            .unwrap_or_else(|| Rc::new(Cell::new(Bounds::default())));

        let is_online_trigger = !is_empty
            && match kind {
                PickerKind::Model => self.is_model_online_only(&self.llm.selected_model),
                PickerKind::Provider => !self.active_llm_provider().is_local(),
                PickerKind::ComfyBar => !self
                    .config
                    .providers
                    .active_comfy(&self.comfy.edit_id)
                    .is_local(),
                _ => false,
            };
        let is_locked_offline = is_online_trigger && !self.config.providers.global_online;
        let online_amber: Hsla = rgb(0xf59e0b).into();

        let tip: SharedString = if is_locked_offline {
            SharedString::from(format!(
                "{} — Online-only (toggle Global Online ON at top-left to use)",
                kind.tooltip()
            ))
        } else if is_online_trigger {
            SharedString::from(format!("{} — Online-only cloud model / server", kind.tooltip()))
        } else {
            SharedString::from(kind.tooltip())
        };
        div()
            .id(trigger_id)
            .test_support()
            .w_full()
            .h(if small { px(28.) } else { px(28.) })
            .px_2()
            .rounded_md()
            .bg(theme.background)
            .border_1()
            .border_color(if is_open { theme.primary } else { theme.input })
            .hover(|s| s.border_color(theme.primary))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_between()
            .gap_1p5()
            .tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
            })
            .on_prepaint(move |bounds, _window, _cx| {
                bounds_cell.set(bounds);
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.toggle_picker(kind, window, cx);
            }))
            .when(is_online_trigger, |el| {
                el.child(
                    div()
                        .id(SharedString::from(format!("{trigger_id}-online-icon")))
                        .test_support()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .child(Icon::new(IconName::Globe).xsmall().text_color(
                            if is_locked_offline {
                                theme.muted_foreground.opacity(0.55)
                            } else {
                                online_amber
                            },
                        )),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_base()
                    .truncate()
                    .text_color(if is_empty {
                        theme.muted_foreground
                    } else if is_locked_offline {
                        theme.muted_foreground.opacity(0.60)
                    } else {
                        theme.foreground
                    })
                    .child(if is_empty {
                        SharedString::from(placeholder)
                    } else {
                        label
                    }),
            )
            .child(
                Icon::new(IconName::ChevronDown)
                    .xsmall()
                    .text_color(if is_open {
                        theme.primary
                    } else {
                        theme.muted_foreground
                    }),
            )
    }


    /// Model bar matching ollama-gui 1:1:
    /// Left: icon-only microchip Preload (Alt+P) + expanding Model dropdown (Alt+M)
    /// Right: [Database] Ctx dropdown, [Thermometer] Temp dropdown, [Repeat] Rep dropdown, [RefreshCw]
    pub(crate) fn render_model_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let active_prov = self.active_llm_provider();
        let caps = provider_capabilities(&active_prov, &self.llm.selected_model, self.llm.thinking_enabled);
        let refresh_tip = if self.llm.models.is_empty() {
            if caps.supports_gpu_telemetry {
                "Refresh models & GPU VRAM (F5)".to_string()
            } else {
                "Refresh models (F5)".to_string()
            }
        } else {
            format!(
                "Refresh models{} (F5 — {} {})",
                if caps.supports_gpu_telemetry {
                    " & GPU VRAM"
                } else {
                    ""
                },
                self.llm.models.len(),
                if self.llm.models.len() == 1 {
                    "model"
                } else {
                    "models"
                }
            )
        };

        let ctx_auto_btn = Button::new("ctx-auto-btn")
            .outline()
            .xsmall()
            .icon(Icon::new(IconName::Database))
            .tooltip("Context size / num_ctx (Alt+C, saved per model) — click or Alt+Shift+C to reset to Auto (✦)")
            .on_click(cx.listener(|this, _, _, cx| {
                this.reset_ctx(cx);
            }));

        let fam_hint = model_family_hint(&self.llm.selected_model);
        let temp_tip = if let Some(ref h) = fam_hint {
            format!(
                "Temperature (Alt+T, saved per model) — Auto (✦) uses {} default {:.1} (click or Alt+Shift+T to reset)",
                h.family, h.recommended_temp
            )
        } else {
            "Temperature (Alt+T, saved per model) — click or Alt+Shift+T to reset to Auto (✦)".to_string()
        };
        let temp_auto_btn = Button::new("temp-auto-btn")
            .outline()
            .xsmall()
            .icon(Icon::new(IconName::Thermometer))
            .tooltip(temp_tip)
            .on_click(cx.listener(|this, _, _, cx| {
                this.reset_temp(cx);
            }));

        let rep_warn = repeat_penalty_warning(&self.llm.selected_model, self.llm.repeat_penalty);
        let rep_tip = if let Some(ref w) = rep_warn {
            format!("⚠ {w}")
        } else if let Some(ref h) = fam_hint {
            format!(
                "Repeat penalty (Alt+R, saved per model) — Auto (✦) uses {} default {} • {}",
                h.family,
                format_float_clean(f64::from(h.recommended_rep)),
                h.note
            )
        } else {
            "Repeat penalty (Alt+R, saved per model) — click or Alt+Shift+R to reset to Auto (✦)".to_string()
        };
        let rep_auto_btn = Button::new("rep-auto-btn")
            .outline()
            .xsmall()
            .icon(Icon::new(IconName::Repeat))
            .tooltip(rep_tip)
            .on_click(cx.listener(|this, _, _, cx| {
                this.reset_repeat(cx);
            }));
        let rep_auto_btn = if rep_warn.is_some() {
            rep_auto_btn.danger()
        } else {
            rep_auto_btn
        };

        let is_comfy_bar = self.layout.model_bar_mode == ModelBarMode::Comfy;
        let mode_flip_btn = {
            let tip = if is_comfy_bar {
                "Switch bar back to LLM Model controls (Provider, Model, Ctx, Temp, Rep)"
            } else {
                "Switch bar to ComfyUI render controls (Workflow, AR, MP, Batch, Steps, CFG, Sampler, Scheduler)"
            };
            Button::new("model-bar-mode-btn")
                .outline()
                .xsmall()
                .icon(Icon::new(IconName::ArrowLeftRight))
                .tooltip(tip)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.layout.model_bar_mode = match this.layout.model_bar_mode {
                        ModelBarMode::Llm => {
                            this.sync_comfy_param_selects(window, cx);
                            this.comfy.params_dirty = false;
                            ModelBarMode::Comfy
                        }
                        ModelBarMode::Comfy => ModelBarMode::Llm,
                    };
                    cx.notify();
                }))
        };

        if is_comfy_bar {
            let active_comfy = self.config.providers.active_comfy(&self.comfy.edit_id);
            let comfy_srv_tip = format!(
                "ComfyUI server: {} [{}]\n{} (configure: Alt+G)",
                active_comfy.name,
                active_comfy.scope_badge(),
                active_comfy.url
            );
            let wf_tip = self
                .active_comfy_workflow_summary()
                .map(|w| format!("Workflow defaults ({AUTO_SYMBOL}): {}", w.info.summary_line()))
                .unwrap_or_else(|| "Select ComfyUI workflow JSON template".to_string());
            return div()
                .id("jinrai-comfy-bar")
                .test_support()
                .flex_shrink_0()
                .w_full()
                .min_h(px(38.))
                .px_3()
                .py_1()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .bg(theme.background)
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x_2()
                        .gap_y_1()
                        .child(
                            Button::new("comfy-bar-reload-btn")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::RefreshCw))
                                .tooltip("Reload ComfyUI workflows from ~/.config/jinrai/comfy-workflows")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.reload_comfy_workflows(cx);
                                })),
                        )
                        .child(
                            div()
                                .id("comfy-bar-select-wrap")
                                .test_support()
                                .flex_1()
                                .min_w(px(190.))
                                .max_w(px(280.))
                                .tooltip(move |window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(
                                        comfy_srv_tip.clone(),
                                    )
                                    .build(window, cx)
                                })
                                .child(self.render_picker_trigger(
                                    PickerKind::ComfyBar,
                                    "comfy-bar-select",
                                    "ComfyUI…",
                                    false,
                                    cx,
                                )),
                        )
                        .child(
                            div()
                                .id("comfy-bar-wf-wrap")
                                .flex_1()
                                .min_w(px(170.))
                                .max_w(px(280.))
                                .tooltip(move |window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(wf_tip.clone())
                                        .build(window, cx)
                                })
                                .child(self.render_picker_trigger(
                                    PickerKind::ComfyWorkflow,
                                    "comfy-wf-select",
                                    "Workflow…",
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
                                .child(
                                    Button::new("comfy-ar-auto-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Ratio))
                                        .tooltip("Aspect ratio (saved per workflow) — click to reset to Auto (✦)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.reset_comfy_aspect(cx);
                                        })),
                                )
                                .child(
                                    div().w(px(78.)).flex_shrink_0().child(
                                        self.render_picker_trigger(
                                            PickerKind::ComfyAspect,
                                            "comfy-ar-select",
                                            AUTO_SYMBOL,
                                            false,
                                            cx,
                                        ),
                                    ),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("comfy-mp-auto-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Scaling))
                                        .tooltip("Megapixels (saved per workflow) — click to reset to Auto (✦)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.reset_comfy_mp(window, cx);
                                        })),
                                )
                                .child(
                                    div()
                                        .id("comfy-mp-select-wrap")
                                        .w(px(74.))
                                        .flex_shrink_0()
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "Target output resolution in megapixels (✦ uses workflow default)",
                                            )
                                            .build(window, cx)
                                        })
                                        .child(
                                            Select::new(&self.comfy.mp_select)
                                                .id("comfy-bar-mp-select")
                                                .small()
                                                .text_base()
                                                .accessibility_label("Megapixels")
                                                .menu_width(px(90.)),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("comfy-batch-auto-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Layers))
                                        .tooltip("Batch count (1–4, saved per workflow) — click to reset to ×1")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.reset_comfy_batch(window, cx);
                                        })),
                                )
                                .child(
                                    div()
                                        .id("comfy-batch-select-wrap")
                                        .w(px(58.))
                                        .flex_shrink_0()
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "Images generated per render request (1–4)",
                                            )
                                            .build(window, cx)
                                        })
                                        .child(
                                            Select::new(&self.comfy.batch_select)
                                                .id("comfy-bar-batch-select")
                                                .small()
                                                .text_base()
                                                .accessibility_label("Batch count")
                                                .menu_width(px(72.)),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("comfy-steps-auto-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Footprints))
                                        .tooltip("Sampling steps (saved per workflow) — click to reset to Auto (✦)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.reset_comfy_steps(window, cx);
                                        })),
                                )
                                .child(
                                    div()
                                        .id("comfy-steps-select-wrap")
                                        .w(px(66.))
                                        .flex_shrink_0()
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "Sampling steps override (✦ uses workflow default)",
                                            )
                                            .build(window, cx)
                                        })
                                        .child(
                                            Select::new(&self.comfy.steps_select)
                                                .id("comfy-bar-steps-select")
                                                .small()
                                                .text_base()
                                                .accessibility_label("Sampling steps")
                                                .menu_width(px(82.)),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("comfy-cfg-auto-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Gauge))
                                        .tooltip("CFG scale (saved per workflow) — click to reset to Auto (✦)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.reset_comfy_cfg(window, cx);
                                        })),
                                )
                                .child(
                                    div()
                                        .id("comfy-cfg-select-wrap")
                                        .w(px(72.))
                                        .flex_shrink_0()
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "CFG guidance scale override (✦ uses workflow default)",
                                            )
                                            .build(window, cx)
                                        })
                                        .child(
                                            Select::new(&self.comfy.cfg_select)
                                                .id("comfy-bar-cfg-select")
                                                .small()
                                                .text_base()
                                                .accessibility_label("CFG scale")
                                                .menu_width(px(88.)),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("comfy-sampler-auto-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Shuffle))
                                        .tooltip("Sampler (saved per workflow) — click to reset to Auto (✦)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.reset_comfy_sampler(cx);
                                        })),
                                )
                                .child(
                                    div().w(px(96.)).flex_shrink_0().child(
                                        self.render_picker_trigger(
                                            PickerKind::ComfySampler,
                                            "comfy-sampler-select",
                                            AUTO_SYMBOL,
                                            false,
                                            cx,
                                        ),
                                    ),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("comfy-scheduler-auto-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Spline))
                                        .tooltip("Scheduler (saved per workflow) — click to reset to Auto (✦)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.reset_comfy_scheduler(cx);
                                        })),
                                )
                                .child(
                                    div().w(px(86.)).flex_shrink_0().child(
                                        self.render_picker_trigger(
                                            PickerKind::ComfyScheduler,
                                            "comfy-scheduler-select",
                                            AUTO_SYMBOL,
                                            false,
                                            cx,
                                        ),
                                    ),
                                ),
                        )
                        .child({
                            let (eff_neg, neg_src) = self.effective_negative_prompt_display();
                            let neg_supported = self.active_comfy_workflow_summary().is_none()
                                || self.active_workflow_supports_negative();
                            let has_override = self.config.comfyui.negative_prompt.is_some()
                                || self.comfy.active_negative.is_some();
                            let neg_tip = if !neg_supported {
                                "Negative prompt — active workflow has no negative input (click to inspect)".to_string()
                            } else if let Some(ref neg) = eff_neg {
                                let preview: String = neg.chars().take(80).collect();
                                format!("Negative prompt ({neg_src}) — click to edit\n{preview}")
                            } else {
                                "Negative prompt (Default ✦) — click to set workflow baseline or session override".to_string()
                            };
                            let btn = Button::new("comfy-neg-btn")
                                .xsmall()
                                .icon(Icon::new(IconName::CircleMinus))
                                .tooltip(neg_tip)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_negative_prompt_popover(
                                        NegativePromptScope::Workflow,
                                        window,
                                        cx,
                                    );
                                }));
                            div()
                                .flex_shrink_0()
                                .opacity(if neg_supported { 1.0 } else { 0.5 })
                                .child(if has_override {
                                    btn.primary()
                                } else {
                                    btn.outline()
                                })
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .flex_shrink_0()
                        .child(div().w(px(1.)).h(px(18.)).bg(theme.border))
                        .child(mode_flip_btn),
                )
                .into_any_element();
        }

        div()
            .id("jinrai-llm-bar")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .min_h(px(38.))
            .px_3()
            .py_1()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .bg(theme.background)
            .border_b_1()
            .border_color(theme.border)
            .child(
                // Left partition: Refresh + Preload + LLM Provider + Model + Model settings (Ctx / Temp / Rep)
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x_2()
                    .gap_y_1()
                    .child(
                        Button::new("refresh-models")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::RefreshCw))
                            .tooltip(refresh_tip)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_models(cx);
                            })),
                    )
                    .when(caps.supports_preload, |el| {
                        el.child(
                            Button::new("preload-model")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::Microchip))
                                .tooltip("Preload selected model into VRAM (Alt+P — uses current Ctx)")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.preload_model(cx);
                                })),
                        )
                    })
                    .child(
                        div().min_w(px(150.)).max_w(px(220.)).flex_shrink_0().child(
                            self.render_picker_trigger(
                                PickerKind::Provider,
                                "provider-select",
                                "Provider…",
                                false,
                                cx,
                            ),
                        ),
                    )
                    .child(
                        div().flex_1().min_w(px(160.)).max_w(px(320.)).child(
                            self.render_picker_trigger(
                                PickerKind::Model,
                                "model-select",
                                "Select model…",
                                false,
                                cx,
                            ),
                        ),
                    )
                    .when(
                        (!active_prov.is_local()
                            || self.is_model_online_only(&self.llm.selected_model))
                            && !self.config.providers.global_online,
                        |el| {
                            el.child(
                                div()
                                    .id("provider-locked-badge")
                                    .test_support()
                                    .flex_shrink_0()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(rgb(0xf59e0b).opacity(0.16))
                                    .border_1()
                                    .border_color(rgb(0xf59e0b).opacity(0.6))
                                    .text_base()
                                    .text_color(rgb(0xf59e0b))
                                    .child("Online OFF"),
                            )
                        },
                    )
                    .when(caps.supports_num_ctx, |el| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(ctx_auto_btn)
                                .child(
                                    div()
                                        .id("ctx-select-wrap")
                                        .w(px(108.))
                                        .flex_shrink_0()
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "Context window size in tokens (Alt+C cycle • Alt+Shift+C Auto)",
                                            )
                                            .build(window, cx)
                                        })
                                        .child(
                                            Select::new(&self.llm.ctx_select)
                                                .id("ctx-select")
                                                .small().text_base()
                                                .accessibility_label("Context size")
                                                .menu_width(px(120.)),
                                        ),
                                ),
                        )
                    })
                    .when(caps.supports_temperature, |el| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(temp_auto_btn)
                                .child(
                                    div()
                                        .id("temp-select-wrap")
                                        .w(px(84.))
                                        .flex_shrink_0()
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "Sampling temperature (Alt+T cycle • Alt+Shift+T Auto)",
                                            )
                                            .build(window, cx)
                                        })
                                        .child(
                                            Select::new(&self.llm.temp_select)
                                                .id("temp-select")
                                                .small().text_base()
                                                .accessibility_label("Temperature")
                                                .menu_width(px(96.)),
                                        ),
                                ),
                        )
                    })
                    .when(caps.supports_repeat_penalty, |el| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(rep_auto_btn)
                                .child(
                                    div()
                                        .id("rep-select-wrap")
                                        .w(px(90.))
                                        .flex_shrink_0()
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "Repeat penalty (Alt+R cycle • Alt+Shift+R Auto)",
                                            )
                                            .build(window, cx)
                                        })
                                        .child(
                                            Select::new(&self.llm.rep_select)
                                                .id("rep-select")
                                                .small().text_base()
                                                .accessibility_label("Repeat penalty")
                                                .menu_width(px(100.)),
                                        ),
                                ),
                        )
                    }),
            )
            .child(
                // Right partition: Vertical divider + Bar Mode Swap (⇄)
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .flex_shrink_0()
                    .child(div().w(px(1.)).h(px(18.)).bg(theme.border))
                    .child(mode_flip_btn),
            )
            .into_any_element()
    }


    /// Shared Response header bar (1:1 minimal parity with ollama-gui):
    /// Left: Markdown, Brief, Images switches
    /// Right: Doc (Alt+D), Find (Ctrl+F), Compact (Ctrl+Shift+A), ctx meter + bar, GPU %, tok/s
    /// (Edit Last = Alt+E, Copy Last = Ctrl+Shift+C, Global Search = Ctrl+Shift+F — shortcuts, not button clutter!)
    pub(crate) fn render_response_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bg = cx.theme().background;
        let secondary = cx.theme().secondary;
        let border = cx.theme().border;
        let muted = cx.theme().muted;
        let muted_fg = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let warning = cx.theme().warning;
        let danger = cx.theme().danger;
        let success = cx.theme().success;
        let md_on = self.results.markdown_formatted;

        let find_btn = Button::new("toggle-find")
            .outline()
            .xsmall()
            .icon(Icon::new(IconName::Search))
            .tooltip(control_tooltip("toggle-find"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_find_bar(cx);
            }));
        let find_btn = if self.results.find_bar_open {
            find_btn.primary()
        } else {
            find_btn
        };

        let est_tokens = self.llm.last_prompt_tokens.unwrap_or_else(|| {
            let base = estimate_llm_context_tokens(&self.turns);
            let active_extra = if self.comfy.diffusion_enabled {
                let p_chars = self
                    .comfy
                    .active_prompt
                    .as_deref()
                    .map(str::len)
                    .unwrap_or(0);
                let n_chars = self
                    .effective_negative_prompt_display()
                    .0
                    .as_deref()
                    .map(str::len)
                    .unwrap_or(0);
                ((p_chars + n_chars) / 4) as u64
            } else {
                0
            };
            base + active_extra
        });
        let effective_ctx = self.llm.ctx_override.or(self.llm.running_model_ctx);
        let threshold_pct = self.config.ollama.auto_compact_threshold_pct.clamp(50, 98) as f32;
        let fill_ratio = effective_ctx
            .map(|c| ((est_tokens as f32) / (c.max(1) as f32)).clamp(0.0, 1.0))
            .unwrap_or_else(|| ((est_tokens as f32) / 32768.0).clamp(0.0, 1.0));
        let fill_pct = fill_ratio * 100.0;
        let ctx_near_full = effective_ctx.is_some() && fill_pct >= threshold_pct;
        let bar_color = if fill_pct >= threshold_pct {
            danger
        } else if fill_pct >= 65.0 {
            warning
        } else {
            primary
        };
        let bar_w_px = 76.0_f32;
        let fill_w_px = (bar_w_px * fill_ratio).round().clamp(
            if est_tokens > 0 { 2.0 } else { 0.0 },
            bar_w_px,
        );

        let tok_str = if est_tokens >= 1000 {
            format!("~{:.1}k", (est_tokens as f64) / 1000.0)
        } else {
            format!("~{est_tokens}")
        };
        let ctx_label = match effective_ctx {
            Some(c) if c >= 1024 && c % 1024 == 0 => format!("{tok_str}/{}k tk", c / 1024),
            Some(c) => format!("{tok_str}/{c} tk"),
            None => format!("{tok_str} tk"),
        };
        let ctx_tip = match effective_ctx {
            Some(c) => format!(
                "Estimated context usage: ~{est_tokens} / {c} tk (Alt+C window • Ctrl+Shift+K compact)"
            ),
            None => format!(
                "Estimated context usage: ~{est_tokens} tk (Alt+C window • Ctrl+Shift+K compact)"
            ),
        };

        let compact_btn = Button::new("compact-session-btn")
            .outline()
            .xsmall()
            .icon(Icon::new(IconName::Archive))
            .disabled(self.llm.busy || self.turns.len() < 6)
            .tooltip(control_tooltip("compact-session-btn"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.compact_session(cx);
            }));
        let compact_btn = if ctx_near_full && self.turns.len() >= 6 {
            compact_btn.primary()
        } else {
            compact_btn
        };

        let gpu_color = match self.llm.gpu_pct {
            Some(100) => success,
            Some(p) if p > 0 => warning,
            _ => muted_fg,
        };
        let gpu_pill = div()
            .id("gpu-telemetry-btn")
            .test_support()
            .cursor_pointer()
            .px_1p5()
            .py_0p5()
            .rounded_sm()
            .text_base()
            .font_semibold()
            .text_color(gpu_color)
            .tooltip({
                let tip = self.llm.gpu_tooltip.clone();
                move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.refresh_gpu_telemetry(cx);
            }))
            .child(self.llm.gpu_badge.clone());

        let results_right_group = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .child(find_btn)
            .child(compact_btn)
            .child(
                div()
                    .id("jinrai-ctx-meter")
                    .test_support()
                    .aria_label(ctx_label.clone())
                    .ml_1()
                    .text_base()
                    .text_color(if ctx_near_full { danger } else { muted_fg })
                    .tooltip(move |window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(ctx_tip.clone())
                            .build(window, cx)
                    })
                    .child(ctx_label),
            )
            .child(
                div()
                    .id("jinrai-ctx-bar")
                    .test_support()
                    .w(px(bar_w_px))
                    .h(px(8.))
                    .rounded_full()
                    .bg(muted)
                    .border_1()
                    .border_color(border)
                    .overflow_hidden()
                    .child(div().h_full().w(px(fill_w_px)).bg(bar_color)),
            )
            .when(self.llm.compacting, |el| {
                el.child(
                    div()
                        .id("jinrai-compacting-note")
                        .test_support()
                        .text_base()
                        .italic()
                        .text_color(primary)
                        .child("Compacting…"),
                )
            })
            .when(
                provider_capabilities(
                    &self.active_llm_provider(),
                    &self.llm.selected_model,
                    self.llm.thinking_enabled,
                )
                .supports_gpu_telemetry,
                |el| el.child(gpu_pill),
            )
            .when_some(self.llm.last_tok_per_sec, |el, tps| {
                let tps_tip = format!("Last generation speed: {tps:.1} tk/s");
                el.child(
                    div()
                        .id("jinrai-tps-badge")
                        .text_base()
                        .font_semibold()
                        .text_color(primary)
                        .tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tps_tip.clone())
                                .build(window, cx)
                        })
                        .child(format!("{tps:.1} tk/s")),
                )
            });

        let results_is_max = self.layout.maximized_pane == Some(MaximizedPane::Results);
        let expand_shortcut = if cfg!(target_os = "macos") {
            "⌘⌥F"
        } else {
            "Alt+F"
        };
        let results_expand_btn = {
            let btn = Button::new("results-expand-btn")
                .outline()
                .xsmall()
                .icon(Icon::new(if results_is_max {
                    IconName::Minimize2
                } else {
                    IconName::Maximize2
                }))
                .tooltip(if results_is_max {
                    format!("Restore split layout ({expand_shortcut})")
                } else {
                    format!("Expand Results to full workspace ({expand_shortcut})")
                })
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_maximize_pane(MaximizedPane::Results, window, cx);
                }));
            if results_is_max { btn.primary() } else { btn }
        };

        let results_header = div()
            .id("jinrai-results-header")
            .test_support()
            .flex_1()
            .min_w_0()
            .px_3()
            .py_1()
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
                    .child(self.render_toggle_switch(
                        "toggle-markdown",
                        IconName::FileText,
                        "Rich",
                        self.results.markdown_formatted,
                        false,
                        "Toggle Rich view across Results & Document (turn off for raw text — Ctrl+Shift+R)",
                        |this, _, window, cx| this.toggle_markdown(window, cx),
                        cx,
                    ))
                    .child(self.render_toggle_switch(
                        "toggle-brief",
                        IconName::Minimize2,
                        "Brief",
                        self.results.brief_mode,
                        !md_on,
                        "Collapse thinking traces (Ctrl+Shift+H)",
                        |this, _, window, cx| this.toggle_brief(window, cx),
                        cx,
                    ))
                    .child(self.render_toggle_switch(
                        "toggle-images",
                        IconName::Image,
                        "Images",
                        self.results.images_enabled,
                        !md_on,
                        "Show inline images in Results (Ctrl+Shift+I)",
                        |this, _, _, cx| this.toggle_images(cx),
                        cx,
                    )),
            )
            .child(results_right_group.child(results_expand_btn));

        let doc_w = self.layout.doc_width;
        let max_pane = self.layout.maximized_pane;
        let show_results_hdr = !matches!(
            max_pane,
            Some(MaximizedPane::Deck | MaximizedPane::Document | MaximizedPane::Prompt)
        );
        let show_right_hdr = !matches!(
            max_pane,
            Some(MaximizedPane::Results | MaximizedPane::Prompt)
        );
        let deck_is_max = max_pane == Some(MaximizedPane::Deck);
        let doc_is_max = max_pane == Some(MaximizedPane::Document);
        div()
            .flex_shrink_0()
            .w_full()
            .min_h(px(36.))
            .flex()
            .items_stretch()
            .bg(secondary)
            .border_b_1()
            .border_color(border)
            .when(show_results_hdr, |row| row.child(results_header))
            .when(show_right_hdr, |row| {
                row.child(if self.layout.collage_mode && !doc_is_max {
                let deck_refresh_btn = Button::new("deck-refresh-btn")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::RefreshCw))
                    .tooltip("Refresh Deck renders from disk")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_deck_items_async(cx);
                    }));
                let deck_expand_btn = {
                    let btn = Button::new("deck-expand-btn")
                        .outline()
                        .xsmall()
                        .icon(Icon::new(if deck_is_max {
                            IconName::Minimize2
                        } else {
                            IconName::Maximize2
                        }))
                        .tooltip(if deck_is_max {
                            format!("Restore split layout ({expand_shortcut})")
                        } else {
                            format!("Expand Deck to full workspace ({expand_shortcut})")
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_maximize_pane(MaximizedPane::Deck, window, cx);
                        }));
                    if deck_is_max { btn.primary() } else { btn }
                };

                div()
                    .map(|d| if deck_is_max { d.flex_1().min_w_0() } else { d.flex_shrink_0() })
                    .flex()
                    .items_stretch()
                    .when(!deck_is_max, |el| {
                        el.child(
                            div()
                                .id("doc-header-double-border")
                                .test_support()
                                .w(px(6.))
                                .bg(bg)
                                .border_l_1()
                                .border_color(border),
                        )
                    })
                    .child(
                        div()
                            .id("jinrai-deck-header-bar")
                            .test_support()
                            .map(|d| {
                                if deck_is_max {
                                    d.flex_1().min_w_0()
                                } else {
                                    d.w(px(doc_w)).border_l_1().border_color(border)
                                }
                            })
                            .px_2()
                            .py_1()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .child(
                                                Icon::new(IconName::Images)
                                                    .xsmall()
                                                    .text_color(primary),
                                            )
                                            .child(
                                                div()
                                                    .text_base()
                                                    .font_semibold()
                                                    .text_color(cx.theme().foreground)
                                                    .child("Deck"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("deck-view-select-wrap")
                                            .w(px(116.))
                                            .flex_shrink_0()
                                            .tooltip(|window, cx| {
                                                gpui_kit::component::tooltip::Tooltip::new(
                                                    "Switch Deck view: Gallery • Inspect • Compare • Matrix • Word-Web • Spark (Alt+Shift+[ / Alt+Shift+])",
                                                )
                                                .build(window, cx)
                                            })
                                            .child(
                                                Select::new(&self.deck.view_select)
                                                    .id("deck-view-select")
                                                    .small()
                                                    .text_base()
                                                    .accessibility_label("Deck view")
                                                    .menu_width(px(136.)),
                                            ),
                                    )
                                    .when(self.deck.view.is_image_view(), |row| {
                                        row.child(
                                            div()
                                                .id("deck-scope-select-wrap")
                                                .w(px(114.))
                                                .flex_shrink_0()
                                                .tooltip(|window, cx| {
                                                    gpui_kit::component::tooltip::Tooltip::new(
                                                        "Filter renders by scope: Session • Favorites • All • Trash",
                                                    )
                                                    .build(window, cx)
                                                })
                                                .child(
                                                    Select::new(&self.deck.scope_select)
                                                        .id("deck-scope-select")
                                                        .small()
                                                        .text_base()
                                                        .accessibility_label("Deck scope")
                                                        .menu_width(px(136.)),
                                                ),
                                        )
                                        .child(deck_refresh_btn)
                                    })
                                    .when_some(self.deck_visible_counter_label(), |row, count_lbl| {
                                        row.child(
                                            div()
                                                .id("jinrai-deck-count")
                                                .test_support()
                                                .aria_label(count_lbl.clone())
                                                .ml_auto()
                                                .pr_1()
                                                .flex_shrink_0()
                                                .text_base()
                                                .text_color(muted_fg)
                                                .child(count_lbl),
                                        )
                                    })
                                    .child(deck_expand_btn),
                            ),
                    )
                    .into_any_element()
            } else if self.layout.doc_col_open || doc_is_max {
                div()
                    .map(|d| if doc_is_max { d.flex_1().min_w_0() } else { d.flex_shrink_0() })
                    .flex()
                    .items_stretch()
                    .when(!doc_is_max, |el| {
                        el.child(
                            div()
                                .id("doc-header-double-border")
                                .test_support()
                                .w(px(6.))
                                .bg(bg)
                                .border_l_1()
                                .border_color(border),
                        )
                    })
                    .child(
                        div()
                            .id("jinrai-doc-breadcrumb-bar")
                            .test_support()
                            .map(|d| {
                                if doc_is_max {
                                    d.flex_1().min_w_0()
                                } else {
                                    d.w(px(doc_w)).border_l_1().border_color(border)
                                }
                            })
                            .px_2()
                            .py_1()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_1p5()
                            .child(self.render_doc_breadcrumb_indicator(cx))
                            .child(self.render_doc_breadcrumb_actions("doc-breadcrumb-pin-btn", cx)),
                    )
                    .into_any_element()
            } else {
                div().into_any_element()
            })
            })
    }

    /// Shared right-side Prompt-transfer controls for the Document Breadcrumb bar (used in both
    /// Conversation mode and Collage mode): Pin/Unpin, Copy (tables), Yank snippet/row/col/key,
    /// and Yank document into Prompt.
    pub(crate) fn render_doc_breadcrumb_actions(
        &self,
        pin_btn_id: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let has_active_ws_doc =
            self.workspace.dir.is_some() && self.workspace.active_doc.is_some();
        let is_readonly = self.doc.active_pdf.is_some()
            || self.doc.active_html.is_some()
            || self.doc.active_word.is_some()
            || self.doc.active_deck.is_some();
        let no_approvals = self.workspace.pending_approvals.is_empty();

        // Table Copy & Yank (always available for Excel/ODS; Rich view for CSV/TSV)
        let yank_key = if cfg!(target_os = "macos") {
            "⌘⌥⇧E"
        } else {
            "Alt+Shift+E"
        };
        let edit_key = if cfg!(target_os = "macos") {
            "⌘⌥E"
        } else {
            "Alt+E"
        };
        let table_actions = self
            .doc
            .active_table
            .as_ref()
            .filter(|wb| no_approvals && (self.results.markdown_formatted || wb.kind.is_excel()))
            .and_then(|wb| {
                let sheet = wb.active_sheet(self.doc.active_table_sheet)?;
                let copy_tip = if let Some((r, c)) = self.doc.active_table_selected_cell {
                    format!(
                        "Copy cell {}{} (Document is Copy-Only)",
                        excel_col_letter(c),
                        if sheet.has_header { r + 2 } else { r + 1 }
                    )
                } else if let Some(r) = self.doc.active_table_selected_row {
                    format!("Copy row {} as TSV (Document is Copy-Only)", r + 1)
                } else {
                    "Copy full sheet as TSV (Document is Copy-Only)".to_string()
                };
                let selected_col_idx = self
                    .doc
                    .active_table_selected_col
                    .filter(|&c| c < sheet.columns.len())
                    .or_else(|| {
                        sheet
                            .columns
                            .iter()
                            .find(|c| c.col_type.is_numeric())
                            .map(|c| c.index)
                    })
                    .or_else(|| (!sheet.columns.is_empty()).then_some(0));
                let yank_tip = if let Some((r, c)) = self.doc.active_table_selected_cell {
                    format!(
                        "Yank cell {}{} into Prompt ({yank_key} • /yank)",
                        excel_col_letter(c),
                        if sheet.has_header { r + 2 } else { r + 1 }
                    )
                } else if let Some(r) = self.doc.active_table_selected_row {
                    format!("Yank row {} into Prompt as raw values & =formulas ({yank_key} • /yank)", r + 1)
                } else if let Some(ci) = selected_col_idx
                    && let Some(col) = sheet.columns.get(ci)
                {
                    format!("Yank column {} ({}) into Prompt ({yank_key} • /yank)", col.excel_col, col.header)
                } else {
                    format!("Yank selected row/column/cell into Prompt ({yank_key} • /yank)")
                };
                Some((copy_tip, yank_tip, wb.kind.is_writable()))
            });

        let show_structured_yank = self.doc.active_structured.is_some()
            && no_approvals
            && self.results.markdown_formatted;

        let show_md_yank = self.doc.active_table.is_none()
            && self.doc.active_structured.is_none()
            && !is_readonly
            && no_approvals
            && self.results.markdown_formatted
            && self.doc.active_md_section.is_some();

        div()
            .flex()
            .items_center()
            .gap_1()
            .flex_shrink_0()
            .when_some(self.current_focus_workspace_pin(), |row, pin| {
                let is_pinned = self
                    .workspace
                    .pinned_context
                    .iter()
                    .any(|p| p.same_target(&pin));
                let tip = if is_pinned {
                    format!(
                        "Pinned in Context Tray: {} — click to unpin",
                        pin.canonical_address()
                    )
                } else {
                    format!(
                        "Pin `{}` into Context Pin Tray (/pin)",
                        pin.canonical_address()
                    )
                };
                let btn = Button::new(pin_btn_id)
                    .outline()
                    .xsmall()
                    .icon(Icon::new(if is_pinned {
                        IconName::PinOff
                    } else {
                        IconName::Pin
                    }))
                    .tooltip(tip)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_workspace_pin(pin.clone(), cx);
                    }));
                row.child(if is_pinned { btn.primary() } else { btn })
            })
            .when_some(table_actions, |row, (copy_tip, yank_tip, writable)| {
                row.child(
                    Button::new("table-copy-btn")
                        .outline()
                        .xsmall()
                        .icon(Icon::new(IconName::Copy))
                        .tooltip(copy_tip)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.copy_doc_table_selection(false, cx);
                        })),
                )
                .when(writable, |r| {
                    let btn = Button::new("table-pluck-btn")
                        .outline()
                        .xsmall()
                        .icon(Icon::new(IconName::ArrowLeftFromLine))
                        .tooltip(yank_tip)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.start_edit_ws_snippet_in_prompt(None, window, cx);
                        }));
                    r.child(if self.workspace.editing_snippet.is_some() {
                        btn.primary()
                    } else {
                        btn
                    })
                })
            })
            .when(show_structured_yank, |row| {
                let btn = Button::new("structured-pluck-btn")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::ArrowLeftFromLine))
                    .tooltip(format!("Yank highlighted key/value/node into Prompt — validates & splices back ({yank_key} • /yank)"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.start_edit_ws_snippet_in_prompt(None, window, cx);
                    }));
                row.child(if self.workspace.editing_snippet.is_some() {
                    btn.primary()
                } else {
                    btn
                })
            })
            .when(show_md_yank, |row| {
                let btn = Button::new("md-pluck-btn")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::ArrowLeftFromLine))
                    .tooltip(format!("Yank focused Markdown section into Prompt ({yank_key} • /yank)"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.start_edit_ws_snippet_in_prompt(None, window, cx);
                    }));
                row.child(if self.workspace.editing_snippet.is_some() {
                    btn.primary()
                } else {
                    btn
                })
            })
            .when(has_active_ws_doc && !is_readonly, |row| {
                let tip = if self.doc.active_table.is_some() {
                    format!("Yank full table into Prompt Table Editor ({edit_key})")
                } else {
                    format!("Yank document into Prompt editor ({edit_key})")
                };
                let edit_btn = Button::new("ws-doc-edit-btn")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::SquareArrowLeft))
                    .tooltip(tip)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.start_edit_ws_file_in_prompt(None, window, cx);
                    }));
                row.child(
                    if self.workspace.editing_file.is_some()
                        || self.doc.active_table_editor.is_some()
                    {
                        edit_btn.primary()
                    } else {
                        edit_btn
                    },
                )
            })
    }


    pub(crate) fn render_doc_breadcrumb_indicator(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let primary = theme.primary;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let mono_font = theme.mono_font_family.clone();

        let (addr, tip) = self.doc_breadcrumb_address();

        let addr_el = if let Some((file_part, node_part)) = addr.split_once("::") {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .overflow_hidden()
                .font_family(mono_font)
                .text_base()
                .child(
                    div()
                        .flex_shrink(1.0)
                        .min_w(px(36.))
                        .max_w(px(140.))
                        .text_color(muted_fg)
                        .whitespace_nowrap()
                        .truncate()
                        .child(file_part.to_string()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(primary.opacity(0.85))
                        .font_semibold()
                        .child("::"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(48.))
                        .text_color(fg)
                        .font_medium()
                        .whitespace_nowrap()
                        .truncate()
                        .child(node_part.to_string()),
                )
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_w_0()
                .font_family(mono_font)
                .text_base()
                .font_medium()
                .text_color(fg)
                .whitespace_nowrap()
                .truncate()
                .child(addr)
                .into_any_element()
        };

        div()
            .id("jinrai-doc-breadcrumb-trigger")
            .test_support()
            .flex_1()
            .min_w(px(140.))
            .px_1()
            .py_0p5()
            .flex()
            .items_center()
            .gap_1p5()
            .overflow_hidden()
            .cursor_pointer()
            .rounded_sm()
            .hover(|s| s.bg(theme.list_hover.opacity(0.45)))
            .tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
            })
            .on_click(cx.listener(|this, _, window, cx| {
                if this.workspace.active_doc.is_none()
                    && this.doc.title.as_ref() == "No document open"
                {
                    this.toggle_workspace_panel(cx);
                } else {
                    this.insert_focused_dataspace_path(true, window, cx);
                }
            }))
            .child(
                div()
                    .id("jinrai-doc-breadcrumb-icon")
                    .test_support()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .child(Icon::new(IconName::Waypoints).xsmall().text_color(primary)),
            )
            .child(addr_el)
    }


    /// Sessions sidebar matching ollama-gui: session list on top, 2x3 icon toolbar anchored at the BOTTOM
    pub(crate) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let active_id = self.active_session_id.clone();

        let sort_name_btn = {
            let icon = if self.session_sort_by == SessionSortBy::Name && !self.session_sort_asc {
                IconName::ArrowUpZA
            } else {
                IconName::ArrowDownAZ
            };
            let tip = if self.session_sort_by == SessionSortBy::Name {
                if self.session_sort_asc {
                    "Sorted by Name (A→Z) — click for Z→A"
                } else {
                    "Sorted by Name (Z→A) — click for A→Z"
                }
            } else {
                "Sort sessions by Name (A→Z)"
            };
            let btn = Button::new("session-sort-name-btn")
                .xsmall()
                .icon(Icon::new(icon))
                .tooltip(tip)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_session_sort(SessionSortBy::Name, cx);
                }));
            if self.session_sort_by == SessionSortBy::Name {
                btn.primary()
            } else {
                btn.ghost()
            }
        };

        let sort_recent_btn = {
            let icon = if self.session_sort_by == SessionSortBy::Recent && self.session_sort_asc {
                IconName::ClockArrowUp
            } else {
                IconName::ClockArrowDown
            };
            let tip = if self.session_sort_by == SessionSortBy::Recent {
                if self.session_sort_asc {
                    "Sorted by Last Accessed (oldest first) — click for newest first"
                } else {
                    "Sorted by Last Accessed (newest first) — click for oldest first"
                }
            } else {
                "Sort sessions by Last Accessed (newest first)"
            };
            let btn = Button::new("session-sort-recent-btn")
                .xsmall()
                .icon(Icon::new(icon))
                .tooltip(tip)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_session_sort(SessionSortBy::Recent, cx);
                }));
            if self.session_sort_by == SessionSortBy::Recent {
                btn.primary()
            } else {
                btn.ghost()
            }
        };

        let mut list = div().flex().flex_col().gap_1().p_2().flex_1().min_h_0();
        for sess in &self.sessions {
            let sid = sess.id.clone();
            let is_active = sid == active_id;
            if is_active && self.renaming_session {
                list = list.child(
                    div()
                        .id("inline-rename-row")
                        .test_support()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div().flex_1().min_w_0().child(
                                Input::new(&self.rename_input)
                                    .id("rename-session-input")
                                    .aria_label("Rename session")
                                    .text_base(),
                            ),
                        )
                        .child(
                            Button::new("rename-confirm")
                                .primary()
                                .xsmall()
                                .icon(Icon::new(IconName::Check))
                                .tooltip("Save session name (Enter)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.commit_rename_session(window, cx);
                                })),
                        )
                        .child(
                            Button::new("rename-cancel")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::X))
                                .tooltip("Cancel rename (Esc)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.renaming_session = false;
                                    this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                                    cx.notify();
                                })),
                        ),
                );
            } else {
                let btn = Button::new(SharedString::from(format!("sess-{sid}")))
                    .large().h(px(28.)).px_2()
                    .label(sess.name.clone())
                    .w_full()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_session(sid.clone(), window, cx);
                    }));
                let btn = if is_active {
                    btn.primary()
                } else {
                    btn.ghost()
                };
                list = list.child(btn);
            }
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.border)
            .child(
                div()
                    .h(px(36.))
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.muted_foreground)
                            .child("SESSIONS"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(sort_name_btn)
                            .child(sort_recent_btn),
                    ),
            )
            .child(list)
            .child(
                div()
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div().flex_1().child(
                                    Button::new("move-session-up")
                                        .outline()
                                        .xsmall()
                                        .w_full()
                                        .icon(Icon::new(IconName::ArrowUp))
                                        .tooltip("Move active session up (Alt+Shift+↑)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.move_active_session(-1, cx);
                                        })),
                                ),
                            )
                            .child(
                                div().flex_1().child(
                                    Button::new("move-session-down")
                                        .outline()
                                        .xsmall()
                                        .w_full()
                                        .icon(Icon::new(IconName::ArrowDown))
                                        .tooltip("Move active session down (Alt+Shift+↓)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.move_active_session(1, cx);
                                        })),
                                ),
                            )
                            .child(
                                div().flex_1().child(
                                    Button::new("rename-session")
                                        .outline()
                                        .xsmall()
                                        .w_full()
                                        .icon(Icon::new(IconName::Pencil))
                                        .tooltip("Rename active session inline (F2)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.start_rename_session(window, cx);
                                        })),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div().flex_1().child(
                                    Button::new("new-session")
                                        .outline()
                                        .xsmall()
                                        .w_full()
                                        .icon(Icon::new(IconName::Plus))
                                        .tooltip("Create new session (Ctrl+Shift+N)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.create_new_session(window, cx);
                                        })),
                                ),
                            )
                            .child(
                                div().flex_1().child(
                                    Button::new("dup-session")
                                        .outline()
                                        .xsmall()
                                        .w_full()
                                        .icon(Icon::new(IconName::Copy))
                                        .tooltip("Duplicate active session (Ctrl+Shift+D)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.duplicate_active_session(window, cx);
                                        })),
                                ),
                            )
                            .child(
                                div().flex_1().child(
                                    Button::new("del-session")
                                        .danger()
                                        .xsmall()
                                        .w_full()
                                        .icon(Icon::new(IconName::Flame))
                                        .tooltip("Permanently delete active session (Ctrl+Shift+Backspace)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.request_delete_active_session(cx);
                                        })),
                                ),
                            ),
                    ),
            )
    }

}
