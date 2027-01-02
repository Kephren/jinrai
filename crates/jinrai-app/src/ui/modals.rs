use crate::*;

impl JinraiApp {
    fn modal_kind_slug(kind: ModalKind) -> &'static str {
        match kind {
            ModalKind::Workspace => "ws",
            ModalKind::Providers => "providers",
            ModalKind::Skills => "skills",
            ModalKind::Fonts => "fonts",
            ModalKind::Help => "help",
            ModalKind::About => "about",
            ModalKind::AiDrawer => "ai-drawer",
        }
    }

    /// Returns a draggable title-bar container (`flex_1`, `cursor_grab`) for moving a modal.
    /// Double-clicking resets the modal back to its centered default position and size.
    fn modal_drag_title_wrap(
        &self,
        kind: ModalKind,
        cx: &Context<Self>,
    ) -> impl ParentElement + Styled + IntoElement + use<> {
        let slug = Self::modal_kind_slug(kind);
        div()
            .id(SharedString::from(format!("modal-drag-hdr-{slug}")))
            .test_support()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_2()
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    this.start_modal_drag(kind, ModalDragMode::Move, ev, cx);
                    cx.stop_propagation();
                }),
            )
    }

    /// Applies unified movable offset, explicit/auto sizing, live bounds capture, pointer isolation,
    /// and 8-direction edge/corner resize handles to any floating modal panel.
    fn decorate_movable_resizable_modal<E>(
        &self,
        kind: ModalKind,
        panel: E,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<E>
    where
        E: ParentElement + Styled + InteractiveElement + IntoElement,
    {
        let rect = self.modal_rect(kind);
        let bounds_cell = self.modal_bounds_cell(kind);
        let slug = Self::modal_kind_slug(kind);
        let grip_col = cx.theme().muted_foreground.opacity(0.45);
        let start_edge = |mode: ModalDragMode| {
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                this.start_modal_drag(kind, mode, ev, cx);
                cx.stop_propagation();
            })
        };

        let sized_panel = panel
            .w_full()
            .min_h_0()
            .overflow_hidden()
            .when(rect.height.is_some(), |el| el.flex_1().h_full())
            .when(rect.height.is_none(), |el| el.flex_shrink(1.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                cx.stop_propagation();
            });

        div()
            .id(SharedString::from(format!("modal-frame-{slug}")))
            .relative()
            .left(px(rect.dx))
            .top(px(rect.dy))
            .w(px(rect.width))
            .max_w(gpui_kit::relative(0.94))
            .when_some(rect.height, |el, h| el.h(px(h)))
            .max_h(gpui_kit::relative(0.90))
            .min_h_0()
            .flex()
            .flex_col()
            .on_prepaint(move |b, _, _| bounds_cell.set(b))
            .child(sized_panel)
            // 4 edge resize strips
            .child(
                div()
                    .id(SharedString::from(format!("modal-resize-{slug}-top")))
                    .test_support()
                    .absolute()
                    .top_0()
                    .left(px(12.))
                    .right(px(12.))
                    .h(px(6.))
                    .cursor_row_resize()
                    .on_mouse_down(MouseButton::Left, start_edge(ModalDragMode::ResizeTop)),
            )
            .child(
                div()
                    .id(SharedString::from(format!("modal-resize-{slug}-bottom")))
                    .test_support()
                    .absolute()
                    .bottom_0()
                    .left(px(12.))
                    .right(px(12.))
                    .h(px(6.))
                    .cursor_row_resize()
                    .on_mouse_down(MouseButton::Left, start_edge(ModalDragMode::ResizeBottom)),
            )
            .child(
                div()
                    .id(SharedString::from(format!("modal-resize-{slug}-left")))
                    .test_support()
                    .absolute()
                    .top(px(12.))
                    .bottom(px(12.))
                    .left_0()
                    .w(px(6.))
                    .cursor_col_resize()
                    .on_mouse_down(MouseButton::Left, start_edge(ModalDragMode::ResizeLeft)),
            )
            .child(
                div()
                    .id(SharedString::from(format!("modal-resize-{slug}-right")))
                    .test_support()
                    .absolute()
                    .top(px(12.))
                    .bottom(px(12.))
                    .right_0()
                    .w(px(6.))
                    .cursor_col_resize()
                    .on_mouse_down(MouseButton::Left, start_edge(ModalDragMode::ResizeRight)),
            )
            // 4 corner resize grips
            .child(
                div()
                    .id(SharedString::from(format!("modal-resize-{slug}-tl")))
                    .test_support()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(12.))
                    .h(px(12.))
                    .cursor_nwse_resize()
                    .on_mouse_down(MouseButton::Left, start_edge(ModalDragMode::ResizeTopLeft)),
            )
            .child(
                div()
                    .id(SharedString::from(format!("modal-resize-{slug}-tr")))
                    .test_support()
                    .absolute()
                    .top_0()
                    .right_0()
                    .w(px(12.))
                    .h(px(12.))
                    .cursor_nesw_resize()
                    .on_mouse_down(MouseButton::Left, start_edge(ModalDragMode::ResizeTopRight)),
            )
            .child(
                div()
                    .id(SharedString::from(format!("modal-resize-{slug}-bl")))
                    .test_support()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .w(px(12.))
                    .h(px(12.))
                    .cursor_nesw_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        start_edge(ModalDragMode::ResizeBottomLeft),
                    ),
            )
            .child(
                div()
                    .id(SharedString::from(format!("modal-resize-{slug}-br")))
                    .test_support()
                    .absolute()
                    .bottom_0()
                    .right_0()
                    .w(px(14.))
                    .h(px(14.))
                    .cursor_nwse_resize()
                    .flex()
                    .items_end()
                    .justify_end()
                    .p(px(3.))
                    .on_mouse_down(
                        MouseButton::Left,
                        start_edge(ModalDragMode::ResizeBottomRight),
                    )
                    .child(
                        div()
                            .w(px(6.))
                            .h(px(6.))
                            .border_r_2()
                            .border_b_2()
                            .border_color(grip_col),
                    ),
            )
    }

    /// Unified floating searchable picker popup used by ALL searchable dropdowns (`Session` Alt+S,
    /// `Model` Alt+M, `WorkspaceDoc` Alt+F, and ComfyUI `Workflow`/`Aspect Ratio`/`Sampler`/`Scheduler`).
    /// Identical keyboard UX to History/Predictive/Slash: steals focus immediately on open, filters
    /// live as you type, navigates with ↑/↓, confirms with Enter/Tab/Click, dismisses with Esc/Click-outside.
    pub(crate) fn render_active_picker_overlay(
        &self,
        kind: PickerKind,
        vp_size: (f32, f32),
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let current_label = self.picker_display_label(kind);
        let bounds = self
            .overlays
            .active_picker_anchor_bounds
            .filter(|b| f32::from(b.size.width) > 1.0 && f32::from(b.size.height) > 1.0)
            .unwrap_or_else(|| {
                self.overlays
                    .picker_trigger_bounds
                    .get(&kind)
                    .map(|c| c.get())
                    .unwrap_or_default()
            });

        let total = self.overlays.picker_filtered.len();
        let count_hint = if total == self.overlays.picker_all_items.len() {
            format!("{total} • ↑↓ Enter/Tab Esc")
        } else {
            format!(
                "{total}/{} • ↑↓ Enter/Tab Esc",
                self.overlays.picker_all_items.len()
            )
        };

        let ui_font_px = self.config.ui.font_size.clamp(10.0, 28.0);
        let font_scale = (ui_font_px / 14.0).max(1.0);
        let char_px = ui_font_px * 0.58;
        let max_item_chars = self
            .overlays
            .picker_all_items
            .iter()
            .map(|s| s.chars().count())
            .max()
            .unwrap_or(0);
        let items_auto_w = if max_item_chars > 0 {
            (max_item_chars as f32 * char_px) + 88.0
        } else {
            0.0
        };
        let header_auto_w =
            ((kind.title().chars().count() + count_hint.chars().count()) as f32 * char_px) + 56.0;
        let placeholder_auto_w =
            (kind.search_placeholder().chars().count() as f32 * (ui_font_px * 0.52)) + 44.0;
        let max_vp_w = (vp_size.0 - 24.0).clamp(260.0, 1080.0);
        let max_vp_h = (vp_size.1 * 0.80).clamp(200.0, 680.0);
        let auto_w = f32::from(bounds.size.width)
            .max(kind.min_popup_width() * font_scale)
            .max(items_auto_w)
            .max(header_auto_w)
            .max(placeholder_auto_w.min(460.0 * font_scale))
            .clamp(280.0 * font_scale, 760.0)
            .min(max_vp_w);

        let is_gallery_ref_picker = matches!(
            kind,
            PickerKind::EditGalleryRef | PickerKind::PoseGalleryRef | PickerKind::VisionGalleryRef
        );
        let row_est_h = if is_gallery_ref_picker { 54.0 } else { 28.0 } * font_scale;
        let default_list_h = (if is_gallery_ref_picker { 340.0 } else { 280.0 } * font_scale)
            .clamp(220.0, 440.0)
            .min((max_vp_h - 92.0).max(120.0));
        let estimated_auto_h =
            (88.0 + (total.clamp(1, 7) as f32 * row_est_h)).clamp(200.0, default_list_h + 88.0);
        let custom_size = self.overlays.picker_custom_sizes.get(&kind).copied();
        let popup_w = custom_size.map(|(w, _)| w).unwrap_or(auto_w).min(max_vp_w);
        let custom_h = custom_size.map(|(_, h)| h.min(max_vp_h));

        let effective_opens_above = if bounds.size.width > px(0.) && bounds.size.height > px(0.) {
            let pop_h = custom_h.unwrap_or(estimated_auto_h);
            let space_above = f32::from(bounds.origin.y) - 8.0;
            let space_below = vp_size.1 - f32::from(bounds.bottom()) - 8.0;
            if kind.opens_above() {
                space_above >= pop_h || space_above >= space_below
            } else {
                space_below < pop_h && space_above > space_below
            }
        } else {
            kind.opens_above()
        };

        let (anchor_pos, anchor) = if bounds.size.width > px(0.) && bounds.size.height > px(0.) {
            let max_x = (vp_size.0 - popup_w - 8.0).max(8.0);
            let ax = px(f32::from(bounds.origin.x).clamp(8.0, max_x));
            if effective_opens_above {
                (
                    point(ax, (bounds.origin.y - px(4.)).max(px(8.))),
                    Anchor::BottomLeft,
                )
            } else {
                (
                    point(ax, bounds.bottom() + px(4.)),
                    Anchor::TopLeft,
                )
            }
        } else if effective_opens_above {
            (point(px(320.), px(520.)), Anchor::BottomLeft)
        } else {
            (point(px(140.), px(96.)), Anchor::TopLeft)
        };

        let mut rows = div()
            .id("jinrai-picker-list")
            .w_full()
            .flex()
            .flex_col()
            .gap_0p5()
            .when(custom_h.is_some(), |d| d.flex_1().min_h_0())
            .when(custom_h.is_none(), |d| d.max_h(px(default_list_h)))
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
            let already_staged_gallery: Vec<PathBuf> = if is_gallery_ref_picker {
                match kind {
                    PickerKind::EditGalleryRef => self.all_staged_edit_images(),
                    PickerKind::PoseGalleryRef => self.comfy.posing_source_images.clone(),
                    PickerKind::VisionGalleryRef => self.prompt.vision_images.clone(),
                    _ => Vec::new(),
                }
            } else {
                Vec::new()
            };
            for (idx, item) in self.overlays.picker_filtered.iter().enumerate() {
                let item = item.clone();
                let item_click = item.clone();
                let selected = idx == self.overlays.picker_selected_idx;
                let is_current = !current_label.is_empty()
                    && (item == current_label
                        || (kind == PickerKind::ComfyAspect
                            && compact_aspect_ratio_label(&item) == current_label.as_ref()));
                let is_online = self.is_picker_item_online_only(kind, item.as_ref());
                let is_locked_offline = is_online && !self.config.providers.global_online;
                let online_amber: Hsla = rgb(0xf59e0b).into();
                let row_bg = if is_locked_offline {
                    if selected {
                        theme.muted
                    } else {
                        theme.background
                    }
                } else if selected {
                    theme.primary
                } else {
                    theme.background
                };
                let text_fg = if is_locked_offline {
                    theme.muted_foreground.opacity(0.55)
                } else if selected {
                    theme.primary_foreground
                } else {
                    theme.foreground
                };
                let globe_color = if is_locked_offline {
                    theme.muted_foreground.opacity(0.55)
                } else if selected {
                    theme.primary_foreground
                } else {
                    online_amber
                };
                let online_tip = if is_locked_offline {
                    "Online-only — toggle Global Online ON (top-left) to use"
                } else {
                    "Online-only cloud model / remote server"
                };
                let mut row = div()
                    .id(SharedString::from(format!("picker-hit-{idx}")))
                    .test_support()
                    .flex_shrink_0()
                    .w_full()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(row_bg)
                    .hover(move |s| {
                        if is_locked_offline {
                            s.bg(theme.muted.opacity(0.65))
                        } else if selected {
                            s
                        } else {
                            s.bg(theme.list_hover)
                        }
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.arm_pointer_release_shield(cx);
                            this.confirm_picker_item(kind, item_click.clone(), window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.disarm_pointer_release_shield(cx);
                            cx.stop_propagation();
                        }),
                    );
                row = if is_locked_offline {
                    row.cursor_not_allowed()
                } else {
                    row.cursor_pointer()
                };
                let row_tip = if is_online {
                    SharedString::from(format!("{} — {online_tip}", item.as_ref()))
                } else {
                    item.clone()
                };
                row = row.tooltip(move |window, cx| {
                    build_tooltip(row_tip.as_ref(), window, cx)
                });
                if is_gallery_ref_picker {
                    let raw = item.as_ref().trim_start_matches("✓ ").trim();
                    let fname_key = raw.rsplit(" · ").next().unwrap_or(raw).trim();
                    let deck_hit = self
                        .deck
                        .items
                        .iter()
                        .find(|it| !it.in_trash && it.filename == fname_key && it.path.is_file());
                    let desc_hit = self
                        .prompt
                        .session_images
                        .iter()
                        .find(|d| d.filename == fname_key)
                        .or_else(|| find_session_image_by_hint(raw, &self.prompt.session_images));
                    let thumb_src: Option<PathBuf> = deck_hit
                        .map(|it| it.thumb_path.clone().unwrap_or_else(|| it.path.clone()))
                        .or_else(|| desc_hit.map(|d| PathBuf::from(&d.path)))
                        .filter(|p| p.is_file());
                    let staged = deck_hit
                        .is_some_and(|it| already_staged_gallery.contains(&it.path));
                    let alt_text = desc_hit
                        .map(|d| d.slug.clone())
                        .unwrap_or_else(|| fname_key.to_string());
                    let filename_str = deck_hit
                        .map(|it| it.filename.clone())
                        .or_else(|| desc_hit.map(|d| d.filename.clone()))
                        .unwrap_or_else(|| fname_key.to_string());
                    let meta_str = if let Some(d) = desc_hit {
                        match d.time_hhmm.as_deref() {
                            Some(ts) => format!("{} · {ts}", d.role),
                            None => d.role.clone(),
                        }
                    } else if let Some(it) = deck_hit
                        && !it.meta.workflow.is_empty()
                    {
                        it.meta.workflow.clone()
                    } else {
                        String::new()
                    };
                    let sub_fg = if selected {
                        theme.primary_foreground.opacity(0.82)
                    } else {
                        theme.muted_foreground
                    };
                    let mut g_row = row.py(px(4.0));
                    if let Some(tp) = thumb_src {
                        g_row = g_row.child(
                            img(tp)
                                .w(rems(2.75))
                                .h(rems(2.75))
                                .flex_shrink_0()
                                .rounded_sm()
                                .object_fit(gpui_kit::gpui::ObjectFit::Cover),
                        );
                    }
                    g_row = g_row.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .gap_0()
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id(SharedString::from(format!(
                                                "picker-gallery-alt-{idx}"
                                            )))
                                            .test_support()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_base()
                                            .line_height(relative(1.2))
                                            .font_medium()
                                            .text_color(text_fg)
                                            .child(alt_text),
                                    )
                                    .when(!meta_str.is_empty(), |r| {
                                        r.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_base()
                                                .line_height(relative(1.2))
                                                .text_color(sub_fg)
                                                .child(meta_str),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!(
                                        "picker-gallery-filename-{idx}"
                                    )))
                                    .test_support()
                                    .w_full()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_base()
                                    .line_height(relative(1.15))
                                    .text_color(sub_fg)
                                    .child(filename_str),
                            ),
                    );
                    if staged {
                        g_row = g_row.child(
                            Icon::new(IconName::Check)
                                .xsmall()
                                .text_color(text_fg),
                        );
                    }
                    rows = rows.child(g_row);
                } else {
                    rows = rows.child(
                        row.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_base()
                                .truncate()
                                .text_color(text_fg)
                                .child(item),
                        )
                        .when(is_online, |el| {
                            el.child(
                                div()
                                    .id(SharedString::from(format!("picker-online-icon-{idx}")))
                                    .test_support()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .child(
                                        Icon::new(IconName::Globe)
                                            .xsmall()
                                            .text_color(globe_color),
                                    ),
                            )
                        })
                        .when(is_current, |el| {
                            el.child(Icon::new(IconName::Check).xsmall().text_color(text_fg))
                        }),
                    );
                }
            }
        }

        let opens_above = effective_opens_above;
        let v_edge = if opens_above {
            LexiconResizeEdge::Top
        } else {
            LexiconResizeEdge::Bottom
        };
        let corner_edge = if opens_above {
            LexiconResizeEdge::TopRight
        } else {
            LexiconResizeEdge::BottomRight
        };
        let start_picker_drag = |edge: LexiconResizeEdge| {
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    this.overlays.picker_custom_sizes.remove(&kind);
                    this.overlays.popover_resize_drag = None;
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                let (w, h) = this
                    .overlays
                    .picker_custom_sizes
                    .get(&kind)
                    .copied()
                    .unwrap_or((popup_w, estimated_auto_h));
                this.overlays.popover_resize_drag =
                    Some((PopoverResizeKind::Picker(kind), edge, ev.position, w, h));
                cx.stop_propagation();
            })
        };

        let popup_card = div()
            .id("jinrai-picker-popup")
            .test_support()
            .relative()
            .occlude()
            .w(px(popup_w))
            .max_w(px(max_vp_w))
            .when_some(custom_h, |d, h| d.h(px(h)))
            .max_h(px(max_vp_h))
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
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.finish_popover_resize(cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_up(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                this.handle_popover_resize_move(ev, cx);
                cx.stop_propagation();
            }))
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_base()
                            .font_semibold()
                            .text_color(theme.primary)
                            .child(kind.title()),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(count_hint),
                    ),
            )
            .child(
                div().flex_shrink_0().w_full().child(
                    Input::new(&self.overlays.picker_search_input)
                        .id("picker-search-input")
                        .aria_label(kind.search_placeholder())
                        .text_base(),
                ),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .when(custom_h.is_some(), |d| d.flex_1().min_h_0().flex().flex_col())
                    .child(rows)
                    .child(Scrollbar::vertical(&self.overlays.picker_scroll)),
            )
            .child(
                div()
                    .id("picker-resize-right")
                    .test_support()
                    .absolute()
                    .top(if opens_above { px(12.) } else { px(0.) })
                    .bottom(if opens_above { px(0.) } else { px(12.) })
                    .right_0()
                    .w(px(6.))
                    .cursor_col_resize()
                    .on_mouse_down(MouseButton::Left, start_picker_drag(LexiconResizeEdge::Right)),
            )
            .child(
                div()
                    .id("picker-resize-v")
                    .test_support()
                    .absolute()
                    .when(opens_above, |d| d.top_0())
                    .when(!opens_above, |d| d.bottom_0())
                    .left_0()
                    .right(px(12.))
                    .h(px(6.))
                    .cursor_row_resize()
                    .on_mouse_down(MouseButton::Left, start_picker_drag(v_edge)),
            )
            .child(
                div()
                    .id("picker-resize-corner")
                    .test_support()
                    .absolute()
                    .when(opens_above, |d| d.top_0().cursor_nesw_resize())
                    .when(!opens_above, |d| d.bottom_0().cursor_nwse_resize())
                    .right_0()
                    .w(px(12.))
                    .h(px(12.))
                    .on_mouse_down(MouseButton::Left, start_picker_drag(corner_edge)),
            );

        deferred(
            div()
                .id("jinrai-picker-backdrop")
                .test_support()
                .absolute()
                .inset_0()
                .occlude()
                .cursor_default()
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                    this.handle_popover_resize_move(ev, cx);
                    cx.stop_propagation();
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.finish_popover_resize(cx);
                        this.arm_pointer_release_shield(cx);
                        this.close_picker(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, window, cx| {
                        this.finish_popover_resize(cx);
                        this.arm_pointer_release_shield(cx);
                        this.close_picker(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|this, _, window, cx| {
                        this.finish_popover_resize(cx);
                        this.arm_pointer_release_shield(cx);
                        this.close_picker(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.finish_popover_resize(cx);
                        this.disarm_pointer_release_shield(cx);
                        cx.stop_propagation();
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
                        .anchor(anchor)
                        .snap_to_window_with_margin(px(8.0))
                        .child(popup_card),
                ),
        )
        .with_priority(90)
    }


    pub(crate) fn render_history_popup(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let sess_name = self.active_session_name();
        let (pop_w, pop_h) = self.prompt.history_size;
        let mut list = div()
            .id("jinrai-history-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_0p5()
            .overflow_y_scroll()
            .track_scroll(&self.prompt.history_scroll)
            .pr_2p5();
        if self.prompt.history_matches.is_empty() {
            list = list.child(
                div()
                    .flex_shrink_0()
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
                let preview = if single_line.chars().count() > 160 {
                    format!("{}…", single_line.chars().take(159).collect::<String>())
                } else {
                    single_line
                };
                list = list.child(
                    div()
                        .id(SharedString::from(format!("hist-row-{idx}")))
                        .flex_shrink_0()
                        .w_full()
                        .px_2()
                        .py_0p5()
                        .gap_1p5()
                        .rounded_sm()
                        .bg(row_bg)
                        .hover(|s| {
                            if selected {
                                s
                            } else {
                                s.bg(theme.list_hover)
                            }
                        })
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .id(SharedString::from(format!("hist-hit-{idx}")))
                                .flex_1()
                                .min_w_0()
                                .py_0p5()
                                .cursor_pointer()
                                .text_base()
                                .text_color(text_fg)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        this.accept_history_item(idx, window, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(preview)
                                .test_support(),
                        )
                        .child(
                            Button::new(SharedString::from(format!("hist-del-{idx}")))
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::Flame))
                                .tooltip("Remove from prompt history (Shift+Del)")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.delete_history_item_at(idx, window, cx);
                                })),
                        ),
                );
            }
        }

        let ib = self.prompt.input.read(cx).input_bounds();
        let anchor_pos = point(ib.origin.x, (ib.origin.y - px(4.0)).max(px(8.0)));
        let start_hist_drag = |edge: LexiconResizeEdge| {
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    this.prompt.history_size = (560.0, 320.0);
                    this.overlays.popover_resize_drag = None;
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                let (w, h) = this.prompt.history_size;
                this.overlays.popover_resize_drag =
                    Some((PopoverResizeKind::History, edge, ev.position, w, h));
                cx.stop_propagation();
            })
        };

        let popup_card = div()
            .id("jinrai-history-popup")
            .test_support()
            .relative()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .w(px(pop_w))
            .max_w(gpui_kit::relative(0.94))
            .h(px(pop_h))
            .max_h(gpui_kit::relative(0.85))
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
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                cx.stop_propagation();
            })
            .child(
                div()
                    .flex_shrink_0()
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
                            .child(if self.prompt.history_matches.is_empty() {
                                "0 matches • Esc".to_string()
                            } else {
                                format!(
                                    "{}/{} • ↑/↓ • Enter",
                                    (self.prompt.history_selected_idx + 1)
                                        .min(self.prompt.history_matches.len()),
                                    self.prompt.history_matches.len()
                                )
                            }),
                    )
                    .when(!self.prompt.history.is_empty(), |row| {
                        row.child(
                            Button::new("history-clear-btn")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::Flame))
                                .tooltip("Clear all prompt history for this session")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.request_clear_prompt_history(window, cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("history-close")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip("Close (Esc)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.prompt.history_popup_open = false;
                                this.focus_after_overlay(window, cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(list)
                    .child(Scrollbar::vertical(&self.prompt.history_scroll)),
            )
            .child(
                div()
                    .id("history-resize-top")
                    .test_support()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right(px(12.))
                    .h(px(6.))
                    .cursor_row_resize()
                    .on_mouse_down(MouseButton::Left, start_hist_drag(LexiconResizeEdge::Top)),
            )
            .child(
                div()
                    .id("history-resize-right")
                    .test_support()
                    .absolute()
                    .top(px(12.))
                    .bottom_0()
                    .right_0()
                    .w(px(6.))
                    .cursor_col_resize()
                    .on_mouse_down(MouseButton::Left, start_hist_drag(LexiconResizeEdge::Right)),
            )
            .child(
                div()
                    .id("history-resize-tr")
                    .test_support()
                    .absolute()
                    .top_0()
                    .right_0()
                    .w(px(12.))
                    .h(px(12.))
                    .cursor_nesw_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        start_hist_drag(LexiconResizeEdge::TopRight),
                    ),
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


    pub(crate) fn render_predictive_popup(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (pop_w, pop_h) = self.prompt.predictive_size;
        let mut rows = div()
            .id("jinrai-predictive-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_0p5()
            .overflow_y_scroll()
            .track_scroll(&self.prompt.predictive_scroll)
            .pr_2p5();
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
            } else if item.source == SuggestionSource::Grammar
                || item.source == SuggestionSource::DocStructure
            {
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
            let tag = format!("[{}]", item.badge());

            rows = rows.child(
                div()
                    .id(SharedString::from(format!("pred-hit-{idx}")))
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

        let start_pred_drag = |edge: LexiconResizeEdge| {
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    this.prompt.predictive_size = (440.0, 320.0);
                    this.overlays.popover_resize_drag = None;
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                let (w, h) = this.prompt.predictive_size;
                this.overlays.popover_resize_drag =
                    Some((PopoverResizeKind::Predictive, edge, ev.position, w, h));
                cx.stop_propagation();
            })
        };

        let popup_card = div()
            .id("jinrai-predictive-popup")
            .test_support()
            .relative()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .w(px(pop_w))
            .max_w(gpui_kit::relative(0.94))
            .h(px(pop_h))
            .max_h(gpui_kit::relative(0.85))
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
                    if !this.prompt.input.focus_handle(cx).is_focused(window) {
                        this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    }
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                cx.stop_propagation();
            })
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(Icon::new(IconName::Wand).xsmall().text_color(theme.primary))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.primary)
                                    .child(format!(
                                        "Suggestions ({}/{})",
                                        (self.prompt.predictive_selected_idx + 1)
                                            .min(self.prompt.predictive_items.len()),
                                        self.prompt.predictive_items.len()
                                    )),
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
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Close predictive menu (Esc)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.prompt.predictive_popup_open = false;
                                        this.prompt.predictive_items.clear();
                                        this.focus_after_overlay(window, cx);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(rows)
                    .child(Scrollbar::vertical(&self.prompt.predictive_scroll)),
            )
            .child(
                div()
                    .id("pred-resize-top")
                    .test_support()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right(px(12.))
                    .h(px(6.))
                    .cursor_row_resize()
                    .on_mouse_down(MouseButton::Left, start_pred_drag(LexiconResizeEdge::Top)),
            )
            .child(
                div()
                    .id("pred-resize-right")
                    .test_support()
                    .absolute()
                    .top(px(12.))
                    .bottom_0()
                    .right_0()
                    .w(px(6.))
                    .cursor_col_resize()
                    .on_mouse_down(MouseButton::Left, start_pred_drag(LexiconResizeEdge::Right)),
            )
            .child(
                div()
                    .id("pred-resize-tr")
                    .test_support()
                    .absolute()
                    .top_0()
                    .right_0()
                    .w(px(12.))
                    .h(px(12.))
                    .cursor_nesw_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        start_pred_drag(LexiconResizeEdge::TopRight),
                    ),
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


    /// Clean floating Workspace Modal (Alt+W / top-bar Workspace button) — never clutters Column 2!
    pub(crate) fn render_workspace_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let approval_btn = Button::new("ws-mode-approval")
            .large().h(px(28.)).px_2()
            .icon(Icon::new(IconName::ShieldCheck))
            .label("Approval / Diff")
            .tooltip(sc_hint("Review inline diff before writing LLM edits (Alt+Y / Alt+N)"))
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

        let ws_resized_h = self.modal_rect(ModalKind::Workspace).height.is_some();
        let mut file_rows = div()
            .id("ws-modal-files")
            .w_full()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_0p5()
            .when(!ws_resized_h, |d| d.max_h(px(240.)))
            .overflow_y_scroll()
            .track_scroll(&self.workspace.panel_scroll)
            .pr_3();
        let in_trash_view = self.workspace.trash_view && self.workspace.dir.is_some();
        if self.workspace.dir.is_none() {
            file_rows = file_rows.child(
                div()
                    .px_2()
                    .py_2()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child("Click Browse… to pick a local folder (Markdown, text, JSON, YAML, TOML, CSV) for this session."),
            );
        } else if in_trash_view {
            if self.workspace.trash_items.is_empty() {
                file_rows = file_rows.child(
                    div()
                        .px_2()
                        .py_2()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child("Workspace Trash is empty."),
                );
            } else {
                for (idx, item) in self.workspace.trash_items.iter().enumerate() {
                    let rel_lbl = item.orig_rel.clone();
                    let rel_ctx = item.orig_rel.clone();
                    let rel_del = item.orig_rel.clone();
                    let tp_ctx = item.trash_path.clone();
                    let tp_restore = item.trash_path.clone();
                    let tp_del = item.trash_path.clone();
                    file_rows = file_rows.child(
                        div()
                            .id(SharedString::from(format!("ws-trash-row-{idx}")))
                            .test_support()
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .hover(|s| s.bg(theme.accent.opacity(0.4)))
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                    this.open_workspace_context_menu(
                                        rel_ctx.clone(),
                                        Some(tp_ctx.clone()),
                                        ev.position,
                                        window,
                                        cx,
                                    );
                                    cx.stop_propagation();
                                }),
                            )
                            .child(
                                Icon::new(IconName::Trash)
                                    .small()
                                    .text_color(theme.muted_foreground),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_base()
                                    .text_color(theme.foreground)
                                    .child(format!(
                                        "{rel_lbl} (~{} tk)",
                                        format_compact_tokens(item.est_tokens)
                                    )),
                            )
                            .child(
                                Button::new(SharedString::from(format!("ws-trash-restore-{idx}")))
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::RotateCcw))
                                    .tooltip("Restore from Trash")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.restore_workspace_trash_item(
                                            &tp_restore,
                                            Some(window),
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("ws-trash-delete-{idx}")))
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Flame))
                                    .tooltip("Delete Permanently")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.delete_workspace_trash_item(&tp_del, &rel_del, cx);
                                    })),
                            ),
                    );
                }
            }
        } else if self.workspace.files.is_empty() {
            file_rows = file_rows.child(
                div()
                    .px_2()
                    .py_2()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child("Empty workspace — create a file below or via /new-file <file.md>."),
            );
        } else {
            let active_rel = self.workspace.active_doc.as_deref().unwrap_or("");
            for (idx, entry) in self.workspace.files.iter().take(24).enumerate() {
                let rel_open = entry.rel.clone();
                let rel_ctx = entry.rel.clone();
                let rel_tag = entry.rel.clone();
                let rel_edit = entry.rel.clone();
                let rel_trash = entry.rel.clone();
                let is_active = entry.rel == active_rel;
                let open_btn = Button::new(SharedString::from(format!("ws-file-open-{idx}")))
                    .large().h(px(28.)).px_2()
                    .w_full()
                    .label(format!(
                        "{} (~{} tk)",
                        entry.rel,
                        format_compact_tokens(entry.est_tokens)
                    ))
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
                        .id(SharedString::from(format!("ws-file-row-{idx}")))
                        .test_support()
                        .flex()
                        .items_center()
                        .gap_1()
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                this.open_workspace_context_menu(
                                    rel_ctx.clone(),
                                    None,
                                    ev.position,
                                    window,
                                    cx,
                                );
                                cx.stop_propagation();
                            }),
                        )
                        .child(div().flex_1().min_w_0().child(open_btn))
                        .child(
                            Button::new(SharedString::from(format!("ws-file-tag-{idx}")))
                                .outline()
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
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::FilePen))
                                .tooltip(sc_hint("Yank document into Prompt (Alt+E)"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.workspace.panel_open = false;
                                    this.start_edit_ws_file_in_prompt(
                                        Some(rel_edit.clone()),
                                        window,
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("ws-file-trash-{idx}")))
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::Trash))
                                .tooltip("Move to Trash")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.trash_workspace_file_by_rel(
                                        &rel_trash,
                                        Some(window),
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
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.workspace.panel_open = false;
                    this.focus_after_overlay(window, cx);
                    cx.notify();
                }),
            )
            .child(
                self.decorate_movable_resizable_modal(
                    ModalKind::Workspace,
                    div()
                        .id("jinrai-ws-panel")
                        .p_4()
                        .gap_3()
                        .flex()
                        .flex_col()
                        .rounded_lg()
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .shadow_lg()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    self.modal_drag_title_wrap(ModalKind::Workspace, cx)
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
                                                .truncate()
                                                .child(format!(
                                                    "Session Workspace — {}",
                                                    self.active_session_name()
                                                )),
                                        ),
                                )
                                .child(
                                    Button::new("ws-modal-close")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::X))
                                        .tooltip("Close (Esc)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.workspace.panel_open = false;
                                            this.focus_after_overlay(window, cx);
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
                                let target_path = default_session_workspace_dir_in(
                                    &self.resolved_workspaces_root(),
                                    &self.active_session_name(),
                                );
                                let create_tip = format!(
                                    "Create starter workspace at {} with example.md",
                                    target_path.display()
                                );
                                let btn = Button::new("ws-create-session-btn")
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::FolderPlus))
                                    .label("Create")
                                    .tooltip(compact_tooltip(&create_tip))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.create_default_session_workspace(window, cx);
                                    }));
                                if self.workspace.dir.is_none() {
                                    btn.primary()
                                } else {
                                    btn.outline()
                                }
                            })
                            .child(
                                Button::new("ws-browse-btn")
                                    .outline()
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::FolderOpen))
                                    .label("Browse…")
                                    .tooltip("Pick a folder in native OS dialog (includes New Folder)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.browse_workspace_folder(window, cx);
                                    })),
                            )
                            .when(self.workspace.dir.is_some(), |el| {
                                el.child(
                                    Button::new("ws-open-folder-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::ExternalLink))
                                        .tooltip("Open Workspace folder in system file manager")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(ref dir) = this.workspace.dir {
                                                open_external_target(&dir.to_string_lossy());
                                                this.status_text = SharedString::from(format!(
                                                    "Opened {}",
                                                    dir.display()
                                                ));
                                                cx.notify();
                                            }
                                        })),
                                )
                                .child(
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
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_base()
                                            .text_color(theme.muted_foreground)
                                            .child(if in_trash_view {
                                                format!("{} in Trash", self.workspace.trash_count)
                                            } else {
                                                format!("{} files", self.workspace.files.len())
                                            }),
                                    )
                                    .when(self.workspace.dir.is_some(), |row| {
                                        let trash_lbl = if self.workspace.trash_count > 0 {
                                            format!("Trash ({})", self.workspace.trash_count)
                                        } else {
                                            "Trash".to_string()
                                        };
                                        let trash_btn = Button::new("ws-trash-toggle-btn")
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .icon(Icon::new(IconName::Trash))
                                            .label(trash_lbl)
                                            .tooltip(if in_trash_view {
                                                "Back to Workspace files"
                                            } else {
                                                "View recoverable Workspace Trash (.jinrai-trash/)"
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.workspace.trash_view =
                                                    !this.workspace.trash_view;
                                                this.workspace.empty_trash_confirm = false;
                                                this.refresh_workspace_files();
                                                cx.notify();
                                            }));
                                        let trash_btn = if in_trash_view {
                                            trash_btn.primary()
                                        } else {
                                            trash_btn.outline()
                                        };
                                        row.child(trash_btn).when(
                                            in_trash_view && self.workspace.trash_count > 0,
                                            |r| {
                                                let empty_btn = Button::new("ws-empty-trash-btn")
                                                    .large()
                                                    .h(px(28.))
                                                    .px_2()
                                                    .icon(Icon::new(IconName::Flame))
                                                    .label(if self.workspace.empty_trash_confirm {
                                                        "Confirm Empty"
                                                    } else {
                                                        "Empty Trash"
                                                    })
                                                    .tooltip("Permanently delete all files in Workspace Trash")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        if this.workspace.empty_trash_confirm {
                                                            this.empty_workspace_trash_confirmed(cx);
                                                        } else {
                                                            this.workspace.empty_trash_confirm =
                                                                true;
                                                            cx.notify();
                                                        }
                                                    }));
                                                r.child(if self.workspace.empty_trash_confirm {
                                                    empty_btn.danger()
                                                } else {
                                                    empty_btn.outline()
                                                })
                                            },
                                        )
                                    }),
                            ),
                    )
                    .when(self.workspace.dir.is_some() && !in_trash_view, |el| {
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
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(file_rows)
                            .child(Scrollbar::vertical(&self.workspace.panel_scroll)),
                    )
                    .test_support(),
                    cx,
                ),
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
            sc_hint("No external providers configured yet — you can add OpenAI, OpenRouter, Anthropic, Gemini, or remote ComfyUI in Providers (Alt+A).")
        } else {
            format!("Configured external endpoints: {}", ext_list.join(" • "))
        };

        div()
            .id("jinrai-global-online-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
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
                                "Privacy notice: When you select an external provider, your prompts, conversation history, and active workspace document excerpts will be sent to that provider outside your local network. (Per-session Search /search-web & /search-picture remains independent.)",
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
                                    .tooltip("Keep Global Online OFF (Esc)\nBlock all external network requests")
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
                                    .tooltip("Enable cloud LLMs, remote ComfyUI servers, and Online web search")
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
        let theme = cx.theme().clone();
        let global_on = self.config.providers.global_online;
        let online_amber: Hsla = rgb(0xf59e0b).into();
        let is_llm_tab = self.llm.providers_modal_tab == ProvidersModalTab::Llm;
        let is_comfy_tab = self.llm.providers_modal_tab == ProvidersModalTab::ComfyUi;
        let is_comfy_edit_tab = self.llm.providers_modal_tab == ProvidersModalTab::ComfyEdit;
        let is_comfy_pose_tab = self.llm.providers_modal_tab == ProvidersModalTab::ComfyPose;
        let is_comfy_inpaint_tab = self.llm.providers_modal_tab == ProvidersModalTab::ComfyInpaint;
        let is_comfy_cutout_tab = self.llm.providers_modal_tab == ProvidersModalTab::ComfyCutout;
        let is_comfy_upscale_tab = self.llm.providers_modal_tab == ProvidersModalTab::ComfyUpscale;
        let is_semantic_tab = self.llm.providers_modal_tab == ProvidersModalTab::Semantic;

        let wf_dir_label = self
            .comfy.workflows_dir
            .as_ref()
            .map(|p| display_tilde_path(p))
            .unwrap_or_else(|| display_config_subpath("comfy-workflows"));


        div()
            .id("jinrai-comfy-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.save_comfy_settings(true, cx);
                    this.focus_after_overlay(window, cx);
                }),
            )
            .child(
                self.decorate_movable_resizable_modal(
                    ModalKind::Providers,
                    div()
                        .id("jinrai-comfy-panel")
                        .p_3p5()
                        .gap_2()
                        .flex()
                        .flex_col()
                        .rounded_lg()
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .shadow_lg()
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    self.modal_drag_title_wrap(ModalKind::Providers, cx)
                                        .child(
                                            Icon::new(IconName::PlugZap)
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
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::X))
                                        .tooltip("Save & Close (Esc)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.save_comfy_settings(true, cx);
                                            this.focus_after_overlay(window, cx);
                                        })),
                                ),
                        )
                    .child(self.render_providers_modal_tab_bar(cx))
                    .child({
                        let (tab_heading, tab_desc) = match self.llm.providers_modal_tab {
                            ProvidersModalTab::Llm => (
                                "Chat · LLM & Vision Providers",
                                "Conversation, writing, Workspace edits, and Vision",
                            ),
                            ProvidersModalTab::ComfyUi => (
                                "Kōbō · ComfyUI Server & Create",
                                "Powers /create-image, /draw-image, and Re-render",
                            ),
                            ProvidersModalTab::ComfyEdit => (
                                "Kōbō · ComfyUI Edit (1–4 refs)",
                                "Powers /edit-image and multi-reference Image Edit",
                            ),
                            ProvidersModalTab::ComfyPose => (
                                "Kōbō · ComfyUI Pose",
                                "Powers /pose-image and Pose Subject",
                            ),
                            ProvidersModalTab::ComfyInpaint => (
                                "Kōbō · ComfyUI Inpaint & Outpaint",
                                "Powers /inpaint-image, /outpaint-image, and Kōbō Mask/Outpaint canvas",
                            ),
                            ProvidersModalTab::ComfyCutout => (
                                "Kōbō · ComfyUI Background Cutout",
                                "Powers /cutout-image for transparent subject cutouts (BiRefNet / RMBG)",
                            ),
                            ProvidersModalTab::ComfyUpscale => (
                                "Kōbō · ComfyUI Upscale",
                                "Powers /upscale-image and Upscale",
                            ),
                            ProvidersModalTab::Semantic => (
                                "Semantic · Offline Local Search",
                                "Offline meaning search across sessions & Workspace",
                            ),
                        };
                        div()
                            .id("providers-modal-tab-subtitle")
                            .test_support()
                            .flex_shrink_0()
                            .flex()
                            .flex_wrap()
                            .items_baseline()
                            .gap_x_2()
                            .gap_y_0p5()
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child(tab_heading),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .text_color(theme.muted_foreground)
                                    .child(format!("— {tab_desc}")),
                            )
                    })
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .id("jinrai-providers-body-scroll")
                                    .test_support()
                                    .flex_1()
                                    .when(
                                        is_comfy_tab
                                            || is_comfy_edit_tab
                                            || is_comfy_pose_tab
                                            || is_comfy_inpaint_tab
                                            || is_comfy_cutout_tab
                                            || is_comfy_upscale_tab,
                                        |el| {
                                            let drop_primary = theme.primary;
                                            el.drag_over::<ExternalPaths>(move |style, _, _, _| {
                                                style
                                                    .border_2()
                                                    .border_color(drop_primary)
                                                    .bg(drop_primary.opacity(0.08))
                                            })
                                            .on_drop::<ExternalPaths>(cx.listener(
                                                |this, paths: &ExternalPaths, _, cx| {
                                                    this.import_comfy_workflow_paths(
                                                        paths.paths(),
                                                        cx,
                                                    );
                                                },
                                            ))
                                        },
                                    )
                                    .min_h_0()
                                    .w_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.llm.providers_scroll)
                                    .pr_3()
                                    .pb_2()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                    .when(is_llm_tab, |el| {
                        el.child(self.render_providers_llm_tab(cx))
                    })
                    .when(is_comfy_tab, |el| {
                        el.child(self.render_providers_comfy_create_tab(&wf_dir_label, cx))
                    })
                    .when(is_comfy_edit_tab, |el| {
                        el.child(self.render_providers_comfy_edit_tab(&wf_dir_label, cx))
                    })
                    .when(is_comfy_pose_tab, |el| {
                        el.child(self.render_providers_comfy_pose_tab(&wf_dir_label, cx))
                    })
                    .when(is_comfy_upscale_tab, |el| {
                        el.child(self.render_providers_comfy_upscale_tab(&wf_dir_label, cx))
                    })
                    .when(is_comfy_inpaint_tab, |el| {
                        el.child(self.render_providers_comfy_inpaint_tab(cx))
                    })
                    .when(is_comfy_cutout_tab, |el| {
                        el.child(self.render_providers_comfy_cutout_tab(cx))
                    })
                    .when(is_semantic_tab, |el| {
                        el.child(self.render_semantic_settings_card(cx))
                    }),
                            )
                            .child(Scrollbar::vertical(&self.llm.providers_scroll)),
                    )
                    .when(is_llm_tab, |el| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_between()
                                .pt_1p5()
                                .border_t_1()
                                .border_color(theme.border)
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
                                                .tooltip("Verify connection and fetch available models from this provider")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.test_edited_provider_connection(cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("provider-use-btn")
                                                .outline()
                                                .large().h(px(28.)).px_2()
                                                .label("Use in Session")
                                                .tooltip("Save and activate this provider for the current session")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.save_current_provider_edit(cx);
                                                    let eid = this.llm.provider_edit_id.clone();
                                                    this.switch_active_session_provider(&eid, cx);
                                                })),
                                        ),
                                )
                                .child(
                                    Button::new("provider-save-close")
                                        .primary()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::Check))
                                        .label("Save")
                                        .tooltip("Save provider configuration and close modal (Esc)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.save_comfy_settings(true, cx);
                                        })),
                                ),
                        )
                    })
                    .when(!is_llm_tab, |el| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_end()
                                .pt_1p5()
                                .border_t_1()
                                .border_color(theme.border)
                                .child(
                                    Button::new("comfy-save-close")
                                        .primary()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::Check))
                                        .label(if is_semantic_tab { "Done" } else { "Save" })
                                        .tooltip(if is_semantic_tab {
                                            "Close modal (Semantic Search settings save automatically, Esc)"
                                        } else {
                                            "Save ComfyUI settings and close modal (Esc)"
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.save_comfy_settings(true, cx);
                                            this.focus_after_overlay(window, cx);
                                        })),
                                ),
                        )
                    })
                    .test_support(),
                    cx,
                ),
            )
    }

    #[inline(never)]
    fn render_providers_modal_tab_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let is_llm_tab = self.llm.providers_modal_tab == ProvidersModalTab::Llm;
        let is_comfy_tab = self.llm.providers_modal_tab == ProvidersModalTab::ComfyUi;
        let is_comfy_edit_tab = self.llm.providers_modal_tab == ProvidersModalTab::ComfyEdit;
        let is_comfy_pose_tab = self.llm.providers_modal_tab == ProvidersModalTab::ComfyPose;
        let is_comfy_inpaint_tab = self.llm.providers_modal_tab == ProvidersModalTab::ComfyInpaint;
        let is_comfy_cutout_tab = self.llm.providers_modal_tab == ProvidersModalTab::ComfyCutout;
        let is_comfy_upscale_tab = self.llm.providers_modal_tab == ProvidersModalTab::ComfyUpscale;
        let is_semantic_tab = self.llm.providers_modal_tab == ProvidersModalTab::Semantic;
        (
        div()
            .id("providers-modal-tab-bar")
            .test_support()
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .pb_1p5()
            .border_b_1()
            .border_color(theme.border)
            .child({
                let b = Button::new("providers-tab-llm")
                    .large().h(px(28.)).px_2()
                    .icon(Icon::new(IconName::MessageSquareText))
                    .label("Chat")
                    .tooltip(sc_hint("Chat & Vision Providers (LLM): Ollama, llama-server, LM Studio, OpenAI, Anthropic, Gemini & OpenRouter (Alt+A)"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.llm.providers_modal_tab = ProvidersModalTab::Llm;
                        this.llm.providers_scroll.set_offset(point(px(0.), px(0.)));
                        let eid = this.llm.provider_edit_id.clone();
                        this.load_provider_into_editor(&eid, window, cx);
                        this.start_provider_discovery(DiscoveryTargetKind::Llm, false, cx);
                    }));
                if is_llm_tab { b.primary() } else { b.outline() }
            })
            .child(div().w(px(1.)).h(px(18.)).bg(theme.border).mx_0p5())
            .child(
                div()
                    .id("providers-tab-studio-group")
                    .test_support()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_shrink_0()
                            .pr_0p5()
                            .text_base()
                            .font_medium()
                            .text_color(theme.muted_foreground)
                            .child("Kōbō (ComfyUI):"),
                    )
                    .child({
                        let b = Button::new("providers-tab-comfy")
                            .large().h(px(28.)).px_2()
                            .icon(Icon::new(IconName::Paintbrush))
                            .label("Create")
                            .tooltip(sc_hint("Kōbō · ComfyUI Servers & Image Create workflows (Alt+G)\nServers, limits, workflows & output folder"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_current_provider_edit(cx);
                                if matches!(
                                    this.llm.providers_modal_tab,
                                    ProvidersModalTab::ComfyEdit
                                        | ProvidersModalTab::ComfyPose
                                        | ProvidersModalTab::ComfyInpaint
                                        | ProvidersModalTab::ComfyCutout
                                        | ProvidersModalTab::ComfyUpscale
                                ) {
                                    this.persist_active_comfy_workflow_profile();
                                }
                                this.llm.providers_modal_tab = ProvidersModalTab::ComfyUi;
                                this.llm.providers_scroll.set_offset(point(px(0.), px(0.)));
                                this.reload_comfy_workflows(cx);
                                this.apply_active_comfy_workflow_profile();
                                this.start_provider_discovery(DiscoveryTargetKind::ComfyUi, false, cx);
                            }));
                        if is_comfy_tab { b.primary() } else { b.outline() }
                    })
                    .child({
                        let b = Button::new("providers-tab-comfy-edit")
                            .large().h(px(28.)).px_2()
                            .icon(Icon::new(IconName::Pencil))
                            .label("Edit")
                            .tooltip("Kōbō · ComfyUI Image Edit workflows (1–4 refs)\ne.g. Qwen-Image-Edit, resolution & defaults")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_current_provider_edit(cx);
                                if matches!(
                                    this.llm.providers_modal_tab,
                                    ProvidersModalTab::ComfyUi
                                        | ProvidersModalTab::ComfyPose
                                        | ProvidersModalTab::ComfyInpaint
                                        | ProvidersModalTab::ComfyCutout
                                        | ProvidersModalTab::ComfyUpscale
                                ) {
                                    this.persist_active_comfy_workflow_profile();
                                }
                                this.llm.providers_modal_tab = ProvidersModalTab::ComfyEdit;
                                this.llm.providers_scroll.set_offset(point(px(0.), px(0.)));
                                this.reload_comfy_workflows(cx);
                                this.apply_active_comfy_workflow_profile();
                            }));
                        if is_comfy_edit_tab { b.primary() } else { b.outline() }
                    })
                    .child({
                        let b = Button::new("providers-tab-comfy-pose")
                            .large().h(px(28.)).px_2()
                            .icon(pose_icon())
                            .label("Pose")
                            .tooltip("Kōbō · ComfyUI Image Pose workflows\ne.g. Qwen-Pose ({SUBJECT}), aspect, MP & defaults")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_current_provider_edit(cx);
                                if matches!(
                                    this.llm.providers_modal_tab,
                                    ProvidersModalTab::ComfyUi
                                        | ProvidersModalTab::ComfyEdit
                                        | ProvidersModalTab::ComfyInpaint
                                        | ProvidersModalTab::ComfyCutout
                                        | ProvidersModalTab::ComfyUpscale
                                ) {
                                    this.persist_active_comfy_workflow_profile();
                                }
                                this.llm.providers_modal_tab = ProvidersModalTab::ComfyPose;
                                this.llm.providers_scroll.set_offset(point(px(0.), px(0.)));
                                this.reload_comfy_workflows(cx);
                                this.apply_active_comfy_workflow_profile();
                            }));
                        if is_comfy_pose_tab { b.primary() } else { b.outline() }
                    })
                    .child({
                        let b = Button::new("providers-tab-comfy-inpaint")
                            .large().h(px(28.)).px_2()
                            .icon(Icon::new(IconName::Brush))
                            .label("Inpaint")
                            .tooltip("Kōbō · ComfyUI Image Inpaint, Outpaint & Erase workflows\ne.g. SDXL Fooocus Inpaint, LaMa Object Removal & masked fill defaults")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_current_provider_edit(cx);
                                if matches!(
                                    this.llm.providers_modal_tab,
                                    ProvidersModalTab::ComfyUi
                                        | ProvidersModalTab::ComfyEdit
                                        | ProvidersModalTab::ComfyPose
                                        | ProvidersModalTab::ComfyCutout
                                        | ProvidersModalTab::ComfyUpscale
                                ) {
                                    this.persist_active_comfy_workflow_profile();
                                }
                                this.llm.providers_modal_tab = ProvidersModalTab::ComfyInpaint;
                                this.llm.providers_scroll.set_offset(point(px(0.), px(0.)));
                                this.reload_comfy_workflows(cx);
                                this.apply_active_comfy_workflow_profile();
                            }));
                        if is_comfy_inpaint_tab { b.primary() } else { b.outline() }
                    })
                    .child({
                        let b = Button::new("providers-tab-comfy-cutout")
                            .large().h(px(28.)).px_2()
                            .icon(Icon::new(IconName::Scissors))
                            .label("Cutout")
                            .tooltip("Kōbō · ComfyUI Background Removal / Transparent Cutout workflows\ne.g. BiRefNet, RMBG-2.0")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_current_provider_edit(cx);
                                if matches!(
                                    this.llm.providers_modal_tab,
                                    ProvidersModalTab::ComfyUi
                                        | ProvidersModalTab::ComfyEdit
                                        | ProvidersModalTab::ComfyPose
                                        | ProvidersModalTab::ComfyInpaint
                                        | ProvidersModalTab::ComfyUpscale
                                ) {
                                    this.persist_active_comfy_workflow_profile();
                                }
                                this.llm.providers_modal_tab = ProvidersModalTab::ComfyCutout;
                                this.llm.providers_scroll.set_offset(point(px(0.), px(0.)));
                                this.reload_comfy_workflows(cx);
                                this.apply_active_comfy_workflow_profile();
                            }));
                        if is_comfy_cutout_tab { b.primary() } else { b.outline() }
                    })
                    .child({
                        let b = Button::new("providers-tab-comfy-upscale")
                            .large().h(px(28.)).px_2()
                            .icon(Icon::new(IconName::Scaling))
                            .label("Upscale")
                            .tooltip("Kōbō · ComfyUI Image Upscale workflows\ne.g. SeedVR2, Hybrid Upscale & scale defaults")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_current_provider_edit(cx);
                                if matches!(
                                    this.llm.providers_modal_tab,
                                    ProvidersModalTab::ComfyUi
                                        | ProvidersModalTab::ComfyEdit
                                        | ProvidersModalTab::ComfyPose
                                        | ProvidersModalTab::ComfyInpaint
                                        | ProvidersModalTab::ComfyCutout
                                ) {
                                    this.persist_active_comfy_workflow_profile();
                                }
                                this.llm.providers_modal_tab = ProvidersModalTab::ComfyUpscale;
                                this.llm.providers_scroll.set_offset(point(px(0.), px(0.)));
                                this.reload_comfy_workflows(cx);
                                this.apply_active_comfy_workflow_profile();
                            }));
                        if is_comfy_upscale_tab { b.primary() } else { b.outline() }
                    }),
            )
            .child(div().w(px(1.)).h(px(18.)).bg(theme.border).mx_0p5())
            .child({
                let b = Button::new("providers-tab-semantic")
                    .large().h(px(28.)).px_2()
                    .icon(Icon::new(IconName::Search))
                    .label("Semantic")
                    .tooltip("Offline Semantic Search & local search indexes")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.save_current_provider_edit(cx);
                        this.llm.providers_modal_tab = ProvidersModalTab::Semantic;
                        this.llm.providers_scroll.set_offset(point(px(0.), px(0.)));
                        this.refresh_semantic_index_stats(cx);
                    }));
                if is_semantic_tab { b.primary() } else { b.outline() }
            })
        ).into_any_element()
    }

    #[inline(never)]
    fn render_providers_llm_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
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
        let prov_timeout_trigger = self.render_picker_trigger(
            PickerKind::ProviderTimeout,
            "provider-timeout-select",
            "Auto",
            true,
            cx,
        );
        let online_amber: Hsla = rgb(0xf59e0b).into();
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
        let secrets_hint = self
            .llm.secrets_path
            .as_ref()
            .map(|p| display_tilde_path(p))
            .unwrap_or_else(|| display_config_subpath("secrets.toml"));
        let edited_prov_obj = self
            .config
            .providers
            .find_by_id(&self.llm.provider_edit_id)
            .cloned()
            .unwrap_or_else(|| self.active_llm_provider());
        let standard_cloud = is_standard_cloud_preset(&edited_prov_obj);
        let show_advanced = !standard_cloud || self.llm.provider_advanced_open;
        let setup_guide = provider_setup_guide(&edited_prov_obj);
        let live_key_val = self.llm.provider_key_input.read(cx).value().to_string();
        let key_mismatch =
            detect_api_key_provider_mismatch(&edited_prov_obj, &live_key_val);
        let llm_idx = self
            .config
            .providers
            .llm
            .iter()
            .position(|p| p.id == self.llm.provider_edit_id)
            .unwrap_or(0);
        let llm_count = self.config.providers.llm.len();
        let is_default_llm =
            self.config.providers.default_llm_id == self.llm.provider_edit_id;
        let _ = &secrets_hint;
        div().flex().flex_col().gap_2p5().child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .w(px(108.))
                        .flex_shrink_0()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child("Provider"),
                )
                .child(div().flex_1().min_w_0().child(prov_profile_trigger))
                .child(
                    Button::new("provider-move-up-btn")
                        .outline()
                        .xsmall()
                        .disabled(llm_idx == 0)
                        .icon(Icon::new(IconName::ChevronUp))
                        .tooltip("Move provider up in list")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.move_edited_llm_provider(-1, cx);
                        })),
                )
                .child(
                    Button::new("provider-move-down-btn")
                        .outline()
                        .xsmall()
                        .disabled(llm_idx + 1 >= llm_count)
                        .icon(Icon::new(IconName::ChevronDown))
                        .tooltip("Move provider down in list")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.move_edited_llm_provider(1, cx);
                        })),
                )
                .child({
                    let btn = Button::new("provider-default-btn")
                        .xsmall()
                        .icon(Icon::new(if is_default_llm {
                            IconName::StarFill
                        } else {
                            IconName::Star
                        }))
                        .tooltip(if is_default_llm {
                            "Default LLM provider for new sessions"
                        } else {
                            "Set as default LLM provider for new sessions"
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_edited_llm_as_default(cx);
                        }));
                    if is_default_llm { btn.primary() } else { btn.outline() }
                })
                .child(div().w(px(144.)).child(prov_add_preset_trigger))
                .child(
                    Button::new("provider-delete-btn")
                        .danger()
                        .large().h(px(28.)).px_2()
                        .icon(Icon::new(IconName::Flame))
                        .label("Delete")
                        .tooltip("Permanently delete this provider profile")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.request_delete_edited_provider(cx);
                        })),
                ),
        )
        .child(
            div()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(theme.secondary.opacity(0.65))
                .border_1()
                .border_color(theme.border.opacity(0.8))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_base()
                        .text_color(theme.foreground.opacity(0.9))
                        .child(setup_guide),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .px_2()
                        .py_0p5()
                        .rounded_sm()
                        .text_base()
                        .bg(theme.background)
                        .text_color(if edited_is_local {
                            theme.primary
                        } else {
                            online_amber
                        })
                        .child(if edited_is_local {
                            "Local / LAN"
                        } else {
                            "Cloud"
                        }),
                ),
        )
        .when(
            matches!(edited_auth_kind, BrowserAuthKind::OpenRouterPkce),
            |el2| {
                el2.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(108.))
                                .flex_shrink_0()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Quick Sign-In"),
                        )
                        .child(
                            Button::new("provider-browser-signin-btn")
                                .primary()
                                .large().h(px(28.)).px_2()
                                .icon(Icon::new(if self.llm.provider_oauth_in_flight {
                                    IconName::X
                                } else {
                                    IconName::Globe
                                }))
                                .label(if self.llm.provider_oauth_in_flight {
                                    "Cancel Sign-In"
                                } else {
                                    "Sign in with OpenRouter"
                                })
                                .tooltip("Connect your OpenRouter account in one click via browser")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_provider_browser_auth(cx);
                                })),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("or paste an API key below"),
                        ),
                )
            },
        )
        .when(edited_prov_obj.protocol != LlmProtocol::Ollama, |el2| {
            el2.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .w(px(108.))
                            .flex_shrink_0()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child("API Key"),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.llm.provider_key_input)
                                .id("provider-key-input")
                                .aria_label("Provider API Key")
                                .text_base(),
                        ),
                    )
                    .child(
                        Button::new("provider-key-paste-btn")
                            .outline()
                            .large().h(px(28.)).px_2()
                            .label("Paste")
                            .tooltip("Paste API key from clipboard\nTrims extra spaces and quotes")
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(clip) = cx.read_from_clipboard()
                                    && let Some(txt) = clip.text()
                                {
                                    let clean = txt
                                        .trim()
                                        .trim_matches(['"', '\''])
                                        .to_string();
                                    this.llm.provider_key_input.update(cx, |inp, cx| {
                                        inp.set_value(clean, window, cx);
                                    });
                                    cx.notify();
                                }
                            })),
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
                            .tooltip("Toggle API key visibility")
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
                                .outline()
                                .large().h(px(28.)).px_2()
                                .icon(Icon::new(IconName::ExternalLink))
                                .label("Get Key")
                                .tooltip("Open this provider's API key page in your browser")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_provider_console_keys(cx);
                                })),
                        )
                    }),
            )
        })
        .when_some(key_mismatch, |el2, (target_id, target_name)| {
            let move_key = live_key_val.clone();
            el2.child(
                div()
                    .id("provider-key-mismatch-banner")
                    .test_support()
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .bg(online_amber.opacity(0.14))
                    .border_1()
                    .border_color(online_amber.opacity(0.6))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.foreground)
                            .child(format!(
                                "That key looks like {target_name} rather than {}.",
                                edited_prov_obj.name
                            )),
                    )
                    .child(
                        Button::new("provider-key-mismatch-switch")
                            .primary()
                            .large().h(px(28.)).px_2()
                            .label(format!("Move to {target_name}"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.switch_provider_to_suggested_preset(
                                    target_id,
                                    move_key.clone(),
                                    window,
                                    cx,
                                );
                            })),
                    ),
            )
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .w(px(108.))
                        .flex_shrink_0()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child("Timeout"),
                )
                .child(div().w(px(164.)).flex_shrink_0().child(prov_timeout_trigger))
                .child(
                    Button::new("provider-timeout-dec")
                        .outline()
                        .large()
                        .h(px(28.))
                        .px_2()
                        .label("−")
                        .tooltip("Decrease timeout to previous preset")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let eid = this.llm.provider_edit_id.clone();
                            if let Some(p) = this.config.providers.find_by_id_mut(&eid) {
                                let auto_def = p.default_timeout_secs();
                                p.timeout_secs = step_timeout_preset(
                                    p.timeout_secs,
                                    auto_def,
                                    LLM_TIMEOUT_PRESETS,
                                    -1,
                                );
                            }
                            this.persist_config();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("provider-timeout-inc")
                        .outline()
                        .large()
                        .h(px(28.))
                        .px_2()
                        .label("+")
                        .tooltip("Increase timeout to next preset (up to Unlimited)")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let eid = this.llm.provider_edit_id.clone();
                            if let Some(p) = this.config.providers.find_by_id_mut(&eid) {
                                let auto_def = p.default_timeout_secs();
                                p.timeout_secs = step_timeout_preset(
                                    p.timeout_secs,
                                    auto_def,
                                    LLM_TIMEOUT_PRESETS,
                                    1,
                                );
                            }
                            this.persist_config();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child("Per-chunk stream & request"),
                ),
        )
        .when(standard_cloud, |el2| {
            el2.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .id("provider-advanced-toggle")
                            .test_support()
                            .cursor_pointer()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .hover(|s| s.text_color(theme.foreground))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.llm.provider_advanced_open =
                                        !this.llm.provider_advanced_open;
                                    cx.notify();
                                    cx.stop_propagation();
                                }),
                            )
                            .child(if show_advanced {
                                "▾ Advanced settings (Name, Endpoint, OAuth)"
                            } else {
                                "▸ Advanced settings (Name, Endpoint, OAuth)"
                            }),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child("Keys stay private on this device"),
                    ),
            )
        })
        .when(show_advanced, |el2| {
            el2.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .w(px(108.))
                            .flex_shrink_0()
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
                    .gap_1p5()
                    .child(
                        div()
                            .w(px(108.))
                            .flex_shrink_0()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child("Protocol"),
                    )
                    .child(div().flex_1().min_w_0().child(prov_protocol_trigger)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .w(px(108.))
                            .flex_shrink_0()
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
                    .when(edited_is_local, |row| {
                        let subnet_prefix = self
                            .llm
                            .local_subnet
                            .as_ref()
                            .map(|s| s.prefix.clone());
                        row.child(
                            Button::new("provider-host-local-btn")
                                .outline()
                                .large()
                                .h(px(28.))
                                .px_2()
                                .label("localhost")
                                .tooltip("Set host to 127.0.0.1 while keeping port & path")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply_host_to_edited_llm_url(
                                        "127.0.0.1",
                                        window,
                                        cx,
                                    );
                                })),
                        )
                        .when_some(subnet_prefix, |r, prefix| {
                            let lbl = format!("LAN ({prefix}…)");
                            r.child(
                                Button::new("provider-host-lan-btn")
                                    .outline()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .label(lbl)
                                    .tooltip(format!(
                                        "Prefill local LAN subnet ({prefix})\nKeeps port & path"
                                    ))
                                    .on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            this.apply_host_to_edited_llm_url(
                                                &prefix,
                                                window,
                                                cx,
                                            );
                                        },
                                    )),
                            )
                        })
                    }),
            )
            .when(
                matches!(edited_auth_kind, BrowserAuthKind::GoogleOAuth2Pkce),
                |el3| {
                    el3.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(108.))
                                    .flex_shrink_0()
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
                                    .w(px(108.))
                                    .flex_shrink_0()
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
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(108.))
                                    .flex_shrink_0()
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
                                    } else if edited_oauth_connected {
                                        "Re-authenticate"
                                    } else {
                                        "Sign in with Google"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_provider_browser_auth(cx);
                                    })),
                            )
                            .when(edited_oauth_connected, |row| {
                                row.child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(theme.primary)
                                        .child("Connected ✓"),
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
                            }),
                    )
                },
            )
        })
        .when_some(self.llm.provider_preflight.clone(), |el2, report| {
            let billing_url = report.billing_url;
            let console_url = report.console_url;
            let install_hint = report.local_install_hint;
            let any_failed = report.steps.iter().any(|s| s.ok == Some(false));
            let mut card = div()
                .id("provider-preflight-card")
                .test_support()
                .p_2()
                .rounded_md()
                .bg(theme.secondary)
                .border_1()
                .border_color(if any_failed {
                    theme.danger.opacity(0.55)
                } else {
                    theme.primary.opacity(0.55)
                })
                .flex()
                .flex_col()
                .gap_1();
            for step in report.steps {
                let (glyph, col) = match step.ok {
                    Some(true) => ("✓", theme.success),
                    Some(false) => ("✕", theme.danger),
                    None => ("○", theme.muted_foreground),
                };
                card = card.child(
                    div()
                        .flex()
                        .items_start()
                        .gap_2()
                        .child(
                            div()
                                .w(px(14.))
                                .flex_shrink_0()
                                .font_semibold()
                                .text_base()
                                .text_color(col)
                                .child(glyph),
                        )
                        .child(
                            div()
                                .w(px(136.))
                                .flex_shrink_0()
                                .font_semibold()
                                .text_base()
                                .text_color(theme.foreground)
                                .child(step.label),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_base()
                                .text_color(if step.ok == Some(false) {
                                    theme.foreground
                                } else {
                                    theme.muted_foreground
                                })
                                .child(step.detail),
                        ),
                );
            }
            if report.needs_online_unlock
                || (any_failed && (console_url.is_some() || billing_url.is_some() || install_hint.is_some()))
            {
                let mut actions = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .pt_1();
                if report.needs_online_unlock {
                    actions = actions.child(
                        Button::new("provider-unlock-and-test-btn")
                            .primary()
                            .large().h(px(28.)).px_2()
                            .icon(Icon::new(IconName::Globe))
                            .label("Unlock Global Online & Test")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.unlock_online_and_test_provider(cx);
                            })),
                    );
                } else {
                    if let Some(url) = console_url {
                        actions = actions.child(
                            Button::new("provider-preflight-keys-btn")
                                .outline()
                                .large().h(px(28.)).px_2()
                                .icon(Icon::new(IconName::ExternalLink))
                                .label("Open API Keys")
                                .on_click(cx.listener(move |_, _, _, _| {
                                    open_external_target(url);
                                })),
                        );
                    }
                    if let Some(url) = billing_url {
                        actions = actions.child(
                            Button::new("provider-preflight-billing-btn")
                                .outline()
                                .large().h(px(28.)).px_2()
                                .icon(Icon::new(IconName::ExternalLink))
                                .label("Open Billing")
                                .on_click(cx.listener(move |_, _, _, _| {
                                    open_external_target(url);
                                })),
                        );
                    }
                    if let Some(url) = install_hint {
                        actions = actions.child(
                            Button::new("provider-preflight-ollama-btn")
                                .outline()
                                .large().h(px(28.)).px_2()
                                .icon(Icon::new(IconName::ExternalLink))
                                .label("Download Ollama")
                                .on_click(cx.listener(move |_, _, _, _| {
                                    open_external_target(url);
                                })),
                        );
                    }
                }
                card = card.child(actions);
            }
            el2.child(card)
        })
        .when(
            self.llm.provider_preflight.is_none()
                && !self.llm.provider_test_status.is_empty(),
            |el2| {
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
            },
        )
        .child(self.render_provider_discovery_card(DiscoveryTargetKind::Llm, cx))
        .into_any_element()
    }

    #[inline(never)]
    fn render_providers_comfy_create_tab(&self, wf_dir_label: &str, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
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
        let comfy_timeout_trigger = self.render_picker_trigger(
            PickerKind::ComfyTimeout,
            "comfy-timeout-select",
            "Auto",
            true,
            cx,
        );
        let online_amber: Hsla = rgb(0xf59e0b).into();
        let comfy_url_is_local = is_local_or_lan_url(self.comfy.url_input.read(cx).value().trim());
        let comfy_idx = self
            .config
            .providers
            .comfy
            .iter()
            .position(|p| p.id == self.comfy.edit_id)
            .unwrap_or(0);
        let comfy_count = self.config.providers.comfy.len();
        let is_default_comfy =
            self.config.providers.default_comfy_id == self.comfy.edit_id;
        let comfy_subnet_prefix = self
            .llm
            .local_subnet
            .as_ref()
            .map(|s| s.prefix.clone());
        div().flex().flex_col().gap_2p5().child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .w(px(108.))
                        .flex_shrink_0()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child("Server"),
                )
                .child(div().flex_1().min_w_0().child(comfy_profile_trigger))
                .child(
                    Button::new("comfy-move-up-btn")
                        .outline()
                        .xsmall()
                        .disabled(comfy_idx == 0)
                        .icon(Icon::new(IconName::ChevronUp))
                        .tooltip("Move ComfyUI server up in list")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.move_edited_comfy_provider(-1, cx);
                        })),
                )
                .child(
                    Button::new("comfy-move-down-btn")
                        .outline()
                        .xsmall()
                        .disabled(comfy_idx + 1 >= comfy_count)
                        .icon(Icon::new(IconName::ChevronDown))
                        .tooltip("Move ComfyUI server down in list")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.move_edited_comfy_provider(1, cx);
                        })),
                )
                .child({
                    let btn = Button::new("comfy-default-btn")
                        .xsmall()
                        .icon(Icon::new(if is_default_comfy {
                            IconName::StarFill
                        } else {
                            IconName::Star
                        }))
                        .tooltip(if is_default_comfy {
                            "Default ComfyUI server for new sessions"
                        } else {
                            "Set as default ComfyUI server for new sessions"
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_edited_comfy_as_default(cx);
                        }));
                    if is_default_comfy { btn.primary() } else { btn.outline() }
                })
                .child(div().w(px(144.)).child(comfy_add_preset_trigger))
                .child(
                    Button::new("comfy-delete-btn")
                        .danger()
                        .large().h(px(28.)).px_2()
                        .icon(Icon::new(IconName::Flame))
                        .label("Delete")
                        .tooltip("Permanently delete this ComfyUI server preset")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.request_delete_edited_comfy_profile(cx);
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .w(px(108.))
                        .flex_shrink_0()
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
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .w(px(108.))
                        .flex_shrink_0()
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
                        .flex_shrink_0()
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
                        .tooltip("Save URL & test server connection")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.save_comfy_settings(false, cx);
                            this.test_comfy_connection(window, cx);
                        })),
                ),
        )
        .when(comfy_url_is_local, |el2| {
            el2.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .pl(px(114.))
                    .child(
                        Button::new("comfy-host-local-btn")
                            .outline()
                            .large()
                            .h(px(28.))
                            .px_2()
                            .label("localhost")
                            .tooltip("Set host to 127.0.0.1 while keeping port")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.apply_host_to_edited_comfy_url(
                                    "127.0.0.1",
                                    window,
                                    cx,
                                );
                            })),
                    )
                    .when_some(comfy_subnet_prefix.clone(), |row, prefix| {
                        let lbl = format!("LAN ({prefix}…)");
                        row.child(
                            Button::new("comfy-host-lan-btn")
                                .outline()
                                .large()
                                .h(px(28.))
                                .px_2()
                                .label(lbl)
                                .tooltip(format!(
                                    "Prefill your local LAN subnet ({prefix}) while keeping port"
                                ))
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.apply_host_to_edited_comfy_url(
                                            &prefix,
                                            window,
                                            cx,
                                        );
                                    },
                                )),
                        )
                    }),
            )
        })
        .child(self.render_provider_discovery_card(DiscoveryTargetKind::ComfyUi, cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .w(px(108.))
                        .flex_shrink_0()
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
                            .gap_1p5()
                            .child(
                                div()
                                    .w(px(108.))
                                    .flex_shrink_0()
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
                    .gap_1p5()
                    .child(
                        div()
                            .w(px(108.))
                            .flex_shrink_0()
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
                            .tooltip("Toggle ComfyUI secret token visibility")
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
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .w(px(108.))
                        .flex_shrink_0()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child("Timeout"),
                )
                .child(div().w(px(164.)).flex_shrink_0().child(comfy_timeout_trigger))
                .child(
                    Button::new("comfy-timeout-dec")
                        .outline()
                        .large()
                        .h(px(28.))
                        .px_2()
                        .label("−")
                        .tooltip("Decrease timeout to previous preset")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let eid = this.comfy.edit_id.clone();
                            if let Some(prof) = this.config.providers.find_comfy_by_id_mut(&eid) {
                                prof.timeout_secs = step_timeout_preset(
                                    prof.timeout_secs,
                                    ComfyProviderConfig::DEFAULT_RENDER_TIMEOUT_SECS,
                                    COMFY_TIMEOUT_PRESETS,
                                    -1,
                                );
                            }
                            this.persist_config();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("comfy-timeout-inc")
                        .outline()
                        .large()
                        .h(px(28.))
                        .px_2()
                        .label("+")
                        .tooltip("Increase timeout to next preset (up to Unlimited)")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let eid = this.comfy.edit_id.clone();
                            if let Some(prof) = this.config.providers.find_comfy_by_id_mut(&eid) {
                                prof.timeout_secs = step_timeout_preset(
                                    prof.timeout_secs,
                                    ComfyProviderConfig::DEFAULT_RENDER_TIMEOUT_SECS,
                                    COMFY_TIMEOUT_PRESETS,
                                    1,
                                );
                            }
                            this.persist_config();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child("Render & HTTP request"),
                ),
        )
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
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .w(px(108.))
                        .flex_shrink_0()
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
                )
                .child(
                    div()
                        .ml_2()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child("Thumb px"),
                )
                .child(
                    div()
                        .id("comfy-thumb-select-wrap")
                        .w(px(120.))
                        .tooltip(|window, cx| {
                            build_tooltip(
                                "Max inline preview thumbnail size (px)",
                                window,
                                cx,
                            )
                        })
                        .child(
                            Select::new(&self.comfy.thumb_select)
                                .small()
                                .text_base()
                                .menu_width(self.select_menu_width(120.))
                                .w_full(),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .w(px(108.))
                        .flex_shrink_0()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child("Workflows"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .bg(theme.secondary.opacity(0.5))
                        .border_1()
                        .border_color(theme.border.opacity(0.7))
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(wf_dir_label.to_string()),
                )
                .child(
                    Button::new("comfy-wf-import-btn")
                        .outline()
                        .large().h(px(28.)).px_2()
                        .icon(Icon::new(IconName::FilePlus))
                        .label("Import…")
                        .tooltip("Import one or more ComfyUI API workflow .json files")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.import_comfy_workflow_json(window, cx);
                        })),
                )
                .child(
                    Button::new("comfy-wf-samples-btn")
                        .outline()
                        .xsmall()
                        .icon(Icon::new(IconName::Sparkles))
                        .tooltip("Install sample MOSS & Qwen workflow templates\nNever overwrites existing files")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let dir_res = this
                                .comfy
                                .workflows_dir
                                .clone()
                                .ok_or_else(|| anyhow::anyhow!("missing dir"))
                                .or_else(|_| default_comfy_workflows_dir());
                            match dir_res.and_then(|d| {
                                let n = install_sample_comfy_workflows(&d)?;
                                Ok((d, n))
                            }) {
                                Ok((dir, n)) => {
                                    this.comfy.workflows_dir = Some(dir.clone());
                                    this.reload_comfy_workflows(cx);
                                    this.status_text = SharedString::from(if n > 0 {
                                        format!(
                                            "Installed {n} sample ComfyUI workflow template{} in {}",
                                            if n == 1 { "" } else { "s" },
                                            dir.display()
                                        )
                                    } else {
                                        "All sample MOSS & Qwen ComfyUI workflow templates are already installed".to_string()
                                    });
                                    cx.notify();
                                }
                                Err(e) => {
                                    this.status_text = SharedString::from(format!(
                                        "Failed to install sample workflows: {e}"
                                    ));
                                    cx.notify();
                                }
                            }
                        })),
                )
                .child(
                    Button::new("comfy-wf-open-folder-btn")
                        .outline()
                        .xsmall()
                        .icon(Icon::new(IconName::ExternalLink))
                        .tooltip("Open ComfyUI workflows folder in system file manager")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Ok(dir) = default_comfy_workflows_dir() {
                                let _ = std::fs::create_dir_all(&dir);
                                open_external_target(&dir.to_string_lossy());
                                this.status_text = SharedString::from(format!(
                                    "Opened {}",
                                    dir.display()
                                ));
                                cx.notify();
                            }
                        })),
                )
                .child(
                    Button::new("comfy-wf-reload")
                        .outline()
                        .xsmall()
                        .icon(Icon::new(IconName::RefreshCw))
                        .tooltip("Reload ComfyUI workflows")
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
                .text_color(theme.muted_foreground)
                .child("Live Workflow, Aspect Ratio, MP, Batch, Steps, CFG, Sampler & Scheduler controls are on the Top Bar (Alt+X) and saved per workflow."),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .w(px(108.))
                        .flex_shrink_0()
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
                        .tooltip("Choose folder where ComfyUI renders are saved")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.browse_comfy_output_dir(window, cx);
                        })),
                )
                .child(
                    Button::new("comfy-out-open-btn")
                        .outline()
                        .xsmall()
                        .icon(Icon::new(IconName::ExternalLink))
                        .tooltip("Open ComfyUI renders folder in system file manager")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let dir = expand_tilde_path(&this.config.comfyui.output_dir);
                            let _ = std::fs::create_dir_all(&dir);
                            open_external_target(&dir.to_string_lossy());
                            this.status_text = SharedString::from(format!(
                                "Opened {}",
                                dir.display()
                            ));
                            cx.notify();
                        })),
                )
        ).into_any_element()
    }

    #[inline(never)]
    fn render_providers_comfy_edit_tab(&self, wf_dir_label: &str, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let edit_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Edit);
        let active_edit = self.active_comfy_edit_workflow_summary();
        let active_edit_stem = active_edit.as_ref().map(|w| w.stem.clone());
        let summary_txt = active_edit
            .as_ref()
            .map(|w| w.info.summary_line())
            .unwrap_or_else(|| "No Image Edit workflow detected yet".to_string());
        let edit_wf_trigger = self.render_picker_trigger(
            PickerKind::ComfyEditWorkflow,
            "comfy-edit-modal-wf-select",
            "Select Edit Workflow…",
            true,
            cx,
        );
        let edit_res_trigger = self.render_picker_trigger(
            PickerKind::ComfyEditRes,
            "comfy-edit-modal-res-select",
            AUTO_SYMBOL,
            true,
            cx,
        );
        let sampler_trigger = self.render_picker_trigger(
            PickerKind::ComfySampler,
            "comfy-edit-modal-sampler-select",
            AUTO_SYMBOL,
            true,
            cx,
        );
        let scheduler_trigger = self.render_picker_trigger(
            PickerKind::ComfyScheduler,
            "comfy-edit-modal-scheduler-select",
            AUTO_SYMBOL,
            true,
            cx,
        );
        let (eff_neg, neg_src) = self.effective_negative_prompt_display();
        let neg_supported = active_edit.is_none() || self.active_workflow_supports_negative();
        let neg_preview = eff_neg
            .as_deref()
            .map(|s| {
                format!(
                    "{neg_src}:\n{}",
                    wrap_tooltip_text(s, TOOLTIP_MAX_COLS, 2)
                )
            })
            .unwrap_or_else(|| format!("Negative: {neg_src}"));

        (
            div()
                .id("providers-comfy-edit-panel")
                .test_support()
                .flex()
                .flex_col()
                .gap_2p5()
                .child(
                    div()
                        .px_2p5()
                        .py_1p5()
                        .rounded_md()
                        .bg(theme.secondary.opacity(0.65))
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_base()
                                .text_color(theme.foreground.opacity(0.9))
                                .child("Right-click any image → Edit Image to attach it above Prompt for chained iterations. Cycle Alt+X to adjust live."),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("comfy-edit-wf-import-btn")
                                        .outline()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::FilePlus))
                                        .label("Import…")
                                        .tooltip("Import ComfyUI Image Edit workflow .json files")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.import_comfy_workflow_json(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("comfy-edit-wf-reload-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::RefreshCw))
                                        .tooltip("Reload ComfyUI workflows")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.reload_comfy_workflows(cx);
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .w(px(108.))
                                .flex_shrink_0()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Edit Workflow"),
                        )
                        .child(div().flex_1().min_w_0().child(edit_wf_trigger)),
                )
                .child(
                    div()
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .bg(theme.secondary.opacity(0.45))
                        .border_1()
                        .border_color(theme.border.opacity(0.7))
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child(format!("Detected defaults: {summary_txt}  •  Folder: {wf_dir_label}")),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .w(px(108.))
                                .flex_shrink_0()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Resolution"),
                        )
                        .child(div().w(px(136.)).child(edit_res_trigger))
                        .child(
                            Button::new("comfy-edit-modal-res-reset")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::RotateCcw))
                                .tooltip("Reset edit resolution to workflow default (✦)")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.reset_comfy_edit_res(cx);
                                })),
                        )
                        .child(
                            div()
                                .ml_2()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Batch"),
                        )
                        .child(
                            div().w(px(76.)).child(
                                Select::new(&self.comfy.batch_select)
                                    .id("comfy-edit-modal-batch-select")
                                    .small()
                                    .text_base()
                                    .menu_width(self.select_menu_width(92.)),
                            ),
                        )
                        .child(
                            div()
                                .ml_2()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Steps"),
                        )
                        .child(
                            div().w(px(86.)).child(
                                Select::new(&self.comfy.steps_select)
                                    .id("comfy-edit-modal-steps-select")
                                    .small()
                                    .text_base()
                                    .menu_width(self.select_menu_width(108.)),
                            ),
                        )
                        .child(
                            div()
                                .ml_2()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("CFG"),
                        )
                        .child(
                            div().w(px(90.)).child(
                                Select::new(&self.comfy.cfg_select)
                                    .id("comfy-edit-modal-cfg-select")
                                    .small()
                                    .text_base()
                                    .menu_width(self.select_menu_width(112.)),
                            ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .w(px(108.))
                                .flex_shrink_0()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Sampler"),
                        )
                        .child(div().w(px(164.)).child(sampler_trigger))
                        .child(
                            div()
                                .ml_2()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Scheduler"),
                        )
                        .child(div().w(px(148.)).child(scheduler_trigger))
                        .child(
                            Button::new("comfy-edit-modal-neg-btn")
                                .outline()
                                .large().h(px(28.)).px_2()
                                .disabled(!neg_supported)
                                .icon(Icon::new(IconName::CircleMinus))
                                .label("Negative…")
                                .tooltip(neg_preview)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_negative_prompt_popover(
                                        NegativePromptScope::Workflow,
                                        window,
                                        cx,
                                    );
                                })),
                        ),
                )
                .child(
                    div()
                        .mt_1()
                        .text_base()
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child(format!(
                            "Discovered Image Edit Workflows ({})",
                            edit_wfs.len()
                        )),
                )
                .when(edit_wfs.is_empty(), |box_el| {
                    box_el.child(
                        div()
                            .p_3()
                            .rounded_md()
                            .bg(theme.secondary.opacity(0.45))
                            .border_1()
                            .border_color(theme.border)
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "No Image Edit workflows found in {wf_dir_label}. Export an API workflow JSON containing both a LoadImage node and a prompt encoder (e.g. Qwen-Image-Edit) and click Import…"
                            )),
                    )
                })
                .children(edit_wfs.into_iter().enumerate().map(|(i, wf)| {
                    let is_active = active_edit_stem.as_deref() == Some(wf.stem.as_str());
                    let stem = wf.stem.clone();
                    let summary = wf.info.summary_line();
                    div()
                        .id(("comfy-edit-wf-row", i))
                        .px_2p5()
                        .py_1p5()
                        .rounded_md()
                        .cursor_pointer()
                        .border_1()
                        .border_color(if is_active {
                            theme.primary
                        } else {
                            theme.border
                        })
                        .bg(if is_active {
                            theme.primary.opacity(0.12)
                        } else {
                            theme.secondary.opacity(0.35)
                        })
                        .hover(|s| s.bg(theme.accent.opacity(0.5)))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.set_edit_comfy_workflow(&stem, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Icon::new(if is_active {
                                        IconName::Check
                                    } else {
                                        IconName::Pencil
                                    })
                                    .small()
                                    .text_color(if is_active {
                                        theme.primary
                                    } else {
                                        theme.muted_foreground
                                    }),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .child(wf.stem),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child(summary),
                        )
                }))
        ).into_any_element()
    }

    #[inline(never)]
    fn render_providers_comfy_pose_tab(&self, wf_dir_label: &str, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let pose_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Pose);
        let active_pose = self.active_comfy_pose_workflow_summary();
        let active_pose_stem = active_pose.as_ref().map(|w| w.stem.clone());
        let summary_txt = active_pose
            .as_ref()
            .map(|w| w.info.summary_line())
            .unwrap_or_else(|| "No Image Pose workflow detected yet".to_string());
        let pose_wf_trigger = self.render_picker_trigger(
            PickerKind::ComfyPoseWorkflow,
            "comfy-pose-modal-wf-select",
            "Select Pose Workflow…",
            true,
            cx,
        );
        let ar_trigger = self.render_picker_trigger(
            PickerKind::ComfyAspect,
            "comfy-pose-modal-ar-select",
            AUTO_SYMBOL,
            true,
            cx,
        );
        let sampler_trigger = self.render_picker_trigger(
            PickerKind::ComfySampler,
            "comfy-pose-modal-sampler-select",
            AUTO_SYMBOL,
            true,
            cx,
        );
        let scheduler_trigger = self.render_picker_trigger(
            PickerKind::ComfyScheduler,
            "comfy-pose-modal-scheduler-select",
            AUTO_SYMBOL,
            true,
            cx,
        );
        let (eff_neg, neg_src) = self.effective_negative_prompt_display();
        let neg_supported =
            active_pose.is_none() || self.active_workflow_supports_negative();
        let neg_preview = eff_neg
            .as_deref()
            .map(|s| {
                format!(
                    "{neg_src}:\n{}",
                    wrap_tooltip_text(s, TOOLTIP_MAX_COLS, 2)
                )
            })
            .unwrap_or_else(|| format!("Negative: {neg_src}"));

        (
            div()
                .id("providers-comfy-pose-panel")
                .test_support()
                .flex()
                .flex_col()
                .gap_2p5()
                .child(
                    div()
                        .px_2p5()
                        .py_1p5()
                        .rounded_md()
                        .bg(theme.secondary.opacity(0.65))
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_base()
                                .text_color(theme.foreground.opacity(0.9))
                                .child("Pose subject image(s) using `{SUBJECT}` in your prompt (auto-prepended if omitted). Subject stays pinned across renders; cycle Alt+X → Pose to adjust live."),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("comfy-pose-wf-import-btn")
                                        .outline()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::FilePlus))
                                        .label("Import…")
                                        .tooltip("Import ComfyUI Image Pose workflow .json files")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.import_comfy_workflow_json(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("comfy-pose-wf-reload-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::RefreshCw))
                                        .tooltip("Reload workflows from comfy-workflows folder")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.reload_comfy_workflows(cx);
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .w(px(108.))
                                .flex_shrink_0()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Pose Workflow"),
                        )
                        .child(div().flex_1().min_w_0().child(pose_wf_trigger)),
                )
                .child(
                    div()
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .bg(theme.secondary.opacity(0.45))
                        .border_1()
                        .border_color(theme.border.opacity(0.7))
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child(format!("Detected defaults: {summary_txt}  •  Folder: {wf_dir_label}")),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .w(px(108.))
                                .flex_shrink_0()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Canvas"),
                        )
                        .child(div().w(px(124.)).child(ar_trigger))
                        .child(
                            div()
                                .ml_2()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("MP"),
                        )
                        .child(
                            div().w(px(96.)).child(
                                Select::new(&self.comfy.mp_select)
                                    .id("comfy-pose-modal-mp-select")
                                    .small()
                                    .text_base()
                                    .accessibility_label("Pose Megapixels")
                                    .menu_width(self.select_menu_width(116.)),
                            ),
                        )
                        .child(
                            div()
                                .ml_2()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Batch"),
                        )
                        .child(
                            div().w(px(76.)).child(
                                Select::new(&self.comfy.batch_select)
                                    .id("comfy-pose-modal-batch-select")
                                    .small()
                                    .text_base()
                                    .accessibility_label("Pose Batch Count")
                                    .menu_width(self.select_menu_width(92.)),
                            ),
                        )
                        .child(
                            div()
                                .ml_2()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Steps"),
                        )
                        .child(
                            div().w(px(86.)).child(
                                Select::new(&self.comfy.steps_select)
                                    .id("comfy-pose-modal-steps-select")
                                    .small()
                                    .text_base()
                                    .accessibility_label("Pose Steps")
                                    .menu_width(self.select_menu_width(108.)),
                            ),
                        )
                        .child(
                            div()
                                .ml_2()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("CFG"),
                        )
                        .child(
                            div().w(px(90.)).child(
                                Select::new(&self.comfy.cfg_select)
                                    .id("comfy-pose-modal-cfg-select")
                                    .small()
                                    .text_base()
                                    .accessibility_label("Pose CFG")
                                    .menu_width(self.select_menu_width(112.)),
                            ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .w(px(108.))
                                .flex_shrink_0()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Sampler"),
                        )
                        .child(div().w(px(164.)).child(sampler_trigger))
                        .child(
                            div()
                                .ml_2()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Scheduler"),
                        )
                        .child(div().w(px(148.)).child(scheduler_trigger))
                        .child(
                            Button::new("comfy-pose-modal-neg-btn")
                                .outline()
                                .large().h(px(28.)).px_2()
                                .disabled(!neg_supported)
                                .icon(Icon::new(IconName::CircleMinus))
                                .label("Negative…")
                                .tooltip(neg_preview)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_negative_prompt_popover(
                                        NegativePromptScope::Workflow,
                                        window,
                                        cx,
                                    );
                                })),
                        ),
                )
                .child(
                    div()
                        .mt_1()
                        .text_base()
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child(format!(
                            "Discovered Image Pose Workflows ({})",
                            pose_wfs.len()
                        )),
                )
                .when(pose_wfs.is_empty(), |box_el| {
                    box_el.child(
                        div()
                            .p_3()
                            .rounded_md()
                            .bg(theme.secondary.opacity(0.45))
                            .border_1()
                            .border_color(theme.border)
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "No Image Pose workflows found in {wf_dir_label}. Export an API workflow JSON with a subject LoadImage/MultiSelectSubjectImages node and `{{SUBJECT}}` prompt substitution, or install sample templates on the Create tab."
                            )),
                    )
                })
                .children(pose_wfs.into_iter().map(|wf| {
                    let is_active =
                        active_pose_stem.as_deref() == Some(wf.stem.as_str());
                    let stem = wf.stem.clone();
                    let summary = wf.info.summary_line();
                    div()
                        .id(SharedString::from(format!("pose-wf-row-{}", wf.stem)))
                        .cursor_pointer()
                        .px_2p5()
                        .py_1p5()
                        .rounded_md()
                        .border_1()
                        .border_color(if is_active {
                            theme.primary
                        } else {
                            theme.border
                        })
                        .bg(if is_active {
                            theme.primary.opacity(0.12)
                        } else {
                            theme.secondary.opacity(0.35)
                        })
                        .hover(|s| s.bg(theme.accent.opacity(0.5)))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.set_pose_comfy_workflow(&stem, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    (if is_active {
                                        Icon::new(IconName::Check)
                                    } else {
                                        pose_icon()
                                    })
                                    .small()
                                    .text_color(if is_active {
                                        theme.primary
                                    } else {
                                        theme.muted_foreground
                                    }),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .child(wf.stem),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child(summary),
                        )
                }))
        ).into_any_element()
    }

    #[inline(never)]
    fn render_providers_comfy_upscale_tab(&self, wf_dir_label: &str, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let up_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Upscale);
        let active_up = self.active_comfy_upscale_workflow_summary();
        let active_up_stem = active_up.as_ref().map(|w| w.stem.clone());
        let summary_txt = active_up
            .as_ref()
            .map(|w| w.info.summary_line())
            .unwrap_or_else(|| "No Image Upscale workflow detected yet".to_string());
        let up_wf_trigger = self.render_picker_trigger(
            PickerKind::ComfyUpscaleWorkflow,
            "comfy-upscale-modal-wf-select",
            "Select Upscale Workflow…",
            true,
            cx,
        );
        let up_scale_trigger = self.render_picker_trigger(
            PickerKind::ComfyUpscaleScale,
            "comfy-upscale-modal-scale-select",
            AUTO_SYMBOL,
            true,
            cx,
        );
        let sampler_trigger = self.render_picker_trigger(
            PickerKind::ComfySampler,
            "comfy-upscale-modal-sampler-select",
            AUTO_SYMBOL,
            true,
            cx,
        );
        let scheduler_trigger = self.render_picker_trigger(
            PickerKind::ComfyScheduler,
            "comfy-upscale-modal-scheduler-select",
            AUTO_SYMBOL,
            true,
            cx,
        );

        (
            div()
                .id("providers-comfy-upscale-panel")
                .test_support()
                .flex()
                .flex_col()
                .gap_2p5()
                .child(
                    div()
                        .px_2p5()
                        .py_1p5()
                        .rounded_md()
                        .bg(theme.secondary.opacity(0.65))
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_base()
                                .text_color(theme.foreground.opacity(0.9))
                                .child("Right-click any image → Upscale (or click ↑ in Lightbox) to queue 1-click super-resolution without leaving your draft."),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("comfy-up-wf-import-btn")
                                        .outline()
                                        .large().h(px(28.)).px_2()
                                        .icon(Icon::new(IconName::FilePlus))
                                        .label("Import…")
                                        .tooltip("Import ComfyUI Image Upscale workflow .json files")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.import_comfy_workflow_json(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("comfy-up-wf-reload-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::RefreshCw))
                                        .tooltip("Reload ComfyUI workflows")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.reload_comfy_workflows(cx);
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .w(px(108.))
                                .flex_shrink_0()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Upscale Flow"),
                        )
                        .child(div().flex_1().min_w_0().child(up_wf_trigger)),
                )
                .child(
                    div()
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .bg(theme.secondary.opacity(0.45))
                        .border_1()
                        .border_color(theme.border.opacity(0.7))
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child(format!("Detected defaults: {summary_txt}  •  Folder: {wf_dir_label}")),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .w(px(108.))
                                .flex_shrink_0()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Scale Factor"),
                        )
                        .child(div().w(px(136.)).child(up_scale_trigger))
                        .child(
                            Button::new("comfy-up-modal-scale-reset")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::RotateCcw))
                                .tooltip("Reset upscale factor to workflow default (✦)")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.reset_comfy_upscale_scale(cx);
                                })),
                        )
                        .child(
                            div()
                                .ml_2()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Steps"),
                        )
                        .child(
                            div().w(px(86.)).child(
                                Select::new(&self.comfy.steps_select)
                                    .id("comfy-up-modal-steps-select")
                                    .small()
                                    .text_base()
                                    .menu_width(self.select_menu_width(108.)),
                            ),
                        )
                        .child(
                            div()
                                .ml_2()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("CFG"),
                        )
                        .child(
                            div().w(px(90.)).child(
                                Select::new(&self.comfy.cfg_select)
                                    .id("comfy-up-modal-cfg-select")
                                    .small()
                                    .text_base()
                                    .menu_width(self.select_menu_width(112.)),
                            ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .w(px(108.))
                                .flex_shrink_0()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Sampler"),
                        )
                        .child(div().w(px(164.)).child(sampler_trigger))
                        .child(
                            div()
                                .ml_2()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child("Scheduler"),
                        )
                        .child(div().w(px(148.)).child(scheduler_trigger)),
                )
                .child(
                    div()
                        .mt_1()
                        .text_base()
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child(format!(
                            "Discovered Image Upscale Workflows ({})",
                            up_wfs.len()
                        )),
                )
                .when(up_wfs.is_empty(), |box_el| {
                    box_el.child(
                        div()
                            .p_3()
                            .rounded_md()
                            .bg(theme.secondary.opacity(0.45))
                            .border_1()
                            .border_color(theme.border)
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "No Image Upscale workflows found in {wf_dir_label}. Export an API workflow JSON containing a LoadImage node and no text prompt encoder (e.g. SeedVR2 / Hybrid Upscale) and click Import…"
                            )),
                    )
                })
                .children(up_wfs.into_iter().enumerate().map(|(i, wf)| {
                    let is_active = active_up_stem.as_deref() == Some(wf.stem.as_str());
                    let stem = wf.stem.clone();
                    let summary = wf.info.summary_line();
                    div()
                        .id(("comfy-up-wf-row", i))
                        .px_2p5()
                        .py_1p5()
                        .rounded_md()
                        .cursor_pointer()
                        .border_1()
                        .border_color(if is_active {
                            theme.primary
                        } else {
                            theme.border
                        })
                        .bg(if is_active {
                            theme.primary.opacity(0.12)
                        } else {
                            theme.secondary.opacity(0.35)
                        })
                        .hover(|s| s.bg(theme.accent.opacity(0.5)))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.set_upscale_comfy_workflow(&stem, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Icon::new(if is_active {
                                        IconName::Check
                                    } else {
                                        IconName::Scaling
                                    })
                                    .small()
                                    .text_color(if is_active {
                                        theme.primary
                                    } else {
                                        theme.muted_foreground
                                    }),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .child(wf.stem),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child(summary),
                        )
                }))
        ).into_any_element()
    }

    #[inline(never)]
    fn render_providers_comfy_inpaint_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let inp_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Inpaint);
        let active_inp = self.active_comfy_inpaint_workflow_summary();
        let active_inp_stem = active_inp.as_ref().map(|w| w.stem.clone());
        let active_out_stem = self.active_comfy_outpaint_workflow_stem();
        let active_erase_stem = self.active_comfy_erase_workflow_stem();
        let summary_txt = active_inp
            .as_ref()
            .map(|w| w.info.summary_line())
            .unwrap_or_else(|| "No Image Inpaint workflow detected yet".to_string());
        let inp_wf_trigger = self.render_picker_trigger(
            PickerKind::ComfyInpaintWorkflow,
            "comfy-inpaint-modal-wf-select",
            "Select Inpaint Workflow…",
            true,
            cx,
        );
        let out_wf_trigger = self.render_picker_trigger(
            PickerKind::ComfyOutpaintWorkflow,
            "comfy-outpaint-modal-wf-select",
            "Select Outpaint Workflow…",
            true,
            cx,
        );
        let erase_wf_trigger = self.render_picker_trigger(
            PickerKind::ComfyEraseWorkflow,
            "comfy-erase-modal-wf-select",
            "Select Erase Workflow…",
            true,
            cx,
        );
        div()
            .id("providers-comfy-inpaint-panel")
            .test_support()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(
                div()
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .bg(theme.secondary.opacity(0.65))
                    .border_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_base()
                            .text_color(theme.foreground)
                            .child(summary_txt),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("comfy-inpaint-install-samples-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Sparkles))
                                    .tooltip("Install bundled sample templates (sdxl-fooocus-inpaint, lama-remove, birefnet-cutout…)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.install_sample_comfy_workflows_action(cx);
                                    })),
                            )
                            .child(
                                Button::new("comfy-inpaint-reload-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::RefreshCw))
                                    .tooltip("Reload ComfyUI workflows")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.reload_comfy_workflows(cx);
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
                        div()
                            .w(px(136.))
                            .flex_shrink_0()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child("Inpaint (Masked)"),
                    )
                    .child(div().flex_1().child(inp_wf_trigger)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(136.))
                            .flex_shrink_0()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child("Outpaint (Expand)"),
                    )
                    .child(div().flex_1().child(out_wf_trigger)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(136.))
                            .flex_shrink_0()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child("Erase Object"),
                    )
                    .child(div().flex_1().child(erase_wf_trigger)),
            )
            .child(
                div()
                    .mt_1()
                    .text_base()
                    .font_semibold()
                    .text_color(theme.foreground)
                    .child(format!(
                        "Discovered Inpaint & Erase Workflows ({})",
                        inp_wfs.len()
                    )),
            )
            .children(inp_wfs.into_iter().enumerate().map(|(i, wf)| {
                let is_erase_wf = is_object_removal_workflow(&wf);
                let is_active = if is_erase_wf {
                    active_erase_stem.as_deref() == Some(wf.stem.as_str())
                } else {
                    active_inp_stem.as_deref() == Some(wf.stem.as_str())
                        || active_out_stem.as_deref() == Some(wf.stem.as_str())
                };
                let stem = wf.stem.clone();
                let summary = wf.info.summary_line();
                div()
                    .id(("comfy-inpaint-wf-row", i))
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .cursor_pointer()
                    .border_1()
                    .border_color(if is_active { theme.primary } else { theme.border })
                    .bg(if is_active {
                        theme.primary.opacity(0.12)
                    } else {
                        theme.secondary.opacity(0.35)
                    })
                    .hover(|s| s.bg(theme.accent.opacity(0.5)))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if is_erase_wf {
                                this.set_erase_comfy_workflow(&stem, cx);
                            } else {
                                this.set_inpaint_comfy_workflow(&stem, cx);
                            }
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Icon::new(if is_active {
                                    IconName::Check
                                } else {
                                    IconName::Brush
                                })
                                .small()
                                .text_color(if is_active {
                                    theme.primary
                                } else {
                                    theme.muted_foreground
                                }),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child(wf.stem),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(summary),
                    )
            }))
            .into_any_element()
    }

    #[inline(never)]
    fn render_providers_comfy_cutout_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let cut_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Cutout);
        let active_cut = self.active_comfy_cutout_workflow_summary();
        let active_cut_stem = active_cut.as_ref().map(|w| w.stem.clone());
        let summary_txt = active_cut
            .as_ref()
            .map(|w| w.info.summary_line())
            .unwrap_or_else(|| "No Image Cutout workflow detected yet".to_string());
        let cut_wf_trigger = self.render_picker_trigger(
            PickerKind::ComfyCutoutWorkflow,
            "comfy-cutout-modal-wf-select",
            "Select Cutout Workflow…",
            true,
            cx,
        );
        div()
            .id("providers-comfy-cutout-panel")
            .test_support()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(
                div()
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .bg(theme.secondary.opacity(0.65))
                    .border_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_base()
                            .text_color(theme.foreground)
                            .child(summary_txt),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("comfy-cutout-install-samples-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Sparkles))
                                    .tooltip("Install bundled sample templates (birefnet-cutout…)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.install_sample_comfy_workflows_action(cx);
                                    })),
                            )
                            .child(
                                Button::new("comfy-cutout-reload-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::RefreshCw))
                                    .tooltip("Reload ComfyUI workflows")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.reload_comfy_workflows(cx);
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
                        div()
                            .w(px(120.))
                            .flex_shrink_0()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child("Default Workflow"),
                    )
                    .child(div().flex_1().child(cut_wf_trigger)),
            )
            .child(
                div()
                    .mt_1()
                    .text_base()
                    .font_semibold()
                    .text_color(theme.foreground)
                    .child(format!("Discovered Cutout Workflows ({})", cut_wfs.len())),
            )
            .children(cut_wfs.into_iter().enumerate().map(|(i, wf)| {
                let is_active = active_cut_stem.as_deref() == Some(wf.stem.as_str());
                let stem = wf.stem.clone();
                let summary = wf.info.summary_line();
                div()
                    .id(("comfy-cutout-wf-row", i))
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .cursor_pointer()
                    .border_1()
                    .border_color(if is_active { theme.primary } else { theme.border })
                    .bg(if is_active {
                        theme.primary.opacity(0.12)
                    } else {
                        theme.secondary.opacity(0.35)
                    })
                    .hover(|s| s.bg(theme.accent.opacity(0.5)))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.set_cutout_comfy_workflow(&stem, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Icon::new(if is_active {
                                    IconName::Check
                                } else {
                                    IconName::Scissors
                                })
                                .small()
                                .text_color(if is_active {
                                    theme.primary
                                } else {
                                    theme.muted_foreground
                                }),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child(wf.stem),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(summary),
                    )
            }))
            .into_any_element()
    }

    fn render_provider_discovery_card(
        &self,
        kind: DiscoveryTargetKind,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let id_prefix = match kind {
            DiscoveryTargetKind::Llm => "provider",
            DiscoveryTargetKind::ComfyUi => "comfy",
        };
        let subnet_label = self
            .llm
            .local_subnet
            .as_ref()
            .map(|s| format!("Subnet: {}", s.cidr))
            .unwrap_or_else(|| "Localhost only".to_string());
        let has_lan = self.llm.local_subnet.is_some();
        let busy = self.llm.discovery_busy && self.llm.discovery_kind == kind;
        let status = if self.llm.discovery_kind == kind {
            self.llm.discovery_status.clone()
        } else {
            SharedString::default()
        };
        let results: Vec<DiscoveredServer> = if self.llm.discovery_kind == kind {
            self.llm.discovery_results.clone()
        } else {
            Vec::new()
        };

        let is_already_configured = |url: &str| -> bool {
            let norm = url.trim().trim_end_matches('/');
            match kind {
                DiscoveryTargetKind::Llm => self
                    .config
                    .providers
                    .llm
                    .iter()
                    .any(|p| p.base_url.trim().trim_end_matches('/') == norm),
                DiscoveryTargetKind::ComfyUi => self
                    .config
                    .providers
                    .comfy
                    .iter()
                    .any(|p| p.url.trim().trim_end_matches('/') == norm),
            }
        };

        let mut card = div()
            .id(SharedString::from(format!("{id_prefix}-discovery-card")))
            .test_support()
            .p_2()
            .rounded_md()
            .bg(theme.secondary.opacity(0.45))
            .border_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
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
                                Icon::new(IconName::Compass)
                                    .small()
                                    .text_color(theme.primary),
                            )
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child("Local & LAN Discovery"),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .h(px(22.))
                                    .flex()
                                    .items_center()
                                    .rounded_full()
                                    .bg(theme.background)
                                    .border_1()
                                    .border_color(theme.border)
                                    .whitespace_nowrap()
                                    .text_base()
                                    .text_color(theme.muted_foreground)
                                    .child(subnet_label),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_1()
                            .when(busy, |row| {
                                row.child(
                                    Button::new(SharedString::from(format!(
                                        "{id_prefix}-scan-stop-btn"
                                    )))
                                    .danger()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .icon(Icon::new(IconName::Square))
                                    .label("Stop")
                                    .tooltip("Stop active local/LAN server scan")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.stop_provider_discovery(cx);
                                    })),
                                )
                            })
                            .when(!busy, |row| {
                                row.child(
                                    Button::new(SharedString::from(format!(
                                        "{id_prefix}-scan-local-btn"
                                    )))
                                    .outline()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .icon(Icon::new(IconName::RefreshCw))
                                    .label("Check Local")
                                    .tooltip("Check localhost default ports")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.start_provider_discovery(kind, false, cx);
                                    })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "{id_prefix}-scan-lan-btn"
                                    )))
                                    .outline()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .disabled(!has_lan)
                                    .icon(Icon::new(IconName::Compass))
                                    .label("Scan LAN")
                                    .tooltip("Scan your local /24 LAN subnet for running servers")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.start_provider_discovery(kind, true, cx);
                                    })),
                                )
                            }),
                    ),
            );

        if !status.is_empty() {
            card = card.child(
                div()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child(status),
            );
        }

        if !results.is_empty() {
            let mut list = div()
                .id(SharedString::from(format!("{id_prefix}-disc-list")))
                .flex()
                .flex_col()
                .gap_1()
                .max_h(px(148.))
                .overflow_y_scroll()
                .track_scroll(&self.llm.discovery_scroll)
                .pr_3();
            for (idx, srv) in results.into_iter().enumerate() {
                let saved = is_already_configured(&srv.base_url);
                let srv_for_use = srv.clone();
                let srv_for_add = srv.clone();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("{id_prefix}-disc-row-{idx}")))
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border.opacity(0.8))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1p5()
                                .min_w_0()
                                .child(
                                    div()
                                        .px_2()
                                        .h(px(22.))
                                        .flex()
                                        .items_center()
                                        .rounded_full()
                                        .bg(theme.primary.opacity(0.14))
                                        .border_1()
                                        .border_color(theme.primary.opacity(0.4))
                                        .text_base()
                                        .font_semibold()
                                        .text_color(theme.primary)
                                        .child(srv.server_kind.clone()),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .font_medium()
                                        .text_color(theme.foreground)
                                        .child(srv.base_url.clone()),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child(format!("· {}", srv.detail)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .flex_shrink_0()
                                .when(saved, |row| {
                                    row.child(
                                        div()
                                            .px_2()
                                            .h(px(22.))
                                            .flex()
                                            .items_center()
                                            .rounded_full()
                                            .bg(theme.secondary)
                                            .text_base()
                                            .text_color(theme.muted_foreground)
                                            .child("✓ Saved"),
                                    )
                                })
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "{id_prefix}-disc-use-{idx}"
                                    )))
                                    .outline()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .label("Use URL")
                                    .tooltip("Apply this server's URL & protocol\nto the selected profile")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.apply_discovered_server(
                                            srv_for_use.clone(),
                                            false,
                                            window,
                                            cx,
                                        );
                                    })),
                                )
                                .when(!saved, |row| {
                                    row.child(
                                        Button::new(SharedString::from(format!(
                                            "{id_prefix}-disc-add-{idx}"
                                        )))
                                        .primary()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .icon(Icon::new(IconName::Plus))
                                        .label("Add")
                                        .tooltip("Add this discovered server as a new profile and test connection")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.apply_discovered_server(
                                                srv_for_add.clone(),
                                                true,
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                }),
                        ),
                );
            }
            card = card.child(
                div()
                    .relative()
                    .w_full()
                    .child(list)
                    .child(Scrollbar::vertical(&self.llm.discovery_scroll)),
            );
        }

        card
    }


    /// Clean floating Skills Manager Modal (Alt+K): compact auto-skill strip + searchable full-width bordered checkbox list.
    pub(crate) fn render_skills_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let auto_skills = auto_feature_skills(
            self.llm.online_enabled,
            self.comfy.diffusion_enabled,
            self.workspace.dir.is_some(),
        );

        let filter_raw = self.overlays.skills_filter_input.read(cx).value().to_string();
        let filter_q = filter_raw.trim().to_ascii_lowercase();

        let active_manual_skills: Vec<(usize, &SkillEntry)> = self
            .overlays
            .discovered_skills
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                let p = s.path.to_string_lossy();
                self.overlays.manual_skills.iter().any(|m| m.as_str() == p.as_ref())
            })
            .collect();
        let selected_count = active_manual_skills.len();
        let selected_tokens: usize = active_manual_skills.iter().map(|(_, s)| s.est_tokens).sum();
        let auto_tokens: usize = auto_skills.iter().map(|s| s.est_tokens).sum();
        let total_active_count = auto_skills.len() + selected_count;
        let total_active_tokens = auto_tokens + selected_tokens;

        // Compact horizontal Active pill strip (auto-bundled + checked user skills)
        let mut auto_strip = div()
            .id("skills-active-strip")
            .test_support()
            .px_2p5()
            .py_1p5()
            .rounded_md()
            .bg(theme.secondary.opacity(0.45))
            .border_1()
            .border_color(theme.border)
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .text_base()
                    .font_semibold()
                    .text_color(theme.muted_foreground)
                    .child("Active:"),
            );
        if auto_skills.is_empty() && active_manual_skills.is_empty() {
            auto_strip = auto_strip.child(
                div()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child("None (check skills below or enable Diffusion, Workspace, or Search)"),
            );
        } else {
            for s in &auto_skills {
                let feat = s.auto_feature.as_deref().unwrap_or("Auto");
                auto_strip = auto_strip.child(
                    div()
                        .px_2()
                        .h(px(24.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .rounded_full()
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .text_base()
                        .child(
                            div()
                                .font_medium()
                                .text_color(theme.foreground)
                                .child(format!("Auto · {feat}")),
                        )
                        .child(
                            div()
                                .text_color(theme.muted_foreground)
                                .child(format!("~{} tk", format_compact_tokens(s.est_tokens))),
                        ),
                );
            }
            for (orig_idx, skill) in &active_manual_skills {
                let path_for_remove = skill.path.to_string_lossy().to_string();
                auto_strip = auto_strip.child(
                    div()
                        .id(SharedString::from(format!("skill-active-pill-{orig_idx}")))
                        .test_support()
                        .px_2()
                        .h(px(24.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .rounded_full()
                        .bg(theme.primary.opacity(0.14))
                        .border_1()
                        .border_color(theme.primary.opacity(0.5))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.primary.opacity(0.24)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_manual_skill(path_for_remove.clone(), cx);
                        }))
                        .text_base()
                        .child(
                            div()
                                .font_medium()
                                .text_color(theme.primary)
                                .child(skill.name.clone()),
                        )
                        .child(
                            Icon::new(IconName::X)
                                .xsmall()
                                .text_color(theme.primary),
                        ),
                );
            }
        }

        // Filtered full-width structured bordered checkbox list (active/checked skills pinned to top)
        let mut filtered_skills: Vec<(usize, &SkillEntry)> = self
            .overlays
            .discovered_skills
            .iter()
            .enumerate()
            .filter(|(_, skill)| {
                if filter_q.is_empty() {
                    return true;
                }
                skill.name.to_ascii_lowercase().contains(&filter_q)
                    || skill.description.to_ascii_lowercase().contains(&filter_q)
            })
            .collect();
        filtered_skills.sort_by_key(|(orig_idx, skill)| {
            let p = skill.path.to_string_lossy();
            let is_on = self
                .overlays
                .manual_skills
                .iter()
                .any(|m| m.as_str() == p.as_ref());
            (!is_on, *orig_idx)
        });

        let skills_resized_h = self.modal_rect(ModalKind::Skills).height.is_some();
        let mut user_list = div()
            .id("skills-modal-users")
            .w_full()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .when(!skills_resized_h, |d| d.max_h(px(340.)))
            .overflow_y_scroll()
            .track_scroll(&self.overlays.skills_scroll)
            .pr_2p5();

        if self.overlays.discovered_skills.is_empty() {
            user_list = user_list.child(
                div()
                    .p_3()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child(format!(
                        "No user skills found yet. Drop SKILL.md folders into {}/ or ~/.agents/skills/ and reopen.",
                        display_config_subpath("skills")
                    )),
            );
        } else if filtered_skills.is_empty() {
            user_list = user_list.child(
                div()
                    .p_3()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child(format!("No skills matching '{filter_raw}'.")),
            );
        } else {
            let total_rows = filtered_skills.len();
            for (row_pos, (orig_idx, skill)) in filtered_skills.into_iter().enumerate() {
                let path_str = skill.path.to_string_lossy().to_string();
                let is_on = self.overlays.manual_skills.iter().any(|p| p == &path_str);
                let path_for_click = path_str.clone();
                let desc = skill.description.trim().to_string();
                let is_last = row_pos + 1 == total_rows;

                let mut row = div()
                    .id(SharedString::from(format!("skill-toggle-{orig_idx}")))
                    .test_support()
                    .w_full()
                    .px_3()
                    .py_2()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .cursor_pointer()
                    .when(!is_last, |r| {
                        r.border_b_1().border_color(theme.border.opacity(0.6))
                    })
                    .when(is_on, |r| r.bg(theme.primary.opacity(0.08)))
                    .hover(|s| s.bg(theme.secondary.opacity(0.55)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_manual_skill(path_for_click.clone(), cx);
                    }))
                    .child(
                        // Crisp bordered checkbox
                        div()
                            .w(px(18.))
                            .h(px(18.))
                            .flex_shrink_0()
                            .rounded_sm()
                            .border_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(is_on, |b| {
                                b.bg(theme.primary)
                                    .border_color(theme.primary)
                                    .child(
                                        Icon::new(IconName::Check)
                                            .xsmall()
                                            .text_color(theme.primary_foreground),
                                    )
                            })
                            .when(!is_on, |b| {
                                b.bg(theme.background)
                                    .border_color(theme.muted_foreground.opacity(0.6))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .truncate()
                                    .child(skill.name.clone()),
                            )
                            .when(!desc.is_empty(), |col| {
                                col.child(
                                    div()
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .truncate()
                                        .child(desc),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .h(px(22.))
                            .flex()
                            .items_center()
                            .rounded_full()
                            .bg(theme.secondary)
                            .border_1()
                            .border_color(theme.border)
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(format!("~{} tk", format_compact_tokens(skill.est_tokens))),
                    );
                if is_on {
                    row = row.border_l_2().border_color(theme.primary);
                }
                user_list = user_list.child(row);
            }
        }

        div()
            .id("jinrai-skills-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.overlays.skills_modal_open = false;
                    this.focus_after_overlay(window, cx);
                    cx.notify();
                }),
            )
            .child(
                self.decorate_movable_resizable_modal(
                    ModalKind::Skills,
                    div()
                        .id("jinrai-skills-panel")
                        .p_4()
                        .gap_3()
                        .flex()
                        .flex_col()
                        .rounded_lg()
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .shadow_lg()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    self.modal_drag_title_wrap(ModalKind::Skills, cx)
                                        .child(
                                            Icon::new(IconName::Puzzle)
                                                .small()
                                                .text_color(theme.primary),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(theme.foreground)
                                                .truncate()
                                                .child(format!(
                                                    "Session Skills — {}",
                                                    self.active_session_name()
                                                )),
                                        )
                                    .when(total_active_count > 0, |row| {
                                        row.child(
                                            div()
                                                .flex_shrink_0()
                                                .px_2()
                                                .h(px(22.))
                                                .flex()
                                                .items_center()
                                                .rounded_full()
                                                .bg(theme.primary.opacity(0.14))
                                                .border_1()
                                                .border_color(theme.primary.opacity(0.4))
                                                .text_base()
                                                .font_medium()
                                                .text_color(theme.primary)
                                                .child(format!(
                                                    "{total_active_count} active · ~{} tk",
                                                    format_compact_tokens(total_active_tokens)
                                                )),
                                        )
                                    }),
                            )
                            .child(
                                Button::new("skills-modal-close")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Close (Esc)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.overlays.skills_modal_open = false;
                                        this.focus_after_overlay(window, cx);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(auto_strip)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.overlays.skills_filter_input)
                                        .id("skills-filter-input")
                                        .aria_label("Filter skills")
                                        .text_base(),
                                ),
                            )
                            .when(!self.overlays.manual_skills.is_empty(), |row| {
                                row.child(
                                    Button::new("skills-clear-btn")
                                        .outline()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .label("Clear")
                                        .tooltip("Uncheck all manual skills for this session")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.clear_manual_skills(cx);
                                        })),
                                )
                            })
                            .child(
                                Button::new("skills-open-folder-btn")
                                    .outline()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .icon(Icon::new(IconName::FolderOpen))
                                    .label("Folder")
                                    .tooltip(compact_tooltip(format!(
                                        "Open user skills folder\n{}",
                                        display_config_subpath("skills")
                                    )))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Ok(cfg_dir) = JinraiConfig::default_config_dir() {
                                            let dir = cfg_dir.join("skills");
                                            let _ = std::fs::create_dir_all(&dir);
                                            open_external_target(&dir.to_string_lossy());
                                            this.status_text = SharedString::from(format!(
                                                "Opened skills folder: {}",
                                                dir.display()
                                            ));
                                            cx.notify();
                                        }
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.background)
                            .overflow_hidden()
                            .child(user_list)
                            .child(Scrollbar::vertical(&self.overlays.skills_scroll)),
                    )
                    .test_support(),
                    cx,
                ),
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
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.overlays.font_modal_open = false;
                    this.focus_after_overlay(window, cx);
                    cx.notify();
                }),
            )
            .child(
                self.decorate_movable_resizable_modal(
                    ModalKind::Fonts,
                    div()
                        .id("jinrai-font-panel")
                        .p_4()
                        .gap_3()
                        .flex()
                        .flex_col()
                        .rounded_lg()
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .shadow_lg()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    self.modal_drag_title_wrap(ModalKind::Fonts, cx)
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
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Close (Esc)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.overlays.font_modal_open = false;
                                        this.focus_after_overlay(window, cx);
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
                                    .child(sc_hint("Scale All (Ctrl+= / − / 0)")),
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
                                            .tooltip(sc_hint("Decrease UI, Prompt & Document sizes (Ctrl+-)"))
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
                                            .tooltip(sc_hint("Increase UI, Prompt & Document sizes (Ctrl+=)"))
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
                                            .tooltip(sc_hint("Reset all three sizes to 14px (Ctrl+0)"))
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
                                    .child(sc_hint(&format!(
                                        "Prompt {prompt_px:.0}px — /pin spec.md::Security • Ctrl+Enter send"
                                    ))),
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
                                    .child(format!(
                                        "Saved automatically to {}",
                                        display_config_subpath("config.toml")
                                    )),
                            )
                            .child(
                                Button::new("font-modal-done")
                                    .primary()
                                    .large()
                                    .h(px(30.))
                                    .px_3()
                                    .icon(Icon::new(IconName::Check))
                                    .label("Done")
                                    .tooltip("Close Typography & Font settings (Esc)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.overlays.font_modal_open = false;
                                        this.focus_after_overlay(window, cx);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .test_support(),
                    cx,
                ),
            )
    }


    /// Filterable 3-column Cheatsheet Modal for Keyboard Shortcuts (Ctrl+/)
    /// and Prompt Vim Reference (? / :help), with live cross-tab search.
    pub(crate) fn render_help_modal(&self, kind: HelpModalKind, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::keybindings::{HelpCardSpec, LEXICON_COLS, SHORTCUTS_COLS, VIM_COLS};


        let query = self.overlays.help_search_input.read(cx).value().trim().to_string();
        let has_query = !query.is_empty();
        let query_terms: Vec<String> = query
            .split_whitespace()
            .map(|s| s.to_lowercase())
            .collect();
        let is_macos = cfg!(target_os = "macos");
        let custom_keybindings = self.config.keybindings.clone();
        let recording_action = self.overlays.recording_shortcut.clone();
        let active_conflict = self.overlays.shortcut_conflict.clone();
        let hint_note = self.overlays.shortcut_hint_note.clone();
        let is_rebindable_tab = matches!(
            kind,
            HelpModalKind::Shortcuts | HelpModalKind::Vim | HelpModalKind::Lexicon
        );
        let all_conflicts =
            crate::keybindings::compute_all_conflicts(&custom_keybindings, is_macos);
        let conflict_action_count = all_conflicts.len();

        let action_ids_for_tab_row = |tab: HelpModalKind, combo: &str| -> &'static [&'static str] {
            match tab {
                HelpModalKind::Shortcuts => crate::keybindings::action_ids_for_shortcut_row(combo),
                HelpModalKind::Vim => crate::keybindings::action_ids_for_vim_row(combo),
                HelpModalKind::Lexicon => crate::keybindings::action_ids_for_lexicon_row(combo),
                _ => &[],
            }
        };

        let row_matches = |card_title: &str, combo: &str, desc: &str| -> bool {
            if !has_query {
                return true;
            }
            let platform_combo = crate::keybindings::format_platform_combo(combo);
            if help_row_matches_fuzzy(card_title, combo, desc, &query)
                || help_row_matches_fuzzy(card_title, &platform_combo, desc, &query)
            {
                return true;
            }
            let action_ids = action_ids_for_tab_row(kind, combo);
            if !action_ids.is_empty() {
                let live_combo = action_ids
                    .iter()
                    .map(|id| {
                        crate::keybindings::effective_action_badge(
                            id,
                            &custom_keybindings,
                            is_macos,
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" / ");
                if help_row_matches_fuzzy(card_title, &live_combo, desc, &query) {
                    return true;
                }
            }
            false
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
        let primary_fg = theme.primary_foreground;
        let warning = theme.warning;
        let danger = theme.danger;

        let mono_font = theme.mono_font_family.clone();
        let help_row_px = self.config.ui.font_size;
        let help_row_lh = (help_row_px + 3.5).round();
        let badge_w = (help_row_px * 13.8).round().max(186.0);

        let render_card = |card_title: &'static str,
                           rows: &[(&'static str, &'static str)],
                           cx: &mut Context<Self>| {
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
                let action_ids = action_ids_for_tab_row(kind, combo);
                let display_combo = if !action_ids.is_empty() {
                    action_ids
                        .iter()
                        .map(|id| {
                            crate::keybindings::effective_action_badge(
                                id,
                                &custom_keybindings,
                                is_macos,
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" / ")
                } else {
                    crate::keybindings::format_platform_combo(combo)
                };
                let tip = SharedString::from(format!("{display_combo} — {desc}"));
                let badge_col = if !action_ids.is_empty() {
                    let is_multi = action_ids.len() > 1;
                    let mut badges = div()
                        .w(px(badge_w))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_1()
                        .when(is_multi, |el| el.flex_wrap());
                    for &action_id in action_ids {
                        let is_rec = recording_action.as_deref() == Some(action_id);
                        let is_custom = custom_keybindings.contains_key(action_id);
                        let conflict_labels = all_conflicts.get(action_id);
                        let has_conflict = conflict_labels.is_some();
                        let raw_badge = crate::keybindings::effective_action_badge(
                            action_id,
                            &custom_keybindings,
                            is_macos,
                        );
                        let badge_txt = if is_rec {
                            "Press keys…".to_string()
                        } else if has_conflict {
                            format!("⚠ {raw_badge}")
                        } else {
                            raw_badge.clone()
                        };
                        let action_label = crate::keybindings::find_customizable_action(action_id)
                            .map(|s| s.label)
                            .unwrap_or(desc);
                        let pill_tip = if is_rec {
                            SharedString::from(format!(
                                "Recording {action_label} — press new key combo (Backspace resets • Esc cancels)"
                            ))
                        } else if let Some(others) = conflict_labels {
                            SharedString::from(format!(
                                "⚠ {action_label}: {raw_badge} conflicts with {} — click to rebind",
                                others.join(", ")
                            ))
                        } else if is_custom {
                            SharedString::from(format!(
                                "{action_label}: {raw_badge} (custom) — click to rebind"
                            ))
                        } else {
                            SharedString::from(format!(
                                "{action_label}: {raw_badge} — click to rebind"
                            ))
                        };
                        let pill = div()
                            .id(SharedString::from(format!("help-rebind-{action_id}")))
                            .test_support()
                            .cursor_pointer()
                            .when(!is_multi, |el| el.flex_1().min_w_0())
                            .px_1p5()
                            .py(px(0.5))
                            .rounded_sm()
                            .border_1()
                            .when(is_rec, |el| {
                                el.bg(accent)
                                    .border_color(accent)
                                    .text_color(primary_fg)
                            })
                            .when(!is_rec && has_conflict, |el| {
                                el.bg(warning.opacity(0.18))
                                    .border_color(warning)
                                    .text_color(warning)
                                    .hover(|s| s.bg(warning.opacity(0.28)))
                            })
                            .when(!is_rec && !has_conflict && is_custom, |el| {
                                el.bg(accent.opacity(0.14))
                                    .border_color(accent)
                                    .text_color(accent)
                                    .hover(|s| s.bg(accent.opacity(0.22)))
                            })
                            .when(!is_rec && !has_conflict && !is_custom, |el| {
                                el.bg(bg)
                                    .border_color(if has_query {
                                        accent.opacity(0.55)
                                    } else {
                                        border
                                    })
                                    .text_color(fg)
                                    .hover(|s| s.border_color(accent).bg(accent.opacity(0.08)))
                            })
                            .text_size(px(help_row_px))
                            .line_height(px(help_row_lh))
                            .font_family(mono_font.clone())
                            .font_semibold()
                            .truncate()
                            .tooltip(move |window, cx| {
                                build_tooltip(pill_tip.as_ref(), window, cx)
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if this.overlays.recording_shortcut.as_deref()
                                        == Some(action_id)
                                    {
                                        this.overlays.recording_shortcut = None;
                                    } else {
                                        this.overlays.recording_shortcut =
                                            Some(action_id.to_string());
                                    }
                                    this.overlays.shortcut_hint_note = None;
                                    cx.notify();
                                    cx.stop_propagation();
                                }),
                            )
                            .child(badge_txt);

                        badges = badges.child(pill);
                        if is_custom && !is_rec {
                            let reset_tip = SharedString::from(format!(
                                "Reset {action_label} back to default shortcut"
                            ));
                            badges = badges.child(
                                div()
                                    .id(SharedString::from(format!("help-reset-{action_id}")))
                                    .test_support()
                                    .cursor_pointer()
                                    .flex_shrink_0()
                                    .px_1()
                                    .py(px(0.5))
                                    .rounded_sm()
                                    .bg(bg)
                                    .border_1()
                                    .border_color(border)
                                    .text_size(px(help_row_px))
                                    .line_height(px(help_row_lh))
                                    .text_color(muted_fg)
                                    .hover(|s| s.border_color(accent).text_color(accent))
                                    .tooltip(move |window, cx| {
                                        build_tooltip(reset_tip.as_ref(), window, cx)
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.reset_custom_keybinding(action_id, cx);
                                            cx.stop_propagation();
                                        }),
                                    )
                                    .child("↺"),
                            );
                        }
                    }
                    badges.into_any_element()
                } else {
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
                        .child(display_combo)
                        .into_any_element()
                };
                body = body.child(
                    div()
                        .id(SharedString::from(format!("help-row-{card_title}-{row_idx}")))
                        .test_support()
                        .w_full()
                        .rounded_sm()
                        .hover(|s| s.bg(bg.opacity(0.45)))
                        .tooltip(move |window, cx| {
                            build_tooltip(tip.as_ref(), window, cx)
                        })
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(badge_col)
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

        let cols_for_kind = |k: HelpModalKind| -> Option<&'static [&'static [HelpCardSpec]; 3]> {
            match k {
                HelpModalKind::Shortcuts => Some(&SHORTCUTS_COLS),
                HelpModalKind::Vim => Some(&VIM_COLS),
                HelpModalKind::Lexicon => Some(&LEXICON_COLS),
                HelpModalKind::Commands | HelpModalKind::Guides | HelpModalKind::WhatsNew => None,
            }
        };
        let tab_name = |k: HelpModalKind| -> &'static str {
            match k {
                HelpModalKind::Shortcuts => "Keyboard Shortcuts",
                HelpModalKind::Vim => "Prompt Vim Reference",
                HelpModalKind::Lexicon => "Lexicon Guide",
                HelpModalKind::Commands => "Slash Commands",
                HelpModalKind::Guides => "Workflow Guides",
                HelpModalKind::WhatsNew => "What's New",
            }
        };
        let short_tab_label = |k: HelpModalKind| -> &'static str {
            match k {
                HelpModalKind::Shortcuts => "Shortcuts",
                HelpModalKind::Vim => "Prompt Vim",
                HelpModalKind::Lexicon => "Lexicon",
                HelpModalKind::Commands => "Commands",
                HelpModalKind::Guides => "Guides",
                HelpModalKind::WhatsNew => "What's New",
            }
        };

        let (title, subtitle, icon) = match kind {
            HelpModalKind::Shortcuts => (
                "Keyboard Shortcuts",
                "Click any shortcut to rebind • Backspace resets • Esc cancels • Saved in config.toml",
                None,
            ),
            HelpModalKind::Vim => (
                "Prompt Vim Reference",
                "Click any shortcut to rebind • Block = Normal • Bar = Insert • Backspace resets • Esc cancels",
                Some(IconName::Terminal),
            ),
            HelpModalKind::Lexicon => (
                "Lexicon Guide",
                "Click any shortcut to rebind • Search-first lookup • 2D Constellation & 2×2 Spark Board",
                Some(IconName::BookOpen),
            ),
            HelpModalKind::Commands => (
                "Slash Commands",
                "Click any example to yank into Prompt • Multiline Comfy commands use Line 1 settings + Line 2+ prompt • /commands",
                Some(IconName::Code),
            ),
            HelpModalKind::Guides => (
                "Workflow Guides",
                "Start with Core · Quick Start • Filter by Journey or type a question • Click any chip to jump • /guide",
                Some(IconName::CircleQuestionMark),
            ),
            HelpModalKind::WhatsNew => (
                "What's New",
                "Release highlights, features, and fixes — Tab / Shift+Tab switches tabs",
                Some(IconName::Newspaper),
            ),
        };

        static EMBEDDED_CHANGELOG_RELEASES: std::sync::LazyLock<Vec<ChangelogRelease>> =
            std::sync::LazyLock::new(|| {
                parse_changelog(include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../CHANGELOG.md"
                )))
            });

        let all_changelog_releases: &[ChangelogRelease] = &EMBEDDED_CHANGELOG_RELEASES;
        let filtered_changelog_releases: Vec<ChangelogRelease> = if has_query {
            filter_changelog(all_changelog_releases, &query)
        } else {
            all_changelog_releases.to_vec()
        };
        let changelog_matched_items: usize = filtered_changelog_releases
            .iter()
            .map(ChangelogRelease::item_count)
            .sum();
        let changelog_total_items: usize = all_changelog_releases
            .iter()
            .map(ChangelogRelease::item_count)
            .sum();

        let slash_cmd_matches_query = |spec: &SlashCommandSpec| -> bool {
            if !has_query {
                return true;
            }
            let hay = {
                let mut s = format!(
                    "{} {} {}",
                    spec.cmd, spec.category, spec.description
                );
                if let Some(schema) = find_command_schema(spec.cmd) {
                    s.push(' ');
                    s.push_str(&schema.format_signature());
                    for p in schema.params {
                        s.push(' ');
                        s.push_str(p.name);
                        s.push(' ');
                        s.push_str(p.hint);
                    }
                }
                for ex in command_examples(spec.cmd) {
                    s.push(' ');
                    s.push_str(ex.snippet);
                    s.push(' ');
                    s.push_str(ex.note);
                }
                s.to_lowercase()
            };
            query_terms.iter().all(|t| hay.contains(t))
        };
        let matched_slash_commands: Vec<&'static SlashCommandSpec> = SLASH_COMMANDS
            .iter()
            .filter(|spec| slash_cmd_matches_query(spec))
            .collect();

        let guide_hits: Vec<GuideSearchHit> = if has_query {
            self.store.search_app_guide(&query, 24).unwrap_or_default()
        } else {
            Vec::new()
        };
        let count_for_kind = |k: HelpModalKind| -> (usize, usize) {
            if let Some(cols) = cols_for_kind(k) {
                count_cols(cols)
            } else if k == HelpModalKind::Commands {
                (matched_slash_commands.len(), SLASH_COMMANDS.len())
            } else if k == HelpModalKind::WhatsNew {
                if has_query {
                    (changelog_matched_items, changelog_total_items)
                } else {
                    (all_changelog_releases.len(), all_changelog_releases.len())
                }
            } else if has_query {
                (guide_hits.len(), PLAYBOOKS.len())
            } else {
                (PLAYBOOKS.len(), PLAYBOOKS.len())
            }
        };

        let (active_matched, active_total) = count_for_kind(kind);
        let other_kinds: [HelpModalKind; 5] = match kind {
            HelpModalKind::Shortcuts => [
                HelpModalKind::Vim,
                HelpModalKind::Lexicon,
                HelpModalKind::Commands,
                HelpModalKind::Guides,
                HelpModalKind::WhatsNew,
            ],
            HelpModalKind::Vim => [
                HelpModalKind::Lexicon,
                HelpModalKind::Commands,
                HelpModalKind::Guides,
                HelpModalKind::WhatsNew,
                HelpModalKind::Shortcuts,
            ],
            HelpModalKind::Lexicon => [
                HelpModalKind::Commands,
                HelpModalKind::Guides,
                HelpModalKind::WhatsNew,
                HelpModalKind::Shortcuts,
                HelpModalKind::Vim,
            ],
            HelpModalKind::Commands => [
                HelpModalKind::Guides,
                HelpModalKind::WhatsNew,
                HelpModalKind::Shortcuts,
                HelpModalKind::Vim,
                HelpModalKind::Lexicon,
            ],
            HelpModalKind::Guides => [
                HelpModalKind::WhatsNew,
                HelpModalKind::Shortcuts,
                HelpModalKind::Vim,
                HelpModalKind::Lexicon,
                HelpModalKind::Commands,
            ],
            HelpModalKind::WhatsNew => [
                HelpModalKind::Shortcuts,
                HelpModalKind::Vim,
                HelpModalKind::Lexicon,
                HelpModalKind::Commands,
                HelpModalKind::Guides,
            ],
        };
        let best_other = other_kinds
            .into_iter()
            .enumerate()
            .map(|(idx, k)| (idx, k, count_for_kind(k).0))
            .max_by_key(|(idx, _, m)| (*m, std::cmp::Reverse(*idx)))
            .map(|(_, k, m)| (k, m))
            .unwrap_or((kind.next(), 0));
        let (switch_target, other_matched) = best_other;
        let other_tab_name = tab_name(switch_target);
        let next_tab = kind.next();
        let next_matched = count_for_kind(next_tab).0;
        let switch_label = if has_query && next_matched > 0 {
            format!("{} (F1) • {next_matched}", short_tab_label(next_tab))
        } else {
            format!("{} (F1)", short_tab_label(next_tab))
        };

        let count_badge = if kind == HelpModalKind::Commands {
            if has_query {
                format!("{active_matched} / {active_total}")
            } else {
                format!("{} commands", SLASH_COMMANDS.len())
            }
        } else if kind == HelpModalKind::Guides {
            if has_query {
                format!("{} hit{}", active_matched, if active_matched == 1 { "" } else { "s" })
            } else {
                format!("{} guides", PLAYBOOKS.len())
            }
        } else if kind == HelpModalKind::WhatsNew {
            if has_query {
                format!(
                    "{} match{}",
                    active_matched,
                    if active_matched == 1 { "" } else { "es" }
                )
            } else {
                format!("{} releases", all_changelog_releases.len())
            }
        } else if has_query {
            format!("{active_matched} / {active_total}")
        } else {
            format!("{active_total} keys")
        };

        let body_el = if kind == HelpModalKind::Commands {
            let active_cat = self.overlays.help_commands_category;
            let primary_fg = cx.theme().primary_foreground;
            let categories: &[Option<&'static str>] = &[
                None,
                Some("Kōbō"),
                Some("Vision"),
                Some("Web"),
                Some("Workspace"),
                Some("Dataspace"),
                Some("Tables"),
                Some("Creative"),
                Some("Writing"),
                Some("App"),
            ];
            let visible_cmds: Vec<&'static SlashCommandSpec> = matched_slash_commands
                .iter()
                .copied()
                .filter(|spec| active_cat.is_none() || Some(spec.category) == active_cat)
                .collect();

            let mut cat_bar = div()
                .id("help-commands-category-bar")
                .test_support()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1();
            for &cat_opt in categories {
                let is_sel = active_cat == cat_opt;
                let cat_lbl = cat_opt.unwrap_or("All");
                let cat_cnt = matched_slash_commands
                    .iter()
                    .filter(|s| cat_opt.is_none() || Some(s.category) == cat_opt)
                    .count();
                cat_bar = cat_bar.child(
                    div()
                        .id(SharedString::from(format!(
                            "help-cmd-cat-{}",
                            if cat_lbl == "Kōbō" {
                                "kobo".to_string()
                            } else {
                                cat_lbl.to_lowercase()
                            }
                        )))
                        .test_support()
                        .cursor_pointer()
                        .px_1p5()
                        .py_0p5()
                        .rounded_sm()
                        .border_1()
                        .border_color(if is_sel { accent } else { border })
                        .bg(if is_sel { accent } else { panel })
                        .text_base()
                        .font_semibold()
                        .text_color(if is_sel { primary_fg } else { fg })
                        .hover(|s| {
                            if is_sel {
                                s
                            } else {
                                s.border_color(accent).text_color(accent)
                            }
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.overlays.help_commands_category = cat_opt;
                                this.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
                                cx.notify();
                                cx.stop_propagation();
                            }),
                        )
                        .child(format!("{cat_lbl} ({cat_cnt})")),
                );
            }

            let matched_aliases: Vec<&'static SlashCommandSpec> = if has_query {
                SLASH_COMMAND_ALIASES
                    .iter()
                    .filter(|a| {
                        let hay = format!("{} {} {}", a.cmd, a.category, a.description)
                            .to_lowercase();
                        query_terms.iter().all(|t| hay.contains(t))
                    })
                    .collect()
            } else {
                Vec::new()
            };

            if visible_cmds.is_empty() && matched_aliases.is_empty() {
                div()
                    .id("jinrai-help-empty")
                    .test_support()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(cat_bar)
                    .child(
                        div()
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
                                    .child(format!(
                                        "No slash commands matching \"{query}\"{}.",
                                        active_cat
                                            .map(|c| format!(" in {c}"))
                                            .unwrap_or_default()
                                    )),
                            )
                            .when(active_cat.is_some(), |el| {
                                el.child(
                                    Button::new("help-cmd-reset-cat")
                                        .outline()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .label("Show All Categories")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.overlays.help_commands_category = None;
                                            cx.notify();
                                        })),
                                )
                            })
                            .when(other_matched > 0, |el| {
                                el.child(
                                    Button::new("help-empty-switch")
                                        .primary()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .icon(Icon::new(IconName::CircleQuestionMark))
                                        .label(format!(
                                            "Show {other_matched} match{} in {other_tab_name}",
                                            if other_matched == 1 { "" } else { "es" }
                                        ))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.overlays.help_modal = Some(switch_target);
                                            this.overlays
                                                .help_search_input
                                                .update(cx, |inp, cx| inp.focus(window, cx));
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                    .into_any_element()
            } else {
                let render_cmd_card = |spec: &'static SlashCommandSpec, cx: &mut Context<Self>| {
                    let schema = find_command_schema(spec.cmd);
                    let sig = schema
                        .map(|s| s.format_signature())
                        .unwrap_or_else(|| spec.cmd.to_string());
                    let is_multiline = schema.is_some_and(|s| s.body_on_newline());
                    let examples = command_examples(spec.cmd);
                    let slug = spec.cmd.trim_start_matches('/');

                    let mut card = div()
                        .id(SharedString::from(format!("help-cmd-card-{slug}")))
                        .test_support()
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
                                .flex()
                                .items_start()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_family(mono_font.clone())
                                        .font_semibold()
                                        .text_base()
                                        .text_color(accent)
                                        .child(sig),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .when(is_multiline, |row| {
                                            row.child(
                                                div()
                                                    .px_1p5()
                                                    .py(px(0.5))
                                                    .rounded_sm()
                                                    .bg(accent.opacity(0.14))
                                                    .border_1()
                                                    .border_color(accent.opacity(0.35))
                                                    .text_base()
                                                    .text_color(accent)
                                                    .child("2-line"),
                                            )
                                        })
                                        .child(
                                            div()
                                                .px_1p5()
                                                .py(px(0.5))
                                                .rounded_sm()
                                                .bg(bg)
                                                .border_1()
                                                .border_color(border)
                                                .text_base()
                                                .text_color(muted_fg)
                                                .child(spec.category),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(fg)
                                .child(sc_hint(spec.description)),
                        );

                    if let Some(sc) = schema
                        && !sc.params.is_empty()
                    {
                        let mut params_row = div().flex().flex_wrap().items_center().gap_1();
                        for p in sc.params {
                            let label = if p.required {
                                format!("<{}>", p.name)
                            } else {
                                format!("[{}]", p.name)
                            };
                            let p_tip = format!("{label}: {}", p.hint);
                            params_row = params_row.child(
                                div()
                                    .id(SharedString::from(format!(
                                        "help-cmd-param-{slug}-{}",
                                        p.name
                                    )))
                                    .px_1p5()
                                    .py(px(0.5))
                                    .rounded_sm()
                                    .bg(bg)
                                    .border_1()
                                    .border_color(if p.required {
                                        accent.opacity(0.45)
                                    } else {
                                        border
                                    })
                                    .font_family(mono_font.clone())
                                    .text_base()
                                    .text_color(if p.required { fg } else { muted_fg })
                                    .tooltip(move |window, cx| {
                                        build_tooltip(&p_tip, window, cx)
                                    })
                                    .child(label),
                            );
                        }
                        card = card.child(params_row);
                    }

                    if !examples.is_empty() {
                        let mut ex_col = div().flex().flex_col().gap_1().pt_0p5();
                        for (ei, ex) in examples.iter().enumerate() {
                            let snip = ex.snippet;
                            let mut code_lines = div().flex_1().min_w_0().flex().flex_col();
                            for line in snip.lines() {
                                code_lines = code_lines.child(
                                    div()
                                        .font_family(mono_font.clone())
                                        .text_base()
                                        .text_color(fg)
                                        .child(line.to_string()),
                                );
                            }
                            ex_col = ex_col.child(
                                div()
                                    .id(SharedString::from(format!(
                                        "help-cmd-ex-{slug}-{ei}"
                                    )))
                                    .test_support()
                                    .w_full()
                                    .px_2()
                                    .py_1()
                                    .rounded_sm()
                                    .bg(bg)
                                    .border_1()
                                    .border_color(border)
                                    .hover(|s| s.border_color(accent).bg(accent.opacity(0.08)))
                                    .cursor_pointer()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .tooltip(|window, cx| {
                                        build_tooltip(
                                            "Click to yank this example into Prompt",
                                            window,
                                            cx,
                                        )
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            this.overlays.help_modal = None;
                                            this.clear_shortcut_recording_state();
                                            if this.prime_prompt_from_slash_text(
                                                snip, true, window, cx,
                                            ) {
                                                this.status_text = SharedString::from(format!(
                                                    "Primed `{}` example in command mode",
                                                    spec.cmd
                                                ));
                                            } else {
                                                this.pull_text_into_prompt(
                                                    snip.to_string(),
                                                    format!(
                                                        "Yanked `{}` example into Prompt",
                                                        spec.cmd
                                                    ),
                                                    window,
                                                    cx,
                                                );
                                            }
                                            cx.notify();
                                            cx.stop_propagation();
                                        }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_start()
                                            .justify_between()
                                            .gap_2()
                                            .child(code_lines)
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_base()
                                                    .font_semibold()
                                                    .text_color(accent)
                                                    .child("↑ Yank"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .text_color(muted_fg)
                                            .child(ex.note),
                                    ),
                            );
                        }
                        card = card.child(ex_col);
                    }
                    card
                };

                let mut left_col = div().flex_1().min_w_0().flex().flex_col().gap_2();
                let mut right_col = div().flex_1().min_w_0().flex().flex_col().gap_2();
                for (i, spec) in visible_cmds.iter().enumerate() {
                    let card = render_cmd_card(spec, cx);
                    if i % 2 == 0 {
                        left_col = left_col.child(card);
                    } else {
                        right_col = right_col.child(card);
                    }
                }

                let mut wrap = div()
                    .id("help-commands-scroll")
                    .test_support()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(cat_bar);

                if !visible_cmds.is_empty() {
                    wrap = wrap.child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap_2()
                            .child(left_col)
                            .when(visible_cmds.len() > 1, |el| el.child(right_col)),
                    );
                }

                if !matched_aliases.is_empty() {
                    let mut alias_box = div()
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
                                .font_semibold()
                                .text_color(accent)
                                .child("Matching Shortcut Aliases"),
                        );
                    for a in matched_aliases {
                        alias_box = alias_box.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .font_family(mono_font.clone())
                                        .font_semibold()
                                        .text_base()
                                        .text_color(accent)
                                        .child(a.cmd),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .text_color(muted_fg)
                                        .child(a.description),
                                ),
                        );
                    }
                    wrap = wrap.child(alias_box);
                }

                wrap.into_any_element()
            }
        } else if kind == HelpModalKind::WhatsNew {
            if filtered_changelog_releases.is_empty() {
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
                            .child(format!("No changelog matches for \"{query}\".")),
                    )
                    .when(other_matched > 0, |el| {
                        el.child(
                            Button::new("help-empty-switch")
                                .primary()
                                .large()
                                .h(px(28.))
                                .px_2()
                                .icon(Icon::new(IconName::CircleQuestionMark))
                                .label(format!(
                                    "Show {other_matched} match{} in {other_tab_name}",
                                    if other_matched == 1 { "" } else { "es" }
                                ))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.clear_shortcut_recording_state();
                                    this.overlays.help_modal = Some(switch_target);
                                    this.overlays.help_search_input
                                        .update(cx, |inp, cx| inp.focus(window, cx));
                                    cx.notify();
                                })),
                        )
                    })
                    .into_any_element()
            } else {
                let mut list = div()
                    .id("help-whats-new-scroll")
                    .test_support()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .pr_1();

                for (rel_idx, rel) in filtered_changelog_releases.iter().enumerate() {
                    let version_label = if rel.is_unreleased {
                        "Unreleased".to_string()
                    } else {
                        format!("v{}", rel.version)
                    };
                    let is_latest = rel_idx == 0;

                    let mut sections_col = div().flex().flex_col().gap_2();
                    for sec in &rel.sections {
                        let sec_color = match sec.heading.as_str() {
                            "Highlights" => accent,
                            "Added" => theme.success,
                            "Fixed" => theme.warning,
                            _ => muted_fg,
                        };
                        let mut items_col = div().flex().flex_col().gap_1();
                        for item in &sec.items {
                            let item_md = if let Some(lead) = &item.lead {
                                sc_hint(format!("**{lead}:** {}", item.body))
                            } else {
                                sc_hint(&item.body)
                            };
                            items_col = items_col.child(
                                div()
                                    .flex()
                                    .items_start()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_base()
                                            .text_color(sec_color)
                                            .child("•"),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_base()
                                            .text_color(fg)
                                            .child(render_inline_markdown_text(&item_md, accent, fg)),
                                    ),
                            );
                        }

                        sections_col = sections_col.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(sec_color)
                                        .child(sec.heading.clone()),
                                )
                                .child(items_col),
                        );
                    }

                    list = list.child(
                        div()
                            .id(SharedString::from(format!(
                                "whats-new-release-{}",
                                rel.version
                            )))
                            .test_support()
                            .w_full()
                            .p_3()
                            .gap_2()
                            .flex()
                            .flex_col()
                            .rounded_md()
                            .bg(panel)
                            .border_1()
                            .border_color(if is_latest {
                                accent.opacity(0.6)
                            } else {
                                border
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .pb_1()
                                    .border_b_1()
                                    .border_color(border.opacity(0.75))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .px_2()
                                                    .py(px(1.))
                                                    .rounded_sm()
                                                    .bg(if is_latest {
                                                        accent.opacity(0.18)
                                                    } else {
                                                        bg
                                                    })
                                                    .border_1()
                                                    .border_color(if is_latest {
                                                        accent.opacity(0.55)
                                                    } else {
                                                        border
                                                    })
                                                    .font_family(mono_font.clone())
                                                    .font_semibold()
                                                    .text_base()
                                                    .text_color(if is_latest { accent } else { fg })
                                                    .child(version_label),
                                            )
                                            .when_some(rel.date.clone(), |el, dt| {
                                                el.child(
                                                    div()
                                                        .text_base()
                                                        .font_family(mono_font.clone())
                                                        .text_color(muted_fg)
                                                        .child(dt),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_family(mono_font.clone())
                                            .text_color(muted_fg)
                                            .child(format!(
                                                "{} change{}",
                                                rel.item_count(),
                                                if rel.item_count() == 1 { "" } else { "s" }
                                            )),
                                    ),
                            )
                            .child(sections_col),
                    );
                }

                list.into_any_element()
            }
        } else if kind == HelpModalKind::Guides {
            let success_col = cx.theme().success;
            let primary_fg = cx.theme().primary_foreground;
            let render_playbook_card = |pb: &'static Playbook, cx: &mut Context<Self>| {
                let mut steps_col = div().flex().flex_col().gap_1();
                for (si, step) in pb.steps.iter().enumerate() {
                    steps_col = steps_col.child(
                        div()
                            .flex()
                            .items_start()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .font_family(mono_font.clone())
                                    .font_semibold()
                                    .text_base()
                                    .text_color(accent)
                                    .child(format!("{}.", si + 1)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_base()
                                    .text_color(fg)
                                    .child(render_inline_markdown_text(&sc_hint(step), accent, fg)),
                            ),
                    );
                }

                let mut badges_row = div().flex().flex_wrap().items_center().gap_1();
                for &sc in pb.shortcuts {
                    badges_row = badges_row.child(
                        div()
                            .px_1p5()
                            .py(px(0.5))
                            .rounded_sm()
                            .bg(bg)
                            .border_1()
                            .border_color(border)
                            .text_base()
                            .font_family(mono_font.clone())
                            .text_color(fg)
                            .child(sc_hint(sc)),
                    );
                }
                for &cmd in pb.commands {
                    badges_row = badges_row.child(
                        div()
                            .px_1p5()
                            .py(px(0.5))
                            .rounded_sm()
                            .bg(accent.opacity(0.14))
                            .border_1()
                            .border_color(accent.opacity(0.35))
                            .text_base()
                            .font_family(mono_font.clone())
                            .text_color(accent)
                            .child(cmd),
                    );
                }

                let mut actions_row = div().flex().flex_wrap().items_center().gap_1p5().pt_1();
                for (ai, act) in pb.actions.iter().enumerate() {
                    let target = act.target;
                    let is_yank = target.starts_with("yank:");
                    let prefix = if is_yank { "↑ " } else { "▶ " };
                    let tip = if let Some(cmd) = target.strip_prefix("yank:") {
                        SharedString::from(format!("Yank `{cmd}` into Prompt"))
                    } else {
                        SharedString::from(format!("Open {}", act.label))
                    };
                    actions_row = actions_row.child(
                        div()
                            .id(SharedString::from(format!(
                                "guide-pb-act-{}-{ai}",
                                pb.id
                            )))
                            .test_support()
                            .cursor_pointer()
                            .px_2()
                            .py(px(2.))
                            .rounded_sm()
                            .bg(bg)
                            .border_1()
                            .border_color(accent.opacity(0.50))
                            .text_base()
                            .font_semibold()
                            .text_color(accent)
                            .hover(|s| s.bg(accent.opacity(0.14)).border_color(accent))
                            .tooltip(move |window, cx| {
                                build_tooltip(tip.as_ref(), window, cx)
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.overlays.help_modal = None;
                                    if let Some(cmd) = target.strip_prefix("yank:") {
                                        this.pull_text_into_prompt(
                                            cmd.to_string(),
                                            format!("Yanked `{cmd}` into Prompt"),
                                            window,
                                            cx,
                                        );
                                    } else if let Some(open_act) = target.strip_prefix("open:") {
                                        this.execute_guide_open_action(open_act, window, cx);
                                    }
                                    cx.notify();
                                    cx.stop_propagation();
                                }),
                            )
                            .child(format!("{prefix}{}", act.label)),
                    );
                }

                let (stage_fg, stage_bg, stage_bd) = match pb.stage {
                    GuideStage::Beginner => (
                        success_col,
                        success_col.opacity(0.14),
                        success_col.opacity(0.45),
                    ),
                    GuideStage::Intermediate => (
                        accent,
                        accent.opacity(0.14),
                        accent.opacity(0.45),
                    ),
                    GuideStage::Advanced => {
                        let amber: Hsla = rgb(0xf59e0b).into();
                        (amber, amber.opacity(0.14), amber.opacity(0.45))
                    }
                };
                div()
                    .id(SharedString::from(format!("help-guide-card-{}", pb.id)))
                    .test_support()
                    .w_full()
                    .p_2p5()
                    .gap_1p5()
                    .flex()
                    .flex_col()
                    .rounded_md()
                    .bg(panel)
                    .border_1()
                    .border_color(border)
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
                                    .text_color(fg)
                                    .child(pb.title),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py(px(1.))
                                            .rounded_sm()
                                            .bg(stage_bg)
                                            .border_1()
                                            .border_color(stage_bd)
                                            .text_base()
                                            .font_semibold()
                                            .text_color(stage_fg)
                                            .child(pb.stage.label()),
                                    )
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py(px(1.))
                                            .rounded_sm()
                                            .bg(bg)
                                            .border_1()
                                            .border_color(border)
                                            .text_base()
                                            .text_color(muted_fg)
                                            .child(pb.category),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(muted_fg)
                            .child(render_inline_markdown_text(&sc_hint(pb.goal), accent, fg)),
                    )
                    .child(steps_col)
                    .when(!pb.next_step.is_empty(), |el| {
                        el.child(
                            div()
                                .text_base()
                                .text_color(muted_fg)
                                .child(render_inline_markdown_text(
                                    &sc_hint(format!("Next → {}", pb.next_step)),
                                    accent,
                                    fg,
                                )),
                        )
                    })
                    .when(!pb.shortcuts.is_empty() || !pb.commands.is_empty(), |el| {
                        el.child(badges_row)
                    })
                    .when(!pb.actions.is_empty(), |el| el.child(actions_row))
            };

            let active_journey = self.overlays.help_guide_journey;
            let mut matched_playbooks: Vec<&'static Playbook> = if has_query {
                guide_hits
                    .iter()
                    .filter(|h| h.kind == GuideEntryKind::Playbook)
                    .filter_map(|h| PLAYBOOKS.iter().find(|p| p.id == h.id))
                    .filter(|p| active_journey == GuideJourney::All || p.journey == active_journey)
                    .collect()
            } else {
                PLAYBOOKS
                    .iter()
                    .filter(|p| active_journey == GuideJourney::All || p.journey == active_journey)
                    .collect()
            };
            if !has_query && active_journey != GuideJourney::All {
                matched_playbooks.sort_by_key(|p| p.stage.rank());
            }
            let matched_other_hits: Vec<&GuideSearchHit> = if has_query {
                guide_hits
                    .iter()
                    .filter(|h| h.kind != GuideEntryKind::Playbook)
                    .collect()
            } else {
                Vec::new()
            };

            let mut journey_bar = div()
                .id("help-guide-journey-bar")
                .test_support()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .pb_1();
            let mut pills = div().flex().flex_wrap().items_center().gap_1p5();
            for j in GuideJourney::ALL {
                let is_active = j == active_journey;
                let j_count = if j == GuideJourney::All {
                    PLAYBOOKS.len()
                } else {
                    PLAYBOOKS.iter().filter(|p| p.journey == j).count()
                };
                pills = pills.child(
                    div()
                        .id(SharedString::from(format!(
                            "help-guide-journey-{}",
                            j.id_slug()
                        )))
                        .test_support()
                        .cursor_pointer()
                        .px_2()
                        .py(px(2.))
                        .rounded_sm()
                        .border_1()
                        .when(is_active, |el| {
                            el.bg(accent)
                                .border_color(accent)
                                .text_color(primary_fg)
                        })
                        .when(!is_active, |el| {
                            el.bg(panel)
                                .border_color(border)
                                .text_color(fg)
                                .hover(|s| s.border_color(accent))
                        })
                        .text_base()
                        .font_semibold()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.overlays.help_guide_journey = j;
                                cx.notify();
                                cx.stop_propagation();
                            }),
                        )
                        .child(format!("{} ({j_count})", j.label())),
                );
            }
            journey_bar = journey_bar.child(pills).child(
                div()
                    .text_base()
                    .text_color(muted_fg)
                    .child(active_journey.tagline()),
            );

            if matched_playbooks.is_empty() && matched_other_hits.is_empty() {
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(journey_bar)
                    .child(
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
                                    .child(render_inline_markdown_text(
                                        &format!(
                                            "No matching guides for \"{query}\". Try `/guide {query}` in Prompt for a guided walkthrough."
                                        ),
                                        accent,
                                        fg,
                                    )),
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
                            }),
                    )
                    .into_any_element()
            } else {
                let mut left_col = div().flex_1().min_w_0().flex().flex_col().gap_2();
                let mut right_col = div().flex_1().min_w_0().flex().flex_col().gap_2();
                for (i, pb) in matched_playbooks.iter().enumerate() {
                    let card = render_playbook_card(pb, cx);
                    if i % 2 == 0 {
                        left_col = left_col.child(card);
                    } else {
                        right_col = right_col.child(card);
                    }
                }

                let mut scroll_inner = div()
                    .id("help-guides-scroll")
                    .test_support()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(journey_bar);

                if !matched_playbooks.is_empty() {
                    scroll_inner = scroll_inner.child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap_2()
                            .child(left_col)
                            .when(matched_playbooks.len() > 1, |el| el.child(right_col)),
                    );
                }

                if !matched_other_hits.is_empty() {
                    let mut caps_box = div()
                        .w_full()
                        .p_2()
                        .gap_1p5()
                        .flex()
                        .flex_col()
                        .rounded_md()
                        .bg(panel)
                        .border_1()
                        .border_color(border)
                        .child(
                            div()
                                .text_base()
                                .font_semibold()
                                .text_color(accent)
                                .child(format!(
                                    "Matching Controls, Commands & Shortcuts ({})",
                                    matched_other_hits.len()
                                )),
                        );
                    for (hi, hit) in matched_other_hits.iter().enumerate() {
                        let open_act = hit.open_action.clone();
                        let cmd_str = hit.command.clone();
                        let title_s = hit.title.clone();
                        let loc_s = hit.ui_location.clone();
                        let title_click = title_s.clone();
                        let loc_click = loc_s.clone();
                        let pill = if !hit.command.is_empty() {
                            hit.command.clone()
                        } else {
                            hit.shortcut.clone()
                        };
                        let sum_s = hit.summary.clone();
                        let kind_badge = hit.kind.badge();
                        caps_box = caps_box.child(
                            div()
                                .id(SharedString::from(format!("help-guide-cap-{hi}")))
                                .test_support()
                                .w_full()
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .bg(bg)
                                .border_1()
                                .border_color(border.opacity(0.75))
                                .cursor_pointer()
                                .hover(|s| s.border_color(accent))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        this.overlays.help_modal = None;
                                        if !open_act.is_empty() {
                                            this.execute_guide_open_action(&open_act, window, cx);
                                        } else if !cmd_str.is_empty() {
                                            let yank = if cmd_str.ends_with(' ') {
                                                cmd_str.clone()
                                            } else {
                                                format!("{cmd_str} ")
                                            };
                                            this.pull_text_into_prompt(
                                                yank,
                                                format!("Yanked `{cmd_str}` into Prompt"),
                                                window,
                                                cx,
                                            );
                                        } else {
                                            this.status_text = SharedString::from(format!(
                                                "{title_click} — {loc_click}"
                                            ));
                                        }
                                        cx.notify();
                                        cx.stop_propagation();
                                    }),
                                )
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .px_1p5()
                                        .py(px(0.5))
                                        .rounded_sm()
                                        .bg(accent.opacity(0.14))
                                        .text_base()
                                        .font_semibold()
                                        .text_color(accent)
                                        .child(kind_badge),
                                )
                                .when(!pill.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .flex_shrink_0()
                                            .px_1p5()
                                            .py(px(0.5))
                                            .rounded_sm()
                                            .bg(panel)
                                            .border_1()
                                            .border_color(border)
                                            .text_base()
                                            .font_family(mono_font.clone())
                                            .text_color(fg)
                                            .child(pill),
                                    )
                                })
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(fg)
                                        .child(title_s),
                                )
                                .when(!loc_s.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .flex_shrink_0()
                                            .text_base()
                                            .text_color(muted_fg)
                                            .child(format!("• {loc_s}")),
                                    )
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_base()
                                        .text_color(muted_fg)
                                        .truncate()
                                        .child(render_inline_markdown_text(
                                            &sc_hint(&sum_s),
                                            accent,
                                            fg,
                                        )),
                                ),
                        );
                    }
                    scroll_inner = scroll_inner.child(caps_box);
                }

                scroll_inner.into_any_element()
            }
        } else {
            let active_cols = cols_for_kind(kind).unwrap();
            let mut rendered_cols = Vec::new();
            for col_cards in active_cols {
                let cards: Vec<_> = col_cards
                    .iter()
                    .filter_map(|&(card_title, rows)| render_card(card_title, rows, cx))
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

            if rendered_cols.is_empty() {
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
                                    this.clear_shortcut_recording_state();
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
            }
        };

        div()
            .id("jinrai-help-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .bg(gpui_kit::black().opacity(0.50))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.overlays.help_modal = None;
                    this.clear_shortcut_recording_state();
                    this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.notify();
                }),
            )
            .child(
                self.decorate_movable_resizable_modal(
                    ModalKind::Help,
                    div()
                        .id("jinrai-help-panel")
                        .key_context("HelpModal")
                        .p_2p5()
                        .gap_1p5()
                        .flex()
                        .flex_col()
                        .rounded_lg()
                        .bg(bg)
                        .border_1()
                        .border_color(border)
                        .shadow_lg()
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .pb_1p5()
                                .border_b_1()
                                .border_color(border)
                                .child(
                                    self.modal_drag_title_wrap(ModalKind::Help, cx)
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
                                                    .bg(panel)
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
                                            .w(px(260.))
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
                                                        .outline()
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
                                            .flex_shrink_0()
                                            .px_1p5()
                                            .py(px(2.))
                                            .rounded_sm()
                                            .bg(panel)
                                            .border_1()
                                            .border_color(border)
                                            .text_base()
                                            .font_family(mono_font.clone())
                                            .text_color(if has_query && active_matched == 0 {
                                                danger
                                            } else if has_query {
                                                accent
                                            } else {
                                                muted_fg
                                            })
                                            .child(count_badge),
                                    )
                                    .when(is_rebindable_tab && conflict_action_count > 0, |el| {
                                        el.child(
                                            div()
                                                .id("jinrai-help-conflict-count")
                                                .test_support()
                                                .flex_shrink_0()
                                                .px_1p5()
                                                .py(px(2.))
                                                .rounded_sm()
                                                .bg(warning.opacity(0.16))
                                                .border_1()
                                                .border_color(warning)
                                                .text_base()
                                                .font_family(mono_font.clone())
                                                .font_semibold()
                                                .text_color(warning)
                                                .child(format!(
                                                    "⚠ {conflict_action_count} conflict{}",
                                                    if conflict_action_count == 1 { "" } else { "s" }
                                                )),
                                        )
                                    })
                                    .child(
                                        Button::new("help-modal-close")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::X))
                                            .tooltip("Close (Esc)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.overlays.help_modal = None;
                                                this.clear_shortcut_recording_state();
                                                this.prompt.input
                                                    .update(cx, |ed, cx| ed.focus(window, cx));
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .when(
                        is_rebindable_tab
                            && (recording_action.is_some()
                                || active_conflict.is_some()
                                || hint_note.is_some()),
                        |el| {
                            let is_rec = recording_action.is_some();
                            let show_conflict_actions = !is_rec && active_conflict.is_some();
                            let other_label = active_conflict
                                .as_ref()
                                .and_then(|c| c.conflicting_ids.first().copied())
                                .and_then(crate::keybindings::find_customizable_action)
                                .map(|s| s.label)
                                .unwrap_or("Other");
                            let msg = if let Some(ref act_id) = recording_action {
                                let spec = crate::keybindings::find_customizable_action(act_id);
                                let lbl = spec.map(|s| s.label).unwrap_or(act_id.as_str());
                                let allows_single =
                                    spec.is_some_and(|s| s.scope.allows_single_key());
                                if let Some(ref hint) = hint_note {
                                    format!("Recording \"{lbl}\" — {hint}")
                                } else if allows_single {
                                    format!(
                                        "Recording shortcut for \"{lbl}\" — press any key or combo • Backspace resets • Esc cancels"
                                    )
                                } else {
                                    format!(
                                        "Recording shortcut for \"{lbl}\" — press new key combo (Ctrl/Alt/Cmd + key or F-key) • Backspace resets • Esc cancels"
                                    )
                                }
                            } else if let Some(ref c) = active_conflict {
                                format!("⚠ {}", c.message)
                            } else {
                                hint_note.clone().unwrap_or_default().to_string()
                            };
                            let bar_col = if is_rec { accent } else { warning };
                            el.child(
                                div()
                                    .id("jinrai-help-rebind-banner")
                                    .test_support()
                                    .flex_shrink_0()
                                    .w_full()
                                    .px_2p5()
                                    .py_1()
                                    .rounded_sm()
                                    .bg(bar_col.opacity(0.14))
                                    .border_1()
                                    .border_color(bar_col.opacity(0.65))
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
                                            .text_color(fg)
                                            .child(msg),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .when(show_conflict_actions, |row| {
                                                row.child(
                                                    Button::new("help-conflict-swap")
                                                        .primary()
                                                        .large()
                                                        .h(px(26.))
                                                        .px_2()
                                                        .icon(Icon::new(IconName::ArrowLeftRight))
                                                        .label("Swap")
                                                        .tooltip(format!(
                                                            "Swap shortcuts cleanly with \"{other_label}\""
                                                        ))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.swap_conflicting_keybinding(cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new("help-conflict-rebind-other")
                                                        .outline()
                                                        .large()
                                                        .h(px(26.))
                                                        .px_2()
                                                        .label(format!("Rebind {other_label}"))
                                                        .tooltip(format!(
                                                            "Pick a new shortcut for \"{other_label}\""
                                                        ))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.rebind_conflicting_other(cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new("help-conflict-undo")
                                                        .outline()
                                                        .large()
                                                        .h(px(26.))
                                                        .px_2()
                                                        .icon(Icon::new(IconName::RotateCcw))
                                                        .label("Undo")
                                                        .tooltip("Revert this shortcut change")
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.undo_conflicting_keybinding(cx);
                                                        })),
                                                )
                                            })
                                            .child(
                                                Button::new("help-rebind-banner-dismiss")
                                                    .outline()
                                                    .xsmall()
                                                    .icon(Icon::new(IconName::X))
                                                    .tooltip(if is_rec {
                                                        "Cancel shortcut recording (Esc)"
                                                    } else {
                                                        "Dismiss notice"
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.clear_shortcut_recording_state();
                                                        cx.notify();
                                                    })),
                                            ),
                                    ),
                            )
                        },
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .id("jinrai-help-body-scroll")
                                    .test_support()
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.overlays.help_scroll)
                                    .pr_3()
                                    .child(body_el),
                            )
                            .child(Scrollbar::vertical(&self.overlays.help_scroll)),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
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
                                            .tooltip("Close Help (Esc)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.overlays.help_modal = None;
                                                this.clear_shortcut_recording_state();
                                                this.prompt.input
                                                    .update(cx, |ed, cx| ed.focus(window, cx));
                                                cx.notify();
                                            })),
                                    )
                                    .when(
                                        is_rebindable_tab && !custom_keybindings.is_empty(),
                                        |el| {
                                            let tab_ids =
                                                crate::keybindings::action_ids_for_help_tab(kind);
                                            let tab_custom_count = tab_ids
                                                .iter()
                                                .filter(|id| custom_keybindings.contains_key(**id))
                                                .count();
                                            let total_custom_count = custom_keybindings.len();
                                            let tab_lbl = short_tab_label(kind);
                                            el.when(tab_custom_count > 0, |row| {
                                                row.child(
                                                    Button::new("help-reset-tab-keybindings")
                                                        .outline()
                                                        .large()
                                                        .h(px(28.))
                                                        .px_2()
                                                        .icon(Icon::new(IconName::RotateCcw))
                                                        .label(format!(
                                                            "Reset {tab_lbl} ({tab_custom_count})"
                                                        ))
                                                        .tooltip(format!(
                                                            "Reset custom shortcuts on the {tab_lbl} tab back to defaults"
                                                        ))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.reset_tab_custom_keybindings(
                                                                    kind, cx,
                                                                );
                                                            },
                                                        )),
                                                )
                                            })
                                            .when(total_custom_count > tab_custom_count, |row| {
                                                row.child(
                                                    Button::new("help-reset-all-keybindings")
                                                        .outline()
                                                        .large()
                                                        .h(px(28.))
                                                        .px_2()
                                                        .icon(Icon::new(IconName::RotateCcw))
                                                        .label(format!(
                                                            "Reset All ({total_custom_count})"
                                                        ))
                                                        .tooltip(
                                                            "Reset all custom shortcuts across every tab",
                                                        )
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.reset_all_custom_keybindings(cx);
                                                        })),
                                                )
                                            })
                                        },
                                    )
                                    .child(
                                        Button::new("help-footer-switch")
                                            .outline()
                                            .large().h(px(28.)).px_2()
                                            .icon(Icon::new(IconName::CircleQuestionMark))
                                            .label(switch_label)
                                            .tooltip("Cycle to the next Help tab (Tab / F1 • Shift+Tab goes back)")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.clear_shortcut_recording_state();
                                                this.overlays.help_modal = Some(next_tab);
                                                this.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
                                                this.overlays.help_search_input
                                                    .update(cx, |inp, cx| inp.focus(window, cx));
                                                cx.notify();
                                            })),
                                    )
                                    .children(
                                        [
                                            HelpModalKind::Shortcuts,
                                            HelpModalKind::Vim,
                                            HelpModalKind::Lexicon,
                                            HelpModalKind::Commands,
                                            HelpModalKind::Guides,
                                            HelpModalKind::WhatsNew,
                                        ]
                                        .into_iter()
                                        .map(|tab_k| {
                                            let is_cur = tab_k == kind;
                                            let m_cnt = count_for_kind(tab_k).0;
                                            let lbl = if has_query {
                                                format!("{} ({m_cnt})", short_tab_label(tab_k))
                                            } else {
                                                short_tab_label(tab_k).to_string()
                                            };
                                            div()
                                                .id(SharedString::from(format!(
                                                    "help-tab-{}",
                                                    short_tab_label(tab_k)
                                                )))
                                                .test_support()
                                                .cursor_pointer()
                                                .px_2()
                                                .py_0p5()
                                                .rounded_sm()
                                                .text_base()
                                                .font_semibold()
                                                .bg(if is_cur {
                                                    accent.opacity(0.18)
                                                } else {
                                                    gpui_kit::transparent_black()
                                                })
                                                .text_color(if is_cur { accent } else { muted_fg })
                                                .hover(|s| s.text_color(fg))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, window, cx| {
                                                        this.clear_shortcut_recording_state();
                                                        this.overlays.help_modal = Some(tab_k);
                                                        this.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
                                                        this.overlays.help_search_input.update(
                                                            cx,
                                                            |inp, cx| inp.focus(window, cx),
                                                        );
                                                        cx.notify();
                                                        cx.stop_propagation();
                                                    }),
                                                )
                                                .child(lbl)
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .text_color(fg.opacity(0.80))
                                    .child("F1 cycles help • Esc closes • Type to filter • Hover any row"),
                            ),
                    )
                    .test_support(),
                    cx,
                ),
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
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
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
                            .child(Icon::new(IconName::Flame).small().text_color(theme.danger))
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
                                    .icon(Icon::new(IconName::Flame))
                                    .label("Delete")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_delete_entry(window, cx);
                                    })),
                            ),
                    )
                    .test_support(),
            )
    }


    pub(crate) fn render_fork_turn_modal(
        &self,
        entry_num: usize,
        preview: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .id("jinrai-fork-turn-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.overlays.pending_fork_turn = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("jinrai-fork-turn-panel")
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
                            .child(Icon::new(IconName::GitBranch).small().text_color(theme.primary))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child(format!("Fork Session from Entry #{entry_num}?")),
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
                            .child("Creates a new branched session up to this turn and leaves the current session unchanged."),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("fork-turn-cancel")
                                    .outline()
                                    .large().h(px(28.)).px_2()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.overlays.pending_fork_turn = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("fork-turn-confirm")
                                    .primary()
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::GitBranch))
                                    .label("Fork")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_fork_session(window, cx);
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
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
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
                            .child(Icon::new(IconName::Flame).small().text_color(theme.danger))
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
                                    .icon(Icon::new(IconName::Flame))
                                    .label("Delete")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_delete_session(window, cx);
                                    })),
                            ),
                    )
                    .test_support(),
            )
    }

    pub(crate) fn render_clear_history_modal(
        &self,
        name: &str,
        entry_count: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .id("jinrai-clear-history-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.cancel_clear_prompt_history(window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("jinrai-clear-history-panel")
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
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(IconName::Flame).small().text_color(theme.danger))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child(format!("Clear Prompt History for \"{name}\"?")),
                            ),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "Permanently removes all {entry_count} saved {} from Ctrl+R and ↑/↓ prompt history for this session. Your chat Results will not be deleted.",
                                if entry_count == 1 { "entry" } else { "entries" }
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("clear-history-cancel")
                                    .outline()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.cancel_clear_prompt_history(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("clear-history-confirm")
                                    .danger()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .icon(Icon::new(IconName::Flame))
                                    .label("Clear History")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_clear_prompt_history(window, cx);
                                    })),
                            ),
                    )
                    .test_support(),
            )
    }

    pub(crate) fn render_delete_provider_modal(
        &self,
        tab: ProvidersModalTab,
        name: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let (title, body) = match tab {
            ProvidersModalTab::Llm => (
                format!("Delete Provider \"{name}\"?"),
                "Permanently deletes this provider profile and removes any saved API key or sign-in tokens from this device. This cannot be undone.",
            ),
            ProvidersModalTab::ComfyUi
            | ProvidersModalTab::ComfyEdit
            | ProvidersModalTab::ComfyPose
            | ProvidersModalTab::ComfyInpaint
            | ProvidersModalTab::ComfyCutout
            | ProvidersModalTab::ComfyUpscale
            | ProvidersModalTab::Semantic => (
                format!("Delete ComfyUI Server \"{name}\"?"),
                "Permanently deletes this ComfyUI server profile and removes its saved auth token from this device. Saved workflows and rendered images are NOT deleted. This cannot be undone.",
            ),
        };
        div()
            .id("jinrai-del-provider-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .bg(gpui_kit::black().opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.overlays.pending_delete_provider = None;
                    cx.notify();
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("jinrai-del-provider-panel")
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
                            .child(Icon::new(IconName::Flame).small().text_color(theme.danger))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(body),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("del-provider-cancel")
                                    .outline()
                                    .large().h(px(28.)).px_2()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.overlays.pending_delete_provider = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("del-provider-confirm")
                                    .danger()
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::Flame))
                                    .label("Delete")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_delete_provider(window, cx);
                                    })),
                            ),
                    )
                    .test_support(),
            )
    }

    /// Floating Inline AI Command Drawer (`Ctrl+I`) — works over both Zen Mode and Normal Mode.
    pub(crate) fn render_ai_drawer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ai_drawer_syntax_el = if self.ai_drawer.active_signature_help.is_some()
            || (self.ai_drawer.completion_open && !self.ai_drawer.completion_items.is_empty())
        {
            Some(self.render_ai_drawer_syntax_and_completions("ai-drawer", cx))
        } else {
            None
        };
        let theme = cx.theme();
        let has_reply = !self.ai_drawer.reply_raw.trim().is_empty();
        let resolved_target = self.resolve_ai_drawer_target(cx);
        let ctx_tag = format!("Target: {}", resolved_target.label);
        let can_cycle_target = resolved_target.available.len() > 1;
        let is_session_mode = self.ai_drawer.mode == AiDrawerMode::Session;
        let live_drawer_val = self.ai_drawer.input.read(cx).value().to_string();
        let slash_matches = filter_slash_commands(&live_drawer_val);
        let slash_idx = self
            .ai_drawer.slash_idx
            .min(slash_matches.len().saturating_sub(1));

        let thumbs_dir = self.thumbs_dir.clone();
        let thumb_px = self.config.comfyui.thumb_px;
        let weak_for_copy = cx.weak_entity();

        let bottom_clearance = if self.layout.zen_mode {
            96.0
        } else {
            (self.layout.prompt_height + 28.0).clamp(160.0, 340.0)
        };
        let drawer_h = self
            .modal_rect(ModalKind::AiDrawer)
            .height
            .unwrap_or(460.0);

        div()
            .id("jinrai-ai-drawer-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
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
                self.decorate_movable_resizable_modal(
                    ModalKind::AiDrawer,
                    div()
                        .id("jinrai-ai-drawer-panel")
                        .test_support()
                        .p_3()
                        .gap_2()
                        .flex()
                        .flex_col()
                        .rounded_lg()
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.primary)
                        .shadow_xl()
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
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            self.modal_drag_title_wrap(ModalKind::AiDrawer, cx)
                                                .child(
                                                    Icon::new(IconName::MessageSquareText)
                                                        .small()
                                                        .text_color(theme.primary),
                                                )
                                                .child(
                                                    div()
                                                        .text_base()
                                                        .font_semibold()
                                                        .text_color(theme.foreground)
                                                        .truncate()
                                                        .child("Smart Command Popup"),
                                                ),
                                        )
                                        .child(if can_cycle_target {
                                            Button::new("ai-drawer-target-pill")
                                                .outline()
                                                .large()
                                                .h(px(28.))
                                                .px_2()
                                                .label(ctx_tag)
                                                .tooltip("Click to switch command target (Selection / Prompt / Document)")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.cycle_ai_drawer_target(cx);
                                                }))
                                                .into_any_element()
                                        } else {
                                            div()
                                                .id("ai-drawer-target-pill")
                                                .test_support()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded_sm()
                                                .bg(theme.secondary)
                                                .text_base()
                                                .text_color(theme.muted_foreground)
                                                .truncate()
                                                .child(ctx_tag)
                                                .into_any_element()
                                        }),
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
                                            .tooltip("Send into main Session chat (Results)\nKeeps Table / Doc Editor open")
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
                                            .tooltip("Stream ephemeral reply in this popup\nNot added to Session history")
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
                                            .tooltip("Instant local prose check (/radar)")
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
                                            .outline()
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
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .capture_key_down(cx.listener(
                                        |this, ev: &KeyDownEvent, window, cx| {
                                            let ks = &ev.keystroke;
                                            let is_completion_chord = (ks.modifiers.control
                                                && !ks.modifiers.alt
                                                && !ks.modifiers.platform
                                                && !ks.modifiers.shift
                                                && (ks.key == "space" || ks.key == " "))
                                                || (cfg!(target_os = "macos")
                                                    && !ks.modifiers.control
                                                    && ((ks.modifiers.platform
                                                        && ks.modifiers.shift
                                                        && !ks.modifiers.alt
                                                        && (ks.key == "space" || ks.key == " "))
                                                        || (ks.modifiers.alt
                                                            && !ks.modifiers.platform
                                                            && !ks.modifiers.shift
                                                            && ks.key == "escape")));
                                            if is_completion_chord {
                                                this.open_ai_drawer_completions(window, cx);
                                                cx.stop_propagation();
                                            }
                                        },
                                    ))
                                    .child(
                                        Input::new(&self.ai_drawer.input)
                                            .id("ai-drawer-input")
                                            .aria_label("Smart command or instruction")
                                            .text_base(),
                                    ),
                            )
                            .child(if self.ai_drawer.busy {
                                Button::new("ai-drawer-stop")
                                    .danger()
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::Square))
                                    .label("Stop")
                                    .tooltip(sc_hint("Stop generation (Ctrl+. • Esc)"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.stop_ai_drawer(cx);
                                    }))
                            } else {
                                Button::new("ai-drawer-run")
                                    .primary()
                                    .large().h(px(28.)).px_2()
                                    .icon(Icon::new(IconName::Send))
                                    .label(if is_session_mode { "Send" } else { "Run" })
                                    .tooltip("Run command or prompt (Enter)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_ai_drawer(window, cx);
                                    }))
                            }),
                    )
                    .children(ai_drawer_syntax_el)
                    .when(!slash_matches.is_empty(), |el| {
                        let mut list = div()
                            .id("ai-drawer-slash-menu")
                            .test_support()
                            .w_full()
                            .max_h(px((drawer_h - 140.0).clamp(160.0, 420.0)))
                            .overflow_y_scroll()
                            .track_scroll(&self.ai_drawer.slash_scroll)
                            .p_1()
                            .pr_3()
                            .flex()
                            .flex_col()
                            .gap(px(2.));
                        for (i, spec) in slash_matches.iter().enumerate() {
                            let is_sel = i == slash_idx;
                            let cmd_fill = if spec.needs_arg {
                                format!("{} ", spec.cmd)
                            } else {
                                spec.cmd.to_string()
                            };
                            list = list.child(
                                div()
                                    .id(SharedString::from(format!("ai-slash-item-{i}")))
                                    .flex_shrink_0()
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
                                            let end_pos = cmd_fill.len();
                                            this.ai_drawer.input.update(cx, |inp, cx| {
                                                inp.set_value(cmd_fill.clone(), window, cx);
                                                inp.set_selections(
                                                    vec![(end_pos..end_pos, false)],
                                                    cx,
                                                );
                                                inp.focus(window, cx);
                                            });
                                            this.on_ai_drawer_changed(cx);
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
                                            .flex_shrink_0()
                                            .px_1p5()
                                            .py(px(0.5))
                                            .rounded_sm()
                                            .bg(theme.background)
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_base()
                                            .text_color(theme.muted_foreground)
                                            .child(spec.category),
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
                        el.child(
                            div()
                                .relative()
                                .w_full()
                                .rounded_md()
                                .bg(theme.secondary)
                                .border_1()
                                .border_color(theme.border)
                                .child(list)
                                .child(Scrollbar::vertical(&self.ai_drawer.slash_scroll)),
                        )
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
                                                .label(sc_hint("Reject (Alt+N)"))
                                                .tooltip(sc_hint(if pending.is_prompt_draft() {
                                                    "Reject suggested prompt revision (Alt+N)"
                                                } else {
                                                    "Reject pending Workspace file edit (Alt+N)"
                                                }))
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
                                                .label(sc_hint("Approve (Alt+Y)"))
                                                .tooltip(sc_hint(if pending.is_prompt_draft() {
                                                    "Apply suggested revision to prompt (Alt+Y)"
                                                } else {
                                                    "Apply pending Workspace file edit to disk (Alt+Y)"
                                                }))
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
                                                    .tooltip(sc_hint("Approve and apply all queued Workspace file edits (Alt+Shift+Y)"))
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
                        let drawer_resized_h = self.modal_rect(ModalKind::AiDrawer).height.is_some();
                        el.child(
                            div()
                                .relative()
                                .w_full()
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .flex_col()
                                .rounded_md()
                                .bg(theme.secondary)
                                .border_1()
                                .border_color(theme.border)
                                .child(
                                    div()
                                        .id("ai-drawer-reply-scroll")
                                        .w_full()
                                        .flex_1()
                                        .min_h_0()
                                        .when(!drawer_resized_h, |d| {
                                            d.max_h(px((drawer_h - 160.0).clamp(180.0, 480.0)))
                                        })
                                        .overflow_y_scroll()
                                        .track_scroll(&self.ai_drawer.scroll)
                                        .p_3()
                                        .pr_4()
                                        .child(
                                            TextView::new(&self.ai_drawer.md_state)
                                                .style(compact_markdown_table_style(
                                                    self.config.ui.font_size,
                                                    None,
                                                    cx,
                                                ))
                                                .image_source(move |uri| {
                                                    resolve_markdown_image_source(
                                                        uri,
                                                        &thumbs_dir,
                                                        thumb_px,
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
                                                .tooltip("Copy reply to clipboard")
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
                                                .tooltip("Insert reply at cursor in Prompt")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.insert_ai_drawer_at_cursor(window, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("ai-drawer-help-btn")
                                                .outline()
                                                .xsmall()
                                                .icon(Icon::new(IconName::CircleQuestionMark))
                                                .tooltip(sc_hint("Help & Shortcuts (F1 • Ctrl+/)"))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.ai_drawer.open = false;
                                                    this.show_shortcuts_doc(window, cx);
                                                })),
                                        ),
                                ),
                        )
                    })
                    .when(!has_reply, |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Enter run • / slash commands • Esc close"),
                                )
                                .child(
                                    Button::new("ai-drawer-help-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::CircleQuestionMark))
                                        .tooltip(sc_hint("Help & Shortcuts (F1 • Ctrl+/)"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.ai_drawer.open = false;
                                            this.show_shortcuts_doc(window, cx);
                                        })),
                                ),
                        )
                    }),
                    cx,
                ),
            )
    }

    pub(crate) fn render_about_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let panel = theme.secondary;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let mono_font = theme.mono_font_family.clone();

        div()
            .id("jinrai-about-backdrop")
            .test_support()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgb(0x000000).opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.overlays.about_modal_open = false;
                    this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.notify();
                }),
            )
            .child(
                self.decorate_movable_resizable_modal(
                    ModalKind::About,
                    div()
                        .id("jinrai-about-modal")
                        .test_support()
                        .p_5()
                        .rounded_lg()
                        .bg(bg)
                        .border_1()
                        .border_color(border)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .on_scroll(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .child(
                                    self.modal_drag_title_wrap(ModalKind::About, cx)
                                        .gap_3()
                                        .child(img(self.brand_logo.clone()).w(px(36.)).h(px(36.)))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div()
                                                    .text_base()
                                                    .font_bold()
                                                    .text_color(fg)
                                                    .child("jinr.ai"),
                                            )
                                            .child(
                                                div()
                                                    .text_base()
                                                    .font_family(mono_font.clone())
                                                    .text_color(muted_fg)
                                                    .child(env!("JINRAI_BUILD_VERSION")),
                                            ),
                                    ),
                            )
                            .child(
                                Button::new("about-modal-close")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Close (Esc)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.overlays.about_modal_open = false;
                                        this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(fg.opacity(0.92))
                            .child(
                                "Local-first desktop workstation for AI conversation, structured document editing, creative ideation, and ComfyUI image rendering.",
                            ),
                    )
                    .child(
                        div()
                            .p_3()
                            .rounded_md()
                            .bg(panel.opacity(0.6))
                            .border_1()
                            .border_color(border.opacity(0.7))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(fg)
                                            .child("License"),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .text_color(muted_fg)
                                            .child(
                                                "MIT License — free and open-source software. Copyright © Kephren. Permission is granted to use, copy, modify, merge, publish, and distribute under the MIT License.",
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .pt_1p5()
                                    .border_t_1()
                                    .border_color(border.opacity(0.6))
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(fg)
                                            .child("Built With"),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .text_color(muted_fg)
                                            .child(
                                                "Rust • GPUI • SQLite • Local-first by default",
                                            ),
                                    ),
                            ),
                    )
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
                                    .gap_3()
                                    .child(
                                        div()
                                            .id("about-open-shortcuts")
                                            .test_support()
                                            .cursor_pointer()
                                            .text_base()
                                            .text_color(primary)
                                            .hover(|s| s.underline())
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, window, cx| {
                                                    this.overlays.about_modal_open = false;
                                                    this.show_shortcuts_doc(window, cx);
                                                    cx.stop_propagation();
                                                }),
                                            )
                                            .child(sc_hint("Shortcuts (Ctrl+/)")),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .text_color(muted_fg)
                                            .child("•"),
                                    )
                                    .child(
                                        div()
                                            .id("about-open-whats-new")
                                            .test_support()
                                            .cursor_pointer()
                                            .text_base()
                                            .text_color(primary)
                                            .hover(|s| s.underline())
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, window, cx| {
                                                    this.overlays.about_modal_open = false;
                                                    this.show_whats_new_modal(window, cx);
                                                    cx.stop_propagation();
                                                }),
                                            )
                                            .child("What's New"),
                                    ),
                            )
                            .child(
                                Button::new("about-footer-close")
                                    .outline()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .label("Close")
                                    .tooltip("Close About Jinr.ai (Esc)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.overlays.about_modal_open = false;
                                        this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                                        cx.notify();
                                    })),
                            ),
                    ),
                    cx,
                ),
            )
    }

    /// Large centered Image Lightbox popover opened by double-clicking images in Results,
    /// Deck Gallery, Deck Inspect, Compare, or Document views. Starts fitted to the stage and
    /// Unified full-window `Preview` ↔ `Kōbō` (工房) Media Stage.
    /// Opens instantaneously (`< 1 ms`) in distraction-free `Preview` mode with `←`/`→` gallery
    /// hopping and a `4 / 19` counter, and switches in-place (preserving exact zoom & pan) into
    /// `Kōbō` tools (`Mask` Inpaint Brush, `Outpaint` Expand Canvas, `Crop` Local Frame) with an
    /// inline Kōbō Prompt Bar, live Before/After peek, and auto-checkerboard transparency backdrop.
    /// Lightweight, transient Preview Lightbox overlay (`Esc` or backdrop click closes cleanly).
    /// Full editing tools live in persistent first-class **Kōbō Mode** (`open_kobo_studio` / `Ctrl+Alt+K`).
    #[inline(never)]
    pub(crate) fn render_image_lightbox(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(lb) = self.overlays.image_lightbox.as_ref() else {
            return div().into_any_element();
        };
        let theme = cx.theme().clone();
        let bg = theme.background;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let secondary = theme.secondary;

        let show_checker = lb.show_checkerboard();
        let display_path = lb.path.clone();
        let filename = lb.filename.clone();
        let dims_label = lb
            .natural_size
            .map(|(w, h)| format!("{w}×{h}"))
            .unwrap_or_default();
        let gallery_pos = self.lightbox_gallery_position();
        let zoom_label = if lb.zoom <= 1.001 {
            "Fit".to_string()
        } else {
            format!("{}%", (lb.zoom * 100.0).round() as u32)
        };
        let path_for_kobo = lb.path.clone();
        let path_for_ext = lb.path.clone();
        let path_for_ctx = lb.path.clone();
        let path_for_vis = lb.path.clone();
        let path_for_edit = lb.path.clone();
        let path_for_pose = lb.path.clone();
        let path_for_cut = lb.path.clone();
        let path_for_up = lb.path.clone();
        let zoom = lb.zoom;
        let fullscreen = lb.fullscreen;
        let dragging = lb.drag.is_some();
        let stage_bounds_cell = lb.stage_bounds.clone();
        let bounds = lb.stage_bounds.get();
        let stage_w: f32 = bounds.size.width.into();
        let stage_h: f32 = bounds.size.height.into();
        let has_measured_stage = stage_w > 20.0 && stage_h > 20.0;
        let (img_left, img_top, disp_w, disp_h) = if has_measured_stage {
            let fit = Self::lightbox_fit_size(stage_w, stage_h, lb.natural_size);
            let dw = fit.0 * zoom;
            let dh = fit.1 * zoom;
            let pan = Self::lightbox_clamp_pan(lb.pan, fit, (stage_w, stage_h), zoom);
            ((stage_w - dw) * 0.5 + pan.0, (stage_h - dh) * 0.5 + pan.1, dw, dh)
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };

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

        div()
            .id("jinrai-image-lightbox-backdrop")
            .test_support()
            .absolute()
            .inset_0()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .bg(gpui_kit::black().opacity(0.76))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_image_lightbox(window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.overlays.image_lightbox.as_ref().is_some_and(|l| l.drag.is_some()) {
                    this.lightbox_drag_move(ev, cx);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.lightbox_end_drag(cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.lightbox_end_drag(cx);
                }),
            )
            .child(
                div()
                    .id("jinrai-image-lightbox")
                    .test_support()
                    .map(|el| {
                        if fullscreen {
                            el.w_full().h_full()
                        } else {
                            el.w(px(1120.))
                                .h(px(760.))
                                .max_w(relative(0.92))
                                .max_h(relative(0.90))
                                .rounded_lg()
                                .border_1()
                                .border_color(border)
                                .shadow_lg()
                        }
                    })
                    .overflow_hidden()
                    .bg(bg)
                    .flex()
                    .flex_col()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex_shrink_0()
                            .px_3()
                            .py_1p5()
                            .bg(secondary.opacity(0.55))
                            .border_b_1()
                            .border_color(border)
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
                                            .text_base()
                                            .font_semibold()
                                            .text_color(fg)
                                            .truncate()
                                            .child(filename),
                                    )
                                    .when(!dims_label.is_empty(), |r| {
                                        r.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_base()
                                                .text_color(muted_fg)
                                                .child(dims_label),
                                        )
                                    })
                                    .when_some(gallery_pos, |r, (idx, total)| {
                                        r.child(
                                            div()
                                                .id("lightbox-gallery-counter")
                                                .test_support()
                                                .flex_shrink_0()
                                                .flex()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    Button::new("lightbox-prev-btn")
                                                        .outline()
                                                        .xsmall()
                                                        .icon(Icon::new(IconName::ChevronLeft))
                                                        .tooltip("Previous render (←)")
                                                        .disabled(total <= 1)
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.step_lightbox_image(-1, cx);
                                                        })),
                                                )
                                                .child(
                                                    div()
                                                        .text_base()
                                                        .text_color(muted_fg)
                                                        .child(format!("{idx} / {total}")),
                                                )
                                                .child(
                                                    Button::new("lightbox-next-btn")
                                                        .outline()
                                                        .xsmall()
                                                        .icon(Icon::new(IconName::ChevronRight))
                                                        .tooltip("Next render (→)")
                                                        .disabled(total <= 1)
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.step_lightbox_image(1, cx);
                                                        })),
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
                                        Button::new("lightbox-open-kobo-btn")
                                            .primary()
                                            .large()
                                            .h(px(26.))
                                            .px_2()
                                            .icon(Icon::new(IconName::PencilSparkles))
                                            .label("Open in Kōbō")
                                            .tooltip("Open in persistent Kōbō (工房) Mode — Mask, Outpaint, Crop, Cutout, Edit (K)")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_kobo_studio(
                                                    path_for_kobo.clone(),
                                                    KoboTool::Mask,
                                                    None,
                                                    None,
                                                    None,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child({
                                        let chk = Button::new("lightbox-checkerboard-btn")
                                            .xsmall()
                                            .icon(Icon::new(IconName::Grid2x2Plus))
                                            .tooltip(if show_checker {
                                                "Hide transparency checkerboard"
                                            } else {
                                                "Show transparency checkerboard"
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(lb) = this.overlays.image_lightbox.as_mut() {
                                                    lb.checkerboard_override = Some(!show_checker);
                                                    cx.notify();
                                                }
                                            }));
                                        if show_checker { chk.primary() } else { chk.outline() }
                                    })
                                    .child(
                                        Button::new("lightbox-vision-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Eye))
                                            .tooltip("Attach to Prompt for Vision")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.close_image_lightbox(window, cx);
                                                this.attach_vision_images(
                                                    std::slice::from_ref(&path_for_vis),
                                                    Some(window),
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("lightbox-edit-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Pencil))
                                            .tooltip("Edit Image in Kōbō")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_kobo_studio(
                                                    path_for_edit.clone(),
                                                    KoboTool::Edit,
                                                    None,
                                                    None,
                                                    None,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("lightbox-pose-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(pose_icon())
                                            .tooltip("Pose Subject in Kōbō")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_kobo_studio(
                                                    path_for_pose.clone(),
                                                    KoboTool::Pose,
                                                    None,
                                                    None,
                                                    None,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("lightbox-cutout-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Scissors))
                                            .tooltip("Cutout (Transparent)")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_kobo_studio(
                                                    path_for_cut.clone(),
                                                    KoboTool::Cutout,
                                                    None,
                                                    None,
                                                    None,
                                                    window,
                                                    cx,
                                                );
                                                this.cutout_image_in_comfy(path_for_cut.clone(), None, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("lightbox-upscale-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Scaling))
                                            .tooltip("Upscale Image")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.close_image_lightbox(window, cx);
                                                this.upscale_image_in_comfy(path_for_up.clone(), None, None, cx);
                                            })),
                                    )
                                    .child({
                                        let btn = Button::new("lightbox-fullscreen-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(if fullscreen {
                                                IconName::Minimize
                                            } else {
                                                IconName::Scan
                                            }))
                                            .tooltip(if fullscreen {
                                                "Windowed Overlay"
                                            } else {
                                                "Full Window"
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.toggle_lightbox_fullscreen(cx);
                                            }));
                                        if fullscreen { btn.primary() } else { btn }
                                    })
                                    .child(
                                        Button::new("lightbox-open-ext-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::ExternalLink))
                                            .tooltip("Open in System Viewer")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let uri = format!("file://{}", path_for_ext.display());
                                                open_external_target(&uri);
                                                this.status_text = SharedString::from(format!(
                                                    "Opened {}",
                                                    path_for_ext.display()
                                                ));
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("lightbox-close-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::X))
                                            .tooltip("Close Preview (Esc)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.close_image_lightbox(window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("jinrai-image-lightbox-stage")
                            .test_support()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .relative()
                            .overflow_hidden()
                            .bg(secondary.opacity(0.32))
                            .map(|d| {
                                if dragging {
                                    d.cursor_grabbing()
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
                                let dy: f32 =
                                    ev.delta.pixel_delta(window.line_height()).y.into();
                                if dy.abs() > 0.01 {
                                    let factor = 1.004_f32.powf(dy.clamp(-160.0, 160.0));
                                    this.lightbox_zoom_at(factor, Some(ev.position), cx);
                                }
                                cx.stop_propagation();
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                                    this.root_focus_handle.focus(window, cx);
                                    if ev.click_count >= 2 {
                                        this.lightbox_toggle_double_click_zoom(ev.position, cx);
                                    } else {
                                        this.lightbox_start_drag(ev.position, cx);
                                    }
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
                            .child(stage_img),
                    )
                    .child(
                        div()
                            .id("jinrai-image-lightbox-info-bar")
                            .test_support()
                            .flex_shrink_0()
                            .px_3()
                            .py_1()
                            .border_t_1()
                            .border_color(border)
                            .bg(secondary.opacity(0.45))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .truncate()
                                    .child("←/→ Prev/Next • K Open in Kōbō • Scroll zoom • Double-click 2×/Fit • f Fav • Esc close"),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("lightbox-zoom-out-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::ZoomOut))
                                            .tooltip(sc_hint("Zoom Out (Scroll Down • Ctrl+-)"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.lightbox_zoom_at(1.0 / 1.25, None, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("lightbox-zoom-in-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::ZoomIn))
                                            .tooltip(sc_hint("Zoom In (Scroll Up • Ctrl+=)"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.lightbox_zoom_at(1.25, None, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("lightbox-fit-btn")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Frame))
                                            .tooltip(sc_hint("Fit to Frame (Double-click • Ctrl+0)"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.lightbox_reset_fit(cx);
                                            })),
                                    )
                                    .child(
                                        div()
                                            .id("jinrai-image-lightbox-zoom-label")
                                            .test_support()
                                            .flex_shrink_0()
                                            .px_2()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(bg)
                                            .border_1()
                                            .border_color(border)
                                            .text_base()
                                            .text_color(fg)
                                            .child(zoom_label),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }

    pub(crate) fn render_image_context_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(menu) = self.overlays.image_context_menu.as_ref() else {
            return div().id("jinrai-image-ctx-empty").into_any_element();
        };
        let theme = cx.theme();
        let pop_bg = theme.popover;
        let pop_hover = theme.accent;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let warning = theme.warning;
        let danger = theme.danger;

        let pos = menu.position;
        let from_inspect = menu.from_inspect;
        let item = menu.item.clone();
        let in_trash = item.in_trash;
        let starred = self.deck.stars.contains(&item.rel_key);
        let has_prompt = !item.meta.prompt_text.trim().is_empty();
        let has_ws = self.workspace.dir.is_some();
        let in_lightbox_same = self
            .overlays
            .image_lightbox
            .as_ref()
            .is_some_and(|lb| lb.path == menu.path);
        let is_cmp_a = self.deck.compare_a.as_ref() == Some(&menu.path);
        let is_cmp_b = self.deck.compare_b.as_ref() == Some(&menu.path);

        let path_lb = menu.path.clone();
        let path_inspect = menu.path.clone();
        let rel_key_star = item.rel_key.clone();
        let item_yank = item.clone();
        let prompt_set_active = item.meta.prompt_text.clone();
        let item_rerender = item.clone();
        let path_cmp_a = menu.path.clone();
        let path_cmp_b = menu.path.clone();
        let item_board = item.clone();
        let path_ext = menu.path.to_string_lossy().to_string();
        let path_copy_img = menu.path.clone();
        let prompt_copy = item.meta.prompt_text.clone();
        let path_copy = menu.path.to_string_lossy().to_string();
        let path_trash = menu.path.clone();
        let path_restore = menu.path.clone();
        let path_perm_del = menu.path.clone();

        let make_row_with_hint = |id: &'static str,
                                  icon: Icon,
                                  label: String,
                                  hint: Option<String>,
                                  text_col: Hsla| {
            div()
                .id(id)
                .test_support()
                .px_2()
                .py_0p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .text_base()
                .line_height(relative(1.25))
                .whitespace_nowrap()
                .text_color(text_col)
                .hover(move |s| s.bg(pop_hover))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(icon)
                        .child(label),
                )
                .when_some(hint, |el, h| {
                    el.child(
                        div()
                            .flex_shrink_0()
                            .text_base()
                            .line_height(relative(1.25))
                            .text_color(muted_fg.opacity(0.85))
                            .child(h),
                    )
                })
        };

        let make_row = |id: &'static str, icon: Icon, label: String, text_col: Hsla| {
            make_row_with_hint(id, icon, label, None, text_col)
        };

        let make_sep = || {
            div()
                .my_0p5()
                .h(px(1.))
                .w_full()
                .bg(border.opacity(0.75))
        };

        let make_section_sep = |id: &'static str, title: &'static str| {
            div()
                .id(id)
                .test_support()
                .px_2()
                .pt_1()
                .pb_0()
                .w_full()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_shrink_0()
                        .text_base()
                        .line_height(relative(1.15))
                        .font_medium()
                        .text_color(muted_fg.opacity(0.85))
                        .child(title),
                )
                .child(div().flex_1().h(px(1.)).bg(border.opacity(0.75)))
        };

        let body_h: f32 = self.layout.workspace_body_bounds.get().size.height.into();
        let menu_max_h = if body_h > 200.0 {
            (body_h - 24.0).max(260.0)
        } else {
            640.0
        };
        let mut card = div()
            .id("jinrai-image-context-menu")
            .test_support()
            .occlude()
            .min_w(self.select_menu_width(236.))
            .max_w(self.select_menu_width(460.))
            .max_h(px(menu_max_h))
            .overflow_y_scroll()
            .p_1()
            .flex()
            .flex_col()
            .gap_0()
            .rounded_md()
            .bg(pop_bg)
            .border_1()
            .border_color(border)
            .shadow_xl()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            });

        if !in_lightbox_same {
            card = card.child(
                make_row(
                    "img-ctx-lightbox",
                    Icon::new(IconName::Expand).small().text_color(muted_fg),
                    "Open Popover".to_string(),
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.overlays.image_context_menu = None;
                        this.open_image_lightbox(path_lb.clone(), window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }
        if !from_inspect {
            card = card.child(
                make_row(
                    "img-ctx-inspect",
                    Icon::new(IconName::Eye).small().text_color(muted_fg),
                    "Inspect in Deck".to_string(),
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.inspect_image_in_deck(path_inspect.clone(), cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }
        if !in_lightbox_same || !from_inspect {
            card = card.child(make_sep());
        }

        if !in_trash {
            card = card.child(
                make_row(
                    "img-ctx-star",
                    Icon::new(if starred {
                        IconName::StarFill
                    } else {
                        IconName::Star
                    })
                    .small()
                    .text_color(if starred { warning } else { muted_fg }),
                    if starred {
                        "Remove Favorite".to_string()
                    } else {
                        "Favorite".to_string()
                    },
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.toggle_deck_star_by_key(&rel_key_star, cx);
                        this.close_image_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
            let path_set_active_img = menu.path.clone();
            let is_active_img = self.comfy.active_image.as_ref() == Some(&menu.path);
            card = card.child(
                make_row(
                    "img-ctx-set-active-image",
                    Icon::new(IconName::Image).small().text_color(if is_active_img {
                        cx.theme().primary
                    } else {
                        muted_fg
                    }),
                    if is_active_img {
                        "Active Image ●".to_string()
                    } else {
                        "Set as Active Image".to_string()
                    },
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.overlays.image_context_menu = None;
                        this.overlays.image_lightbox = None;
                        this.set_active_comfy_image(Some(path_set_active_img.clone()), cx);
                        let fname = path_set_active_img
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("image");
                        this.status_text = SharedString::from(format!(
                            "Set Active Image: {fname} — targeted by /edit-image, /pose-image & /upscale-image"
                        ));
                        this.focus_after_overlay(window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }
        if has_prompt {
            let is_currently_active = self
                .comfy
                .active_prompt
                .as_deref()
                .is_some_and(|ap| ap.trim() == prompt_set_active.trim());
            card = card
                .child(
                    make_row(
                        "img-ctx-set-active",
                        Icon::new(IconName::Compass).small().text_color(if is_currently_active {
                            cx.theme().primary
                        } else {
                            muted_fg
                        }),
                        if is_currently_active {
                            "Active Directive ●".to_string()
                        } else {
                            "Set as Active Directive".to_string()
                        },
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.image_context_menu = None;
                            this.overlays.image_lightbox = None;
                            this.set_active_comfy_prompt(
                                Some(prompt_set_active.clone()),
                                ActivePromptSource::User,
                                cx,
                            );
                            this.status_text = SharedString::from(
                                "Set as Active Directive — LLM will use this on refinement follow-ups",
                            );
                            this.focus_after_overlay(window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                )
                .child(
                    make_row(
                        "img-ctx-yank",
                        Icon::new(IconName::Hand)
                            .small()
                            .text_color(muted_fg),
                        "Yank Prompt".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.image_context_menu = None;
                            this.overlays.image_lightbox = None;
                            this.pull_deck_item_prompt(&item_yank, window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
        }
        let item_wf_opt = (!item.meta.workflow.trim().is_empty()).then_some(item.meta.workflow.as_str());
        let can_rerender_item = has_prompt
            || self.resolve_comfy_rerender_role(None, item_wf_opt, "") == WorkflowRole::Upscale;
        if !in_trash {
            card = card.child(make_section_sep("img-ctx-sec-studio", "Kōbō"));

            if can_rerender_item {
                let rerender_role = self.resolve_comfy_rerender_role(
                    None,
                    item_wf_opt,
                    item.meta.prompt_text.trim(),
                );
                let rerender_wf = match rerender_role {
                    WorkflowRole::Edit => self.active_comfy_edit_workflow_stem(),
                    WorkflowRole::Pose => self.active_comfy_pose_workflow_stem(),
                    WorkflowRole::Inpaint => self.active_comfy_inpaint_workflow_stem(),
                    WorkflowRole::Cutout => self.active_comfy_cutout_workflow_stem(),
                    WorkflowRole::Upscale => self.active_comfy_upscale_workflow_stem(),
                    WorkflowRole::Create => self.active_comfy_workflow_stem(),
                };
                card = card.child(
                    make_row_with_hint(
                        "img-ctx-rerender",
                        Icon::new(IconName::RefreshCw).small().text_color(theme.primary),
                        if self.comfy.busy {
                            "Queue Re-render".to_string()
                        } else {
                            "Re-render".to_string()
                        },
                        rerender_wf,
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.overlays.image_context_menu = None;
                            this.overlays.image_lightbox = None;
                            this.rerender_deck_item(&item_rerender, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }

            let path_edit_img = menu.path.clone();
            let staged_edit_imgs = self.all_staged_edit_images();
            let edit_count = staged_edit_imgs.len();
            let edit_existing_idx = staged_edit_imgs.iter().position(|p| p == &menu.path);
            let active_edit_wf = self.active_comfy_edit_workflow_stem();
            card = card.child(
                make_row_with_hint(
                    "img-ctx-edit-image",
                    Icon::new(IconName::Pencil).small().text_color(theme.primary),
                    if active_edit_wf.is_some() {
                        "Edit Image".to_string()
                    } else {
                        "Edit Image…".to_string()
                    },
                    active_edit_wf,
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.start_edit_image_from_path(path_edit_img.clone(), window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
            if let Some(existing_idx) = edit_existing_idx {
                card = card.child(
                    make_row(
                        "img-ctx-edit-remove",
                        Icon::new(IconName::X).small().text_color(theme.primary),
                        "Remove from Edit ✓".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.image_context_menu = None;
                            this.remove_edit_source_image(existing_idx, Some(window), cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            } else if edit_count > 0 && edit_count < 4 {
                let path_edit_add = menu.path.clone();
                card = card.child(
                    make_row(
                        "img-ctx-edit-add",
                        Icon::new(IconName::Plus).small().text_color(theme.primary),
                        format!("Add to Edit ({edit_count}/4)"),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.add_edit_source_image(path_edit_add.clone(), window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }

            let path_pose_img = menu.path.clone();
            let pose_count = self.comfy.posing_source_images.len();
            let pose_existing_idx = self
                .comfy
                .posing_source_images
                .iter()
                .position(|p| p == &menu.path);
            let active_pose_wf = self.active_comfy_pose_workflow_stem();
            card = card.child(
                make_row_with_hint(
                    "img-ctx-pose-image",
                    pose_icon().small().text_color(theme.primary),
                    if active_pose_wf.is_some() {
                        "Pose Subject".to_string()
                    } else {
                        "Pose Subject…".to_string()
                    },
                    active_pose_wf,
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.start_pose_images_from_paths(
                            std::slice::from_ref(&path_pose_img),
                            window,
                            cx,
                        );
                        cx.stop_propagation();
                    }),
                ),
            );
            if let Some(existing_idx) = pose_existing_idx {
                card = card.child(
                    make_row(
                        "img-ctx-pose-remove",
                        Icon::new(IconName::X).small().text_color(theme.primary),
                        "Remove from Pose ✓".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.overlays.image_context_menu = None;
                            this.remove_pose_source_image(existing_idx, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            } else if pose_count > 0 && pose_count < 4 {
                let path_pose_add = menu.path.clone();
                card = card.child(
                    make_row(
                        "img-ctx-pose-add",
                        Icon::new(IconName::Plus).small().text_color(theme.primary),
                        format!("Add to Pose ({pose_count}/4)"),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.append_pose_image_from_path(path_pose_add.clone(), window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }

            let active_inp_wf = self.active_comfy_inpaint_workflow_stem();
            let path_inpaint = menu.path.clone();
            card = card.child(
                make_row_with_hint(
                    "img-ctx-inpaint",
                    Icon::new(IconName::Brush).small().text_color(theme.primary),
                    "Inpaint (Mask)".to_string(),
                    active_inp_wf.clone(),
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.overlays.image_context_menu = None;
                        this.open_kobo_studio(
                            path_inpaint.clone(),
                            KoboTool::Mask,
                            None,
                            None,
                            None,
                            window,
                            cx,
                        );
                        cx.stop_propagation();
                    }),
                ),
            );

            let path_outpaint = menu.path.clone();
            card = card.child(
                make_row_with_hint(
                    "img-ctx-outpaint",
                    Icon::new(IconName::Expand).small().text_color(theme.primary),
                    "Outpaint (Expand)".to_string(),
                    active_inp_wf,
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.overlays.image_context_menu = None;
                        this.open_kobo_studio(
                            path_outpaint.clone(),
                            KoboTool::Outpaint,
                            None,
                            None,
                            None,
                            window,
                            cx,
                        );
                        cx.stop_propagation();
                    }),
                ),
            );

            let active_cut_wf = self.active_comfy_cutout_workflow_stem();
            let path_cutout = menu.path.clone();
            card = card.child(
                make_row_with_hint(
                    "img-ctx-cutout",
                    Icon::new(IconName::Scissors).small().text_color(theme.primary),
                    if self.comfy.busy {
                        "Queue Cutout".to_string()
                    } else {
                        "Cutout".to_string()
                    },
                    active_cut_wf,
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.overlays.image_context_menu = None;
                        this.cutout_image_in_comfy(path_cutout.clone(), None, cx);
                        cx.stop_propagation();
                    }),
                ),
            );

            let path_crop = menu.path.clone();
            card = card.child(
                make_row(
                    "img-ctx-crop",
                    Icon::new(IconName::Frame).small().text_color(theme.primary),
                    "Crop (Local)".to_string(),
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.overlays.image_context_menu = None;
                        this.open_kobo_studio(
                            path_crop.clone(),
                            KoboTool::Crop,
                            None,
                            None,
                            None,
                            window,
                            cx,
                        );
                        cx.stop_propagation();
                    }),
                ),
            );

            let active_up_wf = self.active_comfy_upscale_workflow_stem();
            let path_up_default = menu.path.clone();
            let up_verb = if self.comfy.busy { "Queue Upscale" } else { "Upscale" };
            card = card.child(
                make_row_with_hint(
                    "img-ctx-upscale-default",
                    Icon::new(IconName::Scaling).small().text_color(theme.primary),
                    if active_up_wf.is_some() {
                        up_verb.to_string()
                    } else {
                        format!("{up_verb}…")
                    },
                    active_up_wf,
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.overlays.image_context_menu = None;
                        this.overlays.image_lightbox = None;
                        this.upscale_image_in_comfy(path_up_default.clone(), None, None, cx);
                        cx.stop_propagation();
                    }),
                ),
            );

            card = card.child(make_section_sep("img-ctx-sec-vision", "Vision"));

            let path_vision_img = menu.path.clone();
            let path_vision_desc = menu.path.clone();
            let path_vision_crit = menu.path.clone();
            let path_vision_rev = menu.path.clone();
            card = card
                .child(
                    make_row(
                        "img-ctx-ask-vision",
                        Icon::new(IconName::Eye).small().text_color(theme.primary),
                        "Attach to Prompt".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.image_context_menu = None;
                            this.overlays.image_lightbox = None;
                            this.attach_vision_images(&[path_vision_img.clone()], Some(window), cx);
                            cx.stop_propagation();
                        }),
                    ),
                )
                .child(
                    make_row(
                        "img-ctx-vision-describe",
                        Icon::new(IconName::FileText).small().text_color(theme.primary),
                        "Describe".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.image_context_menu = None;
                            this.overlays.image_lightbox = None;
                            this.run_vision_action_on_image(
                                path_vision_desc.clone(),
                                VisionActionKind::Describe,
                                window,
                                cx,
                            );
                            cx.stop_propagation();
                        }),
                    ),
                )
                .child(
                    make_row(
                        "img-ctx-vision-critique",
                        Icon::new(IconName::ShieldCheck).small().text_color(theme.primary),
                        "Critique".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.image_context_menu = None;
                            this.overlays.image_lightbox = None;
                            this.run_vision_action_on_image(
                                path_vision_crit.clone(),
                                VisionActionKind::Critique,
                                window,
                                cx,
                            );
                            cx.stop_propagation();
                        }),
                    ),
                )
                .child(
                    make_row(
                        "img-ctx-vision-reverse",
                        Icon::new(IconName::Wand).small().text_color(theme.primary),
                        "Reverse-Prompt".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.image_context_menu = None;
                            this.overlays.image_lightbox = None;
                            this.run_vision_action_on_image(
                                path_vision_rev.clone(),
                                VisionActionKind::ReversePrompt,
                                window,
                                cx,
                            );
                            cx.stop_propagation();
                        }),
                    ),
                );
        }
        if !in_trash {
            card = card.child(make_section_sep("img-ctx-sec-compare", "Compare"));
            let has_both_compare = self.deck.compare_a.is_some() && self.deck.compare_b.is_some();
            let has_any_compare = self.deck.compare_a.is_some() || self.deck.compare_b.is_some();
            let show_compare_swap = self.deck.view == DeckViewMode::Compare || has_both_compare;
            card = card
                .child(
                    make_row(
                        "img-ctx-cmp-a",
                        Icon::new(IconName::Columns2).small().text_color(if is_cmp_a {
                            theme.primary
                        } else {
                            muted_fg
                        }),
                        if is_cmp_a {
                            "Unassign Compare A ✓".to_string()
                        } else {
                            "Compare as A".to_string()
                        },
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.overlays.image_context_menu = None;
                            if is_cmp_a {
                                this.clear_deck_compare_slot(false, cx);
                            } else {
                                this.overlays.image_lightbox = None;
                                this.layout.collage_mode = true;
                                this.layout.doc_col_open = true;
                                this.set_deck_compare_slot(false, path_cmp_a.clone(), true, cx);
                            }
                            cx.stop_propagation();
                        }),
                    ),
                )
                .child(
                    make_row(
                        "img-ctx-cmp-b",
                        Icon::new(IconName::Columns2).small().text_color(if is_cmp_b {
                            theme.primary
                        } else {
                            muted_fg
                        }),
                        if is_cmp_b {
                            "Unassign Compare B ✓".to_string()
                        } else {
                            "Compare as B".to_string()
                        },
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.overlays.image_context_menu = None;
                            if is_cmp_b {
                                this.clear_deck_compare_slot(true, cx);
                            } else {
                                this.overlays.image_lightbox = None;
                                this.layout.collage_mode = true;
                                this.layout.doc_col_open = true;
                                this.set_deck_compare_slot(true, path_cmp_b.clone(), true, cx);
                            }
                            cx.stop_propagation();
                        }),
                    ),
                );
            if show_compare_swap {
                card = card.child(
                    make_row(
                        "img-ctx-cmp-swap",
                        Icon::new(IconName::ArrowLeftRight)
                            .small()
                            .text_color(muted_fg),
                        "Swap Compare A ↔ B".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            std::mem::swap(&mut this.deck.compare_a, &mut this.deck.compare_b);
                            this.status_text = SharedString::from("Swapped Compare A ↔ B");
                            this.close_image_context_menu(window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }
            if has_any_compare {
                card = card.child(
                    make_row(
                        "img-ctx-cmp-clear",
                        Icon::new(IconName::X).small().text_color(muted_fg),
                        "Clear Compare".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.deck.compare_a = None;
                            this.deck.compare_b = None;
                            this.status_text = SharedString::from("Cleared Compare slots");
                            this.close_image_context_menu(window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }
        }

        card = card.child(make_section_sep("img-ctx-sec-file", "File"));

        if has_ws && !in_trash {
            card = card.child(
                make_row(
                    "img-ctx-board",
                    Icon::new(IconName::Grid2x2Plus).small().text_color(muted_fg),
                    "Send to Moodboard".to_string(),
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.add_deck_item_to_moodboard(&item_board, Some(window), cx);
                        this.close_image_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
            let has_moodboard = self
                .workspace
                .dir
                .as_ref()
                .is_some_and(|r| r.join(MOODBOARD_FILENAME).is_file());
            if has_moodboard {
                card = card.child(
                    make_row(
                        "img-ctx-open-moodboard",
                        Icon::new(IconName::BookOpen).small().text_color(muted_fg),
                        "Open Moodboard".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.overlays.image_context_menu = None;
                            this.overlays.image_lightbox = None;
                            this.open_moodboard_doc(window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }
        }

        card = card.child(
            make_row(
                "img-ctx-open-ext",
                Icon::new(IconName::ExternalLink)
                    .small()
                    .text_color(muted_fg),
                "Open Externally".to_string(),
                fg,
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    open_external_target(&path_ext);
                    this.status_text = SharedString::from(format!("Opened {path_ext}"));
                    this.close_image_context_menu(window, cx);
                    cx.stop_propagation();
                }),
            ),
        );

        card = card.child(
            make_row(
                "img-ctx-copy-image",
                Icon::new(IconName::Image).small().text_color(muted_fg),
                "Copy Image".to_string(),
                fg,
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    this.copy_image_file_to_clipboard(&path_copy_img, cx);
                    this.close_image_context_menu(window, cx);
                    cx.stop_propagation();
                }),
            ),
        );

        if has_prompt {
            card = card.child(
                make_row(
                    "img-ctx-copy-prompt",
                    Icon::new(IconName::Copy).small().text_color(muted_fg),
                    "Copy Prompt".to_string(),
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(prompt_copy.clone()));
                        this.status_text =
                            SharedString::from("Copied render prompt to clipboard");
                        this.close_image_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }

        card = card.child(
            make_row(
                "img-ctx-copy-path",
                Icon::new(IconName::FileText).small().text_color(muted_fg),
                "Copy Path".to_string(),
                fg,
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(path_copy.clone()));
                    this.status_text = SharedString::from("Copied image path to clipboard");
                    this.close_image_context_menu(window, cx);
                    cx.stop_propagation();
                }),
            ),
        );

        card = card.child(make_sep());

        if in_trash {
            card = card
                .child(
                    make_row(
                        "img-ctx-restore",
                        Icon::new(IconName::RotateCcw).small().text_color(muted_fg),
                        "Restore from Trash".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.restore_deck_item_path(&path_restore, cx);
                            this.close_image_context_menu(window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                )
                .child(
                    make_row(
                        "img-ctx-perm-delete",
                        Icon::new(IconName::Flame).small().text_color(danger),
                        "Delete Permanently".to_string(),
                        danger,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.delete_trashed_deck_item_path(&path_perm_del, cx);
                            this.close_image_context_menu(window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
        } else {
            card = card.child(
                make_row(
                    "img-ctx-trash",
                    Icon::new(IconName::Trash).small().text_color(danger),
                    "Move to Trash".to_string(),
                    danger,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        if this
                            .overlays
                            .image_lightbox
                            .as_ref()
                            .is_some_and(|lb| lb.path == path_trash)
                        {
                            this.overlays.image_lightbox = None;
                        }
                        this.trash_deck_item_path(&path_trash, cx);
                        this.close_image_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }

        deferred(
            div()
                .id("jinrai-image-ctx-backdrop")
                .test_support()
                .absolute()
                .inset_0()
                .occlude()
                .cursor_default()
                .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                    this.arm_pointer_release_shield(cx);
                }))
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .on_mouse_move(|_, _, cx| cx.stop_propagation())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_image_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_image_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_image_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.disarm_pointer_release_shield(cx);
                        cx.stop_propagation();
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
                        .position(pos)
                        .anchor(Anchor::TopLeft)
                        .snap_to_window_with_margin(px(8.))
                        .child(card),
                ),
        )
        .with_priority(95)
        .into_any_element()
    }


    /// Phase 28: Cursor-anchored right-click context menu for Deck Word-Web constellation nodes.
    pub(crate) fn render_word_web_context_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(menu) = self.overlays.word_web_context_menu.as_ref() else {
            return div().id("jinrai-wordweb-ctx-empty").into_any_element();
        };
        let theme = cx.theme();
        let pop_bg = theme.popover;
        let pop_hover = theme.accent;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;

        let pos = menu.position;
        let is_seed = menu.is_seed;
        let word_insert = menu.word.clone();
        let word_recenter = menu.word.clone();
        let word_copy = menu.word.clone();
        let word_lexicon = menu.word.clone();

        let make_row = |id: &'static str, icon: Icon, label: String| {
            div()
                .id(id)
                .test_support()
                .px_2()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_2()
                .text_base()
                .whitespace_nowrap()
                .text_color(fg)
                .hover(move |s| s.bg(pop_hover))
                .child(icon)
                .child(label)
        };

        let mut card = div()
            .id("jinrai-wordweb-context-menu")
            .test_support()
            .occlude()
            .min_w(self.select_menu_width(230.))
            .max_w(self.select_menu_width(460.))
            .p_1()
            .flex()
            .flex_col()
            .gap_0p5()
            .rounded_md()
            .bg(pop_bg)
            .border_1()
            .border_color(border)
            .shadow_xl()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .child(
                make_row(
                    "ww-ctx-insert",
                    Icon::new(IconName::CornerDownLeft)
                        .small()
                        .text_color(muted_fg),
                    "Insert into Prompt".to_string(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.overlays.word_web_context_menu = None;
                        this.lexicon.replace_span = false;
                        this.apply_lexicon_word(&word_insert, window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );

        if !is_seed {
            card = card.child(
                make_row(
                    "ww-ctx-recenter",
                    Icon::new(IconName::RefreshCw).small().text_color(muted_fg),
                    "Re-center Word-Web".to_string(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.overlays.word_web_context_menu = None;
                        this.open_word_in_deck_web(word_recenter.clone(), Some(window), cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }

        card = card
            .child(
                make_row(
                    "ww-ctx-copy",
                    Icon::new(IconName::Copy).small().text_color(muted_fg),
                    "Copy Word".to_string(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(word_copy.clone()));
                        this.status_text = SharedString::from(format!("Copied '{word_copy}'"));
                        this.close_word_web_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                ),
            )
            .child(
                make_row(
                    "ww-ctx-lexicon",
                    Icon::new(IconName::BookOpen).small().text_color(muted_fg),
                    "Define in Lexicon".to_string(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.overlays.word_web_context_menu = None;
                        this.lexicon.open = true;
                        this.lexicon.mode = LexiconMode::Synonyms;
                        this.lexicon.tab_full_def = true;
                        this.lookup_lexicon_word_scratch(word_lexicon.clone(), false, window, cx);
                        cx.stop_propagation();
                    }),
                ),
            )
            .child(
                make_row(
                    "ww-ctx-spark",
                    Icon::new(IconName::Sparkles).small().text_color(muted_fg),
                    "Open Spark Board".to_string(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.overlays.word_web_context_menu = None;
                        this.set_deck_view(DeckViewMode::Spark, cx);
                        cx.stop_propagation();
                    }),
                ),
            );

        deferred(
            div()
                .id("jinrai-wordweb-ctx-backdrop")
                .test_support()
                .absolute()
                .inset_0()
                .occlude()
                .cursor_default()
                .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                    this.arm_pointer_release_shield(cx);
                }))
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .on_mouse_move(|_, _, cx| cx.stop_propagation())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_word_web_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_word_web_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_word_web_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.disarm_pointer_release_shield(cx);
                        cx.stop_propagation();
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
                        .position(pos)
                        .anchor(Anchor::TopLeft)
                        .snap_to_window_with_margin(px(8.))
                        .child(card),
                ),
        )
        .with_priority(95)
        .into_any_element()
    }


    /// Phase 28: Cursor-anchored right-click context menu for Deck Spark creative cards.
    pub(crate) fn render_spark_context_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(menu) = self.overlays.spark_context_menu.as_ref() else {
            return div().id("jinrai-spark-ctx-empty").into_any_element();
        };
        let Some(spark) = self.lexicon.spark_board.get(menu.card_idx).cloned() else {
            return div().id("jinrai-spark-ctx-empty").into_any_element();
        };
        let theme = cx.theme();
        let pop_bg = theme.popover;
        let pop_hover = theme.accent;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;

        let pos = menu.position;
        let idx = menu.card_idx;
        let pinned = *self.lexicon.spark_pinned.get(idx).unwrap_or(&false);
        let prompt_yank = spark.prompt_text();
        let prompt_copy = spark.prompt_text();
        let prompt_render = spark.prompt_text();
        let can_render = self.comfy.diffusion_enabled;
        let comfy_busy = self.comfy.busy;

        let make_row = |id: &'static str, icon: Icon, label: String| {
            div()
                .id(id)
                .test_support()
                .px_2()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_2()
                .text_base()
                .whitespace_nowrap()
                .text_color(fg)
                .hover(move |s| s.bg(pop_hover))
                .child(icon)
                .child(label)
        };

        let mut card = div()
            .id("jinrai-spark-context-menu")
            .test_support()
            .occlude()
            .min_w(self.select_menu_width(230.))
            .max_w(self.select_menu_width(460.))
            .p_1()
            .flex()
            .flex_col()
            .gap_0p5()
            .rounded_md()
            .bg(pop_bg)
            .border_1()
            .border_color(border)
            .shadow_xl()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .child(
                make_row(
                    "spark-ctx-pin",
                    Icon::new(if pinned {
                        IconName::PinOff
                    } else {
                        IconName::Pin
                    })
                    .small()
                    .text_color(if pinned { primary } else { muted_fg }),
                    if pinned {
                        "Unpin Card".to_string()
                    } else {
                        "Pin Card".to_string()
                    },
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.toggle_lexicon_spark_pin(idx, cx);
                        this.close_spark_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                ),
            )
            .child(
                make_row(
                    "spark-ctx-reroll",
                    Icon::new(IconName::RefreshCw).small().text_color(muted_fg),
                    "Reroll This Card".to_string(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.reroll_lexicon_spark_slot(idx, cx);
                        this.close_spark_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                ),
            )
            .child(
                make_row(
                    "spark-ctx-yank",
                    Icon::new(IconName::Hand)
                        .small()
                        .text_color(muted_fg),
                    "Yank Card into Prompt".to_string(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.overlays.spark_context_menu = None;
                        this.pull_text_into_prompt(
                            prompt_yank.clone(),
                            "Yanked Spark into Prompt",
                            window,
                            cx,
                        );
                        cx.stop_propagation();
                    }),
                ),
            )
            .child(
                make_row(
                    "spark-ctx-copy",
                    Icon::new(IconName::Copy).small().text_color(muted_fg),
                    "Copy Card Text".to_string(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(prompt_copy.clone()));
                        this.status_text = SharedString::from("Copied Spark card to clipboard");
                        this.close_spark_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );

        if can_render {
            card = card.child(
                make_row(
                    "spark-ctx-render",
                    Icon::new(IconName::Paintbrush).small().text_color(muted_fg),
                    if comfy_busy {
                        "Queue in ComfyUI".to_string()
                    } else {
                        "Render in ComfyUI".to_string()
                    },
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.overlays.spark_context_menu = None;
                        this.render_in_comfy(
                            prompt_render.clone(),
                            RenderOverrides::default(),
                            None,
                            cx,
                        );
                        this.focus_after_overlay(window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }

        deferred(
            div()
                .id("jinrai-spark-ctx-backdrop")
                .test_support()
                .absolute()
                .inset_0()
                .occlude()
                .cursor_default()
                .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                    this.arm_pointer_release_shield(cx);
                }))
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .on_mouse_move(|_, _, cx| cx.stop_propagation())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_spark_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_spark_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_spark_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.disarm_pointer_release_shield(cx);
                        cx.stop_propagation();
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
                        .position(pos)
                        .anchor(Anchor::TopLeft)
                        .snap_to_window_with_margin(px(8.))
                        .child(card),
                ),
        )
        .with_priority(95)
        .into_any_element()
    }


    /// Phase 28B: Cursor-anchored right-click context menu for horizontal Timeline & Queue cards.
    pub(crate) fn render_timeline_context_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(menu) = self.overlays.timeline_context_menu.as_ref() else {
            return div().id("jinrai-timeline-ctx-empty").into_any_element();
        };
        let theme = cx.theme();
        let pop_bg = theme.popover;
        let pop_hover = theme.accent;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let danger = theme.danger;

        let pos = menu.position;
        let target = menu.target.clone();

        let make_row = |id: &'static str, icon: Icon, label: String, text_col: Hsla| {
            div()
                .id(id)
                .test_support()
                .px_2()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_2()
                .text_base()
                .whitespace_nowrap()
                .text_color(text_col)
                .hover(move |s| s.bg(pop_hover))
                .child(icon)
                .child(label)
        };

        let mut card = div()
            .id("jinrai-timeline-context-menu")
            .test_support()
            .occlude()
            .min_w(self.select_menu_width(244.))
            .max_w(self.select_menu_width(460.))
            .p_1()
            .flex()
            .flex_col()
            .gap_0p5()
            .rounded_md()
            .bg(pop_bg)
            .border_1()
            .border_color(border)
            .shadow_xl()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            });

        match target {
            TimelineMenuTarget::PastTurn {
                turn_id,
                prompt_text,
                image_path,
                workflow,
                is_render,
            } => {
                let has_prompt = !prompt_text.trim().is_empty();
                let tid_jump = turn_id.clone();
                card = card.child(
                    make_row(
                        "tl-ctx-jump-results",
                        Icon::new(IconName::CornerDownLeft)
                            .small()
                            .text_color(muted_fg),
                        "Jump to Turn in Results".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.scroll_results_to_turn(&tid_jump, cx);
                            this.close_timeline_context_menu(window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
                if let Some(img_p) = image_path {
                    let img_inspect = img_p.clone();
                    card = card
                        .child(
                            make_row(
                                "tl-ctx-inspect-deck",
                                Icon::new(IconName::Eye).small().text_color(muted_fg),
                                "Inspect in Deck".to_string(),
                                fg,
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.overlays.timeline_context_menu = None;
                                    this.inspect_image_in_deck(img_inspect.clone(), cx);
                                    this.focus_after_overlay(window, cx);
                                    cx.stop_propagation();
                                }),
                            ),
                        )
                        .child(
                            make_row(
                                "tl-ctx-lightbox",
                                Icon::new(IconName::Expand).small().text_color(muted_fg),
                                "Open Popover".to_string(),
                                fg,
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.overlays.timeline_context_menu = None;
                                    this.open_image_lightbox(img_p.clone(), window, cx);
                                    cx.stop_propagation();
                                }),
                            ),
                        );
                }
                if has_prompt {
                    let p_restore = prompt_text.clone();
                    let wf_restore = workflow.clone();
                    card = card.child(
                        make_row(
                            "tl-ctx-restore-prompt",
                            Icon::new(IconName::Hand)
                                .small()
                                .text_color(muted_fg),
                            "Restore Prompt & Settings".to_string(),
                            fg,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.overlays.timeline_context_menu = None;
                                this.restore_timeline_turn_prompt(
                                    &p_restore,
                                    wf_restore.as_deref(),
                                    window,
                                    cx,
                                );
                                cx.stop_propagation();
                            }),
                        ),
                    );
                    if self.comfy.diffusion_enabled || is_render {
                        let tid_rerender = turn_id.clone();
                        let p_rerender = prompt_text.clone();
                        let lbl = if self.comfy.busy {
                            "Queue Re-render (Keep Original)".to_string()
                        } else {
                            "Re-render (Keep Original)".to_string()
                        };
                        card = card.child(
                            make_row(
                                "tl-ctx-rerender",
                                Icon::new(IconName::RefreshCw).small().text_color(muted_fg),
                                lbl,
                                fg,
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.overlays.timeline_context_menu = None;
                                    this.prime_rerender_from_turn_id(
                                        &tid_rerender,
                                        Some(&p_rerender),
                                        window,
                                        cx,
                                    );
                                    cx.stop_propagation();
                                }),
                            ),
                        );
                    }
                    let p_copy = prompt_text;
                    card = card.child(
                        make_row(
                            "tl-ctx-copy",
                            Icon::new(IconName::Copy).small().text_color(muted_fg),
                            "Copy Text".to_string(),
                            fg,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(p_copy.clone()));
                                this.status_text = SharedString::from("Copied from Timeline");
                                this.close_timeline_context_menu(window, cx);
                                cx.stop_propagation();
                            }),
                        ),
                    );
                }
                let tid_fork = turn_id;
                card = card.child(
                    make_row(
                        "tl-ctx-fork",
                        Icon::new(IconName::GitBranch).small().text_color(muted_fg),
                        "Fork Session from Here".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _window, cx| {
                            this.overlays.timeline_context_menu = None;
                            this.request_fork_session_at_turn_by_id(&tid_fork, None, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }
            TimelineMenuTarget::FileBackup {
                rel_path,
                backup_idx,
            } => {
                card = card.child(
                    make_row(
                        "tl-ctx-backup-open",
                        Icon::new(IconName::Eye).small().text_color(muted_fg),
                        "Inspect Diff in Document History".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.timeline_context_menu = None;
                            this.open_timeline_backup_diff(&rel_path, backup_idx, window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }
            TimelineMenuTarget::QueuedJob { job_id } => {
                let is_first = self
                    .comfy
                    .queue
                    .front()
                    .is_some_and(|e| e.id == job_id);
                if !is_first {
                    card = card.child(
                        make_row(
                            "tl-ctx-q-bump",
                            Icon::new(IconName::ArrowUpToLine).small().text_color(muted_fg),
                            "Move to #1 Up Next".to_string(),
                            fg,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.bump_queued_comfy_job_next(job_id, cx);
                                this.close_timeline_context_menu(window, cx);
                                cx.stop_propagation();
                            }),
                        ),
                    );
                }
                card = card
                    .child(
                        make_row(
                            "tl-ctx-q-yank",
                            Icon::new(IconName::Hand)
                                .small()
                                .text_color(muted_fg),
                            "Yank Prompt into Editor".to_string(),
                            fg,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.overlays.timeline_context_menu = None;
                                this.yank_queued_comfy_job(job_id, window, cx);
                                cx.stop_propagation();
                            }),
                        ),
                    )
                    .child(
                        make_row(
                            "tl-ctx-q-drop",
                            Icon::new(IconName::Trash).small().text_color(danger),
                            "Drop from Queue".to_string(),
                            danger,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.drop_queued_comfy_job(job_id, cx);
                                this.close_timeline_context_menu(window, cx);
                                cx.stop_propagation();
                            }),
                        ),
                    );
            }
        }

        deferred(
            div()
                .id("jinrai-timeline-ctx-backdrop")
                .test_support()
                .absolute()
                .inset_0()
                .occlude()
                .cursor_default()
                .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                    this.arm_pointer_release_shield(cx);
                }))
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .on_mouse_move(|_, _, cx| cx.stop_propagation())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_timeline_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_timeline_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_timeline_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.disarm_pointer_release_shield(cx);
                        cx.stop_propagation();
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
                        .position(pos)
                        .anchor(Anchor::TopLeft)
                        .snap_to_window_with_margin(px(8.))
                        .child(card),
                ),
        )
        .with_priority(95)
        .into_any_element()
    }

    /// Cursor-anchored right-click context menu for any tile on Kōbō's Milestone Swimlanes:
    /// Delete Tip (promoting previous milestone to new tip), Edit Milestone, Fork from Here,
    /// Replay → Tip, Re-roll Seed, Suppress, Delete Milestone, and Copy Image.
    pub(crate) fn render_kobo_milestone_context_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(menu) = self.overlays.kobo_milestone_context_menu.as_ref() else {
            return div().id("jinrai-kobo-ms-ctx-empty").into_any_element();
        };
        let Some(tl) = self.kobo.timeline.as_ref() else {
            return div().id("jinrai-kobo-ms-ctx-empty").into_any_element();
        };
        let Some(node) = tl.node(&menu.node_id) else {
            return div().id("jinrai-kobo-ms-ctx-empty").into_any_element();
        };

        let theme = cx.theme();
        let pop_bg = theme.popover;
        let pop_hover = theme.accent;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let danger = theme.danger;

        let pos = menu.position;
        let node_id = node.id.clone();
        let is_origin = node.parent_id.is_none();
        let is_historic = tl.is_historic(&node_id);
        let is_tip = !is_historic;
        let is_active_tip = node_id == tl.active_tip_id();
        let suppressed = node.suppressed;
        let has_prompt = node.op.prompt_text().is_some();
        let has_seed = !is_origin && (node.op.seed().is_some() || has_prompt);
        let out_path = PathBuf::from(&node.output_path);
        let has_file = out_path.is_file();
        let op_label = node.op.short_label();
        let role_tag = if is_origin {
            "Origin"
        } else if is_tip {
            "Tip"
        } else {
            "Historic"
        };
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

        let make_row = |id: &'static str, icon: Icon, label: String, text_col: Hsla| {
            div()
                .id(id)
                .test_support()
                .px_2()
                .py_1p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_2()
                .text_base()
                .whitespace_nowrap()
                .text_color(text_col)
                .hover(move |s| s.bg(pop_hover))
                .child(icon)
                .child(label)
        };

        let mut card = div()
            .id("jinrai-kobo-ms-context-menu")
            .test_support()
            .occlude()
            .min_w(self.select_menu_width(232.))
            .max_w(self.select_menu_width(360.))
            .p_1()
            .flex()
            .flex_col()
            .gap_0p5()
            .rounded_md()
            .bg(pop_bg)
            .border_1()
            .border_color(border)
            .shadow_xl()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .child(
                div()
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(step_icon.xsmall().text_color(primary))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(fg)
                                    .child(op_label),
                            ),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(muted_fg)
                            .child(role_tag),
                    ),
            );

        // 1. Edit Milestone (available on ANY non-origin step — both Historic AND Tip!)
        if !is_origin {
            let nid = node_id.clone();
            card = card.child(
                make_row(
                    "kobo-ms-ctx-edit",
                    Icon::new(IconName::Pencil).small().text_color(primary),
                    if is_tip {
                        "Edit Pass & Replay".to_string()
                    } else {
                        "Edit Pass".to_string()
                    },
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.overlays.kobo_milestone_context_menu = None;
                        this.kobo_timeline_open_milestone_editor(&nid, window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }

        // 2. Restore Step & Fork (loads this step's exact tool, mask, crop/outpaint & prompt
        //    onto its input image so you can tweak & re-run as a fork!) + Fork from Here
        if !is_origin {
            let nid = node_id.clone();
            let row_id = if is_tip {
                "kobo-ms-ctx-fork-parent"
            } else {
                "kobo-ms-ctx-restore-fork"
            };
            card = card.child(
                make_row(
                    row_id,
                    Icon::new(IconName::RotateCcw).small().text_color(primary),
                    "Restore Tool/Mask & Fork".to_string(),
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.overlays.kobo_milestone_context_menu = None;
                        this.kobo_timeline_restore_and_fork(&nid, window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }
        if is_historic || is_origin {
            let nid = node_id.clone();
            let lbl = if is_origin {
                "Fork from Origin".to_string()
            } else {
                "Fork after Here".to_string()
            };
            card = card.child(
                make_row(
                    "kobo-ms-ctx-fork",
                    Icon::new(IconName::GitBranch).small().text_color(primary),
                    lbl,
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.overlays.kobo_milestone_context_menu = None;
                        this.kobo_timeline_fork_from(&nid, window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }

        // 3. Replay -> Tip (for any non-origin node) + Re-roll Seed & Replay
        if !is_origin {
            let nid = node_id.clone();
            card = card.child(
                make_row(
                    "kobo-ms-ctx-replay",
                    Icon::new(IconName::Play).small().text_color(primary),
                    if is_historic {
                        "Replay → Tip".to_string()
                    } else {
                        "Replay Pass".to_string()
                    },
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.overlays.kobo_milestone_context_menu = None;
                        this.kobo_timeline_replay_node(&nid, false, window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );

            if has_seed {
                let nid = node_id.clone();
                card = card.child(
                    make_row(
                        "kobo-ms-ctx-reroll",
                        Icon::new(IconName::Sparkles).small().text_color(primary),
                        "Re-roll Seed & Replay".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.arm_pointer_release_shield(cx);
                            this.overlays.kobo_milestone_context_menu = None;
                            this.kobo_timeline_replay_node(&nid, true, window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }

            // 4. Suppress / Unsuppress (historic steps)
            if is_historic {
                let nid = node_id.clone();
                card = card.child(
                    make_row(
                        "kobo-ms-ctx-suppress",
                        Icon::new(IconName::EyeOff).small().text_color(muted_fg),
                        if suppressed {
                            "Unsuppress Pass".to_string()
                        } else {
                            "Suppress Pass".to_string()
                        },
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.arm_pointer_release_shield(cx);
                            this.overlays.kobo_milestone_context_menu = None;
                            this.kobo_timeline_toggle_suppress(&nid, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }
        }

        if !is_active_tip {
            card = card.child(
                make_row(
                    "kobo-ms-ctx-return-tip",
                    Icon::new(IconName::ArrowRight).small().text_color(muted_fg),
                    "Jump to Latest Tip".to_string(),
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.overlays.kobo_milestone_context_menu = None;
                        this.kobo_timeline_return_to_tip(window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }

        if has_file {
            let p_copy = out_path.clone();
            card = card.child(div().w_full().h(px(1.)).bg(border).my_0p5()).child(
                make_row(
                    "kobo-ms-ctx-copy-img",
                    Icon::new(IconName::Copy).small().text_color(muted_fg),
                    "Copy Image".to_string(),
                    fg,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.overlays.kobo_milestone_context_menu = None;
                        this.copy_image_file_to_clipboard(&p_copy, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }

        // 5. Delete Tip (promotes previous milestone to new tip!) or Delete Milestone
        if !is_origin {
            let nid = node_id.clone();
            card = card.child(div().w_full().h(px(1.)).bg(border).my_0p5()).child(
                make_row(
                    "kobo-ms-ctx-delete",
                    Icon::new(IconName::Trash).small().text_color(danger),
                    if is_tip {
                        "Delete Tip".to_string()
                    } else {
                        "Delete Pass".to_string()
                    },
                    danger,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.overlays.kobo_milestone_context_menu = None;
                        this.kobo_timeline_delete(&nid, window, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }

        deferred(
            div()
                .id("jinrai-kobo-ms-ctx-backdrop")
                .test_support()
                .occlude()
                .absolute()
                .inset_0()
                .size_full()
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_kobo_milestone_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_kobo_milestone_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_kobo_milestone_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.disarm_pointer_release_shield(cx);
                        cx.stop_propagation();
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
                        .position(pos)
                        .anchor(Anchor::BottomLeft)
                        .snap_to_window_with_margin(px(8.))
                        .child(card),
                ),
        )
        .with_priority(95)
        .into_any_element()
    }

    /// Cursor-anchored right-click context menu for Workspace files (from Workspace modal rows or
    /// the active Document header bar), matching the Style #1 categorized image context menu.
    pub(crate) fn render_workspace_context_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(menu) = self.overlays.workspace_context_menu.as_ref() else {
            return div().id("jinrai-ws-ctx-empty").into_any_element();
        };
        let theme = cx.theme();
        let pop_bg = theme.popover;
        let pop_hover = theme.accent;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let danger = theme.danger;

        let pos = menu.position;
        let rel = menu.rel_path.clone();
        let in_trash = menu.trash_path.is_some();
        let trash_path = menu.trash_path.clone();

        let make_row_with_hint = |id: &'static str,
                                  icon: Icon,
                                  label: String,
                                  hint: Option<&'static str>,
                                  text_col: Hsla| {
            div()
                .id(id)
                .test_support()
                .px_2()
                .py_0p5()
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .text_base()
                .line_height(relative(1.25))
                .whitespace_nowrap()
                .text_color(text_col)
                .hover(move |s| s.bg(pop_hover))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(icon)
                        .child(label),
                )
                .when_some(hint, |el, h| {
                    el.child(
                        div()
                            .flex_shrink_0()
                            .text_base()
                            .line_height(relative(1.25))
                            .text_color(muted_fg.opacity(0.85))
                            .child(h),
                    )
                })
        };

        let make_row = |id: &'static str, icon: Icon, label: String, text_col: Hsla| {
            make_row_with_hint(id, icon, label, None, text_col)
        };

        let make_sep = || {
            div()
                .my_0p5()
                .h(px(1.))
                .w_full()
                .bg(border.opacity(0.75))
        };

        let make_section_sep = |id: &'static str, title: &'static str| {
            div()
                .id(id)
                .test_support()
                .px_2()
                .pt_1()
                .pb_0()
                .w_full()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_shrink_0()
                        .text_base()
                        .line_height(relative(1.15))
                        .font_medium()
                        .text_color(muted_fg.opacity(0.85))
                        .child(title),
                )
                .child(div().flex_1().h(px(1.)).bg(border.opacity(0.75)))
        };

        let mut card = div()
            .id("jinrai-ws-context-menu")
            .test_support()
            .occlude()
            .min_w(self.select_menu_width(236.))
            .max_w(self.select_menu_width(420.))
            .p_1()
            .flex()
            .flex_col()
            .gap_0()
            .rounded_md()
            .bg(pop_bg)
            .border_1()
            .border_color(border)
            .shadow_xl()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            });

        if in_trash {
            let tp_restore = trash_path.clone().unwrap_or_default();
            let tp_del = trash_path.unwrap_or_default();
            let rel_del = rel.clone();
            card = card
                .child(
                    make_row(
                        "ws-ctx-restore",
                        Icon::new(IconName::RotateCcw).small().text_color(muted_fg),
                        "Restore from Trash".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.workspace_context_menu = None;
                            this.restore_workspace_trash_item(&tp_restore, Some(window), cx);
                            cx.stop_propagation();
                        }),
                    ),
                )
                .child(make_sep())
                .child(
                    make_row(
                        "ws-ctx-perm-delete",
                        Icon::new(IconName::Flame).small().text_color(danger),
                        "Delete Permanently".to_string(),
                        danger,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.overlays.workspace_context_menu = None;
                            this.delete_workspace_trash_item(&tp_del, &rel_del, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
        } else {
            let is_pinned = self
                .workspace
                .pinned_context
                .iter()
                .any(|p| p.rel_path == rel && p.node_addr.is_none());
            let is_readonly = is_readonly_doc_path(std::path::Path::new(&rel));
            let is_binary = is_binary_workspace_path(std::path::Path::new(&rel));
            let abs_path = self.workspace.dir.as_ref().map(|d| d.join(&rel));
            let has_backups = self
                .workspace
                .dir
                .as_ref()
                .is_some_and(|root| !list_file_backups(root, &rel).unwrap_or_default().is_empty());

            let rel_open = rel.clone();
            let rel_edit = rel.clone();
            let rel_pin = rel.clone();
            let rel_tag = rel.clone();
            let rel_hist = rel.clone();
            let rel_undo = rel.clone();
            let rel_copy_content = rel.clone();
            let rel_copy_path = rel.clone();
            let rel_trash = rel.clone();
            let abs_ext = abs_path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| rel.clone());
            let abs_copy_path = abs_ext.clone();

            let is_open_doc = !self.workspace.panel_open
                && self.workspace.active_doc.as_deref() == Some(rel.as_str());
            if !is_open_doc {
                card = card.child(
                    make_row(
                        "ws-ctx-open",
                        Icon::new(IconName::FileText).small().text_color(muted_fg),
                        "Open Document".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.workspace_context_menu = None;
                            this.workspace.panel_open = false;
                            this.open_workspace_doc(&rel_open, Some(window), cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }

            if !is_readonly {
                card = card.child(
                    make_row_with_hint(
                        "ws-ctx-edit",
                        Icon::new(IconName::FilePen).small().text_color(theme.primary),
                        "Edit in Prompt".to_string(),
                        Some("Alt+E"),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.workspace_context_menu = None;
                            this.workspace.panel_open = false;
                            this.start_edit_ws_file_in_prompt(Some(rel_edit.clone()), window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }

            if is_open_doc && !is_binary {
                let raw_lbl = if self.results.markdown_formatted {
                    "View Raw Source".to_string()
                } else {
                    "View Formatted".to_string()
                };
                card = card.child(
                    make_row_with_hint(
                        "ws-ctx-toggle-raw",
                        Icon::new(IconName::Code).small().text_color(muted_fg),
                        raw_lbl,
                        Some("Ctrl+Shift+M"),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.overlays.workspace_context_menu = None;
                            this.toggle_markdown(window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }

            if is_open_doc && !is_readonly && !is_binary {
                card = card.child(
                    make_row_with_hint(
                        "ws-ctx-zen",
                        Icon::new(IconName::Feather).small().text_color(theme.primary),
                        "Shosai (書斎) Writing Mode".to_string(),
                        Some("Ctrl+Shift+Z"),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.overlays.workspace_context_menu = None;
                            this.toggle_zen_mode(window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }

            card = card
                .child(make_section_sep("ws-ctx-sec-context", "Context"))
                .child(
                    make_row(
                        "ws-ctx-pin",
                        Icon::new(if is_pinned {
                            IconName::PinOff
                        } else {
                            IconName::Pin
                        })
                        .small()
                        .text_color(if is_pinned {
                            theme.primary
                        } else {
                            muted_fg
                        }),
                        if is_pinned {
                            "Unpin from Context".to_string()
                        } else {
                            "Pin to Context".to_string()
                        },
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.workspace_context_menu = None;
                            this.toggle_workspace_pin(
                                WorkspacePin::new(rel_pin.clone(), None),
                                cx,
                            );
                            if !this.workspace.panel_open {
                                this.focus_after_overlay(window, cx);
                            }
                            cx.stop_propagation();
                        }),
                    ),
                )
                .child(
                    make_row(
                        "ws-ctx-tag",
                        Icon::new(IconName::AtSign).small().text_color(theme.primary),
                        "Tag into Prompt".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.workspace_context_menu = None;
                            this.workspace.panel_open = false;
                            this.tag_workspace_file_into_prompt(&rel_tag, window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );

            if has_backups {
                card = card
                    .child(make_section_sep("ws-ctx-sec-history", "History"))
                    .child(
                        make_row_with_hint(
                            "ws-ctx-history",
                            Icon::new(IconName::Clock).small().text_color(muted_fg),
                            "Backup History".to_string(),
                            Some("/history"),
                            fg,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.overlays.workspace_context_menu = None;
                                this.workspace.panel_open = false;
                                if this.workspace.active_doc.as_deref() != Some(rel_hist.as_str()) {
                                    this.open_workspace_doc(&rel_hist, Some(window), cx);
                                }
                                this.open_doc_history(Some(window), cx);
                                cx.stop_propagation();
                            }),
                        ),
                    )
                    .child(
                        make_row(
                            "ws-ctx-undo",
                            Icon::new(IconName::RotateCcw).small().text_color(muted_fg),
                            "Undo Last Edit".to_string(),
                            fg,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.overlays.workspace_context_menu = None;
                                this.workspace.panel_open = false;
                                this.undo_doc_edit_for_rel(&rel_undo, false, Some(window), cx);
                                cx.stop_propagation();
                            }),
                        ),
                    );
            }

            card = card
                .child(make_section_sep("ws-ctx-sec-file", "File"))
                .child(
                    make_row(
                        "ws-ctx-open-ext",
                        Icon::new(IconName::ExternalLink)
                            .small()
                            .text_color(muted_fg),
                        "Open Externally".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            open_external_target(&abs_ext);
                            this.status_text = SharedString::from(format!("Opened {abs_ext}"));
                            this.close_workspace_context_menu(window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );

            if !is_binary {
                card = card.child(
                    make_row(
                        "ws-ctx-copy-content",
                        Icon::new(IconName::Copy).small().text_color(muted_fg),
                        "Copy Content".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            if let Some(ref root) = this.workspace.dir
                                && let Ok((_, content)) =
                                    read_workspace_file(root, &rel_copy_content)
                            {
                                cx.write_to_clipboard(ClipboardItem::new_string(content));
                                this.status_text = SharedString::from(format!(
                                    "Copied {rel_copy_content} to clipboard"
                                ));
                            }
                            this.close_workspace_context_menu(window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
            }

            card = card
                .child(
                    make_row(
                        "ws-ctx-copy-path",
                        Icon::new(IconName::FileText).small().text_color(muted_fg),
                        "Copy Path".to_string(),
                        fg,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(abs_copy_path.clone()));
                            this.status_text =
                                SharedString::from(format!("Copied path for {rel_copy_path}"));
                            this.close_workspace_context_menu(window, cx);
                            cx.stop_propagation();
                        }),
                    ),
                )
                .child(make_sep())
                .child(
                    make_row(
                        "ws-ctx-trash",
                        Icon::new(IconName::Trash).small().text_color(danger),
                        "Move to Trash".to_string(),
                        danger,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.overlays.workspace_context_menu = None;
                            this.trash_workspace_file_by_rel(&rel_trash, Some(window), cx);
                            cx.stop_propagation();
                        }),
                    ),
                );
        }

        deferred(
            div()
                .id("jinrai-ws-ctx-backdrop")
                .test_support()
                .absolute()
                .inset_0()
                .occlude()
                .cursor_default()
                .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                    this.arm_pointer_release_shield(cx);
                }))
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .on_mouse_move(|_, _, cx| cx.stop_propagation())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_workspace_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_workspace_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|this, _, window, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.close_workspace_context_menu(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.disarm_pointer_release_shield(cx);
                        cx.stop_propagation();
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
                        .position(pos)
                        .anchor(Anchor::TopLeft)
                        .snap_to_window_with_margin(px(8.))
                        .child(card),
                ),
        )
        .with_priority(98)
        .into_any_element()
    }

    /// Phase 27: Floating popover for editing ComfyUI Negative Prompts across both layers:
    /// - Workflow Baseline (saved per-workflow in `config.toml`, resettable to workflow JSON `✦`)
    /// - Session Override (saved per-session in SQLite, inherits workflow baseline when cleared)
    pub(crate) fn render_negative_prompt_popover(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(scope) = self.comfy.negative_popover_open else {
            return div().id("jinrai-neg-popover-empty").into_any_element();
        };
        let theme = cx.theme();
        let pop_bg = theme.popover;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let warning = theme.warning;
        let title_bar = theme.title_bar;

        let wf_stem = self
            .active_comfy_workflow_summary()
            .map(|w| w.stem.clone())
            .unwrap_or_else(|| "Active Workflow".to_string());
        let neg_supported = self.active_comfy_workflow_summary().is_none()
            || self.active_workflow_supports_negative();
        let json_default = self
            .active_workflow_json_default_negative()
            .unwrap_or_default();
        let wf_baseline = self
            .config
            .comfyui
            .negative_prompt
            .clone()
            .unwrap_or_else(|| json_default.clone());

        let inherit_hint = match scope {
            NegativePromptScope::Workflow => {
                if json_default.trim().is_empty() {
                    format!("Workflow JSON default (✦) for {wf_stem}: (empty)")
                } else {
                    format!("Workflow JSON default (✦) for {wf_stem}: {json_default}")
                }
            }
            NegativePromptScope::Session => {
                if wf_baseline.trim().is_empty() {
                    format!("Inherited workflow baseline ({wf_stem}): (empty)")
                } else {
                    format!("Inherited workflow baseline ({wf_stem}): {wf_baseline}")
                }
            }
        };

        let reset_label = match scope {
            NegativePromptScope::Workflow => "Reset to ✦ Default",
            NegativePromptScope::Session => "Inherit Workflow",
        };
        let reset_tip = match scope {
            NegativePromptScope::Workflow => {
                "Revert workflow baseline to JSON's built-in negative (✦)"
            }
            NegativePromptScope::Session => {
                "Clear session override to inherit workflow baseline"
            }
        };

        let wf_tab_btn = {
            let b = Button::new("neg-scope-workflow-btn")
                .large()
                .h(px(28.))
                .px_2()
                .label(format!("Workflow ({wf_stem})"))
                .tooltip("Baseline negative prompt saved per workflow in config.toml")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.switch_negative_prompt_scope(NegativePromptScope::Workflow, window, cx);
                }));
            if scope == NegativePromptScope::Workflow {
                b.primary()
            } else {
                b.outline()
            }
        };
        let sess_tab_btn = {
            let b = Button::new("neg-scope-session-btn")
                .large()
                .h(px(28.))
                .px_2()
                .label("Session Override")
                .tooltip("Per-session negative prompt override\nOverrides workflow baseline")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.switch_negative_prompt_scope(NegativePromptScope::Session, window, cx);
                }));
            if scope == NegativePromptScope::Session {
                b.primary()
            } else {
                b.outline()
            }
        };

        let card = div()
            .id("jinrai-negative-prompt-popover")
            .test_support()
            .occlude()
            .w(px(540.))
            .max_w(gpui_kit::relative(0.94))
            .max_h(gpui_kit::relative(0.90))
            .p_3()
            .rounded_lg()
            .bg(pop_bg)
            .border_1()
            .border_color(border)
            .shadow_xl()
            .flex()
            .flex_col()
            .gap_2p5()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
                cx.stop_propagation();
            })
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
                            .child(Icon::new(IconName::CircleMinus).small().text_color(fg))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(fg)
                                    .child("Negative Prompt"),
                            ),
                    )
                    .child(
                        Button::new("neg-popover-close-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip("Close Negative Prompt editor (Esc)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_negative_prompt_popover(window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(wf_tab_btn)
                    .child(sess_tab_btn),
            )
            .when(!neg_supported, |el| {
                el.child(
                    div()
                        .id("neg-unsupported-banner")
                        .test_support()
                        .px_2()
                        .py_1p5()
                        .rounded_sm()
                        .bg(title_bar)
                        .border_1()
                        .border_color(warning.opacity(0.6))
                        .text_base()
                        .text_color(warning)
                        .child(format!(
                            "Active workflow \"{wf_stem}\" has no negative prompt node — saved text will apply when using workflows that support negatives."
                        )),
                )
            })
            .child(
                div()
                    .id("neg-prompt-textarea-wrap")
                    .test_support()
                    .w_full()
                    .h(px(120.))
                    .child(
                        Textarea::new(&self.comfy.negative_input)
                            .h_full()
                            .text_base()
                            .font_family(self.config.ui.mono_font.clone()),
                    ),
            )
            .child(
                div()
                    .text_base()
                    .text_color(muted_fg)
                    .child(inherit_hint),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        Button::new("neg-popover-reset-btn")
                            .outline()
                            .large()
                            .h(px(28.))
                            .px_2()
                            .icon(Icon::new(IconName::RotateCcw))
                            .label(reset_label)
                            .tooltip(reset_tip)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.reset_negative_prompt(scope, window, cx);
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("neg-popover-cancel-btn")
                                    .outline()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .label("Cancel")
                                    .tooltip("Discard unsaved edits & close (Esc)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.close_negative_prompt_popover(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("neg-popover-save-btn")
                                    .primary()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .icon(Icon::new(IconName::Check))
                                    .label("Save")
                                    .tooltip(sc_hint("Save negative prompt & close (Ctrl+Enter)"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_negative_prompt_from_popover(true, window, cx);
                                    })),
                            ),
                    ),
            );

        div()
            .id("jinrai-negative-prompt-backdrop")
            .test_support()
            .absolute()
            .inset_0()
            .occlude()
            .cursor_default()
            .bg(gpui_kit::gpui::black().opacity(0.35))
            .flex()
            .items_center()
            .justify_center()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_move(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.arm_pointer_release_shield(cx);
                    this.close_negative_prompt_popover(window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, window, cx| {
                    this.arm_pointer_release_shield(cx);
                    this.close_negative_prompt_popover(window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, _, window, cx| {
                    this.arm_pointer_release_shield(cx);
                    this.close_negative_prompt_popover(window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.disarm_pointer_release_shield(cx);
                    cx.stop_propagation();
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
            .child(card)
            .into_any_element()
    }

    /// Phase 1.4B: Cursor-anchored `Ctrl+K` / whitespace-`Ctrl+Space` Command & Parameter Popover.
    /// - Anchors directly at the editor's live caret (`cursor_bounds()`), never jumping to the top.
    /// - Empty search shows instructions only (zero unprompted 42-command noise dump).
    /// - Selecting parameters switches this same cursor popover into single-column parameter rows
    ///   with razor-thin arrowless dropdowns and single-column choice lists (no extra bars above Prompt).
    pub(crate) fn render_command_palette_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let bg = theme.popover;
        let border = theme.border;
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let primary = theme.primary;

        // Use the frozen anchor snapshotted when opened so typing/filtering NEVER moves the input:
        // - `open_below == true`: `Anchor::TopLeft` just below the active cursor line (input at top, list expands down).
        // - `open_below == false`: `Anchor::BottomLeft` just above the active cursor line (input pinned at bottom, list expands up).
        let (anchor_pos, max_body_h, open_below) =
            self.prompt.command_palette_anchor.unwrap_or_else(|| {
                let ed = self.prompt.input.read(cx);
                let lh = (self.config.ui.prompt_font_size * 1.45).max(18.0);
                if let Some((cb, line_h)) = ed
                    .prepaint_caret_geometry()
                    .map(|g| (g.cursor_bounds(), g.line_height()))
                    .or_else(|| ed.cursor_layout())
                {
                    (
                        point(cb.origin.x, cb.origin.y + line_h + px(2.0)),
                        lh * 10.0,
                        true,
                    )
                } else {
                    let ib = ed.input_bounds();
                    (
                        point(ib.origin.x + px(8.0), ib.origin.y + px(lh + 4.0)),
                        lh * 10.0,
                        true,
                    )
                }
            });

        let query_empty = self
            .prompt
            .command_palette_input
            .read(cx)
            .value()
            .trim()
            .is_empty();

        let body = if query_empty && !self.prompt.command_palette_browse_all {
            // Clean instruction-only state: ZERO unprompted 42-command noise dump!
            div()
                .id("jinrai-command-palette-hint")
                .test_support()
                .w_full()
                .px_2p5()
                .py_2()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_base()
                        .text_color(fg)
                        .child("Type a command (e.g. create-image, edit-file, pose-image, export) or press ↓ to browse A–Z."),
                )
                .child(
                    div()
                        .text_base()
                        .text_color(muted)
                        .child("Space autocompletes hyphens · Enter primes command bar · ↓ browse all · Esc cancel"),
                )
                .into_any_element()
        } else {
            let mut list = div()
                .id("jinrai-command-palette-list")
                .test_support()
                .w_full()
                .max_h(px(max_body_h))
                .overflow_y_scroll()
                .track_scroll(&self.prompt.command_palette_scroll)
                .flex()
                .flex_col()
                .gap_0p5()
                .p_1()
                .pr_3();

            if self.prompt.command_palette_matches.is_empty() {
                list = list.child(
                    div()
                        .px_2()
                        .py_1p5()
                        .text_base()
                        .text_color(muted)
                        .child("No matching commands"),
                );
            } else {
                for (idx, spec) in self.prompt.command_palette_matches.iter().enumerate() {
                    let is_sel = idx == self.prompt.command_palette_idx;
                    let needs_ws = self.workspace.dir.is_none()
                        && Self::is_workspace_only_command(spec.cmd);
                    let row_bg = if is_sel {
                        primary
                    } else {
                        gpui_kit::gpui::transparent_black()
                    };
                    let cmd_fg = if is_sel {
                        theme.primary_foreground
                    } else if needs_ws {
                        muted
                    } else {
                        primary
                    };
                    let desc_fg = if is_sel {
                        theme.primary_foreground.opacity(0.92)
                    } else if needs_ws {
                        muted.opacity(0.75)
                    } else {
                        fg
                    };
                    list = list.child(
                        div()
                            .id(("jinrai-palette-row", idx))
                            .test_support()
                            .w_full()
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(row_bg)
                            .hover(move |s| {
                                if is_sel {
                                    s
                                } else {
                                    s.bg(theme.list_hover)
                                }
                            })
                            .flex()
                            .items_center()
                            .gap_2()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.accept_command_palette_item(idx, true, window, cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .child(
                                div()
                                    .min_w(rems(10.5))
                                    .flex_shrink_0()
                                    .whitespace_nowrap()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_base()
                                    .font_semibold()
                                    .text_color(cmd_fg)
                                    .child(spec.cmd),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_1p5()
                                    .py(px(0.5))
                                    .rounded_sm()
                                    .bg(if is_sel {
                                        theme.primary_foreground.opacity(0.16)
                                    } else {
                                        theme.secondary
                                    })
                                    .border_1()
                                    .border_color(if is_sel {
                                        theme.primary_foreground.opacity(0.35)
                                    } else {
                                        border
                                    })
                                    .text_base()
                                    .text_color(if is_sel {
                                        theme.primary_foreground
                                    } else {
                                        muted
                                    })
                                    .child(spec.category),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_base()
                                    .text_color(desc_fg)
                                    .child(spec.description),
                            ),
                    );
                }
            }
            div()
                .relative()
                .w_full()
                .child(list)
                .child(Scrollbar::vertical(&self.prompt.command_palette_scroll))
                .into_any_element()
        };

        let input_bar = div()
            .w_full()
            .px_2()
            .py_1p5()
            .when(open_below, |d| d.border_b_1().border_color(border.opacity(0.45)))
            .when(!open_below, |d| d.border_t_1().border_color(border.opacity(0.45)))
            .flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .id("jinrai-command-palette-slash-prefix")
                    .test_support()
                    .flex_shrink_0()
                    .px_1()
                    .font_family(theme.mono_font_family.clone())
                    .text_base()
                    .font_bold()
                    .text_color(primary)
                    .child("/"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&self.prompt.command_palette_input)),
            )
            .child(
                Button::new("slash-help-btn")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::CircleQuestionMark))
                    .tooltip("Slash Commands Reference & Examples")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.prompt.command_palette_opened_by_slash = false;
                        this.close_command_palette(window, cx);
                        this.show_slash_commands_help(None, window, cx);
                    })),
            )
            .child(
                Button::new("command-palette-close-btn")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::X))
                    .tooltip("Close (Esc)")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_command_palette(window, cx);
                    })),
            );

        let mut card = div()
            .id("jinrai-command-palette-modal")
            .test_support()
            .w(rems(48.))
            .max_w(rems(58.))
            .rounded_md()
            .bg(bg)
            .border_1()
            .border_color(border.opacity(0.85))
            .shadow_lg()
            .occlude()
            .flex()
            .flex_col()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation());
        if open_below {
            card = card.child(input_bar).child(body);
        } else {
            card = card.child(body).child(input_bar);
        }

        // Transparent click-outside dismiss shield + cursor-anchored popover (zero screen dimming, zero jumping!)
        div()
            .id("jinrai-command-palette-backdrop")
            .test_support()
            .absolute()
            .inset_0()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.arm_pointer_release_shield(cx);
                    this.close_command_palette(window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, window, cx| {
                    this.arm_pointer_release_shield(cx);
                    this.close_command_palette(window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, _, window, cx| {
                    this.arm_pointer_release_shield(cx);
                    this.close_command_palette(window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.disarm_pointer_release_shield(cx);
                    cx.stop_propagation();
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
                deferred(
                    anchored()
                        .position(anchor_pos)
                        .anchor(if open_below {
                            Anchor::TopLeft
                        } else {
                            Anchor::BottomLeft
                        })
                        .snap_to_window_with_margin(px(8.0))
                        .child(card),
                )
                .with_priority(gpui_kit::base::POPUP_PRIORITY + 2),
            )
            .into_any_element()
    }

    /// Ultra-minimalistic vertical single-column choice dropdown anchored directly beneath the
    /// active parameter slot in the Prompt's docked horizontal function signature bar.
    pub(crate) fn render_armed_action_dropdown_popover(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(ref act) = self.prompt.armed_action else {
            return div().into_any_element();
        };
        if !act.dropdown_open {
            return div().into_any_element();
        }
        let theme = cx.theme();
        let bg = theme.popover;
        let border = theme.border;
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let primary = theme.primary;
        let accent = theme.accent;
        let mono_font = theme.mono_font_family.clone();

        let slot_bounds = act
            .focused_slot
            .and_then(|idx| act.slot_bounds.get(idx))
            .map(|c| c.get())
            .unwrap_or_default();
        let anchor_pos = if f32::from(slot_bounds.size.width) > 1.0 {
            point(slot_bounds.origin.x, slot_bounds.bottom() + px(4.0))
        } else {
            let eb = self.prompt.editor_bounds.get();
            point(eb.origin.x + px(8.0), eb.origin.y + px(32.0))
        };
        let is_image_slot = act
            .focused_slot
            .and_then(|idx| act.params.get(idx))
            .is_some_and(|p| p.kind == ParamKind::ComfyImage);

        let mut choices = div()
            .id("jinrai-action-dropdown-list")
            .test_support()
            .w_full()
            .max_h(if is_image_slot { rems(18.) } else { rems(13.) })
            .overflow_y_scroll()
            .track_scroll(&act.dropdown_scroll)
            .flex()
            .flex_col()
            .gap_0p5()
            .p_1()
            .pr_3();

        if act.dropdown_items.is_empty() {
            choices = choices.child(
                div()
                    .px_2()
                    .py_1()
                    .text_base()
                    .text_color(muted)
                    .child(if is_image_slot {
                        "No images in this session yet"
                    } else {
                        "Type a value and press Enter"
                    }),
            );
        } else {
            for (i, item) in act.dropdown_items.iter().enumerate() {
                let is_sel = i == act.dropdown_idx;
                let is_default_opt = item == "✦ Default";
                let img_desc = if is_image_slot {
                    find_session_image_by_hint(item, &self.prompt.session_images)
                } else {
                    None
                };

                let mut row = div()
                    .id(("jinrai-action-dropdown-item", i))
                    .test_support()
                    .w_full()
                    .px_2()
                    .py(if is_image_slot { px(4.0) } else { px(2.0) })
                    .rounded_sm()
                    .cursor_pointer()
                    .bg(if is_sel {
                        accent
                    } else {
                        gpui_kit::gpui::transparent_black()
                    })
                    .hover(move |s| s.bg(accent.opacity(0.7)))
                    .flex()
                    .items_center()
                    .gap_2()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.commit_armed_action_dropdown(Some(i), window, cx);
                            cx.stop_propagation();
                        }),
                    );

                if let Some(desc) = img_desc {
                    let p = PathBuf::from(&desc.path);
                    if p.is_file() {
                        row = row.child(
                            img(p)
                                .w(rems(2.75))
                                .h(rems(2.75))
                                .flex_shrink_0()
                                .rounded_sm()
                                .object_fit(gpui_kit::gpui::ObjectFit::Cover),
                        );
                    }
                    let meta = match desc.time_hhmm.as_deref() {
                        Some(ts) => format!("{} · {ts}", desc.role),
                        None => desc.role.clone(),
                    };
                    row = row.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .gap_0()
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_base()
                                            .line_height(relative(1.2))
                                            .font_medium()
                                            .text_color(if is_sel { primary } else { fg })
                                            .child(desc.slug.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_base()
                                            .line_height(relative(1.2))
                                            .text_color(muted)
                                            .child(meta),
                                    ),
                            )
                            .child(
                                div()
                                    .id(("jinrai-action-dropdown-filename", i))
                                    .test_support()
                                    .w_full()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_base()
                                    .line_height(relative(1.2))
                                    .font_family(mono_font.clone())
                                    .text_color(muted.opacity(0.85))
                                    .child(desc.filename.clone()),
                            ),
                    );
                } else {
                    row = row.child(
                        div()
                            .w_full()
                            .whitespace_nowrap()
                            .text_base()
                            .text_color(if is_sel {
                                primary
                            } else if is_default_opt {
                                muted
                            } else {
                                fg
                            })
                            .child(item.clone()),
                    );
                }

                choices = choices.child(row);
            }
        }

        let dropdown = div()
            .id("jinrai-action-param-dropdown")
            .test_support()
            .min_w(if is_image_slot { rems(24.) } else { rems(15.) })
            .max_w(rems(32.))
            .rounded_md()
            .bg(bg)
            .border_1()
            .border_color(border.opacity(0.8))
            .shadow_lg()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .child(
                div()
                    .px_1p5()
                    .py_1()
                    .border_b_1()
                    .border_color(border.opacity(0.45))
                    .child(Input::new(&self.prompt.armed_action_dropdown_input)),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .child(choices)
                    .child(Scrollbar::vertical(&act.dropdown_scroll)),
            );

        div()
            .id("jinrai-action-dropdown-backdrop")
            .test_support()
            .absolute()
            .inset_0()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.arm_pointer_release_shield(cx);
                    if let Some(ref mut act) = this.prompt.armed_action {
                        act.dropdown_open = false;
                        act.dropdown_items.clear();
                        act.dropdown_idx = 0;
                    }
                    window.focus(&this.prompt.armed_action_focus, cx);
                    cx.notify();
                    cx.stop_propagation();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.disarm_pointer_release_shield(cx);
                    cx.stop_propagation();
                }),
            )
            .child(
                deferred(
                    anchored()
                        .position(anchor_pos)
                        .anchor(Anchor::TopLeft)
                        .snap_to_window_with_margin(px(8.0))
                        .child(dropdown),
                )
                .with_priority(gpui_kit::base::POPUP_PRIORITY + 2),
            )
            .into_any_element()
    }
}
