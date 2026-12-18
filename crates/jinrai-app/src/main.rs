use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use gpui_kit::{
    Anchor, App, AppContext, Bounds, ClipboardItem, Context, Entity, FocusHandle, Focusable as _,
    FontWeight, HighlightStyle, Hsla, Image, ImageFormat, ImageSource, KeyBinding, KeyDownEvent,
    MouseButton,
    MouseDownEvent, MouseMoveEvent, PathPromptOptions, Pixels, Point, Render, ScrollEvent,
    ScrollHandle, SharedString, SharedUri, StyledText, Subscription, Task, TestSupportExt as _,
    WeakEntity, Window, WindowBounds, WindowOptions, anchored, img,
    assets::{AllAssets, IconName},
    base::{Disableable as _, ElementExt as _, StyledExt as _},
    component::{
        ActiveTheme as _, Icon, IndexPath, Sizable as _, Theme, ThemeMode,
        button::{Button, ButtonVariants as _},
        input::{
            Backspace as InputBackspace, CompletionProvider, Copy as InputCopy, Cut as InputCut,
            Delete as InputDelete, Editor, EditorState, Enter as InputEnter, Escape as InputEscape,
            GutterStyle, IndentInline, Input, InputEvent, InputState, MoveDown, MoveRight, MoveUp,
            Paste as InputPaste, Rope, SelectAll as InputSelectAll, SpellChecker, Textarea,
            TextareaState, spelling_context_menu,
        },
        scroll::Scrollbar,
        select::{SearchableVec, Select, SelectEvent, SelectState},
        switch::Switch,
        text::{TextView, TextViewState, TextViewStyle},
    },
    deferred, div, point,
    prelude::*,
    px, rgb, size,
};
use jinrai_core::{
    COMFY_DEFAULT_ASPECT_RATIOS, COMFY_DEFAULT_SAMPLERS, COMFY_DEFAULT_SCHEDULERS, CellValue,
    ChatMessage, ChatOptions, ColumnType, ComfyClient, ComfyPatchOptions, ComfyProgress,
    ComfyServerInfo, ComfyWorkflowSummary, CompletionItem, DelimitedConfig, DiffSummary,
    JinraiConfig, JinraiSpellChecker, JinraiStore, LexiconEntry, LexiconPack, LexiconProgress,
    LexiconRegister, LexiconStore, LexiconSynonym, LoadedWorkbook, ManuscriptStats, OllamaClient,
    OllamaModelInfo, OmarchyPalette, OnlineClient, PredictiveContext, ProjectScaffoldKind,
    ProposedFileWrite, ProposedTablePatch, QuoteWritePolicy, RenderOverrides, SearchHit,
    SessionRecord, SkillEntry, SlashCommandSpec, StreamDelta, SuggestionSource, TableFileKind,
    TurnRecord, VimEffect, VimEngine, VimExAction, VimMode, WEB_FETCH_MAX_CHARS,
    WorkspaceFileEntry, WorkspaceMode, analyze_manuscript, analyze_prose, apply_table_patch,
    auto_feature_skills, build_ai_fit_prompt, build_chapter_summary_prompt,
    build_compaction_messages, build_draw_system_prompt, build_effective_skill_system_message,
    build_lexicon_nuance_prompt, build_manuscript_context_pack, build_prompt_draft_system_prompt,
    build_table_context_for_llm, build_workspace_system_prompt, compute_ghost_suggestion,
    create_empty_workspace_files, default_comfy_workflows_dir, default_lexicon_db_path,
    default_thumbs_cache_dir, detect_natural_render_intent, detect_style_guide_register,
    detect_workspace_write_intent, discover_user_skills, ensure_thumbnail,
    estimate_reading_minutes, expand_tilde_path, export_manuscript_markdown,
    export_workbook_to_path, extract_file_proposals, extract_file_proposals_with_fallback,
    extract_latest_prompt_card, extract_local_file_paths, extract_prompt_cards,
    extract_sentence_at_cursor, extract_session_turn_images, extract_session_vocab,
    extract_table_patches, filter_slash_commands, find_mentioned_workspace_file,
    format_rendered_images_markdown, format_web_search_context_for_llm,
    format_wikimedia_photos_markdown, install_lexicon, is_excel_path, is_manuscript_workspace,
    is_table_path, list_comfy_session_images, list_comfy_workflows, list_workspace_files,
    load_omarchy_palette, load_workbook_file, lookup_cached_thumbnail, match_word_case,
    ollama::DEFAULT_OLLAMA_URL, parse_ai_fit_response, parse_hex_rgb, parse_image_prompt_update,
    parse_render_overrides, parse_search_snippet, parse_slash_command,
    parse_style_guide_banned_words, parse_style_guide_target_words, read_style_guide,
    read_workspace_file, relative_luminance, resolve_comfy_workflow, resolve_workspace_path,
    scaffold_manuscript_workspace, scaffold_project_workspace, search_manuscript_continuity,
    search_prompt_history, suggest_completions, token_at_cursor, unified_diff,
    upsert_chapter_summary, word_span_at_cursor, write_workbook_file_with_backup,
    write_workspace_file,
};
use regex::RegexBuilder;
use tokio::sync::mpsc;

gpui_kit::actions!(
    jinrai,
    [
        SendPrompt,
        SendDirectSearch,
        StopGeneration,
        ClearPrompt,
        EditLastEntry,
        CopyLastReply,
        YankLastReply,
        PullLastResult,
        JumpResultsBottom,
        DeleteLastEntry,
        CompactSession,
        ToggleSkillsModal,
        ToggleThemeMode,
        FocusApiInput,
        FocusModelSelect,
        FocusSessionSelect,
        CycleCtx,
        ResetCtx,
        CycleTemp,
        ResetTemp,
        CycleRepeat,
        ResetRepeat,
        ToggleSidebar,
        ToggleDocColumn,
        ToggleWorkspacePanel,
        OpenWorkspaceFiles,
        CycleWorkspaceDocPrev,
        CycleWorkspaceDocNext,
        EditActiveWorkspaceDoc,
        ApproveWorkspaceEdit,
        ApproveAllWorkspaceEdits,
        RejectWorkspaceEdit,
        ToggleMarkdownMode,
        ToggleBriefMode,
        ToggleImagesMode,
        ToggleThinking,
        ToggleDiffusion,
        ToggleOnline,
        ToggleComfyModal,
        RenderLatestPrompt,
        SendDirectComfy,
        OpenFindBar,
        OpenGlobalSearch,
        OpenHistorySearch,
        HistoryPrev,
        HistoryNext,
        OpenPredictive,
        OpenLexicon,
        AcceptSuggestion,
        CloseOverlay,
        PopupNavDown,
        PopupNavUp,
        DeleteWordBackward,
        DeleteLineStart,
        NewSession,
        DuplicateSession,
        DeleteSession,
        RenameSession,
        MoveSessionUp,
        MoveSessionDown,
        PrevSession,
        NextSession,
        PreloadModel,
        RefreshModels,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        ShowShortcuts,
        ToggleZenMode,
        ToggleAiDrawer,
        SaveWorkspaceDoc,
        Quit,
    ]
);

const AUTO_SYMBOL: &str = "✦";
const DEFAULT_OLLAMA_CTX: u32 = 65536;
const DEFAULT_OLLAMA_TEMP: &str = "0.8";
const DEFAULT_OLLAMA_REP: &str = "1.1";

fn is_auto_dropdown_label(s: &str) -> bool {
    let t = s.trim();
    t.is_empty() || t == AUTO_SYMBOL || t.ends_with(AUTO_SYMBOL) || t.eq_ignore_ascii_case("auto")
}

fn format_default_with_star(val: &str) -> SharedString {
    SharedString::from(format!("{val} {AUTO_SYMBOL}"))
}

fn format_float_clean(v: f64) -> String {
    let s = format!("{v:.2}");
    let trimmed = s.trim_end_matches('0');
    if trimmed.ends_with('.') {
        format!("{trimmed}0")
    } else {
        trimmed.to_string()
    }
}

fn comfy_default_mp_label(wf: Option<&ComfyWorkflowSummary>) -> SharedString {
    match wf.and_then(|w| w.info.defaults.megapixels) {
        Some(mp) => format_default_with_star(&format_float_clean(mp)),
        None => format_default_with_star("1.0"),
    }
}

fn comfy_default_ar_label(wf: Option<&ComfyWorkflowSummary>) -> SharedString {
    match wf.and_then(|w| w.info.defaults.aspect_ratio.as_deref()) {
        Some(ar) if !ar.trim().is_empty() => format_default_with_star(ar.trim()),
        _ => format_default_with_star("1:1 (Square)"),
    }
}

fn comfy_default_steps_label(wf: Option<&ComfyWorkflowSummary>) -> SharedString {
    match wf.and_then(|w| w.info.defaults.steps) {
        Some(steps) => format_default_with_star(&steps.to_string()),
        None => SharedString::from(AUTO_SYMBOL),
    }
}

fn comfy_default_cfg_label(wf: Option<&ComfyWorkflowSummary>) -> SharedString {
    match wf.and_then(|w| w.info.defaults.cfg) {
        Some(cfg) => format_default_with_star(&format_float_clean(cfg)),
        None => SharedString::from(AUTO_SYMBOL),
    }
}

fn comfy_default_str_label(val: Option<&str>) -> SharedString {
    match val.map(str::trim).filter(|s| !s.is_empty()) {
        Some(v) => format_default_with_star(v),
        None => SharedString::from(AUTO_SYMBOL),
    }
}

const COMFY_MP_PRESETS: &[&str] = &[
    "0.5", "0.75", "1.0", "1.25", "1.5", "2.0", "2.5", "3.0", "4.0",
];
const COMFY_STEPS_PRESETS: &[&str] = &["4", "6", "8", "12", "16", "20", "25", "30", "40"];
const COMFY_CFG_PRESETS: &[&str] = &["1.0", "1.5", "2.0", "2.5", "3.0", "4.0", "5.0", "7.0"];

const CTX_PRESETS: &[Option<u32>] = &[
    None,
    Some(2048),
    Some(4096),
    Some(8192),
    Some(16384),
    Some(32768),
    Some(65536),
    Some(131072),
];
const TEMP_PRESETS: &[Option<f32>] = &[
    None,
    Some(0.0),
    Some(0.2),
    Some(0.5),
    Some(0.7),
    Some(0.8),
    Some(1.0),
    Some(1.2),
    Some(1.5),
];
const REP_PRESETS: &[Option<f32>] = &[
    None,
    Some(1.0),
    Some(1.05),
    Some(1.1),
    Some(1.12),
    Some(1.15),
    Some(1.18),
    Some(1.2),
    Some(1.25),
];

fn ctx_to_label(val: Option<u32>, default_ctx: Option<u32>) -> SharedString {
    match val {
        None => format_default_with_star(&default_ctx.unwrap_or(DEFAULT_OLLAMA_CTX).to_string()),
        Some(c) => SharedString::from(c.to_string()),
    }
}

fn parse_ctx_label(s: &str) -> Option<u32> {
    let t = s.trim();
    if is_auto_dropdown_label(t) {
        None
    } else {
        t.parse::<u32>().ok().filter(|&n| n >= 256)
    }
}

fn temp_to_label(val: Option<f32>) -> SharedString {
    match val {
        None => format_default_with_star(DEFAULT_OLLAMA_TEMP),
        Some(t) => SharedString::from(format!("{t:.1}")),
    }
}

fn parse_temp_label(s: &str) -> Option<f32> {
    let t = s.trim();
    if is_auto_dropdown_label(t) {
        None
    } else {
        t.parse::<f32>().ok().map(|v| v.clamp(0.0, 2.0))
    }
}

fn rep_to_label(val: Option<f32>) -> SharedString {
    match val {
        None => format_default_with_star(DEFAULT_OLLAMA_REP),
        Some(r) => SharedString::from(format_float_clean(f64::from(r))),
    }
}

fn parse_rep_label(s: &str) -> Option<f32> {
    let t = s.trim();
    if is_auto_dropdown_label(t) {
        None
    } else {
        t.parse::<f32>().ok().map(|v| v.clamp(0.5, 2.0))
    }
}

const DEFAULT_WELCOME_DOC: &str = r#"# jinr.ai — Workspace Preview

> **迅雷 (*Jinrai*)** — *It really zaps the Ollama's @$$!*

This full-height **Document Column** (`Alt+D`) spans from the shared **Response Header** down to the bottom of the app, rendering in lockstep with **`Markdown`** (`Ctrl+Shift+M`).

## Keyboard Shortcuts
| Shortcut | Action |
| --- | --- |
| `Ctrl+Enter` | Send prompt (or Commit doc / Update entry) |
| `Ctrl+Shift+Enter` | Direct Web Search + Ollama stream (when Online is ON) |
| `Alt+Enter` | Send exact prompt directly to ComfyUI (skips Ollama LLM) |
| `Alt+Shift+Enter` | Render latest snippet in ComfyUI (`/render`) |
| `Ctrl+.` | Stop streaming generation or interrupt ComfyUI |
| `Esc` | Close popup / cancel edit / Vim Normal / stop active stream |
| `Ctrl+[` | Alias for `Esc` (Vim Normal / close overlay / stop stream) |
| `Ctrl+L` | Clear prompt (press again to undo / restore; `:q!` in file editor) |
| `Ctrl+W` | Delete previous word in Prompt Insert mode |
| `Ctrl+U` | Delete to start of line in Prompt Insert mode |
| `Ctrl+R` | Reverse prompt history (Insert / non-Vim) or Vim Redo (Normal) |
| `Ctrl+Up` | Recall previous prompt in session history |
| `Ctrl+Down` | Recall next prompt in session history |
| `Ctrl+Space` | Open floating predictive completions menu |
| `Alt+L` | Open offline Dictionary & Thesaurus for word under cursor (Vim `K`) |
| `Ctrl+J` | Next item in active popup, picker, or search list |
| `Ctrl+K` | Previous item in active popup, picker, or search list |
| `Tab` | Accept Fish ghost, slash, or predictive suggestion |
| `Right` | Accept Fish ghost suggestion at end of line |
| `Ctrl+Shift+V` | Paste into Prompt or active input |
| `/` | Open live slash-command autocomplete in Prompt |
| `Ctrl+Shift+E` | Edit immediate last user entry in place |
| `Ctrl+Shift+C` | Copy selected text (or latest snippet / reply if none) |
| `Ctrl+Shift+Y` | Yank latest snippet (or latest reply) |
| `Ctrl+Shift+Up` | Pull latest snippet (or latest reply) into Prompt |
| `Ctrl+Shift+Down` | Jump Results to bottom & resume autoscroll |
| `Ctrl+Shift+K` | Compact older turns into a summary (`/compact`) |
| `Ctrl+F` | Find in active session Results (`.*` regex, `Aa` case) |
| `Ctrl+Shift+F` | Global FTS5 Search across all sessions |
| `Ctrl+B` | Toggle Sessions sidebar |
| `Alt+S` | Open Session picker dropdown |
| `Ctrl+Shift+[` | Switch to previous Session (also `Ctrl+PageUp`) |
| `Ctrl+Shift+]` | Switch to next Session (also `Ctrl+PageDown`) |
| `Ctrl+Shift+N` | New session |
| `Ctrl+Shift+D` | Duplicate active session |
| `Ctrl+Shift+Backspace` | Delete active session |
| `F2` | Rename active session inline |
| `Alt+Up` | Move active session up in sidebar |
| `Alt+Down` | Move active session down in sidebar |
| `Ctrl+Shift+M` | Toggle Markdown (OFF = raw text) |
| `Ctrl+Shift+H` | Toggle Brief mode (collapse thinking) |
| `Ctrl+Shift+I` | Toggle inline Images |
| `Ctrl+Shift+T` | Toggle Thinking mode |
| `Ctrl+Shift+G` | Toggle Diffusion / ComfyUI |
| `Ctrl+Shift+W` | Toggle Online web & Wikimedia photos |
| `Alt+A` | Focus API URL input |
| `Alt+M` | Focus Model dropdown |
| `Alt+P` | Preload active model into VRAM |
| `F5` | Refresh models & GPU VRAM |
| `Alt+C` | Cycle Context size (`Ctx`) |
| `Alt+Shift+C` | Reset Context size to Auto |
| `Alt+T` | Cycle Temperature (`Temp`) |
| `Alt+Shift+T` | Reset Temperature to Auto |
| `Alt+R` | Cycle Repeat penalty (`Rep`) |
| `Alt+Shift+R` | Reset Repeat penalty to Auto |
| `Alt+K` | Open Skills Manager modal (auto-bundled + user skills) |
| `Alt+G` | Open ComfyUI Settings modal (URL, Workflow, Batch, Thumb px, Max MP) |
| `Alt+D` | Toggle Document column |
| `Alt+W` | Open Workspace Manager modal |
| `Ctrl+P` | Open Workspace file switcher |
| `Alt+[` | Cycle to previous Workspace document |
| `Alt+]` | Cycle to next Workspace document |
| `Alt+E` | Edit active Workspace file in Prompt (`Ctrl+Enter` commits, `Ctrl+L` discards) |
| `Alt+Y` | Approve inline Workspace diff |
| `Alt+Shift+Y` | Approve all queued inline Workspace diffs |
| `Alt+N` | Reject inline Workspace diff |
| `Ctrl+Shift+L` | Toggle Dark / Light theme |
| `Ctrl+=` | Zoom font in |
| `Ctrl+-` | Zoom font out |
| `Ctrl+0` | Reset font size |
| `Ctrl+/` | Open / close Keyboard Shortcuts modal |
| `Ctrl+Q` | Quit Jinr.ai |
"#;

fn hex_to_hsla(hex: &str) -> Option<Hsla> {
    let (r, g, b) = parse_hex_rgb(hex)?;
    let u = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
    Some(rgb(u).into())
}

fn fnv1a_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn open_external_target(url: &str) {
    let target = if let Some(rest) = url.strip_prefix("file://") {
        percent_decode_path(rest)
    } else {
        url.to_string()
    };
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open")
        .arg(&target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg(&target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", &target])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

fn build_code_block_action_bar(
    weak_app: WeakEntity<JinraiApp>,
    lang: Option<SharedString>,
    code: SharedString,
    cx: &App,
) -> impl IntoElement + use<> {
    let muted_fg = cx.theme().muted_foreground;
    let hash = fnv1a_hash(code.as_ref());
    let btn_id = SharedString::from(format!("code-copy-{hash:016x}"));
    let render_btn_id = SharedString::from(format!("code-render-{hash:016x}"));
    let code_copy = code.to_string();
    let code_render = code.to_string();
    let is_prompt_card = lang
        .as_deref()
        .map(|l| {
            let low = l.trim().to_ascii_lowercase();
            matches!(low.as_str(), "prompt" | "image" | "comfy" | "comfyui")
        })
        .unwrap_or(false);
    let weak_for_render = weak_app.clone();

    div()
        .flex()
        .items_center()
        .gap_1()
        .when_some(lang.filter(|l| !l.trim().is_empty()), |el, l| {
            el.child(div().text_xs().text_color(muted_fg).px_1().child(l))
        })
        .when(is_prompt_card, |el| {
            el.child(
                Button::new(render_btn_id)
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::Paintbrush))
                    .label("Render")
                    .tooltip("Render this prompt block in ComfyUI")
                    .on_click(move |_, _, cx| {
                        if let Some(app) = weak_for_render.upgrade() {
                            app.update(cx, |this, cx| {
                                this.render_in_comfy(
                                    code_render.clone(),
                                    RenderOverrides::default(),
                                    None,
                                    cx,
                                );
                            });
                        }
                    }),
            )
        })
        .child(
            Button::new(btn_id)
                .ghost()
                .xsmall()
                .icon(Icon::new(IconName::Copy))
                .label("Copy")
                .tooltip("Copy code block to clipboard")
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(code_copy.clone()));
                    if let Some(app) = weak_app.upgrade() {
                        app.update(cx, |this, cx| {
                            this.status_text =
                                SharedString::from("Copied code block to clipboard");
                            cx.notify();
                        });
                    }
                }),
        )
}

fn percent_decode_path(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            )
        {
            out.push(((h << 4) | l) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResizeKind {
    Sidebar,
    Prompt,
    Doc,
}

const TABLE_PAGE_SIZE: usize = 200;

#[derive(Clone)]
struct PendingWsApproval {
    rel_path: String,
    new_content: String,
    diff: DiffSummary,
    workbook_write: Option<LoadedWorkbook>,
}

#[derive(Default)]
struct PredictiveSnapshot {
    history: Vec<String>,
    session_vocab: Vec<String>,
    doc_col_open: bool,
    workspace_docs: Vec<String>,
    diffusion_enabled: bool,
    comfy_images: Vec<String>,
}

struct GpuSpellChecker {
    inner: Arc<Mutex<JinraiSpellChecker>>,
}

impl SpellChecker for GpuSpellChecker {
    fn misspelled_words(&self, text: &str, _cx: &App) -> Vec<std::ops::Range<usize>> {
        self.inner
            .lock()
            .map(|c| c.check_text(text))
            .unwrap_or_default()
    }

    fn guesses(&self, word: &str, _cx: &App) -> Vec<SharedString> {
        self.inner
            .lock()
            .map(|c| {
                c.suggest(word, 6)
                    .into_iter()
                    .map(SharedString::from)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn learn(&self, word: &str, _cx: &mut App) {
        if let Ok(mut c) = self.inner.lock() {
            let _ = c.learn(word);
        }
    }
}

struct JinraiCompletionProvider {
    snapshot: Arc<Mutex<PredictiveSnapshot>>,
    spell_checker: Arc<Mutex<JinraiSpellChecker>>,
}

impl CompletionProvider for JinraiCompletionProvider {
    fn completions(
        &self,
        _text: &Rope,
        _offset: usize,
        _trigger: lsp_types::CompletionContext,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Task<anyhow::Result<lsp_types::CompletionResponse>> {
        // Jinrai renders its own wide, interactive floating Predictive popup (Ctrl+Space)
        // so long history/doc/image entries never truncate and arrow/click always work.
        Task::ready(Ok(lsp_types::CompletionResponse::Array(Vec::new())))
    }

    fn inline_completion(
        &self,
        rope: &Rope,
        offset: usize,
        _trigger: lsp_types::InlineCompletionContext,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Task<anyhow::Result<lsp_types::InlineCompletionResponse>> {
        // Show true Fish-style dimmed inline ghost text right at the cursor when at the end of prompt
        if offset != rope.len() || offset == 0 {
            return Task::ready(Ok(lsp_types::InlineCompletionResponse::Array(Vec::new())));
        }
        let prompt = rope.to_string();
        let Ok(snap) = self.snapshot.lock() else {
            return Task::ready(Ok(lsp_types::InlineCompletionResponse::Array(Vec::new())));
        };
        let dict_suggs = {
            let (ws, _, raw_tok) = token_at_cursor(&prompt, offset);
            let typed = &prompt[ws..offset];
            let core = typed.trim_start_matches(|c: char| !c.is_alphabetic());
            if !raw_tok.starts_with('/')
                && !raw_tok.starts_with('@')
                && !raw_tok.contains('/')
                && !raw_tok.contains('_')
                && !raw_tok.contains('.')
                && core.chars().count() >= 3
                && core.chars().all(|c| c.is_alphabetic() || c == '\'' || c == '’')
            {
                self.spell_checker
                    .lock()
                    .map(|c| c.complete_prefix(core, 6))
                    .unwrap_or_default()
            } else {
                Vec::new()
            }
        };
        let pctx = PredictiveContext {
            prompt: &prompt,
            cursor: Some(offset),
            history: &snap.history,
            session_vocab: &snap.session_vocab,
            workspace_docs: if snap.doc_col_open {
                &snap.workspace_docs
            } else {
                &[]
            },
            comfy_images: if snap.diffusion_enabled {
                &snap.comfy_images
            } else {
                &[]
            },
            spell_suggestions: &[],
            dict_completions: &dict_suggs,
        };
        let items = compute_ghost_suggestion(&pctx)
            .map(|g| {
                vec![lsp_types::InlineCompletionItem {
                    insert_text: g.ghost_suffix,
                    filter_text: None,
                    range: None,
                    command: None,
                    insert_text_format: None,
                }]
            })
            .unwrap_or_default();
        Task::ready(Ok(lsp_types::InlineCompletionResponse::Array(items)))
    }

    fn inline_completion_debounce(&self) -> Duration {
        Duration::from_millis(60)
    }

    fn is_completion_trigger(&self, _offset: usize, _new_text: &str, _cx: &mut App) -> bool {
        false
    }
}

fn resolve_markdown_image_source(
    uri: &SharedUri,
    thumbs_dir: &Option<PathBuf>,
    thumb_px: u32,
) -> ImageSource {
    let raw = uri.as_ref();
    if let Some(rest) = raw.strip_prefix("file://") {
        let decoded = percent_decode_path(rest);
        let path = PathBuf::from(decoded);
        if path.is_file() {
            // Serve ONLY pre-generated disk thumbnails so GPUI never stalls decoding
            // multi-megapixel 1024x1024+ ComfyUI PNGs on the UI thread.
            if let Some(cache) = thumbs_dir
                && let Some(thumb) = lookup_cached_thumbnail(&path, cache, thumb_px)
            {
                return ImageSource::from(thumb);
            }
            // Small images (<= 150 KB) are safe to show immediately while large ones prewarm
            if path.metadata().map(|m| m.len() <= 150_000).unwrap_or(false) {
                return ImageSource::from(path);
            }
            return ImageSource::from(SharedUri::from(""));
        }
    }
    ImageSource::from(uri.clone())
}

/// Ensures legacy single-newline ComfyUI image+caption blocks (`[![...](...)](...)\n*...*`)
/// have a full blank line before the caption so CommonMark renders the info below the image.
fn normalize_image_caption_breaks(content: &str) -> String {
    if !content.contains("![") {
        return content.to_string();
    }
    let lines: Vec<&str> = content.split('\n').collect();
    let mut out = String::with_capacity(content.len() + 16);
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            let prev = lines[i - 1].trim();
            let cur = line.trim();
            let prev_is_img = (prev.starts_with("[![") || prev.starts_with("!["))
                && prev.ends_with(')');
            let cur_is_meta = cur.starts_with('*') && cur.ends_with('*') && cur.len() > 2;
            if prev_is_img && cur_is_meta {
                out.push_str("\n\n");
            } else {
                out.push('\n');
            }
        }
        out.push_str(line);
    }
    out
}

fn strip_markdown_images_to_links(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    let bytes = md.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if md[i..].starts_with("[![")
            && let Some(alt_end) = md[i + 3..].find("](")
        {
            let alt = &md[i + 3..i + 3 + alt_end];
            let after_alt = i + 3 + alt_end + 2;
            if let Some(url_end) = md[after_alt..].find(")](") {
                let after_mid = after_alt + url_end + 3;
                if let Some(link_end) = md[after_mid..].find(')') {
                    let link_url = &md[after_mid..after_mid + link_end];
                    out.push_str(&format!("[Image: {alt}]({link_url})"));
                    i = after_mid + link_end + 1;
                    continue;
                }
            }
        }
        if md[i..].starts_with("![")
            && let Some(alt_end) = md[i + 2..].find("](")
        {
            let alt = &md[i + 2..i + 2 + alt_end];
            let after_alt = i + 2 + alt_end + 2;
            if let Some(url_end) = md[after_alt..].find(')') {
                let url = &md[after_alt..after_alt + url_end];
                out.push_str(&format!("[Image: {alt}]({url})"));
                i = after_alt + url_end + 1;
                continue;
            }
        }
        let ch = md[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Counts matches in `haystack` (substring/token fuzzy by default, or regex when `use_regex` is true).
fn count_matches(haystack: &str, query: &str, use_regex: bool, case_sensitive: bool) -> Result<usize, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(0);
    }
    if use_regex {
        let re = RegexBuilder::new(q)
            .case_insensitive(!case_sensitive)
            .build()
            .map_err(|e| format!("Invalid regex: {e}"))?;
        return Ok(re.find_iter(haystack).count());
    }
    // Lightweight multi-token / substring count
    if case_sensitive {
        Ok(haystack.matches(q).count())
    } else {
        let hay_l = haystack.to_lowercase();
        let q_l = q.to_lowercase();
        let exact = hay_l.matches(&q_l).count();
        if exact > 0 {
            return Ok(exact);
        }
        // Fallback: count lines containing all whitespace-separated query tokens
        let toks: Vec<&str> = q_l.split_whitespace().collect();
        if toks.len() <= 1 {
            return Ok(0);
        }
        Ok(hay_l
            .lines()
            .filter(|ln| toks.iter().all(|t| ln.contains(t)))
            .count())
    }
}

fn default_jinrai_palette(dark_mode: bool) -> OmarchyPalette {
    if dark_mode {
        OmarchyPalette {
            name: "Jinrai Dark".to_string(),
            is_dark: true,
            background: "#1a1b26".to_string(),
            panel: "#16161e".to_string(),
            surface: "#24283b".to_string(),
            border: "#3b4261".to_string(),
            selection: "#33467c".to_string(),
            foreground: "#c0caf5".to_string(),
            accent: "#7aa2f7".to_string(),
            muted: "#a9b1d6".to_string(),
            success: "#9ece6a".to_string(),
            warning: "#e0af68".to_string(),
            danger: "#f7768e".to_string(),
        }
    } else {
        OmarchyPalette {
            name: "Jinrai Light".to_string(),
            is_dark: false,
            background: "#f8fafc".to_string(),
            panel: "#f1f5f9".to_string(),
            surface: "#e2e8f0".to_string(),
            border: "#cbd5e1".to_string(),
            selection: "#bfdbfe".to_string(),
            foreground: "#0f172a".to_string(),
            accent: "#2563eb".to_string(),
            muted: "#475569".to_string(),
            success: "#16a34a".to_string(),
            warning: "#d97706".to_string(),
            danger: "#dc2626".to_string(),
        }
    }
}

#[cfg(test)]
fn apply_jinrai_theme(
    dark_mode: bool,
    follow_omarchy: bool,
    font_size: f32,
    window: Option<&mut Window>,
    cx: &mut App,
) {
    apply_jinrai_theme_with_fonts(dark_mode, follow_omarchy, font_size, "", "", window, cx);
}

fn apply_jinrai_theme_with_fonts(
    dark_mode: bool,
    follow_omarchy: bool,
    font_size: f32,
    ui_font: &str,
    mono_font: &str,
    window: Option<&mut Window>,
    cx: &mut App,
) {
    let omarchy = if follow_omarchy {
        load_omarchy_palette().filter(|p| p.is_dark == dark_mode)
    } else {
        None
    };
    let palette = omarchy.unwrap_or_else(|| default_jinrai_palette(dark_mode));
    apply_omarchy_palette(&palette, font_size, ui_font, mono_font, window, cx);
}

fn resolve_installed_font(requested: &str, installed: &[String]) -> Option<String> {
    let req = requested.trim();
    if req.is_empty() {
        return None;
    }
    if installed.is_empty() {
        return Some(req.to_string());
    }
    installed
        .iter()
        .find(|f| f.eq_ignore_ascii_case(req))
        .cloned()
        .or_else(|| {
            let req_l = req.to_ascii_lowercase();
            installed
                .iter()
                .find(|f| f.to_ascii_lowercase().starts_with(&req_l))
                .cloned()
        })
}

fn apply_omarchy_palette(
    palette: &OmarchyPalette,
    font_size: f32,
    ui_font: &str,
    mono_font: &str,
    window: Option<&mut Window>,
    cx: &mut App,
) {
    let mode = if palette.is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, window, cx);
    let installed_fonts = cx.text_system().all_font_names();
    let resolved_ui = resolve_installed_font(ui_font, &installed_fonts);
    let resolved_mono = resolve_installed_font(mono_font, &installed_fonts);

    let theme = Theme::global_mut(cx);
    let base_px = font_size.clamp(10.0, 24.0);
    theme.font_size = px(base_px);
    // Keep Prompt Editor, Vim line numbers, diffs, raw view, and code blocks scaling in lockstep with base font zoom.
    theme.mono_font_size = px((base_px * 0.94).round().clamp(10.0, 24.0));
    if let Some(fam) = resolved_ui {
        theme.font_family = SharedString::from(fam);
    }
    if let Some(fam) = resolved_mono {
        theme.mono_font_family = SharedString::from(fam);
    }

    if let Some(bg) = hex_to_hsla(&palette.background) {
        theme.colors.background = bg;
        theme.colors.popover = bg;
    }
    if let Some(panel) = hex_to_hsla(&palette.panel) {
        theme.colors.sidebar = panel;
        theme.colors.title_bar = panel;
        theme.colors.secondary = panel;
        theme.colors.button_secondary = panel;
    }
    if let Some(surface) = hex_to_hsla(&palette.surface) {
        theme.colors.muted = surface;
        theme.colors.accent = surface;
        theme.colors.list_hover = surface;
        theme.colors.secondary_hover = surface;
        theme.colors.button_secondary_hover = surface;
    }
    if let Some(border) = hex_to_hsla(&palette.border) {
        theme.colors.border = border;
        theme.colors.sidebar_border = border;
        theme.colors.input = border;
    }
    if let Some(fg) = hex_to_hsla(&palette.foreground) {
        theme.colors.foreground = fg;
        theme.colors.popover_foreground = fg;
        theme.colors.sidebar_foreground = fg;
        theme.colors.secondary_foreground = fg;
        theme.colors.accent_foreground = fg;
        theme.colors.button_foreground = fg;
        theme.colors.button_secondary_foreground = fg;
    }
    if let Some(accent) = hex_to_hsla(&palette.accent) {
        let on_accent = if relative_luminance(&palette.accent) > 0.34 {
            hex_to_hsla("#18181b").unwrap()
        } else {
            hex_to_hsla("#fafafa").unwrap()
        };
        let accent_hover = accent.opacity(0.88);
        let accent_active = accent.opacity(0.76);
        theme.colors.primary = accent;
        theme.colors.primary_hover = accent_hover;
        theme.colors.primary_active = accent_active;
        theme.colors.primary_foreground = on_accent;
        theme.colors.button_primary = accent;
        theme.colors.button_primary_hover = accent_hover;
        theme.colors.button_primary_active = accent_active;
        theme.colors.button_primary_foreground = on_accent;
        theme.colors.sidebar_primary = accent;
        theme.colors.sidebar_primary_foreground = on_accent;
        theme.colors.progress_bar = accent;
        theme.colors.ring = accent;
        theme.colors.link = accent;
        theme.colors.link_hover = accent_hover;
        theme.colors.caret = accent;
    }
    if let Some(sel) = hex_to_hsla(&palette.selection) {
        theme.colors.selection = sel.opacity(0.45);
        theme.colors.list_active = sel.opacity(0.35);
    }
    // Keep muted_foreground clearly legible so 0.5-opacity Fish inline ghost text is bright & crisp!
    if let Some(muted) = hex_to_hsla(&palette.muted) {
        theme.colors.muted_foreground = muted;
    }
    if let Some(success) = hex_to_hsla(&palette.success) {
        theme.colors.success = success;
    }
    if let Some(warning) = hex_to_hsla(&palette.warning) {
        theme.colors.warning = warning;
    }
    if let Some(danger) = hex_to_hsla(&palette.danger) {
        theme.colors.danger = danger;
        theme.colors.button_danger = danger;
    }
}

fn merge_session_prompt_history(turns: &[TurnRecord], db_history: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(turns.len() + db_history.len());
    for t in turns {
        if t.role == "user" {
            let trimmed = t.content.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
        }
    }
    for h in db_history {
        let trimmed = h.trim();
        if !trimmed.is_empty() && out.last().map(String::as_str) != Some(trimmed) {
            out.push(trimmed.to_string());
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionSortBy {
    Recent,
    Name,
    Manual,
}

impl SessionSortBy {
    fn from_config_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "name" => Self::Name,
            "manual" => Self::Manual,
            _ => Self::Recent,
        }
    }

    fn as_config_str(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::Name => "name",
            Self::Manual => "manual",
        }
    }
}

fn sort_sessions_vec(sessions: &mut [SessionRecord], by: SessionSortBy, asc: bool) {
    match by {
        SessionSortBy::Recent => sessions.sort_by(|a, b| {
            let ord = a
                .last_accessed_at
                .cmp(&b.last_accessed_at)
                .then_with(|| a.updated_at.cmp(&b.updated_at))
                .then_with(|| b.sort_order.cmp(&a.sort_order));
            if asc { ord } else { ord.reverse() }
        }),
        SessionSortBy::Name => sessions.sort_by(|a, b| {
            let ord = a
                .name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name));
            if asc { ord } else { ord.reverse() }
        }),
        SessionSortBy::Manual => sessions.sort_by(|a, b| {
            a.sort_order
                .cmp(&b.sort_order)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HelpModalKind {
    Shortcuts,
    Vim,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum PickerKind {
    Session,
    Model,
    WorkspaceDoc,
    ComfyWorkflow,
    ComfyAspect,
    ComfySampler,
    ComfyScheduler,
    UiFont,
    MonoFont,
    DocFont,
    TableDelimiter,
    TableWriteQuotes,
}

impl PickerKind {
    fn is_comfy_modal(self) -> bool {
        matches!(
            self,
            Self::ComfyWorkflow | Self::ComfyAspect | Self::ComfySampler | Self::ComfyScheduler
        )
    }

    fn is_font_modal(self) -> bool {
        matches!(self, Self::UiFont | Self::MonoFont | Self::DocFont)
    }

    fn is_modal_picker(self) -> bool {
        self.is_comfy_modal() || self.is_font_modal()
    }

    fn opens_above(self) -> bool {
        matches!(self, Self::Session)
    }

    fn search_placeholder(self) -> &'static str {
        match self {
            Self::Session => "Filter sessions…",
            Self::Model => "Filter Ollama models…",
            Self::WorkspaceDoc => "Filter workspace files…",
            Self::ComfyWorkflow => "Filter ComfyUI workflows…",
            Self::ComfyAspect => "Filter aspect ratios…",
            Self::ComfySampler => "Filter samplers…",
            Self::ComfyScheduler => "Filter schedulers…",
            Self::UiFont => "Filter UI fonts…",
            Self::MonoFont => "Filter monospace / prompt fonts…",
            Self::DocFont => "Filter document / prose fonts…",
            Self::TableDelimiter => "Filter or type any single delimiter…",
            Self::TableWriteQuotes => "Filter quote-on-write policy…",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Session => "Sessions",
            Self::Model => "Ollama Models",
            Self::WorkspaceDoc => "Workspace Files",
            Self::ComfyWorkflow => "ComfyUI Workflow",
            Self::ComfyAspect => "Aspect Ratio",
            Self::ComfySampler => "Sampler",
            Self::ComfyScheduler => "Scheduler",
            Self::UiFont => "UI Font",
            Self::MonoFont => "Prompt / Mono Font",
            Self::DocFont => "Document / Prose Font",
            Self::TableDelimiter => "Delimiter",
            Self::TableWriteQuotes => "Quote on Write",
        }
    }

    fn min_popup_width(self) -> f32 {
        match self {
            Self::Session => 260.0,
            Self::Model => 320.0,
            Self::WorkspaceDoc => 300.0,
            Self::ComfyWorkflow | Self::ComfyAspect => 320.0,
            Self::ComfySampler | Self::ComfyScheduler => 240.0,
            Self::UiFont | Self::MonoFont | Self::DocFont => 320.0,
            Self::TableDelimiter => 220.0,
            Self::TableWriteQuotes => 170.0,
        }
    }
}

fn parse_delim_picker_label(label: &str) -> Option<u8> {
    let t = label.trim();
    match t {
        "Comma (,)" => Some(b','),
        "Tab (\\t)" => Some(b'\t'),
        "Pipe (|)" => Some(b'|'),
        "Semicolon (;)" | "Semi (;)" => Some(b';'),
        "Space ( )" => Some(b' '),
        "Colon (:)" => Some(b':'),
        "Caret (^)" => Some(b'^'),
        "Tilde (~)" => Some(b'~'),
        _ => {
            if let Some(inner) = t.strip_prefix("Custom (").and_then(|s| s.strip_suffix(')')) {
                DelimitedConfig::parse_delimiter(inner)
            } else {
                DelimitedConfig::parse_delimiter(t)
            }
        }
    }
}

fn is_clutter_font_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with('.')
        || lower.contains("awesome")
        || lower.contains("emoji")
        || lower.contains("music")
        || lower.contains("symbol")
        || lower.contains("dingbat")
        || lower.contains("braille")
        || lower == "omarchy"
    {
        return true;
    }
    if (lower.starts_with("noto sans ") || lower.starts_with("noto serif "))
        && !lower.starts_with("noto sans mono")
        && !lower.starts_with("noto sans display")
        && !lower.starts_with("noto serif display")
    {
        return true;
    }
    if lower.starts_with("noto kufi")
        || lower.starts_with("noto naskh")
        || lower.starts_with("noto nastaliq")
        || lower.starts_with("noto rashi")
        || lower.starts_with("noto fangsong")
        || lower.starts_with("noto traditional")
        || lower.starts_with("noto znamenny")
    {
        return true;
    }
    false
}

fn build_curated_font_choices(
    installed: &[String],
    default_label: &str,
    preferred: &[&str],
    current_value: &str,
) -> Vec<SharedString> {
    let mut out = vec![format_default_with_star(default_label)];
    let mut seen = HashSet::<String>::new();

    for pref in preferred {
        if let Some(exact) = resolve_installed_font(pref, installed) {
            let key = exact.to_ascii_lowercase();
            if seen.insert(key) {
                out.push(SharedString::from(exact));
            }
        }
    }

    let cur = current_value.trim();
    if !cur.is_empty() && seen.insert(cur.to_ascii_lowercase()) {
        out.push(SharedString::from(cur.to_string()));
    }

    let mut rest: Vec<String> = installed
        .iter()
        .filter(|n| !is_clutter_font_name(n))
        .filter(|n| !seen.contains(&n.to_ascii_lowercase()))
        .cloned()
        .collect();
    rest.sort_by_key(|s| s.to_ascii_lowercase());
    rest.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    for name in rest {
        if seen.insert(name.to_ascii_lowercase()) {
            out.push(SharedString::from(name));
        }
    }
    out
}

pub struct JinraiApp {
    rt: Arc<tokio::runtime::Runtime>,
    config: JinraiConfig,
    config_path: Option<PathBuf>,
    store: JinraiStore,
    sessions: Vec<SessionRecord>,
    session_sort_by: SessionSortBy,
    session_sort_asc: bool,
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

    // Per-session model parameter overrides & live telemetry
    ctx_override: Option<u32>,
    temp_override: Option<f32>,
    repeat_penalty: Option<f32>,
    gpu_pct: Option<u8>,
    gpu_badge: SharedString,
    gpu_tooltip: SharedString,
    running_model_ctx: Option<u32>,
    last_tok_per_sec: Option<f64>,
    last_prompt_tokens: Option<u64>,

    // Small fixed-preset dropdown states (synced lazily on render when dirty)
    ctx_select: Entity<SelectState<SearchableVec<SharedString>>>,
    temp_select: Entity<SelectState<SearchableVec<SharedString>>>,
    rep_select: Entity<SelectState<SearchableVec<SharedString>>>,
    param_selects_dirty: bool,

    // Unified searchable picker engine (Session Alt+S, Model Alt+M, Workspace Docs Alt+F, ComfyUI searchable dropdowns)
    root_focus_handle: FocusHandle,
    active_picker: Option<PickerKind>,
    picker_search_input: Entity<InputState>,
    picker_all_items: Vec<SharedString>,
    picker_filtered: Vec<SharedString>,
    picker_selected_idx: usize,
    picker_scroll: ScrollHandle,
    picker_trigger_bounds: HashMap<PickerKind, Rc<Cell<Bounds<Pixels>>>>,

    // In-place per-entry edit (Alt+E or [Edit]), per-entry delete confirmation, undoable Ctrl+L prompt clear, collapsible thinking
    editing_turn: Option<(String, i64, usize)>,
    in_place_streaming_turn_id: Option<String>,
    pending_delete_turn: Option<(String, usize, String)>,
    pending_delete_session: Option<(String, String, usize)>,
    edit_saved_draft: String,
    last_cleared_prompt: String,
    thinking_overrides: HashMap<String, bool>,

    // In-Results Find bar (Ctrl+F)
    find_bar_open: bool,
    find_regex: bool,
    find_case: bool,
    find_match_count: usize,
    find_error: Option<SharedString>,

    // Global FTS5 Search overlay (Ctrl+Shift+F)
    global_search_open: bool,
    global_search_all: bool,
    global_search_hits: Vec<SearchHit>,
    global_search_selected_idx: usize,
    global_search_scroll: ScrollHandle,

    // Phase 3A/3B: Prompt History, live `/` slash menu, floating predictive, Spellcheck & Modal Vim
    prompt_history: Vec<String>,
    history_cursor: Option<usize>,
    history_saved_draft: String,
    history_popup_open: bool,
    history_search_input: Entity<InputState>,
    history_matches: Vec<String>,
    history_selected_idx: usize,
    slash_matches: Vec<&'static SlashCommandSpec>,
    slash_selected_idx: usize,
    predictive_popup_open: bool,
    predictive_items: Vec<CompletionItem>,
    predictive_selected_idx: usize,
    ghost_suggestion: Option<CompletionItem>,
    session_vocab: Vec<String>,
    cached_workspace_docs: Vec<String>,
    cached_comfy_images: Vec<String>,
    spell_enabled: bool,
    spell_checker: Arc<Mutex<JinraiSpellChecker>>,
    vim_enabled: bool,
    vim: VimEngine,
    vim_cmd_input: Entity<InputState>,
    vim_undo_stack: Vec<(String, usize)>,
    vim_redo_stack: Vec<(String, usize)>,

    // Offline English Dictionary + Thesaurus (K in Vim Normal / Alt+L anywhere)
    lexicon_db_path: PathBuf,
    lexicon_store: Option<LexiconStore>,
    lexicon_open: bool,
    lexicon_tab_full_def: bool,
    lexicon_register: LexiconRegister,
    lexicon_span: Option<(usize, usize, String)>,
    lexicon_replace_span: bool,
    lexicon_scratch_word: Option<String>,
    lexicon_history: Vec<String>,
    lexicon_search_input: Entity<InputState>,
    lexicon_sentence: String,
    lexicon_entry: Option<LexiconEntry>,
    lexicon_candidates: Vec<LexiconSynonym>,
    lexicon_suggestions: Vec<String>,
    lexicon_selected_idx: usize,
    lexicon_scroll: ScrollHandle,
    lexicon_ai_busy: bool,
    lexicon_ai_picks: Vec<(String, String)>,
    lexicon_ai_note: Option<String>,
    lexicon_install_progress: Option<LexiconProgress>,

    renaming_session: bool,
    busy: bool,
    status_text: SharedString,

    streaming_thinking: String,
    streaming_content: String,
    thinking_started_at: Option<Instant>,
    thinking_finished_elapsed: Option<Duration>,
    thinking_tick: usize,
    cancel_flag: Option<Arc<AtomicBool>>,

    api_input: Entity<InputState>,
    rename_input: Entity<InputState>,
    find_input: Entity<InputState>,
    global_search_input: Entity<InputState>,
    prompt_input: Entity<EditorState>,
    predictive_snapshot: Arc<Mutex<PredictiveSnapshot>>,

    // Active drag state for pixel-accurate resize handles (Sidebar, Doc, Prompt)
    active_resize: Option<(ResizeKind, Point<Pixels>, f32)>,

    // Persistent background-parsed Markdown + rope-backed Raw states (strictly lazy!)
    results_scroll: ScrollHandle,
    results_autoscroll: bool,
    results_last_metrics: Rc<Cell<(f32, f32)>>,
    results_md_images: Entity<TextViewState>,
    results_md_links: Entity<TextViewState>,
    results_raw_state: Entity<TextareaState>,
    results_images_dirty: bool,
    results_links_dirty: bool,
    results_raw_dirty: bool,
    doc_md_state: Entity<TextViewState>,
    doc_raw_state: Entity<TextareaState>,
    doc_raw_dirty: bool,

    // Exact Frame-1 pixel dimensions updated cleanly by resize_handle drags (zero initial stretch!)
    sidebar_width: f32,
    doc_width: f32,
    prompt_height: f32,

    // Phase 4: Per-session Planning Workspace, Inline Approval/Diff & Prompt File-Editor mode
    workspace_dir: Option<PathBuf>,
    workspace_mode: WorkspaceMode,
    workspace_files: Vec<WorkspaceFileEntry>,
    workspace_active_doc: Option<String>,
    ws_panel_open: bool,
    ws_dir_input: Entity<InputState>,
    ws_new_name_input: Entity<InputState>,
    pending_ws_approvals: Vec<PendingWsApproval>,
    pending_ws_idx: usize,
    editing_ws_file: Option<String>,
    ws_edit_saved_draft: String,
    ws_edit_original_content: String,
    manuscript_stats: Option<ManuscriptStats>,
    manuscript_baseline_words: Option<(PathBuf, usize)>,
    manuscript_style_register: Option<LexiconRegister>,
    workspace_target_words: Option<usize>,

    // Phase 9: High-Performance CSV / TSV / Excel Table Engine & Windowed Grid
    active_table: Option<LoadedWorkbook>,
    active_table_sheet: usize,
    active_table_selected_col: Option<usize>,
    active_table_page: usize,
    active_table_loading: bool,
    active_table_load_seq: u64,
    table_delim_configs: HashMap<String, DelimitedConfig>,
    table_scroll: ScrollHandle,

    // Phase 5: Private LAN ComfyUI Diffusion & Online Web/Photo Search
    comfy_modal_open: bool,
    comfy_workflows_dir: Option<PathBuf>,
    comfy_workflows: Vec<ComfyWorkflowSummary>,
    comfy_active_workflow: Option<String>,
    comfy_server_info: ComfyServerInfo,
    comfy_conn_status: SharedString,
    comfy_progress: Option<ComfyProgress>,
    comfy_url_input: Entity<InputState>,
    comfy_out_input: Entity<InputState>,
    comfy_max_mp_input: Entity<InputState>,
    comfy_mp_select: Entity<SelectState<SearchableVec<SharedString>>>,
    comfy_batch_select: Entity<SelectState<SearchableVec<SharedString>>>,
    comfy_thumb_select: Entity<SelectState<SearchableVec<SharedString>>>,
    comfy_steps_select: Entity<SelectState<SearchableVec<SharedString>>>,
    comfy_cfg_select: Entity<SelectState<SearchableVec<SharedString>>>,
    comfy_params_dirty: bool,

    // Phase 6: Bundled & User Skills Manager (Alt+K), Typography (/font) + Floating Help Modals (Ctrl+/, Vim ?)
    skills_modal_open: bool,
    font_modal_open: bool,
    installed_fonts: Vec<String>,
    discovered_skills: Vec<SkillEntry>,
    manual_skills: Vec<String>,
    help_modal: Option<HelpModalKind>,

    // Focus / Zen Writing Mode (Ctrl+Shift+Z / F11) & Floating Inline AI Command Drawer (Ctrl+I)
    zen_mode: bool,
    zen_preview_open: bool,
    zen_auto_opened_doc: bool,
    ai_drawer_open: bool,
    ai_drawer_input: Entity<InputState>,
    ai_drawer_reply_raw: String,
    ai_drawer_md_state: Entity<TextViewState>,
    ai_drawer_scroll: ScrollHandle,
    ai_drawer_busy: bool,
    ai_drawer_cancel: Option<Arc<AtomicBool>>,

    thumbs_dir: Option<PathBuf>,
    brand_logo: Arc<Image>,
    cached_transcript_raw: String,
    doc_title: SharedString,
    doc_content: SharedString,
    _subscriptions: Vec<Subscription>,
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
        let mut sessions = store
            .list_sessions()
            .unwrap_or_else(|_| vec![default_sess.clone()]);
        let session_sort_by = SessionSortBy::from_config_str(&config.ui.session_sort);
        let session_sort_asc = config.ui.session_sort_asc;
        // Always open the most recently accessed session on launch (falling back to sort_order ASC
        // when no session has been explicitly accessed yet).
        let active_session_id = sessions
            .iter()
            .max_by(|a, b| {
                a.last_accessed_at
                    .cmp(&b.last_accessed_at)
                    .then_with(|| b.sort_order.cmp(&a.sort_order))
            })
            .map(|s| s.id.clone())
            .unwrap_or(default_sess.id);
        sort_sessions_vec(&mut sessions, session_sort_by, session_sort_asc);
        let active = sessions
            .iter()
            .find(|s| s.id == active_session_id)
            .cloned()
            .unwrap();
        let turns = store.list_turns(&active_session_id).unwrap_or_default();

        let api_base = if !active.api_base.is_empty() {
            active.api_base.clone()
        } else if !config.ollama.default_url.is_empty() {
            config.ollama.default_url.clone()
        } else {
            DEFAULT_OLLAMA_URL.to_string()
        };

        let api_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("http://localhost:11434")
                .default_value(api_base.clone())
        });
        let rename_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("New session name…"));
        let find_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Find in Results…"));
        let global_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search across all sessions (FTS5)…")
        });
        let history_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Reverse search prompt history (Ctrl+R)…")
        });
        let init_ws_dir_str = active.workspace_dir.clone().unwrap_or_default();
        let ws_dir_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("~/Documents/planning-workspace")
                .default_value(init_ws_dir_str)
        });
        let ws_new_name_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("New empty file (e.g. notes/plan.md) — Enter to create…")
        });
        let picker_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Type to filter…"));
        let vim_cmd_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("w, q, wq, s/old/new/g, set spell, help…")
        });
        let lexicon_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Look up any word… (Enter)")
        });
        let ai_drawer_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Ask Ollama, edit prose, /radar, /summarize, /continuity… (Enter to run)")
        });
        let ai_drawer_md_state = cx.new(|cx| TextViewState::markdown("", cx));
        let mut picker_trigger_bounds = HashMap::new();
        for kind in [
            PickerKind::Session,
            PickerKind::Model,
            PickerKind::WorkspaceDoc,
            PickerKind::ComfyWorkflow,
            PickerKind::ComfyAspect,
            PickerKind::ComfySampler,
            PickerKind::ComfyScheduler,
            PickerKind::UiFont,
            PickerKind::MonoFont,
            PickerKind::DocFont,
            PickerKind::TableDelimiter,
            PickerKind::TableWriteQuotes,
        ] {
            picker_trigger_bounds.insert(kind, Rc::new(Cell::new(Bounds::default())));
        }
        let comfy_workflows_dir = default_comfy_workflows_dir().ok();
        let comfy_workflows = comfy_workflows_dir
            .as_deref()
            .map(list_comfy_workflows)
            .unwrap_or_default();
        let comfy_active_workflow = active
            .comfy_workflow
            .clone()
            .filter(|w| !w.trim().is_empty())
            .or_else(|| {
                resolve_comfy_workflow(&comfy_workflows, "").map(|w| w.stem)
            });
        let init_comfy_url = config.comfyui.url.clone();
        let comfy_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("http://127.0.0.1:8188")
                .default_value(init_comfy_url)
        });
        let init_comfy_out = config.comfyui.output_dir.clone();
        let comfy_out_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("~/Pictures/jinrai")
                .default_value(init_comfy_out)
        });
        let init_max_mp = format!("{:.1}", config.comfyui.max_mp);
        let comfy_max_mp_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("3.0")
                .default_value(init_max_mp)
        });
        let init_wf_summary = resolve_comfy_workflow(
            &comfy_workflows,
            comfy_active_workflow.as_deref().unwrap_or(""),
        );
        let mut mp_items: Vec<SharedString> =
            vec![comfy_default_mp_label(init_wf_summary.as_ref())];
        mp_items.extend(COMFY_MP_PRESETS.iter().map(|s| SharedString::from(*s)));
        let mp_idx = config
            .comfyui
            .megapixels
            .and_then(|v| {
                mp_items
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, s)| s.parse::<f32>().ok().is_some_and(|p| (p - v).abs() < 0.02))
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        let comfy_mp_select = cx.new(|cx| {
            SelectState::new(SearchableVec::new(mp_items), Some(IndexPath::new(mp_idx)), window, cx)
        });
        let batch_items: Vec<SharedString> = ["1", "2", "3", "4"]
            .iter()
            .map(|s| SharedString::from(*s))
            .collect();
        let batch_idx = (config.comfyui.batch_count.clamp(1, 4) - 1) as usize;
        let comfy_batch_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(batch_items),
                Some(IndexPath::new(batch_idx)),
                window,
                cx,
            )
        });
        let thumb_items: Vec<SharedString> = ["224", "320", "400", "512", "640", "768"]
            .iter()
            .map(|s| SharedString::from(*s))
            .collect();
        let thumb_idx = thumb_items
            .iter()
            .position(|s| s.parse::<u32>().ok() == Some(config.comfyui.thumb_px))
            .unwrap_or(1);
        let comfy_thumb_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(thumb_items),
                Some(IndexPath::new(thumb_idx)),
                window,
                cx,
            )
        });
        let mut steps_items: Vec<SharedString> =
            vec![comfy_default_steps_label(init_wf_summary.as_ref())];
        steps_items.extend(COMFY_STEPS_PRESETS.iter().map(|s| SharedString::from(*s)));
        let steps_idx = config
            .comfyui
            .steps
            .and_then(|v| {
                steps_items
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, s)| s.parse::<u32>().ok() == Some(v))
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        let comfy_steps_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(steps_items),
                Some(IndexPath::new(steps_idx)),
                window,
                cx,
            )
        });
        let mut cfg_items: Vec<SharedString> =
            vec![comfy_default_cfg_label(init_wf_summary.as_ref())];
        cfg_items.extend(COMFY_CFG_PRESETS.iter().map(|s| SharedString::from(*s)));
        let cfg_idx = config
            .comfyui
            .cfg
            .and_then(|v| {
                cfg_items
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, s)| s.parse::<f32>().ok().is_some_and(|p| (p - v).abs() < 0.05))
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        let comfy_cfg_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(cfg_items),
                Some(IndexPath::new(cfg_idx)),
                window,
                cx,
            )
        });
        let workspace_dir = active
            .workspace_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let workspace_mode = if active.workspace_mode.eq_ignore_ascii_case("yolo") {
            WorkspaceMode::Yolo
        } else {
            WorkspaceMode::Approval
        };
        let workspace_active_doc = active.workspace_active_doc.clone();
        let db_prompt_history = store
            .list_prompt_history(&active_session_id, 200)
            .unwrap_or_default();
        let prompt_history = merge_session_prompt_history(&turns, &db_prompt_history);
        let session_vocab = extract_session_vocab(&turns, &prompt_history, 300);
        let predictive_snapshot = Arc::new(Mutex::new(PredictiveSnapshot::default()));
        let provider_snap = predictive_snapshot.clone();
        let spell_enabled = config.editor.spellcheck;
        let vim_enabled = config.editor.vim_mode;
        let spell_checker = Arc::new(Mutex::new(JinraiSpellChecker::load_default()));
        let spell_for_ed = spell_checker.clone();
        let spell_for_comp = spell_checker.clone();
        let prompt_input = cx.new(|cx| {
            let mut ed = EditorState::new(window, cx)
                .placeholder("Type a prompt… (Ctrl+Enter to send • Tab accepts ghost predict)")
                .line_number(vim_enabled)
                .soft_wrap(true)
                .searchable(false)
                .auto_close(false)
                .smart_indent(false)
                .indent_with_tab(false);
            ed.lsp_mut().completion_provider = Some(Rc::new(JinraiCompletionProvider {
                snapshot: provider_snap,
                spell_checker: spell_for_comp,
            }));
            if spell_enabled {
                ed = ed.spell_checker(GpuSpellChecker {
                    inner: spell_for_ed,
                });
            }
            ed
        });
        let ctx_items: Vec<SharedString> = CTX_PRESETS
            .iter()
            .map(|&v| ctx_to_label(v, None))
            .collect();
        let ctx_idx = CTX_PRESETS
            .iter()
            .position(|&p| p == active.ctx_override)
            .unwrap_or(0);
        let ctx_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(ctx_items),
                Some(IndexPath::new(ctx_idx)),
                window,
                cx,
            )
        });
        let temp_items: Vec<SharedString> = TEMP_PRESETS.iter().map(|&v| temp_to_label(v)).collect();
        let temp_idx = TEMP_PRESETS
            .iter()
            .position(|&p| match (p, active.temp_override) {
                (None, None) => true,
                (Some(a), Some(b)) => (a - b).abs() < 0.01,
                _ => false,
            })
            .unwrap_or(0);
        let temp_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(temp_items),
                Some(IndexPath::new(temp_idx)),
                window,
                cx,
            )
        });
        let rep_items: Vec<SharedString> = REP_PRESETS.iter().map(|&v| rep_to_label(v)).collect();
        let rep_idx = REP_PRESETS
            .iter()
            .position(|&p| match (p, active.repeat_penalty) {
                (None, None) => true,
                (Some(a), Some(b)) => (a - b).abs() < 0.01,
                _ => false,
            })
            .unwrap_or(0);
        let rep_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(rep_items),
                Some(IndexPath::new(rep_idx)),
                window,
                cx,
            )
        });
        let results_md_images = cx.new(|cx| TextViewState::markdown("", cx));
        let results_md_links = cx.new(|cx| TextViewState::markdown("", cx));
        let results_raw_state = cx.new(|cx| TextareaState::new(window, cx).soft_wrap(true));
        let doc_md_state = cx.new(|cx| TextViewState::markdown(DEFAULT_WELCOME_DOC, cx));
        let doc_raw_state = cx.new(|cx| TextareaState::new(window, cx).soft_wrap(true));
        let discovered_skills = discover_user_skills();
        let manual_skills = active.manual_skills.clone();
        let thumbs_dir = default_thumbs_cache_dir().ok();
        let brand_logo = Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../../assets/jinrai-64.png").to_vec(),
        ));

        let mut subs = Vec::new();
        subs.push(cx.subscribe_in(
            &api_input,
            window,
            |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } => {
                    this.save_api_base(true, window, cx);
                }
                InputEvent::Blur => {
                    let cur = this
                        .api_input
                        .read(cx)
                        .value()
                        .trim()
                        .trim_end_matches('/')
                        .to_string();
                    if !cur.is_empty() && cur != this.api_base {
                        this.save_api_base(true, window, cx);
                    }
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &rename_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.commit_rename_session(window, cx);
                }
            },
        ));
        subs.push(cx.subscribe(
            &find_input,
            |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. }) {
                    this.recompute_find_matches(cx);
                }
            },
        ));
        subs.push(cx.subscribe(
            &global_search_input,
            |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.recompute_global_search(cx);
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &history_search_input,
            window,
            |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => this.recompute_history_matches(cx),
                InputEvent::PressEnter { .. } => this.accept_selected_history(window, cx),
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &ws_dir_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.attach_workspace_from_input(window, cx);
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &ws_new_name_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.create_ws_file_from_input(window, cx);
                }
            },
        ));
        subs.push(cx.subscribe(
            &picker_search_input,
            |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.recompute_picker_matches(cx);
                }
            },
        ));
        subs.push(cx.subscribe(
            &vim_cmd_input,
            |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.vim.cmdline = this.vim_cmd_input.read(cx).value().to_string();
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &ai_drawer_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.submit_ai_drawer(window, cx);
                }
            },
        ));
        subs.push(cx.observe(&results_md_images, |this, _, cx| {
            if this.results_autoscroll {
                this.results_scroll.scroll_to_bottom();
                cx.notify();
            }
        }));
        subs.push(cx.observe(&results_md_links, |this, _, cx| {
            if this.results_autoscroll {
                this.results_scroll.scroll_to_bottom();
                cx.notify();
            }
        }));
        subs.push(cx.subscribe_in(
            &comfy_url_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. }) {
                    let url = this.comfy_url_input.read(cx).value().trim().to_string();
                    if !url.is_empty() {
                        this.config.comfyui.url = url;
                        if matches!(ev, InputEvent::PressEnter { .. }) {
                            this.persist_config();
                            this.test_comfy_connection(window, cx);
                        }
                    }
                }
            },
        ));
        subs.push(cx.subscribe(
            &comfy_max_mp_input,
            |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. })
                    && let Ok(val) = this.comfy_max_mp_input.read(cx).value().trim().parse::<f32>()
                {
                    this.config.comfyui.max_mp = val.clamp(0.5, 16.0);
                    this.persist_config();
                }
            },
        ));
        subs.push(cx.subscribe(
            &comfy_mp_select,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    let s = chosen.as_ref().trim();
                    this.config.comfyui.megapixels = if is_auto_dropdown_label(s) {
                        None
                    } else {
                        s.parse::<f32>().ok().map(|v| v.clamp(0.25, 16.0))
                    };
                    this.persist_config();
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe(
            &comfy_batch_select,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev
                    && let Ok(n) = chosen.as_ref().trim().parse::<u8>()
                {
                    this.config.comfyui.batch_count = n.clamp(1, 4);
                    this.persist_config();
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe(
            &comfy_thumb_select,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev
                    && let Ok(px_v) = chosen.as_ref().trim().parse::<u32>()
                {
                    this.config.comfyui.thumb_px = px_v.clamp(120, 1200);
                    this.persist_config();
                    this.sync_results_views(None, cx);
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe(
            &comfy_steps_select,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    let s = chosen.as_ref().trim();
                    this.config.comfyui.steps = if is_auto_dropdown_label(s) {
                        None
                    } else {
                        s.parse::<u32>().ok()
                    };
                    this.persist_config();
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe(
            &comfy_cfg_select,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    let s = chosen.as_ref().trim();
                    this.config.comfyui.cfg = if is_auto_dropdown_label(s) {
                        None
                    } else {
                        s.parse::<f32>().ok()
                    };
                    this.persist_config();
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe(
            &prompt_input,
            |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.on_prompt_changed(cx);
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &ctx_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    this.ctx_override = parse_ctx_label(chosen.as_ref());
                    this.persist_model_params();
                    this.status_text = SharedString::from(match this.ctx_override {
                        Some(c) => format!("Context size: {c} — saved"),
                        None => "Context size: Auto (✦) — saved".to_string(),
                    });
                    this.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &temp_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    this.temp_override = parse_temp_label(chosen.as_ref());
                    this.persist_model_params();
                    this.status_text = SharedString::from(match this.temp_override {
                        Some(t) => format!("Temperature: {t:.1} — saved"),
                        None => "Temperature: Auto (✦) — saved".to_string(),
                    });
                    this.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &rep_select,
            window,
            |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = ev {
                    this.repeat_penalty = parse_rep_label(chosen.as_ref());
                    this.persist_model_params();
                    this.status_text = SharedString::from(match this.repeat_penalty {
                        Some(r) => format!("Repeat penalty: {} — saved", rep_to_label(Some(r))),
                        None => "Repeat penalty: Auto (✦) — saved".to_string(),
                    });
                    this.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.notify();
                }
            },
        ));

        let dark_mode = if config.ui.follow_omarchy_theme {
            load_omarchy_palette()
                .map(|p| p.is_dark)
                .unwrap_or_else(|| !config.ui.theme_mode.eq_ignore_ascii_case("light"))
        } else {
            !config.ui.theme_mode.eq_ignore_ascii_case("light")
        };
        let sidebar_open = active.sidebar_open.unwrap_or(config.ui.sidebar_open);
        let markdown_formatted = config.ui.markdown_formatted;
        let brief_mode = config.ui.brief_mode;
        let sidebar_width = active
            .sidebar_width
            .unwrap_or(config.ui.sidebar_width)
            .clamp(160.0, 380.0);
        let doc_width = active
            .doc_width
            .unwrap_or(config.ui.doc_column_width)
            .clamp(260.0, 920.0);
        let prompt_height = active
            .prompt_height
            .unwrap_or(config.ui.prompt_height)
            .clamp(120.0, 560.0);

        let mut app = Self {
            rt,
            config,
            config_path,
            store,
            sessions,
            session_sort_by,
            session_sort_asc,
            active_session_id,
            turns,
            models: Vec::new(),
            selected_model: active.model.clone(),
            api_base,
            sidebar_open,
            doc_col_open: active.workspace_pane_open,
            dark_mode,
            markdown_formatted,
            brief_mode,
            images_enabled: active.images,
            thinking_enabled: active.thinking,
            diffusion_enabled: active.comfy_enabled,
            online_enabled: active.online,
            ctx_override: active.ctx_override,
            temp_override: active.temp_override,
            repeat_penalty: active.repeat_penalty,
            gpu_pct: None,
            gpu_badge: SharedString::from("GPU --"),
            gpu_tooltip: SharedString::from("No model loaded in Ollama — click to refresh (/api/ps)"),
            running_model_ctx: None,
            last_tok_per_sec: None,
            last_prompt_tokens: None,
            ctx_select,
            temp_select,
            rep_select,
            param_selects_dirty: false,
            root_focus_handle: cx.focus_handle(),
            active_picker: None,
            picker_search_input,
            picker_all_items: Vec::new(),
            picker_filtered: Vec::new(),
            picker_selected_idx: 0,
            picker_scroll: ScrollHandle::new(),
            picker_trigger_bounds,
            editing_turn: None,
            in_place_streaming_turn_id: None,
            pending_delete_turn: None,
            pending_delete_session: None,
            edit_saved_draft: String::new(),
            last_cleared_prompt: String::new(),
            thinking_overrides: HashMap::new(),
            find_bar_open: false,
            find_regex: false,
            find_case: false,
            find_match_count: 0,
            find_error: None,
            global_search_open: false,
            global_search_all: false,
            global_search_hits: Vec::new(),
            global_search_selected_idx: 0,
            global_search_scroll: ScrollHandle::new(),
            prompt_history,
            history_cursor: None,
            history_saved_draft: String::new(),
            history_popup_open: false,
            history_search_input,
            history_matches: Vec::new(),
            history_selected_idx: 0,
            slash_matches: Vec::new(),
            slash_selected_idx: 0,
            predictive_popup_open: false,
            predictive_items: Vec::new(),
            predictive_selected_idx: 0,
            ghost_suggestion: None,
            session_vocab,
            cached_workspace_docs: Vec::new(),
            cached_comfy_images: Vec::new(),
            spell_enabled,
            spell_checker,
            vim_enabled,
            vim: VimEngine::default(),
            vim_cmd_input,
            vim_undo_stack: Vec::new(),
            vim_redo_stack: Vec::new(),
            lexicon_db_path: default_lexicon_db_path()
                .unwrap_or_else(|_| PathBuf::from("lexicon.db")),
            lexicon_store: None,
            lexicon_open: false,
            lexicon_tab_full_def: false,
            lexicon_register: LexiconRegister::Prose,
            lexicon_span: None,
            lexicon_replace_span: false,
            lexicon_scratch_word: None,
            lexicon_history: Vec::new(),
            lexicon_search_input,
            lexicon_sentence: String::new(),
            lexicon_entry: None,
            lexicon_candidates: Vec::new(),
            lexicon_suggestions: Vec::new(),
            lexicon_selected_idx: 0,
            lexicon_scroll: ScrollHandle::new(),
            lexicon_ai_busy: false,
            lexicon_ai_picks: Vec::new(),
            lexicon_ai_note: None,
            lexicon_install_progress: None,
            renaming_session: false,
            busy: false,
            status_text: SharedString::from("Ready — local & private"),
            streaming_thinking: String::new(),
            streaming_content: String::new(),
            thinking_started_at: None,
            thinking_finished_elapsed: None,
            thinking_tick: 0,
            cancel_flag: None,
            api_input,
            rename_input,
            find_input,
            global_search_input,
            prompt_input,
            predictive_snapshot,
            active_resize: None,
            results_scroll: ScrollHandle::new(),
            results_autoscroll: true,
            results_last_metrics: Rc::new(Cell::new((0.0, 0.0))),
            results_md_images,
            results_md_links,
            results_raw_state,
            results_images_dirty: true,
            results_links_dirty: true,
            results_raw_dirty: true,
            doc_md_state,
            doc_raw_state,
            doc_raw_dirty: true,
            sidebar_width,
            doc_width,
            prompt_height,
            workspace_dir,
            workspace_mode,
            workspace_files: Vec::new(),
            workspace_active_doc,
            ws_panel_open: false,
            ws_dir_input,
            ws_new_name_input,
            pending_ws_approvals: Vec::new(),
            pending_ws_idx: 0,
            editing_ws_file: None,
            ws_edit_saved_draft: String::new(),
            ws_edit_original_content: String::new(),
            manuscript_stats: None,
            manuscript_baseline_words: None,
            manuscript_style_register: None,
            workspace_target_words: None,
            active_table: None,
            active_table_sheet: 0,
            active_table_selected_col: None,
            active_table_page: 0,
            active_table_loading: false,
            active_table_load_seq: 0,
            table_delim_configs: HashMap::new(),
            table_scroll: ScrollHandle::new(),
            comfy_modal_open: false,
            comfy_workflows_dir,
            comfy_workflows,
            comfy_active_workflow,
            comfy_server_info: ComfyServerInfo::default(),
            comfy_conn_status: SharedString::default(),
            comfy_progress: None,
            comfy_url_input,
            comfy_out_input,
            comfy_max_mp_input,
            comfy_mp_select,
            comfy_batch_select,
            comfy_thumb_select,
            comfy_steps_select,
            comfy_cfg_select,
            comfy_params_dirty: false,
            skills_modal_open: false,
            font_modal_open: false,
            installed_fonts: Vec::new(),
            discovered_skills,
            manual_skills,
            help_modal: None,
            zen_mode: false,
            zen_preview_open: false,
            zen_auto_opened_doc: false,
            ai_drawer_open: false,
            ai_drawer_input,
            ai_drawer_reply_raw: String::new(),
            ai_drawer_md_state,
            ai_drawer_scroll: ScrollHandle::new(),
            ai_drawer_busy: false,
            ai_drawer_cancel: None,
            thumbs_dir,
            brand_logo,
            cached_transcript_raw: String::new(),
            doc_title: SharedString::from("shortcuts.md"),
            doc_content: SharedString::from(DEFAULT_WELCOME_DOC),
            _subscriptions: subs,
        };

        app.refresh_workspace_files();
        app.ensure_lexicon_loaded();
        if let Some(rel) = app.workspace_active_doc.clone() {
            app.restore_workspace_doc(&rel, Some(window), cx);
        }
        app.refresh_predictive_sources();
        app.sync_results_views(Some(window), cx);
        app.results_scroll.scroll_to_bottom();
        app.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
        if auto_fetch_models {
            app.refresh_models(cx);
            app.refresh_gpu_telemetry(cx);
        }
        app
    }

    /// Rebuilds the cached transcript text and updates ONLY the currently visible view.
    /// Alternate views (Raw, Images OFF) stay dirty and sync lazily on first toggle (0 ms idle cost!).
    fn sync_results_views(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let raw_md = self.build_transcript_markdown();
        self.cached_transcript_raw = raw_md;
        self.results_images_dirty = true;
        self.results_links_dirty = true;
        self.results_raw_dirty = true;
        self.ensure_active_results_view_synced(window, cx);
        if self.markdown_formatted && self.images_enabled {
            let md_snapshot = self.cached_transcript_raw.clone();
            self.prewarm_session_thumbnails(&md_snapshot, cx);
        }
    }

    fn ensure_active_results_view_synced(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if !self.markdown_formatted {
            if self.results_raw_dirty
                && let Some(win) = window
            {
                let raw = self.cached_transcript_raw.clone();
                self.results_raw_state.update(cx, |st, cx| {
                    st.set_value(raw, win, cx);
                });
                self.results_raw_dirty = false;
            }
            return;
        }
        if self.images_enabled {
            if self.results_images_dirty {
                let raw = self.cached_transcript_raw.clone();
                self.results_md_images.update(cx, |st, cx| {
                    st.set_text(&raw, cx);
                });
                self.results_images_dirty = false;
            }
        } else if self.results_links_dirty {
            let links = strip_markdown_images_to_links(&self.cached_transcript_raw);
            self.results_md_links.update(cx, |st, cx| {
                st.set_text(&links, cx);
            });
            self.results_links_dirty = false;
        }
    }

    fn sync_doc_views(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let content = self.doc_content.to_string();
        self.doc_md_state.update(cx, |st, cx| {
            st.set_text(&content, cx);
        });
        self.doc_raw_dirty = true;
        if !self.markdown_formatted
            && let Some(win) = window
        {
            self.doc_raw_state.update(cx, |st, cx| {
                st.set_value(content, win, cx);
            });
            self.doc_raw_dirty = false;
        }
    }

    /// Pre-generates resized disk thumbnails off the UI thread so full-res ComfyUI PNGs never hitch GPUI.
    fn prewarm_session_thumbnails(&self, markdown: &str, cx: &mut Context<Self>) {
        let Some(cache_dir) = self.thumbs_dir.clone() else {
            return;
        };
        let thumb_px = self.config.comfyui.thumb_px;
        let missing: Vec<PathBuf> = extract_local_file_paths(markdown)
            .into_iter()
            .filter(|p| p.is_file() && lookup_cached_thumbnail(p, &cache_dir, thumb_px).is_none())
            .collect();
        if missing.is_empty() {
            return;
        }
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let generated = rt
                .spawn_blocking(move || {
                    let mut count = 0usize;
                    for src in missing {
                        if ensure_thumbnail(&src, &cache_dir, thumb_px).is_ok() {
                            count += 1;
                        }
                    }
                    count
                })
                .await
                .unwrap_or(0);
            if generated > 0 {
                let _ = this.update(cx, |_app, cx| {
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn active_session_name(&self) -> String {
        self.sessions
            .iter()
            .find(|s| s.id == self.active_session_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "Default".to_string())
    }

    fn persist_config(&mut self) {
        self.config.ollama.default_url = self.api_base.clone();
        self.config.ui.theme_mode = if self.dark_mode {
            "dark".to_string()
        } else {
            "light".to_string()
        };
        self.config.ui.markdown_formatted = self.markdown_formatted;
        self.config.ui.brief_mode = self.brief_mode;
        self.config.ui.show_images = self.images_enabled;
        self.config.editor.spellcheck = self.spell_enabled;
        self.config.editor.vim_mode = self.vim_enabled;
        if let Some(path) = &self.config_path {
            let _ = self.config.save(path);
        }
    }

    fn persist_session_layout(&mut self) {
        let _ = self.store.update_session_layout(
            &self.active_session_id,
            self.sidebar_open,
            self.sidebar_width,
            self.doc_col_open,
            self.doc_width,
            self.prompt_height,
        );
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.sidebar_open = Some(self.sidebar_open);
            s.sidebar_width = Some(self.sidebar_width);
            s.workspace_pane_open = self.doc_col_open;
            s.doc_width = Some(self.doc_width);
            s.prompt_height = Some(self.prompt_height);
        }
    }

    fn apply_session_layout(&mut self, sess: &SessionRecord) {
        self.sidebar_open = sess.sidebar_open.unwrap_or(self.config.ui.sidebar_open);
        self.sidebar_width = sess
            .sidebar_width
            .unwrap_or(self.config.ui.sidebar_width)
            .clamp(160.0, 380.0);
        self.doc_col_open = sess.workspace_pane_open;
        self.doc_width = sess
            .doc_width
            .unwrap_or(self.config.ui.doc_column_width)
            .clamp(260.0, 920.0);
        self.prompt_height = sess
            .prompt_height
            .unwrap_or(self.config.ui.prompt_height)
            .clamp(120.0, 560.0);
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

    fn persist_model_params(&mut self) {
        let _ = self.store.update_session_model_params(
            &self.active_session_id,
            self.ctx_override,
            self.temp_override,
            self.repeat_penalty,
        );
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.ctx_override = self.ctx_override;
            s.temp_override = self.temp_override;
            s.repeat_penalty = self.repeat_penalty;
        }
    }

    /// Tracks manual scroll-up vs scroll-down-to-bottom on Results and keeps the viewport pinned
    /// to the most recent prompt, streaming token, or newly decoded ComfyUI image when autoscroll is active.
    fn sync_results_scroll_state(&mut self) {
        let cur_off_y: f32 = self.results_scroll.offset().y.into();
        let cur_max_y: f32 = self.results_scroll.max_offset().y.into();
        let (prev_off_y, prev_max_y) = self.results_last_metrics.get();

        if cur_max_y <= 1.0 {
            self.results_autoscroll = true;
        } else if self.results_autoscroll {
            // Detect manual upward scroll (e.g., scrollbar thumb drag upward).
            // Content growth only increases `max_y` and never pushes `offset.y` upward.
            if cur_off_y > prev_off_y + 2.0 && cur_max_y >= prev_max_y - 2.0 {
                self.results_autoscroll = false;
            }
        } else {
            // In manual scroll mode: if user scrolled/dragged back down to the bottom, re-engage autoscroll!
            let dist_from_bottom = cur_max_y + cur_off_y;
            if dist_from_bottom <= 16.0 && cur_off_y < prev_off_y - 0.5 {
                self.results_autoscroll = true;
            }
        }

        if self.results_autoscroll {
            self.results_scroll.scroll_to_bottom();
        }
    }

    fn jump_results_to_bottom(&mut self, cx: &mut Context<Self>) {
        self.results_autoscroll = true;
        self.results_scroll.scroll_to_bottom();
        cx.notify();
    }

    fn sync_model_bar_selects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.param_selects_dirty {
            let ctx_items: Vec<SharedString> = CTX_PRESETS
                .iter()
                .map(|&v| ctx_to_label(v, self.running_model_ctx))
                .collect();
            let ctx_idx = CTX_PRESETS
                .iter()
                .position(|&p| p == self.ctx_override)
                .unwrap_or(0);
            let temp_lbl = temp_to_label(self.temp_override);
            let rep_lbl = rep_to_label(self.repeat_penalty);
            self.ctx_select.update(cx, |sel, cx| {
                sel.set_items(SearchableVec::new(ctx_items), window, cx);
                sel.set_selected_index(Some(IndexPath::new(ctx_idx)), window, cx);
            });
            self.temp_select
                .update(cx, |sel, cx| sel.set_selected_value(&temp_lbl, window, cx));
            self.rep_select
                .update(cx, |sel, cx| sel.set_selected_value(&rep_lbl, window, cx));
            self.param_selects_dirty = false;
        }
        if self.comfy_params_dirty {
            self.sync_comfy_param_selects(window, cx);
            self.comfy_params_dirty = false;
        }
    }

    fn cycle_ctx(&mut self, cx: &mut Context<Self>) {
        let cur = CTX_PRESETS
            .iter()
            .position(|&p| p == self.ctx_override)
            .unwrap_or(0);
        self.ctx_override = CTX_PRESETS[(cur + 1) % CTX_PRESETS.len()];
        self.param_selects_dirty = true;
        self.persist_model_params();
        self.status_text = SharedString::from(match self.ctx_override {
            Some(c) => format!("Context size: {c} — saved"),
            None => "Context size: Auto (✦) — saved".to_string(),
        });
        cx.notify();
    }

    fn reset_ctx(&mut self, cx: &mut Context<Self>) {
        self.ctx_override = None;
        self.param_selects_dirty = true;
        self.persist_model_params();
        self.status_text = SharedString::from("Context size reset to Auto (✦)");
        cx.notify();
    }

    fn cycle_temp(&mut self, cx: &mut Context<Self>) {
        let cur = TEMP_PRESETS
            .iter()
            .position(|&p| match (p, self.temp_override) {
                (None, None) => true,
                (Some(a), Some(b)) => (a - b).abs() < 0.01,
                _ => false,
            })
            .unwrap_or(0);
        self.temp_override = TEMP_PRESETS[(cur + 1) % TEMP_PRESETS.len()];
        self.param_selects_dirty = true;
        self.persist_model_params();
        self.status_text = SharedString::from(match self.temp_override {
            Some(t) => format!("Temperature: {t:.1} — saved"),
            None => "Temperature: Auto (✦) — saved".to_string(),
        });
        cx.notify();
    }

    fn reset_temp(&mut self, cx: &mut Context<Self>) {
        self.temp_override = None;
        self.param_selects_dirty = true;
        self.persist_model_params();
        self.status_text = SharedString::from("Temperature reset to Auto (✦)");
        cx.notify();
    }

    fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        let cur = REP_PRESETS
            .iter()
            .position(|&p| match (p, self.repeat_penalty) {
                (None, None) => true,
                (Some(a), Some(b)) => (a - b).abs() < 0.01,
                _ => false,
            })
            .unwrap_or(0);
        self.repeat_penalty = REP_PRESETS[(cur + 1) % REP_PRESETS.len()];
        self.param_selects_dirty = true;
        self.persist_model_params();
        self.status_text = SharedString::from(match self.repeat_penalty {
            Some(r) => format!("Repeat penalty: {} — saved", rep_to_label(Some(r))),
            None => "Repeat penalty: Auto (✦) — saved".to_string(),
        });
        cx.notify();
    }

    fn reset_repeat(&mut self, cx: &mut Context<Self>) {
        self.repeat_penalty = None;
        self.param_selects_dirty = true;
        self.persist_model_params();
        self.status_text = SharedString::from("Repeat penalty reset to Auto (✦)");
        cx.notify();
    }

    fn refresh_gpu_telemetry(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        let api_base = self.api_base.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move {
                    let client = OllamaClient::new(api_base)?;
                    client.list_running_models().await
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(Ok(running)) if !running.is_empty() => {
                        let m = running
                            .iter()
                            .find(|m| m.name == app.selected_model)
                            .unwrap_or(&running[0]);
                        let pct = m.gpu_pct();
                        let vram_gb = (m.size_vram_bytes as f64) / 1_073_741_824.0;
                        let total_gb = (m.size_bytes as f64) / 1_073_741_824.0;
                        app.gpu_pct = Some(pct);
                        if app.running_model_ctx != m.context_length {
                            app.running_model_ctx = m.context_length;
                            app.param_selects_dirty = true;
                        }
                        app.gpu_badge = SharedString::from(format!("GPU {pct}%"));
                        let ctx_part = m
                            .context_length
                            .map(|c| format!(" • ctx {c}"))
                            .unwrap_or_default();
                        app.gpu_tooltip = SharedString::from(format!(
                            "{} • {vram_gb:.1}G / {total_gb:.1}G VRAM ({pct}% GPU){ctx_part} — click to refresh",
                            m.name
                        ));
                    }
                    _ => {
                        app.gpu_pct = None;
                        if app.running_model_ctx.is_some() {
                            app.running_model_ctx = None;
                            app.param_selects_dirty = true;
                        }
                        app.gpu_badge = SharedString::from("GPU --");
                        app.gpu_tooltip = SharedString::from(
                            "No model loaded in Ollama — click to refresh (/api/ps)",
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_edit_turn_by_id(
        &mut self,
        turn_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            self.status_text = SharedString::from("Wait for generation to finish before editing");
            cx.notify();
            return;
        }
        let mut entry_num = 0usize;
        let mut found: Option<TurnRecord> = None;
        for t in &self.turns {
            if t.role == "user" {
                entry_num += 1;
                if t.id == turn_id {
                    found = Some(t.clone());
                    break;
                }
            }
        }
        let Some(target) = found else {
            self.status_text = SharedString::from("Entry not found in this session");
            cx.notify();
            return;
        };
        if self.editing_turn.is_none() {
            self.edit_saved_draft = self.prompt_input.read(cx).value().to_string();
        }
        self.editing_turn = Some((target.id.clone(), target.seq, entry_num));
        self.set_prompt_text_at_end(target.content.clone(), true, window, cx);
        if self.vim_enabled {
            self.vim.mode = VimMode::Insert;
            self.sync_vim_cursor(cx);
        }
        let is_comfy_entry = parse_slash_command(&target.content)
            .map(|(s, _)| matches!(s.cmd, "/comfy" | "/render"))
            .unwrap_or(false)
            || self
                .turns
                .iter()
                .position(|t| t.id == target.id)
                .and_then(|idx| self.turns.get(idx + 1))
                .map(|next| next.role == "assistant" && next.model.starts_with("ComfyUI"))
                .unwrap_or(false);
        self.status_text = SharedString::from(if is_comfy_entry {
            format!(
                "Editing ComfyUI Entry #{entry_num} — Ctrl+Enter re-renders directly in ComfyUI, Esc cancels"
            )
        } else {
            format!("Editing Entry #{entry_num} in place — Ctrl+Enter updates & re-runs, Esc cancels")
        });
        cx.notify();
    }

    fn start_edit_last_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(last_id) = self
            .turns
            .iter()
            .rev()
            .find(|t| t.role == "user")
            .map(|t| t.id.clone())
        {
            self.start_edit_turn_by_id(&last_id, window, cx);
        } else {
            self.status_text = SharedString::from("No user entry to edit in this session");
            cx.notify();
        }
    }

    fn request_delete_entry_by_id(&mut self, turn_id: &str, cx: &mut Context<Self>) {
        if self.busy {
            self.status_text = SharedString::from("Wait for generation to finish before deleting");
            cx.notify();
            return;
        }
        let mut entry_num = 0usize;
        for t in &self.turns {
            if t.role == "user" {
                entry_num += 1;
                if t.id == turn_id {
                    let preview: String = t
                        .content
                        .replace('\n', " ")
                        .chars()
                        .take(96)
                        .collect();
                    self.pending_delete_turn = Some((t.id.clone(), entry_num, preview));
                    cx.notify();
                    return;
                }
            }
        }
    }

    fn confirm_delete_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((turn_id, entry_num, _)) = self.pending_delete_turn.take() else {
            return;
        };
        if self
            .editing_turn
            .as_ref()
            .map(|(id, _, _)| id == &turn_id)
            .unwrap_or(false)
        {
            self.editing_turn = None;
        }
        match self
            .store
            .delete_entry_by_user_turn_id(&self.active_session_id, &turn_id)
        {
            Ok(n) if n > 0 => {
                self.turns = self
                    .store
                    .list_turns(&self.active_session_id)
                    .unwrap_or_default();
                self.reload_session_prompt_intelligence();
                self.sync_results_views(Some(window), cx);
                self.status_text = SharedString::from(format!(
                    "Deleted Entry #{entry_num} ({n} {}) — removed from context",
                    if n == 1 { "message" } else { "messages" }
                ));
            }
            Ok(_) => {
                self.status_text = SharedString::from("Entry already removed");
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Delete failed: {err}"));
            }
        }
        cx.notify();
    }

    fn cancel_edit_last_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing_turn.is_none() {
            return;
        }
        self.editing_turn = None;
        let restored = std::mem::take(&mut self.edit_saved_draft);
        self.set_prompt_text_at_end(restored, false, window, cx);
        self.status_text = SharedString::from("Entry edit cancelled");
        cx.notify();
    }

    fn request_delete_last_entry(&mut self, cx: &mut Context<Self>) {
        if let Some(last_user) = self.turns.iter().rev().find(|t| t.role == "user") {
            let id = last_user.id.clone();
            self.request_delete_entry_by_id(&id, cx);
        } else {
            self.status_text = SharedString::from("No entries to delete");
            cx.notify();
        }
    }

    #[cfg(test)]
    fn delete_last_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            self.status_text = SharedString::from("Wait for generation to finish before deleting");
            cx.notify();
            return;
        }
        self.editing_turn = None;
        match self.store.delete_last_entry_pair(&self.active_session_id) {
            Ok(0) => {
                self.status_text = SharedString::from("No entries to delete");
            }
            Ok(n) => {
                self.turns = self
                    .store
                    .list_turns(&self.active_session_id)
                    .unwrap_or_default();
                self.sync_results_views(Some(window), cx);
                self.status_text = SharedString::from(format!(
                    "Deleted last entry ({n} {}) — removed from context",
                    if n == 1 { "message" } else { "messages" }
                ));
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Delete failed: {err}"));
            }
        }
        cx.notify();
    }

    fn latest_result_text(&self) -> Option<(String, bool)> {
        if let Some(card) = extract_latest_prompt_card(&self.turns) {
            return Some((card, true));
        }
        self.turns
            .iter()
            .rev()
            .find(|t| t.role == "assistant" && !t.content.trim().is_empty())
            .map(|t| (t.content.trim().to_string(), false))
    }

    fn copy_last_reply(&mut self, cx: &mut Context<Self>) {
        let Some((text, is_card)) = self.latest_result_text() else {
            self.status_text = SharedString::from("No assistant reply to copy");
            cx.notify();
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.status_text = SharedString::from(if is_card {
            "Copied latest snippet to clipboard"
        } else {
            "Copied latest reply to clipboard"
        });
        cx.notify();
    }

    /// Smart `Ctrl+Shift+C`: if an editable input/prompt has an active text selection,
    /// copy the selection (Linux terminal convention); otherwise fall back to copying
    /// the latest prompt card or assistant reply.
    fn smart_copy_or_last_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt_input.read(cx).focus_handle(cx).is_focused(window) {
            let ed = self.prompt_input.read(cx);
            let r = ed.selected_range();
            let text = ed.value().to_string();
            let s = r.start.min(text.len());
            let e = r.end.min(text.len());
            if s < e && text.is_char_boundary(s) && text.is_char_boundary(e) {
                cx.write_to_clipboard(ClipboardItem::new_string(text[s..e].to_string()));
                self.status_text = SharedString::from("Copied selection to clipboard");
                cx.notify();
                return;
            }
        }
        self.copy_last_reply(cx);
    }

    fn delete_word_backward_in_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.prompt_input.read(cx).focus_handle(cx).is_focused(window) {
            return;
        }
        if self.vim_enabled && self.vim.mode != VimMode::Insert {
            return;
        }
        if self.active_picker.is_some()
            || self.global_search_open
            || self.help_modal.is_some()
            || self.comfy_modal_open
            || self.skills_modal_open
            || self.font_modal_open
            || self.ws_panel_open
        {
            return;
        }
        let (text, cursor) = {
            let ed = self.prompt_input.read(cx);
            (ed.value().to_string(), ed.cursor())
        };
        let cur = cursor.min(text.len());
        if cur == 0 {
            return;
        }
        let before = &text[..cur];
        let mut chars: Vec<(usize, char)> = before.char_indices().collect();
        let start = if let Some(&(idx, '\n')) = chars.last() {
            idx
        } else {
            // Skip trailing horizontal whitespace before cursor
            while let Some(&(_, ch)) = chars.last() {
                if ch == ' ' || ch == '\t' {
                    chars.pop();
                } else {
                    break;
                }
            }
            if let Some(&(_, last_ch)) = chars.last() {
                let is_word = |c: char| c.is_alphanumeric() || c == '_';
                let target_word = is_word(last_ch);
                let mut cut = 0usize;
                while let Some(&(idx, ch)) = chars.last() {
                    if ch == '\n' || ch == ' ' || ch == '\t' || is_word(ch) != target_word {
                        break;
                    }
                    cut = idx;
                    chars.pop();
                }
                cut
            } else {
                chars.last().map(|(i, _)| *i).unwrap_or(0)
            }
        };
        if start >= cur {
            return;
        }
        if self.vim_enabled {
            self.vim_undo_stack.push((text.clone(), cur));
            if self.vim_undo_stack.len() > 100 {
                self.vim_undo_stack.remove(0);
            }
            self.vim_redo_stack.clear();
        }
        let mut next = String::with_capacity(text.len() - (cur - start));
        next.push_str(&text[..start]);
        next.push_str(&text[cur..]);
        self.history_cursor = None;
        self.set_prompt_text_at(next, start, true, window, cx);
    }

    fn delete_line_start_in_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.prompt_input.read(cx).focus_handle(cx).is_focused(window) {
            return;
        }
        if self.vim_enabled && self.vim.mode != VimMode::Insert {
            return;
        }
        if self.active_picker.is_some()
            || self.global_search_open
            || self.help_modal.is_some()
            || self.comfy_modal_open
            || self.skills_modal_open
            || self.font_modal_open
            || self.ws_panel_open
        {
            return;
        }
        let (text, cursor) = {
            let ed = self.prompt_input.read(cx);
            (ed.value().to_string(), ed.cursor())
        };
        let cur = cursor.min(text.len());
        if cur == 0 {
            return;
        }
        let line_start = text[..cur].rfind('\n').map(|i| i + 1).unwrap_or(0);
        if line_start >= cur {
            return;
        }
        if self.vim_enabled {
            self.vim_undo_stack.push((text.clone(), cur));
            if self.vim_undo_stack.len() > 100 {
                self.vim_undo_stack.remove(0);
            }
            self.vim_redo_stack.clear();
        }
        let mut next = String::with_capacity(text.len() - (cur - line_start));
        next.push_str(&text[..line_start]);
        next.push_str(&text[cur..]);
        self.history_cursor = None;
        self.set_prompt_text_at(next, line_start, true, window, cx);
    }

    /// Home-row `Ctrl+J` (down) / `Ctrl+K` (up) navigation across every interactive popup/picker/search list.
    fn navigate_active_popup(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        if self.lexicon_open {
            let len = if !self.lexicon_suggestions.is_empty() {
                self.lexicon_suggestions.len()
            } else if !self.lexicon_candidates.is_empty() && !self.lexicon_tab_full_def {
                self.lexicon_candidates.len()
            } else {
                0
            };
            if len > 0 {
                self.lexicon_selected_idx = if down {
                    (self.lexicon_selected_idx + 1) % len
                } else {
                    (self.lexicon_selected_idx + len - 1) % len
                };
                self.lexicon_scroll.scroll_to_item(self.lexicon_selected_idx);
                cx.notify();
            }
            return true;
        }
        if self.active_picker.is_some() {
            if !self.picker_filtered.is_empty() {
                let len = self.picker_filtered.len();
                self.picker_selected_idx = if down {
                    (self.picker_selected_idx + 1) % len
                } else {
                    (self.picker_selected_idx + len - 1) % len
                };
                self.picker_scroll.scroll_to_item(self.picker_selected_idx);
                cx.notify();
            }
            return true;
        }
        if self.global_search_open {
            if !self.global_search_hits.is_empty() {
                let len = self.global_search_hits.len();
                self.global_search_selected_idx = if down {
                    (self.global_search_selected_idx + 1) % len
                } else {
                    (self.global_search_selected_idx + len - 1) % len
                };
                self.global_search_scroll
                    .scroll_to_item(self.global_search_selected_idx);
                cx.notify();
            }
            return true;
        }
        if self.history_popup_open {
            if !self.history_matches.is_empty() {
                let len = self.history_matches.len();
                self.history_selected_idx = if down {
                    (self.history_selected_idx + 1) % len
                } else {
                    (self.history_selected_idx + len - 1) % len
                };
                cx.notify();
            }
            return true;
        }
        if self.predictive_popup_open {
            if !self.predictive_items.is_empty() {
                let len = self.predictive_items.len();
                self.predictive_selected_idx = if down {
                    (self.predictive_selected_idx + 1) % len
                } else {
                    (self.predictive_selected_idx + len - 1) % len
                };
                cx.notify();
            }
            return true;
        }
        if !self.slash_matches.is_empty() {
            let len = self.slash_matches.len();
            self.slash_selected_idx = if down {
                (self.slash_selected_idx + 1) % len
            } else {
                (self.slash_selected_idx + len - 1) % len
            };
            cx.notify();
            return true;
        }
        false
    }

    fn pull_last_result_into_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((pulled, is_card)) = self.latest_result_text() else {
            self.status_text = SharedString::from("No assistant reply to pull into Prompt");
            cx.notify();
            return;
        };
        let (cur_text, sel_start, sel_end) = {
            let ed = self.prompt_input.read(cx);
            let r = ed.selected_range();
            (ed.value().to_string(), r.start, r.end)
        };
        let (next_text, next_cursor) = if cur_text.trim().is_empty() {
            let end = pulled.len();
            (pulled, end)
        } else {
            let s = sel_start.min(cur_text.len());
            let e = sel_end.min(cur_text.len()).max(s);
            let mut out = String::with_capacity(cur_text.len() + pulled.len());
            out.push_str(&cur_text[..s]);
            out.push_str(&pulled);
            let cur_after = out.len();
            out.push_str(&cur_text[e..]);
            (out, cur_after)
        };
        self.history_cursor = None;
        self.set_prompt_text_at(next_text, next_cursor, true, window, cx);
        self.on_prompt_changed(cx);
        self.sync_vim_cursor(cx);
        self.status_text = SharedString::from(if is_card {
            "Pulled latest snippet into Prompt"
        } else {
            "Pulled latest reply into Prompt"
        });
        cx.notify();
    }

    fn clear_prompt_undoable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Ctrl+L acts as `:q!` force-discard when editing a Workspace file in Prompt
        if self.editing_ws_file.is_some() {
            self.cancel_edit_ws_file(window, cx);
            return;
        }
        let cur = self.prompt_input.read(cx).value().to_string();
        if !cur.trim().is_empty() {
            self.last_cleared_prompt = cur;
            self.prompt_input.update(cx, |inp, cx| {
                inp.set_value("", window, cx);
            });
            self.status_text = SharedString::from("Prompt cleared (Ctrl+L again to restore)");
        } else if !self.last_cleared_prompt.is_empty() {
            let restored = std::mem::take(&mut self.last_cleared_prompt);
            self.set_prompt_text_at_end(restored, false, window, cx);
            self.status_text = SharedString::from("Restored cleared prompt");
        }
        cx.notify();
    }

    fn toggle_turn_thinking(&mut self, turn_id: &str, cx: &mut Context<Self>) {
        let currently_open = self
            .thinking_overrides
            .get(turn_id)
            .copied()
            .unwrap_or(!self.brief_mode);
        let next_open = !currently_open;
        self.thinking_overrides
            .insert(turn_id.to_string(), next_open);
        self.sync_results_views(None, cx);
        self.status_text = SharedString::from(if next_open {
            "Expanded thinking block"
        } else {
            "Collapsed thinking block"
        });
        cx.notify();
    }

    fn handle_markdown_link_click(
        &mut self,
        url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(turn_id) = url.strip_prefix("jinrai://toggle-think/") {
            self.toggle_turn_thinking(turn_id, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://edit-turn/") {
            self.start_edit_turn_by_id(turn_id, window, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://delete-turn/") {
            self.request_delete_entry_by_id(turn_id, cx);
            return;
        }
        if url.starts_with("file://")
            || url.starts_with("http://")
            || url.starts_with("https://")
        {
            open_external_target(url);
            self.status_text = SharedString::from(format!("Opened {url}"));
            cx.notify();
        }
    }

    fn compact_session(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            self.status_text = SharedString::from("Wait for generation to finish before compacting");
            cx.notify();
            return;
        }
        const KEEP_RECENT: usize = 4;
        if self.turns.len() <= KEEP_RECENT + 1 {
            self.status_text = SharedString::from(
                "Need at least 6 messages in the session to compact older context",
            );
            cx.notify();
            return;
        }
        let model = self.selected_model.clone();
        if model.is_empty() {
            self.status_text = SharedString::from("Select an Ollama model before compacting");
            cx.notify();
            return;
        }

        let split_at = self.turns.len() - KEEP_RECENT;
        let older_turns = self.turns[..split_at].to_vec();
        let msgs = build_compaction_messages(&older_turns);
        let session_id = self.active_session_id.clone();
        let api_base = self.api_base.clone();
        let chat_opts = ChatOptions {
            num_ctx: self.ctx_override,
            temperature: Some(0.2),
            repeat_penalty: None,
        };
        let rt = self.rt.clone();

        self.busy = true;
        self.editing_turn = None;
        self.status_text = SharedString::from(format!(
            "Compacting {} earlier messages with {model}…",
            older_turns.len()
        ));
        cx.notify();

        cx.spawn(async move |this, cx| {
            let model_for_net = model.clone();
            let res = rt
                .spawn(async move {
                    let client = OllamaClient::new(api_base)?;
                    client
                        .chat_once(&model_for_net, &msgs, Some(false), Some(&chat_opts))
                        .await
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.busy = false;
                match res {
                    Ok(Ok(summary)) if !summary.trim().is_empty() => {
                        match app
                            .store
                            .compact_session_turns(&session_id, KEEP_RECENT, &summary)
                        {
                            Ok(n) => {
                                if app.active_session_id == session_id {
                                    app.turns =
                                        app.store.list_turns(&session_id).unwrap_or_default();
                                    app.thinking_overrides.clear();
                                    app.last_prompt_tokens = None;
                                    app.sync_results_views(None, cx);
                                }
                                app.status_text = SharedString::from(format!(
                                    "Compacted {n} earlier messages into context summary"
                                ));
                            }
                            Err(err) => {
                                app.status_text =
                                    SharedString::from(format!("Compact save failed: {err}"));
                            }
                        }
                    }
                    Ok(Ok(_)) => {
                        app.status_text = SharedString::from("Compaction returned empty summary");
                    }
                    Ok(Err(err)) => {
                        app.status_text = SharedString::from(format!("Compact failed: {err}"));
                    }
                    Err(err) => {
                        app.status_text = SharedString::from(format!("Compact task error: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save_api_base(&mut self, fetch_models: bool, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self
            .api_input
            .read(cx)
            .value()
            .trim()
            .trim_end_matches('/')
            .to_string();
        if raw.is_empty() {
            self.status_text = SharedString::from("API URL cannot be empty");
            cx.notify();
            return;
        }
        self.api_base = raw.clone();
        self.api_input.update(cx, |inp, cx| {
            inp.set_value(raw.clone(), window, cx);
        });
        let _ = self
            .store
            .update_session_api_base(&self.active_session_id, &self.api_base);
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.api_base = self.api_base.clone();
        }
        self.persist_config();
        self.status_text = SharedString::from(format!("Saved API URL: {}", self.api_base));
        if fetch_models {
            self.refresh_models(cx);
        } else {
            cx.notify();
        }
    }

    fn preload_model(&mut self, cx: &mut Context<Self>) {
        if self.selected_model.is_empty() {
            self.status_text = SharedString::from("Select a model before preloading");
            cx.notify();
            return;
        }
        let api_base = self.api_base.clone();
        let model = self.selected_model.clone();
        let ctx_override = self.ctx_override;
        let rt = self.rt.clone();
        self.status_text = SharedString::from(format!("Preloading {model} into VRAM…"));
        cx.notify();

        cx.spawn(async move |this, cx| {
            let model_for_net = model.clone();
            let res = rt
                .spawn(async move {
                    let client = OllamaClient::new(api_base)?;
                    client.preload_model(&model_for_net, ctx_override).await
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(Ok(())) => {
                        app.status_text = SharedString::from(format!("Loaded {model} into VRAM"));
                        app.refresh_gpu_telemetry(cx);
                    }
                    Ok(Err(err)) => {
                        app.status_text = SharedString::from(format!("Preload failed: {err}"));
                    }
                    Err(err) => {
                        app.status_text = SharedString::from(format!("Task error: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_markdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.markdown_formatted = !self.markdown_formatted;
        self.ensure_active_results_view_synced(Some(window), cx);
        if !self.markdown_formatted && self.doc_raw_dirty {
            let doc_raw = self.doc_content.to_string();
            self.doc_raw_state.update(cx, |st, cx| {
                st.set_value(doc_raw, window, cx);
            });
            self.doc_raw_dirty = false;
        }
        self.persist_config();
        self.status_text = SharedString::from(if self.markdown_formatted {
            "Markdown rendering ON"
        } else {
            "Markdown OFF (raw text view)"
        });
        cx.notify();
    }

    fn toggle_brief(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.markdown_formatted {
            self.status_text = SharedString::from("Enable Markdown (Ctrl+Shift+M) to toggle Brief");
            cx.notify();
            return;
        }
        self.brief_mode = !self.brief_mode;
        self.thinking_overrides.clear();
        self.persist_config();
        self.sync_results_views(Some(window), cx);
        self.status_text = SharedString::from(if self.brief_mode {
            "Brief ON (thinking collapsed)"
        } else {
            "Brief OFF"
        });
        cx.notify();
    }

    fn toggle_images(&mut self, cx: &mut Context<Self>) {
        if !self.markdown_formatted {
            self.status_text = SharedString::from("Enable Markdown (Ctrl+Shift+M) to toggle Images");
            cx.notify();
            return;
        }
        self.images_enabled = !self.images_enabled;
        self.ensure_active_results_view_synced(None, cx);
        if self.images_enabled {
            let md_snapshot = self.cached_transcript_raw.clone();
            self.prewarm_session_thumbnails(&md_snapshot, cx);
        }
        self.persist_session_toggles();
        self.persist_config();
        self.status_text = SharedString::from(if self.images_enabled {
            "Inline images ON — saved"
        } else {
            "Inline images OFF (links only) — saved"
        });
        cx.notify();
    }

    fn toggle_thinking(&mut self, cx: &mut Context<Self>) {
        self.thinking_enabled = !self.thinking_enabled;
        self.persist_session_toggles();
        self.status_text = SharedString::from(if self.thinking_enabled {
            "Thinking ON — saved"
        } else {
            "Thinking OFF — saved"
        });
        cx.notify();
    }

    fn toggle_diffusion(&mut self, cx: &mut Context<Self>) {
        self.diffusion_enabled = !self.diffusion_enabled;
        self.persist_session_toggles();
        self.refresh_predictive_sources();
        self.on_prompt_changed(cx);
        self.status_text = SharedString::from(if self.diffusion_enabled {
            "Diffusion (LAN ComfyUI) ON — saved"
        } else {
            "Diffusion OFF — saved"
        });
        cx.notify();
    }

    fn toggle_online(&mut self, cx: &mut Context<Self>) {
        self.online_enabled = !self.online_enabled;
        self.persist_session_toggles();
        self.status_text = SharedString::from(if self.online_enabled {
            "Online mode ON — saved"
        } else {
            "Online OFF (100% local & private) — saved"
        });
        cx.notify();
    }

    fn toggle_doc_column(&mut self, cx: &mut Context<Self>) {
        self.doc_col_open = !self.doc_col_open;
        self.persist_session_layout();
        self.status_text = SharedString::from(if self.doc_col_open {
            "Document column opened"
        } else {
            "Document column hidden"
        });
        self.refresh_predictive_sources();
        self.on_prompt_changed(cx);
        cx.notify();
    }

    fn expand_user_path(raw: &str) -> PathBuf {
        let trimmed = raw.trim();
        if let Some(rest) = trimmed.strip_prefix("~/")
            && let Some(home) = std::env::var_os("HOME")
        {
            return PathBuf::from(home).join(rest);
        }
        if trimmed == "~"
            && let Some(home) = std::env::var_os("HOME")
        {
            return PathBuf::from(home);
        }
        PathBuf::from(trimmed)
    }

    fn persist_active_workspace(&mut self) {
        let dir_str = self
            .workspace_dir
            .as_ref()
            .map(|p| p.to_string_lossy().to_string());
        let active_doc = self.workspace_active_doc.clone();
        let _ = self.store.update_session_workspace(
            &self.active_session_id,
            dir_str.as_deref(),
            self.doc_col_open,
            active_doc.as_deref(),
        );
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.workspace_dir = dir_str;
            s.workspace_pane_open = self.doc_col_open;
            s.workspace_active_doc = active_doc;
        }
    }

    fn refresh_workspace_files(&mut self) {
        self.workspace_files = self
            .workspace_dir
            .as_ref()
            .and_then(|root| list_workspace_files(root, 500).ok())
            .unwrap_or_default();
        if let Some(root) = self.workspace_dir.clone() {
            let stats = analyze_manuscript(&root);
            let same_root = self
                .manuscript_baseline_words
                .as_ref()
                .map(|(p, _)| p == &root)
                .unwrap_or(false);
            if !same_root {
                self.manuscript_baseline_words = Some((root.clone(), stats.total_words));
                self.manuscript_style_register = None;
            }
            if let Some(reg) = detect_style_guide_register(&root) {
                if self.manuscript_style_register != Some(reg) {
                    self.lexicon_register = reg;
                    self.manuscript_style_register = Some(reg);
                }
            }
            self.workspace_target_words =
                read_style_guide(&root).and_then(|sg| parse_style_guide_target_words(&sg));
            self.manuscript_stats = Some(stats);
        } else {
            self.manuscript_stats = None;
            self.manuscript_baseline_words = None;
            self.manuscript_style_register = None;
            self.workspace_target_words = None;
        }
    }

    fn summarize_active_chapter(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(root) = self.workspace_dir.clone() else {
            self.status_text = SharedString::from("Attach a Workspace folder first to use /summarize");
            cx.notify();
            return;
        };
        let Some(rel) = self.workspace_active_doc.clone() else {
            self.status_text = SharedString::from("Open a chapter/document in the Document Column first");
            cx.notify();
            return;
        };
        let content = read_workspace_file(&root, &rel)
            .map(|(_, c)| c)
            .unwrap_or_else(|_| self.doc_content.to_string());
        if content.trim().is_empty() {
            self.status_text = SharedString::from(format!("'{rel}' is empty — nothing to summarize"));
            cx.notify();
            return;
        }
        let model = self.selected_model.trim().to_string();
        if model.is_empty() {
            self.status_text = SharedString::from("Select an Ollama model first to summarize");
            cx.notify();
            return;
        }

        let msgs = build_chapter_summary_prompt(&rel, &content);
        let api_base = self.api_base.clone();
        let ctx_override = self.ctx_override;
        let rt = self.rt.clone();
        let session_id = self.active_session_id.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(cancel.clone());
        self.busy = true;
        self.status_text = SharedString::from(format!("Summarizing '{rel}' into outline/summaries.md…"));
        cx.notify();

        let (tx, mut rx) = mpsc::unbounded_channel::<StreamDelta>();
        let cancel_bg = cancel.clone();
        rt.spawn(async move {
            let Ok(client) = OllamaClient::new(api_base) else {
                let _ = tx.send(StreamDelta::Error("invalid Ollama URL".to_string()));
                return;
            };
            let opts = ChatOptions {
                num_ctx: ctx_override,
                temperature: Some(0.3),
                repeat_penalty: Some(1.05),
            };
            let _ = client
                .chat_stream(&model, &msgs, Some(false), Some(&opts), cancel_bg, tx)
                .await;
        });

        cx.spawn(async move |this, cx| {
            let mut acc = String::new();
            let mut err_msg: Option<String> = None;
            let mut cancelled = false;
            while let Some(delta) = rx.recv().await {
                match delta {
                    StreamDelta::Content(s) => acc.push_str(&s),
                    StreamDelta::Error(e) => {
                        err_msg = Some(e);
                        break;
                    }
                    StreamDelta::Cancelled => {
                        cancelled = true;
                        break;
                    }
                    StreamDelta::Done { .. } => break,
                    StreamDelta::Thinking(_) => {}
                }
            }
            let _ = this.update(cx, |app, cx| {
                app.busy = false;
                app.cancel_flag = None;
                if cancelled {
                    app.status_text = SharedString::from("Chapter summary cancelled");
                } else if let Some(err) = err_msg {
                    app.status_text = SharedString::from(format!("Summarize error: {err}"));
                } else if !acc.trim().is_empty() {
                    match upsert_chapter_summary(&root, &rel, &acc) {
                        Ok(target_rel) => {
                            app.refresh_workspace_files();
                            let reply = format!(
                                "### Updated `{target_rel}` — `{rel}`\n\n{}",
                                acc.trim()
                            );
                            if let Ok(t) = app.store.append_turn(
                                &session_id,
                                "assistant",
                                &reply,
                                "",
                                "Manuscript",
                            ) {
                                app.turns.push(t);
                            }
                            app.sync_results_views(None, cx);
                            if app.results_autoscroll {
                                app.results_scroll.scroll_to_bottom();
                            }
                            app.status_text = SharedString::from(format!(
                                "Saved continuity summary for '{rel}' → {target_rel}"
                            ));
                        }
                        Err(err) => {
                            app.status_text =
                                SharedString::from(format!("Failed to save summary: {err}"));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_workspace_panel(&mut self, cx: &mut Context<Self>) {
        self.ws_panel_open = !self.ws_panel_open;
        if self.ws_panel_open {
            self.refresh_workspace_files();
        }
        cx.notify();
    }

    fn browse_workspace_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SharedString::from("Select Planning Workspace Folder")),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(chosen) = paths.into_iter().next()
            {
                let chosen_str = chosen.to_string_lossy().to_string();
                let _ = this.update_in(cx, |app, window, cx| {
                    app.ws_dir_input.update(cx, |inp, cx| {
                        inp.set_value(chosen_str, window, cx);
                    });
                    app.attach_workspace_from_input(window, cx);
                });
            }
        })
        .detach();
    }

    fn tag_workspace_file_into_prompt(
        &mut self,
        rel: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_workspace_doc(rel, Some(window), cx);
        let cur = self.prompt_input.read(cx).value().to_string();
        let tag = format!("`{rel}`");
        if !cur.contains(&tag) {
            let next = if cur.is_empty() {
                format!("{tag} ")
            } else if cur.ends_with(char::is_whitespace) {
                format!("{cur}{tag} ")
            } else {
                format!("{cur} {tag} ")
            };
            let end = next.len();
            self.prompt_input.update(cx, |ed, cx| {
                ed.set_value(next, window, cx);
                ed.set_selections(vec![(end..end, false)], cx);
            });
            self.on_prompt_changed(cx);
        }
        self.status_text = SharedString::from(format!(
            "Tagged {rel} in prompt & preloaded in Document column"
        ));
        cx.notify();
    }

    fn clear_doc_panel(
        &mut self,
        close_panel: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.workspace_active_doc = None;
        self.clear_pending_ws_approvals();
        self.editing_ws_file = None;
        self.active_table = None;
        self.active_table_sheet = 0;
        self.active_table_selected_col = None;
        self.active_table_page = 0;
        self.active_table_loading = false;
        self.doc_title = SharedString::from("No document open");
        self.doc_content = SharedString::from("");
        self.sync_doc_views(window, cx);
        if close_panel && self.doc_col_open {
            self.doc_col_open = false;
            self.persist_session_layout();
        }
    }

    fn attach_workspace_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.ws_dir_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.status_text = SharedString::from("Enter a folder path to attach as Workspace");
            cx.notify();
            return;
        }
        let path = Self::expand_user_path(&raw);
        if !path.exists()
            && let Err(err) = std::fs::create_dir_all(&path)
        {
            self.status_text = SharedString::from(format!("Could not create folder: {err}"));
            cx.notify();
            return;
        }
        match path.canonicalize() {
            Ok(canon) if canon.is_dir() => {
                let canon_str = canon.to_string_lossy().to_string();
                self.workspace_dir = Some(canon);
                self.ws_dir_input.update(cx, |inp, cx| {
                    inp.set_value(canon_str.clone(), window, cx);
                });
                self.refresh_workspace_files();
                if let Some(first) = self.workspace_files.first().map(|f| f.rel.clone()) {
                    self.doc_col_open = true;
                    self.open_workspace_doc(&first, Some(window), cx);
                    self.persist_session_layout();
                } else {
                    self.clear_doc_panel(true, Some(window), cx);
                    self.persist_active_workspace();
                }
                self.refresh_predictive_sources();
                self.ws_panel_open = false;
                self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
                self.status_text = SharedString::from(format!(
                    "Attached workspace: {} ({} files)",
                    canon_str,
                    self.workspace_files.len()
                ));
            }
            Ok(_) => {
                self.status_text = SharedString::from("Workspace path must be a folder");
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Invalid workspace path: {err}"));
            }
        }
        cx.notify();
    }

    fn detach_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace_dir = None;
        self.workspace_files.clear();
        self.ws_dir_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
        self.refresh_workspace_files();
        self.clear_doc_panel(true, Some(window), cx);
        self.persist_active_workspace();
        self.refresh_predictive_sources();
        self.status_text = SharedString::from("Detached session workspace");
        cx.notify();
    }

    fn set_workspace_mode(&mut self, mode: WorkspaceMode, cx: &mut Context<Self>) {
        self.workspace_mode = mode;
        let mode_str = match mode {
            WorkspaceMode::Approval => "approval",
            WorkspaceMode::Yolo => "yolo",
        };
        let _ = self
            .store
            .update_session_workspace_mode(&self.active_session_id, mode_str);
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.workspace_mode = mode_str.to_string();
        }
        self.status_text = SharedString::from(match mode {
            WorkspaceMode::Approval => "Workspace mode: Approval / Diff (review every LLM edit)",
            WorkspaceMode::Yolo => "Workspace mode: YOLO (direct writes with rolling backups)",
        });
        cx.notify();
    }

    fn create_ws_file_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_dir.clone() else {
            self.status_text = SharedString::from("Attach a Workspace folder first");
            cx.notify();
            return;
        };
        let name = self.ws_new_name_input.read(cx).value().trim().to_string();
        match create_empty_workspace_files(&root, &name) {
            Ok(created) => {
                self.ws_new_name_input
                    .update(cx, |inp, cx| inp.set_value("", window, cx));
                self.refresh_workspace_files();
                if let Some(first) = created.first() {
                    self.open_workspace_doc(first, Some(window), cx);
                }
                self.refresh_predictive_sources();
                if created.len() == 1 {
                    self.status_text =
                        SharedString::from(format!("Created empty file '{}'", created[0]));
                } else {
                    self.status_text = SharedString::from(format!(
                        "Created {} files: {}",
                        created.len(),
                        created.join(", ")
                    ));
                }
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Create file failed: {err}"));
            }
        }
        cx.notify();
    }

    /// Preloads a session's saved active workspace document without forcing the Document panel open
    /// (respecting the session's persisted `doc_col_open` / `workspace_pane_open` visibility).
    fn restore_workspace_doc(
        &mut self,
        rel: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace_dir.clone() else {
            return;
        };
        if is_table_path(std::path::Path::new(rel)) {
            self.load_table_workspace_doc(rel, false, window, cx);
            return;
        }
        if let Ok((norm_rel, content)) = read_workspace_file(&root, rel) {
            self.active_table = None;
            self.active_table_loading = false;
            self.workspace_active_doc = Some(norm_rel.clone());
            self.doc_title = SharedString::from(norm_rel);
            self.doc_content = SharedString::from(content);
            self.sync_doc_views(window, cx);
        }
    }

    fn open_workspace_doc(
        &mut self,
        rel: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace_dir.clone() else {
            return;
        };
        if is_table_path(std::path::Path::new(rel)) {
            self.load_table_workspace_doc(rel, true, window, cx);
            return;
        }
        match read_workspace_file(&root, rel) {
            Ok((norm_rel, content)) => {
                self.active_table = None;
                self.active_table_sheet = 0;
                self.active_table_selected_col = None;
                self.active_table_page = 0;
                self.active_table_loading = false;
                // In Zen mode, smoothly auto-save any dirty edits to the previous chapter before switching.
                if self.zen_mode
                    && let Some(prev_rel) = self.editing_ws_file.clone()
                    && prev_rel != norm_rel
                {
                    let cur_txt = self.prompt_input.read(cx).value().to_string();
                    if cur_txt != self.doc_content.as_ref() {
                        let _ = write_workspace_file(&root, &prev_rel, &cur_txt, true);
                        self.refresh_workspace_files();
                    }
                }
                self.workspace_active_doc = Some(norm_rel.clone());
                self.doc_title = SharedString::from(norm_rel.clone());
                self.doc_content = SharedString::from(content.clone());
                if !self.zen_mode {
                    self.doc_col_open = true;
                }
                self.clear_pending_ws_approvals();
                self.persist_active_workspace();
                if self.zen_mode {
                    if self.editing_ws_file.is_none() {
                        self.ws_edit_saved_draft = self.prompt_input.read(cx).value().to_string();
                        self.zen_auto_opened_doc = true;
                    }
                    self.editing_ws_file = Some(norm_rel.clone());
                    if let Some(win) = window {
                        self.prompt_input.update(cx, |ed, cx| {
                            ed.set_value(content, win, cx);
                        });
                        self.sync_doc_views(Some(win), cx);
                    } else {
                        self.sync_doc_views(None, cx);
                    }
                    self.status_text = SharedString::from(format!("Zen: {norm_rel}"));
                } else {
                    self.sync_doc_views(window, cx);
                    self.status_text = SharedString::from(format!("Viewing {norm_rel}"));
                }
                self.refresh_predictive_sources();
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Cannot read '{rel}': {err}"));
                cx.notify();
            }
        }
    }

    fn cycle_workspace_doc(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace_files.is_empty() {
            self.refresh_workspace_files();
        }
        if self.workspace_files.is_empty() {
            self.status_text = SharedString::from("No files in active Workspace");
            cx.notify();
            return;
        }
        let len = self.workspace_files.len() as isize;
        let cur = self
            .workspace_active_doc
            .as_deref()
            .and_then(|a| self.workspace_files.iter().position(|f| f.rel == a))
            .map(|i| i as isize)
            .unwrap_or(0);
        let next = ((cur + delta) % len + len) % len;
        let rel = self.workspace_files[next as usize].rel.clone();
        self.open_workspace_doc(&rel, Some(window), cx);
    }

    fn load_table_workspace_doc(
        &mut self,
        rel: &str,
        open_column: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace_dir.clone() else {
            return;
        };
        let (canon, norm_rel) = match resolve_workspace_path(&root, rel, true) {
            Ok(pair) => pair,
            Err(err) => {
                self.status_text = SharedString::from(format!("Cannot open '{rel}': {err}"));
                cx.notify();
                return;
            }
        };

        let same_doc = self.workspace_active_doc.as_deref() == Some(norm_rel.as_str());
        self.workspace_active_doc = Some(norm_rel.clone());
        self.doc_title = SharedString::from(norm_rel.clone());
        if open_column && !self.zen_mode {
            self.doc_col_open = true;
        }
        self.clear_pending_ws_approvals();
        if !same_doc {
            self.active_table_sheet = 0;
            self.active_table_selected_col = None;
            self.active_table_page = 0;
        }
        self.persist_active_workspace();

        let cfg_override = self.table_delim_configs.get(&norm_rel).copied();
        let file_bytes = std::fs::metadata(&canon).map(|m| m.len()).unwrap_or(0);

        // Compact files (<= 256 KiB) parse in <2 ms synchronously for zero-flicker opening;
        // larger CSV/TSV/Excel files ALWAYS parse off the UI thread via spawn_blocking!
        if file_bytes <= 256 * 1024 {
            match load_workbook_file(&canon, &norm_rel, cfg_override) {
                Ok(wb) => {
                    self.apply_loaded_workbook(wb, &canon, window, cx);
                }
                Err(err) => {
                    self.active_table = None;
                    self.active_table_loading = false;
                    self.status_text = SharedString::from(format!("Table parse failed: {err}"));
                    cx.notify();
                }
            }
            return;
        }

        self.active_table_load_seq = self.active_table_load_seq.wrapping_add(1);
        let my_seq = self.active_table_load_seq;
        self.active_table_loading = true;
        self.status_text = SharedString::from(format!("Parsing {norm_rel} off-thread…"));
        cx.notify();

        let rt = self.rt.clone();
        let canon_bg = canon.clone();
        let rel_bg = norm_rel.clone();
        let handle = rt.spawn_blocking(move || load_workbook_file(&canon_bg, &rel_bg, cfg_override));

        cx.spawn(async move |this, cx| {
            let res = handle.await;
            let _ = this.update(cx, |app, cx| {
                if app.active_table_load_seq != my_seq {
                    return;
                }
                app.active_table_loading = false;
                match res {
                    Ok(Ok(wb)) => {
                        app.apply_loaded_workbook(wb, &canon, None, cx);
                    }
                    Ok(Err(err)) => {
                        app.active_table = None;
                        app.status_text =
                            SharedString::from(format!("Table parse failed: {err}"));
                    }
                    Err(e) => {
                        app.active_table = None;
                        app.status_text = SharedString::from(format!("Table worker error: {e}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_loaded_workbook(
        &mut self,
        wb: LoadedWorkbook,
        canon: &std::path::Path,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let rel = wb.rel_path.clone();
        if let Some(cfg) = wb.delimited {
            self.table_delim_configs.insert(rel.clone(), cfg);
        }
        if wb.kind.is_delimited() && wb.total_bytes <= 1_048_576 {
            if let Ok(raw) = std::fs::read_to_string(canon) {
                self.doc_content = SharedString::from(raw);
                self.sync_doc_views(window, cx);
            }
        } else {
            let summary = build_table_context_for_llm(&wb, 0, "", 20, false);
            self.doc_content = SharedString::from(summary);
            self.sync_doc_views(window, cx);
        }
        if self.active_table_sheet >= wb.sheets.len() {
            self.active_table_sheet = 0;
        }
        // Default selected column for the Column Summary Bar to first numeric col (or col 0)
        if let Some(sheet) = wb.active_sheet(self.active_table_sheet) {
            if self
                .active_table_selected_col
                .is_none_or(|c| c >= sheet.columns.len())
            {
                self.active_table_selected_col = sheet
                    .columns
                    .iter()
                    .find(|c| c.col_type.is_numeric())
                    .map(|c| c.index)
                    .or_else(|| (!sheet.columns.is_empty()).then_some(0));
            }
        }
        let rows = wb
            .active_sheet(self.active_table_sheet)
            .map_or(0, |s| s.rows.len());
        let cols = wb
            .active_sheet(self.active_table_sheet)
            .map_or(0, |s| s.columns.len());
        let ms = wb.parse_ms;
        self.active_table = Some(wb);
        self.active_table_loading = false;
        self.refresh_predictive_sources();
        self.status_text = SharedString::from(format!(
            "Loaded {rel} ({rows} rows × {cols} cols • {ms:.1} ms)"
        ));
        cx.notify();
    }

    fn update_active_table_delim_config(
        &mut self,
        f: impl FnOnce(&mut DelimitedConfig),
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(wb) = self.active_table.as_ref() else {
            return;
        };
        if !wb.kind.is_delimited() {
            return;
        }
        let rel = wb.rel_path.clone();
        let mut cfg = self
            .table_delim_configs
            .get(&rel)
            .copied()
            .or(wb.delimited)
            .unwrap_or_default();
        f(&mut cfg);
        self.table_delim_configs.insert(rel.clone(), cfg);
        self.active_table_page = 0;
        self.load_table_workspace_doc(&rel, false, window, cx);
    }

    fn export_active_table_quick(&mut self, to_xlsx: bool, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_dir.clone() else {
            return;
        };
        let Some(wb) = self.active_table.as_ref().cloned() else {
            return;
        };
        let stem = std::path::Path::new(&wb.rel_path)
            .with_extension("")
            .to_string_lossy()
            .to_string();
        let out_rel = if to_xlsx {
            format!("{stem}.xlsx")
        } else {
            format!("{stem}.csv")
        };
        match export_workbook_to_path(&root, &out_rel, &wb, self.active_table_sheet) {
            Ok((written_rel, bytes)) => {
                self.refresh_workspace_files();
                self.refresh_predictive_sources();
                self.status_text = SharedString::from(format!(
                    "Exported table -> {written_rel} ({:.1} KiB)",
                    bytes as f64 / 1024.0
                ));
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Table export failed: {err}"));
            }
        }
        cx.notify();
    }

    fn open_active_ws_doc_external(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace_dir.clone() else {
            return;
        };
        let target_rel = self
            .editing_ws_file
            .clone()
            .or_else(|| self.workspace_active_doc.clone());
        let Some(rel) = target_rel else {
            return;
        };
        if let Ok((abs, _)) = resolve_workspace_path(&root, &rel, false) {
            open_external_target(&format!("file://{}", abs.display()));
            self.status_text = SharedString::from(format!("Opened {}", abs.display()));
            cx.notify();
        }
    }

    fn start_edit_ws_file_in_prompt(
        &mut self,
        rel_opt: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        if let Some(active_edit) = self.editing_ws_file.clone()
            && (rel_opt.is_none() || rel_opt.as_deref() == Some(active_edit.as_str()))
        {
            let cur_text = self.prompt_input.read(cx).value().to_string();
            if cur_text == self.ws_edit_original_content {
                self.editing_ws_file = None;
                self.ws_edit_original_content.clear();
                let restored = std::mem::take(&mut self.ws_edit_saved_draft);
                self.prompt_input.update(cx, |ed, cx| {
                    ed.set_value(restored, window, cx);
                    ed.focus(window, cx);
                });
                self.open_workspace_doc(&active_edit, Some(window), cx);
                self.status_text = SharedString::from(format!(
                    "Closed editor for {active_edit} (no changes)"
                ));
            } else {
                self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
                self.status_text = SharedString::from(format!(
                    "Unsaved changes in {active_edit} — press Ctrl+Enter to commit or Ctrl+L to clear and discard changes"
                ));
            }
            cx.notify();
            return;
        }
        let Some(root) = self.workspace_dir.clone() else {
            self.status_text = SharedString::from("Attach a Workspace folder first (Alt+W)");
            cx.notify();
            return;
        };
        let rel = rel_opt
            .or_else(|| self.workspace_active_doc.clone())
            .or_else(|| self.workspace_files.first().map(|f| f.rel.clone()));
        let Some(rel) = rel else {
            self.status_text = SharedString::from("No Workspace file to edit — create one first");
            cx.notify();
            return;
        };
        if is_excel_path(std::path::Path::new(&rel)) {
            self.status_text = SharedString::from(
                "Excel workbooks are binary — ask Ollama (/write) for surgical cell/sheet edits, or run `/table export file.csv`",
            );
            cx.notify();
            return;
        }
        match read_workspace_file(&root, &rel) {
            Ok((norm_rel, content)) => {
                if self.editing_ws_file.is_none() {
                    self.ws_edit_saved_draft = self.prompt_input.read(cx).value().to_string();
                }
                self.editing_turn = None;
                self.clear_pending_ws_approvals();
                self.ws_panel_open = false;
                self.editing_ws_file = Some(norm_rel.clone());
                self.ws_edit_original_content = content.clone();
                self.workspace_active_doc = Some(norm_rel.clone());
                self.doc_col_open = true;
                self.doc_title = SharedString::from(norm_rel.clone());
                self.doc_content = SharedString::from(content.clone());
                self.prompt_input.update(cx, |ed, cx| {
                    ed.set_value(content, window, cx);
                    ed.focus(window, cx);
                });
                self.persist_active_workspace();
                self.sync_doc_views(Some(window), cx);
                self.status_text = SharedString::from(format!(
                    "Editing {norm_rel} — Ctrl+Enter commits • Alt+E / Ctrl+L closes • Vim :w / :wq"
                ));
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Edit failed: {err}"));
                cx.notify();
            }
        }
    }

    fn save_ws_file_from_prompt(
        &mut self,
        close_after: bool,
        discuss: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(rel) = self.editing_ws_file.clone() else {
            return;
        };
        let Some(root) = self.workspace_dir.clone() else {
            return;
        };
        let new_content = self.prompt_input.read(cx).value().to_string();
        match write_workspace_file(&root, &rel, &new_content, true) {
            Ok((norm_rel, diff)) => {
                self.doc_title = SharedString::from(norm_rel.clone());
                self.doc_content = SharedString::from(new_content);
                self.sync_doc_views(Some(window), cx);
                self.refresh_workspace_files();
                self.refresh_predictive_sources();
                if close_after {
                    self.editing_ws_file = None;
                    self.ws_edit_original_content.clear();
                    let next_prompt = if discuss {
                        format!("Let's discuss {norm_rel}: ")
                    } else {
                        std::mem::take(&mut self.ws_edit_saved_draft)
                    };
                    self.ws_edit_saved_draft.clear();
                    self.prompt_input.update(cx, |ed, cx| {
                        ed.set_value(next_prompt, window, cx);
                    });
                    self.status_text = SharedString::from(format!(
                        "Committed {norm_rel} (+{} / -{})",
                        diff.added, diff.removed
                    ));
                } else {
                    self.ws_edit_original_content = self.doc_content.to_string();
                    self.status_text = SharedString::from(format!(
                        "Saved {norm_rel} (+{} / -{}) — still editing",
                        diff.added, diff.removed
                    ));
                }
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Save failed: {err}"));
            }
        }
        cx.notify();
    }

    fn cancel_edit_ws_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rel) = self.editing_ws_file.take() else {
            return;
        };
        self.ws_edit_original_content.clear();
        let restored = std::mem::take(&mut self.ws_edit_saved_draft);
        self.prompt_input.update(cx, |ed, cx| {
            ed.set_value(restored, window, cx);
        });
        // Reload original on-disk content back into Column 2
        self.open_workspace_doc(&rel, Some(window), cx);
        self.status_text = SharedString::from(format!("Discarded unsaved edits to {rel}"));
        cx.notify();
    }

    fn current_pending_ws_approval(&self) -> Option<&PendingWsApproval> {
        self.pending_ws_approvals.get(self.pending_ws_idx)
    }

    fn clear_pending_ws_approvals(&mut self) {
        self.pending_ws_approvals.clear();
        self.pending_ws_idx = 0;
    }

    fn sync_pending_approval_diff_view(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let total = self.pending_ws_approvals.len();
        if total == 0 {
            self.pending_ws_idx = 0;
            return;
        }
        if self.pending_ws_idx >= total {
            self.pending_ws_idx = total - 1;
        }
        let pos = self.pending_ws_idx + 1;
        let pending = self.pending_ws_approvals[self.pending_ws_idx].clone();
        let queue_tag = if total > 1 {
            format!(" ({pos} of {total})")
        } else {
            String::new()
        };
        let diff_md = format!(
            "### Proposed edit{queue_tag} to `{}` (+{} / -{})\n\n```diff\n{}\n```\n",
            pending.rel_path,
            pending.diff.added,
            pending.diff.removed,
            if pending.diff.unified.trim().is_empty() {
                "(no line changes)".to_string()
            } else {
                pending.diff.unified.clone()
            }
        );
        self.doc_col_open = true;
        self.ws_panel_open = false;
        self.doc_title = SharedString::from(format!("Diff{queue_tag}: {}", pending.rel_path));
        self.doc_content = SharedString::from(diff_md);
        self.sync_doc_views(window, cx);
    }

    fn step_pending_ws_approval(
        &mut self,
        delta: isize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let len = self.pending_ws_approvals.len();
        if len <= 1 {
            return;
        }
        let next = ((self.pending_ws_idx as isize + delta).rem_euclid(len as isize)) as usize;
        self.pending_ws_idx = next;
        self.sync_pending_approval_diff_view(window, cx);
        if let Some(p) = self.current_pending_ws_approval() {
            self.status_text = SharedString::from(format!(
                "Review diff ({} of {len}): {} — Alt+Y Approve • Alt+Shift+Y Approve All • Alt+N Reject",
                self.pending_ws_idx + 1,
                p.rel_path
            ));
        }
        cx.notify();
    }

    fn propose_or_apply_table_patches(
        &mut self,
        patches: Vec<ProposedTablePatch>,
        cx: &mut Context<Self>,
    ) {
        if patches.is_empty() {
            return;
        }
        let Some(root) = self.workspace_dir.clone() else {
            return;
        };

        let mut prepared: Vec<PendingWsApproval> = Vec::new();
        let mut last_err: Option<String> = None;

        for patch in patches {
            let (target, norm_rel) = match resolve_workspace_path(&root, &patch.rel_path, false) {
                Ok(pair) => pair,
                Err(err) => {
                    last_err = Some(err.to_string());
                    continue;
                }
            };
            let Some(kind) = TableFileKind::from_path(&target) else {
                last_err = Some(format!("unsupported table file: {norm_rel}"));
                continue;
            };
            if !kind.is_writable() {
                last_err = Some(format!("{} is read-only", kind.label()));
                continue;
            }
            let base_wb = if let Some(active) = self.active_table.as_ref()
                && active.rel_path == norm_rel
            {
                active.clone()
            } else if target.is_file() {
                let cfg_override = self.table_delim_configs.get(&norm_rel).copied();
                match load_workbook_file(&target, &norm_rel, cfg_override) {
                    Ok(wb) => wb,
                    Err(err) => {
                        last_err = Some(err.to_string());
                        continue;
                    }
                }
            } else {
                LoadedWorkbook {
                    rel_path: norm_rel.clone(),
                    kind,
                    delimited: kind.is_delimited().then(|| DelimitedConfig {
                        delimiter: if kind == TableFileKind::Tsv { b'\t' } else { b',' },
                        ..DelimitedConfig::default()
                    }),
                    sheets: vec![jinrai_core::TableSheet::from_raw_rows(
                        patch.sheet.clone().unwrap_or_else(|| "Sheet1".to_string()),
                        Vec::new(),
                        true,
                    )],
                    total_bytes: 0,
                    parse_ms: 0.0,
                }
            };

            match apply_table_patch(&base_wb, &patch) {
                Ok((updated_wb, diff)) => {
                    prepared.push(PendingWsApproval {
                        rel_path: norm_rel,
                        new_content: String::new(),
                        diff,
                        workbook_write: Some(updated_wb),
                    });
                }
                Err(err) => {
                    last_err = Some(err.to_string());
                }
            }
        }

        if prepared.is_empty() {
            if let Some(err) = last_err {
                self.status_text = SharedString::from(format!("Table patch error: {err}"));
                cx.notify();
            }
            return;
        }

        match self.workspace_mode {
            WorkspaceMode::Yolo => {
                let mut written: Vec<String> = Vec::new();
                for item in prepared {
                    if let Some(wb) = item.workbook_write.as_ref()
                        && let Ok((rel, _)) =
                            write_workbook_file_with_backup(&root, &item.rel_path, wb, true)
                    {
                        written.push(rel);
                    }
                }
                if let Some(first) = written.first() {
                    self.load_table_workspace_doc(first, true, None, cx);
                    self.refresh_workspace_files();
                    self.persist_active_workspace();
                    self.refresh_predictive_sources();
                    self.status_text = SharedString::from(format!(
                        "YOLO updated table(s): {}",
                        written.join(", ")
                    ));
                }
            }
            WorkspaceMode::Approval => {
                let mut first_idx: Option<usize> = None;
                for item in prepared {
                    if let Some(existing) = self
                        .pending_ws_approvals
                        .iter()
                        .position(|p| p.rel_path == item.rel_path)
                    {
                        self.pending_ws_approvals[existing] = item;
                        if first_idx.is_none() {
                            first_idx = Some(existing);
                        }
                    } else {
                        let idx = self.pending_ws_approvals.len();
                        self.pending_ws_approvals.push(item);
                        if first_idx.is_none() {
                            first_idx = Some(idx);
                        }
                    }
                }
                self.pending_ws_idx = first_idx.unwrap_or(0);
                self.sync_pending_approval_diff_view(None, cx);
                let total = self.pending_ws_approvals.len();
                if let Some(cur) = self.current_pending_ws_approval() {
                    self.status_text = SharedString::from(if total == 1 {
                        format!(
                            "Review table diff for {} — Alt+Y Approve • Alt+N Reject",
                            cur.rel_path
                        )
                    } else {
                        format!(
                            "Review diffs ({} of {total}): {} — Alt+Y Approve • Alt+Shift+Y Approve All • Alt+N Reject",
                            self.pending_ws_idx + 1,
                            cur.rel_path
                        )
                    });
                }
            }
        }
        cx.notify();
    }

    fn propose_or_apply_ws_write(
        &mut self,
        proposal: ProposedFileWrite,
        cx: &mut Context<Self>,
    ) {
        self.propose_or_apply_ws_writes(vec![proposal], cx);
    }

    fn propose_or_apply_ws_writes(
        &mut self,
        proposals: Vec<ProposedFileWrite>,
        cx: &mut Context<Self>,
    ) {
        if proposals.is_empty() {
            return;
        }
        let Some(root) = self.workspace_dir.clone() else {
            return;
        };

        let mut prepared: Vec<PendingWsApproval> = Vec::new();
        let mut blocked_err: Option<String> = None;
        for proposal in proposals {
            match resolve_workspace_path(&root, &proposal.rel_path, false) {
                Ok((target, norm_rel)) => {
                    let old_content = if target.is_file() {
                        std::fs::read_to_string(&target).unwrap_or_default()
                    } else {
                        String::new()
                    };
                    let diff = unified_diff(&old_content, &proposal.new_content, &norm_rel);
                    prepared.push(PendingWsApproval {
                        rel_path: norm_rel,
                        new_content: proposal.new_content,
                        diff,
                        workbook_write: None,
                    });
                }
                Err(err) => {
                    blocked_err = Some(err.to_string());
                }
            }
        }
        if prepared.is_empty() {
            if let Some(err) = blocked_err {
                self.status_text = SharedString::from(format!("Blocked workspace write: {err}"));
                cx.notify();
            }
            return;
        }

        match self.workspace_mode {
            WorkspaceMode::Yolo => {
                let mut written: Vec<(String, DiffSummary, String)> = Vec::new();
                let mut last_err: Option<String> = None;
                for item in prepared {
                    match write_workspace_file(&root, &item.rel_path, &item.new_content, true) {
                        Ok((written_rel, d)) => {
                            written.push((written_rel, d, item.new_content));
                        }
                        Err(err) => {
                            last_err = Some(err.to_string());
                        }
                    }
                }
                if let Some((first_rel, first_d, first_content)) = written.first() {
                    self.workspace_active_doc = Some(first_rel.clone());
                    self.doc_col_open = true;
                    self.doc_title = SharedString::from(first_rel.clone());
                    self.doc_content = SharedString::from(first_content.clone());
                    self.sync_doc_views(None, cx);
                    self.refresh_workspace_files();
                    self.persist_active_workspace();
                    self.refresh_predictive_sources();
                    if written.len() == 1 {
                        self.status_text = SharedString::from(format!(
                            "YOLO saved {first_rel} (+{} / -{})",
                            first_d.added, first_d.removed
                        ));
                    } else {
                        let names = written
                            .iter()
                            .map(|(r, _, _)| r.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        self.status_text = SharedString::from(format!(
                            "YOLO saved {} files: {names}",
                            written.len()
                        ));
                    }
                } else if let Some(err) = last_err {
                    self.status_text = SharedString::from(format!("YOLO write failed: {err}"));
                }
            }
            WorkspaceMode::Approval => {
                let mut first_inserted_idx: Option<usize> = None;
                for item in prepared {
                    if let Some(existing_idx) = self
                        .pending_ws_approvals
                        .iter()
                        .position(|p| p.rel_path == item.rel_path)
                    {
                        self.pending_ws_approvals[existing_idx] = item;
                        if first_inserted_idx.is_none() {
                            first_inserted_idx = Some(existing_idx);
                        }
                    } else {
                        let idx = self.pending_ws_approvals.len();
                        self.pending_ws_approvals.push(item);
                        if first_inserted_idx.is_none() {
                            first_inserted_idx = Some(idx);
                        }
                    }
                }
                self.pending_ws_idx = first_inserted_idx.unwrap_or(0);
                self.sync_pending_approval_diff_view(None, cx);
                let total = self.pending_ws_approvals.len();
                if let Some(cur) = self.current_pending_ws_approval() {
                    if total == 1 {
                        self.status_text = SharedString::from(format!(
                            "Review diff for {} — Alt+Y Approve • Alt+N Reject",
                            cur.rel_path
                        ));
                    } else {
                        self.status_text = SharedString::from(format!(
                            "Review diffs ({} of {total}): {} — Alt+Y Approve • Alt+Shift+Y Approve All • Alt+N Reject",
                            self.pending_ws_idx + 1,
                            cur.rel_path
                        ));
                    }
                }
            }
        }
        cx.notify();
    }

    fn resolve_pending_ws_approval(
        &mut self,
        approve: bool,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.pending_ws_approvals.is_empty() {
            return;
        }
        let idx = self.pending_ws_idx.min(self.pending_ws_approvals.len() - 1);
        let req = self.pending_ws_approvals.remove(idx);
        if self.pending_ws_idx >= self.pending_ws_approvals.len() && !self.pending_ws_approvals.is_empty() {
            self.pending_ws_idx = self.pending_ws_approvals.len() - 1;
        }

        if !approve {
            if !self.pending_ws_approvals.is_empty() {
                self.sync_pending_approval_diff_view(window, cx);
                self.status_text = SharedString::from(format!(
                    "Rejected {} — {} remaining in approval queue",
                    req.rel_path,
                    self.pending_ws_approvals.len()
                ));
            } else {
                if let Some(active) = self.workspace_active_doc.clone() {
                    if self.editing_ws_file.as_deref() == Some(active.as_str()) {
                        let cur_txt = self.prompt_input.read(cx).value().to_string();
                        self.doc_title = SharedString::from(active);
                        self.doc_content = SharedString::from(cur_txt);
                        self.sync_doc_views(window, cx);
                    } else {
                        self.open_workspace_doc(&active, window, cx);
                    }
                }
                self.status_text = SharedString::from(format!("Rejected edit to {}", req.rel_path));
            }
            cx.notify();
            return;
        }

        let Some(root) = self.workspace_dir.clone() else {
            return;
        };
        let write_result: Result<(String, DiffSummary), anyhow::Error> =
            if let Some(wb) = req.workbook_write.as_ref() {
                write_workbook_file_with_backup(&root, &req.rel_path, wb, true)
                    .map(|(norm_rel, _)| (norm_rel, req.diff.clone()))
            } else {
                write_workspace_file(&root, &req.rel_path, &req.new_content, true)
            };
        match write_result {
            Ok((norm_rel, d)) => {
                self.workspace_active_doc = Some(norm_rel.clone());
                if self.editing_ws_file.as_deref() == Some(norm_rel.as_str())
                    && let Some(win) = window.as_deref_mut()
                {
                    self.ws_edit_original_content = req.new_content.clone();
                    self.prompt_input.update(cx, |ed, cx| {
                        ed.set_value(req.new_content.clone(), win, cx);
                    });
                }
                self.refresh_workspace_files();
                self.persist_active_workspace();
                self.refresh_predictive_sources();
                if !self.pending_ws_approvals.is_empty() {
                    self.sync_pending_approval_diff_view(window, cx);
                    self.status_text = SharedString::from(format!(
                        "Approved & saved {norm_rel} (+{} / -{}) — {} remaining",
                        d.added,
                        d.removed,
                        self.pending_ws_approvals.len()
                    ));
                } else if is_table_path(std::path::Path::new(&norm_rel)) {
                    self.load_table_workspace_doc(&norm_rel, true, window, cx);
                    self.status_text = SharedString::from(format!(
                        "Approved & saved {norm_rel} (+{} / -{})",
                        d.added, d.removed
                    ));
                } else {
                    self.doc_title = SharedString::from(norm_rel.clone());
                    self.doc_content = SharedString::from(req.new_content);
                    self.sync_doc_views(window, cx);
                    self.status_text = SharedString::from(format!(
                        "Approved & saved {norm_rel} (+{} / -{})",
                        d.added, d.removed
                    ));
                }
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Write failed: {err}"));
            }
        }
        cx.notify();
    }

    fn approve_all_pending_ws_approvals(
        &mut self,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.pending_ws_approvals.is_empty() {
            return;
        }
        let Some(root) = self.workspace_dir.clone() else {
            return;
        };
        let queued: Vec<PendingWsApproval> = std::mem::take(&mut self.pending_ws_approvals);
        self.pending_ws_idx = 0;

        let mut saved: Vec<(String, String)> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        for req in queued {
            let res: Result<String, anyhow::Error> = if let Some(wb) = req.workbook_write.as_ref() {
                write_workbook_file_with_backup(&root, &req.rel_path, wb, true).map(|(r, _)| r)
            } else {
                write_workspace_file(&root, &req.rel_path, &req.new_content, true).map(|(r, _)| r)
            };
            match res {
                Ok(norm_rel) => {
                    if self.editing_ws_file.as_deref() == Some(norm_rel.as_str())
                        && let Some(win) = window.as_deref_mut()
                    {
                        self.ws_edit_original_content = req.new_content.clone();
                        self.prompt_input.update(cx, |ed, cx| {
                            ed.set_value(req.new_content.clone(), win, cx);
                        });
                    }
                    saved.push((norm_rel, req.new_content));
                }
                Err(err) => {
                    errors.push(format!("{}: {err}", req.rel_path));
                }
            }
        }

        if let Some((last_rel, last_content)) = saved.last() {
            if is_table_path(std::path::Path::new(last_rel)) {
                self.load_table_workspace_doc(last_rel, true, window, cx);
            } else {
                self.workspace_active_doc = Some(last_rel.clone());
                self.doc_title = SharedString::from(last_rel.clone());
                self.doc_content = SharedString::from(last_content.clone());
                self.sync_doc_views(window, cx);
            }
        }
        self.refresh_workspace_files();
        self.persist_active_workspace();
        self.refresh_predictive_sources();

        if errors.is_empty() {
            let names = saved
                .iter()
                .map(|(r, _)| r.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            self.status_text = SharedString::from(format!(
                "Approved & saved all {} file(s): {names}",
                saved.len()
            ));
        } else {
            self.status_text = SharedString::from(format!(
                "Saved {} file(s); {} failed ({})",
                saved.len(),
                errors.len(),
                errors.join("; ")
            ));
        }
        cx.notify();
    }

    /// Rebuilds the gated predictive sources for all assets in the active session:
    /// - Workspace docs ONLY when Document column is open and workspace_dir is attached
    /// - ComfyUI images (both rendered turns in this session + session output folder, newest-first) ONLY when Diffusion is enabled
    fn refresh_predictive_sources(&mut self) {
        if self.doc_col_open {
            let ws_dir = self.workspace_dir.clone().or_else(|| {
                self.sessions
                    .iter()
                    .find(|s| s.id == self.active_session_id)
                    .and_then(|s| s.workspace_dir.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
            });
            self.cached_workspace_docs = ws_dir
                .and_then(|root| list_workspace_files(&root, 200).ok())
                .map(|entries| entries.into_iter().map(|e| e.rel).collect())
                .unwrap_or_default();
        } else {
            self.cached_workspace_docs.clear();
        }

        if self.diffusion_enabled {
            let sess_name = self.active_session_name();
            let mut merged = extract_session_turn_images(&self.turns, 100);
            let mut seen: std::collections::HashSet<String> =
                merged.iter().map(|s| s.to_lowercase()).collect();
            for img in list_comfy_session_images(&self.config.comfyui.output_dir, &sess_name, 100) {
                if seen.insert(img.to_lowercase()) {
                    merged.push(img);
                }
            }
            self.cached_comfy_images = merged;
        } else {
            self.cached_comfy_images.clear();
        }
        self.sync_predictive_snapshot();
    }

    fn sync_predictive_snapshot(&self) {
        if let Ok(mut snap) = self.predictive_snapshot.lock() {
            snap.history = self.prompt_history.clone();
            snap.session_vocab = self.session_vocab.clone();
            snap.doc_col_open = self.doc_col_open;
            snap.workspace_docs = if self.doc_col_open {
                self.cached_workspace_docs.clone()
            } else {
                Vec::new()
            };
            snap.diffusion_enabled = self.diffusion_enabled;
            snap.comfy_images = if self.diffusion_enabled {
                self.cached_comfy_images.clone()
            } else {
                Vec::new()
            };
        }
    }

    fn reload_session_prompt_intelligence(&mut self) {
        let db_hist = self
            .store
            .list_prompt_history(&self.active_session_id, 200)
            .unwrap_or_default();
        self.prompt_history = merge_session_prompt_history(&self.turns, &db_hist);
        self.history_cursor = None;
        self.history_saved_draft.clear();
        self.session_vocab = extract_session_vocab(&self.turns, &self.prompt_history, 300);
        self.refresh_predictive_sources();
        self.slash_matches.clear();
        self.ghost_suggestion = None;
    }

    fn set_prompt_text_at(
        &mut self,
        text: String,
        cursor: usize,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut safe_cur = cursor.min(text.len());
        while safe_cur > 0 && !text.is_char_boundary(safe_cur) {
            safe_cur -= 1;
        }
        self.prompt_input.update(cx, |ed, cx| {
            ed.set_value(text, window, cx);
            ed.set_selections(vec![(safe_cur..safe_cur, false)], cx);
            if focus {
                ed.focus(window, cx);
            }
        });
    }

    fn set_prompt_text_at_end(
        &mut self,
        text: String,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let end = text.len();
        self.set_prompt_text_at(text, end, focus, window, cx);
    }

    fn prompt_at_end_unselected(&self, cx: &App) -> bool {
        let ed = self.prompt_input.read(cx);
        let len = ed.value().len();
        len > 0 && ed.cursor() >= len && ed.selected_range().is_empty()
    }

    fn dict_completions_for_cursor(
        &self,
        prompt: &str,
        cursor: usize,
        limit: usize,
    ) -> Vec<String> {
        let (ws, _, raw_tok) = token_at_cursor(prompt, cursor);
        if raw_tok.is_empty()
            || raw_tok.starts_with('/')
            || raw_tok.starts_with('@')
            || raw_tok.contains("://")
            || raw_tok.contains('/')
            || raw_tok.contains('_')
        {
            return Vec::new();
        }
        let cur = cursor.min(prompt.len());
        if cur <= ws {
            return Vec::new();
        }
        let typed = &prompt[ws..cur];
        let core = typed.trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
        if core.chars().count() < 2
            || core
                .chars()
                .any(|c| !(c.is_alphabetic() || c == '\'' || c == '’'))
        {
            return Vec::new();
        }
        self.spell_checker
            .lock()
            .map(|c| c.complete_prefix(core, limit))
            .unwrap_or_default()
    }

    fn spell_suggestions_for_cursor(
        &self,
        prompt: &str,
        cursor: usize,
        include_when_disabled: bool,
    ) -> Vec<String> {
        if !self.spell_enabled && !include_when_disabled {
            return Vec::new();
        }
        let (_, _, raw_tok) = token_at_cursor(prompt, cursor);
        if raw_tok.is_empty()
            || raw_tok.starts_with('/')
            || raw_tok.starts_with('@')
            || raw_tok.contains("://")
            || raw_tok.contains('/')
            || raw_tok.contains('_')
        {
            return Vec::new();
        }
        let core = raw_tok.trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
        if core.chars().count() < 2
            || core.chars().any(|c| !(c.is_alphabetic() || c == '\'' || c == '’'))
        {
            return Vec::new();
        }
        // Skip ALL_CAPS acronyms & camelCase identifiers (matching check_text rules)
        if core.chars().all(|c| !c.is_alphabetic() || c.is_uppercase()) {
            return Vec::new();
        }
        let mut chars = core.chars();
        let _first = chars.next();
        if chars.any(char::is_uppercase) {
            return Vec::new();
        }
        let Ok(checker) = self.spell_checker.lock() else {
            return Vec::new();
        };
        if !checker.has_dictionary() || checker.is_word_correct(core) {
            return Vec::new();
        }
        checker.suggest(core, 6)
    }

    fn can_arrow_navigate_history(&self, cx: &App) -> bool {
        if self.editing_ws_file.is_some() || self.prompt_history.is_empty() {
            return false;
        }
        let val = self.prompt_input.read(cx).value();
        if val.is_empty() {
            return true;
        }
        if let Some(cur) = self.history_cursor {
            return self
                .prompt_history
                .get(cur)
                .map(|s| s.as_str() == val.as_ref())
                .unwrap_or(false);
        }
        false
    }

    fn on_prompt_changed(&mut self, cx: &mut Context<Self>) {
        let (prompt, cursor) = {
            let ed = self.prompt_input.read(cx);
            (ed.value().to_string(), ed.cursor())
        };
        if let Some(cur) = self.history_cursor
            && self
                .prompt_history
                .get(cur)
                .map(String::as_str)
                != Some(prompt.as_str())
        {
            self.history_cursor = None;
        }
        if self.editing_ws_file.is_some() {
            self.slash_matches.clear();
            self.ghost_suggestion = None;
            self.doc_content = SharedString::from(prompt);
            self.sync_doc_views(None, cx);
            cx.notify();
            return;
        }
        self.slash_matches = filter_slash_commands(&prompt);
        self.slash_selected_idx = 0;

        let spell_suggs = if self.predictive_popup_open {
            self.spell_suggestions_for_cursor(&prompt, cursor, true)
        } else {
            Vec::new()
        };
        let dict_suggs = self.dict_completions_for_cursor(&prompt, cursor, 10);
        let pctx = PredictiveContext {
            prompt: &prompt,
            cursor: Some(cursor),
            history: &self.prompt_history,
            session_vocab: &self.session_vocab,
            workspace_docs: if self.doc_col_open {
                &self.cached_workspace_docs
            } else {
                &[]
            },
            comfy_images: if self.diffusion_enabled {
                &self.cached_comfy_images
            } else {
                &[]
            },
            spell_suggestions: &spell_suggs,
            dict_completions: &dict_suggs,
        };
        self.ghost_suggestion = if cursor >= prompt.len() {
            compute_ghost_suggestion(&pctx)
        } else {
            None
        };
        if self.predictive_popup_open {
            self.predictive_items = suggest_completions(&pctx, 10);
            if self.predictive_items.is_empty() {
                self.predictive_popup_open = false;
                self.predictive_selected_idx = 0;
            } else {
                self.predictive_selected_idx = self
                    .predictive_selected_idx
                    .min(self.predictive_items.len() - 1);
            }
        }
        cx.notify();
    }

    fn open_history_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Context-aware Ctrl+R: in Vim Normal mode with Prompt focused, perform Vim Redo!
        if !self.history_popup_open
            && self.vim_enabled
            && self.vim.mode == VimMode::Normal
            && self.prompt_input.read(cx).focus_handle(cx).is_focused(window)
        {
            self.perform_vim_redo(window, cx);
            return;
        }
        // Pressing Ctrl+R while already open advances to the next older match (bash/fish style)
        if self.history_popup_open {
            if !self.history_matches.is_empty() {
                self.history_selected_idx =
                    (self.history_selected_idx + 1) % self.history_matches.len();
                cx.notify();
            }
            return;
        }
        self.slash_matches.clear();
        self.reload_session_prompt_intelligence();
        if self.prompt_history.is_empty() {
            self.status_text = SharedString::from("No prompt history yet in this session");
            cx.notify();
            return;
        }
        self.history_popup_open = true;
        self.history_selected_idx = 0;
        self.history_search_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
            inp.focus(window, cx);
        });
        self.recompute_history_matches(cx);
    }

    fn handle_history_keydown(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.history_popup_open {
            return;
        }
        let key = ev.keystroke.key.as_str();
        let ctrl = ev.keystroke.modifiers.control;
        if key == "down" || (ctrl && (key == "n" || key == "r")) {
            if !self.history_matches.is_empty() {
                self.history_selected_idx =
                    (self.history_selected_idx + 1) % self.history_matches.len();
                cx.notify();
            }
            cx.stop_propagation();
        } else if key == "up" || (ctrl && key == "p") {
            if !self.history_matches.is_empty() {
                let len = self.history_matches.len();
                self.history_selected_idx = (self.history_selected_idx + len - 1) % len;
                cx.notify();
            }
            cx.stop_propagation();
        } else if key == "enter" {
            self.accept_selected_history(window, cx);
            cx.stop_propagation();
        } else if key == "escape" {
            self.history_popup_open = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            cx.notify();
            cx.stop_propagation();
        }
    }

    fn recompute_history_matches(&mut self, cx: &mut Context<Self>) {
        let q = self.history_search_input.read(cx).value().to_string();
        self.history_matches = search_prompt_history(&self.prompt_history, &q, 10);
        self.history_selected_idx = 0;
        cx.notify();
    }

    fn accept_history_item(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(chosen) = self.history_matches.get(idx).cloned() {
            self.history_popup_open = false;
            self.history_cursor = None;
            self.set_prompt_text_at_end(chosen, true, window, cx);
            self.on_prompt_changed(cx);
            self.sync_vim_cursor(cx);
            self.status_text = SharedString::from("Loaded prompt from history");
            cx.notify();
        }
    }

    fn accept_selected_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.history_popup_open && !self.history_matches.is_empty() {
            self.accept_history_item(self.history_selected_idx, window, cx);
        }
    }

    fn step_history(&mut self, older: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt_history.is_empty() {
            return;
        }
        let len = self.prompt_history.len();
        if older {
            let next_idx = match self.history_cursor {
                None => {
                    self.history_saved_draft = self.prompt_input.read(cx).value().to_string();
                    len - 1
                }
                Some(0) => 0,
                Some(i) => i - 1,
            };
            self.history_cursor = Some(next_idx);
            let text = self.prompt_history[next_idx].clone();
            self.set_prompt_text_at_end(text, false, window, cx);
            self.on_prompt_changed(cx);
        } else if let Some(cur) = self.history_cursor {
            if cur + 1 < len {
                let next_idx = cur + 1;
                self.history_cursor = Some(next_idx);
                let text = self.prompt_history[next_idx].clone();
                self.set_prompt_text_at_end(text, false, window, cx);
            } else {
                self.history_cursor = None;
                let restored = std::mem::take(&mut self.history_saved_draft);
                self.set_prompt_text_at_end(restored, false, window, cx);
            }
            self.on_prompt_changed(cx);
        }
    }

    fn open_floating_completions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.history_popup_open = false;
        self.slash_matches.clear();
        self.refresh_predictive_sources();
        let (prompt, cursor) = {
            let ed = self.prompt_input.read(cx);
            (ed.value().to_string(), ed.cursor())
        };
        let spell_suggs = self.spell_suggestions_for_cursor(&prompt, cursor, true);
        let dict_suggs = self.dict_completions_for_cursor(&prompt, cursor, 10);
        let pctx = PredictiveContext {
            prompt: &prompt,
            cursor: Some(cursor),
            history: &self.prompt_history,
            session_vocab: &self.session_vocab,
            workspace_docs: if self.doc_col_open {
                &self.cached_workspace_docs
            } else {
                &[]
            },
            comfy_images: if self.diffusion_enabled {
                &self.cached_comfy_images
            } else {
                &[]
            },
            spell_suggestions: &spell_suggs,
            dict_completions: &dict_suggs,
        };
        let items = suggest_completions(&pctx, 10);
        if items.is_empty() {
            self.predictive_popup_open = false;
            self.predictive_items.clear();
            self.status_text = SharedString::from("No predictive completions for current input");
        } else {
            self.predictive_items = items;
            self.predictive_selected_idx = 0;
            self.predictive_popup_open = true;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
        }
        cx.notify();
    }

    fn accept_predictive_item(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(item) = self.predictive_items.get(idx).cloned() {
            self.predictive_popup_open = false;
            self.predictive_items.clear();
            self.predictive_selected_idx = 0;
            self.set_prompt_text_at(item.full_text, item.cursor_after, true, window, cx);
            self.on_prompt_changed(cx);
            self.sync_vim_cursor(cx);
            cx.notify();
        }
    }

    fn handle_predictive_keydown(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.predictive_popup_open {
            return false;
        }
        let key = ev.keystroke.key.as_str();
        let ctrl = ev.keystroke.modifiers.control;
        let len = self.predictive_items.len();
        if key == "down" || (ctrl && key == "n") {
            if len > 0 {
                self.predictive_selected_idx = (self.predictive_selected_idx + 1) % len;
                cx.notify();
            }
            cx.stop_propagation();
            return true;
        }
        if key == "up" || (ctrl && key == "p") {
            if len > 0 {
                self.predictive_selected_idx = (self.predictive_selected_idx + len - 1) % len;
                cx.notify();
            }
            cx.stop_propagation();
            return true;
        }
        if key == "enter" || key == "tab" {
            if len > 0 {
                self.accept_predictive_item(self.predictive_selected_idx, window, cx);
            } else {
                self.predictive_popup_open = false;
                cx.notify();
            }
            cx.stop_propagation();
            return true;
        }
        if key == "escape" {
            self.predictive_popup_open = false;
            self.predictive_items.clear();
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            cx.notify();
            cx.stop_propagation();
            return true;
        }
        false
    }

    fn toggle_spellcheck(&mut self, cx: &mut Context<Self>) {
        self.spell_enabled = !self.spell_enabled;
        let checker = if self.spell_enabled {
            Some(GpuSpellChecker {
                inner: self.spell_checker.clone(),
            })
        } else {
            None
        };
        self.prompt_input.update(cx, |ed, cx| {
            if let Some(c) = checker {
                ed.set_spell_checker(Some(Rc::new(c)), cx);
            } else {
                ed.set_spell_checker(None, cx);
            }
        });
        self.persist_config();
        let has_dict = self
            .spell_checker
            .lock()
            .map(|c| c.has_dictionary())
            .unwrap_or(false);
        self.status_text = SharedString::from(if self.spell_enabled {
            if has_dict {
                "Spellcheck ON (Hunspell + ~/.config/jinrai/dictionary.txt)"
            } else {
                "Spellcheck ON (no system en_US.dic found — personal dictionary active)"
            }
        } else {
            "Spellcheck OFF"
        });
        cx.notify();
    }

    /// Keeps Editor selection collapsed in Normal/Insert modes while `render_chat_column`
    /// paints a real pixel-exact solid accent block cursor at `EditorState::cursor_layout()`
    /// in Vim Normal mode (so Normal = solid block, Insert = crisp thin I-beam bar!).
    fn sync_vim_cursor(&mut self, cx: &mut Context<Self>) {
        if !self.vim_enabled || matches!(self.vim.mode, VimMode::Normal | VimMode::Insert) {
            self.prompt_input.update(cx, |ed, cx| {
                let pos = ed.selected_range().start;
                ed.set_selections(vec![(pos..pos, false)], cx);
            });
        }
    }

    fn toggle_vim_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.vim_enabled = !self.vim_enabled;
        self.vim.reset_pending();
        self.vim.cmdline.clear();
        self.vim.mode = VimMode::Normal;
        let show_lines = self.vim_enabled;
        self.prompt_input.update(cx, |ed, cx| {
            ed.set_line_number(show_lines, window, cx);
        });
        self.sync_vim_cursor(cx);
        self.persist_config();
        self.status_text = SharedString::from(if self.vim_enabled {
            "Prompt Vim mode ON (Esc=Normal block, i=Insert bar, ?=Help)"
        } else {
            "Prompt Vim mode OFF"
        });
        cx.notify();
    }

    fn show_vim_help_doc(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.help_modal = Some(HelpModalKind::Vim);
        self.ws_panel_open = false;
        self.comfy_modal_open = false;
        self.skills_modal_open = false;
        self.font_modal_open = false;
        cx.notify();
    }

    fn commit_vim_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cmd = self.vim_cmd_input.read(cx).value().to_string();
        self.vim.mode = VimMode::Normal;
        self.vim.cmdline.clear();
        self.vim.reset_pending();
        self.vim_cmd_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
        let (text, cursor) = {
            let ed = self.prompt_input.read(cx);
            (ed.value().to_string(), ed.selected_range().start)
        };
        let effects = self.vim.execute_ex_command(&cmd, &text, cursor);
        self.apply_vim_effects(effects, &text, cursor, window, cx);
        // Return focus straight back to the Prompt editor (unless `:help` opened a modal).
        if self.help_modal.is_none() {
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
        }
        cx.notify();
    }

    fn apply_vim_effects(
        &mut self,
        effects: Vec<VimEffect>,
        text: &str,
        cursor: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for eff in effects {
            match eff {
                VimEffect::None => {}
                VimEffect::UpdateBuffer {
                    text: new_text,
                    cursor: new_cur,
                } => {
                    if new_text != text {
                        self.vim_undo_stack.push((text.to_string(), cursor));
                        if self.vim_undo_stack.len() > 64 {
                            self.vim_undo_stack.remove(0);
                        }
                        self.vim_redo_stack.clear();
                    }
                    self.prompt_input.update(cx, |ed, cx| {
                        ed.set_value(new_text, window, cx);
                        ed.set_selections(vec![(new_cur..new_cur, false)], cx);
                    });
                    self.on_prompt_changed(cx);
                }
                VimEffect::MoveCursor(pos) => {
                    self.prompt_input.update(cx, |ed, cx| {
                        ed.set_selections(vec![(pos..pos, false)], cx);
                    });
                }
                VimEffect::SelectRange { anchor, head } => {
                    let (start, end, reversed) = if anchor <= head {
                        (anchor, head, false)
                    } else {
                        (head, anchor, true)
                    };
                    self.prompt_input.update(cx, |ed, cx| {
                        ed.set_selections(vec![(start..end, reversed)], cx);
                    });
                }
                VimEffect::Yank(yanked) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(yanked));
                }
                VimEffect::Undo => {
                    if let Some((prev_text, prev_cur)) = self.vim_undo_stack.pop() {
                        self.vim_redo_stack.push((text.to_string(), cursor));
                        self.prompt_input.update(cx, |ed, cx| {
                            ed.set_value(prev_text, window, cx);
                            ed.set_selections(vec![(prev_cur..prev_cur, false)], cx);
                        });
                        self.on_prompt_changed(cx);
                    }
                }
                VimEffect::Redo => {
                    self.perform_vim_redo(window, cx);
                }
                VimEffect::ShowHelp => {
                    self.show_vim_help_doc(window, cx);
                }
                VimEffect::LookupLexicon => {
                    self.open_lexicon_at_cursor(window, cx);
                }
                VimEffect::ExAction(act) => match act {
                    VimExAction::SendOrSave { close_after } => {
                        if self.editing_ws_file.is_some() {
                            self.save_ws_file_from_prompt(close_after, false, window, cx);
                        } else {
                            self.send_prompt(window, cx);
                        }
                    }
                    VimExAction::ClearOrQuit { .. } => {
                        if self.editing_ws_file.is_some() {
                            self.cancel_edit_ws_file(window, cx);
                        } else {
                            self.clear_prompt_undoable(window, cx);
                        }
                    }
                    VimExAction::SetSpell(on) => {
                        if self.spell_enabled != on {
                            self.toggle_spellcheck(cx);
                        }
                    }
                    VimExAction::DisableVim => {
                        if self.vim_enabled {
                            self.toggle_vim_mode(window, cx);
                        }
                    }
                    VimExAction::DelegateSlash(cmd, arg) => {
                        let full = if arg.is_empty() {
                            cmd
                        } else {
                            format!("{cmd} {arg}")
                        };
                        self.prompt_input.update(cx, |ed, cx| {
                            ed.set_value(full, window, cx);
                        });
                        self.send_prompt(window, cx);
                    }
                },
            }
        }
        if !self.vim.status_msg.is_empty() {
            self.status_text = SharedString::from(self.vim.status_msg.clone());
        }
        self.sync_vim_cursor(cx);
    }

    fn perform_vim_redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (text, cursor) = {
            let ed = self.prompt_input.read(cx);
            (ed.value().to_string(), ed.selected_range().start)
        };
        if let Some((next_text, next_cur)) = self.vim_redo_stack.pop() {
            self.vim_undo_stack.push((text, cursor));
            self.prompt_input.update(cx, |ed, cx| {
                ed.set_value(next_text, window, cx);
                ed.set_selections(vec![(next_cur..next_cur, false)], cx);
            });
            self.on_prompt_changed(cx);
            self.sync_vim_cursor(cx);
        }
    }

    fn handle_prompt_vim_keydown(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.vim_enabled || self.vim.mode == VimMode::Command {
            return;
        }
        // Never intercept Ctrl/Alt/Super chords (Ctrl+Enter, Ctrl+R, Ctrl+L, Ctrl+Space, Alt+E, etc.)
        if ev.keystroke.modifiers.control
            || ev.keystroke.modifiers.alt
            || ev.keystroke.modifiers.platform
        {
            return;
        }
        let key = ev.keystroke.key.as_str();
        let key_char = ev.keystroke.key_char.as_deref();
        // Never let Vim swallow Esc when Lexicon or another transient popover is open!
        if key == "escape"
            && (self.lexicon_open
                || self.history_popup_open
                || self.predictive_popup_open
                || !self.slash_matches.is_empty())
        {
            return;
        }
        if self.vim.mode == VimMode::Insert && key != "escape" {
            return;
        }

        let was_mode = self.vim.mode;
        let text = self.prompt_input.read(cx).value().to_string();
        let cursor = if self.vim.mode == VimMode::Normal {
            self.prompt_input.read(cx).selected_range().start
        } else {
            self.prompt_input.read(cx).cursor()
        };
        let clip = cx.read_from_clipboard().and_then(|c| c.text());
        let (consumed, effects) =
            self.vim
                .handle_key(key, key_char, &text, cursor, clip.as_deref());
        if !consumed {
            return;
        }
        cx.stop_propagation();

        if was_mode != VimMode::Command && self.vim.mode == VimMode::Command {
            self.history_popup_open = false;
            self.predictive_popup_open = false;
            self.predictive_items.clear();
            self.slash_matches.clear();
            self.vim.cmdline.clear();
            self.vim_cmd_input.update(cx, |inp, cx| {
                inp.set_value("", window, cx);
                inp.focus(window, cx);
            });
            cx.notify();
            return;
        }

        self.apply_vim_effects(effects, &text, cursor, window, cx);
        cx.notify();
    }

    fn accept_completion_text(
        &mut self,
        full_text: String,
        cursor_after: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.slash_matches.clear();
        self.ghost_suggestion = None;
        self.set_prompt_text_at(full_text, cursor_after, true, window, cx);
        self.on_prompt_changed(cx);
    }

    fn accept_slash_item(
        &mut self,
        idx: usize,
        execute_if_no_arg: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(spec) = self.slash_matches.get(idx).copied() else {
            return;
        };
        self.slash_matches.clear();
        let text = if spec.needs_arg {
            format!("{} ", spec.cmd)
        } else {
            spec.cmd.to_string()
        };
        self.set_prompt_text_at_end(text, true, window, cx);
        if execute_if_no_arg && !spec.needs_arg {
            self.send_prompt(window, cx);
        } else {
            self.on_prompt_changed(cx);
        }
    }

    fn accept_active_suggestion(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.predictive_popup_open && !self.predictive_items.is_empty() {
            self.accept_predictive_item(self.predictive_selected_idx, window, cx);
            return true;
        }
        if self.history_popup_open && !self.history_matches.is_empty() {
            self.accept_history_item(self.history_selected_idx, window, cx);
            return true;
        }
        if !self.slash_matches.is_empty() {
            self.accept_slash_item(self.slash_selected_idx, false, window, cx);
            return true;
        }
        if self.prompt_at_end_unselected(cx)
            && let Some(ghost) = self.ghost_suggestion.clone()
        {
            self.accept_completion_text(ghost.full_text, ghost.cursor_after, window, cx);
            return true;
        }
        false
    }

    fn open_find_bar(&mut self, cx: &mut Context<Self>) {
        self.find_bar_open = !self.find_bar_open;
        if self.find_bar_open {
            self.recompute_find_matches(cx);
        } else {
            cx.notify();
        }
    }

    fn recompute_find_matches(&mut self, cx: &mut Context<Self>) {
        let q = self.find_input.read(cx).value().to_string();
        match count_matches(
            &self.cached_transcript_raw,
            &q,
            self.find_regex,
            self.find_case,
        ) {
            Ok(n) => {
                self.find_match_count = n;
                self.find_error = None;
            }
            Err(err) => {
                self.find_match_count = 0;
                self.find_error = Some(SharedString::from(err));
            }
        }
        cx.notify();
    }

    // ─── Unified Searchable Picker Engine (Session, Model, WorkspaceDoc, ComfyUI) ───

    fn picker_display_label(&self, kind: PickerKind) -> SharedString {
        match kind {
            PickerKind::Session => SharedString::from(self.active_session_name()),
            PickerKind::Model => SharedString::from(self.selected_model.clone()),
            PickerKind::WorkspaceDoc => {
                SharedString::from(self.workspace_active_doc.clone().unwrap_or_default())
            }
            PickerKind::ComfyWorkflow => {
                SharedString::from(self.comfy_active_workflow.clone().unwrap_or_default())
            }
            PickerKind::ComfyAspect => self
                .config
                .comfyui
                .aspect_ratio
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| SharedString::from(s.to_string()))
                .unwrap_or_else(|| comfy_default_ar_label(self.active_comfy_workflow_summary().as_ref())),
            PickerKind::ComfySampler => self
                .config
                .comfyui
                .sampler_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| SharedString::from(s.to_string()))
                .unwrap_or_else(|| {
                    comfy_default_str_label(
                        self.active_comfy_workflow_summary()
                            .as_ref()
                            .and_then(|w| w.info.defaults.sampler_name.as_deref()),
                    )
                }),
            PickerKind::ComfyScheduler => self
                .config
                .comfyui
                .scheduler
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| SharedString::from(s.to_string()))
                .unwrap_or_else(|| {
                    comfy_default_str_label(
                        self.active_comfy_workflow_summary()
                            .as_ref()
                            .and_then(|w| w.info.defaults.scheduler.as_deref()),
                    )
                }),
            PickerKind::UiFont => {
                let s = self.config.ui.ui_font.trim();
                if s.is_empty() {
                    format_default_with_star("System Default")
                } else {
                    SharedString::from(s.to_string())
                }
            }
            PickerKind::MonoFont => {
                let s = self.config.ui.mono_font.trim();
                if s.is_empty() {
                    format_default_with_star("System Mono")
                } else {
                    SharedString::from(s.to_string())
                }
            }
            PickerKind::DocFont => {
                let s = self.config.ui.doc_font.trim();
                if s.is_empty() {
                    format_default_with_star("Match UI")
                } else {
                    SharedString::from(s.to_string())
                }
            }
            PickerKind::TableDelimiter => {
                let lbl = self
                    .active_table
                    .as_ref()
                    .and_then(|wb| wb.delimited)
                    .map(|c| c.delimiter_label())
                    .unwrap_or_else(|| "Comma (,)".to_string());
                SharedString::from(lbl)
            }
            PickerKind::TableWriteQuotes => {
                let lbl = self
                    .active_table
                    .as_ref()
                    .and_then(|wb| wb.delimited)
                    .map(|c| c.quote_on_write.label())
                    .unwrap_or("Minimal");
                SharedString::from(lbl)
            }
        }
    }

    fn picker_items_and_current(&self, kind: PickerKind) -> (Vec<SharedString>, usize) {
        match kind {
            PickerKind::Session => {
                let items: Vec<SharedString> = self
                    .sessions
                    .iter()
                    .map(|s| SharedString::from(s.name.clone()))
                    .collect();
                let idx = self
                    .sessions
                    .iter()
                    .position(|s| s.id == self.active_session_id)
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::Model => {
                let mut items: Vec<SharedString> = self
                    .models
                    .iter()
                    .map(|m| SharedString::from(m.name.clone()))
                    .collect();
                if !self.selected_model.is_empty()
                    && !items.iter().any(|n| n.as_ref() == self.selected_model)
                {
                    items.insert(0, SharedString::from(self.selected_model.clone()));
                }
                let idx = items
                    .iter()
                    .position(|n| n.as_ref() == self.selected_model)
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::WorkspaceDoc => {
                let items: Vec<SharedString> = self
                    .workspace_files
                    .iter()
                    .map(|f| SharedString::from(f.rel.clone()))
                    .collect();
                let cur = self.workspace_active_doc.as_deref().unwrap_or("");
                let idx = items.iter().position(|n| n.as_ref() == cur).unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyWorkflow => {
                let items: Vec<SharedString> = self
                    .comfy_workflows
                    .iter()
                    .map(|w| SharedString::from(w.stem.clone()))
                    .collect();
                let cur = self.comfy_active_workflow.as_deref().unwrap_or("");
                let idx = items.iter().position(|n| n.as_ref() == cur).unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyAspect => {
                let wf = self.active_comfy_workflow_summary();
                let mut items: Vec<SharedString> = vec![comfy_default_ar_label(wf.as_ref())];
                if !self.comfy_server_info.aspect_ratios.is_empty() {
                    items.extend(
                        self.comfy_server_info
                            .aspect_ratios
                            .iter()
                            .cloned()
                            .map(SharedString::from),
                    );
                } else {
                    items.extend(
                        COMFY_DEFAULT_ASPECT_RATIOS
                            .iter()
                            .map(|s| SharedString::from(*s)),
                    );
                }
                let idx = self
                    .config
                    .comfyui
                    .aspect_ratio
                    .as_deref()
                    .and_then(|cur| {
                        items
                            .iter()
                            .enumerate()
                            .skip(1)
                            .find(|(_, s)| s.as_ref() == cur)
                            .map(|(i, _)| i)
                    })
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfySampler => {
                let wf = self.active_comfy_workflow_summary();
                let mut items: Vec<SharedString> = vec![comfy_default_str_label(
                    wf.as_ref()
                        .and_then(|w| w.info.defaults.sampler_name.as_deref()),
                )];
                if !self.comfy_server_info.samplers.is_empty() {
                    items.extend(
                        self.comfy_server_info
                            .samplers
                            .iter()
                            .cloned()
                            .map(SharedString::from),
                    );
                } else {
                    items.extend(
                        COMFY_DEFAULT_SAMPLERS
                            .iter()
                            .map(|s| SharedString::from(*s)),
                    );
                }
                let idx = self
                    .config
                    .comfyui
                    .sampler_name
                    .as_deref()
                    .and_then(|cur| {
                        items
                            .iter()
                            .enumerate()
                            .skip(1)
                            .find(|(_, s)| s.as_ref() == cur)
                            .map(|(i, _)| i)
                    })
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyScheduler => {
                let wf = self.active_comfy_workflow_summary();
                let mut items: Vec<SharedString> = vec![comfy_default_str_label(
                    wf.as_ref()
                        .and_then(|w| w.info.defaults.scheduler.as_deref()),
                )];
                if !self.comfy_server_info.schedulers.is_empty() {
                    items.extend(
                        self.comfy_server_info
                            .schedulers
                            .iter()
                            .cloned()
                            .map(SharedString::from),
                    );
                } else {
                    items.extend(
                        COMFY_DEFAULT_SCHEDULERS
                            .iter()
                            .map(|s| SharedString::from(*s)),
                    );
                }
                let idx = self
                    .config
                    .comfyui
                    .scheduler
                    .as_deref()
                    .and_then(|cur| {
                        items
                            .iter()
                            .enumerate()
                            .skip(1)
                            .find(|(_, s)| s.as_ref() == cur)
                            .map(|(i, _)| i)
                    })
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::UiFont => {
                let items = build_curated_font_choices(
                    &self.installed_fonts,
                    "System Default",
                    &[
                        "Adwaita Sans",
                        "Inter",
                        "Noto Sans",
                        "IBM Plex Sans",
                        "Liberation Sans",
                        "Cantarell",
                        "iA Writer Quattro S",
                    ],
                    &self.config.ui.ui_font,
                );
                let cur = self.config.ui.ui_font.trim();
                let idx = if cur.is_empty() {
                    0
                } else {
                    items
                        .iter()
                        .enumerate()
                        .skip(1)
                        .find(|(_, s)| s.eq_ignore_ascii_case(cur))
                        .map(|(i, _)| i)
                        .unwrap_or(0)
                };
                (items, idx)
            }
            PickerKind::MonoFont => {
                let items = build_curated_font_choices(
                    &self.installed_fonts,
                    "System Mono",
                    &[
                        "JetBrainsMono Nerd Font",
                        "JetBrains Mono",
                        "iA Writer Mono S",
                        "iA Writer Duo S",
                        "iA Writer Duospace",
                        "Adwaita Mono",
                        "Cascadia Mono",
                        "Fira Code",
                        "IBM Plex Mono",
                        "Liberation Mono",
                        "DejaVu Sans Mono",
                    ],
                    &self.config.ui.mono_font,
                );
                let cur = self.config.ui.mono_font.trim();
                let idx = if cur.is_empty() {
                    0
                } else {
                    items
                        .iter()
                        .enumerate()
                        .skip(1)
                        .find(|(_, s)| s.eq_ignore_ascii_case(cur))
                        .map(|(i, _)| i)
                        .unwrap_or(0)
                };
                (items, idx)
            }
            PickerKind::DocFont => {
                let items = build_curated_font_choices(
                    &self.installed_fonts,
                    "Match UI",
                    &[
                        "iA Writer Quattro S",
                        "iA Writer Duo S",
                        "Noto Serif",
                        "Liberation Serif",
                        "Literata",
                        "Georgia",
                        "Adwaita Sans",
                        "Noto Sans",
                    ],
                    &self.config.ui.doc_font,
                );
                let cur = self.config.ui.doc_font.trim();
                let idx = if cur.is_empty() {
                    0
                } else {
                    items
                        .iter()
                        .enumerate()
                        .skip(1)
                        .find(|(_, s)| s.eq_ignore_ascii_case(cur))
                        .map(|(i, _)| i)
                        .unwrap_or(0)
                };
                (items, idx)
            }
            PickerKind::TableDelimiter => {
                let cur_byte = self
                    .active_table
                    .as_ref()
                    .and_then(|wb| wb.delimited)
                    .map(|c| c.delimiter)
                    .unwrap_or(b',');
                let presets: &[(u8, &'static str)] = &[
                    (b',', "Comma (,)"),
                    (b'\t', "Tab (\\t)"),
                    (b'|', "Pipe (|)"),
                    (b';', "Semicolon (;)"),
                    (b' ', "Space ( )"),
                    (b':', "Colon (:)"),
                    (b'^', "Caret (^)"),
                    (b'~', "Tilde (~)"),
                ];
                let mut items: Vec<SharedString> = presets
                    .iter()
                    .map(|(_, l)| SharedString::from(*l))
                    .collect();
                let idx = if let Some(pos) = presets.iter().position(|(b, _)| *b == cur_byte) {
                    pos
                } else {
                    items.push(SharedString::from(format!("Custom ({})", cur_byte as char)));
                    items.len() - 1
                };
                (items, idx)
            }
            PickerKind::TableWriteQuotes => {
                let cur = self
                    .active_table
                    .as_ref()
                    .and_then(|wb| wb.delimited)
                    .map(|c| c.quote_on_write)
                    .unwrap_or(QuoteWritePolicy::Minimal);
                let items = vec![
                    SharedString::from("All"),
                    SharedString::from("Minimal"),
                    SharedString::from("Never"),
                ];
                let idx = match cur {
                    QuoteWritePolicy::Always => 0,
                    QuoteWritePolicy::Minimal => 1,
                    QuoteWritePolicy::Never => 2,
                };
                (items, idx)
            }
        }
    }

    fn open_picker(&mut self, kind: PickerKind, window: &mut Window, cx: &mut Context<Self>) {
        // Close competing transient popups so focus & arrows belong exclusively to this picker.
        self.history_popup_open = false;
        self.predictive_popup_open = false;
        self.predictive_items.clear();
        self.slash_matches.clear();
        if !kind.is_modal_picker() {
            self.global_search_open = false;
        }
        if kind.is_font_modal() && self.installed_fonts.is_empty() {
            self.installed_fonts = cx.text_system().all_font_names();
        }
        let (items, cur_idx) = self.picker_items_and_current(kind);
        self.active_picker = Some(kind);
        self.picker_all_items = items.clone();
        self.picker_filtered = items;
        self.picker_selected_idx = cur_idx.min(self.picker_filtered.len().saturating_sub(1));
        self.picker_scroll.scroll_to_item(self.picker_selected_idx);
        self.picker_search_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
            inp.focus(window, cx);
        });
        cx.notify();
    }

    fn toggle_picker(&mut self, kind: PickerKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_picker == Some(kind) {
            self.close_picker(window, cx);
        } else {
            self.open_picker(kind, window, cx);
        }
    }

    fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prev = self.active_picker.take();
        self.picker_all_items.clear();
        self.picker_filtered.clear();
        self.picker_selected_idx = 0;
        if let Some(kind) = prev {
            if kind.is_modal_picker() {
                self.root_focus_handle.focus(window, cx);
            } else {
                self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            }
        }
        cx.notify();
    }

    fn recompute_picker_matches(&mut self, cx: &mut Context<Self>) {
        let Some(kind) = self.active_picker else {
            return;
        };
        let q = self
            .picker_search_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        if q.is_empty() {
            let (items, cur_idx) = self.picker_items_and_current(kind);
            self.picker_all_items = items.clone();
            self.picker_filtered = items;
            self.picker_selected_idx = cur_idx.min(self.picker_filtered.len().saturating_sub(1));
        self.picker_scroll.scroll_to_item(self.picker_selected_idx);
        } else {
            let mut prefix_hits = Vec::new();
            let mut sub_hits = Vec::new();
            for item in &self.picker_all_items {
                let low = item.to_lowercase();
                if low.starts_with(&q) {
                    prefix_hits.push(item.clone());
                } else if low.contains(&q) {
                    sub_hits.push(item.clone());
                }
            }
            prefix_hits.extend(sub_hits);
            if kind == PickerKind::TableDelimiter {
                let raw_q = self.picker_search_input.read(cx).value().to_string();
                if let Some(ch_byte) = DelimitedConfig::parse_delimiter(&raw_q) {
                    let custom_lbl = SharedString::from(format!("Custom ({})", ch_byte as char));
                    if !prefix_hits
                        .iter()
                        .any(|s| parse_delim_picker_label(s.as_ref()) == Some(ch_byte))
                    {
                        prefix_hits.insert(0, custom_lbl);
                    }
                }
            }
            self.picker_filtered = prefix_hits;
            self.picker_selected_idx = 0;
            self.picker_scroll.scroll_to_item(0);
        }
        cx.notify();
    }

    fn confirm_selected_picker_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kind) = self.active_picker else {
            return;
        };
        let Some(chosen) = self.picker_filtered.get(self.picker_selected_idx).cloned() else {
            self.close_picker(window, cx);
            return;
        };
        self.confirm_picker_item(kind, chosen, window, cx);
    }

    fn confirm_picker_item(
        &mut self,
        kind: PickerKind,
        chosen: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_picker = None;
        self.picker_all_items.clear();
        self.picker_filtered.clear();
        self.picker_selected_idx = 0;

        match kind {
            PickerKind::Session => {
                if let Some(sid) = self
                    .sessions
                    .iter()
                    .find(|s| s.name == chosen.as_ref())
                    .map(|s| s.id.clone())
                {
                    self.select_session(sid, window, cx);
                }
            }
            PickerKind::Model => {
                self.selected_model = chosen.to_string();
                let _ = self
                    .store
                    .update_session_model(&self.active_session_id, &self.selected_model);
                if let Some(s) = self
                    .sessions
                    .iter_mut()
                    .find(|s| s.id == self.active_session_id)
                {
                    s.model = self.selected_model.clone();
                }
                self.refresh_gpu_telemetry(cx);
                self.status_text = SharedString::from(format!("Model: {}", self.selected_model));
            }
            PickerKind::WorkspaceDoc => {
                self.open_workspace_doc(chosen.as_ref(), Some(window), cx);
            }
            PickerKind::ComfyWorkflow => {
                self.set_session_comfy_workflow(chosen.as_ref(), cx);
            }
            PickerKind::ComfyAspect => {
                let s = chosen.as_ref().trim();
                self.config.comfyui.aspect_ratio = if is_auto_dropdown_label(s) {
                    None
                } else {
                    Some(s.to_string())
                };
                self.persist_config();
            }
            PickerKind::ComfySampler => {
                let s = chosen.as_ref().trim();
                self.config.comfyui.sampler_name = if is_auto_dropdown_label(s) {
                    None
                } else {
                    Some(s.to_string())
                };
                self.persist_config();
            }
            PickerKind::ComfyScheduler => {
                let s = chosen.as_ref().trim();
                self.config.comfyui.scheduler = if is_auto_dropdown_label(s) {
                    None
                } else {
                    Some(s.to_string())
                };
                self.persist_config();
            }
            PickerKind::UiFont => {
                let s = chosen.as_ref().trim();
                self.config.ui.ui_font = if is_auto_dropdown_label(s) {
                    String::new()
                } else {
                    s.to_string()
                };
                self.apply_current_theme(Some(window), cx);
                self.persist_config();
                self.status_text = SharedString::from(format!(
                    "UI font: {}",
                    if self.config.ui.ui_font.is_empty() {
                        "System Default"
                    } else {
                        &self.config.ui.ui_font
                    }
                ));
            }
            PickerKind::MonoFont => {
                let s = chosen.as_ref().trim();
                self.config.ui.mono_font = if is_auto_dropdown_label(s) {
                    String::new()
                } else {
                    s.to_string()
                };
                self.apply_current_theme(Some(window), cx);
                self.persist_config();
                self.status_text = SharedString::from(format!(
                    "Prompt / Mono font: {}",
                    if self.config.ui.mono_font.is_empty() {
                        "System Mono"
                    } else {
                        &self.config.ui.mono_font
                    }
                ));
            }
            PickerKind::DocFont => {
                let s = chosen.as_ref().trim();
                self.config.ui.doc_font = if is_auto_dropdown_label(s) {
                    String::new()
                } else {
                    s.to_string()
                };
                self.persist_config();
                self.status_text = SharedString::from(format!(
                    "Document font: {}",
                    if self.config.ui.doc_font.is_empty() {
                        "Match UI"
                    } else {
                        &self.config.ui.doc_font
                    }
                ));
            }
            PickerKind::TableDelimiter => {
                if let Some(delim) = parse_delim_picker_label(chosen.as_ref()) {
                    self.update_active_table_delim_config(
                        |c| c.delimiter = delim,
                        Some(window),
                        cx,
                    );
                }
            }
            PickerKind::TableWriteQuotes => {
                if let Some(pol) = QuoteWritePolicy::parse(chosen.as_ref()) {
                    self.update_active_table_delim_config(
                        |c| c.quote_on_write = pol,
                        Some(window),
                        cx,
                    );
                }
            }
        }

        if kind.is_modal_picker() {
            self.root_focus_handle.focus(window, cx);
        } else {
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
        }
        cx.notify();
    }

    fn open_global_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.global_search_open = !self.global_search_open;
        if self.global_search_open {
            self.find_bar_open = false;
            self.active_picker = None;
            self.history_popup_open = false;
            self.predictive_popup_open = false;
            self.slash_matches.clear();
            self.global_search_selected_idx = 0;
            self.global_search_scroll.scroll_to_item(0);
            self.global_search_input
                .update(cx, |inp, cx| inp.focus(window, cx));
            self.recompute_global_search(cx);
        } else {
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            cx.notify();
        }
    }

    fn recompute_global_search(&mut self, cx: &mut Context<Self>) {
        let q = self.global_search_input.read(cx).value().trim().to_string();
        if q.is_empty() {
            self.global_search_hits.clear();
            self.global_search_selected_idx = 0;
            self.global_search_scroll.scroll_to_item(0);
            cx.notify();
            return;
        }
        let mut hits = self.store.search_global(&q, 40).unwrap_or_default();
        if self.global_search_all {
            let ql = q.to_lowercase();
            for s in &self.sessions {
                let meta = format!(
                    "{} {} {} {}",
                    s.name,
                    s.model,
                    s.api_base,
                    s.workspace_dir.as_deref().unwrap_or("")
                );
                if meta.to_lowercase().contains(&ql)
                    && !hits.iter().any(|h| h.session_id == s.id && h.role == "settings")
                {
                    let mut parts = vec![
                        format!("Model: {}", s.model),
                        format!("API: {}", s.api_base),
                    ];
                    if let Some(ws) = s.workspace_dir.as_deref()
                        && !ws.is_empty()
                    {
                        parts.push(format!("Workspace: {ws}"));
                    }
                    hits.push(SearchHit {
                        session_id: s.id.clone(),
                        session_name: s.name.clone(),
                        turn_id: format!("meta-{}", s.id),
                        role: "settings".to_string(),
                        model: s.model.clone(),
                        snippet: parts.join("  •  "),
                    });
                }
            }
        }
        self.global_search_hits = hits;
        self.global_search_selected_idx = 0;
        self.global_search_scroll.scroll_to_item(0);
        cx.notify();
    }

    fn accept_global_search_hit(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hit) = self.global_search_hits.get(idx).cloned() else {
            return;
        };
        self.global_search_open = false;
        self.select_session(hit.session_id, window, cx);
        self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
        cx.notify();
    }

    fn accept_selected_global_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.global_search_hits.is_empty() {
            self.recompute_global_search(cx);
        }
        if !self.global_search_hits.is_empty() {
            let idx = self
                .global_search_selected_idx
                .min(self.global_search_hits.len() - 1);
            self.accept_global_search_hit(idx, window, cx);
        }
    }

    fn ensure_lexicon_loaded(&mut self) -> bool {
        if self.lexicon_store.is_none()
            && let Ok(store) = LexiconStore::open_readonly(&self.lexicon_db_path)
            && store.is_installed()
        {
            self.lexicon_store = Some(store);
        }
        self.lexicon_store.is_some()
    }

    fn active_lexicon_word(&self) -> Option<String> {
        self.lexicon_scratch_word
            .clone()
            .or_else(|| self.lexicon_span.as_ref().map(|(_, _, w)| w.clone()))
    }

    fn lexicon_search_focused(&self, window: &Window, cx: &App) -> bool {
        self.lexicon_search_input.focus_handle(cx).is_focused(window)
    }

    /// Keeps keyboard focus anchored inside the Lexicon popover/prompt after clicking popover buttons
    /// or background so `Esc`, `↑`/`↓`, `Tab`, and `Enter` always stay live.
    fn refocus_lexicon_popover(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.lexicon_replace_span || self.lexicon_span.is_none() {
            self.lexicon_search_input
                .update(cx, |inp, cx| inp.focus(window, cx));
        } else {
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
        }
    }

    fn open_lexicon_at_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Close competing transient prompt popups so keys belong cleanly to Lexicon
        self.history_popup_open = false;
        self.predictive_popup_open = false;
        self.predictive_items.clear();
        self.slash_matches.clear();

        let (text, cursor) = {
            let ed = self.prompt_input.read(cx);
            let pos = if self.vim_enabled && self.vim.mode == VimMode::Normal {
                ed.selected_range().start
            } else {
                ed.cursor()
            };
            (ed.value().to_string(), pos)
        };
        let span = word_span_at_cursor(&text, cursor);
        let sentence = extract_sentence_at_cursor(&text, cursor);

        self.lexicon_span = span.clone();
        self.lexicon_replace_span = span.is_some();
        self.lexicon_scratch_word = None;
        self.lexicon_history.clear();
        self.lexicon_suggestions.clear();
        self.lexicon_sentence = sentence;
        self.lexicon_tab_full_def = false;
        self.lexicon_ai_picks.clear();
        self.lexicon_ai_note = None;
        self.lexicon_ai_busy = false;
        self.lexicon_selected_idx = 0;
        self.lexicon_scroll.scroll_to_item(0);
        self.lexicon_open = true;

        if let Some((_, _, ref w)) = span {
            let w_val = w.clone();
            self.lexicon_search_input.update(cx, |inp, cx| {
                inp.set_value(w_val, window, cx);
            });
            self.refresh_lexicon_lookup(cx);
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
        } else {
            self.lexicon_search_input.update(cx, |inp, cx| {
                inp.set_value("", window, cx);
                inp.focus(window, cx);
            });
            self.refresh_lexicon_lookup(cx);
        }
        cx.notify();
    }

    fn lookup_lexicon_word_scratch(
        &mut self,
        word: String,
        push_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let trimmed = word.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if push_history
            && let Some(prev) = self.active_lexicon_word()
            && !prev.eq_ignore_ascii_case(&trimmed)
        {
            self.lexicon_history.push(prev);
            if self.lexicon_history.len() > 32 {
                self.lexicon_history.remove(0);
            }
        }
        self.lexicon_scratch_word = Some(trimmed.clone());
        self.lexicon_ai_picks.clear();
        self.lexicon_ai_note = None;
        self.lexicon_suggestions.clear();
        self.lexicon_selected_idx = 0;
        self.lexicon_scroll.scroll_to_item(0);
        self.lexicon_search_input.update(cx, |inp, cx| {
            inp.set_value(trimmed, window, cx);
        });
        self.refresh_lexicon_lookup(cx);
        cx.notify();
    }

    fn accept_lexicon_suggestion(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picked) = self.lexicon_suggestions.get(idx).cloned() else {
            return;
        };
        // Pick the corrected spelling and immediately load its full definition + synonyms
        self.lookup_lexicon_word_scratch(picked, true, window, cx);
    }

    fn lexicon_go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prev) = self.lexicon_history.pop() else {
            return;
        };
        let matches_span = self
            .lexicon_span
            .as_ref()
            .is_some_and(|(_, _, w)| w.eq_ignore_ascii_case(&prev) && self.lexicon_history.is_empty());
        self.lexicon_scratch_word = if matches_span {
            None
        } else {
            Some(prev.clone())
        };
        self.lexicon_ai_picks.clear();
        self.lexicon_ai_note = None;
        self.lexicon_suggestions.clear();
        self.lexicon_selected_idx = 0;
        self.lexicon_scroll.scroll_to_item(0);
        self.lexicon_search_input.update(cx, |inp, cx| {
            inp.set_value(prev, window, cx);
        });
        self.refresh_lexicon_lookup(cx);
        cx.notify();
    }

    fn submit_lexicon_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.lexicon_search_input.read(cx).value().trim().to_string();
        if typed.is_empty() {
            return;
        }
        let active = self.active_lexicon_word().unwrap_or_default();
        if !typed.eq_ignore_ascii_case(&active) || self.lexicon_entry.is_none() {
            // Explicit fresh search: scratch mode (does not overwrite an unrelated cursor word)
            self.lexicon_replace_span = false;
            self.lookup_lexicon_word_scratch(typed, true, window, cx);
        } else if !self.lexicon_suggestions.is_empty() {
            self.accept_lexicon_suggestion(self.lexicon_selected_idx, window, cx);
        } else if !self.lexicon_candidates.is_empty() && !self.lexicon_tab_full_def {
            self.accept_lexicon_synonym(self.lexicon_selected_idx, window, cx);
        }
    }

    fn refresh_lexicon_lookup(&mut self, cx: &mut Context<Self>) {
        self.lexicon_candidates.clear();
        self.lexicon_suggestions.clear();
        self.lexicon_entry = None;
        if !self.ensure_lexicon_loaded() {
            cx.notify();
            return;
        }
        let Some(word) = self.active_lexicon_word() else {
            cx.notify();
            return;
        };
        let ws = self.workspace_dir.clone();
        let entry = self
            .lexicon_store
            .as_ref()
            .map(|st| st.lookup(&word, self.lexicon_register, ws.as_deref()));
        if let Some(entry) = entry {
            if entry.is_empty() {
                let mut spell_hints: Vec<String> = Vec::new();
                if let Ok(sc) = self.spell_checker.lock() {
                    spell_hints.extend(sc.suggest(&word, 16));
                    spell_hints.extend(sc.complete_prefix(&word, 8));
                }
                if let Some(st) = self.lexicon_store.as_ref() {
                    self.lexicon_suggestions = st.suggest_words(&word, &spell_hints, 10);
                }
                self.lexicon_entry = Some(entry);
                self.lexicon_selected_idx = 0;
                self.lexicon_scroll.scroll_to_item(0);
            } else {
                let mut candidates = Vec::new();
                let mut seen = std::collections::HashSet::new();
                for (ai_word, ai_note) in &self.lexicon_ai_picks {
                    if seen.insert(ai_word.to_lowercase()) {
                        candidates.push(LexiconSynonym {
                            word: ai_word.clone(),
                            source: "ai".to_string(),
                            register_tags: Vec::new(),
                            gloss_hint: None,
                            ai_note: Some(ai_note.clone()),
                        });
                    }
                }
                for syn in entry.selectable_synonyms(40) {
                    if seen.insert(syn.word.to_lowercase()) {
                        candidates.push(syn);
                    }
                }
                self.lexicon_candidates = candidates;
                self.lexicon_entry = Some(entry);
                self.lexicon_selected_idx = 0;
                self.lexicon_scroll.scroll_to_item(0);
            }
        }
        cx.notify();
    }

    fn cycle_lexicon_register(&mut self, cx: &mut Context<Self>) {
        self.lexicon_register = self.lexicon_register.next();
        self.lexicon_ai_picks.clear();
        self.lexicon_ai_note = None;
        self.refresh_lexicon_lookup(cx);
        self.status_text = SharedString::from(format!(
            "Lexicon register: {} — {}",
            self.lexicon_register.label(),
            self.lexicon_register.description()
        ));
        cx.notify();
    }

    fn accept_lexicon_synonym(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(syn) = self.lexicon_candidates.get(idx).cloned() else {
            return;
        };
        self.apply_lexicon_word(&syn.word, window, cx);
    }

    fn apply_lexicon_word(&mut self, chosen: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (text, cur) = {
            let ed = self.prompt_input.read(cx);
            (ed.value().to_string(), ed.cursor())
        };
        if self.lexicon_replace_span
            && let Some((start, end, orig_word)) = self.lexicon_span.clone()
            && start <= end
            && end <= text.len()
            && text.is_char_boundary(start)
            && text.is_char_boundary(end)
        {
            let replacement = match_word_case(&orig_word, chosen);
            if self.vim_enabled {
                self.vim_undo_stack.push((text.clone(), cur));
                if self.vim_undo_stack.len() > 100 {
                    self.vim_undo_stack.remove(0);
                }
                self.vim_redo_stack.clear();
            }
            let mut next = String::with_capacity(text.len() + replacement.len());
            next.push_str(&text[..start]);
            next.push_str(&replacement);
            let new_cur = if self.vim_enabled && self.vim.mode == VimMode::Normal {
                start
            } else {
                start + replacement.len()
            };
            next.push_str(&text[end..]);
            self.lexicon_open = false;
            self.set_prompt_text_at(next, new_cur, true, window, cx);
            self.status_text =
                SharedString::from(format!("Replaced '{orig_word}' → '{replacement}'"));
            cx.notify();
            return;
        }

        // Scratch / blank-space mode: insert chosen word at the prompt cursor
        let ins_pos = cur.min(text.len());
        if text.is_char_boundary(ins_pos) {
            if self.vim_enabled {
                self.vim_undo_stack.push((text.clone(), cur));
                if self.vim_undo_stack.len() > 100 {
                    self.vim_undo_stack.remove(0);
                }
                self.vim_redo_stack.clear();
            }
            let mut next = String::with_capacity(text.len() + chosen.len());
            next.push_str(&text[..ins_pos]);
            next.push_str(chosen);
            let new_cur = ins_pos + chosen.len();
            next.push_str(&text[ins_pos..]);
            self.lexicon_open = false;
            self.set_prompt_text_at(next, new_cur, true, window, cx);
            self.status_text = SharedString::from(format!("Inserted '{chosen}'"));
            cx.notify();
        } else {
            self.lexicon_open = false;
            cx.notify();
        }
    }

    fn run_lexicon_ai_fit(&mut self, cx: &mut Context<Self>) {
        if self.lexicon_ai_busy {
            return;
        }
        let Some(word) = self.active_lexicon_word() else {
            return;
        };
        let Some(entry) = self.lexicon_entry.as_ref() else {
            return;
        };
        let allowed: Vec<String> = entry
            .selectable_synonyms(35)
            .into_iter()
            .map(|s| s.word)
            .collect();
        if allowed.is_empty() {
            self.status_text = SharedString::from("No synonyms available for AI Fit reranking");
            cx.notify();
            return;
        }
        let model = self.selected_model.trim().to_string();
        if model.is_empty() {
            self.status_text = SharedString::from("Select an Ollama model first for AI Fit");
            cx.notify();
            return;
        }

        let msgs = build_ai_fit_prompt(&word, &self.lexicon_sentence, &allowed, self.lexicon_register);
        let api_base = self.api_base.clone();
        let ctx_override = self.ctx_override;
        let rt = self.rt.clone();
        self.lexicon_ai_busy = true;
        self.status_text = SharedString::from(format!("AI Fit ({model}): ranking synonyms for '{word}'…"));
        cx.notify();

        let (tx, mut rx) = mpsc::unbounded_channel::<StreamDelta>();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_bg = cancel.clone();
        rt.spawn(async move {
            let Ok(client) = OllamaClient::new(api_base) else {
                let _ = tx.send(StreamDelta::Error("invalid Ollama URL".to_string()));
                return;
            };
            let opts = ChatOptions {
                num_ctx: ctx_override,
                temperature: Some(0.25),
                repeat_penalty: Some(1.05),
            };
            let _ = client
                .chat_stream(&model, &msgs, Some(false), Some(&opts), cancel_bg, tx)
                .await;
        });

        cx.spawn(async move |this, cx| {
            let mut acc = String::new();
            let mut err_msg: Option<String> = None;
            while let Some(delta) = rx.recv().await {
                match delta {
                    StreamDelta::Content(s) => acc.push_str(&s),
                    StreamDelta::Error(e) => {
                        err_msg = Some(e);
                        break;
                    }
                    StreamDelta::Done { .. } | StreamDelta::Cancelled => break,
                    StreamDelta::Thinking(_) => {}
                }
            }
            let _ = this.update(cx, |app, cx| {
                app.lexicon_ai_busy = false;
                if let Some(err) = err_msg {
                    app.status_text = SharedString::from(format!("AI Fit error: {err}"));
                } else {
                    let picks = parse_ai_fit_response(&acc, &allowed);
                    if picks.is_empty() {
                        app.status_text =
                            SharedString::from("AI Fit returned no matching candidates");
                    } else {
                        let count = picks.len();
                        app.lexicon_ai_picks = picks;
                        app.lexicon_tab_full_def = false;
                        app.refresh_lexicon_lookup(cx);
                        app.status_text = SharedString::from(format!(
                            "AI Fit ranked top {count} synonyms for '{word}'"
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_lexicon_ask_ai(&mut self, cx: &mut Context<Self>) {
        if self.lexicon_ai_busy {
            return;
        }
        let Some(entry) = self.lexicon_entry.as_ref().cloned() else {
            self.status_text = SharedString::from("Look up a word first to Ask AI");
            cx.notify();
            return;
        };
        let model = self.selected_model.trim().to_string();
        if model.is_empty() {
            self.status_text = SharedString::from("Select an Ollama model first for Ask AI");
            cx.notify();
            return;
        }

        let word = entry.word.clone();
        let msgs = build_lexicon_nuance_prompt(&entry, self.lexicon_register);
        let api_base = self.api_base.clone();
        let ctx_override = self.ctx_override;
        let rt = self.rt.clone();
        self.lexicon_ai_busy = true;
        self.lexicon_ai_note = Some(format!("Asking {model} about '{word}'…"));
        self.status_text = SharedString::from(format!("Lexicon Ask AI ({model}): '{word}'…"));
        cx.notify();

        let (tx, mut rx) = mpsc::unbounded_channel::<StreamDelta>();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_bg = cancel.clone();
        rt.spawn(async move {
            let Ok(client) = OllamaClient::new(api_base) else {
                let _ = tx.send(StreamDelta::Error("invalid Ollama URL".to_string()));
                return;
            };
            let opts = ChatOptions {
                num_ctx: ctx_override,
                temperature: Some(0.35),
                repeat_penalty: Some(1.05),
            };
            let _ = client
                .chat_stream(&model, &msgs, Some(false), Some(&opts), cancel_bg, tx)
                .await;
        });

        cx.spawn(async move |this, cx| {
            let mut acc = String::new();
            let mut err_msg: Option<String> = None;
            while let Some(delta) = rx.recv().await {
                match delta {
                    StreamDelta::Content(s) => {
                        acc.push_str(&s);
                        let snap = acc.trim().to_string();
                        let _ = this.update(cx, |app, cx| {
                            app.lexicon_ai_note = Some(snap);
                            cx.notify();
                        });
                    }
                    StreamDelta::Error(e) => {
                        err_msg = Some(e);
                        break;
                    }
                    StreamDelta::Done { .. } | StreamDelta::Cancelled => break,
                    StreamDelta::Thinking(_) => {}
                }
            }
            let _ = this.update(cx, |app, cx| {
                app.lexicon_ai_busy = false;
                if let Some(err) = err_msg {
                    app.lexicon_ai_note = Some(format!("Ask AI error: {err}"));
                    app.status_text = SharedString::from(format!("Ask AI error: {err}"));
                } else {
                    let final_note = acc.trim().to_string();
                    app.lexicon_ai_note = if final_note.is_empty() {
                        Some("Model returned no nuance note.".to_string())
                    } else {
                        Some(final_note)
                    };
                    app.status_text =
                        SharedString::from(format!("Lexicon Ask AI ready for '{word}'"));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_lexicon_install(&mut self, pack: LexiconPack, cx: &mut Context<Self>) {
        if self.lexicon_install_progress.is_some() {
            return;
        }
        let db_path = self.lexicon_db_path.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(cancel.clone());
        let init = LexiconProgress {
            stage: "Starting".to_string(),
            detail: format!("Preparing {} lexicon pack…", pack.as_str()),
            fraction: Some(0.0),
        };
        self.status_text = SharedString::from(init.format_status());
        self.lexicon_install_progress = Some(init);
        cx.notify();

        let (tx, mut rx) = mpsc::unbounded_channel::<LexiconProgress>();
        let rt = self.rt.clone();
        let handle = rt.spawn(async move {
            install_lexicon(&db_path, pack, &cancel, |p| {
                let _ = tx.send(p);
            })
            .await
        });

        cx.spawn(async move |this, cx| {
            while let Some(prog) = rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        app.status_text = SharedString::from(prog.format_status());
                        app.lexicon_install_progress = Some(prog);
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let res = handle.await;
            let _ = this.update(cx, |app, cx| {
                app.lexicon_install_progress = None;
                app.cancel_flag = None;
                match res {
                    Ok(Ok(status)) => {
                        app.lexicon_store = None;
                        app.ensure_lexicon_loaded();
                        app.status_text = SharedString::from(format!(
                            "Lexicon ready ({} senses, {} thesaurus roots)",
                            status.sense_count, status.moby_count
                        ));
                        if app.lexicon_open {
                            app.refresh_lexicon_lookup(cx);
                        }
                    }
                    Ok(Err(err)) => {
                        app.status_text = SharedString::from(format!("Lexicon install: {err}"));
                    }
                    Err(e) => {
                        app.status_text = SharedString::from(format!("Lexicon task error: {e}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn close_overlays(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut changed = false;
        if self.active_picker.is_some() {
            self.close_picker(window, cx);
            return;
        } else if self.pending_delete_session.take().is_some() {
            changed = true;
        } else if self.pending_delete_turn.take().is_some() {
            changed = true;
        } else if self.lexicon_open {
            self.lexicon_open = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.help_modal.is_some() {
            self.help_modal = None;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.ai_drawer_busy {
            self.stop_ai_drawer(cx);
            return;
        } else if self.ai_drawer_open {
            self.ai_drawer_open = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.font_modal_open {
            self.font_modal_open = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.skills_modal_open {
            self.skills_modal_open = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.comfy_modal_open {
            self.comfy_modal_open = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.ws_panel_open {
            self.ws_panel_open = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.history_popup_open {
            self.history_popup_open = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.predictive_popup_open {
            self.predictive_popup_open = false;
            self.predictive_items.clear();
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if !self.slash_matches.is_empty() {
            self.slash_matches.clear();
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.global_search_open {
            self.global_search_open = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.find_bar_open {
            self.find_bar_open = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.renaming_session {
            self.renaming_session = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.editing_turn.is_some() {
            self.cancel_edit_last_entry(window, cx);
            return;
        } else if self.vim_enabled && self.vim.mode != VimMode::Normal {
            // Belt-and-suspenders: guarantee Escape ALWAYS leaves Vim Insert/Visual/Command -> Normal!
            let was_insert = self.vim.mode == VimMode::Insert;
            let was_command = self.vim.mode == VimMode::Command;
            self.vim.mode = VimMode::Normal;
            self.vim.cmdline.clear();
            self.vim.reset_pending();
            if was_command {
                self.vim_cmd_input
                    .update(cx, |inp, cx| inp.set_value("", window, cx));
                self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            } else if was_insert {
                self.prompt_input.update(cx, |ed, cx| {
                    let cur = ed.cursor();
                    if cur > 0 {
                        let txt = ed.value().to_string();
                        let prev = txt[..cur.min(txt.len())]
                            .char_indices()
                            .next_back()
                            .map(|(i, _)| i)
                            .unwrap_or(0);
                        ed.set_selections(vec![(prev..prev, false)], cx);
                    }
                });
            }
            self.sync_vim_cursor(cx);
            self.status_text = SharedString::from("-- NORMAL --");
            changed = true;
        } else if self.busy {
            self.stop_generation(cx);
            return;
        }
        if changed {
            cx.notify();
        }
    }

    fn show_shortcuts_doc(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.help_modal == Some(HelpModalKind::Shortcuts) {
            self.help_modal = None;
            cx.notify();
            return;
        }
        self.help_modal = Some(HelpModalKind::Shortcuts);
        self.ws_panel_open = false;
        self.comfy_modal_open = false;
        self.skills_modal_open = false;
        self.font_modal_open = false;
        cx.notify();
    }

    fn apply_current_theme(&self, window: Option<&mut Window>, cx: &mut App) {
        apply_jinrai_theme_with_fonts(
            self.dark_mode,
            self.config.ui.follow_omarchy_theme,
            self.config.ui.font_size,
            &self.config.ui.ui_font,
            &self.config.ui.mono_font,
            window,
            cx,
        );
    }

    fn toggle_theme_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dark_mode = !self.dark_mode;
        self.apply_current_theme(Some(window), cx);
        self.persist_config();
        self.status_text = SharedString::from(if self.dark_mode {
            "Theme: Dark"
        } else {
            "Theme: Light"
        });
        cx.notify();
    }

    fn adjust_font_size(&mut self, delta: Option<f32>, window: &mut Window, cx: &mut Context<Self>) {
        let next = match delta {
            Some(d) => (self.config.ui.font_size + d).clamp(10.0, 24.0),
            None => 14.0,
        };
        self.config.ui.font_size = next;
        self.apply_current_theme(Some(window), cx);
        self.persist_config();
        self.status_text = SharedString::from(format!("Font size: {:.0}px", next));
        cx.notify();
    }

    fn cycle_session(&mut self, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.sessions.len() <= 1 {
            return;
        }
        let Some(cur) = self
            .sessions
            .iter()
            .position(|s| s.id == self.active_session_id)
        else {
            return;
        };
        let len = self.sessions.len() as i32;
        let next = (cur as i32 + delta).rem_euclid(len) as usize;
        let target_id = self.sessions[next].id.clone();
        self.select_session(target_id, window, cx);
    }

    fn toggle_skills_modal(&mut self, cx: &mut Context<Self>) {
        self.skills_modal_open = !self.skills_modal_open;
        if self.skills_modal_open {
            self.ws_panel_open = false;
            self.comfy_modal_open = false;
            self.font_modal_open = false;
            self.help_modal = None;
            self.discovered_skills = discover_user_skills();
        }
        cx.notify();
    }

    fn toggle_font_modal(&mut self, cx: &mut Context<Self>) {
        self.font_modal_open = !self.font_modal_open;
        if self.font_modal_open {
            self.ws_panel_open = false;
            self.comfy_modal_open = false;
            self.skills_modal_open = false;
            self.help_modal = None;
            if self.installed_fonts.is_empty() {
                self.installed_fonts = cx.text_system().all_font_names();
            }
        }
        cx.notify();
    }

    fn adjust_doc_font_scale(&mut self, delta: Option<f32>, cx: &mut Context<Self>) {
        let next = match delta {
            Some(d) => ((self.config.ui.doc_font_scale + d) * 100.0).round() / 100.0,
            None => 1.0,
        }
        .clamp(0.85, 1.5);
        self.config.ui.doc_font_scale = next;
        self.persist_config();
        self.status_text = SharedString::from(format!("Document font scale: {:.0}%", next * 100.0));
        cx.notify();
    }

    fn toggle_zen_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.zen_mode {
            self.ws_panel_open = false;
            self.comfy_modal_open = false;
            self.skills_modal_open = false;
            self.font_modal_open = false;
            self.help_modal = None;
            self.global_search_open = false;
            self.find_bar_open = false;
            self.active_picker = None;
            self.history_popup_open = false;
            self.predictive_popup_open = false;
            self.slash_matches.clear();

            self.zen_mode = true;
            if self.editing_ws_file.is_none()
                && self.workspace_dir.is_some()
                && (self.workspace_active_doc.is_some() || !self.workspace_files.is_empty())
            {
                self.start_edit_ws_file_in_prompt(None, window, cx);
                self.zen_auto_opened_doc = self.editing_ws_file.is_some();
            } else {
                self.zen_auto_opened_doc = false;
            }
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            self.status_text = SharedString::from(
                "Zen Mode — Ctrl+I AI Drawer • Ctrl+S Save • Alt+D Preview • Ctrl+Shift+Z Exit",
            );
        } else {
            self.ai_drawer_open = false;
            self.active_picker = None;
            if self.zen_auto_opened_doc && self.editing_ws_file.is_some() {
                self.save_ws_file_from_prompt(true, false, window, cx);
            }
            self.zen_mode = false;
            self.zen_auto_opened_doc = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            self.status_text = SharedString::from("Exited Zen Mode");
        }
        cx.notify();
    }

    fn save_active_doc_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing_ws_file.is_some() {
            self.save_ws_file_from_prompt(false, false, window, cx);
        } else {
            self.status_text =
                SharedString::from("No Workspace file open in editor (press Alt+E to edit active doc)");
            cx.notify();
        }
    }

    fn toggle_ai_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ai_drawer_open {
            self.ai_drawer_open = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            cx.notify();
            return;
        }
        self.history_popup_open = false;
        self.predictive_popup_open = false;
        self.predictive_items.clear();
        self.slash_matches.clear();
        self.lexicon_open = false;
        self.active_picker = None;
        self.ai_drawer_open = true;
        self.ai_drawer_input.update(cx, |inp, cx| inp.focus(window, cx));
        cx.notify();
    }

    fn stop_ai_drawer(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = self.ai_drawer_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.ai_drawer_busy = false;
        self.status_text = SharedString::from("Stopped AI Drawer generation");
        cx.notify();
    }

    fn set_ai_drawer_reply(&mut self, md: String, cx: &mut Context<Self>) {
        self.ai_drawer_reply_raw = md.clone();
        self.ai_drawer_md_state.update(cx, |st, cx| {
            st.set_text(&md, cx);
        });
        cx.notify();
    }

    fn insert_ai_drawer_at_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.ai_drawer_reply_raw.trim().to_string();
        if text.is_empty() {
            return;
        }
        let (cur_val, pos) = {
            let ed = self.prompt_input.read(cx);
            (ed.value().to_string(), ed.cursor().min(ed.value().len()))
        };
        let mut next = String::with_capacity(cur_val.len() + text.len() + 4);
        let prefix = &cur_val[..pos];
        let suffix = &cur_val[pos..];
        next.push_str(prefix);
        if !prefix.is_empty() && !prefix.ends_with('\n') && !prefix.ends_with(' ') {
            next.push_str("\n\n");
        }
        next.push_str(&text);
        let new_pos = next.len();
        if !suffix.is_empty() && !suffix.starts_with('\n') {
            next.push('\n');
        }
        next.push_str(suffix);

        self.prompt_input.update(cx, |ed, cx| {
            ed.set_value(next.clone(), window, cx);
            ed.set_selections(vec![(new_pos..new_pos, false)], cx);
            ed.focus(window, cx);
        });
        self.on_prompt_changed(cx);
        self.ai_drawer_open = false;
        self.status_text = SharedString::from("Inserted AI Drawer reply at cursor");
        cx.notify();
    }

    fn copy_ai_drawer_reply(&mut self, cx: &mut Context<Self>) {
        let text = self.ai_drawer_reply_raw.trim().to_string();
        if text.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.status_text = SharedString::from("Copied AI Drawer reply");
        cx.notify();
    }

    fn run_ai_drawer_command(&mut self, raw_cmd: String, window: &mut Window, cx: &mut Context<Self>) {
        let raw = raw_cmd.trim().to_string();
        if raw.is_empty() || self.ai_drawer_busy {
            return;
        }
        self.ai_drawer_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });

        let live_prose = self.prompt_input.read(cx).value().to_string();
        let active_rel = self
            .editing_ws_file
            .clone()
            .or_else(|| self.workspace_active_doc.clone());

        // Instant zero-token local slash commands inside the AI Drawer
        if let Some((cmd, arg)) = parse_slash_command(&raw) {
            match cmd.cmd {
                "/radar" => {
                    let target_text = if self.editing_ws_file.is_some() || !live_prose.trim().is_empty() {
                        live_prose
                    } else {
                        self.doc_content.to_string()
                    };
                    let label = active_rel.unwrap_or_else(|| "Draft".to_string());
                    let banned = self
                        .workspace_dir
                        .as_deref()
                        .and_then(read_style_guide)
                        .map(|sg| parse_style_guide_banned_words(&sg))
                        .unwrap_or_default();
                    let report = analyze_prose(&target_text, &banned);
                    self.set_ai_drawer_reply(report.format_markdown(&label), cx);
                    self.status_text = SharedString::from(format!(
                        "Prose Radar ({label}): {} words • {} echoes • {} filters",
                        report.word_count,
                        report.echoes.len(),
                        report.filter_words.len()
                    ));
                    return;
                }
                "/continuity" => {
                    let Some(root) = self.workspace_dir.clone() else {
                        self.set_ai_drawer_reply(
                            "*Attach a Workspace folder (`Alt+W`) to run `/continuity`.*".to_string(),
                            cx,
                        );
                        return;
                    };
                    if arg.is_empty() {
                        self.set_ai_drawer_reply(
                            "*Usage:* `/continuity <character, place, or item>`".to_string(),
                            cx,
                        );
                        return;
                    }
                    let hits = search_manuscript_continuity(&root, &arg, 40);
                    let md = if hits.is_empty() {
                        format!("### Continuity: `{arg}`\n\n*No mentions found across the workspace.*")
                    } else {
                        let mut s = format!(
                            "### Continuity: `{arg}` ({} mentions)\n\n",
                            hits.len()
                        );
                        for h in &hits {
                            s.push_str(&format!(
                                "- **`{}`** *(L{})*: {}\n",
                                h.rel_path, h.line_no, h.snippet
                            ));
                        }
                        s
                    };
                    self.set_ai_drawer_reply(md, cx);
                    self.status_text = SharedString::from(format!(
                        "Continuity: {} mention(s) of '{arg}'",
                        hits.len()
                    ));
                    return;
                }
                "/manuscript" => {
                    let Some(root) = self.workspace_dir.clone() else {
                        self.set_ai_drawer_reply(
                            "*Attach a Workspace folder (`Alt+W`) first.*".to_string(),
                            cx,
                        );
                        return;
                    };
                    let st = analyze_manuscript(&root);
                    let mut md = format!(
                        "### Manuscript Dashboard\n\n- **Total words:** {} across {} docs\n- **Chapters:** {} ({} words) • **Bible files:** {} • **Style Guide:** {} • **Summaries:** {}\n",
                        st.total_words,
                        st.doc_count,
                        st.chapter_count,
                        st.chapter_words,
                        st.bible_files,
                        if st.has_style_guide { "yes" } else { "no" },
                        if st.has_summaries { "yes" } else { "no" }
                    );
                    if !st.chapters.is_empty() {
                        md.push_str("\n| Chapter | Words |\n| --- | ---: |\n");
                        for ch in &st.chapters {
                            md.push_str(&format!("| `{}` | {} |\n", ch.rel_path, ch.words));
                        }
                    }
                    self.set_ai_drawer_reply(md, cx);
                    return;
                }
                "/scaffold" => {
                    let Some(root) = self.workspace_dir.clone() else {
                        self.set_ai_drawer_reply(
                            "*Attach a Workspace folder (`Alt+W`) first.*".to_string(),
                            cx,
                        );
                        return;
                    };
                    let Some(kind) = ProjectScaffoldKind::parse(&arg) else {
                        self.set_ai_drawer_reply(
                            "Usage: `/scaffold story` • `/scaffold business` • `/scaffold novel`".to_string(),
                            cx,
                        );
                        return;
                    };
                    match scaffold_project_workspace(&root, kind) {
                        Ok(created) => {
                            self.refresh_workspace_files();
                            self.open_workspace_doc(kind.default_open_file(), None, cx);
                            self.refresh_predictive_sources();
                            let md = if created.is_empty() {
                                format!("{} scaffold files already exist in workspace.", kind.label())
                            } else {
                                let list = created
                                    .iter()
                                    .map(|p| format!("- `{p}`"))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                format!("### {} Initialized\n\nCreated:\n{list}", kind.label())
                            };
                            self.set_ai_drawer_reply(md, cx);
                            self.status_text = SharedString::from(format!(
                                "Scaffolded {} ({} file(s))",
                                kind.label(),
                                created.len()
                            ));
                        }
                        Err(err) => {
                            self.set_ai_drawer_reply(format!("Scaffold failed: {err}"), cx);
                        }
                    }
                    return;
                }
                "/summarize" => {
                    self.ai_drawer_open = false;
                    self.summarize_active_chapter(cx);
                    return;
                }
                _ => {}
            }
        }

        let model = self.selected_model.trim().to_string();
        if model.is_empty() {
            self.set_ai_drawer_reply(
                "*Select an Ollama model (`Alt+M`) first to run AI commands.*".to_string(),
                cx,
            );
            return;
        }

        // Check if this is an explicit or natural edit request targeting the active workspace file
        let (is_write_cmd, user_instruction) = if let Some((cmd, arg)) = parse_slash_command(&raw)
            && cmd.cmd == "/write"
        {
            (true, arg)
        } else {
            let low = raw.to_ascii_lowercase();
            let wants_edit = active_rel.is_some()
                && (low.starts_with("edit ")
                    || low.starts_with("rewrite ")
                    || low.starts_with("revise ")
                    || low.starts_with("tighten ")
                    || low.starts_with("polish ")
                    || low.starts_with("expand ")
                    || low.starts_with("fix ")
                    || low.starts_with("update ")
                    || low.starts_with("add ")
                    || low.starts_with("change ")
                    || low.contains("this chapter")
                    || low.contains("this scene")
                    || low.contains("the document"));
            (wants_edit, raw.clone())
        };

        let mut msgs = Vec::new();
        let active_doc_text = if self.editing_ws_file.is_some() || !live_prose.trim().is_empty() {
            Some(live_prose.clone())
        } else if !self.doc_content.trim().is_empty() {
            Some(self.doc_content.to_string())
        } else {
            None
        };

        // 1. KV-cache-ordered Context Pack when inside a structured manuscript workspace
        let mut sys_parts = Vec::new();
        if let Some(ref root) = self.workspace_dir {
            if is_manuscript_workspace(root) {
                let effective_ctx = self
                    .ctx_override
                    .or(self.running_model_ctx)
                    .unwrap_or(DEFAULT_OLLAMA_CTX) as usize;
                if let Some(pack) = build_manuscript_context_pack(
                    root,
                    active_rel.as_deref(),
                    active_doc_text.as_deref().unwrap_or(""),
                    &user_instruction,
                    effective_ctx,
                ) {
                    if !pack.stable_prefix.is_empty() {
                        msgs.push(ChatMessage {
                            role: "system".to_string(),
                            content: pack.stable_prefix,
                        });
                    }
                    if !pack.scene_context.is_empty() {
                        msgs.push(ChatMessage {
                            role: "system".to_string(),
                            content: pack.scene_context,
                        });
                    }
                }
            } else if let Some(ref rel) = active_rel {
                let files = list_workspace_files(root, 40).unwrap_or_default();
                if is_table_path(std::path::Path::new(rel))
                    && let Some(wb) = self
                        .active_table
                        .as_ref()
                        .filter(|w| w.rel_path == *rel)
                        .cloned()
                        .or_else(|| {
                            resolve_workspace_path(root, rel, true)
                                .ok()
                                .and_then(|(p, r)| load_workbook_file(&p, &r, None).ok())
                        })
                {
                    let tbl_ctx = build_table_context_for_llm(
                        &wb,
                        self.active_table_sheet,
                        &raw_cmd,
                        60,
                        is_write_cmd,
                    );
                    sys_parts.push(tbl_ctx);
                } else {
                    let ws_sys = build_workspace_system_prompt(
                        Some(rel.as_str()),
                        active_doc_text.as_deref(),
                        &files,
                        is_write_cmd,
                    );
                    if !ws_sys.is_empty() {
                        sys_parts.push(ws_sys);
                    }
                }
            }
        } else if let Some(ref draft) = active_doc_text {
            sys_parts.push(format!(
                "You are an expert writing & editing partner inside Jinrai's Focus Mode. The user's current draft is below:\n\n```markdown\n{draft}\n```"
            ));
        }

        if is_write_cmd && let Some(ref rel) = active_rel {
            sys_parts.push(format!(
                "The user wants to edit `{rel}`. To propose a direct file update that Jinrai can apply as a clean diff, include the full updated file inside:\n<<<JINRAI_WRITE_FILE path=\"{rel}\">>>\n...full updated file content...\n<<<END_JINRAI_WRITE_FILE>>>\nKeep commentary concise."
            ));
        } else {
            sys_parts.push(
                "Respond concisely and directly in clean Markdown so the user can read or insert your reply at cursor without losing writing flow."
                    .to_string(),
            );
        }

        msgs.push(ChatMessage {
            role: "system".to_string(),
            content: sys_parts.join("\n\n"),
        });
        msgs.push(ChatMessage {
            role: "user".to_string(),
            content: user_instruction,
        });

        let api_base = self.api_base.clone();
        let ctx_override = self.ctx_override;
        let temp_override = self.temp_override;
        let repeat_penalty = self.repeat_penalty;
        let thinking = self.thinking_enabled;
        let rt = self.rt.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.ai_drawer_cancel = Some(cancel.clone());
        self.ai_drawer_busy = true;
        self.set_ai_drawer_reply("*Thinking…*".to_string(), cx);
        self.status_text = SharedString::from(format!("AI Drawer ({model}) streaming…"));

        let (tx, mut rx) = mpsc::unbounded_channel::<StreamDelta>();
        let cancel_bg = cancel.clone();
        rt.spawn(async move {
            let Ok(client) = OllamaClient::new(api_base) else {
                let _ = tx.send(StreamDelta::Error("invalid Ollama URL".to_string()));
                return;
            };
            let opts = ChatOptions {
                num_ctx: ctx_override,
                temperature: temp_override,
                repeat_penalty,
            };
            let _ = client
                .chat_stream(&model, &msgs, Some(thinking), Some(&opts), cancel_bg, tx)
                .await;
        });

        cx.spawn(async move |this, cx| {
            let mut acc = String::new();
            let mut err_msg: Option<String> = None;
            let mut cancelled = false;
            let mut last_tick = std::time::Instant::now();
            while let Some(delta) = rx.recv().await {
                match delta {
                    StreamDelta::Content(s) => {
                        acc.push_str(&s);
                        if last_tick.elapsed() >= Duration::from_millis(60) {
                            last_tick = std::time::Instant::now();
                            let snap = acc.clone();
                            let _ = this.update(cx, |app, cx| {
                                app.set_ai_drawer_reply(snap, cx);
                            });
                        }
                    }
                    StreamDelta::Thinking(_) => {}
                    StreamDelta::Error(e) => {
                        err_msg = Some(e);
                        break;
                    }
                    StreamDelta::Cancelled => {
                        cancelled = true;
                        break;
                    }
                    StreamDelta::Done { .. } => break,
                }
            }
            let _ = this.update(cx, |app, cx| {
                app.ai_drawer_busy = false;
                app.ai_drawer_cancel = None;
                if let Some(err) = err_msg {
                    app.set_ai_drawer_reply(format!("**Error:** {err}"), cx);
                    app.status_text = SharedString::from(format!("AI Drawer error: {err}"));
                } else if cancelled {
                    if acc.trim().is_empty() {
                        app.set_ai_drawer_reply("*Cancelled.*".to_string(), cx);
                    } else {
                        app.set_ai_drawer_reply(acc, cx);
                    }
                    app.status_text = SharedString::from("AI Drawer cancelled");
                } else {
                    let final_text = acc.trim().to_string();
                    let fallback_doc = active_rel.as_deref();
                    let table_patches = extract_table_patches(&final_text, fallback_doc);
                    let proposals = if is_write_cmd {
                        extract_file_proposals_with_fallback(&final_text, fallback_doc, true)
                    } else {
                        extract_file_proposals(&final_text, fallback_doc)
                    };
                    let total_edits = table_patches.len() + proposals.len();
                    if total_edits > 0 {
                        if !table_patches.is_empty() {
                            app.propose_or_apply_table_patches(table_patches, cx);
                        }
                        if !proposals.is_empty() {
                            app.propose_or_apply_ws_writes(proposals, cx);
                        }
                        let msg = if total_edits == 1 {
                            "Proposed edit ready — review the diff below and press **Alt+Y** to apply or **Alt+N** to reject.".to_string()
                        } else {
                            format!(
                                "Proposed **{total_edits} file edits** ready — press **Alt+Y** to approve each, **Alt+Shift+Y** to approve all, or **Alt+N** to reject."
                            )
                        };
                        app.set_ai_drawer_reply(msg, cx);
                    } else if final_text.is_empty() {
                        app.set_ai_drawer_reply("*(empty response)*".to_string(), cx);
                    } else {
                        app.set_ai_drawer_reply(final_text, cx);
                        app.status_text = SharedString::from("AI Drawer ready — Insert or Copy");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn submit_ai_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.ai_drawer_input.read(cx).value().to_string();
        self.run_ai_drawer_command(raw, window, cx);
    }

    fn toggle_manual_skill(&mut self, path_str: String, cx: &mut Context<Self>) {
        if let Some(pos) = self.manual_skills.iter().position(|p| p == &path_str) {
            self.manual_skills.remove(pos);
        } else {
            self.manual_skills.push(path_str);
        }
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.manual_skills = self.manual_skills.clone();
            let _ = self.store.update_session_skills(&s.id, &self.manual_skills);
        }
        cx.notify();
    }

    fn send_direct_search_from_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if !self.online_enabled {
            self.status_text = SharedString::from(
                "Enable Online (Ctrl+Shift+W) first for direct web search (Ctrl+Shift+Enter)",
            );
            cx.notify();
            return;
        }
        let raw = self.prompt_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let prefixed = if raw.starts_with("/web ") {
            raw
        } else {
            format!("/web {raw}")
        };
        self.prompt_input.update(cx, |inp, cx| {
            inp.set_value(prefixed, window, cx);
        });
        self.send_prompt(window, cx);
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        self.persist_session_layout();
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
                        app.refresh_gpu_telemetry(cx);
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

    fn reload_sessions_sorted(&mut self) {
        self.sessions = self.store.list_sessions().unwrap_or_default();
        sort_sessions_vec(
            &mut self.sessions,
            self.session_sort_by,
            self.session_sort_asc,
        );
    }

    fn toggle_session_sort(&mut self, field: SessionSortBy, cx: &mut Context<Self>) {
        if self.session_sort_by == field {
            self.session_sort_asc = !self.session_sort_asc;
        } else {
            self.session_sort_by = field;
            self.session_sort_asc = match field {
                SessionSortBy::Name => true,
                SessionSortBy::Recent => false,
                SessionSortBy::Manual => true,
            };
        }
        self.config.ui.session_sort = self.session_sort_by.as_config_str().to_string();
        self.config.ui.session_sort_asc = self.session_sort_asc;
        sort_sessions_vec(
            &mut self.sessions,
            self.session_sort_by,
            self.session_sort_asc,
        );
        self.persist_config();
        let dir = if self.session_sort_asc { "ascending" } else { "descending" };
        let label = match self.session_sort_by {
            SessionSortBy::Recent => format!("Sessions sorted by Last Accessed ({dir})"),
            SessionSortBy::Name => format!("Sessions sorted by Name ({dir})"),
            SessionSortBy::Manual => "Sessions sorted manually".to_string(),
        };
        self.status_text = SharedString::from(label);
        cx.notify();
    }

    fn select_session(&mut self, session_id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || session_id == self.active_session_id {
            return;
        }
        if let Some(sess) = self.sessions.iter().find(|s| s.id == session_id).cloned() {
            self.renaming_session = false;
            self.active_session_id = sess.id.clone();
            if let Ok(ts) = self.store.touch_session_accessed(&sess.id) {
                if let Some(s) = self.sessions.iter_mut().find(|s| s.id == sess.id) {
                    s.last_accessed_at = ts;
                }
                sort_sessions_vec(
                    &mut self.sessions,
                    self.session_sort_by,
                    self.session_sort_asc,
                );
            }
            self.turns = self.store.list_turns(&sess.id).unwrap_or_default();
            if !sess.model.is_empty() {
                self.selected_model = sess.model.clone();
            }
            self.active_picker = None;
            self.param_selects_dirty = true;
            if !sess.api_base.is_empty() && sess.api_base != self.api_base {
                self.api_base = sess.api_base.clone();
                self.api_input.update(cx, |inp, cx| {
                    inp.set_value(sess.api_base.clone(), window, cx);
                });
            }
            self.thinking_enabled = sess.thinking;
            self.online_enabled = sess.online;
            self.images_enabled = sess.images;
            self.diffusion_enabled = sess.comfy_enabled;
            self.comfy_active_workflow = sess
                .comfy_workflow
                .clone()
                .filter(|w| !w.trim().is_empty())
                .or_else(|| {
                    resolve_comfy_workflow(&self.comfy_workflows, "").map(|w| w.stem)
                });
            self.comfy_params_dirty = true;
            self.comfy_modal_open = false;
            self.skills_modal_open = false;
            self.manual_skills = sess.manual_skills.clone();
            self.ctx_override = sess.ctx_override;
            self.temp_override = sess.temp_override;
            self.repeat_penalty = sess.repeat_penalty;
            self.apply_session_layout(&sess);
            self.workspace_dir = sess
                .workspace_dir
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
            self.workspace_mode = if sess.workspace_mode.eq_ignore_ascii_case("yolo") {
                WorkspaceMode::Yolo
            } else {
                WorkspaceMode::Approval
            };
            self.workspace_active_doc = sess.workspace_active_doc.clone();
            self.ws_dir_input.update(cx, |inp, cx| {
                inp.set_value(sess.workspace_dir.clone().unwrap_or_default(), window, cx);
            });
            self.ws_panel_open = false;
            self.clear_pending_ws_approvals();
            self.editing_ws_file = None;
            self.refresh_workspace_files();
            if let Some(rel) = self.workspace_active_doc.clone() {
                self.restore_workspace_doc(&rel, Some(window), cx);
            } else {
                self.clear_doc_panel(false, Some(window), cx);
            }
            self.editing_turn = None;
            self.thinking_overrides.clear();
            self.last_tok_per_sec = None;
            self.last_prompt_tokens = None;
            self.streaming_thinking.clear();
            self.streaming_content.clear();
            self.reload_session_prompt_intelligence();
            self.sync_results_views(Some(window), cx);
            self.results_autoscroll = true;
            self.results_scroll.scroll_to_bottom();
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            self.status_text = SharedString::from(format!("Session: {}", sess.name));
            if self.find_bar_open {
                self.recompute_find_matches(cx);
            } else {
                cx.notify();
            }
        }
    }

    fn create_new_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.renaming_session = false;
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
            let _ = self.store.touch_session_accessed(&rec.id);
            self.reload_sessions_sorted();
            self.active_session_id = rec.id.clone();
            self.turns.clear();
            self.thinking_enabled = rec.thinking;
            self.online_enabled = rec.online;
            self.images_enabled = rec.images;
            self.diffusion_enabled = rec.comfy_enabled;
            self.ctx_override = rec.ctx_override;
            self.temp_override = rec.temp_override;
            self.repeat_penalty = rec.repeat_penalty;
            self.param_selects_dirty = true;
            self.apply_session_layout(&rec);
            self.workspace_dir = None;
            self.workspace_files.clear();
            self.ws_dir_input.update(cx, |inp, cx| {
                inp.set_value("", window, cx);
            });
            self.ws_panel_open = false;
            self.refresh_workspace_files();
            self.clear_doc_panel(true, Some(window), cx);
            self.editing_turn = None;
            self.thinking_overrides.clear();
            self.last_tok_per_sec = None;
            self.last_prompt_tokens = None;
            self.reload_session_prompt_intelligence();
            self.sync_results_views(Some(window), cx);
            // Enter inline rename mode immediately so the user can type a name right away;
            // pressing Esc (or Enter on empty) keeps the default `Session <#>`.
            self.sidebar_open = true;
            self.renaming_session = true;
            self.rename_input.update(cx, |inp, cx| {
                inp.set_placeholder(name.clone(), window, cx);
                inp.set_value("", window, cx);
                inp.focus(window, cx);
            });
            self.persist_session_layout();
            self.status_text = SharedString::from(format!(
                "Created '{name}' — type a name and press Enter (or Esc to keep '{name}')"
            ));
            cx.notify();
        }
    }

    fn duplicate_active_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.renaming_session = false;
        match self.store.duplicate_session(&self.active_session_id) {
            Ok(dup) => {
                let _ = self.store.touch_session_accessed(&dup.id);
                self.reload_sessions_sorted();
                self.active_session_id = dup.id.clone();
                self.turns = self.store.list_turns(&dup.id).unwrap_or_default();
                self.ctx_override = dup.ctx_override;
                self.temp_override = dup.temp_override;
                self.repeat_penalty = dup.repeat_penalty;
                self.param_selects_dirty = true;
                self.apply_session_layout(&dup);
                self.editing_turn = None;
                self.last_tok_per_sec = None;
                self.last_prompt_tokens = None;
                self.sync_results_views(Some(window), cx);
                self.status_text = SharedString::from(format!("Duplicated as '{}'", dup.name));
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Duplicate failed: {err}"));
                cx.notify();
            }
        }
    }

    fn request_delete_active_session(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            self.status_text = SharedString::from("Wait for generation to finish before deleting session");
            cx.notify();
            return;
        }
        let sid = self.active_session_id.clone();
        let name = self.active_session_name();
        let count = self.turns.len();
        self.pending_delete_session = Some((sid, name, count));
        cx.notify();
    }

    fn confirm_delete_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_delete_session.take().is_none() {
            return;
        }
        self.delete_active_session(window, cx);
    }

    fn delete_active_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.renaming_session = false;
        let old_name = self.active_session_name();
        let _ = self.store.delete_session(&self.active_session_id);
        let fallback = self
            .store
            .ensure_default_session()
            .expect("failed to ensure fallback session");
        self.sessions = self
            .store
            .list_sessions()
            .unwrap_or_else(|_| vec![fallback.clone()]);
        sort_sessions_vec(
            &mut self.sessions,
            self.session_sort_by,
            self.session_sort_asc,
        );
        let next = self.sessions.first().cloned().unwrap_or(fallback);
        let _ = self.store.touch_session_accessed(&next.id);
        self.active_session_id = next.id.clone();
        self.turns = self.store.list_turns(&next.id).unwrap_or_default();
        self.thinking_enabled = next.thinking;
        self.online_enabled = next.online;
        self.images_enabled = next.images;
        self.diffusion_enabled = next.comfy_enabled;
        self.ctx_override = next.ctx_override;
        self.temp_override = next.temp_override;
        self.repeat_penalty = next.repeat_penalty;
        self.param_selects_dirty = true;
        self.apply_session_layout(&next);
        self.editing_turn = None;
        self.last_tok_per_sec = None;
        self.last_prompt_tokens = None;
        if !next.api_base.is_empty() && next.api_base != self.api_base {
            self.api_base = next.api_base.clone();
            self.api_input.update(cx, |inp, cx| {
                inp.set_value(next.api_base.clone(), window, cx);
            });
        }
        self.reload_session_prompt_intelligence();
        self.sync_results_views(Some(window), cx);
        self.status_text = SharedString::from(format!("Deleted '{old_name}'"));
        cx.notify();
    }

    fn move_active_session(&mut self, delta: i32, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if let Ok(true) = self.store.move_session(&self.active_session_id, delta) {
            self.session_sort_by = SessionSortBy::Manual;
            self.config.ui.session_sort = "manual".to_string();
            self.persist_config();
            self.reload_sessions_sorted();
            self.status_text = SharedString::from(format!(
                "Moved '{}' {}",
                self.active_session_name(),
                if delta < 0 { "up" } else { "down" }
            ));
            cx.notify();
        }
    }

    fn start_rename_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let cur = self.active_session_name();
        self.renaming_session = true;
        self.sidebar_open = true;
        self.rename_input.update(cx, |inp, cx| {
            inp.set_placeholder("New session name…", window, cx);
            inp.set_value(cur, window, cx);
            inp.focus(window, cx);
        });
        self.persist_session_layout();
        cx.notify();
    }

    fn commit_rename_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let new_name = self.rename_input.read(cx).value().trim().to_string();
        if new_name.is_empty() {
            self.renaming_session = false;
            self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            cx.notify();
            return;
        }
        match self
            .store
            .rename_session(&self.active_session_id, &new_name)
        {
            Ok(()) => {
                self.reload_sessions_sorted();
                self.renaming_session = false;
                self.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
                self.status_text = SharedString::from(format!("Renamed session to '{new_name}'"));
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Rename failed: {err}"));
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

    fn toggle_comfy_modal(&mut self, cx: &mut Context<Self>) {
        self.comfy_modal_open = !self.comfy_modal_open;
        if self.comfy_modal_open {
            self.ws_panel_open = false;
            self.reload_comfy_workflows(cx);
        } else {
            cx.notify();
        }
    }

    fn reload_comfy_workflows(&mut self, cx: &mut Context<Self>) {
        if let Some(dir) = self.comfy_workflows_dir.as_deref() {
            self.comfy_workflows = list_comfy_workflows(dir);
            if self
                .comfy_active_workflow
                .as_deref()
                .map(|cur| !self.comfy_workflows.iter().any(|w| w.stem == cur))
                .unwrap_or(true)
            {
                self.comfy_active_workflow =
                    resolve_comfy_workflow(&self.comfy_workflows, "").map(|w| w.stem);
            }
            self.comfy_params_dirty = true;
        }
        cx.notify();
    }

    fn set_session_comfy_workflow(&mut self, workflow_req: &str, cx: &mut Context<Self>) {
        let Some(found) = resolve_comfy_workflow(&self.comfy_workflows, workflow_req) else {
            let names: Vec<&str> = self.comfy_workflows.iter().map(|w| w.stem.as_str()).collect();
            self.status_text = SharedString::from(if names.is_empty() {
                "No ComfyUI workflows found in ~/.config/jinrai/comfy-workflows".to_string()
            } else {
                format!(
                    "Workflow '{}' not found. Available: {}",
                    workflow_req,
                    names.join(", ")
                )
            });
            cx.notify();
            return;
        };
        self.comfy_active_workflow = Some(found.stem.clone());
        self.comfy_params_dirty = true;
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.comfy_workflow = Some(found.stem.clone());
            let _ = self
                .store
                .update_session_comfy_workflow(&s.id, Some(&found.stem));
        }
        self.status_text = SharedString::from(format!(
            "ComfyUI workflow: {} ({})",
            found.stem,
            found.info.summary_line()
        ));
        cx.notify();
    }

    fn save_comfy_settings(&mut self, close_modal: bool, cx: &mut Context<Self>) {
        let url = self.comfy_url_input.read(cx).value().trim().to_string();
        if !url.is_empty() {
            self.config.comfyui.url = url;
        }
        let out_dir = self.comfy_out_input.read(cx).value().trim().to_string();
        if !out_dir.is_empty() {
            self.config.comfyui.output_dir = out_dir;
        }
        if let Ok(mp_cap) = self.comfy_max_mp_input.read(cx).value().trim().parse::<f32>() {
            self.config.comfyui.max_mp = mp_cap.clamp(0.5, 16.0);
        }
        if let Some(chosen) = self.comfy_mp_select.read(cx).selected_value() {
            let s = chosen.as_ref().trim();
            self.config.comfyui.megapixels = if is_auto_dropdown_label(s) {
                None
            } else {
                s.parse::<f32>().ok().map(|v| v.clamp(0.25, 16.0))
            };
        }
        if let Some(chosen) = self.comfy_batch_select.read(cx).selected_value()
            && let Ok(n) = chosen.as_ref().trim().parse::<u8>()
        {
            self.config.comfyui.batch_count = n.clamp(1, 4);
        }
        if let Some(chosen) = self.comfy_thumb_select.read(cx).selected_value()
            && let Ok(px_v) = chosen.as_ref().trim().parse::<u32>()
        {
            self.config.comfyui.thumb_px = px_v.clamp(120, 1200);
        }
        if let Some(chosen) = self.comfy_steps_select.read(cx).selected_value() {
            let s = chosen.as_ref().trim();
            self.config.comfyui.steps = if is_auto_dropdown_label(s) {
                None
            } else {
                s.parse::<u32>().ok()
            };
        }
        if let Some(chosen) = self.comfy_cfg_select.read(cx).selected_value() {
            let s = chosen.as_ref().trim();
            self.config.comfyui.cfg = if is_auto_dropdown_label(s) {
                None
            } else {
                s.parse::<f32>().ok()
            };
        }
        self.persist_config();
        self.refresh_predictive_sources();
        if close_modal {
            self.comfy_modal_open = false;
        }
        self.status_text = SharedString::from(format!(
            "Saved ComfyUI settings ({})",
            self.config.comfyui.url
        ));
        cx.notify();
    }

    fn browse_comfy_output_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SharedString::from("Select ComfyUI Output Folder")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(chosen) = paths.into_iter().next() else {
                return;
            };
            let chosen_str = chosen.to_string_lossy().to_string();
            let _ = this.update_in(cx, |app, window, cx| {
                app.comfy_out_input.update(cx, |inp, cx| {
                    inp.set_value(chosen_str.clone(), window, cx);
                });
                app.config.comfyui.output_dir = chosen_str;
                app.persist_config();
                app.refresh_predictive_sources();
                app.status_text = SharedString::from("Updated ComfyUI output folder");
                cx.notify();
            });
        })
        .detach();
    }

    /// Rebuilds the 3 non-searchable default-bearing ComfyUI dropdowns (`MP`, `Steps`, `CFG`) so
    /// index 0 shows `<workflow default> ✦` (e.g. `1.0 ✦`, `4 ✦`) rather than a bare star.
    fn sync_comfy_param_selects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wf = self.active_comfy_workflow_summary();

        let mut mp_items: Vec<SharedString> = vec![comfy_default_mp_label(wf.as_ref())];
        mp_items.extend(COMFY_MP_PRESETS.iter().map(|s| SharedString::from(*s)));
        let mp_idx = self
            .config
            .comfyui
            .megapixels
            .and_then(|v| {
                mp_items
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, s)| s.parse::<f32>().ok().is_some_and(|p| (p - v).abs() < 0.02))
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        self.comfy_mp_select.update(cx, |sel, cx| {
            sel.set_items(SearchableVec::new(mp_items), window, cx);
            sel.set_selected_index(Some(IndexPath::new(mp_idx)), window, cx);
        });

        let mut steps_items: Vec<SharedString> = vec![comfy_default_steps_label(wf.as_ref())];
        steps_items.extend(COMFY_STEPS_PRESETS.iter().map(|s| SharedString::from(*s)));
        let steps_idx = self
            .config
            .comfyui
            .steps
            .and_then(|v| {
                steps_items
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, s)| s.parse::<u32>().ok() == Some(v))
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        self.comfy_steps_select.update(cx, |sel, cx| {
            sel.set_items(SearchableVec::new(steps_items), window, cx);
            sel.set_selected_index(Some(IndexPath::new(steps_idx)), window, cx);
        });

        let mut cfg_items: Vec<SharedString> = vec![comfy_default_cfg_label(wf.as_ref())];
        cfg_items.extend(COMFY_CFG_PRESETS.iter().map(|s| SharedString::from(*s)));
        let cfg_idx = self
            .config
            .comfyui
            .cfg
            .and_then(|v| {
                cfg_items
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, s)| s.parse::<f32>().ok().is_some_and(|p| (p - v).abs() < 0.05))
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        self.comfy_cfg_select.update(cx, |sel, cx| {
            sel.set_items(SearchableVec::new(cfg_items), window, cx);
            sel.set_selected_index(Some(IndexPath::new(cfg_idx)), window, cx);
        });
    }

    fn test_comfy_connection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.comfy_url_input.read(cx).value().trim().to_string();
        let target = if url.is_empty() {
            self.config.comfyui.url.clone()
        } else {
            self.config.comfyui.url = url.clone();
            self.persist_config();
            url
        };
        self.comfy_conn_status = SharedString::from("Testing connection…");
        cx.notify();

        let rt = self.rt.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = rt
                .spawn(async move {
                    let client = ComfyClient::new(target)?;
                    client.fetch_server_info().await
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(Ok(info)) => {
                        app.comfy_conn_status = SharedString::from(format!(
                            "Connected • {}",
                            info.gpu_summary
                        ));
                        app.comfy_server_info = info;
                        app.sync_comfy_param_selects(window, cx);
                    }
                    Ok(Err(err)) => {
                        app.comfy_conn_status = SharedString::from(format!("Failed: {err}"));
                    }
                    Err(join_err) => {
                        app.comfy_conn_status = SharedString::from(format!("Error: {join_err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn active_comfy_workflow_summary(&self) -> Option<ComfyWorkflowSummary> {
        let req = self.comfy_active_workflow.as_deref().unwrap_or("");
        resolve_comfy_workflow(&self.comfy_workflows, req)
    }

    fn render_in_comfy(
        &mut self,
        prompt_text: String,
        overrides: RenderOverrides,
        in_place_user_turn_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let clean_prompt = prompt_text.trim().to_string();
        if clean_prompt.is_empty() {
            self.status_text = SharedString::from("Image prompt cannot be empty");
            cx.notify();
            return;
        }
        let wf_req = overrides
            .workflow
            .as_deref()
            .or(self.comfy_active_workflow.as_deref())
            .unwrap_or("");
        let Some(wf) = resolve_comfy_workflow(&self.comfy_workflows, wf_req) else {
            self.status_text = SharedString::from(
                "No ComfyUI workflow JSON found in ~/.config/jinrai/comfy-workflows (Alt+G)",
            );
            cx.notify();
            return;
        };

        let live_url = self.comfy_url_input.read(cx).value().trim().to_string();
        if !live_url.is_empty() && live_url != self.config.comfyui.url {
            self.config.comfyui.url = live_url;
            self.persist_config();
        }
        let comfy_url = self.config.comfyui.url.clone();
        let out_root = expand_tilde_path(&self.config.comfyui.output_dir);
        let session_id = self.active_session_id.clone();
        let session_name = self.active_session_name();
        let batch_count = overrides
            .batch_count
            .unwrap_or(self.config.comfyui.batch_count)
            .clamp(1, 4);
        let thumb_px = self.config.comfyui.thumb_px;
        let patch_opts = ComfyPatchOptions {
            prompt: clean_prompt.clone(),
            negative_prompt: None,
            seed: overrides.seed,
            megapixels: overrides
                .megapixels
                .or_else(|| self.config.comfyui.megapixels.map(f64::from)),
            aspect_ratio: overrides
                .aspect_ratio
                .or_else(|| self.config.comfyui.aspect_ratio.clone()),
            max_mp: f64::from(self.config.comfyui.max_mp),
            steps: self.config.comfyui.steps,
            cfg: self.config.comfyui.cfg.map(f64::from),
            sampler_name: self.config.comfyui.sampler_name.clone(),
            scheduler: self.config.comfyui.scheduler.clone(),
            clean_cache: None,
            valid_aspect_ratios: self.comfy_server_info.aspect_ratios.clone(),
        };

        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(cancel.clone());
        self.busy = true;
        let init_progress = ComfyProgress {
            workflow: wf.stem.clone(),
            batch_index: 1,
            batch_total: batch_count,
            stage: if in_place_user_turn_id.is_some() {
                "re-rendering".to_string()
            } else {
                "queuing".to_string()
            },
            step: None,
            max_steps: None,
            elapsed_secs: 0,
        };
        self.status_text = SharedString::from(init_progress.format_status());
        self.comfy_progress = Some(init_progress);
        cx.notify();

        let (progress_tx, mut progress_rx) = mpsc::unbounded_channel::<ComfyProgress>();
        let wf_path = wf.path.clone();
        let wf_stem = wf.stem.clone();
        let rt = self.rt.clone();

        let handle = rt.spawn(async move {
            let client = ComfyClient::new(comfy_url)?;
            client
                .run_batch(
                    &wf_path,
                    &wf_stem,
                    &patch_opts,
                    batch_count,
                    &out_root,
                    &session_name,
                    thumb_px,
                    &cancel,
                    |prog| {
                        let _ = progress_tx.send(prog);
                    },
                )
                .await
        });

        let wf_label = wf.stem.clone();
        cx.spawn(async move |this, cx| {
            while let Some(prog) = progress_rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        app.status_text = SharedString::from(prog.format_status());
                        app.comfy_progress = Some(prog);
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let res = handle.await;
            let _ = this.update(cx, |app, cx| {
                app.busy = false;
                app.cancel_flag = None;
                app.comfy_progress = None;
                match res {
                    Ok(Ok(images)) if !images.is_empty() => {
                        let count = images.len();
                        let md = format_rendered_images_markdown(&images, &clean_prompt);
                        let model_tag = format!("ComfyUI ({wf_label})");
                        let was_in_place = in_place_user_turn_id.is_some();
                        if let Some(ref uid) = in_place_user_turn_id {
                            let _ = app.store.replace_assistant_reply_for_user_turn(
                                &session_id,
                                uid,
                                &md,
                                "",
                                &model_tag,
                            );
                            app.turns = app
                                .store
                                .list_turns(&session_id)
                                .unwrap_or_default();
                        } else if let Ok(turn) = app.store.append_turn(
                            &session_id,
                            "assistant",
                            &md,
                            "",
                            &model_tag,
                        ) {
                            app.turns.push(turn);
                        }
                        app.refresh_predictive_sources();
                        app.sync_results_views(None, cx);
                        if !was_in_place && app.results_autoscroll {
                            app.results_scroll.scroll_to_bottom();
                        }
                        app.status_text = SharedString::from(format!(
                            "ComfyUI ({wf_label}): {} {count} {}",
                            if was_in_place { "updated" } else { "rendered" },
                            if count == 1 { "image" } else { "images" }
                        ));
                    }
                    Ok(Ok(_)) => {
                        app.status_text = SharedString::from("ComfyUI produced no images");
                    }
                    Ok(Err(err)) => {
                        app.status_text = SharedString::from(format!("ComfyUI error: {err}"));
                    }
                    Err(join_err) => {
                        app.status_text = SharedString::from(format!("ComfyUI task error: {join_err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_latest_prompt_card(
        &mut self,
        arg_text: &str,
        in_place_user_turn_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.diffusion_enabled {
            self.status_text = SharedString::from(
                "Enable Diffusion (Ctrl+Shift+G) first to render in ComfyUI",
            );
            cx.notify();
            return;
        }
        let overrides = parse_render_overrides(arg_text, &self.comfy_workflows);
        if !overrides.leftover_text.is_empty() && in_place_user_turn_id.is_none() {
            // Natural-language tweak instructions route through Ollama /draw
            let tweak = overrides.leftover_text.clone();
            self.prompt_input.update(cx, |inp, cx| {
                inp.set_value(format!("/draw {tweak}"), window, cx);
            });
            self.send_prompt(window, cx);
            return;
        }
        let search_slice: &[TurnRecord] = if let Some(ref uid) = in_place_user_turn_id {
            let cut = self
                .turns
                .iter()
                .position(|t| &t.id == uid)
                .unwrap_or(self.turns.len());
            &self.turns[..cut]
        } else {
            &self.turns
        };
        let Some(card) = extract_latest_prompt_card(search_slice)
            .or_else(|| extract_latest_prompt_card(&self.turns))
        else {
            self.status_text = SharedString::from(
                "No snippet found in this session — use /draw <idea> or /comfy <prompt>",
            );
            cx.notify();
            return;
        };
        let session_id = self.active_session_id.clone();
        let label = if arg_text.trim().is_empty() {
            "/render".to_string()
        } else {
            format!("/render {}", arg_text.trim())
        };
        if let Some(ref uid) = in_place_user_turn_id {
            let _ = self.store.update_turn_content(uid, &label);
            self.turns = self.store.list_turns(&session_id).unwrap_or_default();
            self.sync_results_views(Some(window), cx);
        } else if let Ok(turn) = self.store.append_turn(&session_id, "user", &label, "", "") {
            self.turns.push(turn);
            self.sync_results_views(Some(window), cx);
        }
        self.render_in_comfy(card, overrides, in_place_user_turn_id, cx);
    }

    fn send_direct_comfy_from_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if !self.diffusion_enabled {
            self.status_text = SharedString::from(
                "Enable Diffusion (Ctrl+Shift+G) first to send directly to ComfyUI (Alt+Enter)",
            );
            cx.notify();
            return;
        }
        let raw = self.prompt_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let (stored_user, clean_prompt) =
            if let Some((spec, arg)) = parse_slash_command(&raw) && spec.cmd == "/comfy" {
                if arg.is_empty() {
                    self.status_text = SharedString::from("Usage: /comfy <exact image prompt>");
                    cx.notify();
                    return;
                }
                (format!("/comfy {arg}"), arg)
            } else if self.editing_turn.is_some() {
                (raw.clone(), raw)
            } else {
                (format!("/comfy {raw}"), raw)
            };
        self.prompt_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
        let session_id = self.active_session_id.clone();
        let _ = self.store.push_prompt_history(&session_id, &clean_prompt);
        self.prompt_history.push(clean_prompt.clone());
        let edit_target = self.editing_turn.take();
        let in_place_uid = if let Some((edit_tid, _, _)) = edit_target {
            self.edit_saved_draft.clear();
            let _ = self.store.update_turn_content(&edit_tid, &stored_user);
            self.turns = self.store.list_turns(&session_id).unwrap_or_default();
            self.sync_results_views(Some(window), cx);
            Some(edit_tid)
        } else {
            if let Ok(turn) = self
                .store
                .append_turn(&session_id, "user", &stored_user, "", "")
            {
                self.turns.push(turn);
                self.sync_results_views(Some(window), cx);
            }
            None
        };
        self.render_in_comfy(clean_prompt, RenderOverrides::default(), in_place_uid, cx);
    }

    fn run_pic_lookup(
        &mut self,
        query: String,
        in_place_user_turn_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        if !self.online_enabled {
            self.status_text =
                SharedString::from("Enable Online (Ctrl+Shift+W) first to use /pic");
            cx.notify();
            return;
        }
        let clean = query.trim().to_string();
        if clean.is_empty() {
            self.status_text = SharedString::from("Usage: /pic <subject>");
            cx.notify();
            return;
        }
        let session_id = self.active_session_id.clone();
        let stored_user = format!("/pic {clean}");
        if let Some(ref uid) = in_place_user_turn_id {
            let _ = self.store.update_turn_content(uid, &stored_user);
            self.turns = self.store.list_turns(&session_id).unwrap_or_default();
            self.sync_results_views(Some(window), cx);
        } else if let Ok(turn) = self
            .store
            .append_turn(&session_id, "user", &stored_user, "", "")
        {
            self.turns.push(turn);
            self.sync_results_views(Some(window), cx);
        }

        self.busy = true;
        self.status_text = SharedString::from(format!("Searching Wikipedia/Wikimedia for '{clean}'…"));
        cx.notify();

        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move {
                    let client = OnlineClient::new()?;
                    client.fetch_wikimedia_photos(&clean, 3).await
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.busy = false;
                match res {
                    Ok(Ok(photos)) => {
                        let count = photos.len();
                        let md = format_wikimedia_photos_markdown(&query, &photos);
                        if let Some(ref uid) = in_place_user_turn_id {
                            let _ = app.store.replace_assistant_reply_for_user_turn(
                                &session_id,
                                uid,
                                &md,
                                "",
                                "Wikimedia",
                            );
                            app.turns = app
                                .store
                                .list_turns(&session_id)
                                .unwrap_or_default();
                        } else if let Ok(turn) = app.store.append_turn(
                            &session_id,
                            "assistant",
                            &md,
                            "",
                            "Wikimedia",
                        ) {
                            app.turns.push(turn);
                        }
                        app.sync_results_views(None, cx);
                        app.status_text = SharedString::from(format!(
                            "Found {count} real photo(s) on Wikipedia/Wikimedia"
                        ));
                    }
                    Ok(Err(err)) => {
                        app.status_text = SharedString::from(format!("Photo lookup error: {err}"));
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

    fn send_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        // In Prompt File-Editor mode, Ctrl+Enter / Commit saves to disk and returns to chat!
        if self.editing_ws_file.is_some() {
            self.save_ws_file_from_prompt(true, false, window, cx);
            return;
        }
        let mut prompt = self.prompt_input.read(cx).value().trim().to_string();
        if prompt.is_empty() {
            return;
        }
        self.slash_matches.clear();
        self.predictive_popup_open = false;
        self.predictive_items.clear();
        self.history_popup_open = false;
        self.history_cursor = None;
        self.ghost_suggestion = None;

        let mut force_ws_write = false;
        let mut auto_render_after_draw = false;
        let mut draw_render_overrides = RenderOverrides::default();
        let mut extra_system_prompt: Option<String> = None;
        let mut web_search_query: Option<String> = None;
        let mut lock_online_off_for_turn = false;

        // Inspect existing paired reply when editing an entry in place so ComfyUI / Wikimedia entries
        // re-execute directly through their original engine instead of being sent to Ollama LLM!
        let existing_edit_reply_model: Option<String> = self
            .editing_turn
            .as_ref()
            .and_then(|(edit_tid, _, _)| {
                self.turns
                    .iter()
                    .position(|t| &t.id == edit_tid)
                    .and_then(|idx| self.turns.get(idx + 1))
                    .filter(|next| next.role == "assistant")
                    .map(|next| next.model.clone())
            });
        let was_direct_comfy = existing_edit_reply_model
            .as_deref()
            .map(|m| m.starts_with("ComfyUI"))
            .unwrap_or(false);
        let was_wikimedia = existing_edit_reply_model.as_deref() == Some("Wikimedia");

        if let Some((spec, arg)) = parse_slash_command(&prompt) {
            let is_editing = self.editing_turn.is_some();
            match spec.cmd {
                "/comfy" => {
                    if !self.diffusion_enabled {
                        self.status_text = SharedString::from(
                            "Enable Diffusion (Ctrl+Shift+G) first to use /comfy",
                        );
                        cx.notify();
                        return;
                    }
                    if arg.is_empty() {
                        self.status_text = SharedString::from("Usage: /comfy <exact image prompt>");
                        cx.notify();
                        return;
                    }
                    self.prompt_input.update(cx, |input, cx| {
                        input.set_value("", window, cx);
                    });
                    let session_id = self.active_session_id.clone();
                    let stored_user = format!("/comfy {arg}");
                    let _ = self.store.push_prompt_history(&session_id, &stored_user);
                    self.prompt_history.push(stored_user.clone());
                    let in_place_uid = if let Some((edit_tid, _, _)) = self.editing_turn.take() {
                        self.edit_saved_draft.clear();
                        let _ = self.store.update_turn_content(&edit_tid, &stored_user);
                        self.turns = self.store.list_turns(&session_id).unwrap_or_default();
                        self.sync_results_views(Some(window), cx);
                        Some(edit_tid)
                    } else {
                        if let Ok(turn) =
                            self.store
                                .append_turn(&session_id, "user", &stored_user, "", "")
                        {
                            self.turns.push(turn);
                            self.sync_results_views(Some(window), cx);
                        }
                        None
                    };
                    self.render_in_comfy(arg, RenderOverrides::default(), in_place_uid, cx);
                    return;
                }
                "/render" => {
                    if !self.diffusion_enabled {
                        self.status_text = SharedString::from(
                            "Enable Diffusion (Ctrl+Shift+G) first to render in ComfyUI",
                        );
                        cx.notify();
                        return;
                    }
                    self.prompt_input.update(cx, |input, cx| {
                        input.set_value("", window, cx);
                    });
                    let in_place_uid = self.editing_turn.take().map(|(id, _, _)| {
                        self.edit_saved_draft.clear();
                        id
                    });
                    self.render_latest_prompt_card(&arg, in_place_uid, window, cx);
                    return;
                }
                "/pic" => {
                    if !self.online_enabled {
                        self.status_text =
                            SharedString::from("Enable Online (Ctrl+Shift+W) first to use /pic");
                        cx.notify();
                        return;
                    }
                    if arg.is_empty() {
                        self.status_text = SharedString::from("Usage: /pic <subject>");
                        cx.notify();
                        return;
                    }
                    self.prompt_input.update(cx, |input, cx| {
                        input.set_value("", window, cx);
                    });
                    let in_place_uid = self.editing_turn.take().map(|(id, _, _)| {
                        self.edit_saved_draft.clear();
                        id
                    });
                    self.run_pic_lookup(arg, in_place_uid, window, cx);
                    return;
                }
                "/draw" => {
                    if !self.diffusion_enabled {
                        self.status_text = SharedString::from(
                            "Enable Diffusion (Ctrl+Shift+G) first to use /draw",
                        );
                        cx.notify();
                        return;
                    }
                    if arg.is_empty() {
                        self.status_text = SharedString::from("Usage: /draw <describe the image>");
                        cx.notify();
                        return;
                    }
                    auto_render_after_draw = true;
                    lock_online_off_for_turn = true;
                    extra_system_prompt = Some(build_draw_system_prompt().to_string());
                    prompt = arg;
                }
                "/prompt" => {
                    if arg.is_empty() {
                        self.status_text = SharedString::from("Usage: /prompt <describe or refine image prompt>");
                        cx.notify();
                        return;
                    }
                    lock_online_off_for_turn = true;
                    extra_system_prompt = Some(build_prompt_draft_system_prompt().to_string());
                    prompt = arg;
                }
                "/web" => {
                    if !self.online_enabled {
                        self.status_text =
                            SharedString::from("Enable Online (Ctrl+Shift+W) first to use /web");
                        cx.notify();
                        return;
                    }
                    if arg.is_empty() {
                        self.status_text = SharedString::from("Usage: /web <search query>");
                        cx.notify();
                        return;
                    }
                    web_search_query = Some(arg.clone());
                    prompt = arg;
                }
                "/write" => {
                    if self.workspace_dir.is_none() {
                        self.status_text =
                            SharedString::from("Attach a Workspace folder first (Alt+W)");
                        cx.notify();
                        return;
                    }
                    if arg.is_empty() {
                        self.status_text = SharedString::from("Usage: /write <describe the change>");
                        cx.notify();
                        return;
                    }
                    force_ws_write = true;
                    lock_online_off_for_turn = true;
                    prompt = arg;
                }
                _ if !is_editing => {
                    self.prompt_input.update(cx, |input, cx| {
                        input.set_value("", window, cx);
                    });
                    match spec.cmd {
                        "/compact" => {
                            self.compact_session(cx);
                            return;
                        }
                        "/copy" => {
                            self.copy_last_reply(cx);
                            return;
                        }
                        "/ws" => {
                            self.toggle_workspace_panel(cx);
                            return;
                        }
                        "/new" => {
                            if let Some(root) = self.workspace_dir.clone() {
                                match create_empty_workspace_files(&root, &arg) {
                                    Ok(created) => {
                                        self.refresh_workspace_files();
                                        if let Some(first) = created.first() {
                                            self.open_workspace_doc(first, Some(window), cx);
                                        }
                                        self.refresh_predictive_sources();
                                        if created.len() == 1 {
                                            self.status_text = SharedString::from(format!(
                                                "Created empty file '{}'",
                                                created[0]
                                            ));
                                        } else {
                                            self.status_text = SharedString::from(format!(
                                                "Created {} files: {}",
                                                created.len(),
                                                created.join(", ")
                                            ));
                                        }
                                    }
                                    Err(err) => {
                                        self.status_text =
                                            SharedString::from(format!("Create file failed: {err}"));
                                    }
                                }
                            } else {
                                self.status_text =
                                    SharedString::from("Attach a Workspace folder first (Alt+W)");
                            }
                            cx.notify();
                            return;
                        }
                        "/scaffold" => {
                            let Some(root) = self.workspace_dir.clone() else {
                                self.status_text = SharedString::from(
                                    "Attach a Workspace folder (Alt+W) first, then run `/scaffold story|business|novel`",
                                );
                                cx.notify();
                                return;
                            };
                            let Some(kind) = ProjectScaffoldKind::parse(&arg) else {
                                self.status_text = SharedString::from(
                                    "Usage: /scaffold story | business | novel",
                                );
                                cx.notify();
                                return;
                            };
                            let sid = self.active_session_id.clone();
                            let cmd_text = format!("/scaffold {arg}");
                            if let Ok(u) = self.store.append_turn(&sid, "user", &cmd_text, "", "") {
                                self.turns.push(u);
                            }
                            let reply = match scaffold_project_workspace(&root, kind) {
                                Ok(created) => {
                                    self.refresh_workspace_files();
                                    self.open_workspace_doc(
                                        kind.default_open_file(),
                                        Some(window),
                                        cx,
                                    );
                                    self.refresh_predictive_sources();
                                    if created.is_empty() {
                                        format!(
                                            "{} workspace scaffold files already exist.",
                                            kind.label()
                                        )
                                    } else {
                                        let list = created
                                            .iter()
                                            .map(|p| format!("- `{p}`"))
                                            .collect::<Vec<_>>()
                                            .join("\n");
                                        format!(
                                            "### {} Workspace Initialized\n\nCreated:\n{list}\n\n*Pinned KV-cache context pack is now active automatically when chatting or running `/write`.*",
                                            kind.label()
                                        )
                                    }
                                }
                                Err(err) => format!("Failed to scaffold {}: {err}", kind.label()),
                            };
                            if let Ok(a) = self.store.append_turn(&sid, "assistant", &reply, "", "") {
                                self.turns.push(a);
                            }
                            self.sync_results_views(Some(window), cx);
                            if self.results_autoscroll {
                                self.results_scroll.scroll_to_bottom();
                            }
                            self.status_text =
                                SharedString::from(format!("{} scaffold ready", kind.label()));
                            cx.notify();
                            return;
                        }
                        "/edit" => {
                            let rel = (!arg.is_empty()).then_some(arg);
                            self.start_edit_ws_file_in_prompt(rel, window, cx);
                            return;
                        }
                        "/read" => {
                            if !arg.is_empty() {
                                self.open_workspace_doc(&arg, Some(window), cx);
                                prompt = format!("Let's review and discuss `{arg}`.");
                                lock_online_off_for_turn = true;
                            } else {
                                self.status_text = SharedString::from("Usage: /read <file.md>");
                                cx.notify();
                                return;
                            }
                        }
                        "/save" => {
                            if self.workspace_dir.is_none() {
                                self.status_text =
                                    SharedString::from("Attach a Workspace folder first (Alt+W)");
                                cx.notify();
                                return;
                            }
                            let target = if !arg.is_empty() {
                                arg
                            } else if let Some(active) = self.workspace_active_doc.clone() {
                                active
                            } else {
                                "notes.md".to_string()
                            };
                            if let Some(last_asst) = self
                                .turns
                                .iter()
                                .rev()
                                .find(|t| t.role == "assistant" && !t.content.trim().is_empty())
                            {
                                self.propose_or_apply_ws_write(
                                    ProposedFileWrite {
                                        rel_path: target,
                                        new_content: last_asst.content.clone(),
                                    },
                                    cx,
                                );
                            } else {
                                self.status_text =
                                    SharedString::from("No assistant reply to save yet");
                                cx.notify();
                            }
                            return;
                        }
                        "/open" => {
                            if let (Some(root), false) = (self.workspace_dir.clone(), arg.is_empty()) {
                                match resolve_workspace_path(&root, &arg, false) {
                                    Ok((abs, _rel)) => {
                                        open_external_target(&format!("file://{}", abs.display()));
                                        self.status_text =
                                            SharedString::from(format!("Opened {}", abs.display()));
                                    }
                                    Err(err) => {
                                        self.status_text =
                                            SharedString::from(format!("Cannot open '{arg}': {err}"));
                                    }
                                }
                            } else {
                                self.status_text = SharedString::from(
                                    "Attach a Workspace folder & pass a filename: /open <file>",
                                );
                            }
                            cx.notify();
                            return;
                        }
                        "/table" => {
                            let Some(root) = self.workspace_dir.clone() else {
                                self.status_text = SharedString::from(
                                    "Attach a Workspace folder (Alt+W) and open a .csv / .tsv / .xlsx file first",
                                );
                                cx.notify();
                                return;
                            };
                            let parts: Vec<&str> = arg.split_whitespace().collect();
                            match parts.as_slice() {
                                [] => {
                                    if let Some((rel, report)) = self.active_table.as_ref().map(|wb| {
                                        (
                                            wb.rel_path.clone(),
                                            build_table_context_for_llm(
                                                wb,
                                                self.active_table_sheet,
                                                "",
                                                15,
                                                false,
                                            ),
                                        )
                                    }) {
                                        let sid = self.active_session_id.clone();
                                        if let Ok(u) = self.store.append_turn(&sid, "user", "/table", "", "") {
                                            self.turns.push(u);
                                        }
                                        if let Ok(a) = self.store.append_turn(&sid, "assistant", &report, "", "") {
                                            self.turns.push(a);
                                        }
                                        self.sync_results_views(Some(window), cx);
                                        if self.results_autoscroll {
                                            self.results_scroll.scroll_to_bottom();
                                        }
                                        self.status_text = SharedString::from(format!(
                                            "Table summary generated for {rel}"
                                        ));
                                    } else {
                                        self.status_text = SharedString::from(
                                            "Open a .csv, .tsv, or .xlsx file first (Ctrl+P)",
                                        );
                                    }
                                }
                                ["sheet", name @ ..] if !name.is_empty() => {
                                    let target_name = name.join(" ");
                                    if let Some(idx) = self
                                        .active_table
                                        .as_ref()
                                        .and_then(|wb| wb.sheet_index_by_name(&target_name))
                                    {
                                        self.active_table_sheet = idx;
                                        self.active_table_page = 0;
                                        self.active_table_selected_col = None;
                                        self.status_text = SharedString::from(format!(
                                            "Switched to sheet '{target_name}'"
                                        ));
                                    } else {
                                        self.status_text = SharedString::from(format!(
                                            "Sheet not found: '{target_name}'"
                                        ));
                                    }
                                }
                                ["delim" | "delimiter", spec] => {
                                    if let Some(d) = DelimitedConfig::parse_delimiter(spec) {
                                        self.update_active_table_delim_config(
                                            |c| c.delimiter = d,
                                            Some(window),
                                            cx,
                                        );
                                    } else {
                                        self.status_text = SharedString::from(
                                            "Usage: /table delim , | tab | pipe | semi | <single-char>",
                                        );
                                    }
                                }
                                ["header" | "headers", val] => {
                                    let on = matches!(
                                        val.to_ascii_lowercase().as_str(),
                                        "on" | "true" | "1" | "yes"
                                    );
                                    self.update_active_table_delim_config(
                                        |c| c.has_header = on,
                                        Some(window),
                                        cx,
                                    );
                                }
                                ["quotes" | "quote", val] => {
                                    let on = matches!(
                                        val.to_ascii_lowercase().as_str(),
                                        "on" | "true" | "1" | "yes"
                                    );
                                    self.update_active_table_delim_config(
                                        |c| c.double_quoted = on,
                                        Some(window),
                                        cx,
                                    );
                                }
                                ["write-quotes" | "write_quotes", val] => {
                                    if let Some(pol) = QuoteWritePolicy::parse(val) {
                                        self.update_active_table_delim_config(
                                            |c| c.quote_on_write = pol,
                                            Some(window),
                                            cx,
                                        );
                                    } else {
                                        self.status_text = SharedString::from(
                                            "Usage: /table write-quotes minimal | always | never",
                                        );
                                    }
                                }
                                ["export", out_rel] => {
                                    if let Some(wb) = self.active_table.as_ref().cloned() {
                                        match export_workbook_to_path(
                                            &root,
                                            out_rel,
                                            &wb,
                                            self.active_table_sheet,
                                        ) {
                                            Ok((written, bytes)) => {
                                                self.refresh_workspace_files();
                                                self.refresh_predictive_sources();
                                                self.status_text = SharedString::from(format!(
                                                    "Exported {written} ({:.1} KiB)",
                                                    bytes as f64 / 1024.0
                                                ));
                                            }
                                            Err(err) => {
                                                self.status_text = SharedString::from(format!(
                                                    "Export failed: {err}"
                                                ));
                                            }
                                        }
                                    } else {
                                        self.status_text = SharedString::from(
                                            "Open a table file first before exporting",
                                        );
                                    }
                                }
                                _ => {
                                    self.status_text = SharedString::from(
                                        "Usage: /table [sheet <name> | delim <char|tab> | header on|off | quotes on|off | write-quotes minimal|always|never | export <out.xlsx|out.csv>]",
                                    );
                                }
                            }
                            cx.notify();
                            return;
                        }
                        "/manuscript" => {
                            let Some(root) = self.workspace_dir.clone() else {
                                self.status_text = SharedString::from(
                                    "Attach a Workspace folder (Alt+W) first, then run `/manuscript init`",
                                );
                                cx.notify();
                                return;
                            };
                            let sid = self.active_session_id.clone();
                            let cmd_text = if arg.is_empty() {
                                "/manuscript".to_string()
                            } else {
                                format!("/manuscript {arg}")
                            };
                            if let Ok(u) = self.store.append_turn(&sid, "user", &cmd_text, "", "") {
                                self.turns.push(u);
                            }
                            let reply = if arg.eq_ignore_ascii_case("init") {
                                match scaffold_manuscript_workspace(&root) {
                                    Ok(created) => {
                                        self.refresh_workspace_files();
                                        self.open_workspace_doc(
                                            "chapters/01-opening.md",
                                            Some(window),
                                            cx,
                                        );
                                        if created.is_empty() {
                                            "Manuscript structure already exists (`bible/`, `outline/`, `chapters/`).".to_string()
                                        } else {
                                            let list = created
                                                .iter()
                                                .map(|p| format!("- `{p}`"))
                                                .collect::<Vec<_>>()
                                                .join("\n");
                                            format!(
                                                "### Manuscript Workspace Initialized\n\nCreated:\n{list}\n\n*Context Pack is now active automatically when chatting or running `/write`.*"
                                            )
                                        }
                                    }
                                    Err(err) => format!("Failed to scaffold manuscript: {err}"),
                                }
                            } else {
                                self.refresh_workspace_files();
                                let st = analyze_manuscript(&root);
                                let delta_str = self
                                    .manuscript_baseline_words
                                    .as_ref()
                                    .map(|(_, base)| {
                                        let diff = st.total_words as isize - *base as isize;
                                        if diff > 0 {
                                            format!(" (+{diff} this session)")
                                        } else if diff < 0 {
                                            format!(" ({diff} this session)")
                                        } else {
                                            String::new()
                                        }
                                    })
                                    .unwrap_or_default();
                                let mut md = format!(
                                    "### Manuscript Dashboard\n\n- **Total workspace words:** {}{delta_str} across {} docs\n- **Chapters:** {} ({} words) • **Story Bible files:** {} • **Style Guide:** {} • **Summaries:** {}\n",
                                    st.total_words,
                                    st.doc_count,
                                    st.chapter_count,
                                    st.chapter_words,
                                    st.bible_files,
                                    if st.has_style_guide { "yes" } else { "no" },
                                    if st.has_summaries { "yes" } else { "no" }
                                );
                                if !st.chapters.is_empty() {
                                    md.push_str("\n| Chapter | Words |\n| --- | ---: |\n");
                                    for ch in &st.chapters {
                                        md.push_str(&format!("| `{}` | {} |\n", ch.rel_path, ch.words));
                                    }
                                } else {
                                    md.push_str("\n*Run `/manuscript init` to scaffold `bible/`, `outline/`, and `chapters/`.*\n");
                                }
                                md
                            };
                            if let Ok(a) =
                                self.store.append_turn(&sid, "assistant", &reply, "", "Manuscript")
                            {
                                self.turns.push(a);
                            }
                            self.sync_results_views(Some(window), cx);
                            if self.results_autoscroll {
                                self.results_scroll.scroll_to_bottom();
                            }
                            self.status_text = SharedString::from("Manuscript dashboard updated");
                            cx.notify();
                            return;
                        }
                        "/radar" => {
                            let (label, target_text) = if let (Some(root), Some(rel)) =
                                (self.workspace_dir.as_ref(), self.workspace_active_doc.as_deref())
                            {
                                let content = read_workspace_file(root, rel)
                                    .map(|(_, c)| c)
                                    .unwrap_or_else(|_| self.doc_content.to_string());
                                (rel.to_string(), content)
                            } else {
                                ("Document Preview".to_string(), self.doc_content.to_string())
                            };
                            let banned = self
                                .workspace_dir
                                .as_deref()
                                .and_then(read_style_guide)
                                .map(|sg| parse_style_guide_banned_words(&sg))
                                .unwrap_or_default();
                            let report = analyze_prose(&target_text, &banned);
                            let sid = self.active_session_id.clone();
                            if let Ok(u) = self.store.append_turn(&sid, "user", "/radar", "", "") {
                                self.turns.push(u);
                            }
                            let md = report.format_markdown(&label);
                            if let Ok(a) =
                                self.store.append_turn(&sid, "assistant", &md, "", "Prose Radar")
                            {
                                self.turns.push(a);
                            }
                            self.sync_results_views(Some(window), cx);
                            if self.results_autoscroll {
                                self.results_scroll.scroll_to_bottom();
                            }
                            self.status_text = SharedString::from(format!(
                                "Prose Radar ({label}): {} echoes • {} filter verbs • {} banned",
                                report.echoes.len(),
                                report.filter_words.len(),
                                report.banned_hits.len()
                            ));
                            cx.notify();
                            return;
                        }
                        "/summarize" => {
                            let sid = self.active_session_id.clone();
                            if let Ok(u) = self.store.append_turn(&sid, "user", "/summarize", "", "") {
                                self.turns.push(u);
                            }
                            self.sync_results_views(Some(window), cx);
                            self.summarize_active_chapter(cx);
                            return;
                        }
                        "/continuity" => {
                            let Some(root) = self.workspace_dir.clone() else {
                                self.status_text = SharedString::from(
                                    "Attach a Workspace folder first: /continuity <term>",
                                );
                                cx.notify();
                                return;
                            };
                            if arg.is_empty() {
                                self.status_text = SharedString::from("Usage: /continuity <name, item, or phrase>");
                                cx.notify();
                                return;
                            }
                            let hits = search_manuscript_continuity(&root, &arg, 40);
                            let sid = self.active_session_id.clone();
                            if let Ok(u) = self.store.append_turn(
                                &sid,
                                "user",
                                &format!("/continuity {arg}"),
                                "",
                                "",
                            ) {
                                self.turns.push(u);
                            }
                            let reply = if hits.is_empty() {
                                format!("No mentions of **`{arg}`** found across this workspace.")
                            } else {
                                let mut md = format!(
                                    "### Continuity Search — `{arg}` ({} mentions)\n\n",
                                    hits.len()
                                );
                                for h in &hits {
                                    md.push_str(&format!(
                                        "- **`{}`** *(L{})*: {}\n",
                                        h.rel_path, h.line_no, h.snippet
                                    ));
                                }
                                md
                            };
                            if let Ok(a) =
                                self.store.append_turn(&sid, "assistant", &reply, "", "Continuity")
                            {
                                self.turns.push(a);
                            }
                            self.sync_results_views(Some(window), cx);
                            if self.results_autoscroll {
                                self.results_scroll.scroll_to_bottom();
                            }
                            self.status_text = SharedString::from(format!(
                                "Continuity: {} mention(s) of '{arg}'",
                                hits.len()
                            ));
                            cx.notify();
                            return;
                        }
                        "/export" => {
                            let Some(root) = self.workspace_dir.clone() else {
                                self.status_text = SharedString::from("Attach a Workspace folder first to export");
                                cx.notify();
                                return;
                            };
                            match export_manuscript_markdown(&root, &arg) {
                                Ok((out_rel, ch_n, words)) => {
                                    self.refresh_workspace_files();
                                    self.open_workspace_doc(&out_rel, Some(window), cx);
                                    self.status_text = SharedString::from(format!(
                                        "Exported {ch_n} chapters ({words} words) → {out_rel}"
                                    ));
                                }
                                Err(err) => {
                                    self.status_text = SharedString::from(format!("Export failed: {err}"));
                                }
                            }
                            cx.notify();
                            return;
                        }
                        "/vim" => {
                            self.toggle_vim_mode(window, cx);
                            return;
                        }
                        "/spell" => {
                            self.toggle_spellcheck(cx);
                            return;
                        }
                        "/font" => {
                            self.toggle_font_modal(cx);
                            return;
                        }
                        "/zen" => {
                            self.toggle_zen_mode(window, cx);
                            return;
                        }
                        "/workflow" => {
                            if arg.is_empty() {
                                let names: Vec<&str> = self
                                    .comfy_workflows
                                    .iter()
                                    .map(|w| w.stem.as_str())
                                    .collect();
                                let active =
                                    self.comfy_active_workflow.as_deref().unwrap_or("(none)");
                                self.status_text = SharedString::from(if names.is_empty() {
                                    "No ComfyUI workflows in ~/.config/jinrai/comfy-workflows"
                                        .to_string()
                                } else {
                                    format!(
                                        "Active workflow: {active} • Available: {}",
                                        names.join(", ")
                                    )
                                });
                                cx.notify();
                            } else {
                                self.set_session_comfy_workflow(&arg, cx);
                            }
                            return;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        } else if self.editing_turn.is_some() && was_direct_comfy {
            // Re-executing an edited ComfyUI entry (including raw-text ComfyUI entries) goes straight back
            // to ComfyUI and updates that specific render in place without touching the LLM!
            if !self.diffusion_enabled {
                self.status_text = SharedString::from(
                    "Enable Diffusion (Ctrl+Shift+G) first to re-render ComfyUI entry",
                );
                cx.notify();
                return;
            }
            self.prompt_input.update(cx, |input, cx| {
                input.set_value("", window, cx);
            });
            let session_id = self.active_session_id.clone();
            let _ = self.store.push_prompt_history(&session_id, &prompt);
            self.prompt_history.push(prompt.clone());
            if let Some((edit_tid, _, _)) = self.editing_turn.take() {
                self.edit_saved_draft.clear();
                let _ = self.store.update_turn_content(&edit_tid, &prompt);
                self.turns = self.store.list_turns(&session_id).unwrap_or_default();
                self.sync_results_views(Some(window), cx);
                self.render_in_comfy(prompt, RenderOverrides::default(), Some(edit_tid), cx);
            }
            return;
        } else if self.editing_turn.is_some() && was_wikimedia {
            if !self.online_enabled {
                self.status_text = SharedString::from(
                    "Enable Online (Ctrl+Shift+W) first to re-run photo lookup",
                );
                cx.notify();
                return;
            }
            self.prompt_input.update(cx, |input, cx| {
                input.set_value("", window, cx);
            });
            let in_place_uid = self.editing_turn.take().map(|(id, _, _)| {
                self.edit_saved_draft.clear();
                id
            });
            self.run_pic_lookup(prompt, in_place_uid, window, cx);
            return;
        } else if self.editing_turn.is_none() {
            // Natural-language ComfyUI asset prompt update, e.g.:
            // "Update the prompt for moss-turbo_20261217_091533_01.png to tree in the clouds."
            let mut known_imgs = extract_session_turn_images(&self.turns, 100);
            for img in &self.cached_comfy_images {
                if !known_imgs.iter().any(|x| x.eq_ignore_ascii_case(img)) {
                    known_imgs.push(img.clone());
                }
            }
            if let Some((target_img, new_img_prompt)) =
                parse_image_prompt_update(&prompt, &known_imgs)
            {
                if !self.diffusion_enabled {
                    self.status_text = SharedString::from(
                        "Enable Diffusion (Ctrl+Shift+G) first to update ComfyUI image renders",
                    );
                    cx.notify();
                    return;
                }
                self.prompt_input.update(cx, |input, cx| {
                    input.set_value("", window, cx);
                });
                let session_id = self.active_session_id.clone();
                let _ = self.store.push_prompt_history(&session_id, &prompt);
                self.prompt_history.push(prompt.clone());
                let target_low = target_img.to_lowercase();
                // Locate the newest assistant render turn containing target_img and its paired preceding user turn
                let paired_user_turn = self
                    .turns
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, t)| {
                        t.role == "assistant" && t.content.to_lowercase().contains(&target_low)
                    })
                    .and_then(|(asst_idx, _)| {
                        self.turns[..asst_idx]
                            .iter()
                            .rev()
                            .find(|t| t.role == "user")
                            .cloned()
                    });
                let in_place_uid = if let Some(u_turn) = paired_user_turn {
                    let stored = if u_turn.content.trim_start().starts_with("/comfy ") {
                        format!("/comfy {new_img_prompt}")
                    } else {
                        new_img_prompt.clone()
                    };
                    let _ = self.store.update_turn_content(&u_turn.id, &stored);
                    self.turns = self.store.list_turns(&session_id).unwrap_or_default();
                    self.sync_results_views(Some(window), cx);
                    Some(u_turn.id)
                } else {
                    if let Ok(turn) = self.store.append_turn(
                        &session_id,
                        "user",
                        &format!("/comfy {new_img_prompt}"),
                        "",
                        "",
                    ) {
                        self.turns.push(turn);
                        self.sync_results_views(Some(window), cx);
                    }
                    None
                };
                self.render_in_comfy(new_img_prompt, RenderOverrides::default(), in_place_uid, cx);
                return;
            }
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
        self.prompt_history.push(prompt.clone());
        self.session_vocab = extract_session_vocab(&self.turns, &self.prompt_history, 300);
        self.sync_predictive_snapshot();
        let edit_splice_target = self.editing_turn.take();
        let in_place_turn_id: Option<String> = if let Some((edit_tid, _edit_seq, _entry_num)) =
            edit_splice_target
        {
            self.edit_saved_draft.clear();
            let _ = self.store.update_turn_content(&edit_tid, &prompt);
            self.turns = self.store.list_turns(&session_id).unwrap_or_default();
            Some(edit_tid)
        } else {
            if let Ok(turn) = self.store.append_turn(&session_id, "user", &prompt, "", "") {
                self.turns.push(turn);
            }
            None
        };
        self.in_place_streaming_turn_id = in_place_turn_id.clone();

        let target_ws_doc = find_mentioned_workspace_file(&prompt, &self.workspace_files)
            .or_else(|| self.workspace_active_doc.clone());
        let ws_write_armed = self.workspace_dir.is_some()
            && !auto_render_after_draw
            && (force_ws_write
                || detect_workspace_write_intent(
                    &prompt,
                    self.doc_col_open,
                    target_ws_doc.as_deref(),
                ));
        // Natural-language ComfyUI trigger when Diffusion is ON (e.g. "Draw me a tree in a lake")
        if self.diffusion_enabled
            && !auto_render_after_draw
            && !ws_write_armed
            && !lock_online_off_for_turn
            && web_search_query.is_none()
            && detect_natural_render_intent(&prompt)
        {
            auto_render_after_draw = true;
            draw_render_overrides = parse_render_overrides(&prompt, &self.comfy_workflows);
            lock_online_off_for_turn = true;
            extra_system_prompt = Some(build_draw_system_prompt().to_string());
        }
        let mut messages: Vec<ChatMessage> = Vec::with_capacity(self.turns.len() + 4);
        if let Some((skill_msg, _tok)) = build_effective_skill_system_message(
            &self.manual_skills,
            self.online_enabled && !lock_online_off_for_turn,
            self.diffusion_enabled,
            self.workspace_dir.is_some(),
        ) {
            messages.push(ChatMessage {
                role: "system".to_string(),
                content: skill_msg,
            });
        }
        if let Some(root) = &self.workspace_dir {
            let is_target_table = target_ws_doc
                .as_deref()
                .is_some_and(|rel| is_table_path(std::path::Path::new(rel)));
            let active_content = if is_target_table {
                None
            } else {
                target_ws_doc
                    .as_deref()
                    .and_then(|rel| read_workspace_file(root, rel).ok())
                    .map(|(_, c)| c)
            };

            // Structured novel / long-form / business plan project: inject KV-cache-ordered Context Pack
            let effective_ctx = self
                .ctx_override
                .or(self.running_model_ctx)
                .unwrap_or(DEFAULT_OLLAMA_CTX) as usize;
            let pack_budget = (effective_ctx / 2).clamp(4000, 12_000);
            if let Some(pack) = build_manuscript_context_pack(
                root,
                target_ws_doc.as_deref(),
                active_content.as_deref().unwrap_or(""),
                &prompt,
                pack_budget,
            ) {
                if !pack.stable_prefix.is_empty() {
                    messages.push(ChatMessage {
                        role: "system".to_string(),
                        content: pack.stable_prefix,
                    });
                }
                if !pack.scene_context.is_empty() {
                    messages.push(ChatMessage {
                        role: "system".to_string(),
                        content: pack.scene_context,
                    });
                }
            }

            if is_target_table
                && let Some(rel) = target_ws_doc.as_deref()
                && let Some(wb) = self
                    .active_table
                    .as_ref()
                    .filter(|w| w.rel_path == rel)
                    .cloned()
                    .or_else(|| {
                        let cfg = self.table_delim_configs.get(rel).copied();
                        resolve_workspace_path(root, rel, true)
                            .ok()
                            .and_then(|(p, r)| load_workbook_file(&p, &r, cfg).ok())
                    })
            {
                let sheet_idx = if self.active_table.as_ref().is_some_and(|w| w.rel_path == rel) {
                    self.active_table_sheet
                } else {
                    0
                };
                let tbl_ctx = build_table_context_for_llm(&wb, sheet_idx, &prompt, 60, ws_write_armed);
                messages.push(ChatMessage {
                    role: "system".to_string(),
                    content: tbl_ctx,
                });
            }

            let sys_prompt = build_workspace_system_prompt(
                target_ws_doc.as_deref(),
                if is_manuscript_workspace(root) || is_target_table {
                    None
                } else {
                    active_content.as_deref()
                },
                &self.workspace_files,
                ws_write_armed,
            );
            messages.push(ChatMessage {
                role: "system".to_string(),
                content: sys_prompt,
            });
        }
        if let Some(extra_sys) = extra_system_prompt {
            messages.push(ChatMessage {
                role: "system".to_string(),
                content: extra_sys,
            });
        }
        // For in-place edits, feed ONLY context up through the edited user turn (preserving later turns intact!)
        if let Some(ref target_tid) = in_place_turn_id {
            for t in &self.turns {
                messages.push(ChatMessage {
                    role: t.role.clone(),
                    content: t.content.clone(),
                });
                if &t.id == target_tid {
                    break;
                }
            }
        } else {
            messages.extend(self.turns.iter().map(|t| ChatMessage {
                role: t.role.clone(),
                content: t.content.clone(),
            }));
        }

        // Private-by-default Online search: ONLY runs when Online toggle is ON and not locked off by local-only slash commands
        let run_web_query = if let Some(explicit_q) = web_search_query {
            Some(explicit_q)
        } else if self.online_enabled && !lock_online_off_for_turn && !ws_write_armed {
            Some(prompt.clone())
        } else {
            None
        };

        let think_flag = self.thinking_enabled;
        let chat_opts = ChatOptions {
            num_ctx: self.ctx_override,
            temperature: self.temp_override,
            repeat_penalty: self.repeat_penalty,
        };
        self.busy = true;
        if let Ok(ts) = self.store.touch_session_accessed(&session_id) {
            if let Some(s) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                s.last_accessed_at = ts;
            }
            sort_sessions_vec(
                &mut self.sessions,
                self.session_sort_by,
                self.session_sort_asc,
            );
        }
        self.streaming_thinking.clear();
        self.streaming_content.clear();
        self.thinking_started_at = Some(Instant::now());
        self.thinking_finished_elapsed = None;
        self.thinking_tick = 0;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(cancel.clone());
        self.sync_results_views(Some(window), cx);
        if self.in_place_streaming_turn_id.is_none() {
            self.results_autoscroll = true;
            self.results_scroll.scroll_to_bottom();
        }
        self.status_text = SharedString::from(if run_web_query.is_some() {
            format!("Searching web (DuckDuckGo Lite) before streaming {model}…")
        } else {
            format!("Streaming from {model}…")
        });
        cx.notify();

        // Lightweight 200ms UI pulse while thinking is in progress so the looping indicator and
        // elapsed timer stay alive smoothly even during pauses between model tokens.
        if !cfg!(test) {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(200))
                        .await;
                    let keep_going = this
                        .update(cx, |app, cx| {
                            if !app.busy || !app.streaming_content.is_empty() {
                                return false;
                            }
                            app.thinking_tick = app.thinking_tick.wrapping_add(1);
                            app.sync_results_views(None, cx);
                            cx.notify();
                            true
                        })
                        .unwrap_or(false);
                    if !keep_going {
                        break;
                    }
                }
            })
            .detach();
        }

        let (tx, mut rx) = mpsc::unbounded_channel::<StreamDelta>();
        let api_base = self.api_base.clone();
        let model_for_net = model.clone();
        let rt = self.rt.clone();

        rt.spawn(async move {
            let mut final_messages = messages;
            if let Some(q) = run_web_query
                && !cancel.load(Ordering::SeqCst)
                && let Ok(online) = OnlineClient::new()
            {
                match online.search_duckduckgo_lite(&q).await {
                    Ok(results) if !results.is_empty() => {
                        let mut page_extract: Option<(String, String)> = None;
                        if let Some(top) = results.first()
                            && !cancel.load(Ordering::SeqCst)
                            && let Ok(txt) = online
                                .fetch_public_webpage_text(&top.url, WEB_FETCH_MAX_CHARS)
                                .await
                        {
                            page_extract = Some((top.url.clone(), txt));
                        }
                        let web_ctx = format_web_search_context_for_llm(
                            &q,
                            &results,
                            page_extract
                                .as_ref()
                                .map(|(u, t)| (u.as_str(), t.as_str())),
                        );
                        final_messages.insert(
                            0,
                            ChatMessage {
                                role: "system".to_string(),
                                content: web_ctx,
                            },
                        );
                    }
                    Ok(_) => {}
                    Err(err) => {
                        final_messages.insert(
                            0,
                            ChatMessage {
                                role: "system".to_string(),
                                content: format!(
                                    "Live web search was unavailable ({err}). Answer honestly from local knowledge and note that live search could not be reached."
                                ),
                            },
                        );
                    }
                }
            }
            if cancel.load(Ordering::SeqCst) {
                let _ = tx.send(StreamDelta::Cancelled);
                return;
            }
            match OllamaClient::new(api_base) {
                Ok(client) => {
                    let _ = client
                        .chat_stream(
                            &model_for_net,
                            &final_messages,
                            Some(think_flag),
                            Some(&chat_opts),
                            cancel,
                            tx,
                        )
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
                        StreamDelta::Thinking(t) => {
                            if app.thinking_started_at.is_none() {
                                app.thinking_started_at = Some(Instant::now());
                            }
                            app.streaming_thinking.push_str(&t);
                        }
                        StreamDelta::Content(c) => {
                            if app.thinking_finished_elapsed.is_none()
                                && let Some(started) = app.thinking_started_at
                            {
                                app.thinking_finished_elapsed = Some(started.elapsed());
                            }
                            app.streaming_content.push_str(&c);
                        }
                        StreamDelta::Done {
                            prompt_eval_count,
                            eval_count,
                            tok_per_sec,
                        } => {
                            let content = std::mem::take(&mut app.streaming_content);
                            let thinking = std::mem::take(&mut app.streaming_thinking);
                            let splice_tid = app.in_place_streaming_turn_id.take();
                            if !content.is_empty() || !thinking.is_empty() {
                                if let Some(ref uid) = splice_tid {
                                    let _ = app.store.replace_assistant_reply_for_user_turn(
                                        &session_id,
                                        uid,
                                        &content,
                                        &thinking,
                                        &model,
                                    );
                                    app.turns = app
                                        .store
                                        .list_turns(&session_id)
                                        .unwrap_or_default();
                                } else if let Ok(turn) = app.store.append_turn(
                                    &session_id,
                                    "assistant",
                                    &content,
                                    &thinking,
                                    &model,
                                ) {
                                    app.turns.push(turn);
                                }
                            }
                            app.busy = false;
                            app.thinking_started_at = None;
                            app.thinking_finished_elapsed = None;
                            app.cancel_flag = None;
                            app.last_tok_per_sec = tok_per_sec;
                            app.last_prompt_tokens = prompt_eval_count;
                            app.refresh_gpu_telemetry(cx);
                            app.status_text = match (eval_count, tok_per_sec) {
                                (Some(n), Some(tps)) => SharedString::from(format!(
                                    "Done ({model} • {n} tok • {tps:.1} tok/s)"
                                )),
                                (Some(n), None) => SharedString::from(format!("Done ({model} • {n} tok)")),
                                _ => SharedString::from(format!("Done ({model})")),
                            };
                            if app.workspace_dir.is_some() {
                                let fallback_doc = target_ws_doc
                                    .as_deref()
                                    .or(app.workspace_active_doc.as_deref());
                                let table_patches = extract_table_patches(&content, fallback_doc);
                                let proposals = if ws_write_armed {
                                    extract_file_proposals_with_fallback(&content, fallback_doc, true)
                                } else {
                                    extract_file_proposals(&content, fallback_doc)
                                };
                                if !table_patches.is_empty() {
                                    app.propose_or_apply_table_patches(table_patches, cx);
                                }
                                if !proposals.is_empty() {
                                    app.propose_or_apply_ws_writes(proposals, cx);
                                }
                            }
                            if auto_render_after_draw && app.diffusion_enabled {
                                let render_prompt = extract_prompt_cards(&content)
                                    .into_iter()
                                    .last()
                                    .or_else(|| {
                                        let trimmed = content.trim();
                                        (!trimmed.is_empty()).then(|| trimmed.to_string())
                                    })
                                    .unwrap_or_else(|| prompt.clone());
                                if !render_prompt.is_empty() {
                                    app.sync_results_views(None, cx);
                                    if splice_tid.is_none() && app.results_autoscroll {
                                        app.results_scroll.scroll_to_bottom();
                                    }
                                    // If this was an in-place edit of an LLM-assisted draw turn whose LLM reply
                                    // is followed by a ComfyUI turn, pass the LLM reply ID so replace_assistant_reply_for_user_turn
                                    // updates that ComfyUI turn in place right after the LLM reply!
                                    let comfy_splice_anchor = splice_tid.as_deref().and_then(|uid| {
                                        let u_idx = app.turns.iter().position(|t| t.id == uid)?;
                                        let llm_reply = app.turns.get(u_idx + 1)?;
                                        (llm_reply.role == "assistant").then(|| llm_reply.id.clone())
                                    });
                                    app.render_in_comfy(
                                        render_prompt,
                                        draw_render_overrides.clone(),
                                        comfy_splice_anchor,
                                        cx,
                                    );
                                    return;
                                }
                            }
                            if app.config.ollama.auto_compact
                                && let Some(ctx_limit) = app.ctx_override
                                && app.turns.len() >= 6
                            {
                                let used = prompt_eval_count.unwrap_or_else(|| {
                                    (app.cached_transcript_raw.len() / 4) as u64
                                });
                                let pct = app.config.ollama.auto_compact_threshold_pct.clamp(50, 98) as u64;
                                if used * 100 >= (ctx_limit as u64) * pct {
                                    app.compact_session(cx);
                                }
                            }
                        }
                        StreamDelta::Cancelled => {
                            let content = std::mem::take(&mut app.streaming_content);
                            let thinking = std::mem::take(&mut app.streaming_thinking);
                            let splice_tid = app.in_place_streaming_turn_id.take();
                            if !content.is_empty() {
                                let stopped_md = format!("{content}\n\n*(stopped)*");
                                if let Some(ref uid) = splice_tid {
                                    let _ = app.store.replace_assistant_reply_for_user_turn(
                                        &session_id,
                                        uid,
                                        &stopped_md,
                                        &thinking,
                                        &model,
                                    );
                                    app.turns = app
                                        .store
                                        .list_turns(&session_id)
                                        .unwrap_or_default();
                                } else if let Ok(turn) = app.store.append_turn(
                                    &session_id,
                                    "assistant",
                                    &stopped_md,
                                    &thinking,
                                    &model,
                                ) {
                                    app.turns.push(turn);
                                }
                            }
                            app.busy = false;
                            app.thinking_started_at = None;
                            app.thinking_finished_elapsed = None;
                            app.cancel_flag = None;
                            app.status_text = SharedString::from("Generation stopped");
                        }
                        StreamDelta::Error(err) => {
                            app.streaming_thinking.clear();
                            app.streaming_content.clear();
                            app.in_place_streaming_turn_id = None;
                            app.busy = false;
                            app.thinking_started_at = None;
                            app.thinking_finished_elapsed = None;
                            app.cancel_flag = None;
                            app.status_text = SharedString::from(format!("Error: {err}"));
                        }
                    }
                    app.sync_results_views(None, cx);
                    if app.in_place_streaming_turn_id.is_none() && app.results_autoscroll {
                        app.results_scroll.scroll_to_bottom();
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

    fn format_streaming_thinking_banner(&self) -> String {
        const FRAMES: &[&str] = &["|", "/", "-", "\\"];
        if let Some(done_dur) = self.thinking_finished_elapsed {
            return format!("> *Thought for {}s*\n\n", done_dur.as_secs());
        }
        let secs = self
            .thinking_started_at
            .map(|t| t.elapsed().as_secs())
            .unwrap_or(0);
        let frame = FRAMES[self.thinking_tick % FRAMES.len()];
        format!("> `[{frame}]` *Thinking — {secs}s*\n\n")
    }

    fn build_transcript_markdown(&self) -> String {
        if self.turns.is_empty()
            && !self.busy
            && self.streaming_content.is_empty()
            && self.streaming_thinking.is_empty()
        {
            return format!(
                "*迅雷 (Jinrai) — Fast, private, local-first native Rust + GPUI workstation.*\n\n- **Ollama API:** `{}`\n- **Model:** `{}`\n- **Config:** `~/.config/jinrai/config.toml` • **Sessions:** `~/.local/share/jinrai/jinrai.db`\n- Click **`jinr.ai`** (top-right) or press **`Ctrl+/`** to view keyboard shortcuts.\n",
                self.api_base,
                if self.selected_model.is_empty() {
                    "(none detected)"
                } else {
                    &self.selected_model
                }
            );
        }

        let mut md = String::new();
        let streaming_in_place_id = self.in_place_streaming_turn_id.as_deref();
        let mut idx = 0usize;
        while idx < self.turns.len() {
            let t = &self.turns[idx];
            if t.role == "user" {
                let is_streaming_here = self.busy && streaming_in_place_id == Some(t.id.as_str());
                if is_streaming_here {
                    md.push_str("`[prompt]` · *reprocessing in place…*\n\n");
                } else {
                    md.push_str(&format!(
                        "`[prompt]` · [✎ Edit](jinrai://edit-turn/{}) · [✕ Delete](jinrai://delete-turn/{})\n\n",
                        t.id, t.id
                    ));
                }
                md.push_str(&t.content);
                md.push_str("\n\n");

                if is_streaming_here {
                    let mlabel = if self.selected_model.is_empty() {
                        "assistant"
                    } else {
                        self.selected_model.as_str()
                    };
                    md.push_str(&format!("`[{mlabel}]` *(streaming…)*\n\n"));
                    if !self.streaming_thinking.trim().is_empty()
                        || (self.thinking_enabled && self.streaming_content.is_empty())
                    {
                        if self.brief_mode || self.streaming_thinking.trim().is_empty() {
                            md.push_str(&self.format_streaming_thinking_banner());
                        } else {
                            let secs = self
                                .thinking_finished_elapsed
                                .or_else(|| self.thinking_started_at.map(|t| t.elapsed()))
                                .map(|d| d.as_secs())
                                .unwrap_or(0);
                            md.push_str(&format!("> **Thinking** *({secs}s)*: "));
                            md.push_str(&self.streaming_thinking.trim().replace('\n', "\n> "));
                            md.push_str("\n\n");
                        }
                    }
                    md.push_str(&self.streaming_content);
                    md.push_str("\n\n---\n\n");
                    // Skip the old paired assistant reply while streaming its replacement in place
                    if idx + 1 < self.turns.len() && self.turns[idx + 1].role == "assistant" {
                        idx += 2;
                        continue;
                    }
                } else {
                    md.push_str("---\n\n");
                }
            } else {
                let mlabel = if t.model.is_empty() {
                    "assistant"
                } else {
                    t.model.as_str()
                };
                md.push_str(&format!("`[{mlabel}]`\n\n"));
                if !t.thinking.trim().is_empty() {
                    let words = t.thinking.split_whitespace().count();
                    let est_toks = (t.thinking.len() / 4).max(1);
                    let expanded = self
                        .thinking_overrides
                        .get(&t.id)
                        .copied()
                        .unwrap_or(!self.brief_mode);
                    if !expanded {
                        md.push_str(&format!(
                            "> [+ Thinking ({words} words • ~{est_toks} tok) — click to expand](jinrai://toggle-think/{})\n\n",
                            t.id
                        ));
                    } else {
                        md.push_str(&format!(
                            "> [- Thinking ({words} words • ~{est_toks} tok) — click to collapse](jinrai://toggle-think/{})\n>\n> ",
                            t.id
                        ));
                        md.push_str(&t.thinking.trim().replace('\n', "\n> "));
                        md.push_str("\n\n");
                    }
                }
                md.push_str(&normalize_image_caption_breaks(&t.content));
                md.push_str("\n\n---\n\n");
            }
            idx += 1;
        }

        if self.busy
            && streaming_in_place_id.is_none()
            && (self.thinking_enabled
                || !self.streaming_thinking.is_empty()
                || !self.streaming_content.is_empty())
        {
            let mlabel = if self.selected_model.is_empty() {
                "assistant"
            } else {
                self.selected_model.as_str()
            };
            md.push_str(&format!("`[{mlabel}]` *(streaming…)*\n\n"));
            if !self.streaming_thinking.trim().is_empty()
                || (self.thinking_enabled && self.streaming_content.is_empty())
            {
                if self.brief_mode || self.streaming_thinking.trim().is_empty() {
                    md.push_str(&self.format_streaming_thinking_banner());
                } else {
                    let secs = self
                        .thinking_finished_elapsed
                        .or_else(|| self.thinking_started_at.map(|t| t.elapsed()))
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    md.push_str(&format!("> **Thinking** *({secs}s)*: "));
                    md.push_str(&self.streaming_thinking.trim().replace('\n', "\n> "));
                    md.push_str("\n\n");
                }
            }
            md.push_str(&self.streaming_content);
            md.push('\n');
        }
        md
    }

    fn doc_stats_label(&self) -> String {
        if let Some(wb) = self.active_table.as_ref()
            && self.pending_ws_approvals.is_empty()
            && self.markdown_formatted
            && let Some(sheet) = wb.active_sheet(self.active_table_sheet)
        {
            let delim_tag = wb
                .delimited
                .map(|c| format!(" ({})", c.delimiter_short()))
                .unwrap_or_default();
            let hdr_tag = if !sheet.has_header {
                " • No header"
            } else {
                ""
            };
            return format!(
                "{}{delim_tag} • {} • {} rows × {} cols{hdr_tag} • {:.1} ms",
                wb.kind.label(),
                sheet.name,
                sheet.rows.len(),
                sheet.columns.len(),
                wb.parse_ms
            );
        }
        let text = self.doc_content.as_ref();
        let lines = text.lines().count();
        let words = text.split_whitespace().count();
        let est_tok = text.len() / 4;
        let view = if self.markdown_formatted {
            "Markdown"
        } else {
            "Raw"
        };
        let read_part = if words > 0 {
            format!(" • ~{} min read", estimate_reading_minutes(words))
        } else {
            String::new()
        };
        let target_part = self.workspace_target_words.map(|target| {
            let pct = ((words as f64 / target as f64) * 100.0).round() as usize;
            format!(" • Target: {words}/{target} ({pct}%)")
        }).unwrap_or_default();

        if let Some(ms) = self.manuscript_stats.as_ref()
            && (ms.is_structured || ms.chapter_count > 0)
        {
            let delta = self
                .manuscript_baseline_words
                .as_ref()
                .map(|(_, base)| ms.total_words as isize - *base as isize)
                .unwrap_or(0);
            let delta_str = if delta > 0 {
                format!(" (+{delta})")
            } else if delta < 0 {
                format!(" ({delta})")
            } else {
                String::new()
            };
            let ch_part = if ms.chapter_count > 0 {
                format!(" • {} ch", ms.chapter_count)
            } else {
                String::new()
            };
            return format!(
                "{view} • {words} words{read_part}{target_part} • Book: {} words{delta_str}{ch_part}",
                ms.chapter_words.max(ms.total_words)
            );
        }
        format!("{view} • {lines} lines • {words} words{read_part}{target_part} • ~{est_tok} tok")
    }

    /// Native spring-animated pill Switch + icon + fixed label (zero layout shift on toggle!)
    #[allow(clippy::too_many_arguments)]
    fn render_toggle_switch(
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
                    .on_click(cx.listener(on_toggle)),
            )
            .child(Icon::new(icon).xsmall().text_color(icon_color))
            .child(div().text_sm().text_color(text_color).child(label))
    }

    /// Top bar: [Sidebar] API: [entry] [ComfyUI] [Skills] ... [Font] [Theme] ⚡ jinr.ai
    fn render_top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();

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
                            .tooltip("Toggle Sessions sidebar (Ctrl+B)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_sidebar(cx);
                            })),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(theme.muted_foreground)
                            .child("API:"),
                    )
                    .child(
                        Input::new(&self.api_input)
                            .id("api-url-input")
                            .aria_label("Ollama API URL (auto-saves on Enter or focus out)")
                            .small()
                            .w(px(220.)),
                    )
                    .child({
                        let btn = Button::new("comfy-btn")
                            .small()
                            .icon(Icon::new(IconName::Paintbrush))
                            .label("ComfyUI")
                            .tooltip("Open ComfyUI Diffusion settings & workflows (Alt+G)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_comfy_modal(cx);
                            }));
                        if self.comfy_modal_open {
                            btn.primary()
                        } else {
                            btn.outline()
                        }
                    })
                    .child({
                        let btn = Button::new("skills-btn")
                            .small()
                            .icon(Icon::new(IconName::Sparkles))
                            .label("Skills")
                            .tooltip("Open Skills Manager (Alt+K)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_skills_modal(cx);
                            }));
                        if self.skills_modal_open {
                            btn.primary()
                        } else {
                            btn.outline()
                        }
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child({
                        let btn = Button::new("font-modal-btn")
                            .small()
                            .icon(Icon::new(IconName::ALargeSmall))
                            .label("Font")
                            .tooltip("Typography & Font settings (/font • Ctrl+= / - / 0 zoom)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_font_modal(cx);
                            }));
                        if self.font_modal_open {
                            btn.primary()
                        } else {
                            btn.outline()
                        }
                    })
                    .child(
                        Button::new("toggle-theme")
                            .outline()
                            .small()
                            .icon(Icon::new(if self.dark_mode {
                                IconName::Sun
                            } else {
                                IconName::Moon
                            }))
                            .label(if self.dark_mode { "Light" } else { "Dark" })
                            .tooltip("Toggle Dark / Light theme (Ctrl+Shift+L)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_theme_mode(window, cx);
                            })),
                    )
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
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.show_shortcuts_doc(window, cx);
                            }))
                            .child(img(self.brand_logo.clone()).w(px(20.)).h(px(20.)))
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child("jinr.ai"),
                            ),
                    ),
            )
    }

    /// Renders a compact searchable dropdown trigger button whose live window bounds are recorded
    /// during prepaint so the unified floating picker anchors cleanly above or below it.
    fn render_picker_trigger(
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
        let is_open = self.active_picker == Some(kind);
        let bounds_cell = self
            .picker_trigger_bounds
            .get(&kind)
            .cloned()
            .unwrap_or_else(|| Rc::new(Cell::new(Bounds::default())));

        div()
            .id(trigger_id)
            .test_support()
            .w_full()
            .h(if small { px(28.) } else { px(26.) })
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
            .on_prepaint(move |bounds, _window, _cx| {
                bounds_cell.set(bounds);
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.toggle_picker(kind, window, cx);
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .truncate()
                    .text_color(if is_empty {
                        theme.muted_foreground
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

    /// Unified floating searchable picker popup used by ALL searchable dropdowns (`Session` Alt+S,
    /// `Model` Alt+M, `WorkspaceDoc` Alt+F, and ComfyUI `Workflow`/`Aspect Ratio`/`Sampler`/`Scheduler`).
    /// Identical keyboard UX to History/Predictive/Slash: steals focus immediately on open, filters
    /// live as you type, navigates with ↑/↓, confirms with Enter/Tab/Click, dismisses with Esc/Click-outside.
    fn render_active_picker_overlay(
        &self,
        kind: PickerKind,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let current_label = self.picker_display_label(kind);
        let bounds = self
            .picker_trigger_bounds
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

        let total = self.picker_filtered.len();

        let mut rows = div()
            .id("jinrai-picker-list")
            .w_full()
            .flex()
            .flex_col()
            .gap_0p5()
            .max_h(px(280.))
            .overflow_y_scroll()
            .track_scroll(&self.picker_scroll)
            .pr_3();

        if total == 0 {
            rows = rows.child(
                div()
                    .flex_shrink_0()
                    .px_2()
                    .py_2()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("No matching items"),
            );
        } else {
            for (idx, item) in self.picker_filtered.iter().enumerate() {
                let item = item.clone();
                let item_click = item.clone();
                let selected = idx == self.picker_selected_idx;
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
                                .text_sm()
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

        let count_hint = if total == self.picker_all_items.len() {
            format!("{total} • ↑↓ Enter/Tab Esc")
        } else {
            format!("{total}/{} • ↑↓ Enter/Tab Esc", self.picker_all_items.len())
        };

        let popup_card = div()
            .id("jinrai-picker-popup")
            .test_support()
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_1()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(theme.primary)
                            .child(kind.title()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(count_hint),
                    ),
            )
            .child(
                Input::new(&self.picker_search_input)
                    .id("picker-search-input")
                    .aria_label(kind.search_placeholder())
                    .xsmall(),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .child(rows)
                    .child(Scrollbar::vertical(&self.picker_scroll)),
            );

        div()
            .id("jinrai-picker-backdrop")
            .absolute()
            .inset_0()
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

    /// Model bar matching ollama-gui 1:1:
    /// Left: icon-only microchip Preload (Alt+P) + expanding Model dropdown (Alt+M)
    /// Right: [Database] Ctx dropdown, [Thermometer] Temp dropdown, [Repeat] Rep dropdown, [RefreshCw]
    fn render_model_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let refresh_tip = if self.models.is_empty() {
            "Refresh models & GPU VRAM (F5)".to_string()
        } else {
            format!(
                "Refresh models & GPU VRAM (F5 — {} {})",
                self.models.len(),
                if self.models.len() == 1 {
                    "model"
                } else {
                    "models"
                }
            )
        };

        let ctx_auto_btn = Button::new("ctx-auto-btn")
            .xsmall()
            .icon(Icon::new(IconName::Database))
            .tooltip("Context size / num_ctx (Alt+C) — click or Alt+Shift+C to reset to Auto (✦)")
            .on_click(cx.listener(|this, _, _, cx| {
                this.reset_ctx(cx);
            }));
        let ctx_auto_btn = if self.ctx_override.is_some() {
            ctx_auto_btn.primary()
        } else {
            ctx_auto_btn.outline()
        };

        let temp_auto_btn = Button::new("temp-auto-btn")
            .xsmall()
            .icon(Icon::new(IconName::Thermometer))
            .tooltip("Temperature (Alt+T) — click or Alt+Shift+T to reset to Auto (✦)")
            .on_click(cx.listener(|this, _, _, cx| {
                this.reset_temp(cx);
            }));
        let temp_auto_btn = if self.temp_override.is_some() {
            temp_auto_btn.primary()
        } else {
            temp_auto_btn.outline()
        };

        let rep_auto_btn = Button::new("rep-auto-btn")
            .xsmall()
            .icon(Icon::new(IconName::Repeat))
            .tooltip("Repeat penalty (Alt+R) — click or Alt+Shift+R to reset to Auto (✦)")
            .on_click(cx.listener(|this, _, _, cx| {
                this.reset_repeat(cx);
            }));
        let rep_auto_btn = if self.repeat_penalty.is_some() {
            rep_auto_btn.primary()
        } else {
            rep_auto_btn.outline()
        };

        div()
            .w_full()
            .h(px(38.))
            .px_3()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .bg(theme.background)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("preload-model")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::Microchip))
                            .tooltip("Preload selected model into VRAM (Alt+P — uses current Ctx)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.preload_model(cx);
                            })),
                    )
                    .child(
                        div().flex_1().min_w(px(140.)).max_w(px(360.)).child(
                            self.render_picker_trigger(
                                PickerKind::Model,
                                "model-select",
                                "Select Ollama model…",
                                false,
                                cx,
                            ),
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
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(ctx_auto_btn)
                            .child(
                                div().w(px(86.)).child(
                                    Select::new(&self.ctx_select)
                                        .id("ctx-select")
                                        .xsmall()
                                        .accessibility_label("Context size")
                                        .menu_width(px(104.)),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(temp_auto_btn)
                            .child(
                                div().w(px(66.)).child(
                                    Select::new(&self.temp_select)
                                        .id("temp-select")
                                        .xsmall()
                                        .accessibility_label("Temperature")
                                        .menu_width(px(84.)),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(rep_auto_btn)
                            .child(
                                div().w(px(68.)).child(
                                    Select::new(&self.rep_select)
                                        .id("rep-select")
                                        .xsmall()
                                        .accessibility_label("Repeat penalty")
                                        .menu_width(px(84.)),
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
                    ),
            )
    }

    /// Shared Response header bar (1:1 minimal parity with ollama-gui):
    /// Left: Markdown, Brief, Images switches
    /// Right: Doc (Alt+D), Find (Ctrl+F), Compact (Ctrl+Shift+A), ctx meter + bar, GPU %, tok/s
    /// (Edit Last = Alt+E, Copy Last = Ctrl+Shift+C, Global Search = Ctrl+Shift+F — shortcuts, not button clutter!)
    fn render_response_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let secondary = cx.theme().secondary;
        let border = cx.theme().border;
        let muted = cx.theme().muted;
        let muted_fg = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let warning = cx.theme().warning;
        let danger = cx.theme().danger;
        let success = cx.theme().success;
        let md_on = self.markdown_formatted;

        let find_btn = Button::new("toggle-find")
            .xsmall()
            .icon(Icon::new(IconName::Search))
            .tooltip("Find in Results (Ctrl+F • Global Search: Ctrl+Shift+F)")
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_find_bar(cx);
            }));
        let find_btn = if self.find_bar_open {
            find_btn.primary()
        } else {
            find_btn.outline()
        };

        let ws_btn = Button::new("workspace-btn")
            .xsmall()
            .icon(Icon::new(IconName::Folder))
            .tooltip("Open Planning Workspace settings & files (Alt+W)")
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_workspace_panel(cx);
            }));
        let ws_btn = if self.ws_panel_open {
            ws_btn.primary()
        } else {
            ws_btn.outline()
        };

        let doc_btn = Button::new("toggle-doc")
            .xsmall()
            .icon(Icon::new(IconName::FileText))
            .tooltip("Toggle Document column (Alt+D)")
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_doc_column(cx);
            }));
        let doc_btn = if self.doc_col_open {
            doc_btn.primary()
        } else {
            doc_btn.outline()
        };

        let est_tokens = self
            .last_prompt_tokens
            .unwrap_or_else(|| (self.cached_transcript_raw.len() / 4) as u64);
        let effective_ctx = self.ctx_override.or(self.running_model_ctx);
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
            Some(c) if c >= 1024 && c % 1024 == 0 => format!("{tok_str}/{}k", c / 1024),
            Some(c) => format!("{tok_str}/{c}"),
            None => tok_str,
        };

        let compact_btn = Button::new("compact-session-btn")
            .xsmall()
            .icon(Icon::new(IconName::Archive))
            .disabled(self.busy || self.turns.len() < 6)
            .tooltip("Compact context now (Ctrl+Shift+K / /compact)")
            .on_click(cx.listener(|this, _, _, cx| {
                this.compact_session(cx);
            }));
        let compact_btn = if ctx_near_full && self.turns.len() >= 6 {
            compact_btn.primary()
        } else {
            compact_btn.outline()
        };

        let gpu_color = match self.gpu_pct {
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
            .text_sm()
            .font_semibold()
            .text_color(gpu_color)
            .tooltip({
                let tip = self.gpu_tooltip.clone();
                move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.refresh_gpu_telemetry(cx);
            }))
            .child(self.gpu_badge.clone());

        let doc_controls = div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(ws_btn)
            .child(doc_btn);

        let results_right_group = div()
            .flex()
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
                    .text_sm()
                    .text_color(if ctx_near_full { danger } else { muted_fg })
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
            .child(gpu_pill)
            .when_some(self.last_tok_per_sec, |el, tps| {
                el.child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_color(primary)
                        .child(format!("{tps:.1} tok/s")),
                )
            });

        let results_header = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .px_3()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(self.render_toggle_switch(
                        "toggle-markdown",
                        IconName::FileText,
                        "Markdown",
                        self.markdown_formatted,
                        false,
                        "Render Markdown (turn off for raw text — Ctrl+Shift+M)",
                        |this, _, window, cx| this.toggle_markdown(window, cx),
                        cx,
                    ))
                    .child(self.render_toggle_switch(
                        "toggle-brief",
                        IconName::Minimize2,
                        "Brief",
                        self.brief_mode,
                        !md_on,
                        "Collapse thinking traces (Ctrl+Shift+H)",
                        |this, _, window, cx| this.toggle_brief(window, cx),
                        cx,
                    ))
                    .child(self.render_toggle_switch(
                        "toggle-images",
                        IconName::Image,
                        "Images",
                        self.images_enabled,
                        !md_on,
                        "Show inline images in Results (Ctrl+Shift+I)",
                        |this, _, _, cx| this.toggle_images(cx),
                        cx,
                    )),
            )
            .child(results_right_group);

        let doc_w = self.doc_width;
        div()
            .w_full()
            .h(px(36.))
            .flex()
            .items_center()
            .bg(secondary)
            .border_b_1()
            .border_color(border)
            .child(results_header)
            .child(if self.doc_col_open {
                div()
                    .w(px(doc_w + 6.0))
                    .h_full()
                    .px_3()
                    .border_l_1()
                    .border_color(border)
                    .flex()
                    .items_center()
                    .justify_end()
                    .child(doc_controls)
                    .into_any_element()
            } else {
                div()
                    .h_full()
                    .pr_3()
                    .flex()
                    .items_center()
                    .child(doc_controls)
                    .into_any_element()
            })
    }

    fn render_find_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let count_text = if let Some(err) = &self.find_error {
            err.to_string()
        } else {
            let q = self.find_input.read(cx).value();
            if q.trim().is_empty() {
                String::new()
            } else if self.find_match_count == 1 {
                "1 match".to_string()
            } else {
                format!("{} matches", self.find_match_count)
            }
        };

        let regex_btn = Button::new("find-regex")
            .xsmall()
            .label(".*")
            .tooltip("Regular expression")
            .on_click(cx.listener(|this, _, _, cx| {
                this.find_regex = !this.find_regex;
                this.recompute_find_matches(cx);
            }));
        let regex_btn = if self.find_regex {
            regex_btn.primary()
        } else {
            regex_btn.ghost()
        };

        let case_btn = Button::new("find-case")
            .xsmall()
            .label("Aa")
            .tooltip("Match case")
            .on_click(cx.listener(|this, _, _, cx| {
                this.find_case = !this.find_case;
                this.recompute_find_matches(cx);
            }));
        let case_btn = if self.find_case {
            case_btn.primary()
        } else {
            case_btn.ghost()
        };

        div()
            .id("jinrai-find-bar")
            .test_support()
            .w_full()
            .h(px(36.))
            .px_3()
            .flex()
            .items_center()
            .gap_2()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(Icon::new(IconName::Search).xsmall().text_color(theme.muted_foreground))
            .child(
                div().w(px(260.)).child(
                    Input::new(&self.find_input)
                        .id("find-results-input")
                        .aria_label("Find in Results")
                        .xsmall(),
                ),
            )
            .child(regex_btn)
            .child(case_btn)
            .child(
                div()
                    .id("find-match-count")
                    .test_support()
                    .aria_label(count_text.clone())
                    .flex_1()
                    .text_sm()
                    .text_color(if self.find_error.is_some() {
                        theme.danger
                    } else {
                        theme.muted_foreground
                    })
                    .child(count_text),
            )
            .child(
                Button::new("find-open-global")
                    .outline()
                    .xsmall()
                    .label("All Sessions")
                    .tooltip("Search across all sessions (Ctrl+Shift+F)")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let cur = this.find_input.read(cx).value().to_string();
                        this.find_bar_open = false;
                        this.active_picker = None;
                        this.history_popup_open = false;
                        this.predictive_popup_open = false;
                        this.slash_matches.clear();
                        this.global_search_open = true;
                        this.global_search_selected_idx = 0;
                        this.global_search_scroll.scroll_to_item(0);
                        this.global_search_input.update(cx, |inp, cx| {
                            if !cur.trim().is_empty() {
                                inp.set_value(cur, window, cx);
                            }
                            inp.focus(window, cx);
                        });
                        this.recompute_global_search(cx);
                    })),
            )
            .child(
                Button::new("find-close")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::X))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.find_bar_open = false;
                        cx.notify();
                    })),
            )
    }

    fn render_global_search_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let query_str = self.global_search_input.read(cx).value().trim().to_string();
        let all_btn = Button::new("global-search-all")
            .xsmall()
            .label("All")
            .tooltip("Include session metadata (model, API URL, workspace)")
            .on_click(cx.listener(|this, _, _, cx| {
                this.global_search_all = !this.global_search_all;
                this.recompute_global_search(cx);
            }));
        let all_btn = if self.global_search_all {
            all_btn.primary()
        } else {
            all_btn.ghost()
        };

        let mut results_col = div()
            .id("global-search-results")
            .test_support()
            .flex()
            .flex_col()
            .gap_1p5()
            .w_full()
            .max_h(px(340.))
            .overflow_y_scroll()
            .track_scroll(&self.global_search_scroll)
            .pr_3();

        if self.global_search_hits.is_empty() {
            let msg = if query_str.is_empty() {
                "Type to search across every session with SQLite FTS5…"
            } else {
                "No matches across sessions"
            };
            results_col = results_col.child(
                div()
                    .flex_shrink_0()
                    .px_3()
                    .py_3()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(msg),
            );
        } else {
            let match_highlight = HighlightStyle {
                color: Some(theme.foreground),
                font_weight: Some(FontWeight::BOLD),
                background_color: Some(theme.warning.opacity(0.28)),
                ..Default::default()
            };
            for (idx, hit) in self.global_search_hits.iter().enumerate() {
                let selected = idx == self.global_search_selected_idx;
                let is_current_session = hit.session_id == self.active_session_id;
                let row_bg = if selected {
                    theme.primary.opacity(0.14)
                } else {
                    theme.background
                };
                let row_border = if selected {
                    theme.primary
                } else {
                    theme.border.opacity(0.65)
                };
                let (role_label, role_bg, role_fg) = match hit.role.as_str() {
                    "user" => (
                        "prompt".to_string(),
                        theme.muted,
                        theme.muted_foreground,
                    ),
                    "assistant" => (
                        if !hit.model.trim().is_empty() {
                            hit.model.clone()
                        } else {
                            "reply".to_string()
                        },
                        theme.primary.opacity(0.16),
                        theme.primary,
                    ),
                    "settings" => (
                        "settings".to_string(),
                        theme.warning.opacity(0.18),
                        theme.warning,
                    ),
                    other => (
                        other.to_string(),
                        theme.muted,
                        theme.muted_foreground,
                    ),
                };

                let (clean_snippet, match_ranges) =
                    parse_search_snippet(&hit.snippet, &query_str);
                let display_snippet = if clean_snippet.is_empty() {
                    "(empty message)".to_string()
                } else {
                    clean_snippet
                };
                let styled_snippet = StyledText::new(display_snippet).with_highlights(
                    match_ranges
                        .into_iter()
                        .map(|r| (r, match_highlight))
                        .collect::<Vec<_>>(),
                );

                results_col = results_col.child(
                    div()
                        .id(SharedString::from(format!("gsearch-hit-{idx}")))
                        .test_support()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .flex_shrink_0()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .border_1()
                        .border_color(row_border)
                        .bg(row_bg)
                        .hover(|s| {
                            if selected {
                                s
                            } else {
                                s.bg(theme.list_hover).border_color(theme.border)
                            }
                        })
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.accept_global_search_hit(idx, window, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .w_full()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_semibold()
                                                .text_color(theme.foreground)
                                                .truncate()
                                                .child(hit.session_name.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded_sm()
                                                .bg(role_bg)
                                                .text_xs()
                                                .text_color(role_fg)
                                                .child(role_label),
                                        )
                                        .when(is_current_session, |el| {
                                            el.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_xs()
                                                    .text_color(theme.muted_foreground)
                                                    .child("current"),
                                            )
                                        }),
                                )
                                .when(selected, |el| {
                                    el.child(
                                        div()
                                            .flex_shrink_0()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(theme.primary)
                                            .child("Enter ↵"),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .text_sm()
                                .line_height(px(20.))
                                .text_color(theme.muted_foreground)
                                .child(styled_snippet),
                        ),
                );
            }
        }

        let hits_count = self.global_search_hits.len();
        let count_label = if hits_count == 1 {
            "1 match • ↑↓ Enter/Tab Esc".to_string()
        } else {
            format!("{hits_count} matches • ↑↓ Enter/Tab Esc")
        };

        div()
            .id("jinrai-global-search")
            .test_support()
            .w_full()
            .flex_shrink_0()
            .p_3()
            .gap_2p5()
            .flex()
            .flex_col()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.primary)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(IconName::Search).xsmall().text_color(theme.primary))
                    .child(
                        div().flex_1().child(
                            Input::new(&self.global_search_input)
                                .id("global-search-input")
                                .aria_label("Global search across all sessions")
                                .xsmall(),
                        ),
                    )
                    .child(all_btn)
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(count_label),
                    )
                    .child(
                        Button::new("global-search-close")
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.global_search_open = false;
                                this.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(1.))
                    .bg(theme.border.opacity(0.6)),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .child(results_col)
                    .child(Scrollbar::vertical(&self.global_search_scroll)),
            )
    }

    /// Sessions sidebar matching ollama-gui: session list on top, 2x3 icon toolbar anchored at the BOTTOM
    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                                    .xsmall(),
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
                                .ghost()
                                .xsmall()
                                .icon(Icon::new(IconName::X))
                                .tooltip("Cancel rename (Esc)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.renaming_session = false;
                                    this.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
                                    cx.notify();
                                })),
                        ),
                );
            } else {
                let btn = Button::new(SharedString::from(format!("sess-{sid}")))
                    .small()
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
                            .text_sm()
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
                                        .icon(Icon::new(IconName::Minus))
                                        .tooltip("Delete active session (Ctrl+Shift+Backspace)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.request_delete_active_session(cx);
                                        })),
                                ),
                            ),
                    ),
            )
    }

    fn render_history_popup(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let sess_name = self.active_session_name();
        let mut list = div()
            .id("jinrai-history-list")
            .flex()
            .flex_col()
            .gap_0p5()
            .max_h(px(230.))
            .overflow_y_scroll();
        if self.history_matches.is_empty() {
            list = list.child(
                div()
                    .px_2()
                    .py_1p5()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("No matching prompts in this session's history"),
            );
        } else {
            for (idx, item) in self.history_matches.iter().enumerate() {
                let selected = idx == self.history_selected_idx;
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
                                .text_sm()
                                .text_color(text_fg)
                                .child(preview),
                        )
                        .test_support(),
                );
            }
        }

        let ib = self.prompt_input.read(cx).input_bounds();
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
                            .text_sm()
                            .font_semibold()
                            .text_color(theme.primary)
                            .child(format!("History ({sess_name}):")),
                    )
                    .child(
                        div().flex_1().child(
                            Input::new(&self.history_search_input)
                                .id("history-search-input")
                                .aria_label("Reverse prompt history search")
                                .xsmall(),
                        ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "{} matches • ↑/↓ • Enter",
                                self.history_matches.len()
                            )),
                    )
                    .child(
                        Button::new("history-close")
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip("Close (Esc)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.history_popup_open = false;
                                this.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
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

    fn render_predictive_popup(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let mut rows = div()
            .id("jinrai-predictive-list")
            .flex()
            .flex_col()
            .gap_0p5()
            .max_h(px(300.))
            .overflow_y_scroll();
        for (idx, item) in self.predictive_items.iter().enumerate() {
            let selected = idx == self.predictive_selected_idx;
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
                            .text_sm()
                            .text_color(text_fg)
                            .child(display_label),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(tag_fg)
                            .child(tag),
                    )
                    .test_support(),
            );
        }

        // Anchor directly at the live caret position in window coordinates (directly above the caret line)
        let anchor_pos = {
            let ed = self.prompt_input.read(cx);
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
                        && !this.prompt_input.focus_handle(cx).is_focused(window)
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
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(theme.primary)
                                    .child(format!("Suggestions ({})", self.predictive_items.len())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child("↑/↓ • Enter/Tab • Esc"),
                            )
                            .child(
                                Button::new("pred-close")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.predictive_popup_open = false;
                                        this.predictive_items.clear();
                                        this.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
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
    fn render_lexicon_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let anchor_pos = {
            let ed = self.prompt_input.read(cx);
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
        let has_store = self.lexicon_store.is_some();
        let installing = self.lexicon_install_progress.is_some();
        let query_word = self.active_lexicon_word().unwrap_or_default();
        let has_history = !self.lexicon_history.is_empty();
        let has_entry = self.lexicon_entry.as_ref().is_some_and(|e| !e.is_empty());

        let register_btn = Button::new("lexicon-register-btn")
            .xsmall()
            .outline()
            .label(self.lexicon_register.label())
            .tooltip(format!(
                "Register lens: {} — press 'r' to cycle",
                self.lexicon_register.description()
            ))
            .on_click(cx.listener(|this, _, window, cx| {
                this.cycle_lexicon_register(cx);
                this.refocus_lexicon_popover(window, cx);
            }));

        let tab_btn = Button::new("lexicon-tab-btn")
            .xsmall()
            .outline()
            .label(if self.lexicon_tab_full_def {
                "Synonyms"
            } else {
                "Full Def"
            })
            .tooltip("Toggle Sense-Glossed Thesaurus / Full Definitions & Etymology (Tab)")
            .on_click(cx.listener(|this, _, window, cx| {
                this.lexicon_tab_full_def = !this.lexicon_tab_full_def;
                this.refocus_lexicon_popover(window, cx);
                cx.notify();
            }));

        let ask_ai_btn = Button::new("lexicon-ask-ai-btn")
            .xsmall()
            .outline()
            .disabled(self.lexicon_ai_busy || !has_store || !has_entry)
            .label("Ask AI")
            .tooltip("Ask local Ollama for tone, connotation & example usage (press 'n')")
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_lexicon_ask_ai(cx);
                this.refocus_lexicon_popover(window, cx);
            }));

        let ai_btn = Button::new("lexicon-ai-fit-btn")
            .xsmall()
            .primary()
            .disabled(self.lexicon_ai_busy || !has_store || self.lexicon_candidates.is_empty())
            .label(if self.lexicon_ai_busy {
                "AI…"
            } else {
                "AI Fit"
            })
            .tooltip("Rank verified local synonyms for your active sentence with Ollama (press 'a')")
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
            .track_scroll(&self.lexicon_scroll)
            .pr_3();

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
                            .text_sm()
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child("Offline English Dictionary & Thesaurus not installed yet"),
                    )
                    .child(
                        div()
                            .text_sm()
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
                                    .xsmall()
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
                                    .xsmall()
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
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Type any word above and press Enter to test meanings & synonyms, or open Alt+L / K on a prompt word."),
            );
        } else if let Some(entry) = self.lexicon_entry.as_ref() {
            // Optional in-popover AI nuance note (never written to disk)
            if let Some(ref note) = self.lexicon_ai_note {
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
                                .text_xs()
                                .font_semibold()
                                .text_color(theme.warning)
                                .child("AI Nuance & Usage (scratch — not saved)"),
                        )
                        .child(
                            div()
                                .text_sm()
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
                                .text_sm()
                                .font_semibold()
                                .text_color(theme.primary)
                                .child("Project Glossary"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.foreground)
                                .child(gnote.clone()),
                        ),
                );
            }

            if entry.is_empty() {
                if self.lexicon_suggestions.is_empty() {
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .py_2()
                            .text_sm()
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
                            .text_xs()
                            .font_semibold()
                            .text_color(theme.warning)
                            .child(format!(
                                "No exact match for '{query_word}' — did you mean? (↑↓ select • Enter to look up)"
                            )),
                    );
                    for (idx, sugg) in self.lexicon_suggestions.iter().enumerate() {
                        let selected = idx == self.lexicon_selected_idx;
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
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .child(sugg.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.primary)
                                        .child("Look up →"),
                                ),
                        );
                    }
                }
            } else if !self.lexicon_tab_full_def {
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
                            .text_sm()
                            .text_color(theme.foreground.opacity(0.86))
                            .child(format!("({}) {}", first.pos, first.gloss)),
                    );
                }

                if self.lexicon_candidates.is_empty() {
                    body = body.child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .py_2()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child("No synonyms listed for this word — press Tab for Full Def."),
                    );
                } else {
                    for (idx, syn) in self.lexicon_candidates.iter().enumerate() {
                        let selected = idx == self.lexicon_selected_idx;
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
                                                .text_sm()
                                                .font_semibold()
                                                .text_color(theme.foreground)
                                                .child(syn.word.clone()),
                                        )
                                        .when(!right_note.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .min_w_0()
                                                    .text_sm()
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
                                                .text_xs()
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
                                                .text_xs()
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
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "{} colloquial/slang term(s) tucked aside in {} mode — press 'r' for Ideation",
                                entry.tucked_colloquial.len(),
                                self.lexicon_register.label()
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
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(theme.primary)
                                    .child("Etymology"),
                            )
                            .child(
                                div()
                                    .text_sm()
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
                                    .text_sm()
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
                                        .text_sm()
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
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(format!("Antonyms: {}", entry.antonyms.join(", "))),
                    );
                }
            }
        }

        let header_word = self
            .lexicon_entry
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
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.lexicon_search_focused(window, cx)
                        && !this.prompt_input.focus_handle(cx).is_focused(window)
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
                            .when(has_entry && self.lexicon_scratch_word.is_some(), |row| {
                                let hw = self
                                    .lexicon_entry
                                    .as_ref()
                                    .map(|e| e.word.clone())
                                    .unwrap_or_else(|| query_word.clone());
                                let lbl = if self.lexicon_replace_span {
                                    "Replace"
                                } else {
                                    "Insert"
                                };
                                row.child(
                                    Button::new("lexicon-use-headword-btn")
                                        .xsmall()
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
                            .child(tab_btn)
                            .child(ask_ai_btn)
                            .child(ai_btn)
                            .child(
                                Button::new("lexicon-close")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.lexicon_open = false;
                                        this.prompt_input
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
                                    .xsmall()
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
                                .child(Input::new(&self.lexicon_search_input).xsmall()),
                        )
                        .child(
                            Button::new("lexicon-lookup-btn")
                                .xsmall()
                                .outline()
                                .label("Lookup")
                                .tooltip("Look up the typed word (Enter)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let val = this
                                        .lexicon_search_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .to_string();
                                    if !val.is_empty() {
                                        this.lexicon_replace_span = false;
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
                    .child(Scrollbar::vertical(&self.lexicon_scroll)),
            )
            .child(
                div()
                    .px_1()
                    .pt_0p5()
                    .border_t_1()
                    .border_color(theme.border.opacity(0.6))
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(if !self.lexicon_suggestions.is_empty() {
                        "↑↓ / Ctrl+J/K select spelling • Enter look up & list synonyms • Esc close"
                    } else if !self.lexicon_replace_span {
                        "↑↓ / Ctrl+J/K select • Enter insert • → hop • / search • b back • Tab Def/Syn • r reg • n Ask AI • a AI Fit • Esc close"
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

    fn render_slash_popup(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let mut rows = div()
            .id("jinrai-slash-list")
            .flex()
            .flex_col()
            .gap_0p5()
            .max_h(px(230.))
            .overflow_y_scroll();
        for (idx, spec) in self.slash_matches.iter().enumerate() {
            let selected = idx == self.slash_selected_idx;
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
                            .text_sm()
                            .font_family(theme.mono_font_family.clone())
                            .font_semibold()
                            .text_color(cmd_fg)
                            .child(spec.cmd),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .text_color(desc_fg)
                            .child(spec.description),
                    )
                    .test_support(),
            );
        }

        let ib = self.prompt_input.read(cx).input_bounds();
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
                        && !this.prompt_input.focus_handle(cx).is_focused(window)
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
                            .text_sm()
                            .font_semibold()
                            .text_color(theme.primary)
                            .child(format!(
                                "Slash Commands ({} matching — ↑/↓ • Tab/Enter)",
                                self.slash_matches.len()
                            )),
                    )
                    .child(
                        Button::new("slash-close")
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.slash_matches.clear();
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

    fn render_chat_column(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bg = cx.theme().background;
        let secondary = cx.theme().secondary;
        let border = cx.theme().border;
        let muted_fg = cx.theme().muted_foreground;
        let busy = self.busy;
        let thumbs_dir = self.thumbs_dir.clone();
        let thumb_px = self.config.comfyui.thumb_px;

        // Zero-hitch instant view swap: cached background-parsed TextViewState (with/without images)
        // vs rope-backed read-only Textarea for Raw view (never blocks the UI thread!).
        let results_view = if !self.markdown_formatted {
            Textarea::new(&self.results_raw_state)
                .readonly(true)
                .appearance(false)
                .bordered(false)
                .h_full()
                .into_any_element()
        } else {
            let state = if self.images_enabled {
                &self.results_md_images
            } else {
                &self.results_md_links
            };
            let weak_for_copy = cx.weak_entity();
            let weak_for_link = cx.weak_entity();
            TextView::new(state)
                .image_source(move |uri| resolve_markdown_image_source(uri, &thumbs_dir, thumb_px))
                .code_block_actions(move |block, _, cx| {
                    build_code_block_action_bar(weak_for_copy.clone(), block.lang(), block.code(), cx)
                })
                .on_link_click(move |url, _, window, cx| {
                    if let Some(app) = weak_for_link.upgrade() {
                        let url_s = url.to_string();
                        app.update(cx, |this, cx| {
                            this.handle_markdown_link_click(&url_s, window, cx);
                        });
                    }
                })
                .selectable(true)
                .scrollable(false)
                .stream_fade(busy)
                .w_full()
                .into_any_element()
        };

        let scroll_for_track = self.results_scroll.clone();
        let metrics_for_track = self.results_last_metrics.clone();
        let show_scroll_to_bottom = !self.results_autoscroll
            && f32::from(self.results_scroll.max_offset().y) > 1.0;

        let results_panel = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .when(self.find_bar_open, |el| el.child(self.render_find_bar(cx)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .on_scroll(cx.listener(|this, ev: &ScrollEvent, window, cx| {
                        let dy: f32 = ev.delta.pixel_delta(window.line_height()).y.into();
                        let cur_max_y: f32 = this.results_scroll.max_offset().y.into();
                        let cur_off_y: f32 = this.results_scroll.offset().y.into();
                        if dy > 0.5 && cur_max_y > 1.0 {
                            if this.results_autoscroll {
                                this.results_autoscroll = false;
                                cx.notify();
                            }
                        } else if dy < -0.5 && !this.results_autoscroll {
                            let projected_off_y = (cur_off_y + dy).clamp(-cur_max_y, 0.0);
                            if cur_max_y <= 1.0 || (cur_max_y + projected_off_y) <= 16.0 {
                                this.results_autoscroll = true;
                                this.results_scroll.scroll_to_bottom();
                                cx.notify();
                            }
                        }
                    }))
                    .child({
                        let show_welcome_brand = self.markdown_formatted
                            && self.turns.is_empty()
                            && !self.busy
                            && self.streaming_content.is_empty()
                            && self.streaming_thinking.is_empty();
                        let results_fg = cx.theme().foreground;
                        div()
                            .id("results-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.results_scroll)
                            .p_4()
                            .when(show_welcome_brand, |el| {
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .mb_2()
                                        .child(img(self.brand_logo.clone()).w(px(28.)).h(px(28.)))
                                        .child(
                                            div()
                                                .text_2xl()
                                                .font_bold()
                                                .text_color(results_fg)
                                                .child("jinr.ai"),
                                        ),
                                )
                            })
                            .child(results_view)
                    })
                    .child(Scrollbar::vertical(&self.results_scroll))
                    .child(
                        div()
                            .absolute()
                            .size_0()
                            .child(gpui_kit::canvas(
                                |_, _, _| (),
                                move |_, _, _, _| {
                                    let off_y: f32 = scroll_for_track.offset().y.into();
                                    let max_y: f32 = scroll_for_track.max_offset().y.into();
                                    metrics_for_track.set((off_y, max_y));
                                },
                            )),
                    )
                    .when(show_scroll_to_bottom, |el| {
                        el.child(
                            div()
                                .absolute()
                                .right(px(18.))
                                .bottom(px(12.))
                                .child(
                                    Button::new("scroll-to-bottom-btn")
                                        .primary()
                                        .small()
                                        .icon(Icon::new(IconName::ArrowDownToLine))
                                        .tooltip("Jump to most recent entry & resume autoscroll (Ctrl+Shift+↓)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.jump_results_to_bottom(cx);
                                        })),
                                ),
                        )
                    }),
            );

        let prompt_h = self.prompt_height;
        let vim_bar_h = if self.vim_enabled { 24.0 } else { 0.0 };
        let ws_edit_bar_h = if self.editing_ws_file.is_some() {
            28.0
        } else {
            0.0
        };
        let editor_h = (prompt_h - 86.0 - vim_bar_h - ws_edit_bar_h).clamp(56.0, 480.0);
        let prompt_panel = div()
            .size_full()
            .p_3()
            .gap_2()
            .flex()
            .flex_col()
            .bg(secondary)
            .when_some(self.editing_ws_file.clone(), |el, rel| {
                let primary = cx.theme().primary;
                let title_bar = cx.theme().title_bar;
                el.child(
                    div()
                        .id("jinrai-ws-edit-bar")
                        .w_full()
                        .h(px(26.))
                        .px_2()
                        .rounded_sm()
                        .bg(title_bar)
                        .border_1()
                        .border_color(primary)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            Button::new("ws-edit-open-ext")
                                .ghost()
                                .xsmall()
                                .icon(Icon::new(IconName::ExternalLink))
                                .label(format!("Editing {rel}"))
                                .tooltip("Open file in default OS editor")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_active_ws_doc_external(cx);
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("ws-edit-save-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Save))
                                        .label("Save")
                                        .tooltip("Save to disk without exiting (:w)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.save_ws_file_from_prompt(
                                                false, false, window, cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("ws-edit-discuss-btn")
                                        .outline()
                                        .xsmall()
                                        .label("Commit & Discuss")
                                        .tooltip("Commit to disk and return to chat referencing this file")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.save_ws_file_from_prompt(true, true, window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("ws-edit-cancel-btn")
                                        .ghost()
                                        .xsmall()
                                        .icon(Icon::new(IconName::X))
                                        .tooltip("Discard unsaved edits & exit (Ctrl+L / :q!)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.cancel_edit_ws_file(window, cx);
                                        })),
                                ),
                        )
                        .test_support(),
                )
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
                            .gap_4()
                            .child(self.render_toggle_switch(
                                "toggle-thinking",
                                IconName::Lightbulb,
                                "Thinking",
                                self.thinking_enabled,
                                false,
                                "Enable/disable model thinking traces (Ctrl+Shift+T)",
                                |this, _, _, cx| this.toggle_thinking(cx),
                                cx,
                            ))
                            .child(self.render_toggle_switch(
                                "toggle-diffusion",
                                IconName::Paintbrush,
                                "Diffusion",
                                self.diffusion_enabled,
                                false,
                                "Enable private LAN ComfyUI diffusion (Ctrl+Shift+G)",
                                |this, _, _, cx| this.toggle_diffusion(cx),
                                cx,
                            ))
                            .child(self.render_toggle_switch(
                                "toggle-online",
                                IconName::Globe,
                                "Online",
                                self.online_enabled,
                                false,
                                "Enable Online web/image search (Ctrl+Shift+W)",
                                |this, _, _, cx| this.toggle_online(cx),
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when_some(self.editing_turn.as_ref(), |el, (_, _, num)| {
                                let primary = cx.theme().primary;
                                el.child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(primary)
                                        .child(format!("Editing Entry #{num}")),
                                )
                            })
                            .child(
                                div().w(px(176.)).child(self.render_picker_trigger(
                                    PickerKind::Session,
                                    "session-select",
                                    "Session (Alt+S)…",
                                    false,
                                    cx,
                                )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .gap_1p5()
                    .child({
                        let show_vim_block = self.vim_enabled && self.vim.mode == VimMode::Normal;
                        let primary = cx.theme().primary;
                        let prompt_for_block = self.prompt_input.clone();
                        let font_sz = self.config.ui.font_size;

                        div()
                            .id("jinrai-prompt-wrap")
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h(px(editor_h))
                            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                                let ks = &ev.keystroke;
                                if this.lexicon_open
                                    && !ks.modifiers.control
                                    && !ks.modifiers.alt
                                    && !ks.modifiers.platform
                                {
                                    match ks.key.as_str() {
                                        "escape" => {
                                            this.close_overlays(window, cx);
                                            cx.stop_propagation();
                                            return;
                                        }
                                        "/" => {
                                            this.lexicon_search_input.update(cx, |inp, cx| {
                                                inp.focus(window, cx);
                                            });
                                            cx.stop_propagation();
                                            return;
                                        }
                                        "r" => {
                                            this.cycle_lexicon_register(cx);
                                            cx.stop_propagation();
                                            return;
                                        }
                                        "a" => {
                                            this.run_lexicon_ai_fit(cx);
                                            cx.stop_propagation();
                                            return;
                                        }
                                        "n" => {
                                            this.run_lexicon_ask_ai(cx);
                                            cx.stop_propagation();
                                            return;
                                        }
                                        "b" if !this.lexicon_history.is_empty() => {
                                            this.lexicon_go_back(window, cx);
                                            cx.stop_propagation();
                                            return;
                                        }
                                        "j" if this.vim_enabled && this.vim.mode == VimMode::Normal => {
                                            this.navigate_active_popup(true, cx);
                                            cx.stop_propagation();
                                            return;
                                        }
                                        "k" if this.vim_enabled && this.vim.mode == VimMode::Normal => {
                                            this.navigate_active_popup(false, cx);
                                            cx.stop_propagation();
                                            return;
                                        }
                                        _ => {}
                                    }
                                }
                                if ks.modifiers.control
                                    && !ks.modifiers.alt
                                    && !ks.modifiers.platform
                                    && !ks.modifiers.shift
                                    && (ks.key == "space" || ks.key == " ")
                                {
                                    this.open_floating_completions(window, cx);
                                    cx.stop_propagation();
                                    return;
                                }
                                if this.handle_predictive_keydown(ev, window, cx) {
                                    return;
                                }
                                this.handle_prompt_vim_keydown(ev, window, cx);
                            }))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    if this.vim_enabled {
                                        cx.notify();
                                    }
                                }),
                            )
                            .child({
                                let prompt_for_menu = self.prompt_input.clone();
                                Editor::new(&self.prompt_input)
                                    .aria_label("Prompt input")
                                    .gutter_style(
                                        GutterStyle::default()
                                            .with_line_number_color(muted_fg.opacity(0.42))
                                            .with_active_line_number_color(cx.theme().foreground)
                                            .with_gap(px(10.)),
                                    )
                                    .context_menu(move |menu, _, cx| {
                                        let ed = prompt_for_menu.read(cx);
                                        let mis = ed.context_menu_misspelling(cx);
                                        let menu = spelling_context_menu(menu, mis.as_ref());
                                        menu.menu(
                                            "Define & Synonyms (Alt+L)",
                                            Box::new(OpenLexicon),
                                        )
                                        .separator()
                                        .menu("Cut", Box::new(InputCut))
                                        .menu("Copy", Box::new(InputCopy))
                                        .menu("Paste", Box::new(InputPaste))
                                        .separator()
                                        .menu("Select All", Box::new(InputSelectAll))
                                    })
                                    .h(px(editor_h))
                            })
                            .when(show_vim_block, |el| {
                                el.child(
                                    div()
                                        .id("jinrai-vim-block-cursor")
                                        .absolute()
                                        .inset_0()
                                        .child(
                                            gpui_kit::canvas(
                                                |_, _, _| (),
                                                move |_, _, window, cx| {
                                                    let ed = prompt_for_block.read(cx);
                                                    let geom = ed.cursor_layout().or_else(|| {
                                                        ed.prepaint_caret_geometry().map(|g| {
                                                            (g.cursor_bounds(), g.line_height())
                                                        })
                                                    });
                                                    if let Some((cb, line_h)) = geom {
                                                        let bw =
                                                            px((font_sz * 0.62).clamp(8.0, 14.0));
                                                        let bh = cb
                                                            .size
                                                            .height
                                                            .max(line_h * 0.88);
                                                        let rect = gpui_kit::Bounds::new(
                                                            cb.origin,
                                                            size(bw, bh),
                                                        );
                                                        window.paint_quad(gpui_kit::fill(
                                                            rect,
                                                            primary.opacity(0.58),
                                                        ));
                                                        window.paint_quad(gpui_kit::outline(
                                                            rect,
                                                            primary,
                                                            gpui_kit::BorderStyle::Solid,
                                                        ));
                                                    }
                                                },
                                            )
                                            .size_full(),
                                        )
                                        .test_support(),
                                )
                            })
                            .test_support()
                    })
                    .child(
                        div()
                            .id("jinrai-prompt-rail")
                            .w(px(28.))
                            .h_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_1()
                            .child({
                                let btn = Button::new("rail-vim-btn")
                                    .xsmall()
                                    .icon(Icon::new(IconName::Terminal))
                                    .tooltip("Toggle Prompt Vim mode (/vim • Esc=Normal block, i=Insert bar, ?=Help)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_vim_mode(window, cx);
                                    }));
                                if self.vim_enabled {
                                    btn.primary()
                                } else {
                                    btn.ghost()
                                }
                            })
                            .child({
                                let btn = Button::new("rail-spell-btn")
                                    .xsmall()
                                    .icon(Icon::new(IconName::SpellCheck))
                                    .tooltip("Toggle live Hunspell spellcheck (/spell • right-click for fixes)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_spellcheck(cx);
                                    }));
                                if self.spell_enabled {
                                    btn.primary()
                                } else {
                                    btn.ghost()
                                }
                            })
                            .child({
                                let btn = Button::new("rail-history-btn")
                                    .xsmall()
                                    .icon(Icon::new(IconName::Clock))
                                    .tooltip("Reverse prompt history search — active session (Ctrl+R)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_history_search(window, cx);
                                    }));
                                if self.history_popup_open {
                                    btn.primary()
                                } else {
                                    btn.ghost()
                                }
                            }),
                    ),
            )
            .when(self.vim_enabled, |el| {
                let primary = cx.theme().primary;
                let title_bar = cx.theme().title_bar;
                let is_cmd = self.vim.mode == VimMode::Command;
                let left_text = {
                    let pending = self.vim.pending_display();
                    if pending.is_empty() {
                        format!("-- {} --", self.vim.mode.label())
                    } else {
                        format!("-- {} --   {pending}", self.vim.mode.label())
                    }
                };
                el.child(
                    div()
                        .id("jinrai-vim-bar")
                        .w_full()
                        .h(if is_cmd { px(30.) } else { px(26.) })
                        .px_2()
                        .gap_1p5()
                        .rounded_sm()
                        .bg(title_bar)
                        .border_1()
                        .border_color(if is_cmd { primary } else { border })
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(if is_cmd {
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .font_bold()
                                        .text_color(primary)
                                        .child(":"),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.vim_cmd_input)
                                            .id("vim-cmd-input")
                                            .aria_label("Vim Ex command")
                                            .xsmall(),
                                    ),
                                )
                                .into_any_element()
                        } else {
                            div()
                                .text_sm()
                                .font_family(cx.theme().mono_font_family.clone())
                                .font_semibold()
                                .text_color(primary)
                                .child(left_text)
                                .into_any_element()
                        })
                        .child(if is_cmd {
                            div()
                                .text_xs()
                                .text_color(muted_fg)
                                .child("Enter • Esc")
                                .into_any_element()
                        } else {
                            Button::new("vim-help-btn")
                                .ghost()
                                .xsmall()
                                .label("? Vim Help")
                                .tooltip("Open Prompt Vim Reference (? in Normal mode or :help)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.show_vim_help_doc(window, cx);
                                }))
                                .into_any_element()
                        })
                        .test_support(),
                )
            })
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
                            .when_some(
                                self.comfy_progress
                                    .as_ref()
                                    .map(|p| (p.fraction(), p.elapsed_secs))
                                    .or_else(|| {
                                        self.lexicon_install_progress
                                            .as_ref()
                                            .map(|p| (p.fraction, 0u64))
                                    }),
                                |el, (frac_opt, elapsed_secs)| {
                                    let track_w = 110.0_f32;
                                    let bar_fill = if let Some(frac) = frac_opt {
                                        div()
                                            .id("comfy-progress-fill")
                                            .test_support()
                                            .h_full()
                                            .w(px((track_w * frac).clamp(4.0, track_w)))
                                            .rounded_full()
                                            .bg(cx.theme().primary)
                                    } else {
                                        let phase = (elapsed_secs % 4) as f32;
                                        let seg_w = 34.0_f32;
                                        let offset = (phase / 3.0) * (track_w - seg_w);
                                        div()
                                            .id("comfy-progress-fill")
                                            .test_support()
                                            .h_full()
                                            .w(px(seg_w))
                                            .ml(px(offset))
                                            .rounded_full()
                                            .bg(cx.theme().primary.opacity(0.75))
                                    };
                                    el.child(
                                        div()
                                            .id("comfy-progress-bar")
                                            .test_support()
                                            .w(px(track_w))
                                            .h(px(6.))
                                            .flex_shrink_0()
                                            .rounded_full()
                                            .bg(border.opacity(0.65))
                                            .overflow_hidden()
                                            .child(bar_fill),
                                    )
                                },
                            )
                            .child(
                                div()
                                    .id("jinrai-status")
                                    .flex_1()
                                    .min_w_0()
                                    .text_base()
                                    .text_color(
                                        if self.comfy_progress.is_some()
                                            || self.lexicon_install_progress.is_some()
                                        {
                                            cx.theme().foreground
                                        } else {
                                            cx.theme().foreground.opacity(0.88)
                                        },
                                    )
                                    .truncate()
                                    .test_support()
                                    .aria_label(self.status_text.clone())
                                    .child(self.status_text.clone()),
                            ),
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
                            .when(!busy && self.editing_turn.is_some(), |el| {
                                el.child(
                                    Button::new("cancel-edit-btn")
                                        .outline()
                                        .small()
                                        .icon(Icon::new(IconName::X))
                                        .label("Cancel")
                                        .tooltip("Cancel entry edit & restore draft (Esc)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.cancel_edit_last_entry(window, cx);
                                        })),
                                )
                            })
                            .when(
                                !busy && self.editing_ws_file.is_none() && self.diffusion_enabled,
                                |el| {
                                    el.child(
                                        Button::new("direct-comfy-btn")
                                            .outline()
                                            .small()
                                            .icon(Icon::new(IconName::Paintbrush))
                                            .tooltip("Send exact prompt directly to ComfyUI — skips LLM (Alt+Enter)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.send_direct_comfy_from_prompt(window, cx);
                                            })),
                                    )
                                },
                            )
                            .when(
                                !busy && self.editing_ws_file.is_none() && self.online_enabled,
                                |el| {
                                    el.child(
                                        Button::new("direct-search-btn")
                                            .outline()
                                            .small()
                                            .icon(Icon::new(IconName::Search))
                                            .tooltip("Direct web search + AI summary (Ctrl+Shift+Enter)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.send_direct_search_from_prompt(window, cx);
                                            })),
                                    )
                                },
                            )
                            .child(
                                Button::new("send-btn")
                                    .primary()
                                    .small()
                                    .disabled(busy)
                                    .icon(Icon::new(if self.editing_ws_file.is_some() {
                                        IconName::Save
                                    } else if self.editing_turn.is_some() {
                                        IconName::Check
                                    } else if self.online_enabled {
                                        IconName::Globe
                                    } else {
                                        IconName::Send
                                    }))
                                    .label(if self.editing_ws_file.is_some() {
                                        "Commit"
                                    } else if self.editing_turn.is_some() {
                                        "Update"
                                    } else {
                                        "Send"
                                    })
                                    .tooltip(if self.editing_ws_file.is_some() {
                                        "Commit file changes to disk & return to chat (Ctrl+Enter)"
                                    } else if self.editing_turn.is_some() {
                                        "Update entry in place and re-run (Ctrl+Enter)"
                                    } else {
                                        "Send prompt (Ctrl+Enter)"
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.send_prompt(window, cx);
                                    })),
                            ),
                    ),
            );

        div()
            .id("jinrai-chat-column")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            // Intercept Input/Editor arrow/enter/escape actions BEFORE Editor/Input consumes them
            // so keyboard navigation works 100% identically in History (Ctrl+R), Predictive (Ctrl+Space), and Slash (/) popups!
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if this.active_picker.is_some()
                    || this.global_search_open
                    || (this.vim_enabled && this.vim.mode == VimMode::Command)
                {
                    return;
                }
                if this.lexicon_open {
                    this.navigate_active_popup(true, cx);
                    cx.stop_propagation();
                } else if this.history_popup_open && !this.history_matches.is_empty() {
                    this.history_selected_idx =
                        (this.history_selected_idx + 1) % this.history_matches.len();
                    cx.stop_propagation();
                    cx.notify();
                } else if this.predictive_popup_open && !this.predictive_items.is_empty() {
                    this.predictive_selected_idx =
                        (this.predictive_selected_idx + 1) % this.predictive_items.len();
                    cx.stop_propagation();
                    cx.notify();
                } else if !this.slash_matches.is_empty() {
                    this.slash_selected_idx =
                        (this.slash_selected_idx + 1) % this.slash_matches.len();
                    cx.stop_propagation();
                    cx.notify();
                } else if this.history_cursor.is_some() && this.can_arrow_navigate_history(cx) {
                    this.step_history(false, window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                if this.active_picker.is_some()
                    || this.global_search_open
                    || (this.vim_enabled && this.vim.mode == VimMode::Command)
                {
                    return;
                }
                if this.lexicon_open {
                    this.navigate_active_popup(false, cx);
                    cx.stop_propagation();
                } else if this.history_popup_open && !this.history_matches.is_empty() {
                    let len = this.history_matches.len();
                    this.history_selected_idx = (this.history_selected_idx + len - 1) % len;
                    cx.stop_propagation();
                    cx.notify();
                } else if this.predictive_popup_open && !this.predictive_items.is_empty() {
                    let len = this.predictive_items.len();
                    this.predictive_selected_idx = (this.predictive_selected_idx + len - 1) % len;
                    cx.stop_propagation();
                    cx.notify();
                } else if !this.slash_matches.is_empty() {
                    let len = this.slash_matches.len();
                    this.slash_selected_idx = (this.slash_selected_idx + len - 1) % len;
                    cx.stop_propagation();
                    cx.notify();
                } else if this.can_arrow_navigate_history(cx) {
                    this.step_history(true, window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, ev: &InputEnter, window, cx| {
                if this.active_picker.is_some() || this.global_search_open {
                    return;
                }
                if ev.secondary || ev.shift {
                    return;
                }
                if this.lexicon_open {
                    if this.lexicon_search_focused(window, cx) {
                        this.submit_lexicon_search(window, cx);
                    } else if !this.lexicon_suggestions.is_empty() {
                        this.accept_lexicon_suggestion(this.lexicon_selected_idx, window, cx);
                    } else if !this.lexicon_candidates.is_empty() && !this.lexicon_tab_full_def {
                        this.accept_lexicon_synonym(this.lexicon_selected_idx, window, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                if this.vim_enabled && this.vim.mode == VimMode::Command {
                    this.commit_vim_command(window, cx);
                    cx.stop_propagation();
                    return;
                }
                if this.vim_enabled && this.vim.mode != VimMode::Insert {
                    cx.stop_propagation();
                    return;
                }
                if this.history_popup_open && !this.history_matches.is_empty() {
                    this.accept_selected_history(window, cx);
                    cx.stop_propagation();
                } else if this.predictive_popup_open && !this.predictive_items.is_empty() {
                    this.accept_predictive_item(this.predictive_selected_idx, window, cx);
                    cx.stop_propagation();
                } else if !this.slash_matches.is_empty() {
                    this.accept_slash_item(this.slash_selected_idx, true, window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &InputBackspace, window, cx| {
                if this.active_picker.is_some() || this.global_search_open {
                    return;
                }
                if this.lexicon_open {
                    if this.lexicon_search_focused(window, cx) {
                        // Let Backspace delete characters normally inside the Lexicon search box
                        return;
                    }
                    if !this.lexicon_history.is_empty() {
                        this.lexicon_go_back(window, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                if this.vim_enabled && this.vim.mode == VimMode::Command {
                    if this.vim_cmd_input.read(cx).value().is_empty() {
                        this.vim.mode = VimMode::Normal;
                        this.vim.cmdline.clear();
                        this.vim.reset_pending();
                        this.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
                        this.sync_vim_cursor(cx);
                        cx.stop_propagation();
                        cx.notify();
                    }
                    return;
                }
                if this.vim_enabled && this.vim.mode != VimMode::Insert {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &InputDelete, window, cx| {
                if this.active_picker.is_some()
                    || this.global_search_open
                    || (this.lexicon_open && this.lexicon_search_focused(window, cx))
                {
                    return;
                }
                if this.vim_enabled
                    && !matches!(this.vim.mode, VimMode::Insert | VimMode::Command)
                {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveRight, window, cx| {
                if this.active_picker.is_some()
                    || this.global_search_open
                    || (this.lexicon_open && this.lexicon_search_focused(window, cx))
                    || (this.vim_enabled && this.vim.mode == VimMode::Command)
                {
                    return;
                }
                if !this.history_popup_open
                    && !this.predictive_popup_open
                    && this.slash_matches.is_empty()
                    && (!this.vim_enabled || this.vim.mode == VimMode::Insert)
                    && this.prompt_at_end_unselected(cx)
                    && let Some(ghost) = this.ghost_suggestion.clone()
                {
                    this.accept_completion_text(ghost.full_text, ghost.cursor_after, window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                if this.active_picker.is_some()
                    || this.global_search_open
                    || (this.vim_enabled && this.vim.mode == VimMode::Command)
                {
                    return;
                }
                if this.history_popup_open && !this.history_matches.is_empty() {
                    this.accept_selected_history(window, cx);
                    cx.stop_propagation();
                } else if this.predictive_popup_open && !this.predictive_items.is_empty() {
                    this.accept_predictive_item(this.predictive_selected_idx, window, cx);
                    cx.stop_propagation();
                } else if !this.slash_matches.is_empty() {
                    this.accept_slash_item(this.slash_selected_idx, false, window, cx);
                    cx.stop_propagation();
                } else if this.accept_active_suggestion(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(div().flex_1().min_h_0().w_full().child(results_panel))
            .child(
                div()
                    .id("prompt-resize-bar")
                    .w_full()
                    .h(px(8.))
                    .bg(secondary)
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
                                this.prompt_height = 184.0;
                                this.active_resize = None;
                                this.persist_session_layout();
                                cx.notify();
                                return;
                            }
                            this.active_resize =
                                Some((ResizeKind::Prompt, ev.position, this.prompt_height));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .w(px(36.))
                            .h(px(3.))
                            .rounded_full()
                            .bg(muted_fg.opacity(0.45)),
                    )
                    .test_support(),
            )
            .child(div().w_full().h(px(prompt_h)).child(prompt_panel))
            .when(self.lexicon_open, |el| {
                el.child(self.render_lexicon_popover(cx))
            })
            .when(self.history_popup_open, |el| {
                el.child(self.render_history_popup(cx))
            })
            .when(self.predictive_popup_open && !self.history_popup_open, |el| {
                el.child(self.render_predictive_popup(cx))
            })
            .when(
                !self.history_popup_open
                    && !self.predictive_popup_open
                    && !self.slash_matches.is_empty(),
                |el| el.child(self.render_slash_popup(cx)),
            )
    }

    /// Clean floating Workspace Modal (Alt+W / top-bar Workspace button) — never clutters Column 2!
    fn render_workspace_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let approval_btn = Button::new("ws-mode-approval")
            .xsmall()
            .icon(Icon::new(IconName::ShieldCheck))
            .label("Approval / Diff")
            .tooltip("Review inline diff before writing LLM edits (Alt+Y / Alt+N)")
            .on_click(cx.listener(|this, _, _, cx| {
                this.set_workspace_mode(WorkspaceMode::Approval, cx);
            }));
        let approval_btn = if self.workspace_mode == WorkspaceMode::Approval {
            approval_btn.primary()
        } else {
            approval_btn.outline()
        };

        let yolo_btn = Button::new("ws-mode-yolo")
            .xsmall()
            .icon(Icon::new(IconName::Flame))
            .label("YOLO")
            .tooltip("Write LLM edits directly to disk with rolling .jinrai-backups/")
            .on_click(cx.listener(|this, _, _, cx| {
                this.set_workspace_mode(WorkspaceMode::Yolo, cx);
            }));
        let yolo_btn = if self.workspace_mode == WorkspaceMode::Yolo {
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
        if self.workspace_dir.is_none() {
            file_rows = file_rows.child(
                div()
                    .px_2()
                    .py_2()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Click Browse… to pick a local folder (Markdown, text, JSON, YAML, TOML, CSV) for this session."),
            );
        } else if self.workspace_files.is_empty() {
            file_rows = file_rows.child(
                div()
                    .px_2()
                    .py_2()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Empty workspace — create a file below or via /new <file.md>."),
            );
        } else {
            let active_rel = self.workspace_active_doc.as_deref().unwrap_or("");
            for (idx, entry) in self.workspace_files.iter().take(24).enumerate() {
                let rel_open = entry.rel.clone();
                let rel_tag = entry.rel.clone();
                let rel_edit = entry.rel.clone();
                let is_active = entry.rel == active_rel;
                let open_btn = Button::new(SharedString::from(format!("ws-file-open-{idx}")))
                    .xsmall()
                    .w_full()
                    .label(format!("{} (~{} tok)", entry.rel, entry.est_tokens))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.ws_panel_open = false;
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
                                    this.ws_panel_open = false;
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
                                    this.ws_panel_open = false;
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
                    this.ws_panel_open = false;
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
                                        this.ws_panel_open = false;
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
                                    Input::new(&self.ws_dir_input)
                                        .id("ws-dir-input")
                                        .aria_label("Workspace folder path")
                                        .small(),
                                ),
                            )
                            .child({
                                let btn = Button::new("ws-browse-btn")
                                    .small()
                                    .icon(Icon::new(IconName::FolderOpen))
                                    .label("Browse…")
                                    .tooltip("Pick a folder in native OS dialog (includes New Folder)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.browse_workspace_folder(window, cx);
                                    }));
                                if self.workspace_dir.is_none() {
                                    btn.primary()
                                } else {
                                    btn.outline()
                                }
                            })
                            .when(self.workspace_dir.is_some(), |el| {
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
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child(format!("{} files", self.workspace_files.len())),
                            ),
                    )
                    .when(self.workspace_dir.is_some(), |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.ws_new_name_input)
                                            .id("ws-new-name-input")
                                            .aria_label("New empty file name")
                                            .xsmall(),
                                    ),
                                )
                                .child(
                                    Button::new("ws-new-file-btn")
                                        .outline()
                                        .xsmall()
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

    /// Clean floating ComfyUI Settings Modal (Alt+G / top-bar ComfyUI button).
    /// Matches ollama-gui 1:1 with clean dropdowns instead of button walls.
    fn render_comfy_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
        let wf_summary = self
            .active_comfy_workflow_summary()
            .map(|w| format!("Defaults ({AUTO_SYMBOL}): {}", w.info.summary_line()))
            .unwrap_or_else(|| {
                "No API workflow JSON found in ~/.config/jinrai/comfy-workflows/".to_string()
            });
        let wf_dir_label = self
            .comfy_workflows_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "~/.config/jinrai/comfy-workflows".to_string());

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
                    .w(px(580.))
                    .max_w(px(640.))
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
                                        Icon::new(IconName::Paintbrush)
                                            .small()
                                            .text_color(theme.primary),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child(format!(
                                                "ComfyUI Settings — {}",
                                                self.active_session_name()
                                            )),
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
                            .text_sm()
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
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Server URL"),
                            )
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.comfy_url_input)
                                        .id("comfy-url-input")
                                        .aria_label("ComfyUI Server URL")
                                        .small(),
                                ),
                            )
                            .child(
                                Button::new("comfy-test-btn")
                                    .outline()
                                    .small()
                                    .icon(Icon::new(IconName::RefreshCw))
                                    .label("Test")
                                    .tooltip("Save URL, ping /system_stats & inspect GPU VRAM")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.test_comfy_connection(window, cx);
                                    })),
                            ),
                    )
                    .when(!self.comfy_conn_status.is_empty(), |el| {
                        el.child(
                            div()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(theme.secondary)
                                .text_sm()
                                .text_color(theme.foreground)
                                .child(self.comfy_conn_status.clone()),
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
                                    .text_sm()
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
                            .text_sm()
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
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Megapixels"),
                            )
                            .child(
                                div().w(px(140.)).child(
                                    Select::new(&self.comfy_mp_select)
                                        .small()
                                        .w_full()
                                        .placeholder(AUTO_SYMBOL),
                                ),
                            )
                            .child(
                                div()
                                    .ml_3()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Max MP cap"),
                            )
                            .child(
                                div().w(px(86.)).child(
                                    Input::new(&self.comfy_max_mp_input)
                                        .id("comfy-max-mp-input")
                                        .aria_label("Max MP cap")
                                        .small(),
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
                                    .text_sm()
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
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Batch"),
                            )
                            .child(
                                div().w(px(140.)).child(
                                    Select::new(&self.comfy_batch_select)
                                        .small()
                                        .w_full(),
                                ),
                            )
                            .child(
                                div()
                                    .ml_3()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Thumb px"),
                            )
                            .child(
                                div().flex_1().min_w_0().child(
                                    Select::new(&self.comfy_thumb_select)
                                        .small()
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
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Steps"),
                            )
                            .child(
                                div().w(px(140.)).child(
                                    Select::new(&self.comfy_steps_select)
                                        .small()
                                        .w_full()
                                        .placeholder(AUTO_SYMBOL),
                                ),
                            )
                            .child(
                                div()
                                    .ml_3()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("CFG"),
                            )
                            .child(
                                div().flex_1().min_w_0().child(
                                    Select::new(&self.comfy_cfg_select)
                                        .small()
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
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Sampler"),
                            )
                            .child(div().flex_1().min_w_0().child(comfy_sampler_trigger))
                            .child(
                                div()
                                    .text_sm()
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
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Output Dir"),
                            )
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.comfy_out_input)
                                        .id("comfy-out-input")
                                        .aria_label("ComfyUI Output Folder")
                                        .small(),
                                ),
                            )
                            .child(
                                Button::new("comfy-out-browse")
                                    .outline()
                                    .small()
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
                                    .small()
                                    .icon(Icon::new(IconName::Check))
                                    .label("Save")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_comfy_settings(true, cx);
                                    })),
                            ),
                    )
                    .test_support(),
            )
    }

    /// Clean floating Skills Manager Modal (Alt+K): auto-enabled bundled skills + checkable user skills.
    fn render_skills_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let auto_skills = auto_feature_skills(
            self.online_enabled,
            self.diffusion_enabled,
            self.workspace_dir.is_some(),
        );

        let mut auto_list = div().flex().flex_col().gap_1();
        if auto_skills.is_empty() {
            auto_list = auto_list.child(
                div()
                    .text_sm()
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
                                .text_sm()
                                .font_medium()
                                .text_color(theme.foreground)
                                .child(format!("{} (~{} tok)", s.name, s.est_tokens)),
                        )
                        .child(
                            div()
                                .text_xs()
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
        if self.discovered_skills.is_empty() {
            user_list = user_list.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Drop SKILL.md files into ~/.config/jinrai/skills/ or ~/.agents/skills/ to attach per session."),
            );
        } else {
            for (idx, skill) in self.discovered_skills.iter().take(24).enumerate() {
                let path_str = skill.path.to_string_lossy().to_string();
                let is_on = self.manual_skills.iter().any(|p| p == &path_str);
                let path_for_click = path_str.clone();
                let btn = Button::new(SharedString::from(format!("skill-toggle-{idx}")))
                    .xsmall()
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
                    this.skills_modal_open = false;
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
                                        this.skills_modal_open = false;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(theme.muted_foreground)
                            .child("Auto-Enabled Bundled Skills"),
                    )
                    .child(auto_list)
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(theme.muted_foreground)
                            .child("User Skills (~/.config/jinrai/skills & ~/.agents/skills)"),
                    )
                    .child(user_list)
                    .test_support(),
            )
    }

    /// Clean floating Typography & Font Settings Modal (`/font` or top-bar `Aa` button).
    fn render_font_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
        let base_px = self.config.ui.font_size;
        let mono_px = (base_px * 0.94).round().clamp(10.0, 24.0);
        let doc_scale = self.config.ui.doc_font_scale.clamp(0.85, 1.5);
        let doc_px = (base_px * doc_scale).round().clamp(10.0, 32.0);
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
                    this.font_modal_open = false;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("jinrai-font-panel")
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
                                        this.font_modal_open = false;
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
                                div()
                                    .w(px(130.))
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Base Size"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Button::new("font-size-dec")
                                            .outline()
                                            .small()
                                            .label("−")
                                            .tooltip("Decrease base font size (Ctrl+-)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.adjust_font_size(Some(-1.0), window, cx);
                                            })),
                                    )
                                    .child(
                                        div()
                                            .w(px(64.))
                                            .text_center()
                                            .text_sm()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child(format!("{base_px:.0} px")),
                                    )
                                    .child(
                                        Button::new("font-size-inc")
                                            .outline()
                                            .small()
                                            .label("+")
                                            .tooltip("Increase base font size (Ctrl+=)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.adjust_font_size(Some(1.0), window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("font-size-reset")
                                            .ghost()
                                            .small()
                                            .label("Reset")
                                            .tooltip("Reset base size to 14px (Ctrl+0)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.adjust_font_size(None, window, cx);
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
                                    .w(px(130.))
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Document Scale"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Button::new("doc-scale-dec")
                                            .outline()
                                            .small()
                                            .label("−")
                                            .tooltip("Decrease Document Column reading scale")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.adjust_doc_font_scale(Some(-0.05), cx);
                                            })),
                                    )
                                    .child(
                                        div()
                                            .w(px(64.))
                                            .text_center()
                                            .text_sm()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child(format!("{:.0}%", doc_scale * 100.0)),
                                    )
                                    .child(
                                        Button::new("doc-scale-inc")
                                            .outline()
                                            .small()
                                            .label("+")
                                            .tooltip("Increase Document Column reading scale")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.adjust_doc_font_scale(Some(0.05), cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("doc-scale-reset")
                                            .ghost()
                                            .small()
                                            .label("100%")
                                            .tooltip("Reset Document Column scale to 100%")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.adjust_doc_font_scale(None, cx);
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
                                    .w(px(130.))
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("UI Font"),
                            )
                            .child(div().flex_1().min_w_0().child(ui_font_trigger)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(130.))
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Prompt / Mono"),
                            )
                            .child(div().flex_1().min_w_0().child(mono_font_trigger)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(130.))
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Document / Prose"),
                            )
                            .child(div().flex_1().min_w_0().child(doc_font_trigger)),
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
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(theme.primary)
                                    .child(format!(
                                        "Live Preview — UI {base_px:.0}px • Prompt {mono_px:.0}px • Document {doc_px:.0}px"
                                    )),
                            )
                            .child(
                                div()
                                    .font_family(doc_preview_font)
                                    .text_size(px(doc_px))
                                    .text_color(theme.foreground)
                                    .child("The harbor lantern swung steady against the gale as Mara opened her brass astrolabe."),
                            )
                            .child(
                                div()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_size(px(mono_px))
                                    .text_color(theme.foreground.opacity(0.84))
                                    .child("/radar • Ctrl+Enter send • :%s/lantern/beacon/g"),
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
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Saved automatically to ~/.config/jinrai/config.toml"),
                            )
                            .child(
                                Button::new("font-modal-done")
                                    .primary()
                                    .small()
                                    .icon(Icon::new(IconName::Check))
                                    .label("Done")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.font_modal_open = false;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .test_support(),
            )
    }

    /// Clean zero-scroll 2-column Cheatsheet Modal for Keyboard Shortcuts (Ctrl+/)
    /// and Prompt Vim Reference (? / :help) — 1:1 with ollama-gui!
    fn render_help_modal(&self, kind: HelpModalKind, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let panel = theme.secondary;
        let border = theme.border;
        let fg = theme.foreground;
        let accent = theme.primary;

        let mono_font = theme.mono_font_family.clone();
        let help_row_px = (self.config.ui.font_size * 0.96).round().clamp(12.0, 22.0);
        let help_row_lh = (help_row_px + 3.5).round();
        let badge_w = (help_row_px * 13.2).round().max(178.0);

        let render_card = |title: &'static str, rows: &[(&'static str, &'static str)]| {
            let mut body = div().flex().flex_col().gap(px(1.5));
            for (row_idx, &(combo, desc)) in rows.iter().enumerate() {
                let tip = SharedString::from(format!("{combo} — {desc}"));
                body = body.child(
                    div()
                        .id(SharedString::from(format!("help-row-{title}-{row_idx}")))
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
                                .border_color(border)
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
                        .child(title),
                )
                .child(body)
        };

        let (title, subtitle, icon, col1, col2, col3, switch_label, switch_target) = match kind {
            HelpModalKind::Shortcuts => {
                let c1 = div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(render_card(
                        "Prompt, Send & History  (Ctrl)",
                        &[
                            ("Ctrl + Enter", "Send prompt / Commit doc / Update entry"),
                            ("Ctrl + Shift + Enter", "Direct web search + summary (Online)"),
                            ("Alt + Enter", "Direct ComfyUI render (skips LLM)"),
                            ("Alt + Shift + Enter", "Render latest snippet in ComfyUI"),
                            ("Ctrl + .", "Stop generation or interrupt ComfyUI"),
                            ("Esc", "Close popup / Vim Normal / stop stream"),
                            ("Ctrl + [", "Alias for Esc (Vim Normal / close)"),
                            ("Ctrl + L", "Clear prompt (twice restores; :q! edit)"),
                            ("Ctrl + W", "Delete previous word (Insert mode)"),
                            ("Ctrl + U", "Delete to start of line (Insert mode)"),
                            ("Ctrl + R", "History search (Insert) / Redo (Vim Normal)"),
                            ("Ctrl + ↑", "Recall previous prompt in history"),
                            ("Ctrl + ↓", "Recall next prompt in history"),
                            ("Ctrl + Space", "Open floating predictive menu"),
                            ("Ctrl + J", "Next item in active popup / picker / search"),
                            ("Ctrl + K", "Prev item in active popup / picker / search"),
                            ("Tab", "Accept ghost, slash, or predictive item"),
                            ("→", "Accept Fish ghost at end of line"),
                            ("Ctrl + Shift + V", "Paste into Prompt or input"),
                        ],
                    ))
                    .child(render_card(
                        "Focus, Zoom & App  (Ctrl)",
                        &[
                            ("Ctrl + Shift + Z", "Toggle Focus / Zen Mode (or F11)"),
                            ("Ctrl + I", "Open floating AI Command Drawer"),
                            ("Ctrl + S", "Save active Workspace file in place"),
                            ("Ctrl + =", "Zoom font in"),
                            ("Ctrl + -", "Zoom font out"),
                            ("Ctrl + 0", "Reset font zoom"),
                            ("Ctrl + Q", "Quit Jinr.ai"),
                        ],
                    ));

                let c2 = div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(render_card(
                        "Toggles & Latest Result  (Ctrl + Shift)",
                        &[
                            ("Ctrl + Shift + M", "Toggle Markdown / Raw view"),
                            ("Ctrl + Shift + H", "Toggle Brief mode (collapse thinking)"),
                            ("Ctrl + Shift + I", "Toggle inline Images"),
                            ("Ctrl + Shift + T", "Toggle Thinking mode"),
                            ("Ctrl + Shift + G", "Toggle Diffusion / ComfyUI"),
                            ("Ctrl + Shift + W", "Toggle Online web & photos"),
                            ("Ctrl + Shift + L", "Toggle Dark / Light theme"),
                            ("Ctrl + Shift + E", "Edit last user entry in place"),
                            ("Ctrl + Shift + C", "Copy selection (or latest snippet / reply)"),
                            ("Ctrl + Shift + Y", "Yank latest snippet or reply"),
                            ("Ctrl + Shift + ↑", "Pull latest snippet or reply into Prompt"),
                            ("Ctrl + Shift + ↓", "Jump Results to bottom & resume autoscroll"),
                            ("Ctrl + Shift + K", "Compact older context (/compact)"),
                        ],
                    ))
                    .child(render_card(
                        "Sessions & Search",
                        &[
                            ("Ctrl + B", "Toggle Sessions sidebar"),
                            ("Alt + S", "Open Session picker dropdown"),
                            ("Ctrl + F", "Find in Results (.* regex, Aa case)"),
                            ("Ctrl + Shift + F", "Search across all sessions (FTS5)"),
                            ("Ctrl + Shift + N", "New session"),
                            ("Ctrl + Shift + D", "Duplicate active session"),
                            ("Ctrl + Shift + BkSp", "Delete active session"),
                            ("F2", "Rename active session inline"),
                            ("Ctrl + Shift + [", "Switch to previous session (or Ctrl+PgUp)"),
                            ("Ctrl + Shift + ]", "Switch to next session (or Ctrl+PgDn)"),
                            ("Alt + ↑", "Move session up in sidebar"),
                            ("Alt + ↓", "Move session down in sidebar"),
                        ],
                    ));

                let c3 = div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(render_card(
                        "Model Bar, Server & Modals  (Alt)",
                        &[
                            ("Alt + A", "Focus API URL input"),
                            ("Alt + M", "Focus Model dropdown"),
                            ("Alt + P", "Preload active model into VRAM"),
                            ("F5", "Refresh models & GPU VRAM"),
                            ("Alt + C", "Cycle Context size (Ctx)"),
                            ("Alt + Shift + C", "Reset Context size to Auto"),
                            ("Alt + T", "Cycle Temperature (Temp)"),
                            ("Alt + Shift + T", "Reset Temperature to Auto"),
                            ("Alt + R", "Cycle Repeat penalty (Rep)"),
                            ("Alt + Shift + R", "Reset Repeat penalty to Auto"),
                            ("Alt + K", "Open Skills Manager modal"),
                            ("Alt + G", "Open ComfyUI Settings modal"),
                            ("Alt + L", "Dictionary & Thesaurus (Vim Normal: K)"),
                        ],
                    ))
                    .child(render_card(
                        "Workspace, Docs & Help",
                        &[
                            ("Alt + D", "Toggle Document column"),
                            ("Alt + W", "Open Workspace Manager modal"),
                            ("Ctrl + P", "Open Workspace file switcher"),
                            ("Alt + E", "Edit active Workspace file in Prompt"),
                            ("Alt + [", "Previous Workspace document"),
                            ("Alt + ]", "Next Workspace document"),
                            ("Alt + Y", "Approve inline Workspace diff"),
                            ("Alt + Shift + Y", "Approve all queued inline Workspace diffs"),
                            ("Alt + N", "Reject inline Workspace diff"),
                            ("/", "Open live slash-command menu"),
                            ("Ctrl + /", "Toggle this shortcuts cheatsheet"),
                        ],
                    ));

                (
                    "Keyboard Shortcuts",
                    "Unified keyboard layout — Ctrl, Ctrl+Shift, Alt & Vim",
                    None,
                    c1,
                    c2,
                    c3,
                    "Vim Help (?)",
                    HelpModalKind::Vim,
                )
            }
            HelpModalKind::Vim => {
                let c1 = div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(render_card(
                        "Modes & Entry",
                        &[
                            ("Esc", "Normal mode (block cursor)"),
                            ("Ctrl + [", "Alias for Esc (Normal mode)"),
                            ("Ctrl + W", "Delete previous word (Insert mode)"),
                            ("Ctrl + U", "Delete to start of line (Insert mode)"),
                            ("i", "Insert before cursor (bar cursor)"),
                            ("a", "Append after cursor"),
                            ("I", "Insert at first non-blank of line"),
                            ("A", "Append at end of line"),
                            ("o", "Open new line below & Insert"),
                            ("O", "Open new line above & Insert"),
                            ("s", "Substitute char & Insert"),
                            ("S", "Change whole line & Insert"),
                            ("v", "Character-wise Visual selection"),
                            ("V", "Line-wise Visual selection"),
                            (":", "Open Vim Ex command bar"),
                            ("K", "Dictionary & Thesaurus for cursor word"),
                            ("?", "Open this Prompt Vim cheatsheet"),
                            ("Ctrl + Enter", "Send prompt / Commit doc (any mode)"),
                        ],
                    ));

                let c2 = div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(render_card(
                        "Motions (support [N] count)",
                        &[
                            ("h", "Move left"),
                            ("j", "Move down (supports 5j)"),
                            ("k", "Move up"),
                            ("l", "Move right"),
                            ("w", "Next word start"),
                            ("b", "Previous word start"),
                            ("e", "End of word"),
                            ("W", "Next WORD (whitespace-delimited)"),
                            ("B", "Previous WORD"),
                            ("E", "End of WORD"),
                            ("0", "Start of line"),
                            ("^", "First non-blank of line"),
                            ("$", "End of line"),
                            ("gg", "Top of prompt (5gg → line 5)"),
                            ("G", "Bottom of prompt (5G → line 5)"),
                            ("{", "Previous paragraph"),
                            ("}", "Next paragraph"),
                            ("%", "Jump to matching bracket"),
                            ("f{c}", "Find char forward on line"),
                            ("t{c}", "Till char forward on line"),
                        ],
                    ));

                let c3 = div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(render_card(
                        "Edits, Clipboard & Text Objects",
                        &[
                            ("x", "Delete char under cursor"),
                            ("r{c}", "Replace single char"),
                            ("dd", "Delete line (2dd → 2 lines)"),
                            ("D", "Delete to end of line"),
                            ("cc", "Change line & Insert"),
                            ("C", "Change to end of line"),
                            ("yy", "Yank line to system clipboard"),
                            ("p", "Paste clipboard after cursor"),
                            ("P", "Paste clipboard before cursor"),
                            ("u", "Undo"),
                            ("Ctrl + R", "Redo in Normal (History in Insert)"),
                            ("U", "Redo (alternative)"),
                            ("iw", "Inner word text object (ciw)"),
                            ("aw", "Around word text object (daw)"),
                            ("i\"", "Inner quotes (also i', i(, i[, i{)"),
                        ],
                    ))
                    .child(render_card(
                        "Ex Commands (:)",
                        &[
                            (":w", "Save Workspace file (stay in editor)"),
                            (":wq", "Send prompt (or Commit doc)"),
                            (":x", "Send prompt (or Commit doc)"),
                            (":q!", "Clear prompt (or discard doc edits)"),
                            (":%s/a/b/g", "Regex substitute entire prompt"),
                            (":set spell", "Enable Hunspell spellcheck"),
                            (":set novim", "Exit Prompt Vim mode"),
                            (":help", "Open this Prompt Vim cheatsheet"),
                        ],
                    ));

                (
                    "Prompt Vim Reference",
                    "Block cursor = Normal • Bar cursor = Insert • Ctrl+Enter always submits",
                    Some(IconName::Terminal),
                    c1,
                    c2,
                    c3,
                    "All Shortcuts (Ctrl+/)",
                    HelpModalKind::Shortcuts,
                )
            }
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
                cx.listener(|this, _, _, cx| {
                    this.help_modal = None;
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
                            .pb_1()
                            .border_b_1()
                            .border_color(border)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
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
                                            .child(
                                                div()
                                                    .text_lg()
                                                    .font_semibold()
                                                    .text_color(fg)
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .text_base()
                                                    .text_color(fg.opacity(0.82))
                                                    .child(subtitle),
                                            ),
                                    ),
                            )
                            .child(
                                Button::new("help-modal-close")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Close (Esc)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.help_modal = None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap_2()
                            .child(col1)
                            .child(col2)
                            .child(col3),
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
                                    .gap_2()
                                    .child(
                                        Button::new("help-footer-close")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::X))
                                            .label("Close")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.help_modal = None;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("help-footer-switch")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Terminal))
                                            .label(switch_label)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.help_modal = Some(switch_target);
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .text_color(fg.opacity(0.82))
                                    .child("Double-click any pane divider to reset its default size • Ctrl+= / - / 0 adjusts font size • /font opens Typography"),
                            ),
                    )
                    .test_support(),
            )
    }

    fn render_delete_turn_modal(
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
                    this.pending_delete_turn = None;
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
                            .text_sm()
                            .text_color(theme.foreground.opacity(0.84))
                            .child(format!("\"{preview}\"")),
                    )
                    .child(
                        div()
                            .text_sm()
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
                                    .small()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.pending_delete_turn = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("del-turn-confirm")
                                    .danger()
                                    .small()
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

    fn render_delete_session_modal(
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
                    this.pending_delete_session = None;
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
                            .text_sm()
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
                                    .small()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.pending_delete_session = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("del-session-confirm")
                                    .danger()
                                    .small()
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
    /// Header: Document dropdown (Alt+F, cycle Alt+[/]) + ONLY [Edit], [External], [Close]
    /// High-performance windowed GPUI table viewer for `.csv`, `.tsv`, `.xlsx`, `.xls`, and `.ods`.
    fn render_table_viewer(&self, doc_px: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let secondary = theme.secondary;
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let warning = theme.warning;
        let mono_font = theme.mono_font_family.clone();

        let Some(wb) = self.active_table.as_ref() else {
            return div()
                .id("jinrai-table-viewer")
                .test_support()
                .size_full()
                .p_4()
                .text_sm()
                .text_color(muted_fg)
                .child("Loading table…")
                .into_any_element();
        };
        let Some(sheet) = wb.active_sheet(self.active_table_sheet) else {
            return div()
                .id("jinrai-table-viewer")
                .test_support()
                .size_full()
                .p_4()
                .text_sm()
                .text_color(muted_fg)
                .child("Empty workbook.")
                .into_any_element();
        };

        let total_rows = sheet.rows.len();
        let total_pages = total_rows.div_ceil(TABLE_PAGE_SIZE).max(1);
        let page = self.active_table_page.min(total_pages - 1);
        let start_row = page * TABLE_PAGE_SIZE;
        let end_row = (start_row + TABLE_PAGE_SIZE).min(total_rows);
        let visible_rows = &sheet.rows[start_row..end_row];

        let selected_col_idx = self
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

        // 1. Sheet Tabs + View/Export Strip
        let mut top_strip = div()
            .w_full()
            .px_2()
            .py_1()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .bg(secondary.opacity(0.65))
            .border_b_1()
            .border_color(border);

        let mut tabs_row = div()
            .flex()
            .items_center()
            .gap_1()
            .min_w_0()
            .overflow_x_hidden();
        for (i, s) in wb.sheets.iter().enumerate() {
            let active = i == self.active_table_sheet;
            let btn = Button::new(SharedString::from(format!("table-sheet-tab-{i}")))
                .xsmall()
                .label(format!("{} ({})", s.name, s.rows.len()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_table_sheet = i;
                    this.active_table_page = 0;
                    this.active_table_selected_col = None;
                    this.table_scroll.scroll_to_item(0);
                    cx.notify();
                }));
            tabs_row = tabs_row.child(if active { btn.primary() } else { btn.outline() });
        }

        let export_target_rel = {
            let stem = std::path::Path::new(&wb.rel_path)
                .with_extension("")
                .to_string_lossy()
                .to_string();
            if wb.kind.is_delimited() {
                format!("{stem}.xlsx")
            } else {
                format!("{stem}.csv")
            }
        };
        let export_target_exists = self.workspace_dir.as_ref().is_some_and(|root| {
            root.join(&export_target_rel).exists()
                || self
                    .workspace_files
                    .iter()
                    .any(|f| f.rel.eq_ignore_ascii_case(&export_target_rel))
        });

        let mut actions_row = div()
            .flex()
            .items_center()
            .gap_1()
            .flex_shrink_0();
        if !export_target_exists {
            if wb.kind.is_delimited() {
                actions_row = actions_row.child(
                    Button::new("table-export-xlsx-btn")
                        .xsmall()
                        .outline()
                        .label("→ .xlsx")
                        .tooltip(format!("Export active table to {export_target_rel}"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.export_active_table_quick(true, cx);
                        })),
                );
            } else {
                actions_row = actions_row.child(
                    Button::new("table-export-csv-btn")
                        .xsmall()
                        .outline()
                        .label("→ .csv")
                        .tooltip(format!("Export active sheet to {export_target_rel}"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.export_active_table_quick(false, cx);
                        })),
                );
            }
        }

        top_strip = top_strip.child(tabs_row).child(actions_row);

        // 2. Delimited Configuration Toolbar (CSV / TSV): Delimiter Dropdown + Symbol Toggles with Hover Tooltips
        let delim_bar = wb.delimited.map(|cfg| {
            let header_tip = if cfg.has_header {
                "First row is header: ON — click to treat row 1 as data (auto keys: col_1, col_2, …)"
            } else {
                "First row is header: OFF (auto keys: col_1, col_2, …) — click to use row 1 as headers"
            };
            let quotes_tip = if cfg.double_quoted {
                "Double-quoted strings (\"): ON — parses \"...\" as quoted fields"
            } else {
                "Double-quoted strings (\"): OFF — treats \" literally"
            };
            let write_quote_tip = match cfg.quote_on_write {
                QuoteWritePolicy::Minimal => {
                    "Quote on write: Minimal — quotes fields only when needed (All / Minimal / Never)"
                }
                QuoteWritePolicy::Always => {
                    "Quote on write: All — double-quotes every field on write (All / Minimal / Never)"
                }
                QuoteWritePolicy::Never => {
                    "Quote on write: Never — writes fields unquoted (All / Minimal / Never)"
                }
            };

            let header_toggle = div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(
                    Switch::new("table-toggle-header-btn")
                        .xsmall()
                        .checked(cfg.has_header)
                        .tooltip(header_tip)
                        .accessibility_label("Header")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.update_active_table_delim_config(
                                |c| c.has_header = !c.has_header,
                                Some(window),
                                cx,
                            );
                        })),
                )
                .child(
                    div()
                        .id("table-header-icon-tip")
                        .flex()
                        .items_center()
                        .gap_1()
                        .tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(header_tip)
                                .build(window, cx)
                        })
                        .child(
                            Icon::new(IconName::PanelTop)
                                .xsmall()
                                .text_color(if cfg.has_header { primary } else { muted_fg }),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(if cfg.has_header { fg } else { muted_fg })
                                .child("Header"),
                        ),
                );

            let quotes_toggle = div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(
                    Switch::new("table-toggle-quotes-btn")
                        .xsmall()
                        .checked(cfg.double_quoted)
                        .tooltip(quotes_tip)
                        .accessibility_label("Quotes")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.update_active_table_delim_config(
                                |c| c.double_quoted = !c.double_quoted,
                                Some(window),
                                cx,
                            );
                        })),
                )
                .child(
                    div()
                        .id("table-quotes-icon-tip")
                        .flex()
                        .items_center()
                        .gap_1()
                        .tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(quotes_tip)
                                .build(window, cx)
                        })
                        .child(
                            Icon::new(IconName::Quote)
                                .xsmall()
                                .text_color(if cfg.double_quoted { primary } else { muted_fg }),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(if cfg.double_quoted { fg } else { muted_fg })
                                .child("Quotes"),
                        ),
                );

            let write_quote_dropdown = div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .id("table-write-quote-icon-tip")
                        .tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(write_quote_tip)
                                .build(window, cx)
                        })
                        .child(
                            Icon::new(IconName::TextQuote)
                                .xsmall()
                                .text_color(if cfg.quote_on_write == QuoteWritePolicy::Never {
                                    muted_fg
                                } else {
                                    primary
                                }),
                        ),
                )
                .child(
                    div()
                        .w(px(94.))
                        .flex_shrink_0()
                        .child(self.render_picker_trigger(
                            PickerKind::TableWriteQuotes,
                            "table-write-quote-select",
                            "Minimal",
                            false,
                            cx,
                        )),
                );

            div()
                .id("jinrai-table-delim-bar")
                .test_support()
                .w_full()
                .px_2()
                .py_1()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .bg(bg)
                .border_b_1()
                .border_color(border)
                .child(
                    div()
                        .w(px(126.))
                        .flex_shrink_0()
                        .child(self.render_picker_trigger(
                            PickerKind::TableDelimiter,
                            "table-delim-select",
                            "Delimiter…",
                            false,
                            cx,
                        )),
                )
                .child(header_toggle)
                .child(quotes_toggle)
                .child(write_quote_dropdown)
        });

        // Compute smart per-column pixel widths from header + first 40 visible rows
        let cell_px = (doc_px - 1.5).clamp(11.5, 16.0);
        let col_widths: Vec<f32> = sheet
            .columns
            .iter()
            .map(|col| {
                let mut max_ch = col.header.chars().count().max(col.key.chars().count() + 4);
                for row in visible_rows.iter().take(40) {
                    if let Some(cell) = row.get(col.index) {
                        max_ch = max_ch.max(cell.display().chars().count());
                    }
                }
                ((max_ch.min(34) as f32) * (cell_px * 0.62) + 22.0).clamp(84.0, 260.0)
            })
            .collect();

        // 3. Sticky Column Header Row
        let mut header_row = div()
            .flex()
            .flex_row()
            .items_stretch()
            .bg(secondary)
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .w(px(48.))
                    .flex_shrink_0()
                    .px_1p5()
                    .py_1()
                    .border_r_1()
                    .border_color(border)
                    .flex()
                    .items_center()
                    .justify_end()
                    .text_xs()
                    .font_family(mono_font.clone())
                    .text_color(muted_fg)
                    .child("#"),
            );

        for col in &sheet.columns {
            let ci = col.index;
            let w = col_widths[ci];
            let is_sel = selected_col_idx == Some(ci);
            let type_glyph = match col.col_type {
                ColumnType::Currency => "$",
                ColumnType::Percent => "%",
                ColumnType::Number => "#",
                ColumnType::Bool => "✓",
                ColumnType::Date => "D",
                ColumnType::Text => "Aa",
                ColumnType::Empty => "·",
            };
            let sub_key = format!("{} • {} • {type_glyph}", col.excel_col, col.key);
            header_row = header_row.child(
                div()
                    .id(SharedString::from(format!("table-col-hdr-{ci}")))
                    .test_support()
                    .w(px(w))
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .border_r_1()
                    .border_color(border)
                    .bg(if is_sel {
                        primary.opacity(0.18)
                    } else {
                        secondary
                    })
                    .hover(|s| s.bg(primary.opacity(0.12)))
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.active_table_selected_col = Some(ci);
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .text_size(px(cell_px))
                            .font_semibold()
                            .text_color(if is_sel { primary } else { fg })
                            .truncate()
                            .child(col.header.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_family(mono_font.clone())
                            .text_color(muted_fg)
                            .truncate()
                            .child(sub_key),
                    ),
            );
        }

        // 4. Windowed Data Rows (max TABLE_PAGE_SIZE = 200 rows per frame -> constant 60-120 fps!)
        let mut rows_col = div()
            .id("jinrai-table-rows")
            .test_support()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.table_scroll);

        if visible_rows.is_empty() {
            rows_col = rows_col.child(
                div()
                    .px_3()
                    .py_4()
                    .text_sm()
                    .text_color(muted_fg)
                    .child("No data rows in this sheet yet. Ask Ollama to populate it with `/write`."),
            );
        } else {
            for (offset, row) in visible_rows.iter().enumerate() {
                let r_num = start_row + offset + 1;
                let row_bg = if offset % 2 == 1 {
                    secondary.opacity(0.32)
                } else {
                    bg
                };
                let mut row_el = div()
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .bg(row_bg)
                    .border_b_1()
                    .border_color(border.opacity(0.45))
                    .child(
                        div()
                            .w(px(48.))
                            .flex_shrink_0()
                            .px_1p5()
                            .py_1()
                            .border_r_1()
                            .border_color(border.opacity(0.65))
                            .flex()
                            .items_center()
                            .justify_end()
                            .text_xs()
                            .font_family(mono_font.clone())
                            .text_color(muted_fg)
                            .child(r_num.to_string()),
                    );

                for col in &sheet.columns {
                    let ci = col.index;
                    let w = col_widths[ci];
                    let is_sel = selected_col_idx == Some(ci);
                    let cell = row.get(ci).unwrap_or(&CellValue::Empty);
                    let is_num = col.col_type.is_numeric() || cell.is_numeric_like();
                    let is_formula = matches!(cell, CellValue::Formula { .. });
                    let disp = cell.display();

                    let mut cell_div = div()
                        .w(px(w))
                        .flex_shrink_0()
                        .px_2()
                        .py_1()
                        .border_r_1()
                        .border_color(border.opacity(0.45))
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(cell_px))
                        .text_color(if is_formula { warning } else { fg });
                    if is_sel {
                        cell_div = cell_div.bg(primary.opacity(0.08));
                    }
                    if is_num {
                        cell_div = cell_div
                            .justify_end()
                            .font_family(mono_font.clone());
                    }
                    cell_div = cell_div.child(div().min_w_0().truncate().child(disp));
                    row_el = row_el.child(cell_div);
                }
                rows_col = rows_col.child(row_el);
            }
        }

        // 5. Instant Column Summary Bar + Pagination Controls
        let summary_text = selected_col_idx
            .and_then(|ci| sheet.columns.get(ci))
            .map(|c| c.format_summary())
            .unwrap_or_else(|| "Click any column header to inspect summary stats".to_string());

        let summary_bar = div()
            .id("jinrai-table-summary-bar")
            .test_support()
            .w_full()
            .px_2p5()
            .py_1p5()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .bg(secondary.opacity(0.75))
            .border_t_1()
            .border_color(border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .font_family(mono_font.clone())
                    .text_color(fg)
                    .truncate()
                    .child(summary_text),
            )
            .when(total_pages > 1, |bar| {
                bar.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .flex_shrink_0()
                        .child(
                            Button::new("table-page-prev-btn")
                                .xsmall()
                                .outline()
                                .disabled(page == 0)
                                .label("«")
                                .tooltip("Previous 200 rows")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.active_table_page > 0 {
                                        this.active_table_page -= 1;
                                        this.table_scroll.scroll_to_item(0);
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family(mono_font.clone())
                                .text_color(muted_fg)
                                .child(format!(
                                    "{}–{} / {}",
                                    start_row + 1,
                                    end_row,
                                    total_rows
                                )),
                        )
                        .child(
                            Button::new("table-page-next-btn")
                                .xsmall()
                                .outline()
                                .disabled(page + 1 >= total_pages)
                                .label("»")
                                .tooltip("Next 200 rows")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.active_table_page + 1 < total_pages {
                                        this.active_table_page += 1;
                                        this.table_scroll.scroll_to_item(0);
                                        cx.notify();
                                    }
                                })),
                        ),
                )
            });

        let total_grid_w: f32 = 48.0 + col_widths.iter().sum::<f32>();

        div()
            .id("jinrai-table-viewer")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .child(top_strip)
            .when_some(delim_bar, |el, bar| el.child(bar))
            .child(
                div()
                    .id("jinrai-table-hscroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_x_scroll()
                    .child(
                        div()
                            .min_w(px(total_grid_w))
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(header_row)
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_h_0()
                                    .child(rows_col)
                                    .child(Scrollbar::vertical(&self.table_scroll)),
                            ),
                    ),
            )
            .child(summary_bar)
            .into_any_element()
    }

    fn render_doc_column(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bg = cx.theme().background;
        let secondary = cx.theme().secondary;
        let title_bar = cx.theme().title_bar;
        let border = cx.theme().border;
        let primary = cx.theme().primary;
        let fg = cx.theme().foreground;
        let stats = self.doc_stats_label();
        let thumbs_dir = self.thumbs_dir.clone();
        let thumb_px = self.config.comfyui.thumb_px;
        let has_ws = self.workspace_dir.is_some();
        let has_active_ws_doc = has_ws && self.workspace_active_doc.is_some();

        let doc_scale = self.config.ui.doc_font_scale.clamp(0.85, 1.5);
        let doc_px = (self.config.ui.font_size * doc_scale).round().clamp(10.0, 32.0);
        let doc_font_override = {
            let trimmed = self.config.ui.doc_font.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(SharedString::from(trimmed.to_string()))
            }
        };

        let doc_view = if !self.markdown_formatted {
            Textarea::new(&self.doc_raw_state)
                .readonly(true)
                .appearance(false)
                .bordered(false)
                .h_full()
                .into_any_element()
        } else {
            let weak_for_copy = cx.weak_entity();
            let weak_for_link = cx.weak_entity();
            let mut tv = TextView::new(&self.doc_md_state)
                .image_source(move |uri| resolve_markdown_image_source(uri, &thumbs_dir, thumb_px))
                .code_block_actions(move |block, _, cx| {
                    build_code_block_action_bar(weak_for_copy.clone(), block.lang(), block.code(), cx)
                })
                .on_link_click(move |url, _, window, cx| {
                    if let Some(app) = weak_for_link.upgrade() {
                        let url_s = url.to_string();
                        app.update(cx, |this, cx| {
                            this.handle_markdown_link_click(&url_s, window, cx);
                        });
                    }
                })
                .selectable(true)
                .scrollable(true)
                .size_full();
            if (doc_scale - 1.0).abs() > 0.01 {
                let mut tv_style = TextViewStyle::default();
                tv_style.heading_base_font_size = px(doc_px);
                tv = tv.style(tv_style);
            }
            tv.into_any_element()
        };

        div()
            .id("jinrai-doc-column")
            .test_support()
            .aria_label(self.doc_title.clone())
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .border_l_1()
            .border_color(border)
            .child(
                div()
                    .h(px(36.))
                    .px_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .bg(secondary)
                    .border_b_1()
                    .border_color(border)
                    .child(if has_ws && !self.workspace_files.is_empty() {
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.render_picker_trigger(
                                PickerKind::WorkspaceDoc,
                                "ws-doc-select",
                                "Select Workspace document…",
                                false,
                                cx,
                            ))
                            .into_any_element()
                    } else {
                        div()
                            .flex_1()
                            .min_w_0()
                            .px_1()
                            .text_sm()
                            .font_semibold()
                            .text_color(fg)
                            .truncate()
                            .child(self.doc_title.clone())
                            .into_any_element()
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .when(has_active_ws_doc, |el| {
                                let edit_btn = Button::new("ws-doc-edit-btn")
                                    .xsmall()
                                    .icon(Icon::new(IconName::Pencil))
                                    .tooltip("Pull into Prompt editor (Alt+E)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.start_edit_ws_file_in_prompt(None, window, cx);
                                    }));
                                el.child(if self.editing_ws_file.is_some() {
                                    edit_btn.primary()
                                } else {
                                    edit_btn.outline()
                                })
                                .child(
                                    Button::new("ws-doc-zen-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Maximize2))
                                        .tooltip("Focus / Zen Writing Mode (Ctrl+Shift+Z / F11)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.toggle_zen_mode(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("ws-doc-open-ext-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::ExternalLink))
                                        .tooltip("Open file in default OS editor")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_active_ws_doc_external(cx);
                                        })),
                                )
                            })
                            .child(
                                Button::new("close-doc")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::X))
                                    .tooltip("Hide Document column (Alt+D)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_doc_column(cx);
                                    })),
                            ),
                    ),
            )
            .when_some(self.current_pending_ws_approval().cloned(), |el, pending| {
                let total = self.pending_ws_approvals.len();
                let pos = self.pending_ws_idx + 1;
                let title_lbl = if total > 1 {
                    format!(
                        "Proposed edits ({pos} of {total}): {} (+{} / -{})",
                        pending.rel_path, pending.diff.added, pending.diff.removed
                    )
                } else {
                    format!(
                        "Proposed edit: {} (+{} / -{})",
                        pending.rel_path, pending.diff.added, pending.diff.removed
                    )
                };
                el.child(
                    div()
                        .id("jinrai-ws-approval-bar")
                        .w_full()
                        .px_3()
                        .py_2()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .bg(title_bar)
                        .border_b_1()
                        .border_color(primary)
                        .child(
                            div()
                                .min_w_0()
                                .text_sm()
                                .font_semibold()
                                .text_color(fg)
                                .truncate()
                                .child(title_lbl),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .flex_shrink_0()
                                .when(total > 1, |row| {
                                    row.child(
                                        Button::new("ws-approval-prev-btn")
                                            .outline()
                                            .xsmall()
                                            .label("←")
                                            .tooltip("Previous queued file diff")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.step_pending_ws_approval(
                                                    -1,
                                                    Some(window),
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("ws-approval-next-btn")
                                            .outline()
                                            .xsmall()
                                            .label("→")
                                            .tooltip("Next queued file diff")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.step_pending_ws_approval(
                                                    1,
                                                    Some(window),
                                                    cx,
                                                );
                                            })),
                                    )
                                })
                                .child(
                                    Button::new("ws-reject-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::X))
                                        .label("Reject")
                                        .tooltip("Reject proposed workspace edit (Alt+N)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.resolve_pending_ws_approval(false, Some(window), cx);
                                        })),
                                )
                                .child(
                                    Button::new("ws-approve-btn")
                                        .primary()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Check))
                                        .label("Approve")
                                        .tooltip("Approve & write to disk (Alt+Y)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.resolve_pending_ws_approval(true, Some(window), cx);
                                        })),
                                )
                                .when(total > 1, |row| {
                                    row.child(
                                        Button::new("ws-approve-all-btn")
                                            .primary()
                                            .xsmall()
                                            .label(format!("All ({total})"))
                                            .tooltip(
                                                "Approve & write all queued files (Alt+Shift+Y)",
                                            )
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.approve_all_pending_ws_approvals(
                                                    Some(window),
                                                    cx,
                                                );
                                            })),
                                    )
                                }),
                        )
                        .test_support(),
                )
            })
            .child({
                if self.active_table_loading && self.pending_ws_approvals.is_empty() {
                    div()
                        .flex_1()
                        .min_h_0()
                        .p_4()
                        .text_sm()
                        .text_color(fg.opacity(0.75))
                        .child("Parsing table off-thread…")
                        .into_any_element()
                } else if self.active_table.is_some()
                    && self.pending_ws_approvals.is_empty()
                    && self.markdown_formatted
                {
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(self.render_table_viewer(doc_px, cx))
                        .into_any_element()
                } else {
                    let mut body_wrap = div().flex_1().min_h_0().p_4().text_size(px(doc_px));
                    if let Some(fam) = doc_font_override {
                        body_wrap = body_wrap.font_family(fam);
                    }
                    body_wrap.child(doc_view).into_any_element()
                }
            })
            .child(
                div()
                    .h(px(30.))
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(secondary)
                    .border_t_1()
                    .border_color(border)
                    .child(
                        div()
                            .text_sm()
                            .text_color(fg.opacity(0.80))
                            .child(stats),
                    )
                    .when(has_ws, |el| {
                        let ctx_pack = self
                            .manuscript_stats
                            .as_ref()
                            .map(|m| m.is_structured)
                            .unwrap_or(false);
                        let mode_str = match self.workspace_mode {
                            WorkspaceMode::Approval => "Approval / Diff",
                            WorkspaceMode::Yolo => "YOLO",
                        };
                        el.child(
                            div()
                                .text_sm()
                                .text_color(fg.opacity(0.80))
                                .child(if ctx_pack {
                                    format!("Context Pack • {mode_str}")
                                } else {
                                    mode_str.to_string()
                                }),
                        )
                    }),
            )
    }
    /// Distraction-free Focus / Zen Writing Mode (`Ctrl+Shift+Z` / `F11`).
    /// Keeps full Vim, Hunspell, offline Lexicon (`K`/`Alt+L`), Ghost/Predictive, live book word count,
    /// optional side-by-side Markdown preview (`Alt+D`), and the floating `Ctrl+I` AI Command Drawer.
    fn render_zen_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let secondary = theme.secondary;
        let border = theme.border;
        let primary = theme.primary;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;

        let has_ws_files = self.workspace_dir.is_some() && !self.workspace_files.is_empty();
        let active_label = self
            .editing_ws_file
            .clone()
            .or_else(|| self.workspace_active_doc.clone())
            .unwrap_or_else(|| "Zen Scratchpad".to_string());
        let editor_text = self.prompt_input.read(cx).value().to_string();
        let is_dirty = self.editing_ws_file.is_some() && editor_text != self.doc_content.as_ref();

        let live_words = editor_text.split_whitespace().count();
        let live_lines = editor_text.lines().count().max(1);
        let stats_str = if let Some(ref ms) = self.manuscript_stats
            && ms.is_structured
        {
            let saved_words = self.doc_content.split_whitespace().count();
            let live_book_words = ms
                .total_words
                .saturating_sub(saved_words)
                .saturating_add(live_words);
            let delta = self
                .manuscript_baseline_words
                .as_ref()
                .map(|(_, base)| live_book_words as isize - *base as isize)
                .unwrap_or(0);
            let delta_part = if delta > 0 {
                format!(" (+{delta})")
            } else if delta < 0 {
                format!(" ({delta})")
            } else {
                String::new()
            };
            format!("{live_words} words • Book: {live_book_words}{delta_part}")
        } else {
            format!("{live_words} words • {live_lines} lines")
        };

        let doc_scale = self.config.ui.doc_font_scale.clamp(0.85, 1.5);
        let doc_px = (self.config.ui.font_size * doc_scale).round().clamp(11.0, 32.0);
        let doc_font_override = {
            let trimmed = self.config.ui.doc_font.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(SharedString::from(trimmed.to_string()))
            }
        };

        let show_vim_block = self.vim_enabled && self.vim.mode == VimMode::Normal;
        let prompt_for_block = self.prompt_input.clone();
        let prompt_for_menu = self.prompt_input.clone();

        let editor_widget = {
            let mut ed = Editor::new(&self.prompt_input)
                .aria_label("Zen writing canvas")
                .text_size(px(doc_px))
                .gutter_style(
                    GutterStyle::default()
                        .with_line_number_color(muted_fg.opacity(0.35))
                        .with_active_line_number_color(fg.opacity(0.85))
                        .with_gap(px(14.)),
                )
                .context_menu(move |menu, _, cx| {
                    let ed = prompt_for_menu.read(cx);
                    let mis = ed.context_menu_misspelling(cx);
                    let menu = spelling_context_menu(menu, mis.as_ref());
                    menu.menu("Define & Synonyms (Alt+L)", Box::new(OpenLexicon))
                        .separator()
                        .menu("Cut", Box::new(InputCut))
                        .menu("Copy", Box::new(InputCopy))
                        .menu("Paste", Box::new(InputPaste))
                        .separator()
                        .menu("Select All", Box::new(InputSelectAll))
                })
                .size_full();
            if let Some(fam) = doc_font_override.clone() {
                ed = ed.font_family(fam);
            }
            ed
        };

        let zen_editor_wrap = div()
            .id("jinrai-zen-editor")
            .test_support()
            .relative()
            .size_full()
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                if this.lexicon_open
                    && !ks.modifiers.control
                    && !ks.modifiers.alt
                    && !ks.modifiers.platform
                {
                    match ks.key.as_str() {
                        "escape" => {
                            this.close_overlays(window, cx);
                            cx.stop_propagation();
                            return;
                        }
                        "/" => {
                            this.lexicon_search_input.update(cx, |inp, cx| {
                                inp.focus(window, cx);
                            });
                            cx.stop_propagation();
                            return;
                        }
                        "r" => {
                            this.cycle_lexicon_register(cx);
                            cx.stop_propagation();
                            return;
                        }
                        "a" => {
                            this.run_lexicon_ai_fit(cx);
                            cx.stop_propagation();
                            return;
                        }
                        "n" => {
                            this.run_lexicon_ask_ai(cx);
                            cx.stop_propagation();
                            return;
                        }
                        "b" if !this.lexicon_history.is_empty() => {
                            this.lexicon_go_back(window, cx);
                            cx.stop_propagation();
                            return;
                        }
                        "j" if this.vim_enabled && this.vim.mode == VimMode::Normal => {
                            this.navigate_active_popup(true, cx);
                            cx.stop_propagation();
                            return;
                        }
                        "k" if this.vim_enabled && this.vim.mode == VimMode::Normal => {
                            this.navigate_active_popup(false, cx);
                            cx.stop_propagation();
                            return;
                        }
                        _ => {}
                    }
                }
                if ks.modifiers.control
                    && !ks.modifiers.alt
                    && !ks.modifiers.platform
                    && !ks.modifiers.shift
                    && (ks.key == "space" || ks.key == " ")
                {
                    this.open_floating_completions(window, cx);
                    cx.stop_propagation();
                    return;
                }
                if this.handle_predictive_keydown(ev, window, cx) {
                    return;
                }
                this.handle_prompt_vim_keydown(ev, window, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.vim_enabled {
                        cx.notify();
                    }
                }),
            )
            .child(editor_widget)
            .when(show_vim_block, |el| {
                el.child(
                    div()
                        .id("jinrai-zen-vim-block-cursor")
                        .absolute()
                        .inset_0()
                        .child(
                            gpui_kit::canvas(
                                |_, _, _| (),
                                move |_, _, window, cx| {
                                    let ed = prompt_for_block.read(cx);
                                    let geom = ed.cursor_layout().or_else(|| {
                                        ed.prepaint_caret_geometry()
                                            .map(|g| (g.cursor_bounds(), g.line_height()))
                                    });
                                    if let Some((cb, line_h)) = geom {
                                        let bw = px((doc_px * 0.60).clamp(8.0, 16.0));
                                        let bh = cb.size.height.max(line_h * 0.88);
                                        let rect = gpui_kit::Bounds::new(cb.origin, size(bw, bh));
                                        window.paint_quad(gpui_kit::fill(
                                            rect,
                                            primary.opacity(0.58),
                                        ));
                                        window.paint_quad(gpui_kit::outline(
                                            rect,
                                            primary,
                                            gpui_kit::BorderStyle::Solid,
                                        ));
                                    }
                                },
                            )
                            .size_full(),
                        ),
                )
            });

        let preview_btn = Button::new("zen-preview-btn")
            .xsmall()
            .icon(Icon::new(IconName::Columns2))
            .label("Preview")
            .tooltip("Toggle live Markdown preview split (Alt+D)")
            .on_click(cx.listener(|this, _, _, cx| {
                this.zen_preview_open = !this.zen_preview_open;
                cx.notify();
            }));
        let preview_btn = if self.zen_preview_open {
            preview_btn.primary()
        } else {
            preview_btn.ghost()
        };

        let ai_btn = Button::new("zen-ai-btn")
            .xsmall()
            .icon(Icon::new(IconName::Sparkles))
            .label("AI (Ctrl+I)")
            .tooltip("Open floating AI Command Drawer (Ctrl+I)")
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_ai_drawer(window, cx);
            }));
        let ai_btn = if self.ai_drawer_open {
            ai_btn.primary()
        } else {
            ai_btn.outline()
        };

        let is_vim_cmd = self.vim_enabled && self.vim.mode == VimMode::Command;
        let vim_badge_text = {
            let pending = self.vim.pending_display();
            if pending.is_empty() {
                format!("-- {} --", self.vim.mode.label())
            } else {
                format!("-- {} --  {pending}", self.vim.mode.label())
            }
        };

        let stage = if self.zen_preview_open {
            let thumbs_dir = self.thumbs_dir.clone();
            let thumb_px = self.config.comfyui.thumb_px;
            let weak_for_copy = cx.weak_entity();
            let weak_for_link = cx.weak_entity();
            let mut tv = TextView::new(&self.doc_md_state)
                .image_source(move |uri| resolve_markdown_image_source(uri, &thumbs_dir, thumb_px))
                .code_block_actions(move |block, _, cx| {
                    build_code_block_action_bar(weak_for_copy.clone(), block.lang(), block.code(), cx)
                })
                .on_link_click(move |url, _, window, cx| {
                    if let Some(app) = weak_for_link.upgrade() {
                        let url_s = url.to_string();
                        app.update(cx, |this, cx| {
                            this.handle_markdown_link_click(&url_s, window, cx);
                        });
                    }
                })
                .selectable(true)
                .scrollable(true)
                .size_full();
            if (doc_scale - 1.0).abs() > 0.01 {
                let mut tv_style = TextViewStyle::default();
                tv_style.heading_base_font_size = px(doc_px);
                tv = tv.style(tv_style);
            }
            let mut preview_wrap = div()
                .id("jinrai-zen-preview")
                .test_support()
                .flex_1()
                .min_w_0()
                .h_full()
                .px_8()
                .py_6()
                .border_l_1()
                .border_color(border.opacity(0.6))
                .text_size(px(doc_px));
            if let Some(fam) = doc_font_override {
                preview_wrap = preview_wrap.font_family(fam);
            }
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_row()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .px_8()
                        .py_6()
                        .child(zen_editor_wrap),
                )
                .child(preview_wrap.child(tv))
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .justify_center()
                .child(
                    div()
                        .w_full()
                        .max_w(px(780.))
                        .h_full()
                        .px_8()
                        .py_6()
                        .child(zen_editor_wrap),
                )
                .into_any_element()
        };

        div()
            .id("jinrai-zen-view")
            .test_support()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .child(
                div()
                    .h(px(38.))
                    .px_4()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .bg(secondary.opacity(0.55))
                    .border_b_1()
                    .border_color(border.opacity(0.55))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(if has_ws_files {
                                div()
                                    .w(px(260.))
                                    .child(self.render_picker_trigger(
                                        PickerKind::WorkspaceDoc,
                                        "zen-doc-select",
                                        "Select chapter…",
                                        false,
                                        cx,
                                    ))
                                    .into_any_element()
                            } else {
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(fg.opacity(0.85))
                                    .child(active_label)
                                    .into_any_element()
                            })
                            .when(is_dirty, |el| {
                                el.child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(theme.warning.opacity(0.18))
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(theme.warning)
                                        .child("Modified"),
                                )
                            })
                            .when(self.editing_ws_file.is_some(), |el| {
                                el.child(
                                    Button::new("zen-save-btn")
                                        .ghost()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Save))
                                        .tooltip("Save in place (Ctrl+S / :w)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.save_active_doc_shortcut(window, cx);
                                        })),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("jinrai-zen-stats")
                                    .test_support()
                                    .text_sm()
                                    .text_color(fg.opacity(0.75))
                                    .child(stats_str),
                            )
                            .child(preview_btn)
                            .child(ai_btn)
                            .child(
                                Button::new("zen-exit-btn")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Minimize2))
                                    .label("Exit Zen")
                                    .tooltip("Exit Focus / Zen Mode (Ctrl+Shift+Z / F11)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_zen_mode(window, cx);
                                    })),
                            ),
                    ),
            )
            .when_some(self.current_pending_ws_approval().cloned(), |el, pending| {
                let total = self.pending_ws_approvals.len();
                let pos = self.pending_ws_idx + 1;
                let title_lbl = if total > 1 {
                    format!(
                        "Proposed AI edits ({pos} of {total}): {} (+{} / -{})",
                        pending.rel_path, pending.diff.added, pending.diff.removed
                    )
                } else {
                    format!(
                        "Proposed AI edit: {} (+{} / -{})",
                        pending.rel_path, pending.diff.added, pending.diff.removed
                    )
                };
                el.child(
                    div()
                        .id("jinrai-zen-approval-bar")
                        .test_support()
                        .w_full()
                        .px_4()
                        .py_2()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .bg(theme.title_bar)
                        .border_b_1()
                        .border_color(primary)
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(fg)
                                .child(title_lbl),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("zen-reject-btn")
                                        .outline()
                                        .xsmall()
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
                                    Button::new("zen-approve-btn")
                                        .primary()
                                        .xsmall()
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
                                        Button::new("zen-approve-all-btn")
                                            .primary()
                                            .xsmall()
                                            .label(format!("Approve All ({total})"))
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
            .child(stage)
            .child(
                div()
                    .h(px(32.))
                    .px_4()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .bg(secondary.opacity(0.55))
                    .border_t_1()
                    .border_color(border.opacity(0.55))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when(self.vim_enabled, |el| {
                                el.child(if is_vim_cmd {
                                    div()
                                        .w(px(260.))
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_family(theme.mono_font_family.clone())
                                                .font_bold()
                                                .text_color(primary)
                                                .child(":"),
                                        )
                                        .child(
                                            div().flex_1().min_w_0().child(
                                                Input::new(&self.vim_cmd_input)
                                                    .id("zen-vim-cmd-input")
                                                    .aria_label("Vim Ex command")
                                                    .xsmall(),
                                            ),
                                        )
                                        .into_any_element()
                                } else {
                                    div()
                                        .flex_shrink_0()
                                        .text_sm()
                                        .font_family(theme.mono_font_family.clone())
                                        .font_semibold()
                                        .text_color(primary)
                                        .child(vim_badge_text)
                                        .into_any_element()
                                })
                            })
                            .child(
                                div()
                                    .id("jinrai-zen-status")
                                    .test_support()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .text_color(fg.opacity(0.84))
                                    .truncate()
                                    .child(self.status_text.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(muted_fg)
                            .child("Ctrl+S Save • Ctrl+I AI • K / Alt+L Lexicon • Alt+D Preview • Ctrl+Shift+Z Exit"),
                    ),
            )
            .when(self.history_popup_open, |el| {
                el.child(self.render_history_popup(cx))
            })
            .when(self.lexicon_open, |el| {
                el.child(self.render_lexicon_popover(cx))
            })
            .when(self.predictive_popup_open && !self.predictive_items.is_empty(), |el| {
                el.child(self.render_predictive_popup(cx))
            })
            .when(!self.slash_matches.is_empty(), |el| {
                el.child(self.render_slash_popup(cx))
            })
    }

    /// Floating Inline AI Command Drawer (`Ctrl+I`) — works over both Zen Mode and Normal Mode.
    fn render_ai_drawer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let has_reply = !self.ai_drawer_reply_raw.trim().is_empty();
        let active_doc = self
            .editing_ws_file
            .clone()
            .or_else(|| self.workspace_active_doc.clone());
        let ctx_tag = if let Some(ref rel) = active_doc {
            if self
                .manuscript_stats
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

        let thumbs_dir = self.thumbs_dir.clone();
        let thumb_px = self.config.comfyui.thumb_px;

        div()
            .id("jinrai-ai-drawer-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui_kit::black().opacity(0.28))
            .flex()
            .items_start()
            .justify_center()
            .pt(px(56.))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.ai_drawer_open = false;
                    this.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("jinrai-ai-drawer-panel")
                    .test_support()
                    .w(px(700.))
                    .max_w(px(780.))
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
                                            .child("AI Command Drawer"),
                                    )
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(theme.secondary)
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(ctx_tag),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("ai-drawer-radar-btn")
                                            .outline()
                                            .xsmall()
                                            .label("Prose Radar")
                                            .tooltip("Instant zero-token prose check (/radar)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.run_ai_drawer_command(
                                                    "/radar".to_string(),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .when(self.workspace_dir.is_some(), |el| {
                                        el.child(
                                            Button::new("ai-drawer-summarize-btn")
                                                .outline()
                                                .xsmall()
                                                .label("Summarize")
                                                .tooltip("Update outline/summaries.md (/summarize)")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.run_ai_drawer_command(
                                                        "/summarize".to_string(),
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                        )
                                    })
                                    .child(
                                        Button::new("ai-drawer-close")
                                            .ghost()
                                            .xsmall()
                                            .icon(Icon::new(IconName::X))
                                            .tooltip("Close (Esc)")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.ai_drawer_open = false;
                                                this.prompt_input
                                                    .update(cx, |ed, cx| ed.focus(window, cx));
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
                                    Input::new(&self.ai_drawer_input)
                                        .id("ai-drawer-input")
                                        .aria_label("AI Drawer instruction")
                                        .small(),
                                ),
                            )
                            .child(if self.ai_drawer_busy {
                                Button::new("ai-drawer-stop")
                                    .danger()
                                    .small()
                                    .icon(Icon::new(IconName::Square))
                                    .label("Stop")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.stop_ai_drawer(cx);
                                    }))
                            } else {
                                Button::new("ai-drawer-run")
                                    .primary()
                                    .small()
                                    .icon(Icon::new(IconName::Send))
                                    .label("Run")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_ai_drawer(window, cx);
                                    }))
                            }),
                    )
                    .when_some(self.current_pending_ws_approval().cloned(), |el, pending| {
                        let total = self.pending_ws_approvals.len();
                        let pos = self.pending_ws_idx + 1;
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
                                        .text_sm()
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
                                                .xsmall()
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
                                                .xsmall()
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
                                                    .xsmall()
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
                                        .track_scroll(&self.ai_drawer_scroll)
                                        .p_3()
                                        .pr_4()
                                        .child(
                                            TextView::new(&self.ai_drawer_md_state)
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
                                .child(Scrollbar::vertical(&self.ai_drawer_scroll)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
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
                                                .xsmall()
                                                .icon(Icon::new(IconName::Copy))
                                                .label("Copy")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.copy_ai_drawer_reply(cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("ai-drawer-insert")
                                                .primary()
                                                .xsmall()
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

impl Render for JinraiApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_model_bar_selects(window, cx);
        self.sync_results_scroll_state();
        let bg = cx.theme().background;
        let border = cx.theme().border;
        let muted_fg = cx.theme().muted_foreground;
        let sidebar_w = self.sidebar_width;
        let doc_w = self.doc_width;

        let workspace_body = div()
            .size_full()
            .flex()
            .flex_row()
            .child(div().flex_1().min_w_0().h_full().child(self.render_chat_column(cx)))
            .when(self.doc_col_open, |el| {
                el.child(
                    div()
                        .id("doc-resize-bar")
                        .h_full()
                        .w(px(6.))
                        .bg(bg)
                        .border_l_1()
                        .border_color(border)
                        .cursor_col_resize()
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                if ev.click_count >= 2 {
                                    this.doc_width = 460.0;
                                    this.active_resize = None;
                                    this.persist_session_layout();
                                    cx.notify();
                                    return;
                                }
                                this.active_resize =
                                    Some((ResizeKind::Doc, ev.position, this.doc_width));
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .w(px(2.))
                                .h(px(28.))
                                .rounded_full()
                                .bg(muted_fg.opacity(0.35)),
                        ),
                )
                .child(div().w(px(doc_w)).h_full().child(self.render_doc_column(cx)))
            });

        let right_column = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(self.render_model_bar(cx))
            .child(self.render_response_header(cx))
            .when(self.global_search_open, |el| {
                el.child(self.render_global_search_panel(cx))
            })
            .child(div().flex_1().min_h_0().w_full().child(workspace_body));

        let main_split = div()
            .size_full()
            .flex()
            .flex_row()
            .when(self.sidebar_open, |el| {
                el.child(div().w(px(sidebar_w)).h_full().child(self.render_sidebar(cx)))
                    .child(
                        div()
                            .id("sidebar-resize-bar")
                            .h_full()
                            .w(px(6.))
                            .bg(bg)
                            .border_r_1()
                            .border_color(border)
                            .cursor_col_resize()
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                    if ev.click_count >= 2 {
                                        this.sidebar_width = 220.0;
                                        this.active_resize = None;
                                        this.persist_session_layout();
                                        cx.notify();
                                        return;
                                    }
                                    this.active_resize = Some((
                                        ResizeKind::Sidebar,
                                        ev.position,
                                        this.sidebar_width,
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
                                    .bg(muted_fg.opacity(0.35)),
                            ),
                    )
            })
            .child(right_column);

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .key_context("Jinrai")
            .track_focus(&self.root_focus_handle)
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                if this.lexicon_open
                    && (ks.key == "escape"
                        || (ks.modifiers.control && !ks.modifiers.alt && ks.key == "["))
                {
                    this.close_overlays(window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    let mut changed = false;
                    if this.lexicon_open {
                        this.lexicon_open = false;
                        this.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
                        changed = true;
                    }
                    if this.predictive_popup_open {
                        this.predictive_popup_open = false;
                        this.predictive_items.clear();
                        changed = true;
                    }
                    if changed {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                let Some((kind, start_pos, start_size)) = this.active_resize else {
                    return;
                };
                if !ev.dragging() {
                    this.active_resize = None;
                    this.persist_session_layout();
                    cx.notify();
                    return;
                }
                let cur = ev.position;
                match kind {
                    ResizeKind::Sidebar => {
                        let dx: f32 = (cur.x - start_pos.x).into();
                        this.sidebar_width = (start_size + dx).clamp(160.0, 380.0);
                    }
                    ResizeKind::Doc => {
                        let dx: f32 = (start_pos.x - cur.x).into();
                        this.doc_width = (start_size + dx).clamp(260.0, 920.0);
                    }
                    ResizeKind::Prompt => {
                        let dy: f32 = (start_pos.y - cur.y).into();
                        this.prompt_height = (start_size + dy).clamp(120.0, 560.0);
                    }
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.active_resize.take().is_some() {
                        this.persist_session_layout();
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.active_resize.take().is_some() {
                        this.persist_session_layout();
                        cx.notify();
                    }
                }),
            )
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                if this.active_picker.is_some() {
                    if !this.picker_filtered.is_empty() {
                        this.picker_selected_idx =
                            (this.picker_selected_idx + 1) % this.picker_filtered.len();
                        this.picker_scroll.scroll_to_item(this.picker_selected_idx);
                        cx.notify();
                    }
                    cx.stop_propagation();
                } else if this.global_search_open {
                    if !this.global_search_hits.is_empty() {
                        let len = this.global_search_hits.len();
                        this.global_search_selected_idx =
                            (this.global_search_selected_idx + 1) % len;
                        this.global_search_scroll
                            .scroll_to_item(this.global_search_selected_idx);
                        cx.notify();
                    }
                    cx.stop_propagation();
                } else if this.lexicon_open {
                    this.navigate_active_popup(true, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                if this.active_picker.is_some() {
                    if !this.picker_filtered.is_empty() {
                        let len = this.picker_filtered.len();
                        this.picker_selected_idx = (this.picker_selected_idx + len - 1) % len;
                        this.picker_scroll.scroll_to_item(this.picker_selected_idx);
                        cx.notify();
                    }
                    cx.stop_propagation();
                } else if this.global_search_open {
                    if !this.global_search_hits.is_empty() {
                        let len = this.global_search_hits.len();
                        this.global_search_selected_idx =
                            (this.global_search_selected_idx + len - 1) % len;
                        this.global_search_scroll
                            .scroll_to_item(this.global_search_selected_idx);
                        cx.notify();
                    }
                    cx.stop_propagation();
                } else if this.lexicon_open {
                    this.navigate_active_popup(false, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, ev: &InputEnter, window, cx| {
                if ev.secondary || ev.shift {
                    return;
                }
                if this.active_picker.is_some() {
                    this.confirm_selected_picker_item(window, cx);
                    cx.stop_propagation();
                } else if this.global_search_open {
                    this.accept_selected_global_search(window, cx);
                    cx.stop_propagation();
                } else if this.lexicon_open {
                    if this.lexicon_search_focused(window, cx) {
                        this.submit_lexicon_search(window, cx);
                    } else if !this.lexicon_suggestions.is_empty() {
                        this.accept_lexicon_suggestion(this.lexicon_selected_idx, window, cx);
                    } else if !this.lexicon_candidates.is_empty() && !this.lexicon_tab_full_def {
                        this.accept_lexicon_synonym(this.lexicon_selected_idx, window, cx);
                    }
                    cx.stop_propagation();
                } else if this.renaming_session {
                    this.commit_rename_session(window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                if this.lexicon_open {
                    this.lexicon_tab_full_def = !this.lexicon_tab_full_def;
                    cx.stop_propagation();
                    cx.notify();
                } else if this.active_picker.is_some() {
                    this.confirm_selected_picker_item(window, cx);
                    cx.stop_propagation();
                } else if this.global_search_open {
                    this.accept_selected_global_search(window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &InputEscape, window, cx| {
                let any_overlay = this.active_picker.is_some()
                    || this.pending_delete_turn.is_some()
                    || this.pending_delete_session.is_some()
                    || this.help_modal.is_some()
                    || this.ai_drawer_busy
                    || this.ai_drawer_open
                    || this.comfy_modal_open
                    || this.skills_modal_open
                    || this.font_modal_open
                    || this.ws_panel_open
                    || this.lexicon_open
                    || this.history_popup_open
                    || this.predictive_popup_open
                    || !this.slash_matches.is_empty()
                    || this.global_search_open
                    || this.find_bar_open
                    || this.renaming_session
                    || this.editing_turn.is_some()
                    || (this.vim_enabled && this.vim.mode != VimMode::Normal)
                    || this.busy;
                if any_overlay {
                    this.close_overlays(window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|this, _: &SendPrompt, window, cx| {
                if this.ai_drawer_open {
                    this.submit_ai_drawer(window, cx);
                } else if this.zen_mode && this.editing_ws_file.is_some() {
                    this.save_ws_file_from_prompt(false, false, window, cx);
                } else {
                    this.send_prompt(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SendDirectSearch, window, cx| {
                this.send_direct_search_from_prompt(window, cx);
            }))
            .on_action(cx.listener(|this, _: &StopGeneration, _, cx| {
                if this.ai_drawer_busy {
                    this.stop_ai_drawer(cx);
                } else {
                    this.stop_generation(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ClearPrompt, window, cx| {
                this.clear_prompt_undoable(window, cx);
            }))
            .on_action(cx.listener(|this, _: &EditLastEntry, window, cx| {
                this.start_edit_last_entry(window, cx);
            }))
            .on_action(cx.listener(|this, _: &CopyLastReply, window, cx| {
                this.smart_copy_or_last_reply(window, cx);
            }))
            .on_action(cx.listener(|this, _: &YankLastReply, _, cx| {
                this.copy_last_reply(cx);
            }))
            .on_action(cx.listener(|this, _: &PullLastResult, window, cx| {
                this.pull_last_result_into_prompt(window, cx);
            }))
            .on_action(cx.listener(|this, _: &JumpResultsBottom, _, cx| {
                this.jump_results_to_bottom(cx);
            }))
            .on_action(cx.listener(|this, _: &DeleteLastEntry, _, cx| {
                this.request_delete_last_entry(cx);
            }))
            .on_action(cx.listener(|this, _: &CompactSession, _, cx| {
                this.compact_session(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSkillsModal, _, cx| {
                this.toggle_skills_modal(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleThemeMode, window, cx| {
                this.toggle_theme_mode(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusApiInput, window, cx| {
                this.api_input.update(cx, |inp, cx| inp.focus(window, cx));
            }))
            .on_action(cx.listener(|this, _: &FocusModelSelect, window, cx| {
                this.open_picker(PickerKind::Model, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusSessionSelect, window, cx| {
                this.open_picker(PickerKind::Session, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CycleCtx, _, cx| {
                this.cycle_ctx(cx);
            }))
            .on_action(cx.listener(|this, _: &ResetCtx, _, cx| {
                this.reset_ctx(cx);
            }))
            .on_action(cx.listener(|this, _: &CycleTemp, _, cx| {
                this.cycle_temp(cx);
            }))
            .on_action(cx.listener(|this, _: &ResetTemp, _, cx| {
                this.reset_temp(cx);
            }))
            .on_action(cx.listener(|this, _: &CycleRepeat, _, cx| {
                this.cycle_repeat(cx);
            }))
            .on_action(cx.listener(|this, _: &ResetRepeat, _, cx| {
                this.reset_repeat(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                this.toggle_sidebar(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleDocColumn, _, cx| {
                if this.zen_mode {
                    this.zen_preview_open = !this.zen_preview_open;
                    cx.notify();
                } else {
                    this.toggle_doc_column(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleWorkspacePanel, _, cx| {
                this.toggle_workspace_panel(cx);
            }))
            .on_action(cx.listener(|this, _: &OpenWorkspaceFiles, window, cx| {
                if this.workspace_dir.is_some() && !this.workspace_files.is_empty() {
                    if !this.zen_mode && !this.doc_col_open {
                        this.toggle_doc_column(cx);
                    }
                    this.open_picker(PickerKind::WorkspaceDoc, window, cx);
                } else if !this.ws_panel_open {
                    this.toggle_workspace_panel(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CycleWorkspaceDocPrev, window, cx| {
                this.cycle_workspace_doc(-1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CycleWorkspaceDocNext, window, cx| {
                this.cycle_workspace_doc(1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &EditActiveWorkspaceDoc, window, cx| {
                this.start_edit_ws_file_in_prompt(None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ApproveWorkspaceEdit, window, cx| {
                this.resolve_pending_ws_approval(true, Some(window), cx);
            }))
            .on_action(cx.listener(|this, _: &ApproveAllWorkspaceEdits, window, cx| {
                this.approve_all_pending_ws_approvals(Some(window), cx);
            }))
            .on_action(cx.listener(|this, _: &RejectWorkspaceEdit, window, cx| {
                this.resolve_pending_ws_approval(false, Some(window), cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleMarkdownMode, window, cx| {
                this.toggle_markdown(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleBriefMode, window, cx| {
                this.toggle_brief(window, cx);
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
            .on_action(cx.listener(|this, _: &ToggleComfyModal, _, cx| {
                this.toggle_comfy_modal(cx);
            }))
            .on_action(cx.listener(|this, _: &RenderLatestPrompt, window, cx| {
                this.render_latest_prompt_card("", None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SendDirectComfy, window, cx| {
                this.send_direct_comfy_from_prompt(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenFindBar, _, cx| {
                this.open_find_bar(cx);
            }))
            .on_action(cx.listener(|this, _: &OpenGlobalSearch, window, cx| {
                this.open_global_search(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenHistorySearch, window, cx| {
                this.open_history_search(window, cx);
            }))
            .on_action(cx.listener(|this, _: &HistoryPrev, window, cx| {
                this.step_history(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &HistoryNext, window, cx| {
                this.step_history(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenPredictive, window, cx| {
                this.open_floating_completions(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenLexicon, window, cx| {
                this.open_lexicon_at_cursor(window, cx);
            }))
            .on_action(cx.listener(|this, _: &AcceptSuggestion, window, cx| {
                if this.lexicon_open {
                    this.lexicon_tab_full_def = !this.lexicon_tab_full_def;
                    cx.notify();
                } else if this.active_picker.is_some() {
                    this.confirm_selected_picker_item(window, cx);
                } else if this.global_search_open {
                    this.accept_selected_global_search(window, cx);
                } else if !this.accept_active_suggestion(window, cx) {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &CloseOverlay, window, cx| {
                this.close_overlays(window, cx);
            }))
            .on_action(cx.listener(|this, _: &PopupNavDown, _, cx| {
                this.navigate_active_popup(true, cx);
            }))
            .on_action(cx.listener(|this, _: &PopupNavUp, _, cx| {
                this.navigate_active_popup(false, cx);
            }))
            .on_action(cx.listener(|this, _: &DeleteWordBackward, window, cx| {
                this.delete_word_backward_in_prompt(window, cx);
            }))
            .on_action(cx.listener(|this, _: &DeleteLineStart, window, cx| {
                this.delete_line_start_in_prompt(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewSession, window, cx| {
                this.create_new_session(window, cx);
            }))
            .on_action(cx.listener(|this, _: &DuplicateSession, window, cx| {
                this.duplicate_active_session(window, cx);
            }))
            .on_action(cx.listener(|this, _: &DeleteSession, _, cx| {
                this.request_delete_active_session(cx);
            }))
            .on_action(cx.listener(|this, _: &RenameSession, window, cx| {
                this.start_rename_session(window, cx);
            }))
            .on_action(cx.listener(|this, _: &MoveSessionUp, _, cx| {
                this.move_active_session(-1, cx);
            }))
            .on_action(cx.listener(|this, _: &MoveSessionDown, _, cx| {
                this.move_active_session(1, cx);
            }))
            .on_action(cx.listener(|this, _: &PrevSession, window, cx| {
                this.cycle_session(-1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextSession, window, cx| {
                this.cycle_session(1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PreloadModel, _, cx| {
                this.preload_model(cx);
            }))
            .on_action(cx.listener(|this, _: &RefreshModels, _, cx| {
                this.refresh_models(cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| {
                this.adjust_font_size(Some(1.0), window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                this.adjust_font_size(Some(-1.0), window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| {
                this.adjust_font_size(None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowShortcuts, window, cx| {
                this.show_shortcuts_doc(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleZenMode, window, cx| {
                this.toggle_zen_mode(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleAiDrawer, window, cx| {
                this.toggle_ai_drawer(window, cx);
            }))
            .on_action(cx.listener(|this, _: &SaveWorkspaceDoc, window, cx| {
                this.save_active_doc_shortcut(window, cx);
            }))
            .on_action(|_: &Quit, _, cx: &mut App| {
                cx.quit();
            })
            .child(if self.zen_mode {
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_zen_view(cx))
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(self.render_top_bar(cx))
                    .child(div().flex_1().min_h_0().w_full().child(main_split))
                    .into_any_element()
            })
            .when(self.ai_drawer_open, |el| {
                el.child(self.render_ai_drawer(cx))
            })
            .when(self.ws_panel_open, |el| {
                el.child(self.render_workspace_modal(cx))
            })
            .when(self.comfy_modal_open, |el| {
                el.child(self.render_comfy_modal(cx))
            })
            .when(self.skills_modal_open, |el| {
                el.child(self.render_skills_modal(cx))
            })
            .when(self.font_modal_open, |el| {
                el.child(self.render_font_modal(cx))
            })
            .when_some(self.help_modal, |el, kind| {
                el.child(self.render_help_modal(kind, cx))
            })
            .when_some(self.pending_delete_turn.as_ref(), |el, (_, num, preview)| {
                el.child(self.render_delete_turn_modal(*num, preview, cx))
            })
            .when_some(self.pending_delete_session.as_ref(), |el, (_, name, count)| {
                el.child(self.render_delete_session_modal(name, *count, cx))
            })
            .when_some(self.active_picker, |el, kind| {
                el.child(self.render_active_picker_overlay(kind, cx))
            })
            .when_some(self.active_resize, |el, (kind, _, _)| {
                el.child(
                    div()
                        .id("resize-capture-overlay")
                        .absolute()
                        .inset_0()
                        .map(|d| match kind {
                            ResizeKind::Prompt => d.cursor_row_resize(),
                            ResizeKind::Sidebar | ResizeKind::Doc => d.cursor_col_resize(),
                        }),
                )
            })
    }
}

fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-enter", SendPrompt, None),
        KeyBinding::new("ctrl-shift-enter", SendDirectSearch, None),
        KeyBinding::new("ctrl-.", StopGeneration, None),
        KeyBinding::new("ctrl-l", ClearPrompt, None),
        KeyBinding::new("ctrl-w", DeleteWordBackward, None),
        KeyBinding::new("ctrl-u", DeleteLineStart, None),
        KeyBinding::new("ctrl-shift-e", EditLastEntry, None),
        KeyBinding::new("ctrl-shift-c", CopyLastReply, None),
        KeyBinding::new("ctrl-shift-y", YankLastReply, None),
        KeyBinding::new("ctrl-shift-up", PullLastResult, None),
        KeyBinding::new("ctrl-shift-down", JumpResultsBottom, None),
        KeyBinding::new("ctrl-shift-v", InputPaste, Some("Input")),
        KeyBinding::new("alt-k", ToggleSkillsModal, None),
        KeyBinding::new("ctrl-shift-k", CompactSession, None),
        KeyBinding::new("alt-a", FocusApiInput, None),
        KeyBinding::new("alt-m", FocusModelSelect, None),
        KeyBinding::new("alt-s", FocusSessionSelect, None),
        KeyBinding::new("alt-c", CycleCtx, None),
        KeyBinding::new("alt-shift-c", ResetCtx, None),
        KeyBinding::new("alt-t", CycleTemp, None),
        KeyBinding::new("alt-shift-t", ResetTemp, None),
        KeyBinding::new("alt-r", CycleRepeat, None),
        KeyBinding::new("alt-shift-r", ResetRepeat, None),
        KeyBinding::new("ctrl-f", OpenFindBar, None),
        KeyBinding::new("ctrl-shift-f", OpenGlobalSearch, None),
        KeyBinding::new("ctrl-r", OpenHistorySearch, None),
        KeyBinding::new("ctrl-up", HistoryPrev, None),
        KeyBinding::new("ctrl-down", HistoryNext, None),
        KeyBinding::new("ctrl-space", OpenPredictive, None),
        KeyBinding::new("alt-l", OpenLexicon, None),
        KeyBinding::new("ctrl-j", PopupNavDown, None),
        KeyBinding::new("ctrl-k", PopupNavUp, None),
        KeyBinding::new("tab", AcceptSuggestion, None),
        KeyBinding::new("escape", CloseOverlay, None),
        KeyBinding::new("ctrl-[", CloseOverlay, None),
        KeyBinding::new("ctrl-b", ToggleSidebar, None),
        KeyBinding::new("alt-d", ToggleDocColumn, None),
        KeyBinding::new("alt-w", ToggleWorkspacePanel, None),
        KeyBinding::new("ctrl-p", OpenWorkspaceFiles, None),
        KeyBinding::new("alt-[", CycleWorkspaceDocPrev, None),
        KeyBinding::new("alt-]", CycleWorkspaceDocNext, None),
        KeyBinding::new("alt-e", EditActiveWorkspaceDoc, None),
        KeyBinding::new("alt-y", ApproveWorkspaceEdit, None),
        KeyBinding::new("alt-shift-y", ApproveAllWorkspaceEdits, None),
        KeyBinding::new("alt-n", RejectWorkspaceEdit, None),
        KeyBinding::new("ctrl-shift-m", ToggleMarkdownMode, None),
        KeyBinding::new("ctrl-shift-h", ToggleBriefMode, None),
        KeyBinding::new("ctrl-shift-i", ToggleImagesMode, None),
        KeyBinding::new("ctrl-shift-t", ToggleThinking, None),
        KeyBinding::new("ctrl-shift-g", ToggleDiffusion, None),
        KeyBinding::new("ctrl-shift-w", ToggleOnline, None),
        KeyBinding::new("alt-g", ToggleComfyModal, None),
        KeyBinding::new("alt-enter", SendDirectComfy, None),
        KeyBinding::new("alt-shift-enter", RenderLatestPrompt, None),
        KeyBinding::new("ctrl-shift-n", NewSession, None),
        KeyBinding::new("ctrl-shift-d", DuplicateSession, None),
        KeyBinding::new("ctrl-shift-backspace", DeleteSession, None),
        KeyBinding::new("f2", RenameSession, None),
        KeyBinding::new("alt-up", MoveSessionUp, None),
        KeyBinding::new("alt-down", MoveSessionDown, None),
        KeyBinding::new("ctrl-shift-[", PrevSession, None),
        KeyBinding::new("ctrl-shift-{", PrevSession, None),
        KeyBinding::new("ctrl-{", PrevSession, None),
        KeyBinding::new("ctrl-pageup", PrevSession, None),
        KeyBinding::new("ctrl-shift-]", NextSession, None),
        KeyBinding::new("ctrl-shift-}", NextSession, None),
        KeyBinding::new("ctrl-}", NextSession, None),
        KeyBinding::new("ctrl-pagedown", NextSession, None),
        KeyBinding::new("alt-p", PreloadModel, None),
        KeyBinding::new("f5", RefreshModels, None),
        KeyBinding::new("ctrl-shift-l", ToggleThemeMode, None),
        KeyBinding::new("ctrl-=", ZoomIn, None),
        KeyBinding::new("ctrl-+", ZoomIn, None),
        KeyBinding::new("ctrl--", ZoomOut, None),
        KeyBinding::new("ctrl-0", ZoomReset, None),
        KeyBinding::new("ctrl-/", ShowShortcuts, None),
        KeyBinding::new("ctrl-shift-z", ToggleZenMode, None),
        KeyBinding::new("f11", ToggleZenMode, None),
        KeyBinding::new("ctrl-i", ToggleAiDrawer, None),
        KeyBinding::new("ctrl-s", SaveWorkspaceDoc, None),
        KeyBinding::new("ctrl-q", Quit, None),
    ]);
}

fn maybe_run_lexicon_cli(rt: &tokio::runtime::Runtime) -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("lexicon") {
        return None;
    }
    let db_path = match default_lexicon_db_path() {
        Ok(p) => p,
        Err(err) => {
            eprintln!("Error: {err}");
            return Some(1);
        }
    };
    let sub = args.get(1).map(String::as_str).unwrap_or("help");
    match sub {
        "install" => {
            let full = args.iter().any(|a| a == "--full" || a == "full");
            let pack = if full {
                LexiconPack::Full
            } else {
                LexiconPack::Core
            };
            println!(
                "Installing Jinrai {} lexicon pack into {}…",
                pack.as_str(),
                db_path.display()
            );
            let cancel = AtomicBool::new(false);
            let res = rt.block_on(install_lexicon(&db_path, pack, &cancel, |p| {
                if let Some(f) = p.fraction {
                    eprint!("\r  [{}] {} ({:3.0}%)   ", p.stage, p.detail, f * 100.0);
                } else {
                    eprint!("\r  [{}] {}   ", p.stage, p.detail);
                }
            }));
            eprintln!();
            match res {
                Ok(st) => {
                    println!(
                        "Installed {} pack: {} senses, {} thesaurus roots -> {}",
                        st.pack.as_deref().unwrap_or(pack.as_str()),
                        st.sense_count,
                        st.moby_count,
                        st.db_path.display()
                    );
                    Some(0)
                }
                Err(err) => {
                    eprintln!("Lexicon install failed: {err:#}");
                    Some(1)
                }
            }
        }
        "status" => {
            let st = LexiconStore::status_at(&db_path);
            if st.installed {
                println!(
                    "Installed: {} pack ({} senses, {} thesaurus roots)\nPath: {}",
                    st.pack.as_deref().unwrap_or("unknown"),
                    st.sense_count,
                    st.moby_count,
                    st.db_path.display()
                );
            } else {
                println!(
                    "Not installed (expected at {}).\nRun `jinrai lexicon install` (Core ~22 MB) or `jinrai lexicon install --full` (+ Wiktionary ~75 MB).",
                    st.db_path.display()
                );
            }
            Some(0)
        }
        "lookup" => {
            let Some(word) = args.get(2) else {
                eprintln!("Usage: jinrai lexicon lookup <word> [--register prose|ideation|literary|technical]");
                return Some(1);
            };
            let register = args
                .windows(2)
                .find(|w| w[0] == "--register")
                .map(|w| match w[1].to_lowercase().as_str() {
                    "ideation" => LexiconRegister::Ideation,
                    "literary" => LexiconRegister::Literary,
                    "technical" => LexiconRegister::Technical,
                    _ => LexiconRegister::Prose,
                })
                .unwrap_or(LexiconRegister::Prose);
            match LexiconStore::open_readonly(&db_path) {
                Ok(store) => {
                    let entry = store.lookup(word, register, None);
                    println!(
                        "{}{} [{}]",
                        entry.word,
                        entry.ipa.as_deref().map(|i| format!("  {i}")).unwrap_or_default(),
                        register.label()
                    );
                    if let Some(ref etym) = entry.etymology {
                        println!("Etymology: {etym}");
                    }
                    for (i, s) in entry.senses.iter().take(4).enumerate() {
                        println!("  {}. ({}) {}", i + 1, s.pos, s.gloss);
                    }
                    let syns: Vec<String> = entry
                        .selectable_synonyms(20)
                        .into_iter()
                        .map(|s| s.word)
                        .collect();
                    if !syns.is_empty() {
                        println!("Synonyms: {}", syns.join(", "));
                    }
                    if !entry.antonyms.is_empty() {
                        println!("Antonyms: {}", entry.antonyms.join(", "));
                    }
                    Some(0)
                }
                Err(err) => {
                    eprintln!("{err}");
                    Some(1)
                }
            }
        }
        _ => {
            println!("Usage:\n  jinrai lexicon install [--full]\n  jinrai lexicon status\n  jinrai lexicon lookup <word> [--register prose|ideation|literary|technical]");
            Some(0)
        }
    }
}

fn main() {
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to start Tokio runtime"),
    );
    if let Some(code) = maybe_run_lexicon_cli(&rt) {
        std::process::exit(code);
    }

    let (config, config_path) = JinraiConfig::load_or_create_default()
        .map(|(c, p)| (c, Some(p)))
        .unwrap_or_else(|_| (JinraiConfig::default(), None));

    gpui_kit::application()
        .with_assets(AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let want_dark = if config.ui.follow_omarchy_theme {
                load_omarchy_palette()
                    .map(|p| p.is_dark)
                    .unwrap_or_else(|| !config.ui.theme_mode.eq_ignore_ascii_case("light"))
            } else {
                !config.ui.theme_mode.eq_ignore_ascii_case("light")
            };
            apply_jinrai_theme_with_fonts(
                want_dark,
                config.ui.follow_omarchy_theme,
                config.ui.font_size,
                &config.ui.ui_font,
                &config.ui.mono_font,
                None,
                cx,
            );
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
    fn switches_find_bar_and_global_fts5_search(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_p2_test_{}", std::process::id()));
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
        let s1 = store
            .create_session("Alpha", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .append_turn(&s1.id, "assistant", "Alpha builds fast Rust GUIs.", "", "gemma4:latest")
            .unwrap();
        let s2 = store
            .create_session("MOSS", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .append_turn(&s2.id, "assistant", "Generated thunderclap portrait with moss-turbo.", "", "ComfyUI")
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // Switch toggles work and keep Markdown width stable
            let brief_left_before = window.find("toggle-brief").bounds().left();
            window.click("toggle-images", cx);
            assert!(!app_entity.read(cx).images_enabled);
            window.click("toggle-markdown", cx);
            assert!(!app_entity.read(cx).markdown_formatted);
            assert_eq!(window.find("toggle-brief").bounds().left(), brief_left_before);
            window.click("toggle-markdown", cx);
            assert!(app_entity.read(cx).markdown_formatted);

            // Prompt header Switch toggles
            window.click("toggle-thinking", cx);
            window.click("toggle-diffusion", cx);
            window.click("toggle-online", cx);
            assert!(!app_entity.read(cx).thinking_enabled);
            assert!(app_entity.read(cx).diffusion_enabled);
            assert!(app_entity.read(cx).online_enabled);

            // Find-in-Results bar (Ctrl+F / button)
            window.click("toggle-find", cx);
            assert!(window.find("jinrai-find-bar").visible());
            app_entity.update(cx, |app, cx| {
                app.find_input
                    .update(cx, |inp, cx| inp.set_value("Rust", window, cx));
                app.recompute_find_matches(cx);
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).find_match_count, 1);

            // Global FTS5 Search across all sessions (Ctrl+Shift+F / Find bar's All Sessions)
            window.click("find-open-global", cx);
            assert!(window.find("jinrai-global-search").visible());
            app_entity.update(cx, |app, cx| {
                app.global_search_input
                    .update(cx, |inp, cx| inp.set_value("thunderclap", window, cx));
                app.recompute_global_search(cx);
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).global_search_hits.len(), 1);
            assert_eq!(app_entity.read(cx).global_search_hits[0].session_name, "MOSS");

            window.click("gsearch-hit-0", cx);
            assert_eq!(app_entity.read(cx).active_session_name(), "MOSS");
            assert!(!app_entity.read(cx).global_search_open);
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn large_130kb_session_renders_and_toggles_without_hitch(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_perf_test_{}", std::process::id()));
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
        let big = store
            .create_session("BIG", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        let chunk = "## Section\n\nHere is a realistic planning response with **bold**, `code`, and lists.\n- Item 1\n- Item 2\n\n```rust\nfn fast() -> usize { 42 }\n```\n\n".repeat(20);
        for i in 0..20 {
            store
                .append_turn(&big.id, "user", &format!("Prompt {i}"), "", "")
                .unwrap();
            store
                .append_turn(&big.id, "assistant", &chunk, "short thinking", "gemma4:latest")
                .unwrap();
        }

        let t0 = std::time::Instant::now();
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
            });
            Root::new(view, window, cx)
        });
        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let startup_ms = t0.elapsed().as_millis();
            assert!(startup_ms < 2000, "startup took too long: {startup_ms}ms");

            // Flip Images OFF -> ON
            let t_img = std::time::Instant::now();
            window.click("toggle-images", cx);
            window.click("toggle-images", cx);
            let img_ms = t_img.elapsed().as_millis();
            assert!(img_ms < 500, "Images toggle hitched: {img_ms}ms");

            // Flip Markdown OFF -> ON
            let t_md = std::time::Instant::now();
            window.click("toggle-markdown", cx);
            window.click("toggle-markdown", cx);
            let md_ms = t_md.elapsed().as_millis();
            assert!(md_ms < 1000, "Markdown toggle hitched: {md_ms}ms");
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn model_params_edit_last_clear_undo_copy_and_delete(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_p2_actions_{}", std::process::id()));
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
        let sess = store
            .create_session("Work", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .append_turn(&sess.id, "user", "First question", "", "")
            .unwrap();
        store
            .append_turn(&sess.id, "assistant", "First answer", "", "gemma4:latest")
            .unwrap();
        store
            .append_turn(&sess.id, "user", "Second question", "", "")
            .unwrap();
        store
            .append_turn(&sess.id, "assistant", "Second answer", "", "gemma4:latest")
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. Model Bar dropdowns, cycling, SQLite persistence, symbol reset-to-Auto, and Context Bar
            assert!(window.find("jinrai-ctx-bar").visible());
            assert!(window.find("gpu-telemetry-btn").visible());
            app_entity.update(cx, |app, cx| {
                app.cycle_ctx(cx);
                app.cycle_temp(cx);
                app.cycle_repeat(cx);
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).ctx_override, Some(2048));
            assert_eq!(app_entity.read(cx).temp_override, Some(0.0));
            assert_eq!(app_entity.read(cx).repeat_penalty, Some(1.0));
            assert_eq!(
                app_entity
                    .read(cx)
                    .ctx_select
                    .read(cx)
                    .selected_value()
                    .map(|s| s.as_ref()),
                Some("2048")
            );

            let saved_sess = app_entity
                .read(cx)
                .store
                .list_sessions()
                .unwrap()
                .into_iter()
                .find(|s| s.id == sess.id)
                .unwrap();
            assert_eq!(saved_sess.ctx_override, Some(2048));
            assert_eq!(saved_sess.temp_override, Some(0.0));
            assert_eq!(saved_sess.repeat_penalty, Some(1.0));

            // Clicking the symbol buttons resets each dropdown to its starred default (`65536 ✦`, `0.8 ✦`, `1.1 ✦`)
            window.click("ctx-auto-btn", cx);
            window.click("temp-auto-btn", cx);
            window.click("rep-auto-btn", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).ctx_override, None);
            assert_eq!(app_entity.read(cx).temp_override, None);
            assert_eq!(app_entity.read(cx).repeat_penalty, None);
            assert_eq!(
                app_entity
                    .read(cx)
                    .ctx_select
                    .read(cx)
                    .selected_value()
                    .map(|s| s.as_ref()),
                Some("65536 ✦")
            );
            assert_eq!(
                app_entity
                    .read(cx)
                    .temp_select
                    .read(cx)
                    .selected_value()
                    .map(|s| s.as_ref()),
                Some("0.8 ✦")
            );
            assert_eq!(
                app_entity
                    .read(cx)
                    .rep_select
                    .read(cx)
                    .selected_value()
                    .map(|s| s.as_ref()),
                Some("1.1 ✦")
            );

            // 2. Ctrl+L undoable prompt clear
            app_entity.update(cx, |app, cx| {
                app.prompt_input
                    .update(cx, |inp, cx| inp.set_value("My unsent draft", window, cx));
                app.clear_prompt_undoable(window, cx);
            });
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                ""
            );
            app_entity.update(cx, |app, cx| {
                app.clear_prompt_undoable(window, cx);
            });
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "My unsent draft"
            );

            // 3. Edit Last Entry (Alt+E) preserves draft, shows Cancel button, and restores draft on Cancel
            app_entity.update(cx, |app, cx| {
                app.start_edit_last_entry(window, cx);
            });
            window.render_frame(cx);
            assert!(app_entity.read(cx).editing_turn.is_some());
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Second question"
            );
            assert!(window.find("cancel-edit-btn").visible());
            window.click("cancel-edit-btn", cx);
            assert!(app_entity.read(cx).editing_turn.is_none());
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "My unsent draft"
            );

            // 4. Copy latest assistant reply (Ctrl+Shift+C) & Pull into Prompt (Ctrl+Shift+Up)
            app_entity.update(cx, |app, cx| {
                app.copy_last_reply(cx);
            });
            assert_eq!(
                cx.read_from_clipboard().and_then(|c| c.text()),
                Some("Second answer".to_string())
            );
            // Pull into empty prompt via real Ctrl+Shift+Up
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end(String::new(), true, window, cx);
            });
            window.render_frame(cx);
            window.press("ctrl-shift-up", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Second answer"
            );
            // Pull into non-empty prompt inserts at cursor (e.g. `/comfy ` + Ctrl+Shift+Up)
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("/comfy ".into(), true, window, cx);
            });
            window.render_frame(cx);
            window.press("ctrl-shift-up", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "/comfy Second answer"
            );

            // 5. Delete last entry pair removes both "Second question" & "Second answer"
            app_entity.update(cx, |app, cx| {
                app.delete_last_entry(window, cx);
            });
            assert_eq!(app_entity.read(cx).turns.len(), 2);
            assert_eq!(app_entity.read(cx).turns[1].content, "First answer");
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn collapsible_thinking_and_code_block_copy(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_p2_rich_{}", std::process::id()));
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
        let sess = store
            .create_session("Rich", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        let code_body = "fn zap() -> u32 { 42 }";
        let asst_turn = store
            .append_turn(
                &sess.id,
                "assistant",
                &format!("Try this:\n\n```rust\n{code_body}\n```\n"),
                "secret reasoning chain",
                "gemma4:latest",
            )
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // Thinking starts expanded when Brief is OFF
            assert!(
                app_entity
                    .read(cx)
                    .cached_transcript_raw
                    .contains("secret reasoning chain")
            );
            assert!(
                app_entity
                    .read(cx)
                    .cached_transcript_raw
                    .contains("- Thinking")
            );

            // Clicking the per-turn toggle link collapses only that turn's thinking
            let link = format!("jinrai://toggle-think/{}", asst_turn.id);
            app_entity.update(cx, |app, cx| {
                app.handle_markdown_link_click(&link, window, cx);
            });
            window.render_frame(cx);
            assert!(
                !app_entity
                    .read(cx)
                    .cached_transcript_raw
                    .contains("secret reasoning chain")
            );
            assert!(
                app_entity
                    .read(cx)
                    .cached_transcript_raw
                    .contains("+ Thinking")
            );

            // Clicking again expands it back (completed entry shows word + token count)
            app_entity.update(cx, |app, cx| {
                app.handle_markdown_link_click(&link, window, cx);
            });
            window.render_frame(cx);
            assert!(
                app_entity
                    .read(cx)
                    .cached_transcript_raw
                    .contains("secret reasoning chain")
            );
            assert!(
                app_entity
                    .read(cx)
                    .cached_transcript_raw
                    .contains("tok)")
            );

            // While actively processing in Brief mode, show looping spinner + elapsed seconds (not word count!)
            app_entity.update(cx, |app, cx| {
                app.brief_mode = true;
                app.busy = true;
                app.streaming_thinking = "Evaluating options deeply".into();
                app.thinking_started_at = Some(Instant::now() - Duration::from_millis(2400));
                app.thinking_tick = 1;
                app.sync_results_views(Some(window), cx);
            });
            window.render_frame(cx);
            let live_md = app_entity.read(cx).cached_transcript_raw.clone();
            assert!(live_md.contains("`[/]` *Thinking — 2s*"), "live_md={live_md}");
            assert!(!live_md.contains("*Thinking… (3 words)*"));

            // Top-bar Skills button opens Skills Manager modal cleanly
            window.click("skills-btn", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).skills_modal_open);
            assert!(window.find("jinrai-skills-panel").visible());

            // Compact button is disabled when fewer than 6 messages exist
            assert!(app_entity.read(cx).turns.len() < 6);
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn phase3a_history_slash_and_gated_predictive(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_p3a_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let ws_dir = tmp_dir.join("ws");
        let comfy_dir = tmp_dir.join("pictures");
        let comfy_sess_dir = comfy_dir.join("Planner");
        std::fs::create_dir_all(&ws_dir).unwrap();
        std::fs::create_dir_all(&comfy_sess_dir).unwrap();
        std::fs::write(ws_dir.join("roadmap.md"), "# Roadmap\n").unwrap();
        std::fs::write(comfy_sess_dir.join("moss_01.png"), b"fakepng").unwrap();

        let db_path = tmp_dir.join("jinrai.db");
        let cfg_path = tmp_dir.join("config.toml");

        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap(),
        );
        let mut cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        cfg.comfyui.output_dir = comfy_dir.to_string_lossy().to_string();

        let store = JinraiStore::open(&db_path).unwrap();
        let sess = store
            .create_session("Planner", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .update_session_workspace(&sess.id, Some(ws_dir.to_str().unwrap()), true, None)
            .unwrap();
        store
            .update_session_toggles(&sess.id, true, false, true, true)
            .unwrap();
        store
            .push_prompt_history(&sess.id, "Outline Rust architecture")
            .unwrap();
        store
            .push_prompt_history(&sess.id, "Draft GPU shader notes")
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. Ctrl+Up / Ctrl+Down history stepping preserves unsent draft
            app_entity.update(cx, |app, cx| {
                app.prompt_input
                    .update(cx, |inp, cx| inp.set_value("Unsent WIP", window, cx));
                app.step_history(true, window, cx);
            });
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Draft GPU shader notes"
            );
            app_entity.update(cx, |app, cx| {
                app.step_history(true, window, cx);
            });
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Outline Rust architecture"
            );
            app_entity.update(cx, |app, cx| {
                app.step_history(false, window, cx);
                app.step_history(false, window, cx);
            });
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Unsent WIP"
            );

            // 2. Ctrl+R reverse history search popup + click loads match
            window.click("rail-history-btn", cx);
            assert!(window.find("jinrai-history-popup").visible());
            // History popup sits directly above the prompt textarea itself (not above the outer frame/toggles)
            let hist_bottom: f32 = window.find("jinrai-history-popup").bounds().bottom().into();
            let wrap_top: f32 = window.find("jinrai-prompt-wrap").bounds().top().into();
            assert!(
                (wrap_top - hist_bottom).abs() <= 10.0,
                "expected history popup directly above prompt textarea: hist_bottom={hist_bottom}, wrap_top={wrap_top}"
            );
            app_entity.update(cx, |app, cx| {
                app.history_search_input
                    .update(cx, |inp, cx| inp.set_value("Rust", window, cx));
                app.recompute_history_matches(cx);
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).history_matches.len(), 1);
            window.click("hist-hit-0", cx);
            assert!(!app_entity.read(cx).history_popup_open);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Outline Rust architecture"
            );

            // 3. Live `/` slash-command popup + Tab completion
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("/co".into(), true, window, cx);
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            assert!(window.find("jinrai-slash-popup").visible());
            assert!(app_entity.read(cx).slash_matches.len() >= 3);
            app_entity.update(cx, |app, cx| {
                assert!(app.accept_active_suggestion(window, cx));
            });
            assert!(
                app_entity
                    .read(cx)
                    .prompt_input
                    .read(cx)
                    .value()
                    .starts_with("/co")
            );

            // 4. Predictive gates Workspace docs on Doc column open & ComfyUI images on Diffusion ON
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("Check road".into(), true, window, cx);
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            assert_eq!(
                app_entity
                    .read(cx)
                    .ghost_suggestion
                    .as_ref()
                    .map(|g| g.full_text.as_str()),
                Some("Check roadmap.md")
            );
            // Closing Doc column immediately removes roadmap.md from ghost suggestions!
            window.click("toggle-doc", cx);
            assert_ne!(
                app_entity
                    .read(cx)
                    .ghost_suggestion
                    .as_ref()
                    .map(|g| g.source),
                Some(SuggestionSource::WorkspaceDoc)
            );

            // ComfyUI image appears when Diffusion is ON, disappears immediately when OFF
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("Compare moss_".into(), true, window, cx);
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            assert_eq!(
                app_entity
                    .read(cx)
                    .ghost_suggestion
                    .as_ref()
                    .map(|g| g.full_text.as_str()),
                Some("Compare moss_01.png")
            );
            window.click("toggle-diffusion", cx);
            assert!(app_entity.read(cx).ghost_suggestion.is_none());

            // 5. Prompt editor is multi-line and dragging prompt-resize-bar resizes it pixel-accurately!
            let bar_bounds = window.find("prompt-resize-bar").bounds();
            let wrap_h_before: f32 = window.find("jinrai-prompt-wrap").bounds().size.height.into();
            assert!(
                wrap_h_before >= 65.0,
                "prompt editor collapsed to single line: {wrap_h_before}px"
            );
            let h_before = app_entity.read(cx).prompt_height;
            let start_pt = bar_bounds.center();
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: start_pt,
                    modifiers: gpui_kit::Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            window.render_frame(cx);
            assert!(app_entity.read(cx).active_resize.is_some());
            let dragged_pt = Point::new(start_pt.x, start_pt.y - px(100.));
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                    position: dragged_pt,
                    pressed_button: Some(MouseButton::Left),
                    modifiers: gpui_kit::Modifiers::default(),
                }),
                cx,
            );
            window.render_frame(cx);
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                    button: MouseButton::Left,
                    position: dragged_pt,
                    modifiers: gpui_kit::Modifiers::default(),
                    click_count: 1,
                }),
                cx,
            );
            window.render_frame(cx);
            assert!(app_entity.read(cx).active_resize.is_none());
            assert!(
                (app_entity.read(cx).prompt_height - (h_before + 100.0)).abs() < 1.0,
                "prompt_height did not grow by 100px: before={h_before}, after={}",
                app_entity.read(cx).prompt_height
            );
            let wrap_h_after: f32 = window.find("jinrai-prompt-wrap").bounds().size.height.into();
            assert!(
                wrap_h_after > wrap_h_before + 80.0,
                "prompt editor height did not grow with resize: before={wrap_h_before}, after={wrap_h_after}"
            );
            assert!(
                app_entity
                    .read(cx)
                    .prompt_input
                    .read(cx)
                    .lsp()
                    .completion_provider
                    .is_some()
            );

            // 6. Phase 3B: Spellcheck toggle, Modal Vim bar, 2dd + undo, and Vim Help doc
            let spell_before = app_entity.read(cx).spell_enabled;
            window.click("rail-spell-btn", cx);
            assert_eq!(app_entity.read(cx).spell_enabled, !spell_before);
            window.click("rail-spell-btn", cx);
            assert_eq!(app_entity.read(cx).spell_enabled, spell_before);

            assert!(!app_entity.read(cx).vim_enabled);
            window.click("rail-vim-btn", cx);
            assert!(app_entity.read(cx).vim_enabled);
            assert!(window.find("jinrai-vim-bar").visible());

            // ? Vim Help opens vim-help.md in the Document Column
            window.click("vim-help-btn", cx);
            assert_eq!(app_entity.read(cx).help_modal, Some(HelpModalKind::Vim));
            assert!(window.find("jinrai-help-panel").visible());
            app_entity.update(cx, |app, cx| {
                app.close_overlays(window, cx);
            });
            assert!(app_entity.read(cx).help_modal.is_none());

            // Floating completions trigger (Ctrl+Space) works cleanly
            app_entity.update(cx, |app, cx| {
                app.open_floating_completions(window, cx);
            });
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn phase4_workspace_manager_inline_diff_and_file_editor(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_p4_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let ws_root = tmp_dir.join("planning");
        std::fs::create_dir_all(&ws_root).unwrap();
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
        store
            .create_session("Plan", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. Open floating Workspace modal (Alt+W), attach folder, create empty file, and tag into prompt
            window.click("workspace-btn", cx);
            assert!(window.find("jinrai-ws-panel").visible());
            app_entity.update(cx, |app, cx| {
                app.ws_dir_input.update(cx, |inp, cx| {
                    inp.set_value(ws_root.to_string_lossy().to_string(), window, cx)
                });
                app.attach_workspace_from_input(window, cx);
            });
            window.render_frame(cx);
            assert!(app_entity.read(cx).workspace_dir.is_some());
            // Selecting a workspace directory drops cleanly back to the main window
            assert!(!app_entity.read(cx).ws_panel_open);
            // Attaching an empty workspace empties and auto-closes the Document column
            assert!(!app_entity.read(cx).doc_col_open);
            assert!(app_entity.read(cx).doc_content.is_empty());

            // Reopen Workspace modal to create a new file
            window.click("workspace-btn", cx);
            assert!(window.find("jinrai-ws-panel").visible());
            app_entity.update(cx, |app, cx| {
                app.ws_new_name_input
                    .update(cx, |inp, cx| inp.set_value("notes/plan", window, cx));
            });
            window.click("ws-new-file-btn", cx);
            assert!(ws_root.join("notes/plan.md").is_file());
            assert_eq!(
                app_entity.read(cx).workspace_active_doc.as_deref(),
                Some("notes/plan.md")
            );
            // 1-click @ Tag inserts `notes/plan.md` into prompt, closes modal, and preloads in Column 2
            window.click("ws-file-tag-0", cx);
            assert!(!app_entity.read(cx).ws_panel_open);
            assert!(
                app_entity
                    .read(cx)
                    .prompt_input
                    .read(cx)
                    .value()
                    .contains("`notes/plan.md`")
            );

            // 2. Inline Approval / Diff workflow -> Approve writes to disk & returns to formatted doc
            app_entity.update(cx, |app, cx| {
                app.propose_or_apply_ws_write(
                    ProposedFileWrite {
                        rel_path: "notes/plan.md".into(),
                        new_content: "# Plan\n- Ship Phase 4\n".into(),
                    },
                    cx,
                );
            });
            window.render_frame(cx);
            assert!(window.find("jinrai-ws-approval-bar").visible());
            assert!(app_entity.read(cx).doc_content.contains("```diff"));
            window.click("ws-approve-btn", cx);
            assert!(app_entity.read(cx).pending_ws_approvals.is_empty());
            assert_eq!(
                std::fs::read_to_string(ws_root.join("notes/plan.md")).unwrap(),
                "# Plan\n- Ship Phase 4\n"
            );

            // 3. Prompt File-Editor mode: live preview, Save (:w), Commit (Ctrl+Enter), and Ctrl+L discard
            app_entity.update(cx, |app, cx| {
                app.prompt_input
                    .update(cx, |ed, cx| ed.set_value("My chat draft", window, cx));
            });
            window.click("ws-doc-edit-btn", cx);
            assert!(window.find("jinrai-ws-edit-bar").visible());
            app_entity.update(cx, |app, cx| {
                app.prompt_input.update(cx, |ed, cx| {
                    ed.set_value("# Plan\n- Ship Phase 4\n- Verified live\n", window, cx)
                });
                app.on_prompt_changed(cx);
            });
            assert!(app_entity.read(cx).doc_content.contains("Verified live"));
            // Save without exiting (:w)
            window.click("ws-edit-save-btn", cx);
            assert!(app_entity.read(cx).editing_ws_file.is_some());
            assert!(
                std::fs::read_to_string(ws_root.join("notes/plan.md"))
                    .unwrap()
                    .contains("Verified live")
            );
            // Commit & exit via Commit button (restores saved chat draft!)
            window.click("send-btn", cx);
            assert!(app_entity.read(cx).editing_ws_file.is_none());
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "My chat draft"
            );

            // Ctrl+L force-discards unsaved edits back to disk content
            window.click("ws-doc-edit-btn", cx);
            app_entity.update(cx, |app, cx| {
                app.prompt_input
                    .update(cx, |ed, cx| ed.set_value("GARBAGE", window, cx));
                app.clear_prompt_undoable(window, cx);
            });
            assert!(app_entity.read(cx).editing_ws_file.is_none());
            assert!(
                app_entity
                    .read(cx)
                    .doc_content
                    .contains("Verified live")
            );
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn phase5_comfy_modal_workflow_persistence_and_online_gates(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_p5_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let wf_dir = tmp_dir.join("comfy-workflows");
        std::fs::create_dir_all(&wf_dir).unwrap();
        let sample_wf = r#"{
            "30": { "inputs": { "aspect_ratio": "1:1 (Square)", "megapixels": 1, "multiple": 32 }, "class_type": "ResolutionSelector" },
            "174": { "inputs": { "seed": 42 }, "class_type": "SeedNode" },
            "18:4": { "inputs": { "text": "test", "clip": ["18:2", 0] }, "class_type": "CLIPTextEncode" },
            "18:6": { "inputs": { "width": ["30", 0], "height": ["30", 1] }, "class_type": "EmptyFlux2LatentImage" },
            "18:7": { "inputs": { "seed": ["174", 0], "steps": 4, "cfg": 1, "sampler_name": "euler", "scheduler": "simple", "positive": ["18:4", 0], "latent_image": ["18:6", 0] }, "class_type": "KSampler" }
        }"#;
        std::fs::write(wf_dir.join("moss-turbo.json"), sample_wf).unwrap();
        std::fs::write(wf_dir.join("moss-quality.json"), sample_wf).unwrap();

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
        let sess = store
            .create_session("Art", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .append_turn(
                &sess.id,
                "assistant",
                "Here is your caption:\n```prompt\nMist rising over pine ridges at dawn\n```",
                "",
                "gemma4:latest",
            )
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                let mut app =
                    JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx);
                app.comfy_workflows_dir = Some(wf_dir.clone());
                app.reload_comfy_workflows(cx);
                app
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. Open floating ComfyUI Settings modal via top-bar button: defaults show `<value> ✦` (not bare `✦`)
            window.click("comfy-btn", cx);
            assert!(window.find("jinrai-comfy-panel").visible());
            assert_eq!(
                app_entity
                    .read(cx)
                    .comfy_mp_select
                    .read(cx)
                    .selected_value()
                    .map(|s| s.as_ref()),
                Some("1.0 ✦")
            );
            assert_eq!(
                app_entity
                    .read(cx)
                    .comfy_steps_select
                    .read(cx)
                    .selected_value()
                    .map(|s| s.as_ref()),
                Some("4 ✦")
            );
            assert_eq!(
                app_entity
                    .read(cx)
                    .comfy_cfg_select
                    .read(cx)
                    .selected_value()
                    .map(|s| s.as_ref()),
                Some("1.0 ✦")
            );
            assert_eq!(
                app_entity
                    .read(cx)
                    .picker_display_label(PickerKind::ComfySampler)
                    .as_ref(),
                "euler ✦"
            );
            app_entity.update(cx, |app, cx| {
                app.comfy_url_input.update(cx, |inp, cx| {
                    inp.set_value("http://192.168.1.50:8188", window, cx);
                });
                // Select explicit "1.0" MP (index 3 in ["1.0 ✦", "0.5", "0.75", "1.0", ...]) and Batch "2" (index 1 in ["1", "2", "3", "4"])
                app.comfy_mp_select.update(cx, |sel, cx| {
                    sel.set_selected_index(Some(IndexPath::new(3)), window, cx);
                });
                app.comfy_batch_select.update(cx, |sel, cx| {
                    sel.set_selected_index(Some(IndexPath::new(1)), window, cx);
                });
            });
            window.click("comfy-save-close", cx);
            assert!(!app_entity.read(cx).comfy_modal_open);
            assert_eq!(
                app_entity.read(cx).config.comfyui.url,
                "http://192.168.1.50:8188"
            );
            assert_eq!(app_entity.read(cx).config.comfyui.megapixels, Some(1.0));
            assert_eq!(app_entity.read(cx).config.comfyui.batch_count, 2);

            // 2. /workflow switches and persists per-session ComfyUI workflow to SQLite
            app_entity.update(cx, |app, cx| {
                app.prompt_input
                    .update(cx, |ed, cx| ed.set_value("/workflow moss-quality", window, cx));
                app.send_prompt(window, cx);
            });
            assert_eq!(
                app_entity.read(cx).comfy_active_workflow.as_deref(),
                Some("moss-quality")
            );
            let persisted = app_entity
                .read(cx)
                .store
                .list_sessions()
                .unwrap()
                .into_iter()
                .find(|s| s.name == "Art")
                .unwrap();
            assert_eq!(persisted.comfy_workflow.as_deref(), Some("moss-quality"));

            // 3. Private-by-default gates block /web, /pic, /comfy, /render when toggles are OFF
            app_entity.update(cx, |app, cx| {
                app.prompt_input
                    .update(cx, |ed, cx| ed.set_value("/web rust gpui", window, cx));
                app.send_prompt(window, cx);
            });
            assert!(app_entity.read(cx).status_text.contains("Enable Online"));
            assert!(!app_entity.read(cx).busy);

            app_entity.update(cx, |app, cx| {
                app.prompt_input
                    .update(cx, |ed, cx| ed.set_value("/pic snow leopard", window, cx));
                app.send_prompt(window, cx);
            });
            assert!(app_entity.read(cx).status_text.contains("Enable Online"));
            assert!(!app_entity.read(cx).busy);

            app_entity.update(cx, |app, cx| {
                app.prompt_input
                    .update(cx, |ed, cx| ed.set_value("/render 2mp", window, cx));
                app.send_prompt(window, cx);
            });
            assert!(app_entity.read(cx).status_text.contains("Enable Diffusion"));
            assert!(!app_entity.read(cx).busy);

            // 4. /copy prefers latest ```prompt card
            app_entity.update(cx, |app, cx| {
                app.prompt_input
                    .update(cx, |ed, cx| ed.set_value("/copy", window, cx));
                app.send_prompt(window, cx);
            });
            assert!(app_entity.read(cx).status_text.contains("snippet"));
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn phase6_theme_accent_skills_and_help_modals(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_jinrai_theme(true, false, 14.0, None, cx);
            // Verify dark mode primary button is a colored accent (not stark white!)
            let theme = cx.theme();
            assert!(theme.colors.button_primary.s > 0.25);
            assert!(theme.colors.button_primary.l < 0.85);
            // Verify muted_foreground is bright enough so 0.5-opacity Fish ghost text is legible
            assert!(theme.colors.muted_foreground.l > 0.55);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_p6_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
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
        store
            .create_session("Main", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .create_session("Second", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. Floating Shortcuts modal (Ctrl+/) does not clobber Document column
            window.click("brand-shortcuts", cx);
            assert_eq!(
                app_entity.read(cx).help_modal,
                Some(HelpModalKind::Shortcuts)
            );
            assert!(window.find("jinrai-help-panel").visible());
            window.click("help-modal-close", cx);
            assert!(app_entity.read(cx).help_modal.is_none());

            // 2. Floating Skills modal (Alt+K) opens cleanly and dismisses on Esc
            app_entity.update(cx, |app, cx| {
                app.toggle_skills_modal(cx);
            });
            window.render_frame(cx);
            assert!(window.find("jinrai-skills-panel").visible());
            app_entity.update(cx, |app, cx| {
                app.close_overlays(window, cx);
            });
            assert!(!app_entity.read(cx).skills_modal_open);

            // 3. Session cycling (Ctrl+Shift+] / Ctrl+Shift+[) + Zoom + Theme toggle
            let initial_name = app_entity.read(cx).active_session_name();
            window.press("ctrl-shift-]", cx);
            window.render_frame(cx);
            assert_ne!(app_entity.read(cx).active_session_name(), initial_name);
            window.press("ctrl-shift-[", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_session_name(), initial_name);

            app_entity.update(cx, |app, cx| {
                app.adjust_font_size(Some(2.0), window, cx);
            });
            assert_eq!(app_entity.read(cx).config.ui.font_size, 16.0);
            app_entity.update(cx, |app, cx| {
                app.adjust_font_size(None, window, cx);
            });
            assert_eq!(app_entity.read(cx).config.ui.font_size, 14.0);

            window.click("toggle-theme", cx);
            assert!(!app_entity.read(cx).dark_mode);
            window.click("toggle-theme", cx);
            assert!(app_entity.read(cx).dark_mode);

            // 4. Direct action buttons left of Send appear when Diffusion / Online are enabled
            app_entity.update(cx, |app, cx| {
                app.toggle_diffusion(cx);
                app.toggle_online(cx);
            });
            window.render_frame(cx);
            assert!(window.find("direct-comfy-btn").visible());
            assert!(window.find("direct-search-btn").visible());

            // 5. Vim mode paints real solid block cursor in Normal, bar in Insert, and Escape restores block
            app_entity.update(cx, |app, cx| {
                app.prompt_input.update(cx, |ed, cx| {
                    ed.set_value("hello world", window, cx);
                    ed.focus(window, cx);
                });
                app.toggle_vim_mode(window, cx);
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).vim.mode, VimMode::Normal);
            assert!(window.find("jinrai-vim-block-cursor").visible());
            // Line numbers are active in Vim mode (shifting caret X right for the gutter)
            let vim_caret_x: f32 = app_entity
                .read(cx)
                .prompt_input
                .read(cx)
                .cursor_layout()
                .map(|(b, _)| b.origin.x.into())
                .unwrap_or(0.0);

            app_entity.update(cx, |app, cx| {
                app.vim.mode = VimMode::Insert;
                app.sync_vim_cursor(cx);
                cx.notify();
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).vim.mode, VimMode::Insert);

            // Escape exits Insert -> Normal and restores block cursor!
            app_entity.update(cx, |app, cx| {
                app.close_overlays(window, cx);
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).vim.mode, VimMode::Normal);
            assert!(window.find("jinrai-vim-block-cursor").visible());
            app_entity.update(cx, |app, cx| {
                app.toggle_vim_mode(window, cx);
            });
            window.render_frame(cx);
            let non_vim_caret_x: f32 = app_entity
                .read(cx)
                .prompt_input
                .read(cx)
                .cursor_layout()
                .map(|(b, _)| b.origin.x.into())
                .unwrap_or(0.0);
            assert!(
                vim_caret_x > non_vim_caret_x + 15.0,
                "Vim mode line-number gutter must offset prompt text right (vim_x={vim_caret_x}, non_vim_x={non_vim_caret_x})"
            );

            // 5b. Wide interactive floating Predictive popup (Ctrl+Space): arrow selection + click insert
            app_entity.update(cx, |app, cx| {
                app.prompt_history.push("Explain Rust lifetimes in detail".into());
                app.prompt_history.push("Explain GPUI rendering pipeline".into());
                app.set_prompt_text_at_end("Exp".into(), true, window, cx);
                app.open_floating_completions(window, cx);
            });
            window.render_frame(cx);
            assert!(window.find("jinrai-predictive-popup").visible());
            assert!(app_entity.read(cx).predictive_items.len() >= 2);
            // Click second item directly to verify mouse selection works cleanly
            window.click("pred-hit-1", cx);
            assert!(!app_entity.read(cx).predictive_popup_open);
            assert!(
                app_entity
                    .read(cx)
                    .prompt_input
                    .read(cx)
                    .value()
                    .starts_with("Explain ")
            );

            // 6. Per-entry [prompt] / [<model>] headers + in-place Edit & Delete confirmation modal
            let u1_id = app_entity.update(cx, |app, cx| {
                let sid = app.active_session_id.clone();
                let u1 = app.store.append_turn(&sid, "user", "First prompt", "", "").unwrap();
                let _a1 = app
                    .store
                    .append_turn(&sid, "assistant", "First reply", "", "gemma4:latest")
                    .unwrap();
                let _u2 = app.store.append_turn(&sid, "user", "Second prompt", "", "").unwrap();
                let _a2 = app
                    .store
                    .append_turn(&sid, "assistant", "Second reply", "", "gemma4:latest")
                    .unwrap();
                app.turns = app.store.list_turns(&sid).unwrap();
                app.sync_results_views(Some(window), cx);
                u1.id
            });
            let md = app_entity.read(cx).cached_transcript_raw.clone();
            assert!(md.contains("`[prompt]`"));
            assert!(md.contains("`[gemma4:latest]`"));
            assert!(!md.contains("### You"));
            assert!(md.contains(&format!("jinrai://edit-turn/{u1_id}")));
            assert!(md.contains(&format!("jinrai://delete-turn/{u1_id}")));

            // Clicking Edit link loads Entry #1 into Prompt; in-place reply replacement keeps Entry #2 intact
            app_entity.update(cx, |app, cx| {
                app.handle_markdown_link_click(&format!("jinrai://edit-turn/{u1_id}"), window, cx);
            });
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "First prompt"
            );
            app_entity.update(cx, |app, _cx| {
                let sid = app.active_session_id.clone();
                app.store.update_turn_content(&u1_id, "Edited first").unwrap();
                app.store
                    .replace_assistant_reply_for_user_turn(
                        &sid,
                        &u1_id,
                        "Updated first reply",
                        "",
                        "gemma4:latest",
                    )
                    .unwrap();
                app.turns = app.store.list_turns(&sid).unwrap();
                app.editing_turn = None;
            });
            assert_eq!(app_entity.read(cx).turns.len(), 4);
            assert_eq!(app_entity.read(cx).turns[1].content, "Updated first reply");
            assert_eq!(app_entity.read(cx).turns[2].content, "Second prompt");

            // Clicking Delete link opens confirmation modal and deletes ONLY Entry #1 pair!
            app_entity.update(cx, |app, cx| {
                app.handle_markdown_link_click(&format!("jinrai://delete-turn/{u1_id}"), window, cx);
            });
            window.render_frame(cx);
            assert!(window.find("jinrai-del-turn-panel").visible());
            window.click("del-turn-confirm", cx);
            assert_eq!(app_entity.read(cx).turns.len(), 2);
            assert_eq!(app_entity.read(cx).turns[0].content, "Second prompt");
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn popups_keyboard_navigation_delete_session_modal_and_comfy_dropdowns(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_jinrai_theme(true, false, 14.0, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_ux_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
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
        let s1 = store
            .create_session("Alpha", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .create_session("Beta", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .append_turn(&s1.id, "user", "Explain Rust ownership rules", "", "")
            .unwrap();
        store
            .append_turn(&s1.id, "assistant", "Ownership ensures memory safety.", "", "gemma4:latest")
            .unwrap();
        store
            .append_turn(&s1.id, "user", "Explain GPUI action dispatch", "", "")
            .unwrap();
        store
            .append_turn(&s1.id, "assistant", "Actions bubble through focus.", "", "gemma4:latest")
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. Delete Session MUST go through the confirmation modal (Cancel keeps, Confirm deletes)
            let initial_sessions = app_entity.read(cx).sessions.len();
            assert_eq!(initial_sessions, 2);
            window.click("del-session", cx);
            assert!(window.find("jinrai-del-session-panel").visible());
            window.click("del-session-cancel", cx);
            assert!(app_entity.read(cx).pending_delete_session.is_none());
            assert_eq!(app_entity.read(cx).sessions.len(), 2);

            // Switch to Beta so we keep Alpha (with turns) for popup tests, then delete Beta via modal
            app_entity.update(cx, |app, cx| {
                let beta_id = app
                    .sessions
                    .iter()
                    .find(|s| s.name == "Beta")
                    .unwrap()
                    .id
                    .clone();
                app.select_session(beta_id, window, cx);
            });
            window.render_frame(cx);
            window.click("del-session", cx);
            assert!(window.find("jinrai-del-session-panel").visible());
            window.click("del-session-confirm", cx);
            assert_eq!(app_entity.read(cx).sessions.len(), 1);
            assert_eq!(app_entity.read(cx).active_session_name(), "Alpha");

            // 2. History popup (Ctrl+R): REAL key presses (down / up / enter) work while history_search_input has focus!
            app_entity.update(cx, |app, cx| {
                app.open_history_search(window, cx);
            });
            window.render_frame(cx);
            assert!(window.find("jinrai-history-popup").visible());
            // History popup sits directly above the prompt textarea itself (not above the outer frame/toggles)
            let hist_bottom: f32 = window.find("jinrai-history-popup").bounds().bottom().into();
            let wrap_top: f32 = window.find("jinrai-prompt-wrap").bounds().top().into();
            assert!(
                (wrap_top - hist_bottom).abs() <= 10.0,
                "expected history popup directly above prompt textarea: hist_bottom={hist_bottom}, wrap_top={wrap_top}"
            );
            assert_eq!(app_entity.read(cx).history_selected_idx, 0);
            assert_eq!(app_entity.read(cx).history_matches.len(), 2);
            window.press("down", cx);
            assert_eq!(app_entity.read(cx).history_selected_idx, 1);
            window.press("up", cx);
            assert_eq!(app_entity.read(cx).history_selected_idx, 0);
            window.press("down", cx);
            window.press("enter", cx);
            assert!(!app_entity.read(cx).history_popup_open);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Explain Rust ownership rules"
            );

            // 3. Predictive popup (Ctrl+Space): REAL key presses (down / tab) work while Editor has focus!
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("Exp".into(), true, window, cx);
                app.open_floating_completions(window, cx);
            });
            window.render_frame(cx);
            assert!(window.find("jinrai-predictive-popup").visible());
            assert!(app_entity.read(cx).predictive_items.len() >= 2);
            assert_eq!(app_entity.read(cx).predictive_selected_idx, 0);
            window.press("down", cx);
            assert_eq!(app_entity.read(cx).predictive_selected_idx, 1);
            let expected_second = app_entity.read(cx).predictive_items[1].full_text.clone();
            window.press("tab", cx);
            assert!(!app_entity.read(cx).predictive_popup_open);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                expected_second
            );

            // 4. Slash popup (/): REAL key presses (down / escape) work while Editor has focus!
            app_entity.update(cx, |app, cx| {
                app.prompt_input.update(cx, |ed, cx| {
                    ed.set_value("/c", window, cx);
                    ed.focus(window, cx);
                });
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            assert!(window.find("jinrai-slash-popup").visible());
            assert!(app_entity.read(cx).slash_matches.len() >= 2);
            window.press("down", cx);
            assert_eq!(app_entity.read(cx).slash_selected_idx, 1);
            window.press("escape", cx);
            assert!(app_entity.read(cx).slash_matches.is_empty());

            // 5. Real Escape key press exits Vim Insert -> Normal!
            app_entity.update(cx, |app, cx| {
                app.prompt_input.update(cx, |ed, cx| {
                    ed.set_value("hello", window, cx);
                    ed.focus(window, cx);
                });
                app.toggle_vim_mode(window, cx);
                app.vim.mode = VimMode::Insert;
                app.sync_vim_cursor(cx);
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).vim.mode, VimMode::Insert);
            window.press("escape", cx);
            assert_eq!(app_entity.read(cx).vim.mode, VimMode::Normal);
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn per_session_panel_layout_and_visibility_persistence(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_jinrai_theme(true, false, 14.0, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_panels_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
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
        let s1 = store
            .create_session("Alpha", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        let s2 = store
            .create_session("Beta", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(rt.clone(), cfg.clone(), Some(cfg_path.clone()), store, false, window, cx)
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // Customize Alpha: hide sidebar, open doc col, custom sizes
            app_entity.update(cx, |app, cx| {
                assert_eq!(app.active_session_id, s1.id);
                app.sidebar_open = false;
                app.sidebar_width = 185.0;
                app.doc_col_open = true;
                app.doc_width = 580.0;
                app.prompt_height = 310.0;
                app.persist_session_layout();
                cx.notify();
            });
            window.render_frame(cx);

            // Switch to Beta: Beta should STILL have clean default visibility & sizes (not Alpha's!)
            app_entity.update(cx, |app, cx| {
                app.select_session(s2.id.clone(), window, cx);
            });
            window.render_frame(cx);
            {
                let app = app_entity.read(cx);
                assert!(app.sidebar_open);
                assert!(!app.doc_col_open);
                assert!((app.prompt_height - cfg.ui.prompt_height).abs() < 1.0);
            }

            // Give Beta its own distinct layout AND a saved workspace doc while Document panel stays HIDDEN!
            let beta_ws = tmp_dir.join("beta_ws");
            std::fs::create_dir_all(&beta_ws).unwrap();
            std::fs::write(beta_ws.join("notes.md"), "# Beta Notes\nHidden by default.").unwrap();
            app_entity.update(cx, |app, cx| {
                app.workspace_dir = Some(beta_ws.clone());
                app.workspace_active_doc = Some("notes.md".into());
                app.sidebar_open = true;
                app.sidebar_width = 320.0;
                app.doc_col_open = false;
                app.doc_width = 390.0;
                app.prompt_height = 160.0;
                app.persist_active_workspace();
                app.persist_session_layout();
                cx.notify();
            });

            // Switch back to Alpha: Alpha's exact visibility & sizes are restored!
            app_entity.update(cx, |app, cx| {
                app.select_session(s1.id.clone(), window, cx);
            });
            window.render_frame(cx);
            {
                let app = app_entity.read(cx);
                assert!(!app.sidebar_open);
                assert!((app.sidebar_width - 185.0).abs() < 0.5);
                assert!(app.doc_col_open);
                assert!((app.doc_width - 580.0).abs() < 0.5);
                assert!((app.prompt_height - 310.0).abs() < 0.5);
            }
        })
        .unwrap();

        // Simulate full app restart by reopening SQLite and instantiating JinraiApp fresh
        let reopened_store = JinraiStore::open(&db_path).unwrap();
        let reopened_cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        let mut app2: Option<Entity<JinraiApp>> = None;
        let win2 = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(rt, reopened_cfg, Some(cfg_path.clone()), reopened_store, false, window, cx)
            });
            app2 = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app2 = app2.unwrap();

        cx.update_window(win2.into(), |_, window, cx| {
            window.render_frame(cx);
            // Alpha loads first with its persisted layout
            {
                let app = app2.read(cx);
                assert_eq!(app.active_session_id, s1.id);
                assert!(!app.sidebar_open);
                assert!((app.sidebar_width - 185.0).abs() < 0.5);
                assert!(app.doc_col_open);
                assert!((app.doc_width - 580.0).abs() < 0.5);
                assert!((app.prompt_height - 310.0).abs() < 0.5);
            }
            // Switch to Beta -> Beta's persisted layout loads intact AND doc panel stays HIDDEN even with saved workspace doc!
            app2.update(cx, |app, cx| {
                app.select_session(s2.id.clone(), window, cx);
            });
            window.render_frame(cx);
            {
                let app = app2.read(cx);
                assert!(app.sidebar_open);
                assert!((app.sidebar_width - 320.0).abs() < 0.5);
                assert!(!app.doc_col_open);
                assert_eq!(app.doc_title.as_ref(), "notes.md");
                assert!((app.doc_width - 390.0).abs() < 0.5);
                assert!((app.prompt_height - 160.0).abs() < 0.5);
            }
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn predictive_right_arrow_cursor_position_spelling_and_strict_filtering(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_jinrai_theme(true, false, 14.0, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_pred_ux_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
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
        let s = store
            .create_session("Main", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .append_turn(&s.id, "user", "Explain Rust borrowing rules", "", "")
            .unwrap();
        store
            .append_turn(&s.id, "assistant", "Borrowing prevents races.", "", "gemma4:latest")
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                let mut app =
                    JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx);
                app.doc_col_open = true;
                app.cached_workspace_docs = vec!["roadmap.md".into(), "notes/spec.md".into()];
                app
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. Right arrow in Insert mode completes Fish ghost text AND keeps cursor at END (never jumps to 0!)
            app_entity.update(cx, |app, cx| {
                app.vim_enabled = true;
                app.vim.mode = VimMode::Insert;
                app.set_prompt_text_at_end("Expl".into(), true, window, cx);
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            assert!(app_entity.read(cx).ghost_suggestion.is_some());
            window.press("right", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Explain Rust borrowing rules"
            );
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).cursor(),
                "Explain Rust borrowing rules".len()
            );
            // Typing right after Right-arrow completion appends at the end, NEVER at index 0!
            window.input("!", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Explain Rust borrowing rules!"
            );

            // 2. Empty prompt or trailing space MUST NOT dump unfiltered filenames/words in Predictive popup
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("".into(), true, window, cx);
                app.open_floating_completions(window, cx);
            });
            assert!(!app_entity.read(cx).predictive_popup_open);
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("Hello ".into(), true, window, cx);
                app.open_floating_completions(window, cx);
            });
            assert!(!app_entity.read(cx).predictive_popup_open);

            // 3. Spelling corrections appear in cursor-anchored Predictive popup & replace ONLY that word!
            let has_dict = app_entity
                .read(cx)
                .spell_checker
                .lock()
                .map(|c| c.has_dictionary())
                .unwrap_or(false);
            if has_dict {
                app_entity.update(cx, |app, cx| {
                    app.spell_enabled = true;
                    app.set_prompt_text_at(
                        "Please recieve this".into(),
                        "Please recieve".len(),
                        true,
                        window,
                        cx,
                    );
                    app.open_floating_completions(window, cx);
                });
                window.render_frame(cx);
                assert!(window.find("jinrai-predictive-popup").visible());
                let items = app_entity.read(cx).predictive_items.clone();
                assert!(
                    items
                        .iter()
                        .any(|i| i.source == SuggestionSource::Spelling && i.label == "receive"),
                    "expected [spell] 'receive' in predictive items: {items:?}"
                );
                let rec_idx = items
                    .iter()
                    .position(|i| i.source == SuggestionSource::Spelling && i.label == "receive")
                    .unwrap();
                app_entity.update(cx, |app, cx| {
                    app.accept_predictive_item(rec_idx, window, cx);
                });
                assert_eq!(
                    app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                    "Please receive this"
                );
                assert_eq!(
                    app_entity.read(cx).prompt_input.read(cx).cursor(),
                    "Please receive".len()
                );
            }

            // 4. Blank prompt: Arrow Up & Down navigate prompt history until edited!
            app_entity.update(cx, |app, cx| {
                app.prompt_history = vec![
                    "First historical prompt".into(),
                    "Second historical prompt".into(),
                ];
                app.history_cursor = None;
                app.set_prompt_text_at_end("".into(), true, window, cx);
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            window.press("up", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Second historical prompt"
            );
            window.press("up", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "First historical prompt"
            );
            window.press("down", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Second historical prompt"
            );
            window.press("down", cx);
            assert_eq!(app_entity.read(cx).prompt_input.read(cx).value().as_ref(), "");
            // Down from blank does nothing (only Up starts history navigation)
            window.press("down", cx);
            assert_eq!(app_entity.read(cx).prompt_input.read(cx).value().as_ref(), "");
            assert!(app_entity.read(cx).history_cursor.is_none());
            // Up starts history again; editing the recalled prompt exits history cycling mode
            window.press("up", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Second historical prompt"
            );
            window.input(" edited", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Second historical prompt edited"
            );
            assert!(!app_entity.read(cx).can_arrow_navigate_history(cx));
            window.press("up", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Second historical prompt edited"
            );
        })
        .unwrap();
        cx.update(|cx| {
            assert!(app_entity.read(cx).history_cursor.is_none());
        });

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn edit_entry_reexecutes_comfy_in_place_and_updates_llm_context(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_jinrai_theme(true, false, 14.0, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_edit_reexec_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let wf_dir = tmp_dir.join("comfy-workflows");
        std::fs::create_dir_all(&wf_dir).unwrap();
        let sample_wf = r#"{
            "30": { "inputs": { "aspect_ratio": "1:1 (Square)", "megapixels": 1, "multiple": 32 }, "class_type": "ResolutionSelector" },
            "174": { "inputs": { "seed": 42 }, "class_type": "SeedNode" },
            "18:4": { "inputs": { "text": "test", "clip": ["18:2", 0] }, "class_type": "CLIPTextEncode" },
            "18:6": { "inputs": { "width": ["30", 0], "height": ["30", 1] }, "class_type": "EmptyFlux2LatentImage" },
            "18:7": { "inputs": { "seed": ["174", 0], "steps": 4, "cfg": 1, "sampler_name": "euler", "scheduler": "simple", "positive": ["18:4", 0], "latent_image": ["18:6", 0] }, "class_type": "KSampler" }
        }"#;
        std::fs::write(wf_dir.join("moss-turbo.json"), sample_wf).unwrap();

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
        let sess = store
            .create_session("MOSS", DEFAULT_OLLAMA_URL, "")
            .unwrap();
        // Entry #1: raw-text ComfyUI render (like migrated MOSS turns)
        let u1 = store
            .append_turn(&sess.id, "user", "Wide shot of a misty cedar lake", "", "")
            .unwrap();
        store
            .append_turn(
                &sess.id,
                "assistant",
                "![old1](file:///tmp/old1.png)",
                "",
                "ComfyUI (moss-turbo)",
            )
            .unwrap();
        // Entry #2: /comfy direct command
        let u2 = store
            .append_turn(&sess.id, "user", "/comfy Red maple leaves in rain", "", "")
            .unwrap();
        store
            .append_turn(
                &sess.id,
                "assistant",
                "![old2](file:///tmp/old2.png)",
                "",
                "ComfyUI (moss-turbo)",
            )
            .unwrap();
        // Entry #3: trailing turn to verify in-place updates never touch later turns
        store
            .append_turn(&sess.id, "user", "Later chat prompt", "", "")
            .unwrap();
        store
            .append_turn(&sess.id, "assistant", "Later chat reply", "", "gemma4:latest")
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                let mut app =
                    JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx);
                app.comfy_workflows_dir = Some(wf_dir.clone());
                app.reload_comfy_workflows(cx);
                app.config.comfyui.url = "http://127.0.0.1:1".into(); // unreachable fast-fail
                app
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. Edit Entry #1 (raw-text ComfyUI entry): recognized as ComfyUI, blocked when Diffusion is OFF
            app_entity.update(cx, |app, cx| {
                app.start_edit_turn_by_id(&u1.id, window, cx);
            });
            assert!(app_entity.read(cx).status_text.contains("ComfyUI Entry #1"));
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("Wide shot of a golden autumn lake".into(), true, window, cx);
                app.send_prompt(window, cx);
            });
            // Must NOT route to Ollama — Diffusion gate triggers and preserves editing_turn!
            assert!(app_entity.read(cx).status_text.contains("Enable Diffusion"));
            assert!(app_entity.read(cx).editing_turn.is_some());
            assert_eq!(app_entity.read(cx).turns.len(), 6);

            // 2. Enable Diffusion & re-run Entry #1 with Ctrl+Enter (send_prompt) even with empty Ollama model!
            app_entity.update(cx, |app, cx| {
                app.diffusion_enabled = true;
                app.send_prompt(window, cx);
            });
            // User turn #1 updated IN PLACE (still 6 turns, no duplicate appended!), routed straight to ComfyUI
            assert!(app_entity.read(cx).editing_turn.is_none());
            assert_eq!(app_entity.read(cx).turns.len(), 6);
            assert_eq!(
                app_entity.read(cx).turns[0].content,
                "Wide shot of a golden autumn lake"
            );
            assert!(app_entity.read(cx).status_text.contains("ComfyUI"));
            assert_eq!(app_entity.read(cx).turns[4].content, "Later chat prompt");

            // Cancel busy state from unreachable test ComfyUI port so we can test Entry #2 (/comfy)
            app_entity.update(cx, |app, cx| {
                app.stop_generation(cx);
                app.busy = false;
            });

            // 3. Edit Entry #2 (/comfy ...) and submit with Ctrl+Enter -> updates Entry #2 IN PLACE & routes to ComfyUI!
            app_entity.update(cx, |app, cx| {
                app.start_edit_turn_by_id(&u2.id, window, cx);
                app.set_prompt_text_at_end(
                    "/comfy Crimson maple leaves on wet stone".into(),
                    true,
                    window,
                    cx,
                );
                app.send_prompt(window, cx);
            });
            assert!(app_entity.read(cx).editing_turn.is_none());
            assert_eq!(app_entity.read(cx).turns.len(), 6);
            assert_eq!(
                app_entity.read(cx).turns[2].content,
                "/comfy Crimson maple leaves on wet stone"
            );
            assert!(app_entity.read(cx).status_text.contains("ComfyUI"));

            // Verify in-place replacement of ComfyUI assistant turn preserves Entry #1 and Entry #3 intact
            app_entity.update(cx, |app, _cx| {
                let sid = app.active_session_id.clone();
                app.store
                    .replace_assistant_reply_for_user_turn(
                        &sid,
                        &u2.id,
                        "![new2](file:///tmp/new2.png)",
                        "",
                        "ComfyUI (moss-turbo)",
                    )
                    .unwrap();
                app.turns = app.store.list_turns(&sid).unwrap();
            });
            assert_eq!(app_entity.read(cx).turns.len(), 6);
            assert_eq!(app_entity.read(cx).turns[1].content, "![old1](file:///tmp/old1.png)");
            assert_eq!(app_entity.read(cx).turns[3].content, "![new2](file:///tmp/new2.png)");
            assert_eq!(app_entity.read(cx).turns[5].content, "Later chat reply");
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn session_assets_predict_and_natural_asset_update_commands(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_jinrai_theme(true, false, 14.0, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_assets_pred_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let ws_dir = tmp_dir.join("ws");
        std::fs::create_dir_all(&ws_dir).unwrap();
        std::fs::write(ws_dir.join("roadmap.md"), "# Old Title\nBody").unwrap();
        std::fs::write(ws_dir.join("notes.md"), "# Notes\nDetails").unwrap();

        let wf_dir = tmp_dir.join("comfy-workflows");
        std::fs::create_dir_all(&wf_dir).unwrap();
        let sample_wf = r#"{
            "30": { "inputs": { "aspect_ratio": "1:1 (Square)", "megapixels": 1, "multiple": 32 }, "class_type": "ResolutionSelector" },
            "174": { "inputs": { "seed": 42 }, "class_type": "SeedNode" },
            "18:4": { "inputs": { "text": "test", "clip": ["18:2", 0] }, "class_type": "CLIPTextEncode" },
            "18:6": { "inputs": { "width": ["30", 0], "height": ["30", 1] }, "class_type": "EmptyFlux2LatentImage" },
            "18:7": { "inputs": { "seed": ["174", 0], "steps": 4, "cfg": 1, "sampler_name": "euler", "scheduler": "simple", "positive": ["18:4", 0], "latent_image": ["18:6", 0] }, "class_type": "KSampler" }
        }"#;
        std::fs::write(wf_dir.join("moss-turbo.json"), sample_wf).unwrap();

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
        let sess = store
            .create_session("MOSS", DEFAULT_OLLAMA_URL, "")
            .unwrap();
        store
            .append_turn(&sess.id, "user", "A quiet pine forest", "", "")
            .unwrap();
        store
            .append_turn(
                &sess.id,
                "assistant",
                "[![moss-turbo](file:///tmp/moss-turbo_20261217_091533_01.png)](file:///tmp/moss-turbo_20261217_091533_01.png)",
                "",
                "ComfyUI (moss-turbo)",
            )
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                let mut app =
                    JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx);
                app.workspace_dir = Some(ws_dir.clone());
                app.doc_col_open = true;
                app.diffusion_enabled = true;
                app.comfy_workflows_dir = Some(wf_dir.clone());
                app.reload_comfy_workflows(cx);
                app.refresh_workspace_files();
                app.refresh_predictive_sources();
                app.config.comfyui.url = "http://127.0.0.1:1".into();
                app
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. "Update the title in " -> Ctrl+Space lists workspace docs; typing "road" + Right completes roadmap.md!
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("Update the title in ".into(), true, window, cx);
                app.open_floating_completions(window, cx);
            });
            assert!(app_entity.read(cx).predictive_popup_open);
            assert!(
                app_entity
                    .read(cx)
                    .predictive_items
                    .iter()
                    .any(|i| i.source == SuggestionSource::WorkspaceDoc && i.label == "roadmap.md")
            );
            app_entity.update(cx, |app, cx| {
                app.predictive_popup_open = false;
                app.set_prompt_text_at_end("Update the title in road".into(), true, window, cx);
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            window.press("right", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Update the title in roadmap.md"
            );
            // Named workspace file detection + write intent works cleanly for "Update the title in roadmap.md to new title."
            assert_eq!(
                find_mentioned_workspace_file(
                    "Update the title in roadmap.md to new title.",
                    &app_entity.read(cx).workspace_files
                )
                .as_deref(),
                Some("roadmap.md")
            );
            assert!(detect_workspace_write_intent(
                "Update the title in roadmap.md to new title.",
                true,
                Some("notes.md")
            ));

            // 2. "Update the prompt for " -> Ctrl+Space lists session images from turns; typing "moss" + Right completes filename!
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("Update the prompt for ".into(), true, window, cx);
                app.open_floating_completions(window, cx);
            });
            assert!(app_entity.read(cx).predictive_popup_open);
            assert!(app_entity.read(cx).predictive_items.iter().any(|i| {
                i.source == SuggestionSource::ComfyImage
                    && i.label == "moss-turbo_20261217_091533_01.png"
            }));
            app_entity.update(cx, |app, cx| {
                app.predictive_popup_open = false;
                app.set_prompt_text_at_end("Update the prompt for moss".into(), true, window, cx);
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            window.press("right", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "Update the prompt for moss-turbo_20261217_091533_01.png"
            );

            // 3. Submitting "Update the prompt for <image_name> to tree in the clouds." updates that turn IN PLACE & calls ComfyUI!
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end(
                    "Update the prompt for moss-turbo_20261217_091533_01.png to tree in the clouds."
                        .into(),
                    true,
                    window,
                    cx,
                );
                app.send_prompt(window, cx);
            });
            assert_eq!(app_entity.read(cx).turns.len(), 2);
            assert_eq!(app_entity.read(cx).turns[0].content, "tree in the clouds.");
            assert!(app_entity.read(cx).status_text.contains("ComfyUI"));
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn unified_searchable_pickers_and_global_search_keyboard_nav(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_jinrai_theme(true, false, 14.0, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_pickers_{}", std::process::id()));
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
        let alpha = store
            .create_session("Alpha", DEFAULT_OLLAMA_URL, "gemma4:26b")
            .unwrap();
        let beta = store
            .create_session("Beta", DEFAULT_OLLAMA_URL, "gemma4:26b")
            .unwrap();
        let moss = store
            .create_session("MOSS", DEFAULT_OLLAMA_URL, "gemma4:26b")
            .unwrap();
        store
            .append_turn(&alpha.id, "user", "aurora over alpine lake", "", "")
            .unwrap();
        store
            .append_turn(&beta.id, "user", "aurora neon city skyline", "", "")
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
            let view = cx.new(|cx| {
                let mut app = JinraiApp::new(
                    rt.clone(),
                    cfg.clone(),
                    Some(cfg_path.clone()),
                    store,
                    false,
                    window,
                    cx,
                );
                app.models = vec![
                    OllamaModelInfo {
                        name: "gemma4:26b".into(),
                        size_bytes: 0,
                        parameter_size: None,
                        quantization_level: None,
                    },
                    OllamaModelInfo {
                        name: "qwen3:32b".into(),
                        size_bytes: 0,
                        parameter_size: None,
                        quantization_level: None,
                    },
                    OllamaModelInfo {
                        name: "llama3.3:70b".into(),
                        size_bytes: 0,
                        parameter_size: None,
                        quantization_level: None,
                    },
                ];
                app
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            app_entity.update(cx, |app, cx| {
                app.select_session(alpha.id.clone(), window, cx);
                app.prompt_input.update(cx, |ed, cx| ed.focus(window, cx));
            });
            window.render_frame(cx);
        })
        .unwrap();

        // 1. Alt+S opens Session picker immediately, steals focus, and ↑/↓ navigate Sessions
        // WITHOUT leaking into blank-prompt history cycling!
        let start_idx = cx
            .update_window(window_handle.into(), |_, window, cx| {
                window.press("alt-s", cx);
                window.render_frame(cx);
                assert_eq!(app_entity.read(cx).active_picker, Some(PickerKind::Session));
                assert!(window.find("jinrai-picker-popup").visible());
                let start_idx = app_entity.read(cx).picker_selected_idx;
                window.press("down", cx);
                assert_eq!(
                    app_entity.read(cx).picker_selected_idx,
                    (start_idx + 1) % 3
                );
                window.press("up", cx);
                assert_eq!(app_entity.read(cx).picker_selected_idx, start_idx);
                assert!(
                    app_entity.read(cx).prompt_input.read(cx).value().is_empty(),
                    "Up/Down in Session picker must never leak into blank-prompt history!"
                );
                assert!(app_entity.read(cx).history_cursor.is_none());
                // Type filter into Session picker (focus belongs exclusively to picker_search_input!)
                window.input("mo", cx);
                start_idx
            })
            .unwrap();
        let _ = start_idx;

        // After the keystroke event flushes effects, picker_filtered is narrowed to ["MOSS"] and Prompt is untouched.
        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).picker_filtered,
                vec![SharedString::from("MOSS")]
            );
            assert!(app_entity.read(cx).prompt_input.read(cx).value().is_empty());
            window.press("enter", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_picker, None);
            assert_eq!(app_entity.read(cx).active_session_id, moss.id);
            window.input("hi", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "hi",
                "Confirming Session picker must return focus straight to Prompt!"
            );

            // 2. Esc cancels Alt+S without switching session and returns focus to Prompt
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end(String::new(), false, window, cx);
            });
            window.render_frame(cx);
            window.press("alt-s", cx);
            window.render_frame(cx);
            window.press("down", cx);
            window.press("escape", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_picker, None);
            assert_eq!(app_entity.read(cx).active_session_id, moss.id);
            window.input("ok", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "ok"
            );

            // 3. Alt+M opens Model picker & filters live
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end(String::new(), false, window, cx);
            });
            window.render_frame(cx);
            window.press("alt-m", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_picker, Some(PickerKind::Model));
            window.input("qwen", cx);
        })
        .unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).picker_filtered,
                vec![SharedString::from("qwen3:32b")]
            );
            window.press("tab", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_picker, None);
            assert_eq!(app_entity.read(cx).selected_model, "qwen3:32b");
            window.input("go", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "go"
            );

            // 4. ComfyUI modal searchable picker: Esc closes ONLY picker (modal stays open); Enter saves choice
            window.press("alt-g", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).comfy_modal_open);
            window.click("comfy-sampler-select", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).active_picker,
                Some(PickerKind::ComfySampler)
            );
            window.press("escape", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_picker, None);
            assert!(
                app_entity.read(cx).comfy_modal_open,
                "First Esc inside a ComfyUI picker should keep the ComfyUI modal open!"
            );
            window.click("comfy-sampler-select", cx);
            window.render_frame(cx);
            window.input("dpmpp_2m", cx);
        })
        .unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.press("enter", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_picker, None);
            assert!(app_entity.read(cx).comfy_modal_open);
            assert_eq!(
                app_entity.read(cx).config.comfyui.sampler_name.as_deref(),
                Some("dpmpp_2m")
            );
            // Second Esc closes ComfyUI modal and returns focus to Prompt
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).comfy_modal_open);

            // 5. Global Search (Ctrl+Shift+F): type query
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end(String::new(), false, window, cx);
            });
            window.render_frame(cx);
            window.press("ctrl-shift-f", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).global_search_open);
            window.input("aurora", cx);
        })
        .unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).global_search_hits.len(), 2);
            assert_eq!(app_entity.read(cx).global_search_selected_idx, 0);
            window.press("down", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).global_search_selected_idx, 1);
            let target_sid = app_entity.read(cx).global_search_hits[1].session_id.clone();
            assert!(target_sid == alpha.id || target_sid == beta.id);
            window.press("enter", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).global_search_open);
            assert_eq!(app_entity.read(cx).active_session_id, target_sid);
            window.input("done", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "done"
            );
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn ctrl_space_dictionary_prefix_completion_and_robustness(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_jinrai_theme(true, false, 14.0, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_dict_pred_{}", std::process::id()));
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
            let view = cx.new(|cx| {
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        let has_dict = app_entity.read_with(cx, |app, _| {
            app.spell_checker
                .lock()
                .map(|c| c.has_dictionary())
                .unwrap_or(false)
        });
        if !has_dict {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return;
        }

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. Real Ctrl+Space on "This is a wonderfu" -> picks up "wonderful" from full Hunspell dict!
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("This is a wonderfu".into(), true, window, cx);
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            window.press("ctrl-space", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).predictive_popup_open);
            assert!(window.find("jinrai-predictive-popup").visible());
            assert_eq!(
                app_entity.read(cx).predictive_items[0].label,
                "wonderful"
            );
            window.press("enter", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).predictive_popup_open);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "This is a wonderful"
            );

            // 2. Leading punctuation + Title Case: "What a (Wonderfu" -> Ctrl+Space -> "What a (Wonderful"
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("What a (Wonderfu".into(), true, window, cx);
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            window.press("ctrl-space", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).predictive_popup_open);
            assert_eq!(
                app_entity.read(cx).predictive_items[0].label,
                "Wonderful"
            );
            window.press("tab", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "What a (Wonderful"
            );

            // 3. Fish inline ghost text on "wonderfu" + Right arrow completes "wonderful" directly!
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("wonderfu".into(), true, window, cx);
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            window.press("right", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "wonderful"
            );

            // 4. Mid-sentence completion & even with red-underline spellcheck toggled OFF
            app_entity.update(cx, |app, cx| {
                app.spell_enabled = false;
                app.set_prompt_text_at("A wonderfu day".into(), "A wonderfu".len(), true, window, cx);
                app.on_prompt_changed(cx);
            });
            window.render_frame(cx);
            window.press("ctrl-space", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).predictive_popup_open);
            assert_eq!(
                app_entity.read(cx).predictive_items[0].label,
                "wonderful"
            );
            window.press("enter", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "A wonderful day"
            );
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).cursor(),
                "A wonderful".len()
            );
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn vim_ex_command_bar_steals_focus_executes_on_enter_and_restores_focus(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_jinrai_theme(true, false, 14.0, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_vim_ex_{}", std::process::id()));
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
            let view = cx.new(|cx| {
                let mut app =
                    JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx);
                app.vim_enabled = true;
                app.vim.mode = VimMode::Normal;
                app
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("foo and foo".into(), 0, true, window, cx);
            });
            window.render_frame(cx);

            // 1. Pressing `:` in Vim Normal mode opens `vim-cmd-input` and steals focus out of prompt textarea!
            window.input(":", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).vim.mode, VimMode::Command);
            assert!(
                gpui_kit::Focusable::focus_handle(
                    app_entity.read(cx).vim_cmd_input.read(cx),
                    cx
                )
                .is_focused(window),
                "Vim `:` command input must steal focus!"
            );
            assert!(
                !gpui_kit::Focusable::focus_handle(
                    app_entity.read(cx).prompt_input.read(cx),
                    cx
                )
                .is_focused(window),
                "Prompt textarea must NOT keep focus during Vim `:` command mode!"
            );
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "foo and foo"
            );

            // 2. Typing `%s/foo/bar/g` + Enter executes the Ex substitution with zero newline leak and refocuses Prompt!
            window.input("%s/foo/bar/g", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).vim_cmd_input.read(cx).value().as_ref(),
                "%s/foo/bar/g"
            );
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "foo and foo"
            );
            window.press("enter", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).vim.mode, VimMode::Normal);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "bar and bar"
            );
            assert!(
                gpui_kit::Focusable::focus_handle(
                    app_entity.read(cx).prompt_input.read(cx),
                    cx
                )
                .is_focused(window)
            );

            // 3. `:q` + Enter clears prompt and returns focus to Prompt
            window.input(":", cx);
            window.render_frame(cx);
            window.input("q", cx);
            window.press("enter", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).vim.mode, VimMode::Normal);
            assert_eq!(app_entity.read(cx).prompt_input.read(cx).value().as_ref(), "");

            // 4. Backspace inside `:` edits the Ex command, and Backspace on empty `:` exits back to Normal!
            window.input(":", cx);
            window.render_frame(cx);
            window.input("x", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).vim_cmd_input.read(cx).value().as_ref(), "x");
            window.press("backspace", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).vim.mode, VimMode::Command);
            assert_eq!(app_entity.read(cx).vim_cmd_input.read(cx).value().as_ref(), "");
            window.press("backspace", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).vim.mode, VimMode::Normal);
            assert!(
                gpui_kit::Focusable::focus_handle(
                    app_entity.read(cx).prompt_input.read(cx),
                    cx
                )
                .is_focused(window)
            );

            // 5. `Esc` cancels `:` command mode and restores focus so `i` + typing works immediately!
            window.input(":", cx);
            window.render_frame(cx);
            window.input("help", cx);
            window.press("escape", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).vim.mode, VimMode::Normal);
            assert!(app_entity.read(cx).help_modal.is_none());
            window.input("i", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).vim.mode, VimMode::Insert);
            window.input("hello", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "hello"
            );

            // 6. Ctrl+Shift+V also pastes cleanly inside Prompt Editor (terminal muscle memory)
            cx.write_to_clipboard(ClipboardItem::new_string(" world".into()));
            window.press("ctrl-shift-v", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "hello world"
            );
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn results_autoscroll_manual_scroll_and_jump_to_bottom_button(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_jinrai_theme(true, false, 14.0, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_autoscroll_{}", std::process::id()));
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
        let sess = store
            .create_session("ScrollTest", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        for i in 1..=28 {
            store
                .append_turn(
                    &sess.id,
                    if i % 2 == 1 { "user" } else { "assistant" },
                    &format!("Entry #{i}\n\nParagraph line 1 for turn {i}.\n\nParagraph line 2 for turn {i}."),
                    "",
                    "gemma4:latest",
                )
                .unwrap();
        }

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1200.), px(640.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(rt, cfg, Some(cfg_path.clone()), store, false, window, cx)
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        // Wait for async TextViewState background Markdown parse to finish and notify JinraiApp!
        cx.run_until_parked();
        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);

            // 1. Starts in autoscroll mode pinned to the exact bottom, with jump button hidden!
            let max_y_1: f32 = app_entity.read(cx).results_scroll.max_offset().y.into();
            let off_y_1: f32 = app_entity.read(cx).results_scroll.offset().y.into();
            assert!(max_y_1 > 200.0, "expected overflowing Results, max_y={max_y_1}");
            assert!(app_entity.read(cx).results_autoscroll);
            assert!(
                (max_y_1 + off_y_1).abs() < 2.0,
                "expected pinned at bottom: max_y={max_y_1} off_y={off_y_1}"
            );
            assert!(window.try_find("scroll-to-bottom-btn").is_none());

            // 2. Append new updates while in autoscroll mode
            app_entity.update(cx, |app, cx| {
                for j in 29..=34 {
                    let t = app
                        .store
                        .append_turn(
                            &sess.id,
                            "assistant",
                            &format!("Fresh update #{j}\n\nMore lines added dynamically {j}."),
                            "",
                            "gemma4:latest",
                        )
                        .unwrap();
                    app.turns.push(t);
                }
                app.sync_results_views(Some(window), cx);
                cx.notify();
            });
        })
        .unwrap();

        cx.run_until_parked();
        let (max_y_2, manual_y) = cx
            .update_window(window_handle.into(), |_, window, cx| {
                window.render_frame(cx);
                window.render_frame(cx);
                let max_y_2: f32 = app_entity.read(cx).results_scroll.max_offset().y.into();
                let off_y_2: f32 = app_entity.read(cx).results_scroll.offset().y.into();
                assert!(app_entity.read(cx).results_autoscroll);
                assert!(
                    (max_y_2 + off_y_2).abs() < 2.0,
                    "autoscroll must track async Markdown updates: max_y={max_y_2} off_y={off_y_2}"
                );

                // 3. Scrolling UP manually switches to manual scroll & shows ArrowDownToLine button!
                let manual_y = -(max_y_2 - 220.0);
                app_entity.update(cx, |app, cx| {
                    app.results_scroll.set_offset(point(px(0.), px(manual_y)));
                    cx.notify();
                });
                window.render_frame(cx);
                assert!(!app_entity.read(cx).results_autoscroll);
                assert!(window.find("scroll-to-bottom-btn").visible());

                // Append more updates while in manual scroll mode -> must NOT snap down!
                app_entity.update(cx, |app, cx| {
                    for j in 35..=38 {
                        let t = app
                            .store
                            .append_turn(
                                &sess.id,
                                "assistant",
                                &format!("Background stream #{j}\n\nArrived while reading earlier text."),
                                "",
                                "gemma4:latest",
                            )
                            .unwrap();
                        app.turns.push(t);
                    }
                    app.sync_results_views(Some(window), cx);
                    cx.notify();
                });
                (max_y_2, manual_y)
            })
            .unwrap();
        let _ = max_y_2;

        cx.run_until_parked();
        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let off_y_manual: f32 = app_entity.read(cx).results_scroll.offset().y.into();
            assert!(!app_entity.read(cx).results_autoscroll);
            assert!(
                (off_y_manual - manual_y).abs() < 2.0,
                "manual scroll must NOT snap down on new updates: expected {manual_y}, got {off_y_manual}"
            );

            // 4. Clicking the down-arrow-to-floor button jumps to the bottom & resumes autoscroll!
            window.click("scroll-to-bottom-btn", cx);
            window.render_frame(cx);
            window.render_frame(cx);
            let max_y_3: f32 = app_entity.read(cx).results_scroll.max_offset().y.into();
            let off_y_3: f32 = app_entity.read(cx).results_scroll.offset().y.into();
            assert!(app_entity.read(cx).results_autoscroll);
            assert!((max_y_3 + off_y_3).abs() < 2.0);
            assert!(window.try_find("scroll-to-bottom-btn").is_none());

            // 5. Scroll UP again -> manual mode -> manually scroll DOWN to bottom -> autoscroll re-engages!
            app_entity.update(cx, |app, cx| {
                app.results_scroll
                    .set_offset(point(px(0.), px(-(max_y_3 - 180.0))));
                cx.notify();
            });
            window.render_frame(cx);
            assert!(!app_entity.read(cx).results_autoscroll);
            assert!(window.find("scroll-to-bottom-btn").visible());

            app_entity.update(cx, |app, cx| {
                app.results_scroll
                    .set_offset(point(px(0.), px(-(max_y_3 - 4.0))));
                cx.notify();
            });
            window.render_frame(cx);
            assert!(
                app_entity.read(cx).results_autoscroll,
                "manually scrolling down to bottom must re-engage autoscroll!"
            );
            assert!(window.try_find("scroll-to-bottom-btn").is_none());

            // 6. Scroll UP again -> Ctrl+Shift+Down jumps back to bottom & re-engages autoscroll!
            app_entity.update(cx, |app, cx| {
                app.results_scroll
                    .set_offset(point(px(0.), px(-(max_y_3 - 200.0))));
                cx.notify();
            });
            window.render_frame(cx);
            assert!(!app_entity.read(cx).results_autoscroll);
            window.press("ctrl-shift-down", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).results_autoscroll);
            assert!(window.try_find("scroll-to-bottom-btn").is_none());
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn sessions_sort_last_accessed_reopen_and_inline_rename(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_jinrai_theme(true, false, 14.0, None, cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!("jinrai_sess_sort_{}", std::process::id()));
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
        let zeta = store
            .create_session("Zeta", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        let alpha = store
            .create_session("Alpha", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        let middle = store
            .create_session("Middle", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();

        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(
                    rt.clone(),
                    cfg.clone(),
                    Some(cfg_path.clone()),
                    store,
                    false,
                    window,
                    cx,
                )
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. Sort by Name Asc -> Alpha, Middle, Zeta; click again -> Name Desc -> Zeta, Middle, Alpha
            window.click("session-sort-name-btn", cx);
            window.render_frame(cx);
            let names_asc: Vec<String> = app_entity
                .read(cx)
                .sessions
                .iter()
                .map(|s| s.name.clone())
                .collect();
            assert_eq!(names_asc, vec!["Alpha", "Middle", "Zeta"]);

            window.click("session-sort-name-btn", cx);
            window.render_frame(cx);
            let names_desc: Vec<String> = app_entity
                .read(cx)
                .sessions
                .iter()
                .map(|s| s.name.clone())
                .collect();
            assert_eq!(names_desc, vec!["Zeta", "Middle", "Alpha"]);

            // 2. Access Middle, then Alpha -> Last Accessed Desc puts Alpha first, Middle second!
            app_entity.update(cx, |app, cx| {
                app.select_session(middle.id.clone(), window, cx);
                app.select_session(alpha.id.clone(), window, cx);
            });
            window.click("session-sort-recent-btn", cx);
            window.render_frame(cx);
            let recent_desc: Vec<String> = app_entity
                .read(cx)
                .sessions
                .iter()
                .map(|s| s.name.clone())
                .collect();
            assert_eq!(recent_desc[0], "Alpha");
            assert_eq!(recent_desc[1], "Middle");
            assert_eq!(recent_desc[2], "Zeta");

            // Toggle Last Accessed Asc -> Zeta (oldest), Middle, Alpha (newest)
            window.click("session-sort-recent-btn", cx);
            window.render_frame(cx);
            let recent_asc: Vec<String> = app_entity
                .read(cx)
                .sessions
                .iter()
                .map(|s| s.name.clone())
                .collect();
            assert_eq!(recent_asc[0], "Zeta");
            assert_eq!(recent_asc[2], "Alpha");

            // 3. Inline rename via F2: replaces the active session row in place, steals focus, commits on Enter!
            // First select Middle (so Middle becomes the last-accessed session before we reopen!)
            app_entity.update(cx, |app, cx| {
                app.select_session(middle.id.clone(), window, cx);
            });
            window.render_frame(cx);
            let sess_btn_top: f32 = window
                .find(SharedString::from(format!("sess-{}", middle.id)))
                .bounds()
                .origin
                .y
                .into();
            window.press("f2", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).renaming_session);
            let inline_top: f32 = window.find("inline-rename-row").bounds().origin.y.into();
            assert!(
                (inline_top - sess_btn_top).abs() < 6.0,
                "inline rename must appear in the exact same row as the session name: btn_y={sess_btn_top} inline_y={inline_top}"
            );
            assert!(
                gpui_kit::Focusable::focus_handle(
                    app_entity.read(cx).rename_input.read(cx),
                    cx
                )
                .is_focused(window)
            );
            app_entity.update(cx, |app, cx| {
                app.rename_input
                    .update(cx, |inp, cx| inp.set_value("RenamedMid", window, cx));
            });
            window.press("enter", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).renaming_session);
            assert_eq!(app_entity.read(cx).active_session_name(), "RenamedMid");

            // Also works by clicking the Pencil edit button (`rename-session`)
            window.click("rename-session", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).renaming_session);
            assert!(window.find("inline-rename-row").visible());
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).renaming_session);

            // Switch sidebar sort to Name Asc so "Alpha" is first in sidebar, while "RenamedMid" was last accessed
            window.click("session-sort-name-btn", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).sessions[0].name, "Alpha");
            let _ = zeta.id;
        })
        .unwrap();

        // 4. Reopening Jinrai on the same DB MUST open "RenamedMid" (last accessed!) even though sidebar is sorted A→Z!
        let reloaded_cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        let reloaded_store = JinraiStore::open(&db_path).unwrap();
        let mut reopened_entity: Option<Entity<JinraiApp>> = None;
        let _w2 = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(
                    rt,
                    reloaded_cfg,
                    Some(cfg_path.clone()),
                    reloaded_store,
                    false,
                    window,
                    cx,
                )
            });
            reopened_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let reopened = reopened_entity.unwrap();
        reopened.read_with(cx, |app, _| {
            assert_eq!(
                app.active_session_id, middle.id,
                "App launch must open the last accessed session!"
            );
            assert_eq!(app.session_sort_by, SessionSortBy::Name);
            assert!(app.session_sort_asc);
            assert_eq!(app.sessions[0].name, "Alpha");
        });

        // 5. Creating a new session enters inline rename focused; Esc keeps `Session <#>`, Enter applies typed name
        cx.update_window(_w2.into(), |_, window, cx| {
            window.press("ctrl-shift-n", cx);
            window.render_frame(cx);
            assert!(reopened.read(cx).renaming_session);
            assert!(window.find("inline-rename-row").visible());
            assert!(
                gpui_kit::Focusable::focus_handle(reopened.read(cx).rename_input.read(cx), cx)
                    .is_focused(window)
            );
            let default_name = reopened.read(cx).active_session_name();
            assert!(default_name.starts_with("Session "));
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(!reopened.read(cx).renaming_session);
            assert_eq!(reopened.read(cx).active_session_name(), default_name);

            // Second new session: type custom name + Enter
            window.press("ctrl-shift-n", cx);
            window.render_frame(cx);
            assert!(reopened.read(cx).renaming_session);
            reopened.update(cx, |app, cx| {
                app.rename_input
                    .update(cx, |inp, cx| inp.set_value("Novel Book 1", window, cx));
            });
            window.press("enter", cx);
            window.render_frame(cx);
            assert!(!reopened.read(cx).renaming_session);
            assert_eq!(reopened.read(cx).active_session_name(), "Novel Book 1");
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn global_search_results_are_spaced_scrollable_and_non_overlapping(cx: &mut TestAppContext) {
        let _ = cx.update(|cx| {
            gpui_kit::init(cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!(
            "jinrai-gsearch-layout-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let cfg_path = tmp_dir.join("config.toml");
        let db_path = tmp_dir.join("jinrai.db");

        let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        let store = JinraiStore::open(&db_path).unwrap();
        let s1 = store
            .create_session("Storm Lab", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        let s2 = store
            .create_session("Cloud Notes", DEFAULT_OLLAMA_URL, "qwen3:latest")
            .unwrap();
        // Seed 15 multi-line turns across both sessions matching "zephyr"
        for i in 0..15 {
            let sid = if i % 2 == 0 { &s1.id } else { &s2.id };
            let role = if i % 3 == 0 { "user" } else { "assistant" };
            let model = if role == "assistant" { "gemma4:latest" } else { "" };
            store
                .append_turn(
                    sid,
                    role,
                    &format!("Entry #{i}\n\nMulti-line markdown heading\nThe zephyr wind sweeps across ridge {i} cleanly."),
                    "",
                    model,
                )
                .unwrap();
        }

        let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(
                    rt.clone(),
                    cfg,
                    Some(cfg_path.clone()),
                    store,
                    false,
                    window,
                    cx,
                )
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        // Open Find bar first, then switch via "All Sessions" — must close Find bar cleanly
        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.press("ctrl-f", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).find_bar_open);
            window.click("find-open-global", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).find_bar_open);
            assert!(app_entity.read(cx).global_search_open);
            app_entity.update(cx, |app, cx| {
                app.global_search_input
                    .update(cx, |inp, cx| inp.set_value("zephyr", window, cx));
                app.recompute_global_search(cx);
            });
            window.render_frame(cx);

            assert_eq!(app_entity.read(cx).global_search_hits.len(), 15);

            // Results container must clamp to <= 345px and scroll instead of squashing cards
            let list_bounds = window.find("global-search-results").bounds();
            let list_h: f32 = list_bounds.size.height.into();
            assert!(
                list_h <= 345.0 && list_h >= 200.0,
                "Expected scrollable list clamped near 340px, got {list_h}px"
            );

            // Adjacent hit cards must each have generous height (>= 44px) and NEVER overlap!
            let b0 = window.find("gsearch-hit-0").bounds();
            let b1 = window.find("gsearch-hit-1").bounds();
            let b2 = window.find("gsearch-hit-2").bounds();
            let h0: f32 = b0.size.height.into();
            let h1: f32 = b1.size.height.into();
            let y0: f32 = b0.origin.y.into();
            let y1: f32 = b1.origin.y.into();
            let y2: f32 = b2.origin.y.into();
            assert!(
                h0 >= 44.0 && h1 >= 44.0,
                "Search result cards must not be squashed: h0={h0}, h1={h1}"
            );
            assert!(
                y1 >= y0 + h0 + 4.0,
                "Hit 1 must sit cleanly below Hit 0 with gap (y0={y0}, h0={h0}, y1={y1})"
            );
            assert!(
                y2 >= y1 + h1 + 4.0,
                "Hit 2 must sit cleanly below Hit 1 with gap (y1={y1}, h1={h1}, y2={y2})"
            );

            // Arrow navigation can traverse past the old 12-item limit to hit 14
            for _ in 0..14 {
                window.press("down", cx);
            }
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).global_search_selected_idx, 14);
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn unified_4_rule_shortcuts_and_vim_linux_ergonomics(cx: &mut TestAppContext) {
        let _ = cx.update(|cx| {
            gpui_kit::init(cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!(
            "jinrai-unified-keys-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws_dir = tmp_dir.join("ws");
        std::fs::create_dir_all(&ws_dir).unwrap();
        std::fs::write(ws_dir.join("notes.md"), "# Notes\nBody text").unwrap();
        let cfg_path = tmp_dir.join("config.toml");
        let db_path = tmp_dir.join("jinrai.db");

        let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        let store = JinraiStore::open(&db_path).unwrap();
        let s1 = store
            .create_session("Alpha", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        let _s2 = store
            .create_session("Beta", DEFAULT_OLLAMA_URL, "qwen3:latest")
            .unwrap();
        store
            .append_turn(&s1.id, "user", "Draft an image prompt", "", "")
            .unwrap();
        store
            .append_turn(
                &s1.id,
                "assistant",
                "Here is a prompt:\n```prompt\nglowing lightning over dark mountains\n```",
                "",
                "gemma4:latest",
            )
            .unwrap();
        store.push_prompt_history(&s1.id, "first history prompt").unwrap();
        store.push_prompt_history(&s1.id, "second history prompt").unwrap();
        store
            .update_session_workspace(&s1.id, Some(&ws_dir.to_string_lossy()), true, Some("notes.md"))
            .unwrap();
        store.touch_session_accessed(&s1.id).unwrap();

        let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(
                    rt.clone(),
                    cfg,
                    Some(cfg_path.clone()),
                    store,
                    false,
                    window,
                    cx,
                )
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);

            // 1. Ctrl+B toggles sidebar; Ctrl+Shift+M toggles Markdown; Ctrl+Shift+L toggles theme
            assert!(app_entity.read(cx).sidebar_open);
            window.press("ctrl-b", cx);
            assert!(!app_entity.read(cx).sidebar_open);
            window.press("ctrl-b", cx);
            assert!(app_entity.read(cx).sidebar_open);

            assert!(app_entity.read(cx).markdown_formatted);
            window.press("ctrl-shift-m", cx);
            assert!(!app_entity.read(cx).markdown_formatted);
            window.press("ctrl-shift-m", cx);
            assert!(app_entity.read(cx).markdown_formatted);

            let was_dark = app_entity.read(cx).dark_mode;
            window.press("ctrl-shift-l", cx);
            assert_eq!(app_entity.read(cx).dark_mode, !was_dark);

            // 2. Ctrl+P opens Workspace file switcher; Ctrl+J / Ctrl+K navigate; Ctrl+[ closes!
            window.press("ctrl-p", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_picker, Some(PickerKind::WorkspaceDoc));
            window.press("ctrl-[", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_picker, None);

            // 3. Alt+S picker navigated via Ctrl+J / Ctrl+K
            window.press("alt-s", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_picker, Some(PickerKind::Session));
            let idx0 = app_entity.read(cx).picker_selected_idx;
            window.press("ctrl-j", cx);
            assert_ne!(app_entity.read(cx).picker_selected_idx, idx0);
            window.press("ctrl-k", cx);
            assert_eq!(app_entity.read(cx).picker_selected_idx, idx0);
            window.press("ctrl-[", cx);
            assert_eq!(app_entity.read(cx).active_picker, None);

            // 4. Alt+E edits active Workspace file; Ctrl+Shift+E edits last user entry
            window.press("alt-e", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).editing_ws_file.as_deref(), Some("notes.md"));
            window.press("ctrl-l", cx); // discard file edit
            window.render_frame(cx);
            assert!(app_entity.read(cx).editing_ws_file.is_none());

            window.press("ctrl-shift-e", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).editing_turn.is_some());
            window.press("ctrl-[", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).editing_turn.is_none());

            // 5. Smart Ctrl+Shift+C (copies selection when selected, else latest card) + Ctrl+Shift+Y (always yanks latest card)
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("alpha beta gamma".to_string(), true, window, cx);
                app.prompt_input.update(cx, |ed, cx| {
                    ed.set_selections(vec![(6..10, false)], cx); // "beta"
                });
            });
            window.press("ctrl-shift-c", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|c| c.text()),
                Some("beta".to_string())
            );
            // Ctrl+Shift+Y ALWAYS yanks latest prompt card even with a selection!
            window.press("ctrl-shift-y", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|c| c.text()),
                Some("glowing lightning over dark mountains".to_string())
            );
            // With collapsed cursor (no selection), Ctrl+Shift+C also copies latest prompt card
            app_entity.update(cx, |app, cx| {
                app.prompt_input.update(cx, |ed, cx| {
                    ed.set_selections(vec![(0..0, false)], cx);
                });
            });
            cx.write_to_clipboard(ClipboardItem::new_string("stale".to_string()));
            window.press("ctrl-shift-c", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|c| c.text()),
                Some("glowing lightning over dark mountains".to_string())
            );

            // 6. Ctrl+W deletes previous word; Ctrl+U deletes to start of line
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at_end("line one\nalpha beta gamma".to_string(), true, window, cx);
            });
            window.press("ctrl-w", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "line one\nalpha beta "
            );
            window.press("ctrl-u", cx);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "line one\n"
            );

            // 7. Context-aware Ctrl+R: Vim Normal = Redo; Insert = Reverse History; Ctrl+[ leaves Insert!
            app_entity.update(cx, |app, cx| {
                app.vim_enabled = true;
                app.vim.mode = VimMode::Insert;
                app.vim_undo_stack.clear();
                app.vim_redo_stack.clear();
                app.set_prompt_text_at_end("hello world".to_string(), true, window, cx);
                app.vim_redo_stack.push(("hello redone world".to_string(), 18));
            });
            // In Insert mode, Ctrl+R opens Reverse Prompt History
            window.press("ctrl-r", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).history_popup_open);
            window.press("ctrl-[", cx);
            assert!(!app_entity.read(cx).history_popup_open);
            // Ctrl+[ in Vim Insert leaves Insert -> Normal!
            window.press("ctrl-[", cx);
            assert_eq!(app_entity.read(cx).vim.mode, VimMode::Normal);
            // In Vim Normal mode, Ctrl+R performs Redo!
            window.press("ctrl-r", cx);
            assert!(!app_entity.read(cx).history_popup_open);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                "hello redone world"
            );

            // 8. Esc stops active generation when no popup is open
            let cancel_flag = Arc::new(AtomicBool::new(false));
            app_entity.update(cx, |app, cx| {
                app.busy = true;
                app.cancel_flag = Some(cancel_flag.clone());
                cx.notify();
            });
            window.press("escape", cx);
            assert!(
                cancel_flag.load(Ordering::Relaxed),
                "Esc when busy with no popups open must trigger stop_generation"
            );
            assert_eq!(app_entity.read(cx).status_text.as_ref(), "Stopping generation…");

            // 9. ComfyUI live progress bar appears in status bar with proportional fill and hides on finish
            assert!(window.try_find("comfy-progress-bar").is_none());
            app_entity.update(cx, |app, cx| {
                let p = ComfyProgress {
                    workflow: "moss-turbo".to_string(),
                    batch_index: 1,
                    batch_total: 1,
                    stage: "KSampler".to_string(),
                    step: Some(10),
                    max_steps: Some(20),
                    elapsed_secs: 4,
                };
                app.status_text = SharedString::from(p.format_status());
                app.comfy_progress = Some(p);
                cx.notify();
            });
            window.render_frame(cx);
            assert!(window.find("comfy-progress-bar").visible());
            let fill_w: f32 = window.find("comfy-progress-fill").bounds().size.width.into();
            assert!(
                (fill_w - 55.0).abs() <= 2.0,
                "Expected 50% fill (~55px of 110px), got {fill_w}px"
            );
            assert_eq!(
                app_entity.read(cx).status_text.as_ref(),
                "ComfyUI (moss-turbo): KSampler — step 10/20 (50%) • 4s"
            );

            app_entity.update(cx, |app, cx| {
                app.comfy_progress = None;
                cx.notify();
            });
            window.render_frame(cx);
            assert!(window.try_find("comfy-progress-bar").is_none());
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn lexicon_popover_lookup_register_lenses_and_in_place_replacement(cx: &mut TestAppContext) {
        let _ = cx.update(|cx| {
            gpui_kit::init(cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!(
            "jinrai-lexicon-ui-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws_dir = tmp_dir.join("ws");
        std::fs::create_dir_all(&ws_dir).unwrap();
        std::fs::write(
            ws_dir.join("glossary.md"),
            "- **Bright**: The cliffside beacon above Storm Harbor.\n",
        )
        .unwrap();
        let cfg_path = tmp_dir.join("config.toml");
        let db_path = tmp_dir.join("jinrai.db");
        let lex_path = tmp_dir.join("lexicon.db");

        let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        let store = JinraiStore::open(&db_path).unwrap();
        let s1 = store
            .create_session("Novel", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .update_session_workspace(&s1.id, Some(&ws_dir.to_string_lossy()), false, None)
            .unwrap();

        let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(
                    rt.clone(),
                    cfg,
                    Some(cfg_path.clone()),
                    store,
                    false,
                    window,
                    cx,
                )
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            // Point lexicon at nonexistent temp path first -> shows Core & Full install buttons
            app_entity.update(cx, |app, cx| {
                app.lexicon_db_path = lex_path.clone();
                app.lexicon_store = None;
                app.set_prompt_text_at("The Bright lantern glowed.".to_string(), 7, true, window, cx);
            });
            window.press("alt-l", cx);
            window.render_frame(cx);
            assert!(window.find("jinrai-lexicon-popup").visible());
            assert!(window.find("lexicon-install-core-btn").visible());
            assert!(window.find("lexicon-install-full-btn").visible());
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).lexicon_open);

            // Seed a real SQLite lexicon DB (WordNet + Moby + Wiktionary)
            {
                let mut lstore = LexiconStore::create_fresh(&lex_path).unwrap();
                let wn_xml = r#"<LexicalResource><Lexicon id="oewn">
                  <LexicalEntry id="e1"><Lemma writtenForm="bright" partOfSpeech="a"/><Sense id="s1" synset="syn1"/></LexicalEntry>
                  <LexicalEntry id="e2"><Lemma writtenForm="luminous" partOfSpeech="a"/><Sense id="s2" synset="syn1"/></LexicalEntry>
                  <Synset id="syn1" partOfSpeech="a"><Definition>emitting abundant light</Definition></Synset>
                </Lexicon></LexicalResource>"#;
                lstore.import_oewn_reader(wn_xml.as_bytes()).unwrap();
                lstore.import_moby_reader(b"bright,radiant,gleaming\n".as_slice()).unwrap();
                let wk = concat!(
                    r#"{"word":"bright","pos":"adj","sounds":[{"ipa":"/bɹaɪt/","tags":["US"]}],"etymology_text":"From Old English beorht.","senses":[{"glosses":["Full of light."],"tags":["literary"],"synonyms":[{"word":"lit","tags":["slang"]}]}]}"#,
                    "\n"
                );
                lstore.import_kaikki_reader(wk.as_bytes()).unwrap();
                lstore.create_indexes().unwrap();
                lstore.set_meta("pack", "full").unwrap();
            }

            // Opening Alt+L on an empty prompt when DB IS installed must NOT show Install buttons!
            app_entity.update(cx, |app, cx| {
                app.lexicon_store = None;
                app.set_prompt_text_at(String::new(), 0, true, window, cx);
            });
            window.press("alt-l", cx);
            window.render_frame(cx);
            assert!(window.find("jinrai-lexicon-popup").visible());
            assert!(window.try_find("lexicon-install-core-btn").is_none());
            assert!(app_entity.read(cx).lexicon_store.is_some());
            window.press("escape", cx);
            window.render_frame(cx);

            // Restore word and open Lexicon via Alt+L on "Bright"
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("The Bright lantern glowed.".to_string(), 7, true, window, cx);
            });
            window.press("alt-l", cx);
            window.render_frame(cx);
            assert!(window.find("jinrai-lexicon-popup").visible());
            assert_eq!(app_entity.read(cx).lexicon_register, LexiconRegister::Prose);
            assert_eq!(
                app_entity.read(cx).lexicon_entry.as_ref().and_then(|e| e.glossary_note.as_deref()),
                Some("The cliffside beacon above Storm Harbor.")
            );
            // In Prose mode, slang "lit" is tucked aside (not in main candidates)
            assert!(!app_entity.read(cx).lexicon_candidates.iter().any(|s| s.word == "lit"));

            // Press 'r' -> Ideation mode surfaces slang "lit"
            window.press("r", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).lexicon_register, LexiconRegister::Ideation);
            assert!(app_entity.read(cx).lexicon_candidates.iter().any(|s| s.word == "lit"));

            // Tab toggles Full Def & Etymology and back
            window.press("tab", cx);
            assert!(app_entity.read(cx).lexicon_tab_full_def);
            window.press("tab", cx);
            assert!(!app_entity.read(cx).lexicon_tab_full_def);

            // Ctrl+J navigates down; Enter replaces "Bright" in place with matched Title Case!
            let first_word = app_entity.read(cx).lexicon_candidates[0].word.clone();
            let second_word = app_entity.read(cx).lexicon_candidates[1].word.clone();
            assert_ne!(first_word, second_word);
            window.press("ctrl-j", cx);
            assert_eq!(app_entity.read(cx).lexicon_selected_idx, 1);
            window.press("enter", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).lexicon_open);
            let expected = format!("The {} lantern glowed.", match_word_case("Bright", &second_word));
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_ref(),
                expected.as_str()
            );
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn manuscript_scaffold_prose_radar_continuity_export_and_footer(cx: &mut TestAppContext) {
        let _ = cx.update(|cx| {
            gpui_kit::init(cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!(
            "jinrai-manuscript-ui-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws_dir = tmp_dir.join("novel");
        std::fs::create_dir_all(&ws_dir).unwrap();
        let cfg_path = tmp_dir.join("config.toml");
        let db_path = tmp_dir.join("jinrai.db");

        let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        let store = JinraiStore::open(&db_path).unwrap();
        let s1 = store
            .create_session("Novel", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .update_session_workspace(&s1.id, Some(&ws_dir.to_string_lossy()), false, None)
            .unwrap();

        let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(
                    rt.clone(),
                    cfg,
                    Some(cfg_path.clone()),
                    store,
                    false,
                    window,
                    cx,
                )
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            // 1. /manuscript init scaffolds bible/, outline/, chapters/ and opens chapters/01-opening.md
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("/manuscript init".to_string(), 16, true, window, cx);
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            assert!(ws_dir.join("bible/style-guide.md").exists());
            assert!(ws_dir.join("outline/summaries.md").exists());
            assert!(ws_dir.join("chapters/01-opening.md").exists());
            assert_eq!(
                app_entity.read(cx).workspace_active_doc.as_deref(),
                Some("chapters/01-opening.md")
            );
            assert!(app_entity.read(cx).manuscript_stats.is_some());
            assert!(app_entity.read(cx).doc_stats_label().contains("Book:"));

            // 2. Style-guide Register: Literary syncs lexicon_register on workspace refresh
            std::fs::write(
                ws_dir.join("bible/style-guide.md"),
                "# Style Guide\n\n- Register: Literary\n- Banned words: suddenly, orbs\n",
            )
            .unwrap();
            std::fs::write(
                ws_dir.join("bible/characters.md"),
                "# Characters\n\n## Mara Vance\nArchivist of Storm Harbor carrying a brass astrolabe.\n",
            )
            .unwrap();
            std::fs::write(
                ws_dir.join("chapters/01-opening.md"),
                concat!(
                    "# Chapter 1: Storm Harbor\n\n",
                    "Mara saw the lantern gleam. She felt the lantern sway suddenly across the lantern pier. ",
                    "Quickly she checked the brass astrolabe. \"Hold fast,\" Mara whispered softly.\n"
                ),
            )
            .unwrap();
            app_entity.update(cx, |app, cx| {
                app.refresh_workspace_files();
                app.open_workspace_doc("chapters/01-opening.md", Some(window), cx);
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).lexicon_register, LexiconRegister::Literary);
            let footer = app_entity.read(cx).doc_stats_label();
            assert!(footer.contains("Book:"), "footer was: {footer}");
            assert!(footer.contains("(+"), "expected positive session delta in footer: {footer}");

            // 3. /radar runs instant zero-token Prose Radar on active chapter
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("/radar".to_string(), 6, true, window, cx);
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            let last_turn = app_entity.read(cx).turns.last().unwrap().content.clone();
            assert!(last_turn.contains("Prose Radar"));
            assert!(last_turn.contains("lantern"), "expected echo 'lantern': {last_turn}");
            assert!(last_turn.contains("suddenly"), "expected banned word 'suddenly': {last_turn}");

            // 4. /continuity Mara finds mentions across bible/ and chapters/
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("/continuity Mara".to_string(), 16, true, window, cx);
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            let cont_turn = app_entity.read(cx).turns.last().unwrap().content.clone();
            assert!(cont_turn.contains("Continuity"));
            assert!(cont_turn.contains("bible/characters.md"));
            assert!(cont_turn.contains("chapters/01-opening.md"));

            // 5. /export stitches chapters into manuscript-export.md
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("/export".to_string(), 7, true, window, cx);
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            let export_path = ws_dir.join("manuscript-export.md");
            assert!(export_path.exists());
            let exported = std::fs::read_to_string(&export_path).unwrap();
            assert!(exported.contains("# Chapter 1: Storm Harbor"));
            assert!(exported.contains("brass astrolabe"));
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn typography_modal_mono_zoom_sync_and_font_persistence(cx: &mut TestAppContext) {
        let _ = cx.update(|cx| {
            gpui_kit::init(cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!(
            "jinrai-typography-ui-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let cfg_path = tmp_dir.join("config.toml");
        let db_path = tmp_dir.join("jinrai.db");

        let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        let store = JinraiStore::open(&db_path).unwrap();
        let _ = store
            .create_session("Writing", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();

        let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(
                    rt.clone(),
                    cfg,
                    Some(cfg_path.clone()),
                    store,
                    false,
                    window,
                    cx,
                )
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            // Default context label is 65536 ✦ when no model is loaded in VRAM
            window.render_frame(cx);
            assert_eq!(
                app_entity
                    .read(cx)
                    .ctx_select
                    .read(cx)
                    .selected_value()
                    .map(|s| s.as_ref()),
                Some("65536 ✦")
            );

            // Zooming base font also updates theme.mono_font_size in lockstep!
            app_entity.update(cx, |app, cx| {
                app.adjust_font_size(Some(4.0), window, cx);
            });
            window.render_frame(cx);
            assert_eq!(cx.theme().font_size, px(18.0));
            assert_eq!(cx.theme().mono_font_size, px(17.0));

            // /font opens Typography modal; adjust Document Scale & pick custom fonts
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("/font".to_string(), 5, true, window, cx);
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            assert!(app_entity.read(cx).font_modal_open);
            assert!(window.find("jinrai-font-panel").visible());

            window.click("doc-scale-inc", cx);
            window.click("doc-scale-inc", cx);
            window.render_frame(cx);
            assert!((app_entity.read(cx).config.ui.doc_font_scale - 1.10).abs() < 1e-4);

            app_entity.update(cx, |app, cx| {
                app.confirm_picker_item(
                    PickerKind::DocFont,
                    SharedString::from("iA Writer Quattro S"),
                    window,
                    cx,
                );
                app.confirm_picker_item(
                    PickerKind::MonoFont,
                    SharedString::from("JetBrainsMono Nerd Font"),
                    window,
                    cx,
                );
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).config.ui.doc_font, "iA Writer Quattro S");
            assert_eq!(app_entity.read(cx).config.ui.mono_font, "JetBrainsMono Nerd Font");

            // Esc closes Typography modal cleanly
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).font_modal_open);
        })
        .unwrap();

        // Reload config.toml from disk to verify persistence
        let reloaded = JinraiConfig::load_or_create(&cfg_path).unwrap();
        assert_eq!(reloaded.ui.font_size, 18.0);
        assert!((reloaded.ui.doc_font_scale - 1.10).abs() < 1e-4);
        assert_eq!(reloaded.ui.doc_font, "iA Writer Quattro S");
        assert_eq!(reloaded.ui.mono_font, "JetBrainsMono Nerd Font");

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn zen_mode_preview_split_ai_drawer_radar_diff_and_save(cx: &mut TestAppContext) {
        let _ = cx.update(|cx| {
            gpui_kit::init(cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!(
            "jinrai-zen-ui-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws_dir = tmp_dir.join("novel");
        std::fs::create_dir_all(&ws_dir).unwrap();
        let _ = scaffold_manuscript_workspace(&ws_dir).unwrap();
        std::fs::write(
            ws_dir.join("chapters/01-opening.md"),
            "# Chapter 1\n\nMara saw the lantern gleam. She felt the lantern sway suddenly.\n",
        )
        .unwrap();
        let cfg_path = tmp_dir.join("config.toml");
        let db_path = tmp_dir.join("jinrai.db");

        let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        let store = JinraiStore::open(&db_path).unwrap();
        let s1 = store
            .create_session("Novel", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .update_session_workspace(
                &s1.id,
                Some(&ws_dir.to_string_lossy()),
                true,
                Some("chapters/01-opening.md"),
            )
            .unwrap();

        let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(
                    rt.clone(),
                    cfg,
                    Some(cfg_path.clone()),
                    store,
                    false,
                    window,
                    cx,
                )
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(!app_entity.read(cx).zen_mode);

            // 1. Ctrl+Shift+Z enters Zen Mode & auto-loads chapters/01-opening.md
            window.press("ctrl-shift-z", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).zen_mode);
            assert!(window.find("jinrai-zen-view").visible());
            assert_eq!(
                app_entity.read(cx).editing_ws_file.as_deref(),
                Some("chapters/01-opening.md")
            );
            assert!(app_entity
                .read(cx)
                .prompt_input
                .read(cx)
                .value()
                .contains("Mara saw the lantern"));

            // 2. Alt+D toggles side-by-side live Markdown preview inside Zen Mode
            assert!(!app_entity.read(cx).zen_preview_open);
            window.press("alt-d", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).zen_preview_open);
            assert!(window.find("jinrai-zen-preview").visible());

            // 3. Edit prose & press Ctrl+S -> saves in place while staying in Zen Mode
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at(
                    "# Chapter 1\n\nMara gripped the lantern as the lantern swung suddenly beside the lantern post in the gale.\n"
                        .to_string(),
                    0,
                    true,
                    window,
                    cx,
                );
            });
            window.press("ctrl-s", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).zen_mode);
            let on_disk = std::fs::read_to_string(ws_dir.join("chapters/01-opening.md")).unwrap();
            assert!(on_disk.contains("beside the lantern post in the gale"));

            // 4. Ctrl+I opens floating AI Command Drawer; /radar runs zero-token check right in drawer
            window.press("ctrl-i", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).ai_drawer_open);
            assert!(window.find("jinrai-ai-drawer-panel").visible());

            window.click("ai-drawer-radar-btn", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).ai_drawer_reply_raw.contains("Prose Radar"));
            assert!(app_entity.read(cx).ai_drawer_reply_raw.contains("lantern"));

            // Esc closes AI Drawer WITHOUT exiting Zen Mode!
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).ai_drawer_open);
            assert!(app_entity.read(cx).zen_mode);

            // 5. Approving a proposed AI diff in Zen Mode updates the Zen editor live & writes to disk
            app_entity.update(cx, |app, cx| {
                app.propose_or_apply_ws_write(
                    ProposedFileWrite {
                        rel_path: "chapters/01-opening.md".to_string(),
                        new_content: "# Chapter 1\n\nMara braced against the salt wind.\n"
                            .to_string(),
                    },
                    cx,
                );
            });
            window.render_frame(cx);
            assert!(!app_entity.read(cx).pending_ws_approvals.is_empty());
            window.press("alt-y", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).pending_ws_approvals.is_empty());
            assert!(app_entity
                .read(cx)
                .prompt_input
                .read(cx)
                .value()
                .contains("braced against the salt wind"));

            // 6. F11 exits Zen Mode cleanly
            window.press("f11", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).zen_mode);
            assert!(window.try_find("jinrai-zen-view").is_none());
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn phase8_lexicon_workbench_multifile_approval_queue_and_scaffolds(cx: &mut TestAppContext) {
        let _ = cx.update(|cx| {
            gpui_kit::init(cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!(
            "jinrai-phase8-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws_story = tmp_dir.join("story-ws");
        let ws_biz = tmp_dir.join("biz-ws");
        std::fs::create_dir_all(&ws_story).unwrap();
        std::fs::create_dir_all(&ws_biz).unwrap();
        let cfg_path = tmp_dir.join("config.toml");
        let db_path = tmp_dir.join("jinrai.db");
        let lex_path = tmp_dir.join("lexicon.db");

        // Seed lexicon DB with two interlinked words ("bright" <-> "luminous") for search & hopping
        {
            let mut lstore = LexiconStore::create_fresh(&lex_path).unwrap();
            let wn_xml = r#"<LexicalResource><Lexicon id="oewn">
              <LexicalEntry id="e1"><Lemma writtenForm="bright" partOfSpeech="a"/><Sense id="s1" synset="syn1"/></LexicalEntry>
              <LexicalEntry id="e2"><Lemma writtenForm="luminous" partOfSpeech="a"/><Sense id="s2" synset="syn1"/></LexicalEntry>
              <LexicalEntry id="e3"><Lemma writtenForm="radiant" partOfSpeech="a"/><Sense id="s3" synset="syn2"/></LexicalEntry>
              <Synset id="syn1" partOfSpeech="a"><Definition>emitting abundant light</Definition></Synset>
              <Synset id="syn2" partOfSpeech="a"><Definition>shining brightly</Definition></Synset>
            </Lexicon></LexicalResource>"#;
            lstore.import_oewn_reader(wn_xml.as_bytes()).unwrap();
            lstore
                .import_moby_reader(b"bright,luminous,radiant\nluminous,glowing,bright\n".as_slice())
                .unwrap();
            lstore.create_indexes().unwrap();
            lstore.set_meta("pack", "core").unwrap();
        }

        let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        let store = JinraiStore::open(&db_path).unwrap();
        let s1 = store
            .create_session("Story", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .update_session_workspace(&s1.id, Some(&ws_story.to_string_lossy()), false, None)
            .unwrap();

        let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(
                    rt.clone(),
                    cfg,
                    Some(cfg_path.clone()),
                    store,
                    false,
                    window,
                    cx,
                )
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            // 1. Standalone Lexicon Popover: Alt+L on empty prompt focuses search input; Enter looks up word;
            //    clicking `→` hops to synonym and records history; clicking `← Back` returns!
            app_entity.update(cx, |app, cx| {
                app.lexicon_db_path = lex_path.clone();
                app.lexicon_store = None;
                app.set_prompt_text_at(String::new(), 0, true, window, cx);
            });
            window.press("alt-l", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).lexicon_open);
            assert!(app_entity.read(cx).lexicon_search_focused(window, cx));
            assert!(window.find("lexicon-search-input").visible());

            app_entity.update(cx, |app, cx| {
                app.lexicon_search_input
                    .update(cx, |inp, cx| inp.set_value("bright", window, cx));
            });
            window.press("enter", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).active_lexicon_word().as_deref(),
                Some("bright")
            );
            assert!(!app_entity.read(cx).lexicon_candidates.is_empty());

            let hopped_word = app_entity.read(cx).lexicon_candidates[0].word.clone();
            window.click("lexicon-hop-0", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).active_lexicon_word().as_deref(),
                Some(hopped_word.as_str())
            );
            assert_eq!(app_entity.read(cx).lexicon_history, vec!["bright".to_string()]);

            // Go back to "bright" via history button
            window.click("lexicon-back-btn", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).active_lexicon_word().as_deref(),
                Some("bright")
            );
            assert!(app_entity.read(cx).lexicon_history.is_empty());

            // Pressing Enter again in scratch mode inserts selected synonym into prompt!
            let expected_insert = app_entity.read(cx).lexicon_candidates[0].word.clone();
            window.press("enter", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).lexicon_open);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_str(),
                expected_insert.as_str()
            );

            // 2. `/scaffold story` creates short story files, opens draft.md, and displays reading time + Target words
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("/scaffold story".to_string(), 15, true, window, cx);
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            assert!(ws_story.join("style-guide.md").is_file());
            assert!(ws_story.join("premise.md").is_file());
            assert!(ws_story.join("characters.md").is_file());
            assert!(ws_story.join("beats.md").is_file());
            assert!(ws_story.join("draft.md").is_file());
            assert_eq!(
                app_entity.read(cx).workspace_active_doc.as_deref(),
                Some("draft.md")
            );
            let footer = app_entity.read(cx).doc_stats_label();
            assert!(footer.contains("min read"), "footer missing read time: {footer}");
            assert!(
                footer.contains("Target:") && footer.contains("/3500"),
                "footer missing target word count: {footer}"
            );

            // 3. Batch `/new` creates multiple files in one command
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at(
                    "/new notes/pitch.md financials.csv".to_string(),
                    34,
                    true,
                    window,
                    cx,
                );
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            assert!(ws_story.join("notes/pitch.md").is_file());
            assert!(ws_story.join("financials.csv").is_file());

            // 4. Multi-file Approval Queue: 3 proposed edits -> next -> Alt+Y approves #2 -> Alt+Shift+Y approves remaining 2!
            app_entity.update(cx, |app, cx| {
                app.propose_or_apply_ws_writes(
                    vec![
                        ProposedFileWrite {
                            rel_path: "a.md".to_string(),
                            new_content: "# Alpha\n".to_string(),
                        },
                        ProposedFileWrite {
                            rel_path: "b.md".to_string(),
                            new_content: "# Beta\n".to_string(),
                        },
                        ProposedFileWrite {
                            rel_path: "c.md".to_string(),
                            new_content: "# Gamma\n".to_string(),
                        },
                    ],
                    cx,
                );
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).pending_ws_approvals.len(), 3);
            assert_eq!(app_entity.read(cx).pending_ws_idx, 0);
            assert!(app_entity.read(cx).doc_title.contains("1 of 3"));

            // Navigate to 2 of 3
            window.click("ws-approval-next-btn", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).pending_ws_idx, 1);
            assert!(app_entity.read(cx).doc_title.contains("2 of 3"));

            // Alt+Y approves b.md and advances to remaining 2
            window.press("alt-y", cx);
            window.render_frame(cx);
            assert!(ws_story.join("b.md").is_file());
            assert!(!ws_story.join("a.md").is_file());
            assert_eq!(app_entity.read(cx).pending_ws_approvals.len(), 2);

            // Alt+Shift+Y approves all remaining (a.md and c.md)
            window.press("alt-shift-y", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).pending_ws_approvals.is_empty());
            assert_eq!(std::fs::read_to_string(ws_story.join("a.md")).unwrap(), "# Alpha\n");
            assert_eq!(std::fs::read_to_string(ws_story.join("b.md")).unwrap(), "# Beta\n");
            assert_eq!(std::fs::read_to_string(ws_story.join("c.md")).unwrap(), "# Gamma\n");

            // 5. `/scaffold business` on a fresh workspace creates all business planning files & opens executive summary
            app_entity.update(cx, |app, cx| {
                let biz_str = ws_biz.to_string_lossy().to_string();
                app.ws_dir_input
                    .update(cx, |inp, cx| inp.set_value(biz_str, window, cx));
                app.attach_workspace_from_input(window, cx);
                app.set_prompt_text_at("/scaffold business".to_string(), 18, true, window, cx);
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            assert!(ws_biz.join("01-executive-summary.md").is_file());
            assert!(ws_biz.join("05-financials.csv").is_file());
            assert!(ws_biz.join("assumptions.yaml").is_file());
            assert!(ws_biz.join("glossary.md").is_file());
            assert_eq!(
                app_entity.read(cx).workspace_active_doc.as_deref(),
                Some("01-executive-summary.md")
            );

            // 6. Lexicon search: Backspace works cleanly inside search box, and misspellings show
            //    selectable "Did you mean…" list -> Enter picks word -> lists & navigates synonyms!
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at(String::new(), 0, true, window, cx);
            });
            window.press("alt-l", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).lexicon_search_focused(window, cx));
            app_entity.update(cx, |app, cx| {
                app.lexicon_search_input
                    .update(cx, |inp, cx| inp.set_value("brghtx", window, cx));
            });
            window.press("backspace", cx);
            window.render_frame(cx);
            assert!(
                app_entity.read(cx).lexicon_open,
                "Backspace inside search box must not close or accept synonym"
            );
            assert_eq!(
                app_entity.read(cx).lexicon_search_input.read(cx).value().as_str(),
                "brght"
            );
            // Submit misspelled "brght" -> shows fuzzy suggestions with "bright" at index 0
            window.press("enter", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity
                    .read(cx)
                    .lexicon_suggestions
                    .first()
                    .map(String::as_str),
                Some("bright")
            );
            assert!(window.find("lexicon-didyoumean-0").visible());
            // Press Enter to pick "bright" -> clears suggestions and lists synonyms to navigate!
            window.press("enter", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).lexicon_suggestions.is_empty());
            assert_eq!(
                app_entity.read(cx).active_lexicon_word().as_deref(),
                Some("bright")
            );
            assert!(app_entity.read(cx).lexicon_candidates.len() >= 2);
            window.press("down", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).lexicon_selected_idx, 1);
            let picked_syn = app_entity.read(cx).lexicon_candidates[1].word.clone();
            window.press("enter", cx);
            window.render_frame(cx);
            assert!(!app_entity.read(cx).lexicon_open);
            assert_eq!(
                app_entity.read(cx).prompt_input.read(cx).value().as_str(),
                picked_syn.as_str()
            );

            // 7. Alt+E quick-undo toggle: unchanged Alt+E clears/restores prompt; edited Alt+E warns & keeps edits
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at(String::new(), 0, true, window, cx);
            });
            window.press("alt-e", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).editing_ws_file.as_deref(),
                Some("01-executive-summary.md")
            );
            assert!(!app_entity.read(cx).prompt_input.read(cx).value().is_empty());
            // Pressing Alt+E again with NO edits clears prompt & exits editor mode cleanly
            window.press("alt-e", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).editing_ws_file.is_none());
            assert_eq!(app_entity.read(cx).prompt_input.read(cx).value().as_str(), "");

            // Open again with Alt+E, make an edit, then press Alt+E -> warns & suggests Ctrl+L!
            window.press("alt-e", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).editing_ws_file.is_some());
            app_entity.update(cx, |app, cx| {
                let mut cur = app.prompt_input.read(cx).value().to_string();
                cur.push_str("\n- Edited line\n");
                app.set_prompt_text_at(cur, 0, true, window, cx);
            });
            window.press("alt-e", cx);
            window.render_frame(cx);
            assert!(
                app_entity.read(cx).editing_ws_file.is_some(),
                "Alt+E must NOT discard unsaved edits"
            );
            assert!(
                app_entity.read(cx).status_text.contains("Ctrl+L"),
                "Status warning should suggest Ctrl+L, got: {}",
                app_entity.read(cx).status_text
            );
            // Ctrl+L still discards cleanly
            window.press("ctrl-l", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).editing_ws_file.is_none());

            // 8. Alt+L focus & Esc reliability: clicking buttons inside popover OR opening in Vim Insert/Normal
            //    must always close cleanly on Esc without needing the mouse!
            app_entity.update(cx, |app, cx| {
                app.vim_enabled = true;
                app.vim.mode = VimMode::Insert;
                app.set_prompt_text_at("bright".to_string(), 3, true, window, cx);
            });
            window.press("alt-l", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).lexicon_open);
            // Click buttons inside the popover (register + tab), then press Esc -> must close!
            window.click("lexicon-register-btn", cx);
            window.render_frame(cx);
            window.click("lexicon-tab-btn", cx);
            window.render_frame(cx);
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(
                !app_entity.read(cx).lexicon_open,
                "Esc must close Lexicon popover even after clicking popover buttons in Vim Insert mode"
            );
            // Also verify Esc closes when opened on empty prompt (search input focused) after clicking Lookup
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at(String::new(), 0, true, window, cx);
            });
            window.press("alt-l", cx);
            window.render_frame(cx);
            app_entity.update(cx, |app, cx| {
                app.lexicon_search_input
                    .update(cx, |inp, cx| inp.set_value("bright", window, cx));
            });
            window.click("lexicon-lookup-btn", cx);
            window.render_frame(cx);
            window.press("escape", cx);
            window.render_frame(cx);
            assert!(
                !app_entity.read(cx).lexicon_open,
                "Esc must close Lexicon popover after clicking Lookup button"
            );
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[gpui_kit::test]
    fn phase9_csv_delimited_config_excel_sheets_surgical_patch_and_pagination(
        cx: &mut TestAppContext,
    ) {
        let _ = cx.update(|cx| {
            gpui_kit::init(cx);
            bind_keys(cx);
        });

        let tmp_dir = std::env::temp_dir().join(format!(
            "jinrai-phase9-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws_dir = tmp_dir.join("ws");
        std::fs::create_dir_all(&ws_dir).unwrap();

        // 1. Pipe-delimited headerless CSV + caret-delimited custom CSV + 450-row CSV for pagination
        std::fs::write(
            ws_dir.join("deals.csv"),
            "101|Acme Corp|$12,500\n102|Beta LLC|$8,400\n",
        )
        .unwrap();
        std::fs::write(
            ws_dir.join("caret.csv"),
            "Region^Units^Revenue\nNorth^40^8000\nSouth^65^13000\n",
        )
        .unwrap();
        let mut big_csv = String::from("id,label,amount\n");
        for i in 1..=450 {
            big_csv.push_str(&format!("{i},item_{i},{}\n", i * 10));
        }
        std::fs::write(ws_dir.join("large.csv"), big_csv).unwrap();

        let cfg_path = tmp_dir.join("config.toml");
        let db_path = tmp_dir.join("jinrai.db");
        let cfg = JinraiConfig::load_or_create(&cfg_path).unwrap();
        let store = JinraiStore::open(&db_path).unwrap();
        let s1 = store
            .create_session("Planning", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .update_session_workspace(&s1.id, Some(&ws_dir.to_string_lossy()), false, None)
            .unwrap();

        let rt = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let mut app_entity: Option<Entity<JinraiApp>> = None;
        let window_handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| {
                JinraiApp::new(
                    rt.clone(),
                    cfg,
                    Some(cfg_path.clone()),
                    store,
                    false,
                    window,
                    cx,
                )
            });
            app_entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app_entity = app_entity.unwrap();

        cx.update_window(window_handle.into(), |_, window, cx| {
            // 1. Open pipe-delimited headerless CSV -> auto-detects `|` and generates col_1, col_2, col_3
            app_entity.update(cx, |app, cx| {
                app.open_workspace_doc("deals.csv", Some(window), cx);
            });
            window.render_frame(cx);
            assert!(window.find("jinrai-table-viewer").visible());
            assert!(window.find("jinrai-table-delim-bar").visible());
            assert!(window.find("jinrai-table-summary-bar").visible());
            {
                let app = app_entity.read(cx);
                let wb = app.active_table.as_ref().unwrap();
                assert_eq!(wb.delimited.unwrap().delimiter, b'|');
                assert!(!wb.delimited.unwrap().has_header);
                let cols = &wb.sheets[0].columns;
                assert_eq!(cols[0].key, "col_1");
                assert_eq!(cols[1].key, "col_2");
                assert_eq!(cols[2].key, "col_3");
                assert_eq!(cols[2].col_type, ColumnType::Currency);
            }

            // Toggle Header ON / OFF and Quotes / Write policy via UI buttons
            window.click("table-toggle-header-btn", cx);
            window.render_frame(cx);
            assert!(
                app_entity
                    .read(cx)
                    .active_table
                    .as_ref()
                    .unwrap()
                    .delimited
                    .unwrap()
                    .has_header
            );
            window.click("table-toggle-header-btn", cx);
            window.render_frame(cx);
            assert!(
                !app_entity
                    .read(cx)
                    .active_table
                    .as_ref()
                    .unwrap()
                    .delimited
                    .unwrap()
                    .has_header
            );
            window.click("table-write-quote-select", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity.read(cx).active_picker,
                Some(PickerKind::TableWriteQuotes)
            );
            app_entity.update(cx, |app, cx| {
                app.picker_search_input
                    .update(cx, |inp, cx| inp.set_value("All", window, cx));
                app.recompute_picker_matches(cx);
            });
            window.press("enter", cx);
            window.render_frame(cx);
            assert_eq!(
                app_entity
                    .read(cx)
                    .active_table
                    .as_ref()
                    .unwrap()
                    .delimited
                    .unwrap()
                    .quote_on_write,
                QuoteWritePolicy::Always
            );

            // 2. Custom delimiter `^` on caret.csv via Delimiter dropdown picker
            app_entity.update(cx, |app, cx| {
                app.open_workspace_doc("caret.csv", Some(window), cx);
            });
            window.render_frame(cx);
            window.click("table-delim-select", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_picker, Some(PickerKind::TableDelimiter));
            app_entity.update(cx, |app, cx| {
                app.picker_search_input
                    .update(cx, |inp, cx| inp.set_value("^", window, cx));
                app.recompute_picker_matches(cx);
            });
            window.press("enter", cx);
            window.render_frame(cx);
            {
                let app = app_entity.read(cx);
                let wb = app.active_table.as_ref().unwrap();
                assert_eq!(wb.delimited.unwrap().delimiter, b'^');
                assert_eq!(wb.sheets[0].columns.len(), 3);
                assert_eq!(wb.sheets[0].columns[2].key, "revenue");
            }

            // 3. Markdown toggle (Ctrl+Shift+M) flips Table Grid <-> Raw CSV cleanly (no separate button!)
            assert!(window.find("jinrai-table-viewer").visible());
            window.press("ctrl-shift-m", cx);
            window.render_frame(cx);
            assert!(
                window.try_find("jinrai-table-viewer").is_none(),
                "Turning Markdown toggle OFF must show Raw view for CSV"
            );
            window.press("ctrl-shift-m", cx);
            window.render_frame(cx);
            assert!(window.find("jinrai-table-viewer").visible());

            // 4. Export caret.csv -> caret.xlsx: button hides once caret.xlsx exists!
            //    And opening caret.xlsx hides -> .csv because caret.csv already exists!
            assert!(window.find("table-export-xlsx-btn").visible());
            window.click("table-export-xlsx-btn", cx);
            window.render_frame(cx);
            assert!(ws_dir.join("caret.xlsx").is_file());
            assert!(
                window.try_find("table-export-xlsx-btn").is_none(),
                "Export -> .xlsx button must be hidden when target .xlsx already exists"
            );

            app_entity.update(cx, |app, cx| {
                app.open_workspace_doc("caret.xlsx", Some(window), cx);
            });
            window.render_frame(cx);
            assert!(
                window.try_find("table-export-csv-btn").is_none(),
                "Export -> .csv button must be hidden when target .csv already exists"
            );
            assert_eq!(
                app_entity.read(cx).active_table.as_ref().unwrap().kind,
                TableFileKind::Xlsx
            );

            let llm_reply = r#"```jinrai-table path="caret.xlsx" sheet="caret"
{"ops": [
  {"op": "add_column", "header": "Avg Price", "values": ["=C2/B2", "=C3/B3"]},
  {"op": "add_row", "values": ["West", 50, 10500, "=C4/B4"]},
  {"op": "add_sheet", "name": "Summary", "headers": ["Metric", "Value"], "rows": [["Total Regions", 3]]}
]}
```"#;
            let patches = extract_table_patches(llm_reply, Some("caret.xlsx"));
            assert_eq!(patches.len(), 1);
            app_entity.update(cx, |app, cx| {
                app.propose_or_apply_table_patches(patches, cx);
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).pending_ws_approvals.len(), 1);
            assert!(window.find("jinrai-ws-approval-bar").visible());
            assert!(app_entity.read(cx).doc_content.contains("```diff"));

            // Approve with Alt+Y -> writes real .xlsx with backup and reloads both sheets!
            window.press("alt-y", cx);
            window.render_frame(cx);
            assert!(app_entity.read(cx).pending_ws_approvals.is_empty());
            assert!(window.find("jinrai-table-viewer").visible());
            {
                let app = app_entity.read(cx);
                let wb = app.active_table.as_ref().unwrap();
                assert_eq!(wb.sheets.len(), 2);
                assert_eq!(wb.sheets[0].rows.len(), 3);
                assert_eq!(wb.sheets[0].columns[3].key, "avg_price");
                assert_eq!(wb.sheets[1].name, "Summary");
            }
            // Switch to 2nd sheet tab via click
            window.click("table-sheet-tab-1", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_table_sheet, 1);

            // 4. Windowed pagination on 450-row CSV (200 rows per page)
            app_entity.update(cx, |app, cx| {
                app.open_workspace_doc("large.csv", Some(window), cx);
            });
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_table_page, 0);
            assert!(window.find("table-page-next-btn").visible());
            window.click("table-page-next-btn", cx);
            window.render_frame(cx);
            assert_eq!(app_entity.read(cx).active_table_page, 1);

            // 5. `/table` slash command prints summary report to Results
            app_entity.update(cx, |app, cx| {
                app.set_prompt_text_at("/table".to_string(), 6, true, window, cx);
                app.send_prompt(window, cx);
            });
            window.render_frame(cx);
            assert!(
                app_entity
                    .read(cx)
                    .turns
                    .last()
                    .unwrap()
                    .content
                    .contains("Active Table File: `large.csv`")
            );
        })
        .unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
