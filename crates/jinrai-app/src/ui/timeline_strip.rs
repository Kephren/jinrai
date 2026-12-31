use crate::*;
use std::path::PathBuf;

#[derive(Debug, Clone)]
enum PastMilestoneKind {
    Render {
        turn_id: String,
        image_path: Option<PathBuf>,
        thumb_path: Option<PathBuf>,
        workflow: String,
        prompt_text: String,
        timestamp: String,
    },
    PromptCard {
        turn_id: String,
        prompt_text: String,
        model: String,
        timestamp: String,
    },
    UserPrompt {
        turn_id: String,
        text: String,
        timestamp: String,
    },
    AssistantReply {
        turn_id: String,
        text: String,
        model: String,
        timestamp: String,
    },
    FileBackup {
        rel_path: String,
        backup_idx: usize,
        label: String,
        timestamp: String,
    },
}

fn compact_preview(s: &str, max_chars: usize) -> String {
    let one_line: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = one_line.chars().collect();
    if chars.len() > max_chars {
        format!(
            "{}…",
            chars[..max_chars.saturating_sub(1)]
                .iter()
                .collect::<String>()
        )
    } else {
        one_line
    }
}

fn extract_comfy_workflow_from_model_tag(model: &str) -> String {
    if let Some(rest) = model.strip_prefix("ComfyUI (")
        && let Some(wf) = rest.strip_suffix(')')
    {
        return wf.to_string();
    }
    if let Some(rest) = model.strip_prefix("ComfyUI Matrix (")
        && let Some(wf) = rest.strip_suffix(')')
    {
        return format!("Matrix · {wf}");
    }
    if model.is_empty() {
        "ComfyUI".to_string()
    } else {
        model.to_string()
    }
}

impl JinraiApp {
    pub(crate) fn toggle_timeline(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        self.layout.timeline_open = !self.layout.timeline_open;
        if !self.layout.timeline_open && self.layout.maximized_pane == Some(MaximizedPane::Timeline)
        {
            self.layout.maximized_pane = None;
        }
        if self.layout.timeline_open {
            self.layout.timeline_scroll_to_end.set(true);
            if let Some(win) = window {
                self.layout.timeline_focus.focus(win, cx);
            }
            self.status_text = SharedString::from(format!(
                "Timeline & Queue open (←/→ or wheel to scrub • {} to fold)",
                if cfg!(target_os = "macos") {
                    "⌘⇧B"
                } else {
                    "Ctrl+Shift+B"
                }
            ));
        } else {
            self.overlays.timeline_context_menu = None;
            if let Some(win) = window {
                self.prompt.input.update(cx, |ed, cx| ed.focus(win, cx));
            }
            self.status_text = SharedString::from("Timeline & Queue folded");
        }
        cx.notify();
    }

    pub(crate) fn open_timeline_to_queue(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.layout.timeline_open = true;
        self.layout.timeline_scroll_to_end.set(true);
        if !self.comfy.queue.is_empty() || self.comfy.busy {
            self.layout.timeline_filter = TimelineFilter::All;
        }
        if let Some(win) = window {
            self.layout.timeline_focus.focus(win, cx);
        }
        cx.notify();
    }

    pub(crate) fn scroll_timeline_by(&mut self, delta_x: f32, cx: &mut Context<Self>) {
        let cur = self.layout.timeline_scroll.offset();
        let max = self.layout.timeline_scroll.max_offset();
        let cur_x: f32 = cur.x.into();
        let max_x: f32 = max.x.into();
        let next_x = (cur_x - delta_x).clamp(-max_x.max(0.0), 0.0);
        self.layout.timeline_scroll.set_offset(point(px(next_x), cur.y));
        cx.notify();
    }

    pub(crate) fn scroll_timeline_to_start(&mut self, cx: &mut Context<Self>) {
        let cur = self.layout.timeline_scroll.offset();
        self.layout.timeline_scroll.set_offset(point(px(0.), cur.y));
        cx.notify();
    }

    pub(crate) fn scroll_timeline_to_end(&mut self, cx: &mut Context<Self>) {
        let cur = self.layout.timeline_scroll.offset();
        let max_x: f32 = self.layout.timeline_scroll.max_offset().x.into();
        self.layout
            .timeline_scroll
            .set_offset(point(px(-max_x.max(0.0)), cur.y));
        cx.notify();
    }

    pub(crate) fn open_timeline_context_menu(
        &mut self,
        target: TimelineMenuTarget,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlays.active_picker = None;
        self.overlays.image_context_menu = None;
        self.overlays.word_web_context_menu = None;
        self.overlays.spark_context_menu = None;
        self.overlays.timeline_context_menu = Some(TimelineContextMenuState { target, position });
        self.root_focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn close_timeline_context_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlays.timeline_context_menu.take().is_some() {
            self.focus_after_overlay(window, cx);
            cx.notify();
        }
    }

    pub(crate) fn restore_timeline_turn_prompt(
        &mut self,
        prompt_text: &str,
        workflow: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let clean = prompt_text.trim();
        if clean.is_empty() {
            return;
        }
        if let Some(wf) = workflow
            && !wf.is_empty()
            && self.comfy.workflows.iter().any(|w| w.stem == wf)
        {
            self.comfy.active_workflow = Some(wf.to_string());
            let _ = self
                .store
                .update_session_comfy_workflow(&self.active_session_id, Some(wf));
        }
        self.set_active_comfy_prompt(Some(clean.to_string()), ActivePromptSource::User, cx);
        self.pull_text_into_prompt(
            clean.to_string(),
            "Restored prompt & settings from Timeline (non-destructive)",
            window,
            cx,
        );
    }

    fn estimate_turn_visual_height(&self, turn: &TurnRecord) -> f32 {
        let mut h = 52.0_f32;
        if turn.role == "assistant" && !turn.thinking.trim().is_empty() {
            let expanded = self
                .results
                .thinking_overrides
                .get(&turn.id)
                .copied()
                .unwrap_or(!self.results.brief_mode);
            if expanded {
                let think_lines: f32 = turn
                    .thinking
                    .lines()
                    .map(|l| ((l.chars().count() as f32 / 78.0).ceil()).max(1.0))
                    .sum();
                h += 24.0 + think_lines * 19.0;
            } else {
                h += 26.0;
            }
        }
        let body_lines: f32 = turn
            .content
            .lines()
            .map(|l| ((l.chars().count() as f32 / 78.0).ceil()).max(1.0))
            .sum::<f32>()
            .max(1.0);
        h += body_lines * 20.0;
        if self.results.images_enabled {
            let img_count = extract_local_file_paths(&turn.content).len();
            if img_count > 0 {
                let thumb_h = self.config.comfyui.thumb_px.clamp(160, 480) as f32;
                h += (img_count as f32) * (thumb_h + 24.0);
            }
        }
        h
    }

    /// Scrolls Results straight to `turn_id` without modifying the Prompt draft,
    /// ensuring Results is visible if another pane was maximized.
    pub(crate) fn scroll_results_to_turn(&mut self, turn_id: &str, cx: &mut Context<Self>) {
        if matches!(
            self.layout.maximized_pane,
            Some(
                MaximizedPane::Deck
                    | MaximizedPane::Document
                    | MaximizedPane::Prompt
                    | MaximizedPane::Timeline
            )
        ) {
            self.layout.maximized_pane = None;
        }
        let Some(target_idx) = self.turns.iter().position(|t| t.id == turn_id) else {
            return;
        };
        let mut before_h = 0.0_f32;
        let mut total_h = 0.0_f32;
        for (i, t) in self.turns.iter().enumerate() {
            let th = self.estimate_turn_visual_height(t);
            if i < target_idx {
                before_h += th;
            }
            total_h += th;
        }
        let max_y: f32 = self.results.scroll.max_offset().y.into();
        if max_y > 1.0 && total_h > 1.0 {
            let target_y = if target_idx == 0 {
                0.0
            } else if target_idx + 1 >= self.turns.len() {
                max_y
            } else {
                let viewport_est = 360.0_f32;
                ((before_h / total_h) * (max_y + viewport_est)).clamp(0.0, max_y)
            };
            self.results.autoscroll = false;
            self.results
                .scroll
                .set_offset(point(px(0.), px(-target_y)));
        }
        self.status_text = SharedString::from(format!(
            "Jumped to Turn #{} in Results",
            target_idx + 1
        ));
        cx.notify();
    }

    /// Navigates to a ComfyUI render milestone: scrolls Results to that render turn AND
    /// opens Collage + Deck → Inspect focused on the rendered image.
    pub(crate) fn jump_to_timeline_render(
        &mut self,
        turn_id: &str,
        image_path: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.scroll_results_to_turn(turn_id, cx);
        if let Some(path) = image_path {
            self.inspect_image_in_deck(path, cx);
        }
    }

    pub(crate) fn open_timeline_backup_diff(
        &mut self,
        rel_path: &str,
        backup_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.layout.maximized_pane,
            Some(MaximizedPane::Results | MaximizedPane::Deck | MaximizedPane::Prompt | MaximizedPane::Timeline)
        ) {
            self.layout.maximized_pane = None;
        }
        self.layout.doc_col_open = true;
        self.open_workspace_doc(rel_path, Some(window), cx);
        self.open_doc_history(Some(window), cx);
        if backup_idx < self.doc.history_entries.len() {
            self.select_doc_history_snapshot(backup_idx, Some(window), cx);
        }
        cx.notify();
    }

    fn collect_past_milestones(&self) -> Vec<PastMilestoneKind> {
        let mut out = Vec::new();
        let include_date = timeline_needs_date(
            self.turns
                .iter()
                .filter(|t| t.role != "error")
                .map(|t| t.created_at.as_str()),
        );
        for t in &self.turns {
            if t.role == "error" {
                continue;
            }
            let ts = format_local_timeline_stamp(&t.created_at, include_date);
            if t.role == "user" {
                let text = t.content.trim().to_string();
                if !text.is_empty() {
                    out.push(PastMilestoneKind::UserPrompt {
                        turn_id: t.id.clone(),
                        text,
                        timestamp: ts,
                    });
                }
                continue;
            }
            if t.kind == TurnKind::ComfyRender || t.model.starts_with("ComfyUI") {
                let paths = extract_local_file_paths(&t.content);
                let first_path = paths.into_iter().next();
                let deck_item = first_path
                    .as_ref()
                    .and_then(|p| self.deck.items.iter().find(|it| &it.path == p));
                let thumb_path = deck_item
                    .and_then(|it| it.thumb_path.clone())
                    .or_else(|| first_path.clone());
                let prompt_text = deck_item
                    .map(|it| it.meta.prompt_text.clone())
                    .filter(|p| !p.trim().is_empty())
                    .or_else(|| {
                        t.content
                            .lines()
                            .find(|l| l.trim_start().starts_with("> "))
                            .map(|l| l.trim_start().trim_start_matches("> ").trim_matches('*').to_string())
                    })
                    .unwrap_or_default();
                let wf = deck_item
                    .map(|it| it.meta.workflow.clone())
                    .filter(|w| !w.trim().is_empty())
                    .unwrap_or_else(|| extract_comfy_workflow_from_model_tag(&t.model));
                out.push(PastMilestoneKind::Render {
                    turn_id: t.id.clone(),
                    image_path: first_path,
                    thumb_path,
                    workflow: wf,
                    prompt_text,
                    timestamp: ts,
                });
                continue;
            }
            let cards = extract_structured_prompt_cards(&t.content, &self.comfy.workflows);
            if t.kind == TurnKind::DrawPrompt || !cards.is_empty() {
                let prompt_text = cards
                    .first()
                    .map(|c| c.prompt.clone())
                    .unwrap_or_else(|| t.content.trim().to_string());
                out.push(PastMilestoneKind::PromptCard {
                    turn_id: t.id.clone(),
                    prompt_text,
                    model: t.model.clone(),
                    timestamp: ts,
                });
                continue;
            }
            let txt = t.content.trim().to_string();
            if !txt.is_empty() {
                out.push(PastMilestoneKind::AssistantReply {
                    turn_id: t.id.clone(),
                    text: txt,
                    model: t.model.clone(),
                    timestamp: ts,
                });
            }
        }

        // Also surface Workspace .jinrai-backups/ snapshots for the active document (cached — zero per-frame read_dir)
        if let (Some(root), Some(rel)) = (
            self.workspace.dir.as_deref(),
            self.workspace.active_doc.as_deref(),
        ) {
            let backups = list_file_backups_cached(root, rel);
            for (idx, b) in backups.into_iter().take(6).enumerate() {
                out.push(PastMilestoneKind::FileBackup {
                    rel_path: rel.to_string(),
                    backup_idx: idx,
                    label: format!("{:?} backup", b.source),
                    timestamp: b.timestamp_display,
                });
            }
        }
        out
    }

    pub(crate) fn render_timeline_strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let title_bar = theme.title_bar;
        let secondary = theme.secondary;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let warning = theme.warning;

        let is_max = self.layout.maximized_pane == Some(MaximizedPane::Timeline);
        let filter = self.layout.timeline_filter;
        let milestones = self.collect_past_milestones();

        let render_cnt = milestones
            .iter()
            .filter(|m| matches!(m, PastMilestoneKind::Render { .. }))
            .count();
        let prompt_cnt = milestones
            .iter()
            .filter(|m| {
                matches!(
                    m,
                    PastMilestoneKind::UserPrompt { .. } | PastMilestoneKind::PromptCard { .. }
                )
            })
            .count();
        let file_cnt = milestones
            .iter()
            .filter(|m| matches!(m, PastMilestoneKind::FileBackup { .. }))
            .count();
        let queue_cnt = self.comfy.queue.len();

        let filtered_past: Vec<PastMilestoneKind> = match filter {
            TimelineFilter::All => milestones,
            TimelineFilter::Renders => milestones
                .into_iter()
                .filter(|m| matches!(m, PastMilestoneKind::Render { .. }))
                .collect(),
            TimelineFilter::Prompts => milestones
                .into_iter()
                .filter(|m| {
                    matches!(
                        m,
                        PastMilestoneKind::UserPrompt { .. } | PastMilestoneKind::PromptCard { .. }
                    )
                })
                .collect(),
            TimelineFilter::Files => milestones
                .into_iter()
                .filter(|m| matches!(m, PastMilestoneKind::FileBackup { .. }))
                .collect(),
            TimelineFilter::Queue => Vec::new(),
        };

        let make_filter_pill = |id: &'static str, target: TimelineFilter, label: String| {
            let active = filter == target;
            div()
                .id(id)
                .test_support()
                .cursor_pointer()
                .px_2()
                .py(px(2.))
                .rounded_sm()
                .border_1()
                .border_color(if active { primary } else { border })
                .bg(if active {
                    primary.opacity(0.18)
                } else {
                    bg
                })
                .text_base()
                .text_color(if active { primary } else { muted_fg })
                .hover(move |s| s.border_color(primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.layout.timeline_filter = target;
                        cx.notify();
                        cx.stop_propagation();
                    }),
                )
                .child(label)
        };

        let header = div()
            .id("jinrai-timeline-header")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .px_2p5()
            .py_1()
            .bg(title_bar)
            .border_b_1()
            .border_color(border)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .child(Icon::new(IconName::Clock).small().text_color(primary))
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(fg)
                            .child("Timeline & Queue"),
                    )
                    .child(make_filter_pill(
                        "timeline-filter-all",
                        TimelineFilter::All,
                        TimelineFilter::All.label().to_string(),
                    ))
                    .child(make_filter_pill(
                        "timeline-filter-renders",
                        TimelineFilter::Renders,
                        if render_cnt > 0 {
                            format!("Renders ({render_cnt})")
                        } else {
                            "Renders".to_string()
                        },
                    ))
                    .child(make_filter_pill(
                        "timeline-filter-prompts",
                        TimelineFilter::Prompts,
                        if prompt_cnt > 0 {
                            format!("Prompts ({prompt_cnt})")
                        } else {
                            "Prompts".to_string()
                        },
                    ))
                    .when(self.workspace.dir.is_some() || file_cnt > 0, |row| {
                        row.child(make_filter_pill(
                            "timeline-filter-files",
                            TimelineFilter::Files,
                            if file_cnt > 0 {
                                format!("Files ({file_cnt})")
                            } else {
                                "Files".to_string()
                            },
                        ))
                    })
                    .child(make_filter_pill(
                        "timeline-filter-queue",
                        TimelineFilter::Queue,
                        if queue_cnt > 0 {
                            format!("Queue ({queue_cnt})")
                        } else {
                            "Queue".to_string()
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("timeline-scroll-left-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::ChevronLeft))
                            .tooltip("Scroll Timeline left (← / h • Home for start)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.layout.timeline_focus.focus(window, cx);
                                this.scroll_timeline_by(-320.0, cx);
                            })),
                    )
                    .child(
                        Button::new("timeline-jump-now-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::LocateFixed))
                            .tooltip("Jump to NOW playhead & Queue (End)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.layout.timeline_focus.focus(window, cx);
                                this.scroll_timeline_to_end(cx);
                            })),
                    )
                    .child(
                        Button::new("timeline-scroll-right-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::ChevronRight))
                            .tooltip("Scroll Timeline right (→ / l • End for NOW)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.layout.timeline_focus.focus(window, cx);
                                this.scroll_timeline_by(320.0, cx);
                            })),
                    )
                    .when(self.comfy.busy, |row| {
                        row.child(
                            Button::new("timeline-skip-btn")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::SkipForward))
                                .tooltip(
                                    "Skip current ComfyUI render only (keeps waiting queue running)",
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.skip_current_comfy_render(cx);
                                })),
                        )
                    })
                    .when(self.comfy.busy || queue_cnt > 0 || self.comfy.queue_paused, |row| {
                        let paused = self.comfy.queue_paused;
                        let btn = Button::new("timeline-pause-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(if paused {
                                IconName::Play
                            } else {
                                IconName::Pause
                            }))
                            .tooltip(if paused {
                                "Resume ComfyUI queue"
                            } else {
                                "Pause ComfyUI queue after active render"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_comfy_queue_paused(cx);
                            }));
                        row.child(if paused { btn.primary() } else { btn })
                    })
                    .when(queue_cnt > 0, |row| {
                        row.child(
                            Button::new("timeline-clear-queue-btn")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::Trash))
                                .tooltip("Clear all waiting renders from queue (keeps active render)")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.clear_comfy_queue(cx);
                                })),
                        )
                    })
                    .child({
                        let btn = Button::new("timeline-expand-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(if is_max {
                                IconName::Minimize2
                            } else {
                                IconName::Maximize2
                            }))
                            .tooltip(if is_max {
                                format!(
                                    "Restore split layout ({})",
                                    if cfg!(target_os = "macos") {
                                        "⌘⌥F"
                                    } else {
                                        "Alt+F"
                                    }
                                )
                            } else {
                                format!(
                                    "Expand Timeline & Queue ({})",
                                    if cfg!(target_os = "macos") {
                                        "⌘⌥F"
                                    } else {
                                        "Alt+F"
                                    }
                                )
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_maximize_pane(MaximizedPane::Timeline, window, cx);
                            }));
                        if is_max { btn.primary() } else { btn }
                    })
                    .child(
                        Button::new("timeline-close-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip(if cfg!(target_os = "macos") {
                                "Fold Timeline & Queue (⌘⇧B)"
                            } else {
                                "Fold Timeline & Queue (Ctrl+Shift+B)"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_timeline(Some(window), cx);
                            })),
                    ),
            );

        let mut total_track_w = 0.0_f32;
        let mut item_count = 0usize;
        let mut row_items = div()
            .id("jinrai-timeline-items-row")
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .flex()
            .flex_row()
            .items_stretch()
            .gap_2();

        // 1. Past Milestones (left of NOW playhead)
        for (idx, item) in filtered_past.into_iter().enumerate() {
            let sel_key = format!("past-{idx}");
            let is_sel = self.layout.timeline_selected_key.as_deref() == Some(sel_key.as_str());
            let card_border = if is_sel { primary } else { border };
            let card_w = match &item {
                PastMilestoneKind::Render { .. } | PastMilestoneKind::PromptCard { .. } => 164.0,
                PastMilestoneKind::UserPrompt { .. }
                | PastMilestoneKind::AssistantReply { .. }
                | PastMilestoneKind::FileBackup { .. } => 156.0,
            };
            total_track_w += card_w;
            item_count += 1;

            let card = match item {
                PastMilestoneKind::Render {
                    turn_id,
                    image_path,
                    thumb_path,
                    workflow,
                    prompt_text,
                    timestamp,
                } => {
                    let tid_jump = turn_id.clone();
                    let img_jump = image_path.clone();
                    let img_dbl = image_path.clone();
                    let ctx_target = TimelineMenuTarget::PastTurn {
                        turn_id,
                        prompt_text: prompt_text.clone(),
                        image_path,
                        workflow: Some(workflow.clone()),
                        is_render: true,
                    };
                    let sel_k = sel_key.clone();
                    div()
                        .id(SharedString::from(format!("timeline-past-{idx}")))
                        .test_support()
                        .flex_shrink_0()
                        .w(px(164.))
                        .h_full()
                        .min_h_0()
                        .overflow_hidden()
                        .p_1p5()
                        .rounded_md()
                        .bg(secondary.opacity(0.55))
                        .border_1()
                        .border_color(card_border)
                        .hover(move |s| s.border_color(primary))
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                this.layout.timeline_selected_key = Some(sel_k.clone());
                                if ev.click_count >= 2
                                    && let Some(ref p) = img_dbl
                                {
                                    this.open_image_lightbox(p.clone(), window, cx);
                                } else {
                                    this.jump_to_timeline_render(
                                        &tid_jump,
                                        img_jump.clone(),
                                        cx,
                                    );
                                }
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                this.open_timeline_context_menu(
                                    ctx_target.clone(),
                                    ev.position,
                                    window,
                                    cx,
                                );
                                cx.stop_propagation();
                            }),
                        )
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
                                        .gap_1()
                                        .min_w_0()
                                        .child(
                                            Icon::new(IconName::Image)
                                                .xsmall()
                                                .text_color(primary),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(fg)
                                                .truncate()
                                                .child(workflow),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_base()
                                        .text_color(muted_fg)
                                        .child(timestamp),
                                ),
                        )
                        .when_some(thumb_path, |col, p| {
                            col.child(
                                div()
                                    .flex_1()
                                    .min_h(px(36.))
                                    .w_full()
                                    .rounded_sm()
                                    .overflow_hidden()
                                    .bg(bg)
                                    .border_1()
                                    .border_color(border.opacity(0.6))
                                    .child(
                                        img(p)
                                            .size_full()
                                            .object_fit(gpui_kit::gpui::ObjectFit::Cover),
                                    ),
                            )
                        })
                        .when(!prompt_text.trim().is_empty(), |col| {
                            col.child(
                                div()
                                    .flex_shrink_0()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .truncate()
                                    .child(compact_preview(&prompt_text, 44)),
                            )
                        })
                }
                PastMilestoneKind::PromptCard {
                    turn_id,
                    prompt_text,
                    model,
                    timestamp,
                } => {
                    let tid_jump = turn_id.clone();
                    let ctx_target = TimelineMenuTarget::PastTurn {
                        turn_id,
                        prompt_text: prompt_text.clone(),
                        image_path: None,
                        workflow: None,
                        is_render: false,
                    };
                    let sel_k = sel_key.clone();
                    div()
                        .id(SharedString::from(format!("timeline-past-{idx}")))
                        .test_support()
                        .flex_shrink_0()
                        .w(px(164.))
                        .h_full()
                        .min_h_0()
                        .overflow_hidden()
                        .p_1p5()
                        .rounded_md()
                        .bg(secondary.opacity(0.45))
                        .border_1()
                        .border_color(card_border)
                        .border_l_2()
                        .hover(move |s| s.border_color(primary))
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.layout.timeline_selected_key = Some(sel_k.clone());
                                this.scroll_results_to_turn(&tid_jump, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                this.open_timeline_context_menu(
                                    ctx_target.clone(),
                                    ev.position,
                                    window,
                                    cx,
                                );
                                cx.stop_propagation();
                            }),
                        )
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
                                        .gap_1()
                                        .min_w_0()
                                        .child(
                                            Icon::new(IconName::MessageSquareText)
                                                .xsmall()
                                                .text_color(primary),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(primary)
                                                .truncate()
                                                .child("Prompt Card"),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_base()
                                        .text_color(muted_fg)
                                        .child(timestamp),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .text_base()
                                .text_color(fg.opacity(0.9))
                                .child(compact_preview(&prompt_text, 64)),
                        )
                        .when(!model.is_empty(), |col| {
                            col.child(
                                div()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .truncate()
                                    .child(model),
                            )
                        })
                }
                PastMilestoneKind::UserPrompt {
                    turn_id,
                    text,
                    timestamp,
                } => {
                    let tid_jump = turn_id.clone();
                    let ctx_target = TimelineMenuTarget::PastTurn {
                        turn_id,
                        prompt_text: text.clone(),
                        image_path: None,
                        workflow: None,
                        is_render: false,
                    };
                    let sel_k = sel_key.clone();
                    div()
                        .id(SharedString::from(format!("timeline-past-{idx}")))
                        .test_support()
                        .flex_shrink_0()
                        .w(px(156.))
                        .h_full()
                        .min_h_0()
                        .overflow_hidden()
                        .p_1p5()
                        .rounded_md()
                        .bg(secondary.opacity(0.35))
                        .border_1()
                        .border_color(card_border)
                        .hover(move |s| s.border_color(primary))
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.layout.timeline_selected_key = Some(sel_k.clone());
                                this.scroll_results_to_turn(&tid_jump, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                this.open_timeline_context_menu(
                                    ctx_target.clone(),
                                    ev.position,
                                    window,
                                    cx,
                                );
                                cx.stop_propagation();
                            }),
                        )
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
                                        .gap_1()
                                        .child(
                                            Icon::new(IconName::Send)
                                                .xsmall()
                                                .text_color(muted_fg),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(fg)
                                                .child("Prompt"),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .text_color(muted_fg)
                                        .child(timestamp),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .text_base()
                                .text_color(fg.opacity(0.88))
                                .child(compact_preview(&text, 68)),
                        )
                }
                PastMilestoneKind::AssistantReply {
                    turn_id,
                    text,
                    model,
                    timestamp,
                } => {
                    let tid_jump = turn_id.clone();
                    let ctx_target = TimelineMenuTarget::PastTurn {
                        turn_id,
                        prompt_text: text.clone(),
                        image_path: None,
                        workflow: None,
                        is_render: false,
                    };
                    let sel_k = sel_key.clone();
                    div()
                        .id(SharedString::from(format!("timeline-past-{idx}")))
                        .test_support()
                        .flex_shrink_0()
                        .w(px(156.))
                        .h_full()
                        .min_h_0()
                        .overflow_hidden()
                        .p_1p5()
                        .rounded_md()
                        .bg(secondary.opacity(0.28))
                        .border_1()
                        .border_color(card_border)
                        .hover(move |s| s.border_color(primary))
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.layout.timeline_selected_key = Some(sel_k.clone());
                                this.scroll_results_to_turn(&tid_jump, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                this.open_timeline_context_menu(
                                    ctx_target.clone(),
                                    ev.position,
                                    window,
                                    cx,
                                );
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_1()
                                .child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(muted_fg)
                                        .truncate()
                                        .child(if model.is_empty() {
                                            "Reply".to_string()
                                        } else {
                                            model
                                        }),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_base()
                                        .text_color(muted_fg)
                                        .child(timestamp),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .text_base()
                                .text_color(muted_fg)
                                .child(compact_preview(&text, 64)),
                        )
                }
                PastMilestoneKind::FileBackup {
                    rel_path,
                    backup_idx,
                    label,
                    timestamp,
                } => {
                    let rel_open = rel_path.clone();
                    let ctx_target = TimelineMenuTarget::FileBackup {
                        rel_path: rel_path.clone(),
                        backup_idx,
                    };
                    let sel_k = sel_key.clone();
                    div()
                        .id(SharedString::from(format!("timeline-past-{idx}")))
                        .test_support()
                        .flex_shrink_0()
                        .w(px(156.))
                        .h_full()
                        .min_h_0()
                        .overflow_hidden()
                        .p_1p5()
                        .rounded_md()
                        .bg(secondary.opacity(0.40))
                        .border_1()
                        .border_color(card_border)
                        .hover(move |s| s.border_color(primary))
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.layout.timeline_selected_key = Some(sel_k.clone());
                                this.open_timeline_backup_diff(&rel_open, backup_idx, window, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                this.open_timeline_context_menu(
                                    ctx_target.clone(),
                                    ev.position,
                                    window,
                                    cx,
                                );
                                cx.stop_propagation();
                            }),
                        )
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
                                        .gap_1()
                                        .min_w_0()
                                        .child(
                                            Icon::new(IconName::FileText)
                                                .xsmall()
                                                .text_color(warning),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(fg)
                                                .truncate()
                                                .child(rel_path),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_base()
                                        .text_color(muted_fg)
                                        .child(timestamp),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .text_base()
                                .text_color(muted_fg)
                                .child(compact_preview(&label, 52)),
                        )
                }
            };
            row_items = row_items.child(card);
        }

        // 2. NOW Playhead divider (active render card when ComfyUI is busy, calm NOW marker when idle)
        let playhead = if let Some(ref prog) = self.comfy.progress {
            let pct_w = prog
                .fraction()
                .map(|f| (136.0 * f).clamp(6.0, 136.0))
                .unwrap_or(42.0);
            div()
                .id("jinrai-timeline-playhead")
                .test_support()
                .flex_shrink_0()
                .w(px(176.))
                .h_full()
                .min_h_0()
                .overflow_hidden()
                .p_1p5()
                .rounded_md()
                .bg(primary.opacity(0.14))
                .border_2()
                .border_color(primary)
                .flex()
                .flex_col()
                .justify_between()
                .gap_1()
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
                                .gap_1()
                                .min_w_0()
                                .child(
                                    Icon::new(IconName::Paintbrush)
                                        .xsmall()
                                        .text_color(primary),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .font_bold()
                                        .text_color(primary)
                                        .truncate()
                                        .child("NOW"),
                                ),
                        )
                        .child(
                            Button::new("timeline-playhead-skip")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::SkipForward))
                                .tooltip("Skip active render only (advance queue)")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.skip_current_comfy_render(cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .text_base()
                        .font_semibold()
                        .text_color(fg)
                        .truncate()
                        .child(prog.workflow.clone()),
                )
                .child(
                    div()
                        .w(px(136.))
                        .h(px(5.))
                        .rounded_full()
                        .bg(border.opacity(0.65))
                        .overflow_hidden()
                        .child(div().h_full().w(px(pct_w)).rounded_full().bg(primary)),
                )
                .child(
                    div()
                        .text_base()
                        .text_color(muted_fg)
                        .truncate()
                        .child(prog.stage.clone()),
                )
        } else {
            div()
                .id("jinrai-timeline-playhead")
                .test_support()
                .flex_shrink_0()
                .h_full()
                .min_h_0()
                .px_1p5()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_1()
                .child(div().w(px(2.)).flex_1().bg(primary.opacity(0.55)))
                .child(
                    div()
                        .px_1p5()
                        .py(px(1.))
                        .rounded_sm()
                        .bg(primary.opacity(0.16))
                        .border_1()
                        .border_color(primary.opacity(0.5))
                        .text_base()
                        .font_semibold()
                        .text_color(primary)
                        .child(if self.comfy.queue_paused { "PAUSED" } else { "NOW" }),
                )
                .child(div().w(px(2.)).flex_1().bg(primary.opacity(0.55)))
        };
        total_track_w += if self.comfy.progress.is_some() { 176.0 } else { 68.0 };
        item_count += 1;
        row_items = row_items.child(playhead);

        // 3. Up Next Queue (right of NOW playhead)
        if self.comfy.queue.is_empty() && filter == TimelineFilter::Queue {
            total_track_w += 360.0;
            item_count += 1;
            row_items = row_items.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .px_3()
                    .text_base()
                    .text_color(muted_fg)
                    .child(sc_hint("Queue is empty — trigger Alt+Enter, Re-render, Matrix, or Spark while rendering to queue jobs.")),
            );
        } else {
            let fallback_wf = self
                .comfy
                .active_workflow
                .as_deref()
                .unwrap_or("ComfyUI");
            for (q_idx, entry) in self.comfy.queue.iter().enumerate() {
                let job_id = entry.id;
                let wf_lbl = entry.workflow_label(fallback_wf);
                let kind_lbl = entry.kind_badge();
                let preview = entry.prompt_preview(56);
                let is_first = q_idx == 0;
                total_track_w += 184.0;
                item_count += 1;
                row_items = row_items.child(
                    div()
                        .id(SharedString::from(format!("timeline-queue-{job_id}")))
                        .test_support()
                        .flex_shrink_0()
                        .w(px(184.))
                        .h_full()
                        .min_h_0()
                        .overflow_hidden()
                        .p_1p5()
                        .rounded_md()
                        .bg(if self.comfy.queue_paused {
                            warning.opacity(0.10)
                        } else {
                            primary.opacity(0.08)
                        })
                        .border_1()
                        .border_color(if self.comfy.queue_paused {
                            warning.opacity(0.6)
                        } else {
                            primary.opacity(0.55)
                        })
                        .flex()
                        .flex_col()
                        .justify_between()
                        .gap_1()
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                this.open_timeline_context_menu(
                                    TimelineMenuTarget::QueuedJob { job_id },
                                    ev.position,
                                    window,
                                    cx,
                                );
                                cx.stop_propagation();
                            }),
                        )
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
                                        .gap_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .px_1()
                                                .rounded_sm()
                                                .bg(primary.opacity(0.20))
                                                .text_base()
                                                .font_bold()
                                                .text_color(primary)
                                                .child(format!("#{}", q_idx + 1)),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(fg)
                                                .truncate()
                                                .child(kind_lbl),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .gap_0p5()
                                        .when(!is_first, |row| {
                                            row.child(
                                                Button::new(SharedString::from(format!(
                                                    "timeline-q-bump-{job_id}"
                                                )))
                                                .outline()
                                                .xsmall()
                                                .icon(Icon::new(IconName::ArrowUpToLine))
                                                .tooltip("Move to #1 Up Next")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.bump_queued_comfy_job_next(job_id, cx);
                                                })),
                                            )
                                        })
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "timeline-q-drop-{job_id}"
                                            )))
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::X))
                                            .tooltip("Drop this render from queue")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.drop_queued_comfy_job(job_id, cx);
                                            })),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .text_base()
                                .text_color(fg.opacity(0.9))
                                .child(preview),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_1()
                                .child(
                                    div()
                                        .text_base()
                                        .text_color(muted_fg)
                                        .truncate()
                                        .child(wf_lbl),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_base()
                                        .text_color(muted_fg)
                                        .child(entry.created_at.clone()),
                                ),
                        ),
                );
            }
        }

        let resize_bar = div()
            .id("timeline-resize-bar")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .h(px(6.))
            .bg(bg)
            .border_t_1()
            .border_color(border)
            .cursor_row_resize()
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    if ev.click_count >= 2 {
                        this.layout.timeline_height = 176.0;
                        this.layout.active_resize = None;
                        cx.notify();
                        return;
                    }
                    this.layout.active_resize = Some((
                        ResizeKind::Timeline,
                        ev.position,
                        this.layout.timeline_height,
                    ));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px(36.))
                    .h(px(2.))
                    .rounded_full()
                    .bg(muted_fg.opacity(0.35)),
            );

        let total_content_w =
            total_track_w + (item_count.saturating_sub(1) as f32) * 8.0 + 24.0;
        let row_items = row_items.w(px(total_content_w)).min_w(px(total_content_w));

        let scroll_to_end_flag = self.layout.timeline_scroll_to_end.clone();
        let scroll_handle_prepaint = self.layout.timeline_scroll.clone();
        let track_viewport = div()
            .id("jinrai-timeline-track-wrap")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                div()
                    .id("jinrai-timeline-track")
                    .test_support()
                    .size_full()
                    .min_h_0()
                    .px_2p5()
                    .pt_1p5()
                    .pb_3p5()
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .overflow_x_scroll()
                    .overflow_y_hidden()
                    .track_scroll(&self.layout.timeline_scroll)
                    .on_prepaint(move |_bounds, window, _cx| {
                        if scroll_to_end_flag.get() {
                            let max_x: f32 = scroll_handle_prepaint.max_offset().x.into();
                            if max_x > 1.0 {
                                let cur = scroll_handle_prepaint.offset();
                                scroll_handle_prepaint
                                    .set_offset(point(px(-max_x), cur.y));
                                scroll_to_end_flag.set(false);
                                window.refresh();
                            } else {
                                scroll_to_end_flag.set(false);
                            }
                        }
                    })
                    .on_scroll(cx.listener(|this, ev: &ScrollEvent, window, cx| {
                        let delta = ev.delta.pixel_delta(window.line_height());
                        let dy: f32 = delta.y.into();
                        let dx: f32 = delta.x.into();
                        let step = if dx.abs() >= dy.abs() {
                            dx
                        } else {
                            dy * 1.8
                        };
                        if step.abs() > 0.01 {
                            let cur = this.layout.timeline_scroll.offset();
                            let max = this.layout.timeline_scroll.max_offset();
                            let cur_x: f32 = cur.x.into();
                            let max_x: f32 = max.x.into();
                            let next_x = (cur_x + step).clamp(-max_x.max(0.0), 0.0);
                            this.layout
                                .timeline_scroll
                                .set_offset(point(px(next_x), cur.y));
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }))
                    .child(row_items),
            )
            .child(
                Scrollbar::horizontal(&self.layout.timeline_scroll)
                    .mode(gpui_kit::component::scroll::ScrollbarMode::Always),
            );

        let container = div()
            .id("jinrai-timeline-strip")
            .test_support()
            .track_focus(&self.layout.timeline_focus)
            .capture_any_mouse_down(cx.listener(|this, _, _, _| {
                this.layout.active_pane = ActivePane::Timeline;
            }))
            .w_full()
            .flex()
            .flex_col()
            .bg(bg)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.layout.timeline_focus.focus(window, cx);
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                if ks.modifiers.control || ks.modifiers.alt || ks.modifiers.platform {
                    return;
                }
                match ks.key.as_str() {
                    "left" | "h" => {
                        this.scroll_timeline_by(-260.0, cx);
                        cx.stop_propagation();
                    }
                    "right" | "l" => {
                        this.scroll_timeline_by(260.0, cx);
                        cx.stop_propagation();
                    }
                    "home" => {
                        this.scroll_timeline_to_start(cx);
                        cx.stop_propagation();
                    }
                    "end" => {
                        this.scroll_timeline_to_end(cx);
                        cx.stop_propagation();
                    }
                    "escape" => {
                        this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                        cx.notify();
                        cx.stop_propagation();
                    }
                    _ => {}
                }
            }))
            .when(!is_max, |el| el.flex_shrink_0().h(px(self.layout.timeline_height)))
            .when(is_max, |el| el.flex_1().min_h_0())
            .when(!is_max, |el| el.child(resize_bar))
            .child(header)
            .child(track_viewport);

        container
    }
}
