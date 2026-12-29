use crate::*;

pub(crate) type HelpCardSpec = (&'static str, &'static [(&'static str, &'static str)]);

/// Formats a canonical shortcut label from `SHORTCUTS_COLS` / `VIM_COLS` / `LEXICON_COLS`
/// into platform-native modifier badges (`⌘` / `⌥` / `⌃` on macOS, `Ctrl` / `Alt` on Linux & Windows).
pub(crate) fn format_platform_combo(combo: &str) -> String {
    format_combo_for_platform(combo, cfg!(target_os = "macos"))
}

/// Rewrites inline shortcut hints inside tooltips, labels, and status messages
/// (e.g. `"Send prompt (Ctrl+Enter)"`, `"Toggle theme (Ctrl+Shift+L)"`, `"Approve (Alt+Y)"`)
/// into native macOS modifier glyphs (`⌘`, `⌥`, `⌃`, `⇧`) on macOS while leaving
/// Linux and Windows strings unchanged.
pub(crate) fn sc_hint(text: impl AsRef<str>) -> String {
    localize_shortcut_hint_for_platform(text.as_ref(), cfg!(target_os = "macos"))
}

pub(crate) fn localize_shortcut_hint_for_platform(text: &str, is_macos: bool) -> String {
    if !is_macos || (!text.contains("Ctrl+") && !text.contains("Alt+") && !text.contains("F11")) {
        return text.to_string();
    }
    text.replace(" • macOS: Cmd+Opt+I", "")
        .replace(" (or F11)", "")
        .replace("Alt+Shift+Enter", "⌥⇧Enter")
        .replace("Alt+Enter", "⌥Enter")
        .replace("Alt+Shift+V", "⌃⌥V")
        .replace("Alt+Shift+", "⌘⌥⇧")
        .replace("Alt+Down", "⌘⌥↓")
        .replace("Alt+Up", "⌘⌥↑")
        .replace("Alt+D", "⌃⌥D")
        .replace("Alt+", "⌘⌥")
        .replace("Ctrl+Space", "⌘⇧Space / ⌃Space")
        .replace("Ctrl+Shift+Z", "⌘⌥Z")
        .replace("Ctrl+Shift+L", "⌃⇧L")
        .replace("Ctrl+Shift+Y", "⌃⇧Y")
        .replace("Ctrl+Shift+↑", "⌃⇧↑")
        .replace("Ctrl+Shift+↓", "⌃⇧↓")
        .replace("Ctrl+Tab", "⌃Tab")
        .replace("Ctrl+PgUp", "⌃PgUp")
        .replace("Ctrl+PgDn", "⌃PgDn")
        .replace("Ctrl+R", "⌘R / ⌃R")
        .replace("Ctrl+Shift+", "⌘⇧")
        .replace("Ctrl+", "⌘")
}

pub(crate) fn format_combo_for_platform(combo: &str, is_macos: bool) -> String {
    if !is_macos {
        return combo.to_string();
    }
    // Exact collision-free macOS overrides (avoiding Dock ⌘⌥D, Spotlight ⌘⌥Space,
    // Redo ⌘⇧Z, Paste & Match Style ⌘⌥⇧V, Google/Stickies Services ⌘⇧L/⌘⇧Y, Editor Select ⌘⇧↑/↓)
    match combo {
        "Alt + D" => return "⌃⌥D".to_string(),
        "Alt + Shift + V" => return "⌃⌥V".to_string(),
        "Ctrl + Space" => return "⌘⇧Space".to_string(),
        "Ctrl + Shift + Z" => return "⌘⌥Z".to_string(),
        "Ctrl + Shift + L" => return "⌃⇧L".to_string(),
        "Ctrl + Shift + Y" => return "⌃⇧Y".to_string(),
        "Ctrl + Shift + ↑" => return "⌃⇧↑".to_string(),
        "Ctrl + Shift + ↓" => return "⌃⇧↓".to_string(),
        "Alt + Enter" => return "⌥Enter".to_string(),
        "Alt + Shift + Enter" => return "⌥⇧Enter".to_string(),
        _ => {}
    }
    // Shortcuts that intentionally remain Control-based on macOS (readline / terminal / popup nav)
    const MAC_CTRL_EXCEPTIONS: &[&str] = &[
        "Ctrl + R",
        "Ctrl + ↑",
        "Ctrl + ↓",
        "Ctrl + J",
        "Ctrl + K",
        "Ctrl + J / K",
        "Ctrl + W",
        "Ctrl + U",
        "Ctrl + [",
        "Ctrl + Tab",
        "Ctrl + PgUp",
        "Ctrl + PgDn",
    ];
    if MAC_CTRL_EXCEPTIONS.contains(&combo) {
        return combo.replace("Ctrl + ", "⌃");
    }
    // Compound " / " or " • " combos: transform each side independently
    if let Some((left, right)) = combo.split_once(" / ")
        && (right.starts_with("Ctrl + ")
            || right.starts_with("Alt + ")
            || right.starts_with("Shift + "))
    {
        return format!(
            "{} / {}",
            format_combo_for_platform(left, true),
            format_combo_for_platform(right, true)
        );
    }
    if let Some(rest) = combo.strip_prefix("Ctrl + Shift + ") {
        return format!("⌘⇧{rest}");
    }
    if let Some(rest) = combo.strip_prefix("Ctrl + ") {
        return format!("⌘{rest}");
    }
    if let Some(rest) = combo.strip_prefix("Alt + Shift + ") {
        return format!("⌘⌥⇧{rest}");
    }
    if let Some(rest) = combo.strip_prefix("Alt + ") {
        return format!("⌘⌥{rest}");
    }
    combo.to_string()
}

pub(crate) const SHORTCUTS_COLS: [&[HelpCardSpec]; 3] = [
    &[
        (
            "Prompt, Send & History",
            &[
                ("Ctrl + Enter", "Send prompt / Commit doc / Update entry"),
                ("Ctrl + Shift + Enter", "Direct web search + summary (Search)"),
                ("Alt + Enter", "Direct ComfyUI render (skips LLM)"),
                ("Alt + Shift + Enter", "Render latest snippet in ComfyUI"),
                ("Ctrl + .", "Stop generation or interrupt ComfyUI"),
                ("Esc", "Close overlay / Vim Normal / stop stream"),
                ("Ctrl + [", "Alias for Esc (Vim Normal / close)"),
                ("Ctrl + L", "Clear prompt (twice restores; :q! edit)"),
                ("Ctrl + W", "Delete previous word (Insert mode)"),
                ("Ctrl + U", "Delete to start of line (Insert mode)"),
                ("Ctrl + R", "History search (Insert • macOS: ⌘R) / Redo (Vim Normal)"),
                ("Ctrl + ↑ / ↓", "Recall previous / next prompt in history (macOS: ⌃⌥↑/↓)"),
                ("Ctrl + Space", "Typed command/Dataspace autocomplete & Quick-Fix in Prompt & Alt+I (macOS: ⌘⇧Space)"),
                ("F8 / Shift + F8", "Open Triage Walk Bar & step next / previous Spelling or Grammar note"),
                ("Ctrl + J / K", "Next / prev item in active popup or search"),
                ("Tab / →", "Accept ghost, slash, or completion (Tab/Shift+Tab cycles Global Search scope tabs)"),
                ("Ctrl + Shift + V", "Paste into Prompt or input"),
            ],
        ),
        (
            "Focus, Zoom & App",
            &[
                ("Ctrl + Shift + Z", "Toggle Focus / Zen Mode (or F11)"),
                ("Ctrl + S", "Save active file or snippet in place (:w)"),
                ("Ctrl + = / - / 0", "Zoom UI & editor font in / out / reset"),
                ("F1", "Open & cycle Help (Tab / Shift+Tab switches tabs)"),
                ("Ctrl + /", "Toggle Keyboard Shortcuts cheatsheet"),
                ("Ctrl + Tab / F6", "Jump focus out of Prompt & cycle UI regions (Shift reverses)"),
                ("Tab / Space", "Move focus ring & activate focused button, switch, or crumb (Esc → Prompt)"),
                ("Ctrl + Q", "Quit Jinr.ai"),
            ],
        ),
    ],
    &[
        (
            "Toggles & Latest Result",
            &[
                ("Ctrl + Shift + R", "Toggle Rich (Formatted / Grid / Structured) vs Raw"),
                ("Ctrl + Shift + H", "Toggle Brief mode (collapse thinking)"),
                ("Ctrl + Shift + I", "Toggle inline Images"),
                ("Ctrl + Shift + T", "Toggle Thinking mode"),
                ("Ctrl + Shift + G", "Toggle Diffusion / ComfyUI"),
                ("Ctrl + Shift + W", "Toggle Search (/web & /pic, independent of Global Online)"),
                ("Ctrl + Shift + L", "Toggle Dark / Light theme"),
                ("Ctrl + Shift + E", "Edit last user entry in place"),
                ("Ctrl + Shift + C", "Copy selection (or latest snippet / reply)"),
                ("Ctrl + Shift + Y", "Yank latest snippet or reply into Prompt"),
                ("Ctrl + Shift + ↓", "Jump Results to bottom & resume autoscroll"),
                ("Ctrl + Shift + K", "Compact older context (/compact)"),
            ],
        ),
        (
            "Sessions, Search & Timeline",
            &[
                ("Ctrl + B", "Toggle Sessions sidebar"),
                ("Ctrl + Shift + B", "Toggle bottom Timeline & Queue strip (←/→ / h/l / Home/End)"),
                ("Alt + S", "Open Session picker dropdown"),
                ("Ctrl + F", "Find in Results (.* regex, Aa case)"),
                ("Ctrl + Shift + F", "Global Search with All/Guides/Workspace/Sessions/Meta tabs (Tab cycles)"),
                ("Ctrl + Shift + N", "New session"),
                ("Ctrl + Shift + D", "Duplicate active session"),
                ("Ctrl + Shift + BkSp", "Delete active session"),
                ("F2", "Rename active session inline"),
                ("Ctrl + Shift + [ / ]", "Switch previous / next session (or Ctrl+PgUp/PgDn)"),
                ("Alt + Shift + ↑ / ↓", "Move session up / down in sidebar"),
            ],
        ),
    ],
    &[
        (
            "Model Bar, ComfyUI & Modals",
            &[
                ("Alt + X", "Swap LLM ↔ ComfyUI top configuration bar"),
                ("Alt + A", "Open Providers modal (LLM tab)"),
                ("Alt + G", "Open Providers modal (ComfyUI tab)"),
                ("Alt + Shift + N", "Open Negative Prompt popover (Workflow / Session)"),
                ("Alt + M", "Open Model dropdown"),
                ("Alt + P", "Preload active model into VRAM"),
                ("F5", "Refresh models & GPU VRAM"),
                ("Alt + C / Alt + Shift + C", "Cycle Context size (Ctx) / Reset to Auto"),
                ("Alt + T / Alt + Shift + T", "Cycle Temperature (Temp) / Reset to Auto"),
                ("Alt + R / Alt + Shift + R", "Cycle Repeat penalty (Rep) / Reset to Auto"),
                ("Alt + K", "Open Skills Manager modal"),
                ("Alt + L", "Dictionary & Thesaurus (Vim Normal: K)"),
                ("Alt + I", "Toggle AI Companion / Command Drawer"),
                ("Alt + Shift + V", "Toggle Prompt Vim mode ON / OFF"),
                ("Alt + Shift + S", "Toggle live Hunspell Spellcheck ON / OFF"),
                ("Alt + Shift + G", "Toggle quiet local Grammar check ON / OFF"),
                ("Alt + Shift + M", "Cycle Grammar mode (Light → Standard → Strict)"),
            ],
        ),
        (
            "Workspace, Dataspace & Panels",
            &[
                ("Alt + D", "Toggle Document panel"),
                ("Alt + Shift + D", "Toggle Collage layout (Results + Deck over Prompt + Doc)"),
                ("Alt + F", "Expand / Restore active pane to full workspace"),
                ("Alt + [ / ]", "Cycle Workspace documents (prev / next file)"),
                ("Alt + B", "Return to previous Document (backlink)"),
                ("Alt + Shift + [ / ]", "Cycle Deck views (Gallery • Inspect • Compare • Matrix • Web • Spark)"),
                ("Alt + W", "Open Workspace Manager modal"),
                ("Ctrl + P", "Open Workspace file switcher"),
                ("Alt + Shift + P", "Pick Zen Reference document (side-by-side read-only)"),
                ("Alt + E", "Edit active Workspace file or Prompt Table Editor"),
                ("Alt + Shift + E", "Yank focused slice (double-click cell/row/column/node/section/paragraph/sentence/word)"),
                ("Alt + ← / →", "Dataspace Breadth: prev / next sibling"),
                ("Alt + ↑ / ↓", "Dataspace Depth: file ↔ section ↔ paragraph ↔ sentence ↔ word (or sheet ↔ column/row ↔ cell)"),
                ("Alt + /", "Open dropdown for the active breadcrumb level"),
                ("Alt + . / Alt + Shift + .", "Insert focused node / full file::node address"),
                ("Alt + Y / Alt + Shift + Y", "Approve inline Workspace diff / Approve all"),
                ("Alt + N", "Reject inline Workspace diff"),
                ("/", "Open categorized slash-command menu (/go, /yank, /edit, /export…)"),
            ],
        ),
    ],
];

pub(crate) const VIM_COLS: [&[HelpCardSpec]; 3] = [
    &[(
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
            ("]s / [s", "Jump to next / previous spelling or grammar note"),
            ("z= / zg", "Quick-fix spelling/grammar at cursor / learn word"),
            ("?", "Open this Prompt Vim cheatsheet"),
            ("Ctrl + Enter", "Send prompt / Commit doc (any mode)"),
        ],
    )],
    &[(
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
    )],
    &[
        (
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
        ),
        (
            "Ex Commands (:)",
            &[
                (":w", "Save Workspace file or snippet (stay in editor)"),
                (":wq", "Send prompt (or Commit doc / snippet)"),
                (":x", "Send prompt (or Commit doc / snippet)"),
                (":q!", "Clear prompt (or discard doc edits)"),
                (":%s/a/b/g", "Regex substitute entire prompt"),
                (":set spell", "Enable Hunspell spellcheck"),
                (":set novim", "Exit Prompt Vim mode"),
                (":help", "Open this Prompt Vim cheatsheet"),
            ],
        ),
    ],
];

pub(crate) const LEXICON_COLS: [&[HelpCardSpec]; 3] = [
    &[(
        "Quick Dictionary & Synonyms  (Alt + L)",
        &[
            ("Alt + L", "Open / close Dictionary, Synonyms & Reverse Lookup on word under cursor"),
            ("Type / ?:", "Search a word directly, or type a description ('sound a frog makes') for <5 ms offline Reverse Lookup"),
            ("Alt + Enter", "Trigger AI Reverse: ask active model for fuzzy reverse matches cross-verified against lexicon.db (AI ✓)"),
            ("Enter", "Look up typed word, or insert selected synonym"),
            ("↑ / ↓", "Move selection through synonyms"),
            ("Ctrl + J / K", "Next / previous synonym (home-row navigation)"),
            ("Tab / Shift + Tab", "Move focus across Lexicon search, register & actions (Space activates)"),
            ("Alt + R", "Cycle Register (Prose • Ideation • Literary • Technical)"),
            ("Ctrl + E", "Expand or collapse all headword definitions"),
            ("Alt + ←", "Walk back through lookup history"),
            ("F1", "Toggle Lexicon guide / cycle Help tabs"),
            ("Esc", "Close guide, then close Lexicon"),
        ],
    )],
    &[(
        "Creative Deck Views  (Alt + Shift + D)",
        &[
            ("Word-Web", "Full-pane 2D radial associative constellation"),
            ("Spark", "2×2 multi-category board (Pin • ↻ Roll • → Yank)"),
            ("Gallery / Inspect", "Image renders & ComfyUI metadata inspection"),
            ("Compare / Matrix", "Side-by-side A/B diff & batch sweeps"),
            ("Alt + Shift + [ / ]", "Cycle Deck views (Gallery • Inspect • Compare • Matrix • Web • Spark)"),
            ("Alt + F", "Expand / Restore active pane to full workspace"),
            ("Deck / Lightbox Keys", "←/→ step • Enter Lightbox • i Inspect • f Fav • y Yank • p Active • c Copy Img • r Re-render • a/b Compare • Del Trash • +/-/0 Zoom"),
            ("Spark Keys (focused)", "r Reroll unpinned • 1–4 Pin/Unpin card • y Yank cards • Right-click card for menu"),
            ("/deck web [word]", "Open Deck directly in Word-Web on a seed word"),
            ("/deck spark", "Open Deck directly on the 2×2 Spark Board"),
        ],
    )],
    &[(
        "Cross-App Flow",
        &[
            ("Word-Web ↗", "Hand off active word from Lexicon straight into Deck Word-Web"),
            ("Click node", "Re-center Word-Web constellation on that word"),
            ("2× Click node", "Insert or replace that word directly in Prompt"),
            ("Hover node", "Preview definition & bridge path below constellation"),
            ("Drag Top / Right", "Resize Lexicon popover (bottom-left stays locked)"),
            ("Rank / Nuance", "AI sentence ranking & usage nuance inside Lexicon footer"),
        ],
    )],
];

pub(crate) fn bind_keys(cx: &mut App) {
    // Shared cross-platform bindings (Control-based editing/history/navigation + Function keys + Option/Alt+Enter)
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
        KeyBinding::new("ctrl-shift-k", CompactSession, None),
        KeyBinding::new("ctrl-f", OpenFindBar, None),
        KeyBinding::new("ctrl-shift-f", OpenGlobalSearch, None),
        KeyBinding::new("ctrl-r", OpenHistorySearch, None),
        KeyBinding::new("ctrl-up", HistoryPrev, None),
        KeyBinding::new("ctrl-down", HistoryNext, None),
        KeyBinding::new("ctrl-space", OpenPredictive, None),
        KeyBinding::new("ctrl-j", PopupNavDown, None),
        KeyBinding::new("ctrl-k", PopupNavUp, None),
        KeyBinding::new("tab", AcceptSuggestion, None),
        KeyBinding::new("tab", AcceptSuggestion, Some("HelpModal")),
        KeyBinding::new("shift-tab", HelpPrevTab, None),
        KeyBinding::new("shift-tab", HelpPrevTab, Some("HelpModal")),
        KeyBinding::new("ctrl-tab", FocusNextRegion, None),
        KeyBinding::new("ctrl-tab", FocusNextRegion, Some("Editor")),
        KeyBinding::new("ctrl-tab", FocusNextRegion, Some("Input")),
        KeyBinding::new("ctrl-shift-tab", FocusPrevRegion, None),
        KeyBinding::new("ctrl-shift-tab", FocusPrevRegion, Some("Editor")),
        KeyBinding::new("ctrl-shift-tab", FocusPrevRegion, Some("Input")),
        KeyBinding::new("f6", FocusNextRegion, None),
        KeyBinding::new("f6", FocusNextRegion, Some("Editor")),
        KeyBinding::new("f6", FocusNextRegion, Some("Input")),
        KeyBinding::new("shift-f6", FocusPrevRegion, None),
        KeyBinding::new("shift-f6", FocusPrevRegion, Some("Editor")),
        KeyBinding::new("shift-f6", FocusPrevRegion, Some("Input")),
        KeyBinding::new("escape", CloseOverlay, None),
        KeyBinding::new("ctrl-[", CloseOverlay, None),
        KeyBinding::new("ctrl-b", ToggleSidebar, None),
        KeyBinding::new("ctrl-shift-b", ToggleTimeline, None),
        KeyBinding::new("ctrl-p", OpenWorkspaceFiles, None),
        KeyBinding::new("ctrl-shift-r", ToggleMarkdownMode, None),
        KeyBinding::new("ctrl-shift-h", ToggleBriefMode, None),
        KeyBinding::new("ctrl-shift-i", ToggleImagesMode, None),
        KeyBinding::new("ctrl-shift-t", ToggleThinking, None),
        KeyBinding::new("ctrl-shift-g", ToggleDiffusion, None),
        KeyBinding::new("ctrl-shift-w", ToggleOnline, None),
        KeyBinding::new("f8", NextWritingIssue, None),
        KeyBinding::new("shift-f8", PrevWritingIssue, None),
        KeyBinding::new("alt-enter", SendDirectComfy, None),
        KeyBinding::new("alt-shift-enter", RenderLatestPrompt, None),
        KeyBinding::new("ctrl-shift-n", NewSession, None),
        KeyBinding::new("ctrl-shift-d", DuplicateSession, None),
        KeyBinding::new("ctrl-shift-backspace", DeleteSession, None),
        KeyBinding::new("f2", RenameSession, None),
        KeyBinding::new("ctrl-shift-[", PrevSession, None),
        KeyBinding::new("ctrl-shift-{", PrevSession, None),
        KeyBinding::new("ctrl-{", PrevSession, None),
        KeyBinding::new("ctrl-pageup", PrevSession, None),
        KeyBinding::new("ctrl-shift-]", NextSession, None),
        KeyBinding::new("ctrl-shift-}", NextSession, None),
        KeyBinding::new("ctrl-}", NextSession, None),
        KeyBinding::new("ctrl-pagedown", NextSession, None),
        KeyBinding::new("f5", RefreshModels, None),
        KeyBinding::new("ctrl-shift-l", ToggleThemeMode, None),
        KeyBinding::new("ctrl-=", ZoomIn, None),
        KeyBinding::new("ctrl-+", ZoomIn, None),
        KeyBinding::new("ctrl--", ZoomOut, None),
        KeyBinding::new("ctrl-0", ZoomReset, None),
        KeyBinding::new("ctrl-/", ShowShortcuts, None),
        KeyBinding::new("f1", CycleHelp, None),
        KeyBinding::new("ctrl-shift-z", ToggleZenMode, None),
        KeyBinding::new("ctrl-s", SaveWorkspaceDoc, None),
        KeyBinding::new("ctrl-q", Quit, None),
    ]);

    // Linux & Windows Alt-tier bindings (Model bar, Modals, Workspace, 2D Dataspace, Panels)
    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("f11", ToggleZenMode, None),
        KeyBinding::new("alt-x", ToggleConfigBarMode, None),
        KeyBinding::new("alt-x", ToggleConfigBarMode, Some("Editor")),
        KeyBinding::new("alt-x", ToggleConfigBarMode, Some("Input")),
        KeyBinding::new("alt-shift-n", ToggleNegativePromptPopover, None),
        KeyBinding::new("alt-shift-n", ToggleNegativePromptPopover, Some("Editor")),
        KeyBinding::new("alt-shift-n", ToggleNegativePromptPopover, Some("Input")),
        KeyBinding::new("alt-k", ToggleSkillsModal, None),
        KeyBinding::new("alt-a", FocusApiInput, None),
        KeyBinding::new("alt-m", FocusModelSelect, None),
        KeyBinding::new("alt-s", FocusSessionSelect, None),
        KeyBinding::new("alt-c", CycleCtx, None),
        KeyBinding::new("alt-shift-c", ResetCtx, None),
        KeyBinding::new("alt-t", CycleTemp, None),
        KeyBinding::new("alt-shift-t", ResetTemp, None),
        KeyBinding::new("alt-r", CycleRepeat, None),
        KeyBinding::new("alt-shift-r", ResetRepeat, None),
        KeyBinding::new("alt-l", OpenLexicon, None),
        KeyBinding::new("alt-d", ToggleDocColumn, None),
        KeyBinding::new("alt-shift-d", ToggleCollageLayout, None),
        KeyBinding::new("alt-f", ExpandActivePane, None),
        KeyBinding::new("alt-f", ExpandActivePane, Some("Editor")),
        KeyBinding::new("alt-f", ExpandActivePane, Some("Input")),
        KeyBinding::new("alt-[", PrevWorkspaceDoc, None),
        KeyBinding::new("alt-]", NextWorkspaceDoc, None),
        KeyBinding::new("alt-b", ReturnPreviousDoc, None),
        KeyBinding::new("alt-b", ReturnPreviousDoc, Some("Editor")),
        KeyBinding::new("alt-b", ReturnPreviousDoc, Some("Input")),
        KeyBinding::new("alt-shift-[", PrevDeckView, None),
        KeyBinding::new("alt-shift-{", PrevDeckView, None),
        KeyBinding::new("alt-{", PrevDeckView, None),
        KeyBinding::new("alt-shift-]", NextDeckView, None),
        KeyBinding::new("alt-shift-}", NextDeckView, None),
        KeyBinding::new("alt-}", NextDeckView, None),
        KeyBinding::new("alt-w", ToggleWorkspacePanel, None),
        KeyBinding::new("alt-shift-p", OpenZenReferencePicker, None),
        KeyBinding::new("alt-e", EditActiveWorkspaceDoc, None),
        KeyBinding::new("alt-shift-e", EditActiveStructuredSnippet, None),
        KeyBinding::new("alt-y", ApproveWorkspaceEdit, None),
        KeyBinding::new("alt-shift-y", ApproveAllWorkspaceEdits, None),
        KeyBinding::new("alt-n", RejectWorkspaceEdit, None),
        KeyBinding::new("alt-g", ToggleComfyModal, None),
        KeyBinding::new("alt-shift-v", ToggleVimMode, None),
        KeyBinding::new("alt-shift-s", ToggleSpellcheck, None),
        KeyBinding::new("alt-shift-g", ToggleGrammar, None),
        KeyBinding::new("alt-shift-m", CycleGrammarMode, None),
        KeyBinding::new("alt-p", PreloadModel, None),
        KeyBinding::new("alt-left", DataspaceBreadthPrev, None),
        KeyBinding::new("alt-left", DataspaceBreadthPrev, Some("Editor")),
        KeyBinding::new("alt-left", DataspaceBreadthPrev, Some("Input")),
        KeyBinding::new("alt-right", DataspaceBreadthNext, None),
        KeyBinding::new("alt-right", DataspaceBreadthNext, Some("Editor")),
        KeyBinding::new("alt-right", DataspaceBreadthNext, Some("Input")),
        KeyBinding::new("alt-up", DataspaceDepthAscend, None),
        KeyBinding::new("alt-up", DataspaceDepthAscend, Some("Editor")),
        KeyBinding::new("alt-up", DataspaceDepthAscend, Some("Input")),
        KeyBinding::new("alt-down", DataspaceDepthDescend, None),
        KeyBinding::new("alt-down", DataspaceDepthDescend, Some("Editor")),
        KeyBinding::new("alt-down", DataspaceDepthDescend, Some("Input")),
        KeyBinding::new("alt-.", InsertDataspacePath, None),
        KeyBinding::new("alt-shift-.", InsertFullDataspacePath, None),
        KeyBinding::new("alt->", InsertFullDataspacePath, None),
        KeyBinding::new("alt-/", OpenActiveBreadcrumb, None),
        KeyBinding::new("alt-/", OpenActiveBreadcrumb, Some("Editor")),
        KeyBinding::new("alt-/", OpenActiveBreadcrumb, Some("Input")),
        KeyBinding::new("alt-shift-up", MoveSessionUp, None),
        KeyBinding::new("alt-shift-down", MoveSessionDown, None),
        KeyBinding::new("alt-i", ToggleAiDrawer, None),
    ]);

    // Standardized macOS Command (⌘) & Command+Option (⌘⌥) keybindings:
    // Every Alt-tier app shortcut uses `cmd-alt-*` on macOS to completely avoid Option dead keys
    // (´, ˜, ˆ) and accented character collisions inside editors while keeping Option+Arrows native.
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-alt-x", ToggleConfigBarMode, None),
        KeyBinding::new("cmd-alt-x", ToggleConfigBarMode, Some("Editor")),
        KeyBinding::new("cmd-alt-x", ToggleConfigBarMode, Some("Input")),
        KeyBinding::new("cmd-alt-shift-n", ToggleNegativePromptPopover, None),
        KeyBinding::new("cmd-alt-shift-n", ToggleNegativePromptPopover, Some("Editor")),
        KeyBinding::new("cmd-alt-shift-n", ToggleNegativePromptPopover, Some("Input")),
        KeyBinding::new("cmd-alt-a", FocusApiInput, None),
        KeyBinding::new("cmd-alt-m", FocusModelSelect, None),
        KeyBinding::new("cmd-alt-s", FocusSessionSelect, None),
        KeyBinding::new("cmd-alt-c", CycleCtx, None),
        KeyBinding::new("cmd-alt-shift-c", ResetCtx, None),
        KeyBinding::new("cmd-alt-t", CycleTemp, None),
        KeyBinding::new("cmd-alt-shift-t", ResetTemp, None),
        KeyBinding::new("cmd-alt-r", CycleRepeat, None),
        KeyBinding::new("cmd-alt-shift-r", ResetRepeat, None),
        KeyBinding::new("cmd-alt-g", ToggleComfyModal, None),
        KeyBinding::new("cmd-alt-p", PreloadModel, None),
        KeyBinding::new("cmd-alt-shift-p", OpenZenReferencePicker, None),
        KeyBinding::new("ctrl-alt-v", ToggleVimMode, None),
        KeyBinding::new("ctrl-alt-v", ToggleVimMode, Some("Editor")),
        KeyBinding::new("ctrl-alt-v", ToggleVimMode, Some("Input")),
        KeyBinding::new("cmd-alt-shift-s", ToggleSpellcheck, None),
        KeyBinding::new("cmd-alt-shift-g", ToggleGrammar, None),
        KeyBinding::new("cmd-alt-shift-m", CycleGrammarMode, None),
        KeyBinding::new("cmd-alt-left", DataspaceBreadthPrev, None),
        KeyBinding::new("cmd-alt-left", DataspaceBreadthPrev, Some("Editor")),
        KeyBinding::new("cmd-alt-left", DataspaceBreadthPrev, Some("Input")),
        KeyBinding::new("cmd-alt-right", DataspaceBreadthNext, None),
        KeyBinding::new("cmd-alt-right", DataspaceBreadthNext, Some("Editor")),
        KeyBinding::new("cmd-alt-right", DataspaceBreadthNext, Some("Input")),
        KeyBinding::new("cmd-alt-up", DataspaceDepthAscend, None),
        KeyBinding::new("cmd-alt-up", DataspaceDepthAscend, Some("Editor")),
        KeyBinding::new("cmd-alt-up", DataspaceDepthAscend, Some("Input")),
        KeyBinding::new("cmd-alt-down", DataspaceDepthDescend, None),
        KeyBinding::new("cmd-alt-down", DataspaceDepthDescend, Some("Editor")),
        KeyBinding::new("cmd-alt-down", DataspaceDepthDescend, Some("Input")),
        KeyBinding::new("cmd-alt-.", InsertDataspacePath, None),
        KeyBinding::new("cmd-alt-shift-.", InsertFullDataspacePath, None),
        KeyBinding::new("cmd-alt->", InsertFullDataspacePath, None),
        KeyBinding::new("cmd-alt-/", OpenActiveBreadcrumb, None),
        KeyBinding::new("cmd-alt-/", OpenActiveBreadcrumb, Some("Editor")),
        KeyBinding::new("cmd-alt-/", OpenActiveBreadcrumb, Some("Input")),
        KeyBinding::new("cmd-alt-shift-up", MoveSessionUp, None),
        KeyBinding::new("cmd-alt-shift-down", MoveSessionDown, None),
        KeyBinding::new("cmd-alt-e", EditActiveWorkspaceDoc, None),
        KeyBinding::new("cmd-alt-shift-e", EditActiveStructuredSnippet, None),
        KeyBinding::new("cmd-alt-y", ApproveWorkspaceEdit, None),
        KeyBinding::new("cmd-alt-shift-y", ApproveAllWorkspaceEdits, None),
        KeyBinding::new("cmd-alt-n", RejectWorkspaceEdit, None),
        KeyBinding::new("ctrl-alt-d", ToggleDocColumn, None),
        KeyBinding::new("ctrl-alt-d", ToggleDocColumn, Some("Editor")),
        KeyBinding::new("ctrl-alt-d", ToggleDocColumn, Some("Input")),
        KeyBinding::new("cmd-alt-shift-d", ToggleCollageLayout, None),
        KeyBinding::new("cmd-alt-f", ExpandActivePane, None),
        KeyBinding::new("cmd-alt-f", ExpandActivePane, Some("Editor")),
        KeyBinding::new("cmd-alt-f", ExpandActivePane, Some("Input")),
        KeyBinding::new("cmd-alt-w", ToggleWorkspacePanel, None),
        KeyBinding::new("cmd-alt-l", OpenLexicon, None),
        KeyBinding::new("cmd-alt-k", ToggleSkillsModal, None),
        KeyBinding::new("cmd-alt-[", PrevWorkspaceDoc, None),
        KeyBinding::new("cmd-alt-]", NextWorkspaceDoc, None),
        KeyBinding::new("cmd-alt-b", ReturnPreviousDoc, None),
        KeyBinding::new("cmd-alt-b", ReturnPreviousDoc, Some("Editor")),
        KeyBinding::new("cmd-alt-b", ReturnPreviousDoc, Some("Input")),
        KeyBinding::new("cmd-alt-shift-[", PrevDeckView, None),
        KeyBinding::new("cmd-alt-shift-{", PrevDeckView, None),
        KeyBinding::new("cmd-alt-{", PrevDeckView, None),
        KeyBinding::new("cmd-alt-shift-]", NextDeckView, None),
        KeyBinding::new("cmd-alt-shift-}", NextDeckView, None),
        KeyBinding::new("cmd-alt-}", NextDeckView, None),
        KeyBinding::new("cmd-l", ClearPrompt, None),
        KeyBinding::new("cmd-enter", SendPrompt, None),
        KeyBinding::new("cmd-shift-enter", SendDirectSearch, None),
        KeyBinding::new("cmd-.", StopGeneration, None),
        KeyBinding::new("cmd-shift-e", EditLastEntry, None),
        KeyBinding::new("cmd-shift-c", CopyLastReply, None),
        KeyBinding::new("cmd-v", InputPaste, Some("Input")),
        KeyBinding::new("cmd-shift-v", InputPaste, Some("Input")),
        KeyBinding::new("cmd-shift-k", CompactSession, None),
        KeyBinding::new("cmd-f", OpenFindBar, None),
        KeyBinding::new("cmd-shift-f", OpenGlobalSearch, None),
        KeyBinding::new("cmd-r", OpenHistorySearch, None),
        KeyBinding::new("ctrl-alt-up", HistoryPrev, None),
        KeyBinding::new("ctrl-alt-down", HistoryNext, None),
        KeyBinding::new("cmd-shift-space", OpenPredictive, None),
        KeyBinding::new("cmd-shift-space", OpenPredictive, Some("Editor")),
        KeyBinding::new("cmd-shift-space", OpenPredictive, Some("Input")),
        KeyBinding::new("alt-escape", OpenPredictive, None),
        KeyBinding::new("cmd-b", ToggleSidebar, None),
        KeyBinding::new("cmd-shift-b", ToggleTimeline, None),
        KeyBinding::new("cmd-p", OpenWorkspaceFiles, None),
        KeyBinding::new("cmd-shift-r", ToggleMarkdownMode, None),
        KeyBinding::new("cmd-shift-h", ToggleBriefMode, None),
        KeyBinding::new("cmd-shift-i", ToggleImagesMode, None),
        KeyBinding::new("cmd-shift-t", ToggleThinking, None),
        KeyBinding::new("cmd-shift-g", ToggleDiffusion, None),
        KeyBinding::new("cmd-shift-w", ToggleOnline, None),
        KeyBinding::new("cmd-shift-n", NewSession, None),
        KeyBinding::new("cmd-shift-d", DuplicateSession, None),
        KeyBinding::new("cmd-shift-backspace", DeleteSession, None),
        KeyBinding::new("cmd-shift-[", PrevSession, None),
        KeyBinding::new("cmd-shift-{", PrevSession, None),
        KeyBinding::new("cmd-{", PrevSession, None),
        KeyBinding::new("cmd-shift-]", NextSession, None),
        KeyBinding::new("cmd-shift-}", NextSession, None),
        KeyBinding::new("cmd-}", NextSession, None),
        KeyBinding::new("cmd-=", ZoomIn, None),
        KeyBinding::new("cmd-+", ZoomIn, None),
        KeyBinding::new("cmd--", ZoomOut, None),
        KeyBinding::new("cmd-0", ZoomReset, None),
        KeyBinding::new("cmd-/", ShowShortcuts, None),
        KeyBinding::new("cmd-alt-z", ToggleZenMode, None),
        KeyBinding::new("cmd-alt-z", ToggleZenMode, Some("Editor")),
        KeyBinding::new("cmd-alt-z", ToggleZenMode, Some("Input")),
        KeyBinding::new("cmd-alt-i", ToggleAiDrawer, None),
        KeyBinding::new("cmd-s", SaveWorkspaceDoc, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]);
}

/// Harvests every live keyboard shortcut from `SHORTCUTS_COLS`, `VIM_COLS`, and `LEXICON_COLS`
/// so SQLite `app_guide_fts` and `/guide` stay 100% single-source-of-truth with zero drift.
pub(crate) fn harvest_all_shortcuts() -> Vec<HarvestedShortcut> {
    let mut out = Vec::new();
    for cols in [&SHORTCUTS_COLS, &VIM_COLS, &LEXICON_COLS] {
        for col in cols {
            for &(section, rows) in *col {
                for &(combo, description) in rows {
                    out.push(HarvestedShortcut {
                        section: section.to_string(),
                        combo: format_platform_combo(combo),
                        description: description.to_string(),
                    });
                }
            }
        }
    }
    out
}
