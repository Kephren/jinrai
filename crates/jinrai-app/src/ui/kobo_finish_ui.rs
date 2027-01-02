//! Kōbō (工房) Local Finishing Lab, Workflow Controls & Image Export UI.
//!
//! Power-User Desktop Craft invariants:
//! - Strictly readable `.text_base()` typography (zero small/xs text helpers).
//! - Single-row full-width scrubbable value bars (drag + wheel + Shift fine + click value to reset) — zero `-`/`+` button spam.
//! - Borderless ghost icons, hairline underline tabs, seamless segmented strips, and full-width selectable list rows.
//! - Imperative `Button` reserved strictly for execute actions (`Apply Finish Pass`, `Export Image`).
//! - Floating popovers isolate pointer & scroll events with `.occlude()` + `stop_propagation()`.

use crate::*;
use std::path::Path;

impl JinraiApp {
    /// Tight borderless ghost icon control (`24×24` target, `16px` crisp glyph, clean active bottom bar).
    #[inline(never)]
    pub(crate) fn render_ghost_icon_control(
        id: impl Into<gpui_kit::gpui::ElementId>,
        icon: IconName,
        active: bool,
        disabled: bool,
        tooltip_text: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        theme: &Theme,
    ) -> AnyElement {
        let tip: SharedString = tooltip_text.into();
        let fg = if active {
            theme.primary
        } else if disabled {
            theme.muted_foreground.opacity(0.42)
        } else {
            theme.foreground.opacity(0.85)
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
            .id(id.into())
            .test_support()
            .relative()
            .flex_shrink_0()
            .w(px(24.))
            .h(px(24.))
            .rounded(px(2.))
            .bg(bg_idle)
            .flex()
            .items_center()
            .justify_center()
            .when(!disabled, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(bg_hover).text_color(fg_hover))
            })
            .tooltip(move |window, cx| build_tooltip(tip.as_ref(), window, cx))
            .when(!disabled, |d| d.on_click(on_click))
            .when(active, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(3.))
                        .right(px(3.))
                        .bottom_0()
                        .h(px(2.))
                        .rounded_full()
                        .bg(theme.primary),
                )
            })
            .child(Icon::new(icon).size(px(16.)).text_color(fg))
            .into_any_element()
    }

    /// Single-row full-width direct-manipulation scrubbable value bar (`26px` tall):
    /// - Subtle proportional fill bar + crisp 2px value marker behind Label (left) and Value (right).
    /// - Drag horizontally anywhere on the bar to scrub smoothly at 60 fps (double-click to reset).
    /// - Roll mouse wheel over the bar/value to step (`Shift` = 0.25× fine) with `stop_propagation()`.
    /// - Click the tabular value readout on the right to reset to default cleanly.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_kobo_slider_row_kind(
        &self,
        id: &'static str,
        label: &'static str,
        val: f32,
        min: f32,
        max: f32,
        step: f32,
        default_val: f32,
        val_display: String,
        kind: KoboSliderDragKind,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let is_modified = (val - default_val).abs() > (step * 0.15).max(1e-3);
        let pct = ((val - min) / (max - min).max(1e-5)).clamp(0.0, 1.0);
        let zero_pct = ((default_val - min) / (max - min).max(1e-5)).clamp(0.0, 1.0);
        let left_p = pct.min(zero_pct);
        let width_p = (pct - zero_pct).abs();
        let track_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let tb_pre = track_bounds.clone();
        let tb_click = track_bounds.clone();
        let kind_reset = kind.clone();
        let kind_val_wheel = kind.clone();
        let kind_track_wheel = kind.clone();
        let kind_drag = kind;

        div()
            .id(id)
            .test_support()
            .w_full()
            .child(
                div()
                    .id(SharedString::from(format!("{id}-track")))
                    .test_support()
                    .relative()
                    .w_full()
                    .min_h(px(24.))
                    .py(px(1.))
                    .rounded(px(2.))
                    .bg(theme.background.opacity(0.55))
                    .hover(|s| s.bg(theme.list_hover))
                    .overflow_hidden()
                    .cursor_ew_resize()
                    .on_prepaint(move |b, _, _| tb_pre.set(b))
                    .on_scroll(cx.listener(move |this, ev: &ScrollEvent, window, cx| {
                        if let Some(dir) = kobo_wheel_step_dir(ev, window) {
                            let eff_step = if ev.modifiers.shift {
                                (step * 0.25).max(0.005)
                            } else {
                                step
                            };
                            let next = ((val + dir * eff_step) / eff_step).round() * eff_step;
                            this.kobo_apply_slider_value(
                                &kind_track_wheel,
                                next.clamp(min, max),
                                cx,
                            );
                        }
                        cx.stop_propagation();
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.kobo.focus_handle.focus(window, cx);
                            if ev.click_count >= 2 {
                                this.kobo.active_slider_drag = None;
                                this.kobo_apply_slider_value(&kind_drag, default_val, cx);
                                cx.stop_propagation();
                                return;
                            }
                            let b = tb_click.get();
                            let bw: f32 = b.size.width.into();
                            if bw > 4.0 {
                                let lx: f32 = (ev.position.x - b.origin.x).into();
                                let t = (lx / bw).clamp(0.0, 1.0);
                                let raw = min + t * (max - min);
                                let snapped = ((raw / step).round() * step).clamp(min, max);
                                this.kobo.active_slider_drag = Some(KoboSliderDragState {
                                    bounds: b,
                                    min,
                                    max,
                                    step,
                                    kind: kind_drag.clone(),
                                });
                                this.kobo_apply_slider_value(&kind_drag, snapped, cx);
                            }
                            cx.stop_propagation();
                        }),
                    )
                    // Proportional value fill bar
                    .when(width_p > 0.002, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left(relative(left_p))
                                .w(relative(width_p))
                                .bg(if is_modified {
                                    theme.primary.opacity(0.24)
                                } else {
                                    theme.foreground.opacity(0.06)
                                }),
                        )
                    })
                    // Crisp 2px value marker line
                    .child(
                        div()
                            .absolute()
                            .top(px(2.))
                            .bottom(px(2.))
                            .left(relative(pct))
                            .ml(px(-1.))
                            .w(px(2.))
                            .rounded_full()
                            .bg(if is_modified {
                                theme.primary
                            } else {
                                theme.muted_foreground.opacity(0.42)
                            }),
                    )
                    // Foreground Label (left) + Tabular Value (right, click to reset)
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .px_1p5()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_base()
                                    .truncate()
                                    .text_color(if is_modified {
                                        theme.foreground
                                    } else {
                                        theme.muted_foreground
                                    })
                                    .child(label),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("{id}-val")))
                                    .test_support()
                                    .flex_shrink_0()
                                    .px_1()
                                    .rounded(px(2.))
                                    .hover(|s| s.bg(theme.primary.opacity(0.16)))
                                    .cursor_pointer()
                                    .text_base()
                                    .font_medium()
                                    .text_color(if is_modified {
                                        theme.primary
                                    } else {
                                        theme.foreground.opacity(0.85)
                                    })
                                    .tooltip(move |window, cx| {
                                        build_tooltip(
                                            "Drag bar or scroll wheel (Shift = fine) · Click value to reset",
                                            window,
                                            cx,
                                        )
                                    })
                                    .on_scroll(cx.listener(
                                        move |this, ev: &ScrollEvent, window, cx| {
                                            if let Some(dir) = kobo_wheel_step_dir(ev, window) {
                                                let eff_step = if ev.modifiers.shift {
                                                    (step * 0.25).max(0.005)
                                                } else {
                                                    step
                                                };
                                                let next = ((val + dir * eff_step) / eff_step)
                                                    .round()
                                                    * eff_step;
                                                this.kobo_apply_slider_value(
                                                    &kind_val_wheel,
                                                    next.clamp(min, max),
                                                    cx,
                                                );
                                            }
                                            cx.stop_propagation();
                                        },
                                    ))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            this.kobo.focus_handle.focus(window, cx);
                                            this.kobo.active_slider_drag = None;
                                            this.kobo_apply_slider_value(
                                                &kind_reset,
                                                default_val,
                                                cx,
                                            );
                                            cx.stop_propagation();
                                        }),
                                    )
                                    .child(val_display),
                            ),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn render_finish_slider_row(
        &self,
        id: &'static str,
        label: &'static str,
        val: f32,
        min: f32,
        max: f32,
        step: f32,
        default_val: f32,
        val_display: String,
        setter: fn(&mut FinishRecipe, f32),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render_kobo_slider_row_kind(
            id,
            label,
            val,
            min,
            max,
            step,
            default_val,
            val_display,
            KoboSliderDragKind::Recipe(setter),
            cx,
        )
    }

    /// Live 64-bin RGB + Luminance histogram with shadow & highlight clipping indicators.
    #[inline(never)]
    fn render_kobo_finish_histogram(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (r_bins, g_bins, b_bins, l_bins) = self.kobo.finish_histogram.normalized_bins(64);
        let sh_clip = self.kobo.finish_histogram.shadow_clip_pct;
        let hi_clip = self.kobo.finish_histogram.highlight_clip_pct;
        let has_data = self.kobo.finish_histogram.total_pixels > 0;
        let bg = theme.secondary.opacity(0.35);
        let border = theme.border;
        let warn = theme.warning;

        div()
            .id("kobo-finish-histogram")
            .test_support()
            .relative()
            .w_full()
            .h(px(64.))
            .rounded_md()
            .bg(bg)
            .border_1()
            .border_color(border)
            .overflow_hidden()
            .child(
                gpui_kit::canvas(
                    |_, _, _| (),
                    move |b, _, window, _| {
                        if !has_data {
                            return;
                        }
                        let ox: f32 = b.origin.x.into();
                        let oy: f32 = b.origin.y.into();
                        let bw: f32 = b.size.width.into();
                        let bh: f32 = b.size.height.into();
                        let pad = 3.0_f32;
                        let uw = (bw - pad * 2.0).max(1.0);
                        let uh = (bh - pad * 2.0).max(1.0);
                        let bar_w = (uw / 64.0).max(1.0);
                        let r_col = gpui_kit::hsla(0.0, 0.85, 0.56, 0.36);
                        let g_col = gpui_kit::hsla(0.33, 0.78, 0.50, 0.34);
                        let b_col = gpui_kit::hsla(0.60, 0.88, 0.58, 0.38);
                        let l_col = gpui_kit::hsla(0.0, 0.0, 0.92, 0.32);

                        for i in 0..64 {
                            let x = ox + pad + i as f32 * bar_w;
                            let mut draw = |val: f32, col: Hsla| {
                                let h = (val * uh).max(0.0);
                                if h >= 1.0 {
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(
                                            point(px(x), px(oy + bh - pad - h)),
                                            size(px(bar_w + 0.4), px(h)),
                                        ),
                                        col,
                                    ));
                                }
                            };
                            draw(r_bins[i], r_col);
                            draw(g_bins[i], g_col);
                            draw(b_bins[i], b_col);
                            draw(l_bins[i], l_col);
                        }
                    },
                )
                .size_full(),
            )
            .when(sh_clip > 1.0, |d| {
                d.child(
                    div()
                        .id("kobo-hist-sh-clip")
                        .absolute()
                        .top_1()
                        .left_1()
                        .w(px(7.))
                        .h(px(7.))
                        .rounded_full()
                        .bg(warn)
                        .tooltip(move |window, cx| {
                            build_tooltip(
                                format!("Shadow clipping: {sh_clip:.1}%"),
                                window,
                                cx,
                            )
                        }),
                )
            })
            .when(hi_clip > 1.0, |d| {
                d.child(
                    div()
                        .id("kobo-hist-hi-clip")
                        .absolute()
                        .top_1()
                        .right_1()
                        .w(px(7.))
                        .h(px(7.))
                        .rounded_full()
                        .bg(theme.danger)
                        .tooltip(move |window, cx| {
                            build_tooltip(
                                format!("Highlight clipping: {hi_clip:.1}%"),
                                window,
                                cx,
                            )
                        }),
                )
            })
            .into_any_element()
    }

    /// Interactive 5-point Tone Curve preview graph.
    #[inline(never)]
    fn render_tone_curve_graph(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let curve = self.kobo.finish_recipe.tone_curve;
        let lut = curve.bake_lut();
        let primary = theme.primary;
        let grid_col = theme.border.opacity(0.6);
        let diag_col = theme.muted_foreground.opacity(0.35);

        div()
            .id("kobo-tone-curve-graph")
            .test_support()
            .w_full()
            .h(px(108.))
            .rounded_md()
            .bg(theme.secondary.opacity(0.35))
            .border_1()
            .border_color(theme.border)
            .child(
                gpui_kit::canvas(
                    |_, _, _| (),
                    move |b, _, window, _| {
                        let ox: f32 = b.origin.x.into();
                        let oy: f32 = b.origin.y.into();
                        let bw: f32 = b.size.width.into();
                        let bh: f32 = b.size.height.into();
                        let pad = 6.0_f32;
                        let uw = (bw - pad * 2.0).max(1.0);
                        let uh = (bh - pad * 2.0).max(1.0);

                        // 4×4 quarter grid
                        for k in 1..4 {
                            let gx = ox + pad + uw * (k as f32 * 0.25);
                            let gy = oy + pad + uh * (k as f32 * 0.25);
                            window.paint_quad(gpui_kit::fill(
                                Bounds::new(point(px(gx), px(oy + pad)), size(px(1.0), px(uh))),
                                grid_col,
                            ));
                            window.paint_quad(gpui_kit::fill(
                                Bounds::new(point(px(ox + pad), px(gy)), size(px(uw), px(1.0))),
                                grid_col,
                            ));
                        }
                        // Diagonal identity guide
                        let mut diag = gpui_kit::PathBuilder::stroke(px(1.0));
                        diag.move_to(point(px(ox + pad), px(oy + pad + uh)));
                        diag.line_to(point(px(ox + pad + uw), px(oy + pad)));
                        if let Ok(p) = diag.build() {
                            window.paint_path(p, diag_col);
                        }
                        // Baked monotone Hermite spline
                        let mut path = gpui_kit::PathBuilder::stroke(px(2.0));
                        for i in 0..=64 {
                            let idx = ((i * 255) / 64).min(255);
                            let x = ox + pad + (idx as f32 / 255.0) * uw;
                            let y = oy + pad + (1.0 - lut[idx]) * uh;
                            let pt = point(px(x), px(y));
                            if i == 0 {
                                path.move_to(pt);
                            } else {
                                path.line_to(pt);
                            }
                        }
                        if let Ok(p) = path.build() {
                            window.paint_path(p, primary);
                        }
                        // 5 control knots
                        let knots = [
                            (0.0, curve.blacks),
                            (0.25, curve.shadows),
                            (0.50, curve.midtones),
                            (0.75, curve.highlights),
                            (1.0, curve.whites),
                        ];
                        for (kx, ky) in knots {
                            let px_x = ox + pad + kx * uw;
                            let px_y = oy + pad + (1.0 - ky.clamp(0.0, 1.0)) * uh;
                            window.paint_quad(gpui_kit::fill(
                                Bounds::new(point(px(px_x - 3.5), px(px_y - 3.5)), size(px(7.0), px(7.0))),
                                primary,
                            ));
                        }
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }

    /// Local Finishing Inspector rendered inside Kōbō's upper Right Dock when any of
    /// the local finishing tools (`ToneColor`, `DetailOptics`, `Geometry`, `CloneStamp`,
    /// `DodgeBurn`, `SoftenSharpen`) is active.
    #[inline(never)]
    pub(crate) fn render_kobo_finish_inspector(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tool = self.kobo.tool;
        let rec = &self.kobo.finish_recipe;
        let has_changes = !rec.is_identity();
        let applying = self.kobo.finish_applying;
        let has_img = self.kobo.path.is_some();

        let (title, icon) = match tool {
            KoboTool::ToneColor => ("Tone & Color", IconName::Palette),
            KoboTool::DetailOptics => ("Detail & Optics", IconName::Aperture),
            KoboTool::Geometry => ("Transform", IconName::Rotate3d),
            KoboTool::CloneStamp => ("Clone Stamp", IconName::Stamp),
            KoboTool::DodgeBurn => ("Dodge / Burn", IconName::Sun),
            KoboTool::SoftenSharpen => ("Sharpen / Soften", IconName::Feather),
            _ => ("Finish", IconName::SlidersHorizontal),
        };

        let mut card = div()
            .id("kobo-finish-inspector")
            .test_support()
            .flex_shrink_0()
            .px_2()
            .py_1p5()
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .gap_1()
            // Header row: Tool Title + Reset + Apply
            .child(
                div()
                    .w_full()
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
                            .child(Icon::new(icon).small().text_color(theme.primary))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .truncate()
                                    .child(title),
                            ),
                    )
                    .child(Self::render_ghost_icon_control(
                        "kobo-finish-reset-btn",
                        IconName::RotateCcw,
                        false,
                        !has_changes,
                        "Reset all uncommitted finishing adjustments",
                        cx.listener(|this, _, _, cx| {
                            this.kobo_reset_finish(cx);
                        }),
                        &theme,
                    )),
            );

        // Live Histogram on ToneColor & DetailOptics
        if matches!(tool, KoboTool::ToneColor | KoboTool::DetailOptics) {
            card = card.child(self.render_kobo_finish_histogram(cx));
        }

        match tool {
            KoboTool::ToneColor => {
                let eyedrop_on = self.kobo.finish_eyedropper_active;
                let auto_grading = self.kobo.finish_auto_grading;
                let open_basic = self.kobo.finish_open_basic;
                let open_curve = self.kobo.finish_open_curve;
                let open_hsl = self.kobo.finish_open_hsl;
                let open_look = self.kobo.finish_open_look;
                let basic_mod = rec.exposure.abs() > 1e-3
                    || rec.contrast.abs() > 1e-2
                    || rec.highlights.abs() > 1e-2
                    || rec.shadows.abs() > 1e-2
                    || rec.whites.abs() > 1e-2
                    || rec.blacks.abs() > 1e-2
                    || rec.temperature.abs() > 1e-2
                    || rec.tint.abs() > 1e-2
                    || rec.vibrance.abs() > 1e-2
                    || rec.saturation.abs() > 1e-2;
                let curve_mod = !rec.tone_curve.is_identity();
                let hsl_mod = rec.hsl.iter().any(|b| !b.is_zero());
                let look_mod = !rec.split_tone.is_zero()
                    || rec.lut_path.is_some()
                    || rec.color_match_stats.is_some();

                // Seamless Auto-Assist strip (Auto WB · Eyedropper · Auto Tone — zero button boxes!)
                card = card.child(
                    div()
                        .w_full()
                        .p(px(2.))
                        .rounded(px(3.))
                        .bg(theme.secondary.opacity(0.36))
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .id("kobo-auto-wb-btn")
                                .test_support()
                                .flex_1()
                                .h(px(26.))
                                .rounded(px(2.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_base()
                                .text_color(if has_img {
                                    theme.foreground
                                } else {
                                    theme.muted_foreground.opacity(0.45)
                                })
                                .when(has_img, |d| {
                                    d.cursor_pointer()
                                        .hover(|s| s.bg(theme.list_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.kobo_auto_wb(cx);
                                        }))
                                })
                                .tooltip(|window, cx| {
                                    build_tooltip("Automatic White Balance", window, cx)
                                })
                                .child("Auto WB"),
                        )
                        .child(Self::render_ghost_icon_control(
                            "kobo-wb-eyedropper-btn",
                            IconName::Pipette,
                            eyedrop_on,
                            !has_img,
                            if eyedrop_on {
                                "WB Eyedropper active — click any neutral white/gray point on canvas"
                            } else {
                                "White Balance Eyedropper — click a neutral point on canvas"
                            },
                            cx.listener(|this, _, _, cx| {
                                this.kobo.finish_eyedropper_active =
                                    !this.kobo.finish_eyedropper_active;
                                if this.kobo.finish_eyedropper_active {
                                    this.status_text = SharedString::from(
                                        "Click any neutral white/gray pixel on the canvas to snap White Balance",
                                    );
                                }
                                cx.notify();
                            }),
                            &theme,
                        ))
                        .child(
                            div()
                                .id("kobo-auto-tone-btn")
                                .test_support()
                                .flex_1()
                                .h(px(26.))
                                .rounded(px(2.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_base()
                                .text_color(if has_img {
                                    theme.foreground
                                } else {
                                    theme.muted_foreground.opacity(0.45)
                                })
                                .when(has_img, |d| {
                                    d.cursor_pointer()
                                        .hover(|s| s.bg(theme.list_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.kobo_auto_tone(cx);
                                        }))
                                })
                                .tooltip(|window, cx| {
                                    build_tooltip("Automatic Exposure & Contrast balance", window, cx)
                                })
                                .child("Auto Tone"),
                        ),
                );

                // Vision-guided natural-language Auto-Grade row (-> live local sliders)
                card = card.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div().flex_1().min_w_0().child(
                                Input::new(&self.kobo.finish_auto_grade_input)
                                    .id("kobo-auto-grade-input")
                                    .small()
                                    .text_base(),
                            ),
                        )
                        .child(Self::render_ghost_icon_control(
                            "kobo-auto-grade-btn",
                            IconName::WandSparkles,
                            auto_grading,
                            !has_img || auto_grading,
                            if auto_grading {
                                "Auto-Grade running…"
                            } else {
                                "Auto-Grade: analyze image with active Vision model and tune local sliders"
                            },
                            cx.listener(|this, _, window, cx| {
                                this.kobo_run_vision_auto_grade(window, cx);
                            }),
                            &theme,
                        )),
                );

                if let Some(ref rat) = self.kobo.finish_auto_grade_rationale {
                    card = card.child(
                        div()
                            .id("kobo-auto-grade-rationale")
                            .test_support()
                            .px_2p5()
                            .py_1p5()
                            .rounded(px(3.))
                            .bg(theme.primary.opacity(0.08))
                            .border_l_2()
                            .border_color(theme.primary)
                            .text_base()
                            .text_color(theme.foreground)
                            .child(rat.clone()),
                    );
                }

                // 4 stacked collapsible accordion sections inside one vertical scroll (zero sub-tabs!)
                let section_hdr = |id: &'static str,
                                   lbl: &'static str,
                                   is_open: bool,
                                   is_modified: bool,
                                   toggle: fn(&mut KoboState),
                                   cx: &mut Context<Self>| {
                    let hover_bg = theme.list_hover;
                    let fg_hover = theme.foreground;
                    div()
                        .id(id)
                        .test_support()
                        .w_full()
                        .h(px(26.))
                        .px_1()
                        .border_b_1()
                        .border_color(theme.border)
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg).text_color(fg_hover))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            toggle(&mut this.kobo);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .min_w_0()
                                .child(
                                    Icon::new(if is_open {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .size(px(14.))
                                    .text_color(if is_open {
                                        theme.primary
                                    } else {
                                        theme.muted_foreground
                                    }),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(if is_open || is_modified {
                                            theme.foreground
                                        } else {
                                            theme.muted_foreground
                                        })
                                        .truncate()
                                        .child(lbl),
                                ),
                        )
                        .when(is_modified, |row| {
                            row.child(
                                div()
                                    .w(px(6.))
                                    .h(px(6.))
                                    .rounded_full()
                                    .bg(theme.primary),
                            )
                        })
                };

                card = card
                    .child(section_hdr(
                        "kobo-fin-sec-basic",
                        "Tone & White Balance",
                        open_basic,
                        basic_mod,
                        |k| k.finish_open_basic = !k.finish_open_basic,
                        cx,
                    ))
                    .when(open_basic, |c| c.child(self.render_finish_tone_basic(cx)))
                    .child(section_hdr(
                        "kobo-fin-sec-curve",
                        "Tone Curve",
                        open_curve,
                        curve_mod,
                        |k| k.finish_open_curve = !k.finish_open_curve,
                        cx,
                    ))
                    .when(open_curve, |c| c.child(self.render_finish_tone_curve(cx)))
                    .child(section_hdr(
                        "kobo-fin-sec-hsl",
                        "Selective Color (HSL)",
                        open_hsl,
                        hsl_mod,
                        |k| k.finish_open_hsl = !k.finish_open_hsl,
                        cx,
                    ))
                    .when(open_hsl, |c| c.child(self.render_finish_tone_hsl(cx)))
                    .child(section_hdr(
                        "kobo-fin-sec-look",
                        "Looks & Color Match",
                        open_look,
                        look_mod,
                        |k| k.finish_open_look = !k.finish_open_look,
                        cx,
                    ))
                    .when(open_look, |c| c.child(self.render_finish_tone_look(cx)));
            }
            KoboTool::DetailOptics => {
                card = card.child(self.render_finish_detail_optics(cx));
            }
            KoboTool::Geometry => {
                card = card.child(self.render_finish_geometry(cx));
            }
            KoboTool::CloneStamp | KoboTool::DodgeBurn | KoboTool::SoftenSharpen => {
                card = card.child(self.render_finish_retouch(cx));
            }
            _ => {}
        }

        // Bottom explicit Apply Milestone button (commits 1 clean non-destructive MilestoneOp::Finish!)
        card = card.child(
            div()
                .w_full()
                .pt_1()
                .flex()
                .items_center()
                .gap_1p5()
                .child(
                    div().flex_1().min_w_0().child(
                        Button::new("kobo-finish-apply-btn")
                            .primary()
                            .large()
                            .h(px(30.))
                            .w_full()
                            .icon(Icon::new(IconName::Check))
                            .label(if applying {
                                "Applying…"
                            } else {
                                "Apply Finish Pass"
                            })
                            .disabled(!has_img || !has_changes || applying)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.kobo_apply_finish(cx);
                            })),
                    ),
                ),
        );

        card.into_any_element()
    }

    #[inline(never)]
    fn render_finish_tone_basic(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let rec = &self.kobo.finish_recipe;
        let s1 = self.render_finish_slider_row(
            "kobo-sl-exp",
            "Exposure",
            rec.exposure,
            -3.0,
            3.0,
            0.05,
            0.0,
            format!("{:+.2} EV", rec.exposure),
            |r, v| r.exposure = v,
            cx,
        );
        let s2 = self.render_finish_slider_row(
            "kobo-sl-con",
            "Contrast",
            rec.contrast,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", rec.contrast),
            |r, v| r.contrast = v,
            cx,
        );
        let s3 = self.render_finish_slider_row(
            "kobo-sl-hi",
            "Highlights",
            rec.highlights,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", rec.highlights),
            |r, v| r.highlights = v,
            cx,
        );
        let s4 = self.render_finish_slider_row(
            "kobo-sl-sh",
            "Shadows",
            rec.shadows,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", rec.shadows),
            |r, v| r.shadows = v,
            cx,
        );
        let s5 = self.render_finish_slider_row(
            "kobo-sl-wh",
            "Whites",
            rec.whites,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", rec.whites),
            |r, v| r.whites = v,
            cx,
        );
        let s6 = self.render_finish_slider_row(
            "kobo-sl-bk",
            "Blacks",
            rec.blacks,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", rec.blacks),
            |r, v| r.blacks = v,
            cx,
        );
        let s7 = self.render_finish_slider_row(
            "kobo-sl-temp",
            "Temp (WB)",
            rec.temperature,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", rec.temperature),
            |r, v| r.temperature = v,
            cx,
        );
        let s8 = self.render_finish_slider_row(
            "kobo-sl-tint",
            "Tint (WB)",
            rec.tint,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", rec.tint),
            |r, v| r.tint = v,
            cx,
        );
        let s9 = self.render_finish_slider_row(
            "kobo-sl-vib",
            "Vibrance",
            rec.vibrance,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", rec.vibrance),
            |r, v| r.vibrance = v,
            cx,
        );
        let s10 = self.render_finish_slider_row(
            "kobo-sl-sat",
            "Saturation",
            rec.saturation,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", rec.saturation),
            |r, v| r.saturation = v,
            cx,
        );
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(s1)
            .child(s2)
            .child(s3)
            .child(s4)
            .child(s5)
            .child(s6)
            .child(div().w_full().h(px(1.)).bg(theme.border).my(px(2.)))
            .child(s7)
            .child(s8)
            .child(s9)
            .child(s10)
            .into_any_element()
    }

    #[inline(never)]
    fn render_finish_tone_curve(&self, cx: &mut Context<Self>) -> AnyElement {
        let tc = self.kobo.finish_recipe.tone_curve;
        let graph = self.render_tone_curve_graph(cx);
        let s1 = self.render_finish_slider_row(
            "kobo-tc-bk",
            "Curve Blacks",
            tc.blacks,
            0.0,
            0.40,
            0.02,
            0.0,
            format!("{:.2}", tc.blacks),
            |r, v| r.tone_curve.blacks = v,
            cx,
        );
        let s2 = self.render_finish_slider_row(
            "kobo-tc-sh",
            "Curve Shadows",
            tc.shadows,
            0.02,
            0.60,
            0.02,
            0.25,
            format!("{:.2}", tc.shadows),
            |r, v| r.tone_curve.shadows = v,
            cx,
        );
        let s3 = self.render_finish_slider_row(
            "kobo-tc-mid",
            "Curve Midtones",
            tc.midtones,
            0.15,
            0.85,
            0.02,
            0.50,
            format!("{:.2}", tc.midtones),
            |r, v| r.tone_curve.midtones = v,
            cx,
        );
        let s4 = self.render_finish_slider_row(
            "kobo-tc-hi",
            "Curve Highlights",
            tc.highlights,
            0.40,
            0.98,
            0.02,
            0.75,
            format!("{:.2}", tc.highlights),
            |r, v| r.tone_curve.highlights = v,
            cx,
        );
        let s5 = self.render_finish_slider_row(
            "kobo-tc-wh",
            "Curve Whites",
            tc.whites,
            0.60,
            1.0,
            0.02,
            1.0,
            format!("{:.2}", tc.whites),
            |r, v| r.tone_curve.whites = v,
            cx,
        );
        let theme = cx.theme().clone();
        let curve_seg = |id: &'static str, lbl: &'static str, target: ToneCurve, cx: &mut Context<Self>| {
            let active = tc == target;
            let hover_bg = if active {
                theme.primary.opacity(0.28)
            } else {
                theme.list_hover
            };
            let fg_hover = theme.foreground;
            div()
                .id(id)
                .test_support()
                .relative()
                .flex_1()
                .h(px(24.))
                .rounded(px(2.))
                .cursor_pointer()
                .bg(if active {
                    theme.primary.opacity(0.16)
                } else {
                    gpui_kit::transparent_black()
                })
                .hover(move |s| s.bg(hover_bg).text_color(fg_hover))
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
                .flex()
                .items_center()
                .justify_center()
                .text_base()
                .text_color(if active {
                    theme.primary
                } else {
                    theme.muted_foreground
                })
                .when(active, |d| d.font_semibold())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.kobo.finish_recipe.tone_curve = target;
                    this.kobo_recompute_finish_preview(cx);
                }))
                .child(lbl)
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .child(graph)
            .child(
                div()
                    .w_full()
                    .p(px(2.))
                    .rounded(px(3.))
                    .bg(theme.secondary.opacity(0.36))
                    .flex()
                    .items_center()
                    .gap_0p5()
                    .child(curve_seg("kobo-curve-linear", "Linear", ToneCurve::default(), cx))
                    .child(curve_seg("kobo-curve-filmic", "Filmic S", ToneCurve::filmic_s_curve(), cx))
                    .child(curve_seg("kobo-curve-matte", "Matte", ToneCurve::matte_fade(), cx))
                    .child(curve_seg("kobo-curve-crisp", "Crisp", ToneCurve::crisp_punch(), cx)),
            )
            .child(s1)
            .child(s2)
            .child(s3)
            .child(s4)
            .child(s5)
            .into_any_element()
    }

    #[inline(never)]
    fn render_finish_tone_hsl(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let rec = &self.kobo.finish_recipe;
        let band_idx = self.kobo.finish_hsl_band.min(7);
        let band = rec.hsl[band_idx];
        let band_swatches: [Hsla; 8] = [
            gpui_kit::hsla(0.0, 0.82, 0.54, 1.0),
            gpui_kit::hsla(0.08, 0.88, 0.54, 1.0),
            gpui_kit::hsla(0.16, 0.88, 0.52, 1.0),
            gpui_kit::hsla(0.33, 0.72, 0.45, 1.0),
            gpui_kit::hsla(0.50, 0.78, 0.48, 1.0),
            gpui_kit::hsla(0.62, 0.84, 0.56, 1.0),
            gpui_kit::hsla(0.76, 0.74, 0.58, 1.0),
            gpui_kit::hsla(0.89, 0.78, 0.56, 1.0),
        ];
        let mut swatch_row = div().w_full().flex().items_center().gap_1();
        for i in 0..8 {
            let active = i == band_idx;
            let modified = !rec.hsl[i].is_zero();
            swatch_row = swatch_row.child(
                div()
                    .id(SharedString::from(format!("kobo-hsl-band-{i}")))
                    .test_support()
                    .flex_1()
                    .h(px(24.))
                    .rounded_sm()
                    .cursor_pointer()
                    .border_1()
                    .border_color(if active {
                        theme.foreground
                    } else if modified {
                        theme.primary
                    } else {
                        theme.border
                    })
                    .bg(band_swatches[i].opacity(if active { 0.92 } else { 0.52 }))
                    .tooltip(move |window, cx| build_tooltip(HSL_BAND_NAMES[i], window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.kobo.finish_hsl_band = i;
                        cx.notify();
                    })),
            );
        }
        let st = rec.split_tone;
        let sh1 = self.render_finish_slider_row(
            "kobo-hsl-hue",
            "Band Hue",
            band.hue,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", band.hue),
            match band_idx {
                0 => |r, v| r.hsl[0].hue = v,
                1 => |r, v| r.hsl[1].hue = v,
                2 => |r, v| r.hsl[2].hue = v,
                3 => |r, v| r.hsl[3].hue = v,
                4 => |r, v| r.hsl[4].hue = v,
                5 => |r, v| r.hsl[5].hue = v,
                6 => |r, v| r.hsl[6].hue = v,
                _ => |r, v| r.hsl[7].hue = v,
            },
            cx,
        );
        let sh2 = self.render_finish_slider_row(
            "kobo-hsl-sat",
            "Band Saturation",
            band.sat,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", band.sat),
            match band_idx {
                0 => |r, v| r.hsl[0].sat = v,
                1 => |r, v| r.hsl[1].sat = v,
                2 => |r, v| r.hsl[2].sat = v,
                3 => |r, v| r.hsl[3].sat = v,
                4 => |r, v| r.hsl[4].sat = v,
                5 => |r, v| r.hsl[5].sat = v,
                6 => |r, v| r.hsl[6].sat = v,
                _ => |r, v| r.hsl[7].sat = v,
            },
            cx,
        );
        let sh3 = self.render_finish_slider_row(
            "kobo-hsl-lum",
            "Band Luminance",
            band.lum,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", band.lum),
            match band_idx {
                0 => |r, v| r.hsl[0].lum = v,
                1 => |r, v| r.hsl[1].lum = v,
                2 => |r, v| r.hsl[2].lum = v,
                3 => |r, v| r.hsl[3].lum = v,
                4 => |r, v| r.hsl[4].lum = v,
                5 => |r, v| r.hsl[5].lum = v,
                6 => |r, v| r.hsl[6].lum = v,
                _ => |r, v| r.hsl[7].lum = v,
            },
            cx,
        );
        let st1 = self.render_finish_slider_row(
            "kobo-st-sh-hue",
            "Shadow Hue",
            st.shadow_hue,
            0.0,
            360.0,
            5.0,
            210.0,
            format!("{:.0}°", st.shadow_hue),
            |r, v| r.split_tone.shadow_hue = v,
            cx,
        );
        let st2 = self.render_finish_slider_row(
            "kobo-st-sh-sat",
            "Shadow Tint",
            st.shadow_sat,
            0.0,
            100.0,
            2.0,
            0.0,
            format!("{:.0}%", st.shadow_sat),
            |r, v| r.split_tone.shadow_sat = v,
            cx,
        );
        let st3 = self.render_finish_slider_row(
            "kobo-st-hi-hue",
            "Highlight Hue",
            st.highlight_hue,
            0.0,
            360.0,
            5.0,
            40.0,
            format!("{:.0}°", st.highlight_hue),
            |r, v| r.split_tone.highlight_hue = v,
            cx,
        );
        let st4 = self.render_finish_slider_row(
            "kobo-st-hi-sat",
            "Highlight Tint",
            st.highlight_sat,
            0.0,
            100.0,
            2.0,
            0.0,
            format!("{:.0}%", st.highlight_sat),
            |r, v| r.split_tone.highlight_sat = v,
            cx,
        );
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .text_base()
                    .font_semibold()
                    .text_color(theme.foreground)
                    .child(format!("Selective HSL — {}", HSL_BAND_NAMES[band_idx])),
            )
            .child(swatch_row)
            .child(sh1)
            .child(sh2)
            .child(sh3)
            .child(div().w_full().h(px(1.)).bg(theme.border).my_0p5())
            .child(
                div()
                    .text_base()
                    .font_semibold()
                    .text_color(theme.foreground)
                    .child("Split Toning"),
            )
            .child(st1)
            .child(st2)
            .child(st3)
            .child(st4)
            .into_any_element()
    }

    #[inline(never)]
    fn render_finish_tone_look(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let rec = &self.kobo.finish_recipe;
        let builtins = builtin_look_presets();
        let active_note = rec.note.as_deref();
        let mut preset_list = div().w_full().flex().flex_col().gap_0p5();
        for (idx, preset) in builtins.into_iter().enumerate() {
            let pname = preset.name.clone();
            let psummary = preset.recipe.summary();
            let is_act = active_note.is_some_and(|n| n.eq_ignore_ascii_case(&pname));
            preset_list = preset_list.child(
                div()
                    .id(SharedString::from(format!("kobo-look-builtin-{idx}")))
                    .test_support()
                    .w_full()
                    .h(px(26.))
                    .px_2()
                    .rounded(px(3.))
                    .border_l_2()
                    .border_color(if is_act {
                        theme.primary
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .bg(if is_act {
                        theme.primary.opacity(0.12)
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(|s| s.bg(theme.list_hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.kobo_apply_look_preset(&preset, cx);
                    }))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_base()
                            .text_color(if is_act {
                                theme.primary
                            } else {
                                theme.foreground
                            })
                            .when(is_act, |d| d.font_semibold())
                            .child(pname),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_right()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .child(psummary),
                    ),
            );
        }
        for (idx, preset) in self.kobo.finish_user_presets.iter().cloned().enumerate() {
            let pname = preset.name.clone();
            let psummary = preset.recipe.summary();
            let is_act = active_note.is_some_and(|n| n.eq_ignore_ascii_case(&pname));
            preset_list = preset_list.child(
                div()
                    .id(SharedString::from(format!("kobo-look-user-{idx}")))
                    .test_support()
                    .w_full()
                    .h(px(26.))
                    .px_2()
                    .rounded(px(3.))
                    .border_l_2()
                    .border_color(if is_act {
                        theme.primary
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .bg(if is_act {
                        theme.primary.opacity(0.12)
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(|s| s.bg(theme.list_hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.kobo_apply_look_preset(&preset, cx);
                    }))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_base()
                            .text_color(if is_act {
                                theme.primary
                            } else {
                                theme.foreground
                            })
                            .child(pname),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_right()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .child(psummary),
                    ),
            );
        }

        let active_p = self.kobo.path.as_ref();
        let gallery_refs: Vec<(String, PathBuf)> = self
            .deck
            .items
            .iter()
            .filter(|it| Some(&it.path) != active_p)
            .take(5)
            .map(|it| {
                let nm = it
                    .path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("img")
                    .to_string();
                (nm, it.path.clone())
            })
            .collect();

        let lut_name = rec
            .lut_path
            .as_deref()
            .and_then(|p| Path::new(p).file_name().and_then(|s| s.to_str()))
            .unwrap_or("No .cube LUT loaded")
            .to_string();

        let lut_slider = rec.lut_path.is_some().then(|| {
            self.render_finish_slider_row(
                "kobo-lut-str",
                "LUT Strength",
                rec.lut_strength,
                0.0,
                1.0,
                0.05,
                1.0,
                format!("{:.0}%", rec.lut_strength * 100.0),
                |r, v| r.lut_strength = v,
                cx,
            )
        });
        let cm_slider = rec.color_match_stats.is_some().then(|| {
            self.render_finish_slider_row(
                "kobo-cm-str",
                "Match Strength",
                rec.color_match_strength,
                0.0,
                1.0,
                0.05,
                0.0,
                format!("{:.0}%", rec.color_match_strength * 100.0),
                |r, v| r.color_match_strength = v,
                cx,
            )
        });

        let mut col = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .text_base()
                    .font_semibold()
                    .text_color(theme.foreground)
                    .child("Look Presets"),
            )
            .child(preset_list)
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.kobo.finish_preset_name_input)
                                .id("kobo-preset-name-input")
                                .small()
                                .text_base(),
                        ),
                    )
                    .child(Self::render_ghost_icon_control(
                        "kobo-save-preset-btn",
                        IconName::Save,
                        false,
                        false,
                        "Save current color grade as a reusable Look Preset",
                        cx.listener(|this, _, window, cx| {
                            this.kobo_save_current_look_preset(window, cx);
                        }),
                        &theme,
                    )),
            )
            .child(div().w_full().h(px(1.)).bg(theme.border).my_0p5())
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_base()
                            .text_color(theme.foreground)
                            .truncate()
                            .child(format!("3D LUT: {lut_name}")),
                    )
                    .child(Self::render_ghost_icon_control(
                        "kobo-load-lut-btn",
                        IconName::FolderOpen,
                        false,
                        false,
                        "Load 3D .cube LUT file",
                        cx.listener(|this, _, _, cx| {
                            this.kobo_pick_cube_lut_file(cx);
                        }),
                        &theme,
                    ))
                    .when(rec.lut_path.is_some(), |row| {
                        row.child(Self::render_ghost_icon_control(
                            "kobo-clear-lut-btn",
                            IconName::X,
                            false,
                            false,
                            "Clear .cube LUT",
                            cx.listener(|this, _, _, cx| {
                                this.kobo.finish_recipe.lut_path = None;
                                this.kobo_recompute_finish_preview(cx);
                            }),
                            &theme,
                        ))
                    }),
            )
            .when_some(lut_slider, |c, s| c.child(s))
            .child(div().w_full().h(px(1.)).bg(theme.border).my_0p5())
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child("Gallery Color-Match"),
                    )
                    .when(rec.color_match_stats.is_some(), |row| {
                        row.child(Self::render_ghost_icon_control(
                            "kobo-clear-cm-btn",
                            IconName::X,
                            false,
                            false,
                            "Clear Color-Match reference",
                            cx.listener(|this, _, _, cx| {
                                this.kobo.finish_recipe.color_match_path = None;
                                this.kobo.finish_recipe.color_match_stats = None;
                                this.kobo.finish_recipe.color_match_strength = 0.0;
                                this.kobo_recompute_finish_preview(cx);
                            }),
                            &theme,
                        ))
                    }),
            );

        if !gallery_refs.is_empty() {
            let active_cm = rec.color_match_path.as_deref();
            let mut ref_list = div().w_full().flex().flex_col().gap_0p5();
            for (idx, (nm, rpath)) in gallery_refs.into_iter().enumerate() {
                let is_sel = active_cm.is_some_and(|p| p == rpath.to_string_lossy().as_ref());
                let tip_nm = nm.clone();
                let thumb_path = rpath.clone();
                ref_list = ref_list.child(
                    div()
                        .id(SharedString::from(format!("kobo-cm-ref-{idx}")))
                        .test_support()
                        .w_full()
                        .h(px(28.))
                        .px_1p5()
                        .rounded(px(3.))
                        .border_l_2()
                        .border_color(if is_sel {
                            theme.primary
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .bg(if is_sel {
                            theme.primary.opacity(0.12)
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .hover(|s| s.bg(theme.list_hover))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap_2()
                        .tooltip(move |window, cx| {
                            build_tooltip(format!("Match color grade from {tip_nm}"), window, cx)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.kobo_set_color_match_reference(rpath.clone(), cx);
                        }))
                        .child(
                            img(thumb_path)
                                .flex_shrink_0()
                                .w(px(22.))
                                .h(px(22.))
                                .rounded(px(2.))
                                .object_fit(gpui_kit::gpui::ObjectFit::Cover),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_base()
                                .text_color(if is_sel {
                                    theme.primary
                                } else {
                                    theme.foreground
                                })
                                .truncate()
                                .child(nm),
                        ),
                );
            }
            col = col.child(ref_list);
        }
        if let Some(s) = cm_slider {
            col = col.child(s);
        }
        col.into_any_element()
    }

    #[inline(never)]
    fn render_finish_detail_optics(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let rec = &self.kobo.finish_recipe;
        let s1 = self.render_finish_slider_row(
            "kobo-sl-clarity",
            "Clarity",
            rec.clarity,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", rec.clarity),
            |r, v| r.clarity = v,
            cx,
        );
        let s2 = self.render_finish_slider_row(
            "kobo-sl-sharp",
            "Sharpen (USM)",
            rec.sharpen_amount,
            0.0,
            100.0,
            2.0,
            0.0,
            format!("{:.0}", rec.sharpen_amount),
            |r, v| r.sharpen_amount = v,
            cx,
        );
        let s3 = self.render_finish_slider_row(
            "kobo-sl-sharp-r",
            "Sharpen Radius",
            rec.sharpen_radius,
            0.5,
            4.0,
            0.2,
            1.2,
            format!("{:.1} px", rec.sharpen_radius),
            |r, v| r.sharpen_radius = v,
            cx,
        );
        let s4 = self.render_finish_slider_row(
            "kobo-sl-dehaze",
            "Dehaze",
            rec.dehaze,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", rec.dehaze),
            |r, v| r.dehaze = v,
            cx,
        );
        let s5 = self.render_finish_slider_row(
            "kobo-sl-denoise",
            "Edge Denoise",
            rec.denoise,
            0.0,
            100.0,
            2.0,
            0.0,
            format!("{:.0}", rec.denoise),
            |r, v| r.denoise = v,
            cx,
        );
        let s6 = self.render_finish_slider_row(
            "kobo-sl-grain",
            "Film Grain",
            rec.grain_amount,
            0.0,
            100.0,
            2.0,
            0.0,
            format!("{:.0}", rec.grain_amount),
            |r, v| r.grain_amount = v,
            cx,
        );
        let s7 = self.render_finish_slider_row(
            "kobo-sl-grain-sz",
            "Grain Size",
            rec.grain_size,
            0.5,
            3.0,
            0.2,
            1.0,
            format!("{:.1}×", rec.grain_size),
            |r, v| r.grain_size = v,
            cx,
        );
        let s8 = self.render_finish_slider_row(
            "kobo-sl-vig",
            "Vignette",
            rec.vignette_amount,
            -100.0,
            100.0,
            2.0,
            0.0,
            format!("{:+.0}", rec.vignette_amount),
            |r, v| r.vignette_amount = v,
            cx,
        );

        let mut col = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(s1)
            .child(s2)
            .child(s3)
            .child(s4)
            .child(s5)
            .child(div().w_full().h(px(1.)).bg(theme.border).my(px(2.)))
            .child(s6)
            .child(s7)
            .child(s8);

        let matching_seam = self
            .kobo
            .last_inpaint_seam_mask
            .as_ref()
            .filter(|(img_p, mask_p)| self.kobo.path.as_ref() == Some(img_p) && mask_p.is_file())
            .map(|(_, m)| m.to_string_lossy().to_string());
        if let Some(seam_mask_str) = matching_seam {
            let cur_color = rec.seam_blend.as_ref().map(|s| s.color_strength).unwrap_or(0.0);
            let cur_grain = rec.seam_blend.as_ref().map(|s| s.grain_match).unwrap_or(0.0);
            let sm_a = seam_mask_str.clone();
            let seam_col_slider = self.render_kobo_slider_row_kind(
                "kobo-seam-col",
                "Color Blend",
                cur_color,
                0.0,
                1.0,
                0.05,
                0.0,
                format!("{:.0}%", cur_color * 100.0),
                KoboSliderDragKind::SeamColor {
                    mask_path: seam_mask_str.clone(),
                },
                cx,
            );
            let seam_grain_slider = self.render_kobo_slider_row_kind(
                "kobo-seam-grain",
                "Grain Match",
                cur_grain,
                0.0,
                1.0,
                0.05,
                0.0,
                format!("{:.0}%", cur_grain * 100.0),
                KoboSliderDragKind::SeamGrain {
                    mask_path: seam_mask_str,
                },
                cx,
            );
            col = col
                .child(div().w_full().h(px(1.)).bg(theme.border).my_0p5())
                .child(
                    div()
                        .id("kobo-seam-blend-section")
                        .test_support()
                        .p_2()
                        .rounded_md()
                        .bg(theme.primary.opacity(0.08))
                        .border_1()
                        .border_color(theme.primary.opacity(0.35))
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
                                        .gap_1()
                                        .child(
                                            Icon::new(IconName::Blend)
                                                .small()
                                                .text_color(theme.primary),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(theme.foreground)
                                                .child("Inpaint / Outpaint Seam Blend"),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("kobo-seam-auto-btn")
                                        .test_support()
                                        .h(px(24.))
                                        .px_2()
                                        .rounded(px(3.))
                                        .bg(theme.primary.opacity(0.16))
                                        .hover(|s| s.bg(theme.primary.opacity(0.24)))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_base()
                                        .font_medium()
                                        .text_color(theme.primary)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.kobo.finish_recipe.seam_blend =
                                                Some(SeamBlendSpec {
                                                    mask_path: sm_a.clone(),
                                                    color_strength: 0.75,
                                                    grain_match: 0.50,
                                                });
                                            this.kobo_recompute_finish_preview(cx);
                                        }))
                                        .child("Blend 75%"),
                                ),
                        )
                        .child(seam_col_slider)
                        .child(seam_grain_slider),
                );
        }
        col.into_any_element()
    }

    #[inline(never)]
    fn render_finish_geometry(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let rec = &self.kobo.finish_recipe;
        let has_img = self.kobo.path.is_some();
        let open_3d = self.kobo.transform_open_3d;
        let open_plane = self.kobo.transform_open_plane;
        let open_pins = self.kobo.transform_open_pins;
        let mod_3d = rec.straighten_deg.abs() > 1e-2
            || rec.keystone_v.abs() > 1e-2
            || rec.keystone_h.abs() > 1e-2;
        let mod_plane = (rec.scale_x - 1.0).abs() > 1e-3
            || (rec.scale_y - 1.0).abs() > 1e-3
            || rec.skew_x.abs() > 1e-2
            || rec.skew_y.abs() > 1e-2
            || rec.shift_x.abs() > 1e-3
            || rec.shift_y.abs() > 1e-3;
        let has_pins = rec.has_corner_pins();
        let scale_locked = rec.scale_locked;

        let s_roll = self.render_finish_slider_row(
            "kobo-sl-straighten",
            "Roll (Z)",
            rec.straighten_deg,
            -45.0,
            45.0,
            0.5,
            0.0,
            format!("{:+.1}°", rec.straighten_deg),
            |r, v| r.straighten_deg = v,
            cx,
        );
        let s_pitch = self.render_finish_slider_row(
            "kobo-sl-key-v",
            "Pitch (X)",
            rec.keystone_v,
            -45.0,
            45.0,
            0.5,
            0.0,
            format!("{:+.1}°", rec.keystone_v),
            |r, v| r.keystone_v = v,
            cx,
        );
        let s_yaw = self.render_finish_slider_row(
            "kobo-sl-key-h",
            "Yaw (Y)",
            rec.keystone_h,
            -45.0,
            45.0,
            0.5,
            0.0,
            format!("{:+.1}°", rec.keystone_h),
            |r, v| r.keystone_h = v,
            cx,
        );
        let s_scale_x = self.render_finish_slider_row(
            "kobo-sl-scale-x",
            if scale_locked { "Scale" } else { "Scale X" },
            rec.scale_x * 100.0,
            25.0,
            300.0,
            1.0,
            100.0,
            format!("{:.0}%", rec.scale_x * 100.0),
            |r, v| {
                let s = (v / 100.0).clamp(0.25, 3.0);
                r.scale_x = s;
                if r.scale_locked {
                    r.scale_y = s;
                }
                if s < 0.995 {
                    r.auto_crop_straighten = false;
                }
            },
            cx,
        );
        let s_scale_y = (!scale_locked).then(|| {
            self.render_finish_slider_row(
                "kobo-sl-scale-y",
                "Scale Y",
                rec.scale_y * 100.0,
                25.0,
                300.0,
                1.0,
                100.0,
                format!("{:.0}%", rec.scale_y * 100.0),
                |r, v| {
                    let s = (v / 100.0).clamp(0.25, 3.0);
                    r.scale_y = s;
                    if s < 0.995 {
                        r.auto_crop_straighten = false;
                    }
                },
                cx,
            )
        });
        let s_skew_x = self.render_finish_slider_row(
            "kobo-sl-skew-x",
            "Skew X",
            rec.skew_x,
            -45.0,
            45.0,
            0.5,
            0.0,
            format!("{:+.1}°", rec.skew_x),
            |r, v| r.skew_x = v,
            cx,
        );
        let s_skew_y = self.render_finish_slider_row(
            "kobo-sl-skew-y",
            "Skew Y",
            rec.skew_y,
            -45.0,
            45.0,
            0.5,
            0.0,
            format!("{:+.1}°", rec.skew_y),
            |r, v| r.skew_y = v,
            cx,
        );
        let s_shift_x = self.render_finish_slider_row(
            "kobo-sl-shift-x",
            "Shift X",
            rec.shift_x * 100.0,
            -100.0,
            100.0,
            1.0,
            0.0,
            format!("{:+.0}%", rec.shift_x * 100.0),
            |r, v| {
                r.shift_x = (v / 100.0).clamp(-1.0, 1.0);
                if r.shift_x.abs() > 1e-3 {
                    r.auto_crop_straighten = false;
                }
            },
            cx,
        );
        let s_shift_y = self.render_finish_slider_row(
            "kobo-sl-shift-y",
            "Shift Y",
            rec.shift_y * 100.0,
            -100.0,
            100.0,
            1.0,
            0.0,
            format!("{:+.0}%", rec.shift_y * 100.0),
            |r, v| {
                r.shift_y = (v / 100.0).clamp(-1.0, 1.0);
                if r.shift_y.abs() > 1e-3 {
                    r.auto_crop_straighten = false;
                }
            },
            cx,
        );

        let sec_hdr = |id: &'static str,
                       lbl: &'static str,
                       is_open: bool,
                       is_mod: bool,
                       toggle: fn(&mut KoboState),
                       cx: &mut Context<Self>| {
            let hover_bg = theme.list_hover;
            let fg_hover = theme.foreground;
            div()
                .id(id)
                .test_support()
                .w_full()
                .h(px(24.))
                .px_1()
                .border_b_1()
                .border_color(theme.border)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg).text_color(fg_hover))
                .flex()
                .items_center()
                .justify_between()
                .gap_1()
                .on_click(cx.listener(move |this, _, _, cx| {
                    toggle(&mut this.kobo);
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .min_w_0()
                        .child(
                            Icon::new(if is_open {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size(px(14.))
                            .text_color(if is_open {
                                theme.primary
                            } else {
                                theme.muted_foreground
                            }),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_semibold()
                                .text_color(if is_open || is_mod {
                                    theme.foreground
                                } else {
                                    theme.muted_foreground
                                })
                                .truncate()
                                .child(lbl),
                        ),
                )
                .when(is_mod, |row| {
                    row.child(
                        div()
                            .w(px(6.))
                            .h(px(6.))
                            .rounded_full()
                            .bg(theme.primary),
                    )
                })
        };

        let frame_tab = |id: &'static str,
                         lbl: &'static str,
                         active: bool,
                         auto_crop_val: bool,
                         tip: &'static str,
                         cx: &mut Context<Self>| {
            let hover_bg = if active {
                theme.primary.opacity(0.24)
            } else {
                theme.list_hover
            };
            div()
                .id(id)
                .test_support()
                .relative()
                .flex_1()
                .h(px(24.))
                .rounded(px(2.))
                .cursor_pointer()
                .bg(if active {
                    theme.primary.opacity(0.14)
                } else {
                    gpui_kit::transparent_black()
                })
                .hover(move |s| s.bg(hover_bg))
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
                .tooltip(move |window, cx| build_tooltip(tip, window, cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.kobo.finish_recipe.auto_crop_straighten = auto_crop_val;
                    this.kobo_recompute_finish_preview(cx);
                }))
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

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(3.))
            // Row 1: 90° Rotate · Flip · Auto Level
            .child(
                div()
                    .w_full()
                    .p(px(1.))
                    .rounded(px(2.))
                    .bg(theme.secondary.opacity(0.36))
                    .flex()
                    .items_center()
                    .gap_0p5()
                    .child(Self::render_ghost_icon_control(
                        "kobo-geom-rot-ccw",
                        IconName::RotateCcw,
                        false,
                        false,
                        "Rotate 90° Counter-Clockwise",
                        cx.listener(|this, _, _, cx| {
                            this.kobo.finish_recipe.rotate_90 =
                                (this.kobo.finish_recipe.rotate_90 + 3) % 4;
                            this.kobo_recompute_finish_preview(cx);
                        }),
                        &theme,
                    ))
                    .child(Self::render_ghost_icon_control(
                        "kobo-geom-rot-cw",
                        IconName::RotateCw,
                        false,
                        false,
                        "Rotate 90° Clockwise",
                        cx.listener(|this, _, _, cx| {
                            this.kobo.finish_recipe.rotate_90 =
                                (this.kobo.finish_recipe.rotate_90 + 1) % 4;
                            this.kobo_recompute_finish_preview(cx);
                        }),
                        &theme,
                    ))
                    .child(Self::render_ghost_icon_control(
                        "kobo-geom-flip-h",
                        IconName::FlipHorizontal2,
                        rec.flip_h,
                        false,
                        "Flip Horizontal",
                        cx.listener(|this, _, _, cx| {
                            this.kobo.finish_recipe.flip_h = !this.kobo.finish_recipe.flip_h;
                            this.kobo_recompute_finish_preview(cx);
                        }),
                        &theme,
                    ))
                    .child(Self::render_ghost_icon_control(
                        "kobo-geom-flip-v",
                        IconName::FlipVertical2,
                        rec.flip_v,
                        false,
                        "Flip Vertical",
                        cx.listener(|this, _, _, cx| {
                            this.kobo.finish_recipe.flip_v = !this.kobo.finish_recipe.flip_v;
                            this.kobo_recompute_finish_preview(cx);
                        }),
                        &theme,
                    ))
                    .child(div().w(px(1.)).h(px(16.)).bg(theme.border))
                    .child(
                        div()
                            .id("kobo-geom-auto-horizon")
                            .test_support()
                            .flex_1()
                            .h(px(24.))
                            .rounded(px(2.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_base()
                            .text_color(if has_img {
                                theme.foreground
                            } else {
                                theme.muted_foreground.opacity(0.45)
                            })
                            .when(has_img, |d| {
                                d.cursor_pointer()
                                    .hover(|s| s.bg(theme.list_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.kobo_auto_horizon(cx);
                                    }))
                            })
                            .tooltip(|window, cx| {
                                build_tooltip("Detect & level horizon automatically", window, cx)
                            })
                            .child("Auto Level"),
                    ),
            )
            // Row 2: Exposed corners framing toggle (`Auto-Crop` vs `Keep Transparent`)
            .child(
                div()
                    .w_full()
                    .p(px(2.))
                    .rounded(px(3.))
                    .bg(theme.secondary.opacity(0.40))
                    .flex()
                    .items_center()
                    .gap_0p5()
                    .child(frame_tab(
                        "kobo-transform-frame-autocrop",
                        "Auto-Crop",
                        rec.auto_crop_straighten,
                        true,
                        "Zoom smoothly into the largest clean rectangle with zero empty corners",
                        cx,
                    ))
                    .child(frame_tab(
                        "kobo-transform-frame-transparent",
                        "Keep Transparent",
                        !rec.auto_crop_straighten,
                        false,
                        "Preserve the full tilted/scaled plane with transparent alpha corners (ready for Outpaint)",
                        cx,
                    )),
            )
            // Section 1: 3D Orientation (Roll / Pitch / Yaw)
            .child(sec_hdr(
                "kobo-transform-sec-3d",
                "3D Orientation",
                open_3d,
                mod_3d,
                |k| k.transform_open_3d = !k.transform_open_3d,
                cx,
            ))
            .when(open_3d, |col| {
                col.child(s_roll).child(s_pitch).child(s_yaw)
            })
            // Section 2: Plane & Scale (Scale X/Y + Skew + Shift)
            .child(sec_hdr(
                "kobo-transform-sec-plane",
                "Plane & Scale",
                open_plane,
                mod_plane,
                |k| k.transform_open_plane = !k.transform_open_plane,
                cx,
            ))
            .when(open_plane, |col| {
                col.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().flex_1().min_w_0().child(s_scale_x))
                        .child(Self::render_ghost_icon_control(
                            "kobo-transform-scale-lock",
                            if scale_locked {
                                IconName::Lock
                            } else {
                                IconName::LockOpen
                            },
                            scale_locked,
                            false,
                            if scale_locked {
                                "Uniform Scale locked — click to unlock Scale X / Y independently"
                            } else {
                                "Scale X / Y unlocked — click to lock uniform scaling"
                            },
                            cx.listener(|this, _, _, cx| {
                                this.kobo.finish_recipe.scale_locked =
                                    !this.kobo.finish_recipe.scale_locked;
                                if this.kobo.finish_recipe.scale_locked {
                                    this.kobo.finish_recipe.scale_y =
                                        this.kobo.finish_recipe.scale_x;
                                    this.kobo_recompute_finish_preview(cx);
                                } else {
                                    cx.notify();
                                }
                            }),
                            &theme,
                        )),
                )
                .when_some(s_scale_y, |c, sy| c.child(sy))
                .child(s_skew_x)
                .child(s_skew_y)
                .child(s_shift_x)
                .child(s_shift_y)
            })
            // Section 3: 4-Corner Pin + Canvas Controls Cheat Hint
            .child(sec_hdr(
                "kobo-transform-sec-pins",
                "4-Corner Pin & Canvas",
                open_pins,
                has_pins,
                |k| k.transform_open_pins = !k.transform_open_pins,
                cx,
            ))
            .when(open_pins, |col| {
                col.child(
                    div()
                        .w_full()
                        .px_1p5()
                        .py_1()
                        .rounded(px(2.))
                        .bg(theme.secondary.opacity(0.32))
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child("Center puck: 3D Yaw/Pitch · Top knob: Roll · Corners: Scale (Ctrl = Free Pin) · Edges: Tilt (Shift = Skew) · Double-click handle to reset."),
                )
                .child(
                    Button::new("kobo-transform-reset-pins-btn")
                        .outline()
                        .large()
                        .h(px(24.))
                        .w_full()
                        .label("Reset 4-Corner Pins")
                        .disabled(!has_pins)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.kobo.finish_recipe.corner_offsets = [(0.0, 0.0); 4];
                            this.kobo_recompute_finish_preview(cx);
                        })),
                )
            })
            .into_any_element()
    }

    #[inline(never)]
    fn render_finish_retouch(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tool = self.kobo.tool;
        let alt_held = self.prompt.alt_held;
        let stroke_cnt = self.kobo.finish_recipe.retouch_strokes.len();
        let mode_info = match tool {
            KoboTool::CloneStamp => match self.kobo.retouch_clone_source {
                Some((sx, sy)) => format!("Source: ({sx:.0}, {sy:.0}) · Alt+Click to move"),
                None => "Alt+Click on canvas to sample Clone source".to_string(),
            },
            KoboTool::DodgeBurn => {
                if alt_held {
                    "Mode: − Burn (darken) · release Alt for Dodge".to_string()
                } else {
                    "Drag = + Dodge (brighten) · hold Alt = − Burn (darken)".to_string()
                }
            }
            KoboTool::SoftenSharpen => {
                if alt_held {
                    "Mode: − Soften (blur) · release Alt to Sharpen".to_string()
                } else {
                    "Drag = + Sharpen · hold Alt = − Soften (blur)".to_string()
                }
            }
            _ => format!(
                "Paint directly on canvas ({stroke_cnt} stroke{})",
                if stroke_cnt == 1 { "" } else { "s" }
            ),
        };
        let sz_slider = self.render_kobo_slider_row_kind(
            "kobo-retouch-sz",
            "Brush Size",
            self.kobo.retouch_radius_px,
            6.0,
            220.0,
            4.0,
            32.0,
            format!("{:.0} px", self.kobo.retouch_radius_px),
            KoboSliderDragKind::RetouchRadius,
            cx,
        );
        let str_slider = self.render_kobo_slider_row_kind(
            "kobo-retouch-str",
            "Strength",
            self.kobo.retouch_strength,
            0.05,
            1.0,
            0.05,
            0.45,
            format!("{:.0}%", self.kobo.retouch_strength * 100.0),
            KoboSliderDragKind::RetouchStrength,
            cx,
        );
        let hard_slider = self.render_kobo_slider_row_kind(
            "kobo-retouch-hard",
            "Hardness",
            self.kobo.retouch_hardness,
            0.0,
            0.98,
            0.05,
            0.35,
            format!("{:.0}%", self.kobo.retouch_hardness * 100.0),
            KoboSliderDragKind::RetouchHardness,
            cx,
        );
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(
                div()
                    .id("kobo-local-brush-mode-hint")
                    .test_support()
                    .px_1p5()
                    .py_1()
                    .rounded(px(2.))
                    .bg(if alt_held && tool != KoboTool::CloneStamp {
                        theme.primary.opacity(0.12)
                    } else {
                        theme.secondary.opacity(0.35)
                    })
                    .text_base()
                    .text_color(if alt_held && tool != KoboTool::CloneStamp {
                        theme.primary
                    } else {
                        theme.muted_foreground
                    })
                    .child(mode_info),
            )
            .child(sz_slider)
            .child(str_slider)
            .child(hard_slider)
            .child(
                Button::new("kobo-retouch-clear-btn")
                    .outline()
                    .large()
                    .h(px(24.))
                    .w_full()
                    .label(format!("Clear Strokes ({stroke_cnt})"))
                    .disabled(stroke_cnt == 0)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.kobo.finish_recipe.retouch_strokes.clear();
                        this.kobo.retouch_redo.clear();
                        this.kobo_recompute_finish_preview(cx);
                    })),
            )
            .into_any_element()
    }

    /// Floating Advanced Workflow Sliders Popover (`ActivePopover::KoboSliders`).
    #[inline(never)]
    pub(crate) fn render_kobo_sliders_popover(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let b = self.kobo.sliders_trigger_bounds.get();
        let bx: f32 = b.origin.x.into();
        let by: f32 = (b.origin.y + b.size.height + px(4.)).into();
        let bar_mode = self.layout.model_bar_mode;
        let is_create_bar = matches!(bar_mode, ModelBarMode::Comfy | ModelBarMode::ComfyPose);
        let is_edit_bar = bar_mode == ModelBarMode::ComfyEdit;
        let is_upscale_bar = bar_mode == ModelBarMode::ComfyUpscale;
        let keep_warm = self.comfy.keep_warm_enabled;

        div()
            .id("kobo-sliders-popover-backdrop")
            .test_support()
            .occlude()
            .absolute()
            .inset_0()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.kobo.sliders_popover_open = false;
                    this.kobo.focus_handle.focus(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("kobo-sliders-popover")
                    .test_support()
                    .occlude()
                    .absolute()
                    .left(px((bx - 220.0).max(16.0)))
                    .top(px(by.max(46.0)))
                    .w(px(360.))
                    .p_3()
                    .rounded_lg()
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .on_scroll(|_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child("Advanced Workflow Controls"),
                            )
                            .child(Self::render_ghost_icon_control(
                                "kobo-sliders-close-btn",
                                IconName::X,
                                false,
                                false,
                                "Close (Esc)",
                                cx.listener(|this, _, window, cx| {
                                    this.kobo.sliders_popover_open = false;
                                    this.kobo.focus_handle.focus(window, cx);
                                    cx.notify();
                                }),
                                &theme,
                            )),
                    )
                    // Steps + CFG row
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(Self::render_ghost_icon_control(
                                        "kobo-pop-steps-reset",
                                        IconName::Footprints,
                                        false,
                                        false,
                                        "Reset Steps to workflow default (✦)",
                                        cx.listener(|this, _, window, cx| {
                                            this.reset_comfy_steps(window, cx);
                                        }),
                                        &theme,
                                    ))
                                    .child(
                                        div().flex_1().child(
                                            Select::new(&self.comfy.steps_select)
                                                .id("kobo-pop-steps-select")
                                                .small()
                                                .text_base()
                                                .menu_width(self.select_menu_width(112.)),
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(Self::render_ghost_icon_control(
                                        "kobo-pop-cfg-reset",
                                        IconName::Gauge,
                                        false,
                                        false,
                                        "Reset CFG to workflow default (✦)",
                                        cx.listener(|this, _, window, cx| {
                                            this.reset_comfy_cfg(window, cx);
                                        }),
                                        &theme,
                                    ))
                                    .child(
                                        div().flex_1().child(
                                            Select::new(&self.comfy.cfg_select)
                                                .id("kobo-pop-cfg-select")
                                                .small()
                                                .text_base()
                                                .menu_width(self.select_menu_width(112.)),
                                        ),
                                    ),
                            ),
                    )
                    // Sampler + Scheduler row
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(Self::render_ghost_icon_control(
                                        "kobo-pop-sampler-reset",
                                        IconName::Shuffle,
                                        false,
                                        false,
                                        "Reset Sampler to workflow default (✦)",
                                        cx.listener(|this, _, _, cx| {
                                            this.reset_comfy_sampler(cx);
                                        }),
                                        &theme,
                                    ))
                                    .child(div().flex_1().child(self.render_picker_trigger(
                                        PickerKind::ComfySampler,
                                        "kobo-pop-sampler-select",
                                        AUTO_SYMBOL,
                                        false,
                                        cx,
                                    ))),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(Self::render_ghost_icon_control(
                                        "kobo-pop-sched-reset",
                                        IconName::Spline,
                                        false,
                                        false,
                                        "Reset Scheduler to workflow default (✦)",
                                        cx.listener(|this, _, _, cx| {
                                            this.reset_comfy_scheduler(cx);
                                        }),
                                        &theme,
                                    ))
                                    .child(div().flex_1().child(self.render_picker_trigger(
                                        PickerKind::ComfyScheduler,
                                        "kobo-pop-sched-select",
                                        AUTO_SYMBOL,
                                        false,
                                        cx,
                                    ))),
                            ),
                    )
                    .when(is_create_bar, |c| {
                        c.child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div().flex_1().child(self.render_picker_trigger(
                                        PickerKind::ComfyAspect,
                                        "kobo-pop-ar-select",
                                        AUTO_SYMBOL,
                                        false,
                                        cx,
                                    )),
                                )
                                .child(
                                    div().w(px(96.)).child(
                                        Select::new(&self.comfy.mp_select)
                                            .id("kobo-pop-mp-select")
                                            .small()
                                            .text_base()
                                            .menu_width(self.select_menu_width(116.)),
                                    ),
                                )
                                .child(
                                    div().w(px(72.)).child(
                                        Select::new(&self.comfy.batch_select)
                                            .id("kobo-pop-batch-select")
                                            .small()
                                            .text_base()
                                            .menu_width(self.select_menu_width(92.)),
                                    ),
                                ),
                        )
                    })
                    .when(is_edit_bar, |c| {
                        c.child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div().flex_1().child(self.render_picker_trigger(
                                        PickerKind::ComfyEditRes,
                                        "kobo-pop-edit-res-select",
                                        AUTO_SYMBOL,
                                        false,
                                        cx,
                                    )),
                                )
                                .child(
                                    div().w(px(72.)).child(
                                        Select::new(&self.comfy.batch_select)
                                            .id("kobo-pop-edit-batch-select")
                                            .small()
                                            .text_base()
                                            .menu_width(self.select_menu_width(92.)),
                                    ),
                                ),
                        )
                    })
                    .when(is_upscale_bar, |c| {
                        c.child(self.render_picker_trigger(
                            PickerKind::ComfyUpscaleScale,
                            "kobo-pop-upscale-select",
                            AUTO_SYMBOL,
                            false,
                            cx,
                        ))
                    })
                    .child(div().w_full().h(px(1.)).bg(theme.border))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .text_base()
                                    .text_color(theme.foreground)
                                    .child("Keep workflow loaded in Kōbō"),
                            )
                            .child(
                                Switch::new("kobo-keep-warm-switch")
                                    .checked(keep_warm)
                                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                        this.comfy.keep_warm_enabled = *checked;
                                        if !*checked {
                                            this.kobo_flush_warm_vram_if_needed(
                                                "Keep-Warm disabled",
                                                cx,
                                            );
                                        }
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// Floating Image Export Popover (`ActivePopover::KoboExport` — PNG/WebP/JPEG + Resize + Strip Metadata).
    #[inline(never)]
    pub(crate) fn render_kobo_export_popover(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let b = self.kobo.export_trigger_bounds.get();
        let bx: f32 = b.origin.x.into();
        let by: f32 = b.origin.y.into();
        let opts = &self.kobo.export_opts;
        let busy = self.kobo.export_busy;

        let fmt_seg = |id: &'static str, fmt: ImageExportFormat, lbl: &'static str, cx: &mut Context<Self>| {
            let active = opts.format == fmt;
            let hover_bg = if active {
                theme.primary.opacity(0.28)
            } else {
                theme.list_hover
            };
            let fg_hover = theme.foreground;
            div()
                .id(id)
                .test_support()
                .relative()
                .flex_1()
                .h(px(26.))
                .rounded(px(2.))
                .cursor_pointer()
                .bg(if active {
                    theme.primary.opacity(0.16)
                } else {
                    gpui_kit::transparent_black()
                })
                .hover(move |s| s.bg(hover_bg).text_color(fg_hover))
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
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.kobo.export_opts.format = fmt;
                    cx.notify();
                }))
                .child(lbl)
        };

        let edge_seg = |id: &'static str, edge: Option<u32>, lbl: &'static str, cx: &mut Context<Self>| {
            let active = opts.max_edge == edge;
            let hover_bg = if active {
                theme.primary.opacity(0.28)
            } else {
                theme.list_hover
            };
            let fg_hover = theme.foreground;
            div()
                .id(id)
                .test_support()
                .relative()
                .flex_1()
                .h(px(26.))
                .rounded(px(2.))
                .cursor_pointer()
                .bg(if active {
                    theme.primary.opacity(0.16)
                } else {
                    gpui_kit::transparent_black()
                })
                .hover(move |s| s.bg(hover_bg).text_color(fg_hover))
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
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.kobo.export_opts.max_edge = edge;
                    cx.notify();
                }))
                .child(lbl)
        };

        div()
            .id("kobo-export-popover-backdrop")
            .test_support()
            .occlude()
            .absolute()
            .inset_0()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.kobo.export_popover_open = false;
                    this.kobo.focus_handle.focus(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("kobo-export-popover")
                    .test_support()
                    .occlude()
                    .absolute()
                    .left(px((bx - 240.0).max(16.0)))
                    .top(px((by - 280.0).max(48.0)))
                    .w(px(340.))
                    .p_3()
                    .rounded_lg()
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .on_scroll(|_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child("Export Image"),
                            )
                            .child(Self::render_ghost_icon_control(
                                "kobo-export-close-btn",
                                IconName::X,
                                false,
                                false,
                                "Close (Esc)",
                                cx.listener(|this, _, window, cx| {
                                    this.kobo.export_popover_open = false;
                                    this.kobo.focus_handle.focus(window, cx);
                                    cx.notify();
                                }),
                                &theme,
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .p(px(2.))
                            .rounded(px(3.))
                            .bg(theme.secondary.opacity(0.36))
                            .flex()
                            .items_center()
                            .gap_0p5()
                            .child(fmt_seg("kobo-exp-png", ImageExportFormat::Png, "PNG", cx))
                            .child(fmt_seg("kobo-exp-webp", ImageExportFormat::WebP, "WebP", cx))
                            .child(fmt_seg("kobo-exp-jpg", ImageExportFormat::Jpeg, "JPEG", cx)),
                    )
                    .when(opts.format == ImageExportFormat::Jpeg, |c| {
                        let q = opts.quality;
                        c.child(self.render_kobo_slider_row_kind(
                            "kobo-exp-q",
                            "JPEG Quality",
                            q as f32,
                            40.0,
                            100.0,
                            5.0,
                            92.0,
                            format!("{q}%"),
                            KoboSliderDragKind::ExportQuality,
                            cx,
                        ))
                    })
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .text_color(theme.muted_foreground)
                                    .child("Max Edge Resize"),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .p(px(2.))
                                    .rounded(px(3.))
                                    .bg(theme.secondary.opacity(0.36))
                                    .flex()
                                    .items_center()
                                    .gap_0p5()
                                    .child(edge_seg("kobo-exp-e-nat", None, "Native", cx))
                                    .child(edge_seg("kobo-exp-e-2048", Some(2048), "2048", cx))
                                    .child(edge_seg("kobo-exp-e-1920", Some(1920), "1920", cx))
                                    .child(edge_seg("kobo-exp-e-1280", Some(1280), "1280", cx))
                                    .child(edge_seg("kobo-exp-e-1024", Some(1024), "1024", cx)),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_base()
                                    .text_color(theme.foreground)
                                    .child("Strip ComfyUI Metadata"),
                            )
                            .child(
                                Switch::new("kobo-exp-strip-meta")
                                    .checked(opts.strip_metadata)
                                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                        this.kobo.export_opts.strip_metadata = *checked;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        Button::new("kobo-export-confirm-btn")
                            .primary()
                            .large()
                            .h(px(30.))
                            .w_full()
                            .icon(Icon::new(IconName::Download))
                            .label(if busy { "Exporting…" } else { "Export Image" })
                            .disabled(busy || self.kobo.path.is_none())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.kobo_run_smart_export(window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    /// Centered formatted Markdown pop-out reader for Kōbō Vision Critique & Reverse Prompt
    /// (`ActivePopover::KoboVisionReader`). Fully occluded + scroll/click isolated + `Esc` dismisses.
    #[inline(never)]
    pub(crate) fn render_kobo_vision_reader_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let title = if self.kobo.vision_reader_title.is_empty() {
            SharedString::from("Vision Reader")
        } else {
            self.kobo.vision_reader_title.clone()
        };
        let filename = self.kobo.filename.clone();
        let copy_raw = self.kobo.vision_reader_raw.clone();

        div()
            .id("kobo-vision-reader-backdrop")
            .test_support()
            .occlude()
            .absolute()
            .inset_0()
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.kobo.vision_reader_open = false;
                    this.kobo.focus_handle.focus(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("kobo-vision-reader-modal")
                    .test_support()
                    .occlude()
                    .w(px(680.))
                    .max_w(px(760.))
                    .max_h(px(560.))
                    .rounded(px(3.))
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .on_scroll(|_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .h(px(34.))
                            .flex_shrink_0()
                            .px_3()
                            .bg(theme.title_bar)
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
                                    .gap_1p5()
                                    .child(
                                        Icon::new(IconName::Eye)
                                            .size(px(16.))
                                            .text_color(theme.primary),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child(title),
                                    )
                                    .when(!filename.is_empty(), |row| {
                                        row.child(
                                            div()
                                                .text_base()
                                                .text_color(theme.muted_foreground)
                                                .truncate()
                                                .child(format!("· {filename}")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(Self::render_ghost_icon_control(
                                        "kobo-vision-reader-copy-btn",
                                        IconName::Copy,
                                        false,
                                        copy_raw.is_empty(),
                                        "Copy Markdown to clipboard",
                                        cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                copy_raw.clone(),
                                            ));
                                            this.status_text = SharedString::from(
                                                "Copied Vision notes to clipboard",
                                            );
                                            cx.notify();
                                        }),
                                        &theme,
                                    ))
                                    .child(Self::render_ghost_icon_control(
                                        "kobo-vision-reader-chat-btn",
                                        IconName::MessageSquareText,
                                        false,
                                        self.kobo.path.is_none(),
                                        "Continue in Chat with this image",
                                        cx.listener(|this, _, window, cx| {
                                            this.kobo_vision_continue_in_chat(window, cx);
                                        }),
                                        &theme,
                                    ))
                                    .child(Self::render_ghost_icon_control(
                                        "kobo-vision-reader-close-btn",
                                        IconName::X,
                                        false,
                                        false,
                                        "Close (Esc)",
                                        cx.listener(|this, _, window, cx| {
                                            this.kobo.vision_reader_open = false;
                                            this.kobo.focus_handle.focus(window, cx);
                                            cx.notify();
                                        }),
                                        &theme,
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .id("kobo-vision-reader-scroll")
                            .test_support()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px_4()
                            .py_3()
                            .on_scroll(|_, _, cx| cx.stop_propagation())
                            .child(
                                TextView::new(&self.kobo.vision_reader_md)
                                    .style(compact_markdown_table_style(
                                        self.config.ui.font_size,
                                        None,
                                        cx,
                                    ))
                                    .selectable(true)
                                    .scrollable(false)
                                    .w_full(),
                            ),
                    ),
            )
            .into_any_element()
    }
}
