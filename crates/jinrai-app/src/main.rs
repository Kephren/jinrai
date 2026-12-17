use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use gpui_kit::{
    App, AppContext, Context, Entity, KeyBinding, Render, SharedString, TestSupportExt as _,
    Window, WindowBounds, WindowOptions,
    base::{Disableable as _, StyledExt as _},
    component::{
        ActiveTheme as _, Sizable as _, Theme, ThemeMode,
        button::{Button, ButtonVariants as _},
        input::{Textarea, TextareaState},
        resizable::{h_resizable, resizable_panel},
        text::TextView,
    },
    div,
    prelude::*,
    px, size,
};
use jinrai_core::{
    ChatMessage, JinraiStore, OllamaClient, OllamaModelInfo, SessionRecord, StreamDelta, TurnRecord,
    ollama::DEFAULT_OLLAMA_URL,
};
use tokio::sync::mpsc;

gpui_kit::actions!(
    jinrai,
    [
        SendPrompt,
        StopGeneration,
        ToggleSidebar,
        ToggleDocColumn,
        NewSession,
        RefreshModels,
        Quit,
    ]
);

const DEFAULT_WELCOME_DOC: &str = r#"# ⚡ jinr.ai — Workspace Preview

> **迅雷 (*Jinrai*)** — *It really zaps the Ollama's @$$!*

This side-by-side **Document Column** (`Alt+D`) spans full height next to your chat stream and renders live Markdown through the same GPU-accelerated `TextView` engine.

## Ready in Phase 0
- **SQLite + FTS5** session store (zero JSON lock races, sub-ms global search)
- **Live Ollama NDJSON streaming** (`http://localhost:11434`) with thinking + content support
- **Canonical path-jailed Workspace** engine (`jinrai-core::workspace`) with unified diffs & rolling backups
- **Non-destructive `~/.ollama_gui.json` importer**

```rust
// Zero-UI core crate stays 100% unit-testable with `cargo test`
let store = JinraiStore::open_default()?;
let hits = store.search_global("thunderclap", 20)?;
```
"#;

pub struct JinraiApp {
    rt: Arc<tokio::runtime::Runtime>,
    store: JinraiStore,
    sessions: Vec<SessionRecord>,
    active_session_id: String,
    turns: Vec<TurnRecord>,
    models: Vec<OllamaModelInfo>,
    selected_model: String,
    api_base: String,

    sidebar_open: bool,
    doc_col_open: bool,
    dark_mode: bool,
    busy: bool,
    status_text: SharedString,

    streaming_thinking: String,
    streaming_content: String,
    cancel_flag: Option<Arc<AtomicBool>>,

    prompt_input: Entity<TextareaState>,
    doc_title: SharedString,
    doc_content: SharedString,
}

impl JinraiApp {
    fn new(
        rt: Arc<tokio::runtime::Runtime>,
        store: JinraiStore,
        auto_fetch_models: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let default_sess = store
            .ensure_default_session()
            .expect("failed to initialize default Jinrai session");
        let sessions = store.list_sessions().unwrap_or_else(|_| vec![default_sess.clone()]);
        let active_session_id = sessions
            .first()
            .map(|s| s.id.clone())
            .unwrap_or(default_sess.id);
        let active = sessions
            .iter()
            .find(|s| s.id == active_session_id)
            .cloned()
            .unwrap();
        let turns = store.list_turns(&active_session_id).unwrap_or_default();

        let prompt_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Type a prompt… (Ctrl+Enter to send to Ollama)")
                .soft_wrap(true)
        });

        let mut app = Self {
            rt,
            store,
            sessions,
            active_session_id,
            turns,
            models: Vec::new(),
            selected_model: active.model.clone(),
            api_base: if active.api_base.is_empty() {
                DEFAULT_OLLAMA_URL.to_string()
            } else {
                active.api_base.clone()
            },
            sidebar_open: true,
            doc_col_open: active.workspace_pane_open,
            dark_mode: true,
            busy: false,
            status_text: SharedString::from("Ready — local & private"),
            streaming_thinking: String::new(),
            streaming_content: String::new(),
            cancel_flag: None,
            prompt_input,
            doc_title: SharedString::from("welcome.md"),
            doc_content: SharedString::from(DEFAULT_WELCOME_DOC),
        };

        if auto_fetch_models {
            app.refresh_models(cx);
        }
        app
    }

    fn refresh_models(&mut self, cx: &mut Context<Self>) {
        let api_base = self.api_base.clone();
        let rt = self.rt.clone();
        self.status_text = SharedString::from(format!("Connecting to {api_base}…"));
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = rt
                .spawn(async move {
                    let client = OllamaClient::new(api_base)?;
                    client.list_models().await
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(Ok(models)) => {
                        let count = models.len();
                        if app.selected_model.is_empty()
                            && let Some(first) = models.first()
                        {
                            app.selected_model = first.name.clone();
                            let _ = app
                                .store
                                .update_session_model(&app.active_session_id, &app.selected_model);
                        }
                        app.models = models;
                        app.status_text = SharedString::from(format!(
                            "Ollama ready • {count} {}",
                            if count == 1 { "model" } else { "models" }
                        ));
                    }
                    Ok(Err(err)) => {
                        app.status_text = SharedString::from(format!("Ollama offline: {err}"));
                    }
                    Err(join_err) => {
                        app.status_text = SharedString::from(format!("Task error: {join_err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn cycle_model(&mut self, cx: &mut Context<Self>) {
        if self.models.is_empty() {
            self.refresh_models(cx);
            return;
        }
        let cur_idx = self
            .models
            .iter()
            .position(|m| m.name == self.selected_model)
            .unwrap_or(0);
        let next_idx = (cur_idx + 1) % self.models.len();
        self.selected_model = self.models[next_idx].name.clone();
        let _ = self
            .store
            .update_session_model(&self.active_session_id, &self.selected_model);
        self.status_text = SharedString::from(format!("Model: {}", self.selected_model));
        cx.notify();
    }

    fn select_session(&mut self, session_id: String, cx: &mut Context<Self>) {
        if self.busy || session_id == self.active_session_id {
            return;
        }
        if let Some(sess) = self.sessions.iter().find(|s| s.id == session_id).cloned() {
            self.active_session_id = sess.id.clone();
            self.turns = self.store.list_turns(&sess.id).unwrap_or_default();
            if !sess.model.is_empty() {
                self.selected_model = sess.model;
            }
            self.streaming_thinking.clear();
            self.streaming_content.clear();
            self.status_text = SharedString::from(format!("Session: {}", sess.name));
            cx.notify();
        }
    }

    fn create_new_session(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let mut idx = self.sessions.len() + 1;
        let name = loop {
            let cand = format!("Session {idx}");
            if !self.sessions.iter().any(|s| s.name.eq_ignore_ascii_case(&cand)) {
                break cand;
            }
            idx += 1;
        };
        if let Ok(rec) = self
            .store
            .create_session(&name, &self.api_base, &self.selected_model)
        {
            self.sessions = self.store.list_sessions().unwrap_or_default();
            self.active_session_id = rec.id;
            self.turns.clear();
            self.status_text = SharedString::from(format!("Created '{name}'"));
            cx.notify();
        }
    }

    fn import_legacy_sessions(&mut self, cx: &mut Context<Self>) {
        let Some(home) = std::env::var_os("HOME") else {
            self.status_text = SharedString::from("HOME not set");
            cx.notify();
            return;
        };
        let legacy = PathBuf::from(home).join(".ollama_gui.json");
        if !legacy.is_file() {
            self.status_text = SharedString::from("No ~/.ollama_gui.json found");
            cx.notify();
            return;
        }
        match self.store.import_ollama_gui_json(&legacy) {
            Ok(n) => {
                self.sessions = self.store.list_sessions().unwrap_or_default();
                self.status_text = SharedString::from(format!(
                    "Imported {n} new {} from ~/.ollama_gui.json",
                    if n == 1 { "session" } else { "sessions" }
                ));
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Import failed: {err}"));
            }
        }
        cx.notify();
    }

    fn stop_generation(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = &self.cancel_flag {
            flag.store(true, Ordering::Relaxed);
            self.status_text = SharedString::from("Stopping generation…");
            cx.notify();
        }
    }

    fn send_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let prompt = self.prompt_input.read(cx).value().trim().to_string();
        if prompt.is_empty() {
            return;
        }
        let model = self.selected_model.clone();
        if model.is_empty() {
            self.status_text =
                SharedString::from("No Ollama model selected — start Ollama and click Refresh");
            cx.notify();
            return;
        }

        // Clear prompt box cleanly on send
        self.prompt_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });

        let session_id = self.active_session_id.clone();
        if let Ok(turn) = self.store.append_turn(&session_id, "user", &prompt, "", "") {
            self.turns.push(turn);
        }

        let messages: Vec<ChatMessage> = self
            .turns
            .iter()
            .map(|t| ChatMessage {
                role: t.role.clone(),
                content: t.content.clone(),
            })
            .collect();

        self.busy = true;
        self.streaming_thinking.clear();
        self.streaming_content.clear();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(cancel.clone());
        self.status_text = SharedString::from(format!("Streaming from {model}…"));
        cx.notify();

        let (tx, mut rx) = mpsc::unbounded_channel::<StreamDelta>();
        let api_base = self.api_base.clone();
        let model_for_net = model.clone();
        let rt = self.rt.clone();

        rt.spawn(async move {
            match OllamaClient::new(api_base) {
                Ok(client) => {
                    let _ = client
                        .chat_stream(&model_for_net, &messages, Some(true), cancel, tx)
                        .await;
                }
                Err(err) => {
                    let _ = tx.send(StreamDelta::Error(err.to_string()));
                }
            }
        });

        cx.spawn(async move |this, cx| {
            while let Some(delta) = rx.recv().await {
                let is_terminal = matches!(
                    delta,
                    StreamDelta::Done { .. } | StreamDelta::Cancelled | StreamDelta::Error(_)
                );
                let update_res = this.update(cx, |app, cx| {
                    match delta {
                        StreamDelta::Thinking(t) => app.streaming_thinking.push_str(&t),
                        StreamDelta::Content(c) => app.streaming_content.push_str(&c),
                        StreamDelta::Done { eval_count, .. } => {
                            let content = std::mem::take(&mut app.streaming_content);
                            let thinking = std::mem::take(&mut app.streaming_thinking);
                            if (!content.is_empty() || !thinking.is_empty())
                                && let Ok(turn) = app.store.append_turn(
                                    &session_id,
                                    "assistant",
                                    &content,
                                    &thinking,
                                    &model,
                                )
                            {
                                app.turns.push(turn);
                            }
                            app.busy = false;
                            app.cancel_flag = None;
                            app.status_text = match eval_count {
                                Some(n) => SharedString::from(format!("Done ({model} • {n} tok)")),
                                None => SharedString::from(format!("Done ({model})")),
                            };
                        }
                        StreamDelta::Cancelled => {
                            let content = std::mem::take(&mut app.streaming_content);
                            let thinking = std::mem::take(&mut app.streaming_thinking);
                            if !content.is_empty()
                                && let Ok(turn) = app.store.append_turn(
                                    &session_id,
                                    "assistant",
                                    &format!("{content}\n\n*(stopped)*"),
                                    &thinking,
                                    &model,
                                )
                            {
                                app.turns.push(turn);
                            }
                            app.busy = false;
                            app.cancel_flag = None;
                            app.status_text = SharedString::from("Generation stopped");
                        }
                        StreamDelta::Error(err) => {
                            app.streaming_thinking.clear();
                            app.streaming_content.clear();
                            app.busy = false;
                            app.cancel_flag = None;
                            app.status_text = SharedString::from(format!("Error: {err}"));
                        }
                    }
                    cx.notify();
                });
                if is_terminal || update_res.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn build_transcript_markdown(&self) -> String {
        if self.turns.is_empty() && self.streaming_content.is_empty() && self.streaming_thinking.is_empty()
        {
            return format!(
                "# ⚡ jinr.ai\n\n*迅雷 (Jinrai) — Local-first native Rust + GPUI workstation. It really zaps the Ollama's @$$!*\n\n- **Ollama endpoint:** `{}`\n- **Active model:** `{}`\n- Press **`Ctrl+Enter`** to send a prompt, **`Alt+D`** to toggle the side-by-side Document Column, or **`Ctrl+Shift+S`** to toggle the Sessions sidebar.\n",
                self.api_base,
                if self.selected_model.is_empty() {
                    "(none detected)"
                } else {
                    &self.selected_model
                }
            );
        }

        let mut md = String::new();
        for t in &self.turns {
            if t.role == "user" {
                md.push_str("### You\n\n");
                md.push_str(&t.content);
                md.push_str("\n\n---\n\n");
            } else {
                let hdr = if t.model.is_empty() {
                    "### Assistant".to_string()
                } else {
                    format!("### Assistant `{}`", t.model)
                };
                md.push_str(&hdr);
                md.push_str("\n\n");
                if !t.thinking.trim().is_empty() {
                    md.push_str("> **Thinking:** ");
                    md.push_str(&t.thinking.trim().replace('\n', "\n> "));
                    md.push_str("\n\n");
                }
                md.push_str(&t.content);
                md.push_str("\n\n---\n\n");
            }
        }

        if self.busy && (!self.streaming_thinking.is_empty() || !self.streaming_content.is_empty()) {
            md.push_str(&format!("### Assistant `{}` *(streaming…)*\n\n", self.selected_model));
            if !self.streaming_thinking.trim().is_empty() {
                md.push_str("> **Thinking:** ");
                md.push_str(&self.streaming_thinking.trim().replace('\n', "\n> "));
                md.push_str("\n\n");
            }
            md.push_str(&self.streaming_content);
            md.push('\n');
        }
        md
    }

    fn doc_stats_label(&self) -> String {
        let text = self.doc_content.as_ref();
        let lines = text.lines().count();
        let words = text.split_whitespace().count();
        let est_tok = text.len() / 4;
        format!("Markdown • {lines} lines • {words} words • ~{est_tok} tok")
    }

    fn render_top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let model_label = if self.selected_model.is_empty() {
            "Model: (refresh)".to_string()
        } else {
            format!("Model: {}", self.selected_model)
        };
        let theme_label = if self.dark_mode { "Light" } else { "Dark" };
        let doc_label = if self.doc_col_open {
            "Doc: ON"
        } else {
            "Doc: OFF"
        };

        div()
            .w_full()
            .h(px(44.))
            .px_3()
            .flex()
            .items_center()
            .justify_between()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("toggle-sidebar")
                            .ghost()
                            .small()
                            .label(if self.sidebar_open { "◧" } else { "◨" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sidebar_open = !this.sidebar_open;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .text_sm()
                            .font_semibold()
                            .child(div().text_color(theme.primary).mr_1().child("⚡"))
                            .child(div().text_color(theme.foreground).child("jinr"))
                            .child(div().text_color(theme.primary).child(".ai")),
                    )
                    .child(
                        Button::new("model-cycle")
                            .outline()
                            .small()
                            .label(model_label)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cycle_model(cx);
                            })),
                    )
                    .child(
                        Button::new("refresh-models")
                            .ghost()
                            .small()
                            .label("↻")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_models(cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("import-legacy")
                            .ghost()
                            .small()
                            .label("Import Legacy")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.import_legacy_sessions(cx);
                            })),
                    )
                    .child(
                        Button::new("toggle-doc")
                            .outline()
                            .small()
                            .label(doc_label)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.doc_col_open = !this.doc_col_open;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("toggle-theme")
                            .ghost()
                            .small()
                            .label(theme_label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.dark_mode = !this.dark_mode;
                                let mode = if this.dark_mode {
                                    ThemeMode::Dark
                                } else {
                                    ThemeMode::Light
                                };
                                Theme::change(mode, Some(window), cx);
                                cx.notify();
                            })),
                    ),
            )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let active_id = self.active_session_id.clone();

        let mut list = div().flex().flex_col().gap_1().p_2().flex_1();
        for sess in &self.sessions {
            let sid = sess.id.clone();
            let is_active = sid == active_id;
            let btn = Button::new(SharedString::from(format!("sess-{sid}")))
                .small()
                .label(sess.name.clone())
                .w_full()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_session(sid.clone(), cx);
                }));
            let btn = if is_active { btn.primary() } else { btn.ghost() };
            list = list.child(btn);
        }

        div()
            .w(px(210.))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.border)
            .child(
                div()
                    .h(px(38.))
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(theme.muted_foreground)
                            .child("SESSIONS"),
                    )
                    .child(
                        Button::new("new-session")
                            .ghost()
                            .xsmall()
                            .label("+ New")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.create_new_session(cx);
                            })),
                    ),
            )
            .child(list)
    }

    fn render_chat_column(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let transcript_md = self.build_transcript_markdown();
        let busy = self.busy;

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .p_4()
                    .child(
                        TextView::markdown("jinrai-results", transcript_md)
                            .selectable(true)
                            .scrollable(true)
                            .stream_fade(busy)
                            .size_full(),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(148.))
                    .p_3()
                    .gap_2()
                    .flex()
                    .flex_col()
                    .bg(theme.secondary)
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        div().flex_1().min_h_0().child(
                            Textarea::new(&self.prompt_input)
                                .accessibility_id("jinrai-prompt")
                                .aria_label("Prompt input")
                                .h_full(),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .id("jinrai-status")
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .test_support()
                                    .aria_label(self.status_text.clone())
                                    .child(self.status_text.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .when(busy, |el| {
                                        el.child(
                                            Button::new("stop-btn")
                                                .danger()
                                                .small()
                                                .label("Stop")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.stop_generation(cx);
                                                })),
                                        )
                                    })
                                    .child(
                                        Button::new("send-btn")
                                            .primary()
                                            .small()
                                            .disabled(busy)
                                            .label("Send")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.send_prompt(window, cx);
                                            })),
                                    ),
                            ),
                    ),
            )
    }

    fn render_doc_column(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let stats = self.doc_stats_label();

        div()
            .id("jinrai-doc-column")
            .test_support()
            .aria_label(self.doc_title.clone())
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .border_l_1()
            .border_color(theme.border)
            .child(
                div()
                    .h(px(36.))
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(theme.secondary)
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child(self.doc_title.clone()),
                    )
                    .child(
                        Button::new("close-doc")
                            .ghost()
                            .xsmall()
                            .label("×")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.doc_col_open = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div().flex_1().min_h_0().p_4().child(
                    TextView::markdown("jinrai-doc-view", self.doc_content.clone())
                        .selectable(true)
                        .scrollable(true)
                        .size_full(),
                ),
            )
            .child(
                div()
                    .h(px(28.))
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(theme.secondary)
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(stats),
                    ),
            )
    }
}

impl Render for JinraiApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = if self.doc_col_open {
            h_resizable("jinrai-body-split")
                .child(resizable_panel().child(self.render_chat_column(cx)))
                .child(
                    resizable_panel()
                        .size(px(460.))
                        .size_range(px(260.)..px(960.))
                        .child(self.render_doc_column(cx)),
                )
                .into_any_element()
        } else {
            self.render_chat_column(cx).into_any_element()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .key_context("Jinrai")
            .on_action(cx.listener(|this, _: &SendPrompt, window, cx| {
                this.send_prompt(window, cx);
            }))
            .on_action(cx.listener(|this, _: &StopGeneration, _, cx| {
                this.stop_generation(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                this.sidebar_open = !this.sidebar_open;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleDocColumn, _, cx| {
                this.doc_col_open = !this.doc_col_open;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NewSession, _, cx| {
                this.create_new_session(cx);
            }))
            .on_action(cx.listener(|this, _: &RefreshModels, _, cx| {
                this.refresh_models(cx);
            }))
            .on_action(|_: &Quit, _, cx: &mut App| {
                cx.quit();
            })
            .child(self.render_top_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .when(self.sidebar_open, |el| el.child(self.render_sidebar(cx)))
                    .child(div().flex_1().min_w_0().h_full().child(body)),
            )
    }
}

fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-enter", SendPrompt, None),
        KeyBinding::new("ctrl-.", StopGeneration, None),
        KeyBinding::new("ctrl-shift-s", ToggleSidebar, None),
        KeyBinding::new("alt-d", ToggleDocColumn, None),
        KeyBinding::new("ctrl-shift-n", NewSession, None),
        KeyBinding::new("f5", RefreshModels, None),
        KeyBinding::new("ctrl-q", Quit, None),
    ]);
}

fn main() {
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to start Tokio runtime"),
    );

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            bind_keys(cx);

            let bounds = WindowBounds::centered(None, size(px(1240.), px(800.)), cx);
            let options = WindowOptions {
                window_bounds: Some(bounds),
                ..WindowOptions::default()
            };

            let rt_win = rt.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                let store = JinraiStore::open_default().expect("failed to open Jinrai SQLite DB");
                cx.new(|cx| JinraiApp::new(rt_win, store, true, window, cx))
            })
            .detach_and_log_err(cx);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{TestAppContext, base::Root, test::TestWindowExt as _};

    #[gpui_kit::test]
    fn phase0_shell_renders_and_toggles_doc_column(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            bind_keys(cx);
        });

        let tmp = std::env::temp_dir().join(format!(
            "jinrai_ui_test_{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);

        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap(),
        );
        let store = JinraiStore::open(&tmp).unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1200.), px(760.)), |window, cx| {
            let view = cx.new(|cx| JinraiApp::new(rt, store, false, window, cx));
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find("jinrai-status").visible());
            assert_eq!(window.find("jinrai-status").label(), Some("Ready — local & private"));

            // Type into the Prompt textarea
            window.click("input-state", cx);
            window.input("Hello Jinrai", cx);
            assert_eq!(app_entity.read(cx).prompt_input.read(cx).value(), "Hello Jinrai");

            // Open Document column via toggle button
            window.click("toggle-doc", cx);
            assert!(window.find("jinrai-doc-column").visible());

            // Create a new session via button
            window.click("new-session", cx);
            assert_eq!(app_entity.read(cx).sessions.len(), 2);
        })
        .unwrap();

        let _ = std::fs::remove_file(&tmp);
    }
}
