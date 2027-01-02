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
        let tip_str: SharedString = sc_hint(tooltip).into();
        let tip_for_lbl = tip_str.clone();

        let kbd_focused = match id {
            "sw-md" => self.is_kbd_focused(KbdFocusTarget::ToggleMarkdownBtn),
            "sw-brief" => self.is_kbd_focused(KbdFocusTarget::ToggleBriefBtn),
            "sw-img" => self.is_kbd_focused(KbdFocusTarget::ToggleImagesBtn),
            "sw-thinking" => self.is_kbd_focused(KbdFocusTarget::ToggleThinkingBtn),
            "sw-comfy" => self.is_kbd_focused(KbdFocusTarget::ToggleDiffusionBtn),
            "sw-online" => self.is_kbd_focused(KbdFocusTarget::ToggleSearchBtn),
            _ => false,
        };
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .rounded_sm()
            .when(kbd_focused, |d| {
                d.px_1()
                    .border_2()
                    .border_color(theme.primary)
                    .bg(theme.primary.opacity(0.12))
            })
            .child(
                Switch::new(id)
                    .xsmall()
                    .checked(checked)
                    .disabled(disabled)
                    .tooltip(compact_tooltip(&tip_str))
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
                        build_tooltip(&tip_for_lbl, window, cx)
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
    /// Tight borderless desktop toolbar item (`h(24px)`, `16px` crisp icon + label, crisp active bottom bar).
    #[inline(never)]
    fn render_ghost_toolbar_item(
        id: &'static str,
        icon: IconName,
        label: impl Into<SharedString>,
        active: bool,
        tooltip_text: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        theme: &Theme,
    ) -> AnyElement {
        let tip: SharedString = tooltip_text.into();
        let lbl: SharedString = label.into();
        let fg = if active {
            theme.primary
        } else {
            theme.foreground.opacity(0.88)
        };
        let bg_idle = if active {
            theme.primary.opacity(0.14)
        } else {
            gpui_kit::transparent_black()
        };
        let bg_hover = if active {
            theme.primary.opacity(0.28)
        } else {
            theme.list_hover
        };
        let fg_hover = if active {
            theme.primary
        } else {
            theme.foreground
        };
        div()
            .id(id)
            .test_support()
            .relative()
            .flex_shrink_0()
            .min_h(px(24.))
            .py(px(1.))
            .px_1p5()
            .rounded(px(2.))
            .bg(bg_idle)
            .hover(move |s| s.bg(bg_hover).text_color(fg_hover))
            .cursor_pointer()
            .flex()
            .items_center()
            .gap_1()
            .tooltip(move |window, cx| build_tooltip(tip.as_ref(), window, cx))
            .on_click(on_click)
            .when(active, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(4.))
                        .right(px(4.))
                        .bottom_0()
                        .h(px(2.))
                        .rounded_full()
                        .bg(theme.primary),
                )
            })
            .child(Icon::new(icon).size(px(15.)).text_color(fg))
            .child(
                div()
                    .text_base()
                    .when(active, |d| d.font_semibold())
                    .text_color(fg)
                    .child(lbl),
            )
            .into_any_element()
    }

    pub(crate) fn render_top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let global_on = self.config.providers.global_online;
        let online_amber: Hsla = rgb(0xf59e0b).into();

        div()
            .id("jinrai-top-bar")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .min_h(px(32.))
            .px_1p5()
            .py_0p5()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x_1p5()
            .gap_y_0p5()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_0p5()
                    .child({
                        let sidebar_el = Self::render_ghost_icon_control(
                            "toggle-sidebar",
                            IconName::PanelLeft,
                            self.layout.sidebar_open,
                            false,
                            sc_hint(control_tooltip("toggle-sidebar")),
                            cx.listener(|this, _, _, cx| {
                                this.toggle_sidebar(cx);
                            }),
                            &theme,
                        );
                        self.wrap_kbd_focus(KbdFocusTarget::ToggleSidebarBtn, sidebar_el, cx)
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
                        let tl_el = Self::render_ghost_icon_control(
                            "toggle-timeline",
                            IconName::PanelBottom,
                            self.layout.timeline_open || q_cnt > 0,
                            false,
                            tl_tip,
                            cx.listener(|this, _, window, cx| {
                                this.toggle_timeline(Some(window), cx);
                            }),
                            &theme,
                        );
                        self.wrap_kbd_focus(KbdFocusTarget::ToggleTimelineBtn, tl_el, cx)
                    })
                    .child({
                        let global_tip = if global_on {
                            "Global Online ON — external providers unlocked\nToggle OFF for Local-Only (independent of Search)"
                        } else {
                            "Global Online OFF — Local / LAN / Tailscale only\nToggle ON to unlock external providers"
                        };
                        let online_kbd = self.is_kbd_focused(KbdFocusTarget::ToggleOnlineBtn);
                        div()
                            .id("global-online-wrap")
                            .test_support()
                            .px_2()
                            .py_0p5()
                            .rounded_md()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .when(online_kbd, |el| {
                                el.border_2()
                                    .border_color(theme.primary)
                                    .bg(theme.primary.opacity(0.14))
                            })
                            .when(!online_kbd, |el| {
                                el.border_1()
                                    .when(global_on, |el| {
                                        el.bg(online_amber.opacity(0.20))
                                            .border_color(online_amber)
                                    })
                                    .when(!global_on, |el| {
                                        el.border_color(gpui_kit::transparent_black())
                                    })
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
                                        build_tooltip(global_tip, window, cx)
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
                    .child(Self::render_ghost_toolbar_item(
                        "providers-btn",
                        IconName::PlugZap,
                        "Providers",
                        self.comfy.modal_open,
                        sc_hint(control_tooltip("providers-btn")),
                        cx.listener(|this, _, window, cx| {
                            if this.comfy.modal_open {
                                this.save_comfy_settings(true, cx);
                            } else {
                                this.open_providers_modal(
                                    ProvidersModalTab::Llm,
                                    Some(window),
                                    cx,
                                );
                            }
                        }),
                        &theme,
                    ))
                    .child({
                        let auto_count = auto_feature_skills(
                            self.llm.online_enabled,
                            self.comfy.diffusion_enabled,
                            self.workspace.dir.is_some(),
                        )
                        .len();
                        let total_skills = auto_count + self.overlays.manual_skills.len();
                        let skills_lbl = if total_skills > 0 {
                            format!("Skills ({total_skills})")
                        } else {
                            "Skills".to_string()
                        };
                        Self::render_ghost_toolbar_item(
                            "skills-btn",
                            IconName::Puzzle,
                            skills_lbl,
                            self.overlays.skills_modal_open,
                            sc_hint(control_tooltip("skills-btn")),
                            cx.listener(|this, _, window, cx| {
                                this.toggle_skills_modal_in_window(Some(window), cx);
                            }),
                            &theme,
                        )
                    })
                    .child(Self::render_ghost_toolbar_item(
                        "workspace-btn",
                        IconName::Folder,
                        "Workspace",
                        self.workspace.panel_open,
                        sc_hint(control_tooltip("workspace-btn")),
                        cx.listener(|this, _, window, cx| {
                            this.toggle_workspace_panel(Some(window), cx);
                        }),
                        &theme,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_0p5()
                    .child(Self::render_ghost_toolbar_item(
                        "font-modal-btn",
                        IconName::ALargeSmall,
                        "Font",
                        self.overlays.font_modal_open,
                        sc_hint(control_tooltip("font-modal-btn")),
                        cx.listener(|this, _, window, cx| {
                            this.toggle_font_modal(Some(window), cx);
                        }),
                        &theme,
                    ))
                    .child(Self::render_ghost_toolbar_item(
                        "toggle-theme",
                        if self.layout.dark_mode {
                            IconName::Sun
                        } else {
                            IconName::Moon
                        },
                        if self.layout.dark_mode { "Light" } else { "Dark" },
                        false,
                        sc_hint("Toggle Dark / Light theme (Ctrl+Shift+L)"),
                        cx.listener(|this, _, window, cx| {
                            this.toggle_theme_mode(window, cx);
                        }),
                        &theme,
                    ))
                    .child(div().w(px(1.)).h(px(16.)).bg(theme.border).mx_0p5())
                    .child(self.render_workspace_mode_switcher(false, cx))
                    .child({
                        let doc_active = if self.layout.kobo_mode {
                            self.kobo.inspector_open
                        } else {
                            self.layout.doc_col_open
                        };
                        let doc_el = Self::render_ghost_icon_control(
                            "toggle-doc",
                            IconName::PanelRight,
                            doc_active,
                            false,
                            sc_hint(if self.layout.kobo_mode {
                                "Toggle Kōbō Inspector & Prompt Dock (Alt+D)"
                            } else {
                                control_tooltip("toggle-doc")
                            }),
                            cx.listener(|this, _, _, cx| {
                                if this.layout.kobo_mode {
                                    this.kobo.inspector_open = !this.kobo.inspector_open;
                                    cx.notify();
                                } else {
                                    this.toggle_doc_column(cx);
                                }
                            }),
                            &theme,
                        );
                        let collage_el = Self::render_ghost_icon_control(
                            "toggle-collage-btn",
                            IconName::Images,
                            self.layout.collage_mode,
                            false,
                            sc_hint(control_tooltip("toggle-collage-btn")),
                            cx.listener(|this, _, _, cx| {
                                this.toggle_collage_layout(cx);
                            }),
                            &theme,
                        );
                        div()
                            .flex()
                            .items_center()
                            .gap_0p5()
                            .child(doc_el)
                            .when(!self.layout.kobo_mode, |row| row.child(collage_el))
                    })
                    .child(div().w(px(1.)).h(px(16.)).bg(theme.border).mx_0p5())
                    .child(
                        div()
                            .id("brand-shortcuts")
                            .test_support()
                            .px_1p5()
                            .py_0p5()
                            .rounded(px(2.))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.list_hover))
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .tooltip(|window, cx| {
                                build_tooltip(
                                    format!("About jinr.ai • {}", env!("JINRAI_BUILD_VERSION")),
                                    window,
                                    cx,
                                )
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


    /// Unified persistent 3-way Workspace Mode Switcher (`Chat | Shosai | Kōbō`) rendered as a
    /// seamless borderless segmented trough (zero nested button borders!).
    pub(crate) fn render_workspace_mode_switcher(
        &self,
        in_shosai_header: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mode = self.current_workspace_layout_mode();
        let chat_id = if in_shosai_header {
            "zen-exit-btn"
        } else {
            "top-bar-chat-btn"
        };
        let shosai_id = if in_shosai_header {
            "zen-mode-shosai-btn"
        } else {
            "ws-doc-zen-btn"
        };
        let kobo_id = if in_shosai_header {
            "zen-mode-kobo-btn"
        } else {
            "top-bar-kobo-btn"
        };

        div()
            .id(if in_shosai_header {
                "shosai-workspace-mode-switcher"
            } else {
                "workspace-mode-switcher"
            })
            .test_support()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(1.))
            .p(px(1.))
            .rounded(px(2.))
            .bg(theme.secondary.opacity(0.5))
            .child(Self::render_ghost_icon_control(
                chat_id,
                IconName::MessageSquareText,
                mode == WorkspaceLayoutMode::Chat,
                false,
                sc_hint("Chat Mode — Main conversation & workspace"),
                cx.listener(|this, _, window, cx| {
                    this.switch_workspace_mode(WorkspaceLayoutMode::Chat, window, cx);
                }),
                &theme,
            ))
            .child(Self::render_ghost_icon_control(
                shosai_id,
                IconName::Leaf,
                mode == WorkspaceLayoutMode::Shosai,
                false,
                sc_hint("Shosai (書斎) Writing Mode (Ctrl+Alt+Z / F11)"),
                cx.listener(|this, _, window, cx| {
                    if this.layout.zen_mode {
                        this.switch_workspace_mode(WorkspaceLayoutMode::Chat, window, cx);
                    } else {
                        this.switch_workspace_mode(WorkspaceLayoutMode::Shosai, window, cx);
                    }
                }),
                &theme,
            ))
            .child(Self::render_ghost_icon_control(
                kobo_id,
                IconName::PencilSparkles,
                mode == WorkspaceLayoutMode::Kobo,
                false,
                sc_hint(
                    "Kōbō (工房) Media Mode — Local Finish, Mask, Outpaint, Crop, Cutout, Edit (Ctrl+Alt+K)",
                ),
                cx.listener(|this, _, window, cx| {
                    if this.layout.kobo_mode {
                        this.switch_workspace_mode(WorkspaceLayoutMode::Chat, window, cx);
                    } else {
                        this.switch_workspace_mode(WorkspaceLayoutMode::Kobo, window, cx);
                    }
                }),
                &theme,
            ))
    }

    /// Computes a font-size-aware pixel width for a `PickerKind` trigger so the full active label
    /// (e.g. `"qwen-pose-quality"`, `"16:9 ✦"`, `"1.0 MP ✦"`) has breathing room and never
    /// clips to `...` even with wider monospace UI fonts or larger font sizes.
    pub(crate) fn picker_trigger_width(&self, kind: PickerKind, min_px: f32, max_px: f32) -> f32 {
        let font_px = self.config.ui.font_size.clamp(10.0, 28.0);
        let scale = (font_px / 14.0).max(1.0);
        let label = self.picker_display_label(kind);
        let chars = label.chars().count().max(4) as f32;
        let content_w = (chars * font_px * 0.68) + (48.0 * scale);
        content_w.clamp(min_px * scale, max_px * scale)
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
        let is_open = self.overlays.active_picker == Some(kind)
            && self
                .overlays
                .active_picker_trigger_id
                .is_none_or(|tid| tid == trigger_id);
        let is_kbd = self.is_kbd_focused(KbdFocusTarget::BarPicker(kind))
            || (kind == PickerKind::ExportDoc
                && self.is_kbd_focused(KbdFocusTarget::DocExportBtn))
            || (kind == PickerKind::UiFont
                && self.is_kbd_focused(KbdFocusTarget::FontsUiPicker))
            || (kind == PickerKind::MonoFont
                && self.is_kbd_focused(KbdFocusTarget::FontsMonoPicker))
            || (kind == PickerKind::DocFont
                && self.is_kbd_focused(KbdFocusTarget::FontsDocPicker))
            || (matches!(
                kind,
                PickerKind::ProviderEditProfile | PickerKind::ComfyEditProfile
            ) && self.is_kbd_focused(KbdFocusTarget::ProvidersProfilePicker))
            || (matches!(
                kind,
                PickerKind::ProviderAddPreset | PickerKind::ComfyAddPreset
            ) && self.is_kbd_focused(KbdFocusTarget::ProvidersAddPreset))
            || (matches!(
                kind,
                PickerKind::ProviderProtocol | PickerKind::ComfyAuthMode
            ) && self.is_kbd_focused(KbdFocusTarget::ProvidersProtoOrAuth))
            || (matches!(
                kind,
                PickerKind::ProviderTimeout | PickerKind::ComfyTimeout
            ) && self.is_kbd_focused(KbdFocusTarget::ProvidersTimeout));
        let bounds_cell = self
            .overlays.picker_trigger_bounds
            .get(&kind)
            .cloned()
            .unwrap_or_else(|| Rc::new(Cell::new(Bounds::default())));
        let local_bounds = Rc::new(Cell::new(Bounds::default()));
        let local_bounds_prepaint = local_bounds.clone();
        let is_secondary_strip_trigger =
            trigger_id.starts_with("edit-image-") || trigger_id.starts_with("pose-image-");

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
        let is_active_override = match kind {
            PickerKind::PromptEditWorkflow => self.comfy.edit_override_workflow.is_some(),
            PickerKind::PromptEditRes => self.comfy.edit_override_res.is_some(),
            PickerKind::PromptPoseWorkflow => self.comfy.pose_override_workflow.is_some(),
            PickerKind::PromptPoseAspect => self.comfy.pose_override_ar.is_some(),
            _ => false,
        };
        let online_amber: Hsla = rgb(0xf59e0b).into();

        let tip: SharedString = SharedString::from(sc_hint(&if is_locked_offline {
            format!(
                "{} — Online-only (toggle Global Online ON at top-left to use)",
                kind.tooltip()
            )
        } else if is_online_trigger {
            format!("{} — Online-only cloud model / server", kind.tooltip())
        } else {
            kind.tooltip().to_string()
        }));
        div()
            .id(trigger_id)
            .test_support()
            .w_full()
            .when(is_secondary_strip_trigger, |d| {
                d.py_0p5()
                    .px_1p5()
                    .rounded_sm()
                    .bg(if is_kbd || is_active_override {
                        theme.primary.opacity(0.08)
                    } else {
                        gpui_kit::gpui::transparent_black()
                    })
                    .border_1()
                    .border_color(if is_open || is_active_override || is_kbd {
                        theme.primary.opacity(0.65)
                    } else {
                        theme.border.opacity(0.55)
                    })
            })
            .when(!is_secondary_strip_trigger, |d| {
                d.h(if small { px(28.) } else { px(28.) })
                    .px_2()
                    .rounded_md()
                    .bg(if is_kbd || is_active_override {
                        theme.primary.opacity(0.10)
                    } else {
                        theme.background
                    })
                    .when(is_kbd, |d2| d2.border_2().border_color(theme.primary))
                    .when(!is_kbd, |d2| {
                        d2.border_1().border_color(if is_open || is_active_override {
                            theme.primary
                        } else {
                            theme.input
                        })
                    })
            })
            .hover(|s| s.border_color(theme.primary))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_between()
            .gap_1p5()
            .tooltip(move |window, cx| {
                build_tooltip(tip.as_ref(), window, cx)
            })
            .on_prepaint(move |bounds, _window, _cx| {
                local_bounds_prepaint.set(bounds);
                if !is_secondary_strip_trigger {
                    bounds_cell.set(bounds);
                }
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.toggle_picker_anchored(kind, trigger_id, local_bounds.get(), window, cx);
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
                        SharedString::from(sc_hint(placeholder))
                    } else {
                        label
                    }),
            )
            .when(!is_secondary_strip_trigger, |el| {
                el.child(
                    Icon::new(IconName::ChevronDown)
                        .xsmall()
                        .text_color(if is_open {
                            theme.primary
                        } else {
                            theme.muted_foreground
                        }),
                )
            })
    }


    /// Model bar matching ollama-gui 1:1:
    /// Left: icon-only microchip Preload (Alt+P) + expanding Model dropdown (Alt+M)
    /// Right: [Database] Ctx dropdown, [Thermometer] Temp dropdown, [Repeat] Rep dropdown, [RefreshCw]
    /// Calm, exact-34px Kōbō context bar for purely local tools (`Inspect`, `Crop`,
    /// `Tone & Color`, `Detail & Optics`, `Geometry`, `Retouch`). Keeps the exact height of
    /// `jinrai-comfy-bar` / `jinrai-llm-bar` (zero vertical layout shift when switching tools!)
    /// without displaying irrelevant ComfyUI Inpaint workflow controls.
    #[inline(never)]
    fn render_kobo_local_context_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tool = self.kobo.tool;
        let (tool_icon, tool_label) = match tool {
            KoboTool::Pan => (IconName::Hand, "Local · Inspect"),
            KoboTool::Crop => (IconName::Crop, "Local · Crop"),
            KoboTool::ToneColor => (IconName::Palette, "Local · Tone & Color"),
            KoboTool::DetailOptics => (IconName::Aperture, "Local · Detail & Optics"),
            KoboTool::Geometry => (IconName::Rotate3d, "Local · Transform"),
            KoboTool::CloneStamp => (IconName::Stamp, "Local · Clone Stamp"),
            KoboTool::DodgeBurn => (IconName::Sun, "Local · Dodge / Burn"),
            KoboTool::SoftenSharpen => (IconName::Feather, "Local · Sharpen / Soften"),
            _ => (IconName::SlidersHorizontal, "Local"),
        };

        let img_summary = if let Some((nw, nh)) = self.kobo.natural_size.filter(|(w, h)| *w > 0 && *h > 0) {
            fn gcd_u32(mut a: u32, mut b: u32) -> u32 {
                while b != 0 {
                    let t = a % b;
                    a = b;
                    b = t;
                }
                a.max(1)
            }
            let g = gcd_u32(nw, nh);
            let (aw, ah) = (nw / g, nh / g);
            let ar_str = if aw <= 32 && ah <= 32 {
                format!("{aw}:{ah}")
            } else {
                format!("{:.2}:1", nw as f32 / nh as f32)
            };
            let alpha_tag = if self.kobo.has_alpha { " · Alpha" } else { "" };
            format!("{} · {nw}×{nh} ({ar_str}){alpha_tag}", self.kobo.filename)
        } else if !self.kobo.filename.is_empty() {
            self.kobo.filename.clone()
        } else {
            "No image loaded".to_string()
        };

        let warm_wf = self.comfy.warm_workflow_stem.clone();
        let warm_flushing = self.comfy.vram_flushing;

        div()
            .id("kobo-local-context-bar")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .h(px(34.))
            .px_1p5()
            .bg(theme.background)
            .border_b_1()
            .border_color(theme.border)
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
                    .gap_2()
                    .child(
                        div()
                            .id("kobo-local-bar-badge")
                            .test_support()
                            .flex_shrink_0()
                            .h(px(26.))
                            .px_2()
                            .rounded(px(3.))
                            .bg(theme.primary.opacity(0.12))
                            .border_1()
                            .border_color(theme.primary.opacity(0.35))
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.primary)
                            .child(Icon::new(tool_icon).size(px(14.)).text_color(theme.primary))
                            .child(tool_label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .child(img_summary),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .when(tool == KoboTool::ToneColor, |row| {
                        row.child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Auto-Grade"),
                        )
                        .child(
                            div()
                                .id("kobo-local-vision-model-wrap")
                                .w(px(220.))
                                .child(self.render_picker_trigger(
                                    PickerKind::Model,
                                    "kobo-local-vision-model-select",
                                    "Vision Model…",
                                    false,
                                    cx,
                                )),
                        )
                    })
                    .when(warm_wf.is_some() || warm_flushing, |row| {
                        let lbl = if warm_flushing {
                            "Unloading…".to_string()
                        } else {
                            format!("Loaded: {}", warm_wf.as_deref().unwrap_or("Workflow"))
                        };
                        row.child(
                            div()
                                .id("kobo-vram-warm-btn")
                                .test_support()
                                .flex_shrink_0()
                                .px_2()
                                .py(px(2.))
                                .rounded_md()
                                .border_1()
                                .border_color(theme.warning.opacity(0.65))
                                .bg(theme.warning.opacity(0.12))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap_1()
                                .text_base()
                                .text_color(theme.warning)
                                .tooltip(|window, cx| {
                                    build_tooltip(
                                        "Workflow kept loaded — consecutive renders skip reloads.\nClick to unload right now.",
                                        window,
                                        cx,
                                    )
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.kobo_flush_warm_vram_if_needed("manual flush", cx);
                                }))
                                .child(Icon::new(IconName::Flame).xsmall())
                                .child(lbl),
                        )
                    }),
            )
            .into_any_element()
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn render_kobo_intent_model_bar(
        &self,
        bar_mode: ModelBarMode,
        unified_mode_btn: AnyElement,
        comfy_srv_tip: String,
        wf_picker_kind: PickerKind,
        wf_placeholder: &'static str,
        wf_tip: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let is_create_bar = matches!(bar_mode, ModelBarMode::Comfy | ModelBarMode::ComfyPose);
        let is_edit_bar = bar_mode == ModelBarMode::ComfyEdit;
        let is_inpaint_bar = bar_mode == ModelBarMode::ComfyInpaint;
        let is_erase_tool = self.kobo.tool == KoboTool::Erase;
        let is_cutout_bar = bar_mode == ModelBarMode::ComfyCutout;
        let is_upscale_bar = bar_mode == ModelBarMode::ComfyUpscale;
        let active_bar_wf = self.active_bar_workflow_summary();
        let is_promptless_erase = is_erase_tool
            && active_bar_wf
                .as_ref()
                .is_some_and(|w| w.info.is_promptless_inpaint());
        let is_masked_qwen = self.kobo.tool == KoboTool::Mask
            && active_bar_wf
                .as_ref()
                .is_some_and(|w| w.info.qwen_edit_encoder_id.is_some());

        let denoise_eff = self.config.comfyui.denoise;
        let wf_default_denoise = if self.kobo.tool == KoboTool::Mask && is_masked_qwen {
            Some(1.0)
        } else if self.kobo.tool == KoboTool::Mask {
            Some(0.88)
        } else {
            active_bar_wf
                .as_ref()
                .and_then(|w| w.info.defaults.denoise)
                .map(|v| v as f32)
        };
        let denoise_val = denoise_eff.or(wf_default_denoise).unwrap_or(0.74);
        let denoise_label = if denoise_eff.is_some() {
            format!("{denoise_val:.2}")
        } else {
            format!("{denoise_val:.2} {AUTO_SYMBOL}")
        };
        let seed_locked = self.kobo.seed_locked;
        let locked_seed_val = self.kobo.locked_seed;
        let seed_tip = if seed_locked {
            match locked_seed_val {
                Some(s) => format!("Seed locked: {s} — click to unlock random seeds"),
                None => "Seed lock armed — will lock onto next rendered seed".to_string(),
            }
        } else {
            "Seed unlocked (random each render) — click to lock current seed".to_string()
        };
        let warm_wf = self.comfy.warm_workflow_stem.clone();
        let warm_flushing = self.comfy.vram_flushing;
        let sliders_open = self.kobo.sliders_popover_open;
        let sliders_bounds = self.kobo.sliders_trigger_bounds.clone();
        let has_adv_overrides = self.config.comfyui.steps.is_some()
            || self.config.comfyui.cfg.is_some()
            || self.config.comfyui.sampler_name.is_some()
            || self.config.comfyui.scheduler.is_some();

        let (eff_neg, neg_src) = self.effective_negative_prompt_display();
        let neg_supported = self.active_bar_workflow_summary().is_none()
            || self.active_workflow_supports_negative();
        let has_neg_override = self.config.comfyui.negative_prompt.is_some()
            || self.comfy.active_negative.is_some();
        let neg_tip = if !neg_supported {
            "Negative prompt (Alt+Shift+N)\nWorkflow has no negative input — click to inspect"
                .to_string()
        } else if let Some(ref neg) = eff_neg {
            format!(
                "Negative prompt ({neg_src} • Alt+Shift+N)\n{}",
                wrap_tooltip_text(neg, TOOLTIP_MAX_COLS, 3)
            )
        } else {
            "Negative prompt (Default ✦ • Alt+Shift+N)\nClick to set workflow or session override"
                .to_string()
        };

        div()
            .id("jinrai-comfy-bar")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .h(px(34.))
            .px_1p5()
            .flex()
            .items_center()
            .justify_between()
            .gap_1()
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
                    .gap_x_1p5()
                    .gap_y_0p5()
                    .child(unified_mode_btn)
                    .child(
                        div()
                            .id("comfy-bar-select-wrap")
                            .test_support()
                            .flex_1()
                            .min_w(px(110.))
                            .max_w(px(220.))
                            .tooltip(move |window, cx| build_tooltip(&comfy_srv_tip, window, cx))
                            .child(self.render_picker_trigger(
                                PickerKind::ComfyBar,
                                "comfy-bar-select",
                                "ComfyUI…",
                                false,
                                cx,
                            )),
                    )
                    .child(Self::render_ghost_icon_control(
                        "comfy-bar-reload-btn",
                        IconName::RefreshCw,
                        false,
                        false,
                        compact_tooltip(format!(
                            "Reload ComfyUI workflows from\n{}",
                            display_config_subpath("comfy-workflows")
                        )),
                        cx.listener(|this, _, _, cx| {
                            this.reload_comfy_workflows(cx);
                        }),
                        &theme,
                    ))
                    .child({
                        div()
                            .id("comfy-bar-wf-wrap")
                            .flex_1()
                            .min_w(px(140.))
                            .max_w(px(380.))
                            .tooltip(move |window, cx| build_tooltip(&wf_tip, window, cx))
                            .child(self.render_picker_trigger(
                                wf_picker_kind,
                                "comfy-wf-select",
                                wf_placeholder,
                                false,
                                cx,
                            ))
                    })
                    .when((is_inpaint_bar && !is_erase_tool) || is_edit_bar, |bar| {
                        let pct = ((denoise_val - 0.15) / 0.85).clamp(0.0, 1.0);
                        let is_override = denoise_eff.is_some();
                        let bar_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
                        let bb_pre = bar_bounds.clone();
                        let bb_down = bar_bounds.clone();
                        bar.child(
                            div()
                                .id("kobo-intent-strength-wrap")
                                .test_support()
                                .flex_shrink_0()
                                .w(px(144.))
                                .child(
                                    div()
                                        .id("kobo-strength-control")
                                        .test_support()
                                        .relative()
                                        .w_full()
                                        .min_h(px(26.))
                                        .py(px(1.))
                                        .rounded(px(2.))
                                        .bg(theme.secondary.opacity(0.75))
                                        .hover(|s| s.bg(theme.list_hover))
                                        .overflow_hidden()
                                        .cursor_ew_resize()
                                        .on_prepaint(move |b, _, _| bb_pre.set(b))
                                        .on_scroll(cx.listener(
                                            |this, ev: &ScrollEvent, window, cx| {
                                                if let Some(dir) = kobo_wheel_step_dir(ev, window) {
                                                    let step =
                                                        if ev.modifiers.shift { 0.01 } else { 0.05 };
                                                    let cur = this
                                                        .config
                                                        .comfyui
                                                        .denoise
                                                        .or_else(|| {
                                                            let active = this.active_bar_workflow_summary();
                                                            if this.kobo.tool == KoboTool::Mask {
                                                                if active
                                                                    .as_ref()
                                                                    .is_some_and(|w| {
                                                                        w.info
                                                                            .qwen_edit_encoder_id
                                                                            .is_some()
                                                                    })
                                                                {
                                                                    Some(1.0)
                                                                } else {
                                                                    Some(0.88)
                                                                }
                                                            } else {
                                                                active
                                                                    .and_then(|w| {
                                                                        w.info.defaults.denoise
                                                                    })
                                                                    .map(|v| v as f32)
                                                            }
                                                        })
                                                        .unwrap_or(0.74);
                                                    let next =
                                                        ((cur + dir * step) * 100.0).round() / 100.0;
                                                    this.config.comfyui.denoise =
                                                        Some(next.clamp(0.15, 1.0));
                                                    this.persist_active_comfy_workflow_profile();
                                                    cx.notify();
                                                }
                                                cx.stop_propagation();
                                            },
                                        ))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                                this.kobo.focus_handle.focus(window, cx);
                                                if ev.click_count >= 2 {
                                                    this.kobo.active_slider_drag = None;
                                                    this.config.comfyui.denoise = None;
                                                    this.persist_active_comfy_workflow_profile();
                                                    cx.notify();
                                                    cx.stop_propagation();
                                                    return;
                                                }
                                                let b = bb_down.get();
                                                let bw: f32 = b.size.width.into();
                                                if bw > 4.0 {
                                                    let lx: f32 = (ev.position.x - b.origin.x).into();
                                                    let t = (lx / bw).clamp(0.0, 1.0);
                                                    let raw = 0.15 + t * 0.85;
                                                    let snapped =
                                                        ((raw / 0.05).round() * 0.05).clamp(0.15, 1.0);
                                                    this.kobo.active_slider_drag =
                                                        Some(KoboSliderDragState {
                                                            bounds: b,
                                                            min: 0.15,
                                                            max: 1.0,
                                                            step: 0.05,
                                                            kind: KoboSliderDragKind::DenoiseStrength,
                                                        });
                                                    this.kobo_apply_slider_value(
                                                        &KoboSliderDragKind::DenoiseStrength,
                                                        snapped,
                                                        cx,
                                                    );
                                                }
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .child(
                                            div()
                                                .absolute()
                                                .top_0()
                                                .bottom_0()
                                                .left_0()
                                                .w(relative(pct))
                                                .bg(if is_override {
                                                    theme.primary.opacity(0.24)
                                                } else {
                                                    theme.foreground.opacity(0.08)
                                                }),
                                        )
                                        .child(
                                            div()
                                                .absolute()
                                                .top(px(2.))
                                                .bottom(px(2.))
                                                .left(relative(pct))
                                                .ml(px(-1.))
                                                .w(px(2.))
                                                .rounded_full()
                                                .bg(if is_override {
                                                    theme.primary
                                                } else {
                                                    theme.muted_foreground.opacity(0.5)
                                                }),
                                        )
                                        .child(
                                            div()
                                                .relative()
                                                .size_full()
                                                .px_2()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .text_base()
                                                        .text_color(theme.muted_foreground)
                                                        .child("Strength"),
                                                )
                                                .child(
                                                    div()
                                                        .id("kobo-strength-reset-btn")
                                                        .test_support()
                                                        .px_1()
                                                        .rounded(px(2.))
                                                        .hover(|s| s.bg(theme.primary.opacity(0.16)))
                                                        .cursor_pointer()
                                                        .text_base()
                                                        .font_medium()
                                                        .text_color(if is_override {
                                                            theme.primary
                                                        } else {
                                                            theme.foreground
                                                        })
                                                        .tooltip(|window, cx| {
                                                            build_tooltip(
                                                                "Denoise / Strength — drag bar or scroll wheel (Shift = fine) · click value to reset (✦)",
                                                                window,
                                                                cx,
                                                            )
                                                        })
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(|this, _, window, cx| {
                                                                this.kobo.focus_handle.focus(window, cx);
                                                                this.kobo.active_slider_drag = None;
                                                                this.config.comfyui.denoise = None;
                                                                this.persist_active_comfy_workflow_profile();
                                                                cx.notify();
                                                                cx.stop_propagation();
                                                            }),
                                                        )
                                                        .child(denoise_label),
                                                ),
                                        ),
                                ),
                        )
                    })
                    .when(!is_cutout_bar && !is_upscale_bar && !is_promptless_erase, |bar| {
                        bar.child(Self::render_ghost_icon_control(
                            "kobo-seed-lock-btn",
                            if seed_locked {
                                IconName::Lock
                            } else {
                                IconName::LockOpen
                            },
                            seed_locked,
                            false,
                            seed_tip,
                            cx.listener(|this, _, _, cx| {
                                this.kobo.seed_locked = !this.kobo.seed_locked;
                                if this.kobo.seed_locked {
                                    if this.kobo.locked_seed.is_none() {
                                        this.kobo.locked_seed = this
                                            .kobo
                                            .timeline
                                            .as_ref()
                                            .and_then(|tl| tl.active_node())
                                            .and_then(|n| n.op.seed());
                                    }
                                    let msg = match this.kobo.locked_seed {
                                        Some(s) => format!("Locked Kōbō seed: {s}"),
                                        None => "Seed lock armed for next render".to_string(),
                                    };
                                    this.status_text = SharedString::from(msg);
                                } else {
                                    this.kobo.locked_seed = None;
                                    this.status_text =
                                        SharedString::from("Unlocked Kōbō seed (random)");
                                }
                                cx.notify();
                            }),
                            &theme,
                        ))
                    })
                    .when(
                        is_create_bar
                            || is_edit_bar
                            || (is_inpaint_bar && !is_erase_tool && !is_masked_qwen),
                        |bar| {
                        bar.child(
                            div()
                                .flex_shrink_0()
                                .opacity(if neg_supported { 1.0 } else { 0.5 })
                                .child(Self::render_ghost_icon_control(
                                    "comfy-neg-btn",
                                    IconName::CircleMinus,
                                    has_neg_override,
                                    false,
                                    compact_tooltip(sc_hint(&neg_tip)),
                                    cx.listener(|this, _, window, cx| {
                                        this.open_negative_prompt_popover(
                                            NegativePromptScope::Workflow,
                                            window,
                                            cx,
                                        );
                                    }),
                                    &theme,
                                )),
                        )
                    })
                    .when(!is_cutout_bar && !is_promptless_erase, |bar| {
                        bar.child(
                            div()
                                .flex_shrink_0()
                                .on_prepaint(move |b, _, _| {
                                    sliders_bounds.set(b);
                                })
                                .child(Self::render_ghost_icon_control(
                                    "kobo-sliders-btn",
                                    IconName::SlidersHorizontal,
                                    sliders_open || has_adv_overrides,
                                    false,
                                    "Advanced workflow controls (Steps · CFG · Sampler · Scheduler · Aspect · MP · Batch)",
                                    cx.listener(|this, _, _, cx| {
                                        this.kobo.sliders_popover_open =
                                            !this.kobo.sliders_popover_open;
                                        if this.kobo.sliders_popover_open {
                                            this.kobo.export_popover_open = false;
                                            this.kobo.vision_reader_open = false;
                                            this.overlays.active_picker = None;
                                        }
                                        cx.notify();
                                    }),
                                    &theme,
                                )),
                        )
                    }),
            )
            .when(warm_wf.is_some() || warm_flushing, |row| {
                let lbl = if warm_flushing {
                    "Unloading…".to_string()
                } else {
                    format!("Loaded: {}", warm_wf.as_deref().unwrap_or("Workflow"))
                };
                row.child(
                    div()
                        .id("kobo-vram-warm-btn")
                        .test_support()
                        .flex_shrink_0()
                        .px_2()
                        .py(px(2.))
                        .rounded_md()
                        .border_1()
                        .border_color(theme.warning.opacity(0.65))
                        .bg(theme.warning.opacity(0.12))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_base()
                        .text_color(theme.warning)
                        .tooltip(|window, cx| {
                            build_tooltip(
                                "Workflow kept loaded — consecutive renders skip reloads.\nAuto-unloads on workflow switch, leaving Kōbō, Chat turns, or 90s idle.\nClick to unload right now.",
                                window,
                                cx,
                            )
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.kobo_flush_warm_vram_if_needed("manual flush", cx);
                        }))
                        .child(Icon::new(IconName::Flame).xsmall())
                        .child(lbl),
                )
            })
            .into_any_element()
    }

    #[inline(never)]
    pub(crate) fn render_model_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let caps = self.active_provider_capabilities();
        let refresh_tip = if self.llm.models.is_empty() {
            "Refresh models (F5)".to_string()
        } else {
            format!(
                "Refresh models (F5 — {} {})",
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
            .tooltip(sc_hint("Context size / num_ctx (Alt+C)\nSaved per model • click or Alt+Shift+C for Auto (✦)"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.reset_ctx(cx);
            }));

        let fam_hint = model_family_hint(&self.llm.selected_model);
        let temp_tip = compact_tooltip(sc_hint(&if let Some(ref h) = fam_hint {
            format!(
                "Temperature (Alt+T, per model)\nAuto (✦): {} default {:.1} • click/Alt+Shift+T reset",
                h.family, h.recommended_temp
            )
        } else {
            "Temperature (Alt+T, per model)\nClick or Alt+Shift+T to reset to Auto (✦)".to_string()
        }));
        let temp_auto_btn = Button::new("temp-auto-btn")
            .outline()
            .xsmall()
            .icon(Icon::new(IconName::Thermometer))
            .tooltip(temp_tip)
            .on_click(cx.listener(|this, _, _, cx| {
                this.reset_temp(cx);
            }));

        let rep_warn = repeat_penalty_warning(&self.llm.selected_model, self.llm.repeat_penalty);
        let rep_tip = compact_tooltip(sc_hint(&if let Some(ref w) = rep_warn {
            format!("⚠ {w}")
        } else if let Some(ref h) = fam_hint {
            format!(
                "Repeat penalty (Alt+R, per model)\nAuto (✦): {} default {}\n{}",
                h.family,
                format_float_clean(f64::from(h.recommended_rep)),
                h.note
            )
        } else {
            "Repeat penalty (Alt+R, per model)\nClick or Alt+Shift+R to reset to Auto (✦)".to_string()
        }));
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

        if self.layout.kobo_mode
            && matches!(
                self.kobo.tool,
                KoboTool::Pan
                    | KoboTool::Crop
                    | KoboTool::ToneColor
                    | KoboTool::DetailOptics
                    | KoboTool::Geometry
                    | KoboTool::CloneStamp
                    | KoboTool::DodgeBurn
                    | KoboTool::SoftenSharpen
            )
        {
            return self.render_kobo_local_context_bar(cx);
        }

        let bar_mode = self.layout.model_bar_mode;
        let is_comfy_bar = bar_mode.is_comfy();
        let (mode_badge_icon, mode_badge_label, mode_badge_inner_id) =
            if self.layout.kobo_mode && is_comfy_bar {
                match self.kobo.tool {
                    KoboTool::Erase => (Icon::new(IconName::Eraser), "Erase", "comfy-bar-mode-badge"),
                    KoboTool::Outpaint => {
                        (Icon::new(IconName::Expand), "Outpaint", "comfy-bar-mode-badge")
                    }
                    KoboTool::Mask => (Icon::new(IconName::Brush), "Inpaint", "comfy-bar-mode-badge"),
                    KoboTool::Edit => (Icon::new(IconName::Pencil), "Edit", "comfy-bar-mode-badge"),
                    KoboTool::Pose => (pose_icon(), "Pose", "comfy-bar-mode-badge"),
                    KoboTool::Cutout => {
                        (Icon::new(IconName::Scissors), "Cutout", "comfy-bar-mode-badge")
                    }
                    KoboTool::Upscale => {
                        (Icon::new(IconName::Scaling), "Upscale", "comfy-bar-mode-badge")
                    }
                    _ => match bar_mode {
                        ModelBarMode::Comfy => {
                            (Icon::new(IconName::Paintbrush), "Create", "comfy-bar-mode-badge")
                        }
                        ModelBarMode::ComfyEdit => {
                            (Icon::new(IconName::Pencil), "Edit", "comfy-bar-mode-badge")
                        }
                        ModelBarMode::ComfyPose => (pose_icon(), "Pose", "comfy-bar-mode-badge"),
                        ModelBarMode::ComfyInpaint => {
                            (Icon::new(IconName::Brush), "Inpaint", "comfy-bar-mode-badge")
                        }
                        ModelBarMode::ComfyCutout => {
                            (Icon::new(IconName::Scissors), "Cutout", "comfy-bar-mode-badge")
                        }
                        ModelBarMode::ComfyUpscale => {
                            (Icon::new(IconName::Scaling), "Upscale", "comfy-bar-mode-badge")
                        }
                        ModelBarMode::Llm => {
                            (Icon::new(IconName::MessageSquareText), "Chat", "llm-bar-mode-badge")
                        }
                    },
                }
            } else {
                match bar_mode {
                    ModelBarMode::Llm => {
                        (Icon::new(IconName::MessageSquareText), "Chat", "llm-bar-mode-badge")
                    }
                    ModelBarMode::Comfy => {
                        (Icon::new(IconName::Paintbrush), "Create", "comfy-bar-mode-badge")
                    }
                    ModelBarMode::ComfyEdit => {
                        (Icon::new(IconName::Pencil), "Edit", "comfy-bar-mode-badge")
                    }
                    ModelBarMode::ComfyPose => (pose_icon(), "Pose", "comfy-bar-mode-badge"),
                    ModelBarMode::ComfyInpaint => {
                        (Icon::new(IconName::Brush), "Inpaint", "comfy-bar-mode-badge")
                    }
                    ModelBarMode::ComfyCutout => {
                        (Icon::new(IconName::Scissors), "Cutout", "comfy-bar-mode-badge")
                    }
                    ModelBarMode::ComfyUpscale => {
                        (Icon::new(IconName::Scaling), "Upscale", "comfy-bar-mode-badge")
                    }
                }
            };
        let unified_mode_btn = {
            let next_mode = bar_mode.next();
            let tip = sc_hint(&format!(
                "Bar mode: {} — click or Alt+X → {}\nChat → Kōbō (ComfyUI): Create → Edit → Pose → Inpaint → Cutout → Upscale",
                bar_mode.short_label(),
                next_mode.short_label()
            ));
            div()
                .id("model-bar-mode-btn")
                .test_support()
                .flex_shrink_0()
                .h(px(28.))
                .px_2()
                .rounded_md()
                .bg(theme.primary.opacity(0.14))
                .border_1()
                .border_color(theme.primary.opacity(0.45))
                .hover(|s| {
                    s.bg(theme.primary.opacity(0.22))
                        .border_color(theme.primary)
                })
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_1p5()
                .text_base()
                .font_semibold()
                .text_color(theme.primary)
                .tooltip(move |window, cx| build_tooltip(&tip, window, cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.toggle_config_bar_mode(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .child(
                    mode_badge_icon
                        .size_3p5()
                        .text_color(theme.primary),
                )
                .child(
                    div()
                        .id(mode_badge_inner_id)
                        .test_support()
                        .child(mode_badge_label),
                )
                .child(
                    Icon::new(IconName::ArrowLeftRight)
                        .size_3()
                        .text_color(theme.primary.opacity(0.8)),
                )
        };

        if is_comfy_bar {
            let active_comfy = self.config.providers.active_comfy(&self.comfy.edit_id);
            let comfy_srv_tip = sc_hint(&format!(
                "ComfyUI server: {} [{}]\n{} (configure: Alt+G)",
                active_comfy.name,
                active_comfy.scope_badge(),
                active_comfy.url
            ));
            let (wf_picker_kind, wf_placeholder) = if self.layout.kobo_mode
                && self.kobo.tool == KoboTool::Erase
            {
                (PickerKind::ComfyEraseWorkflow, "Erase Workflow…")
            } else if self.layout.kobo_mode && self.kobo.tool == KoboTool::Outpaint {
                (PickerKind::ComfyOutpaintWorkflow, "Outpaint Workflow…")
            } else {
                match bar_mode {
                    ModelBarMode::ComfyEdit => (PickerKind::ComfyEditWorkflow, "Edit Workflow…"),
                    ModelBarMode::ComfyPose => (PickerKind::ComfyPoseWorkflow, "Pose Workflow…"),
                    ModelBarMode::ComfyInpaint => {
                        (PickerKind::ComfyInpaintWorkflow, "Inpaint Workflow…")
                    }
                    ModelBarMode::ComfyCutout => {
                        (PickerKind::ComfyCutoutWorkflow, "Cutout Workflow…")
                    }
                    ModelBarMode::ComfyUpscale => {
                        (PickerKind::ComfyUpscaleWorkflow, "Upscale Workflow…")
                    }
                    _ => (PickerKind::ComfyWorkflow, "Create Workflow…"),
                }
            };
            let wf_tip = self
                .active_bar_workflow_summary()
                .map(|w| {
                    format!(
                        "{} workflow defaults ({AUTO_SYMBOL}): {}",
                        mode_badge_label,
                        w.info.summary_line()
                    )
                })
                .unwrap_or_else(|| format!("Select ComfyUI {mode_badge_label} workflow JSON template"));
            let is_create_bar = matches!(bar_mode, ModelBarMode::Comfy | ModelBarMode::ComfyPose);
            let is_edit_bar = bar_mode == ModelBarMode::ComfyEdit;
            let is_inpaint_bar = bar_mode == ModelBarMode::ComfyInpaint;
            let is_cutout_bar = bar_mode == ModelBarMode::ComfyCutout;
            let is_upscale_bar = bar_mode == ModelBarMode::ComfyUpscale;

            // Phase 1.6A Intent-First Kōbō Top Bar: clean inline Workflow · Strength (Denoise) ·
            // Seed Lock · Negative · Warm VRAM indicator + compact `Sliders` popover for advanced
            // Steps / CFG / Sampler / Scheduler / Aspect / MP / Batch!
            if self.layout.kobo_mode {
                return self.render_kobo_intent_model_bar(
                    bar_mode,
                    unified_mode_btn.into_any_element(),
                    comfy_srv_tip,
                    wf_picker_kind,
                    wf_placeholder,
                    wf_tip,
                    cx,
                );
            }
            return div()
                .id("jinrai-comfy-bar")
                .test_support()
                .flex_shrink_0()
                .w_full()
                .min_h(px(34.))
                .px_1p5()
                .py_0p5()
                .flex()
                .items_center()
                .justify_between()
                .gap_1()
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
                        .gap_x_1p5()
                        .gap_y_0p5()
                        .child(unified_mode_btn)
                        .child(
                            div()
                                .id("comfy-bar-select-wrap")
                                .test_support()
                                .flex_1()
                                .min_w(px(190.))
                                .max_w(px(280.))
                                .tooltip(move |window, cx| {
                                    build_tooltip(&comfy_srv_tip, window, cx)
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
                            Button::new("comfy-bar-reload-btn")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::RefreshCw))
                                .tooltip(compact_tooltip(format!(
                                    "Reload ComfyUI workflows from\n{}",
                                    display_config_subpath("comfy-workflows")
                                )))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.reload_comfy_workflows(cx);
                                })),
                        )
                        .child({
                            let wf_w = self.picker_trigger_width(wf_picker_kind, 180.0, 320.0);
                            div()
                                .id("comfy-bar-wf-wrap")
                                .w(px(wf_w))
                                .flex_shrink_0()
                                .tooltip(move |window, cx| {
                                    build_tooltip(&wf_tip, window, cx)
                                })
                                .child(self.render_picker_trigger(
                                    wf_picker_kind,
                                    "comfy-wf-select",
                                    wf_placeholder,
                                    false,
                                    cx,
                                ))
                        })
                        .when(is_create_bar, |bar| {
                            bar.child(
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
                                    .child({
                                        let ar_w = self.picker_trigger_width(
                                            PickerKind::ComfyAspect,
                                            88.0,
                                            160.0,
                                        );
                                        div().w(px(ar_w)).flex_shrink_0().child(
                                            self.render_picker_trigger(
                                                PickerKind::ComfyAspect,
                                                "comfy-ar-select",
                                                AUTO_SYMBOL,
                                                false,
                                                cx,
                                            ),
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
                                                build_tooltip(
                                                    "Output resolution in megapixels\n✦ uses workflow default",
                                                    window,
                                                    cx,
                                                )
                                            })
                                            .child(
                                                Select::new(&self.comfy.mp_select)
                                                    .id("comfy-bar-mp-select")
                                                    .small()
                                                    .text_base()
                                                    .accessibility_label("Megapixels")
                                                    .menu_width(self.select_menu_width(116.)),
                                            ),
                                    ),
                            )
                        })
                        .when(is_edit_bar, |bar| {
                            bar.child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("comfy-edit-res-auto-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Frame))
                                            .tooltip("Edit target resolution (per edit workflow)\nClick to reset to Auto (✦)")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.reset_comfy_edit_res(cx);
                                            })),
                                    )
                                    .child(
                                        {
                                            let res_w = self.picker_trigger_width(
                                                PickerKind::ComfyEditRes,
                                                104.0,
                                                168.0,
                                            );
                                            div().w(px(res_w)).flex_shrink_0().child(
                                                self.render_picker_trigger(
                                                    PickerKind::ComfyEditRes,
                                                    "comfy-edit-res-select",
                                                    AUTO_SYMBOL,
                                                    false,
                                                    cx,
                                                ),
                                            )
                                        },
                                    ),
                            )
                        })
                        .when(is_upscale_bar, |bar| {
                            bar.child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("comfy-upscale-scale-auto-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Scaling))
                                            .tooltip("Upscale factor (per upscale workflow)\nClick to reset to Auto (✦)")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.reset_comfy_upscale_scale(cx);
                                            })),
                                    )
                                    .child(
                                        {
                                            let sc_w = self.picker_trigger_width(
                                                PickerKind::ComfyUpscaleScale,
                                                88.0,
                                                140.0,
                                            );
                                            div().w(px(sc_w)).flex_shrink_0().child(
                                                self.render_picker_trigger(
                                                    PickerKind::ComfyUpscaleScale,
                                                    "comfy-upscale-scale-select",
                                                    AUTO_SYMBOL,
                                                    false,
                                                    cx,
                                                ),
                                            )
                                        },
                                    ),
                            )
                        })
                        .when(is_create_bar || is_edit_bar, |bar| {
                            bar.child(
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
                                                build_tooltip(
                                                    "Images generated per render request (1–4)",
                                                    window,
                                                    cx,
                                                )
                                            })
                                            .child(
                                                Select::new(&self.comfy.batch_select)
                                                    .id("comfy-bar-batch-select")
                                                    .small()
                                                    .text_base()
                                                    .accessibility_label("Batch count")
                                                    .menu_width(self.select_menu_width(92.)),
                                            ),
                                    ),
                            )
                        })
                        .when(!is_cutout_bar, |bar| {
                            bar.child(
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
                                                build_tooltip(
                                                    "Sampling steps override (✦ = workflow default)",
                                                    window,
                                                    cx,
                                                )
                                            })
                                            .child(
                                                Select::new(&self.comfy.steps_select)
                                                    .id("comfy-bar-steps-select")
                                                    .small()
                                                    .text_base()
                                                    .accessibility_label("Sampling steps")
                                                    .menu_width(self.select_menu_width(108.)),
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
                                                build_tooltip(
                                                    "CFG guidance scale override (✦ = workflow default)",
                                                    window,
                                                    cx,
                                                )
                                            })
                                            .child(
                                                Select::new(&self.comfy.cfg_select)
                                                    .id("comfy-bar-cfg-select")
                                                    .small()
                                                    .text_base()
                                                    .accessibility_label("CFG scale")
                                                    .menu_width(self.select_menu_width(112.)),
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
                        })
                        .when(is_create_bar || is_edit_bar || is_inpaint_bar, |bar| {
                            let (eff_neg, neg_src) = self.effective_negative_prompt_display();
                            let neg_supported = self.active_bar_workflow_summary().is_none()
                                || self.active_workflow_supports_negative();
                            let has_override = self.config.comfyui.negative_prompt.is_some()
                                || self.comfy.active_negative.is_some();
                            let neg_tip = if !neg_supported {
                                "Negative prompt (Alt+Shift+N)\nWorkflow has no negative input — click to inspect".to_string()
                            } else if let Some(ref neg) = eff_neg {
                                format!(
                                    "Negative prompt ({neg_src} • Alt+Shift+N)\n{}",
                                    wrap_tooltip_text(neg, TOOLTIP_MAX_COLS, 3)
                                )
                            } else {
                                "Negative prompt (Default ✦ • Alt+Shift+N)\nClick to set workflow or session override".to_string()
                            };
                            let btn = Button::new("comfy-neg-btn")
                                .xsmall()
                                .icon(Icon::new(IconName::CircleMinus))
                                .tooltip(compact_tooltip(sc_hint(&neg_tip)))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_negative_prompt_popover(
                                        NegativePromptScope::Workflow,
                                        window,
                                        cx,
                                    );
                                }));
                            bar.child(
                                div()
                                    .flex_shrink_0()
                                    .opacity(if neg_supported { 1.0 } else { 0.5 })
                                    .child(if has_override {
                                        btn.primary()
                                    } else {
                                        btn.outline()
                                    }),
                            )
                        }),
                )
                .into_any_element();
        }

        div()
            .id("jinrai-llm-bar")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .min_h(px(34.))
            .px_1p5()
            .py_0p5()
            .flex()
            .items_center()
            .justify_between()
            .gap_1()
            .bg(theme.background)
            .border_b_1()
            .border_color(theme.border)
            .child(
                // Unified bar: Mode Switcher + LLM Provider + Refresh + Model + Preload + Model settings (Ctx / Temp / Rep)
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x_1p5()
                    .gap_y_0p5()
                    .child(unified_mode_btn)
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
                        Button::new("refresh-models")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::RefreshCw))
                            .tooltip(refresh_tip)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_models(cx);
                            })),
                    )
                    .child(
                        div().flex_1().min_w(px(180.)).max_w(px(520.)).child(
                            self.render_picker_trigger(
                                PickerKind::Model,
                                "model-select",
                                "Select model…",
                                false,
                                cx,
                            ),
                        ),
                    )
                    .when(caps.supports_preload, |el| {
                        el.child(
                            Button::new("preload-model")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::Microchip))
                                .tooltip(sc_hint("Preload selected model (Alt+P — uses current Ctx)"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.preload_model(cx);
                                })),
                        )
                    })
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
                                            build_tooltip(
                                                sc_hint("Context window in tokens\nAlt+C cycle • Alt+Shift+C Auto"),
                                                window,
                                                cx,
                                            )
                                        })
                                        .child(
                                            Select::new(&self.llm.ctx_select)
                                                .id("ctx-select")
                                                .small().text_base()
                                                .accessibility_label("Context size")
                                                .menu_width(self.select_menu_width(152.)),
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
                                            build_tooltip(
                                                sc_hint("Sampling temperature\nAlt+T cycle • Alt+Shift+T Auto"),
                                                window,
                                                cx,
                                            )
                                        })
                                        .child(
                                            Select::new(&self.llm.temp_select)
                                                .id("temp-select")
                                                .small().text_base()
                                                .accessibility_label("Temperature")
                                                .menu_width(self.select_menu_width(140.)),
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
                                            build_tooltip(
                                                sc_hint("Repeat penalty\nAlt+R cycle • Alt+Shift+R Auto"),
                                                window,
                                                cx,
                                            )
                                        })
                                        .child(
                                            Select::new(&self.llm.rep_select)
                                                .id("rep-select")
                                                .small().text_base()
                                                .accessibility_label("Repeat penalty")
                                                .menu_width(self.select_menu_width(140.)),
                                        ),
                                ),
                        )
                    }),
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

        let find_btn = Self::render_ghost_icon_control(
            "toggle-find",
            IconName::Search,
            self.results.find_bar_open,
            false,
            sc_hint(control_tooltip("toggle-find")),
            cx.listener(|this, _, window, cx| {
                this.open_find_bar(Some(window), cx);
            }),
            cx.theme(),
        );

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
        let ctx_tip = sc_hint(&match effective_ctx {
            Some(c) => format!(
                "Context usage: ~{est_tokens} / {c} tk\nAlt+C window • Ctrl+Shift+K compact"
            ),
            None => format!(
                "Context usage: ~{est_tokens} tk\nAlt+C window • Ctrl+Shift+K compact"
            ),
        });

        let compact_btn = Self::render_ghost_icon_control(
            "compact-session-btn",
            IconName::Archive,
            ctx_near_full && self.turns.len() >= 6,
            self.llm.busy || self.turns.len() < 6,
            sc_hint(control_tooltip("compact-session-btn")),
            cx.listener(|this, _, _, cx| {
                this.compact_session(cx);
            }),
            cx.theme(),
        );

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
                move |window, cx| build_tooltip(tip.as_ref(), window, cx)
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
                        build_tooltip(&ctx_tip, window, cx)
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
                self.active_provider_capabilities().supports_gpu_telemetry,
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
                            build_tooltip(&tps_tip, window, cx)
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
        let results_expand_btn = Self::render_ghost_icon_control(
            "results-expand-btn",
            if results_is_max {
                IconName::Minimize2
            } else {
                IconName::Maximize2
            },
            results_is_max,
            false,
            if results_is_max {
                format!("Restore split layout ({expand_shortcut})")
            } else {
                format!("Expand Results to full workspace ({expand_shortcut})")
            },
            cx.listener(|this, _, window, cx| {
                this.toggle_maximize_pane(MaximizedPane::Results, window, cx);
            }),
            cx.theme(),
        );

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
                        IconName::Eye,
                        "Rich",
                        self.results.markdown_formatted,
                        false,
                        "Toggle Rich view across Results & Document (turn off for raw text — Ctrl+Shift+R)",
                        |this, _, window, cx| this.toggle_markdown(window, cx),
                        cx,
                    ))
                    .child(self.render_toggle_switch(
                        "toggle-brief",
                        IconName::FoldVertical,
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
                let deck_import_btn = Button::new("deck-import-btn")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::FilePlus))
                    .tooltip("Import images into Deck Gallery\nSelect one or more files (or drag & drop)")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.prompt_import_images_to_gallery(window, cx);
                    }));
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
                                                build_tooltip(
                                                    sc_hint("Switch Deck view (Alt+Shift+[ / ])\nGallery • Inspect • Compare • Matrix • Word-Web • Spark"),
                                                    window,
                                                    cx,
                                                )
                                            })
                                            .child(
                                                Select::new(&self.deck.view_select)
                                                    .id("deck-view-select")
                                                    .small()
                                                    .text_base()
                                                    .accessibility_label("Deck view")
                                                    .menu_width(self.select_menu_width(160.)),
                                            ),
                                    )
                                    .when(self.deck.view.is_image_view(), |row| {
                                        row.child(
                                            div()
                                                .id("deck-scope-select-wrap")
                                                .w(px(114.))
                                                .flex_shrink_0()
                                                .tooltip(|window, cx| {
                                                    build_tooltip(
                                                        "Filter renders by scope\nSession • Favorites • All • Trash",
                                                        window,
                                                        cx,
                                                    )
                                                })
                                                .child(
                                                    Select::new(&self.deck.scope_select)
                                                        .id("deck-scope-select")
                                                        .small()
                                                        .text_base()
                                                        .accessibility_label("Deck scope")
                                                        .menu_width(self.select_menu_width(160.)),
                                                ),
                                        )
                                        .when(
                                            matches!(self.deck.scope, DeckScope::Session | DeckScope::All),
                                            |r| {
                                                let stacked = self.deck.gallery_stacked;
                                                r.child({
                                                    let b = Button::new("deck-gallery-stack-btn")
                                                        .xsmall()
                                                        .icon(Icon::new(IconName::Layers))
                                                        .tooltip(if stacked {
                                                            "Stacked view (every branch tip) — click for Flat all steps"
                                                        } else {
                                                            "Flat view (all steps) — click to Stack edit chains"
                                                        })
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.toggle_gallery_stacked_mode(cx);
                                                        }));
                                                    if stacked { b.primary() } else { b.outline() }
                                                })
                                            },
                                        )
                                        .child(deck_import_btn)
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
                                    .child(deck_expand_btn)
                                    .when(!deck_is_max, |row| {
                                        row.child(
                                            Button::new("close-deck")
                                                .outline()
                                                .xsmall()
                                                .icon(Icon::new(IconName::X))
                                                .tooltip(sc_hint("Hide Deck (Alt+Shift+D)"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.toggle_collage_layout(cx);
                                                })),
                                        )
                                    }),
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
                            .items_start()
                            .justify_between()
                            .gap_1()
                            .child(self.render_doc_breadcrumb_indicator(cx))
                            .child(self.render_doc_pane_controls(cx)),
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
            && (self.doc.active_md_node.is_some() || self.doc.active_md_section.is_some());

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
                    .tooltip(sc_hint(tip))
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
                        .icon(Icon::new(IconName::Hand))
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
                    .icon(Icon::new(IconName::Hand))
                    .tooltip(format!("Yank highlighted node into Prompt ({yank_key} • /yank)\nValidates & splices back"))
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
                    .icon(Icon::new(IconName::Hand))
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
                    .icon(Icon::new(IconName::FilePen))
                    .tooltip(sc_hint(tip))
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


    /// Pane-level expand/restore (`Alt+F`) and hide (`Alt+D`) controls anchored at the top-right
    /// of the Document navigation bar, matching the Results and Deck header bars.
    pub(crate) fn render_doc_pane_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let doc_is_max = self.layout.maximized_pane == Some(MaximizedPane::Document);
        let expand_k = if cfg!(target_os = "macos") {
            "⌘⌥F"
        } else {
            "Alt+F"
        };
        let expand_btn = {
            let btn = Button::new("doc-expand-btn")
                .outline()
                .xsmall()
                .icon(Icon::new(if doc_is_max {
                    IconName::Minimize2
                } else {
                    IconName::Maximize2
                }))
                .tooltip(if doc_is_max {
                    format!("Restore split layout ({expand_k})")
                } else {
                    format!("Expand Document to full workspace ({expand_k})")
                })
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_maximize_pane(MaximizedPane::Document, window, cx);
                }));
            if doc_is_max { btn.primary() } else { btn }
        };

        div()
            .flex()
            .items_center()
            .gap_1()
            .flex_shrink_0()
            .child(expand_btn)
            .when(!doc_is_max, |row| {
                row.child(
                    Button::new("close-doc")
                        .outline()
                        .xsmall()
                        .icon(Icon::new(IconName::X))
                        .tooltip(sc_hint("Hide Document (Alt+D)"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_doc_column(cx);
                        })),
                )
            })
    }

    /// Returns a concise leaf sub-focus chip label (e.g. `B4`, `row[1]`, `col[cost]` for tables;
    /// `name`, `port`, `method` for JSON/YAML/TOML/XML; `#summary` for Markdown/HTML; `page[3]`
    /// for PDF; `slide[2]` for Slide Decks) whenever the active selection focuses a leaf/field/node.
    /// Strictly synchronized with `focused_dataspace_address()` so clicking the leaf chip always
    /// inserts the exact canonical structural address into the Prompt across EVERY file type.
    #[cfg(test)]
    pub(crate) fn doc_breadcrumb_subfocus_label(&self) -> Option<String> {
        if !self.workspace.pending_approvals.is_empty() || self.workspace.dataspace_depth == 0 {
            return None;
        }
        if let Some(wb) = self.doc.active_table.as_ref()
            && let Some(sheet) = wb.active_sheet(self.doc.active_table_sheet)
        {
            let include_sheet = !wb.kind.is_delimited() || wb.sheets.len() > 1;
            if let Some((r, c)) = self.doc.active_table_selected_cell {
                let row_num = if sheet.has_header { r + 2 } else { r + 1 };
                return Some(format!("cell[{}{}]", excel_col_letter(c), row_num));
            }
            if let Some(r) = self.doc.active_table_selected_row {
                return Some(format!("row[{}]", r + 1));
            }
            if (self.workspace.dataspace_depth >= 2 || !include_sheet)
                && let Some(c) = self.doc.active_table_selected_col
                && let Some(col) = sheet.columns.get(c)
            {
                return Some(format!("column[{}]", col.key));
            }
            return None;
        }
        if let Some(doc) = self.doc.active_structured.as_ref() {
            let chain = self.structured_ancestor_chain();
            if let Some(&idx) = chain.last() {
                let parent = chain.len().checked_sub(2).and_then(|p| chain.get(p).copied());
                let seg = Self::structured_segment_label(doc, idx, parent);
                if !seg.is_empty() {
                    return Some(seg);
                }
            }
        }
        if let Some(pdf) = self.doc.active_pdf.as_ref() {
            let p = self.doc.active_pdf_page.min(pdf.pages.len().saturating_sub(1)) + 1;
            return Some(format!("page[{p}]"));
        }
        if let Some(html) = self.doc.active_html.as_ref()
            && let Some(sec) = self
                .doc
                .active_html_section
                .and_then(|i| html.sections.get(i))
        {
            return Some(format!("section[{}]", sec.slug.trim_start_matches('#')));
        }
        if let Some(word) = self.doc.active_word.as_ref()
            && let Some(sec) = self
                .doc
                .active_word_section
                .and_then(|i| word.sections.get(i))
        {
            return Some(format!("section[{}]", sec.slug.trim_start_matches('#')));
        }
        if let Some(deck) = self.doc.active_deck.as_ref() {
            let s = self
                .doc
                .active_deck_slide
                .min(deck.slides.len().saturating_sub(1))
                + 1;
            return Some(format!("slide[{s}]"));
        }
        if let Some(w) = self.doc.active_md_word {
            return Some(format!("word[{w}]"));
        }
        if let Some(s) = self.doc.active_md_sent {
            return Some(format!("sentence[{s}]"));
        }
        if let Some(node) = self
            .doc
            .active_md_node
            .and_then(|id| self.doc.active_md_tree.get(id))
        {
            return Some(node.segment.clone());
        }
        if let Some(sec) = self
            .doc
            .active_md_section
            .and_then(|i| self.doc.active_md_sections.get(i))
        {
            return Some(sec.slug.trim_start_matches('#').to_string());
        }
        None
    }

    /// Compact, borderless, content-fitted inline picker crumb for the Document navigation bar.
    /// Hovering reveals a subtle tinted pill; clicking opens the exact same searchable floating
    /// picker anchored below the crumb.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_breadcrumb_picker_crumb<T: Into<SharedString>>(
        &self,
        kind: PickerKind,
        trigger_id: T,
        display_label: SharedString,
        placeholder: &'static str,
        tooltip_text: SharedString,
        max_w_px: f32,
        emphasize: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<T> {
        let theme = cx.theme();
        let is_empty = display_label.trim().is_empty();
        let is_open = self.overlays.active_picker == Some(kind);
        let is_kbd = self.is_kbd_focused(KbdFocusTarget::DocCrumb(kind));
        let bounds_cell = self
            .overlays
            .picker_trigger_bounds
            .get(&kind)
            .cloned()
            .unwrap_or_else(|| Rc::new(Cell::new(Bounds::default())));

        let is_icon_only = display_label.is_empty() && placeholder.is_empty();
        let trig_id: SharedString = trigger_id.into();
        div()
            .id(trig_id)
            .test_support()
            .flex_shrink(if is_icon_only { 0.0 } else { 1.0 })
            .when(!is_icon_only, |d| d.min_w(px(28.)).max_w(px(max_w_px)))
            .h(px(24.))
            .px(if is_icon_only { px(3.) } else { px(4.) })
            .rounded_sm()
            .when(is_kbd, |d| {
                d.border_2()
                    .border_color(theme.primary)
                    .bg(theme.primary.opacity(0.18))
            })
            .when(!is_kbd && emphasize && !is_icon_only, |d| {
                d.border_1()
                    .border_color(theme.primary.opacity(0.35))
                    .bg(theme.primary.opacity(0.12))
            })
            .when(!is_kbd && (!emphasize || is_icon_only), |d| {
                d.bg(if is_open {
                    theme.primary.opacity(0.14)
                } else {
                    gpui_kit::gpui::transparent_black()
                })
            })
            .hover(|s| {
                if is_open {
                    s
                } else if emphasize && !is_icon_only {
                    s.bg(theme.primary.opacity(0.20))
                } else {
                    s.bg(theme.list_hover)
                }
            })
            .cursor_pointer()
            .flex()
            .items_center()
            .gap_0p5()
            .tooltip(move |window, cx| {
                build_tooltip(tooltip_text.as_ref(), window, cx)
            })
            .on_prepaint(move |bounds, _window, _cx| {
                bounds_cell.set(bounds);
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.toggle_picker(kind, window, cx);
            }))
            .when(!is_icon_only, |d| {
                d.child(
                    div()
                        .min_w_0()
                        .flex_shrink(1.0)
                        .text_base()
                        .when(emphasize, |d| d.font_medium())
                        .truncate()
                        .text_color(if is_empty {
                            theme.muted_foreground
                        } else if is_open || emphasize {
                            theme.primary
                        } else {
                            theme.foreground.opacity(0.88)
                        })
                        .child(if is_empty {
                            SharedString::from(placeholder)
                        } else {
                            display_label
                        }),
                )
            })
            .child(
                Icon::new(IconName::ChevronDown)
                    .w(px(12.))
                    .h(px(12.))
                    .flex_shrink_0()
                    .text_color(if is_open || (emphasize && !is_icon_only) {
                        theme.primary
                    } else {
                        theme.muted_foreground.opacity(0.75)
                    }),
            )
    }

    /// Unified split active-tail pill for the deepest active breadcrumb level:
    /// left half (`jinrai-doc-subfocus-chip`) inserts the exact canonical path into Prompt;
    /// right half (`picker_id`) opens THAT level's scoped sibling dropdown.
    #[allow(clippy::too_many_arguments)]
    fn render_breadcrumb_active_leaf_crumb<T: Into<SharedString>>(
        &self,
        label: String,
        insert_tip: String,
        picker_kind: PickerKind,
        picker_id: T,
        picker_tip: SharedString,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<T> {
        let theme = cx.theme();
        let primary = theme.primary;
        let mono_font = theme.mono_font_family.clone();
        let is_open = self.overlays.active_picker == Some(picker_kind);
        let is_kbd = self.is_kbd_focused(KbdFocusTarget::DocCrumb(picker_kind));
        let bounds_cell = self
            .overlays
            .picker_trigger_bounds
            .get(&picker_kind)
            .cloned()
            .unwrap_or_else(|| Rc::new(Cell::new(Bounds::default())));
        let trig_id: SharedString = picker_id.into();

        div()
            .max_w_full()
            .min_w_0()
            .h(px(24.))
            .rounded_sm()
            .when(is_kbd, |d| {
                d.border_2()
                    .border_color(primary)
                    .bg(primary.opacity(0.22))
            })
            .when(!is_kbd, |d| {
                d.border_1()
                    .border_color(primary.opacity(if is_open { 0.55 } else { 0.35 }))
                    .bg(primary.opacity(if is_open { 0.18 } else { 0.12 }))
            })
            .flex()
            .items_center()
            .overflow_hidden()
            .on_prepaint(move |bounds, _window, _cx| {
                bounds_cell.set(bounds);
            })
            .child(
                div()
                    .id("jinrai-doc-subfocus-chip")
                    .test_support()
                    .max_w_full()
                    .min_w_0()
                    .h_full()
                    .px_1p5()
                    .cursor_pointer()
                    .hover(|s| s.bg(primary.opacity(0.22)))
                    .flex()
                    .items_center()
                    .font_family(mono_font)
                    .text_base()
                    .font_medium()
                    .text_color(primary)
                    .truncate()
                    .tooltip(move |window, cx| {
                        build_tooltip(&insert_tip, window, cx)
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.doc.active_table_selected_cell.is_some() {
                            this.workspace.dataspace_depth =
                                this.workspace.dataspace_depth.max(3);
                        } else if this.doc.active_table_selected_row.is_some()
                            || this.doc.active_table_selected_col.is_some()
                        {
                            this.workspace.dataspace_depth =
                                this.workspace.dataspace_depth.max(2);
                        } else if this.workspace.dataspace_depth == 0 {
                            this.workspace.dataspace_depth = 1;
                        }
                        this.insert_focused_dataspace_path(true, window, cx);
                    }))
                    .child(label),
            )
            .child(
                div()
                    .w(px(1.))
                    .h(px(14.))
                    .flex_shrink_0()
                    .bg(primary.opacity(0.26)),
            )
            .child(
                div()
                    .id(trig_id)
                    .test_support()
                    .h_full()
                    .px(px(5.))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .hover(|s| s.bg(primary.opacity(0.22)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .tooltip(move |window, cx| {
                        build_tooltip(picker_tip.as_ref(), window, cx)
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.toggle_picker(picker_kind, window, cx);
                    }))
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .w(px(12.))
                            .h(px(12.))
                            .text_color(primary),
                    ),
            )
    }

    /// True Per-Level Interactive `::` Structural Navigation Breadcrumb (Row 1):
    /// `[↵]` (insert canonical `file::node` into Prompt) + one independent sibling dropdown per
    /// active hierarchy level (`file ▾ :: sheet ▾ . row[2] ▾ . [cell[B3] | ▾]`,
    /// `file ▾ :: milestones ▾ . q1 ▾ . [initial_skus | ▾]`,
    /// `guide.md ▾ :: Plan ▾ . Summary ▾ . [section[milestones] | ▾]`).
    /// `Alt+↓` reveals the next level crumb on the tail; `Alt+←/→` steps siblings at the active
    /// tail level; `Alt+↑` ascends to the parent crumb so the tail level drops off cleanly.
    pub(crate) fn render_doc_breadcrumb_indicator(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let primary = theme.primary;
        let fg = theme.foreground;
        let mono_font = theme.mono_font_family.clone();
        let has_ws = self.workspace.dir.is_some();
        let depth = self.workspace.dataspace_depth;
        let no_pending = self.workspace.pending_approvals.is_empty();

        let (_addr, tip) = self.doc_breadcrumb_address();
        let tip_icon = tip.clone();
        let tip_chip = tip.clone();

        let make_sep = |txt: &'static str| {
            div()
                .flex_shrink_0()
                .font_family(mono_font.clone())
                .text_base()
                .font_semibold()
                .text_color(primary.opacity(0.80))
                .child(txt)
        };

        let is_file_depth = depth == 0 || !no_pending;
        let file_crumb = if has_ws && !self.workspace.files.is_empty() {
            let full_rel = self.picker_display_label(PickerKind::WorkspaceDoc);
            let basename = full_rel
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(full_rel.as_ref())
                .to_string();
            let doc_tip = if full_rel.contains('/') {
                SharedString::from(sc_hint(format!(
                    "{full_rel} — {}",
                    PickerKind::WorkspaceDoc.tooltip()
                )))
            } else {
                SharedString::from(sc_hint(PickerKind::WorkspaceDoc.tooltip()))
            };
            self.render_breadcrumb_picker_crumb(
                PickerKind::WorkspaceDoc,
                "ws-doc-select",
                SharedString::from(basename),
                "Select document…",
                doc_tip,
                240.0,
                is_file_depth,
                cx,
            )
            .into_any_element()
        } else {
            let empty_title = self.doc.title.clone();
            let tip_title = tip;
            div()
                .id("jinrai-doc-empty-title")
                .flex_shrink(1.0)
                .min_w(px(64.))
                .px_1()
                .py_0p5()
                .rounded_sm()
                .cursor_pointer()
                .hover(|s| s.bg(theme.list_hover.opacity(0.45)))
                .tooltip(move |window, cx| {
                    build_tooltip(&tip_title, window, cx)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        if this.workspace.active_doc.is_none()
                            && this.doc.title.as_ref() == "No document open"
                        {
                            this.toggle_workspace_panel(Some(window), cx);
                        } else {
                            this.insert_focused_dataspace_path(true, window, cx);
                        }
                    }),
                )
                .text_base()
                .font_semibold()
                .text_color(fg)
                .truncate()
                .child(empty_title)
                .into_any_element()
        };

        let mut trail: Vec<AnyElement> = Vec::new();
        let crumb_max_w = 210.0;

        if depth >= 1 && no_pending {
            // 1. Tables (.xlsx / .xls / .ods / .csv / .tsv):
            //    file ▾ [:: sheet ▾] [. row[r] ▾ | . col[k] ▾] [. cell[B3] ▾]
            if let Some(wb) = self.doc.active_table.as_ref()
                && let Some(sheet) = wb.active_sheet(self.doc.active_table_sheet)
            {
                let include_sheet = !wb.kind.is_delimited() || wb.sheets.len() > 1;
                let has_cell = self.doc.active_table_selected_cell.is_some();
                let has_row = self.doc.active_table_selected_row.is_some();
                let has_col_only = !has_row
                    && !has_cell
                    && (depth >= 2 || !include_sheet)
                    && self.doc.active_table_selected_col.is_some();

                if include_sheet {
                    let sheet_lbl = SharedString::from(sheet.name.clone());
                    let tip_s = SharedString::from(sc_hint(format!(
                        "{} ({} rows) — {}",
                        sheet.name,
                        sheet.rows.len(),
                        PickerKind::TableSheet.tooltip()
                    )));
                    trail.push(make_sep("::").into_any_element());
                    trail.push(
                        self.render_breadcrumb_picker_crumb(
                            PickerKind::TableSheet,
                            "table-sheet-select",
                            sheet_lbl,
                            "Sheet…",
                            tip_s,
                            crumb_max_w,
                            !has_row && !has_col_only && !has_cell,
                            cx,
                        )
                        .into_any_element(),
                    );
                }

                if let Some((r, c)) = self.doc.active_table_selected_cell {
                    // Symmetric Depth-2 ancestor crumb (col[k] or row[r]) -> unified TableAxis picker + Cell active tail pill
                    let axis_sep = if include_sheet { "." } else { "::" };
                    trail.push(make_sep(axis_sep).into_any_element());
                    if self.doc.active_table_axis_is_col {
                        let col_lbl = sheet
                            .columns
                            .get(c)
                            .map(|col| format!("column[{}]", col.key))
                            .unwrap_or_else(|| format!("column[{}]", excel_col_letter(c)));
                        trail.push(
                            self.render_breadcrumb_picker_crumb(
                                PickerKind::TableAxis,
                                "table-col-select",
                                SharedString::from(col_lbl),
                                "Column / Row…",
                                SharedString::from(sc_hint(PickerKind::TableAxis.tooltip())),
                                170.0,
                                false,
                                cx,
                            )
                            .into_any_element(),
                        );
                    } else {
                        trail.push(
                            self.render_breadcrumb_picker_crumb(
                                PickerKind::TableAxis,
                                "table-row-select",
                                SharedString::from(format!("row[{}]", r + 1)),
                                "Col / Row…",
                                SharedString::from(sc_hint(PickerKind::TableAxis.tooltip())),
                                120.0,
                                false,
                                cx,
                            )
                            .into_any_element(),
                        );
                    }
                    let row_num = if sheet.has_header { r + 2 } else { r + 1 };
                    let cell_lbl = format!("cell[{}{row_num}]", excel_col_letter(c));
                    trail.push(make_sep(".").into_any_element());
                    trail.push(
                        self.render_breadcrumb_active_leaf_crumb(
                            cell_lbl,
                            tip_chip.clone(),
                            PickerKind::TableCell,
                            "table-cell-select",
                            SharedString::from(sc_hint(PickerKind::TableCell.tooltip())),
                            cx,
                        )
                        .into_any_element(),
                    );
                } else if let Some(r) = self.doc.active_table_selected_row {
                    let row_sep = if include_sheet { "." } else { "::" };
                    trail.push(make_sep(row_sep).into_any_element());
                    trail.push(
                        self.render_breadcrumb_active_leaf_crumb(
                            format!("row[{}]", r + 1),
                            tip_chip.clone(),
                            PickerKind::TableAxis,
                            "table-row-select",
                            SharedString::from(sc_hint(PickerKind::TableAxis.tooltip())),
                            cx,
                        )
                        .into_any_element(),
                    );
                } else if has_col_only
                    && let Some(c) = self.doc.active_table_selected_col
                    && let Some(col) = sheet.columns.get(c)
                {
                    let col_sep = if include_sheet { "." } else { "::" };
                    trail.push(make_sep(col_sep).into_any_element());
                    trail.push(
                        self.render_breadcrumb_active_leaf_crumb(
                            format!("column[{}]", col.key),
                            tip_chip.clone(),
                            PickerKind::TableAxis,
                            "table-col-select",
                            SharedString::from(sc_hint(PickerKind::TableAxis.tooltip())),
                            cx,
                        )
                        .into_any_element(),
                    );
                }
            }
            // 2. Structured Data (JSON / YAML / TOML / XML):
            //    file ▾ :: level0 ▾ . level1 ▾ . [leaf | ▾] [›]
            else if let Some(doc) = self.doc.active_structured.as_ref()
                && !doc.nodes.is_empty()
            {
                let chain = self.structured_ancestor_chain();
                if chain.is_empty() {
                    trail.push(make_sep("::").into_any_element());
                    trail.push(
                        self.render_breadcrumb_picker_crumb(
                            PickerKind::StructuredLevel(0),
                            "structured-path-select",
                            SharedString::from("Keys"),
                            "Keys…",
                            SharedString::from(sc_hint(
                                PickerKind::StructuredLevel(0).tooltip(),
                            )),
                            crumb_max_w,
                            true,
                            cx,
                        )
                        .into_any_element(),
                    );
                } else {
                    let last_lvl = chain.len() - 1;
                    for (lvl, &node_idx) in chain.iter().enumerate() {
                        let parent_idx =
                            lvl.checked_sub(1).and_then(|p| chain.get(p).copied());
                        let seg = Self::structured_segment_label(doc, node_idx, parent_idx);
                        let full_path = doc
                            .nodes
                            .get(node_idx)
                            .map(|n| n.path.as_str())
                            .unwrap_or("");
                        if lvl == 0 {
                            trail.push(make_sep("::").into_any_element());
                        } else if !seg.starts_with('[') {
                            trail.push(make_sep(".").into_any_element());
                        }
                        let kind = PickerKind::StructuredLevel(lvl);
                        let lvl_tip = SharedString::from(sc_hint(format!(
                            "{full_path} — {}",
                            kind.tooltip()
                        )));
                        if lvl < last_lvl {
                            trail.push(
                                self.render_breadcrumb_picker_crumb(
                                    kind,
                                    format!("structured-crumb-{lvl}"),
                                    SharedString::from(seg),
                                    "",
                                    lvl_tip,
                                    crumb_max_w,
                                    false,
                                    cx,
                                )
                                .into_any_element(),
                            );
                        } else {
                            trail.push(
                                self.render_breadcrumb_active_leaf_crumb(
                                    seg,
                                    tip_chip.clone(),
                                    kind,
                                    "structured-path-select",
                                    lvl_tip,
                                    cx,
                                )
                                .into_any_element(),
                            );
                        }
                    }
                }
            }
            // 3. PDF: file ▾ :: [page[n] | ▾]
            else if let Some(pdf) = self.doc.active_pdf.as_ref() {
                let p = self
                    .doc
                    .active_pdf_page
                    .min(pdf.pages.len().saturating_sub(1))
                    + 1;
                trail.push(make_sep("::").into_any_element());
                trail.push(
                    self.render_breadcrumb_active_leaf_crumb(
                        format!("page[{p}]"),
                        tip_chip.clone(),
                        PickerKind::PdfPage,
                        "pdf-page-select",
                        SharedString::from(sc_hint(PickerKind::PdfPage.tooltip())),
                        cx,
                    )
                    .into_any_element(),
                );
            }
            // 4. HTML: file ▾ :: H1 ▾ . H2 ▾ . [section[slug] | ▾] [›]
            else if let Some(html) = self.doc.active_html.as_ref()
                && !html.sections.is_empty()
            {
                let chain = self.html_ancestor_chain();
                if chain.is_empty() {
                    let lbl = SharedString::from(format!("All sections ({})", html.sections.len()));
                    trail.push(make_sep("::").into_any_element());
                    trail.push(
                        self.render_breadcrumb_picker_crumb(
                            PickerKind::HtmlLevel(0),
                            "html-section-select",
                            lbl,
                            "Sections…",
                            SharedString::from(sc_hint(PickerKind::HtmlLevel(0).tooltip())),
                            crumb_max_w,
                            true,
                            cx,
                        )
                        .into_any_element(),
                    );
                } else {
                    let last_lvl = chain.len() - 1;
                    for (lvl, &sec_idx) in chain.iter().enumerate() {
                        let Some(sec) = html.sections.get(sec_idx) else {
                            continue;
                        };
                        trail.push(make_sep(if lvl == 0 { "::" } else { "." }).into_any_element());
                        let kind = PickerKind::HtmlLevel(lvl);
                        let lvl_tip = SharedString::from(sc_hint(format!(
                            "{} — {}",
                            sec.title,
                            kind.tooltip()
                        )));
                        if lvl < last_lvl {
                            trail.push(
                                self.render_breadcrumb_picker_crumb(
                                    kind,
                                    format!("html-crumb-{lvl}"),
                                    SharedString::from(sec.title.clone()),
                                    "",
                                    lvl_tip,
                                    crumb_max_w,
                                    false,
                                    cx,
                                )
                                .into_any_element(),
                            );
                        } else {
                            let slug_lbl = format!("section[{}]", sec.slug.trim_start_matches('#'));
                            trail.push(
                                self.render_breadcrumb_active_leaf_crumb(
                                    slug_lbl,
                                    tip_chip.clone(),
                                    kind,
                                    "html-section-select",
                                    lvl_tip,
                                    cx,
                                )
                                .into_any_element(),
                            );
                        }
                    }
                }
            }
            // 5. Word / OpenDocument (.docx / .odt): file ▾ :: H1 ▾ . H2 ▾ . [section[slug] | ▾] [›]
            else if let Some(word) = self.doc.active_word.as_ref()
                && !word.sections.is_empty()
            {
                let chain = self.word_ancestor_chain();
                if chain.is_empty() {
                    let lbl = SharedString::from(format!("All sections ({})", word.sections.len()));
                    trail.push(make_sep("::").into_any_element());
                    trail.push(
                        self.render_breadcrumb_picker_crumb(
                            PickerKind::WordLevel(0),
                            "word-section-select",
                            lbl,
                            "Sections…",
                            SharedString::from(sc_hint(PickerKind::WordLevel(0).tooltip())),
                            crumb_max_w,
                            true,
                            cx,
                        )
                        .into_any_element(),
                    );
                } else {
                    let last_lvl = chain.len() - 1;
                    for (lvl, &sec_idx) in chain.iter().enumerate() {
                        let Some(sec) = word.sections.get(sec_idx) else {
                            continue;
                        };
                        trail.push(make_sep(if lvl == 0 { "::" } else { "." }).into_any_element());
                        let kind = PickerKind::WordLevel(lvl);
                        let lvl_tip = SharedString::from(sc_hint(format!(
                            "{} — {}",
                            sec.title,
                            kind.tooltip()
                        )));
                        if lvl < last_lvl {
                            trail.push(
                                self.render_breadcrumb_picker_crumb(
                                    kind,
                                    format!("word-crumb-{lvl}"),
                                    SharedString::from(sec.title.clone()),
                                    "",
                                    lvl_tip,
                                    crumb_max_w,
                                    false,
                                    cx,
                                )
                                .into_any_element(),
                            );
                        } else {
                            let slug_lbl = format!("section[{}]", sec.slug.trim_start_matches('#'));
                            trail.push(
                                self.render_breadcrumb_active_leaf_crumb(
                                    slug_lbl,
                                    tip_chip.clone(),
                                    kind,
                                    "word-section-select",
                                    lvl_tip,
                                    cx,
                                )
                                .into_any_element(),
                            );
                        }
                    }
                }
            }
            // 6. Slide Decks (.pptx / .odp): file ▾ :: [slide[n] | ▾]
            else if let Some(deck) = self.doc.active_deck.as_ref() {
                let s = self
                    .doc
                    .active_deck_slide
                    .min(deck.slides.len().saturating_sub(1))
                    + 1;
                trail.push(make_sep("::").into_any_element());
                trail.push(
                    self.render_breadcrumb_active_leaf_crumb(
                        format!("slide[{s}]"),
                        tip_chip.clone(),
                        PickerKind::DeckSlide,
                        "deck-slide-select",
                        SharedString::from(sc_hint(PickerKind::DeckSlide.tooltip())),
                        cx,
                    )
                    .into_any_element(),
                );
            }
            // 7. Markdown / Plain Prose (.md / .txt): file ▾ :: H1 ▾ . H2 ▾ . para[N] ▾ . sent[N] ▾
            else if self.is_plain_prose_doc() {
                let chain = self.md_ancestor_chain();
                let has_prose_tail =
                    self.doc.active_md_sent.is_some() || self.doc.active_md_word.is_some();
                if !self.doc.active_md_tree.is_empty() {
                    if chain.is_empty() && !has_prose_tail {
                        let lbl = SharedString::from(format!(
                            "Outline ({})",
                            self.doc.active_md_tree.roots.len()
                        ));
                        trail.push(make_sep("::").into_any_element());
                        trail.push(
                            self.render_breadcrumb_picker_crumb(
                                PickerKind::MarkdownLevel(0),
                                "md-section-select",
                                lbl,
                                "Outline…",
                                SharedString::from(sc_hint(PickerKind::MarkdownLevel(0).tooltip())),
                                crumb_max_w,
                                true,
                                cx,
                            )
                            .into_any_element(),
                        );
                    } else {
                        let last_lvl = chain.len().saturating_sub(1);
                        for (lvl, &node_id) in chain.iter().enumerate() {
                            let Some(node) = self.doc.active_md_tree.get(node_id) else {
                                continue;
                            };
                            trail.push(
                                make_sep(if lvl == 0 { "::" } else { "." }).into_any_element(),
                            );
                            let kind = PickerKind::MarkdownLevel(lvl);
                            let lvl_tip = SharedString::from(sc_hint(format!(
                                "{} ({}) — {}",
                                node.path,
                                node.line_span_label(),
                                kind.tooltip()
                            )));
                            if lvl < last_lvl || has_prose_tail {
                                trail.push(
                                    self.render_breadcrumb_picker_crumb(
                                        kind,
                                        format!("md-crumb-{lvl}"),
                                        SharedString::from(node.ancestor_crumb_label()),
                                        "",
                                        lvl_tip,
                                        crumb_max_w,
                                        false,
                                        cx,
                                    )
                                    .into_any_element(),
                                );
                            } else {
                                trail.push(
                                    self.render_breadcrumb_active_leaf_crumb(
                                        node.segment.clone(),
                                        tip_chip.clone(),
                                        kind,
                                        "md-section-select",
                                        lvl_tip,
                                        cx,
                                    )
                                    .into_any_element(),
                                );
                            }
                        }
                    }
                }
                if self.doc.active_md_node.is_none()
                    && let Some(p_idx) = self.doc.active_md_para
                {
                    let sep = if chain.is_empty() { "::" } else { "." };
                    trail.push(make_sep(sep).into_any_element());
                    let para_lbl = format!("paragraph[{p_idx}]");
                    let para_tip = SharedString::from(sc_hint(PickerKind::MarkdownPara.tooltip()));
                    if self.doc.active_md_sent.is_some() || self.doc.active_md_word.is_some() {
                        trail.push(
                            self.render_breadcrumb_picker_crumb(
                                PickerKind::MarkdownPara,
                                "md-para-select",
                                SharedString::from(para_lbl),
                                "",
                                para_tip,
                                crumb_max_w,
                                false,
                                cx,
                            )
                            .into_any_element(),
                        );
                    } else {
                        trail.push(
                            self.render_breadcrumb_active_leaf_crumb(
                                para_lbl,
                                tip_chip.clone(),
                                PickerKind::MarkdownPara,
                                "md-para-select",
                                para_tip,
                                cx,
                            )
                            .into_any_element(),
                        );
                    }
                }
                if let Some(s_idx) = self.doc.active_md_sent {
                    let sep = if chain.is_empty() && self.doc.active_md_para.is_none() {
                        "::"
                    } else {
                        "."
                    };
                    trail.push(make_sep(sep).into_any_element());
                    let sent_lbl = format!("sentence[{s_idx}]");
                    let sent_tip = SharedString::from(sc_hint(PickerKind::MarkdownSent.tooltip()));
                    if self.doc.active_md_word.is_some() {
                        trail.push(
                            self.render_breadcrumb_picker_crumb(
                                PickerKind::MarkdownSent,
                                "md-sent-select",
                                SharedString::from(sent_lbl),
                                "",
                                sent_tip,
                                crumb_max_w,
                                false,
                                cx,
                            )
                            .into_any_element(),
                        );
                    } else {
                        trail.push(
                            self.render_breadcrumb_active_leaf_crumb(
                                sent_lbl,
                                tip_chip.clone(),
                                PickerKind::MarkdownSent,
                                "md-sent-select",
                                sent_tip,
                                cx,
                            )
                            .into_any_element(),
                        );
                    }
                }
                if let Some(w_idx) = self.doc.active_md_word {
                    let sep = if chain.is_empty()
                        && self.doc.active_md_para.is_none()
                        && self.doc.active_md_sent.is_none()
                    {
                        "::"
                    } else {
                        "."
                    };
                    trail.push(make_sep(sep).into_any_element());
                    let word_lbl = format!("word[{w_idx}]");
                    let word_tip = SharedString::from(sc_hint(PickerKind::MarkdownWord.tooltip()));
                    trail.push(
                        self.render_breadcrumb_active_leaf_crumb(
                            word_lbl,
                            tip_chip.clone(),
                            PickerKind::MarkdownWord,
                            "md-word-select",
                            word_tip,
                            cx,
                        )
                        .into_any_element(),
                    );
                }
            }
        }

        let discussed_back_chip = self
            .workspace
            .discussed_doc_return
            .as_ref()
            .filter(|rel| self.workspace.active_doc.as_deref() != Some(rel.as_str()))
            .cloned();
        let divider_color = cx.theme().border;

        div()
            .id("jinrai-doc-breadcrumb-trigger")
            .test_support()
            .flex_1()
            .min_w(px(120.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x_0p5()
            .gap_y_0p5()
            .when_some(discussed_back_chip, |row, prev_rel| {
                let base = prev_rel
                    .rsplit('/')
                    .next()
                    .unwrap_or(prev_rel.as_str())
                    .to_string();
                let tip = sc_hint(&format!(
                    "Return to previous document: {prev_rel} (Alt+B)"
                ));
                row.child(
                    self.wrap_kbd_focus(
                        KbdFocusTarget::DocDiscussedChip,
                        Button::new("doc-discussed-back-btn")
                            .outline()
                            .small()
                            .label(format!("↩ {base}"))
                            .tooltip(compact_tooltip(&tip))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.return_to_previous_doc(window, cx);
                            })),
                        cx,
                    ),
                )
                .child(
                    div()
                        .id("doc-discussed-divider")
                        .test_support()
                        .flex_shrink_0()
                        .w(px(1.))
                        .h(px(16.))
                        .mx_1()
                        .bg(divider_color),
                )
            })
            .child(self.wrap_kbd_focus(
                KbdFocusTarget::DocInsertPathBtn,
                Button::new("jinrai-doc-breadcrumb-icon")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::CornerDownLeft))
                    .tooltip(compact_tooltip(&tip_icon))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.workspace.active_doc.is_none()
                            && this.doc.title.as_ref() == "No document open"
                        {
                            this.toggle_workspace_panel(Some(window), cx);
                        } else {
                            this.insert_focused_dataspace_path(true, window, cx);
                        }
                    })),
                cx,
            ))
            .child(file_crumb)
            .children(trail)
            .child(
                div()
                    .id("jinrai-doc-breadcrumb-spacer")
                    .test_support()
                    .flex_1()
                    .min_w(px(12.))
                    .h(px(22.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                            if this.has_open_dropdown(cx)
                                || this.overlays.swallow_pointer_until_up
                            {
                                return;
                            }
                            if ev.click_count >= 2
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
                .tooltip(sc_hint(tip))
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
                .tooltip(sc_hint(tip))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_session_sort(SessionSortBy::Recent, cx);
                }));
            if self.session_sort_by == SessionSortBy::Recent {
                btn.primary()
            } else {
                btn.ghost()
            }
        };

        let mut list = div()
            .id("jinrai-sidebar-sessions-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.layout.sidebar_scroll)
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .pr_3();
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
            .id("jinrai-sidebar-pane")
            .track_focus(&self.layout.sidebar_focus)
            .capture_any_mouse_down(cx.listener(|this, _, _, _| {
                this.layout.active_pane = ActivePane::Sidebar;
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.layout.sidebar_focus.contains_focused(window, cx) {
                        this.layout.sidebar_focus.focus(window, cx);
                    }
                }),
            )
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
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(list)
                    .child(Scrollbar::vertical(&self.layout.sidebar_scroll)),
            )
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
                                        .tooltip(sc_hint("Move active session up (Alt+Shift+↑)"))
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
                                        .tooltip(sc_hint("Move active session down (Alt+Shift+↓)"))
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
                                        .tooltip(sc_hint("Create new session (Ctrl+Shift+N)"))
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
                                        .tooltip(sc_hint("Duplicate active session (Ctrl+Shift+D)"))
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
                                        .tooltip(sc_hint("Permanently delete active session (Ctrl+Shift+Backspace)"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.request_delete_active_session(cx);
                                        })),
                                ),
                            ),
                    ),
            )
    }

}
