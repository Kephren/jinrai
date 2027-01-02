use crate::*;

/// High-level focus regions cycled via `Ctrl+Tab` / `Ctrl+Shift+Tab` (and `F6` / `Shift+F6`).
/// Plain `Tab` stays dedicated to the Prompt (autocomplete & indentation) until focus enters a
/// chrome region or modal, after which `Tab` / `Shift+Tab` steps every control and `Space` / `Enter`
/// activates it (`Esc` snaps back to Prompt).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KbdRegion {
    Prompt,
    TopBar,
    DocBar,
    PromptBar,
    Sidebar,
}

/// Every keyboard-focusable chrome, breadcrumb, popover, and modal control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum KbdFocusTarget {
    // Top Header & Model/Comfy Config Bar
    ToggleSidebarBtn,
    ToggleTimelineBtn,
    ToggleOnlineBtn,
    ProvidersBtn,
    SkillsBtn,
    WorkspaceBtn,
    FontsBtn,
    ThemeBtn,
    ZenBtn,
    ToggleDocBtn,
    ToggleCollageBtn,
    AboutBtn,
    SwapBarModeBtn,
    BarPicker(PickerKind),
    RefreshModelsBtn,
    PreloadModelBtn,
    CycleCtxBtn,
    CycleTempBtn,
    CycleRepBtn,
    ComfyNegPromptBtn,

    // Document Breadcrumb Bar (single focus stop per crumb!) & Row-2 Action Strip
    DocInsertPathBtn,
    DocCrumb(PickerKind),
    DocExpandBtn,
    DocCloseBtn,
    DocDiscussedChip,
    DocPinBtn,
    DocYankBtn,
    DocEditBtn,
    DocExportBtn,
    DocHistoryBtn,

    // Results / Prompt Switches, Rail & Send
    ToggleMarkdownBtn,
    ToggleBriefBtn,
    ToggleImagesBtn,
    ToggleThinkingBtn,
    ToggleDiffusionBtn,
    ToggleSearchBtn,
    ToggleVimBtn,
    ToggleSpellBtn,
    ToggleGrammarBtn,
    SendOrStopBtn,

    // Sessions Sidebar
    SidebarSortNameBtn,
    SidebarSortRecentBtn,
    SidebarSession(usize),
    SidebarNewSessionBtn,
    SidebarDupSessionBtn,
    SidebarRenameSessionBtn,
    SidebarDeleteSessionBtn,

    // Lexicon Popover (trapped Tab / Shift+Tab + Space/Enter)
    LexiconSearch,
    LexiconRegisterCycle,
    LexiconToggleFullDef,
    LexiconAiFit,
    LexiconWordWeb,
    LexiconClose,

    // Providers Modal (trapped Tab / Shift+Tab + Space/Enter)
    ProvidersTabLlm,
    ProvidersTabComfy,
    ProvidersProfilePicker,
    ProvidersAddPreset,
    ProvidersNameInput,
    ProvidersProtoOrAuth,
    ProvidersUrlInput,
    ProvidersKeyInput,
    ProvidersTimeout,
    ProvidersTestBtn,
    ProvidersCloseBtn,

    // Fonts / Workspace / Skills Modals
    FontsUiPicker,
    FontsMonoPicker,
    FontsDocPicker,
    FontsCloseBtn,
    WsDirInput,
    WsNewNameInput,
    WsCloseBtn,
    SkillsFilterInput,
    SkillsCloseBtn,
}

impl KbdFocusTarget {
    /// True for targets that host a native GPUI text input where `Space` types text
    /// instead of clicking a button.
    pub(crate) fn is_text_input(self) -> bool {
        matches!(
            self,
            Self::LexiconSearch
                | Self::ProvidersNameInput
                | Self::ProvidersUrlInput
                | Self::ProvidersKeyInput
                | Self::WsDirInput
                | Self::WsNewNameInput
                | Self::SkillsFilterInput
        )
    }

    pub(crate) fn region(self) -> Option<KbdRegion> {
        match self {
            Self::ToggleSidebarBtn
            | Self::ToggleTimelineBtn
            | Self::ToggleOnlineBtn
            | Self::ProvidersBtn
            | Self::SkillsBtn
            | Self::WorkspaceBtn
            | Self::FontsBtn
            | Self::ThemeBtn
            | Self::ZenBtn
            | Self::ToggleDocBtn
            | Self::ToggleCollageBtn
            | Self::AboutBtn
            | Self::SwapBarModeBtn
            | Self::BarPicker(_)
            | Self::RefreshModelsBtn
            | Self::PreloadModelBtn
            | Self::CycleCtxBtn
            | Self::CycleTempBtn
            | Self::CycleRepBtn
            | Self::ComfyNegPromptBtn => Some(KbdRegion::TopBar),

            Self::DocInsertPathBtn
            | Self::DocCrumb(_)
            | Self::DocExpandBtn
            | Self::DocCloseBtn
            | Self::DocDiscussedChip
            | Self::DocPinBtn
            | Self::DocYankBtn
            | Self::DocEditBtn
            | Self::DocExportBtn
            | Self::DocHistoryBtn => Some(KbdRegion::DocBar),

            Self::ToggleMarkdownBtn
            | Self::ToggleBriefBtn
            | Self::ToggleImagesBtn
            | Self::ToggleThinkingBtn
            | Self::ToggleDiffusionBtn
            | Self::ToggleSearchBtn
            | Self::ToggleVimBtn
            | Self::ToggleSpellBtn
            | Self::ToggleGrammarBtn
            | Self::SendOrStopBtn => Some(KbdRegion::PromptBar),

            Self::SidebarSortNameBtn
            | Self::SidebarSortRecentBtn
            | Self::SidebarSession(_)
            | Self::SidebarNewSessionBtn
            | Self::SidebarDupSessionBtn
            | Self::SidebarRenameSessionBtn
            | Self::SidebarDeleteSessionBtn => Some(KbdRegion::Sidebar),

            _ => None,
        }
    }
}

impl JinraiApp {
    /// Returns `true` when `target` currently holds the keyboard focus ring.
    pub(crate) fn is_kbd_focused(&self, target: KbdFocusTarget) -> bool {
        self.overlays.kbd_focus == Some(target)
    }

    /// Wraps any element with a crisp 2px primary focus ring ONLY when `target` is keyboard-focused.
    /// Zero layout shift for mouse users (transparent border when unfocused).
    pub(crate) fn wrap_kbd_focus<E: IntoElement>(
        &self,
        target: KbdFocusTarget,
        el: E,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<E> {
        let focused = self.is_kbd_focused(target);
        let ring = cx.theme().primary;
        div()
            .flex_shrink_0()
            .rounded_sm()
            .when(focused, |d| {
                d.border_2()
                    .border_color(ring)
                    .bg(ring.opacity(0.12))
            })
            .child(el)
    }

    /// Resolves the `PickerKind` of the **currently active tail breadcrumb** for `Alt+/` (`⌘⌥/`).
    pub(crate) fn active_breadcrumb_picker_kind(&self) -> PickerKind {
        let depth = self.workspace.dataspace_depth;
        if depth == 0 || !self.workspace.pending_approvals.is_empty() {
            return PickerKind::WorkspaceDoc;
        }
        if let Some(wb) = self.doc.active_table.as_ref() {
            let include_sheet = !wb.kind.is_delimited() || wb.sheets.len() > 1;
            if depth == 1 && include_sheet {
                return PickerKind::TableSheet;
            }
            if self.doc.active_table_selected_cell.is_some() {
                return PickerKind::TableCell;
            }
            if self.doc.active_table_selected_row.is_some()
                || self.doc.active_table_selected_col.is_some()
            {
                return PickerKind::TableAxis;
            }
            if include_sheet {
                return PickerKind::TableSheet;
            }
            return PickerKind::TableAxis;
        }
        if let Some(doc) = self.doc.active_structured.as_ref()
            && !doc.nodes.is_empty()
        {
            let chain = self.structured_ancestor_chain();
            return PickerKind::StructuredLevel(chain.len().saturating_sub(1));
        }
        if self.doc.active_pdf.is_some() {
            return PickerKind::PdfPage;
        }
        if let Some(html) = self.doc.active_html.as_ref()
            && !html.sections.is_empty()
        {
            let chain = self.html_ancestor_chain();
            return PickerKind::HtmlLevel(chain.len().saturating_sub(1));
        }
        if let Some(word) = self.doc.active_word.as_ref()
            && !word.sections.is_empty()
        {
            let chain = self.word_ancestor_chain();
            return PickerKind::WordLevel(chain.len().saturating_sub(1));
        }
        if self.doc.active_deck.is_some() {
            return PickerKind::DeckSlide;
        }
        if self.is_plain_prose_doc() {
            if self.doc.active_md_word.is_some() {
                return PickerKind::MarkdownWord;
            }
            if self.doc.active_md_sent.is_some() {
                return PickerKind::MarkdownSent;
            }
            if !self.doc.active_md_tree.is_empty() {
                let chain = self.md_ancestor_chain();
                return PickerKind::MarkdownLevel(chain.len().saturating_sub(1));
            }
            if self.doc.active_md_para.is_some() {
                return PickerKind::MarkdownPara;
            }
        }
        PickerKind::WorkspaceDoc
    }

    /// `Alt+/` (`⌘⌥/` on macOS): opens the dropdown for the currently focused breadcrumb level.
    pub(crate) fn open_active_breadcrumb_picker(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.has_blocking_modal_overlay() {
            return;
        }
        if !self.layout.doc_col_open && !self.layout.zen_mode && self.workspace.dir.is_some() {
            self.layout.doc_col_open = true;
            self.persist_session_layout();
        }
        let kind = self.active_breadcrumb_picker_kind();
        self.open_picker(kind, window, cx);
    }

    /// Lists all visible breadcrumb `PickerKind`s left-to-right (one focus stop per crumb).
    pub(crate) fn visible_doc_breadcrumb_pickers(&self) -> Vec<PickerKind> {
        let mut out = Vec::new();
        if self.workspace.dir.is_some() && !self.workspace.files.is_empty() {
            out.push(PickerKind::WorkspaceDoc);
        }
        let depth = self.workspace.dataspace_depth;
        if depth == 0 || !self.workspace.pending_approvals.is_empty() {
            return out;
        }
        if let Some(wb) = self.doc.active_table.as_ref()
            && wb.active_sheet(self.doc.active_table_sheet).is_some()
        {
            let include_sheet = !wb.kind.is_delimited() || wb.sheets.len() > 1;
            if include_sheet {
                out.push(PickerKind::TableSheet);
            }
            if self.doc.active_table_selected_cell.is_some() {
                out.push(PickerKind::TableAxis);
                out.push(PickerKind::TableCell);
            } else if self.doc.active_table_selected_row.is_some()
                || ((depth >= 2 || !include_sheet) && self.doc.active_table_selected_col.is_some())
            {
                out.push(PickerKind::TableAxis);
            }
        } else if let Some(doc) = self.doc.active_structured.as_ref()
            && !doc.nodes.is_empty()
        {
            let chain = self.structured_ancestor_chain();
            if chain.is_empty() {
                out.push(PickerKind::StructuredLevel(0));
            } else {
                for lvl in 0..chain.len() {
                    out.push(PickerKind::StructuredLevel(lvl));
                }
            }
        } else if self.doc.active_pdf.is_some() {
            out.push(PickerKind::PdfPage);
        } else if let Some(html) = self.doc.active_html.as_ref()
            && !html.sections.is_empty()
        {
            let chain = self.html_ancestor_chain();
            if chain.is_empty() {
                out.push(PickerKind::HtmlLevel(0));
            } else {
                for lvl in 0..chain.len() {
                    out.push(PickerKind::HtmlLevel(lvl));
                }
            }
        } else if let Some(word) = self.doc.active_word.as_ref()
            && !word.sections.is_empty()
        {
            let chain = self.word_ancestor_chain();
            if chain.is_empty() {
                out.push(PickerKind::WordLevel(0));
            } else {
                for lvl in 0..chain.len() {
                    out.push(PickerKind::WordLevel(lvl));
                }
            }
        } else if self.doc.active_deck.is_some() {
            out.push(PickerKind::DeckSlide);
        } else if self.is_plain_prose_doc() {
            if !self.doc.active_md_tree.is_empty() {
                let chain = self.md_ancestor_chain();
                if chain.is_empty() {
                    out.push(PickerKind::MarkdownLevel(0));
                } else {
                    for lvl in 0..chain.len() {
                        out.push(PickerKind::MarkdownLevel(lvl));
                    }
                }
            }
            if self.doc.active_md_sent.is_some() {
                out.push(PickerKind::MarkdownSent);
            }
            if self.doc.active_md_word.is_some() {
                out.push(PickerKind::MarkdownWord);
            }
        }
        out
    }

    pub(crate) fn kbd_region_targets(&self, region: KbdRegion) -> Vec<KbdFocusTarget> {
        match region {
            KbdRegion::Prompt => Vec::new(),
            KbdRegion::TopBar => {
                let mut v = vec![
                    KbdFocusTarget::ToggleSidebarBtn,
                    KbdFocusTarget::ToggleTimelineBtn,
                    KbdFocusTarget::ToggleOnlineBtn,
                    KbdFocusTarget::ProvidersBtn,
                    KbdFocusTarget::SkillsBtn,
                    KbdFocusTarget::WorkspaceBtn,
                    KbdFocusTarget::FontsBtn,
                    KbdFocusTarget::ThemeBtn,
                    KbdFocusTarget::ZenBtn,
                    KbdFocusTarget::ToggleDocBtn,
                    KbdFocusTarget::ToggleCollageBtn,
                    KbdFocusTarget::AboutBtn,
                    KbdFocusTarget::SwapBarModeBtn,
                ];
                match self.layout.model_bar_mode {
                    ModelBarMode::Llm => {
                        v.extend([
                            KbdFocusTarget::BarPicker(PickerKind::Provider),
                            KbdFocusTarget::BarPicker(PickerKind::Model),
                            KbdFocusTarget::RefreshModelsBtn,
                            KbdFocusTarget::PreloadModelBtn,
                            KbdFocusTarget::CycleCtxBtn,
                            KbdFocusTarget::CycleTempBtn,
                            KbdFocusTarget::CycleRepBtn,
                        ]);
                    }
                    ModelBarMode::Comfy => {
                        v.extend([
                            KbdFocusTarget::BarPicker(PickerKind::ComfyBar),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyWorkflow),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyAspect),
                            KbdFocusTarget::BarPicker(PickerKind::ComfySampler),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyScheduler),
                            KbdFocusTarget::ComfyNegPromptBtn,
                        ]);
                    }
                    ModelBarMode::ComfyEdit => {
                        v.extend([
                            KbdFocusTarget::BarPicker(PickerKind::ComfyBar),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyEditWorkflow),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyEditRes),
                            KbdFocusTarget::BarPicker(PickerKind::ComfySampler),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyScheduler),
                            KbdFocusTarget::ComfyNegPromptBtn,
                        ]);
                    }
                    ModelBarMode::ComfyInpaint => {
                        v.extend([
                            KbdFocusTarget::BarPicker(PickerKind::ComfyBar),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyInpaintWorkflow),
                            KbdFocusTarget::BarPicker(PickerKind::ComfySampler),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyScheduler),
                            KbdFocusTarget::ComfyNegPromptBtn,
                        ]);
                    }
                    ModelBarMode::ComfyCutout => {
                        v.extend([
                            KbdFocusTarget::BarPicker(PickerKind::ComfyBar),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyCutoutWorkflow),
                        ]);
                    }
                    ModelBarMode::ComfyPose => {
                        v.extend([
                            KbdFocusTarget::BarPicker(PickerKind::ComfyBar),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyPoseWorkflow),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyAspect),
                            KbdFocusTarget::BarPicker(PickerKind::ComfySampler),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyScheduler),
                            KbdFocusTarget::ComfyNegPromptBtn,
                        ]);
                    }
                    ModelBarMode::ComfyUpscale => {
                        v.extend([
                            KbdFocusTarget::BarPicker(PickerKind::ComfyBar),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyUpscaleWorkflow),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyUpscaleScale),
                            KbdFocusTarget::BarPicker(PickerKind::ComfySampler),
                            KbdFocusTarget::BarPicker(PickerKind::ComfyScheduler),
                        ]);
                    }
                }
                v
            }
            KbdRegion::DocBar => {
                if !self.layout.doc_col_open {
                    return Vec::new();
                }
                let mut v = Vec::new();
                let has_discussed_chip = self
                    .workspace
                    .discussed_doc_return
                    .as_ref()
                    .is_some_and(|rel| self.workspace.active_doc.as_deref() != Some(rel.as_str()));
                if has_discussed_chip {
                    v.push(KbdFocusTarget::DocDiscussedChip);
                }
                v.push(KbdFocusTarget::DocInsertPathBtn);
                for pk in self.visible_doc_breadcrumb_pickers() {
                    v.push(KbdFocusTarget::DocCrumb(pk));
                }
                v.push(KbdFocusTarget::DocExpandBtn);
                if self.layout.maximized_pane != Some(MaximizedPane::Document) {
                    v.push(KbdFocusTarget::DocCloseBtn);
                }
                if self.workspace.active_doc.is_some() {
                    v.push(KbdFocusTarget::DocPinBtn);
                    let is_readonly = self.doc.active_pdf.is_some()
                        || self.doc.active_html.is_some()
                        || self.doc.active_word.is_some()
                        || self.doc.active_deck.is_some();
                    if !is_readonly {
                        v.push(KbdFocusTarget::DocYankBtn);
                        v.push(KbdFocusTarget::DocEditBtn);
                    }
                    v.push(KbdFocusTarget::DocExportBtn);
                    if !is_readonly {
                        v.push(KbdFocusTarget::DocHistoryBtn);
                    }
                }
                v
            }
            KbdRegion::PromptBar => vec![
                KbdFocusTarget::ToggleMarkdownBtn,
                KbdFocusTarget::ToggleBriefBtn,
                KbdFocusTarget::ToggleImagesBtn,
                KbdFocusTarget::ToggleThinkingBtn,
                KbdFocusTarget::ToggleDiffusionBtn,
                KbdFocusTarget::ToggleSearchBtn,
                KbdFocusTarget::ToggleVimBtn,
                KbdFocusTarget::ToggleSpellBtn,
                KbdFocusTarget::ToggleGrammarBtn,
                KbdFocusTarget::SendOrStopBtn,
            ],
            KbdRegion::Sidebar => {
                if !self.layout.sidebar_open {
                    return Vec::new();
                }
                let mut v = vec![
                    KbdFocusTarget::SidebarSortNameBtn,
                    KbdFocusTarget::SidebarSortRecentBtn,
                ];
                for i in 0..self.sessions.len() {
                    v.push(KbdFocusTarget::SidebarSession(i));
                }
                v.extend([
                    KbdFocusTarget::SidebarNewSessionBtn,
                    KbdFocusTarget::SidebarDupSessionBtn,
                    KbdFocusTarget::SidebarRenameSessionBtn,
                    KbdFocusTarget::SidebarDeleteSessionBtn,
                ]);
                v
            }
        }
    }

    /// Returns trapped focus targets when Lexicon or a modal is open, or `None` when on main workspace.
    pub(crate) fn kbd_modal_scope_targets(&self) -> Option<Vec<KbdFocusTarget>> {
        if self.lexicon.open && !self.lexicon.help_open {
            return Some(vec![
                KbdFocusTarget::LexiconSearch,
                KbdFocusTarget::LexiconRegisterCycle,
                KbdFocusTarget::LexiconToggleFullDef,
                KbdFocusTarget::LexiconAiFit,
                KbdFocusTarget::LexiconWordWeb,
                KbdFocusTarget::LexiconClose,
            ]);
        }
        if self.comfy.modal_open {
            return Some(vec![
                KbdFocusTarget::ProvidersTabLlm,
                KbdFocusTarget::ProvidersTabComfy,
                KbdFocusTarget::ProvidersProfilePicker,
                KbdFocusTarget::ProvidersAddPreset,
                KbdFocusTarget::ProvidersNameInput,
                KbdFocusTarget::ProvidersProtoOrAuth,
                KbdFocusTarget::ProvidersUrlInput,
                KbdFocusTarget::ProvidersKeyInput,
                KbdFocusTarget::ProvidersTimeout,
                KbdFocusTarget::ProvidersTestBtn,
                KbdFocusTarget::ProvidersCloseBtn,
            ]);
        }
        if self.overlays.font_modal_open {
            return Some(vec![
                KbdFocusTarget::FontsUiPicker,
                KbdFocusTarget::FontsMonoPicker,
                KbdFocusTarget::FontsDocPicker,
                KbdFocusTarget::FontsCloseBtn,
            ]);
        }
        if self.workspace.panel_open {
            return Some(vec![
                KbdFocusTarget::WsDirInput,
                KbdFocusTarget::WsNewNameInput,
                KbdFocusTarget::WsCloseBtn,
            ]);
        }
        if self.overlays.skills_modal_open {
            return Some(vec![
                KbdFocusTarget::SkillsFilterInput,
                KbdFocusTarget::SkillsCloseBtn,
            ]);
        }
        None
    }

    /// Lists visible main workspace regions in logical cycle order.
    pub(crate) fn kbd_visible_regions(&self) -> Vec<KbdRegion> {
        let mut r = vec![KbdRegion::Prompt, KbdRegion::TopBar];
        if self.layout.doc_col_open {
            r.push(KbdRegion::DocBar);
        }
        r.push(KbdRegion::PromptBar);
        if self.layout.sidebar_open {
            r.push(KbdRegion::Sidebar);
        }
        r
    }

    /// `Ctrl+Tab` / `Ctrl+Shift+Tab` (and `F6` / `Shift+F6`): jumps focus out of Prompt and
    /// cycles across major workspace regions (disabled while a modal or picker is open).
    pub(crate) fn kbd_focus_step_region(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlays.active_picker.is_some()
            || self.overlays.help_modal.is_some()
            || self.overlays.about_modal_open
            || self.results.global_search_open
            || self.lexicon.open
            || self.comfy.modal_open
            || self.overlays.font_modal_open
            || self.workspace.panel_open
            || self.overlays.skills_modal_open
        {
            return;
        }
        let regions = self.kbd_visible_regions();
        if regions.is_empty() {
            return;
        }
        let cur_region = self
            .overlays
            .kbd_focus
            .and_then(KbdFocusTarget::region)
            .unwrap_or(KbdRegion::Prompt);
        let cur_pos = regions.iter().position(|&r| r == cur_region).unwrap_or(0);
        let next_pos = if forward {
            (cur_pos + 1) % regions.len()
        } else {
            (cur_pos + regions.len() - 1) % regions.len()
        };
        let next_region = regions[next_pos];
        if next_region == KbdRegion::Prompt {
            self.kbd_focus_clear_to_prompt(window, cx);
            return;
        }
        let targets = self.kbd_region_targets(next_region);
        if let Some(&first) = targets.first() {
            self.overlays.kbd_focus = Some(first);
            self.kbd_focus_apply_gpui_focus(window, cx);
            cx.notify();
        }
    }

    /// True if `Tab` / `Shift+Tab` should be routed through `kbd_focus_step_control` instead of
    /// Prompt autocomplete/indentation.
    pub(crate) fn kbd_focus_should_capture_tab(&self, _window: &Window, _cx: &App) -> bool {
        if self.overlays.active_picker.is_some()
            || self.overlays.help_modal.is_some()
            || self.results.global_search_open
            || self.prompt.history_popup_open
            || (self.prompt.predictive_popup_open && !self.prompt.predictive_items.is_empty())
            || !self.prompt.slash_matches.is_empty()
        {
            return false;
        }
        self.overlays.kbd_focus.is_some() || self.kbd_modal_scope_targets().is_some()
    }

    /// True if `Space` / `Enter` should activate the focused chrome/modal control rather than
    /// typing into a text input or picker.
    pub(crate) fn kbd_focus_should_capture_activate(&self, _window: &Window, cx: &App) -> bool {
        if self.overlays.active_picker.is_some()
            || self.has_non_picker_blocking_dropdown()
            || gpui_kit::base::GlobalState::is_in_deferred_context(cx)
        {
            return false;
        }
        self.overlays
            .kbd_focus
            .is_some_and(|t| !t.is_text_input())
    }

    /// Steps `Tab` (forward) or `Shift+Tab` (backward) across every control in the active
    /// modal/popover scope (trapped!) or across all visible workspace chrome controls.
    pub(crate) fn kbd_focus_step_control(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let targets: Vec<KbdFocusTarget> = if let Some(modal_targets) = self.kbd_modal_scope_targets() {
            modal_targets
        } else if self.overlays.kbd_focus.is_some() {
            let mut all = Vec::new();
            for region in self.kbd_visible_regions() {
                if region != KbdRegion::Prompt {
                    all.extend(self.kbd_region_targets(region));
                }
            }
            all
        } else {
            return false;
        };

        if targets.is_empty() {
            return false;
        }
        let next = match self
            .overlays
            .kbd_focus
            .and_then(|cur| targets.iter().position(|&t| t == cur))
        {
            Some(pos) => {
                let idx = if forward {
                    (pos + 1) % targets.len()
                } else {
                    (pos + targets.len() - 1) % targets.len()
                };
                targets[idx]
            }
            None => {
                // When starting Tab from an open modal/Lexicon whose search/first input is already
                // focused, step straight to the NEXT item (`targets[1]`) so the first Tab visibly moves!
                if forward && targets.len() > 1 && targets[0].is_text_input() {
                    targets[1]
                } else if forward {
                    targets[0]
                } else {
                    *targets.last().unwrap()
                }
            }
        };
        self.overlays.kbd_focus = Some(next);
        self.kbd_focus_apply_gpui_focus(window, cx);
        cx.notify();
        true
    }

    /// Syncs native GPUI focus with `self.overlays.kbd_focus`: text inputs receive native focus
    /// so typing works immediately, while buttons/switches/crumbs keep focus on `root_focus_handle`
    /// so `Space`/`Enter`/`Tab` never leak into Prompt!
    pub(crate) fn kbd_focus_apply_gpui_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.overlays.kbd_focus else {
            return;
        };
        match target {
            KbdFocusTarget::LexiconSearch => {
                self.lexicon.search_input.update(cx, |inp, cx| inp.focus(window, cx));
            }
            KbdFocusTarget::ProvidersNameInput => {
                if self.llm.providers_modal_tab == ProvidersModalTab::Llm {
                    self.llm.provider_name_input.update(cx, |inp, cx| inp.focus(window, cx));
                } else {
                    self.comfy.name_input.update(cx, |inp, cx| inp.focus(window, cx));
                }
            }
            KbdFocusTarget::ProvidersUrlInput => {
                if self.llm.providers_modal_tab == ProvidersModalTab::Llm {
                    self.llm.provider_url_input.update(cx, |inp, cx| inp.focus(window, cx));
                } else {
                    self.comfy.url_input.update(cx, |inp, cx| inp.focus(window, cx));
                }
            }
            KbdFocusTarget::ProvidersKeyInput => {
                if self.llm.providers_modal_tab == ProvidersModalTab::Llm {
                    self.llm.provider_key_input.update(cx, |inp, cx| inp.focus(window, cx));
                } else {
                    self.comfy.auth_token_input.update(cx, |inp, cx| inp.focus(window, cx));
                }
            }
            KbdFocusTarget::WsDirInput => {
                self.workspace.dir_input.update(cx, |inp, cx| inp.focus(window, cx));
            }
            KbdFocusTarget::WsNewNameInput => {
                self.workspace.new_name_input.update(cx, |inp, cx| inp.focus(window, cx));
            }
            KbdFocusTarget::SkillsFilterInput => {
                self.overlays.skills_filter_input.update(cx, |inp, cx| inp.focus(window, cx));
            }
            _ => {
                self.root_focus_handle.focus(window, cx);
            }
        }
    }

    /// Clears the keyboard focus ring and returns focus cleanly to the main Prompt.
    pub(crate) fn kbd_focus_clear_to_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlays.kbd_focus = None;
        self.overlays.kbd_focus_return = None;
        self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        cx.notify();
    }

    /// Activates the currently focused chrome/breadcrumb/modal control via `Space` or `Enter`.
    pub(crate) fn kbd_focus_activate(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(target) = self.overlays.kbd_focus else {
            return false;
        };
        if target.is_text_input() {
            return false;
        }
        match target {
            // Top Bar
            KbdFocusTarget::ToggleSidebarBtn => self.toggle_sidebar(cx),
            KbdFocusTarget::ToggleTimelineBtn => self.toggle_timeline(Some(window), cx),
            KbdFocusTarget::ToggleOnlineBtn => self.request_toggle_global_online(cx),
            KbdFocusTarget::ProvidersBtn => {
                self.open_providers_modal(ProvidersModalTab::Llm, Some(window), cx);
                self.overlays.kbd_focus = Some(KbdFocusTarget::ProvidersTabLlm);
                self.kbd_focus_apply_gpui_focus(window, cx);
            }
            KbdFocusTarget::SkillsBtn => {
                self.toggle_skills_modal_in_window(Some(window), cx);
                if self.overlays.skills_modal_open {
                    self.overlays.kbd_focus = Some(KbdFocusTarget::SkillsFilterInput);
                }
            }
            KbdFocusTarget::WorkspaceBtn => {
                self.toggle_workspace_panel(Some(window), cx);
                if self.workspace.panel_open {
                    self.overlays.kbd_focus = Some(KbdFocusTarget::WsDirInput);
                    self.kbd_focus_apply_gpui_focus(window, cx);
                }
            }
            KbdFocusTarget::FontsBtn => {
                self.toggle_font_modal(Some(window), cx);
                if self.overlays.font_modal_open {
                    self.overlays.kbd_focus = Some(KbdFocusTarget::FontsUiPicker);
                    self.kbd_focus_apply_gpui_focus(window, cx);
                }
            }
            KbdFocusTarget::ThemeBtn => self.toggle_theme_mode(window, cx),
            KbdFocusTarget::ZenBtn => self.toggle_zen_mode(window, cx),
            KbdFocusTarget::ToggleDocBtn => self.toggle_doc_column(cx),
            KbdFocusTarget::ToggleCollageBtn => self.toggle_collage_layout(cx),
            KbdFocusTarget::AboutBtn => {
                self.overlays.about_modal_open = !self.overlays.about_modal_open;
                cx.notify();
            }
            KbdFocusTarget::SwapBarModeBtn => self.toggle_config_bar_mode(window, cx),
            KbdFocusTarget::BarPicker(pk) => {
                self.overlays.kbd_focus_return = Some(target);
                self.open_picker(pk, window, cx);
            }
            KbdFocusTarget::RefreshModelsBtn => {
                self.refresh_models(cx);
                self.refresh_gpu_telemetry(cx);
            }
            KbdFocusTarget::PreloadModelBtn => self.preload_model(cx),
            KbdFocusTarget::CycleCtxBtn => self.cycle_ctx(cx),
            KbdFocusTarget::CycleTempBtn => self.cycle_temp(cx),
            KbdFocusTarget::CycleRepBtn => self.cycle_repeat(cx),
            KbdFocusTarget::ComfyNegPromptBtn => {
                if self.comfy.negative_popover_open.is_some() {
                    self.close_negative_prompt_popover(window, cx);
                } else {
                    self.open_negative_prompt_popover(NegativePromptScope::Workflow, window, cx);
                }
            }

            // Document Bar & Breadcrumbs (single stop per crumb!)
            KbdFocusTarget::DocInsertPathBtn => {
                self.insert_focused_dataspace_path(true, window, cx);
            }
            KbdFocusTarget::DocCrumb(pk) => {
                self.overlays.kbd_focus_return = Some(target);
                self.open_picker(pk, window, cx);
            }
            KbdFocusTarget::DocExpandBtn => {
                self.toggle_maximize_pane(MaximizedPane::Document, window, cx);
            }
            KbdFocusTarget::DocCloseBtn => {
                self.toggle_doc_column(cx);
                self.kbd_focus_clear_to_prompt(window, cx);
            }
            KbdFocusTarget::DocDiscussedChip => {
                self.return_to_previous_doc(window, cx);
            }
            KbdFocusTarget::DocPinBtn => {
                if let Some(pin) = self.current_focus_workspace_pin() {
                    self.toggle_workspace_pin(pin, cx);
                }
            }
            KbdFocusTarget::DocYankBtn => {
                self.overlays.kbd_focus = None;
                self.start_edit_ws_snippet_in_prompt(None, window, cx);
            }
            KbdFocusTarget::DocEditBtn => {
                self.overlays.kbd_focus = None;
                self.start_edit_ws_file_in_prompt(None, window, cx);
            }
            KbdFocusTarget::DocExportBtn => {
                self.overlays.kbd_focus_return = Some(target);
                self.open_picker(PickerKind::ExportDoc, window, cx);
            }
            KbdFocusTarget::DocHistoryBtn => {
                if self.doc.history_open {
                    self.close_doc_history(cx);
                } else {
                    self.open_doc_history(None, cx);
                }
            }

            // Results / Prompt Switches & Send
            KbdFocusTarget::ToggleMarkdownBtn => self.toggle_markdown(window, cx),
            KbdFocusTarget::ToggleBriefBtn => self.toggle_brief(window, cx),
            KbdFocusTarget::ToggleImagesBtn => self.toggle_images(cx),
            KbdFocusTarget::ToggleThinkingBtn => self.toggle_thinking(cx),
            KbdFocusTarget::ToggleDiffusionBtn => self.toggle_diffusion(cx),
            KbdFocusTarget::ToggleSearchBtn => self.toggle_online(cx),
            KbdFocusTarget::ToggleVimBtn => self.toggle_vim_mode(window, cx),
            KbdFocusTarget::ToggleSpellBtn => self.toggle_spellcheck(cx),
            KbdFocusTarget::ToggleGrammarBtn => self.toggle_grammar(cx),
            KbdFocusTarget::SendOrStopBtn => {
                if self.llm.busy || self.comfy.busy {
                    self.stop_generation(cx);
                } else {
                    self.overlays.kbd_focus = None;
                    self.send_prompt(window, cx);
                }
            }

            // Sidebar
            KbdFocusTarget::SidebarSortNameBtn => self.toggle_session_sort(SessionSortBy::Name, cx),
            KbdFocusTarget::SidebarSortRecentBtn => {
                self.toggle_session_sort(SessionSortBy::Recent, cx)
            }
            KbdFocusTarget::SidebarSession(idx) => {
                if let Some(sid) = self.sessions.get(idx).map(|s| s.id.clone()) {
                    self.select_session(sid, window, cx);
                }
            }
            KbdFocusTarget::SidebarNewSessionBtn => self.create_new_session(window, cx),
            KbdFocusTarget::SidebarDupSessionBtn => self.duplicate_active_session(window, cx),
            KbdFocusTarget::SidebarRenameSessionBtn => {
                self.overlays.kbd_focus = None;
                self.start_rename_session(window, cx);
            }
            KbdFocusTarget::SidebarDeleteSessionBtn => self.request_delete_active_session(cx),

            // Lexicon Popover
            KbdFocusTarget::LexiconRegisterCycle => self.cycle_lexicon_register(cx),
            KbdFocusTarget::LexiconToggleFullDef => {
                self.lexicon.tab_full_def = !self.lexicon.tab_full_def;
                cx.notify();
            }
            KbdFocusTarget::LexiconAiFit => self.run_lexicon_ai_fit(cx),
            KbdFocusTarget::LexiconWordWeb => {
                let word = self.active_lexicon_word().unwrap_or_default();
                self.lexicon.open = false;
                self.overlays.kbd_focus = None;
                self.open_word_in_deck_web(word, Some(window), cx);
            }
            KbdFocusTarget::LexiconClose => {
                self.lexicon.open = false;
                self.lexicon.help_open = false;
                self.kbd_focus_clear_to_prompt(window, cx);
            }

            // Providers Modal
            KbdFocusTarget::ProvidersTabLlm => {
                self.save_current_comfy_profile_edit(cx);
                self.llm.providers_modal_tab = ProvidersModalTab::Llm;
                cx.notify();
            }
            KbdFocusTarget::ProvidersTabComfy => {
                self.save_current_provider_edit(cx);
                self.llm.providers_modal_tab = ProvidersModalTab::ComfyUi;
                cx.notify();
            }
            KbdFocusTarget::ProvidersProfilePicker => {
                let pk = if self.llm.providers_modal_tab == ProvidersModalTab::Llm {
                    PickerKind::ProviderEditProfile
                } else {
                    PickerKind::ComfyEditProfile
                };
                self.overlays.kbd_focus_return = Some(target);
                self.open_picker(pk, window, cx);
            }
            KbdFocusTarget::ProvidersAddPreset => {
                let pk = if self.llm.providers_modal_tab == ProvidersModalTab::Llm {
                    PickerKind::ProviderAddPreset
                } else {
                    PickerKind::ComfyAddPreset
                };
                self.overlays.kbd_focus_return = Some(target);
                self.open_picker(pk, window, cx);
            }
            KbdFocusTarget::ProvidersProtoOrAuth => {
                let pk = if self.llm.providers_modal_tab == ProvidersModalTab::Llm {
                    PickerKind::ProviderProtocol
                } else {
                    PickerKind::ComfyAuthMode
                };
                self.overlays.kbd_focus_return = Some(target);
                self.open_picker(pk, window, cx);
            }
            KbdFocusTarget::ProvidersTimeout => {
                let pk = if self.llm.providers_modal_tab == ProvidersModalTab::Llm {
                    PickerKind::ProviderTimeout
                } else {
                    PickerKind::ComfyTimeout
                };
                self.overlays.kbd_focus_return = Some(target);
                self.open_picker(pk, window, cx);
            }
            KbdFocusTarget::ProvidersTestBtn => {
                if self.llm.providers_modal_tab == ProvidersModalTab::Llm {
                    self.save_current_provider_edit(cx);
                    self.test_edited_provider_connection(cx);
                } else {
                    self.save_current_comfy_profile_edit(cx);
                    self.test_comfy_connection(window, cx);
                }
            }
            KbdFocusTarget::ProvidersCloseBtn => {
                self.comfy.modal_open = false;
                self.kbd_focus_clear_to_prompt(window, cx);
            }

            // Fonts / Workspace / Skills Modals
            KbdFocusTarget::FontsUiPicker => {
                self.overlays.kbd_focus_return = Some(target);
                self.open_picker(PickerKind::UiFont, window, cx);
            }
            KbdFocusTarget::FontsMonoPicker => {
                self.overlays.kbd_focus_return = Some(target);
                self.open_picker(PickerKind::MonoFont, window, cx);
            }
            KbdFocusTarget::FontsDocPicker => {
                self.overlays.kbd_focus_return = Some(target);
                self.open_picker(PickerKind::DocFont, window, cx);
            }
            KbdFocusTarget::FontsCloseBtn => {
                self.overlays.font_modal_open = false;
                self.kbd_focus_clear_to_prompt(window, cx);
            }
            KbdFocusTarget::WsCloseBtn => {
                self.workspace.panel_open = false;
                self.kbd_focus_clear_to_prompt(window, cx);
            }
            KbdFocusTarget::SkillsCloseBtn => {
                self.overlays.skills_modal_open = false;
                self.kbd_focus_clear_to_prompt(window, cx);
            }
            KbdFocusTarget::LexiconSearch
            | KbdFocusTarget::ProvidersNameInput
            | KbdFocusTarget::ProvidersUrlInput
            | KbdFocusTarget::ProvidersKeyInput
            | KbdFocusTarget::WsDirInput
            | KbdFocusTarget::WsNewNameInput
            | KbdFocusTarget::SkillsFilterInput => return false,
        }
        true
    }
}
