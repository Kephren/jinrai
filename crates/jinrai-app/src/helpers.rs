use crate::*;

pub(crate) const AUTO_SYMBOL: &str = "✦";

pub(crate) const TOOLTIP_MAX_COLS: usize = 56;
pub(crate) const TOOLTIP_MAX_LINES: usize = 10;
pub(crate) const TOOLTIP_MAX_WIDTH_PX: f32 = 400.0;

/// Word-wrap and line-cap tooltip text so no tooltip ever overflows past the viewport
/// (covers both `Button::tooltip(...)` and custom `div().tooltip(...)` builders).
pub(crate) fn wrap_tooltip_text(text: &str, max_cols: usize, max_lines: usize) -> String {
    let max_cols = max_cols.max(12);
    let max_lines = max_lines.max(1);
    let mut out: Vec<String> = Vec::new();
    let mut truncated = false;

    'outer: for raw_line in text.split('\n') {
        let trimmed_end = raw_line.trim_end();
        if trimmed_end.is_empty() {
            if out.len() >= max_lines {
                truncated = true;
                break 'outer;
            }
            if !out.is_empty() && !out.last().is_some_and(|l| l.is_empty()) {
                out.push(String::new());
            }
            continue;
        }
        let mut cur = String::new();
        let mut cur_len: usize = 0;

        for word in trimmed_end.split_whitespace() {
            let mut rem = word;
            while !rem.is_empty() {
                let rem_chars = rem.chars().count();
                let need = if cur.is_empty() {
                    rem_chars
                } else {
                    cur_len + 1 + rem_chars
                };
                if need <= max_cols {
                    if !cur.is_empty() {
                        cur.push(' ');
                        cur_len += 1;
                    }
                    cur.push_str(rem);
                    cur_len += rem_chars;
                    rem = "";
                } else if !cur.is_empty() {
                    if out.len() >= max_lines {
                        truncated = true;
                        break 'outer;
                    }
                    out.push(std::mem::take(&mut cur));
                    cur_len = 0;
                } else {
                    let chars: Vec<(usize, char)> = rem.char_indices().collect();
                    let limit = max_cols.min(chars.len());
                    let mut split_char_idx = limit;
                    if limit >= 10 {
                        for k in (limit / 2..limit).rev() {
                            if matches!(chars[k].1, '/' | '\\' | '-' | '_' | ':') {
                                split_char_idx = k + 1;
                                break;
                            }
                        }
                    }
                    let byte_end = if split_char_idx < chars.len() {
                        chars[split_char_idx].0
                    } else {
                        rem.len()
                    };
                    if out.len() >= max_lines {
                        truncated = true;
                        break 'outer;
                    }
                    out.push(rem[..byte_end].to_string());
                    rem = &rem[byte_end..];
                }
            }
        }
        if !cur.is_empty() {
            if out.len() >= max_lines {
                truncated = true;
                break 'outer;
            }
            out.push(cur);
        }
    }

    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }

    if truncated && let Some(last) = out.last_mut() {
        let chars: Vec<char> = last.chars().collect();
        if chars.len() >= max_cols {
            let head: String = chars[..max_cols - 1].iter().collect();
            *last = format!("{}…", head.trim_end());
        } else if !last.ends_with('…') {
            last.push('…');
        }
    }

    out.join("\n")
}

/// Format any tooltip string into compact, wrapped lines safe for `Button::tooltip(...)`.
pub(crate) fn compact_tooltip(text: impl AsRef<str>) -> String {
    wrap_tooltip_text(text.as_ref(), TOOLTIP_MAX_COLS, TOOLTIP_MAX_LINES)
}

/// Build a width-capped, cleanly wrapped `gpui-component` `Tooltip` view for `div().tooltip(...)`.
pub(crate) fn build_tooltip(
    text: impl AsRef<str>,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::gpui::AnyView {
    let wrapped = wrap_tooltip_text(text.as_ref(), TOOLTIP_MAX_COLS, TOOLTIP_MAX_LINES);
    gpui_kit::component::tooltip::Tooltip::new(wrapped)
        .max_w(px(TOOLTIP_MAX_WIDTH_PX))
        .build(window, cx)
}

pub(crate) const LLM_TIMEOUT_PRESETS: &[u64] = &[15, 30, 60, 120, 180, 300, 600, 900, 1800];
pub(crate) const COMFY_TIMEOUT_PRESETS: &[u64] = &[60, 120, 300, 600, 900, 1200, 1800, 3600];

pub(crate) fn format_timeout_picker_value(timeout_secs: Option<u64>, auto_default: u64) -> String {
    match timeout_secs {
        None => format!("Auto ({auto_default}s) {AUTO_SYMBOL}"),
        Some(0) => "Unlimited (∞)".to_string(),
        Some(secs) => {
            if secs >= 3600 && secs % 3600 == 0 {
                format!("{secs}s ({}h)", secs / 3600)
            } else if secs >= 60 && secs % 60 == 0 {
                format!("{secs}s ({}m)", secs / 60)
            } else {
                format!("{secs}s")
            }
        }
    }
}

pub(crate) fn parse_timeout_picker_label(label: &str) -> Option<Option<u64>> {
    let t = label.trim();
    if is_auto_dropdown_label(t) || t.to_ascii_lowercase().starts_with("auto") {
        return Some(None);
    }
    let low = t.to_ascii_lowercase();
    if low.starts_with("unlimited") || low == "0" || low == "0s" || low == "∞" {
        return Some(Some(0));
    }
    let head = t.split_whitespace().next().unwrap_or(t);
    let num = head.trim_end_matches('s').trim().parse::<u64>().ok()?;
    Some(Some(num))
}

pub(crate) fn build_timeout_picker_items(
    current: Option<u64>,
    auto_default: u64,
    presets: &[u64],
) -> (Vec<SharedString>, usize) {
    let mut values: Vec<Option<u64>> = Vec::with_capacity(presets.len() + 3);
    values.push(None);
    for &p in presets {
        values.push(Some(p));
    }
    if let Some(cur) = current
        && cur > 0
        && !presets.contains(&cur)
    {
        let insert_pos = values
            .iter()
            .skip(1)
            .position(|v| v.is_some_and(|x| x > cur))
            .map(|i| i + 1)
            .unwrap_or(values.len());
        values.insert(insert_pos, Some(cur));
    }
    values.push(Some(0));
    let items: Vec<SharedString> = values
        .iter()
        .map(|&v| SharedString::from(format_timeout_picker_value(v, auto_default)))
        .collect();
    let idx = values.iter().position(|&v| v == current).unwrap_or(0);
    (items, idx)
}

pub(crate) fn step_timeout_preset(
    current: Option<u64>,
    auto_default: u64,
    presets: &[u64],
    delta: i32,
) -> Option<u64> {
    if delta > 0 {
        match current {
            Some(0) => Some(0),
            Some(cur) => presets
                .iter()
                .copied()
                .find(|&p| p > cur)
                .map(Some)
                .unwrap_or(Some(0)),
            None => presets
                .iter()
                .copied()
                .find(|&p| p > auto_default)
                .map(Some)
                .unwrap_or(Some(0)),
        }
    } else {
        match current {
            Some(0) => presets.last().copied().or(Some(auto_default)),
            Some(cur) => presets
                .iter()
                .rev()
                .copied()
                .find(|&p| p < cur)
                .or_else(|| presets.first().copied())
                .or(Some(cur)),
            None => presets
                .iter()
                .rev()
                .copied()
                .find(|&p| p < auto_default)
                .or_else(|| presets.first().copied()),
        }
    }
}

pub(crate) const DEFAULT_OLLAMA_CTX: u32 = 65536;

pub(crate) const DEFAULT_OLLAMA_TEMP: &str = "0.8";

pub(crate) const DEFAULT_OLLAMA_REP: &str = "1.1";

/// Formats a filesystem path with `~` replacing the user's home directory when applicable.
pub(crate) fn display_tilde_path(path: &std::path::Path) -> String {
    let raw = path.display().to_string();
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let home_str = PathBuf::from(home).display().to_string();
        if !home_str.is_empty() && raw.starts_with(&home_str) {
            let rest = &raw[home_str.len()..];
            if rest.is_empty() {
                return "~".to_string();
            }
            if rest.starts_with('/') || rest.starts_with('\\') {
                return format!("~{rest}");
            }
        }
    }
    raw
}

/// Returns the OS-native, `~`-abbreviated config path for UI labels/tooltips (read-only).
/// - macOS: `~/Library/Application Support/ai.jinr.jinrai/<rel>`
/// - Linux: `~/.config/jinrai/<rel>` (respecting `XDG_CONFIG_HOME`)
pub(crate) fn display_config_subpath(rel: &str) -> String {
    if let Some(dir) = JinraiConfig::config_dir_path_no_create() {
        let p = if rel.is_empty() { dir } else { dir.join(rel) };
        return display_tilde_path(&p);
    }
    let base = if cfg!(target_os = "macos") {
        "~/Library/Application Support/ai.jinr.jinrai"
    } else {
        "~/.config/jinrai"
    };
    if rel.is_empty() {
        base.to_string()
    } else {
        format!("{base}/{rel}")
    }
}

/// Returns the OS-native, `~`-abbreviated local data path for UI labels/tooltips (read-only).
/// - macOS: `~/Library/Application Support/ai.jinr.jinrai/<rel>`
/// - Linux: `~/.local/share/jinrai/<rel>` (respecting `XDG_DATA_HOME`)
pub(crate) fn display_data_subpath(rel: &str) -> String {
    if let Some(dir) = JinraiConfig::data_dir_path_no_create() {
        let p = if rel.is_empty() { dir } else { dir.join(rel) };
        return display_tilde_path(&p);
    }
    let base = if cfg!(target_os = "macos") {
        "~/Library/Application Support/ai.jinr.jinrai"
    } else {
        "~/.local/share/jinrai"
    };
    if rel.is_empty() {
        base.to_string()
    } else {
        format!("{base}/{rel}")
    }
}


pub(crate) fn is_auto_dropdown_label(s: &str) -> bool {
    let t = s.trim();
    t.is_empty() || t == AUTO_SYMBOL || t.ends_with(AUTO_SYMBOL) || t.eq_ignore_ascii_case("auto")
}


pub(crate) fn format_default_with_star(val: &str) -> SharedString {
    SharedString::from(format!("{val} {AUTO_SYMBOL}"))
}


pub(crate) fn format_float_clean(v: f64) -> String {
    let s = format!("{v:.2}");
    let trimmed = s.trim_end_matches('0');
    if trimmed.ends_with('.') {
        format!("{trimmed}0")
    } else {
        trimmed.to_string()
    }
}


pub(crate) fn format_comfy_mp_item(val: &str) -> SharedString {
    SharedString::from(val.to_string())
}

pub(crate) fn format_comfy_batch_item(n: u8) -> SharedString {
    SharedString::from(format!("×{n}"))
}

pub(crate) fn format_comfy_steps_item(val: &str) -> SharedString {
    SharedString::from(val.to_string())
}

pub(crate) fn format_comfy_cfg_item(val: &str) -> SharedString {
    SharedString::from(val.to_string())
}

pub(crate) fn parse_comfy_mp_label(s: &str) -> Option<f32> {
    let t = s.trim();
    if is_auto_dropdown_label(t) {
        return None;
    }
    let cleaned = t
        .trim_end_matches("MP")
        .trim_end_matches("mp")
        .trim();
    cleaned.parse::<f32>().ok().map(|v| v.clamp(0.25, 16.0))
}

pub(crate) fn parse_comfy_batch_label(s: &str) -> Option<u8> {
    let cleaned = s
        .trim()
        .trim_start_matches('×')
        .trim_start_matches('x')
        .trim_start_matches('X')
        .trim();
    cleaned.parse::<u8>().ok().map(|v| v.clamp(1, 4))
}

pub(crate) fn parse_comfy_steps_label(s: &str) -> Option<u32> {
    let t = s.trim();
    if is_auto_dropdown_label(t) {
        return None;
    }
    let cleaned = t
        .trim_end_matches("st")
        .trim_end_matches("steps")
        .trim();
    cleaned.parse::<u32>().ok()
}

pub(crate) fn parse_comfy_cfg_label(s: &str) -> Option<f32> {
    let t = s.trim();
    if is_auto_dropdown_label(t) {
        return None;
    }
    let cleaned = t
        .strip_prefix("cfg")
        .or_else(|| t.strip_prefix("CFG"))
        .unwrap_or(t)
        .trim();
    cleaned.parse::<f32>().ok()
}

pub(crate) fn compact_aspect_ratio_label(s: &str) -> String {
    let trimmed = s.trim();
    let has_star = trimmed.ends_with(AUTO_SYMBOL);
    let body = trimmed.trim_end_matches(AUTO_SYMBOL).trim();
    let short = body.split(" (").next().unwrap_or(body).trim();
    if has_star {
        format!("{short} {AUTO_SYMBOL}")
    } else {
        short.to_string()
    }
}

pub(crate) fn comfy_default_mp_label(wf: Option<&ComfyWorkflowSummary>) -> SharedString {
    match wf.and_then(|w| w.info.defaults.megapixels) {
        Some(mp) => format_default_with_star(&format_float_clean(mp)),
        None => format_default_with_star("1.0"),
    }
}


pub(crate) fn comfy_default_ar_label(wf: Option<&ComfyWorkflowSummary>) -> SharedString {
    match wf.and_then(|w| w.info.defaults.aspect_ratio.as_deref()) {
        Some(ar) if !ar.trim().is_empty() => format_default_with_star(ar.trim()),
        _ => format_default_with_star("1:1 (Square)"),
    }
}


pub(crate) fn comfy_default_steps_label(wf: Option<&ComfyWorkflowSummary>) -> SharedString {
    match wf.and_then(|w| w.info.defaults.steps) {
        Some(steps) => format_default_with_star(&steps.to_string()),
        None => SharedString::from(AUTO_SYMBOL),
    }
}


pub(crate) fn comfy_default_cfg_label(wf: Option<&ComfyWorkflowSummary>) -> SharedString {
    match wf.and_then(|w| w.info.defaults.cfg) {
        Some(cfg) => format_default_with_star(&format_float_clean(cfg)),
        None => SharedString::from(AUTO_SYMBOL),
    }
}


pub(crate) fn comfy_default_str_label(val: Option<&str>) -> SharedString {
    match val.map(str::trim).filter(|s| !s.is_empty()) {
        Some(v) => format_default_with_star(v),
        None => SharedString::from(AUTO_SYMBOL),
    }
}


pub(crate) const COMFY_MP_PRESETS: &[&str] = &[
    "0.5", "0.75", "1.0", "1.25", "1.5", "2.0", "2.5", "3.0", "4.0",
];

pub(crate) fn hsla_to_hex(c: Hsla) -> String {
    let rgb = c.to_rgb();
    let r = (rgb.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgb.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgb.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub(crate) fn diagram_palette_from_theme(theme: &Theme) -> DiagramPalette {
    DiagramPalette {
        bg: hsla_to_hex(theme.background),
        surface: hsla_to_hex(theme.secondary),
        fg: hsla_to_hex(theme.foreground),
        muted: hsla_to_hex(theme.muted_foreground),
        border: hsla_to_hex(theme.border),
        accent: hsla_to_hex(theme.primary),
        series: [
            hsla_to_hex(theme.primary),
            hsla_to_hex(theme.chart_2),
            hsla_to_hex(theme.chart_3),
            hsla_to_hex(theme.chart_4),
            hsla_to_hex(theme.chart_5),
            hsla_to_hex(theme.chart_1),
        ],
    }
}

pub(crate) const COMFY_STEPS_PRESETS: &[&str] = &["4", "6", "8", "12", "16", "20", "25", "30", "40"];

pub(crate) const COMFY_CFG_PRESETS: &[&str] = &["1.0", "1.5", "2.0", "2.5", "3.0", "4.0", "5.0", "7.0"];


pub(crate) const CTX_PRESETS: &[Option<u32>] = &[
    None,
    Some(2048),
    Some(4096),
    Some(8192),
    Some(16384),
    Some(32768),
    Some(65536),
    Some(131072),
    Some(262144),
];

pub(crate) const TEMP_PRESETS: &[Option<f32>] = &[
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

pub(crate) const REP_PRESETS: &[Option<f32>] = &[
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


pub(crate) fn ctx_to_label(val: Option<u32>, default_ctx: Option<u32>) -> SharedString {
    match val {
        None => format_default_with_star(&default_ctx.unwrap_or(DEFAULT_OLLAMA_CTX).to_string()),
        Some(c) => SharedString::from(c.to_string()),
    }
}


pub(crate) fn parse_ctx_label(s: &str) -> Option<u32> {
    let t = s.trim();
    if is_auto_dropdown_label(t) {
        None
    } else {
        t.parse::<u32>().ok().filter(|&n| n >= 256)
    }
}


pub(crate) fn temp_to_label_for_model(val: Option<f32>, model: &str) -> SharedString {
    match val {
        None => {
            if let Some(hint) = model_family_hint(model) {
                format_default_with_star(&format!("{:.1}", hint.recommended_temp))
            } else {
                format_default_with_star(DEFAULT_OLLAMA_TEMP)
            }
        }
        Some(t) => SharedString::from(format!("{t:.1}")),
    }
}


pub(crate) fn parse_temp_label(s: &str) -> Option<f32> {
    let t = s.trim();
    if is_auto_dropdown_label(t) {
        None
    } else {
        t.parse::<f32>().ok().map(|v| v.clamp(0.0, 2.0))
    }
}


pub(crate) fn rep_to_label_for_model(val: Option<f32>, model: &str) -> SharedString {
    match val {
        None => {
            if let Some(hint) = model_family_hint(model) {
                format_default_with_star(&format_float_clean(f64::from(hint.recommended_rep)))
            } else {
                format_default_with_star(DEFAULT_OLLAMA_REP)
            }
        }
        Some(r) => SharedString::from(format_float_clean(f64::from(r))),
    }
}


pub(crate) fn rep_to_label(val: Option<f32>) -> SharedString {
    rep_to_label_for_model(val, "")
}


pub(crate) fn parse_rep_label(s: &str) -> Option<f32> {
    let t = s.trim();
    if is_auto_dropdown_label(t) {
        None
    } else {
        t.parse::<f32>().ok().map(|v| v.clamp(0.5, 2.0))
    }
}


pub(crate) const DEFAULT_WELCOME_DOC: &str = r#"# jinr.ai — Workspace Preview

> **迅雷 (*Jinrai*)** — *It really zaps the Ollama's @$$!*

This full-height **Document Column** (`Alt+D`) spans from the shared **Response Header** down to the bottom of the app, rendering in lockstep with **`Rich`** (`Ctrl+Shift+R`).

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
| `Ctrl+Space` | Text, spelling, grammar, doc, and image completions (never opens commands) |
| `Alt+L` | Open offline Dictionary & Thesaurus for word under cursor (Vim `K`) |
| `Ctrl+J` | Next item in active popup, picker, or search list |
| `Ctrl+K` | Open cursor Command Popover (in Prompt) / Previous item in active popup |
| `Tab` | Accept Fish ghost, completion, or Vim `:` Ex-command completion |
| `Right` | Accept Fish ghost suggestion at end of line |
| `Ctrl+Shift+V` | Paste into Prompt or active input |
| `/` | Open cursor Command Popover (at whitespace boundary in Prompt) |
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
| `Alt+Shift+Up` | Move active session up in sidebar (`⌘+⌥+Shift+↑` on macOS) |
| `Alt+Shift+Down` | Move active session down in sidebar (`⌘+⌥+Shift+↓` on macOS) |
| `Ctrl+Shift+R` | Toggle Rich (Formatted / Table Grid / Structured) vs Raw view |
| `Ctrl+Shift+H` | Toggle Brief mode (collapse thinking) |
| `Ctrl+Shift+I` | Toggle inline Images |
| `Ctrl+Shift+T` | Toggle Thinking mode |
| `Ctrl+Shift+G` | Toggle Diffusion / ComfyUI |
| `Ctrl+Shift+W` | Toggle per-session Search (`/search-web` & `/search-picture` — independent of Global Online) |
| `Alt+A` | Open Unified Providers modal (Chat / LLM tab) |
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
| `Alt+G` | Open Unified Providers modal (Studio / ComfyUI tab) |
| `Alt+D` | Toggle Document |
| `Alt+Shift+D` | Toggle Conversation ↔ Collage layout (`Results` + `Deck` over `Prompt` + `Document`) |
| `Alt+W` | Open Workspace Manager modal |
| `Ctrl+P` | Open Workspace file switcher |
| `Alt+Left` / `Alt+Right` | 2D Dataspace Breadth: prev / next sibling at current depth (Files, Sheets, Pages, Slides, Sections, Rows, Cells — `⌘+⌥+←`/`→` on macOS) |
| `Alt+Up` / `Alt+Down` | 2D Dataspace Depth: ascend to parent / descend into child (`⌘+⌥+↑`/`↓` on macOS) |
| `Alt+.` | Insert focused Dataspace node address at Prompt cursor without disturbing draft (`⌘+⌥+.` on macOS) |
| `Alt+Shift+.` | Insert full `file::node` canonical Dataspace address at Prompt cursor (`⌘+⌥+Shift+.` on macOS) |
| `Alt+E` | Edit active Workspace file or Table Grid in Prompt (`Ctrl+Enter` commits, `Ctrl+L` discards) |
| `Alt+Shift+E` | Pluck focused snippet (MD section, Table row/col/cell, or JSON/YAML/TOML/XML node) into Prompt |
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


pub(crate) fn fnv1a_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}


/// Optimal string alignment (Damerau-Levenshtein) distance supporting insertions,
/// deletions, substitutions, and adjacent character transpositions (e.g. `shrotcut` -> `shortcut`).
pub(crate) fn damerau_levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (m, n) = (a.len(), b.len());
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for (i, row) in dp.iter_mut().enumerate().take(m + 1) {
        row[0] = i;
    }
    for (j, cell) in dp[0].iter_mut().enumerate().take(n + 1) {
        *cell = j;
    }
    for i in 1..=m {
        for j in 1..=n {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(dp[i - 2][j - 2] + 1);
            }
            dp[i][j] = best;
        }
    }
    dp[m][n]
}


/// True when `needle` is a tight, first-char-anchored ordered subsequence of `word`
/// (e.g. `plk` -> `pluck`, `wsp` -> `workspace`, `thsr` -> `thesaurus`).
pub(crate) fn is_anchored_subsequence(needle: &str, word: &str) -> bool {
    let n: Vec<char> = needle.chars().collect();
    let w: Vec<char> = word.chars().collect();
    if n.len() < 3 || n.len() > w.len() || n[0] != w[0] {
        return false;
    }
    let mut ni = 0usize;
    for (wi, &wc) in w.iter().enumerate() {
        if wc == n[ni] {
            ni += 1;
            if ni == n.len() {
                return wi + 1 <= n.len() * 2 + 2;
            }
        }
    }
    false
}


/// Fuzzy & typo-tolerant matcher for the Shortcuts / Vim Help modal.
/// Every whitespace-separated token in `query` must match via:
/// 1. Exact or compact-key substring (`ctrl+shift+z`, `:wq`, `ciw`)
/// 2. Key-combo initials (`csz` -> `Ctrl + Shift + Z`, `ase` -> `Alt + Shift + E`)
/// 3. Word/prefix Damerau-Levenshtein typo tolerance (1 edit for len 4..=5, 2 edits for len >= 6)
/// 4. Tight anchored subsequence inside a word (`plk` -> `pluck`, `wsp` -> `workspace`)
pub(crate) fn help_row_matches_fuzzy(card_title: &str, combo: &str, desc: &str, query: &str) -> bool {
    let q = query.trim();
    if q.is_empty() {
        return true;
    }
    let hay = format!("{card_title} {combo} {desc}").to_ascii_lowercase();
    let hay_compact = hay.replace(" + ", "+");
    let combo_compact = combo.to_ascii_lowercase().replace(" + ", "+");
    let combo_initials: String = combo_compact
        .split('+')
        .filter_map(|part| part.trim().chars().next())
        .collect();
    let words: Vec<&str> = hay
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != ':')
        .filter(|w| !w.is_empty())
        .collect();

    q.split_whitespace().all(|raw_tok| {
        let low = raw_tok.to_ascii_lowercase();
        let compact = low.replace(" + ", "+");
        // 1. Exact or compact substring
        if hay.contains(&low) || hay_compact.contains(&compact) {
            return true;
        }
        let tlen = low.chars().count();
        // 2. Key-combo initials (`csz` -> `Ctrl + Shift + Z`)
        if tlen >= 2
            && combo_initials.len() >= 2
            && low.chars().all(|c| c.is_ascii_alphanumeric())
            && combo_initials == low
        {
            return true;
        }
        // 3. Word & word-prefix Damerau-Levenshtein typo tolerance (len >= 4)
        if tlen >= 4 {
            let max_dist = if tlen >= 6 { 2 } else { 1 };
            for &word in &words {
                let wlen = word.chars().count();
                if wlen + max_dist < tlen {
                    continue;
                }
                // Check full word when lengths are compatible
                if wlen.abs_diff(tlen) <= max_dist && damerau_levenshtein(&low, word) <= max_dist {
                    return true;
                }
                // Check prefix of longer words (e.g. `worksp` / `comfi` -> `workspace` / `comfyui`)
                if wlen > tlen {
                    let pref: String = word.chars().take(tlen).collect();
                    if damerau_levenshtein(&low, &pref) <= 1 {
                        return true;
                    }
                    if tlen >= 6 && wlen >= tlen + 1 {
                        let pref1: String = word.chars().take(tlen + 1).collect();
                        if damerau_levenshtein(&low, &pref1) <= max_dist {
                            return true;
                        }
                    }
                }
            }
            // Also check compact combo typo (e.g. `crtl+shift+z`)
            if compact.contains('+')
                && combo_compact.contains('+')
                && combo_compact.chars().count().abs_diff(tlen) <= max_dist
                && damerau_levenshtein(&compact, &combo_compact) <= max_dist
            {
                return true;
            }
        }
        // 4. Anchored fuzzy subsequence inside a single word (`plk` -> `pluck`, `wsp` -> `workspace`)
        if tlen >= 3 && low.chars().all(|c| c.is_ascii_alphanumeric()) {
            for &word in &words {
                if is_anchored_subsequence(&low, word) {
                    return true;
                }
            }
        }
        false
    })
}


pub(crate) fn open_external_target(url: &str) {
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

impl JinraiApp {
    /// Copies an image file's actual image bytes to the OS clipboard across macOS, Windows, and Linux.
    /// Uses GPUI's native `ClipboardItem::new_image` everywhere, and on Linux also hands off to
    /// `wl-copy` / `xclip` because `gpui_platform_linux 0.3.0`'s Wayland sender only serves text.
    pub(crate) fn copy_image_file_to_clipboard(
        &mut self,
        path: &std::path::Path,
        cx: &mut Context<Self>,
    ) {
        let bytes = match std::fs::read(path) {
            Ok(b) if !b.is_empty() => b,
            Ok(_) => {
                self.status_text = SharedString::from("Image file is empty");
                cx.notify();
                return;
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Could not read image: {err}"));
                cx.notify();
                return;
            }
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("png")
            .to_ascii_lowercase();
        let format = match ext.as_str() {
            "png" => gpui_kit::gpui::ImageFormat::Png,
            "jpg" | "jpeg" => gpui_kit::gpui::ImageFormat::Jpeg,
            "webp" => gpui_kit::gpui::ImageFormat::Webp,
            "gif" => gpui_kit::gpui::ImageFormat::Gif,
            "bmp" => gpui_kit::gpui::ImageFormat::Bmp,
            "tif" | "tiff" => gpui_kit::gpui::ImageFormat::Tiff,
            "svg" => gpui_kit::gpui::ImageFormat::Svg,
            _ => gpui_kit::gpui::ImageFormat::Png,
        };
        let mime = format.mime_type();
        let gpui_img = gpui_kit::gpui::Image::from_bytes(format, bytes.clone());
        cx.write_to_clipboard(ClipboardItem::new_image(&gpui_img));

        #[cfg(target_os = "linux")]
        if !cfg!(test) {
            let mime_owned = mime.to_string();
            std::thread::spawn(move || {
                use std::io::Write as _;
                let has_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
                let mut spawned = if has_wayland {
                    std::process::Command::new("wl-copy")
                        .args(["--type", &mime_owned])
                        .stdin(std::process::Stdio::piped())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                        .ok()
                } else {
                    None
                };
                if spawned.is_none() && std::env::var_os("DISPLAY").is_some() {
                    spawned = std::process::Command::new("xclip")
                        .args(["-selection", "clipboard", "-t", &mime_owned, "-i"])
                        .stdin(std::process::Stdio::piped())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                        .ok();
                }
                if let Some(mut child) = spawned {
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(&bytes);
                    }
                    let _ = child.wait();
                }
            });
        }
        let _ = mime;
        self.status_text = SharedString::from("Copied image to clipboard");
        cx.notify();
    }

    pub(crate) fn focus_pane(
        &mut self,
        pane: ActivePane,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.layout.active_pane = pane;
        match pane {
            ActivePane::Prompt => {
                if let Some(te) = self.doc.active_table_editor.as_ref() {
                    if te.editing_cell {
                        self.doc
                            .table_editor_cell_input
                            .update(cx, |inp, cx| inp.focus(window, cx));
                    } else {
                        window.focus(&self.doc.table_editor_focus, cx);
                    }
                } else {
                    self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                }
            }
            ActivePane::Results => self.layout.results_focus.focus(window, cx),
            ActivePane::Document => self.layout.doc_focus.focus(window, cx),
            ActivePane::Deck => self.deck.focus_handle.focus(window, cx),
            ActivePane::Timeline => self.layout.timeline_focus.focus(window, cx),
            ActivePane::Sidebar => self.layout.sidebar_focus.focus(window, cx),
            ActivePane::ZenCompanion => {
                self.ai_drawer.input.update(cx, |ed, cx| ed.focus(window, cx));
            }
            ActivePane::ZenReference => self.layout.zen_ref_focus.focus(window, cx),
        }
    }

    pub(crate) fn toggle_maximize_pane(
        &mut self,
        pane: MaximizedPane,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active_equivalent = |p: MaximizedPane| -> ActivePane {
            match p {
                MaximizedPane::Results => ActivePane::Results,
                MaximizedPane::Deck => ActivePane::Deck,
                MaximizedPane::Document => ActivePane::Document,
                MaximizedPane::Prompt => ActivePane::Prompt,
                MaximizedPane::ZenCompanion => ActivePane::ZenCompanion,
                MaximizedPane::ZenReference => ActivePane::ZenReference,
                MaximizedPane::Timeline => ActivePane::Timeline,
            }
        };
        if self.layout.maximized_pane == Some(pane) {
            self.layout.maximized_pane = None;
            self.status_text = SharedString::from("Restored split layout");
            self.focus_pane(active_equivalent(pane), window, cx);
        } else {
            self.layout.maximized_pane = Some(pane);
            let name = match pane {
                MaximizedPane::Results => "Results",
                MaximizedPane::Deck => "Deck",
                MaximizedPane::Document => "Document",
                MaximizedPane::Prompt => "Prompt",
                MaximizedPane::ZenCompanion => "Writing Companion",
                MaximizedPane::ZenReference => "Reference & Preview",
                MaximizedPane::Timeline => {
                    self.layout.timeline_open = true;
                    "Timeline & Queue"
                }
            };
            self.focus_pane(active_equivalent(pane), window, cx);
            self.status_text = SharedString::from(format!(
                "Expanded {name} ({} to restore)",
                if cfg!(target_os = "macos") {
                    "⌘⌥F"
                } else {
                    "Alt+F"
                }
            ));
        }
        cx.notify();
    }

    pub(crate) fn expand_or_restore_active_pane(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(prev) = self.layout.maximized_pane {
            self.toggle_maximize_pane(prev, window, cx);
            return;
        }
        let target = if self.layout.zen_mode {
            if self.ai_drawer.open
                && (self
                    .ai_drawer
                    .input
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window)
                    || self.layout.active_pane == ActivePane::ZenCompanion)
            {
                MaximizedPane::ZenCompanion
            } else if self.layout.zen_preview_open
                && (self.layout.zen_ref_focus.contains_focused(window, cx)
                    || self.layout.active_pane == ActivePane::ZenReference)
            {
                MaximizedPane::ZenReference
            } else if self.layout.zen_preview_open {
                MaximizedPane::ZenReference
            } else if self.ai_drawer.open {
                MaximizedPane::ZenCompanion
            } else {
                return;
            }
        } else {
            // Determine live focused pane first, then fall back to `layout.active_pane`.
            let resolved = if self.layout.timeline_open
                && self.layout.timeline_focus.contains_focused(window, cx)
            {
                ActivePane::Timeline
            } else if self.layout.collage_mode && self.deck.focus_handle.contains_focused(window, cx)
            {
                ActivePane::Deck
            } else if self.layout.doc_col_open && self.layout.doc_focus.contains_focused(window, cx)
            {
                ActivePane::Document
            } else if self.layout.results_focus.contains_focused(window, cx) {
                ActivePane::Results
            } else if self.prompt.input.read(cx).focus_handle(cx).is_focused(window)
                || (self.doc.active_table_editor.is_some()
                    && (self.doc.table_editor_focus.contains_focused(window, cx)
                        || self
                            .doc
                            .table_editor_cell_input
                            .read(cx)
                            .focus_handle(cx)
                            .is_focused(window)))
            {
                ActivePane::Prompt
            } else {
                self.layout.active_pane
            };
            match resolved {
                ActivePane::Timeline if self.layout.timeline_open => MaximizedPane::Timeline,
                ActivePane::Deck if self.layout.collage_mode => MaximizedPane::Deck,
                ActivePane::Document if self.layout.doc_col_open => MaximizedPane::Document,
                ActivePane::Prompt => MaximizedPane::Prompt,
                ActivePane::Results => MaximizedPane::Results,
                _ => {
                    if self.layout.collage_mode {
                        MaximizedPane::Deck
                    } else if self.layout.doc_col_open {
                        MaximizedPane::Document
                    } else {
                        MaximizedPane::Results
                    }
                }
            }
        };
        self.toggle_maximize_pane(target, window, cx);
    }
}


/// Shared vertical metrics for fenced code-block header pills/actions and the matching
/// `TextViewStyle::code_block` top padding so badges and `Render`/`Copy` actions sit
/// cleanly along the top edge and never overlap the first line of expanded fenced text.
pub(crate) fn code_block_header_metrics(ui_font_px: f32) -> (f32, f32, f32) {
    let ui_px = ui_font_px.clamp(11.0, 24.0);
    let btn_h = (ui_px + 10.0).max(24.0);
    let pill_h = (ui_px + 8.0).max(22.0);
    // gpui-base positions its `actions` wrapper at `top_2()` (`0.5rem`). Lifting our bar
    // up by 4px (`mt(px(-4.))`) tucks it neatly near the top border (`y ≈ 0.5rem - 4px`),
    // while `top_pad = 0.5rem + btn_h + 6px` keeps ~10px of clear air above line 1 of the
    // fenced block at every UI font size.
    let top_pad = (0.5 * ui_px + btn_h + 6.0).ceil();
    (btn_h, pill_h, top_pad)
}

/// Tight, single-line (`nowrap`), zero-truncation table styling plus header-cleared fenced
/// code-block padding for Results, Document Markdown/HTML/Slide Decks, Zen Companion,
/// Lexicon notes, and the `Alt+I` Command & AI Popup.
pub(crate) fn compact_markdown_table_style(
    base_font_px: f32,
    doc_heading_px: Option<f32>,
    cx: &App,
) -> TextViewStyle {
    let mut style = TextViewStyle::default();
    if let Some(h_px) = doc_heading_px {
        style.heading_base_font_size = px(h_px);
    }
    let (_, _, code_top_pad) = code_block_header_metrics(f32::from(cx.theme().font_size));
    style.code_block = StyleRefinement::default().pt(px(code_top_pad));

    let mut tbl = StyleRefinement::default();
    tbl.overflow.x = Some(Overflow::Scroll);
    style.table = tbl;

    let cell_sz = base_font_px;
    let mut head = StyleRefinement::default()
        .px(px(6.))
        .py(px(2.))
        .text_size(px(cell_sz))
        .font_semibold();
    head.text.white_space = Some(WhiteSpace::Nowrap);
    style.table_head = head;

    let mut cell = StyleRefinement::default()
        .px(px(6.))
        .py(px(2.))
        .text_size(px(cell_sz));
    cell.text.white_space = Some(WhiteSpace::Nowrap);
    style.table_cell = cell;
    style
}


pub(crate) fn build_code_block_action_bar(
    weak_app: WeakEntity<JinraiApp>,
    lang: Option<SharedString>,
    code: SharedString,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let muted_fg = theme.muted_foreground;
    let secondary = theme.secondary;
    let border = theme.border;
    let primary = theme.primary;
    let warning = theme.warning;
    let ui_font = theme.font_family.clone();
    let (btn_h, pill_h, _) = code_block_header_metrics(f32::from(theme.font_size));
    let hash = fnv1a_hash(code.as_ref());
    let btn_id = SharedString::from(format!("code-copy-{hash:016x}"));
    let render_btn_id = SharedString::from(format!("code-render-{hash:016x}"));
    let lint_btn_id = SharedString::from(format!("code-lint-{hash:016x}"));
    let is_prompt_card = lang
        .as_deref()
        .map(|l| {
            let low = l.trim().to_ascii_lowercase();
            matches!(low.as_str(), "prompt" | "image" | "comfy" | "comfyui")
        })
        .unwrap_or(false);
    let code_copy = if is_prompt_card {
        extract_prompt_cards(&format!("```prompt\n{code}\n```"))
            .into_iter()
            .next()
            .unwrap_or_else(|| code.to_string())
    } else {
        code.to_string()
    };
    let code_render = code.to_string();
    let weak_for_render = weak_app.clone();
    let weak_for_lint = weak_app.clone();
    let code_for_lint_yank = code_copy.clone();

    let (is_active_prompt, lint_summary) = if is_prompt_card {
        weak_app
            .upgrade()
            .map(|app| {
                let this = app.read(cx);
                let active = this
                    .comfy
                    .active_prompt
                    .as_deref()
                    .map(|ap| ap.trim() == code_copy.trim())
                    .unwrap_or(false);
                let (profile, has_neg) = this.active_comfy_lint_profile();
                let issues = lint_comfy_prompt_card(
                    code.as_ref(),
                    profile,
                    has_neg,
                    &this.prompt.grammar_ignored_rules,
                );
                let summary = if issues.is_empty() {
                    None
                } else {
                    let count = issues.len();
                    let mut tip_lines = Vec::with_capacity(count.min(4) + 2);
                    tip_lines.push(format!(
                        "{} Prompt Lint ({count} {}):",
                        profile.label(),
                        if count == 1 { "note" } else { "notes" }
                    ));
                    for issue in issues.iter().take(4) {
                        tip_lines.push(format!("• {}: {}", issue.kind_label, issue.message));
                    }
                    if count > 4 {
                        tip_lines.push(format!("• … and {} more", count - 4));
                    }
                    tip_lines.push("Click to Yank into Prompt & open F8 Triage".to_string());
                    Some((count, tip_lines.join("\n")))
                };
                (active, summary)
            })
            .unwrap_or((false, None))
    } else {
        (false, None)
    };
    div()
        .id(SharedString::from(format!("code-actions-bar-{hash:016x}")))
        .test_support()
        .mt(px(-4.))
        .font_family(ui_font)
        .flex()
        .items_center()
        .gap_1p5()
        .when(is_active_prompt, |el| {
            el.child(
                div()
                    .px_2()
                    .h(px(pill_h))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(primary.opacity(0.14))
                    .border_1()
                    .border_color(primary.opacity(0.45))
                    .text_base()
                    .font_semibold()
                    .text_color(primary)
                    .child("● Active"),
            )
        })
        .when_some(lint_summary, |el, (lint_count, lint_tip)| {
            let tip_shared = SharedString::from(lint_tip);
            let yank_txt = code_for_lint_yank.clone();
            let weak_cb = weak_for_lint.clone();
            el.child(
                div()
                    .id(lint_btn_id)
                    .test_support()
                    .cursor_pointer()
                    .px_2()
                    .h(px(pill_h))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(warning.opacity(0.14))
                    .border_1()
                    .border_color(warning.opacity(0.55))
                    .text_base()
                    .font_semibold()
                    .text_color(warning)
                    .hover(|s| s.bg(warning.opacity(0.24)).border_color(warning))
                    .tooltip(move |window, cx| {
                        build_tooltip(tip_shared.as_ref(), window, cx)
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if let Some(app) = weak_cb.upgrade() {
                            let y = yank_txt.clone();
                            app.update(cx, |this, cx| {
                                this.pull_text_into_prompt(
                                    format!("/create-image\n{y}"),
                                    "Yanked prompt into Prompt for Comfy Lint triage (F8)",
                                    window,
                                    cx,
                                );
                                this.run_grammar_check_now(false, cx);
                                this.jump_to_writing_issue(true, window, cx);
                                cx.notify();
                            });
                        }
                        cx.stop_propagation();
                    })
                    .child(format!("⚠ {lint_count}")),
            )
        })
        .when_some(
            lang.filter(|l| !l.trim().is_empty() && !is_prompt_card),
            |el, l| {
                el.child(
                    div()
                        .id(SharedString::from(format!("code-lang-badge-{hash:016x}")))
                        .test_support()
                        .px_2()
                        .h(px(pill_h))
                        .flex()
                        .items_center()
                        .rounded_full()
                        .bg(secondary)
                        .border_1()
                        .border_color(border)
                        .text_base()
                        .font_medium()
                        .text_color(muted_fg)
                        .child(l),
                )
            },
        )
        .when(is_prompt_card, |el| {
            el.child(
                Button::new(render_btn_id)
                    .ghost()
                    .large()
                    .h(px(btn_h))
                    .px_2()
                    .icon(Icon::new(IconName::Paintbrush))
                    .label("Render")
                    .tooltip("Prime this prompt in /create-image command mode (uses current top-row settings)")
                    .on_click(move |_, window, cx| {
                        if let Some(app) = weak_for_render.upgrade() {
                            app.update(cx, |this, cx| {
                                let body = extract_structured_prompt_cards(
                                    &format!("```prompt\n{code_render}\n```"),
                                    &this.comfy.workflows,
                                )
                                .into_iter()
                                .next()
                                .map(|c| c.prompt)
                                .unwrap_or_else(|| code_render.trim().to_string());
                                if !body.is_empty() {
                                    this.prime_command_mode(
                                        "/create-image",
                                        &[],
                                        body,
                                        true,
                                        window,
                                        cx,
                                    );
                                }
                            });
                        }
                    }),
            )
        })
        .child(
            Button::new(btn_id)
                .ghost()
                .large()
                .h(px(btn_h))
                .px_2()
                .icon(Icon::new(IconName::Copy))
                .label("Copy")
                .tooltip(if is_prompt_card {
                    "Copy prompt to clipboard"
                } else {
                    "Copy code block to clipboard"
                })
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(code_copy.clone()));
                    if let Some(app) = weak_app.upgrade() {
                        app.update(cx, |this, cx| {
                            this.status_text = SharedString::from(if is_prompt_card {
                                "Copied prompt to clipboard"
                            } else {
                                "Copied code block to clipboard"
                            });
                            cx.notify();
                        });
                    }
                }),
        )
}


pub(crate) fn percent_decode_path(input: &str) -> String {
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


pub(crate) const TABLE_PAGE_SIZE: usize = 200;

pub(crate) const STRUCTURED_PAGE_SIZE: usize = 300;


pub(crate) struct GpuSpellChecker {
    pub(crate) inner: Arc<Mutex<JinraiSpellChecker>>,
    pub(crate) learned_typos: Arc<Mutex<HashMap<String, (String, usize)>>>,
}

impl SpellChecker for GpuSpellChecker {
    fn misspelled_words(&self, text: &str, _cx: &App) -> Vec<std::ops::Range<usize>> {
        self.inner
            .lock()
            .map(|c| c.check_text(text))
            .unwrap_or_default()
    }

    fn guesses(&self, word: &str, _cx: &App) -> Vec<SharedString> {
        let mut out: Vec<String> = self
            .inner
            .lock()
            .map(|c| c.suggest(word, 6))
            .unwrap_or_default();
        // #14: Promote the user's personal learned typo pair (`count >= 1`) to suggestion #1
        if let Ok(map) = self.learned_typos.lock()
            && let Some((preferred, _)) = map.get(&word.trim().to_ascii_lowercase())
        {
            let cased = match_replacement_case(word, preferred);
            out.retain(|s| !s.eq_ignore_ascii_case(&cased));
            out.insert(0, cased);
            out.truncate(6);
        }
        out.into_iter().map(SharedString::from).collect()
    }

    fn learn(&self, word: &str, _cx: &mut App) {
        if let Ok(mut c) = self.inner.lock() {
            let _ = c.learn(word);
        }
    }
}


static MARKDOWN_IMAGE_CACHE: std::sync::OnceLock<
    std::sync::Mutex<HashMap<(String, u32), (Instant, Option<PathBuf>)>>,
> = std::sync::OnceLock::new();

static FILE_BACKUPS_CACHE: std::sync::OnceLock<
    std::sync::Mutex<HashMap<(PathBuf, String), (Instant, Vec<FileBackupEntry>)>>,
> = std::sync::OnceLock::new();

/// Clears cached thumbnail resolutions so newly-prewarmed thumbnails appear immediately.
pub(crate) fn invalidate_markdown_image_cache() {
    if let Ok(mut map) = MARKDOWN_IMAGE_CACHE
        .get_or_init(|| std::sync::Mutex::new(HashMap::new()))
        .lock()
    {
        map.clear();
    }
}

/// Short-TTL cached `list_file_backups` so `render()` frames never invoke synchronous `fs::read_dir`.
pub(crate) fn list_file_backups_cached(root: &std::path::Path, rel: &str) -> Vec<FileBackupEntry> {
    let cache = FILE_BACKUPS_CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let key = (root.to_path_buf(), rel.to_string());
    if let Ok(map) = cache.lock()
        && let Some((ts, entries)) = map.get(&key)
        && ts.elapsed() < Duration::from_millis(1500)
    {
        return entries.clone();
    }
    let fresh = list_file_backups(root, rel).unwrap_or_default();
    if let Ok(mut map) = cache.lock() {
        if map.len() > 128 {
            map.clear();
        }
        map.insert(key, (Instant::now(), fresh.clone()));
    }
    fresh
}

pub(crate) fn resolve_markdown_image_source(
    uri: &SharedUri,
    thumbs_dir: &Option<PathBuf>,
    thumb_px: u32,
) -> ImageSource {
    let raw = uri.as_ref();
    if let Some(rest) = raw.strip_prefix("file://") {
        let cache = MARKDOWN_IMAGE_CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
        let key = (raw.to_string(), thumb_px);
        if let Ok(map) = cache.lock()
            && let Some((ts, cached)) = map.get(&key)
            && ts.elapsed() < Duration::from_secs(2)
        {
            return match cached {
                Some(p) => ImageSource::from(p.clone()),
                None => ImageSource::from(SharedUri::from("")),
            };
        }
        let decoded = percent_decode_path(rest);
        let path = PathBuf::from(decoded);
        if path.is_file() {
            // Serve ONLY pre-generated disk thumbnails so GPUI never stalls decoding
            // multi-megapixel 1024x1024+ ComfyUI PNGs on the UI thread.
            let resolved: Option<PathBuf> = if let Some(cache_dir) = thumbs_dir
                && let Some(thumb) = lookup_cached_thumbnail(&path, cache_dir, thumb_px)
            {
                Some(thumb)
            } else if path.metadata().map(|m| m.len() <= 150_000).unwrap_or(false) {
                Some(path)
            } else {
                None
            };
            if let Ok(mut map) = cache.lock() {
                if map.len() > 512 {
                    map.clear();
                }
                map.insert(key, (Instant::now(), resolved.clone()));
            }
            return match resolved {
                Some(p) => ImageSource::from(p),
                None => ImageSource::from(SharedUri::from("")),
            };
        }
    }
    ImageSource::from(uri.clone())
}


/// Ensures legacy single-newline ComfyUI image+caption blocks (`[![...](...)](...)\n*...*`)
/// have a full blank line before the caption so CommonMark renders the info below the image.
pub(crate) fn normalize_image_caption_breaks(content: &str) -> String {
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


/// Splits a ComfyUI rendered-image turn into `(image_and_metadata_body, prompt_text)` so
/// Results can render a compact collapsible 1-line prompt bar below the image by default
/// without pushing the rendered image out of the viewport.
pub(crate) fn split_rendered_image_prompt<'a>(model: &str, content: &'a str) -> Option<(&'a str, &'a str)> {
    let is_comfy = model.starts_with("ComfyUI") || content.trim_start().starts_with("[![");
    if !is_comfy {
        return None;
    }
    let trimmed = content.trim_end();
    let without_close = trimmed.strip_suffix("```")?;
    let fence_pos = without_close.rfind("```prompt\n")?;
    let prompt_body = without_close[fence_pos + "```prompt\n".len()..].trim();
    if prompt_body.is_empty() {
        return None;
    }
    let before = content[..fence_pos].trim_end();
    Some((before, prompt_body))
}


pub(crate) fn format_render_prompt_preview(prompt: &str, max_chars: usize) -> String {
    let collapsed = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    let mut count = 0usize;
    let mut truncated = false;
    for ch in collapsed.chars() {
        if count >= max_chars {
            truncated = true;
            break;
        }
        match ch {
            '[' => out.push('('),
            ']' => out.push(')'),
            _ => out.push(ch),
        }
        count += 1;
    }
    if truncated {
        let trimmed = out.trim_end_matches(|c: char| c.is_whitespace() || c == ',' || c == ';');
        format!("{trimmed}…")
    } else {
        out
    }
}


pub(crate) fn strip_markdown_images_to_links(md: &str) -> String {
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
pub(crate) fn count_matches(haystack: &str, query: &str, use_regex: bool, case_sensitive: bool) -> Result<usize, String> {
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


pub(crate) fn default_jinrai_palette(dark_mode: bool) -> OmarchyPalette {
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
pub(crate) fn apply_jinrai_theme(
    dark_mode: bool,
    follow_omarchy: bool,
    font_size: f32,
    window: Option<&mut Window>,
    cx: &mut App,
) {
    apply_jinrai_theme_with_fonts(
        dark_mode,
        follow_omarchy,
        font_size,
        font_size,
        "",
        "",
        window,
        cx,
    );
}


#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_jinrai_theme_with_fonts(
    dark_mode: bool,
    follow_omarchy: bool,
    ui_font_size: f32,
    prompt_font_size: f32,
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
    apply_omarchy_palette(
        &palette,
        ui_font_size,
        prompt_font_size,
        ui_font,
        mono_font,
        window,
        cx,
    );
}


pub(crate) fn resolve_installed_font(requested: &str, installed: &[String]) -> Option<String> {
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


pub(crate) fn apply_omarchy_palette(
    palette: &OmarchyPalette,
    ui_font_size: f32,
    prompt_font_size: f32,
    ui_font: &str,
    mono_font: &str,
    mut window: Option<&mut Window>,
    cx: &mut App,
) {
    let mode = if palette.is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    // Reset mode defaults (including full syntax-highlighting palette for dark/light) first.
    Theme::change(mode, window.as_deref_mut(), cx);
    let installed_fonts = cx.text_system().all_font_names();
    let resolved_ui = resolve_installed_font(ui_font, &installed_fonts);
    let resolved_mono = resolve_installed_font(mono_font, &installed_fonts);

    let ui_px = ui_font_size.clamp(10.0, 28.0);
    let prompt_px = prompt_font_size.clamp(10.0, 28.0);
    // gpui_component::Root sets `window.set_rem_size(theme.font_size)` on every frame, so
    // `1.0 rem` (`.text_base()`) is ALWAYS EXACTLY `ui_px` across the entire UI!
    if let Some(win) = window {
        win.set_rem_size(px(ui_px));
    }

    let contrast_fg = |hex: &str| {
        if relative_luminance(hex) > 0.34 {
            "#18181b"
        } else {
            "#fafafa"
        }
    };
    let on_accent = contrast_fg(&palette.accent);
    let on_danger = contrast_fg(&palette.danger);
    let on_warning = contrast_fg(&palette.warning);
    let on_success = contrast_fg(&palette.success);

    let mix_hex = |a: &str, b: &str, t: f32| -> String {
        let Some((ar, ag, ab)) = jinrai_core::parse_hex_rgb(a) else {
            return b.to_string();
        };
        let Some((br, bg, bb)) = jinrai_core::parse_hex_rgb(b) else {
            return a.to_string();
        };
        let r = (ar as f32 + (br as f32 - ar as f32) * t).round().clamp(0.0, 255.0) as u8;
        let g = (ag as f32 + (bg as f32 - ag as f32) * t).round().clamp(0.0, 255.0) as u8;
        let bl = (ab as f32 + (bb as f32 - ab as f32) * t).round().clamp(0.0, 255.0) as u8;
        format!("#{r:02x}{g:02x}{bl:02x}")
    };
    let switch_track = if palette.is_dark {
        mix_hex(&palette.border, &palette.foreground, 0.34)
    } else {
        mix_hex(&palette.border, &palette.foreground, 0.30)
    };
    let switch_thumb = if palette.is_dark {
        mix_hex(&palette.foreground, "#ffffff", 0.45)
    } else {
        "#ffffff".to_string()
    };

    // Build a single canonical `ThemeConfig` and apply it via `Theme::update` + `apply_config`
    // so EVERY `gpui-component` surface—all Button variants (default/outline, primary, secondary,
    // ghost, danger, warning, success, info with normal/hover/active states), PopupMenus, Inputs,
    // Lists, Tables, Tabs, Scrollbars, and Base projections—derives consistently from the same
    // palette with zero token drift.
    let mut colors_map = serde_json::Map::new();
    for (k, v) in [
        ("background", palette.background.as_str()),
        ("foreground", palette.foreground.as_str()),
        ("popover.background", palette.background.as_str()),
        ("popover.foreground", palette.foreground.as_str()),
        ("sidebar.background", palette.panel.as_str()),
        ("sidebar.foreground", palette.foreground.as_str()),
        ("sidebar.border", palette.border.as_str()),
        ("sidebar.accent.background", palette.surface.as_str()),
        ("sidebar.accent.foreground", palette.foreground.as_str()),
        ("sidebar.primary.background", palette.accent.as_str()),
        ("sidebar.primary.foreground", on_accent),
        ("title_bar.background", palette.panel.as_str()),
        ("title_bar.border", palette.border.as_str()),
        ("status_bar.background", palette.panel.as_str()),
        ("status_bar.border", palette.border.as_str()),
        ("secondary.background", palette.panel.as_str()),
        ("secondary.foreground", palette.foreground.as_str()),
        ("secondary.hover.background", palette.surface.as_str()),
        ("muted.background", palette.surface.as_str()),
        ("muted.foreground", palette.muted.as_str()),
        ("accent.background", palette.surface.as_str()),
        ("accent.foreground", palette.foreground.as_str()),
        ("border", palette.border.as_str()),
        ("input.border", palette.border.as_str()),
        ("switch.background", switch_track.as_str()),
        ("switch.thumb.background", switch_thumb.as_str()),
        ("primary.background", palette.accent.as_str()),
        ("primary.foreground", on_accent),
        ("ring", palette.accent.as_str()),
        ("caret", palette.accent.as_str()),
        ("link", palette.accent.as_str()),
        ("progress.bar.background", palette.accent.as_str()),
        ("selection.background", palette.selection.as_str()),
        ("list.background", palette.background.as_str()),
        ("list.hover.background", palette.surface.as_str()),
        ("list.active.background", palette.selection.as_str()),
        ("list.active.border", palette.accent.as_str()),
        ("list.highlight.foreground", palette.accent.as_str()),
        ("danger.background", palette.danger.as_str()),
        ("danger.foreground", on_danger),
        ("warning.background", palette.warning.as_str()),
        ("warning.foreground", on_warning),
        ("success.background", palette.success.as_str()),
        ("success.foreground", on_success),
        ("info.background", palette.accent.as_str()),
        ("info.foreground", on_accent),
        ("base.red", palette.danger.as_str()),
        ("base.green", palette.success.as_str()),
        ("base.yellow", palette.warning.as_str()),
        ("base.blue", palette.accent.as_str()),
        ("base.cyan", palette.accent.as_str()),
    ] {
        colors_map.insert(k.to_string(), serde_json::Value::String(v.to_string()));
    }
    let mut cfg_map = serde_json::Map::new();
    cfg_map.insert("name".into(), serde_json::Value::String(palette.name.clone()));
    cfg_map.insert(
        "mode".into(),
        serde_json::Value::String(if palette.is_dark { "dark" } else { "light" }.to_string()),
    );
    cfg_map.insert("colors".into(), serde_json::Value::Object(colors_map));
    let cfg_obj = serde_json::Value::Object(cfg_map);

    let mut status_map = serde_json::Map::new();
    for (k, v) in [
        ("error", palette.foreground.as_str()),
        ("error.background", palette.panel.as_str()),
        ("error.border", palette.danger.as_str()),
        ("warning", palette.foreground.as_str()),
        ("warning.background", palette.panel.as_str()),
        ("warning.border", palette.warning.as_str()),
        ("info", palette.foreground.as_str()),
        ("info.background", palette.panel.as_str()),
        ("info.border", palette.border.as_str()),
        ("hint", palette.foreground.as_str()),
        ("hint.background", palette.panel.as_str()),
        ("hint.border", palette.border.as_str()),
        ("success", palette.foreground.as_str()),
        ("success.background", palette.panel.as_str()),
        ("success.border", palette.success.as_str()),
    ] {
        status_map.insert(k.to_string(), serde_json::Value::String(v.to_string()));
    }
    let status_json = serde_json::Value::Object(status_map);

    Theme::update(cx, |theme| {
        if let Ok(mut cfg) = serde_json::from_value::<gpui_kit::component::ThemeConfig>(cfg_obj) {
            // Always start from the canonical dark/light syntax HighlightTheme for `mode` so
            // toggling Dark -> Light -> Dark NEVER leaves `highlight_theme` stuck on the opposite
            // mode's `editor_background` (e.g., white `#ffffff` editor in Dark mode!).
            let mut ht = if palette.is_dark {
                (*gpui_kit::component::highlighter::HighlightTheme::default_dark()).clone()
            } else {
                (*gpui_kit::component::highlighter::HighlightTheme::default_light()).clone()
            };
            if let Ok(status_colors) =
                serde_json::from_value::<gpui_kit::component::highlighter::StatusColors>(status_json)
            {
                ht.style.status = status_colors;
            }
            // Apply base palette colors first so `theme.colors` holds parsed Hsla values for this
            // palette, then sync all editor chrome colors into BOTH `cfg.highlight` and
            // `theme.highlight_theme` so `dark_theme`/`light_theme` snapshots stay self-contained.
            cfg.highlight = Some(ht.style.clone());
            theme.apply_config(&std::rc::Rc::new(cfg.clone()));

            ht.name = palette.name.clone();
            ht.appearance = mode;
            ht.style.editor_background = Some(theme.colors.background);
            ht.style.editor_foreground = Some(theme.colors.foreground);
            ht.style.editor_gutter_background = Some(theme.colors.background);
            ht.style.editor_active_line = Some(theme.colors.secondary.opacity(0.45));
            ht.style.editor_line_number = Some(theme.colors.muted_foreground.opacity(0.5));
            ht.style.editor_active_line_number = Some(theme.colors.foreground.opacity(0.85));
            cfg.highlight = Some(ht.style.clone());
            let cfg_rc = std::rc::Rc::new(cfg);
            if mode.is_dark() {
                theme.dark_theme = cfg_rc;
            } else {
                theme.light_theme = cfg_rc;
            }
            theme.highlight_theme = Arc::new(ht);
        }
        theme.font_size = px(ui_px);
        theme.mono_font_size = px(prompt_px);
        theme.scrollbar_mode = gpui_kit::component::scroll::ScrollbarMode::Always;
        if let Some(fam) = resolved_ui {
            theme.font_family = SharedString::from(fam);
        }
        if let Some(fam) = resolved_mono {
            theme.mono_font_family = SharedString::from(fam);
        }
    });
}


/// Number of most-recent prompt-card assistant turns kept fully unfolded in LLM context.
/// Older superseded ` ```prompt ` fenced blocks (>3 back) are folded to a 1-line stub so
/// iterative prompt refinement doesn't bloat the LLM context window (Results & SQLite stay untouched).
pub(crate) const LLM_CONTEXT_KEEP_RECENT_PROMPT_CARDS: usize = 3;

/// Parses a Markdown fenced code opener/closer (` ``` `, ```` ```` ````, `~~~`, `~~~~`, etc.).
fn parse_markdown_fence_marker(trimmed: &str) -> Option<(char, usize, &str)> {
    let fch = trimmed.chars().next()?;
    if fch != '`' && fch != '~' {
        return None;
    }
    let flen = trimmed.chars().take_while(|&c| c == fch).count();
    if flen < 3 {
        return None;
    }
    Some((fch, flen, &trimmed[flen..]))
}

/// Returns true if a markdown assistant message contains a ComfyUI prompt card fence
/// (` ```prompt `, ```` ````prompt ````, `~~~prompt`, `image`, `comfy`, or `comfyui`).
pub(crate) fn has_prompt_card_fence(content: &str) -> bool {
    let mut active_fence: Option<(char, usize)> = None;
    for line in content.lines() {
        let trimmed = line.trim_start();
        if let Some((fch, flen, rest)) = parse_markdown_fence_marker(trimmed) {
            if let Some((open_ch, open_len)) = active_fence {
                if fch == open_ch && flen >= open_len && rest.trim().is_empty() {
                    active_fence = None;
                }
            } else {
                let lang = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(|c: char| !c.is_ascii_alphanumeric())
                    .to_ascii_lowercase();
                if matches!(lang.as_str(), "prompt" | "image" | "comfy" | "comfyui") {
                    return true;
                }
                active_fence = Some((fch, flen));
            }
        }
    }
    false
}

/// Folds `prompt` / `image` / `comfy` / `comfyui` fenced code blocks (3+ backticks or tildes)
/// in an older assistant turn into a compact 1-line stub while preserving surrounding prose.
pub(crate) fn fold_prompt_card_fences(content: &str, draft_num: usize) -> String {
    let mut out = String::with_capacity(content.len().min(256));
    let mut active_fence: Option<(char, usize)> = None;
    let mut folding_prompt_fence = false;
    let mut first_line = true;
    for line in content.lines() {
        let trimmed = line.trim_start();
        if let Some((fch, flen, rest)) = parse_markdown_fence_marker(trimmed) {
            if let Some((open_ch, open_len)) = active_fence {
                if fch == open_ch && flen >= open_len && rest.trim().is_empty() {
                    active_fence = None;
                    if folding_prompt_fence {
                        folding_prompt_fence = false;
                        continue;
                    }
                }
            } else {
                active_fence = Some((fch, flen));
                let lang = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(|c: char| !c.is_ascii_alphanumeric())
                    .to_ascii_lowercase();
                if matches!(lang.as_str(), "prompt" | "image" | "comfy" | "comfyui") {
                    folding_prompt_fence = true;
                    if !first_line {
                        out.push('\n');
                    }
                    first_line = false;
                    out.push_str(&format!("[prompt draft #{draft_num} superseded]"));
                    continue;
                }
            }
        }
        if folding_prompt_fence {
            continue;
        }
        if !first_line {
            out.push('\n');
        }
        first_line = false;
        out.push_str(line);
    }
    out
}

/// Builds the canonical leading system message injecting the session's Living Active Image Prompt
/// (and optional effective Negative Prompt) into LLM context when Diffusion is enabled.
pub(crate) fn build_active_comfy_prompt_system_message(
    active_prompt: &str,
    source: ActivePromptSource,
    effective_negative: Option<&str>,
) -> ChatMessage {
    let origin = match source {
        ActivePromptSource::User => "manually edited by the user",
        ActivePromptSource::Llm => "latest assistant prompt draft",
    };
    let mut body = format!(
        "[Current Active Image Prompt — {origin}]\n{}\n",
        active_prompt.trim()
    );
    if let Some(neg) = effective_negative.map(str::trim).filter(|s| !s.is_empty()) {
        body.push_str(&format!("\n[Current Negative Prompt]\n{neg}\n"));
    }
    body.push_str(
        "\nUse the Current Active Image Prompt ONLY when the user asks to refine, tweak, or iterate on that specific scene (preserving any manual edits unless the user asks to change or replace them). If the user asks for a NEW subject, a completely different scene, or MULTIPLE distinct/separate images, IGNORE the Current Active Image Prompt above completely and write fresh ```prompt block(s)—one separate ```prompt block per distinct image (never combine multiple scenes inside one block, and never stop after only the first block).",
    );
    ChatMessage::text("system", body)
}

/// Builds the LLM chat message history from persisted turns while strictly excluding:
/// - `role == "error"` failure notes and the failed `user` prompt right before them
/// - `TurnKind::ComfyRender` image turns (and direct `/create-image` prompts whose only reply is a
///   ComfyUI render) so rendered images stay in session history & Deck without polluting LLM context
/// - Poisoned binary-`jinrai-file` / XML workbook turns and hollow prose-only document edit turns
///   (where the user requested an edit to a table/structured file but the assistant emitted no edit
///   block at all), preventing local models from few-shot imitating broken or hollow prior replies.
/// Also automatically folds older superseded ` ```prompt ` fenced blocks beyond the last
/// [`LLM_CONTEXT_KEEP_RECENT_PROMPT_CARDS`] (3) prompt-card assistant turns into a 1-line stub.
/// Guarantees excluded items consume zero LLM context tokens.
pub(crate) fn build_llm_context_messages(
    turns: &[TurnRecord],
    stop_at_user_turn_id: Option<&str>,
) -> Vec<ChatMessage> {
    let mut out: Vec<(bool, ChatMessage)> = Vec::with_capacity(turns.len());
    let mut skip_next_assistant = false;
    for (idx, t) in turns.iter().enumerate() {
        let is_target_retry = stop_at_user_turn_id == Some(t.id.as_str());
        let is_comfy = t.kind == TurnKind::ComfyRender || t.model.starts_with("ComfyUI");
        if t.role == "error" || is_comfy {
            skip_next_assistant = false;
            continue;
        }
        if skip_next_assistant && t.role == "assistant" {
            skip_next_assistant = false;
            continue;
        }
        skip_next_assistant = false;

        if t.role == "user" && !is_target_retry {
            if is_direct_comfy_slash_command(&t.content) {
                continue;
            }
            if let Some(next) = turns.get(idx + 1) {
                if next.role == "error"
                    || next.kind == TurnKind::ComfyRender
                    || next.model.starts_with("ComfyUI")
                {
                    continue;
                }
                if next.role == "assistant"
                    && is_poisoned_or_hollow_doc_edit_pair(&t.content, &next.content)
                {
                    skip_next_assistant = true;
                    continue;
                }
            }
        }
        let is_prompt_turn = t.role == "assistant"
            && (t.kind == TurnKind::DrawPrompt || has_prompt_card_fence(&t.content))
            && has_prompt_card_fence(&t.content);
        let msg_content = if t.role == "assistant" {
            sanitize_historical_assistant_turn(&t.content)
        } else {
            t.content.clone()
        };
        let msg_images = if t.role == "user" {
            t.images.clone()
        } else {
            Vec::new()
        };
        out.push((
            is_prompt_turn,
            ChatMessage::with_images(t.role.clone(), msg_content, msg_images),
        ));
        if is_target_retry {
            break;
        }
    }
    let prompt_indices: Vec<usize> = out
        .iter()
        .enumerate()
        .filter_map(|(i, (is_p, _))| (*is_p).then_some(i))
        .collect();
    if prompt_indices.len() > LLM_CONTEXT_KEEP_RECENT_PROMPT_CARDS {
        let fold_count = prompt_indices.len() - LLM_CONTEXT_KEEP_RECENT_PROMPT_CARDS;
        for (draft_idx, &msg_idx) in prompt_indices.iter().take(fold_count).enumerate() {
            let folded = fold_prompt_card_fences(&out[msg_idx].1.content, draft_idx + 1);
            out[msg_idx].1.content = folded;
        }
    }
    let mut msgs: Vec<ChatMessage> = out.into_iter().map(|(_, m)| m).collect();
    prune_history_message_images(&mut msgs, VISION_HISTORY_IMAGE_TURNS);
    msgs
}

/// Builds a single isolated user message for one-shot Vision inspection commands
/// (`/describe`, `/critique`, `/reverse-prompt`, `/compare`) so prior model descriptions or
/// unrelated session turns never contaminate or bias a fresh visual read (e.g. when switching
/// between vision models in the same session).
pub(crate) fn build_fresh_vision_context_messages(
    turns: &[TurnRecord],
    stop_at_user_turn_id: Option<&str>,
    fallback_prompt: &str,
    fallback_images: &[String],
) -> Vec<ChatMessage> {
    let target_turn = match stop_at_user_turn_id {
        Some(id) => turns.iter().find(|t| t.id == id),
        None => turns.iter().rev().find(|t| t.role == "user"),
    };
    let (content, images) = if let Some(t) = target_turn {
        let imgs = if !fallback_images.is_empty() {
            fallback_images.to_vec()
        } else {
            t.images.clone()
        };
        (t.content.clone(), imgs)
    } else {
        (fallback_prompt.to_string(), fallback_images.to_vec())
    };
    vec![ChatMessage::with_images(
        "user".to_string(),
        content,
        images,
    )]
}

/// Returns `true` when a persisted user turn is a direct ComfyUI Studio slash command
/// (`/create-image`, `/edit-image`, `/pose-image`, `/upscale-image`, or legacy `/comfy`, `/pose`,
/// `/upscale`). Excluding these unconditionally prevents orphaned ComfyUI commands (whose render
/// turn was deleted or cancelled) from hijacking later LLM chat turns.
fn is_direct_comfy_slash_command(content: &str) -> bool {
    let Some(first_tok) = content.trim_start().split_whitespace().next() else {
        return false;
    };
    matches!(
        first_tok.to_ascii_lowercase().as_str(),
        "/create-image"
            | "/edit-image"
            | "/pose-image"
            | "/upscale-image"
            | "/comfy"
            | "/pose"
            | "/upscale"
    )
}

/// Detects historical `(user, assistant)` pairs that would few-shot-poison future document edits:
/// 1. The assistant emitted a forbidden `jinrai-file` block targeting a binary file (`.xlsx`,
///    `.pdf`, `.docx`, `.pptx`, `.ods`) or SpreadsheetML `<Workbook` XML.
/// 2. The user issued a write/edit instruction targeting a table or structured document
///    (`.xlsx`/`.csv`/`.tsv`/`.json`/`.yaml`/`.toml`/`.xml`), and the assistant replied with
///    bare prose (no fenced edit block at all) without asking a clarifying question.
pub(crate) fn is_poisoned_or_hollow_doc_edit_pair(user_msg: &str, asst_msg: &str) -> bool {
    if assistant_has_forbidden_binary_write(asst_msg) {
        return true;
    }
    let addressed_file = extract_dataspace_addresses(user_msg)
        .into_iter()
        .find_map(|a| a.file);
    let targets_table_or_structured = prompt_targets_table_or_structured_path(user_msg);
    if !targets_table_or_structured {
        return false;
    }
    if !detect_workspace_write_intent(user_msg, true, addressed_file.as_deref()) {
        return false;
    }
    let has_any_fence = asst_msg.contains("```") || asst_msg.contains("~~~");
    let trimmed = asst_msg.trim();
    !has_any_fence && !trimmed.ends_with('?')
}

fn assistant_has_forbidden_binary_write(asst_msg: &str) -> bool {
    if asst_msg.contains("<Workbook")
        || asst_msg.contains("schemas-microsoft-com:office:spreadsheet")
    {
        return true;
    }
    if !asst_msg.contains("jinrai-file") && !asst_msg.contains("jinrai_file") {
        return false;
    }
    extract_file_proposals(asst_msg, None)
        .iter()
        .any(|p| is_binary_workspace_path(std::path::Path::new(&p.rel_path)))
}

fn prompt_targets_table_or_structured_path(prompt: &str) -> bool {
    for addr in extract_dataspace_addresses(prompt) {
        if let Some(f) = addr.file.as_deref() {
            let p = std::path::Path::new(f);
            if is_table_path(p) || is_structured_path(p) {
                return true;
            }
        }
    }
    let low = prompt.to_ascii_lowercase();
    [
        ".xlsx", ".csv", ".tsv", ".json", ".yaml", ".yml", ".toml", ".xml",
    ]
    .iter()
    .any(|ext| low.contains(ext))
}

/// Strips poisonous or stale `jinrai-file` full-document dumps from historical assistant turns
/// before feeding conversation history back to the LLM:
/// - ALWAYS strips any `jinrai-file` block targeting a binary file (e.g. `.xlsx`, `.pdf`, `.docx`)
///   so a prior LLM mistake (like dumping SpreadsheetML XML into `jinrai-file path="...xlsx"`)
///   can NEVER few-shot-poison subsequent turns into repeating the same broken format.
/// - Folds large stale `jinrai-file` blocks (> 600 chars) into a 1-line stub because Jinrai
///   always injects authoritative live on-disk state in the system prompt.
pub(crate) fn sanitize_historical_assistant_turn(content: &str) -> String {
    if !content.contains("jinrai-file") && !content.contains("path=") {
        return content.to_string();
    }
    static PATH_ATTR_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let path_re = PATH_ATTR_RE.get_or_init(|| {
        regex::Regex::new(r#"(?:path|file)\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s`]+))"#).unwrap()
    });

    let mut out_lines: Vec<String> = Vec::new();
    let mut lines = content.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        let fc = trimmed.chars().next();
        if matches!(fc, Some('`' | '~')) {
            let ch = fc.unwrap();
            let flen = trimmed.chars().take_while(|&c| c == ch).count();
            if flen >= 3 {
                let info = trimmed[flen..].trim();
                let info_low = info.to_ascii_lowercase();
                let is_jinrai_file = info_low.starts_with("jinrai-file")
                    || info_low.starts_with("jinrai_file")
                    || path_re.is_match(info);
                if is_jinrai_file && !info_low.starts_with("jinrai-table") && !info_low.starts_with("jinrai-splice") {
                    let target_path = path_re
                        .captures(info)
                        .and_then(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)))
                        .map(|m| m.as_str().trim().to_string())
                        .unwrap_or_default();
                    let mut body_lines: Vec<&str> = Vec::new();
                    let mut block_lines: Vec<&str> = vec![line];
                    for inner in lines.by_ref() {
                        block_lines.push(inner);
                        let it = inner.trim();
                        if it.starts_with(ch)
                            && it.chars().take_while(|&c| c == ch).count() >= flen
                            && it.trim_start_matches(ch).trim().is_empty()
                        {
                            break;
                        }
                        body_lines.push(inner);
                    }
                    let body_len: usize = body_lines.iter().map(|l| l.len() + 1).sum();
                    let is_binary_target = !target_path.is_empty()
                        && is_binary_workspace_path(std::path::Path::new(&target_path));
                    let looks_like_xml_workbook = body_lines
                        .iter()
                        .take(5)
                        .any(|l| l.contains("<Workbook") || l.contains("schemas-microsoft-com:office:spreadsheet"));
                    if is_binary_target || looks_like_xml_workbook {
                        out_lines.push(format!(
                            "[invalid previous `jinrai-file` block for `{target_path}` omitted — use ONLY `jinrai-table` JSON ops for `.xlsx`]"
                        ));
                    } else if body_len > 600 && !target_path.is_empty() {
                        out_lines.push(format!(
                            "[previous file block for `{target_path}` omitted — refer to authoritative live on-disk state above]"
                        ));
                    } else {
                        for bl in block_lines {
                            out_lines.push(bl.to_string());
                        }
                    }
                    continue;
                }
            }
        }
        out_lines.push(line.to_string());
    }
    out_lines.join("\n")
}

/// Estimates LLM context tokens from the exact turns included in `build_llm_context_messages`
/// (excluding error notes and ComfyUI image turns).
pub(crate) fn estimate_llm_context_tokens(turns: &[TurnRecord]) -> u64 {
    let chars: usize = build_llm_context_messages(turns, None)
        .iter()
        .map(|m| m.content.len())
        .sum();
    (chars / 4) as u64
}


pub(crate) fn merge_session_prompt_history(turns: &[TurnRecord], db_history: &[String]) -> Vec<String> {
    let db_set: std::collections::HashSet<&str> = db_history
        .iter()
        .map(|h| h.trim())
        .filter(|h| !h.is_empty())
        .collect();
    let mut out = Vec::with_capacity(turns.len() + db_history.len());
    for t in turns {
        if t.role == "user" {
            let trimmed = t.content.trim();
            if !trimmed.is_empty()
                && !db_set.contains(trimmed)
                && out.last().map(String::as_str) != Some(trimmed)
            {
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


pub(crate) fn sort_sessions_vec(sessions: &mut [SessionRecord], by: SessionSortBy, asc: bool) {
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


pub(crate) fn parse_delim_picker_label(label: &str) -> Option<u8> {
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


/// Formats data & edit fenced code blocks in an assistant turn for clean display in Results and
/// Zen Companion (without mutating stored SQLite turns or breaking patch extraction):
/// - Edit blocks (`jinrai-table`, `jinrai-splice`, `jinrai-file`) start **collapsed** as a
///   compact 1-line non-pretty summary toggle (`jinrai://toggle-edit-block/<turn_id>:<idx>`).
/// - When expanded, they render **pretty-formatted** inside a standard language fence (`json`,
///   `yaml`, `toml`, `xml`, `markdown`, etc.) so Tree-Sitter automatically color-codes them.
/// - Standalone minified `json` / `jsonc` / `xml` blocks stay inline and are auto-pretty-formatted.
/// - Unclosed fences (still streaming) are emitted verbatim so live streaming never flickers.
pub(crate) fn format_turn_data_blocks_for_display(
    turn_id: &str,
    content: &str,
    expanded_keys: &std::collections::HashSet<String>,
) -> String {
    if !content.contains("```") && !content.contains("~~~") {
        return content.to_string();
    }
    static PATH_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static SHEET_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static TARGET_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let path_re = PATH_RE.get_or_init(|| {
        regex::Regex::new(r#"(?:path|file)\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s`]+))"#).unwrap()
    });
    let sheet_re = SHEET_RE.get_or_init(|| {
        regex::Regex::new(r#"sheet\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s`]+))"#).unwrap()
    });
    let target_re = TARGET_RE.get_or_init(|| {
        regex::Regex::new(r#"target\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s`]+))"#).unwrap()
    });

    let mut out = String::with_capacity(content.len() + 128);
    let mut lines = content.lines().peekable();
    let mut edit_block_idx = 0usize;
    let mut first_out = true;

    let push_line = |out: &mut String, first: &mut bool, s: &str| {
        if !*first {
            out.push('\n');
        }
        *first = false;
        out.push_str(s);
    };

    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        let fc = trimmed.chars().next();
        if matches!(fc, Some('`' | '~')) {
            let ch = fc.unwrap();
            let flen = trimmed.chars().take_while(|&c| c == ch).count();
            if flen >= 3 && (ch == '~' || !trimmed[flen..].contains('`')) {
                let info = trimmed[flen..].trim();
                let first_tok = info
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let is_table = matches!(first_tok.as_str(), "jinrai-table" | "jinrai_table");
                let is_splice = matches!(first_tok.as_str(), "jinrai-splice" | "jinrai_splice");
                let is_file = matches!(first_tok.as_str(), "jinrai-file" | "jinrai_file");
                let is_markdown_fence =
                    matches!(first_tok.as_str(), "markdown" | "md" | "gfm" | "commonmark")
                        && !info.contains("path=")
                        && !info.contains("file=");
                let track_nested = flen == 3
                    && (is_file
                        || is_markdown_fence
                        || info.contains("path=")
                        || info.contains("file="));

                let mut body_lines: Vec<&str> = Vec::new();
                let mut closed = false;
                let mut closing_line = "";
                let mut inner_depth = 0usize;
                for inner in lines.by_ref() {
                    let it = inner.trim();
                    if it.starts_with(ch)
                        && it.chars().take_while(|&c| c == ch).count() >= flen
                        && it.trim_start_matches(ch).trim().is_empty()
                    {
                        if inner_depth > 0 {
                            inner_depth -= 1;
                            body_lines.push(inner);
                            continue;
                        }
                        closed = true;
                        closing_line = inner;
                        break;
                    }
                    if track_nested {
                        let it_lead = inner.trim_start();
                        if it_lead.starts_with(ch) {
                            let ilen = it_lead.chars().take_while(|&c| c == ch).count();
                            let iinfo = it_lead[ilen..].trim();
                            if ilen >= 3
                                && !iinfo.is_empty()
                                && (ch == '~' || !iinfo.contains('`'))
                            {
                                inner_depth += 1;
                            }
                        }
                    }
                    body_lines.push(inner);
                }
                if !closed {
                    // Still streaming — leave verbatim so incomplete blocks never flicker
                    push_line(&mut out, &mut first_out, line);
                    for bl in body_lines {
                        push_line(&mut out, &mut first_out, bl);
                    }
                    continue;
                }

                let raw_body = body_lines.join("\n");
                let body_trim = raw_body.trim();

                // Unwrap standalone ```markdown / ```md / ```gfm blocks emitted by any LLM
                // so headings, lists, bold, inline code, tables, and nested code blocks render
                // as rich formatted Markdown inside Results instead of raw monospace source.
                if is_markdown_fence && !body_trim.is_empty() {
                    let norm_body = normalize_markdown_structure(body_trim);
                    if !first_out && !out.ends_with("\n\n") {
                        push_line(&mut out, &mut first_out, "");
                    }
                    for ml in norm_body.lines() {
                        push_line(&mut out, &mut first_out, ml);
                    }
                    if lines.peek().is_some_and(|next| !next.trim().is_empty()) {
                        push_line(&mut out, &mut first_out, "");
                    }
                    continue;
                }

                if is_table || is_splice || is_file {
                    let block_key = format!("{turn_id}:{edit_block_idx}");
                    edit_block_idx += 1;
                    let is_expanded = expanded_keys.contains(&block_key);

                    let path_val = path_re
                        .captures(info)
                        .and_then(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)))
                        .map(|m| m.as_str().trim().to_string())
                        .unwrap_or_default();
                    let sheet_val = sheet_re
                        .captures(info)
                        .and_then(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)))
                        .map(|m| m.as_str().trim().to_string())
                        .unwrap_or_default();
                    let target_val = target_re
                        .captures(info)
                        .and_then(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)))
                        .map(|m| m.as_str().trim().to_string())
                        .unwrap_or_default();

                    let display_lang = if is_table {
                        "json"
                    } else {
                        infer_display_lang_for_snippet(&path_val, body_trim)
                    };

                    let header_title = if is_table {
                        let mut parts = String::from("Table Patch");
                        if !path_val.is_empty() {
                            parts.push_str(&format!(" · {path_val}"));
                        }
                        if !sheet_val.is_empty() {
                            parts.push_str(&format!(" ({sheet_val})"));
                        }
                        if let Some(op_sum) = summarize_table_patch_json(body_trim) {
                            parts.push_str(&format!(" · {op_sum}"));
                        }
                        parts
                    } else if is_splice {
                        let mut parts = String::from("Splice");
                        if !path_val.is_empty() {
                            parts.push_str(&format!(" · {path_val}"));
                        }
                        if !target_val.is_empty() {
                            parts.push_str(&format!(" → {target_val}"));
                        }
                        parts
                    } else {
                        let line_cnt = body_lines.len().max(1);
                        let mut parts = String::from("File");
                        if !path_val.is_empty() {
                            parts.push_str(&format!(" · {path_val}"));
                        }
                        parts.push_str(&format!(
                            " ({line_cnt} {})",
                            if line_cnt == 1 { "line" } else { "lines" }
                        ));
                        parts
                    };

                    if !is_expanded {
                        let compact = compact_single_line_snippet(body_trim, 76);
                        let toggle_line = if compact.is_empty() {
                            format!("> [+ {header_title}](jinrai://toggle-edit-block/{block_key})")
                        } else {
                            format!(
                                "> [+ {header_title}](jinrai://toggle-edit-block/{block_key}) · `{compact}`"
                            )
                        };
                        push_line(&mut out, &mut first_out, &toggle_line);
                    } else {
                        let pretty_body = pretty_format_data_body(body_trim, display_lang);
                        let fence = if pretty_body.contains("```") {
                            "````"
                        } else {
                            "```"
                        };
                        push_line(
                            &mut out,
                            &mut first_out,
                            &format!(
                                "> [- Hide {header_title}](jinrai://toggle-edit-block/{block_key})"
                            ),
                        );
                        push_line(&mut out, &mut first_out, "");
                        push_line(&mut out, &mut first_out, &format!("{fence}{display_lang}"));
                        for pl in pretty_body.lines() {
                            push_line(&mut out, &mut first_out, pl);
                        }
                        push_line(&mut out, &mut first_out, fence);
                    }
                    continue;
                }

                // Standalone minified JSON / XML fences stay inline, but auto-pretty-format for clarity
                if matches!(first_tok.as_str(), "json" | "jsonc")
                    && body_lines.len() <= 2
                    && body_trim.len() > 24
                    && (body_trim.starts_with('{') || body_trim.starts_with('['))
                    && let Ok(val) = serde_json::from_str::<serde_json::Value>(body_trim)
                    && let Ok(pretty) = serde_json::to_string_pretty(&val)
                {
                    push_line(&mut out, &mut first_out, line);
                    for pl in pretty.lines() {
                        push_line(&mut out, &mut first_out, pl);
                    }
                    push_line(&mut out, &mut first_out, closing_line);
                    continue;
                }
                if first_tok == "xml"
                    && body_lines.len() == 1
                    && body_trim.starts_with('<')
                    && body_trim.contains("><")
                    && let Ok(pretty) =
                        format_structured_document(body_trim, StructuredFormat::Xml)
                {
                    push_line(&mut out, &mut first_out, line);
                    for pl in pretty.trim_end().lines() {
                        push_line(&mut out, &mut first_out, pl);
                    }
                    push_line(&mut out, &mut first_out, closing_line);
                    continue;
                }

                // Pass all other fences through verbatim
                push_line(&mut out, &mut first_out, line);
                for bl in body_lines {
                    push_line(&mut out, &mut first_out, bl);
                }
                push_line(&mut out, &mut first_out, closing_line);
                continue;
            }
        }
        push_line(&mut out, &mut first_out, line);
    }
    out
}

/// Formats live streaming assistant Markdown so an accidental opening ```` ```markdown ```` /
/// ```` ```md ```` wrapper renders as rich Markdown immediately while tokens arrive instead of
/// sitting as raw monospace text until the stream completes.
pub(crate) fn format_streaming_markdown_for_display(raw: &str) -> String {
    let trimmed_start = raw.trim_start_matches('\n');
    let mut working = trimmed_start.to_string();
    if let Some((first_line, rest)) = trimmed_start.split_once('\n') {
        let t = first_line.trim_start();
        if let Some(ch @ ('`' | '~')) = t.chars().next() {
            let flen = t.chars().take_while(|&c| c == ch).count();
            if flen >= 3 && (ch == '~' || !t[flen..].contains('`')) {
                let info = t[flen..].trim().to_ascii_lowercase();
                if matches!(info.as_str(), "markdown" | "md" | "gfm" | "commonmark") {
                    working = rest.to_string();
                    // Strip trailing closing fence if the stream already emitted it
                    if let Some((before_last, last_line)) = working.rsplit_once('\n') {
                        let lt = last_line.trim();
                        if lt.starts_with(ch)
                            && lt.chars().take_while(|&c| c == ch).count() >= flen
                            && lt.trim_start_matches(ch).trim().is_empty()
                        {
                            working = before_last.to_string();
                        }
                    }
                }
            }
        }
    }
    if working.contains("```") || working.contains("~~~") {
        let empty_exp = std::collections::HashSet::new();
        format_turn_data_blocks_for_display("streaming", &working, &empty_exp)
    } else {
        working
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InlineMdKind {
    Code,
    Bold,
    Italic,
}

/// Parses inline Markdown spans (`` `code` ``, `` ``code`` ``, `**bold**`, `*italic*`) into clean
/// display text plus byte-range style spans for GPUI `StyledText`. Unclosed delimiters stay literal.
pub(crate) fn parse_inline_markdown_spans(
    raw: &str,
) -> (String, Vec<(std::ops::Range<usize>, InlineMdKind)>) {
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut spans: Vec<(std::ops::Range<usize>, InlineMdKind)> = Vec::new();
    let mut i = 0usize;

    while i < len {
        // 1. Inline code: `...` or ``...``
        if bytes[i] == b'`' {
            let mut ticks = 0usize;
            while i + ticks < len && bytes[i + ticks] == b'`' {
                ticks += 1;
            }
            let content_start = i + ticks;
            let delim = &raw[i..content_start];
            if let Some(rel_end) = raw[content_start..].find(delim) {
                let code_raw = &raw[content_start..content_start + rel_end];
                if !code_raw.is_empty() && !code_raw.contains('\n') {
                    let start = out.len();
                    out.push_str(code_raw);
                    let end = out.len();
                    spans.push((start..end, InlineMdKind::Code));
                    i = content_start + rel_end + ticks;
                    continue;
                }
            }
            out.push_str(delim);
            i = content_start;
            continue;
        }

        // 2. Bold: **...** (may nest inline `code` spans inside!)
        if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'*' {
            let content_start = i + 2;
            if let Some(rel_end) = raw[content_start..].find("**") {
                let inner = &raw[content_start..content_start + rel_end];
                if !inner.is_empty() && !inner.starts_with(' ') && !inner.ends_with(' ') {
                    let (inner_text, inner_spans) = parse_inline_markdown_spans(inner);
                    let base = out.len();
                    out.push_str(&inner_text);
                    let end = out.len();
                    spans.push((base..end, InlineMdKind::Bold));
                    for (r, k) in inner_spans {
                        spans.push(((base + r.start)..(base + r.end), k));
                    }
                    i = content_start + rel_end + 2;
                    continue;
                }
            }
            out.push_str("**");
            i += 2;
            continue;
        }

        // 3. Italic: *...* (require non-space boundaries so `2 * 3` stays literal)
        if bytes[i] == b'*'
            && i + 1 < len
            && bytes[i + 1] != b'*'
            && bytes[i + 1] != b' '
        {
            let content_start = i + 1;
            if let Some(rel_end) = raw[content_start..].find('*') {
                let inner = &raw[content_start..content_start + rel_end];
                if !inner.is_empty() && !inner.ends_with(' ') && !inner.contains('\n') {
                    let (inner_text, inner_spans) = parse_inline_markdown_spans(inner);
                    let base = out.len();
                    out.push_str(&inner_text);
                    let end = out.len();
                    spans.push((base..end, InlineMdKind::Italic));
                    for (r, k) in inner_spans {
                        spans.push(((base + r.start)..(base + r.end), k));
                    }
                    i = content_start + rel_end + 1;
                    continue;
                }
            }
        }

        // Regular UTF-8 char
        let ch = raw[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    (out, spans)
}

/// Renders prose containing inline Markdown (`` `code` ``, `**bold**`, `*italic*`) as a crisp
/// GPUI `StyledText` element with tinted inline code highlights and zero raw backticks.
pub(crate) fn render_inline_markdown_text(raw: &str, code_fg: Hsla, bold_fg: Hsla) -> StyledText {
    let (clean, spans) = parse_inline_markdown_spans(raw);
    let code_style = HighlightStyle {
        color: Some(code_fg),
        font_weight: Some(FontWeight::MEDIUM),
        background_color: Some(code_fg.opacity(0.14)),
        ..Default::default()
    };
    let bold_style = HighlightStyle {
        color: Some(bold_fg),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    let italic_style = HighlightStyle {
        font_style: Some(gpui_kit::FontStyle::Italic),
        ..Default::default()
    };
    let highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = spans
        .into_iter()
        .map(|(r, kind)| {
            let st = match kind {
                InlineMdKind::Code => code_style,
                InlineMdKind::Bold => bold_style,
                InlineMdKind::Italic => italic_style,
            };
            (r, st)
        })
        .collect();
    if highlights.is_empty() {
        StyledText::new(clean)
    } else {
        StyledText::new(clean).with_highlights(highlights)
    }
}

fn infer_display_lang_for_snippet(path: &str, body: &str) -> &'static str {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some("json" | "jsonc") => "json",
        Some("yaml" | "yml") => "yaml",
        Some("toml") => "toml",
        Some("xml" | "svg" | "html" | "htm") => "xml",
        Some("md" | "markdown") => "markdown",
        Some("csv" | "tsv") => "csv",
        Some("rs") => "rust",
        Some("py") => "python",
        Some("sh" | "bash" | "zsh") => "bash",
        Some("diff" | "patch") => "diff",
        _ => {
            if (body.starts_with('{') || body.starts_with('['))
                && serde_json::from_str::<serde_json::Value>(body).is_ok()
            {
                "json"
            } else {
                ""
            }
        }
    }
}

fn pretty_format_data_body(body: &str, display_lang: &str) -> String {
    if display_lang == "json"
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(body)
        && let Ok(pretty) = serde_json::to_string_pretty(&val)
    {
        return pretty;
    }
    if display_lang == "xml"
        && body.starts_with('<')
        && let Ok(pretty) = format_structured_document(body, StructuredFormat::Xml)
    {
        return pretty.trim_end().to_string();
    }
    body.trim_end().to_string()
}

fn compact_single_line_snippet(raw: &str, max_chars: usize) -> String {
    let collapsed: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('`', "'");
    if collapsed.chars().count() <= max_chars {
        collapsed
    } else {
        let mut s: String = collapsed.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn summarize_table_patch_json(body: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(body).ok()?;
    let ops = val
        .get("ops")
        .and_then(|v| v.as_array())
        .or_else(|| val.as_array())?;
    let first = ops.first()?;
    let op_name = first.get("op")?.as_str()?;
    let first_desc = match op_name {
        "set_cell" | "update_cell" | "edit_cell" | "change_cell" | "set_value" => {
            let target = first
                .get("cell")
                .or_else(|| first.get("coord"))
                .or_else(|| first.get("address"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| {
                    let r = first.get("row")?.as_u64()?;
                    let c = first
                        .get("col")
                        .or_else(|| first.get("column"))
                        .and_then(|v| v.as_str())?;
                    Some(format!("row {r}.{c}"))
                })
                .unwrap_or_else(|| "cell".to_string());
            let v = first
                .get("value")
                .or_else(|| first.get("val"))
                .or_else(|| first.get("new_value"))
                .map(|v| match v {
                    serde_json::Value::String(s) => format!("\"{s}\""),
                    other => other.to_string(),
                })
                .unwrap_or_default();
            format!("set {target} = {v}")
        }
        "set_formula" | "update_formula" | "formula" => {
            let target = first
                .get("cell")
                .or_else(|| first.get("coord"))
                .and_then(|v| v.as_str())
                .unwrap_or("cell");
            let f = first
                .get("formula")
                .or_else(|| first.get("value"))
                .or_else(|| first.get("expr"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            format!("formula {target} = {f}")
        }
        "add_row" | "insert_row" | "append_row" | "new_row" => "add row".to_string(),
        "update_row" | "edit_row" | "set_row" | "modify_row" => {
            let r = first
                .get("row")
                .or_else(|| first.get("row_index"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            format!("update row {r}")
        }
        "delete_row" | "remove_row" | "drop_row" => {
            let r = first
                .get("row")
                .or_else(|| first.get("row_index"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            format!("delete row {r}")
        }
        "add_column" | "insert_column" | "append_column" | "new_column" | "add_col" => {
            let h = first
                .get("header")
                .or_else(|| first.get("name"))
                .or_else(|| first.get("column"))
                .and_then(|v| v.as_str())
                .unwrap_or("col");
            format!("add col {h}")
        }
        "rename_column"
        | "set_column_name"
        | "rename_col"
        | "update_column_name"
        | "set_header"
        | "rename_header"
        | "update_header"
        | "edit_column_name"
        | "change_column_name" => {
            let h = first
                .get("new_header")
                .or_else(|| first.get("value"))
                .or_else(|| first.get("new_name"))
                .or_else(|| first.get("name"))
                .or_else(|| first.get("to"))
                .and_then(|v| v.as_str())
                .unwrap_or("col");
            format!("rename col → {h}")
        }
        "add_sheet" | "create_sheet" | "new_sheet" | "insert_sheet" => {
            let n = first
                .get("name")
                .or_else(|| first.get("sheet"))
                .and_then(|v| v.as_str())
                .unwrap_or("sheet");
            format!("add sheet {n}")
        }
        "replace_sheet" | "set_sheet" | "overwrite_sheet" => "replace sheet".to_string(),
        other => other.to_string(),
    };
    if ops.len() > 1 {
        Some(format!("{first_desc} (+{} more)", ops.len() - 1))
    } else {
        Some(first_desc)
    }
}

/// Auto-pretty-formats single-line minified JSON or XML snippets when yanked into the Prompt
/// editor for manual editing, while leaving already-formatted multi-line snippets untouched.
pub(crate) fn maybe_pretty_format_yanked_snippet(
    raw_snippet: &str,
    format: StructuredFormat,
) -> String {
    if raw_snippet.contains('\n') {
        return raw_snippet.to_string();
    }
    let trimmed = raw_snippet.trim();
    match format {
        StructuredFormat::Json => {
            let indent_len = raw_snippet.len() - raw_snippet.trim_start().len();
            let base_indent = &raw_snippet[..indent_len];
            // Case 1: standalone JSON object or array
            if (trimmed.starts_with('{') || trimmed.starts_with('['))
                && trimmed.len() > 24
                && let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed)
                && let Ok(pretty) = serde_json::to_string_pretty(&val)
            {
                return pretty
                    .lines()
                    .map(|l| format!("{base_indent}{l}"))
                    .collect::<Vec<_>>()
                    .join("\n");
            }
            // Case 2: `"key": {minified}` or `"key": [minified]`
            if let Some(after_q) = trimmed.strip_prefix('"')
                && let Some(end_q) = after_q.find('"')
            {
                let rest = &after_q[end_q + 1..];
                if let Some(colon) = rest.find(':')
                    && rest[..colon].trim().is_empty()
                {
                    let val_raw = rest[colon + 1..].trim();
                    let trailing_comma = val_raw.ends_with(',');
                    let val_clean = val_raw.trim_end_matches(',').trim();
                    if (val_clean.starts_with('{') || val_clean.starts_with('['))
                        && val_clean.len() > 24
                        && let Ok(val) = serde_json::from_str::<serde_json::Value>(val_clean)
                        && let Ok(pretty) = serde_json::to_string_pretty(&val)
                    {
                        let key_prefix = format!("{base_indent}\"{}\": ", &after_q[..end_q]);
                        let mut lines_iter = pretty.lines();
                        let mut out = String::new();
                        if let Some(first_l) = lines_iter.next() {
                            out.push_str(&key_prefix);
                            out.push_str(first_l);
                        }
                        for l in lines_iter {
                            out.push('\n');
                            out.push_str(base_indent);
                            out.push_str(l);
                        }
                        if trailing_comma {
                            out.push(',');
                        }
                        return out;
                    }
                }
            }
            raw_snippet.to_string()
        }
        StructuredFormat::Xml => {
            if trimmed.starts_with('<')
                && trimmed.contains("><")
                && let Ok(pretty) = format_structured_document(trimmed, StructuredFormat::Xml)
            {
                return pretty.trim_end().to_string();
            }
            raw_snippet.to_string()
        }
        StructuredFormat::Yaml | StructuredFormat::Toml => raw_snippet.to_string(),
    }
}

/// Token-level single-line syntax highlighter for JSON, YAML, TOML, and XML using GPUI `StyledText`.
/// Produces crisp theme-aware coloring for keys, strings, numbers, booleans/null, tags/attributes,
/// comments, and structural punctuation (including inline objects/arrays on a single line).
pub(crate) fn compute_structured_line_highlights(
    line: &str,
    format: StructuredFormat,
    fg: Hsla,
    primary: Hsla,
    muted_fg: Hsla,
    warning: Hsla,
    success: Hsla,
    info: Hsla,
) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
    let key_style = HighlightStyle {
        color: Some(primary),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    let str_style = HighlightStyle {
        color: Some(success),
        ..Default::default()
    };
    let num_style = HighlightStyle {
        color: Some(warning),
        ..Default::default()
    };
    let kw_style = HighlightStyle {
        color: Some(info),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    let punct_style = HighlightStyle {
        color: Some(muted_fg),
        ..Default::default()
    };
    let comment_style = HighlightStyle {
        color: Some(muted_fg),
        font_style: Some(gpui_kit::gpui::FontStyle::Italic),
        ..Default::default()
    };
    let section_style = HighlightStyle {
        color: Some(warning),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    let attr_style = HighlightStyle {
        color: Some(info),
        ..Default::default()
    };
    let _ = fg;

    let mut spans: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
    match format {
        StructuredFormat::Json => {
            scan_json_tokens(
                line,
                0,
                key_style,
                str_style,
                num_style,
                kw_style,
                punct_style,
                &mut spans,
            );
        }
        StructuredFormat::Yaml => {
            let trimmed = line.trim_start();
            let indent = line.len() - trimmed.len();
            if trimmed.starts_with('#') {
                spans.push((indent..line.len(), comment_style));
                return spans;
            }
            let mut pos = indent;
            if trimmed.starts_with("- ") {
                spans.push((pos..pos + 1, punct_style));
                pos += 2;
            }
            let body = &line[pos..];
            if let Some(colon) = find_unquoted_byte(body, b':') {
                let key_slice = &body[..colon];
                let after = &body[colon + 1..];
                if !key_slice.is_empty() && (after.is_empty() || after.starts_with(' ')) {
                    spans.push((pos..pos + colon, key_style));
                    spans.push((pos + colon..pos + colon + 1, punct_style));
                    let val_offset = pos + colon + 1;
                    scan_scalar_or_inline_tokens(
                        after,
                        val_offset,
                        key_style,
                        str_style,
                        num_style,
                        kw_style,
                        punct_style,
                        comment_style,
                        &mut spans,
                    );
                    return spans;
                }
            }
            scan_scalar_or_inline_tokens(
                body,
                pos,
                key_style,
                str_style,
                num_style,
                kw_style,
                punct_style,
                comment_style,
                &mut spans,
            );
        }
        StructuredFormat::Toml => {
            let trimmed = line.trim_start();
            let indent = line.len() - trimmed.len();
            if trimmed.starts_with('#') {
                spans.push((indent..line.len(), comment_style));
                return spans;
            }
            if trimmed.starts_with('[')
                && let Some(end_b) = trimmed.rfind(']')
            {
                spans.push((indent..indent + end_b + 1, section_style));
                let tail = &trimmed[end_b + 1..];
                if let Some(hash) = tail.find('#') {
                    spans.push((indent + end_b + 1 + hash..line.len(), comment_style));
                }
                return spans;
            }
            if let Some(eq) = find_unquoted_byte(trimmed, b'=') {
                let key_end = indent + trimmed[..eq].trim_end().len();
                if key_end > indent {
                    spans.push((indent..key_end, key_style));
                }
                spans.push((indent + eq..indent + eq + 1, punct_style));
                scan_scalar_or_inline_tokens(
                    &trimmed[eq + 1..],
                    indent + eq + 1,
                    key_style,
                    str_style,
                    num_style,
                    kw_style,
                    punct_style,
                    comment_style,
                    &mut spans,
                );
            }
        }
        StructuredFormat::Xml => {
            let bytes = line.as_bytes();
            let mut i = 0usize;
            while i < bytes.len() {
                if bytes[i..].starts_with(b"<!--") {
                    let end = line[i..]
                        .find("-->")
                        .map(|e| i + e + 3)
                        .unwrap_or(bytes.len());
                    spans.push((i..end, comment_style));
                    i = end;
                    continue;
                }
                if bytes[i..].starts_with(b"<?") {
                    let end = line[i..]
                        .find("?>")
                        .map(|e| i + e + 2)
                        .unwrap_or(bytes.len());
                    spans.push((i..end, comment_style));
                    i = end;
                    continue;
                }
                if bytes[i] == b'<' {
                    let open_end = if bytes.get(i + 1) == Some(&b'/') {
                        i + 2
                    } else {
                        i + 1
                    };
                    spans.push((i..open_end, punct_style));
                    i = open_end;
                    let name_start = i;
                    while i < bytes.len()
                        && !bytes[i].is_ascii_whitespace()
                        && bytes[i] != b'>'
                        && bytes[i] != b'/'
                    {
                        i += 1;
                    }
                    if i > name_start {
                        spans.push((name_start..i, key_style));
                    }
                    while i < bytes.len() && bytes[i] != b'>' {
                        if bytes[i].is_ascii_whitespace() {
                            i += 1;
                            continue;
                        }
                        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'>') {
                            spans.push((i..i + 2, punct_style));
                            i += 2;
                            break;
                        }
                        if bytes[i] == b'"' || bytes[i] == b'\'' {
                            let q = bytes[i];
                            let q_start = i;
                            i += 1;
                            while i < bytes.len() && bytes[i] != q {
                                i += 1;
                            }
                            if i < bytes.len() {
                                i += 1;
                            }
                            spans.push((q_start..i, str_style));
                            continue;
                        }
                        if bytes[i] == b'=' {
                            spans.push((i..i + 1, punct_style));
                            i += 1;
                            continue;
                        }
                        let a_start = i;
                        while i < bytes.len()
                            && !bytes[i].is_ascii_whitespace()
                            && bytes[i] != b'='
                            && bytes[i] != b'>'
                            && bytes[i] != b'/'
                        {
                            i += 1;
                        }
                        if i > a_start {
                            spans.push((a_start..i, attr_style));
                        }
                    }
                    if i < bytes.len() && bytes[i] == b'>' {
                        spans.push((i..i + 1, punct_style));
                        i += 1;
                    }
                    continue;
                }
                i += line[i..].chars().next().map_or(1, char::len_utf8);
            }
        }
    }
    spans
}

#[allow(clippy::too_many_arguments)]
fn scan_json_tokens(
    s: &str,
    base: usize,
    key_style: HighlightStyle,
    str_style: HighlightStyle,
    num_style: HighlightStyle,
    kw_style: HighlightStyle,
    punct_style: HighlightStyle,
    spans: &mut Vec<(std::ops::Range<usize>, HighlightStyle)>,
) {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'"' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            let after = s[i..].trim_start();
            let style = if after.starts_with(':') {
                key_style
            } else {
                str_style
            };
            spans.push((base + start..base + i, style));
            continue;
        }
        if matches!(b, b'{' | b'}' | b'[' | b']' | b':' | b',') {
            spans.push((base + i..base + i + 1, punct_style));
            i += 1;
            continue;
        }
        if b == b'-' || b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_digit()
                    || matches!(bytes[i], b'.' | b'e' | b'E' | b'+' | b'-'))
            {
                i += 1;
            }
            spans.push((base + start..base + i, num_style));
            continue;
        }
        let mut matched_kw = false;
        for kw in ["true", "false", "null"] {
            if s[i..].starts_with(kw)
                && !bytes
                    .get(i + kw.len())
                    .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
            {
                spans.push((base + i..base + i + kw.len(), kw_style));
                i += kw.len();
                matched_kw = true;
                break;
            }
        }
        if !matched_kw {
            i += s[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn scan_scalar_or_inline_tokens(
    s: &str,
    base: usize,
    key_style: HighlightStyle,
    str_style: HighlightStyle,
    num_style: HighlightStyle,
    kw_style: HighlightStyle,
    punct_style: HighlightStyle,
    comment_style: HighlightStyle,
    spans: &mut Vec<(std::ops::Range<usize>, HighlightStyle)>,
) {
    let comment_pos = find_inline_comment_byte(s);
    let (val_part, comment_start) = match comment_pos {
        Some(pos) => (&s[..pos], Some(pos)),
        None => (s, None),
    };
    let trimmed = val_part.trim();
    if !trimmed.is_empty() {
        let lead = val_part.len() - val_part.trim_start().len();
        let val_start = base + lead;
        let val_end = val_start + trimmed.len();
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            scan_json_tokens(
                trimmed,
                val_start,
                key_style,
                str_style,
                num_style,
                kw_style,
                punct_style,
                spans,
            );
        } else if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2)
        {
            spans.push((val_start..val_end, str_style));
        } else if matches!(
            trimmed.to_ascii_lowercase().as_str(),
            "true" | "false" | "null" | "~" | "yes" | "no"
        ) {
            spans.push((val_start..val_end, kw_style));
        } else if looks_like_numeric_or_date_scalar(trimmed) {
            spans.push((val_start..val_end, num_style));
        }
    }
    if let Some(pos) = comment_start {
        spans.push((base + pos..base + s.len(), comment_style));
    }
}

fn find_unquoted_byte(s: &str, target: u8) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && q == b'"' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == target {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn find_inline_comment_byte(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && q == b'"' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn looks_like_numeric_or_date_scalar(s: &str) -> bool {
    let clean = s.replace('_', "");
    if clean.parse::<f64>().is_ok() {
        return true;
    }
    // ISO date like 2026-12-27
    let b = s.as_bytes();
    b.len() >= 10
        && b[0..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_structured_code_line(
    line: &str,
    format: StructuredFormat,
    fg: Hsla,
    primary: Hsla,
    muted_fg: Hsla,
    warning: Hsla,
    success: Hsla,
    info: Hsla,
) -> gpui_kit::gpui::AnyElement {
    if line.trim().is_empty() {
        return div().child(" ").into_any_element();
    }
    let spans = compute_structured_line_highlights(
        line, format, fg, primary, muted_fg, warning, success, info,
    );
    div()
        .whitespace_nowrap()
        .text_color(fg)
        .child(StyledText::new(line.to_string()).with_highlights(spans))
        .into_any_element()
}


pub(crate) fn is_clutter_font_name(name: &str) -> bool {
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


pub(crate) fn build_curated_font_choices(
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

/// Converts workspace file mentions (`budget.xlsx`, `chapters/01.md`) and canonical dataspace
/// references (`budget.xlsx::Projections.col[revenue]`, backticked or bare) in Results prose
/// into clickable `jinrai://open-doc/<encoded>` Markdown links while skipping fenced code blocks,
/// existing Markdown links, and external URLs.
pub(crate) fn linkify_workspace_doc_refs(text: &str, ws_files: &[WorkspaceFileEntry]) -> String {
    if text.is_empty() || ws_files.is_empty() {
        return text.to_string();
    }
    // Build longest-first list of `(needle_lower, canonical_rel)` for both full rel paths and basenames.
    let mut candidates: Vec<(String, String)> = Vec::with_capacity(ws_files.len() * 2);
    for f in ws_files {
        let rel = f.rel.trim();
        if rel.len() >= 3 {
            candidates.push((rel.to_ascii_lowercase(), rel.to_string()));
        }
        if let Some(base) = std::path::Path::new(rel)
            .file_name()
            .and_then(|n| n.to_str())
            && base.len() >= 3
            && !base.eq_ignore_ascii_case(rel)
        {
            candidates.push((base.to_ascii_lowercase(), rel.to_string()));
        }
    }
    if candidates.is_empty() {
        return text.to_string();
    }
    candidates.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
    candidates.dedup_by(|a, b| a.0 == b.0);

    let mut out = String::with_capacity(text.len() + 64);
    let mut in_fence: Option<(char, usize)> = None;

    for chunk in text.split_inclusive('\n') {
        let line_no_nl = chunk.trim_end_matches(['\r', '\n']);
        let nl = &chunk[line_no_nl.len()..];
        let trimmed = line_no_nl.trim_start();
        if let Some((fch, flen)) = in_fence {
            out.push_str(chunk);
            let run = trimmed.chars().take_while(|&c| c == fch).count();
            if run >= flen && trimmed[run..].trim().is_empty() {
                in_fence = None;
            }
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fch = trimmed.chars().next().unwrap();
            let flen = trimmed.chars().take_while(|&c| c == fch).count();
            if flen >= 3 {
                in_fence = Some((fch, flen));
                out.push_str(chunk);
                continue;
            }
        }
        out.push_str(&linkify_ws_line(line_no_nl, &candidates));
        out.push_str(nl);
    }
    out
}

fn is_ws_boundary_before(line: &str, byte_idx: usize) -> bool {
    if byte_idx == 0 {
        return true;
    }
    let Some(ch) = line[..byte_idx].chars().next_back() else {
        return true;
    };
    !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '/' | '.' | ':'))
}

fn scan_dataspace_tail_end(s: &str) -> usize {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut bracket_depth = 0usize;
    let mut in_quotes = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_quotes {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_quotes = false;
            }
            i += 1;
            continue;
        }
        if bracket_depth > 0 {
            if b == b'"' {
                in_quotes = true;
            } else if b == b'[' {
                bracket_depth += 1;
            } else if b == b']' {
                bracket_depth -= 1;
            }
            i += 1;
            continue;
        }
        if b == b'[' {
            bracket_depth += 1;
            i += 1;
            continue;
        }
        if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/' | b'#' | b'!' | b':') {
            i += 1;
            continue;
        }
        break;
    }
    // Trim trailing sentence punctuation (`.`, `:`, `/`) outside brackets
    let mut end = i;
    while end > 0 && matches!(bytes[end - 1], b'.' | b':' | b'/') {
        end -= 1;
    }
    end
}

fn match_ws_ref_at(
    line: &str,
    lower: &str,
    pos: usize,
    candidates: &[(String, String)],
) -> Option<(usize, String, String)> {
    // Check optional `@` prefix right before filename
    let rest_low = &lower[pos..];
    for (needle, canon_rel) in candidates {
        if rest_low.starts_with(needle.as_str()) {
            let after_name = pos + needle.len();
            if !line.is_char_boundary(after_name) {
                continue;
            }
            // Check if followed by `::` dataspace node path
            if line[after_name..].starts_with("::") {
                let tail_start = after_name + 2;
                let tail_len = scan_dataspace_tail_end(&line[tail_start..]);
                if tail_len > 0 {
                    let full_end = tail_start + tail_len;
                    let display = line[pos..full_end].to_string();
                    let target = format!("{canon_rel}::{}", &line[tail_start..full_end]);
                    return Some((full_end, display, target));
                }
            }
            // Standalone filename: verify clean right boundary (not mid-identifier/extension)
            let next_ch = line[after_name..].chars().next();
            let valid_right = next_ch.is_none_or(|c| {
                !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '/'))
            });
            if valid_right {
                let display = line[pos..after_name].to_string();
                return Some((after_name, display, canon_rel.clone()));
            }
        }
    }
    None
}

fn linkify_ws_line(line: &str, candidates: &[(String, String)]) -> String {
    let lower = line.to_ascii_lowercase();
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len() + 32);
    let mut i = 0usize;

    while i < bytes.len() {
        // Skip existing Markdown links `[...](...)` and images `![...](...)` untouched
        if bytes[i] == b'[' || (bytes[i] == b'!' && i + 1 < bytes.len() && bytes[i + 1] == b'[') {
            let open_br = if bytes[i] == b'!' { i + 1 } else { i };
            let mut depth = 1usize;
            let mut j = open_br + 1;
            let mut close_br = None;
            while j < bytes.len() {
                if bytes[j] == b'[' {
                    depth += 1;
                } else if bytes[j] == b']' {
                    depth -= 1;
                    if depth == 0 {
                        close_br = Some(j);
                        break;
                    }
                }
                j += 1;
            }
            if let Some(cb) = close_br
                && cb + 1 < bytes.len()
                && bytes[cb + 1] == b'('
                && let Some(paren_rel) = line[cb + 2..].find(')')
            {
                let link_end = cb + 2 + paren_rel + 1;
                out.push_str(&line[i..link_end]);
                i = link_end;
                continue;
            }
        }
        // Skip raw URLs (`http://`, `https://`, `jinrai://`, `file://`)
        if lower[i..].starts_with("http://")
            || lower[i..].starts_with("https://")
            || lower[i..].starts_with("jinrai://")
            || lower[i..].starts_with("file://")
        {
            let url_end = line[i..]
                .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '>'))
                .map(|d| i + d)
                .unwrap_or(line.len());
            out.push_str(&line[i..url_end]);
            i = url_end;
            continue;
        }
        // Inline backtick span `` `budget.xlsx::Projections.col[revenue]` `` -> clickable link!
        if bytes[i] == b'`' {
            let tick_run = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if tick_run == 1 {
                if let Some(close_rel) = line[i + 1..].find('`') {
                    let inner_start = i + 1;
                    let inner_end = inner_start + close_rel;
                    let raw_inner = line[inner_start..inner_end].trim();
                    let inner = raw_inner.strip_prefix('@').unwrap_or(raw_inner);
                    let inner_low = inner.to_ascii_lowercase();
                    if let Some((m_end, display, target)) =
                        match_ws_ref_at(inner, &inner_low, 0, candidates)
                        && m_end == inner.len()
                    {
                        let enc = jinrai_core::encode_guide_uri_component(&target);
                        out.push_str(&format!("[`{display}`](jinrai://open-doc/{enc})"));
                        i = inner_end + 1;
                        continue;
                    }
                    // Preserve non-doc inline code span untouched
                    out.push_str(&line[i..=inner_end]);
                    i = inner_end + 1;
                    continue;
                }
            } else {
                let delim = &line[i..i + tick_run];
                if let Some(close_rel) = line[i + tick_run..].find(delim) {
                    let end = i + tick_run + close_rel + tick_run;
                    out.push_str(&line[i..end]);
                    i = end;
                    continue;
                }
                out.push_str(delim);
                i += tick_run;
                continue;
            }
        }
        // Bare workspace file or `file::node` reference at clean boundary
        if is_ws_boundary_before(line, i)
            && let Some((m_end, display, target)) = match_ws_ref_at(line, &lower, i, candidates)
        {
            let enc = jinrai_core::encode_guide_uri_component(&target);
            out.push_str(&format!("[`{display}`](jinrai://open-doc/{enc})"));
            i = m_end;
            continue;
        }
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

