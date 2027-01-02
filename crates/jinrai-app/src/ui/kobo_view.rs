//! First-class desktop **Kōbō (工房) Mode** workspace UI (peer to Zen Mode).
//!
//! Layout:
//! - Top: Jinr.ai's unified `Alt+X` Workflow Config Ribbon (`render_model_config_bar`)
//! - Sub-ribbon (`36px`): Slim contextual Tool Options Bar using compact dropdowns & symbol controls
//! - Left (`44px`): Compact vertical symbol-only Tool Rail (`Hand`, `Brush`, `Eraser`, `Outpaint`, `Crop` | `Edit`, `Pose`, `Cutout`, `Upscale`, `Vision`)
//! - Center (`flex_1`): Full-height interactive canvas with composited Mask/Erase overlay, direct 4-edge Outpaint drag handles, 8-handle Crop frame, and auto-checkerboard transparency
//! - Right (`320px`, collapsible via `Alt+D`): Inspector & Prompt Dock + live Render/Queue status + Session Gallery thumbnails

use crate::*;

impl JinraiApp {
    #[inline(never)]
    pub(crate) fn render_kobo_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let inspector_open = self.kobo.inspector_open;

        div()
            .id("jinrai-kobo-workspace")
            .test_support()
            .track_focus(&self.kobo.focus_handle)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if this.overlays.image_lightbox.is_none()
                    && this.overlays.image_context_menu.is_none()
                    && !this.has_blocking_modal_overlay()
                    && !this.has_open_dropdown(cx)
                    && this.handle_kobo_keydown(ev, window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                let alt_only = ev.modifiers.alt
                    && !ev.modifiers.control
                    && !ev.modifiers.platform
                    && !ev.modifiers.shift;
                if this.prompt.alt_held != alt_only {
                    this.prompt.alt_held = alt_only;
                    cx.notify();
                }
                if this.kobo.active_resize.is_some() {
                    this.kobo_resize_pointer_move(ev.position, cx);
                    cx.stop_propagation();
                } else if this.kobo.active_slider_drag.is_some() {
                    this.kobo_slider_drag_move(ev.position, cx);
                    cx.stop_propagation();
                } else if this.kobo.split_wipe_dragging {
                    this.kobo_split_wipe_update_from_pos(ev.position, cx);
                    cx.stop_propagation();
                } else if this.kobo.mask_painting {
                    this.kobo_mask_pointer_move(ev.position, cx);
                    cx.stop_propagation();
                } else if this.kobo.retouch_painting {
                    this.kobo_retouch_pointer_move(ev.position, cx);
                    cx.stop_propagation();
                } else if this.kobo.outpaint_drag.is_some() {
                    this.kobo_outpaint_pointer_move(ev.position, ev.modifiers, cx);
                    cx.stop_propagation();
                } else if this.kobo.cutout_drag.is_some() {
                    this.kobo_cutout_pointer_move(ev.position, cx);
                    cx.stop_propagation();
                } else if this.kobo.crop_drag.is_some() {
                    this.kobo_crop_pointer_move(ev.position, ev.modifiers, cx);
                    cx.stop_propagation();
                } else if this.kobo.transform_drag.is_some() {
                    this.kobo_transform_pointer_move(ev.position, ev.modifiers, cx);
                    cx.stop_propagation();
                } else if this.kobo.drag.is_some() {
                    this.kobo_drag_move(ev, cx);
                    cx.stop_propagation();
                } else {
                    if this.kobo.loupe_enabled {
                        let next_l = Self::kobo_screen_to_image_px_if_inside(&this.kobo, ev.position);
                        if this.kobo.loupe_cursor_img_pos != next_l {
                            this.kobo.loupe_cursor_img_pos = next_l;
                            cx.notify();
                        }
                    }
                    if this.kobo.is_mask_tool() && !this.kobo.showing_before {
                        this.kobo_mask_pointer_move(ev.position, cx);
                    } else if this.kobo.is_local_brush_tool() && !this.kobo.showing_before {
                        this.kobo_retouch_pointer_move(ev.position, cx);
                    } else if this.kobo.tool == KoboTool::Outpaint && !this.kobo.showing_before {
                        this.kobo_outpaint_hover_move(ev.position, cx);
                    } else if this.kobo.tool == KoboTool::Crop && !this.kobo.showing_before {
                        this.kobo_crop_hover_move(ev.position, cx);
                    } else if this.kobo.tool == KoboTool::Geometry && !this.kobo.showing_before {
                        this.kobo_transform_hover_move(ev.position, cx);
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.kobo_slider_drag_end();
                    this.kobo.split_wipe_dragging = false;
                    this.kobo_mask_pointer_up(cx);
                    this.kobo_retouch_pointer_up(cx);
                    this.kobo_outpaint_pointer_up(cx);
                    this.kobo_cutout_pointer_up(cx);
                    this.kobo_crop_pointer_up(cx);
                    this.kobo_transform_pointer_up(cx);
                    this.kobo_end_drag(cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.kobo_slider_drag_end();
                    this.kobo.split_wipe_dragging = false;
                    this.kobo_mask_pointer_up(cx);
                    this.kobo_retouch_pointer_up(cx);
                    this.kobo_outpaint_pointer_up(cx);
                    this.kobo_cutout_pointer_up(cx);
                    this.kobo_crop_pointer_up(cx);
                    this.kobo_transform_pointer_up(cx);
                    this.kobo_end_drag(cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, _, _, cx| {
                    this.kobo_end_drag(cx);
                }),
            )
            // 1. Unified Jinr.ai Workflow Config Ribbon (Alt+X — ONE home for Workflow, Steps, CFG, Sampler, Scheduler!)
            .child(self.render_model_bar(cx))
            // 2. Slim Contextual Tool Options Bar (compact dropdowns & symbol controls only)
            .child(self.render_kobo_options_ribbon(cx))
            // 3. Main Desktop Workspace Body: [Left Tool Rail] | [Rail Resizer] | [Center Canvas + Timeline + Footer] | [Inspector Resizer] | [Right Inspector Dock]
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .child(self.render_kobo_tool_rail(cx))
                    .child(
                        div()
                            .id("kobo-rail-resize-bar")
                            .test_support()
                            .flex_shrink_0()
                            .h_full()
                            .w(px(4.))
                            .bg(theme.title_bar)
                            .border_r_1()
                            .border_color(theme.border)
                            .hover(|s| s.bg(theme.primary.opacity(0.28)))
                            .cursor_col_resize()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                    if ev.click_count >= 2 {
                                        this.kobo.rail_width =
                                            if this.kobo.rail_width >= 62.0 { 40.0 } else { 76.0 };
                                        this.kobo.active_resize = None;
                                        this.persist_config();
                                        cx.stop_propagation();
                                        cx.notify();
                                        return;
                                    }
                                    this.kobo.active_resize = Some((
                                        KoboResizeKind::ToolRail,
                                        ev.position,
                                        this.kobo.rail_width,
                                    ));
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(self.render_kobo_canvas_stage(cx))
                            .when_some(self.render_kobo_timeline_bar(cx), |col, bar| col.child(bar))
                            .child(self.render_kobo_canvas_footer(cx)),
                    )
                    .when(inspector_open, |row| {
                        row.child(
                            div()
                                .id("kobo-inspector-resize-bar")
                                .test_support()
                                .flex_shrink_0()
                                .h_full()
                                .w(px(4.))
                                .bg(theme.title_bar)
                                .border_l_1()
                                .border_color(theme.border)
                                .hover(|s| s.bg(theme.primary.opacity(0.28)))
                                .cursor_col_resize()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                        if ev.click_count >= 2 {
                                            this.kobo.inspector_width = 320.0;
                                            this.kobo.active_resize = None;
                                            this.persist_config();
                                            cx.stop_propagation();
                                            cx.notify();
                                            return;
                                        }
                                        this.kobo.active_resize = Some((
                                            KoboResizeKind::Inspector,
                                            ev.position,
                                            this.kobo.inspector_width,
                                        ));
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(self.render_kobo_inspector_dock(cx))
                    }),
            )
    }

    /// Left vertical symbol-only Tool Rail (flat, explicit 3-category layout — ZERO hidden
    /// nested sub-tools! Resizable `52px` 1-col ↔ `82..104px` 2-col grid with `36×36` buttons).
    #[inline(never)]
    fn render_kobo_tool_rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let active_tool = self.kobo.tool;
        let two_col = self.kobo.rail_width >= 62.0;
        // Exact symmetric column width: 1-col = 3px + 34px + 3px = 40px;
        // 2-col = 3px + 34px + 2px + 34px + 3px = 76px (ZERO dead right-side whitespace!).
        let rail_w = if two_col { 76.0_f32 } else { 40.0_f32 };
        let filter = if two_col {
            KoboRailFilter::All
        } else {
            self.kobo.rail_filter
        };
        let split_on = self.kobo.split_wipe_enabled;
        let loupe_on = self.kobo.loupe_enabled;

        let tool_btn = |id: &'static str,
                        tool: KoboTool,
                        icon: Icon,
                        tip: &'static str,
                        cx: &mut Context<Self>| {
            let is_act = active_tool == tool;
            let hover_bg = if is_act {
                theme.primary.opacity(0.28)
            } else {
                theme.list_hover
            };
            div()
                .id(id)
                .test_support()
                .relative()
                .flex_shrink_0()
                .w(px(34.))
                .h(px(34.))
                .rounded(px(2.))
                .cursor_pointer()
                .bg(if is_act {
                    theme.primary.opacity(0.16)
                } else {
                    gpui_kit::transparent_black()
                })
                .hover(move |s| s.bg(hover_bg))
                .flex()
                .items_center()
                .justify_center()
                .tooltip(move |window, cx| build_tooltip(tip, window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_kobo_tool(tool, window, cx);
                }))
                .when(is_act, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(5.))
                            .bottom(px(5.))
                            .w(px(2.5))
                            .rounded_full()
                            .bg(theme.primary),
                    )
                })
                .child(icon.size(px(19.)).text_color(if is_act {
                    theme.primary
                } else {
                    theme.foreground.opacity(0.84)
                }))
        };

        // Category 1: Generative & Vision Studio
        let ai_group = div()
            .w_full()
            .flex()
            .when(two_col, |d| d.flex_row().flex_wrap().justify_start().gap(px(2.)))
            .when(!two_col, |d| d.flex_col().items_center().gap(px(1.)))
            .child(tool_btn(
                "kobo-rail-mask",
                KoboTool::Mask,
                Icon::new(IconName::Brush),
                "Inpaint — Generative Fill & Replace\nUse Add/Remove mask in options bar (or Alt+drag)",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-erase",
                KoboTool::Erase,
                Icon::new(IconName::Eraser),
                "Erase Object — Object Removal\nPaint over full object & cast shadow (0-prompt)",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-outpaint",
                KoboTool::Outpaint,
                Icon::new(IconName::Expand),
                "Outpaint — Expand Canvas\nDrag any edge or corner outward (Alt = symmetric)",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-edit",
                KoboTool::Edit,
                Icon::new(IconName::Pencil),
                "Image Edit — 1–4 Reference Images",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-pose",
                KoboTool::Pose,
                pose_icon(),
                "Subject Pose — 1–4 Reference Images",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-cutout",
                KoboTool::Cutout,
                Icon::new(IconName::Scissors),
                "Cutout — Isolate Subject with Transparency (BiRefNet)\nDrag box around subject or click Full Frame",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-upscale",
                KoboTool::Upscale,
                Icon::new(IconName::Scaling),
                "Upscale — Super-Resolution",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-vision",
                KoboTool::Vision,
                Icon::new(IconName::Eye),
                "Vision — Ask / Describe / Critique / Reverse-Prompt",
                cx,
            ));

        // Category 2: Local Finishing & Crop
        let local_group = div()
            .w_full()
            .flex()
            .when(two_col, |d| d.flex_row().flex_wrap().justify_start().gap(px(2.)))
            .when(!two_col, |d| d.flex_col().items_center().gap(px(1.)))
            .child(tool_btn(
                "kobo-rail-tone-color",
                KoboTool::ToneColor,
                Icon::new(IconName::Palette),
                "Tone & Color\nExposure · WB · Curve · Histogram · HSL · LUTs · Color-Match · Auto-Grade",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-detail-optics",
                KoboTool::DetailOptics,
                Icon::new(IconName::Aperture),
                "Detail & Optics\nClarity · Sharpen · Dehaze · Denoise · Grain · Vignette · Seam Blend",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-geometry",
                KoboTool::Geometry,
                Icon::new(IconName::Rotate3d),
                "Transform\n3D Pitch · Yaw · Roll · Scale · Skew · Shift · 4-Corner Pin · 90° Rotate/Flip",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-clone-stamp",
                KoboTool::CloneStamp,
                Icon::new(IconName::Stamp),
                "Clone Stamp\nAlt+Click to sample source · drag to paint",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-dodge-burn",
                KoboTool::DodgeBurn,
                Icon::new(IconName::Sun),
                "Dodge / Burn\nDrag to brighten · hold Alt to darken",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-soften-sharpen",
                KoboTool::SoftenSharpen,
                Icon::new(IconName::Feather),
                "Sharpen / Soften\nDrag to sharpen · hold Alt to soften",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-crop",
                KoboTool::Crop,
                Icon::new(IconName::Crop),
                "Crop Frame\nSaves non-destructive cropped copy",
                cx,
            ));

        // Category 3: Inspect (Pan · Split-Wipe · Magnifier Loupe)
        let inspect_group = div()
            .w_full()
            .flex()
            .when(two_col, |d| d.flex_row().flex_wrap().justify_start().gap(px(2.)))
            .when(!two_col, |d| d.flex_col().items_center().gap(px(1.)))
            .child(tool_btn(
                "kobo-rail-pan",
                KoboTool::Pan,
                Icon::new(IconName::Hand),
                "Hand / Pan & Zoom",
                cx,
            ))
            .child({
                let hover_bg = if split_on {
                    theme.primary.opacity(0.28)
                } else {
                    theme.list_hover
                };
                div()
                    .id("kobo-rail-split-wipe")
                    .test_support()
                    .relative()
                    .flex_shrink_0()
                    .w(px(34.))
                    .h(px(34.))
                    .rounded(px(2.))
                    .cursor_pointer()
                    .bg(if split_on {
                        theme.primary.opacity(0.16)
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(move |s| s.bg(hover_bg))
                    .flex()
                    .items_center()
                    .justify_center()
                    .tooltip(|window, cx| {
                        build_tooltip("Split-Wipe Before / After Divider", window, cx)
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.kobo_toggle_split_wipe(cx);
                    }))
                    .when(split_on, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top(px(5.))
                                .bottom(px(5.))
                                .w(px(2.5))
                                .rounded_full()
                                .bg(theme.primary),
                        )
                    })
                    .child(Icon::new(IconName::Columns2).size(px(19.)).text_color(if split_on {
                        theme.primary
                    } else {
                        theme.foreground.opacity(0.84)
                    }))
            })
            .child({
                let hover_bg = if loupe_on {
                    theme.primary.opacity(0.28)
                } else {
                    theme.list_hover
                };
                div()
                    .id("kobo-rail-loupe")
                    .test_support()
                    .relative()
                    .flex_shrink_0()
                    .w(px(34.))
                    .h(px(34.))
                    .rounded(px(2.))
                    .cursor_pointer()
                    .bg(if loupe_on {
                        theme.primary.opacity(0.16)
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(move |s| s.bg(hover_bg))
                    .flex()
                    .items_center()
                    .justify_center()
                    .tooltip(|window, cx| {
                        build_tooltip("100% Pixel Magnifier Loupe", window, cx)
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.kobo_toggle_loupe(cx);
                    }))
                    .when(loupe_on, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top(px(5.))
                                .bottom(px(5.))
                                .w(px(2.5))
                                .rounded_full()
                                .bg(theme.primary),
                        )
                    })
                    .child(Icon::new(IconName::ScanSearch).size(px(19.)).text_color(if loupe_on {
                        theme.primary
                    } else {
                        theme.foreground.opacity(0.84)
                    }))
            });

        let sep = || {
            div()
                .w(px(if two_col { 70. } else { 26. }))
                .h(px(1.))
                .bg(theme.border.opacity(0.75))
                .my(px(2.))
        };

        // Compact 1-col quick category filter cycler (`All` -> `Gen` -> `Fin`) — borderless flat bar toggle
        let filter_pill = (!two_col).then(|| {
            let (lbl, tip) = match self.kobo.rail_filter {
                KoboRailFilter::All => ("All", "Tool Rail: All tools — click to filter to Generative tools"),
                KoboRailFilter::Ai => ("Gen", "Tool Rail: Generative tools — click to filter to Finishing tools"),
                KoboRailFilter::Local => ("Fin", "Tool Rail: Finishing tools — click to show All tools"),
            };
            let is_filtered = self.kobo.rail_filter != KoboRailFilter::All;
            div()
                .id("kobo-rail-filter-chip")
                .test_support()
                .w(px(34.))
                .h(px(20.))
                .rounded(px(2.))
                .border_b_2()
                .border_color(if is_filtered {
                    theme.primary
                } else {
                    gpui_kit::transparent_black()
                })
                .bg(if is_filtered {
                    theme.primary.opacity(0.12)
                } else {
                    gpui_kit::transparent_black()
                })
                .hover(|s| s.bg(theme.list_hover).text_color(theme.foreground))
                .flex()
                .items_center()
                .justify_center()
                .text_base()
                .when(is_filtered, |d| d.font_semibold())
                .text_color(if is_filtered {
                    theme.primary
                } else {
                    theme.muted_foreground
                })
                .cursor_pointer()
                .tooltip(move |window, cx| build_tooltip(tip, window, cx))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.kobo.rail_filter = match this.kobo.rail_filter {
                        KoboRailFilter::All => KoboRailFilter::Ai,
                        KoboRailFilter::Ai => KoboRailFilter::Local,
                        KoboRailFilter::Local => KoboRailFilter::All,
                    };
                    cx.notify();
                }))
                .child(lbl)
        });

        div()
            .id("kobo-tool-rail")
            .test_support()
            .flex_shrink_0()
            .w(px(rail_w))
            .h_full()
            .py_1()
            .px(px(3.))
            .bg(theme.title_bar)
            .flex()
            .flex_col()
            .when(two_col, |d| d.items_start())
            .when(!two_col, |d| d.items_center())
            .justify_between()
            .gap(px(2.))
            .child(
                div()
                    .id("kobo-tool-rail-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .when(two_col, |d| d.items_start())
                    .when(!two_col, |d| d.items_center())
                    .gap_0p5()
                    .when_some(filter_pill, |col, fp| col.child(fp))
                    .when(matches!(filter, KoboRailFilter::All | KoboRailFilter::Ai), |col| {
                        col.child(ai_group)
                    })
                    .when(filter == KoboRailFilter::All, |col| col.child(sep()))
                    .when(matches!(filter, KoboRailFilter::All | KoboRailFilter::Local), |col| {
                        col.child(local_group)
                    })
                    .child(sep())
                    .child(inspect_group),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .when(two_col, |d| d.items_start())
                    .when(!two_col, |d| d.items_center())
                    .gap_1()
                    .child(
                        div()
                            .id("kobo-rail-exit")
                            .test_support()
                            .w(px(34.))
                            .h(px(34.))
                            .rounded(px(2.))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.list_hover))
                            .flex()
                            .items_center()
                            .justify_center()
                            .tooltip(|window, cx| {
                                build_tooltip("Return to Chat Workspace (Ctrl+Alt+K)", window, cx)
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.exit_kobo_mode(window, cx);
                            }))
                            .child(
                                Icon::new(IconName::ArrowLeft)
                                    .size(px(19.))
                                    .text_color(theme.foreground.opacity(0.84)),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// Pure Canvas Utility Bar (`32px` tall) — active tool readout on the left; Undo/Redo,
    /// Before/After, Checkerboard, and Session Switcher on the right.
    /// Zero tool-specific settings and zero duplicate Execute/Apply buttons live here; the
    /// Right Inspector (`kobo-inspector-action-card` / `kobo-finish-inspector`) owns 100% of
    /// active tool controls and the single Execute/Apply button.
    #[inline(never)]
    fn render_kobo_options_ribbon(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tool = self.kobo.tool;
        let has_img = self.kobo.path.is_some();
        let show_checker = self.kobo.show_checkerboard();
        let has_before = self.kobo.before_path.is_some();
        let showing_before = self.kobo.showing_before && has_before;
        let can_undo = self.kobo_can_undo();
        let can_redo = self.kobo_can_redo();
        let (nw, nh) = self.kobo.natural_size.unwrap_or((0, 0));

        let tool_name = match tool {
            KoboTool::Mask => "Inpaint",
            KoboTool::Erase => "Erase Object",
            KoboTool::Outpaint => "Outpaint",
            KoboTool::Crop => "Crop",
            KoboTool::Cutout => "Cutout",
            KoboTool::Edit => "Image Edit",
            KoboTool::Pose => "Subject Pose",
            KoboTool::Upscale => "Upscale",
            KoboTool::Vision => "Vision",
            KoboTool::ToneColor => "Tone & Color",
            KoboTool::DetailOptics => "Detail & Optics",
            KoboTool::Geometry => "Transform",
            KoboTool::CloneStamp => "Clone Stamp",
            KoboTool::DodgeBurn => "Dodge / Burn",
            KoboTool::SoftenSharpen => "Sharpen / Soften",
            KoboTool::Pan => "Inspect",
        };
        let detail_info = match tool {
            KoboTool::ToneColor
            | KoboTool::DetailOptics
            | KoboTool::Geometry
            | KoboTool::CloneStamp
            | KoboTool::DodgeBurn
            | KoboTool::SoftenSharpen => self.kobo.finish_recipe.summary(),
            KoboTool::Outpaint if nw > 0 && nh > 0 => {
                let pad = self.kobo.outpaint_pad;
                if pad.is_empty() {
                    format!("{nw}×{nh} · Drag edges or corners outward")
                } else {
                    let (tw, th) = pad.total_size(nw, nh);
                    format!("{nw}×{nh} → {tw}×{th}")
                }
            }
            KoboTool::Crop => self
                .kobo_crop_dimensions_px()
                .map(|(w, h)| format!("{w}×{h} px · Shift aspect · Alt center"))
                .unwrap_or_else(|| "Drag crop handles".to_string()),
            KoboTool::Mask | KoboTool::Erase => {
                let n = self.kobo.mask_strokes.len();
                if n == 0 {
                    "Paint mask on canvas · hold Alt to subtract".to_string()
                } else {
                    format!(
                        "{n} stroke{} · {:.0}px brush",
                        if n == 1 { "" } else { "s" },
                        self.kobo.brush_radius_px
                    )
                }
            }
            _ => {
                if has_img && nw > 0 && nh > 0 {
                    format!("{} · {nw}×{nh}", self.kobo.filename)
                } else if has_img {
                    self.kobo.filename.clone()
                } else {
                    "No image selected".to_string()
                }
            }
        };
        let has_seam = self
            .kobo
            .last_inpaint_seam_mask
            .as_ref()
            .is_some_and(|(ip, mp)| self.kobo.path.as_ref() == Some(ip) && mp.is_file());

        let left = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .flex_shrink_0()
                    .text_base()
                    .font_semibold()
                    .text_color(theme.foreground)
                    .child(tool_name),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .child(detail_info),
            )
            .when(has_seam && tool != KoboTool::DetailOptics, |row| {
                row.child(
                    div()
                        .id("kobo-opt-blend-seam-jump")
                        .test_support()
                        .flex_shrink_0()
                        .h(px(24.))
                        .px_1p5()
                        .rounded(px(2.))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.list_hover).text_color(theme.foreground))
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_base()
                        .font_medium()
                        .text_color(theme.primary)
                        .tooltip(|window, cx| {
                            build_tooltip(
                                "Jump to Detail & Optics → Seam Blend",
                                window,
                                cx,
                            )
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.set_kobo_tool(KoboTool::DetailOptics, window, cx);
                        }))
                        .child(Icon::new(IconName::Blend).size(px(14.)))
                        .child("Blend Seam"),
                )
            });

        // Right side: always-visible 2-tier Undo/Redo + calm borderless view toggles + spacious Session picker
        let mut right = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_1()
            .child(Self::render_ghost_icon_control(
                "kobo-undo-btn",
                IconName::RotateCcw,
                false,
                !can_undo,
                "Undo (Ctrl+Z) — undoes brush stroke or steps Pass Timeline back",
                cx.listener(|this, _, window, cx| {
                    this.kobo_undo(window, cx);
                }),
                &theme,
            ))
            .child(Self::render_ghost_icon_control(
                "kobo-redo-btn",
                IconName::RefreshCw,
                false,
                !can_redo,
                "Redo (Ctrl+Shift+Z) — redoes brush stroke or steps Pass Timeline forward",
                cx.listener(|this, _, window, cx| {
                    this.kobo_redo(window, cx);
                }),
                &theme,
            ))
            .child(div().w(px(1.)).h(px(16.)).bg(theme.border).mx_0p5());

        if has_before {
            right = right.child(Self::render_ghost_icon_control(
                "kobo-before-after-btn",
                IconName::Columns2,
                showing_before,
                false,
                if showing_before {
                    "Showing Before — click to view After"
                } else {
                    "Compare Before / After"
                },
                cx.listener(|this, _, _, cx| {
                    this.kobo.showing_before = !this.kobo.showing_before;
                    cx.notify();
                }),
                &theme,
            ));
        }

        right = right
            .child(Self::render_ghost_icon_control(
                "kobo-checkerboard-btn",
                IconName::Grid2x2Plus,
                show_checker,
                false,
                if show_checker {
                    "Hide transparency checkerboard"
                } else {
                    "Show transparency checkerboard"
                },
                cx.listener(move |this, _, _, cx| {
                    this.kobo.checkerboard_override = Some(!show_checker);
                    cx.notify();
                }),
                &theme,
            ))
            .child(div().w(px(1.)).h(px(16.)).bg(theme.border).mx_0p5())
            .child(div().w(px(172.)).min_w(px(120.)).max_w(px(240.)).child(self.render_picker_trigger(
                PickerKind::Session,
                "kobo-session-select",
                "Session (Alt+S)…",
                false,
                cx,
            )));

        div()
            .id("kobo-options-ribbon")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .h(px(34.))
            .px_2()
            .bg(theme.secondary.opacity(0.45))
            .border_b_1()
            .border_color(theme.border)
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_between()
            .gap_1()
            .child(left)
            .child(right)
            .into_any_element()
    }

    /// Formats a clean multi-line tooltip for any Kōbō Milestone Timeline tile:
    /// Line 1: `#N · <Op> (Tip)`
    /// Line 2: Prompt snippet (when present on the step or Origin PNG metadata)
    /// Line 3: Compact settings (workflow, strokes/pad/crop/refs/scale, seed, dimensions)
    /// Line 4+: Status (Suppressed / Stale) & interaction hint
    pub(crate) fn kobo_milestone_tooltip_text(
        &self,
        col: usize,
        node: &jinrai_core::MilestoneNode,
        is_hist: bool,
        in_active_lineage: bool,
    ) -> String {
        let clip_snippet = |raw: &str, max_chars: usize| -> String {
            let one_line: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut chars = one_line.chars();
            let taken: String = chars.by_ref().take(max_chars).collect();
            if chars.next().is_some() {
                format!("{taken}…")
            } else {
                taken
            }
        };

        let mut tip_lines = vec![format!(
            "#{} · {}{}",
            col,
            node.op.short_label(),
            if !is_hist { " (Tip)" } else { "" }
        )];

        if matches!(node.op, MilestoneOp::Origin) {
            let out_p = PathBuf::from(&node.output_path);
            let deck_it = self.resolve_deck_item_by_path(&out_p);
            let desc_it = self
                .prompt
                .session_images
                .iter()
                .find(|d| d.path == node.output_path);
            let origin_prompt = deck_it
                .as_ref()
                .map(|it| it.meta.prompt_text.trim())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    desc_it
                        .map(|d| d.prompt_text.trim())
                        .filter(|s| !s.is_empty())
                });
            if let Some(p) = origin_prompt {
                tip_lines.push(format!("\"{}\"", clip_snippet(p, 110)));
            }
            let mut meta_parts = Vec::new();
            if let Some(fname) = out_p.file_name().and_then(|n| n.to_str()) {
                meta_parts.push(fname.to_string());
            }
            if let Some(it) = deck_it.as_ref() {
                if !it.meta.workflow.trim().is_empty() {
                    meta_parts.push(it.meta.workflow.clone());
                }
                if it.meta.width > 0 && it.meta.height > 0 {
                    meta_parts.push(format!("{}×{}", it.meta.width, it.meta.height));
                }
                if let Some(seed) = it.meta.seed {
                    meta_parts.push(format!("seed {seed}"));
                }
            }
            if !meta_parts.is_empty() {
                tip_lines.push(meta_parts.join(" · "));
            }
        } else {
            if let Some(p) = node.op.prompt_text().map(str::trim).filter(|s| !s.is_empty()) {
                tip_lines.push(format!("\"{}\"", clip_snippet(p, 110)));
            }
            let settings = node.op.settings_summary();
            if !settings.is_empty() {
                tip_lines.push(settings);
            }
        }

        if node.suppressed {
            tip_lines.push("Suppressed (skipped on Replay)".to_string());
        } else if node.stale {
            tip_lines.push("Stale — ready to Replay".to_string());
        }
        if !in_active_lineage {
            tip_lines.push("Left-click to switch branch · Right-click for pass menu".to_string());
        } else {
            tip_lines.push("Right-click for pass menu".to_string());
        }
        tip_lines.join("\n")
    }

    /// Pure symbol-only Multi-Track Swimlanes Milestone Bar anchored above the bottom Canvas
    /// Viewport Bar:
    /// - Row 0 = active lineage (`26×26` icon tiles, zero text labels, rich hover tooltips)
    /// - Row 1..N = forked sibling swimlanes aligned under their parent column with crisp L-connectors
    /// - Vertical rollback marker right after active historic tile; clicking any tile on any lane
    ///   scrubs to it (historic -> Milestone Panel focus; newest tip -> Action Panel only!).
    #[inline(never)]
    fn render_kobo_timeline_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tl = self.kobo.timeline.as_ref()?;
        let lanes = tl.swimlane_rows();
        if lanes.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        let active_lineage = tl.active_lineage();
        let active_idx = tl.active_lineage_index();
        let active_lineage_ids: std::collections::HashSet<String> =
            active_lineage.iter().map(|n| n.id.clone()).collect();
        let active_upto_ids: std::collections::HashSet<String> = active_lineage
            .iter()
            .take(active_idx + 1)
            .map(|n| n.id.clone())
            .collect();
        let stale_count = tl.stale_replay_chain().len();
        let replay_busy = self.comfy.busy || !self.kobo.replay_queue.is_empty();
        let show_bar_replay_icon = stale_count > 0 && !self.kobo.milestone_panel_active;

        let op_icon = |op: &MilestoneOp| -> Icon {
            if op.is_erase_op() {
                return Icon::new(IconName::Eraser);
            }
            match op {
                MilestoneOp::Origin => Icon::new(IconName::Image),
                MilestoneOp::Crop { .. } => Icon::new(IconName::Crop),
                MilestoneOp::Finish { .. } => Icon::new(IconName::SlidersHorizontal),
                MilestoneOp::Inpaint { .. } => Icon::new(IconName::Brush),
                MilestoneOp::Outpaint { .. } => Icon::new(IconName::Expand),
                MilestoneOp::Cutout { .. } => Icon::new(IconName::Scissors),
                MilestoneOp::Edit { .. } => Icon::new(IconName::Pencil),
                MilestoneOp::Pose { .. } => pose_icon(),
                MilestoneOp::Upscale { .. } => Icon::new(IconName::Scaling),
            }
        };

        let mut tracks_col = div()
            .id("kobo-timeline-swimlanes")
            .test_support()
            .flex()
            .flex_col()
            .gap_1();

        for (lane_idx, lane) in lanes.iter().enumerate() {
            let mut row = div()
                .id(SharedString::from(format!("kobo-timeline-lane-{lane_idx}")))
                .test_support()
                .flex()
                .items_center()
                .h(px(26.));

            // Indented L-branch connector for forked swimlanes (aligned to exact parent column!)
            if let Some(pcol) = lane.fork_from_col {
                if pcol > 0 {
                    row = row.child(
                        div()
                            .flex_shrink_0()
                            .w(px(pcol as f32 * 36.0))
                            .h(px(26.)),
                    );
                }
                let fork_conn_active = lane
                    .nodes
                    .first()
                    .is_some_and(|n| active_upto_ids.contains(&n.id));
                let fork_conn_col = if fork_conn_active {
                    theme.primary.opacity(0.65)
                } else {
                    theme.border
                };
                // 36px fork drop cell: vertical stroke at x=13 (parent tile center) down to y=13,
                // then horizontal stroke right to x=36 into the first forked tile!
                row = row.child(
                    div()
                        .relative()
                        .flex_shrink_0()
                        .w(px(36.))
                        .h(px(26.))
                        .child(
                            div()
                                .absolute()
                                .left(px(12.5))
                                .top(px(-4.))
                                .w(px(1.5))
                                .h(px(17.5))
                                .bg(fork_conn_col),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(px(12.5))
                                .top(px(12.5))
                                .w(px(23.5))
                                .h(px(1.5))
                                .bg(fork_conn_col),
                        ),
                );
            }

            for (offset, node) in lane.nodes.iter().enumerate() {
                let col = lane.start_col + offset;
                let is_active = node.id == tl.active_node_id;
                let is_hist = tl.is_historic(&node.id);
                let in_active_lineage = active_lineage_ids.contains(&node.id);
                let in_active_upto = active_upto_ids.contains(&node.id);
                let after_rollback = in_active_lineage && !in_active_upto;
                let nid = node.id.clone();

                if offset > 0 {
                    let conn_active = in_active_upto;
                    row = row.child(
                        div()
                            .flex_shrink_0()
                            .w(px(10.))
                            .h(px(26.))
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .w_full()
                                    .h(px(1.5))
                                    .bg(if conn_active {
                                        theme.primary.opacity(0.6)
                                    } else {
                                        theme.border
                                    }),
                            ),
                    );
                }

                let tile_bg = if is_active {
                    theme.primary.opacity(0.20)
                } else if node.suppressed {
                    theme.secondary.opacity(0.20)
                } else if in_active_lineage {
                    theme.secondary.opacity(0.55)
                } else {
                    theme.secondary.opacity(0.32)
                };
                let tile_border = if is_active {
                    theme.primary
                } else if node.stale && !node.suppressed {
                    theme.warning
                } else if in_active_upto {
                    theme.primary.opacity(0.45)
                } else {
                    theme.border
                };

                let tip_text =
                    self.kobo_milestone_tooltip_text(col, node, is_hist, in_active_lineage);
                let nid_ctx = node.id.clone();

                let tile_id = if lane_idx == 0 {
                    SharedString::from(format!("kobo-milestone-pill-{offset}"))
                } else {
                    SharedString::from(format!("kobo-milestone-tile-{lane_idx}-{offset}"))
                };

                let mut tile = div()
                    .id(tile_id)
                    .test_support()
                    .relative()
                    .cursor_pointer()
                    .flex_shrink_0()
                    .w(px(26.))
                    .h(px(26.))
                    .rounded_sm()
                    .bg(tile_bg)
                    .border_1()
                    .border_color(tile_border)
                    .hover(|s| s.border_color(theme.primary))
                    .when(after_rollback || node.suppressed || !in_active_lineage, |d| {
                        d.opacity(if node.suppressed { 0.42 } else { 0.65 })
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .tooltip(move |window, cx| build_tooltip(&tip_text, window, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.kobo_timeline_scrub(&nid, window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            this.open_kobo_milestone_context_menu(
                                nid_ctx.clone(),
                                ev.position,
                                cx,
                            );
                            cx.stop_propagation();
                        }),
                    )
                    .child(op_icon(&node.op).size(px(14.)).text_color(if is_active {
                        theme.primary
                    } else if node.stale && !node.suppressed {
                        theme.warning
                    } else {
                        theme.foreground
                    }));

                if node.stale && !node.suppressed {
                    tile = tile.child(
                        div()
                            .absolute()
                            .top(px(2.))
                            .right(px(2.))
                            .w(px(5.))
                            .h(px(5.))
                            .rounded_full()
                            .bg(theme.warning),
                    );
                }

                row = row.child(tile);

                // Vertical rollback bar right after the active historic milestone on ANY swimlane!
                if is_active && is_hist {
                    row = row.child(
                        div()
                            .id("kobo-timeline-rollback-bar")
                            .test_support()
                            .w(px(2.5))
                            .h(px(20.))
                            .ml(px(3.))
                            .rounded_full()
                            .bg(theme.primary),
                    );
                }
            }

            tracks_col = tracks_col.child(row);
        }

        Some(
            div()
                .id("kobo-timeline-bar")
                .test_support()
                .flex_shrink_0()
                .w_full()
                .min_h(px(34.))
                .max_h(px(108.))
                .px_3()
                .py_1()
                .bg(theme.secondary.opacity(0.32))
                .border_t_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .id("kobo-timeline-scroll")
                        .flex_1()
                        .min_w_0()
                        .max_h(px(100.))
                        .overflow_scroll()
                        .track_scroll(&self.kobo.timeline_scroll)
                        .child(tracks_col),
                )
                .when(show_bar_replay_icon, |row| {
                    row.child(
                        Button::new("kobo-timeline-replay-btn")
                            .primary()
                            .xsmall()
                            .icon(Icon::new(IconName::Play))
                            .tooltip(format!(
                                "Replay {stale_count} stale downstream pass(es) in ComfyUI"
                            ))
                            .disabled(replay_busy)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.kobo_timeline_replay_downstream(cx);
                            })),
                    )
                })
                .into_any_element(),
        )
    }

    /// Sleek bottom Canvas Viewport Bar (anchored below the center canvas — info on left, Zoom/Fit on right).
    #[inline(never)]
    fn render_kobo_canvas_footer(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let zoom_label = if self.kobo.zoom <= 1.001 {
            "Fit".to_string()
        } else {
            format!("{}%", (self.kobo.zoom * 100.0).round() as u32)
        };
        let meta_info = if self.kobo.path.is_some() {
            match self.kobo.natural_size {
                Some((nw, nh)) if nw > 0 && nh > 0 => format!("{}  ·  {nw}×{nh}", self.kobo.filename),
                _ => self.kobo.filename.clone(),
            }
        } else {
            "No image loaded".to_string()
        };

        let status_raw = self.status_text.trim().to_string();
        let status_low = status_raw.to_ascii_lowercase();
        let status_is_err = status_low.contains("error")
            || status_low.contains("failed")
            || status_low.contains("unavailable")
            || status_low.contains("cannot ")
            || status_low.contains("offline")
            || status_low.contains("locked");
        let status_is_busy = self.comfy.busy || self.llm.busy || self.kobo.enhancing_prompt;
        let status_color = if status_is_err {
            theme.danger
        } else if status_is_busy {
            theme.primary
        } else {
            theme.muted_foreground
        };

        div()
            .id("kobo-canvas-footer")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .min_h(px(26.))
            .px_2()
            .py_0p5()
            .bg(theme.title_bar)
            .border_t_1()
            .border_color(theme.border)
            .flex()
            .items_center()
            .justify_between()
            .gap_1p5()
            .child(
                div()
                    .flex_shrink_0()
                    .max_w(px(460.))
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .child(meta_info),
            )
            .child(
                div()
                    .id("kobo-status-strip")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .text_base()
                    .text_color(status_color)
                    .truncate()
                    .when(!status_raw.is_empty(), |d| {
                        let tip = status_raw.clone();
                        d.tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tip.clone())
                                .build(window, cx)
                        })
                    })
                    .child(status_raw),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(Self::render_ghost_icon_control(
                        "kobo-zoom-out-btn",
                        IconName::ZoomOut,
                        false,
                        false,
                        "Zoom Out (Ctrl+-)",
                        cx.listener(|this, _, _, cx| {
                            this.kobo_zoom_at(1.0 / 1.25, None, cx);
                        }),
                        &theme,
                    ))
                    .child(
                        div()
                            .id("kobo-zoom-label")
                            .test_support()
                            .min_w(px(48.))
                            .h(px(24.))
                            .px_1p5()
                            .rounded(px(2.))
                            .bg(theme.secondary.opacity(0.42))
                            .hover(|s| s.bg(theme.primary.opacity(0.14)))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_base()
                            .text_color(theme.foreground)
                            .tooltip(|window, cx| {
                                build_tooltip(
                                    "Scroll wheel to zoom · Click to reset to Fit",
                                    window,
                                    cx,
                                )
                            })
                            .on_scroll(cx.listener(|this, ev: &ScrollEvent, window, cx| {
                                if let Some(dir) = kobo_wheel_step_dir(ev, window) {
                                    let factor = if dir > 0.0 { 1.15 } else { 1.0 / 1.15 };
                                    this.kobo_zoom_at(factor, None, cx);
                                }
                                cx.stop_propagation();
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.kobo_reset_fit(cx);
                            }))
                            .child(zoom_label),
                    )
                    .child(Self::render_ghost_icon_control(
                        "kobo-zoom-in-btn",
                        IconName::ZoomIn,
                        false,
                        false,
                        "Zoom In (Ctrl+=)",
                        cx.listener(|this, _, _, cx| {
                            this.kobo_zoom_at(1.25, None, cx);
                        }),
                        &theme,
                    ))
                    .child(Self::render_ghost_icon_control(
                        "kobo-zoom-fit-btn",
                        IconName::Frame,
                        false,
                        false,
                        "Fit to Canvas (Ctrl+0)",
                        cx.listener(|this, _, _, cx| {
                            this.kobo_reset_fit(cx);
                        }),
                        &theme,
                    ))
                    .child(div().w(px(1.)).h(px(16.)).bg(theme.border).mx_0p5())
                    .child({
                        let exp_open = self.kobo.export_popover_open;
                        let exp_bounds = self.kobo.export_trigger_bounds.clone();
                        div()
                            .flex_shrink_0()
                            .on_prepaint(move |b, _, _| exp_bounds.set(b))
                            .child(Self::render_ghost_icon_control(
                                "kobo-export-btn",
                                IconName::Download,
                                exp_open,
                                self.kobo.path.is_none(),
                                "Export Image (PNG · WebP · JPEG · Resize · Strip Metadata)",
                                cx.listener(|this, _, _, cx| {
                                    this.kobo.export_popover_open = !this.kobo.export_popover_open;
                                    if this.kobo.export_popover_open {
                                        this.kobo.sliders_popover_open = false;
                                        this.overlays.active_picker = None;
                                    }
                                    cx.notify();
                                }),
                                &theme,
                            ))
                    }),
            )
            .into_any_element()
    }

    /// Smart context-aware OS cursor style for Kōbō's canvas stage:
    /// - Hides the OS arrow (`CursorStyle::None`) ONLY when a custom brush cursor is actively
    ///   rendered over the image (`Mask`, `Erase`, `Retouch` inside image bounds, not viewing
    ///   Before, no overlay open, and not Alt-picking a Clone Stamp source).
    /// - Restores the OS Arrow immediately in the pasteboard margin, while viewing Before,
    ///   when an overlay/popover is open, or on idle passive tools at 100% zoom.
    /// - Uses native OS precision cursors where they are clearest: `Crosshair` (Eyedropper,
    ///   Cutout, Crop new-marquee, Clone Stamp Alt-pick), `Resize*` (Crop/Outpaint handles,
    ///   Split-Wipe), and `OpenHand`/`ClosedHand` (zoomed pan / Crop move).
    pub(crate) fn kobo_canvas_cursor_style(&self) -> gpui_kit::gpui::CursorStyle {
        use gpui_kit::gpui::CursorStyle;

        let overlay_open = self.overlays.active_picker.is_some()
            || self.overlays.image_context_menu.is_some()
            || self.overlays.kobo_milestone_context_menu.is_some()
            || self.kobo.sliders_popover_open
            || self.kobo.export_popover_open
            || self.kobo.vision_reader_open;
        if overlay_open {
            return CursorStyle::Arrow;
        }
        if self.kobo.split_wipe_dragging {
            return CursorStyle::ResizeColumn;
        }
        if self.kobo.drag.is_some() {
            return CursorStyle::ClosedHand;
        }

        let tool = self.kobo.tool;
        let showing_before = self.kobo.showing_before && self.kobo.before_path.is_some();

        match tool {
            KoboTool::Outpaint => {
                let handle = self
                    .kobo
                    .outpaint_drag
                    .map(|d| d.handle)
                    .or(self.kobo.outpaint_hover_handle);
                match handle {
                    Some(OutpaintDragHandle::E | OutpaintDragHandle::W) => {
                        CursorStyle::ResizeColumn
                    }
                    Some(OutpaintDragHandle::N | OutpaintDragHandle::S) => CursorStyle::ResizeRow,
                    Some(OutpaintDragHandle::NW | OutpaintDragHandle::SE) => {
                        CursorStyle::ResizeUpLeftDownRight
                    }
                    Some(OutpaintDragHandle::NE | OutpaintDragHandle::SW) => {
                        CursorStyle::ResizeUpRightDownLeft
                    }
                    None => {
                        if self.kobo.zoom > 1.001 {
                            CursorStyle::OpenHand
                        } else {
                            CursorStyle::Arrow
                        }
                    }
                }
            }
            KoboTool::Crop => {
                let handle = self
                    .kobo
                    .crop_drag
                    .map(|d| d.handle)
                    .or(self.kobo.crop_hover_handle);
                match handle {
                    Some(CropDragHandle::E | CropDragHandle::W) => CursorStyle::ResizeColumn,
                    Some(CropDragHandle::N | CropDragHandle::S) => CursorStyle::ResizeRow,
                    Some(CropDragHandle::NW | CropDragHandle::SE) => {
                        CursorStyle::ResizeUpLeftDownRight
                    }
                    Some(CropDragHandle::NE | CropDragHandle::SW) => {
                        CursorStyle::ResizeUpRightDownLeft
                    }
                    Some(CropDragHandle::Move) => {
                        if self.kobo.crop_drag.is_some() {
                            CursorStyle::ClosedHand
                        } else {
                            CursorStyle::OpenHand
                        }
                    }
                    Some(CropDragHandle::NewMarquee) | None => CursorStyle::Crosshair,
                }
            }
            KoboTool::Geometry if !showing_before => {
                let active_h = self
                    .kobo
                    .transform_drag
                    .as_ref()
                    .map(|d| (d.handle, true, d.start_ctrl))
                    .or_else(|| {
                        self.kobo
                            .transform_hover_handle
                            .map(|h| (h, false, false))
                    });
                match active_h {
                    Some((
                        TransformDragHandle::Orbit3d
                        | TransformDragHandle::Roll
                        | TransformDragHandle::Shift,
                        dragging,
                        _,
                    )) => {
                        if dragging {
                            CursorStyle::ClosedHand
                        } else {
                            CursorStyle::OpenHand
                        }
                    }
                    Some((TransformDragHandle::Corner(_), _, true)) => CursorStyle::Crosshair,
                    Some((TransformDragHandle::Corner(0 | 2), _, false)) => {
                        CursorStyle::ResizeUpLeftDownRight
                    }
                    Some((TransformDragHandle::Corner(_), _, false)) => {
                        CursorStyle::ResizeUpRightDownLeft
                    }
                    Some((TransformDragHandle::Edge(0 | 2), _, _)) => CursorStyle::ResizeRow,
                    Some((TransformDragHandle::Edge(_), _, _)) => CursorStyle::ResizeColumn,
                    None => {
                        if self.kobo.zoom > 1.001 {
                            CursorStyle::OpenHand
                        } else {
                            CursorStyle::Arrow
                        }
                    }
                }
            }
            _ if self.kobo.finish_eyedropper_active || tool == KoboTool::Cutout => {
                CursorStyle::Crosshair
            }
            KoboTool::Mask | KoboTool::Erase => {
                if !showing_before
                    && (self.kobo.mask_painting || self.kobo.brush_cursor_img_pos.is_some())
                {
                    CursorStyle::None
                } else {
                    CursorStyle::Arrow
                }
            }
            KoboTool::CloneStamp | KoboTool::DodgeBurn | KoboTool::SoftenSharpen => {
                if !showing_before
                    && tool == KoboTool::CloneStamp
                    && self.prompt.alt_held
                    && !self.kobo.retouch_painting
                {
                    CursorStyle::Crosshair
                } else if !showing_before
                    && (self.kobo.retouch_painting || self.kobo.retouch_cursor_img_pos.is_some())
                {
                    CursorStyle::None
                } else {
                    CursorStyle::Arrow
                }
            }
            _ => {
                if self.kobo.zoom > 1.001 {
                    CursorStyle::OpenHand
                } else {
                    CursorStyle::Arrow
                }
            }
        }
    }

    /// Center Interactive Canvas Stage (checkerboard + image + Mask / Outpaint / Crop vector overlays).
    #[inline(never)]
    fn render_kobo_canvas_stage(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(active_path) = self.kobo.path.clone() else {
            return div()
                .id("kobo-canvas-stage")
                .test_support()
                .flex_1()
                .min_w_0()
                .h_full()
                .bg(theme.secondary.opacity(0.25))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .child(Icon::new(IconName::PencilSparkles).large().text_color(theme.muted_foreground))
                .child(
                    div()
                        .text_base()
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child("Kōbō (工房) Media Canvas"),
                )
                .child(
                    div()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child("Render an image in Chat, pick one from the Gallery, or import image files."),
                )
                .child(
                    Button::new("kobo-empty-import-btn")
                        .primary()
                        .large()
                        .h(px(30.))
                        .px_3()
                        .icon(Icon::new(IconName::Plus))
                        .label("Import Images…")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.prompt_import_images_to_gallery(window, cx);
                        })),
                )
                .into_any_element();
        };

        let tool = self.kobo.tool;
        let showing_before = self.kobo.showing_before && self.kobo.before_path.is_some();
        let display_path = if showing_before {
            self.kobo.before_path.clone().unwrap_or(active_path.clone())
        } else {
            active_path.clone()
        };
        let show_checker = self.kobo.show_checkerboard();
        let stage_bounds_cell = self.kobo.stage_bounds.clone();
        let bounds = self.kobo.stage_bounds.get();
        let stage_w: f32 = bounds.size.width.into();
        let stage_h: f32 = bounds.size.height.into();
        let has_measured_stage = stage_w > 20.0 && stage_h > 20.0;
        let natural_size = self.kobo.natural_size;
        let (img_left, img_top, disp_w, disp_h) = Self::kobo_image_disp_rect(&self.kobo);

        let live_finish_img = if !showing_before {
            self.kobo.finish_preview_image.clone()
        } else {
            None
        };
        let mask_tex_img = if self.kobo.is_mask_tool() && !showing_before {
            self.kobo.mask_preview_image.clone()
        } else {
            None
        };
        let split_wipe_active = self.kobo.split_wipe_enabled
            && !showing_before
            && has_measured_stage
            && (live_finish_img.is_some() || self.kobo.before_path.is_some());
        let split_ratio = self.kobo.split_wipe_ratio.clamp(0.04, 0.96);
        let split_x_in_img = (disp_w * split_ratio).round();
        let split_before_path = if live_finish_img.is_some() {
            active_path.clone()
        } else {
            self.kobo.before_path.clone().unwrap_or(active_path.clone())
        };
        let brush_radius_px = self.kobo.brush_radius_px;
        let mask_sub_mode = self.kobo_effective_mask_subtract_mode();
        let kobo_overlay_open = self.overlays.active_picker.is_some()
            || self.overlays.image_context_menu.is_some()
            || self.overlays.kobo_milestone_context_menu.is_some()
            || self.kobo.sliders_popover_open
            || self.kobo.export_popover_open
            || self.kobo.vision_reader_open;
        let local_brush_alt = self.prompt.alt_held;
        let clone_source_pick = tool == KoboTool::CloneStamp
            && local_brush_alt
            && !self.kobo.retouch_painting;
        let brush_cursor = if showing_before || kobo_overlay_open {
            None
        } else {
            self.kobo.brush_cursor_img_pos
        };
        let retouch_cursor = if self.kobo.is_local_brush_tool()
            && !showing_before
            && !kobo_overlay_open
            && !clone_source_pick
        {
            self.kobo.retouch_cursor_img_pos
        } else {
            None
        };
        let retouch_radius_px = self.kobo.retouch_radius_px;
        let retouch_clone_src = (tool == KoboTool::CloneStamp)
            .then_some(self.kobo.retouch_clone_source)
            .flatten();
        let outpaint_pad = self.kobo.outpaint_pad;
        let outpaint_active_handle = self
            .kobo
            .outpaint_drag
            .map(|d| d.handle)
            .or(self.kobo.outpaint_hover_handle);
        let cutout_drag = self.kobo.cutout_drag;
        let crop_rect = self.kobo.crop_rect;
        let crop_dragging = self.kobo.crop_drag.is_some();
        let crop_active_handle = self
            .kobo
            .crop_drag
            .map(|d| d.handle)
            .or(self.kobo.crop_hover_handle);
        let transform_geom = (tool == KoboTool::Geometry && !showing_before && has_measured_stage)
            .then(|| self.kobo_transform_stage_geometry())
            .flatten();
        let transform_quad_norm =
            (tool == KoboTool::Geometry && !showing_before && has_measured_stage).then(|| {
                let (nw, nh) = natural_size.unwrap_or((1024, 1024));
                compute_transform_quad(nw, nh, &self.kobo.finish_recipe)
            });
        let transform_active_handle = self
            .kobo
            .transform_drag
            .as_ref()
            .map(|d| d.handle)
            .or(self.kobo.transform_hover_handle);
        let transform_pitch_yaw = (
            self.kobo.finish_recipe.keystone_v,
            self.kobo.finish_recipe.keystone_h,
        );
        let transform_corner_pinned = self
            .kobo
            .finish_recipe
            .corner_offsets
            .map(|(dx, dy)| dx.abs() > 1e-4 || dy.abs() > 1e-4);
        let transform_hud = self
            .kobo
            .transform_drag
            .as_ref()
            .map(|d| d.hud_label.clone())
            .filter(|s| !s.is_empty());
        let primary = theme.primary;

        let stage_img = if has_measured_stage {
            if split_wipe_active {
                let after_el = if let Some(ref fin_tex) = live_finish_img {
                    img(fin_tex.clone())
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .w(px(disp_w))
                        .h(px(disp_h))
                        .object_fit(gpui_kit::gpui::ObjectFit::Contain)
                        .into_any_element()
                } else {
                    img(active_path.clone())
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .w(px(disp_w))
                        .h(px(disp_h))
                        .object_fit(gpui_kit::gpui::ObjectFit::Contain)
                        .into_any_element()
                };
                div()
                    .id("kobo-split-wipe-container")
                    .test_support()
                    .absolute()
                    .left(px(img_left))
                    .top(px(img_top))
                    .w(px(disp_w))
                    .h(px(disp_h))
                    .overflow_hidden()
                    // Right / Full layer: AFTER
                    .child(after_el)
                    // Left clipped layer: BEFORE
                    .child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .top(px(0.))
                            .w(px(split_x_in_img))
                            .h(px(disp_h))
                            .overflow_hidden()
                            .child(
                                img(split_before_path.clone())
                                    .absolute()
                                    .left(px(0.))
                                    .top(px(0.))
                                    .w(px(disp_w))
                                    .h(px(disp_h))
                                    .object_fit(gpui_kit::gpui::ObjectFit::Contain),
                            ),
                    )
                    // Crisp draggable vertical divider handle
                    .child(
                        div()
                            .id("kobo-split-wipe-handle")
                            .test_support()
                            .absolute()
                            .left(px((split_x_in_img - 8.0).max(0.0)))
                            .top(px(0.))
                            .w(px(16.))
                            .h(px(disp_h))
                            .cursor_col_resize()
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                    this.kobo.split_wipe_dragging = true;
                                    this.kobo_split_wipe_update_from_pos(ev.position, cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .child(div().w(px(2.)).h_full().bg(gpui_kit::white().opacity(0.92)))
                            .child(
                                div()
                                    .absolute()
                                    .w(px(20.))
                                    .h(px(28.))
                                    .rounded_full()
                                    .bg(theme.background.opacity(0.92))
                                    .border_1()
                                    .border_color(theme.primary)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        Icon::new(IconName::Columns2)
                                            .size(px(12.))
                                            .text_color(theme.primary),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_2()
                            .left_2()
                            .px_1p5()
                            .py(px(1.))
                            .rounded_sm()
                            .bg(theme.background.opacity(0.82))
                            .text_base()
                            .text_color(theme.foreground)
                            .child("Before"),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_2()
                            .right_2()
                            .px_1p5()
                            .py(px(1.))
                            .rounded_sm()
                            .bg(theme.background.opacity(0.82))
                            .text_base()
                            .text_color(theme.primary)
                            .child("After"),
                    )
                    .into_any_element()
            } else if let Some(ref fin_tex) = live_finish_img {
                img(fin_tex.clone())
                    .absolute()
                    .left(px(img_left))
                    .top(px(img_top))
                    .w(px(disp_w))
                    .h(px(disp_h))
                    .object_fit(gpui_kit::gpui::ObjectFit::Contain)
                    .into_any_element()
            } else {
                img(display_path.clone())
                    .absolute()
                    .left(px(img_left))
                    .top(px(img_top))
                    .w(px(disp_w))
                    .h(px(disp_h))
                    .object_fit(gpui_kit::gpui::ObjectFit::Contain)
                    .into_any_element()
            }
        } else if let Some(ref fin_tex) = live_finish_img {
            img(fin_tex.clone())
                .size_full()
                .object_fit(gpui_kit::gpui::ObjectFit::Contain)
                .into_any_element()
        } else {
            img(display_path.clone())
                .size_full()
                .object_fit(gpui_kit::gpui::ObjectFit::Contain)
                .into_any_element()
        };

        // Single GPU mask texture layer (replaces emitting hundreds of GPUI quads per frame!)
        let mask_gpu_layer = mask_tex_img.filter(|_| has_measured_stage).map(|tex| {
            img(tex)
                .absolute()
                .left(px(img_left))
                .top(px(img_top))
                .w(px(disp_w))
                .h(px(disp_h))
                .object_fit(gpui_kit::gpui::ObjectFit::Fill)
                .into_any_element()
        });

        // Single cached GPU checkerboard image layer (replaces up to 57,600 per-frame quads!)
        let checkerboard_layer = show_checker.then(|| {
            if let Some(ref cb_tex) = self.kobo.checkerboard_tile_image {
                if has_measured_stage {
                    img(cb_tex.clone())
                        .absolute()
                        .left(px(img_left))
                        .top(px(img_top))
                        .w(px(disp_w))
                        .h(px(disp_h))
                        .object_fit(gpui_kit::gpui::ObjectFit::Cover)
                        .into_any_element()
                } else {
                    img(cb_tex.clone())
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(gpui_kit::gpui::ObjectFit::Cover)
                        .into_any_element()
                }
            } else {
                div().into_any_element()
            }
        });

        // 100% Pixel Magnifier Loupe floating viewport when `loupe_enabled` is ON
        let loupe_overlay = (self.kobo.loupe_enabled && has_measured_stage)
            .then(|| {
                let (lx, ly) = self.kobo.loupe_cursor_img_pos?;
                let (nw, nh) = natural_size?;
                if nw == 0 || nh == 0 {
                    return None;
                }
                let box_sz = (stage_w.min(stage_h) * 0.36).clamp(180.0, 268.0);
                let off_x = -(lx - box_sz * 0.5);
                let off_y = -(ly - box_sz * 0.5);
                let loupe_img_el = if let Some(ref fin_tex) = live_finish_img {
                    img(fin_tex.clone())
                        .absolute()
                        .left(px(off_x))
                        .top(px(off_y))
                        .w(px(nw as f32))
                        .h(px(nh as f32))
                        .object_fit(gpui_kit::gpui::ObjectFit::Fill)
                        .into_any_element()
                } else {
                    img(display_path.clone())
                        .absolute()
                        .left(px(off_x))
                        .top(px(off_y))
                        .w(px(nw as f32))
                        .h(px(nh as f32))
                        .into_any_element()
                };
                Some(
                    div()
                        .id("kobo-pixel-loupe")
                        .test_support()
                        .absolute()
                        .top_3()
                        .right_3()
                        .w(px(box_sz))
                        .h(px(box_sz))
                        .rounded_lg()
                        .overflow_hidden()
                        .bg(theme.background)
                        .border_2()
                        .border_color(theme.primary)
                        .shadow_lg()
                        .child(loupe_img_el)
                        .child(
                            div()
                                .absolute()
                                .left(px(box_sz * 0.5 - 7.0))
                                .top(px(box_sz * 0.5 - 0.5))
                                .w(px(14.))
                                .h(px(1.))
                                .bg(gpui_kit::white().opacity(0.88)),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(px(box_sz * 0.5 - 0.5))
                                .top(px(box_sz * 0.5 - 7.0))
                                .w(px(1.))
                                .h(px(14.))
                                .bg(gpui_kit::white().opacity(0.88)),
                        )
                        .child(
                            div()
                                .absolute()
                                .bottom_1()
                                .left_1p5()
                                .px_1p5()
                                .rounded_sm()
                                .bg(theme.background.opacity(0.84))
                                .text_base()
                                .text_color(theme.primary)
                                .child(format!("100% · {:.0}, {:.0}", lx, ly)),
                        )
                        .into_any_element(),
                )
            })
            .flatten();

        let needs_overlay = !showing_before
            && has_measured_stage
            && matches!(
                tool,
                KoboTool::Mask
                    | KoboTool::Erase
                    | KoboTool::Outpaint
                    | KoboTool::Crop
                    | KoboTool::Cutout
                    | KoboTool::Geometry
                    | KoboTool::CloneStamp
                    | KoboTool::DodgeBurn
                    | KoboTool::SoftenSharpen
            );
        let canvas_overlay = needs_overlay.then(|| {
            let (nw, nh) = natural_size.unwrap_or((1024, 1024));
            let nw_f = nw.max(1) as f32;
            let nh_f = nh.max(1) as f32;
            let scrim_col = gpui_kit::black().opacity(0.58);
            let guide_col = gpui_kit::white().opacity(0.38);
            gpui_kit::canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    let ox: f32 = b.origin.x.into();
                    let oy: f32 = b.origin.y.into();
                    let ix = ox + img_left;
                    let iy = oy + img_top;
                    let sx = disp_w / nw_f;
                    let sy = disp_h / nh_f;
                    match tool {
                        KoboTool::Geometry => {
                            // Unified 2D/3D Transform Quad + Perspective 3×3 Grid +
                            // 4 Corner Scale/Pin Handles + 4 Edge Pitch/Yaw/Skew Handles +
                            // Top Roll Lollipop Knob + Center 3D Orbit Puck!
                            if let (Some((verts, mids, center, roll_pt, hx, hy)), Some(q_norm)) =
                                (transform_geom, transform_quad_norm)
                            {
                                let dark_halo = gpui_kit::hsla(0.0, 0.0, 0.06, 0.85);
                                let bright_stroke = gpui_kit::hsla(0.0, 0.0, 1.0, 0.92);
                                let icx = ix + hx;
                                let icy = iy + hy;
                                let to_win = |p: (f32, f32)| point(px(ox + p.0), px(oy + p.1));

                                // 1. Perspective-projected interior 3×3 grid + center crosshair
                                if let Some(h_fwd) = solve_unit_to_quad_homography(&q_norm) {
                                    let proj = |u: f32, v: f32| {
                                        let (nx, ny) = project_homography_point(&h_fwd, u, v);
                                        point(px(ox + icx + nx * hx), px(oy + icy + ny * hy))
                                    };
                                    for &t in &[-1.0_f32 / 3.0, 1.0_f32 / 3.0] {
                                        let mut vl = gpui_kit::PathBuilder::stroke(px(1.0));
                                        vl.move_to(proj(t, -1.0));
                                        vl.line_to(proj(t, 1.0));
                                        if let Ok(p) = vl.build() {
                                            window.paint_path(p, guide_col);
                                        }
                                        let mut hl = gpui_kit::PathBuilder::stroke(px(1.0));
                                        hl.move_to(proj(-1.0, t));
                                        hl.line_to(proj(1.0, t));
                                        if let Ok(p) = hl.build() {
                                            window.paint_path(p, guide_col);
                                        }
                                    }
                                    // Subtle horizon reference line across plane center
                                    let mut horz = gpui_kit::PathBuilder::stroke(px(1.2));
                                    horz.move_to(proj(-1.0, 0.0));
                                    horz.line_to(proj(1.0, 0.0));
                                    if let Ok(p) = horz.build() {
                                        window.paint_path(p, primary.opacity(0.45));
                                    }
                                }

                                // 2. Transformed wireframe quad perimeter (dark halo + bright line)
                                let mut q_halo = gpui_kit::PathBuilder::stroke(px(2.6));
                                let mut q_line = gpui_kit::PathBuilder::stroke(px(1.4));
                                q_halo.move_to(to_win(verts[0]));
                                q_line.move_to(to_win(verts[0]));
                                for &v in &verts[1..] {
                                    q_halo.line_to(to_win(v));
                                    q_line.line_to(to_win(v));
                                }
                                q_halo.line_to(to_win(verts[0]));
                                q_line.line_to(to_win(verts[0]));
                                if let Ok(p) = q_halo.build() {
                                    window.paint_path(p, dark_halo);
                                }
                                if let Ok(p) = q_line.build() {
                                    window.paint_path(
                                        p,
                                        if transform_active_handle.is_some() {
                                            primary
                                        } else {
                                            bright_stroke
                                        },
                                    );
                                }

                                // 3. Top Roll Stem + Lollipop Knob above North edge
                                let roll_hot =
                                    transform_active_handle == Some(TransformDragHandle::Roll);
                                let mut stem = gpui_kit::PathBuilder::stroke(px(1.6));
                                stem.move_to(to_win(mids[0]));
                                stem.line_to(to_win(roll_pt));
                                if let Ok(p) = stem.build() {
                                    window.paint_path(p, if roll_hot { primary } else { bright_stroke });
                                }
                                let (rx, ry) = (ox + roll_pt.0, oy + roll_pt.1);
                                let r_knob = if roll_hot { 7.0f32 } else { 5.5f32 };
                                let segs = 24usize;
                                let mut rk_outer = gpui_kit::PathBuilder::stroke(px(2.2));
                                let mut rk_inner = gpui_kit::PathBuilder::stroke(px(1.6));
                                for s in 0..=segs {
                                    let a = (s as f32) * (std::f32::consts::TAU / segs as f32);
                                    let p_o = point(px(rx + (r_knob + 1.0) * a.cos()), px(ry + (r_knob + 1.0) * a.sin()));
                                    let p_i = point(px(rx + r_knob * a.cos()), px(ry + r_knob * a.sin()));
                                    if s == 0 {
                                        rk_outer.move_to(p_o);
                                        rk_inner.move_to(p_i);
                                    } else {
                                        rk_outer.line_to(p_o);
                                        rk_inner.line_to(p_i);
                                    }
                                }
                                if let Ok(p) = rk_outer.build() {
                                    window.paint_path(p, dark_halo);
                                }
                                if let Ok(p) = rk_inner.build() {
                                    window.paint_path(p, if roll_hot { primary } else { bright_stroke });
                                }

                                // 4. 4 Edge Midpoint Handles (Pitch/Yaw tilt; Shift = Skew)
                                for (i, &m) in mids.iter().enumerate() {
                                    let hot =
                                        transform_active_handle == Some(TransformDragHandle::Edge(i));
                                    let a = verts[i];
                                    let b = verts[(i + 1) % 4];
                                    let ex = b.0 - a.0;
                                    let ey = b.1 - a.1;
                                    let elen = (ex * ex + ey * ey).sqrt().max(1.0);
                                    let tx = (ex / elen) * 7.5;
                                    let ty = (ey / elen) * 7.5;
                                    let p0 = point(px(ox + m.0 - tx), px(oy + m.1 - ty));
                                    let p1 = point(px(ox + m.0 + tx), px(oy + m.1 + ty));
                                    let mut eh = gpui_kit::PathBuilder::stroke(px(5.5));
                                    let mut ei = gpui_kit::PathBuilder::stroke(px(3.0));
                                    eh.move_to(p0);
                                    eh.line_to(p1);
                                    ei.move_to(p0);
                                    ei.line_to(p1);
                                    if let Ok(p) = eh.build() {
                                        window.paint_path(p, dark_halo);
                                    }
                                    if let Ok(p) = ei.build() {
                                        window.paint_path(p, if hot { primary } else { bright_stroke });
                                    }
                                }

                                // 5. 4 Corner Handles (Scale; Ctrl = Free 4-Corner Pin)
                                for (i, &v) in verts.iter().enumerate() {
                                    let hot = transform_active_handle
                                        == Some(TransformDragHandle::Corner(i));
                                    let pinned = transform_corner_pinned[i];
                                    let hs = if hot { 5.5f32 } else { 4.5f32 };
                                    let vx = ox + v.0;
                                    let vy = oy + v.1;
                                    let b_out = Bounds::new(
                                        point(px(vx - hs - 1.0), px(vy - hs - 1.0)),
                                        size(px((hs + 1.0) * 2.0), px((hs + 1.0) * 2.0)),
                                    );
                                    let b_in = Bounds::new(
                                        point(px(vx - hs), px(vy - hs)),
                                        size(px(hs * 2.0), px(hs * 2.0)),
                                    );
                                    window.paint_quad(gpui_kit::fill(b_out, dark_halo));
                                    window.paint_quad(gpui_kit::fill(
                                        b_in,
                                        if hot || pinned { primary } else { bright_stroke },
                                    ));
                                }

                                // 6. Center 3D Orbit Puck (simultaneous Yaw + Pitch with live gyro dot!)
                                let orbit_hot =
                                    transform_active_handle == Some(TransformDragHandle::Orbit3d);
                                let cx0 = ox + center.0;
                                let cy0 = oy + center.1;
                                let pr = if orbit_hot { 15.5f32 } else { 14.0f32 };
                                let segs_p = 32usize;
                                let mut po_halo = gpui_kit::PathBuilder::stroke(px(2.8));
                                let mut po_ring = gpui_kit::PathBuilder::stroke(px(1.6));
                                for s in 0..=segs_p {
                                    let a = (s as f32) * (std::f32::consts::TAU / segs_p as f32);
                                    let pt_o = point(px(cx0 + (pr + 0.8) * a.cos()), px(cy0 + (pr + 0.8) * a.sin()));
                                    let pt_i = point(px(cx0 + pr * a.cos()), px(cy0 + pr * a.sin()));
                                    if s == 0 {
                                        po_halo.move_to(pt_o);
                                        po_ring.move_to(pt_i);
                                    } else {
                                        po_halo.line_to(pt_o);
                                        po_ring.line_to(pt_i);
                                    }
                                }
                                if let Ok(p) = po_halo.build() {
                                    window.paint_path(p, dark_halo);
                                }
                                if let Ok(p) = po_ring.build() {
                                    window.paint_path(
                                        p,
                                        if orbit_hot { primary } else { bright_stroke },
                                    );
                                }
                                // 4 subtle axis ticks on puck rim
                                for &(tx, ty, w_t, h_t) in &[
                                    (-pr - 3.0, -0.75, 4.0, 1.5),
                                    (pr - 1.0, -0.75, 4.0, 1.5),
                                    (-0.75, -pr - 3.0, 1.5, 4.0),
                                    (-0.75, pr - 1.0, 1.5, 4.0),
                                ] {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(point(px(cx0 + tx), px(cy0 + ty)), size(px(w_t), px(h_t))),
                                        if orbit_hot { primary } else { bright_stroke.opacity(0.8) },
                                    ));
                                }
                                // Live miniature 3D gyroscope indicator dot (`yaw -> +x`, `pitch -> -y`)
                                let (pitch_deg, yaw_deg) = transform_pitch_yaw;
                                let gx = cx0 + (yaw_deg / 45.0).clamp(-1.0, 1.0) * (pr - 4.0);
                                let gy = cy0 - (pitch_deg / 45.0).clamp(-1.0, 1.0) * (pr - 4.0);
                                if (gx - cx0).abs() > 1.0 || (gy - cy0).abs() > 1.0 {
                                    let mut vec_l = gpui_kit::PathBuilder::stroke(px(1.2));
                                    vec_l.move_to(point(px(cx0), px(cy0)));
                                    vec_l.line_to(point(px(gx), px(gy)));
                                    if let Ok(p) = vec_l.build() {
                                        window.paint_path(p, primary.opacity(0.85));
                                    }
                                }
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(point(px(gx - 3.0), px(gy - 3.0)), size(px(6.0), px(6.0))),
                                    dark_halo,
                                ));
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(point(px(gx - 2.0), px(gy - 2.0)), size(px(4.0), px(4.0))),
                                    if orbit_hot || pitch_deg.abs() > 0.2 || yaw_deg.abs() > 0.2 {
                                        primary
                                    } else {
                                        bright_stroke
                                    },
                                ));
                            }
                        }
                        KoboTool::CloneStamp
                        | KoboTool::DodgeBurn
                        | KoboTool::SoftenSharpen => {
                            let dark_halo = gpui_kit::hsla(0.0, 0.0, 0.06, 0.88);
                            let light_ring = gpui_kit::hsla(0.0, 0.0, 1.0, 0.94);
                            if let Some((cx_src, cy_src)) = retouch_clone_src {
                                let px_x = ix + cx_src * sx;
                                let px_y = iy + cy_src * sy;
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(point(px(px_x - 8.0), px(px_y - 1.0)), size(px(16.0), px(2.0))),
                                    primary,
                                ));
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(point(px(px_x - 1.0), px(px_y - 8.0)), size(px(2.0), px(16.0))),
                                    primary,
                                ));
                            }
                            if let Some((rx, ry)) = retouch_cursor {
                                let cx0 = ix + rx * sx;
                                let cy0 = iy + ry * sy;
                                let sr = (retouch_radius_px * sx).max(3.0);
                                let segs = 32usize;
                                let mut outer = gpui_kit::PathBuilder::stroke(px(1.5));
                                let mut inner = gpui_kit::PathBuilder::stroke(px(1.5));
                                for s in 0..=segs {
                                    let a = (s as f32) * (std::f32::consts::TAU / segs as f32);
                                    let po = point(
                                        px(cx0 + (sr + 1.0) * a.cos()),
                                        px(cy0 + (sr + 1.0) * a.sin()),
                                    );
                                    let pi = point(px(cx0 + sr * a.cos()), px(cy0 + sr * a.sin()));
                                    if s == 0 {
                                        outer.move_to(po);
                                        inner.move_to(pi);
                                    } else {
                                        outer.line_to(po);
                                        inner.line_to(pi);
                                    }
                                }
                                if let Ok(p) = outer.build() {
                                    window.paint_path(p, dark_halo);
                                }
                                if let Ok(p) = inner.build() {
                                    window.paint_path(p, light_ring);
                                }
                                // Crisp 2px center precision dot (dark halo + bright core)
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(cx0 - 2.0), px(cy0 - 2.0)),
                                        size(px(4.0), px(4.0)),
                                    ),
                                    dark_halo,
                                ));
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(cx0 - 1.0), px(cy0 - 1.0)),
                                        size(px(2.0), px(2.0)),
                                    ),
                                    light_ring,
                                ));
                                // Live + / − corner badge on Alt-inverse pair tools (Dodge/Burn & Sharpen/Soften)
                                if matches!(tool, KoboTool::DodgeBurn | KoboTool::SoftenSharpen) {
                                    let badge_off = (sr * 0.72).max(11.0);
                                    let bx_c = cx0 + badge_off;
                                    let by_c = cy0 + badge_off;
                                    let badge_bounds = Bounds::new(
                                        point(px(bx_c - 7.0), px(by_c - 7.0)),
                                        size(px(14.0), px(14.0)),
                                    );
                                    window.paint_quad(gpui_kit::fill(badge_bounds, dark_halo));
                                    window.paint_quad(gpui_kit::outline(
                                        badge_bounds,
                                        light_ring,
                                        gpui_kit::BorderStyle::Solid,
                                    ));
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(
                                            point(px(bx_c - 4.0), px(by_c - 1.0)),
                                            size(px(8.0), px(2.0)),
                                        ),
                                        light_ring,
                                    ));
                                    if !local_brush_alt {
                                        window.paint_quad(gpui_kit::fill(
                                            Bounds::new(
                                                point(px(bx_c - 1.0), px(by_c - 4.0)),
                                                size(px(2.0), px(8.0)),
                                            ),
                                            light_ring,
                                        ));
                                    }
                                }
                            }
                        }
                        KoboTool::Mask | KoboTool::Erase => {
                            if let Some((bx, by)) = brush_cursor {
                                // High-contrast grayscale double ring (dark outer halo + crisp white inner ring)
                                // with a single clean center precision dot + corner `+` / `−` badge (never double signs!).
                                let cx0 = ix + bx * sx;
                                let cy0 = iy + by * sy;
                                let sr = (brush_radius_px * sx).max(3.0);
                                let segs = 36usize;
                                let dark_halo = gpui_kit::hsla(0.0, 0.0, 0.06, 0.88);
                                let light_ring = if mask_sub_mode {
                                    gpui_kit::hsla(0.0, 0.0, 0.86, 0.96)
                                } else {
                                    gpui_kit::hsla(0.0, 0.0, 1.0, 0.96)
                                };
                                let mut outer = gpui_kit::PathBuilder::stroke(px(1.5));
                                let mut inner = gpui_kit::PathBuilder::stroke(px(1.5));
                                for s in 0..=segs {
                                    let a = (s as f32) * (std::f32::consts::TAU / segs as f32);
                                    let p_out = point(
                                        px(cx0 + (sr + 1.0) * a.cos()),
                                        px(cy0 + (sr + 1.0) * a.sin()),
                                    );
                                    let p_in = point(px(cx0 + sr * a.cos()), px(cy0 + sr * a.sin()));
                                    if s == 0 {
                                        outer.move_to(p_out);
                                        inner.move_to(p_in);
                                    } else {
                                        outer.line_to(p_out);
                                        inner.line_to(p_in);
                                    }
                                }
                                if let Ok(path) = outer.build() {
                                    window.paint_path(path, dark_halo);
                                }
                                if let Ok(path) = inner.build() {
                                    window.paint_path(path, light_ring);
                                }
                                // Single clean precision dot at brush center (mode shown only on corner badge!)
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(cx0 - 2.0), px(cy0 - 2.0)),
                                        size(px(4.0), px(4.0)),
                                    ),
                                    dark_halo,
                                ));
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(cx0 - 1.0), px(cy0 - 1.0)),
                                        size(px(2.0), px(2.0)),
                                    ),
                                    light_ring,
                                ));
                                // High-contrast + / − mode badge anchored on the brush ring rim
                                // so holding Alt visibly flips the cursor symbol to a bold minus!
                                let badge_off = (sr * 0.72).max(11.0);
                                let bx_c = cx0 + badge_off;
                                let by_c = cy0 + badge_off;
                                let badge_bounds = Bounds::new(
                                    point(px(bx_c - 7.0), px(by_c - 7.0)),
                                    size(px(14.0), px(14.0)),
                                );
                                window.paint_quad(gpui_kit::fill(badge_bounds, dark_halo));
                                window.paint_quad(gpui_kit::outline(
                                    badge_bounds,
                                    light_ring,
                                    gpui_kit::BorderStyle::Solid,
                                ));
                                // Horizontal bar (present in both + and −)
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(bx_c - 4.0), px(by_c - 1.0)),
                                        size(px(8.0), px(2.0)),
                                    ),
                                    light_ring,
                                ));
                                if !mask_sub_mode {
                                    // Vertical bar only when adding (+) — vanishes to a pure minus (−) when Alt is held!
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(
                                            point(px(bx_c - 1.0), px(by_c - 4.0)),
                                            size(px(2.0), px(8.0)),
                                        ),
                                        light_ring,
                                    ));
                                }
                            }
                        }
                        KoboTool::Outpaint => {
                            let pl = outpaint_pad.left as f32 * sx;
                            let pr = outpaint_pad.right as f32 * sx;
                            let pt = outpaint_pad.top as f32 * sy;
                            let pb_p = outpaint_pad.bottom as f32 * sy;
                            let ex = ix - pl;
                            let ey = iy - pt;
                            let ew = disp_w + pl + pr;
                            let eh = disp_h + pt + pb_p;
                            let dark_stroke = gpui_kit::hsla(0.0, 0.0, 0.04, 0.88);
                            let bright_stroke = gpui_kit::hsla(0.0, 0.0, 1.0, 0.94);

                            if !outpaint_pad.is_empty() {
                                let zone_tint = primary.opacity(0.11);
                                let zone_matte = gpui_kit::black().opacity(0.24);
                                for (zx, zy, zw, zh) in [
                                    (ex, ey, ew, pt),
                                    (ex, iy + disp_h, ew, pb_p),
                                    (ex, iy, pl, disp_h),
                                    (ix + disp_w, iy, pr, disp_h),
                                ] {
                                    if zw > 0.5 && zh > 0.5 {
                                        let r = Bounds::new(
                                            point(px(zx), px(zy)),
                                            size(px(zw), px(zh)),
                                        );
                                        window.paint_quad(gpui_kit::fill(r, zone_matte));
                                        window.paint_quad(gpui_kit::fill(r, zone_tint));
                                    }
                                }
                                // Double-stroked dashed original-image boundary so seam reads clearly on light & dark images
                                window.paint_quad(gpui_kit::outline(
                                    Bounds::new(
                                        point(px(ix - 1.0), px(iy - 1.0)),
                                        size(px(disp_w + 2.0), px(disp_h + 2.0)),
                                    ),
                                    dark_stroke.opacity(0.65),
                                    gpui_kit::BorderStyle::Dashed,
                                ));
                                window.paint_quad(gpui_kit::outline(
                                    Bounds::new(point(px(ix), px(iy)), size(px(disp_w), px(disp_h))),
                                    bright_stroke.opacity(0.72),
                                    gpui_kit::BorderStyle::Dashed,
                                ));
                            }

                            // Crisp double-stroked outer expansion frame (dark outer halo + bright white/accent inner)
                            window.paint_quad(gpui_kit::outline(
                                Bounds::new(
                                    point(px(ex - 1.0), px(ey - 1.0)),
                                    size(px(ew + 2.0), px(eh + 2.0)),
                                ),
                                dark_stroke,
                                gpui_kit::BorderStyle::Solid,
                            ));
                            window.paint_quad(gpui_kit::outline(
                                Bounds::new(point(px(ex), px(ey)), size(px(ew), px(eh))),
                                if outpaint_active_handle.is_some() {
                                    primary
                                } else {
                                    bright_stroke
                                },
                                gpui_kit::BorderStyle::Solid,
                            ));

                            // Architectural L-bracket corner handles (18px arms, 3px thick, crisp dark outline)
                            let arm = 18.0_f32;
                            let thk = 3.0_f32;
                            let corners = [
                                (OutpaintDragHandle::NW, ex, ey, 1.0_f32, 1.0_f32),
                                (OutpaintDragHandle::NE, ex + ew, ey, -1.0, 1.0),
                                (OutpaintDragHandle::SW, ex, ey + eh, 1.0, -1.0),
                                (OutpaintDragHandle::SE, ex + ew, ey + eh, -1.0, -1.0),
                            ];
                            for (h, cx_h, cy_h, dx_s, dy_s) in corners {
                                let hot = outpaint_active_handle == Some(h);
                                let col = if hot { primary } else { bright_stroke };
                                let hx0 = if dx_s > 0.0 { cx_h - 1.0 } else { cx_h - arm + 1.0 };
                                let hy0 = if dy_s > 0.0 { cy_h - 1.0 } else { cy_h - thk + 1.0 };
                                let vx0 = if dx_s > 0.0 { cx_h - 1.0 } else { cx_h - thk + 1.0 };
                                let vy0 = if dy_s > 0.0 { cy_h - 1.0 } else { cy_h - arm + 1.0 };
                                for (rx, ry, rw, rh) in [
                                    (hx0, hy0, arm, thk),
                                    (vx0, vy0, thk, arm),
                                ] {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(
                                            point(px(rx - 1.0), px(ry - 1.0)),
                                            size(px(rw + 2.0), px(rh + 2.0)),
                                        ),
                                        dark_stroke,
                                    ));
                                }
                                for (rx, ry, rw, rh) in [
                                    (hx0, hy0, arm, thk),
                                    (vx0, vy0, thk, arm),
                                ] {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(point(px(rx), px(ry)), size(px(rw), px(rh))),
                                        col,
                                    ));
                                }
                            }

                            // Crisp midpoint edge grip bars (28×3.5px) with hover/drag accent illumination
                            let edge_handles = [
                                (OutpaintDragHandle::W, ex, ey + eh * 0.5, 3.5_f32, 28.0_f32),
                                (OutpaintDragHandle::E, ex + ew, ey + eh * 0.5, 3.5, 28.0),
                                (OutpaintDragHandle::N, ex + ew * 0.5, ey, 28.0, 3.5),
                                (OutpaintDragHandle::S, ex + ew * 0.5, ey + eh, 28.0, 3.5),
                            ];
                            for (h, hx, hy, hw, hh) in edge_handles {
                                let hot = outpaint_active_handle == Some(h);
                                let col = if hot { primary } else { bright_stroke };
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(hx - hw * 0.5 - 1.0), px(hy - hh * 0.5 - 1.0)),
                                        size(px(hw + 2.0), px(hh + 2.0)),
                                    ),
                                    dark_stroke,
                                ));
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(hx - hw * 0.5), px(hy - hh * 0.5)),
                                        size(px(hw), px(hh)),
                                    ),
                                    col,
                                ));
                            }
                        }
                        KoboTool::Crop => {
                            let (x0, y0, x1, y1) = crop_rect;
                            let cx0 = ix + x0 * disp_w;
                            let cy0 = iy + y0 * disp_h;
                            let cx1 = ix + x1 * disp_w;
                            let cy1 = iy + y1 * disp_h;
                            let cw = (cx1 - cx0).max(2.0);
                            let ch = (cy1 - cy0).max(2.0);
                            let matte_col = gpui_kit::black().opacity(if crop_dragging {
                                0.76
                            } else {
                                0.62
                            });
                            let dark_stroke = gpui_kit::hsla(0.0, 0.0, 0.04, 0.88);
                            let bright_stroke = gpui_kit::hsla(0.0, 0.0, 1.0, 0.95);

                            // Rich darkened pasteboard matte outside crop region
                            if cy0 > iy {
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(point(px(ix), px(iy)), size(px(disp_w), px(cy0 - iy))),
                                    matte_col,
                                ));
                            }
                            if cy1 < iy + disp_h {
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(ix), px(cy1)),
                                        size(px(disp_w), px((iy + disp_h) - cy1)),
                                    ),
                                    matte_col,
                                ));
                            }
                            if cx0 > ix {
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(point(px(ix), px(cy0)), size(px(cx0 - ix), px(ch))),
                                    matte_col,
                                ));
                            }
                            if cx1 < ix + disp_w {
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(cx1), px(cy0)),
                                        size(px((ix + disp_w) - cx1), px(ch)),
                                    ),
                                    matte_col,
                                ));
                            }

                            // Double-stroked Rule-of-Thirds composition grid
                            let grid_alpha = if crop_dragging { 0.48 } else { 0.28 };
                            for k in 1..=2 {
                                let t = k as f32 / 3.0;
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(cx0 + cw * t - 0.5), px(cy0)),
                                        size(px(2.0), px(ch)),
                                    ),
                                    gpui_kit::black().opacity(grid_alpha * 0.65),
                                ));
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(point(px(cx0 + cw * t), px(cy0)), size(px(1.0), px(ch))),
                                    gpui_kit::white().opacity(grid_alpha),
                                ));
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(cx0), px(cy0 + ch * t - 0.5)),
                                        size(px(cw), px(2.0)),
                                    ),
                                    gpui_kit::black().opacity(grid_alpha * 0.65),
                                ));
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(point(px(cx0), px(cy0 + ch * t)), size(px(cw), px(1.0))),
                                    gpui_kit::white().opacity(grid_alpha),
                                ));
                            }

                            // Crisp double-stroked crop frame (always legible on pure white & pure black)
                            window.paint_quad(gpui_kit::outline(
                                Bounds::new(
                                    point(px(cx0 - 1.0), px(cy0 - 1.0)),
                                    size(px(cw + 2.0), px(ch + 2.0)),
                                ),
                                dark_stroke,
                                gpui_kit::BorderStyle::Solid,
                            ));
                            window.paint_quad(gpui_kit::outline(
                                Bounds::new(point(px(cx0), px(cy0)), size(px(cw), px(ch))),
                                if crop_active_handle.is_some()
                                    && crop_active_handle != Some(CropDragHandle::Move)
                                {
                                    primary
                                } else {
                                    bright_stroke
                                },
                                gpui_kit::BorderStyle::Solid,
                            ));

                            // Architectural L-bracket corner handles (18px arms, 3px thick, dark halo)
                            let arm = (18.0_f32).min(cw * 0.35).min(ch * 0.35).max(8.0);
                            let thk = 3.0_f32;
                            let corners = [
                                (CropDragHandle::NW, cx0, cy0, 1.0_f32, 1.0_f32),
                                (CropDragHandle::NE, cx1, cy0, -1.0, 1.0),
                                (CropDragHandle::SW, cx0, cy1, 1.0, -1.0),
                                (CropDragHandle::SE, cx1, cy1, -1.0, -1.0),
                            ];
                            for (h, hx, hy, dx_s, dy_s) in corners {
                                let hot = crop_active_handle == Some(h);
                                let col = if hot { primary } else { bright_stroke };
                                let hx0 = if dx_s > 0.0 { hx - 1.0 } else { hx - arm + 1.0 };
                                let hy0 = if dy_s > 0.0 { hy - 1.0 } else { hy - thk + 1.0 };
                                let vx0 = if dx_s > 0.0 { hx - 1.0 } else { hx - thk + 1.0 };
                                let vy0 = if dy_s > 0.0 { hy - 1.0 } else { hy - arm + 1.0 };
                                for (rx, ry, rw, rh) in [
                                    (hx0, hy0, arm, thk),
                                    (vx0, vy0, thk, arm),
                                ] {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(
                                            point(px(rx - 1.0), px(ry - 1.0)),
                                            size(px(rw + 2.0), px(rh + 2.0)),
                                        ),
                                        dark_stroke,
                                    ));
                                }
                                for (rx, ry, rw, rh) in [
                                    (hx0, hy0, arm, thk),
                                    (vx0, vy0, thk, arm),
                                ] {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(point(px(rx), px(ry)), size(px(rw), px(rh))),
                                        col,
                                    ));
                                }
                            }

                            // Crisp midpoint edge grip bars (24×3px) with hover/drag accent illumination
                            let edge_len_h = (24.0_f32).min(cw * 0.35).max(8.0);
                            let edge_len_v = (24.0_f32).min(ch * 0.35).max(8.0);
                            let edge_handles = [
                                (CropDragHandle::N, (cx0 + cx1) * 0.5, cy0, edge_len_h, 3.0_f32),
                                (CropDragHandle::S, (cx0 + cx1) * 0.5, cy1, edge_len_h, 3.0),
                                (CropDragHandle::W, cx0, (cy0 + cy1) * 0.5, 3.0, edge_len_v),
                                (CropDragHandle::E, cx1, (cy0 + cy1) * 0.5, 3.0, edge_len_v),
                            ];
                            for (h, hx, hy, hw, hh) in edge_handles {
                                let hot = crop_active_handle == Some(h);
                                let col = if hot { primary } else { bright_stroke };
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(hx - hw * 0.5 - 1.0), px(hy - hh * 0.5 - 1.0)),
                                        size(px(hw + 2.0), px(hh + 2.0)),
                                    ),
                                    dark_stroke,
                                ));
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(hx - hw * 0.5), px(hy - hh * 0.5)),
                                        size(px(hw), px(hh)),
                                    ),
                                    col,
                                ));
                            }
                        }
                        KoboTool::Cutout => {
                            if let Some((start_p, end_p)) = cutout_drag {
                                let x0 = f32::from(start_p.x)
                                    .min(f32::from(end_p.x))
                                    .clamp(ix, ix + disp_w);
                                let y0 = f32::from(start_p.y)
                                    .min(f32::from(end_p.y))
                                    .clamp(iy, iy + disp_h);
                                let x1 = f32::from(start_p.x)
                                    .max(f32::from(end_p.x))
                                    .clamp(ix, ix + disp_w);
                                let y1 = f32::from(start_p.y)
                                    .max(f32::from(end_p.y))
                                    .clamp(iy, iy + disp_h);
                                let cw = (x1 - x0).max(2.0);
                                let ch = (y1 - y0).max(2.0);
                                // Subtle dark scrim outside selection + crisp dashed marquee box
                                if y0 > iy {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(point(px(ix), px(iy)), size(px(disp_w), px(y0 - iy))),
                                        scrim_col,
                                    ));
                                }
                                if y1 < iy + disp_h {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(
                                            point(px(ix), px(y1)),
                                            size(px(disp_w), px((iy + disp_h) - y1)),
                                        ),
                                        scrim_col,
                                    ));
                                }
                                if x0 > ix {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(point(px(ix), px(y0)), size(px(x0 - ix), px(ch))),
                                        scrim_col,
                                    ));
                                }
                                if x1 < ix + disp_w {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(
                                            point(px(x1), px(y0)),
                                            size(px((ix + disp_w) - x1), px(ch)),
                                        ),
                                        scrim_col,
                                    ));
                                }
                                window.paint_quad(gpui_kit::outline(
                                    Bounds::new(point(px(x0), px(y0)), size(px(cw), px(ch))),
                                    primary,
                                    gpui_kit::BorderStyle::Dashed,
                                ));
                            }
                        }
                        _ => {}
                    }
                },
            )
            .absolute()
            .inset_0()
            .into_any_element()
        });

        let busy_pill = self
            .comfy
            .progress
            .as_ref()
            .filter(|_| self.comfy.busy)
            .map(|p| p.format_status());
        let path_for_ctx = active_path.clone();

        div()
            .id("kobo-canvas-stage")
            .test_support()
            .flex_1()
            .min_w_0()
            .w_full()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .bg(theme.secondary.opacity(0.28))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !*hovered {
                    let mut changed = false;
                    if !this.kobo.mask_painting && this.kobo.brush_cursor_img_pos.is_some() {
                        this.kobo.brush_cursor_img_pos = None;
                        changed = true;
                    }
                    if !this.kobo.retouch_painting && this.kobo.retouch_cursor_img_pos.is_some() {
                        this.kobo.retouch_cursor_img_pos = None;
                        changed = true;
                    }
                    if this.kobo.loupe_cursor_img_pos.is_some() {
                        this.kobo.loupe_cursor_img_pos = None;
                        changed = true;
                    }
                    if this.kobo.outpaint_drag.is_none()
                        && this.kobo.outpaint_hover_handle.is_some()
                    {
                        this.kobo.outpaint_hover_handle = None;
                        changed = true;
                    }
                    if this.kobo.crop_drag.is_none() && this.kobo.crop_hover_handle.is_some() {
                        this.kobo.crop_hover_handle = None;
                        changed = true;
                    }
                    if this.kobo.transform_drag.is_none()
                        && this.kobo.transform_hover_handle.is_some()
                    {
                        this.kobo.transform_hover_handle = None;
                        changed = true;
                    }
                    if changed {
                        cx.notify();
                    }
                }
            }))
            .cursor(self.kobo_canvas_cursor_style())
            .on_prepaint(move |b, window, _cx| {
                let prev = stage_bounds_cell.get();
                stage_bounds_cell.set(b);
                let dw: f32 = (b.size.width - prev.size.width).abs().into();
                let dh: f32 = (b.size.height - prev.size.height).abs().into();
                if dw > 1.0 || dh > 1.0 {
                    window.refresh();
                }
            })
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, window, cx| {
                let dy: f32 = ev.delta.pixel_delta(window.line_height()).y.into();
                if dy.abs() > 0.01 {
                    let factor = 1.004_f32.powf(dy.clamp(-160.0, 160.0));
                    this.kobo_zoom_at(factor, Some(ev.position), cx);
                }
                cx.stop_propagation();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.kobo.focus_handle.focus(window, cx);
                    if !this.kobo.showing_before {
                        if this.kobo.finish_eyedropper_active {
                            this.kobo_eyedropper_pick_at(ev.position, cx);
                            cx.stop_propagation();
                            return;
                        }
                        match this.kobo.tool {
                            KoboTool::Mask | KoboTool::Erase => {
                                this.kobo_mask_pointer_down(ev.position, ev.modifiers.alt, cx);
                                cx.stop_propagation();
                                return;
                            }
                            KoboTool::CloneStamp
                            | KoboTool::DodgeBurn
                            | KoboTool::SoftenSharpen => {
                                this.kobo_retouch_pointer_down(ev.position, ev.modifiers.alt, cx);
                                cx.stop_propagation();
                                return;
                            }
                            KoboTool::Outpaint => {
                                if this.kobo_outpaint_pointer_down(ev.position, cx) {
                                    cx.stop_propagation();
                                    return;
                                }
                            }
                            KoboTool::Crop => {
                                this.kobo_crop_pointer_down(ev.position, cx);
                                cx.stop_propagation();
                                return;
                            }
                            KoboTool::Geometry => {
                                if this.kobo_transform_pointer_down(
                                    ev.position,
                                    ev.modifiers,
                                    ev.click_count,
                                    cx,
                                ) {
                                    cx.stop_propagation();
                                    return;
                                }
                            }
                            KoboTool::Cutout => {
                                this.kobo_cutout_pointer_down(ev.position, cx);
                                cx.stop_propagation();
                                return;
                            }
                            _ => {}
                        }
                    }
                    if ev.click_count >= 2 {
                        this.kobo_toggle_double_click_zoom(ev.position, cx);
                    } else {
                        this.kobo_start_drag(ev.position, cx);
                    }
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    this.kobo_start_drag(ev.position, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.open_image_context_menu(
                        path_for_ctx.clone(),
                        ev.position,
                        false,
                        window,
                        cx,
                    );
                    cx.stop_propagation();
                }),
            )
            .when_some(checkerboard_layer, |d, ch| d.child(ch))
            .child(stage_img)
            .when_some(mask_gpu_layer, |d, ml| d.child(ml))
            .when_some(canvas_overlay, |d, ov| d.child(ov))
            .when_some(loupe_overlay, |d, lp| d.child(lp))
            .when_some(transform_hud, |d, hud_txt| {
                d.child(
                    div()
                        .id("kobo-transform-hud")
                        .test_support()
                        .absolute()
                        .top_2()
                        .left_1_2()
                        .px_2p5()
                        .py_1()
                        .rounded(px(3.))
                        .bg(theme.background.opacity(0.90))
                        .border_1()
                        .border_color(theme.primary.opacity(0.75))
                        .text_base()
                        .font_semibold()
                        .text_color(theme.primary)
                        .child(hud_txt),
                )
            })
            .when(
                tool == KoboTool::Crop && !showing_before && has_measured_stage,
                |d| {
                    let (x0, y0, _x1, _y1) = crop_rect;
                    let cx0 = (img_left + x0 * disp_w).max(6.0);
                    let cy0 = (img_top + y0 * disp_h - 26.0).max(6.0);
                    let readout = self
                        .kobo_crop_dimensions_px()
                        .map(|(w, h)| format!("{w} × {h} px"))
                        .unwrap_or_default();
                    d.child(
                        div()
                            .id("kobo-crop-dim-badge")
                            .test_support()
                            .absolute()
                            .left(px(cx0))
                            .top(px(cy0))
                            .px_1p5()
                            .py(px(1.))
                            .rounded(px(2.))
                            .bg(gpui_kit::black().opacity(0.78))
                            .border_1()
                            .border_color(gpui_kit::white().opacity(0.28))
                            .text_base()
                            .font_semibold()
                            .text_color(gpui_kit::white())
                            .child(readout),
                    )
                },
            )
            .when(
                tool == KoboTool::Outpaint && !showing_before && !outpaint_pad.is_empty(),
                |d| {
                    let (nw, nh) = natural_size.unwrap_or((0, 0));
                    let (tw, th) = outpaint_pad.total_size(nw, nh);
                    let mut parts = Vec::new();
                    if outpaint_pad.left > 0 {
                        parts.push(format!("L+{}", outpaint_pad.left));
                    }
                    if outpaint_pad.right > 0 {
                        parts.push(format!("R+{}", outpaint_pad.right));
                    }
                    if outpaint_pad.top > 0 {
                        parts.push(format!("T+{}", outpaint_pad.top));
                    }
                    if outpaint_pad.bottom > 0 {
                        parts.push(format!("B+{}", outpaint_pad.bottom));
                    }
                    let readout = if nw > 0 && nh > 0 {
                        format!("{tw}×{th}  ({})", parts.join(" · "))
                    } else {
                        parts.join(" · ")
                    };
                    d.child(
                        div()
                            .id("kobo-outpaint-dim-badge")
                            .test_support()
                            .absolute()
                            .top_2()
                            .left_2()
                            .px_2()
                            .py(px(2.))
                            .rounded(px(2.))
                            .bg(gpui_kit::black().opacity(0.82))
                            .border_1()
                            .border_color(theme.primary)
                            .text_base()
                            .font_semibold()
                            .text_color(gpui_kit::white())
                            .child(readout),
                    )
                },
            )
            .when(showing_before, |d| {
                d.child(
                    div()
                        .id("kobo-before-badge")
                        .absolute()
                        .top_3()
                        .left_3()
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .bg(theme.background.opacity(0.9))
                        .border_1()
                        .border_color(theme.primary)
                        .text_base()
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child("BEFORE"),
                )
            })
            .when_some(busy_pill, |d, status_txt| {
                d.child(
                    div()
                        .id("kobo-stage-progress-pill")
                        .absolute()
                        .bottom_3()
                        .left_3()
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .bg(theme.background.opacity(0.92))
                        .border_1()
                        .border_color(theme.primary)
                        .text_base()
                        .text_color(theme.foreground)
                        .child(status_txt),
                )
            })
            .into_any_element()
    }

    /// Upper New-Edit Action Card (prompt, reference pickers, Erase guidance, Run/Stop buttons).
    /// Extracted as `#[inline(never)]` so Local Finish & Milestone panels skip building it entirely.
    #[inline(never)]
    fn render_kobo_action_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tool = self.kobo.tool;
        let has_img = self.kobo.path.is_some();
        let active_path = self.kobo.path.clone();
        let busy = self.comfy.busy;

        let (section_title, run_label, run_icon) = match tool {
            KoboTool::Mask => ("Inpaint Mask", "Inpaint", Icon::new(IconName::Brush)),
            KoboTool::Erase => ("Erase Object", "Erase Object", Icon::new(IconName::Eraser)),
            KoboTool::Outpaint => ("Outpaint Canvas", "Outpaint", Icon::new(IconName::Expand)),
            KoboTool::Crop => ("Crop Frame", "Save Crop", Icon::new(IconName::Crop)),
            KoboTool::ToneColor => ("Tone & Color", "Apply Finish", Icon::new(IconName::Palette)),
            KoboTool::DetailOptics => ("Detail & Optics", "Apply Finish", Icon::new(IconName::Aperture)),
            KoboTool::Geometry => ("Transform", "Apply Finish", Icon::new(IconName::Rotate3d)),
            KoboTool::CloneStamp => ("Clone Stamp", "Apply Finish", Icon::new(IconName::Stamp)),
            KoboTool::DodgeBurn => ("Dodge / Burn", "Apply Finish", Icon::new(IconName::Sun)),
            KoboTool::SoftenSharpen => ("Sharpen / Soften", "Apply Finish", Icon::new(IconName::Feather)),
            KoboTool::Edit => ("Image Edit (1–4 refs)", "Edit Image", Icon::new(IconName::Pencil)),
            KoboTool::Pose => ("Subject Pose (1–4 refs)", "Pose Subject", pose_icon()),
            KoboTool::Cutout => ("Transparent Cutout", "Run Cutout", Icon::new(IconName::Scissors)),
            KoboTool::Upscale => ("Super-Resolution", "Run Upscale", Icon::new(IconName::Scaling)),
            KoboTool::Vision => ("Vision Advisor", "Critique", Icon::new(IconName::Eye)),
            KoboTool::Pan => ("Image Details", "", Icon::new(IconName::Info)),
        };

        let mut action_card = div()
            .id("kobo-inspector-action-card")
            .test_support()
            .flex_shrink_0()
            .px_2()
            .py_1p5()
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(run_icon.clone().small().text_color(theme.primary))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child(section_title),
                            ),
                    )
                    .when(self.kobo.tool_uses_prompt(), |row| {
                        let can_enhance = has_img;
                        let enhancing = self.kobo.enhancing_prompt;
                        let has_pre_enhance =
                            self.kobo.pre_enhance_prompt.is_some() && !enhancing;
                        row.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .when(can_enhance && has_pre_enhance, |d| {
                                    d.child(
                                        Button::new("kobo-enhance-undo-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::RotateCcw))
                                            .tooltip("Restore original prompt before Vision LLM rewrite")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.kobo_undo_enhanced_prompt(window, cx);
                                            })),
                                    )
                                })
                                .when(can_enhance, |d| {
                                    let btn = Button::new("kobo-enhance-prompt-btn")
                                        .xsmall()
                                        .icon(Icon::new(IconName::Wand))
                                        .tooltip(if enhancing {
                                            "Rewriting prompt with Vision LLM…"
                                        } else {
                                            "Enhance prompt with Vision LLM inspecting this image"
                                        })
                                        .disabled(enhancing)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.kobo_enhance_prompt_with_vision(window, cx);
                                        }));
                                    d.child(if enhancing {
                                        btn.primary()
                                    } else {
                                        btn.outline()
                                    })
                                })
                                .child(
                                    div()
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child(if cfg!(target_os = "macos") {
                                            "⌘↵"
                                        } else {
                                            "Ctrl+↵"
                                        }),
                                ),
                        )
                    }),
            );

        // When the user clicked a Left Tool Rail button while scrubbed onto a historic milestone,
        // display a compact banner inside Action Panel making it crystal-clear the next run will fork!
        let branching_from_label: Option<String> = self.kobo.timeline.as_ref().and_then(|tl| {
            let cur = tl.active_node()?;
            if tl.is_historic(&cur.id) {
                Some(format!(
                    "#{} · {}",
                    tl.active_lineage_index(),
                    cur.op.short_label()
                ))
            } else {
                None
            }
        });
        if let Some(br_lbl) = branching_from_label {
            action_card = action_card.child(
                div()
                    .id("kobo-branching-banner")
                    .test_support()
                    .w_full()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(theme.primary.opacity(0.10))
                    .border_1()
                    .border_color(theme.primary.opacity(0.35))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .min_w_0()
                            .child(Icon::new(IconName::GitBranch).xsmall().text_color(theme.primary))
                            .child(
                                div()
                                    .text_base()
                                    .text_color(theme.foreground)
                                    .truncate()
                                    .child(format!("Forking from {br_lbl}")),
                            ),
                    )
                    .child(
                        Button::new("kobo-branching-return-tip-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip("Return to newest tip without branching")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.kobo_timeline_return_to_tip(window, cx);
                            })),
                    ),
            );
        }

        // Single-owner Active Tool Settings (100% consolidated here in the Right Inspector!)
        match tool {
            KoboTool::Mask | KoboTool::Erase => {
                let is_erase_tool = tool == KoboTool::Erase;
                let mask_invert = self.kobo.mask_invert;
                let brush_mode = if self.kobo_effective_mask_subtract_mode() {
                    MaskBrushMode::Erase
                } else {
                    MaskBrushMode::Paint
                };
                let brush_trigger = self.render_picker_trigger(
                    PickerKind::KoboBrushSize,
                    "kobo-brush-size-select",
                    "36px",
                    false,
                    cx,
                );
                let has_any_mask =
                    !self.kobo.mask_strokes.is_empty() || (!is_erase_tool && mask_invert);
                action_card = action_card.child(
                    div()
                        .id("kobo-inspector-mask-controls")
                        .test_support()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .p(px(1.))
                                .rounded(px(2.))
                                .bg(theme.secondary.opacity(0.45))
                                .flex()
                                .items_center()
                                .gap_0p5()
                                .child(Self::render_ghost_icon_control(
                                    "kobo-mask-mode-paint",
                                    IconName::Plus,
                                    brush_mode == MaskBrushMode::Paint,
                                    false,
                                    "Add to mask",
                                    cx.listener(|this, _, _, cx| {
                                        this.kobo_mask_set_brush_mode(MaskBrushMode::Paint, cx);
                                    }),
                                    &theme,
                                ))
                                .child(Self::render_ghost_icon_control(
                                    "kobo-mask-mode-erase",
                                    IconName::Minus,
                                    brush_mode == MaskBrushMode::Erase,
                                    false,
                                    "Remove from mask (or hold Alt + drag)",
                                    cx.listener(|this, _, _, cx| {
                                        this.kobo_mask_set_brush_mode(MaskBrushMode::Erase, cx);
                                    }),
                                    &theme,
                                )),
                        )
                        .child(
                            div()
                                .id("kobo-brush-size-wheel-wrap")
                                .test_support()
                                .flex_1()
                                .min_w_0()
                                .rounded(px(3.))
                                .on_scroll(cx.listener(|this, ev: &ScrollEvent, window, cx| {
                                    if let Some(dir) = kobo_wheel_step_dir(ev, window) {
                                        let step = if ev.modifiers.shift { 1.0 } else { 4.0 };
                                        this.kobo_mask_set_radius(
                                            this.kobo.brush_radius_px + dir * step,
                                            cx,
                                        );
                                    }
                                    cx.stop_propagation();
                                }))
                                .child(brush_trigger),
                        )
                        .when(!is_erase_tool, |row| {
                            row.child(Self::render_ghost_icon_control(
                                "kobo-mask-invert-btn",
                                IconName::Layers,
                                mask_invert,
                                false,
                                if mask_invert {
                                    "Invert Mask ON — keeping painted area, editing outside"
                                } else {
                                    "Invert Mask — keep painted area and regenerate outside"
                                },
                                cx.listener(|this, _, _, cx| {
                                    this.kobo_mask_toggle_invert(cx);
                                }),
                                &theme,
                            ))
                        })
                        .child(
                            div()
                                .id("kobo-mask-clear-btn")
                                .test_support()
                                .flex_shrink_0()
                                .h(px(24.))
                                .px_1p5()
                                .rounded(px(2.))
                                .flex()
                                .items_center()
                                .gap_1()
                                .text_base()
                                .text_color(if has_any_mask {
                                    theme.foreground
                                } else {
                                    theme.muted_foreground.opacity(0.45)
                                })
                                .when(has_any_mask, |d| {
                                    d.cursor_pointer()
                                        .hover(|s| s.bg(theme.list_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.kobo_mask_clear(cx);
                                        }))
                                })
                                .tooltip(|window, cx| {
                                    build_tooltip("Clear mask (Shift+Backspace)", window, cx)
                                })
                                .child(Icon::new(IconName::BrushCleaning).size(px(15.)))
                                .child("Clear"),
                        ),
                );
                if !is_erase_tool {
                    let active_wf = self.active_comfy_inpaint_workflow_summary();
                    let is_qwen_targeted = active_wf
                        .as_ref()
                        .is_some_and(|w| w.info.qwen_edit_encoder_id.is_some());
                    if !is_qwen_targeted {
                        let eff_d = self.config.comfyui.denoise.unwrap_or(0.88f32);
                        let lock_seg = |id: &'static str,
                                        label: &'static str,
                                        val: f32,
                                        tip: &'static str,
                                        active: bool,
                                        cx: &mut Context<Self>| {
                            div()
                                .id(id)
                                .test_support()
                                .flex_1()
                                .min_w_0()
                                .h(px(22.))
                                .px_1()
                                .rounded(px(2.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .text_base()
                                .font_medium()
                                .text_color(if active {
                                    theme.foreground
                                } else {
                                    theme.muted_foreground
                                })
                                .when(active, |d| {
                                    d.bg(theme.primary.opacity(0.14))
                                        .border_b_2()
                                        .border_color(theme.primary)
                                })
                                .when(!active, |d| d.hover(|s| s.bg(theme.list_hover)))
                                .tooltip(move |window, cx| build_tooltip(tip, window, cx))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.config.comfyui.denoise = Some(val);
                                    this.persist_active_comfy_workflow_profile();
                                    this.status_text = SharedString::from(format!(
                                        "Inpaint lock: {label} ({val:.2})"
                                    ));
                                    cx.notify();
                                }))
                                .child(label)
                        };
                        action_card = action_card.child(
                            div()
                                .id("kobo-inpaint-lock-strip")
                                .test_support()
                                .w_full()
                                .h(px(24.))
                                .p(px(1.))
                                .rounded(px(2.))
                                .bg(theme.secondary.opacity(0.45))
                                .flex()
                                .items_center()
                                .gap(px(1.))
                                .child(lock_seg(
                                    "kobo-inpaint-lock-surface",
                                    "Surface",
                                    0.72,
                                    "Surface Lock (0.72) — preserves facial structure, eyes, and exact geometry",
                                    (eff_d - 0.72).abs() < 0.03,
                                    cx,
                                ))
                                .child(lock_seg(
                                    "kobo-inpaint-lock-balanced",
                                    "Balanced",
                                    0.80,
                                    "Balanced Lock (0.80) — crisp targeted edits with locked framing",
                                    (eff_d - 0.80).abs() < 0.03,
                                    cx,
                                ))
                                .child(lock_seg(
                                    "kobo-inpaint-lock-replace",
                                    "Replace",
                                    0.90,
                                    "Replace (0.90) — strong material or full object replacement inside the mask",
                                    (eff_d - 0.90).abs() < 0.03,
                                    cx,
                                )),
                        );
                    }
                    let engine_hint = if is_qwen_targeted {
                        "Masked Qwen · Direct edit instructions stitched inside painted mask"
                    } else {
                        "SDXL Inpaint · Describe what should fill the painted mask"
                    };
                    action_card = action_card.child(
                        div()
                            .id("kobo-inpaint-engine-hint")
                            .test_support()
                            .w_full()
                            .px_1p5()
                            .py(px(3.))
                            .rounded(px(2.))
                            .bg(theme.secondary.opacity(0.35))
                            .border_l_2()
                            .border_color(theme.primary.opacity(0.75))
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(engine_hint),
                    );
                }
            }
            KoboTool::Outpaint => {
                let ar_trigger = self.render_picker_trigger(
                    PickerKind::KoboOutpaintAspect,
                    "kobo-outpaint-aspect-select",
                    "Free",
                    false,
                    cx,
                );
                let pad = self.kobo.outpaint_pad;
                let side_chip = |id: &'static str, side: char, val: u32, cx: &mut Context<Self>| {
                    let active = val > 0;
                    div()
                        .id(id)
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .h(px(24.))
                        .px_1()
                        .rounded(px(2.))
                        .bg(if active {
                            theme.primary.opacity(0.14)
                        } else {
                            theme.secondary.opacity(0.45)
                        })
                        .hover(|s| s.bg(theme.list_hover))
                        .cursor_ns_resize()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_base()
                        .when(active, |d| d.font_semibold())
                        .text_color(if active {
                            theme.primary
                        } else {
                            theme.muted_foreground
                        })
                        .tooltip(move |window, cx| {
                            build_tooltip(
                                format!(
                                    "Outpaint {side} padding: +{val}px\nScroll wheel ±64px (Shift = ±8px) · Click to reset to 0"
                                ),
                                window,
                                cx,
                            )
                        })
                        .on_scroll(cx.listener(move |this, ev: &ScrollEvent, window, cx| {
                            if let Some(dir) = kobo_wheel_step_dir(ev, window) {
                                let step = if ev.modifiers.shift { 8 } else { 64 };
                                this.kobo_outpaint_nudge_side(
                                    side,
                                    if dir > 0.0 { step } else { -step },
                                    cx,
                                );
                            }
                            cx.stop_propagation();
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.kobo_outpaint_zero_side(side, cx);
                        }))
                        .child(if active {
                            format!("{side}+{val}")
                        } else {
                            format!("{side} 0")
                        })
                };
                action_card = action_card
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(div().flex_1().min_w_0().child(ar_trigger))
                            .child(Self::render_ghost_icon_control(
                                "kobo-outpaint-reset-btn",
                                IconName::RotateCcw,
                                false,
                                pad.is_empty(),
                                "Reset canvas expansion",
                                cx.listener(|this, _, _, cx| {
                                    this.kobo_outpaint_reset(cx);
                                }),
                                &theme,
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(side_chip("kobo-outpaint-side-l", 'L', pad.left, cx))
                            .child(side_chip("kobo-outpaint-side-r", 'R', pad.right, cx))
                            .child(side_chip("kobo-outpaint-side-t", 'T', pad.top, cx))
                            .child(side_chip("kobo-outpaint-side-b", 'B', pad.bottom, cx)),
                    );
            }
            KoboTool::Crop => {
                let ar_trigger = self.render_picker_trigger(
                    PickerKind::KoboCropAspect,
                    "kobo-crop-aspect-select",
                    "Free",
                    false,
                    cx,
                );
                let apply_trigger = self.render_picker_trigger(
                    PickerKind::KoboCropApply,
                    "kobo-crop-apply-select",
                    "Save Crop",
                    false,
                    cx,
                );
                let dim_text = self
                    .kobo_crop_dimensions_px()
                    .map(|(w, h)| format!("{w}×{h}"))
                    .unwrap_or_default();
                let is_full_crop = {
                    let (x0, y0, x1, y1) = self.kobo.crop_rect;
                    x0 <= 0.001 && y0 <= 0.001 && x1 >= 0.999 && y1 >= 0.999
                };
                action_card = action_card
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(div().flex_1().min_w_0().child(ar_trigger))
                            .child(Self::render_ghost_icon_control(
                                "kobo-crop-flip-btn",
                                IconName::RefreshCw,
                                false,
                                false,
                                "Flip crop orientation (landscape ↔ portrait)",
                                cx.listener(|this, _, _, cx| {
                                    this.kobo_crop_flip_aspect(cx);
                                }),
                                &theme,
                            ))
                            .child(Self::render_ghost_icon_control(
                                "kobo-crop-reset-btn",
                                IconName::RotateCcw,
                                false,
                                is_full_crop && self.kobo.crop_aspect.is_none(),
                                "Reset crop frame to full image",
                                cx.listener(|this, _, _, cx| {
                                    this.kobo_crop_reset(cx);
                                }),
                                &theme,
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(div().flex_1().min_w_0().child(apply_trigger))
                            .when(!dim_text.is_empty(), |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child(format!("{dim_text} px")),
                                )
                            }),
                    );
            }
            KoboTool::Cutout => {
                let is_full_frame = self.kobo.cutout_output_mode == CutoutOutputMode::FullFrame;
                let seg_item = |lbl: &'static str, active: bool| {
                    div()
                        .relative()
                        .flex_1()
                        .h(px(24.))
                        .rounded(px(2.))
                        .bg(if active {
                            theme.primary.opacity(0.14)
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_base()
                        .when(active, |d| d.font_semibold())
                        .text_color(if active {
                            theme.primary
                        } else {
                            theme.muted_foreground
                        })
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
                        .child(lbl)
                };
                action_card = action_card
                    .child(
                        div()
                            .id("kobo-cutout-mode-btn")
                            .test_support()
                            .w_full()
                            .p(px(2.))
                            .rounded(px(3.))
                            .bg(theme.secondary.opacity(0.42))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.list_hover))
                            .flex()
                            .items_center()
                            .gap_0p5()
                            .tooltip(move |window, cx| {
                                build_tooltip(
                                    if is_full_frame {
                                        "Output: Full Frame (keeps original dimensions) — click to switch to Trimmed Subject"
                                    } else {
                                        "Output: Trimmed Subject (tight alpha crop) — click to switch to Full Frame"
                                    },
                                    window,
                                    cx,
                                )
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.kobo.cutout_output_mode = match this.kobo.cutout_output_mode {
                                    CutoutOutputMode::Trimmed => CutoutOutputMode::FullFrame,
                                    CutoutOutputMode::FullFrame => CutoutOutputMode::Trimmed,
                                };
                                cx.notify();
                            }))
                            .child(seg_item("Trimmed", !is_full_frame))
                            .child(seg_item("Full Frame", is_full_frame)),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child("Drag a box on canvas to isolate a region, or click Run Cutout for the full image."),
                    );
            }
            _ => {}
        }

        // Reference image chips + full-width Gallery/Disk picker row for Multi-Edit (1–4) or Pose (1–4)
        if tool == KoboTool::Edit {
            let refs = self.all_staged_edit_images();
            let count = refs.len();
            if count > 0 {
                let mut chips = div().w_full().flex().flex_wrap().items_center().gap_1();
                for (idx, rp) in refs.into_iter().enumerate() {
                    let fname = rp
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("img")
                        .to_string();
                    chips = chips.child(
                        div()
                            .id(("kobo-edit-ref-chip", idx))
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(theme.secondary)
                            .border_1()
                            .border_color(theme.border)
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.primary)
                                    .child(format!("{}", idx + 1)),
                            )
                            .child(
                                div()
                                    .max_w(px(200.))
                                    .text_base()
                                    .text_color(theme.foreground)
                                    .truncate()
                                    .child(fname),
                            )
                            .child(
                                Button::new(("kobo-edit-ref-rm", idx))
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Remove reference")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.remove_edit_source_image(idx, Some(window), cx);
                                    })),
                            ),
                    );
                }
                action_card = action_card.child(chips);
            }
            if count < 4 {
                let gal_trigger = self.render_picker_trigger(
                    PickerKind::EditGalleryRef,
                    "kobo-edit-gallery-ref-select",
                    "Add reference from Gallery…",
                    false,
                    cx,
                );
                action_card = action_card.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(div().flex_1().min_w_0().child(gal_trigger))
                        .child(
                            Button::new("kobo-edit-add-ref-btn")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::FolderOpen))
                                .tooltip("Add external reference image from disk (<image1>–<image4>)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.prompt_add_edit_reference_images(window, cx);
                                })),
                        ),
                );
            }
        } else if tool == KoboTool::Pose {
            let refs = self.comfy.posing_source_images.clone();
            let count = refs.len();
            if count > 0 {
                let mut chips = div().w_full().flex().flex_wrap().items_center().gap_1();
                for (idx, rp) in refs.into_iter().enumerate() {
                    let fname = rp
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("ref")
                        .to_string();
                    chips = chips.child(
                        div()
                            .id(("kobo-pose-ref-chip", idx))
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(theme.secondary)
                            .border_1()
                            .border_color(theme.border)
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.primary)
                                    .child(format!("{}", idx + 1)),
                            )
                            .child(
                                div()
                                    .max_w(px(200.))
                                    .text_base()
                                    .text_color(theme.foreground)
                                    .truncate()
                                    .child(fname),
                            )
                            .child(
                                Button::new(("kobo-pose-ref-rm", idx))
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Remove subject reference")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.remove_pose_source_image(idx, cx);
                                    })),
                            ),
                    );
                }
                action_card = action_card.child(chips);
            }
            if count < 4 {
                let gal_trigger = self.render_picker_trigger(
                    PickerKind::PoseGalleryRef,
                    "kobo-pose-gallery-ref-select",
                    "Add subject reference from Gallery…",
                    false,
                    cx,
                );
                action_card = action_card.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(div().flex_1().min_w_0().child(gal_trigger))
                        .child(
                            Button::new("kobo-pose-add-ref-btn")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::FolderOpen))
                                .tooltip("Add external subject angle reference from disk (up to 4)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.prompt_add_pose_reference_images(window, cx);
                                })),
                        ),
                );
            }
        }

        // Read-only collapsible "Last Prompt" provenance & recovery strip (shows deleted Tip,
        // in-flight render, active image prompt, or last submitted Kōbō prompt — never carrying
        // over into the next command's empty prompt box! Ctrl+↑/↓ recalls full Kōbō history.)
        if let Some((src_lbl, last_prompt, can_restore_deleted)) = self.kobo_active_image_prompt()
            .filter(|(_, _, can_restore)| self.kobo.tool_uses_prompt() || *can_restore)
        {
            let expanded = self.kobo.last_prompt_expanded;
            let one_line: String = last_prompt.split_whitespace().collect::<Vec<_>>().join(" ");
            let yank_txt = last_prompt.clone();
            let copy_txt = last_prompt.clone();
            let has_text = !one_line.is_empty();
            let mut strip = div()
                .id("kobo-last-prompt-strip")
                .test_support()
                .w_full()
                .px_2()
                .py_1()
                .rounded_sm()
                .bg(theme.secondary.opacity(0.45))
                .border_1()
                .border_color(if can_restore_deleted {
                    theme.primary.opacity(0.45)
                } else {
                    theme.border
                })
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .id("kobo-last-prompt-toggle")
                                .test_support()
                                .flex_1()
                                .min_w_0()
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap_1()
                                .tooltip(move |window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(if expanded {
                                        "Collapse last prompt (Ctrl+↑/↓ recalls Kōbō prompt history)"
                                    } else {
                                        "Click to expand full prompt (Ctrl+↑/↓ recalls Kōbō prompt history)"
                                    })
                                    .build(window, cx)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.kobo.last_prompt_expanded =
                                            !this.kobo.last_prompt_expanded;
                                        cx.notify();
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(
                                    Icon::new(if expanded {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .size(px(12.))
                                    .text_color(theme.muted_foreground),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_base()
                                        .font_medium()
                                        .text_color(if can_restore_deleted {
                                            theme.primary
                                        } else {
                                            theme.muted_foreground
                                        })
                                        .child(if expanded {
                                            src_lbl.clone()
                                        } else {
                                            format!("{src_lbl}:")
                                        }),
                                )
                                .when(!expanded && has_text, |row| {
                                    row.child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_base()
                                            .text_color(theme.foreground.opacity(0.78))
                                            .truncate()
                                            .child(one_line),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .when(can_restore_deleted, |r| {
                                    r.child(
                                        Button::new("kobo-last-prompt-restore-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::RotateCcw))
                                            .tooltip("Restore deleted step's tool, mask, refs & prompt")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.kobo_restore_deleted_tip(window, cx);
                                            })),
                                    )
                                })
                                .when(has_text && self.kobo.tool_uses_prompt(), |r| {
                                    r.child(
                                        Button::new("kobo-last-prompt-yank-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::ArrowDownToLine))
                                            .tooltip("Yank into prompt box to edit or re-run (Ctrl+↑/↓ for history)")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.kobo.prompt_input.update(cx, |ed, cx| {
                                                    ed.set_value(yank_txt.clone(), window, cx);
                                                    ed.focus(window, cx);
                                                });
                                                this.status_text = SharedString::from(
                                                    "Yanked last prompt into Kōbō prompt box",
                                                );
                                                cx.notify();
                                            })),
                                    )
                                })
                                .when(has_text, |r| {
                                    r.child(
                                        Button::new("kobo-last-prompt-copy-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Copy))
                                            .tooltip("Copy prompt to clipboard")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    copy_txt.clone(),
                                                ));
                                                this.status_text = SharedString::from(
                                                    "Copied last prompt to clipboard",
                                                );
                                                cx.notify();
                                            })),
                                    )
                                }),
                        ),
                );
            if expanded && has_text {
                strip = strip.child(
                    div()
                        .id("kobo-last-prompt-body")
                        .test_support()
                        .w_full()
                        .max_h(px(140.))
                        .overflow_y_scroll()
                        .pt_1()
                        .border_t_1()
                        .border_color(theme.border.opacity(0.6))
                        .text_base()
                        .text_color(theme.foreground)
                        .child(last_prompt),
                );
            }
            action_card = action_card.child(strip);
        }

        // Prompt textarea for prompt-driven tools (with vertical resize grip right underneath!)
        if self.kobo.tool_uses_prompt() {
            action_card = action_card
                .child(
                    div()
                        .id("kobo-inspector-prompt-input")
                        .test_support()
                        .w_full()
                        .h(px(self.kobo.prompt_height))
                        .child(
                            Textarea::new(&self.kobo.prompt_input)
                                .h_full()
                                .text_base(),
                        ),
                )
                .child(
                    div()
                        .id("kobo-prompt-resize-bar")
                        .test_support()
                        .w_full()
                        .h(px(6.))
                        .cursor_row_resize()
                        .hover(|s| s.bg(theme.primary.opacity(0.12)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                if ev.click_count >= 2 {
                                    this.kobo.prompt_height = 92.0;
                                    this.kobo.active_resize = None;
                                    this.persist_config();
                                    cx.stop_propagation();
                                    cx.notify();
                                    return;
                                }
                                this.kobo.active_resize = Some((
                                    KoboResizeKind::Prompt,
                                    ev.position,
                                    this.kobo.prompt_height,
                                ));
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .w(px(32.))
                                .h(px(2.))
                                .rounded_full()
                                .bg(theme.border),
                        ),
                );
        }

        // Guidance card for Erase Object (reflects top-bar Erase workflow: sdxl-fooocus-remove or lama-remove)
        if tool == KoboTool::Erase {
            let erase_wf = self.active_comfy_erase_workflow_summary();
            let erase_wf_label = self
                .kobo_effective_erase_workflow_stem()
                .unwrap_or_else(|| "sdxl-fooocus-remove".to_string());
            let is_fast = erase_wf
                .as_ref()
                .is_some_and(|w| w.info.is_promptless_inpaint())
                || erase_wf_label.to_ascii_lowercase().contains("lama");
            let note_text = if is_fast {
                format!(
                    "Fast spot-heal ({erase_wf_label}) — best for tiny marks or wires. Switch Erase workflow in the top bar for generative removal."
                )
            } else {
                format!(
                    "Paint over the full object including its cast shadow ({erase_wf_label}). Hold Alt to subtract from the mask."
                )
            };
            action_card = action_card.child(
                div()
                    .id("kobo-erase-info-note")
                    .test_support()
                    .w_full()
                    .p_2()
                    .rounded_md()
                    .bg(theme.secondary.opacity(0.4))
                    .border_1()
                    .border_color(theme.border)
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child(note_text),
            );
        }

        // Warning when a Qwen workflow is selected in Outpaint mode (Qwen 2.1 is reference-edit
        // conditioned, not mask-fill trained, so it copies padded margins instead of extending).
        if tool == KoboTool::Outpaint {
            let active_wf = self
                .kobo
                .workflow_override
                .clone()
                .or_else(|| self.active_comfy_outpaint_workflow_stem())
                .unwrap_or_default();
            if active_wf.to_ascii_lowercase().contains("qwen") {
                let good_fallback = self
                    .comfy
                    .workflows
                    .iter()
                    .find(|w| {
                        w.info.role == WorkflowRole::Inpaint
                            && w.stem.eq_ignore_ascii_case("sdxl-fooocus-inpaint")
                    })
                    .or_else(|| {
                        self.comfy.workflows.iter().find(|w| {
                            w.info.role == WorkflowRole::Inpaint
                                && !w.info.is_promptless_inpaint()
                                && !w.stem.to_ascii_lowercase().contains("qwen")
                        })
                    })
                    .map(|w| w.stem.clone());
                action_card = action_card.child(
                    div()
                        .id("kobo-outpaint-qwen-warn")
                        .test_support()
                        .w_full()
                        .p_2()
                        .rounded_md()
                        .bg(theme.warning.opacity(0.12))
                        .border_1()
                        .border_color(theme.warning.opacity(0.55))
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .gap_1p5()
                                .child(
                                    Icon::new(IconName::TriangleAlert)
                                        .small()
                                        .text_color(theme.warning),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_base()
                                        .text_color(theme.foreground)
                                        .child(
                                            "Qwen 2.1 cannot Outpaint (it copies padded margins). Use SDXL Fooocus Inpaint for canvas expansion.",
                                        ),
                                ),
                        )
                        .when_some(good_fallback, |box_d, fallback_stem| {
                            let btn_label = format!("Switch to {fallback_stem}");
                            box_d.child(
                                Button::new("kobo-outpaint-switch-flux-btn")
                                    .outline()
                                    .large()
                                    .h(px(26.))
                                    .px_2()
                                    .w_full()
                                    .label(btn_label)
                                    .tooltip("Switch top-bar Outpaint workflow for seamless expansion")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_outpaint_comfy_workflow(&fallback_stem, cx);
                                    })),
                            )
                        }),
                );
            }
        }

        // Tool-specific primary action row
        match tool {
            KoboTool::Pan => {
                if let Some(ref p) = active_path {
                    let item = self.resolve_deck_item_by_path(p);
                    let summary = item
                        .as_ref()
                        .map(|it| it.summary_line())
                        .unwrap_or_else(|| self.kobo.filename.clone());
                    let p_copy = p.clone();
                    let p_ext = p.clone();
                    action_card = action_card
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child(summary),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("kobo-pan-copy-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Copy))
                                        .tooltip("Copy image to clipboard")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.copy_image_file_to_clipboard(&p_copy, cx);
                                        })),
                                )
                                .child(
                                    Button::new("kobo-pan-open-ext-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::ExternalLink))
                                        .tooltip("Open in OS Viewer")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let uri = format!("file://{}", p_ext.display());
                                            open_external_target(&uri);
                                            this.status_text = SharedString::from(format!(
                                                "Opened {}",
                                                p_ext.display()
                                            ));
                                            cx.notify();
                                        })),
                                ),
                        );
                }
            }
            KoboTool::Vision => {
                let v_busy = self.kobo.vision_busy;
                let v_action = self.kobo.vision_action;
                let v_status = self.kobo.vision_status.clone();
                let v_err = self.kobo.vision_error.clone();
                let critique_opt = self.kobo.vision_critique.clone();
                let reverse_opt = self.kobo.vision_reverse.clone();
                let hover_bg = theme.list_hover;
                let fg_hover = theme.foreground;

                // 1. Primary imperative actions (Critique | Reverse Prompt + red Stop when busy)
                action_card = action_card
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div().flex_1().min_w_0().child(
                                    Button::new("kobo-vision-critique-btn")
                                        .primary()
                                        .large()
                                        .h(px(28.))
                                        .w_full()
                                        .px_2()
                                        .icon(Icon::new(IconName::Sparkles))
                                        .label(if v_busy
                                            && v_action == Some(KoboVisionAction::Critique)
                                        {
                                            "Critiquing…"
                                        } else {
                                            "Critique"
                                        })
                                        .tooltip("Analyze image and suggest 1-click Kōbō fixes")
                                        .disabled(!has_img || v_busy)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.kobo_run_vision_action(
                                                KoboVisionAction::Critique,
                                                window,
                                                cx,
                                            );
                                        })),
                                ),
                            )
                            .child(
                                div().flex_1().min_w_0().child(
                                    Button::new("kobo-vision-reverse-btn")
                                        .outline()
                                        .large()
                                        .h(px(28.))
                                        .w_full()
                                        .px_2()
                                        .icon(Icon::new(IconName::FileText))
                                        .label(if v_busy
                                            && v_action == Some(KoboVisionAction::ReversePrompt)
                                        {
                                            "Extracting…"
                                        } else {
                                            "Reverse Prompt"
                                        })
                                        .tooltip(
                                            "Extract a clean render-ready prompt and sync to Active Directive",
                                        )
                                        .disabled(!has_img || v_busy)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.kobo_run_vision_action(
                                                KoboVisionAction::ReversePrompt,
                                                window,
                                                cx,
                                            );
                                        })),
                                ),
                            )
                            .when(v_busy, |row| {
                                row.child(
                                    Button::new("kobo-vision-stop-btn")
                                        .danger()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .icon(Icon::new(IconName::Square))
                                        .label("Stop")
                                        .tooltip("Stop Vision analysis (Ctrl+.)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.kobo_stop_vision(cx);
                                        })),
                                )
                            }),
                    )
                    // 2. Slim full-width selectable handoff row -> Continue in Chat (deep Q&A)
                    .child(
                        div()
                            .id("kobo-vision-continue-chat-btn")
                            .test_support()
                            .w_full()
                            .min_h(px(26.))
                            .px_2()
                            .py(px(2.))
                            .rounded(px(2.))
                            .border_b_1()
                            .border_color(theme.border.opacity(0.65))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1p5()
                            .when(has_img, |d| {
                                d.cursor_pointer()
                                    .hover(move |s| s.bg(hover_bg).text_color(fg_hover))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.kobo_vision_continue_in_chat(window, cx);
                                    }))
                            })
                            .when(!has_img, |d| d.opacity(0.45))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .min_w_0()
                                    .child(
                                        Icon::new(IconName::MessageSquareText)
                                            .size(px(15.))
                                            .text_color(theme.primary),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_medium()
                                            .text_color(theme.foreground)
                                            .truncate()
                                            .child("Continue in Chat"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .text_base()
                                    .text_color(theme.muted_foreground)
                                    .child("Ask follow-ups")
                                    .child(Icon::new(IconName::ChevronRight).size(px(14.))),
                            ),
                    )
                    // 3. Live busy progress strip
                    .when_some(v_status.filter(|_| v_busy), |card, status_txt| {
                        card.child(
                            div()
                                .id("kobo-vision-busy-strip")
                                .test_support()
                                .w_full()
                                .px_2()
                                .py_1()
                                .rounded(px(2.))
                                .bg(theme.primary.opacity(0.10))
                                .border_l_2()
                                .border_color(theme.primary)
                                .text_base()
                                .text_color(theme.foreground)
                                .truncate()
                                .child(status_txt),
                        )
                    })
                    // 4. Error strip (only when failed)
                    .when_some(v_err, |card, err_txt| {
                        card.child(
                            div()
                                .id("kobo-vision-error-strip")
                                .test_support()
                                .w_full()
                                .px_2()
                                .py_1()
                                .rounded(px(2.))
                                .bg(theme.danger.opacity(0.10))
                                .border_l_2()
                                .border_color(theme.danger)
                                .text_base()
                                .text_color(theme.danger)
                                .child(err_txt),
                        )
                    })
                    // 5. Compact Clickable Critique Fix Cards + Pop-out Reader
                    .when_some(critique_opt, |card, critique| {
                        let md_reader = critique.to_reader_markdown();
                        let md_copy = md_reader.clone();
                        let fix_count = critique.fixes.len();
                        let mut section = div()
                            .id("kobo-vision-critique-section")
                            .test_support()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .w_full()
                                    .pb(px(2.))
                                    .border_b_1()
                                    .border_color(theme.border)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_base()
                                                    .font_semibold()
                                                    .text_color(theme.foreground)
                                                    .child("Critique"),
                                            )
                                            .when(fix_count > 0, |d| {
                                                d.child(
                                                    div()
                                                        .text_base()
                                                        .text_color(theme.muted_foreground)
                                                        .child(format!("· {fix_count} fixes")),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .gap_0p5()
                                            .child(Self::render_ghost_icon_control(
                                                "kobo-vision-critique-reader-btn",
                                                IconName::Maximize2,
                                                false,
                                                false,
                                                "Open formatted Critique in Reader",
                                                cx.listener(move |this, _, _, cx| {
                                                    this.kobo_open_vision_reader(
                                                        "Vision Critique",
                                                        md_reader.clone(),
                                                        cx,
                                                    );
                                                }),
                                                &theme,
                                            ))
                                            .child(Self::render_ghost_icon_control(
                                                "kobo-vision-critique-copy-btn",
                                                IconName::Copy,
                                                false,
                                                false,
                                                "Copy Critique to clipboard",
                                                cx.listener(move |this, _, _, cx| {
                                                    cx.write_to_clipboard(
                                                        ClipboardItem::new_string(md_copy.clone()),
                                                    );
                                                    this.status_text = SharedString::from(
                                                        "Copied Vision Critique",
                                                    );
                                                    cx.notify();
                                                }),
                                                &theme,
                                            )),
                                    ),
                            )
                            .when(!critique.summary.trim().is_empty(), |sec| {
                                sec.child(
                                    div()
                                        .w_full()
                                        .text_base()
                                        .text_color(theme.foreground)
                                        .child(critique.summary.clone()),
                                )
                            });

                        if critique.fixes.is_empty() {
                            let md_fallback = critique.to_reader_markdown();
                            section = section.child(
                                div()
                                    .id("kobo-vision-critique-open-notes")
                                    .test_support()
                                    .w_full()
                                    .px_2()
                                    .py_1()
                                    .rounded(px(2.))
                                    .border_l_2()
                                    .border_color(theme.primary)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hover_bg).text_color(fg_hover))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.kobo_open_vision_reader(
                                            "Vision Critique",
                                            md_fallback.clone(),
                                            cx,
                                        );
                                    }))
                                    .child(
                                        div()
                                            .text_base()
                                            .font_medium()
                                            .text_color(theme.primary)
                                            .child("Open formatted notes in Reader"),
                                    )
                                    .child(
                                        Icon::new(IconName::Maximize2)
                                            .size(px(14.))
                                            .text_color(theme.primary),
                                    ),
                            );
                        } else {
                            let mut list = div()
                                .id("kobo-vision-fix-list")
                                .test_support()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(2.));
                            for (idx, fix) in critique.fixes.iter().enumerate() {
                                let fix_click = fix.clone();
                                let sev_color = match fix.severity.as_str() {
                                    "high" => theme.danger,
                                    "polish" => theme.muted_foreground,
                                    _ => theme.primary,
                                };
                                let target_icon = match fix.target {
                                    KoboVisionFixTarget::Inpaint => IconName::Brush,
                                    KoboVisionFixTarget::Edit => IconName::Pencil,
                                    KoboVisionFixTarget::Erase => IconName::Eraser,
                                    KoboVisionFixTarget::ToneColor => IconName::Palette,
                                    KoboVisionFixTarget::DetailOptics => IconName::Aperture,
                                    KoboVisionFixTarget::Crop => IconName::Crop,
                                    KoboVisionFixTarget::Outpaint => IconName::Expand,
                                };
                                let action_lbl = fix.target.short_action_label();
                                list = list.child(
                                    div()
                                        .id(SharedString::from(format!(
                                            "kobo-vision-fix-card-{idx}"
                                        )))
                                        .test_support()
                                        .relative()
                                        .w_full()
                                        .pl_2p5()
                                        .pr_2()
                                        .py_1()
                                        .rounded(px(2.))
                                        .border_b_1()
                                        .border_color(theme.border.opacity(0.45))
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(hover_bg))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.kobo_apply_vision_fix(
                                                fix_click.clone(),
                                                window,
                                                cx,
                                            );
                                        }))
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .absolute()
                                                .left_0()
                                                .top(px(3.))
                                                .bottom(px(3.))
                                                .w(px(2.5))
                                                .rounded_full()
                                                .bg(sev_color),
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_base()
                                                        .font_semibold()
                                                        .text_color(theme.foreground)
                                                        .truncate()
                                                        .child(fix.title.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .flex()
                                                        .items_center()
                                                        .gap_1()
                                                        .text_base()
                                                        .font_medium()
                                                        .text_color(theme.primary)
                                                        .child(
                                                            Icon::new(target_icon).size(px(14.)),
                                                        )
                                                        .child(action_lbl)
                                                        .child(
                                                            Icon::new(IconName::ChevronRight)
                                                                .size(px(13.)),
                                                        ),
                                                ),
                                        )
                                        .when(!fix.issue.trim().is_empty(), |row| {
                                            row.child(
                                                div()
                                                    .w_full()
                                                    .text_base()
                                                    .text_color(theme.muted_foreground)
                                                    .child(fix.issue.clone()),
                                            )
                                        }),
                                );
                            }
                            section = section.child(list);
                        }
                        card.child(section)
                    })
                    // 6. Reverse Prompt Section (Active Directive Sync + Copy / Edit / Inpaint / Reader)
                    .when_some(reverse_opt, |card, rev| {
                        let prompt_copy = rev.prompt.clone();
                        let md_reader = rev.to_reader_markdown();
                        let md_preview_click = md_reader.clone();
                        card.child(
                            div()
                                .id("kobo-vision-reverse-section")
                                .test_support()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .w_full()
                                        .pb(px(2.))
                                        .border_b_1()
                                        .border_color(theme.border)
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .text_base()
                                                        .font_semibold()
                                                        .text_color(theme.foreground)
                                                        .child("Reverse Prompt"),
                                                )
                                                .child(
                                                    div()
                                                        .text_base()
                                                        .font_medium()
                                                        .text_color(theme.primary)
                                                        .child("· Synced"),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .flex()
                                                .items_center()
                                                .gap_0p5()
                                                .child(Self::render_ghost_icon_control(
                                                    "kobo-vision-reverse-reader-btn",
                                                    IconName::Maximize2,
                                                    false,
                                                    false,
                                                    "Open Reverse Prompt in Reader",
                                                    cx.listener(move |this, _, _, cx| {
                                                        this.kobo_open_vision_reader(
                                                            "Reverse Prompt",
                                                            md_reader.clone(),
                                                            cx,
                                                        );
                                                    }),
                                                    &theme,
                                                ))
                                                .child(Self::render_ghost_icon_control(
                                                    "kobo-vision-reverse-copy-btn",
                                                    IconName::Copy,
                                                    false,
                                                    false,
                                                    "Copy Reverse Prompt to clipboard",
                                                    cx.listener(move |this, _, _, cx| {
                                                        cx.write_to_clipboard(
                                                            ClipboardItem::new_string(
                                                                prompt_copy.clone(),
                                                            ),
                                                        );
                                                        this.status_text = SharedString::from(
                                                            "Copied Reverse Prompt",
                                                        );
                                                        cx.notify();
                                                    }),
                                                    &theme,
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("kobo-vision-reverse-preview")
                                        .test_support()
                                        .w_full()
                                        .max_h(px(108.))
                                        .overflow_y_scroll()
                                        .px_2()
                                        .py_1()
                                        .rounded(px(2.))
                                        .bg(theme.secondary.opacity(0.32))
                                        .border_l_2()
                                        .border_color(theme.primary)
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(hover_bg))
                                        .text_base()
                                        .text_color(theme.foreground)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.kobo_open_vision_reader(
                                                "Reverse Prompt",
                                                md_preview_click.clone(),
                                                cx,
                                            );
                                        }))
                                        .child(rev.prompt.clone()),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            div()
                                                .id("kobo-vision-reverse-edit-btn")
                                                .test_support()
                                                .flex_1()
                                                .min_h(px(26.))
                                                .px_2()
                                                .py(px(2.))
                                                .rounded(px(2.))
                                                .cursor_pointer()
                                                .hover(move |s| {
                                                    s.bg(hover_bg).text_color(fg_hover)
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .gap_1()
                                                .text_base()
                                                .font_medium()
                                                .text_color(theme.primary)
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.kobo_send_reverse_prompt_to_tool(
                                                        KoboTool::Edit,
                                                        window,
                                                        cx,
                                                    );
                                                }))
                                                .child(Icon::new(IconName::Pencil).size(px(14.)))
                                                .child("Send to Edit"),
                                        )
                                        .child(div().w(px(1.)).h(px(14.)).bg(theme.border))
                                        .child(
                                            div()
                                                .id("kobo-vision-reverse-inpaint-btn")
                                                .test_support()
                                                .flex_1()
                                                .min_h(px(26.))
                                                .px_2()
                                                .py(px(2.))
                                                .rounded(px(2.))
                                                .cursor_pointer()
                                                .hover(move |s| {
                                                    s.bg(hover_bg).text_color(fg_hover)
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .gap_1()
                                                .text_base()
                                                .font_medium()
                                                .text_color(theme.primary)
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.kobo_send_reverse_prompt_to_tool(
                                                        KoboTool::Mask,
                                                        window,
                                                        cx,
                                                    );
                                                }))
                                                .child(Icon::new(IconName::Brush).size(px(14.)))
                                                .child("Send to Inpaint"),
                                        ),
                                ),
                        )
                    })
                    // 7. Compact empty-state hint before first run on this image
                    .when(
                        !v_busy
                            && self.kobo.vision_critique.is_none()
                            && self.kobo.vision_reverse.is_none()
                            && self.kobo.vision_error.is_none(),
                        |card| {
                            card.child(
                                div()
                                    .w_full()
                                    .text_base()
                                    .text_color(theme.muted_foreground)
                                    .child(
                                        "Run Critique for 1-click editing fixes, extract a Reverse Prompt straight to Active Directive, or Continue in Chat for open-ended questions.",
                                    ),
                            )
                        },
                    );
            }
            _ => {
                let run_disabled = !has_img
                    || (matches!(tool, KoboTool::Mask | KoboTool::Erase)
                        && self.kobo.mask_strokes.is_empty()
                        && !self.kobo.mask_invert)
                    || (tool == KoboTool::Outpaint && self.kobo.outpaint_pad.is_empty());
                action_card = action_card.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div().flex_1().min_w_0().child(
                                Button::new("kobo-run-active-btn")
                                    .primary()
                                    .large()
                                    .h(px(30.))
                                    .w_full()
                                    .icon(run_icon)
                                    .label(if busy && tool != KoboTool::Crop {
                                        format!("Queue {run_label}")
                                    } else {
                                        run_label.to_string()
                                    })
                                    .disabled(run_disabled)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.kobo_run_active_tool(window, cx);
                                    })),
                            ),
                        )
                        .when(busy && tool != KoboTool::Crop, |row| {
                            row.child(
                                Button::new("kobo-action-stop-btn")
                                    .danger()
                                    .large()
                                    .h(px(30.))
                                    .px_2p5()
                                    .icon(Icon::new(IconName::Square))
                                    .label("Stop")
                                    .tooltip("Stop active ComfyUI render (Ctrl+.)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.stop_generation(cx);
                                    })),
                            )
                        }),
                );
            }
        }
        action_card.into_any_element()
    }

    /// Right Collapsible Inspector & Prompt Dock (`320px` wide — Tool Prompt + Live Queue + Session Gallery).
    #[inline(never)]
    fn render_kobo_inspector_dock(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let active_path = self.kobo.path.clone();
        let busy = self.comfy.busy;
        let queue_len = self.comfy.queue.len();

        // Live Render & FIFO Queue Status Card
        let queue_card = (busy || queue_len > 0).then(|| {
            let status_line = self
                .comfy
                .progress
                .as_ref()
                .map(|p| p.format_status())
                .unwrap_or_else(|| format!("{queue_len} queued"));
            let pct = self
                .comfy
                .progress
                .as_ref()
                .and_then(|p| match (p.step, p.max_steps) {
                    (Some(s), Some(m)) if m > 0 => Some((s as f32 / m as f32).clamp(0.0, 1.0)),
                    _ => None,
                });
            div()
                .id("kobo-inspector-queue-card")
                .test_support()
                .flex_shrink_0()
                .px_2p5()
                .py_2()
                .bg(theme.primary.opacity(0.08))
                .border_b_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_base()
                                .font_semibold()
                                .text_color(theme.foreground)
                                .truncate()
                                .child(status_line),
                        )
                        .child(
                            Button::new("kobo-cancel-render-btn")
                                .danger()
                                .xsmall()
                                .icon(Icon::new(IconName::Square))
                                .tooltip("Stop active ComfyUI render (Ctrl+.)")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.stop_generation(cx);
                                })),
                        ),
                )
                .when_some(pct, |c, frac| {
                    c.child(
                        div()
                            .w_full()
                            .h(px(4.))
                            .rounded_sm()
                            .bg(theme.secondary)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(frac))
                                    .bg(theme.primary),
                            ),
                    )
                })
                .when(queue_len > 0, |c| {
                    c.child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(format!("+{queue_len} waiting in FIFO queue")),
                    )
                })
        });

        // Gallery Strip (respects DeckScope dropdown + Stacked branch-tip grouping!)
        let in_trash_scope = self.deck.scope == DeckScope::Trash;
        let raw_gallery_items: Vec<DeckItem> = self
            .deck
            .items
            .iter()
            .filter(|it| if in_trash_scope { it.in_trash } else { !it.in_trash })
            .take(120)
            .cloned()
            .collect();
        let gallery_entries = self.build_stacked_gallery_entries(&raw_gallery_items);
        let gallery_count = gallery_entries.len();

        // Responsive Gallery grid (automatically scales tile columns as Inspector resizes!)
        let inner_w = (self.kobo.inspector_width - 34.0).max(180.0);
        let cols = ((inner_w + 6.0) / 138.0).floor().clamp(2.0, 5.0);
        let tile_w = ((inner_w - (cols - 1.0) * 6.0) / cols).floor().max(80.0);
        let tile_h = (tile_w * 0.72).round().max(60.0);

        let mut grid = div()
            .w_full()
            .flex()
            .flex_wrap()
            .gap_1p5()
            .p_2();
        if gallery_entries.is_empty() {
            grid = grid.child(
                div()
                    .w_full()
                    .py_6()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(if in_trash_scope {
                                "Trash is empty"
                            } else if self.deck.scope == DeckScope::Starred {
                                "No Favorites yet"
                            } else {
                                "No images in this Gallery"
                            }),
                    ),
            );
        }
        for (idx, entry) in gallery_entries.into_iter().enumerate() {
            let it = entry.item;
            let is_cur = !it.in_trash && active_path.as_ref() == Some(&it.path);
            let is_trashed_item = it.in_trash;
            let p_click = it.path.clone();
            let p_ctx = it.path.clone();
            let p_restore = it.path.clone();
            let p_del = it.path.clone();
            let p_stack = it.path.clone();
            let is_confirm_del = self.deck.confirm_delete_trash_path.as_ref() == Some(&it.path);
            let src = it.thumb_path.clone().unwrap_or_else(|| it.path.clone());
            let stack_count = entry.stack_count;
            let has_forks = entry.has_forks;
            let is_expanded = entry.is_expanded;
            let is_stack_child = entry.is_stack_child;
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("kobo-gallery-thumb-{idx}")))
                    .test_support()
                    .relative()
                    .w(px(tile_w))
                    .h(px(tile_h))
                    .rounded_md()
                    .overflow_hidden()
                    .cursor_pointer()
                    .border_2()
                    .border_color(if is_cur {
                        theme.primary
                    } else if is_stack_child {
                        theme.primary.opacity(0.42)
                    } else {
                        theme.border
                    })
                    .bg(theme.secondary.opacity(0.4))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            if is_trashed_item {
                                this.status_text = SharedString::from(
                                    "Image is in Trash — click Restore (↩) to edit in Kōbō",
                                );
                                cx.notify();
                            } else {
                                this.kobo_load_image(p_click.clone(), false, cx);
                                this.kobo.focus_handle.focus(window, cx);
                            }
                            cx.stop_propagation();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.open_image_context_menu(
                                p_ctx.clone(),
                                ev.position,
                                is_trashed_item,
                                window,
                                cx,
                            );
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        img(src)
                            .size_full()
                            .object_fit(gpui_kit::gpui::ObjectFit::Cover)
                            .when(is_trashed_item, |el| el.opacity(0.75))
                            .when(is_stack_child, |el| el.opacity(0.88)),
                    )
                    .when(!is_trashed_item && stack_count > 1, |card| {
                        let stack_tip = if is_expanded {
                            format!("Collapse {stack_count}-step edit stack")
                        } else if has_forks {
                            format!("Expand {stack_count}-step forked branch stack")
                        } else {
                            format!("Expand {stack_count}-step edit stack")
                        };
                        card.child(
                            div()
                                .id(SharedString::from(format!("kobo-gallery-stack-badge-{idx}")))
                                .test_support()
                                .absolute()
                                .bottom_1()
                                .left_1()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(if is_expanded {
                                    theme.primary
                                } else {
                                    theme.background.opacity(0.86)
                                })
                                .border_1()
                                .border_color(if is_expanded {
                                    theme.primary
                                } else {
                                    theme.border
                                })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap_0p5()
                                .tooltip(move |window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(stack_tip.clone())
                                        .build(window, cx)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.toggle_gallery_stack_expand(p_stack.clone(), cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(
                                    Icon::new(if has_forks {
                                        IconName::GitBranch
                                    } else {
                                        IconName::Layers
                                    })
                                    .size(px(12.))
                                    .text_color(if is_expanded {
                                        theme.primary_foreground
                                    } else {
                                        theme.primary
                                    }),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(if is_expanded {
                                            theme.primary_foreground
                                        } else {
                                            theme.foreground
                                        })
                                        .child(format!("{stack_count}")),
                                ),
                        )
                    })
                    .when(is_stack_child, |card| {
                        card.child(
                            div()
                                .absolute()
                                .top_1()
                                .left_1()
                                .p_0p5()
                                .rounded_sm()
                                .bg(theme.background.opacity(0.82))
                                .child(
                                    Icon::new(IconName::CornerDownRight)
                                        .size(px(12.))
                                        .text_color(theme.primary),
                                ),
                        )
                    })
                    .when(is_trashed_item, |card| {
                        card.child(
                            div()
                                .absolute()
                                .top_1()
                                .right_1()
                                .flex()
                                .items_center()
                                .gap_1()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(
                                    Button::new(SharedString::from(format!("kobo-trash-restore-{idx}")))
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::RotateCcw))
                                        .tooltip("Restore image from Trash")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.restore_deck_item_path(&p_restore, cx);
                                        })),
                                )
                                .child({
                                    let b = Button::new(SharedString::from(format!(
                                        "kobo-trash-delete-{idx}"
                                    )))
                                    .xsmall()
                                    .icon(Icon::new(IconName::Flame))
                                    .tooltip(if is_confirm_del {
                                        "Click again to permanently delete from disk"
                                    } else {
                                        "Permanently delete from disk (2-click confirm)"
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.deck.confirm_delete_trash_path.as_ref()
                                            == Some(&p_del)
                                        {
                                            this.delete_trashed_deck_item_path(&p_del, cx);
                                        } else {
                                            this.deck.confirm_delete_trash_path =
                                                Some(p_del.clone());
                                            this.deck.confirm_empty_trash = false;
                                            this.status_text = SharedString::from(
                                                "Click flame again to permanently delete this image",
                                            );
                                            cx.notify();
                                        }
                                    }));
                                    if is_confirm_del { b.danger() } else { b.outline() }
                                }),
                        )
                    })
                    .when(it.starred, |card| {
                        card.child(
                            div()
                                .absolute()
                                .top_1()
                                .right_1()
                                .child(
                                    Icon::new(IconName::StarFill)
                                        .xsmall()
                                        .text_color(theme.warning),
                                ),
                        )
                    }),
            );
        }

        // Exclusive Milestone Inspector Panel:
        // Shown when inspecting a historic milestone (left-click) OR editing a Tip in place
        // (right-click → `Edit Step & Replay`). Replaces `action_card` cleanly so editing a step
        // is never confused with creating a brand-new edit! Commit & Replay execute directly here.
        let milestone_card: Option<AnyElement> = if self.kobo.milestone_panel_active {
            self.kobo
                .inspected_milestone_id
                .as_deref()
                .and_then(|mid| {
                    let tl = self.kobo.timeline.as_ref()?;
                    let node = tl.node(mid)?;
                    if node.parent_id.is_none() {
                        return None;
                    }
                    let is_origin = false;
                    let is_historic = tl.is_historic(mid);
                    let nid_sup = node.id.clone();
                    let nid_del = node.id.clone();
                    let nid_save = node.id.clone();
                    let nid_seed = node.id.clone();
                    let nid_replay = node.id.clone();
                    let nid_fork = node.id.clone();
                    let nid_restore = node.id.clone();
                    let has_prompt = node.op.prompt_text().is_some() && !node.op.is_erase_op();
                    let prompt_dirty = has_prompt
                        && node.op.prompt_text().is_some_and(|saved| {
                            self.kobo.milestone_prompt_input.read(cx).value().trim() != saved.trim()
                        });
                    let has_seed = !is_origin && (node.op.seed().is_some() || has_prompt);
                    let summary = node.op.detail_summary();
                    let step_num = tl.active_lineage_index();
                    let title = format!("#{step_num} · {}", node.op.short_label());
                    let step_icon = if node.op.is_erase_op() {
                        Icon::new(IconName::Eraser)
                    } else {
                        match node.op {
                            MilestoneOp::Origin => Icon::new(IconName::Image),
                            MilestoneOp::Crop { .. } => Icon::new(IconName::Crop),
                            MilestoneOp::Finish { .. } => Icon::new(IconName::SlidersHorizontal),
                            MilestoneOp::Inpaint { .. } => Icon::new(IconName::Brush),
                            MilestoneOp::Outpaint { .. } => Icon::new(IconName::Expand),
                            MilestoneOp::Cutout { .. } => Icon::new(IconName::Scissors),
                            MilestoneOp::Edit { .. } => Icon::new(IconName::Pencil),
                            MilestoneOp::Pose { .. } => pose_icon(),
                            MilestoneOp::Upscale { .. } => Icon::new(IconName::Scaling),
                        }
                    };
                    let suppressed = node.suppressed;
                    let stale = node.stale;
                    let stale_count = tl.stale_replay_chain().len();
                    let replay_busy = self.comfy.busy || !self.kobo.replay_queue.is_empty();
                    let warn = node.geometry_warning.clone();

                    let mut card = div()
                        .id("kobo-milestone-inspector-card")
                        .test_support()
                        .flex_shrink_0()
                        .p_2p5()
                        .border_b_1()
                        .border_color(theme.border)
                        .bg(theme.secondary.opacity(0.28))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_1()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .min_w_0()
                                        .child(step_icon.small().text_color(theme.primary))
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(theme.foreground)
                                                .truncate()
                                                .child(title),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .when(!is_origin, |r| {
                                            r.child(Self::render_ghost_icon_control(
                                                "kobo-ms-restore-fork-btn",
                                                IconName::RotateCcw,
                                                false,
                                                false,
                                                "Restore this pass's tool, mask & prompt on its input image to fork",
                                                cx.listener(move |this, _, window, cx| {
                                                    this.kobo_timeline_restore_and_fork(
                                                        &nid_restore, window, cx,
                                                    );
                                                }),
                                                &theme,
                                            ))
                                        })
                                        .child(Self::render_ghost_icon_control(
                                            "kobo-ms-fork-btn",
                                            IconName::GitBranch,
                                            false,
                                            false,
                                            "Fork a new branch after this pass",
                                            cx.listener(move |this, _, window, cx| {
                                                this.kobo_timeline_fork_from(
                                                    &nid_fork, window, cx,
                                                );
                                            }),
                                            &theme,
                                        ))
                                        .when(has_seed, |r| {
                                            r.child(Self::render_ghost_icon_control(
                                                "kobo-ms-reroll-seed-btn",
                                                IconName::Sparkles,
                                                false,
                                                false,
                                                "Re-roll seed for this pass",
                                                cx.listener(move |this, _, _, cx| {
                                                    this.kobo_timeline_apply_milestone_edit(
                                                        &nid_seed, true, cx,
                                                    );
                                                }),
                                                &theme,
                                            ))
                                        })
                                        .when(is_historic, |r| {
                                            r.child(Self::render_ghost_icon_control(
                                                "kobo-ms-suppress-btn",
                                                IconName::EyeOff,
                                                suppressed,
                                                false,
                                                if suppressed {
                                                    "Unsuppress pass"
                                                } else {
                                                    "Suppress pass (skip during replay)"
                                                },
                                                cx.listener(move |this, _, _, cx| {
                                                    this.kobo_timeline_toggle_suppress(&nid_sup, cx);
                                                }),
                                                &theme,
                                            ))
                                        })
                                        .when(!is_origin, |r| {
                                            r.child(Self::render_ghost_icon_control(
                                                "kobo-ms-delete-btn",
                                                IconName::Trash,
                                                false,
                                                false,
                                                if is_historic {
                                                    "Remove pass from timeline"
                                                } else {
                                                    "Delete Tip (promotes previous pass to Tip)"
                                                },
                                                cx.listener(move |this, _, window, cx| {
                                                    this.kobo_timeline_delete(&nid_del, window, cx);
                                                }),
                                                &theme,
                                            ))
                                        })
                                        .child(Self::render_ghost_icon_control(
                                            "kobo-ms-exit-btn",
                                            IconName::X,
                                            false,
                                            false,
                                            "Return to newest tip (Action Panel)",
                                            cx.listener(|this, _, window, cx| {
                                                this.kobo_timeline_return_to_tip(window, cx);
                                            }),
                                            &theme,
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child(summary),
                        );

                    if let Some(w_txt) = warn {
                        card = card.child(
                            div()
                                .text_base()
                                .text_color(theme.warning)
                                .child(w_txt),
                        );
                    } else if stale && !suppressed {
                        card = card.child(
                            div()
                                .text_base()
                                .text_color(theme.warning)
                                .child("Modified — click Replay below to update downstream passes"),
                        );
                    }

                    if has_prompt {
                        card = card
                            .child(
                                div()
                                    .id("kobo-milestone-prompt-input")
                                    .test_support()
                                    .w_full()
                                    .h(px(self.kobo.milestone_prompt_height))
                                    .child(
                                        Textarea::new(&self.kobo.milestone_prompt_input)
                                            .h_full()
                                            .text_base(),
                                    ),
                            )
                            .child(
                                div()
                                    .id("kobo-milestone-prompt-resize-bar")
                                    .test_support()
                                    .w_full()
                                    .h(px(6.))
                                    .cursor_row_resize()
                                    .hover(|s| s.bg(theme.primary.opacity(0.12)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                            if ev.click_count >= 2 {
                                                this.kobo.milestone_prompt_height = 76.0;
                                                this.kobo.active_resize = None;
                                                this.persist_config();
                                                cx.stop_propagation();
                                                cx.notify();
                                                return;
                                            }
                                            this.kobo.active_resize = Some((
                                                KoboResizeKind::MilestonePrompt,
                                                ev.position,
                                                this.kobo.milestone_prompt_height,
                                            ));
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    )
                                    .child(
                                        div()
                                            .w(px(32.))
                                            .h(px(2.))
                                            .rounded_full()
                                            .bg(theme.border),
                                    ),
                            );
                    }

                    if is_origin {
                        card = card
                            .child(
                                div()
                                    .text_base()
                                    .text_color(theme.muted_foreground)
                                    .child("Pick a tool on the left rail to branch a new edit from Origin."),
                            )
                            .when(stale_count > 0, |c| {
                                c.child(
                                    Button::new("kobo-ms-commit-replay-btn")
                                        .primary()
                                        .large()
                                        .h(px(30.))
                                        .w_full()
                                        .icon(Icon::new(IconName::Play))
                                        .label(format!("Replay ({stale_count})"))
                                        .disabled(replay_busy)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.kobo_timeline_replay_downstream(cx);
                                        })),
                                )
                            });
                    } else {
                        let primary_label = if !is_historic {
                            if prompt_dirty {
                                "Commit & Replay Pass".to_string()
                            } else {
                                "Replay Pass".to_string()
                            }
                        } else if prompt_dirty {
                            "Commit & Replay → Tip".to_string()
                        } else if stale_count > 0 {
                            format!("Replay → Tip ({stale_count})")
                        } else {
                            "Replay → Tip".to_string()
                        };
                        card = card.child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Button::new("kobo-ms-commit-replay-btn")
                                            .primary()
                                            .large()
                                            .h(px(30.))
                                            .w_full()
                                            .icon(Icon::new(IconName::Play))
                                            .label(primary_label)
                                            .disabled(replay_busy)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.kobo_timeline_commit_and_replay(
                                                    &nid_replay, cx,
                                                );
                                            })),
                                    ),
                                )
                                .when(has_prompt, |row| {
                                    row.child(
                                        Button::new("kobo-ms-save-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Check))
                                            .tooltip("Commit edit without replaying yet (Ctrl+Enter)")
                                            .disabled(!prompt_dirty)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.kobo_timeline_apply_milestone_edit(
                                                    &nid_save, false, cx,
                                                );
                                            })),
                                    )
                                })
                                .when(replay_busy, |row| {
                                    row.child(
                                        Button::new("kobo-ms-stop-btn")
                                            .danger()
                                            .large()
                                            .h(px(30.))
                                            .px_2p5()
                                            .icon(Icon::new(IconName::Square))
                                            .label("Stop")
                                            .tooltip("Stop active Replay / ComfyUI render (Ctrl+.)")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.stop_generation(cx);
                                            })),
                                    )
                                }),
                        );
                    }

                    Some(card.into_any_element())
                })
        } else {
            None
        };

        let scope_trigger = self.render_picker_trigger(
            PickerKind::KoboGalleryScope,
            "kobo-gallery-scope-select",
            "Session Gallery",
            false,
            cx,
        );
        let confirm_empty = self.deck.confirm_empty_trash;
        let inspector_bounds_cell = self.kobo.inspector_bounds.clone();
        let upper_content_bounds_cell = self.kobo.upper_content_bounds.clone();
        let gallery_bounds_cell = self.kobo.gallery_bounds.clone();
        let dock_h: f32 = self.kobo.inspector_bounds.get().size.height.into();
        let gallery_h = self.kobo.gallery_height;
        let gallery_stacked = self.deck.gallery_stacked;

        // Exclusive upper dock: Historic Milestone Panel XOR New-Edit Action Panel!
        let upper_content = div()
            .w_full()
            .flex()
            .flex_col()
            .on_prepaint(move |b, _window, _cx| {
                upper_content_bounds_cell.set(b);
            })
            .child(milestone_card.unwrap_or_else(|| {
                if self.kobo.is_finish_tool() {
                    self.render_kobo_finish_inspector(cx)
                } else {
                    self.render_kobo_action_card(cx)
                }
            }))
            .when_some(queue_card, |col, qc| col.child(qc));

        let upper_max_h = if dock_h > 260.0 {
            (dock_h - 148.0).max(200.0)
        } else {
            420.0
        };
        let upper_pane = if gallery_h.is_some() {
            div()
                .relative()
                .flex_1()
                .min_h(px(120.))
                .w_full()
                .overflow_hidden()
                .child(
                    div()
                        .id("kobo-inspector-upper-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .overflow_x_hidden()
                        .pr_2()
                        .track_scroll(&self.kobo.inspector_upper_scroll)
                        .child(upper_content),
                )
                .child(Scrollbar::vertical(&self.kobo.inspector_upper_scroll))
                .into_any_element()
        } else {
            // Put `max_h(px(upper_max_h))` DIRECTLY on the scroll element (not `max_h_full()` on a
            // child of an auto-height parent!) so Taffy constrains scroll height cleanly and NEVER
            // crops bottom inspector controls or crushes the Gallery off-screen!
            div()
                .relative()
                .flex_shrink_0()
                .w_full()
                .overflow_hidden()
                .child(
                    div()
                        .id("kobo-inspector-upper-scroll")
                        .w_full()
                        .max_h(px(upper_max_h))
                        .overflow_y_scroll()
                        .overflow_x_hidden()
                        .pr_2()
                        .track_scroll(&self.kobo.inspector_upper_scroll)
                        .child(upper_content),
                )
                .child(Scrollbar::vertical(&self.kobo.inspector_upper_scroll))
                .into_any_element()
        };

        let gallery_resize_bar = div()
            .id("kobo-gallery-resize-bar")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .h(px(4.))
            .bg(theme.title_bar)
            .border_t_1()
            .border_b_1()
            .border_color(theme.border)
            .cursor_row_resize()
            .hover(|s| s.bg(theme.primary.opacity(0.28)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    if ev.click_count >= 2 {
                        this.kobo.gallery_height = None;
                        this.kobo.active_resize = None;
                        this.persist_config();
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    let measured: f32 = this.kobo.gallery_bounds.get().size.height.into();
                    let start_h = this
                        .kobo
                        .gallery_height
                        .unwrap_or(if measured > 40.0 { measured } else { 240.0 });
                    this.kobo.active_resize =
                        Some((KoboResizeKind::Gallery, ev.position, start_h));
                    cx.stop_propagation();
                    cx.notify();
                }),
            );

        let gallery_section = div()
            .id("kobo-gallery-section")
            .test_support()
            .w_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .when_some(gallery_h, |d, gh| d.flex_shrink_0().h(px(gh)))
            .when(gallery_h.is_none(), |d| d.flex_1().min_h(px(140.)))
            .on_prepaint(move |b, _window, _cx| {
                gallery_bounds_cell.set(b);
            })
            .child(
                div()
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(div().flex_1().min_w_0().child(scope_trigger))
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_0p5()
                            .when(!in_trash_scope && self.deck.scope != DeckScope::Starred, |row| {
                                row.child(Self::render_ghost_icon_control(
                                    "kobo-gallery-stack-btn",
                                    IconName::Layers,
                                    gallery_stacked,
                                    false,
                                    if gallery_stacked {
                                        "Stacked view (every branch tip) — click for Flat all steps"
                                    } else {
                                        "Flat view (all steps) — click to Stack edit chains"
                                    },
                                    cx.listener(|this, _, _, cx| {
                                        this.toggle_gallery_stacked_mode(cx);
                                    }),
                                    &theme,
                                ))
                            })
                            .when(!in_trash_scope, |row| {
                                row.child(Self::render_ghost_icon_control(
                                    "kobo-gallery-import-btn",
                                    IconName::Plus,
                                    false,
                                    false,
                                    "Import images into session Gallery",
                                    cx.listener(|this, _, window, cx| {
                                        this.prompt_import_images_to_gallery(window, cx);
                                    }),
                                    &theme,
                                ))
                            })
                            .when(in_trash_scope && gallery_count > 0 && !confirm_empty, |row| {
                                row.child(Self::render_ghost_icon_control(
                                    "kobo-empty-trash-btn",
                                    IconName::Flame,
                                    false,
                                    false,
                                    "Empty Session Trash (permanently delete all trashed images)",
                                    cx.listener(|this, _, _, cx| {
                                        this.deck.confirm_empty_trash = true;
                                        this.deck.confirm_delete_trash_path = None;
                                        this.status_text = SharedString::from(
                                            "Click Empty Trash again to permanently delete all trashed images",
                                        );
                                        cx.notify();
                                    }),
                                    &theme,
                                ))
                            })
                            .child(Self::render_ghost_icon_control(
                                "kobo-gallery-refresh-btn",
                                IconName::RefreshCw,
                                false,
                                false,
                                "Refresh Gallery",
                                cx.listener(|this, _, _, cx| {
                                    this.refresh_deck_items_async(cx);
                                }),
                                &theme,
                            )),
                    ),
            )
            .when(in_trash_scope && gallery_count > 0 && confirm_empty, |col| {
                col.child(
                    div()
                        .id("kobo-empty-trash-confirm-bar")
                        .test_support()
                        .flex_shrink_0()
                        .px_2p5()
                        .py_1p5()
                        .bg(theme.danger.opacity(0.12))
                        .border_b_1()
                        .border_color(theme.danger.opacity(0.4))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_base()
                                .font_semibold()
                                .text_color(theme.danger)
                                .truncate()
                                .child(format!("Empty Trash ({gallery_count})?")),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("kobo-empty-trash-confirm-btn")
                                        .danger()
                                        .h(px(24.))
                                        .px_2()
                                        .icon(Icon::new(IconName::Flame))
                                        .label("Empty")
                                        .tooltip("Permanently delete all trashed renders in this session")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.empty_deck_trash_confirmed(cx);
                                        })),
                                )
                                .child(
                                    Button::new("kobo-empty-trash-cancel-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::X))
                                        .tooltip("Cancel")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.deck.confirm_empty_trash = false;
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .id("kobo-gallery-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.kobo.gallery_scroll)
                            .pr_2()
                            .child(grid),
                    )
                    .child(Scrollbar::vertical(&self.kobo.gallery_scroll)),
            );

        div()
            .id("kobo-inspector-dock")
            .test_support()
            .flex_shrink_0()
            .w(px(self.kobo.inspector_width))
            .h_full()
            .bg(theme.title_bar)
            .flex()
            .flex_col()
            .on_prepaint(move |b, _window, _cx| {
                inspector_bounds_cell.set(b);
            })
            .child(upper_pane)
            .child(gallery_resize_bar)
            .child(gallery_section)
            .into_any_element()
    }
}
