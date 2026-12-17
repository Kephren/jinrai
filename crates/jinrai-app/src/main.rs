use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use gpui_kit::{
    App, AppContext, Context, Entity, Hsla, KeyBinding, Render, SharedString, TestSupportExt as _,
    Window, WindowBounds, WindowOptions,
    assets::{AllAssets, IconName},
    base::{Disableable as _, StyledExt as _},
    component::{
        ActiveTheme as _, Icon, Sizable as _, Theme, ThemeMode,
        button::{Button, ButtonVariants as _},
        input::{Textarea, TextareaState},
        resizable::{h_resizable, resizable_panel, v_resizable},
        text::TextView,
    },
    div,
    prelude::*,
    px, rgb, size,
};
use jinrai_core::{
    ChatMessage, JinraiConfig, JinraiStore, OllamaClient, OllamaModelInfo, OmarchyPalette,
    SessionRecord, StreamDelta, TurnRecord, load_omarchy_palette, ollama::DEFAULT_OLLAMA_URL,
    parse_hex_rgb,
};
use tokio::sync::mpsc;

gpui_kit::actions!(
    jinrai,
    [
        SendPrompt,
        StopGeneration,
        ToggleSidebar,
        ToggleDocColumn,
        ToggleMarkdownMode,
        ToggleBriefMode,
        ToggleImagesMode,
        ToggleThinking,
        ToggleDiffusion,
        ToggleOnline,
        NewSession,
        RefreshModels,
        Quit,
    ]
);

const DEFAULT_WELCOME_DOC: &str = r#"# ⚡ jinr.ai — Workspace Preview

> **迅雷 (*Jinrai*)** — *It really zaps the Ollama's @$$!*

This full-height **Document Column** (`Alt+D`) spans from the shared **Response Header** (`Markdown` / `Brief` / `Images` / `Doc`) all the way to the bottom of the window with its own **Document Info Bar**.

## Phase 1 Ready
- **Hybrid A Storage:** Human-readable `~/.config/jinrai/config.toml` + ACID SQLite WAL/FTS5 sessions
- **1,830 Bundled Lucide SVGs:** Crisp GPU vectors at any DPI, zero Nerd Font required
- **Multi-Axis Resizable Panes:** Drag the **Sessions sidebar**, **Results ↔ Prompt**, and **Chat ↔ Document** dividers smoothly
- **Per-Session Toggles:** `Thinking`, `Diffusion`, `Online`, and `Images` persist per session in SQLite
- **Omarchy Live Theme Sync:** Automatically reads `~/.config/omarchy/current/theme/colors.toml` when present

```rust
// Zero-UI core crate stays 100% unit-testable with `cargo test`
let (cfg, _path) = JinraiConfig::load_or_create_default()?;
let store = JinraiStore::open_default()?;
```
"#;

fn hex_to_hsla(hex: &str) -> Option<Hsla> {
    let (r, g, b) = parse_hex_rgb(hex)?;
    let u = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
    Some(rgb(u).into())
}

fn apply_omarchy_palette(palette: &OmarchyPalette, window: Option<&mut Window>, cx: &mut App) {
    let mode = if palette.is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, window, cx);
    let theme = Theme::global_mut(cx);
    if let Some(bg) = hex_to_hsla(&palette.background) {
        theme.colors.background = bg;
    }
    if let Some(panel) = hex_to_hsla(&palette.panel) {
        theme.colors.sidebar = panel;
        theme.colors.title_bar = panel;
        theme.colors.secondary = panel;
    }
    if let Some(fg) = hex_to_hsla(&palette.foreground) {
        theme.colors.foreground = fg;
        theme.colors.sidebar_foreground = fg;
    }
    if let Some(accent) = hex_to_hsla(&palette.accent) {
        theme.colors.primary = accent;
        theme.colors.button_primary = accent;
        theme.colors.ring = accent;
        theme.colors.link = accent;
    }
    if let Some(muted) = hex_to_hsla(&palette.muted) {
        theme.colors.muted_foreground = muted;
    }
}

pub struct JinraiApp {
    rt: Arc<tokio::runtime::Runtime>,
    config: JinraiConfig,
    config_path: Option<PathBuf>,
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
    markdown_formatted: bool,
    brief_mode: bool,
    images_enabled: bool,
    thinking_enabled: bool,
    diffusion_enabled: bool,
    online_enabled: bool,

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
        config: JinraiConfig,
        config_path: Option<PathBuf>,
        store: JinraiStore,
        auto_fetch_models: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let default_sess = store
            .ensure_default_session()
            .expect("failed to initialize default Jinrai session");
        let sessions = store
            .list_sessions()
            .unwrap_or_else(|_| vec![default_sess.clone()]);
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
                .placeholder("Type a prompt… (Ctrl+Enter to send to local Ollama)")
                .soft_wrap(true)
        });

        let api_base = if active.api_base.is_empty() {
            config.ollama.default_url.clone()
        } else {
            active.api_base.clone()
        };
        let dark_mode = !config.ui.theme_mode.eq_ignore_ascii_case("light");
        let sidebar_open = config.ui.sidebar_open;
        let markdown_formatted = config.ui.markdown_formatted;
        let brief_mode = config.ui.brief_mode;

        let mut app = Self {
            rt,
            config,
            config_path,
            store,
            sessions,
            active_session_id,
            turns,
            models: Vec::new(),
            selected_model: active.model.clone(),
            api_base: if api_base.is_empty() {
                DEFAULT_OLLAMA_URL.to_string()
            } else {
                api_base
            },
            sidebar_open,
            doc_col_open: active.workspace_pane_open,
            dark_mode,
            markdown_formatted,
            brief_mode,
            images_enabled: active.images,
            thinking_enabled: active.thinking,
            diffusion_enabled: active.comfy_enabled,
            online_enabled: active.online,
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

    fn persist_config(&mut self) {
        self.config.ui.theme_mode = if self.dark_mode {
            "dark".to_string()
        } else {
            "light".to_string()
        };
        self.config.ui.sidebar_open = self.sidebar_open;
        self.config.ui.markdown_formatted = self.markdown_formatted;
        self.config.ui.brief_mode = self.brief_mode;
        self.config.ui.show_images = self.images_enabled;
        if let Some(path) = &self.config_path {
            let _ = self.config.save(path);
        }
    }

    fn persist_session_toggles(&mut self) {
        let _ = self.store.update_session_toggles(
            &self.active_session_id,
            self.thinking_enabled,
            self.online_enabled,
            self.images_enabled,
            self.diffusion_enabled,
        );
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.thinking = self.thinking_enabled;
            s.online = self.online_enabled;
            s.images = self.images_enabled;
            s.comfy_enabled = self.diffusion_enabled;
        }
    }

    fn toggle_markdown(&mut self, cx: &mut Context<Self>) {
        self.markdown_formatted = !self.markdown_formatted;
        self.persist_config();
        self.status_text = SharedString::from(if self.markdown_formatted {
            "Markdown view enabled"
        } else {
            "Raw view enabled"
        });
        cx.notify();
    }

    fn toggle_brief(&mut self, cx: &mut Context<Self>) {
        self.brief_mode = !self.brief_mode;
        self.persist_config();
        self.status_text = SharedString::from(if self.brief_mode {
            "Brief mode ON (thinking collapsed)"
        } else {
            "Brief mode OFF"
        });
        cx.notify();
    }

    fn toggle_images(&mut self, cx: &mut Context<Self>) {
        self.images_enabled = !self.images_enabled;
        self.persist_session_toggles();
        self.persist_config();
        self.status_text = SharedString::from(if self.images_enabled {
            "Inline images enabled — saved"
        } else {
            "Inline images hidden — saved"
        });
        cx.notify();
    }

    fn toggle_thinking(&mut self, cx: &mut Context<Self>) {
        self.thinking_enabled = !self.thinking_enabled;
        self.persist_session_toggles();
        self.status_text = SharedString::from(if self.thinking_enabled {
            "Thinking enabled — saved"
        } else {
            "Thinking disabled — saved"
        });
        cx.notify();
    }

    fn toggle_diffusion(&mut self, cx: &mut Context<Self>) {
        self.diffusion_enabled = !self.diffusion_enabled;
        self.persist_session_toggles();
        self.status_text = SharedString::from(if self.diffusion_enabled {
            "Diffusion (LAN ComfyUI) enabled — saved"
        } else {
            "Diffusion disabled — saved"
        });
        cx.notify();
    }

    fn toggle_online(&mut self, cx: &mut Context<Self>) {
        self.online_enabled = !self.online_enabled;
        self.persist_session_toggles();
        self.status_text = SharedString::from(if self.online_enabled {
            "Online web search enabled — saved"
        } else {
            "Online disabled (100% local & private) — saved"
        });
        cx.notify();
    }

    fn toggle_doc_column(&mut self, cx: &mut Context<Self>) {
        self.doc_col_open = !self.doc_col_open;
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.workspace_pane_open = self.doc_col_open;
            let _ = self.store.update_session_workspace(
                &s.id,
                s.workspace_dir.as_deref(),
                self.doc_col_open,
                s.workspace_active_doc.as_deref(),
            );
        }
        self.status_text = SharedString::from(if self.doc_col_open {
            "Document column opened"
        } else {
            "Document column hidden"
        });
        cx.notify();
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        self.persist_config();
        cx.notify();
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
            self.thinking_enabled = sess.thinking;
            self.online_enabled = sess.online;
            self.images_enabled = sess.images;
            self.diffusion_enabled = sess.comfy_enabled;
            self.doc_col_open = sess.workspace_pane_open;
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
            if !self
                .sessions
                .iter()
                .any(|s| s.name.eq_ignore_ascii_case(&cand))
            {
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
            self.thinking_enabled = rec.thinking;
            self.online_enabled = rec.online;
            self.images_enabled = rec.images;
            self.diffusion_enabled = rec.comfy_enabled;
            self.doc_col_open = rec.workspace_pane_open;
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

        self.prompt_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });

        let session_id = self.active_session_id.clone();
        let _ = self.store.push_prompt_history(&session_id, &prompt);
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

        let think_flag = self.thinking_enabled;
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
                        .chat_stream(&model_for_net, &messages, Some(think_flag), cancel, tx)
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
        if self.turns.is_empty()
            && self.streaming_content.is_empty()
            && self.streaming_thinking.is_empty()
        {
            return format!(
                "# ⚡ jinr.ai\n\n*迅雷 (Jinrai) — Local-first native Rust + GPUI workstation. It really zaps the Ollama's @$$!*\n\n- **Ollama endpoint:** `{}`\n- **Active model:** `{}`\n- **Config:** `~/.config/jinrai/config.toml` • **Sessions:** SQLite WAL + FTS5\n- **Shortcuts:** `Ctrl+Enter` Send • `Alt+D` Document column • `Ctrl+M` Markdown/Raw • `Ctrl+Shift+H` Brief • `Ctrl+Shift+S` Sidebar\n",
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
                    if self.brief_mode {
                        let words = t.thinking.split_whitespace().count();
                        md.push_str(&format!(
                            "> *Thinking collapsed ({words} words — Brief mode)*\n\n"
                        ));
                    } else {
                        md.push_str("> **Thinking:** ");
                        md.push_str(&t.thinking.trim().replace('\n', "\n> "));
                        md.push_str("\n\n");
                    }
                }
                md.push_str(&t.content);
                md.push_str("\n\n---\n\n");
            }
        }

        if self.busy && (!self.streaming_thinking.is_empty() || !self.streaming_content.is_empty())
        {
            md.push_str(&format!(
                "### Assistant `{}` *(streaming…)*\n\n",
                self.selected_model
            ));
            if !self.streaming_thinking.trim().is_empty() {
                if self.brief_mode {
                    let words = self.streaming_thinking.split_whitespace().count();
                    md.push_str(&format!("> *Thinking… ({words} words)*\n\n"));
                } else {
                    md.push_str("> **Thinking:** ");
                    md.push_str(&self.streaming_thinking.trim().replace('\n', "\n> "));
                    md.push_str("\n\n");
                }
            }
            md.push_str(&self.streaming_content);
            md.push('\n');
        }
        md
    }

    fn format_for_view(&self, raw: &str) -> String {
        if self.markdown_formatted {
            raw.to_string()
        } else {
            format!("```text\n{}\n```", raw.replace("```", "'''"))
        }
    }

    fn doc_stats_label(&self) -> String {
        let text = self.doc_content.as_ref();
        let lines = text.lines().count();
        let words = text.split_whitespace().count();
        let est_tok = text.len() / 4;
        let view = if self.markdown_formatted {
            "Markdown"
        } else {
            "Raw"
        };
        format!("{view} • {lines} lines • {words} words • ~{est_tok} tok")
    }

    fn render_top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let model_label = if self.selected_model.is_empty() {
            "Select Model".to_string()
        } else {
            self.selected_model.clone()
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
                            .icon(Icon::new(IconName::PanelLeft))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_sidebar(cx);
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .mr_2()
                            .child(
                                Icon::new(IconName::Zap)
                                    .small()
                                    .text_color(theme.primary),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .text_sm()
                                    .font_semibold()
                                    .child(div().text_color(theme.foreground).child("jinr"))
                                    .child(div().text_color(theme.primary).child(".ai")),
                            ),
                    )
                    .child(
                        Button::new("model-cycle")
                            .outline()
                            .small()
                            .icon(Icon::new(IconName::Cpu))
                            .label(model_label)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cycle_model(cx);
                            })),
                    )
                    .child(
                        Button::new("refresh-models")
                            .ghost()
                            .small()
                            .icon(Icon::new(IconName::RefreshCw))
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
                        Button::new("workspace-btn")
                            .ghost()
                            .small()
                            .icon(Icon::new(IconName::Folder))
                            .label("Workspace")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_doc_column(cx);
                            })),
                    )
                    .child(
                        Button::new("comfy-btn")
                            .ghost()
                            .small()
                            .icon(Icon::new(IconName::Paintbrush))
                            .label("ComfyUI")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_diffusion(cx);
                            })),
                    )
                    .child(
                        Button::new("import-legacy")
                            .ghost()
                            .small()
                            .icon(Icon::new(IconName::Download))
                            .label("Import")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.import_legacy_sessions(cx);
                            })),
                    )
                    .child(
                        Button::new("toggle-theme")
                            .ghost()
                            .small()
                            .icon(Icon::new(if self.dark_mode {
                                IconName::Sun
                            } else {
                                IconName::Moon
                            }))
                            .label(if self.dark_mode { "Light" } else { "Dark" })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.dark_mode = !this.dark_mode;
                                let mode = if this.dark_mode {
                                    ThemeMode::Dark
                                } else {
                                    ThemeMode::Light
                                };
                                Theme::change(mode, Some(window), cx);
                                this.persist_config();
                                cx.notify();
                            })),
                    ),
            )
    }

    fn render_response_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();

        let md_btn = Button::new("toggle-markdown")
            .xsmall()
            .icon(Icon::new(if self.markdown_formatted {
                IconName::FileText
            } else {
                IconName::Code
            }))
            .label(if self.markdown_formatted {
                "Markdown"
            } else {
                "Raw"
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_markdown(cx);
            }));
        let md_btn = if self.markdown_formatted {
            md_btn.outline()
        } else {
            md_btn.ghost()
        };

        let brief_btn = Button::new("toggle-brief")
            .xsmall()
            .icon(Icon::new(IconName::Minimize2))
            .label("Brief")
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_brief(cx);
            }));
        let brief_btn = if self.brief_mode {
            brief_btn.primary()
        } else {
            brief_btn.ghost()
        };

        let img_btn = Button::new("toggle-images")
            .xsmall()
            .icon(Icon::new(IconName::Image))
            .label("Images")
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_images(cx);
            }));
        let img_btn = if self.images_enabled {
            img_btn.outline()
        } else {
            img_btn.ghost()
        };

        let doc_btn = Button::new("toggle-doc")
            .xsmall()
            .icon(Icon::new(IconName::FileText))
            .label("Doc")
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_doc_column(cx);
            }));
        let doc_btn = if self.doc_col_open {
            doc_btn.primary()
        } else {
            doc_btn.outline()
        };

        div()
            .w_full()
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
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(md_btn)
                    .child(brief_btn)
                    .child(img_btn),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("find-btn")
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(IconName::Search))
                            .label("Find")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.status_text = SharedString::from(
                                    "Find & Global FTS5 Search modal arrives in Phase 2",
                                );
                                cx.notify();
                            })),
                    )
                    .child(doc_btn),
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
            let btn = if is_active {
                btn.primary()
            } else {
                btn.ghost()
            };
            list = list.child(btn);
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
                            .icon(Icon::new(IconName::Plus))
                            .label("New")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.create_new_session(cx);
                            })),
                    ),
            )
            .child(list)
    }

    fn render_chat_column(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let transcript_md = self.format_for_view(&self.build_transcript_markdown());
        let busy = self.busy;

        let think_btn = Button::new("toggle-thinking")
            .xsmall()
            .icon(Icon::new(IconName::Lightbulb))
            .label("Thinking")
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_thinking(cx);
            }));
        let think_btn = if self.thinking_enabled {
            think_btn.outline()
        } else {
            think_btn.ghost()
        };

        let diff_btn = Button::new("toggle-diffusion")
            .xsmall()
            .icon(Icon::new(IconName::Paintbrush))
            .label("Diffusion")
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_diffusion(cx);
            }));
        let diff_btn = if self.diffusion_enabled {
            diff_btn.primary()
        } else {
            diff_btn.ghost()
        };

        let online_btn = Button::new("toggle-online")
            .xsmall()
            .icon(Icon::new(IconName::Globe))
            .label("Online")
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_online(cx);
            }));
        let online_btn = if self.online_enabled {
            online_btn.primary()
        } else {
            online_btn.ghost()
        };

        let results_panel = div().size_full().p_4().bg(theme.background).child(
            TextView::markdown("jinrai-results", transcript_md)
                .selectable(true)
                .scrollable(true)
                .stream_fade(busy)
                .size_full(),
        );

        let prompt_panel = div()
            .size_full()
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
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(think_btn)
                            .child(diff_btn)
                            .child(online_btn),
                    )
                    .child(
                        div()
                            .id("jinrai-status")
                            .flex_1()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .truncate()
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
                                        .icon(Icon::new(IconName::Square))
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
                                    .icon(Icon::new(if self.online_enabled {
                                        IconName::Globe
                                    } else {
                                        IconName::Send
                                    }))
                                    .label("Send")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.send_prompt(window, cx);
                                    })),
                            ),
                    ),
            );

        v_resizable("jinrai-chat-split")
            .child(resizable_panel().child(results_panel))
            .child(
                resizable_panel()
                    .size(px(self.config.ui.prompt_height))
                    .size_range(px(110.)..px(420.))
                    .child(prompt_panel),
            )
    }

    fn render_doc_column(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let stats = self.doc_stats_label();
        let doc_md = self.format_for_view(self.doc_content.as_ref());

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
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Icon::new(IconName::FileText)
                                    .xsmall()
                                    .text_color(theme.primary),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child(self.doc_title.clone()),
                            ),
                    )
                    .child(
                        Button::new("close-doc")
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_doc_column(cx);
                            })),
                    ),
            )
            .child(
                div().flex_1().min_h_0().p_4().child(
                    TextView::markdown("jinrai-doc-view", doc_md)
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
        let workspace_body = if self.doc_col_open {
            h_resizable("jinrai-body-split")
                .child(resizable_panel().child(self.render_chat_column(cx)))
                .child(
                    resizable_panel()
                        .size(px(self.config.ui.doc_column_width))
                        .size_range(px(260.)..px(960.))
                        .child(self.render_doc_column(cx)),
                )
                .into_any_element()
        } else {
            self.render_chat_column(cx).into_any_element()
        };

        let right_column = div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.render_response_header(cx))
            .child(div().flex_1().min_h_0().w_full().child(workspace_body));

        let main_split = if self.sidebar_open {
            h_resizable("jinrai-main-split")
                .child(
                    resizable_panel()
                        .size(px(self.config.ui.sidebar_width))
                        .size_range(px(160.)..px(360.))
                        .child(self.render_sidebar(cx)),
                )
                .child(resizable_panel().child(right_column))
                .into_any_element()
        } else {
            right_column.into_any_element()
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
                this.toggle_sidebar(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleDocColumn, _, cx| {
                this.toggle_doc_column(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleMarkdownMode, _, cx| {
                this.toggle_markdown(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleBriefMode, _, cx| {
                this.toggle_brief(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleImagesMode, _, cx| {
                this.toggle_images(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleThinking, _, cx| {
                this.toggle_thinking(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleDiffusion, _, cx| {
                this.toggle_diffusion(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleOnline, _, cx| {
                this.toggle_online(cx);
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
            .child(div().flex_1().min_h_0().w_full().child(main_split))
    }
}

fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-enter", SendPrompt, None),
        KeyBinding::new("ctrl-.", StopGeneration, None),
        KeyBinding::new("ctrl-shift-s", ToggleSidebar, None),
        KeyBinding::new("alt-d", ToggleDocColumn, None),
        KeyBinding::new("ctrl-m", ToggleMarkdownMode, None),
        KeyBinding::new("ctrl-shift-h", ToggleBriefMode, None),
        KeyBinding::new("ctrl-shift-i", ToggleImagesMode, None),
        KeyBinding::new("ctrl-shift-t", ToggleThinking, None),
        KeyBinding::new("ctrl-shift-g", ToggleDiffusion, None),
        KeyBinding::new("ctrl-shift-w", ToggleOnline, None),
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

    let (config, config_path) = JinraiConfig::load_or_create_default()
        .map(|(c, p)| (c, Some(p)))
        .unwrap_or_else(|_| (JinraiConfig::default(), None));

    gpui_kit::application()
        .with_assets(AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            if config.ui.follow_omarchy_theme
                && let Some(pal) = load_omarchy_palette()
            {
                apply_omarchy_palette(&pal, None, cx);
            } else {
                let mode = if config.ui.theme_mode.eq_ignore_ascii_case("light") {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                };
                Theme::change(mode, None, cx);
            }
            bind_keys(cx);

            let bounds = WindowBounds::centered(None, size(px(1280.), px(820.)), cx);
            let options = WindowOptions {
                window_bounds: Some(bounds),
                ..WindowOptions::default()
            };

            let rt_win = rt.clone();
            let cfg_win = config.clone();
            let cfg_path_win = config_path.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                let store = JinraiStore::open_default().expect("failed to open Jinrai SQLite DB");
                cx.new(|cx| JinraiApp::new(rt_win, cfg_win, cfg_path_win, store, true, window, cx))
            })
            .detach_and_log_err(cx);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{TestAppContext, base::Root, test::TestWindowExt as _};

    #[gpui_kit::test]
    fn phase1_layout_icons_toggles_and_persistence(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_p1_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("jinrai.db");
        let cfg_path = tmp_dir.join("config.toml");

        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap(),
        );
        let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        let store = JinraiStore::open(&db_path).unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx));
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find("jinrai-status").visible());

            // Prompt input
            window.click("input-state", cx);
            window.input("Lightning fast local AI", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value(),
                "Lightning fast local AI"
            );

            // Response header toggles: Markdown/Raw, Brief, Images, Doc
            window.click("toggle-markdown", cx);
            assert!(!app_entity.read(cx).markdown_formatted);
            window.click("toggle-brief", cx);
            assert!(app_entity.read(cx).brief_mode);
            window.click("toggle-doc", cx);
            assert!(window.find("jinrai-doc-column").visible());

            // Bottom per-session toggles: Thinking, Diffusion, Online
            window.click("toggle-thinking", cx);
            window.click("toggle-diffusion", cx);
            window.click("toggle-online", cx);
            {
                let app = app_entity.read(cx);
                assert!(!app.thinking_enabled);
                assert!(app.diffusion_enabled);
                assert!(app.online_enabled);
            }

            // New session resets private-by-default toggles cleanly
            window.click("new-session", cx);
            {
                let app = app_entity.read(cx);
                assert_eq!(app.sessions.len(), 2);
                assert!(app.thinking_enabled);
                assert!(!app.diffusion_enabled);
                assert!(!app.online_enabled);
            }
        })
        .unwrap();

        // Verify config.toml persisted UI prefs cleanly
        let reloaded_cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        assert!(!reloaded_cfg.ui.markdown_formatted);
        assert!(reloaded_cfg.ui.brief_mode);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
