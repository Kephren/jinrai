use regex::RegexBuilder;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VimMode {
    Normal,
    Insert,
    Visual,
    VisualLine,
    Command,
}

impl VimMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Insert => "INSERT",
            Self::Visual => "VISUAL",
            Self::VisualLine => "V-LINE",
            Self::Command => "CMD",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VimEffect {
    None,
    /// Replace prompt buffer and place cursor at byte offset.
    UpdateBuffer {
        text: String,
        cursor: usize,
    },
    /// Move cursor only (byte offset).
    MoveCursor(usize),
    /// Select byte range (for Visual / VisualLine).
    SelectRange {
        anchor: usize,
        head: usize,
    },
    /// Sync yank text to system clipboard.
    Yank(String),
    /// Trigger Undo / Redo on the editor.
    Undo,
    Redo,
    /// Open Prompt Vim Reference (`?` or `:help`).
    ShowHelp,
    /// Open offline Dictionary & Thesaurus popover (`K`) for word under cursor.
    LookupLexicon,
    /// Jump to next spelling/grammar writing issue (`]s`).
    NextWritingIssue,
    /// Jump to previous spelling/grammar writing issue (`[s`).
    PrevWritingIssue,
    /// Open spelling/grammar quick-fix completions (`z=`).
    QuickFixSpelling,
    /// Add word under cursor to personal dictionary (`zg`).
    LearnWordAtCursor,
    /// Execute Ex command delegated to the app (`:w`, `:wq`, `:x`, `:q`, `:q!`, `:set`, or `:slash`).
    ExAction(VimExAction),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VimExAction {
    SendOrSave { close_after: bool },
    ClearOrQuit { force: bool },
    SetSpell(bool),
    SetGrammar(bool),
    DisableVim,
    DelegateSlash(String, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingOp {
    Delete,
    Change,
    Yank,
    Indent,
    Dedent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FindKind {
    Forward,
    TillForward,
    Backward,
    TillBackward,
}

#[derive(Debug, Clone)]
pub struct VimEngine {
    pub mode: VimMode,
    pub cmdline: String,
    pub status_msg: String,
    pub yank_register: String,
    pub yank_linewise: bool,
    pub visual_anchor: usize,
    count_buf: String,
    pending_op: Option<PendingOp>,
    pending_g: bool,
    pending_z: bool,
    pending_bracket: Option<char>,
    pending_replace: bool,
    pending_find: Option<FindKind>,
    pending_text_obj: Option<bool>, // Some(true) = inner ('i'), Some(false) = around ('a')
    last_find: Option<(FindKind, char)>,
}

impl Default for VimEngine {
    fn default() -> Self {
        Self {
            mode: VimMode::Normal,
            cmdline: String::new(),
            status_msg: String::new(),
            yank_register: String::new(),
            yank_linewise: false,
            visual_anchor: 0,
            count_buf: String::new(),
            pending_op: None,
            pending_g: false,
            pending_z: false,
            pending_bracket: None,
            pending_replace: false,
            pending_find: None,
            pending_text_obj: None,
            last_find: None,
        }
    }
}

pub const VIM_HELP_MARKDOWN: &str = r#"# Prompt Vim Reference

> Toggle Vim mode via the **Prompt Rail** (`>_`) or `/vim` • Open anytime with **`?`** in Normal mode or **`:help`**.

## Modes & Entry
| Key | Action |
| --- | --- |
| `Esc` | Return to Normal mode (or cancel pending count/operator) |
| `Ctrl+[` | Alias for `Esc` (return to Normal mode) |
| `Ctrl+W` | Delete previous word (Insert mode) |
| `Ctrl+U` | Delete to start of line (Insert mode) |
| `i` | Insert before cursor |
| `a` | Append after cursor |
| `I` | Insert at first non-blank of line |
| `A` | Append at end of line |
| `o` | Open new line below and enter Insert |
| `O` | Open new line above and enter Insert |
| `s` | Substitute character(s) and enter Insert |
| `S` | Change whole line(s) and enter Insert |
| `v` | Character-wise Visual selection |
| `V` | Line-wise Visual selection |
| `:` | Open Vim Ex command bar inside Prompt |
| `K` | Open offline Dictionary & Thesaurus for word under cursor |
| `?` | Open this Prompt Vim Reference |

## Motions & Jumping *(all support `[N]` count)*
| Key | Action |
| --- | --- |
| `h` | Move left |
| `j` | Move down |
| `k` | Move up |
| `l` | Move right |
| `w` | Next word start |
| `b` | Previous word start |
| `e` | End of word |
| `W` | Next WORD (whitespace-delimited) |
| `B` | Previous WORD |
| `E` | End of WORD |
| `0` | Start of line |
| `^` | First non-blank of line |
| `$` | End of line |
| `gg` | Top of prompt (`5gg` → jump to line 5) |
| `G` | Bottom of prompt (`5G` → jump to line 5) |
| `{` | Previous paragraph |
| `}` | Next paragraph |
| `%` | Jump to matching bracket `( ) [ ] { }` |
| `f{c}` | Find char forward on line |
| `t{c}` | Till char forward on line |
| `F{c}` | Find char backward on line |
| `T{c}` | Till char backward on line |
| `;` | Repeat last `f`/`t`/`F`/`T` forward |
| `,` | Repeat last `f`/`t`/`F`/`T` in reverse |

## Operators, Text Objects & Edits *(clipboard-synced)*
| Key | Action |
| --- | --- |
| `dd` | Delete line (`2dd` = 2 lines) |
| `yy` | Yank line (`3yy` = 3 lines) |
| `cc` | Change line & enter Insert |
| `D` | Delete to end of line |
| `C` | Change to end of line |
| `Y` | Yank full line(s) |
| `d{motion}` | Delete over motion (`dw`, `dW`, `dG`, `d}`) |
| `c{motion}` | Change over motion (`cw`, `cW`) |
| `y{motion}` | Yank over motion (`yw`, `y$`) |
| `iw` | Inner word text object (`ciw`) |
| `aw` | Around word text object (`daw`) |
| `iW` | Inner WORD text object (`diW`) |
| `aW` | Around WORD text object |
| `i"` | Inner double quotes (`ci"`) |
| `a"` | Around double quotes (`da"`) |
| `i'` | Inner single quotes |
| `i(` | Inner parentheses (`da(` for around) |
| `i[` | Inner square brackets |
| `i{` | Inner curly braces |
| `x` | Delete character under cursor |
| `X` | Delete character before cursor |
| `r{c}` | Replace single character |
| `~` | Toggle case of character |
| `>>` | Indent line(s) by 2 spaces |
| `<<` | Dedent line(s) by 2 spaces |
| `J` | Join current line with next line |
| `p` | Paste register/clipboard after cursor |
| `P` | Paste register/clipboard before cursor |
| `u` | Undo |
| `Ctrl+R` | Redo in Normal mode (Reverse History in Insert mode) |
| `U` | Redo (alternative) |

## Ex Commands (`:`)
| Command | Action |
| --- | --- |
| `:w` | Save Workspace file without exiting |
| `:wq` | Send prompt (or Commit Workspace file & return to chat) |
| `:x` | Send prompt (or Commit Workspace file & return to chat) |
| `:send` | Send prompt |
| `:q` | Clear prompt (or exit file editor) |
| `:q!` | Clear prompt (or discard unsaved doc edits) |
| `:clear` | Clear prompt |
| `:s/a/b/g` | Regex substitute on current line |
| `:%s/a/b/g` | Regex substitute on entire prompt |
| `:<N>` | Jump to line `N` |
| `:set spell` | Enable live Hunspell spellcheck |
| `:set nospell` | Disable live Hunspell spellcheck |
| `:set grammar` | Enable quiet live Grammar check |
| `:set nogrammar` | Disable live Grammar check |
| `:set novim` | Disable Prompt Vim mode |
| `:help` | Open this Prompt Vim Reference |
| `:<cmd>` | Prime or run any slash command (e.g. `:edit-image`, `:create-image`, `:pose-image`, `:write-file`, `:export`, `:compact`, `:copy`) |
| `Tab` / `Shift+Tab` (in `:`) | Autocomplete & cycle Vim Ex + slash commands (e.g. `:edit-i` + `Tab` → `:edit-image`) |
"#;

/// Built-in Vim Ex commands included in `:` Tab completion alongside all Jinr.ai slash commands.
pub const VIM_EX_BUILTINS: &[&str] = &[
    "help",
    "noh",
    "q",
    "q!",
    "set grammar",
    "set nogrammar",
    "set nospell",
    "set novim",
    "set spell",
    "w",
    "wq",
    "x",
];

/// Returns sorted Vim `:` command completions combining built-in Ex commands (`w`, `wq`, `set ...`)
/// and all canonical Jinr.ai slash commands (without leading `/`, e.g. `edit-file`, `edit-image`,
/// `create-image`, `pose-image`).
///
/// Ranking matches the unified `/` + `Ctrl+K` popover: exact (0) → prefix (1) → substring (2),
/// strictly flat alphabetical A → Z within every tier.
pub fn complete_vim_ex_commands(query: &str) -> Vec<String> {
    let q_raw = query.trim_start().trim_start_matches(':');
    let q = q_raw.to_ascii_lowercase();
    let q_trim = q.trim_end();
    let q_hyphen = q_trim.replace(' ', "-");

    let mut seen = std::collections::HashSet::<String>::new();
    let mut all: Vec<String> = Vec::with_capacity(
        VIM_EX_BUILTINS.len() + crate::prompt_engine::SLASH_COMMANDS.len(),
    );
    for &b in VIM_EX_BUILTINS {
        if seen.insert(b.to_string()) {
            all.push(b.to_string());
        }
    }
    for spec in crate::prompt_engine::SLASH_COMMANDS {
        let bare = spec.cmd.trim_start_matches('/').to_string();
        if !bare.is_empty() && seen.insert(bare.clone()) {
            all.push(bare);
        }
    }

    if q_trim.is_empty() {
        all.sort();
        return all;
    }

    let mut scored: Vec<(u8, String)> = all
        .into_iter()
        .filter_map(|cand| {
            let rank = if cand == q_trim || cand == q_hyphen {
                0
            } else if cand.starts_with(&q)
                || cand.starts_with(q_trim)
                || (!q.ends_with(' ') && cand.starts_with(&q_hyphen))
            {
                1
            } else if cand.contains(q_trim) || cand.contains(&q_hyphen) {
                2
            } else {
                return None;
            };
            Some((rank, cand))
        })
        .collect();
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, c)| c).collect()
}

impl VimEngine {
    pub fn pending_display(&self) -> String {
        let mut s = self.count_buf.clone();
        if let Some(op) = self.pending_op {
            s.push(match op {
                PendingOp::Delete => 'd',
                PendingOp::Change => 'c',
                PendingOp::Yank => 'y',
                PendingOp::Indent => '>',
                PendingOp::Dedent => '<',
            });
        }
        if self.pending_g {
            s.push('g');
        }
        if self.pending_z {
            s.push('z');
        }
        if let Some(br) = self.pending_bracket {
            s.push(br);
        }
        if self.pending_replace {
            s.push('r');
        }
        if let Some(fk) = self.pending_find {
            s.push(match fk {
                FindKind::Forward => 'f',
                FindKind::TillForward => 't',
                FindKind::Backward => 'F',
                FindKind::TillBackward => 'T',
            });
        }
        if let Some(inner) = self.pending_text_obj {
            s.push(if inner { 'i' } else { 'a' });
        }
        s
    }

    /// True when the engine is mid-sequence waiting for a literal target character (e.g. `f{c}`,
    /// `t{c}`, `r{c}`, text object `iw`/`i"`, or second char of `gg`/`z=`/`zg`/`]s`/`[s`) so custom
    /// Normal-mode single-key remaps never alter literal target characters.
    pub fn is_awaiting_literal_char(&self) -> bool {
        self.pending_replace
            || self.pending_find.is_some()
            || self.pending_text_obj.is_some()
            || self.pending_g
            || self.pending_z
            || self.pending_bracket.is_some()
    }

    pub fn reset_pending(&mut self) {
        self.count_buf.clear();
        self.pending_op = None;
        self.pending_g = false;
        self.pending_z = false;
        self.pending_bracket = None;
        self.pending_replace = false;
        self.pending_find = None;
        self.pending_text_obj = None;
    }

    fn take_count(&mut self) -> (usize, bool) {
        if self.count_buf.is_empty() {
            (1, false)
        } else {
            let n = self.count_buf.parse::<usize>().unwrap_or(1).clamp(1, 500);
            self.count_buf.clear();
            (n, true)
        }
    }

    /// Processes a single key event (e.g. key `"d"`, `"G"`, `"escape"`, `"enter"`, `"backspace"`).
    /// Returns `(consumed, Vec<VimEffect>)`.
    pub fn handle_key(
        &mut self,
        key: &str,
        key_char: Option<&str>,
        text: &str,
        cursor: usize,
        system_clipboard: Option<&str>,
    ) -> (bool, Vec<VimEffect>) {
        let cursor = clamp_char_boundary(text, cursor);
        self.status_msg.clear();

        if key == "escape" {
            self.reset_pending();
            self.cmdline.clear();
            let was_non_normal = self.mode != VimMode::Normal;
            self.mode = VimMode::Normal;
            if was_non_normal {
                let adj = clamp_normal_cursor(text, cursor);
                return (true, vec![VimEffect::MoveCursor(adj)]);
            }
            return (true, Vec::new());
        }

        match self.mode {
            VimMode::Insert => (false, Vec::new()),
            VimMode::Command => self.handle_command_key(key, key_char, text, cursor),
            VimMode::Visual | VimMode::VisualLine => {
                self.handle_visual_key(key, key_char, text, cursor, system_clipboard)
            }
            VimMode::Normal => {
                self.handle_normal_key(key, key_char, text, cursor, system_clipboard)
            }
        }
    }

    fn handle_command_key(
        &mut self,
        key: &str,
        key_char: Option<&str>,
        text: &str,
        cursor: usize,
    ) -> (bool, Vec<VimEffect>) {
        if key == "backspace" {
            if self.cmdline.pop().is_none() {
                self.mode = VimMode::Normal;
            }
            return (true, Vec::new());
        }
        if key == "enter" {
            let cmd = std::mem::take(&mut self.cmdline);
            self.mode = VimMode::Normal;
            return (true, self.execute_ex_command(&cmd, text, cursor));
        }
        if let Some(ch) = key_char
            && !ch.chars().any(char::is_control)
        {
            self.cmdline.push_str(ch);
            return (true, Vec::new());
        }
        (true, Vec::new())
    }

    pub fn execute_ex_command(&mut self, raw: &str, text: &str, cursor: usize) -> Vec<VimEffect> {
        let s = raw.trim();
        if s.is_empty() {
            return Vec::new();
        }
        if s == "h" || s == "help" {
            return vec![VimEffect::ShowHelp];
        }
        if s == "w" {
            return vec![VimEffect::ExAction(VimExAction::SendOrSave {
                close_after: false,
            })];
        }
        if s == "wq" || s == "x" || s == "send" {
            return vec![VimEffect::ExAction(VimExAction::SendOrSave {
                close_after: true,
            })];
        }
        if s == "q" || s == "clear" {
            return vec![VimEffect::ExAction(VimExAction::ClearOrQuit {
                force: false,
            })];
        }
        if s == "q!" {
            return vec![VimEffect::ExAction(VimExAction::ClearOrQuit {
                force: true,
            })];
        }
        if s == "noh" || s == "nohlsearch" {
            return vec![VimEffect::MoveCursor(cursor)];
        }
        if let Some(rest) = s.strip_prefix("set ") {
            match rest.trim() {
                "spell" => return vec![VimEffect::ExAction(VimExAction::SetSpell(true))],
                "nospell" => return vec![VimEffect::ExAction(VimExAction::SetSpell(false))],
                "grammar" => return vec![VimEffect::ExAction(VimExAction::SetGrammar(true))],
                "nogrammar" => return vec![VimEffect::ExAction(VimExAction::SetGrammar(false))],
                "novim" => return vec![VimEffect::ExAction(VimExAction::DisableVim)],
                other => {
                    self.status_msg = format!("Unknown option: :set {other}");
                    return Vec::new();
                }
            }
        }
        // Jump to line N (e.g. `:5`)
        if let Ok(line_no) = s.parse::<usize>() {
            let target = line_start_offset(text, line_no.saturating_sub(1));
            return vec![VimEffect::MoveCursor(target)];
        }
        // Regex substitution `:s/pat/rep/[gi]` or `:%s/pat/rep/[gi]`
        if let Some(eff) = self.try_substitute(s, text, cursor) {
            return eff;
        }
        // Delegate known slash commands seamlessly (e.g., `:compact`, `:copy`, `:ws`)
        let mut parts = s.splitn(2, char::is_whitespace);
        let head = format!("/{}", parts.next().unwrap_or("").to_lowercase());
        let arg = parts.next().unwrap_or("").trim().to_string();
        if crate::prompt_engine::is_known_slash_command(&head) {
            return vec![VimEffect::ExAction(VimExAction::DelegateSlash(head, arg))];
        }
        self.status_msg = format!("Unknown Ex command: :{s}");
        Vec::new()
    }

    fn try_substitute(&mut self, s: &str, text: &str, cursor: usize) -> Option<Vec<VimEffect>> {
        let (whole_buf, rest) = if let Some(r) = s.strip_prefix("%s") {
            (true, r)
        } else if let Some(r) = s.strip_prefix('s') {
            (false, r)
        } else {
            return None;
        };
        let delim = rest.chars().next()?;
        if delim.is_alphanumeric() || delim.is_whitespace() {
            return None;
        }
        let body = &rest[delim.len_utf8()..];
        let mut parts = body.split(delim);
        let pat = parts.next()?;
        let rep = parts.next().unwrap_or("");
        let flags = parts.next().unwrap_or("");
        let global = flags.contains('g');
        let ci = flags.contains('i');

        let re = match RegexBuilder::new(pat).case_insensitive(ci).build() {
            Ok(r) => r,
            Err(err) => {
                self.status_msg = format!("Regex error: {err}");
                return Some(Vec::new());
            }
        };

        if whole_buf {
            let new_text = if global {
                re.replace_all(text, rep).into_owned()
            } else {
                text.lines()
                    .map(|ln| re.replace(ln, rep).into_owned())
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            let new_cur = clamp_normal_cursor(&new_text, cursor);
            self.status_msg = "Substituted across prompt".to_string();
            Some(vec![VimEffect::UpdateBuffer {
                text: new_text,
                cursor: new_cur,
            }])
        } else {
            let (ls, le) = current_line_bounds(text, cursor);
            let line = &text[ls..le];
            let replaced = if global {
                re.replace_all(line, rep).into_owned()
            } else {
                re.replace(line, rep).into_owned()
            };
            let mut new_text = String::with_capacity(text.len());
            new_text.push_str(&text[..ls]);
            new_text.push_str(&replaced);
            new_text.push_str(&text[le..]);
            let new_cur = clamp_normal_cursor(&new_text, ls);
            self.status_msg = "Substituted on current line".to_string();
            Some(vec![VimEffect::UpdateBuffer {
                text: new_text,
                cursor: new_cur,
            }])
        }
    }

    fn handle_visual_key(
        &mut self,
        key: &str,
        key_char: Option<&str>,
        text: &str,
        cursor: usize,
        system_clipboard: Option<&str>,
    ) -> (bool, Vec<VimEffect>) {
        let ch = key_char.and_then(|s| s.chars().next());
        let is_line = self.mode == VimMode::VisualLine;
        let (sel_start, sel_end) = visual_byte_range(text, self.visual_anchor, cursor, is_line);

        match ch {
            Some('v') if !is_line => {
                self.mode = VimMode::Normal;
                return (true, vec![VimEffect::MoveCursor(cursor)]);
            }
            Some('V') if is_line => {
                self.mode = VimMode::Normal;
                return (true, vec![VimEffect::MoveCursor(cursor)]);
            }
            Some('o') => {
                let old_anchor = self.visual_anchor;
                self.visual_anchor = cursor;
                return (
                    true,
                    vec![VimEffect::SelectRange {
                        anchor: self.visual_anchor,
                        head: old_anchor,
                    }],
                );
            }
            Some('y') => {
                let yanked = text[sel_start..sel_end].to_string();
                self.yank_register = yanked.clone();
                self.yank_linewise = is_line;
                self.mode = VimMode::Normal;
                self.status_msg = "Yanked selection".to_string();
                return (
                    true,
                    vec![VimEffect::Yank(yanked), VimEffect::MoveCursor(sel_start)],
                );
            }
            Some('d') | Some('x') => {
                let yanked = text[sel_start..sel_end].to_string();
                self.yank_register = yanked.clone();
                self.yank_linewise = is_line;
                let mut out = String::with_capacity(text.len());
                out.push_str(&text[..sel_start]);
                out.push_str(&text[sel_end..]);
                self.mode = VimMode::Normal;
                let nc = clamp_normal_cursor(&out, sel_start);
                return (
                    true,
                    vec![
                        VimEffect::Yank(yanked),
                        VimEffect::UpdateBuffer {
                            text: out,
                            cursor: nc,
                        },
                    ],
                );
            }
            Some('c') | Some('s') => {
                let yanked = text[sel_start..sel_end].to_string();
                self.yank_register = yanked.clone();
                self.yank_linewise = false;
                let mut out = String::with_capacity(text.len());
                out.push_str(&text[..sel_start]);
                out.push_str(&text[sel_end..]);
                self.mode = VimMode::Insert;
                return (
                    true,
                    vec![
                        VimEffect::Yank(yanked),
                        VimEffect::UpdateBuffer {
                            text: out,
                            cursor: sel_start,
                        },
                    ],
                );
            }
            Some('~') | Some('u') | Some('U') => {
                let transformed = match ch {
                    Some('u') => text[sel_start..sel_end].to_lowercase(),
                    Some('U') => text[sel_start..sel_end].to_uppercase(),
                    _ => swap_case(&text[sel_start..sel_end]),
                };
                let mut out = String::with_capacity(text.len());
                out.push_str(&text[..sel_start]);
                out.push_str(&transformed);
                out.push_str(&text[sel_end..]);
                self.mode = VimMode::Normal;
                return (
                    true,
                    vec![VimEffect::UpdateBuffer {
                        text: out,
                        cursor: sel_start,
                    }],
                );
            }
            Some('p') => {
                let clip = system_clipboard
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&self.yank_register);
                let mut out = String::with_capacity(text.len() + clip.len());
                out.push_str(&text[..sel_start]);
                out.push_str(clip);
                out.push_str(&text[sel_end..]);
                self.mode = VimMode::Normal;
                let nc = clamp_normal_cursor(&out, sel_start + clip.len());
                return (
                    true,
                    vec![VimEffect::UpdateBuffer {
                        text: out,
                        cursor: nc,
                    }],
                );
            }
            _ => {}
        }

        // Motion in Visual mode extends selection
        let (count, has_count) = self.take_count();
        if let Some(target) = self.resolve_motion(key, ch, text, cursor, count, has_count) {
            return (
                true,
                vec![VimEffect::SelectRange {
                    anchor: self.visual_anchor,
                    head: target,
                }],
            );
        }
        (true, Vec::new())
    }

    fn handle_normal_key(
        &mut self,
        key: &str,
        key_char: Option<&str>,
        text: &str,
        cursor: usize,
        system_clipboard: Option<&str>,
    ) -> (bool, Vec<VimEffect>) {
        let ch = key_char.and_then(|s| s.chars().next());

        // Pending single-char replace (`r<ch>`)
        if self.pending_replace {
            self.pending_replace = false;
            if let Some(rep_ch) = ch {
                let (count, _) = self.take_count();
                let mut out = text.to_string();
                let mut end = cursor;
                let mut replaced = 0;
                for c in text[cursor..].chars() {
                    if c == '\n' || replaced >= count {
                        break;
                    }
                    end += c.len_utf8();
                    replaced += 1;
                }
                if replaced > 0 {
                    let rep_str: String = std::iter::repeat_n(rep_ch, replaced).collect();
                    out.replace_range(cursor..end, &rep_str);
                    let nc = clamp_normal_cursor(&out, cursor + rep_str.len().saturating_sub(1));
                    return (
                        true,
                        vec![VimEffect::UpdateBuffer {
                            text: out,
                            cursor: nc,
                        }],
                    );
                }
            }
            return (true, Vec::new());
        }

        // Pending find (`f`/`t`/`F`/`T` + char)
        if let Some(fk) = self.pending_find.take() {
            if let Some(target_ch) = ch {
                self.last_find = Some((fk, target_ch));
                let (count, _) = self.take_count();
                if let Some(pos) = find_char_on_line(text, cursor, fk, target_ch, count) {
                    return (true, self.apply_or_move(text, cursor, pos, true));
                }
            }
            self.reset_pending();
            return (true, Vec::new());
        }

        // Pending text object (`iw`/`aw`/`iW`/`aW`/`i"`/`a(`/etc.)
        if let Some(inner) = self.pending_text_obj.take() {
            if let (Some(op), Some(obj_ch)) = (self.pending_op.take(), ch) {
                self.count_buf.clear();
                if let Some((start, end)) = resolve_text_object(text, cursor, inner, obj_ch) {
                    return (true, self.apply_op_range(op, text, start, end, false));
                }
            }
            self.reset_pending();
            return (true, Vec::new());
        }

        // Pending `z` prefix (`z=` quick-fix spelling/grammar, `zg` learn word)
        if self.pending_z {
            self.pending_z = false;
            self.reset_pending();
            return match ch {
                Some('=') => (true, vec![VimEffect::QuickFixSpelling]),
                Some('g') => (true, vec![VimEffect::LearnWordAtCursor]),
                _ => (true, Vec::new()),
            };
        }

        // Pending `]` / `[` prefix (`]s` next spelling/grammar issue, `[s` prev issue)
        if let Some(br) = self.pending_bracket.take() {
            self.reset_pending();
            if ch == Some('s') {
                return if br == ']' {
                    (true, vec![VimEffect::NextWritingIssue])
                } else {
                    (true, vec![VimEffect::PrevWritingIssue])
                };
            }
            return (true, Vec::new());
        }

        // Pending `g` prefix (`gg`, `ge`, `gE`)
        if self.pending_g {
            self.pending_g = false;
            let (count, has_count) = self.take_count();
            if ch == Some('g') {
                let target = if has_count {
                    line_start_offset(text, count.saturating_sub(1))
                } else {
                    0
                };
                return (true, self.apply_or_move(text, cursor, target, false));
            }
            self.reset_pending();
            return (true, Vec::new());
        }

        // Count digits (`1`-`9`, or `0` when count already started)
        if let Some(c) = ch
            && ((c.is_ascii_digit() && c != '0') || (c == '0' && !self.count_buf.is_empty()))
        {
            self.count_buf.push(c);
            return (true, Vec::new());
        }

        // Operator-pending text object starter (`i` or `a` after `d`/`c`/`y`)
        if self.pending_op.is_some() && matches!(ch, Some('i') | Some('a')) {
            self.pending_text_obj = Some(ch == Some('i'));
            return (true, Vec::new());
        }

        // Doubled linewise operators (`dd`, `yy`, `cc`, `>>`, `<<`)
        if let Some(op) = self.pending_op {
            let doubled = matches!(
                (op, ch),
                (PendingOp::Delete, Some('d'))
                    | (PendingOp::Yank, Some('y'))
                    | (PendingOp::Change, Some('c'))
                    | (PendingOp::Indent, Some('>'))
                    | (PendingOp::Dedent, Some('<'))
            );
            if doubled {
                self.pending_op = None;
                let (count, _) = self.take_count();
                return (true, self.apply_linewise_op(op, text, cursor, count));
            }
        }

        // Start operator-pending mode
        if self.pending_op.is_none() {
            match ch {
                Some('d') => {
                    self.pending_op = Some(PendingOp::Delete);
                    return (true, Vec::new());
                }
                Some('c') => {
                    self.pending_op = Some(PendingOp::Change);
                    return (true, Vec::new());
                }
                Some('y') => {
                    self.pending_op = Some(PendingOp::Yank);
                    return (true, Vec::new());
                }
                Some('>') => {
                    self.pending_op = Some(PendingOp::Indent);
                    return (true, Vec::new());
                }
                Some('<') => {
                    self.pending_op = Some(PendingOp::Dedent);
                    return (true, Vec::new());
                }
                Some('g') => {
                    self.pending_g = true;
                    return (true, Vec::new());
                }
                Some('z') => {
                    self.pending_z = true;
                    return (true, Vec::new());
                }
                Some(']') => {
                    self.pending_bracket = Some(']');
                    return (true, Vec::new());
                }
                Some('[') => {
                    self.pending_bracket = Some('[');
                    return (true, Vec::new());
                }
                Some('r') => {
                    self.pending_replace = true;
                    return (true, Vec::new());
                }
                Some('f') => {
                    self.pending_find = Some(FindKind::Forward);
                    return (true, Vec::new());
                }
                Some('t') => {
                    self.pending_find = Some(FindKind::TillForward);
                    return (true, Vec::new());
                }
                Some('F') => {
                    self.pending_find = Some(FindKind::Backward);
                    return (true, Vec::new());
                }
                Some('T') => {
                    self.pending_find = Some(FindKind::TillBackward);
                    return (true, Vec::new());
                }
                _ => {}
            }
        } else if ch == Some('g') {
            self.pending_g = true;
            return (true, Vec::new());
        } else if let Some(fk) = match ch {
            Some('f') => Some(FindKind::Forward),
            Some('t') => Some(FindKind::TillForward),
            Some('F') => Some(FindKind::Backward),
            Some('T') => Some(FindKind::TillBackward),
            _ => None,
        } {
            self.pending_find = Some(fk);
            return (true, Vec::new());
        }

        // Repeat last find (`;` / `,`)
        if matches!(ch, Some(';') | Some(',')) {
            if let Some((fk, target_ch)) = self.last_find {
                let eff_fk = if ch == Some(',') {
                    match fk {
                        FindKind::Forward => FindKind::Backward,
                        FindKind::Backward => FindKind::Forward,
                        FindKind::TillForward => FindKind::TillBackward,
                        FindKind::TillBackward => FindKind::TillForward,
                    }
                } else {
                    fk
                };
                let (count, _) = self.take_count();
                if let Some(pos) = find_char_on_line(text, cursor, eff_fk, target_ch, count) {
                    return (true, self.apply_or_move(text, cursor, pos, true));
                }
            }
            self.reset_pending();
            return (true, Vec::new());
        }

        // Standalone Normal-mode commands (only when no operator pending)
        if self.pending_op.is_none() {
            match ch {
                Some('?') => {
                    self.reset_pending();
                    return (true, vec![VimEffect::ShowHelp]);
                }
                Some('K') => {
                    self.reset_pending();
                    return (true, vec![VimEffect::LookupLexicon]);
                }
                Some(':') => {
                    self.reset_pending();
                    self.cmdline.clear();
                    self.mode = VimMode::Command;
                    return (true, Vec::new());
                }
                Some('i') => {
                    self.reset_pending();
                    self.mode = VimMode::Insert;
                    return (true, Vec::new());
                }
                Some('a') => {
                    self.reset_pending();
                    self.mode = VimMode::Insert;
                    let next = next_char_on_line(text, cursor);
                    return (true, vec![VimEffect::MoveCursor(next)]);
                }
                Some('I') => {
                    self.reset_pending();
                    self.mode = VimMode::Insert;
                    let pos = first_non_blank_on_line(text, cursor);
                    return (true, vec![VimEffect::MoveCursor(pos)]);
                }
                Some('A') => {
                    self.reset_pending();
                    self.mode = VimMode::Insert;
                    let (_, le) = current_line_bounds(text, cursor);
                    return (true, vec![VimEffect::MoveCursor(le)]);
                }
                Some('o') => {
                    self.reset_pending();
                    self.mode = VimMode::Insert;
                    let (_, le) = current_line_bounds(text, cursor);
                    let mut out = text.to_string();
                    out.insert(le, '\n');
                    return (
                        true,
                        vec![VimEffect::UpdateBuffer {
                            text: out,
                            cursor: le + 1,
                        }],
                    );
                }
                Some('O') => {
                    self.reset_pending();
                    self.mode = VimMode::Insert;
                    let (ls, _) = current_line_bounds(text, cursor);
                    let mut out = text.to_string();
                    out.insert(ls, '\n');
                    return (
                        true,
                        vec![VimEffect::UpdateBuffer {
                            text: out,
                            cursor: ls,
                        }],
                    );
                }
                Some('v') => {
                    self.reset_pending();
                    self.mode = VimMode::Visual;
                    self.visual_anchor = cursor;
                    return (
                        true,
                        vec![VimEffect::SelectRange {
                            anchor: cursor,
                            head: next_char_on_line(text, cursor),
                        }],
                    );
                }
                Some('V') => {
                    self.reset_pending();
                    self.mode = VimMode::VisualLine;
                    self.visual_anchor = cursor;
                    let (s, e) = visual_byte_range(text, cursor, cursor, true);
                    return (true, vec![VimEffect::SelectRange { anchor: s, head: e }]);
                }
                Some('x') => {
                    let (count, _) = self.take_count();
                    let (_, le) = current_line_bounds(text, cursor);
                    let mut end = cursor;
                    for _ in 0..count {
                        if end >= le {
                            break;
                        }
                        if let Some(c) = text[end..le].chars().next() {
                            end += c.len_utf8();
                        }
                    }
                    if end > cursor {
                        return (
                            true,
                            self.apply_op_range(PendingOp::Delete, text, cursor, end, false),
                        );
                    }
                    return (true, Vec::new());
                }
                Some('X') => {
                    let (count, _) = self.take_count();
                    let (ls, _) = current_line_bounds(text, cursor);
                    let mut start = cursor;
                    for _ in 0..count {
                        if start <= ls {
                            break;
                        }
                        if let Some(c) = text[ls..start].chars().next_back() {
                            start -= c.len_utf8();
                        }
                    }
                    if start < cursor {
                        return (
                            true,
                            self.apply_op_range(PendingOp::Delete, text, start, cursor, false),
                        );
                    }
                    return (true, Vec::new());
                }
                Some('s') => {
                    let (count, _) = self.take_count();
                    let (_, le) = current_line_bounds(text, cursor);
                    let mut end = cursor;
                    for _ in 0..count {
                        if end >= le {
                            break;
                        }
                        if let Some(c) = text[end..le].chars().next() {
                            end += c.len_utf8();
                        }
                    }
                    return (
                        true,
                        self.apply_op_range(PendingOp::Change, text, cursor, end, false),
                    );
                }
                Some('S') => {
                    let (count, _) = self.take_count();
                    return (
                        true,
                        self.apply_linewise_op(PendingOp::Change, text, cursor, count),
                    );
                }
                Some('D') => {
                    let (_, le) = current_line_bounds(text, cursor);
                    self.reset_pending();
                    return (
                        true,
                        self.apply_op_range(PendingOp::Delete, text, cursor, le, false),
                    );
                }
                Some('C') => {
                    let (_, le) = current_line_bounds(text, cursor);
                    self.reset_pending();
                    return (
                        true,
                        self.apply_op_range(PendingOp::Change, text, cursor, le, false),
                    );
                }
                Some('Y') => {
                    let (count, _) = self.take_count();
                    return (
                        true,
                        self.apply_linewise_op(PendingOp::Yank, text, cursor, count),
                    );
                }
                Some('~') => {
                    let (count, _) = self.take_count();
                    let (_, le) = current_line_bounds(text, cursor);
                    let mut end = cursor;
                    for _ in 0..count {
                        if end >= le {
                            break;
                        }
                        if let Some(c) = text[end..le].chars().next() {
                            end += c.len_utf8();
                        }
                    }
                    if end > cursor {
                        let swapped = swap_case(&text[cursor..end]);
                        let mut out = text.to_string();
                        out.replace_range(cursor..end, &swapped);
                        let nc = clamp_normal_cursor(&out, end);
                        return (
                            true,
                            vec![VimEffect::UpdateBuffer {
                                text: out,
                                cursor: nc,
                            }],
                        );
                    }
                    return (true, Vec::new());
                }
                Some('J') => {
                    let (count, _) = self.take_count();
                    let joins = count.saturating_sub(1).max(1);
                    let mut out = text.to_string();
                    let mut cur = cursor;
                    for _ in 0..joins {
                        let (_, le) = current_line_bounds(&out, cur);
                        if le >= out.len() {
                            break;
                        }
                        let next_start = le + 1;
                        let trim_len = out[next_start..]
                            .chars()
                            .take_while(|c| *c == ' ' || *c == '\t')
                            .map(char::len_utf8)
                            .sum::<usize>();
                        out.replace_range(le..next_start + trim_len, " ");
                        cur = le;
                    }
                    return (
                        true,
                        vec![VimEffect::UpdateBuffer {
                            text: out,
                            cursor: cur,
                        }],
                    );
                }
                Some('p') | Some('P') => {
                    let after = ch == Some('p');
                    let (count, _) = self.take_count();
                    let clip = if !self.yank_register.is_empty() {
                        self.yank_register.as_str()
                    } else {
                        system_clipboard.unwrap_or("")
                    };
                    if clip.is_empty() {
                        return (true, Vec::new());
                    }
                    let repeated = clip.repeat(count);
                    let mut out = text.to_string();
                    let ins = if self.yank_linewise {
                        if after {
                            let (_, le) = current_line_bounds(text, cursor);
                            let block = format!("\n{}", repeated.trim_end_matches('\n'));
                            out.insert_str(le, &block);
                            le + 1
                        } else {
                            let (ls, _) = current_line_bounds(text, cursor);
                            let block = format!("{}\n", repeated.trim_end_matches('\n'));
                            out.insert_str(ls, &block);
                            ls
                        }
                    } else {
                        let at = if after {
                            next_char_on_line(text, cursor)
                        } else {
                            cursor
                        };
                        out.insert_str(at, &repeated);
                        clamp_normal_cursor(&out, at + repeated.len().saturating_sub(1))
                    };
                    return (
                        true,
                        vec![VimEffect::UpdateBuffer {
                            text: out,
                            cursor: ins,
                        }],
                    );
                }
                Some('u') => {
                    self.reset_pending();
                    return (true, vec![VimEffect::Undo]);
                }
                Some('U') => {
                    self.reset_pending();
                    return (true, vec![VimEffect::Redo]);
                }
                _ => {}
            }
        }

        // Motions (works standalone AND as target of pending d/c/y!)
        let (count, has_count) = self.take_count();
        if let Some(target) = self.resolve_motion(key, ch, text, cursor, count, has_count) {
            let inclusive = matches!(ch, Some('e') | Some('E') | Some('$') | Some('%'));
            return (true, self.apply_or_move(text, cursor, target, inclusive));
        }

        self.reset_pending();
        (true, Vec::new())
    }

    fn apply_or_move(
        &mut self,
        text: &str,
        cursor: usize,
        target: usize,
        inclusive: bool,
    ) -> Vec<VimEffect> {
        if let Some(op) = self.pending_op.take() {
            let (mut s, mut e) = if cursor <= target {
                (cursor, target)
            } else {
                (target, cursor)
            };
            if inclusive && e < text.len() && let Some(c) = text[e..].chars().next() && c != '\n' {
                e += c.len_utf8();
            }
            if s > e {
                std::mem::swap(&mut s, &mut e);
            }
            self.apply_op_range(op, text, s, e, false)
        } else {
            vec![VimEffect::MoveCursor(clamp_normal_cursor(text, target))]
        }
    }

    fn apply_op_range(
        &mut self,
        op: PendingOp,
        text: &str,
        start: usize,
        end: usize,
        linewise: bool,
    ) -> Vec<VimEffect> {
        let start = clamp_char_boundary(text, start);
        let end = clamp_char_boundary(text, end.max(start));
        let slice = text[start..end].to_string();
        match op {
            PendingOp::Yank => {
                self.yank_register = slice.clone();
                self.yank_linewise = linewise;
                self.status_msg = "Yanked".to_string();
                vec![VimEffect::Yank(slice)]
            }
            PendingOp::Delete => {
                self.yank_register = slice.clone();
                self.yank_linewise = linewise;
                let mut out = String::with_capacity(text.len());
                out.push_str(&text[..start]);
                out.push_str(&text[end..]);
                let nc = clamp_normal_cursor(&out, start);
                vec![
                    VimEffect::Yank(slice),
                    VimEffect::UpdateBuffer {
                        text: out,
                        cursor: nc,
                    },
                ]
            }
            PendingOp::Change => {
                self.yank_register = slice.clone();
                self.yank_linewise = false;
                let mut out = String::with_capacity(text.len());
                out.push_str(&text[..start]);
                out.push_str(&text[end..]);
                self.mode = VimMode::Insert;
                vec![
                    VimEffect::Yank(slice),
                    VimEffect::UpdateBuffer {
                        text: out,
                        cursor: start,
                    },
                ]
            }
            PendingOp::Indent | PendingOp::Dedent => Vec::new(),
        }
    }

    fn apply_linewise_op(
        &mut self,
        op: PendingOp,
        text: &str,
        cursor: usize,
        count: usize,
    ) -> Vec<VimEffect> {
        let (ls, mut le) = current_line_bounds(text, cursor);
        for _ in 1..count {
            if le >= text.len() {
                break;
            }
            let (_, next_end) = current_line_bounds(text, le + 1);
            le = next_end;
        }
        match op {
            PendingOp::Yank => {
                let yanked = text[ls..le].to_string();
                self.yank_register = yanked.clone();
                self.yank_linewise = true;
                self.status_msg = format!(
                    "Yanked {count} {}",
                    if count == 1 { "line" } else { "lines" }
                );
                vec![VimEffect::Yank(yanked)]
            }
            PendingOp::Delete => {
                let yanked = text[ls..le].to_string();
                self.yank_register = yanked.clone();
                self.yank_linewise = true;
                let (del_s, del_e) = if le < text.len() {
                    (ls, le + 1)
                } else if ls > 0 {
                    (ls - 1, le)
                } else {
                    (ls, le)
                };
                let mut out = String::with_capacity(text.len());
                out.push_str(&text[..del_s]);
                out.push_str(&text[del_e..]);
                let nc = clamp_normal_cursor(&out, ls.min(out.len()));
                vec![
                    VimEffect::Yank(yanked),
                    VimEffect::UpdateBuffer {
                        text: out,
                        cursor: nc,
                    },
                ]
            }
            PendingOp::Change => {
                let yanked = text[ls..le].to_string();
                self.yank_register = yanked.clone();
                self.yank_linewise = false;
                let mut out = String::with_capacity(text.len());
                out.push_str(&text[..ls]);
                out.push_str(&text[le..]);
                self.mode = VimMode::Insert;
                vec![
                    VimEffect::Yank(yanked),
                    VimEffect::UpdateBuffer {
                        text: out,
                        cursor: ls,
                    },
                ]
            }
            PendingOp::Indent | PendingOp::Dedent => {
                let block = &text[ls..le];
                let transformed = block
                    .split('\n')
                    .map(|ln| {
                        if op == PendingOp::Indent {
                            format!("  {ln}")
                        } else if let Some(rest) = ln.strip_prefix("  ") {
                            rest.to_string()
                        } else if let Some(rest) = ln.strip_prefix('\t') {
                            rest.to_string()
                        } else if let Some(rest) = ln.strip_prefix(' ') {
                            rest.to_string()
                        } else {
                            ln.to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let mut out = String::with_capacity(text.len() + 16);
                out.push_str(&text[..ls]);
                out.push_str(&transformed);
                out.push_str(&text[le..]);
                vec![VimEffect::UpdateBuffer {
                    text: out,
                    cursor: ls,
                }]
            }
        }
    }

    fn resolve_motion(
        &self,
        key: &str,
        ch: Option<char>,
        text: &str,
        cursor: usize,
        count: usize,
        has_count: bool,
    ) -> Option<usize> {
        match (key, ch) {
            ("left", _) | (_, Some('h')) => {
                let (ls, _) = current_line_bounds(text, cursor);
                let mut p = cursor;
                for _ in 0..count {
                    if p <= ls {
                        break;
                    }
                    if let Some(c) = text[ls..p].chars().next_back() {
                        p -= c.len_utf8();
                    }
                }
                Some(p)
            }
            ("right", _) | (_, Some('l')) => {
                let (_, le) = current_line_bounds(text, cursor);
                let mut p = cursor;
                for _ in 0..count {
                    let next = next_char_on_line(text, p);
                    if next >= le {
                        break;
                    }
                    p = next;
                }
                Some(p)
            }
            ("down", _) | (_, Some('j')) => Some(move_vertical(text, cursor, count as isize)),
            ("up", _) | (_, Some('k')) => Some(move_vertical(text, cursor, -(count as isize))),
            (_, Some('0')) | ("home", _) => Some(current_line_bounds(text, cursor).0),
            (_, Some('^')) | (_, Some('_')) => Some(first_non_blank_on_line(text, cursor)),
            (_, Some('$')) | ("end", _) => {
                let (_, le) = current_line_bounds(text, cursor);
                Some(clamp_normal_cursor(text, le))
            }
            (_, Some('w')) => Some(move_word_forward(text, cursor, count, false)),
            (_, Some('W')) => Some(move_word_forward(text, cursor, count, true)),
            (_, Some('b')) => Some(move_word_backward(text, cursor, count, false)),
            (_, Some('B')) => Some(move_word_backward(text, cursor, count, true)),
            (_, Some('e')) => Some(move_word_end(text, cursor, count, false)),
            (_, Some('E')) => Some(move_word_end(text, cursor, count, true)),
            (_, Some('G')) => {
                if has_count {
                    Some(line_start_offset(text, count.saturating_sub(1)))
                } else {
                    let last_line = text.matches('\n').count();
                    Some(line_start_offset(text, last_line))
                }
            }
            (_, Some('{')) => Some(move_paragraph(text, cursor, false, count)),
            (_, Some('}')) => Some(move_paragraph(text, cursor, true, count)),
            (_, Some('%')) => find_matching_bracket(text, cursor),
            _ => None,
        }
    }
}

fn clamp_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn current_line_bounds(s: &str, cursor: usize) -> (usize, usize) {
    let c = clamp_char_boundary(s, cursor);
    let start = s[..c].rfind('\n').map_or(0, |i| i + 1);
    let end = s[c..].find('\n').map_or(s.len(), |i| c + i);
    (start, end)
}

fn clamp_normal_cursor(s: &str, cursor: usize) -> usize {
    if s.is_empty() {
        return 0;
    }
    let c = clamp_char_boundary(s, cursor);
    let (ls, le) = current_line_bounds(s, c);
    if ls == le {
        ls
    } else if c >= le {
        le - s[ls..le].chars().next_back().map_or(0, char::len_utf8)
    } else {
        c
    }
}

fn next_char_on_line(s: &str, cursor: usize) -> usize {
    let (_, le) = current_line_bounds(s, cursor);
    if cursor >= le {
        le
    } else {
        cursor + s[cursor..le].chars().next().map_or(0, char::len_utf8)
    }
}

fn first_non_blank_on_line(s: &str, cursor: usize) -> usize {
    let (ls, le) = current_line_bounds(s, cursor);
    let ws: usize = s[ls..le]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(char::len_utf8)
        .sum();
    (ls + ws).min(le)
}

fn line_start_offset(s: &str, target_line: usize) -> usize {
    if target_line == 0 {
        return 0;
    }
    let mut line = 0;
    for (idx, b) in s.bytes().enumerate() {
        if b == b'\n' {
            line += 1;
            if line == target_line {
                return (idx + 1).min(s.len());
            }
        }
    }
    s.rfind('\n').map_or(0, |i| i + 1)
}

fn move_vertical(s: &str, cursor: usize, delta: isize) -> usize {
    let (ls, _) = current_line_bounds(s, cursor);
    let col_chars = s[ls..cursor].chars().count();
    let cur_line = s[..ls].matches('\n').count();
    let total_lines = s.matches('\n').count() + 1;
    let target_line = (cur_line as isize + delta).clamp(0, (total_lines - 1) as isize) as usize;
    let tls = line_start_offset(s, target_line);
    let (_, tle) = current_line_bounds(s, tls);
    let mut p = tls;
    for (i, c) in s[tls..tle].chars().enumerate() {
        if i >= col_chars {
            break;
        }
        p += c.len_utf8();
    }
    clamp_normal_cursor(s, p)
}

fn char_class(c: char, big_word: bool) -> u8 {
    if c.is_whitespace() {
        0
    } else if big_word || c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}

fn move_word_forward(s: &str, mut cursor: usize, count: usize, big_word: bool) -> usize {
    for _ in 0..count {
        if cursor >= s.len() {
            break;
        }
        let first_cls = s[cursor..]
            .chars()
            .next()
            .map(|c| char_class(c, big_word))
            .unwrap_or(0);
        // Skip current class
        for c in s[cursor..].chars() {
            if char_class(c, big_word) != first_cls {
                break;
            }
            cursor += c.len_utf8();
        }
        // Skip whitespace
        for c in s[cursor..].chars() {
            if !c.is_whitespace() {
                break;
            }
            cursor += c.len_utf8();
        }
    }
    cursor.min(s.len())
}

fn move_word_backward(s: &str, mut cursor: usize, count: usize, big_word: bool) -> usize {
    for _ in 0..count {
        if cursor == 0 {
            break;
        }
        // Skip preceding whitespace
        while cursor > 0 {
            let c = s[..cursor].chars().next_back().unwrap();
            if !c.is_whitespace() {
                break;
            }
            cursor -= c.len_utf8();
        }
        if cursor == 0 {
            break;
        }
        let cls = char_class(s[..cursor].chars().next_back().unwrap(), big_word);
        while cursor > 0 {
            let c = s[..cursor].chars().next_back().unwrap();
            if char_class(c, big_word) != cls {
                break;
            }
            cursor -= c.len_utf8();
        }
    }
    cursor
}

fn move_word_end(s: &str, mut cursor: usize, count: usize, big_word: bool) -> usize {
    for _ in 0..count {
        if cursor >= s.len() {
            break;
        }
        // Step at least one char forward
        if let Some(c) = s[cursor..].chars().next() {
            cursor += c.len_utf8();
        }
        // Skip whitespace
        for c in s[cursor..].chars() {
            if !c.is_whitespace() {
                break;
            }
            cursor += c.len_utf8();
        }
        if cursor >= s.len() {
            break;
        }
        let cls = char_class(s[cursor..].chars().next().unwrap(), big_word);
        let mut last = cursor;
        for c in s[cursor..].chars() {
            if char_class(c, big_word) != cls {
                break;
            }
            last = cursor;
            cursor += c.len_utf8();
        }
        cursor = last;
    }
    cursor.min(s.len())
}

fn move_paragraph(s: &str, cursor: usize, forward: bool, count: usize) -> usize {
    let mut line = s[..cursor].matches('\n').count();
    let lines: Vec<&str> = s.split('\n').collect();
    for _ in 0..count {
        if forward {
            while line + 1 < lines.len() && lines[line].trim().is_empty() {
                line += 1;
            }
            while line + 1 < lines.len() && !lines[line].trim().is_empty() {
                line += 1;
            }
        } else {
            while line > 0 && lines[line].trim().is_empty() {
                line -= 1;
            }
            while line > 0 && !lines[line - 1].trim().is_empty() {
                line -= 1;
            }
        }
    }
    line_start_offset(s, line)
}

fn find_char_on_line(
    s: &str,
    cursor: usize,
    kind: FindKind,
    target: char,
    count: usize,
) -> Option<usize> {
    let (ls, le) = current_line_bounds(s, cursor);
    match kind {
        FindKind::Forward | FindKind::TillForward => {
            let start = next_char_on_line(s, cursor);
            let mut found = 0;
            for (rel, c) in s[start..le].char_indices() {
                if c == target {
                    found += 1;
                    if found == count {
                        let abs = start + rel;
                        return Some(if kind == FindKind::TillForward {
                            abs - s[ls..abs].chars().next_back().map_or(0, char::len_utf8)
                        } else {
                            abs
                        });
                    }
                }
            }
            None
        }
        FindKind::Backward | FindKind::TillBackward => {
            let mut found = 0;
            for (rel, c) in s[ls..cursor].char_indices().rev() {
                if c == target {
                    found += 1;
                    if found == count {
                        let abs = ls + rel;
                        return Some(if kind == FindKind::TillBackward {
                            next_char_on_line(s, abs)
                        } else {
                            abs
                        });
                    }
                }
            }
            None
        }
    }
}

fn find_matching_bracket(s: &str, cursor: usize) -> Option<usize> {
    let pairs = [('(', ')'), ('[', ']'), ('{', '}'), ('<', '>')];
    let (_, le) = current_line_bounds(s, cursor);
    let mut pos = cursor;
    let mut ch = s[pos..le].chars().next()?;
    if !pairs.iter().any(|&(o, c)| ch == o || ch == c) {
        // Scan forward on current line for first bracket
        let (rel, found) = s[pos..le]
            .char_indices()
            .find(|&(_, c)| pairs.iter().any(|&(o, cl)| c == o || c == cl))?;
        pos += rel;
        ch = found;
    }
    if let Some(&(_, close)) = pairs.iter().find(|&&(o, _)| o == ch) {
        let mut depth = 0usize;
        for (rel, c) in s[pos..].char_indices() {
            if c == ch {
                depth += 1;
            } else if c == close {
                depth -= 1;
                if depth == 0 {
                    return Some(pos + rel);
                }
            }
        }
    } else if let Some(&(open, _)) = pairs.iter().find(|&&(_, cl)| cl == ch) {
        let mut depth = 0usize;
        for (idx, c) in s[..=pos].char_indices().rev() {
            if c == ch {
                depth += 1;
            } else if c == open {
                depth -= 1;
                if depth == 0 {
                    return Some(idx);
                }
            }
        }
    }
    None
}

fn resolve_text_object(s: &str, cursor: usize, inner: bool, obj: char) -> Option<(usize, usize)> {
    match obj {
        'w' | 'W' => {
            let big = obj == 'W';
            let cur_ch = s[cursor..].chars().next()?;
            let cls = char_class(cur_ch, big);
            let mut start = cursor;
            while start > 0 {
                let c = s[..start].chars().next_back().unwrap();
                if char_class(c, big) != cls {
                    break;
                }
                start -= c.len_utf8();
            }
            let mut end = cursor;
            for c in s[cursor..].chars() {
                if char_class(c, big) != cls {
                    break;
                }
                end += c.len_utf8();
            }
            if !inner {
                for c in s[end..].chars() {
                    if c != ' ' && c != '\t' {
                        break;
                    }
                    end += c.len_utf8();
                }
            }
            Some((start, end))
        }
        '"' | '\'' | '`' => {
            let (ls, le) = current_line_bounds(s, cursor);
            let line = &s[ls..le];
            let quotes: Vec<usize> = line
                .char_indices()
                .filter_map(|(i, c)| (c == obj).then_some(ls + i))
                .collect();
            for pair in quotes.chunks_exact(2) {
                let (q1, q2) = (pair[0], pair[1]);
                if cursor <= q2 {
                    return Some(if inner {
                        (q1 + obj.len_utf8(), q2)
                    } else {
                        (q1, q2 + obj.len_utf8())
                    });
                }
            }
            None
        }
        '(' | ')' | 'b' | '[' | ']' | '{' | '}' | 'B' | '<' | '>' => {
            let (open, close) = match obj {
                '(' | ')' | 'b' => ('(', ')'),
                '[' | ']' => ('[', ']'),
                '{' | '}' | 'B' => ('{', '}'),
                _ => ('<', '>'),
            };
            let mut depth = 0usize;
            let mut open_pos = None;
            for (idx, c) in s[..cursor.min(s.len())].char_indices().rev() {
                if c == close {
                    depth += 1;
                } else if c == open {
                    if depth == 0 {
                        open_pos = Some(idx);
                        break;
                    }
                    depth -= 1;
                }
            }
            let op = open_pos?;
            let mut d = 0usize;
            for (rel, c) in s[op..].char_indices() {
                if c == open {
                    d += 1;
                } else if c == close {
                    d -= 1;
                    if d == 0 {
                        let cl = op + rel;
                        return Some(if inner {
                            (op + open.len_utf8(), cl)
                        } else {
                            (op, cl + close.len_utf8())
                        });
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn visual_byte_range(s: &str, anchor: usize, head: usize, linewise: bool) -> (usize, usize) {
    let (a, b) = if anchor <= head {
        (anchor, head)
    } else {
        (head, anchor)
    };
    if linewise {
        let (ls, _) = current_line_bounds(s, a);
        let (_, le) = current_line_bounds(s, b);
        let end = if le < s.len() { le + 1 } else { le };
        (ls, end)
    } else {
        let end = next_char_on_line(s, b);
        (a, end.min(s.len()))
    }
}

fn swap_case(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            if c.is_uppercase() {
                c.to_lowercase().collect::<Vec<_>>()
            } else {
                c.to_uppercase().collect::<Vec<_>>()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_dd_word_jumps_and_gg_g_work() {
        let mut vim = VimEngine::default();
        let text = "line one\nline two\nline three\n";

        // 2dd deletes first two lines
        let (_, e1) = vim.handle_key("2", Some("2"), text, 0, None);
        assert!(e1.is_empty());
        let (_, e2) = vim.handle_key("d", Some("d"), text, 0, None);
        assert!(e2.is_empty());
        let (_, e3) = vim.handle_key("d", Some("d"), text, 0, None);
        assert!(e3.iter().any(|e| matches!(e, VimEffect::UpdateBuffer { text, .. } if text == "line three\n")));

        // W jumps whole WORD including punctuation/URL
        let url_line = "check https://jinr.ai/docs next";
        let (_, eff) = vim.handle_key("W", Some("W"), url_line, 6, None);
        assert_eq!(eff, vec![VimEffect::MoveCursor(27)]);

        // gg -> top, G -> last line
        let (_, g1) = vim.handle_key("g", Some("g"), text, 15, None);
        assert!(g1.is_empty());
        let (_, g2) = vim.handle_key("g", Some("g"), text, 15, None);
        assert_eq!(g2, vec![VimEffect::MoveCursor(0)]);
        let (_, cap_g) = vim.handle_key("G", Some("G"), "a\nb\nc", 0, None);
        assert_eq!(cap_g, vec![VimEffect::MoveCursor(4)]);
    }

    #[test]
    fn text_objects_and_ex_substitute_work() {
        let mut vim = VimEngine::default();
        let line = "say \"hello world\" now";
        // ci" deletes inside quotes and enters Insert mode
        vim.handle_key("c", Some("c"), line, 7, None);
        vim.handle_key("i", Some("i"), line, 7, None);
        let (_, eff) = vim.handle_key("\"", Some("\""), line, 7, None);
        assert_eq!(vim.mode, VimMode::Insert);
        assert!(eff.iter().any(|e| matches!(e, VimEffect::UpdateBuffer { text, cursor } if text == "say \"\" now" && *cursor == 5)));

        // Esc returns to Normal, :%s/foo/bar/g substitutes across buffer
        vim.handle_key("escape", None, "foo and foo", 0, None);
        assert_eq!(vim.mode, VimMode::Normal);
        vim.handle_key(":", Some(":"), "foo and foo", 0, None);
        assert_eq!(vim.mode, VimMode::Command);
        for c in "%s/foo/bar/g".chars() {
            let s = c.to_string();
            vim.handle_key(&s, Some(&s), "foo and foo", 0, None);
        }
        let (_, sub) = vim.handle_key("enter", None, "foo and foo", 0, None);
        assert_eq!(vim.mode, VimMode::Normal);
        assert!(sub.iter().any(|e| matches!(e, VimEffect::UpdateBuffer { text, .. } if text == "bar and bar")));
    }

    #[test]
    fn vim_writing_ladder_prefixes_work() {
        let mut vim = VimEngine::default();
        let text = "I definitly went";
        // ]s -> NextWritingIssue
        let (c1, e1) = vim.handle_key("]", Some("]"), text, 0, None);
        assert!(c1 && e1.is_empty() && vim.pending_display() == "]");
        let (c2, e2) = vim.handle_key("s", Some("s"), text, 0, None);
        assert!(c2 && e2 == vec![VimEffect::NextWritingIssue]);

        // [s -> PrevWritingIssue
        vim.handle_key("[", Some("["), text, 5, None);
        let (_, e3) = vim.handle_key("s", Some("s"), text, 5, None);
        assert_eq!(e3, vec![VimEffect::PrevWritingIssue]);

        // z= -> QuickFixSpelling
        vim.handle_key("z", Some("z"), text, 2, None);
        assert_eq!(vim.pending_display(), "z");
        let (_, e4) = vim.handle_key("=", Some("="), text, 2, None);
        assert_eq!(e4, vec![VimEffect::QuickFixSpelling]);

        // zg -> LearnWordAtCursor
        vim.handle_key("z", Some("z"), text, 2, None);
        let (_, e5) = vim.handle_key("g", Some("g"), text, 2, None);
        assert_eq!(e5, vec![VimEffect::LearnWordAtCursor]);
    }

    #[test]
    fn complete_vim_ex_commands_includes_builtins_and_slash_commands_sorted() {
        assert_eq!(complete_vim_ex_commands("edit-i"), vec!["edit-image"]);
        let edits = complete_vim_ex_commands("edit");
        assert_eq!(&edits[..2], &["edit-file", "edit-image"]);
        let sets = complete_vim_ex_commands("set ");
        assert_eq!(
            sets,
            vec![
                "set grammar",
                "set nogrammar",
                "set nospell",
                "set novim",
                "set spell",
            ]
        );
        assert_eq!(complete_vim_ex_commands("create-i"), vec!["create-image"]);
        let all = complete_vim_ex_commands("");
        assert!(all.contains(&"wq".to_string()));
        assert!(all.contains(&"pose-image".to_string()));
        let mut sorted = all.clone();
        sorted.sort();
        assert_eq!(all, sorted);
    }
}
