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
                } else if this.kobo.mask_painting {
                    this.kobo_mask_pointer_move(ev.position, cx);
                    cx.stop_propagation();
                } else if this.kobo.outpaint_drag.is_some() {
                    this.kobo_outpaint_pointer_move(ev.position, ev.modifiers, cx);
                    cx.stop_propagation();
                } else if this.kobo.cutout_drag.is_some() {
                    this.kobo_cutout_pointer_move(ev.position, cx);
                    cx.stop_propagation();
                } else if this.kobo.crop_drag.is_some() {
                    this.kobo_crop_pointer_move(ev.position, cx);
                    cx.stop_propagation();
                } else if this.kobo.drag.is_some() {
                    this.kobo_drag_move(ev, cx);
                    cx.stop_propagation();
                } else if this.kobo.is_mask_tool() && !this.kobo.showing_before {
                    this.kobo_mask_pointer_move(ev.position, cx);
                } else if this.kobo.tool == KoboTool::Outpaint && !this.kobo.showing_before {
                    this.kobo_outpaint_hover_move(ev.position, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.kobo_mask_pointer_up(cx);
                    this.kobo_outpaint_pointer_up(cx);
                    this.kobo_cutout_pointer_up(cx);
                    this.kobo_crop_pointer_up(cx);
                    this.kobo_end_drag(cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.kobo_mask_pointer_up(cx);
                    this.kobo_outpaint_pointer_up(cx);
                    this.kobo_cutout_pointer_up(cx);
                    this.kobo_crop_pointer_up(cx);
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
                            .w(px(6.))
                            .bg(theme.title_bar)
                            .border_r_1()
                            .border_color(theme.border)
                            .cursor_col_resize()
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                    if ev.click_count >= 2 {
                                        this.kobo.rail_width =
                                            if this.kobo.rail_width >= 82.0 { 52.0 } else { 96.0 };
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
                            )
                            .child(
                                div()
                                    .w(px(2.))
                                    .h(px(28.))
                                    .rounded_full()
                                    .bg(theme.border),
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
                                .w(px(6.))
                                .bg(theme.title_bar)
                                .border_l_1()
                                .border_color(theme.border)
                                .cursor_col_resize()
                                .flex()
                                .items_center()
                                .justify_center()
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
                                )
                                .child(
                                    div()
                                        .w(px(2.))
                                        .h(px(28.))
                                        .rounded_full()
                                        .bg(theme.border),
                                ),
                        )
                        .child(self.render_kobo_inspector_dock(cx))
                    }),
            )
    }

    /// Left vertical symbol-only Tool Rail (resizable `52px` 1-column ↔ `82..104px` 2-column grid
    /// like Adobe Photoshop, with `36×36` desktop tool buttons and `20px` icons).
    #[inline(never)]
    fn render_kobo_tool_rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let active_tool = self.kobo.tool;
        let rail_w = self.kobo.rail_width;
        let two_col = rail_w >= 82.0;
        let tool_btn = |id: &'static str,
                        tool: KoboTool,
                        icon: Icon,
                        tip: &'static str,
                        cx: &mut Context<Self>| {
            let b = Button::new(id)
                .w(px(36.))
                .h(px(36.))
                .p_0()
                .child(icon.size(px(20.)))
                .tooltip(tip)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_kobo_tool(tool, window, cx);
                }));
            if active_tool == tool {
                b.primary()
            } else {
                b.outline()
            }
        };

        let tools_group_a = div()
            .w_full()
            .flex()
            .when(two_col, |d| d.flex_row().flex_wrap().justify_start().gap_1p5())
            .when(!two_col, |d| d.flex_col().items_center().gap_2())
            .child(tool_btn(
                "kobo-rail-pan",
                KoboTool::Pan,
                Icon::new(IconName::Hand),
                "Hand / Pan & Inspect",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-mask",
                KoboTool::Mask,
                Icon::new(IconName::Brush),
                "Inpaint — Generative Fill & Replace\nUse Add/Remove mask in the options bar (or Alt+drag)",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-erase",
                KoboTool::Erase,
                Icon::new(IconName::Eraser),
                "Erase Object — Generative Removal\nPaint over the full object & cast shadow (0-prompt)",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-outpaint",
                KoboTool::Outpaint,
                Icon::new(IconName::Expand),
                "Outpaint / Expand Canvas\nDrag any edge or corner outward (Alt = symmetric)",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-crop",
                KoboTool::Crop,
                Icon::new(IconName::Frame),
                "Local Crop — 0 VRAM\nSaves non-destructive new PNG",
                cx,
            ));

        let tools_group_b = div()
            .w_full()
            .flex()
            .when(two_col, |d| d.flex_row().flex_wrap().justify_start().gap_1p5())
            .when(!two_col, |d| d.flex_col().items_center().gap_2())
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
                "Transparent PNG Cutout (BiRefNet)\nDrag a box around subject or click Full Frame",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-upscale",
                KoboTool::Upscale,
                Icon::new(IconName::Scaling),
                "Super-Resolution Upscale",
                cx,
            ))
            .child(tool_btn(
                "kobo-rail-vision",
                KoboTool::Vision,
                Icon::new(IconName::Eye),
                "Ask Vision / Describe / Critique / Reverse-Prompt",
                cx,
            ));

        div()
            .id("kobo-tool-rail")
            .test_support()
            .flex_shrink_0()
            .w(px(rail_w))
            .h_full()
            .py_2()
            .px(px(if two_col { 8. } else { 4. }))
            .bg(theme.title_bar)
            .flex()
            .flex_col()
            .when(two_col, |d| d.items_start())
            .when(!two_col, |d| d.items_center())
            .justify_between()
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .when(two_col, |d| d.items_start())
                    .when(!two_col, |d| d.items_center())
                    .gap_2()
                    .child(tools_group_a)
                    .child(
                        div()
                            .w(px(if two_col { 78. } else { 28. }))
                            .h(px(1.))
                            .bg(theme.border)
                            .my_0p5(),
                    )
                    .child(tools_group_b),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .when(two_col, |d| d.items_start())
                    .when(!two_col, |d| d.items_center())
                    .gap_2()
                    .child(
                        Button::new("kobo-rail-exit")
                            .outline()
                            .w(px(36.))
                            .h(px(36.))
                            .p_0()
                            .child(Icon::new(IconName::ArrowLeft).size(px(20.)))
                            .tooltip("Return to Chat Workspace (Ctrl+Alt+K)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.exit_kobo_mode(window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    /// Slim contextual Tool Options Bar (`36px` tall — dropdowns + symbol buttons ONLY).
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
        let mask_invert = self.kobo.mask_invert;
        let (nw, nh) = self.kobo.natural_size.unwrap_or((0, 0));

        // Left side: contextual options for the active tool (compact dropdowns + symbol buttons)
        let mut left = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_1p5();

        match tool {
            KoboTool::Mask | KoboTool::Erase => {
                let is_erase_tool = tool == KoboTool::Erase;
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
                left = left
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child(if is_erase_tool {
                                "Erase Object"
                            } else {
                                "Inpaint"
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_0p5()
                            .child({
                                let b = Button::new("kobo-mask-mode-paint")
                                    .xsmall()
                                    .icon(Icon::new(IconName::Plus))
                                    .tooltip("Add to mask")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.kobo_mask_set_brush_mode(MaskBrushMode::Paint, cx);
                                    }));
                                if brush_mode == MaskBrushMode::Paint {
                                    b.primary()
                                } else {
                                    b.outline()
                                }
                            })
                            .child({
                                let b = Button::new("kobo-mask-mode-erase")
                                    .xsmall()
                                    .icon(Icon::new(IconName::Minus))
                                    .tooltip("Remove from mask (or hold Alt + drag)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.kobo_mask_set_brush_mode(MaskBrushMode::Erase, cx);
                                    }));
                                if brush_mode == MaskBrushMode::Erase {
                                    b.primary()
                                } else {
                                    b.outline()
                                }
                            }),
                    )
                    .child(div().w(px(84.)).flex_shrink_0().child(brush_trigger))
                    .when(!is_erase_tool, |el| {
                        el.child({
                            let b = Button::new("kobo-mask-invert-btn")
                                .xsmall()
                                .icon(Icon::new(IconName::Layers))
                                .tooltip(if mask_invert {
                                    "Invert Mask ON — keeping painted area, editing outside"
                                } else {
                                    "Invert Mask — keep painted area and regenerate outside"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.kobo_mask_toggle_invert(cx);
                                }));
                            if mask_invert { b.primary() } else { b.outline() }
                        })
                    })
                    .child(
                        Button::new("kobo-mask-clear-btn")
                            .outline()
                            .large()
                            .h(px(26.))
                            .px_2()
                            .icon(Icon::new(IconName::BrushCleaning))
                            .label("Clear")
                            .tooltip("Clear mask (Shift+Backspace)")
                            .disabled(!has_any_mask)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.kobo_mask_clear(cx);
                            })),
                    );
            }
            KoboTool::Cutout => {
                let is_full_frame = self.kobo.cutout_output_mode == CutoutOutputMode::FullFrame;
                left = left
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child("Cutout"),
                    )
                    .child({
                        let b = Button::new("kobo-cutout-mode-btn")
                            .xsmall()
                            .icon(Icon::new(if is_full_frame {
                                IconName::Maximize
                            } else {
                                IconName::Frame
                            }))
                            .tooltip(if is_full_frame {
                                "Output: Full-Frame RGBA Canvas (click to switch to Trimmed Subject PNG)"
                            } else {
                                "Output: Trimmed Subject PNG (click to switch to Full-Frame RGBA Canvas)"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.kobo.cutout_output_mode =
                                    match this.kobo.cutout_output_mode {
                                        CutoutOutputMode::Trimmed => CutoutOutputMode::FullFrame,
                                        CutoutOutputMode::FullFrame => CutoutOutputMode::Trimmed,
                                    };
                                cx.notify();
                            }));
                        if is_full_frame { b.primary() } else { b.outline() }
                    })
                    .child(
                        Button::new("kobo-cutout-full-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::Scissors))
                            .tooltip("1-click Full Frame BiRefNet Cutout")
                            .disabled(!has_img || self.comfy.busy)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.kobo_run_active_tool(window, cx);
                            })),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .child(if is_full_frame {
                                "Drag box around subject to auto-cutout · Full-Frame RGBA"
                            } else {
                                "Drag box around subject to auto-cutout · Trimmed RGBA"
                            }),
                    );
            }
            KoboTool::Outpaint => {
                let ar_trigger = self.render_picker_trigger(
                    PickerKind::KoboOutpaintAspect,
                    "kobo-outpaint-aspect-select",
                    "Free",
                    false,
                    cx,
                );
                let (tw, th) = self.kobo.outpaint_pad.total_size(nw, nh);
                let dim_text = if nw > 0 && nh > 0 {
                    if self.kobo.outpaint_pad.is_empty() {
                        format!("{nw}×{nh} · Drag any edge or corner outward (Alt = symmetric)")
                    } else {
                        format!("{nw}×{nh} → {tw}×{th}  (Alt = symmetric)")
                    }
                } else {
                    "Drag any edge or corner outward".to_string()
                };
                left = left
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child("Outpaint"),
                    )
                    .child(div().w(px(100.)).flex_shrink_0().child(ar_trigger))
                    .child(
                        Button::new("kobo-outpaint-reset-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::RotateCcw))
                            .tooltip("Reset canvas expansion")
                            .disabled(self.kobo.outpaint_pad.is_empty())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.kobo_outpaint_reset(cx);
                            })),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .child(dim_text),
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
                    "Apply…",
                    false,
                    cx,
                );
                let dim_text = self
                    .kobo_crop_dimensions_px()
                    .map(|(w, h)| format!("{w}×{h} px"))
                    .unwrap_or_default();
                left = left
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child("Crop"),
                    )
                    .child(div().w(px(100.)).flex_shrink_0().child(ar_trigger))
                    .child(
                        Button::new("kobo-crop-flip-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::RefreshCw))
                            .tooltip("Flip crop orientation (landscape ↔ portrait)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.kobo_crop_flip_aspect(cx);
                            })),
                    )
                    .child(div().w(px(120.)).flex_shrink_0().child(apply_trigger))
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(dim_text),
                    );
            }
            _ => {
                let tool_name = match tool {
                    KoboTool::Pan => "Inspect",
                    KoboTool::Edit => "Image Edit",
                    KoboTool::Pose => "Subject Pose",
                    KoboTool::Cutout => "Cutout (RGBA)",
                    KoboTool::Upscale => "Upscale",
                    KoboTool::Vision => "Vision",
                    _ => "Kōbō",
                };
                let info = if has_img && nw > 0 && nh > 0 {
                    format!("{} · {nw}×{nh}", self.kobo.filename)
                } else if has_img {
                    self.kobo.filename.clone()
                } else {
                    "No image selected".to_string()
                };
                left = left
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child(tool_name),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .child(info),
                    );
            }
        }

        // Right side: always-visible 2-tier Undo/Redo + calm view toggles (Before/After + Checkerboard)
        let mut right = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Button::new("kobo-undo-btn")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::RotateCcw))
                    .tooltip("Undo (Ctrl+Z) — undoes brush stroke or steps Milestone Timeline back")
                    .disabled(!can_undo)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.kobo_undo(window, cx);
                    })),
            )
            .child(
                Button::new("kobo-redo-btn")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::RefreshCw))
                    .tooltip("Redo (Ctrl+Shift+Z) — redoes brush stroke or steps Milestone Timeline forward")
                    .disabled(!can_redo)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.kobo_redo(window, cx);
                    })),
            )
            .child(div().w(px(1.)).h(px(16.)).bg(theme.border).mx_0p5());

        if has_before {
            let ba = Button::new("kobo-before-after-btn")
                .xsmall()
                .icon(Icon::new(IconName::Columns2))
                .tooltip(if showing_before {
                    "Showing Before — click to view After"
                } else {
                    "Compare Before / After"
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.kobo.showing_before = !this.kobo.showing_before;
                    cx.notify();
                }));
            right = right.child(if showing_before { ba.primary() } else { ba.outline() });
        }

        let chk = Button::new("kobo-checkerboard-btn")
            .xsmall()
            .icon(Icon::new(IconName::Grid2x2Plus))
            .tooltip(if show_checker {
                "Hide transparency checkerboard"
            } else {
                "Show transparency checkerboard"
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.kobo.checkerboard_override = Some(!show_checker);
                cx.notify();
            }));
        right = right
            .child(if show_checker { chk.primary() } else { chk.outline() })
            .child(div().w(px(1.)).h(px(16.)).bg(theme.border).mx_0p5())
            .child(div().w(px(164.)).child(self.render_picker_trigger(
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
            .min_h(px(36.))
            .px_3()
            .py_1()
            .bg(theme.secondary.opacity(0.45))
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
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
            tip_lines.push("Left-click to switch branch · Right-click for menu".to_string());
        } else {
            tip_lines.push("Right-click for milestone menu".to_string());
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
                MilestoneOp::Crop { .. } => Icon::new(IconName::Frame),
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
                                "Replay {stale_count} stale downstream milestone(s) in ComfyUI"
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
            .min_h(px(30.))
            .px_3()
            .py_1()
            .bg(theme.title_bar)
            .border_t_1()
            .border_color(theme.border)
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex_shrink_0()
                    .max_w(px(260.))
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
                    .child(
                        Button::new("kobo-zoom-out-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::ZoomOut))
                            .tooltip("Zoom Out (Ctrl+-)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.kobo_zoom_at(1.0 / 1.25, None, cx);
                            })),
                    )
                    .child(
                        div()
                            .id("kobo-zoom-label")
                            .test_support()
                            .min_w(px(44.))
                            .text_center()
                            .text_base()
                            .text_color(theme.foreground)
                            .child(zoom_label),
                    )
                    .child(
                        Button::new("kobo-zoom-in-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::ZoomIn))
                            .tooltip("Zoom In (Ctrl+=)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.kobo_zoom_at(1.25, None, cx);
                            })),
                    )
                    .child(
                        Button::new("kobo-zoom-fit-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::Frame))
                            .tooltip("Fit to Canvas (Ctrl+0)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.kobo_reset_fit(cx);
                            })),
                    ),
            )
            .into_any_element()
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
                        .child("Render an image in Chat, pick one from the Gallery, or import PNG/JPG files."),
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
        let dragging = self.kobo.drag.is_some();
        let zoom = self.kobo.zoom;

        let mask_preview_cache = if self.kobo.is_mask_tool() && !showing_before {
            self.kobo.mask_preview_cache.clone()
        } else {
            (0, 0, Vec::new())
        };
        let brush_radius_px = self.kobo.brush_radius_px;
        let mask_sub_mode = self.kobo_effective_mask_subtract_mode();
        let brush_cursor = if self.overlays.active_picker.is_some()
            || self.overlays.image_context_menu.is_some()
        {
            None
        } else {
            self.kobo.brush_cursor_img_pos
        };
        let outpaint_pad = self.kobo.outpaint_pad;
        let outpaint_active_handle = self
            .kobo
            .outpaint_drag
            .map(|d| d.handle)
            .or(self.kobo.outpaint_hover_handle);
        let cutout_drag = self.kobo.cutout_drag;
        let crop_rect = self.kobo.crop_rect;
        let primary = theme.primary;

        let stage_img = if has_measured_stage {
            img(display_path)
                .absolute()
                .left(px(img_left))
                .top(px(img_top))
                .w(px(disp_w))
                .h(px(disp_h))
                .object_fit(gpui_kit::gpui::ObjectFit::Contain)
                .into_any_element()
        } else {
            img(display_path)
                .size_full()
                .object_fit(gpui_kit::gpui::ObjectFit::Contain)
                .into_any_element()
        };

        let checkerboard_layer = show_checker.then(|| {
            let light_sq = gpui_kit::hsla(0.0, 0.0, 0.80, 0.22);
            let dark_sq = gpui_kit::hsla(0.0, 0.0, 0.35, 0.22);
            let use_img_rect = has_measured_stage;
            gpui_kit::canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    let ox: f32 = b.origin.x.into();
                    let oy: f32 = b.origin.y.into();
                    let bw: f32 = b.size.width.into();
                    let bh: f32 = b.size.height.into();
                    let (rx, ry, rw, rh) = if use_img_rect {
                        (ox + img_left, oy + img_top, disp_w, disp_h)
                    } else {
                        (ox, oy, bw, bh)
                    };
                    let tile = 14.0_f32;
                    let cols = ((rw / tile).ceil() as usize).min(240);
                    let rows = ((rh / tile).ceil() as usize).min(240);
                    for r in 0..rows {
                        let y = ry + r as f32 * tile;
                        let h = tile.min((ry + rh) - y);
                        if h <= 0.0 {
                            break;
                        }
                        for c in 0..cols {
                            let x = rx + c as f32 * tile;
                            let w = tile.min((rx + rw) - x);
                            if w <= 0.0 {
                                break;
                            }
                            let col = if (r + c) % 2 == 0 { light_sq } else { dark_sq };
                            window.paint_quad(gpui_kit::fill(
                                Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
                                col,
                            ));
                        }
                    }
                },
            )
            .absolute()
            .inset_0()
            .into_any_element()
        });

        let needs_overlay = !showing_before
            && has_measured_stage
            && matches!(
                tool,
                KoboTool::Mask
                    | KoboTool::Erase
                    | KoboTool::Outpaint
                    | KoboTool::Crop
                    | KoboTool::Cutout
            );
        let canvas_overlay = needs_overlay.then(|| {
            let (nw, nh) = natural_size.unwrap_or((1024, 1024));
            let nw_f = nw.max(1) as f32;
            let nh_f = nh.max(1) as f32;
            let paint_col = gpui_kit::hsla(0.0, 0.84, 0.56, 0.46);
            let scrim_col = gpui_kit::black().opacity(0.58);
            let guide_col = gpui_kit::white().opacity(0.38);
            let handle_fill = gpui_kit::white();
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
                        KoboTool::Mask | KoboTool::Erase => {
                            let (gw, gh, ref rects) = mask_preview_cache;
                            if gw > 0 && gh > 0 && !rects.is_empty() {
                                let gx = disp_w / (gw as f32);
                                let gy = disp_h / (gh as f32);
                                for &(rx0, ry0, rx1, ry1) in rects {
                                    let x0 = (ix + rx0 as f32 * gx).round();
                                    let y0 = (iy + ry0 as f32 * gy).round();
                                    let x1 = (ix + rx1 as f32 * gx).round();
                                    let y1 = (iy + ry1 as f32 * gy).round();
                                    let rw = (x1 - x0).max(1.0);
                                    let rh = (y1 - y0).max(1.0);
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(point(px(x0), px(y0)), size(px(rw), px(rh))),
                                        paint_col,
                                    ));
                                }
                            }
                            if let Some((bx, by)) = brush_cursor {
                                // High-contrast grayscale double ring (dark outer halo + crisp white inner ring)
                                // so the cursor stays razor-sharp over pure white, pure black, mid-gray, and red mask!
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
                                if mask_sub_mode {
                                    // Crisp horizontal minus bar at brush center when subtracting (or holding Alt)
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(
                                            point(px(cx0 - 6.0), px(cy0 - 2.0)),
                                            size(px(12.0), px(4.0)),
                                        ),
                                        dark_halo,
                                    ));
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(
                                            point(px(cx0 - 5.0), px(cy0 - 1.0)),
                                            size(px(10.0), px(2.0)),
                                        ),
                                        light_ring,
                                    ));
                                }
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
                            if !outpaint_pad.is_empty() {
                                let zone_col = primary.opacity(0.16);
                                if pt > 0.5 {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(point(px(ex), px(ey)), size(px(ew), px(pt))),
                                        zone_col,
                                    ));
                                }
                                if pb_p > 0.5 {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(
                                            point(px(ex), px(iy + disp_h)),
                                            size(px(ew), px(pb_p)),
                                        ),
                                        zone_col,
                                    ));
                                }
                                if pl > 0.5 {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(point(px(ex), px(iy)), size(px(pl), px(disp_h))),
                                        zone_col,
                                    ));
                                }
                                if pr > 0.5 {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(
                                            point(px(ix + disp_w), px(iy)),
                                            size(px(pr), px(disp_h)),
                                        ),
                                        zone_col,
                                    ));
                                }
                                // Subtle original-image boundary outline so expanded wings read clearly
                                window.paint_quad(gpui_kit::outline(
                                    Bounds::new(point(px(ix), px(iy)), size(px(disp_w), px(disp_h))),
                                    guide_col,
                                    gpui_kit::BorderStyle::Dashed,
                                ));
                            }
                            // Crisp outer inverted-crop expansion frame
                            window.paint_quad(gpui_kit::outline(
                                Bounds::new(point(px(ex), px(ey)), size(px(ew), px(eh))),
                                primary,
                                gpui_kit::BorderStyle::Solid,
                            ));
                            // 4 corner anchor handles (NW, NE, SW, SE) + 4 midpoint edge bars (W, E, N, S)
                            let corner_sz = 10.0_f32;
                            let corner_handles = [
                                (OutpaintDragHandle::NW, ex, ey),
                                (OutpaintDragHandle::NE, ex + ew, ey),
                                (OutpaintDragHandle::SW, ex, ey + eh),
                                (OutpaintDragHandle::SE, ex + ew, ey + eh),
                            ];
                            for (h, hx, hy) in corner_handles {
                                let hot = outpaint_active_handle == Some(h);
                                let sz = if hot { corner_sz + 2.0 } else { corner_sz };
                                let fill_c = if hot { primary } else { handle_fill };
                                let border_c = if hot { handle_fill } else { primary };
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(hx - sz * 0.5), px(hy - sz * 0.5)),
                                        size(px(sz), px(sz)),
                                    ),
                                    fill_c,
                                ));
                                window.paint_quad(gpui_kit::outline(
                                    Bounds::new(
                                        point(px(hx - sz * 0.5), px(hy - sz * 0.5)),
                                        size(px(sz), px(sz)),
                                    ),
                                    border_c,
                                    gpui_kit::BorderStyle::Solid,
                                ));
                            }
                            let edge_handles = [
                                (OutpaintDragHandle::W, ex, ey + eh * 0.5, 7.0_f32, 30.0_f32),
                                (OutpaintDragHandle::E, ex + ew, ey + eh * 0.5, 7.0, 30.0),
                                (OutpaintDragHandle::N, ex + ew * 0.5, ey, 30.0, 7.0),
                                (OutpaintDragHandle::S, ex + ew * 0.5, ey + eh, 30.0, 7.0),
                            ];
                            for (h, hx, hy, hw, hh) in edge_handles {
                                let hot = outpaint_active_handle == Some(h);
                                let fill_c = if hot { primary } else { handle_fill };
                                let border_c = if hot { handle_fill } else { primary };
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(hx - hw * 0.5), px(hy - hh * 0.5)),
                                        size(px(hw), px(hh)),
                                    ),
                                    fill_c,
                                ));
                                window.paint_quad(gpui_kit::outline(
                                    Bounds::new(
                                        point(px(hx - hw * 0.5), px(hy - hh * 0.5)),
                                        size(px(hw), px(hh)),
                                    ),
                                    border_c,
                                    gpui_kit::BorderStyle::Solid,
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
                            if cy0 > iy {
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(point(px(ix), px(iy)), size(px(disp_w), px(cy0 - iy))),
                                    scrim_col,
                                ));
                            }
                            if cy1 < iy + disp_h {
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(ix), px(cy1)),
                                        size(px(disp_w), px((iy + disp_h) - cy1)),
                                    ),
                                    scrim_col,
                                ));
                            }
                            if cx0 > ix {
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(point(px(ix), px(cy0)), size(px(cx0 - ix), px(ch))),
                                    scrim_col,
                                ));
                            }
                            if cx1 < ix + disp_w {
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(cx1), px(cy0)),
                                        size(px((ix + disp_w) - cx1), px(ch)),
                                    ),
                                    scrim_col,
                                ));
                            }
                            for k in 1..=2 {
                                let t = k as f32 / 3.0;
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(point(px(cx0 + cw * t), px(cy0)), size(px(1.0), px(ch))),
                                    guide_col,
                                ));
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(point(px(cx0), px(cy0 + ch * t)), size(px(cw), px(1.0))),
                                    guide_col,
                                ));
                            }
                            window.paint_quad(gpui_kit::outline(
                                Bounds::new(point(px(cx0), px(cy0)), size(px(cw), px(ch))),
                                primary,
                                gpui_kit::BorderStyle::Solid,
                            ));
                            let hs = 8.0_f32;
                            let handles = [
                                (cx0, cy0),
                                (cx1, cy0),
                                (cx0, cy1),
                                (cx1, cy1),
                                ((cx0 + cx1) * 0.5, cy0),
                                ((cx0 + cx1) * 0.5, cy1),
                                (cx0, (cy0 + cy1) * 0.5),
                                (cx1, (cy0 + cy1) * 0.5),
                            ];
                            for (hx, hy) in handles {
                                window.paint_quad(gpui_kit::fill(
                                    Bounds::new(
                                        point(px(hx - hs * 0.5), px(hy - hs * 0.5)),
                                        size(px(hs), px(hs)),
                                    ),
                                    handle_fill,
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
                    if this.kobo.outpaint_drag.is_none()
                        && this.kobo.outpaint_hover_handle.is_some()
                    {
                        this.kobo.outpaint_hover_handle = None;
                        changed = true;
                    }
                    if changed {
                        cx.notify();
                    }
                }
            }))
            .map(|d| {
                if dragging {
                    d.cursor_grabbing()
                } else if tool == KoboTool::Outpaint {
                    match outpaint_active_handle {
                        Some(OutpaintDragHandle::E | OutpaintDragHandle::W) => d.cursor_col_resize(),
                        Some(OutpaintDragHandle::N | OutpaintDragHandle::S) => d.cursor_row_resize(),
                        Some(OutpaintDragHandle::NW | OutpaintDragHandle::SE) => {
                            d.cursor_nwse_resize()
                        }
                        Some(OutpaintDragHandle::NE | OutpaintDragHandle::SW) => {
                            d.cursor_nesw_resize()
                        }
                        None => {
                            if zoom > 1.001 {
                                d.cursor_grab()
                            } else {
                                d.cursor_default()
                            }
                        }
                    }
                } else if matches!(
                    tool,
                    KoboTool::Mask | KoboTool::Erase | KoboTool::Crop | KoboTool::Cutout
                ) {
                    d.cursor_crosshair()
                } else if zoom > 1.001 {
                    d.cursor_grab()
                } else {
                    d.cursor_pointer()
                }
            })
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
                        match this.kobo.tool {
                            KoboTool::Mask | KoboTool::Erase => {
                                this.kobo_mask_pointer_down(ev.position, ev.modifiers.alt, cx);
                                cx.stop_propagation();
                                return;
                            }
                            KoboTool::Outpaint => {
                                this.kobo_outpaint_pointer_down(ev.position, cx);
                                cx.stop_propagation();
                                return;
                            }
                            KoboTool::Crop => {
                                this.kobo_crop_pointer_down(ev.position, cx);
                                cx.stop_propagation();
                                return;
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
            .when_some(canvas_overlay, |d, ov| d.child(ov))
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

    /// Right Collapsible Inspector & Prompt Dock (`320px` wide — Tool Prompt + Live Queue + Session Gallery).
    #[inline(never)]
    fn render_kobo_inspector_dock(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tool = self.kobo.tool;
        let has_img = self.kobo.path.is_some();
        let active_path = self.kobo.path.clone();
        let busy = self.comfy.busy;
        let queue_len = self.comfy.queue.len();

        let (section_title, run_label, run_icon) = match tool {
            KoboTool::Mask => ("Inpaint Mask", "Inpaint", Icon::new(IconName::Brush)),
            KoboTool::Erase => ("Erase Object", "Erase Object", Icon::new(IconName::Eraser)),
            KoboTool::Outpaint => ("Outpaint Canvas", "Outpaint", Icon::new(IconName::Expand)),
            KoboTool::Crop => ("Local Crop (0 VRAM)", "Save Crop", Icon::new(IconName::Frame)),
            KoboTool::Edit => ("Image Edit (1–4 refs)", "Edit Image", Icon::new(IconName::Pencil)),
            KoboTool::Pose => ("Subject Pose (1–4 refs)", "Pose Subject", pose_icon()),
            KoboTool::Cutout => ("Transparent Cutout", "Run Cutout", Icon::new(IconName::Scissors)),
            KoboTool::Upscale => ("Super-Resolution", "Run Upscale", Icon::new(IconName::Scaling)),
            KoboTool::Vision => ("Vision Analysis", "Ask Vision", Icon::new(IconName::Eye)),
            KoboTool::Pan => ("Image Details", "", Icon::new(IconName::Info)),
        };

        let mut action_card = div()
            .id("kobo-inspector-action-card")
            .test_support()
            .flex_shrink_0()
            .p_2p5()
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .gap_2()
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
                    .when(tool == KoboTool::Erase && self.kobo_has_both_erase_engines(), |row| {
                        let fast = self.kobo.erase_fast_spot_heal;
                        let btn = Button::new("kobo-erase-fast-lama-btn")
                            .xsmall()
                            .icon(Icon::new(IconName::Gauge))
                            .tooltip(if fast {
                                "Fast Spot-Heal ON (lama-remove · ~1s, tiny blemishes/wires only)\nClick to return to Generative Removal (sdxl-fooocus-remove)"
                            } else {
                                "Fast Spot-Heal OFF (using sdxl-fooocus-remove Generative Removal)\nClick to toggle ~1s LaMa Spot-Heal for tiny blemishes/wires"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.kobo.erase_fast_spot_heal = !this.kobo.erase_fast_spot_heal;
                                cx.notify();
                            }));
                        row.child(if fast { btn.primary() } else { btn.outline() })
                    })
                    .when(self.kobo.tool_uses_prompt(), |row| {
                        let can_enhance = has_img && tool != KoboTool::Vision;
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

        // 0-prompt guidance card for Erase Object (default: sdxl-fooocus-remove; optional 1s LaMa spot-heal)
        if tool == KoboTool::Erase {
            let erase_wf_label = self
                .kobo_effective_erase_workflow_stem()
                .unwrap_or_else(|| "sdxl-fooocus-remove".to_string());
            let is_fast = self.kobo.erase_fast_spot_heal
                && erase_wf_label.to_ascii_lowercase().contains("lama");
            let note_text = if is_fast {
                format!(
                    "Fast Spot-Heal ({erase_wf_label} · ~1s) — best for tiny marks or wires. Turn off Gauge above for full Generative Removal."
                )
            } else {
                format!(
                    "Paint over the full object including its cast shadow ({erase_wf_label} · 0-prompt). Use +/− or Alt+drag to refine the mask."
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
                .or_else(|| self.active_comfy_inpaint_workflow_stem())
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
                                    .tooltip("Switch top-bar Inpaint workflow for seamless Outpaint")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_inpaint_comfy_workflow(&fallback_stem, cx);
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
                let llm_busy = self.llm.busy;
                let active_path_str = active_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string());
                let matched_vision_reply: Option<(String, bool)> = if llm_busy {
                    let live = if !self.llm.streaming_content.trim().is_empty() {
                        self.llm.streaming_content.clone()
                    } else if !self.llm.streaming_thinking.trim().is_empty() {
                        format!(
                            "Thinking… ({})",
                            if self.llm.selected_model.is_empty() {
                                "Vision LLM"
                            } else {
                                self.llm.selected_model.as_str()
                            }
                        )
                    } else {
                        format!(
                            "Analyzing image with {}…",
                            if self.llm.selected_model.is_empty() {
                                "Vision LLM"
                            } else {
                                self.llm.selected_model.as_str()
                            }
                        )
                    };
                    Some((live, false))
                } else {
                    // Find latest assistant/error reply paired with a user turn that inspected this image
                    active_path_str.as_deref().and_then(|target_p| {
                        (1..self.turns.len()).rev().find_map(|i| {
                            let reply = &self.turns[i];
                            let prev = &self.turns[i - 1];
                            if matches!(reply.role.as_str(), "assistant" | "error")
                                && prev.role == "user"
                                && prev.images.iter().any(|ip| ip == target_p)
                            {
                                Some((reply.content.clone(), reply.role == "error"))
                            } else {
                                None
                            }
                        })
                    })
                };

                action_card = action_card
                    .child(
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
                                        .label(run_label)
                                        .disabled(!has_img || llm_busy)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.kobo_run_active_tool(window, cx);
                                        })),
                                ),
                            )
                            .when(llm_busy, |row| {
                                row.child(
                                    Button::new("kobo-vision-stop-btn")
                                        .danger()
                                        .large()
                                        .h(px(30.))
                                        .px_2p5()
                                        .icon(Icon::new(IconName::Square))
                                        .label("Stop")
                                        .tooltip("Stop active Vision LLM response (Ctrl+.)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.stop_generation(cx);
                                        })),
                                )
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div().flex_1().min_w_0().child(
                                    Button::new("kobo-vision-describe-btn")
                                        .outline()
                                        .large()
                                        .h(px(26.))
                                        .w_full()
                                        .px_2()
                                        .label("Describe")
                                        .disabled(!has_img || llm_busy)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.kobo_run_vision_preset("/describe", window, cx);
                                        })),
                                ),
                            )
                            .child(
                                div().flex_1().min_w_0().child(
                                    Button::new("kobo-vision-critique-btn")
                                        .outline()
                                        .large()
                                        .h(px(26.))
                                        .w_full()
                                        .px_2()
                                        .label("Critique")
                                        .disabled(!has_img || llm_busy)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.kobo_run_vision_preset("/critique", window, cx);
                                        })),
                                ),
                            )
                            .child(
                                div().flex_1().min_w_0().child(
                                    Button::new("kobo-vision-reverse-btn")
                                        .outline()
                                        .large()
                                        .h(px(26.))
                                        .w_full()
                                        .px_2()
                                        .label("Reverse")
                                        .disabled(!has_img || llm_busy)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.kobo_run_vision_preset("/reverse-prompt", window, cx);
                                        })),
                                ),
                            ),
                    )
                    .when_some(matched_vision_reply, |card, (reply_text, is_err)| {
                        let copy_txt = reply_text.clone();
                        let display_txt = strip_markdown_to_plain_text(&reply_text);
                        card.child(
                            div()
                                .id("kobo-vision-reply-card")
                                .test_support()
                                .w_full()
                                .p_2()
                                .rounded_md()
                                .bg(if is_err {
                                    theme.danger.opacity(0.10)
                                } else {
                                    theme.secondary.opacity(0.45)
                                })
                                .border_1()
                                .border_color(if is_err {
                                    theme.danger.opacity(0.55)
                                } else {
                                    theme.border
                                })
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(if is_err {
                                                    theme.danger
                                                } else if llm_busy {
                                                    theme.primary
                                                } else {
                                                    theme.foreground
                                                })
                                                .child(if llm_busy {
                                                    "Vision (streaming…)"
                                                } else if is_err {
                                                    "Vision Error"
                                                } else {
                                                    "Vision Result"
                                                }),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    Button::new("kobo-vision-copy-btn")
                                                        .outline()
                                                        .xsmall()
                                                        .icon(Icon::new(IconName::Copy))
                                                        .tooltip("Copy Vision result to clipboard")
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            cx.write_to_clipboard(
                                                                ClipboardItem::new_string(
                                                                    copy_txt.clone(),
                                                                ),
                                                            );
                                                            this.status_text = SharedString::from(
                                                                "Copied Vision result to clipboard",
                                                            );
                                                            cx.notify();
                                                        })),
                                                )
                                                .child(
                                                    Button::new("kobo-vision-open-chat-btn")
                                                        .outline()
                                                        .xsmall()
                                                        .icon(Icon::new(IconName::ExternalLink))
                                                        .tooltip("View full formatted reply in Chat Results")
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.layout.kobo_mode = false;
                                                            this.persist_session_workspace_layout_mode();
                                                            this.results.scroll.scroll_to_bottom();
                                                            cx.notify();
                                                        })),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("kobo-vision-reply-scroll")
                                        .w_full()
                                        .max_h(px(220.))
                                        .overflow_y_scroll()
                                        .text_base()
                                        .text_color(theme.foreground)
                                        .child(display_txt),
                                ),
                        )
                    });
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
        let inner_w = (self.kobo.inspector_width - 26.0).max(200.0);
        let cols = ((inner_w + 6.0) / 138.0).floor().clamp(2.0, 5.0);
        let tile_w = ((inner_w - (cols - 1.0) * 6.0) / cols).floor().max(84.0);
        let tile_h = (tile_w * 0.72).round().max(64.0);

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
                            MilestoneOp::Crop { .. } => Icon::new(IconName::Frame),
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
                                            r.child(
                                                Button::new("kobo-ms-restore-fork-btn")
                                                    .outline()
                                                    .xsmall()
                                                    .icon(Icon::new(IconName::RotateCcw))
                                                    .tooltip("Restore this step's tool, mask & prompt on its input image to fork")
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.kobo_timeline_restore_and_fork(
                                                            &nid_restore, window, cx,
                                                        );
                                                    })),
                                            )
                                        })
                                        .child(
                                            Button::new("kobo-ms-fork-btn")
                                                .outline()
                                                .xsmall()
                                                .icon(Icon::new(IconName::GitBranch))
                                                .tooltip("Fork a new branch after this milestone")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.kobo_timeline_fork_from(
                                                        &nid_fork, window, cx,
                                                    );
                                                })),
                                        )
                                        .when(has_seed, |r| {
                                            r.child(
                                                Button::new("kobo-ms-reroll-seed-btn")
                                                    .outline()
                                                    .xsmall()
                                                    .icon(Icon::new(IconName::Sparkles))
                                                    .tooltip("Re-roll seed for this milestone")
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.kobo_timeline_apply_milestone_edit(
                                                            &nid_seed, true, cx,
                                                        );
                                                    })),
                                            )
                                        })
                                        .when(is_historic, |r| {
                                            r.child({
                                                let b = Button::new("kobo-ms-suppress-btn")
                                                    .xsmall()
                                                    .icon(Icon::new(IconName::EyeOff))
                                                    .tooltip(if suppressed {
                                                        "Unsuppress milestone"
                                                    } else {
                                                        "Suppress milestone (skip during replay)"
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.kobo_timeline_toggle_suppress(&nid_sup, cx);
                                                    }));
                                                if suppressed { b.primary() } else { b.outline() }
                                            })
                                        })
                                        .when(!is_origin, |r| {
                                            r.child(
                                                Button::new("kobo-ms-delete-btn")
                                                    .outline()
                                                    .xsmall()
                                                    .icon(Icon::new(IconName::Trash))
                                                    .tooltip(if is_historic {
                                                        "Remove milestone from timeline"
                                                    } else {
                                                        "Delete Tip (promotes previous step to Tip)"
                                                    })
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.kobo_timeline_delete(&nid_del, window, cx);
                                                    })),
                                            )
                                        })
                                        .child(
                                            Button::new("kobo-ms-exit-btn")
                                                .outline()
                                                .xsmall()
                                                .icon(Icon::new(IconName::X))
                                                .tooltip("Return to newest tip (Action Panel)")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.kobo_timeline_return_to_tip(window, cx);
                                                })),
                                        ),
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
                                .child("Modified — click Replay below to update downstream steps"),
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
                                "Commit & Replay Step".to_string()
                            } else {
                                "Replay Step".to_string()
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
            .child(milestone_card.unwrap_or_else(|| action_card.into_any_element()))
            .when_some(queue_card, |col, qc| col.child(qc));

        let upper_pane = if gallery_h.is_some() {
            div()
                .relative()
                .flex_1()
                .min_h(px(120.))
                .w_full()
                .child(
                    div()
                        .id("kobo-inspector-upper-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.kobo.inspector_upper_scroll)
                        .child(upper_content),
                )
                .child(Scrollbar::vertical(&self.kobo.inspector_upper_scroll))
                .into_any_element()
        } else {
            div()
                .id("kobo-inspector-upper-scroll")
                .flex_shrink_0()
                .w_full()
                .when(dock_h > 260.0, |d| {
                    d.max_h(px((dock_h - 140.0).max(200.0)))
                })
                .overflow_y_scroll()
                .track_scroll(&self.kobo.inspector_upper_scroll)
                .child(upper_content)
                .into_any_element()
        };

        let gallery_resize_bar = div()
            .id("kobo-gallery-resize-bar")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .h(px(6.))
            .bg(theme.title_bar)
            .border_t_1()
            .border_b_1()
            .border_color(theme.border)
            .cursor_row_resize()
            .hover(|s| s.bg(theme.primary.opacity(0.12)))
            .flex()
            .items_center()
            .justify_center()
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
            )
            .child(
                div()
                    .w(px(36.))
                    .h(px(2.))
                    .rounded_full()
                    .bg(theme.border),
            );

        let gallery_section = div()
            .id("kobo-gallery-section")
            .test_support()
            .w_full()
            .flex()
            .flex_col()
            .when_some(gallery_h, |d, gh| d.flex_shrink_0().h(px(gh)))
            .when(gallery_h.is_none(), |d| d.flex_1().min_h(px(120.)))
            .on_prepaint(move |b, _window, _cx| {
                gallery_bounds_cell.set(b);
            })
            .child(
                div()
                    .flex_shrink_0()
                    .px_2p5()
                    .py_1p5()
                    .border_b_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .child(div().flex_1().min_w_0().child(scope_trigger))
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_1()
                            .when(!in_trash_scope && self.deck.scope != DeckScope::Starred, |row| {
                                row.child({
                                    let b = Button::new("kobo-gallery-stack-btn")
                                        .xsmall()
                                        .icon(Icon::new(IconName::Layers))
                                        .tooltip(if gallery_stacked {
                                            "Stacked view (every branch tip) — click for Flat all steps"
                                        } else {
                                            "Flat view (all steps) — click to Stack edit chains"
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_gallery_stacked_mode(cx);
                                        }));
                                    if gallery_stacked { b.primary() } else { b.outline() }
                                })
                            })
                            .when(!in_trash_scope, |row| {
                                row.child(
                                    Button::new("kobo-gallery-import-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Plus))
                                        .tooltip("Import images into session Gallery")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.prompt_import_images_to_gallery(window, cx);
                                        })),
                                )
                            })
                            .when(in_trash_scope && gallery_count > 0 && !confirm_empty, |row| {
                                row.child(
                                    Button::new("kobo-empty-trash-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Flame))
                                        .tooltip("Empty Session Trash (permanently delete all trashed images)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.deck.confirm_empty_trash = true;
                                            this.deck.confirm_delete_trash_path = None;
                                            this.status_text = SharedString::from(
                                                "Click Empty Trash again to permanently delete all trashed images",
                                            );
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(
                                Button::new("kobo-gallery-refresh-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::RefreshCw))
                                    .tooltip("Refresh Gallery")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_deck_items_async(cx);
                                    })),
                            ),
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
