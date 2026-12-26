use crate::*;

pub(crate) const AUTO_SYMBOL: &str = "✦";

pub(crate) const DEFAULT_OLLAMA_CTX: u32 = 65536;

pub(crate) const DEFAULT_OLLAMA_TEMP: &str = "0.8";

pub(crate) const DEFAULT_OLLAMA_REP: &str = "1.1";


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
| `Alt+Shift+Up` | Move active session up in sidebar (`⌘+⌥+Shift+↑` on macOS) |
| `Alt+Shift+Down` | Move active session down in sidebar (`⌘+⌥+Shift+↓` on macOS) |
| `Ctrl+Shift+R` | Toggle Rich (Formatted / Table Grid / Structured) vs Raw view |
| `Ctrl+Shift+H` | Toggle Brief mode (collapse thinking) |
| `Ctrl+Shift+I` | Toggle inline Images |
| `Ctrl+Shift+T` | Toggle Thinking mode |
| `Ctrl+Shift+G` | Toggle Diffusion / ComfyUI |
| `Ctrl+Shift+W` | Toggle per-session Search (`/web` & `/pic` — independent of Global Online) |
| `Alt+A` | Open Unified Providers modal (LLM Providers tab) |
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
| `Alt+G` | Open Unified Providers modal (ComfyUI / Diffusion tab) |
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

    pub(crate) fn toggle_maximize_pane(
        &mut self,
        pane: MaximizedPane,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.layout.maximized_pane == Some(pane) {
            self.layout.maximized_pane = None;
            self.status_text = SharedString::from("Restored split layout");
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        } else {
            self.layout.maximized_pane = Some(pane);
            let name = match pane {
                MaximizedPane::Results => {
                    self.root_focus_handle.focus(window, cx);
                    "Results"
                }
                MaximizedPane::Deck => {
                    self.deck.focus_handle.focus(window, cx);
                    "Deck"
                }
                MaximizedPane::Document => {
                    self.root_focus_handle.focus(window, cx);
                    "Document"
                }
                MaximizedPane::Prompt => {
                    self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    "Prompt"
                }
                MaximizedPane::ZenCompanion => {
                    self.ai_drawer.input.update(cx, |ed, cx| ed.focus(window, cx));
                    "Writing Companion"
                }
                MaximizedPane::ZenReference => {
                    self.root_focus_handle.focus(window, cx);
                    "Reference & Preview"
                }
                MaximizedPane::Timeline => {
                    self.layout.timeline_open = true;
                    self.layout.timeline_focus.focus(window, cx);
                    "Timeline & Queue"
                }
            };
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
        if self.layout.maximized_pane.is_some() {
            self.layout.maximized_pane = None;
            self.status_text = SharedString::from("Restored split layout");
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            cx.notify();
            return;
        }
        let target = if self.layout.zen_mode {
            if self.ai_drawer.open && self.ai_drawer.input.read(cx).focus_handle(cx).is_focused(window) {
                MaximizedPane::ZenCompanion
            } else if self.layout.zen_preview_open {
                MaximizedPane::ZenReference
            } else if self.ai_drawer.open {
                MaximizedPane::ZenCompanion
            } else {
                return;
            }
        } else if self.layout.collage_mode && self.deck.focus_handle.contains_focused(window, cx) {
            MaximizedPane::Deck
        } else if self.prompt.input.read(cx).focus_handle(cx).is_focused(window)
            && (self.workspace.editing_file.is_some() || self.doc.active_table_editor.is_some())
        {
            MaximizedPane::Prompt
        } else if self.layout.collage_mode {
            MaximizedPane::Deck
        } else if self.layout.doc_col_open {
            MaximizedPane::Document
        } else {
            MaximizedPane::Results
        };
        self.toggle_maximize_pane(target, window, cx);
    }
}


/// Tight, single-line (`nowrap`), zero-truncation table styling for LLM-crafted Markdown tables
/// in Results, Document Column Markdown/HTML/Slide Decks, and `Ctrl+I` Scratchpad.
/// Columns expand to full content width and scroll horizontally instead of wrapping or truncating.
pub(crate) fn compact_markdown_table_style(base_font_px: f32, doc_heading_px: Option<f32>) -> TextViewStyle {
    let mut style = TextViewStyle::default();
    if let Some(h_px) = doc_heading_px {
        style.heading_base_font_size = px(h_px);
    }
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
    let muted_fg = cx.theme().muted_foreground;
    let hash = fnv1a_hash(code.as_ref());
    let btn_id = SharedString::from(format!("code-copy-{hash:016x}"));
    let render_btn_id = SharedString::from(format!("code-render-{hash:016x}"));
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

    let is_active_prompt = is_prompt_card
        && weak_app
            .upgrade()
            .and_then(|app| {
                app.read(cx)
                    .comfy
                    .active_prompt
                    .as_deref()
                    .map(|ap| ap.trim() == code_copy.trim())
            })
            .unwrap_or(false);
    let primary = cx.theme().primary;

    div()
        .flex()
        .items_center()
        .gap_1()
        .when(is_active_prompt, |el| {
            el.child(
                div()
                    .text_base()
                    .font_semibold()
                    .text_color(primary)
                    .px_1()
                    .child("● Active"),
            )
        })
        .when_some(
            lang.filter(|l| !l.trim().is_empty() && !is_prompt_card),
            |el, l| {
                el.child(div().text_base().text_color(muted_fg).px_1().child(l))
            },
        )
        .when(is_prompt_card, |el| {
            el.child(
                Button::new(render_btn_id)
                    .ghost()
                    .large().h(px(28.)).px_2()
                    .icon(Icon::new(IconName::Paintbrush))
                    .label("Render")
                    .tooltip("Render this prompt in ComfyUI")
                    .on_click(move |_, _, cx| {
                        if let Some(app) = weak_for_render.upgrade() {
                            app.update(cx, |this, cx| {
                                let cards = extract_structured_prompt_cards(
                                    &format!("```prompt\n{code_render}\n```"),
                                    &this.comfy.workflows,
                                );
                                if !cards.is_empty() {
                                    this.render_prompt_cards_in_comfy(
                                        cards,
                                        RenderOverrides::default(),
                                        None,
                                        cx,
                                    );
                                } else {
                                    this.render_in_comfy(
                                        code_render.clone(),
                                        RenderOverrides::default(),
                                        None,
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
                .large().h(px(28.)).px_2()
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


pub(crate) fn resolve_markdown_image_source(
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

/// Returns true if a markdown assistant message contains a ComfyUI prompt card fence
/// (` ```prompt `, ` ```image `, ` ```comfy `, or ` ```comfyui `).
pub(crate) fn has_prompt_card_fence(content: &str) -> bool {
    let mut in_fence = false;
    for line in content.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if !in_fence {
                let lang = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(|c: char| !c.is_ascii_alphanumeric())
                    .to_ascii_lowercase();
                if matches!(lang.as_str(), "prompt" | "image" | "comfy" | "comfyui") {
                    return true;
                }
                in_fence = true;
            } else {
                in_fence = false;
            }
        }
    }
    false
}

/// Folds ` ```prompt ` / ` ```image ` / ` ```comfy ` / ` ```comfyui ` fenced code blocks in an
/// older assistant turn into a compact 1-line stub while preserving surrounding prose.
pub(crate) fn fold_prompt_card_fences(content: &str, draft_num: usize) -> String {
    let mut out = String::with_capacity(content.len().min(256));
    let mut in_fence = false;
    let mut folding_prompt_fence = false;
    let mut first_line = true;
    for line in content.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if !in_fence {
                in_fence = true;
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
                    out.push_str(&format!(
                        "[prompt draft #{draft_num} superseded — see Current Active Image Prompt]"
                    ));
                    continue;
                }
            } else {
                in_fence = false;
                if folding_prompt_fence {
                    folding_prompt_fence = false;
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
        "\nWhen the user asks to refine, tweak, or iterate on the image prompt, start from the Current Active Image Prompt above and preserve any manual edits unless the user explicitly asks to change or replace them. When returning an updated image prompt, wrap it in a ```prompt code block so Jinrai can track and render it automatically.",
    );
    ChatMessage {
        role: "system".to_string(),
        content: body,
    }
}

/// Builds the LLM chat message history from persisted turns while strictly excluding:
/// - `role == "error"` failure notes and the failed `user` prompt right before them
/// - `TurnKind::ComfyRender` image turns (and direct `/comfy` prompts whose only reply is a
///   ComfyUI render) so rendered images stay in session history & Deck without polluting LLM context.
/// Also automatically folds older superseded ` ```prompt ` fenced blocks beyond the last
/// [`LLM_CONTEXT_KEEP_RECENT_PROMPT_CARDS`] (3) prompt-card assistant turns into a 1-line stub.
/// Guarantees excluded items consume zero LLM context tokens.
pub(crate) fn build_llm_context_messages(
    turns: &[TurnRecord],
    stop_at_user_turn_id: Option<&str>,
) -> Vec<ChatMessage> {
    let mut out: Vec<(bool, ChatMessage)> = Vec::with_capacity(turns.len());
    for (idx, t) in turns.iter().enumerate() {
        let is_target_retry = stop_at_user_turn_id == Some(t.id.as_str());
        let is_comfy = t.kind == TurnKind::ComfyRender || t.model.starts_with("ComfyUI");
        if t.role == "error" || is_comfy {
            continue;
        }
        if t.role == "user"
            && !is_target_retry
            && turns.get(idx + 1).is_some_and(|next| {
                next.role == "error"
                    || next.kind == TurnKind::ComfyRender
                    || next.model.starts_with("ComfyUI")
            })
        {
            continue;
        }
        let is_prompt_turn = t.role == "assistant"
            && (t.kind == TurnKind::DrawPrompt || has_prompt_card_fence(&t.content))
            && has_prompt_card_fence(&t.content);
        out.push((
            is_prompt_turn,
            ChatMessage {
                role: t.role.clone(),
                content: t.content.clone(),
            },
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
    out.into_iter().map(|(_, m)| m).collect()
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


/// Lightweight, allocation-minimal single-line syntax highlighter for JSON, YAML, TOML, and XML.
pub(crate) fn render_structured_code_line(
    line: &str,
    format: StructuredFormat,
    fg: Hsla,
    primary: Hsla,
    muted_fg: Hsla,
    warning: Hsla,
) -> gpui_kit::gpui::AnyElement {
    let trimmed = line.trim_start();
    if trimmed.is_empty() {
        return div().child(" ").into_any_element();
    }
    let indent_len = line.len() - trimmed.len();
    let indent = &line[..indent_len];

    match format {
        StructuredFormat::Json => {
            if let Some(rest) = trimmed.strip_prefix('"')
                && let Some(end_q) = rest.find('"')
            {
                let after_q = &rest[end_q + 1..];
                if let Some(colon_pos) = after_q.find(':')
                    && after_q[..colon_pos].trim().is_empty()
                {
                    let key_part = format!("{indent}\"{}\"", &rest[..end_q]);
                    let val_part = after_q[colon_pos..].to_string();
                    let val_trimmed = after_q[colon_pos + 1..].trim();
                    let val_color = if val_trimmed.starts_with('"') {
                        fg
                    } else if val_trimmed.starts_with("true")
                        || val_trimmed.starts_with("false")
                        || val_trimmed.starts_with("null")
                        || val_trimmed
                            .chars()
                            .next()
                            .is_some_and(|c| c == '-' || c.is_ascii_digit())
                    {
                        warning
                    } else {
                        muted_fg
                    };
                    return div()
                        .flex()
                        .flex_row()
                        .whitespace_nowrap()
                        .child(div().text_color(primary).child(key_part))
                        .child(div().text_color(val_color).child(val_part))
                        .into_any_element();
                }
            }
            let color = if matches!(trimmed, "{" | "}" | "}," | "[" | "]" | "],") {
                muted_fg
            } else if trimmed.starts_with('"') {
                fg
            } else {
                warning
            };
            div()
                .whitespace_nowrap()
                .text_color(color)
                .child(line.to_string())
                .into_any_element()
        }
        StructuredFormat::Yaml => {
            if trimmed.starts_with('#') {
                return div()
                    .whitespace_nowrap()
                    .text_color(muted_fg)
                    .child(line.to_string())
                    .into_any_element();
            }
            let (prefix, body) = if let Some(b) = trimmed.strip_prefix("- ") {
                (format!("{indent}- "), b)
            } else {
                (indent.to_string(), trimmed)
            };
            if let Some(colon) = body.find(':') {
                let key = &body[..colon];
                let after = &body[colon..];
                if !key.is_empty() && !key.contains('"') && (after == ":" || after.starts_with(": "))
                {
                    return div()
                        .flex()
                        .flex_row()
                        .whitespace_nowrap()
                        .child(div().text_color(muted_fg).child(prefix))
                        .child(div().text_color(primary).child(key.to_string()))
                        .child(div().text_color(fg).child(after.to_string()))
                        .into_any_element();
                }
            }
            div()
                .whitespace_nowrap()
                .text_color(fg)
                .child(line.to_string())
                .into_any_element()
        }
        StructuredFormat::Toml => {
            if trimmed.starts_with('#') {
                return div()
                    .whitespace_nowrap()
                    .text_color(muted_fg)
                    .child(line.to_string())
                    .into_any_element();
            }
            if trimmed.starts_with('[') && trimmed.contains(']') {
                return div()
                    .whitespace_nowrap()
                    .font_semibold()
                    .text_color(warning)
                    .child(line.to_string())
                    .into_any_element();
            }
            if let Some(eq) = trimmed.find('=') {
                let key = format!("{indent}{}", &trimmed[..eq]);
                let val = trimmed[eq..].to_string();
                return div()
                    .flex()
                    .flex_row()
                    .whitespace_nowrap()
                    .child(div().text_color(primary).child(key))
                    .child(div().text_color(fg).child(val))
                    .into_any_element();
            }
            div()
                .whitespace_nowrap()
                .text_color(fg)
                .child(line.to_string())
                .into_any_element()
        }
        StructuredFormat::Xml => {
            if trimmed.starts_with("<!--") {
                return div()
                    .whitespace_nowrap()
                    .text_color(muted_fg)
                    .child(line.to_string())
                    .into_any_element();
            }
            if trimmed.starts_with('<')
                && let Some(gt) = trimmed.find('>')
            {
                let open_tag = format!("{indent}{}", &trimmed[..=gt]);
                let rest = &trimmed[gt + 1..];
                if rest.is_empty() {
                    return div()
                        .whitespace_nowrap()
                        .text_color(primary)
                        .child(open_tag)
                        .into_any_element();
                }
                if let Some(close_lt) = rest.rfind("</") {
                    let inner = rest[..close_lt].to_string();
                    let close_tag = rest[close_lt..].to_string();
                    return div()
                        .flex()
                        .flex_row()
                        .whitespace_nowrap()
                        .child(div().text_color(primary).child(open_tag))
                        .child(div().text_color(fg).child(inner))
                        .child(div().text_color(primary).child(close_tag))
                        .into_any_element();
                }
                return div()
                    .flex()
                    .flex_row()
                    .whitespace_nowrap()
                    .child(div().text_color(primary).child(open_tag))
                    .child(div().text_color(fg).child(rest.to_string()))
                    .into_any_element();
            }
            div()
                .whitespace_nowrap()
                .text_color(fg)
                .child(line.to_string())
                .into_any_element()
        }
    }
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

