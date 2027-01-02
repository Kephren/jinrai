use crate::*;
use gpui_kit::gpui::{Action, KeyBindingContextPredicate, Keystroke};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

pub(crate) type HelpCardSpec = (&'static str, &'static [(&'static str, &'static str)]);

/// Scope used for conflict detection & key recording rules so scoped shortcuts (Prompt Vim Normal,
/// Lexicon popover, Deck/Lightbox, Spark) check collisions strictly within their active mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum KeybindingScope {
    Global,
    Lexicon,
    VimNormal,
    Deck,
    Spark,
}

impl KeybindingScope {
    pub(crate) fn allows_single_key(self) -> bool {
        matches!(self, Self::VimNormal | Self::Deck | Self::Spark)
    }

    pub(crate) fn is_case_sensitive(self) -> bool {
        matches!(self, Self::VimNormal)
    }
}

/// Result of translating a Prompt Vim Normal/Visual keystroke through `[keybindings]` overrides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VimNormalRemap {
    /// Key is not affected by any custom Vim override — pass directly to `VimEngine`.
    PassThrough,
    /// Key was rebound from another Vim command — feed this canonical key string to `VimEngine`.
    Remapped(String),
    /// Key's original Vim command was moved elsewhere and nothing else uses it — ignore key.
    Suppressed,
    /// Key matches a customized multi-char Vim command (`]s`, `[s`, `z=`, `zg`, `gg`) directly.
    DirectEffect(VimDirectOverride),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VimDirectOverride {
    NextWritingIssue,
    PrevWritingIssue,
    QuickFixSpelling,
    LearnWordAtCursor,
    GotoTop,
}

/// Specification for a user-customizable keyboard shortcut action.
pub(crate) struct CustomizableActionSpec {
    /// Stable key stored in `[keybindings]` inside `config.toml`.
    pub(crate) id: &'static str,
    /// Short human-readable name shown in conflict hints & status messages.
    pub(crate) label: &'static str,
    /// Scope for conflict detection (`Global` vs `Lexicon`).
    pub(crate) scope: KeybindingScope,
    /// Default GPUI keystrokes on Linux & Windows.
    pub(crate) linux_win: &'static [&'static str],
    /// Default GPUI keystrokes on macOS (collision-free with macOS system & Rectangle Default `⌃⌥`).
    pub(crate) macos: &'static [&'static str],
    /// GPUI contexts (`None` = global, `Some("Editor")`, `Some("Input")`).
    pub(crate) contexts: &'static [Option<&'static str>],
    /// Factory returning a boxed GPUI `Action` for dynamic `KeyBinding::load` (`None` for
    /// capture-matched scoped chords like Lexicon register/expand).
    pub(crate) action: Option<fn() -> Box<dyn Action>>,
}

const CTX_GLOBAL: &[Option<&str>] = &[None];
const CTX_INPUT: &[Option<&str>] = &[Some("Input")];
const CTX_ALL_INPUTS: &[Option<&str>] = &[None, Some("Editor"), Some("Input"), Some("TextView")];

macro_rules! action_spec {
    ($id:expr, $label:expr, $act:expr, $lw:expr, $mac:expr, $ctxs:expr) => {
        CustomizableActionSpec {
            id: $id,
            label: $label,
            scope: KeybindingScope::Global,
            linux_win: $lw,
            macos: $mac,
            contexts: $ctxs,
            action: Some(|| Box::new($act)),
        }
    };
}

macro_rules! scoped_spec {
    ($id:expr, $label:expr, $scope:expr, $lw:expr, $mac:expr) => {
        CustomizableActionSpec {
            id: $id,
            label: $label,
            scope: $scope,
            linux_win: $lw,
            macos: $mac,
            contexts: &[],
            action: None,
        }
    };
}

/// Complete registry of user-customizable Jinr.ai shortcuts.
/// Any action overridden in `config.toml` (`[keybindings]`) replaces its default keystroke live
/// (freeing the old keystroke immediately) and updates the `Ctrl+/` Shortcuts modal in real time.
pub(crate) const CUSTOMIZABLE_ACTIONS: &[CustomizableActionSpec] = &[
    // Prompt, Send & History
    action_spec!("send_prompt", "Send prompt / Commit", SendPrompt, &["ctrl-enter"], &["cmd-enter", "ctrl-enter"], CTX_GLOBAL),
    action_spec!("send_direct_search", "Direct web search", SendDirectSearch, &["ctrl-shift-enter"], &["cmd-shift-enter", "ctrl-shift-enter"], CTX_GLOBAL),
    action_spec!("send_direct_comfy", "Direct ComfyUI render / Lexicon Smart Lookup", SendDirectComfy, &["alt-enter"], &["alt-enter"], CTX_GLOBAL),
    action_spec!("render_latest_prompt", "Render latest snippet", RenderLatestPrompt, &["alt-shift-enter"], &["alt-shift-enter"], CTX_GLOBAL),
    action_spec!("stop_generation", "Stop generation", StopGeneration, &["ctrl-."], &["cmd-.", "ctrl-."], CTX_ALL_INPUTS),
    action_spec!("close_overlay_alt", "Close overlay / Vim Normal (alias)", CloseOverlay, &["ctrl-["], &["ctrl-["], CTX_ALL_INPUTS),
    action_spec!("clear_prompt", "Clear prompt", ClearPrompt, &["ctrl-l"], &["cmd-l", "ctrl-l"], CTX_GLOBAL),
    action_spec!("delete_word_backward", "Delete previous word", DeleteWordBackward, &["ctrl-w"], &["ctrl-w"], CTX_GLOBAL),
    action_spec!("delete_line_start", "Delete to start of line", DeleteLineStart, &["ctrl-u"], &["ctrl-u"], CTX_GLOBAL),
    action_spec!("open_history_search", "History search", OpenHistorySearch, &["ctrl-r"], &["cmd-r", "ctrl-r"], CTX_GLOBAL),
    action_spec!("history_prev", "Previous prompt history", HistoryPrev, &["ctrl-up"], &["ctrl-shift-p", "ctrl-up"], CTX_GLOBAL),
    action_spec!("history_next", "Next prompt history", HistoryNext, &["ctrl-down"], &["ctrl-shift-n", "ctrl-down"], CTX_GLOBAL),
    action_spec!("open_predictive", "Autocomplete & Quick-Fix", OpenPredictive, &["ctrl-space"], &["cmd-shift-space", "ctrl-space", "alt-escape"], CTX_ALL_INPUTS),
    action_spec!("next_writing_issue", "Next spelling/grammar note (Triage)", NextWritingIssue, &["f8"], &["f8"], CTX_GLOBAL),
    action_spec!("prev_writing_issue", "Previous spelling/grammar note", PrevWritingIssue, &["shift-f8"], &["shift-f8"], CTX_GLOBAL),
    action_spec!("popup_nav_down", "Next item in popup / search", PopupNavDown, &["ctrl-j"], &["ctrl-j"], CTX_ALL_INPUTS),
    action_spec!("popup_nav_up", "Command Palette (idle) / Prev item in popup", PopupNavUp, &["ctrl-k"], &["cmd-k", "ctrl-k"], CTX_ALL_INPUTS),
    action_spec!("paste_input", "Paste into Prompt / input", InputPaste, &["ctrl-shift-v"], &["cmd-v", "cmd-shift-v"], CTX_INPUT),
    action_spec!("undo_input", "Undo in Prompt / input", InputUndo, &["ctrl-z"], &["cmd-z"], CTX_INPUT),
    action_spec!("redo_input", "Redo in Prompt / input", InputRedo, &["ctrl-shift-z", "ctrl-y"], &["cmd-shift-z"], CTX_INPUT),
    // Focus, Zoom & App
    action_spec!("toggle_zen_mode", "Toggle Focus / Zen Mode", ToggleZenMode, &["ctrl-alt-z", "f11"], &["cmd-alt-z"], CTX_ALL_INPUTS),
    action_spec!("toggle_kobo_mode", "Toggle Kōbō Media Mode", ToggleKoboMode, &["ctrl-alt-k"], &["ctrl-alt-k"], CTX_ALL_INPUTS),
    action_spec!("save_workspace_doc", "Save active file", SaveWorkspaceDoc, &["ctrl-s"], &["cmd-s", "ctrl-s"], CTX_GLOBAL),
    action_spec!("zoom_in", "Zoom in", ZoomIn, &["ctrl-=", "ctrl-+"], &["cmd-=", "cmd-+", "ctrl-="], CTX_GLOBAL),
    action_spec!("zoom_out", "Zoom out", ZoomOut, &["ctrl--"], &["cmd--", "ctrl--"], CTX_GLOBAL),
    action_spec!("zoom_reset", "Reset zoom", ZoomReset, &["ctrl-0"], &["cmd-0", "ctrl-0"], CTX_GLOBAL),
    action_spec!("cycle_help", "Open & cycle Help", CycleHelp, &["f1"], &["f1"], CTX_GLOBAL),
    action_spec!("show_shortcuts", "Keyboard Shortcuts cheatsheet", ShowShortcuts, &["ctrl-/"], &["cmd-/", "ctrl-/"], CTX_GLOBAL),
    action_spec!("focus_next_region", "Cycle UI regions forward", FocusNextRegion, &["ctrl-tab", "f6"], &["ctrl-tab", "f6"], CTX_ALL_INPUTS),
    action_spec!("focus_prev_region", "Cycle UI regions backward", FocusPrevRegion, &["ctrl-shift-tab", "shift-f6"], &["ctrl-shift-tab", "shift-f6"], CTX_ALL_INPUTS),
    action_spec!("quit", "Quit Jinr.ai", Quit, &["ctrl-q"], &["cmd-q", "ctrl-q"], CTX_GLOBAL),
    // Search, Sessions & Toggles
    action_spec!("open_find_bar", "Find in current session", OpenFindBar, &["ctrl-f"], &["cmd-f", "ctrl-f"], CTX_ALL_INPUTS),
    action_spec!("open_global_search", "Global Search", OpenGlobalSearch, &["ctrl-shift-f"], &["cmd-shift-f", "ctrl-shift-f"], CTX_ALL_INPUTS),
    action_spec!("toggle_sidebar", "Toggle Sessions sidebar", ToggleSidebar, &["ctrl-b"], &["cmd-b", "ctrl-b"], CTX_ALL_INPUTS),
    action_spec!("toggle_timeline", "Toggle Timeline strip", ToggleTimeline, &["ctrl-shift-b"], &["cmd-shift-b", "ctrl-shift-b"], CTX_GLOBAL),
    action_spec!("new_session", "New session", NewSession, &["ctrl-shift-n"], &["cmd-shift-n"], CTX_GLOBAL),
    action_spec!("duplicate_session", "Duplicate session", DuplicateSession, &["ctrl-shift-d"], &["cmd-shift-d"], CTX_GLOBAL),
    action_spec!("delete_session", "Delete session", DeleteSession, &["ctrl-shift-backspace"], &["cmd-shift-backspace", "ctrl-shift-backspace"], CTX_GLOBAL),
    action_spec!("rename_session", "Rename session", RenameSession, &["f2"], &["f2"], CTX_GLOBAL),
    action_spec!("prev_session", "Previous session", PrevSession, &["ctrl-shift-[", "ctrl-shift-{", "ctrl-{", "ctrl-pageup"], &["cmd-shift-[", "cmd-shift-{", "cmd-{", "ctrl-pageup"], CTX_GLOBAL),
    action_spec!("next_session", "Next session", NextSession, &["ctrl-shift-]", "ctrl-shift-}", "ctrl-}", "ctrl-pagedown"], &["cmd-shift-]", "cmd-shift-}", "cmd-}", "ctrl-pagedown"], CTX_GLOBAL),
    action_spec!("move_session_up", "Move session up", MoveSessionUp, &["alt-shift-up"], &["cmd-alt-shift-up"], CTX_ALL_INPUTS),
    action_spec!("move_session_down", "Move session down", MoveSessionDown, &["alt-shift-down"], &["cmd-alt-shift-down"], CTX_ALL_INPUTS),
    action_spec!("toggle_theme_mode", "Toggle Dark / Light theme", ToggleThemeMode, &["ctrl-shift-l"], &["ctrl-shift-l"], CTX_GLOBAL),
    action_spec!("toggle_markdown_mode", "Toggle Formatted / Raw Markdown", ToggleMarkdownMode, &["ctrl-shift-r"], &["cmd-shift-r", "ctrl-shift-r"], CTX_GLOBAL),
    action_spec!("toggle_brief_mode", "Toggle Brief Mode", ToggleBriefMode, &["ctrl-shift-h"], &["cmd-shift-h", "ctrl-shift-h"], CTX_GLOBAL),
    action_spec!("toggle_images_mode", "Toggle Inline Images", ToggleImagesMode, &["ctrl-shift-i"], &["cmd-shift-i", "ctrl-shift-i"], CTX_GLOBAL),
    action_spec!("toggle_thinking", "Toggle Thinking", ToggleThinking, &["ctrl-shift-t"], &["cmd-shift-t", "ctrl-shift-t"], CTX_GLOBAL),
    action_spec!("toggle_diffusion", "Toggle Diffusion", ToggleDiffusion, &["ctrl-shift-g"], &["cmd-shift-g", "ctrl-shift-g"], CTX_GLOBAL),
    action_spec!("toggle_online", "Toggle Search (/search-web)", ToggleOnline, &["ctrl-shift-w"], &["cmd-shift-w", "ctrl-shift-w"], CTX_GLOBAL),
    // Results & Context
    action_spec!("edit_last_entry", "Edit last prompt", EditLastEntry, &["ctrl-shift-e"], &["cmd-shift-e", "ctrl-shift-e"], CTX_GLOBAL),
    action_spec!("copy_last_reply", "Copy last reply", CopyLastReply, &["ctrl-shift-c"], &["cmd-shift-c", "ctrl-shift-c"], CTX_GLOBAL),
    action_spec!("yank_last_reply", "Yank last reply into prompt", YankLastReply, &["ctrl-shift-y"], &["ctrl-shift-y"], CTX_GLOBAL),
    action_spec!("pull_last_result", "Pull last result into prompt", PullLastResult, &["ctrl-shift-up"], &["ctrl-shift-up"], CTX_GLOBAL),
    action_spec!("jump_results_bottom", "Jump to bottom of results", JumpResultsBottom, &["ctrl-shift-down"], &["ctrl-shift-down"], CTX_GLOBAL),
    action_spec!("compact_session", "Compact conversation", CompactSession, &["ctrl-shift-k"], &["cmd-shift-k", "ctrl-shift-k"], CTX_GLOBAL),
    // Model Bar, Kōbō & Modals
    action_spec!("toggle_config_bar_mode", "Swap Chat / Kōbō bar", ToggleConfigBarMode, &["alt-x"], &["cmd-alt-x"], CTX_ALL_INPUTS),
    action_spec!("toggle_negative_prompt", "Negative Prompt popover", ToggleNegativePromptPopover, &["alt-shift-n"], &["cmd-alt-shift-n"], CTX_ALL_INPUTS),
    action_spec!("focus_api_input", "Providers modal (Chat)", FocusApiInput, &["alt-a"], &["cmd-alt-a"], CTX_GLOBAL),
    action_spec!("toggle_comfy_modal", "Providers modal (Kōbō / ComfyUI)", ToggleComfyModal, &["alt-g"], &["cmd-alt-g"], CTX_GLOBAL),
    action_spec!("focus_model_select", "Model dropdown", FocusModelSelect, &["alt-m"], &["cmd-alt-m"], CTX_GLOBAL),
    action_spec!("preload_model", "Preload model into VRAM", PreloadModel, &["alt-p"], &["cmd-alt-p"], CTX_GLOBAL),
    action_spec!("refresh_models", "Refresh models & VRAM", RefreshModels, &["f5"], &["f5"], CTX_GLOBAL),
    action_spec!("focus_session_select", "Session picker", FocusSessionSelect, &["alt-s"], &["cmd-alt-s"], CTX_GLOBAL),
    action_spec!("cycle_ctx", "Cycle Context Window", CycleCtx, &["alt-c"], &["cmd-alt-c"], CTX_GLOBAL),
    action_spec!("reset_ctx", "Reset Context Window", ResetCtx, &["alt-shift-c"], &["cmd-alt-shift-c"], CTX_GLOBAL),
    action_spec!("cycle_temp", "Cycle Temperature", CycleTemp, &["alt-t"], &["cmd-alt-t"], CTX_GLOBAL),
    action_spec!("reset_temp", "Reset Temperature", ResetTemp, &["alt-shift-t"], &["cmd-alt-shift-t"], CTX_GLOBAL),
    action_spec!("cycle_repeat", "Cycle Repeat Penalty", CycleRepeat, &["alt-r"], &["cmd-alt-r"], CTX_GLOBAL),
    action_spec!("reset_repeat", "Reset Repeat Penalty", ResetRepeat, &["alt-shift-r"], &["cmd-alt-shift-r"], CTX_GLOBAL),
    action_spec!("toggle_skills_modal", "Skills Manager", ToggleSkillsModal, &["alt-k"], &["cmd-alt-k"], CTX_GLOBAL),
    action_spec!("open_lexicon", "Lexicon Dictionary & Thesaurus", OpenLexicon, &["alt-l"], &["cmd-alt-l"], CTX_GLOBAL),
    action_spec!("toggle_smart_popup", "Smart Companion / Command Popup", ToggleAiDrawer, &["alt-i"], &["cmd-alt-i"], CTX_GLOBAL),
    action_spec!("toggle_vim_mode", "Toggle Prompt Vim mode", ToggleVimMode, &["alt-shift-v"], &["ctrl-shift-v"], CTX_ALL_INPUTS),
    action_spec!("toggle_spellcheck", "Toggle Spellcheck", ToggleSpellcheck, &["alt-shift-s"], &["cmd-alt-shift-s"], CTX_GLOBAL),
    action_spec!("toggle_grammar", "Toggle Quiet Grammar", ToggleGrammar, &["alt-shift-g"], &["cmd-alt-shift-g"], CTX_GLOBAL),
    action_spec!("cycle_grammar_mode", "Cycle Grammar strictness", CycleGrammarMode, &["alt-shift-m"], &["cmd-alt-shift-m"], CTX_GLOBAL),
    // Workspace, Panels & 2D Dataspace
    action_spec!("toggle_doc_panel", "Toggle Document panel", ToggleDocColumn, &["alt-d"], &["ctrl-shift-d"], CTX_ALL_INPUTS),
    action_spec!("toggle_collage_layout", "Toggle Collage layout", ToggleCollageLayout, &["alt-shift-d"], &["cmd-alt-shift-d"], CTX_GLOBAL),
    action_spec!("expand_active_pane", "Expand / Restore active pane", ExpandActivePane, &["alt-f"], &["cmd-alt-f"], CTX_ALL_INPUTS),
    action_spec!("prev_workspace_doc", "Previous Workspace doc", PrevWorkspaceDoc, &["alt-["], &["cmd-alt-["], CTX_GLOBAL),
    action_spec!("next_workspace_doc", "Next Workspace doc", NextWorkspaceDoc, &["alt-]"], &["cmd-alt-]"], CTX_GLOBAL),
    action_spec!("return_previous_doc", "Return to previous Document", ReturnPreviousDoc, &["alt-b"], &["cmd-alt-b"], CTX_ALL_INPUTS),
    action_spec!("prev_deck_view", "Previous Deck view", PrevDeckView, &["alt-shift-[", "alt-shift-{", "alt-{"], &["cmd-alt-shift-[", "cmd-alt-shift-{", "cmd-alt-{"], CTX_GLOBAL),
    action_spec!("next_deck_view", "Next Deck view", NextDeckView, &["alt-shift-]", "alt-shift-}", "alt-}"], &["cmd-alt-shift-]", "cmd-alt-shift-}", "cmd-alt-}"], CTX_GLOBAL),
    action_spec!("toggle_workspace_panel", "Workspace Manager modal", ToggleWorkspacePanel, &["alt-w"], &["cmd-alt-w"], CTX_GLOBAL),
    action_spec!("open_workspace_files", "Workspace file switcher", OpenWorkspaceFiles, &["ctrl-p"], &["cmd-p", "ctrl-p"], CTX_GLOBAL),
    action_spec!("open_zen_reference_picker", "Zen Reference doc picker", OpenZenReferencePicker, &["alt-shift-p"], &["cmd-alt-shift-p"], CTX_GLOBAL),
    action_spec!("edit_active_doc", "Edit active Workspace doc", EditActiveWorkspaceDoc, &["alt-e"], &["cmd-alt-e"], CTX_GLOBAL),
    action_spec!("yank_focused_slice", "Yank focused Dataspace slice", EditActiveStructuredSnippet, &["alt-shift-e"], &["cmd-alt-shift-e"], CTX_GLOBAL),
    action_spec!("dataspace_breadth_prev", "Dataspace Breadth: prev sibling", DataspaceBreadthPrev, &["alt-left"], &["cmd-alt-left"], CTX_ALL_INPUTS),
    action_spec!("dataspace_breadth_next", "Dataspace Breadth: next sibling", DataspaceBreadthNext, &["alt-right"], &["cmd-alt-right"], CTX_ALL_INPUTS),
    action_spec!("dataspace_depth_ascend", "Dataspace Depth: ascend", DataspaceDepthAscend, &["alt-up"], &["cmd-alt-up"], CTX_ALL_INPUTS),
    action_spec!("dataspace_depth_descend", "Dataspace Depth: descend", DataspaceDepthDescend, &["alt-down"], &["cmd-alt-down"], CTX_ALL_INPUTS),
    action_spec!("open_active_breadcrumb", "Open active breadcrumb dropdown", OpenActiveBreadcrumb, &["alt-/"], &["cmd-alt-/"], CTX_ALL_INPUTS),
    action_spec!("insert_dataspace_path", "Insert focused Dataspace node", InsertDataspacePath, &["alt-."], &["cmd-alt-."], CTX_GLOBAL),
    action_spec!("insert_full_dataspace_path", "Insert full file::node address", InsertFullDataspacePath, &["alt-shift-.", "alt->"], &["cmd-alt-shift-.", "cmd-alt->"], CTX_GLOBAL),
    action_spec!("approve_workspace_edit", "Approve Workspace diff", ApproveWorkspaceEdit, &["alt-y"], &["cmd-alt-y"], CTX_GLOBAL),
    action_spec!("approve_all_workspace_edits", "Approve all Workspace diffs", ApproveAllWorkspaceEdits, &["alt-shift-y"], &["cmd-alt-shift-y"], CTX_GLOBAL),
    action_spec!("reject_workspace_edit", "Reject Workspace diff", RejectWorkspaceEdit, &["alt-n"], &["cmd-alt-n"], CTX_GLOBAL),
    // Lexicon-scoped chords (only active inside Alt+L Lexicon popover)
    scoped_spec!("lexicon_cycle_register", "Lexicon: Cycle Register", KeybindingScope::Lexicon, &["alt-r"], &["cmd-alt-r"]),
    scoped_spec!("lexicon_expand_defs", "Lexicon: Expand / collapse definitions", KeybindingScope::Lexicon, &["ctrl-e"], &["cmd-e", "ctrl-e"]),
    scoped_spec!("lexicon_back", "Lexicon: Lookup history back", KeybindingScope::Lexicon, &["alt-left"], &["cmd-alt-left"]),
    // Prompt Vim Normal / Visual shortcuts (case-sensitive single keys or chords)
    scoped_spec!("vim_insert_before", "Vim: Insert before cursor", KeybindingScope::VimNormal, &["i"], &["i"]),
    scoped_spec!("vim_append_after", "Vim: Append after cursor", KeybindingScope::VimNormal, &["a"], &["a"]),
    scoped_spec!("vim_insert_line_start", "Vim: Insert at line start", KeybindingScope::VimNormal, &["I"], &["I"]),
    scoped_spec!("vim_append_line_end", "Vim: Append at line end", KeybindingScope::VimNormal, &["A"], &["A"]),
    scoped_spec!("vim_open_below", "Vim: Open line below", KeybindingScope::VimNormal, &["o"], &["o"]),
    scoped_spec!("vim_open_above", "Vim: Open line above", KeybindingScope::VimNormal, &["O"], &["O"]),
    scoped_spec!("vim_substitute_char", "Vim: Substitute char", KeybindingScope::VimNormal, &["s"], &["s"]),
    scoped_spec!("vim_change_whole_line", "Vim: Change whole line", KeybindingScope::VimNormal, &["S"], &["S"]),
    scoped_spec!("vim_visual_char", "Vim: Visual selection", KeybindingScope::VimNormal, &["v"], &["v"]),
    scoped_spec!("vim_visual_line", "Vim: Visual line selection", KeybindingScope::VimNormal, &["V"], &["V"]),
    scoped_spec!("vim_ex_command", "Vim: Open Ex command bar", KeybindingScope::VimNormal, &[":"], &[":"]),
    scoped_spec!("vim_lookup_lexicon", "Vim: Lookup word in Lexicon", KeybindingScope::VimNormal, &["K"], &["K"]),
    scoped_spec!("vim_next_issue", "Vim: Next spelling/grammar note", KeybindingScope::VimNormal, &["]s"], &["]s"]),
    scoped_spec!("vim_prev_issue", "Vim: Previous spelling/grammar note", KeybindingScope::VimNormal, &["[s"], &["[s"]),
    scoped_spec!("vim_quick_fix", "Vim: Quick-fix spelling/grammar", KeybindingScope::VimNormal, &["z="], &["z="]),
    scoped_spec!("vim_learn_word", "Vim: Learn word at cursor", KeybindingScope::VimNormal, &["zg"], &["zg"]),
    scoped_spec!("vim_show_help", "Vim: Open Vim reference", KeybindingScope::VimNormal, &["?"], &["?"]),
    scoped_spec!("vim_move_left", "Vim: Move left", KeybindingScope::VimNormal, &["h"], &["h"]),
    scoped_spec!("vim_move_down", "Vim: Move down", KeybindingScope::VimNormal, &["j"], &["j"]),
    scoped_spec!("vim_move_up", "Vim: Move up", KeybindingScope::VimNormal, &["k"], &["k"]),
    scoped_spec!("vim_move_right", "Vim: Move right", KeybindingScope::VimNormal, &["l"], &["l"]),
    scoped_spec!("vim_word_next", "Vim: Next word start", KeybindingScope::VimNormal, &["w"], &["w"]),
    scoped_spec!("vim_word_prev", "Vim: Previous word start", KeybindingScope::VimNormal, &["b"], &["b"]),
    scoped_spec!("vim_word_end", "Vim: End of word", KeybindingScope::VimNormal, &["e"], &["e"]),
    scoped_spec!("vim_big_word_next", "Vim: Next WORD", KeybindingScope::VimNormal, &["W"], &["W"]),
    scoped_spec!("vim_big_word_prev", "Vim: Previous WORD", KeybindingScope::VimNormal, &["B"], &["B"]),
    scoped_spec!("vim_big_word_end", "Vim: End of WORD", KeybindingScope::VimNormal, &["E"], &["E"]),
    scoped_spec!("vim_line_start", "Vim: Start of line", KeybindingScope::VimNormal, &["0"], &["0"]),
    scoped_spec!("vim_line_first_nonblank", "Vim: First non-blank of line", KeybindingScope::VimNormal, &["^"], &["^"]),
    scoped_spec!("vim_line_end", "Vim: End of line", KeybindingScope::VimNormal, &["$"], &["$"]),
    scoped_spec!("vim_goto_top", "Vim: Top of prompt", KeybindingScope::VimNormal, &["gg"], &["gg"]),
    scoped_spec!("vim_goto_bottom", "Vim: Bottom of prompt", KeybindingScope::VimNormal, &["G"], &["G"]),
    scoped_spec!("vim_para_prev", "Vim: Previous paragraph", KeybindingScope::VimNormal, &["{"], &["{"]),
    scoped_spec!("vim_para_next", "Vim: Next paragraph", KeybindingScope::VimNormal, &["}"], &["}"]),
    scoped_spec!("vim_match_bracket", "Vim: Matching bracket", KeybindingScope::VimNormal, &["%"], &["%"]),
    scoped_spec!("vim_find_char", "Vim: Find char forward", KeybindingScope::VimNormal, &["f"], &["f"]),
    scoped_spec!("vim_till_char", "Vim: Till char forward", KeybindingScope::VimNormal, &["t"], &["t"]),
    scoped_spec!("vim_delete_char", "Vim: Delete char under cursor", KeybindingScope::VimNormal, &["x"], &["x"]),
    scoped_spec!("vim_replace_char", "Vim: Replace single char", KeybindingScope::VimNormal, &["r"], &["r"]),
    scoped_spec!("vim_delete_op", "Vim: Delete operator / line (dd)", KeybindingScope::VimNormal, &["d"], &["d"]),
    scoped_spec!("vim_delete_to_eol", "Vim: Delete to end of line", KeybindingScope::VimNormal, &["D"], &["D"]),
    scoped_spec!("vim_change_op", "Vim: Change operator / line (cc)", KeybindingScope::VimNormal, &["c"], &["c"]),
    scoped_spec!("vim_change_to_eol", "Vim: Change to end of line", KeybindingScope::VimNormal, &["C"], &["C"]),
    scoped_spec!("vim_yank_op", "Vim: Yank operator / line (yy)", KeybindingScope::VimNormal, &["y"], &["y"]),
    scoped_spec!("vim_paste_after", "Vim: Paste after cursor", KeybindingScope::VimNormal, &["p"], &["p"]),
    scoped_spec!("vim_paste_before", "Vim: Paste before cursor", KeybindingScope::VimNormal, &["P"], &["P"]),
    scoped_spec!("vim_undo", "Vim: Undo", KeybindingScope::VimNormal, &["u"], &["u"]),
    scoped_spec!("vim_redo", "Vim: Redo", KeybindingScope::VimNormal, &["U"], &["U"]),
    // Creative Deck & Lightbox keys (when Deck or Lightbox is focused)
    scoped_spec!("deck_prev", "Deck / Lightbox: Previous render", KeybindingScope::Deck, &["left", "h"], &["left", "h"]),
    scoped_spec!("deck_next", "Deck / Lightbox: Next render", KeybindingScope::Deck, &["right", "l"], &["right", "l"]),
    scoped_spec!("deck_lightbox", "Deck: Open Lightbox", KeybindingScope::Deck, &["enter", "space"], &["enter", "space"]),
    scoped_spec!("deck_inspect", "Deck / Lightbox: Inspect", KeybindingScope::Deck, &["i"], &["i"]),
    scoped_spec!("deck_favorite", "Deck / Lightbox: Favorite", KeybindingScope::Deck, &["f", "s"], &["f", "s"]),
    scoped_spec!("deck_yank", "Deck / Lightbox: Yank prompt", KeybindingScope::Deck, &["y"], &["y"]),
    scoped_spec!("deck_set_active", "Deck / Lightbox: Set Active prompt", KeybindingScope::Deck, &["p"], &["p"]),
    scoped_spec!("deck_copy_image", "Deck / Lightbox: Copy image", KeybindingScope::Deck, &["c"], &["c"]),
    scoped_spec!("deck_rerender", "Deck: Re-render", KeybindingScope::Deck, &["r"], &["r"]),
    scoped_spec!("deck_compare_a", "Deck: Assign Compare A", KeybindingScope::Deck, &["a"], &["a"]),
    scoped_spec!("deck_compare_b", "Deck: Assign Compare B", KeybindingScope::Deck, &["b"], &["b"]),
    scoped_spec!("deck_compare_swap", "Deck: Swap Compare A ↔ B", KeybindingScope::Deck, &["x"], &["x"]),
    scoped_spec!("deck_trash", "Deck: Move to Trash / Restore", KeybindingScope::Deck, &["delete"], &["delete"]),
    scoped_spec!("deck_zoom_in", "Deck / Lightbox: Zoom in", KeybindingScope::Deck, &["=", "+"], &["=", "+"]),
    scoped_spec!("deck_zoom_out", "Deck / Lightbox: Zoom out", KeybindingScope::Deck, &["-"], &["-"]),
    scoped_spec!("deck_zoom_fit", "Deck / Lightbox: Fit zoom", KeybindingScope::Deck, &["0"], &["0"]),
    // Spark board keys (when Spark view is focused)
    scoped_spec!("spark_reroll", "Spark: Reroll unpinned cards", KeybindingScope::Spark, &["r"], &["r"]),
    scoped_spec!("spark_yank", "Spark: Yank selected cards", KeybindingScope::Spark, &["y"], &["y"]),
    scoped_spec!("spark_pin_1", "Spark: Pin / unpin card 1", KeybindingScope::Spark, &["1"], &["1"]),
    scoped_spec!("spark_pin_2", "Spark: Pin / unpin card 2", KeybindingScope::Spark, &["2"], &["2"]),
    scoped_spec!("spark_pin_3", "Spark: Pin / unpin card 3", KeybindingScope::Spark, &["3"], &["3"]),
    scoped_spec!("spark_pin_4", "Spark: Pin / unpin card 4", KeybindingScope::Spark, &["4"], &["4"]),
];

pub(crate) fn find_customizable_action(id: &str) -> Option<&'static CustomizableActionSpec> {
    CUSTOMIZABLE_ACTIONS.iter().find(|s| s.id == id)
}

/// Maps a canonical `SHORTCUTS_COLS` combo string to its bindable action ID(s) so rows in the
/// `Ctrl+/` Shortcuts modal can be clicked directly to rebind live.
pub(crate) fn action_ids_for_shortcut_row(combo: &str) -> &'static [&'static str] {
    match combo {
        "Ctrl + Enter" => &["send_prompt"],
        "Ctrl + Shift + Enter" => &["send_direct_search"],
        "Alt + Enter" => &["send_direct_comfy"],
        "Alt + Shift + Enter" => &["render_latest_prompt"],
        "Ctrl + ." => &["stop_generation"],
        "Ctrl + [" => &["close_overlay_alt"],
        "Ctrl + L" => &["clear_prompt"],
        "Ctrl + W" => &["delete_word_backward"],
        "Ctrl + U" => &["delete_line_start"],
        "Ctrl + R" => &["open_history_search"],
        "Ctrl + ↑ / ↓" => &["history_prev", "history_next"],
        "Ctrl + Space" => &["open_predictive"],
        "F8 / Shift + F8" => &["next_writing_issue", "prev_writing_issue"],
        "Ctrl + J / K" => &["popup_nav_down", "popup_nav_up"],
        "Ctrl + Shift + V" => &["paste_input"],
        "Ctrl + Z" => &["undo_input"],
        "Ctrl + Shift + Z / Ctrl + Y" => &["redo_input"],
        "Ctrl + Alt + Z" => &["toggle_zen_mode"],
        "Ctrl + Alt + K" => &["toggle_kobo_mode"],
        "Ctrl + S" => &["save_workspace_doc"],
        "Ctrl + = / - / 0" => &["zoom_in", "zoom_out", "zoom_reset"],
        "F1" => &["cycle_help"],
        "Ctrl + /" => &["show_shortcuts"],
        "Ctrl + Tab / F6" => &["focus_next_region", "focus_prev_region"],
        "Ctrl + Q" => &["quit"],
        "Ctrl + F" => &["open_find_bar"],
        "Ctrl + Shift + F" => &["open_global_search"],
        "Ctrl + B" => &["toggle_sidebar"],
        "Ctrl + Shift + B" => &["toggle_timeline"],
        "Ctrl + Shift + N" => &["new_session"],
        "Ctrl + Shift + D" => &["duplicate_session"],
        "Ctrl + Shift + Backspace" => &["delete_session"],
        "F2" => &["rename_session"],
        "Ctrl + Shift + [ / ]" => &["prev_session", "next_session"],
        "Alt + Shift + ↑ / ↓" => &["move_session_up", "move_session_down"],
        "Ctrl + Shift + L" => &["toggle_theme_mode"],
        "Ctrl + Shift + R" => &["toggle_markdown_mode"],
        "Ctrl + Shift + H" => &["toggle_brief_mode"],
        "Ctrl + Shift + I" => &["toggle_images_mode"],
        "Ctrl + Shift + T" => &["toggle_thinking"],
        "Ctrl + Shift + G" => &["toggle_diffusion"],
        "Ctrl + Shift + W" => &["toggle_online"],
        "Ctrl + Shift + E" => &["edit_last_entry"],
        "Ctrl + Shift + C" => &["copy_last_reply"],
        "Ctrl + Shift + Y" => &["yank_last_reply"],
        "Ctrl + Shift + ↑" => &["pull_last_result"],
        "Ctrl + Shift + ↓" => &["jump_results_bottom"],
        "Ctrl + Shift + K" => &["compact_session"],
        "Alt + X" => &["toggle_config_bar_mode"],
        "Alt + Shift + N" => &["toggle_negative_prompt"],
        "Alt + A" => &["focus_api_input"],
        "Alt + G" => &["toggle_comfy_modal"],
        "Alt + M" => &["focus_model_select"],
        "Alt + P" => &["preload_model"],
        "F5" => &["refresh_models"],
        "Alt + S" => &["focus_session_select"],
        "Alt + C / Alt + Shift + C" => &["cycle_ctx", "reset_ctx"],
        "Alt + T / Alt + Shift + T" => &["cycle_temp", "reset_temp"],
        "Alt + R / Alt + Shift + R" => &["cycle_repeat", "reset_repeat"],
        "Alt + K" => &["toggle_skills_modal"],
        "Alt + L" => &["open_lexicon"],
        "Alt + I" => &["toggle_smart_popup"],
        "Alt + Shift + V" => &["toggle_vim_mode"],
        "Alt + Shift + S" => &["toggle_spellcheck"],
        "Alt + Shift + G" => &["toggle_grammar"],
        "Alt + Shift + M" => &["cycle_grammar_mode"],
        "Alt + D" => &["toggle_doc_panel"],
        "Alt + Shift + D" => &["toggle_collage_layout"],
        "Alt + F" => &["expand_active_pane"],
        "Alt + [ / ]" => &["prev_workspace_doc", "next_workspace_doc"],
        "Alt + B" => &["return_previous_doc"],
        "Alt + Shift + [ / ]" => &["prev_deck_view", "next_deck_view"],
        "Alt + W" => &["toggle_workspace_panel"],
        "Ctrl + P" => &["open_workspace_files"],
        "Alt + Shift + P" => &["open_zen_reference_picker"],
        "Alt + E" => &["edit_active_doc"],
        "Alt + Shift + E" => &["yank_focused_slice"],
        "Alt + ← / →" => &["dataspace_breadth_prev", "dataspace_breadth_next"],
        "Alt + ↑ / ↓" => &["dataspace_depth_ascend", "dataspace_depth_descend"],
        "Alt + /" => &["open_active_breadcrumb"],
        "Alt + . / Alt + Shift + ." => &["insert_dataspace_path", "insert_full_dataspace_path"],
        "Alt + Y / Alt + Shift + Y" => &["approve_workspace_edit", "approve_all_workspace_edits"],
        "Alt + N" => &["reject_workspace_edit"],
        _ => &[],
    }
}

/// Maps a canonical `VIM_COLS` combo string to its bindable action ID(s) so EVERY Prompt Vim
/// shortcut (single-key Normal/Visual commands AND chords) can be rebound live in `F1` / `Ctrl+/`.
pub(crate) fn action_ids_for_vim_row(combo: &str) -> &'static [&'static str] {
    match combo {
        "Ctrl + [" => &["close_overlay_alt"],
        "Ctrl + W" => &["delete_word_backward"],
        "Ctrl + U" => &["delete_line_start"],
        "Ctrl + R" => &["open_history_search"],
        "Ctrl + Enter" => &["send_prompt"],
        "i" => &["vim_insert_before"],
        "a" => &["vim_append_after"],
        "I" => &["vim_insert_line_start"],
        "A" => &["vim_append_line_end"],
        "o" => &["vim_open_below"],
        "O" => &["vim_open_above"],
        "s" => &["vim_substitute_char"],
        "S" => &["vim_change_whole_line"],
        "v" => &["vim_visual_char"],
        "V" => &["vim_visual_line"],
        ":" => &["vim_ex_command"],
        "K" => &["vim_lookup_lexicon"],
        "]s / [s" => &["vim_next_issue", "vim_prev_issue"],
        "z= / zg" => &["vim_quick_fix", "vim_learn_word"],
        "?" => &["vim_show_help"],
        "h" => &["vim_move_left"],
        "j" => &["vim_move_down"],
        "k" => &["vim_move_up"],
        "l" => &["vim_move_right"],
        "w" => &["vim_word_next"],
        "b" => &["vim_word_prev"],
        "e" => &["vim_word_end"],
        "W" => &["vim_big_word_next"],
        "B" => &["vim_big_word_prev"],
        "E" => &["vim_big_word_end"],
        "0" => &["vim_line_start"],
        "^" => &["vim_line_first_nonblank"],
        "$" => &["vim_line_end"],
        "gg" => &["vim_goto_top"],
        "G" => &["vim_goto_bottom"],
        "{" => &["vim_para_prev"],
        "}" => &["vim_para_next"],
        "%" => &["vim_match_bracket"],
        "f{c}" => &["vim_find_char"],
        "t{c}" => &["vim_till_char"],
        "x" => &["vim_delete_char"],
        "r{c}" => &["vim_replace_char"],
        "dd" => &["vim_delete_op"],
        "D" => &["vim_delete_to_eol"],
        "cc" => &["vim_change_op"],
        "C" => &["vim_change_to_eol"],
        "yy" => &["vim_yank_op"],
        "p" => &["vim_paste_after"],
        "P" => &["vim_paste_before"],
        "u" => &["vim_undo"],
        "U" => &["vim_redo"],
        _ => &[],
    }
}

/// Returns all unique customizable action IDs displayed on a given Help modal tab
/// (`Shortcuts`, `Vim`, or `Lexicon`) so per-tab reset matches the visible badges 1-to-1.
pub(crate) fn action_ids_for_help_tab(kind: HelpModalKind) -> Vec<&'static str> {
    let cols: &[&[HelpCardSpec]; 3] = match kind {
        HelpModalKind::Shortcuts => &SHORTCUTS_COLS,
        HelpModalKind::Vim => &VIM_COLS,
        HelpModalKind::Lexicon => &LEXICON_COLS,
        HelpModalKind::Commands | HelpModalKind::Guides | HelpModalKind::WhatsNew => {
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for col in cols {
        for &(_, rows) in *col {
            for &(combo, _) in rows {
                let ids = match kind {
                    HelpModalKind::Shortcuts => action_ids_for_shortcut_row(combo),
                    HelpModalKind::Vim => action_ids_for_vim_row(combo),
                    HelpModalKind::Lexicon => action_ids_for_lexicon_row(combo),
                    _ => &[],
                };
                for &id in ids {
                    if !out.contains(&id) {
                        out.push(id);
                    }
                }
            }
        }
    }
    out
}

/// Maps a canonical `LEXICON_COLS` combo string to its bindable action ID(s) so EVERY Lexicon,
/// Deck, Lightbox, and Spark shortcut can be rebound right from the Lexicon tab in `F1` / `Ctrl+/`.
pub(crate) fn action_ids_for_lexicon_row(combo: &str) -> &'static [&'static str] {
    match combo {
        "Alt + L" => &["open_lexicon"],
        "Alt + Enter" => &["send_direct_comfy"],
        "Ctrl + J / K" => &["popup_nav_down", "popup_nav_up"],
        "Alt + R" => &["lexicon_cycle_register"],
        "Ctrl + E" => &["lexicon_expand_defs"],
        "Alt + ←" => &["lexicon_back"],
        "F1" => &["cycle_help"],
        "Alt + Shift + [ / ]" => &["prev_deck_view", "next_deck_view"],
        "Alt + F" => &["expand_active_pane"],
        "Deck: ← / →" => &["deck_prev", "deck_next"],
        "Deck: Enter / i / f" => &["deck_lightbox", "deck_inspect", "deck_favorite"],
        "Deck: y / p / c / r" => &["deck_yank", "deck_set_active", "deck_copy_image", "deck_rerender"],
        "Deck: a / b / x / Del" => &["deck_compare_a", "deck_compare_b", "deck_compare_swap", "deck_trash"],
        "Deck: + / - / 0" => &["deck_zoom_in", "deck_zoom_out", "deck_zoom_fit"],
        "Spark: r / y" => &["spark_reroll", "spark_yank"],
        "Spark: 1 / 2 / 3 / 4" => &["spark_pin_1", "spark_pin_2", "spark_pin_3", "spark_pin_4"],
        _ => &[],
    }
}

fn normalize_for_scope(s: &str, scope: KeybindingScope) -> String {
    let t = s.trim();
    if scope.is_case_sensitive() {
        t.to_string()
    } else {
        t.to_ascii_lowercase()
    }
}

/// Converts a live GPUI `Keystroke` into a canonical binding string appropriate for `scope`:
/// - `Global` / `Lexicon`: requires a primary modifier (`Ctrl`/`Alt`/`Cmd`) or an F-key.
/// - `VimNormal`: accepts single keys (preserving exact case, e.g. `"i"` vs `"I"`, `":"`, `"?"`)
///   or modifier chords / F-keys.
/// - `Deck` / `Spark`: accepts single keys (case-insensitive, e.g. `"i"`, `"left"`, `"delete"`)
///   or modifier chords / F-keys.
pub(crate) fn keystroke_to_binding_for_scope(
    ks: &Keystroke,
    scope: KeybindingScope,
) -> Option<String> {
    let raw_lower = ks.key.trim().to_ascii_lowercase();
    if raw_lower.is_empty()
        || matches!(
            raw_lower.as_str(),
            "control" | "shift" | "alt" | "platform" | "meta" | "super" | "command" | "option"
        )
    {
        return None;
    }
    let has_primary_mod = ks.modifiers.control || ks.modifiers.alt || ks.modifiers.platform;
    let is_fn_key = raw_lower.starts_with('f')
        && raw_lower.len() >= 2
        && raw_lower[1..].chars().all(|c| c.is_ascii_digit());

    if has_primary_mod || is_fn_key {
        let mut parts: Vec<String> = Vec::new();
        if ks.modifiers.platform {
            parts.push("cmd".to_string());
        }
        if ks.modifiers.control {
            parts.push("ctrl".to_string());
        }
        if ks.modifiers.alt {
            parts.push("alt".to_string());
        }
        if ks.modifiers.shift {
            parts.push("shift".to_string());
        }
        parts.push(raw_lower);
        return Some(parts.join("-"));
    }

    if !scope.allows_single_key() {
        return None;
    }

    if scope.is_case_sensitive() {
        // VimNormal single-key: preserve exact character & shift state (e.g. "I", ":", "?", "$", "^")
        if let Some(ch) = ks.key_char.as_deref()
            && ch.chars().count() == 1
            && !ch.chars().all(|c| c.is_control() || c.is_whitespace())
        {
            return Some(ch.to_string());
        }
        if ks.key.len() == 1 {
            let b = ks.key.as_bytes()[0];
            if b.is_ascii_alphabetic() {
                let c = if ks.modifiers.shift {
                    (b as char).to_ascii_uppercase()
                } else {
                    (b as char).to_ascii_lowercase()
                };
                return Some(c.to_string());
            }
            if ks.modifiers.shift {
                let shifted = match b as char {
                    ';' => ':',
                    '/' => '?',
                    '6' => '^',
                    '4' => '$',
                    '5' => '%',
                    '[' => '{',
                    ']' => '}',
                    '=' => '+',
                    '-' => '_',
                    '1' => '!',
                    '2' => '@',
                    '3' => '#',
                    '7' => '&',
                    '8' => '*',
                    '9' => '(',
                    '0' => ')',
                    other => other,
                };
                return Some(shifted.to_string());
            }
            return Some((b as char).to_string());
        }
        return Some(raw_lower);
    }

    // Deck / Spark single-key: case-insensitive key name ("i", "left", "delete", "=", "-", "0")
    if let Some(ch) = ks.key_char.as_deref()
        && matches!(ch, "+" | "=" | "-" | "0" | "1" | "2" | "3" | "4")
    {
        return Some(ch.to_string());
    }
    Some(raw_lower)
}

pub(crate) fn keystroke_to_binding_for_action(action_id: &str, ks: &Keystroke) -> Option<String> {
    let scope = find_customizable_action(action_id)
        .map(|s| s.scope)
        .unwrap_or(KeybindingScope::Global);
    keystroke_to_binding_for_scope(ks, scope)
}

/// Returns true if the live `Keystroke` matches the active binding (user override or OS default)
/// for `action_id` across any scope (`Global`, `Lexicon`, `VimNormal`, `Deck`, `Spark`).
pub(crate) fn keystroke_matches_action(
    action_id: &str,
    ks: &Keystroke,
    overrides: &BTreeMap<String, String>,
) -> bool {
    let Some(spec) = find_customizable_action(action_id) else {
        return false;
    };
    let Some(pressed) = keystroke_to_binding_for_scope(ks, spec.scope) else {
        return false;
    };
    let norm_pressed = normalize_for_scope(&pressed, spec.scope);
    if let Some(custom) = overrides.get(action_id).filter(|s| !s.trim().is_empty()) {
        return normalize_for_scope(custom, spec.scope) == norm_pressed;
    }
    let defaults = if cfg!(target_os = "macos") {
        spec.macos
    } else {
        spec.linux_win
    };
    defaults
        .iter()
        .any(|d| normalize_for_scope(d, spec.scope) == norm_pressed)
}

/// Translates a Prompt Vim Normal/Visual keystroke through `[keybindings]` overrides.
/// Returns `PassThrough` when no Vim Normal overrides affect this key, `Remapped(canonical)` when
/// a custom key invokes a Vim command, `DirectEffect` for customized multi-char commands (`]s`,
/// `[s`, `z=`, `zg`, `gg`), or `Suppressed` if the key's original Vim command was moved away.
pub(crate) fn remap_vim_normal_key(
    ks: &Keystroke,
    overrides: &BTreeMap<String, String>,
) -> VimNormalRemap {
    // Fast path: if user has no `vim_*` overrides at all, zero work!
    if !overrides.keys().any(|k| k.starts_with("vim_")) {
        return VimNormalRemap::PassThrough;
    }
    let Some(pressed) = keystroke_to_binding_for_scope(ks, KeybindingScope::VimNormal) else {
        return VimNormalRemap::PassThrough;
    };
    // 1. Check if `pressed` matches any OVERRIDDEN Vim action first
    for spec in CUSTOMIZABLE_ACTIONS {
        if spec.scope != KeybindingScope::VimNormal {
            continue;
        }
        let Some(custom) = overrides.get(spec.id).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
            continue;
        };
        if custom == pressed {
            match spec.id {
                "vim_next_issue" => {
                    return VimNormalRemap::DirectEffect(VimDirectOverride::NextWritingIssue);
                }
                "vim_prev_issue" => {
                    return VimNormalRemap::DirectEffect(VimDirectOverride::PrevWritingIssue);
                }
                "vim_quick_fix" => {
                    return VimNormalRemap::DirectEffect(VimDirectOverride::QuickFixSpelling);
                }
                "vim_learn_word" => {
                    return VimNormalRemap::DirectEffect(VimDirectOverride::LearnWordAtCursor);
                }
                "vim_goto_top" => {
                    return VimNormalRemap::DirectEffect(VimDirectOverride::GotoTop);
                }
                _ => {
                    if let Some(&default_key) = spec.linux_win.first() {
                        return VimNormalRemap::Remapped(default_key.to_string());
                    }
                }
            }
        }
    }
    // 2. If `pressed` is the original default key of an action that was moved elsewhere, suppress it
    //    so the vacated key no longer fires the old Vim command!
    for spec in CUSTOMIZABLE_ACTIONS {
        if spec.scope != KeybindingScope::VimNormal {
            continue;
        }
        if overrides
            .get(spec.id)
            .map(|s| s.trim())
            .is_some_and(|c| !c.is_empty() && c != pressed)
            && spec.linux_win.iter().any(|&d| d == pressed)
        {
            return VimNormalRemap::Suppressed;
        }
    }
    VimNormalRemap::PassThrough
}

/// Formats a canonical GPUI keybinding string (e.g. `"ctrl-shift-d"`, `"cmd-alt-left"`) into a
/// crisp platform-native badge (`"⌃⇧D"` / `"⌘⌥←"` on macOS, `"Ctrl + Shift + D"` on Linux/Win).
pub(crate) fn format_gpui_keystroke_for_platform(binding: &str, is_macos: bool) -> String {
    let trimmed = binding.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let tokens: Vec<&str> = trimmed.split('-').filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() {
        return trimmed.to_string();
    }
    let mut has_cmd = false;
    let mut has_ctrl = false;
    let mut has_alt = false;
    let mut has_shift = false;
    let mut key_tok = tokens[tokens.len() - 1];
    // Handle trailing `-` key (e.g. `"ctrl--"`)
    if trimmed.ends_with("--") {
        key_tok = "-";
    }
    let mod_end = if trimmed.ends_with("--") {
        tokens.len()
    } else {
        tokens.len().saturating_sub(1)
    };
    for &t in &tokens[..mod_end] {
        match t.to_ascii_lowercase().as_str() {
            "cmd" | "super" | "platform" | "secondary" => has_cmd = true,
            "ctrl" | "control" => has_ctrl = true,
            "alt" | "option" => has_alt = true,
            "shift" => has_shift = true,
            _ => {}
        }
    }
    let pretty_key = match key_tok.to_ascii_lowercase().as_str() {
        "left" => "←".to_string(),
        "right" => "→".to_string(),
        "up" => "↑".to_string(),
        "down" => "↓".to_string(),
        "enter" | "return" => "Enter".to_string(),
        "escape" | "esc" => "Esc".to_string(),
        "space" => "Space".to_string(),
        "tab" => "Tab".to_string(),
        "backspace" => "Backspace".to_string(),
        "delete" => "Del".to_string(),
        "pageup" => "PgUp".to_string(),
        "pagedown" => "PgDn".to_string(),
        other if other.len() == 1 => other.to_ascii_uppercase(),
        other if other.starts_with('f') && other[1..].chars().all(|c| c.is_ascii_digit()) => {
            other.to_ascii_uppercase()
        }
        other => other.to_string(),
    };
    if is_macos {
        let mut s = String::new();
        if has_ctrl {
            s.push('⌃');
        }
        if has_alt {
            s.push('⌥');
        }
        if has_shift {
            s.push('⇧');
        }
        if has_cmd {
            s.push('⌘');
        }
        s.push_str(&pretty_key);
        s
    } else {
        let mut parts: Vec<String> = Vec::new();
        if has_cmd {
            parts.push("Super".to_string());
        }
        if has_ctrl {
            parts.push("Ctrl".to_string());
        }
        if has_alt {
            parts.push("Alt".to_string());
        }
        if has_shift {
            parts.push("Shift".to_string());
        }
        parts.push(pretty_key);
        parts.join(" + ")
    }
}

/// Formats a binding string for display according to its scope (preserving exact case for
/// single-key `VimNormal` bindings like `"i"` vs `"I"` or `"]s"`, while formatting chords
/// with platform-native modifiers).
pub(crate) fn format_action_binding_for_platform(
    binding: &str,
    scope: KeybindingScope,
    is_macos: bool,
) -> String {
    let trimmed = binding.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // Single-char or Vim two-char literal (no modifier prefixes like ctrl-/alt-/cmd-/shift-)
    let has_mod_prefix = trimmed.contains('-')
        && (trimmed.starts_with("ctrl-")
            || trimmed.starts_with("alt-")
            || trimmed.starts_with("cmd-")
            || trimmed.starts_with("shift-")
            || trimmed.starts_with("super-")
            || trimmed.starts_with("secondary-"));
    if !has_mod_prefix && scope.allows_single_key() {
        return match trimmed {
            "left" => "←".to_string(),
            "right" => "→".to_string(),
            "up" => "↑".to_string(),
            "down" => "↓".to_string(),
            "enter" => "Enter".to_string(),
            "space" => "Space".to_string(),
            "delete" => "Del".to_string(),
            "backspace" => "Backspace".to_string(),
            "=" => "+".to_string(),
            other => other.to_string(),
        };
    }
    format_gpui_keystroke_for_platform(trimmed, is_macos)
}

/// Returns the active display badge for a customizable action ID (user override if set, else OS default).
pub(crate) fn effective_action_badge(
    action_id: &str,
    overrides: &BTreeMap<String, String>,
    is_macos: bool,
) -> String {
    let scope = find_customizable_action(action_id)
        .map(|s| s.scope)
        .unwrap_or(KeybindingScope::Global);
    if let Some(custom) = overrides.get(action_id).filter(|s| !s.trim().is_empty()) {
        return format_action_binding_for_platform(custom, scope, is_macos);
    }
    if let Some(spec) = find_customizable_action(action_id) {
        let list = if is_macos { spec.macos } else { spec.linux_win };
        if let Some(first) = list.first() {
            return format_action_binding_for_platform(first, scope, is_macos);
        }
    }
    String::new()
}

/// Returns the primary active GPUI keystroke string for an action (user override or OS default).
pub(crate) fn effective_primary_keystroke(
    action_id: &str,
    overrides: &BTreeMap<String, String>,
    is_macos: bool,
) -> String {
    let scope = find_customizable_action(action_id)
        .map(|s| s.scope)
        .unwrap_or(KeybindingScope::Global);
    if let Some(custom) = overrides.get(action_id).filter(|s| !s.trim().is_empty()) {
        return normalize_for_scope(custom, scope);
    }
    if let Some(spec) = find_customizable_action(action_id) {
        let list = if is_macos { spec.macos } else { spec.linux_win };
        if let Some(first) = list.first() {
            return normalize_for_scope(first, scope);
        }
    }
    String::new()
}

/// Returns all active canonical GPUI keystroke strings currently bound to an action.
fn effective_keystrokes_for_spec(
    spec: &CustomizableActionSpec,
    overrides: &BTreeMap<String, String>,
    is_macos: bool,
) -> Vec<String> {
    if let Some(custom) = overrides.get(spec.id).filter(|s| !s.trim().is_empty()) {
        return vec![normalize_for_scope(custom, spec.scope)];
    }
    let defaults = if is_macos { spec.macos } else { spec.linux_win };
    defaults
        .iter()
        .map(|d| normalize_for_scope(d, spec.scope))
        .collect()
}

/// Finds ALL customizable actions in the same scope whose active binding collides with
/// `candidate_key`.
pub(crate) fn find_binding_conflicts(
    action_id: &str,
    candidate_key: &str,
    overrides: &BTreeMap<String, String>,
    is_macos: bool,
) -> Vec<&'static CustomizableActionSpec> {
    let target_scope = find_customizable_action(action_id)
        .map(|s| s.scope)
        .unwrap_or(KeybindingScope::Global);
    let cand = normalize_for_scope(candidate_key, target_scope);
    if cand.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for spec in CUSTOMIZABLE_ACTIONS {
        if spec.id == action_id || spec.scope != target_scope {
            continue;
        }
        let active = effective_keystrokes_for_spec(spec, overrides, is_macos);
        if active.iter().any(|k| k == &cand) {
            out.push(spec);
        }
    }
    out
}

/// Computes the complete live conflict map across all customizable actions:
/// `action_id -> Vec<conflicting action labels>`.
pub(crate) fn compute_all_conflicts(
    overrides: &BTreeMap<String, String>,
    is_macos: bool,
) -> HashMap<&'static str, Vec<&'static str>> {
    let mut by_scope_key: HashMap<(KeybindingScope, String), Vec<&'static CustomizableActionSpec>> =
        HashMap::new();
    for spec in CUSTOMIZABLE_ACTIONS {
        for k in effective_keystrokes_for_spec(spec, overrides, is_macos) {
            by_scope_key.entry((spec.scope, k)).or_default().push(spec);
        }
    }
    let mut conflicts: HashMap<&'static str, Vec<&'static str>> = HashMap::new();
    for specs in by_scope_key.values() {
        if specs.len() < 2 {
            continue;
        }
        for &a in specs {
            for &b in specs {
                if a.id != b.id {
                    let entry = conflicts.entry(a.id).or_default();
                    if !entry.contains(&b.label) {
                        entry.push(b.label);
                    }
                }
            }
        }
    }
    conflicts
}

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
        .replace("Ctrl+Alt+Z", "⌘⌥Z")
        .replace("Alt+Shift+Enter", "⌥⇧Enter")
        .replace("Alt+Enter", "⌥Enter")
        .replace("Alt+Shift+V", "⌃⇧V")
        .replace("Alt+Shift+", "⌘⌥⇧")
        .replace("Alt+Down", "⌘⌥↓")
        .replace("Alt+Up", "⌘⌥↑")
        .replace("Alt+D", "⌃⇧D")
        .replace("Alt+", "⌘⌥")
        .replace("Ctrl+Space", "⌘⇧Space / ⌃Space")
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
    // Exact collision-free macOS overrides (avoiding Dock ⌘⌥D, Rectangle Default ⌃⌥D/⌃⌥↑/↓,
    // Spotlight ⌘⌥Space, Redo ⌘⇧Z, Paste & Match Style ⌘⌥⇧V, Services ⌘⇧L/⌘⇧Y, Editor Select ⌘⇧↑/↓)
    match combo {
        "Alt + D" => return "⌃⇧D".to_string(),
        "Alt + Shift + V" => return "⌃⇧V".to_string(),
        "Ctrl + ↑ / ↓" => return "⌃⇧P / ⌃⇧N".to_string(),
        "Ctrl + Space" => return "⌘⇧Space".to_string(),
        "Ctrl + Alt + Z" => return "⌘⌥Z".to_string(),
        "Ctrl + Shift + Z / Ctrl + Y" => return "⌘⇧Z".to_string(),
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
                ("Ctrl + ↑ / ↓", "Recall previous / next prompt in history (macOS: ⌃⇧P/N)"),
                ("Ctrl + Space", "Text, spelling, grammar, doc & image autocomplete (never opens commands; macOS: ⌘⇧Space)"),
                ("F8 / Shift + F8", "Open Triage Walk Bar & step next / previous Spelling or Grammar note"),
                ("Ctrl + J / K", "Step popup items (Ctrl+K idle or / opens Command Popover)"),
                ("Tab / →", "Accept ghost, completion, or Vim : Ex-command completion"),
                ("Ctrl + Z", "Undo in Prompt / input"),
                ("Ctrl + Shift + Z / Ctrl + Y", "Redo in Prompt / input"),
                ("Ctrl + Shift + V", "Paste into Prompt or input"),
            ],
        ),
        (
            "Focus, Zoom & App",
            &[
                ("Ctrl + Alt + Z", "Toggle Shosai (書斎) Writing Mode (or F11)"),
                ("Ctrl + Alt + K", "Toggle Kōbō (工房) Media Mode"),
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
            "Search, Sessions & Toggles",
            &[
                ("Ctrl + F", "Find in current session (Enter / Shift+Enter)"),
                ("Ctrl + Shift + F", "Global Search (All • Guides • Workspace • Sessions • Meta)"),
                ("Ctrl + B", "Toggle Sessions sidebar"),
                ("Ctrl + Shift + B", "Toggle foldable Timeline strip"),
                ("Ctrl + Shift + N", "New session"),
                ("Ctrl + Shift + D", "Duplicate current session"),
                ("Ctrl + Shift + Backspace", "Delete current session"),
                ("F2", "Rename active session"),
                ("Ctrl + Shift + [ / ]", "Previous / Next session (also Ctrl + PgUp/PgDn)"),
                ("Alt + Shift + ↑ / ↓", "Move active session up / down in sidebar"),
                ("Ctrl + Shift + L", "Toggle Dark / Light theme"),
                ("Ctrl + Shift + R", "Toggle Formatted / Raw Markdown"),
                ("Ctrl + Shift + H", "Toggle Brief Mode"),
                ("Ctrl + Shift + I", "Toggle Inline Images"),
                ("Ctrl + Shift + T", "Toggle Thinking"),
                ("Ctrl + Shift + G", "Toggle Diffusion"),
                ("Ctrl + Shift + W", "Toggle Search (/search-web)"),
                ("Alt + S", "Open Session dropdown"),
            ],
        ),
        (
            "Results & Context",
            &[
                ("Ctrl + Shift + E", "Edit last prompt"),
                ("Ctrl + Shift + C", "Copy last reply"),
                ("Ctrl + Shift + Y", "Yank last reply into prompt"),
                ("Ctrl + Shift + ↑", "Pull last result into prompt"),
                ("Ctrl + Shift + ↓", "Jump to bottom of results"),
                ("Ctrl + Shift + K", "Compact conversation"),
            ],
        ),
    ],
    &[
        (
            "Model Bar, Kōbō & Modals",
            &[
                ("Alt + X", "Cycle top bar: Chat → Create → Edit → Pose → Inpaint → Cutout → Upscale"),
                ("Alt + Shift + N", "Open Negative Prompt popover (Workflow / Session)"),
                ("Alt + A", "Open Providers modal (Chat / Semantic)"),
                ("Alt + G", "Open Providers modal (Kōbō / ComfyUI)"),
                ("Alt + M", "Open Model dropdown"),
                ("Alt + P", "Preload selected model into VRAM"),
                ("F5", "Refresh models & live VRAM"),
                ("Alt + C / Alt + Shift + C", "Cycle Context Window / Reset to Auto ✦"),
                ("Alt + T / Alt + Shift + T", "Cycle Temperature / Reset to Auto ✦"),
                ("Alt + R / Alt + Shift + R", "Cycle Repeat Penalty / Reset to Auto ✦"),
                ("Alt + K", "Open Skills Manager modal"),
                ("Alt + L", "Open Lexicon Dictionary & Thesaurus (Vim: K)"),
                ("Alt + I", "Toggle Smart Companion / Command Popup"),
                ("Alt + Shift + V", "Toggle Prompt Vim mode (macOS: ⌃⇧V)"),
                ("Alt + Shift + S", "Toggle Spellcheck"),
                ("Alt + Shift + G", "Toggle Quiet Grammar"),
                ("Alt + Shift + M", "Cycle Grammar strictness (Quiet / Balanced / Strict)"),
            ],
        ),
        (
            "Workspace, Panels & 2D Dataspace",
            &[
                ("Alt + D", "Toggle Document panel (macOS: ⌃⇧D)"),
                ("Alt + Shift + D", "Toggle Collage layout (Results + Deck over Prompt + Doc)"),
                ("Alt + F", "Expand / Restore active pane to full workspace"),
                ("Alt + [ / ]", "Cycle Workspace documents (prev / next file)"),
                ("Alt + B", "Return to previous Document (backlink)"),
                ("Alt + Shift + [ / ]", "Cycle Deck views (Gallery • Inspect • Compare • Matrix • Web • Spark)"),
                ("Alt + W", "Open Workspace Manager modal"),
                ("Ctrl + P", "Open Workspace file switcher"),
                ("Alt + Shift + P", "Pick Shosai Reference document (side-by-side read-only)"),
                ("Alt + E", "Edit active Workspace file or Prompt Table Editor"),
                ("Alt + Shift + E", "Yank focused slice (double-click cell/row/column/node/section/paragraph/sentence/word)"),
                ("Alt + ← / →", "Dataspace Breadth: prev / next sibling"),
                ("Alt + ↑ / ↓", "Dataspace Depth: file ↔ section ↔ paragraph ↔ sentence ↔ word (or sheet ↔ column/row ↔ cell)"),
                ("Alt + /", "Open dropdown for the active breadcrumb level"),
                ("Alt + . / Alt + Shift + .", "Insert focused node / full file::node address"),
                ("Alt + Y / Alt + Shift + Y", "Approve inline Workspace diff / Approve all"),
                ("Alt + N", "Reject inline Workspace diff"),
                ("/", "Open cursor Command Popover (/create, /edit-file, /edit-image, /search-web…)"),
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
            ("Alt + Enter", "Trigger Smart Lookup: find fuzzy reverse matches cross-verified against lexicon.db (Smart ✓)"),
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
            ("Deck: ← / →", "Step previous / next render in Gallery, Inspect, Lightbox & Kōbō"),
            ("Deck: Enter / i / f", "Open Preview Lightbox (K → Kōbō) • Toggle Inspect • Toggle Favorite"),
            ("Kōbō: Ctrl+Z / Ctrl+Shift+Z", "2-tier Undo / Redo (canvas mask strokes & Milestone Timeline)"),
            ("Kōbō: Ctrl+= / - / 0 / Alt+D", "Canvas Zoom / Fit • Toggle Right Inspector Dock (Shift+Backspace clears mask)"),
            ("Deck: y / p / c / r", "Yank Prompt • Set Active Directive • Copy Image • Re-render"),
            ("Deck: a / b / x / Del", "Assign Compare A / B • Swap Compare A ↔ B • Trash / Restore"),
            ("Deck: + / - / 0", "Zoom in / out / Fit to frame (Inspect & Lightbox)"),
            ("Spark: r / y", "Reroll unpinned Spark cards • Yank Spark selection"),
            ("Spark: 1 / 2 / 3 / 4", "Pin / Unpin Spark card 1, 2, 3, or 4"),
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
            ("Rank / Nuance", "Smart sentence ranking & usage nuance inside Lexicon footer"),
        ],
    )],
];

thread_local! {
    /// Snapshot of pure `gpui_kit` base keybindings taken right before Jinr.ai adds its bindings,
    /// enabling instant live keybinding hot-reload whenever the user customizes shortcuts in `Ctrl+/`.
    static BASE_KIT_KEYBINDINGS: RefCell<Option<Vec<KeyBinding>>> = const { RefCell::new(None) };
}

/// Binds default platform keybindings (no user overrides). Used by tests.
#[cfg(test)]
pub(crate) fn bind_keys(cx: &mut App) {
    bind_keys_with_overrides(&BTreeMap::new(), cx);
}

/// Live-reloads all Jinr.ai keybindings with optional `[keybindings]` user overrides from
/// `config.toml`. Preserves `gpui_kit`'s internal editor/input bindings cleanly without restart.
pub(crate) fn bind_keys_with_overrides(overrides: &BTreeMap<String, String>, cx: &mut App) {
    // Snapshot or restore `gpui_kit`'s base keybindings cleanly
    BASE_KIT_KEYBINDINGS.with(|cell| {
        let mut guard = cell.borrow_mut();
        if let Some(base) = guard.as_ref() {
            cx.clear_key_bindings();
            cx.bind_keys(base.clone());
        } else {
            let snapshot: Vec<KeyBinding> = cx
                .key_bindings()
                .borrow()
                .bindings()
                .cloned()
                .collect();
            *guard = Some(snapshot);
        }
    });

    // Core non-customizable structural safety-net bindings (Esc always closes/cancels,
    // Tab / Shift+Tab always walk focus and accept completions).
    let mut bindings: Vec<KeyBinding> = vec![
        KeyBinding::new("tab", AcceptSuggestion, None),
        KeyBinding::new("tab", AcceptSuggestion, Some("HelpModal")),
        KeyBinding::new("tab", AcceptSuggestion, Some("Input")),
        KeyBinding::new("shift-tab", HelpPrevTab, None),
        KeyBinding::new("shift-tab", HelpPrevTab, Some("HelpModal")),
        KeyBinding::new("shift-tab", HelpPrevTab, Some("Input")),
        KeyBinding::new("escape", CloseOverlay, None),
    ];

    // Bind every customizable GPUI action using user override (if present & valid) or OS default
    let is_macos = cfg!(target_os = "macos");
    let make_binding = |keystrokes: &str,
                        action: Box<dyn Action>,
                        ctx: Option<&str>,
                        cx: &App|
     -> Option<KeyBinding> {
        let pred = ctx.and_then(|c| KeyBindingContextPredicate::parse(c).ok().map(Rc::new));
        KeyBinding::load(keystrokes, action, pred, false, None, cx).ok()
    };
    for spec in CUSTOMIZABLE_ACTIONS {
        let Some(action_fn) = spec.action else {
            continue;
        };
        let mut bound_custom = false;
        if let Some(custom) = overrides
            .get(spec.id)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            for &ctx in spec.contexts {
                if let Some(kb) = make_binding(custom, action_fn(), ctx, cx) {
                    bindings.push(kb);
                    bound_custom = true;
                }
            }
        }
        if !bound_custom {
            let keys = if is_macos { spec.macos } else { spec.linux_win };
            for &k in keys {
                for &ctx in spec.contexts {
                    if let Some(kb) = make_binding(k, action_fn(), ctx, cx) {
                        bindings.push(kb);
                    }
                }
            }
        }
    }

    cx.bind_keys(bindings);
}

/// Harvests every live keyboard shortcut from `SHORTCUTS_COLS`, `VIM_COLS`, and `LEXICON_COLS`
/// so SQLite `app_guide_fts` and `/guide` stay 100% single-source-of-truth with zero drift.
pub(crate) fn harvest_all_shortcuts() -> Vec<HarvestedShortcut> {
    let mut out = Vec::new();
    for cols in [&SHORTCUTS_COLS, &VIM_COLS, &LEXICON_COLS] {
        for col in cols {
            for &(section, rows) in *col {
                for &(combo, desc) in rows {
                    out.push(HarvestedShortcut {
                        section: section.to_string(),
                        combo: format_platform_combo(combo),
                        description: desc.to_string(),
                    });
                }
            }
        }
    }
    out
}
