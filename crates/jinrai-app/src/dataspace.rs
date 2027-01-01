use crate::*;

impl JinraiApp {
    pub(crate) fn reset_doc_md_scroll(&self, cx: &mut Context<Self>) {
        self.doc.md_state.update(cx, |st, cx| {
            st.list_state().scroll_to(gpui_kit::gpui::ListOffset {
                item_ix: 0,
                offset_in_item: px(0.),
            });
            cx.notify();
        });
    }


    pub(crate) fn scroll_table_col_into_view(&self, col_idx: usize) -> bool {
        let vp_w = f32::from(self.doc.table_h_scroll.bounds().size.width);
        let spans = self.doc.table_col_x_spans.borrow();
        let Some(&(col_left, col_right)) = spans.get(col_idx) else {
            return false;
        };
        if vp_w <= 1.0 {
            return false;
        }
        let cur_x = -f32::from(self.doc.table_h_scroll.offset().x);
        let mut next_x = cur_x;
        let gutter = 42.0;
        if col_left < cur_x + gutter {
            next_x = (col_left - gutter).max(0.0);
        } else if col_right > cur_x + vp_w {
            next_x = (col_right - vp_w + 16.0).max(0.0);
        }
        if (next_x - cur_x).abs() > 0.5 {
            self.doc.table_h_scroll.set_offset(point(px(-next_x), px(0.)));
        }
        true
    }


    pub(crate) fn scroll_table_row_col_into_view(
        &mut self,
        row_opt: Option<usize>,
        col_opt: Option<usize>,
        align_top: bool,
    ) {
        if let Some(r) = row_opt {
            let page = r / TABLE_PAGE_SIZE;
            let local_idx = r % TABLE_PAGE_SIZE;
            let page_changed = self.doc.active_table_page != page;
            self.doc.active_table_page = page;
            let needs_reapply =
                page_changed || self.doc.table_scroll.bounds_for_item(local_idx).is_none();
            let target_idx = if align_top {
                local_idx.saturating_sub(2)
            } else {
                local_idx
            };
            if align_top {
                self.doc.table_scroll.scroll_to_top_of_item(target_idx);
            } else {
                self.doc.table_scroll.scroll_to_item(target_idx);
            }
            if needs_reapply {
                self.doc.pending_table_scroll = Some((target_idx, align_top));
            }
        }
        if let Some(c) = col_opt
            && !self.scroll_table_col_into_view(c)
        {
            self.doc.pending_table_h_col = Some(c);
        }
    }


    pub(crate) fn scroll_structured_line_into_view(
        &mut self,
        line_1based: usize,
        span_lines: usize,
        align_top: bool,
    ) {
        let zero_based = line_1based.saturating_sub(1);
        let page = zero_based / STRUCTURED_PAGE_SIZE;
        let local_idx = zero_based % STRUCTURED_PAGE_SIZE;
        let page_changed = self.doc.active_structured_page != page;
        self.doc.active_structured_page = page;

        let item_bounds = if page_changed {
            None
        } else {
            self.doc.structured_scroll.bounds_for_item(local_idx)
        };

        if align_top || item_bounds.is_none() {
            let top_idx = local_idx.saturating_sub(2);
            self.doc.structured_scroll.scroll_to_top_of_item(top_idx);
            if page_changed || item_bounds.is_none() {
                self.doc.pending_structured_scroll = Some((top_idx, true));
            }
            return;
        }

        // Same page with measured bounds: if stepping DOWN into a multi-line node
        // below the viewport, align near the top so its body is visible instead of
        // only its opening line at the very bottom pixel.
        let vp = self.doc.structured_scroll.bounds();
        let off_y = self.doc.structured_scroll.offset().y;
        let b = item_bounds.unwrap();
        let vis_bottom = b.bottom() + off_y;
        if span_lines > 1 && vp.size.height > px(0.) && vis_bottom > vp.bottom() {
            let top_idx = local_idx.saturating_sub(2);
            self.doc.structured_scroll.scroll_to_top_of_item(top_idx);
        } else {
            self.doc.structured_scroll.scroll_to_item(local_idx);
        }
    }


    pub(crate) fn flush_pending_doc_scrolls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tbl = self.doc.pending_table_scroll.take();
        let tbl_h = self.doc.pending_table_h_col.take();
        let st = self.doc.pending_structured_scroll.take();
        if tbl.is_none() && tbl_h.is_none() && st.is_none() {
            return;
        }
        let weak = cx.weak_entity();
        window.on_next_frame(move |_, cx| {
            let _ = weak.update(cx, |this, cx| {
                if let Some((idx, align_top)) = tbl {
                    if align_top {
                        this.doc.table_scroll.scroll_to_top_of_item(idx);
                    } else {
                        this.doc.table_scroll.scroll_to_item(idx);
                    }
                }
                if let Some(col_idx) = tbl_h {
                    let _ = this.scroll_table_col_into_view(col_idx);
                }
                if let Some((idx, align_top)) = st {
                    if align_top {
                        this.doc.structured_scroll.scroll_to_top_of_item(idx);
                    } else {
                        this.doc.structured_scroll.scroll_to_item(idx);
                    }
                }
                cx.notify();
            });
        });
    }


    pub(crate) fn refresh_active_md_sections(&mut self, rel: &str, content: &str) {
        if StructuredFormat::from_path(std::path::Path::new(rel)).is_some()
            || is_table_path(std::path::Path::new(rel))
            || is_readonly_doc_path(std::path::Path::new(rel))
        {
            self.doc.active_md_tree = MarkdownTree::default();
            self.doc.active_md_node = None;
            self.doc.active_md_sections.clear();
            self.doc.active_md_section = None;
            self.doc.active_md_para = None;
            self.doc.active_md_sent = None;
            self.doc.active_md_word = None;
            return;
        }
        let prev_path = self
            .doc
            .active_md_node
            .and_then(|id| self.doc.active_md_tree.get(id))
            .map(|n| n.path.clone());
        let prev_slug = self
            .doc.active_md_section
            .and_then(|i| self.doc.active_md_sections.get(i))
            .map(|s| s.slug.clone());
        self.doc.active_md_tree = parse_markdown_tree(content);
        self.doc.active_md_sections = index_markdown_sections(content);
        self.doc.active_md_node = prev_path.and_then(|p| {
            self.doc
                .active_md_tree
                .nodes
                .iter()
                .find(|n| n.path == p)
                .map(|n| n.id)
        });
        self.doc.active_md_section = prev_slug.and_then(|slug| {
            self.doc.active_md_sections
                .iter()
                .position(|s| s.slug == slug)
        });
    }

    pub(crate) fn select_md_node(
        &mut self,
        node_id: Option<usize>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let valid_id = node_id.filter(|&id| id < self.doc.active_md_tree.nodes.len());
        let changed = self.doc.active_md_node != valid_id
            || self.doc.active_md_sent.is_some()
            || self.doc.active_md_word.is_some();
        self.doc.active_md_node = valid_id;
        self.doc.active_md_sent = None;
        self.doc.active_md_word = None;

        if let Some(id) = valid_id {
            let chain = self.doc.active_md_tree.ancestor_chain(id);
            self.workspace.dataspace_depth = (chain.len() as u8).max(1);
            // Mirror `active_md_section` (direct or closest enclosing Section) and `active_md_para`
            let sec_line = chain.iter().rev().find_map(|&cid| {
                let n = self.doc.active_md_tree.get(cid)?;
                n.is_section().then_some(n.line_start)
            });
            self.doc.active_md_section = sec_line.and_then(|ls| {
                self.doc
                    .active_md_sections
                    .iter()
                    .position(|s| s.line_start == ls)
            });
            self.doc.active_md_para = match self.doc.active_md_tree.get(id).map(|n| &n.kind) {
                Some(MarkdownNodeKind::Paragraph { index }) => Some(*index),
                _ => None,
            };
        } else {
            self.doc.active_md_section = None;
            self.doc.active_md_para = None;
        }

        self.sync_doc_views(window, cx);
        if changed {
            self.reset_doc_md_scroll(cx);
        }
        let label = valid_id
            .and_then(|id| self.doc.active_md_tree.get(id))
            .map(|n| {
                let down_hint = if !n.children.is_empty() {
                    "Alt+↓ enters children"
                } else if n.supports_prose_descent() {
                    "Alt+↓ for sentences"
                } else {
                    "leaf block"
                };
                format!(
                    "{} ({}) — {down_hint} • Alt+Shift+E to yank",
                    n.path,
                    n.line_span_label()
                )
            })
            .unwrap_or_else(|| {
                format!(
                    "Outline ({} top-level)",
                    self.doc.active_md_tree.roots.len()
                )
            });
        self.status_text = SharedString::from(sc_hint(label));
        cx.notify();
    }


    pub(crate) fn select_md_section(
        &mut self,
        section_idx: Option<usize>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if let Some(idx) = section_idx
            && let Some(sec) = self.doc.active_md_sections.get(idx)
            && let Some(node) = self
                .doc
                .active_md_tree
                .nodes
                .iter()
                .find(|n| n.is_section() && n.line_start == sec.line_start)
        {
            let nid = node.id;
            self.select_md_node(Some(nid), window, cx);
            return;
        }
        if section_idx.is_none() {
            self.select_md_node(None, window, cx);
            return;
        }
        let valid_idx = section_idx.filter(|&i| i < self.doc.active_md_sections.len());
        self.doc.active_md_section = valid_idx;
        self.doc.active_md_para = None;
        self.doc.active_md_sent = None;
        self.doc.active_md_word = None;
        self.sync_doc_views(window, cx);
        cx.notify();
    }

    /// Phase 1.2 Dataspace v2: True when Column 2 holds a Markdown or plain-text prose document.
    pub(crate) fn is_plain_prose_doc(&self) -> bool {
        self.workspace.active_doc.is_some()
            && self.doc.active_table.is_none()
            && self.doc.active_structured.is_none()
            && self.doc.active_pdf.is_none()
            && self.doc.active_html.is_none()
            && self.doc.active_word.is_none()
            && self.doc.active_deck.is_none()
    }

    pub(crate) fn active_md_paragraphs(&self) -> Vec<MarkdownParagraph> {
        let sec = self
            .doc
            .active_md_section
            .and_then(|i| self.doc.active_md_sections.get(i));
        index_markdown_paragraphs(self.doc.content.as_ref(), sec)
    }

    pub(crate) fn active_md_sentences(&self) -> Vec<MarkdownSentence> {
        if let Some(nid) = self.doc.active_md_node
            && self
                .doc
                .active_md_tree
                .get(nid)
                .is_some_and(|n| n.supports_prose_descent())
        {
            return self
                .doc
                .active_md_tree
                .sentences_for_node(nid, self.doc.content.as_ref());
        }
        let Some(p_idx) = self.doc.active_md_para else {
            return Vec::new();
        };
        let paras = self.active_md_paragraphs();
        let Some(para) = paras.get(p_idx.saturating_sub(1)) else {
            return Vec::new();
        };
        index_paragraph_sentences(self.doc.content.as_ref(), para)
    }

    pub(crate) fn active_md_words(&self) -> Vec<MarkdownWord> {
        let Some(s_idx) = self.doc.active_md_sent else {
            return Vec::new();
        };
        let sents = self.active_md_sentences();
        let Some(sent) = sents.get(s_idx.saturating_sub(1)) else {
            return Vec::new();
        };
        index_sentence_words(self.doc.content.as_ref(), sent)
    }

    pub(crate) fn select_md_para(
        &mut self,
        para_1b: Option<usize>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if let Some(p) = para_1b {
            // Prefer selecting the real `Paragraph` node inside the current section (or doc root)
            let parent_sec = self.doc.active_md_node.and_then(|nid| {
                self.doc
                    .active_md_tree
                    .ancestor_chain(nid)
                    .into_iter()
                    .rev()
                    .find(|&id| {
                        self.doc
                            .active_md_tree
                            .get(id)
                            .is_some_and(|n| n.is_section())
                    })
            });
            let matching_node = self
                .doc
                .active_md_tree
                .children_of(parent_sec)
                .iter()
                .copied()
                .find(|&cid| {
                    matches!(
                        self.doc.active_md_tree.get(cid).map(|n| &n.kind),
                        Some(MarkdownNodeKind::Paragraph { index }) if *index == p
                    )
                })
                .or_else(|| {
                    self.doc
                        .active_md_tree
                        .nodes
                        .iter()
                        .filter(|n| matches!(n.kind, MarkdownNodeKind::Paragraph { .. }))
                        .nth(p.saturating_sub(1))
                        .map(|n| n.id)
                });
            if let Some(nid) = matching_node {
                self.select_md_node(Some(nid), window, cx);
                return;
            }
        }
        let paras = self.active_md_paragraphs();
        let valid = para_1b.filter(|&p| p >= 1 && p <= paras.len());
        let changed = self.doc.active_md_para != valid
            || self.doc.active_md_sent.is_some()
            || self.doc.active_md_word.is_some();
        self.doc.active_md_para = valid;
        self.doc.active_md_sent = None;
        self.doc.active_md_word = None;
        let base_depth = self.md_ancestor_chain().len() as u8;
        if let Some(p) = valid {
            self.workspace.dataspace_depth = (base_depth + 1).max(1);
            let preview = paras
                .get(p - 1)
                .map(|mp| mp.preview.as_str())
                .unwrap_or("");
            self.status_text = SharedString::from(format!(
                "Paragraph paragraph[{p}/{}]: {preview} — Alt+↓ for sentences • Alt+Shift+E to yank",
                paras.len()
            ));
        } else if base_depth == 0 {
            self.workspace.dataspace_depth = 0;
            let fname = self.workspace.active_doc.as_deref().unwrap_or("Workspace");
            self.status_text = SharedString::from(sc_hint(format!(
                "Depth 0 (Files): {fname} — Alt+←/→ cycles files"
            )));
        } else {
            self.workspace.dataspace_depth = base_depth;
        }
        self.sync_doc_views(window, cx);
        if changed {
            self.reset_doc_md_scroll(cx);
        }
        cx.notify();
    }

    pub(crate) fn select_md_sent(
        &mut self,
        sent_1b: Option<usize>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let sents = self.active_md_sentences();
        let valid = sent_1b.filter(|&s| s >= 1 && s <= sents.len());
        let changed = self.doc.active_md_sent != valid || self.doc.active_md_word.is_some();
        self.doc.active_md_sent = valid;
        self.doc.active_md_word = None;
        let base_depth = self.md_ancestor_chain().len() as u8;
        if let Some(s) = valid {
            self.workspace.dataspace_depth = (base_depth + 1).max(2);
            let preview = sents
                .get(s - 1)
                .map(|ms| ms.preview.as_str())
                .unwrap_or("");
            self.status_text = SharedString::from(sc_hint(format!(
                "Sentence sentence[{s}/{}]: {preview} — Alt+↓ for words • Alt+Shift+E to yank",
                sents.len()
            )));
        } else {
            self.workspace.dataspace_depth = base_depth.max(1);
            if let Some(node) = self
                .doc
                .active_md_node
                .and_then(|id| self.doc.active_md_tree.get(id))
            {
                self.status_text = SharedString::from(sc_hint(format!(
                    "{} ({}) — Alt+↓ for sentences",
                    node.path,
                    node.line_span_label()
                )));
            }
        }
        self.sync_doc_views(window, cx);
        if changed {
            self.reset_doc_md_scroll(cx);
        }
        cx.notify();
    }

    pub(crate) fn select_md_word(
        &mut self,
        word_1b: Option<usize>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let words = self.active_md_words();
        let valid = word_1b.filter(|&w| w >= 1 && w <= words.len());
        let changed = self.doc.active_md_word != valid;
        self.doc.active_md_word = valid;
        let base_depth = self.md_ancestor_chain().len() as u8
            + u8::from(self.doc.active_md_sent.is_some());
        if let Some(w) = valid {
            self.workspace.dataspace_depth = (base_depth + 1).max(3);
            let w_txt = words.get(w - 1).map(|mw| mw.text.as_str()).unwrap_or("");
            self.status_text = SharedString::from(sc_hint(format!(
                "Word word[{w}/{}]: {w_txt} — Alt+Shift+E to yank",
                words.len()
            )));
        } else {
            self.workspace.dataspace_depth = base_depth.max(2);
            if let Some(s) = self.doc.active_md_sent {
                self.status_text = SharedString::from(sc_hint(format!(
                    "Sentence sentence[{s}] — Alt+←/→ steps sentences • Alt+↓ for words"
                )));
            }
        }
        self.sync_doc_views(window, cx);
        if changed {
            self.reset_doc_md_scroll(cx);
        }
        cx.notify();
    }


    pub(crate) fn refresh_active_structured_from_doc(&mut self, rel: &str, content: &str) {
        let Some(fmt) = StructuredFormat::from_path(std::path::Path::new(rel)) else {
            self.doc.active_structured = None;
            self.doc.active_structured_node = None;
            self.doc.active_structured_page = 0;
            self.doc.pending_structured_scroll = None;
            return;
        };
        let same_doc = self
            .doc.active_structured
            .as_ref()
            .is_some_and(|d| d.rel_path == rel);
        let prev_path = self
            .doc.active_structured
            .as_ref()
            .filter(|d| d.rel_path == rel)
            .and_then(|d| {
                self.doc.active_structured_node
                    .and_then(|idx| d.nodes.get(idx))
                    .map(|n| n.path.clone())
            });
        let doc = analyze_structured_doc(rel, content, fmt);
        let next_node = if self.workspace.dataspace_depth == 0 {
            None
        } else {
            prev_path
                .and_then(|p| doc.nodes.iter().position(|n| n.path == p))
                .or_else(|| (!doc.nodes.is_empty()).then_some(0))
        };
        let total_pages = doc
            .line_index
            .line_count()
            .div_ceil(STRUCTURED_PAGE_SIZE)
            .max(1);
        if !same_doc || self.doc.active_structured_page >= total_pages {
            self.doc.active_structured_page = 0;
            self.doc.structured_scroll.scroll_to_item(0);
            self.doc.pending_structured_scroll = None;
        }
        self.doc.active_structured_node = next_node;
        self.doc.active_structured = Some(doc);
    }


    pub(crate) fn jump_to_structured_line(&mut self, line_1based: usize, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.active_structured.as_ref() else {
            return;
        };
        let total_lines = doc.line_index.line_count().max(1);
        let line = line_1based.clamp(1, total_lines);
        let node_idx = doc.innermost_node_at_line(line);
        let (node_label, span_lines, node_depth) = node_idx
            .and_then(|i| doc.nodes.get(i))
            .map(|n| {
                (
                    format!(" ({})", n.path),
                    n.line_end.saturating_sub(n.line_start) + 1,
                    (n.depth as u8).max(1),
                )
            })
            .unwrap_or_else(|| (String::new(), 1, 0));
        self.doc.active_structured_node = node_idx;
        if node_depth > 0 {
            self.workspace.dataspace_depth = node_depth;
        }
        self.scroll_structured_line_into_view(line, span_lines, true);
        self.status_text = SharedString::from(format!("Jumped to L{line}{node_label}"));
        cx.notify();
    }


    pub(crate) fn jump_to_structured_target(&mut self, raw_query: &str, cx: &mut Context<Self>) -> bool {
        let q = raw_query.trim();

        // 1. Structured Data (JSON / YAML / TOML / XML)
        if let Some(doc) = self.doc.active_structured.as_ref().cloned() {
            if q.is_empty() {
                self.status_text = SharedString::from(format!(
                    "Usage: /go <key|path|L42> ({} indexed nodes in {})",
                    doc.nodes.len(),
                    doc.rel_path
                ));
                cx.notify();
                return false;
            }
            let stripped = q
                .strip_prefix('L')
                .or_else(|| q.strip_prefix('l'))
                .unwrap_or(q);
            if let Ok(line_num) = stripped.parse::<usize>()
                && line_num >= 1
            {
                self.jump_to_structured_line(line_num, cx);
                return true;
            }
            if let Some(node) = doc.find_node_by_target(q).cloned() {
                let idx = doc.nodes.iter().position(|n| {
                    n.path == node.path
                        && n.line_start == node.line_start
                        && n.entry_start == node.entry_start
                });
                self.doc.active_structured_node = idx;
                if idx.is_some() && self.workspace.dataspace_depth == 0 {
                    self.workspace.dataspace_depth = 1;
                }
                let span_lines = node.line_end.saturating_sub(node.line_start) + 1;
                self.scroll_structured_line_into_view(node.line_start, span_lines, true);
                self.status_text = SharedString::from(format!(
                    "Jumped to {} ({})",
                    node.path,
                    node.line_span_label()
                ));
                cx.notify();
                return true;
            }
            self.status_text = SharedString::from(format!(
                "No node matching '{q}' in {}",
                doc.rel_path
            ));
            cx.notify();
            return false;
        }

        // 2. Tabular Data (CSV / TSV / Excel .xlsx / .xls / .ods)
        if let Some(wb) = self.doc.active_table.as_ref().cloned() {
            if q.is_empty() {
                self.status_text = SharedString::from(format!(
                    "Usage: /go <Sheet.cell[B2] | Sheet.row[2] | Sheet.column[revenue] | Sheet.range[A1:D4] | Sheet> in {}",
                    wb.rel_path
                ));
                cx.notify();
                return false;
            }
            let bare_sheet = q.trim_end_matches(['/', '!', '.']);
            if let Some(sheet_idx) = wb.sheet_index_by_name(bare_sheet) {
                let name = wb.sheets[sheet_idx].name.clone();
                self.doc.active_table_sheet = sheet_idx;
                self.doc.active_table_page = 0;
                self.doc.active_table_selected_row = None;
                self.doc.active_table_selected_col = None;
                self.doc.active_table_selected_cell = None;
                self.workspace.dataspace_depth = 1;
                self.doc.table_scroll.scroll_to_item(0);
                self.doc.table_h_scroll.set_offset(point(px(0.), px(0.)));
                self.doc.pending_table_scroll = None;
                self.doc.pending_table_h_col = None;
                self.refresh_predictive_sources();
                self.status_text = SharedString::from(format!("Jumped to worksheet '{name}'"));
                cx.notify();
                return true;
            }
            if let Some(target) = parse_table_snippet_target(&wb, self.doc.active_table_sheet, q) {
                let label = target.display_label(&wb);
                self.doc.active_table_sheet = target.sheet_idx();
                match &target {
                    TableSnippetTarget::Column { col_idx, .. } => {
                        self.doc.active_table_selected_col = Some(*col_idx);
                        self.doc.active_table_selected_row = None;
                        self.doc.active_table_selected_cell = None;
                        self.doc.active_table_axis_is_col = true;
                        self.workspace.dataspace_depth = 2;
                        self.scroll_table_row_col_into_view(None, Some(*col_idx), false);
                    }
                    TableSnippetTarget::Row { row_idx, .. } => {
                        self.doc.active_table_selected_row = Some(*row_idx);
                        self.doc.active_table_selected_col = None;
                        self.doc.active_table_selected_cell = None;
                        self.doc.active_table_axis_is_col = false;
                        self.workspace.dataspace_depth = 2;
                        self.scroll_table_row_col_into_view(Some(*row_idx), None, true);
                    }
                    TableSnippetTarget::Cell {
                        row_idx, col_idx, ..
                    } => {
                        self.doc.active_table_selected_col = Some(*col_idx);
                        self.doc.active_table_selected_row = *row_idx;
                        self.doc.active_table_selected_cell = row_idx.map(|r| (r, *col_idx));
                        self.workspace.dataspace_depth = 3;
                        self.scroll_table_row_col_into_view(*row_idx, Some(*col_idx), true);
                    }
                    TableSnippetTarget::Range { c1, .. } => {
                        self.doc.active_table_selected_col = Some(*c1);
                        let focus_r = target.focus_data_row(&wb);
                        self.doc.active_table_selected_row = focus_r;
                        self.doc.active_table_selected_cell = focus_r.map(|r| (r, *c1));
                        self.workspace.dataspace_depth = 3;
                        self.scroll_table_row_col_into_view(focus_r, Some(*c1), true);
                    }
                }
                let val_preview = if matches!(target, TableSnippetTarget::Cell { .. }) {
                    extract_table_snippet(&wb, &target)
                        .ok()
                        .map(|(_, v)| {
                            if v.is_empty() {
                                " = (empty)".to_string()
                            } else {
                                format!(" = {v}")
                            }
                        })
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                self.refresh_predictive_sources();
                self.status_text = SharedString::from(format!(
                    "Jumped to {label}{val_preview} — Alt+Shift+E or `/yank {q}` to yank"
                ));
                cx.notify();
                return true;
            }
            let msg = zero_based_axis_hint(q)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    format!(
                        "No sheet, cell, row, or column matching '{q}' in {} (try row[1], column[1], column[A], or column[<header>])",
                        wb.rel_path
                    )
                });
            self.status_text = SharedString::from(msg);
            cx.notify();
            return false;
        }

        // 3. Read-Only PDF, HTML, Word/ODT & Slide Decks (unified with `/page`)
        if self.doc.active_pdf.is_some()
            || self.doc.active_html.is_some()
            || self.doc.active_word.is_some()
            || self.doc.active_deck.is_some()
        {
            self.jump_to_page_or_section(q, None, cx);
            return true;
        }

        // 4. Markdown / Prose Documents (Hierarchical document-order MarkdownTree & L<line> jumps!)
        if let Some(rel) = self.workspace.active_doc.clone() {
            if self.doc.active_md_tree.is_empty() {
                let raw_doc = self.doc.content.clone();
                self.refresh_active_md_sections(&rel, raw_doc.as_ref());
            }
            if q.is_empty() {
                self.status_text = SharedString::from(format!(
                    "Usage: /go <section.sub.list[1].item[2] | #heading | L42 | all> ({} top-level nodes in {rel})",
                    self.doc.active_md_tree.roots.len()
                ));
                cx.notify();
                return false;
            }
            if q.eq_ignore_ascii_case("all") || q == "0" {
                self.select_md_node(None, None, cx);
                return true;
            }
            if self.doc.active_md_tree.is_empty() {
                self.status_text = SharedString::from(format!(
                    "No Markdown blocks indexed in {rel} — press Alt+E to edit full file"
                ));
                cx.notify();
                return false;
            }
            if let Some((node_id, sent_range, word_range)) =
                self.doc.active_md_tree.resolve_with_prose_tail(q)
            {
                let (node_path, node_span) = self
                    .doc
                    .active_md_tree
                    .get(node_id)
                    .map(|n| (n.path.clone(), n.line_span_label()))
                    .unwrap_or_else(|| (q.to_string(), String::new()));
                self.select_md_node(Some(node_id), None, cx);
                if let Some((s1, _)) = sent_range {
                    self.select_md_sent(Some(s1), None, cx);
                }
                if let Some((w1, _)) = word_range {
                    self.select_md_word(Some(w1), None, cx);
                }
                let stripped_ln = q
                    .strip_prefix('L')
                    .or_else(|| q.strip_prefix('l'))
                    .unwrap_or(q);
                if (q.starts_with('L') || q.starts_with('l'))
                    && let Ok(line_num) = stripped_ln.parse::<usize>()
                {
                    self.status_text = SharedString::from(format!(
                        "Jumped to L{line_num} in {node_path} ({node_span})"
                    ));
                    cx.notify();
                }
                return true;
            }
            let msg = zero_based_axis_hint(q)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    format!(
                        "No Markdown node matching '{q}' in {rel} (use dotted paths like section.list[1].item[2], #slug, L42, or `/go all`)"
                    )
                });
            self.status_text = SharedString::from(msg);
            cx.notify();
            return false;
        }

        self.status_text = SharedString::from("Open a Workspace document first (Ctrl+P)");
        cx.notify();
        false
    }


    pub(crate) fn format_active_structured_doc(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.active_structured.as_ref().cloned() else {
            self.status_text = SharedString::from(
                "Open a .json, .yaml/.yml, .toml, or .xml file first (Ctrl+P)",
            );
            cx.notify();
            return;
        };
        match format_structured_document(&doc.raw, doc.format) {
            Ok(formatted) => {
                if formatted == doc.raw {
                    self.status_text = SharedString::from(format!(
                        "{} is already cleanly formatted",
                        doc.rel_path
                    ));
                    cx.notify();
                    return;
                }
                self.propose_or_apply_ws_write(
                    ProposedFileWrite {
                        rel_path: doc.rel_path,
                        new_content: formatted,
                    },
                    cx,
                );
            }
            Err(err) => {
                self.status_text = SharedString::from(format!(
                    "Cannot format {}: {err}",
                    doc.rel_path
                ));
                cx.notify();
            }
        }
    }


    pub(crate) fn validate_active_structured_doc_to_results(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.doc.active_structured.as_ref().cloned() else {
            self.status_text = SharedString::from(
                "Open a .json, .yaml/.yml, .toml, or .xml file first (Ctrl+P)",
            );
            cx.notify();
            return;
        };
        let report = match &doc.validation {
            StructuredValidation::Valid {
                nodes,
                max_depth,
                lines,
            } => {
                let top: Vec<String> = doc
                    .nodes
                    .iter()
                    .filter(|n| n.depth <= 1)
                    .take(12)
                    .map(|n| format!("`{}` ({})", n.path, n.line_span_label()))
                    .collect();
                let top_line = if top.is_empty() {
                    String::new()
                } else {
                    format!("\n\n**Top-level nodes:** {}", top.join(" • "))
                };
                format!(
                    "**Valid {} ✓** — `{}`\n\n- **Lines:** {lines}\n- **Indexed nodes:** {nodes}\n- **Max depth:** {max_depth}\n- **Index time:** {:.2} ms{top_line}",
                    doc.format.label(),
                    doc.rel_path,
                    doc.parse_ms
                )
            }
            StructuredValidation::Invalid { line, col, message } => {
                self.jump_to_structured_line(*line, cx);
                let excerpt = doc
                    .raw
                    .lines()
                    .nth(line.saturating_sub(1))
                    .map(|l| format!("\n\n```{}\nL{line}: {l}\n```", doc.format.fence_lang()))
                    .unwrap_or_default();
                format!(
                    "**{} syntax error at L{line}:{col}** — `{}`\n\n> {message}{excerpt}",
                    doc.format.label(),
                    doc.rel_path
                )
            }
        };
        let sid = self.active_session_id.clone();
        if let Ok(u) = self.store.append_turn(&sid, "user", "/validate", "", "") {
            self.turns.push(u);
        }
        if let Ok(a) = self.store.append_turn(&sid, "assistant", &report, "", "") {
            self.turns.push(a);
        }
        self.sync_results_views(window, cx);
        if self.results.autoscroll {
            self.results.scroll.scroll_to_bottom();
        }
        self.status_text = SharedString::from(format!(
            "{}: {}",
            doc.rel_path,
            doc.validation.badge(doc.format)
        ));
        cx.notify();
    }


    pub(crate) fn load_pdf_workspace_doc(
        &mut self,
        rel: &str,
        open_column: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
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

        let same_doc = self.workspace.active_doc.as_deref() == Some(norm_rel.as_str());
        self.doc.active_table = None;
        self.doc.active_table_selected_row = None;
        self.doc.active_table_loading = false;
        self.doc.active_structured = None;
        self.doc.active_structured_node = None;
        self.doc.active_md_tree = MarkdownTree::default();
        self.doc.active_md_node = None;
        self.doc.active_md_sections.clear();
        self.doc.active_md_section = None;
        self.doc.active_md_para = None;
        self.doc.active_md_sent = None;
        self.doc.active_md_word = None;
        self.doc.active_html = None;
        self.doc.active_html_section = None;
        self.doc.active_word = None;
        self.doc.active_word_section = None;
        self.doc.active_deck = None;
        self.doc.active_deck_loading = false;
        self.workspace.editing_file = None;
        self.workspace.editing_snippet = None;
        self.workspace.active_doc = Some(norm_rel.clone());
        self.doc.title = SharedString::from(norm_rel.clone());
        if open_column && !self.layout.zen_mode {
            self.layout.doc_col_open = true;
        }
        self.clear_pending_ws_approvals();
        if !same_doc {
            self.doc.active_pdf_page = 0;
            self.doc.active_pdf_page_image = None;
            if self.workspace.dataspace_depth > 1 {
                self.workspace.dataspace_depth = 1;
            }
        }
        self.persist_active_workspace();

        let file_bytes = std::fs::metadata(&canon).map(|m| m.len()).unwrap_or(0);
        // Compact PDFs (<= 512 KiB) parse in <5 ms synchronously for instant opening;
        // larger PDFs ALWAYS parse off the UI thread via spawn_blocking!
        if file_bytes <= 512 * 1024 {
            match load_pdf_file(&canon, &norm_rel) {
                Ok(doc) => {
                    self.apply_loaded_pdf(doc, window, cx);
                }
                Err(err) => {
                    self.doc.active_pdf = None;
                    self.doc.active_pdf_loading = false;
                    self.status_text = SharedString::from(format!("PDF load failed: {err}"));
                    cx.notify();
                }
            }
            return;
        }

        self.doc.active_pdf_load_seq = self.doc.active_pdf_load_seq.wrapping_add(1);
        let my_seq = self.doc.active_pdf_load_seq;
        self.doc.active_pdf_loading = true;
        self.status_text = SharedString::from(format!("Extracting {norm_rel} off-thread…"));
        cx.notify();

        let rt = self.rt.clone();
        let rel_bg = norm_rel.clone();
        let (tx, rx) = tokio::sync::oneshot::channel();
        rt.spawn_blocking(move || {
            let _ = tx.send(load_pdf_file(&canon, &rel_bg));
        });
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |app, cx| {
                    if app.doc.active_pdf_load_seq != my_seq {
                        return;
                    }
                    app.doc.active_pdf_loading = false;
                    match res {
                        Ok(doc) => app.apply_loaded_pdf(doc, None, cx),
                        Err(err) => {
                            app.doc.active_pdf = None;
                            app.status_text =
                                SharedString::from(format!("PDF load failed: {err}"));
                            cx.notify();
                        }
                    }
                });
            }
        })
        .detach();
    }


    pub(crate) fn apply_loaded_pdf(
        &mut self,
        doc: LoadedPdfDoc,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let total = doc.page_count().max(1);
        if self.doc.active_pdf_page >= total {
            self.doc.active_pdf_page = 0;
        }
        let rel = doc.rel_path.clone();
        let words = doc.total_words;
        let ms = doc.parse_ms;
        let md = doc.page_markdown(self.doc.active_pdf_page);
        self.doc.active_pdf = Some(doc);
        self.doc.active_pdf_loading = false;
        self.doc.active_pdf_page_image = None;
        self.doc.content = SharedString::from(md);
        self.sync_doc_views(window, cx);
        self.doc.pdf_scroll.scroll_to_item(0);
        self.reset_doc_md_scroll(cx);
        self.refresh_predictive_sources();
        if self.workspace.editing_file.is_none() {
            self.on_prompt_changed(cx);
        }
        if self.doc.active_pdf_image_mode && has_pdftoppm() {
            self.request_pdf_page_raster(cx);
        }
        self.status_text = SharedString::from(format!(
            "Opened {rel} ({total} pages • {words} words • {ms:.1} ms • Read-Only)"
        ));
        cx.notify();
    }


    pub(crate) fn request_pdf_page_raster(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) || !self.doc.active_pdf_image_mode || !has_pdftoppm() {
            return;
        }
        let Some(doc) = self.doc.active_pdf.as_ref() else {
            return;
        };
        let Some(cache_dir) = self.thumbs_dir.clone() else {
            return;
        };
        let page_idx = self.doc.active_pdf_page;
        if self
            .doc.active_pdf_page_image
            .as_ref()
            .is_some_and(|(idx, p)| *idx == page_idx && p.is_file())
        {
            return;
        }
        let pdf_path = doc.canonical_path.clone();
        let page_num = doc
            .page(page_idx)
            .map(|p| p.page_num)
            .unwrap_or(page_idx + 1);
        self.doc.active_pdf_image_seq = self.doc.active_pdf_image_seq.wrapping_add(1);
        let my_seq = self.doc.active_pdf_image_seq;
        let rt = self.rt.clone();
        let (tx, rx) = tokio::sync::oneshot::channel();
        rt.spawn_blocking(move || {
            let _ = tx.send(render_pdf_page_image(&pdf_path, &cache_dir, page_num, 144));
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(png_path)) = rx.await {
                let _ = this.update(cx, |app, cx| {
                    if app.doc.active_pdf_image_seq != my_seq || app.doc.active_pdf_page != page_idx {
                        return;
                    }
                    app.doc.active_pdf_page_image = Some((page_idx, png_path));
                    cx.notify();
                });
            }
        })
        .detach();
    }


    pub(crate) fn select_pdf_page(
        &mut self,
        page_idx_0based: usize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.doc.active_pdf.as_ref() else {
            return;
        };
        if doc.pages.is_empty() {
            return;
        }
        let clamped = page_idx_0based.min(doc.pages.len() - 1);
        let md = doc.page_markdown(clamped);
        let page_num = doc.pages[clamped].page_num;
        let total = doc.pages.len();
        self.doc.active_pdf_page = clamped;
        if self.workspace.dataspace_depth == 0 {
            self.workspace.dataspace_depth = 1;
        }
        self.doc.active_pdf_page_image = None;
        self.doc.pdf_scroll.scroll_to_item(0);
        self.doc.content = SharedString::from(md);
        self.sync_doc_views(window, cx);
        self.reset_doc_md_scroll(cx);
        if self.doc.active_pdf_image_mode && has_pdftoppm() {
            self.request_pdf_page_raster(cx);
        }
        self.refresh_predictive_sources();
        self.status_text = SharedString::from(format!("PDF Page {page_num} of {total}"));
        cx.notify();
    }


    pub(crate) fn load_html_workspace_doc(
        &mut self,
        rel: &str,
        open_column: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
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
        match load_html_file(&canon, &norm_rel) {
            Ok(doc) => {
                self.doc.active_table = None;
                self.doc.active_table_selected_row = None;
                self.doc.active_table_loading = false;
                self.doc.active_structured = None;
                self.doc.active_structured_node = None;
                self.doc.active_md_tree = MarkdownTree::default();
                self.doc.active_md_node = None;
                self.doc.active_md_sections.clear();
                self.doc.active_md_section = None;
                self.doc.active_md_para = None;
                self.doc.active_md_sent = None;
                self.doc.active_md_word = None;
                self.doc.active_pdf = None;
                self.doc.active_pdf_loading = false;
                self.doc.active_pdf_page_image = None;
                self.doc.active_word = None;
                self.doc.active_word_section = None;
                self.doc.active_deck = None;
                self.doc.active_deck_loading = false;
                self.workspace.editing_file = None;
                self.workspace.editing_snippet = None;
                self.workspace.active_doc = Some(norm_rel.clone());
                self.doc.title = SharedString::from(norm_rel.clone());
                if self.workspace.dataspace_depth > 1 {
                    self.workspace.dataspace_depth = 1;
                }
                if open_column && !self.layout.zen_mode {
                    self.layout.doc_col_open = true;
                }
                self.clear_pending_ws_approvals();
                self.doc.active_html_section = None;
                let md = doc.full_markdown.clone();
                let secs = doc.sections.len();
                let words = doc.total_words;
                let ms = doc.parse_ms;
                self.doc.active_html = Some(doc);
                self.doc.content = SharedString::from(md);
                self.persist_active_workspace();
                self.sync_doc_views(window, cx);
                self.reset_doc_md_scroll(cx);
                self.refresh_predictive_sources();
                if self.workspace.editing_file.is_none() {
                    self.on_prompt_changed(cx);
                }
                self.status_text = SharedString::from(format!(
                    "Opened {norm_rel} ({secs} sections • {words} words • {ms:.1} ms • Read-Only)"
                ));
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("HTML load failed: {err}"));
                cx.notify();
            }
        }
    }


    pub(crate) fn select_html_section(
        &mut self,
        section_idx: Option<usize>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.doc.active_html.as_ref() else {
            return;
        };
        let valid_idx = section_idx.filter(|&i| i < doc.sections.len());
        let md = doc.view_markdown(valid_idx);
        let label = valid_idx
            .and_then(|i| doc.sections.get(i))
            .map(|s| format!("Section: {}", s.title))
            .unwrap_or_else(|| format!("All sections ({})", doc.sections.len()));
        let changed = self.doc.active_html_section != valid_idx;
        self.doc.active_html_section = valid_idx;
        if let Some(idx) = valid_idx {
            let levels: Vec<usize> = doc.sections.iter().map(|s| s.level as usize).collect();
            let chain_len = heading_ancestor_chain(&levels, idx).len();
            self.workspace.dataspace_depth = (chain_len as u8).max(1);
        }
        self.doc.content = SharedString::from(md);
        self.sync_doc_views(window, cx);
        if changed {
            self.reset_doc_md_scroll(cx);
        }
        self.refresh_predictive_sources();
        self.status_text = SharedString::from(label);
        cx.notify();
    }


    pub(crate) fn load_word_workspace_doc(
        &mut self,
        rel: &str,
        open_column: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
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
        match load_word_doc_file(&canon, &norm_rel) {
            Ok(doc) => {
                self.doc.active_table = None;
                self.doc.active_table_selected_row = None;
                self.doc.active_table_loading = false;
                self.doc.active_structured = None;
                self.doc.active_structured_node = None;
                self.doc.active_md_tree = MarkdownTree::default();
                self.doc.active_md_node = None;
                self.doc.active_md_sections.clear();
                self.doc.active_md_section = None;
                self.doc.active_md_para = None;
                self.doc.active_md_sent = None;
                self.doc.active_md_word = None;
                self.doc.active_pdf = None;
                self.doc.active_pdf_loading = false;
                self.doc.active_pdf_page_image = None;
                self.doc.active_html = None;
                self.doc.active_html_section = None;
                self.doc.active_deck = None;
                self.doc.active_deck_loading = false;
                self.workspace.editing_file = None;
                self.workspace.editing_snippet = None;
                self.workspace.active_doc = Some(norm_rel.clone());
                self.doc.title = SharedString::from(norm_rel.clone());
                if self.workspace.dataspace_depth > 1 {
                    self.workspace.dataspace_depth = 1;
                }
                if open_column && !self.layout.zen_mode {
                    self.layout.doc_col_open = true;
                }
                self.clear_pending_ws_approvals();
                self.doc.active_word_section = None;
                let md = doc.view_markdown(None, self.doc.active_word_show_comments);
                let secs = doc.sections.len();
                let words = doc.total_words;
                let comments = doc.comments.len();
                let ms = doc.parse_ms;
                let kind_lbl = doc.kind.label();
                self.doc.active_word = Some(doc);
                self.doc.content = SharedString::from(md);
                self.persist_active_workspace();
                self.sync_doc_views(window, cx);
                self.reset_doc_md_scroll(cx);
                self.refresh_predictive_sources();
                if self.workspace.editing_file.is_none() {
                    self.on_prompt_changed(cx);
                }
                let comments_part = if comments > 0 {
                    format!(" • {comments} comments")
                } else {
                    String::new()
                };
                self.status_text = SharedString::from(format!(
                    "Opened {norm_rel} ({kind_lbl} • {secs} sections • {words} words{comments_part} • {ms:.1} ms • Read-Only)"
                ));
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Document load failed: {err}"));
                cx.notify();
            }
        }
    }


    pub(crate) fn select_word_section(
        &mut self,
        section_idx: Option<usize>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.doc.active_word.as_ref() else {
            return;
        };
        let valid_idx = section_idx.filter(|&i| i < doc.sections.len());
        let md = doc.view_markdown(valid_idx, self.doc.active_word_show_comments);
        let label = valid_idx
            .and_then(|i| doc.sections.get(i))
            .map(|s| format!("Section: {}", s.title))
            .unwrap_or_else(|| format!("All sections ({})", doc.sections.len()));
        let changed = self.doc.active_word_section != valid_idx;
        self.doc.active_word_section = valid_idx;
        if let Some(idx) = valid_idx {
            let levels: Vec<usize> = doc.sections.iter().map(|s| s.level as usize).collect();
            let chain_len = heading_ancestor_chain(&levels, idx).len();
            self.workspace.dataspace_depth = (chain_len as u8).max(1);
        }
        self.doc.content = SharedString::from(md);
        self.sync_doc_views(window, cx);
        if changed {
            self.reset_doc_md_scroll(cx);
        }
        self.refresh_predictive_sources();
        self.status_text = SharedString::from(label);
        cx.notify();
    }


    pub(crate) fn toggle_word_comments(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.doc.active_word.as_ref() else {
            return;
        };
        self.doc.active_word_show_comments = !self.doc.active_word_show_comments;
        let md = doc.view_markdown(
            self.doc.active_word_section,
            self.doc.active_word_show_comments,
        );
        let count = doc.comments.len();
        self.doc.content = SharedString::from(md);
        self.sync_doc_views(window, cx);
        self.status_text = SharedString::from(if self.doc.active_word_show_comments {
            format!("Showing {count} document comment(s)")
        } else {
            "Document comments hidden".to_string()
        });
        cx.notify();
    }


    /// 1-click non-destructive conversion: creates `<stem>.md` (or `<stem>-copy.md` if `<stem>.md`
    /// already exists) from the active `.docx`/`.odt` document and opens it for editing without
    /// modifying the original file.
    pub(crate) fn edit_word_doc_as_markdown_copy(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let root = self.workspace.dir.clone()?;
        let doc = self.doc.active_word.as_ref()?;
        let orig_rel = doc.rel_path.clone();
        let body = doc.full_markdown.clone();

        let orig_path = std::path::Path::new(&orig_rel);
        let parent = orig_path.parent().filter(|p| !p.as_os_str().is_empty());
        let stem = orig_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("document");

        let make_rel = |name: String| -> String {
            match parent {
                Some(p) => format!("{}/{name}", p.to_string_lossy().replace('\\', "/")),
                None => name,
            }
        };

        let mut candidate = make_rel(format!("{stem}.md"));
        if resolve_workspace_path(&root, &candidate, true).is_ok() {
            candidate = make_rel(format!("{stem}-copy.md"));
            let mut n = 2usize;
            while resolve_workspace_path(&root, &candidate, true).is_ok() {
                candidate = make_rel(format!("{stem}-copy-{n}.md"));
                n += 1;
            }
        }

        match write_workspace_file_with_source(&root, &candidate, &body, false, BackupSource::ManualEdit) {
            Ok((norm_rel, _)) => {
                self.refresh_workspace_files();
                self.refresh_predictive_sources();
                self.open_workspace_doc(&norm_rel, window, cx);
                self.status_text = SharedString::from(format!(
                    "Created editable Markdown copy: {norm_rel} (original {orig_rel} untouched)"
                ));
                cx.notify();
                Some(norm_rel)
            }
            Err(err) => {
                self.status_text =
                    SharedString::from(format!("Failed to create Markdown copy: {err}"));
                cx.notify();
                None
            }
        }
    }


    pub(crate) fn jump_to_page_or_section(
        &mut self,
        raw_arg: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let q = raw_arg.trim();
        if let Some(pdf) = self.doc.active_pdf.as_ref() {
            let total = pdf.page_count();
            if total == 0 {
                return;
            }
            let lower = q.to_ascii_lowercase();
            let target_idx = match lower.as_str() {
                "next" | "+" => Some((self.doc.active_pdf_page + 1).min(total - 1)),
                "prev" | "previous" | "-" => Some(self.doc.active_pdf_page.saturating_sub(1)),
                "first" => Some(0),
                "last" => Some(total - 1),
                _ => {
                    let stripped = lower
                        .strip_prefix("page")
                        .or_else(|| lower.strip_prefix("p."))
                        .or_else(|| lower.strip_prefix('p'))
                        .unwrap_or(&lower)
                        .trim();
                    stripped
                        .parse::<usize>()
                        .ok()
                        .filter(|&n| n >= 1)
                        .map(|n| (n - 1).min(total - 1))
                }
            };
            if let Some(idx) = target_idx {
                self.select_pdf_page(idx, window, cx);
            } else {
                self.status_text =
                    SharedString::from(format!("Usage: /page <1..{total} | next | prev | first | last>"));
                cx.notify();
            }
            return;
        }
        if let Some(html) = self.doc.active_html.as_ref() {
            if q.eq_ignore_ascii_case("all") || q == "0" {
                self.select_html_section(None, window, cx);
                return;
            }
            if let Some(idx) = html.find_section_by_query(q) {
                self.select_html_section(Some(idx), window, cx);
            } else {
                self.status_text = SharedString::from(format!(
                    "No HTML section matching '{q}' (use `/page all` or 1..{})",
                    html.sections.len()
                ));
                cx.notify();
            }
            return;
        }
        if let Some(word) = self.doc.active_word.as_ref() {
            if q.eq_ignore_ascii_case("all") || q == "0" {
                self.select_word_section(None, window, cx);
                return;
            }
            if let Some(idx) = word.find_section_by_query(q) {
                self.select_word_section(Some(idx), window, cx);
            } else {
                self.status_text = SharedString::from(format!(
                    "No document section matching '{q}' (use `/go all` or 1..{})",
                    word.sections.len()
                ));
                cx.notify();
            }
            return;
        }
        if let Some(deck) = self.doc.active_deck.as_ref() {
            let total = deck.slide_count();
            if total == 0 {
                return;
            }
            let lower = q.to_ascii_lowercase();
            let target_idx = match lower.as_str() {
                "next" | "+" => Some((self.doc.active_deck_slide + 1).min(total - 1)),
                "prev" | "previous" | "-" => Some(self.doc.active_deck_slide.saturating_sub(1)),
                "first" => Some(0),
                "last" => Some(total - 1),
                _ => deck.find_slide_by_query(q),
            };
            if let Some(idx) = target_idx {
                self.select_deck_slide(idx, window, cx);
            } else {
                self.status_text = SharedString::from(format!(
                    "No slide matching '{q}' — use `/page <1..{total} | next | prev | first | last | title>`"
                ));
                cx.notify();
            }
            return;
        }
        self.status_text =
            SharedString::from("Open a .pdf, .html, .pptx, or .odp file first (Ctrl+P)");
        cx.notify();
    }


    pub(crate) fn load_deck_workspace_doc(
        &mut self,
        rel: &str,
        open_column: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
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

        let same_doc = self.workspace.active_doc.as_deref() == Some(norm_rel.as_str());
        self.doc.active_table = None;
        self.doc.active_table_selected_row = None;
        self.doc.active_table_loading = false;
        self.doc.active_structured = None;
        self.doc.active_structured_node = None;
        self.doc.active_md_tree = MarkdownTree::default();
        self.doc.active_md_node = None;
        self.doc.active_md_sections.clear();
        self.doc.active_md_section = None;
        self.doc.active_md_para = None;
        self.doc.active_md_sent = None;
        self.doc.active_md_word = None;
        self.doc.active_pdf = None;
        self.doc.active_pdf_loading = false;
        self.doc.active_pdf_page_image = None;
        self.doc.active_html = None;
        self.doc.active_html_section = None;
        self.doc.active_word = None;
        self.doc.active_word_section = None;
        self.workspace.editing_file = None;
        self.workspace.editing_snippet = None;
        self.workspace.active_doc = Some(norm_rel.clone());
        self.doc.title = SharedString::from(norm_rel.clone());
        if open_column && !self.layout.zen_mode {
            self.layout.doc_col_open = true;
        }
        self.clear_pending_ws_approvals();
        if !same_doc {
            self.doc.active_deck_slide = 0;
            if self.workspace.dataspace_depth > 1 {
                self.workspace.dataspace_depth = 1;
            }
        }
        self.persist_active_workspace();

        let file_bytes = std::fs::metadata(&canon).map(|m| m.len()).unwrap_or(0);
        // Compact slide decks (<= 512 KiB) parse synchronously in <5 ms for instant opening;
        // larger decks with heavy embedded media parse off the UI thread via spawn_blocking!
        if file_bytes <= 512 * 1024 {
            match load_deck_file(&canon, &norm_rel) {
                Ok(doc) => {
                    self.apply_loaded_deck(doc, window, cx);
                }
                Err(err) => {
                    self.doc.active_deck = None;
                    self.doc.active_deck_loading = false;
                    self.status_text = SharedString::from(format!("Slide deck load failed: {err}"));
                    cx.notify();
                }
            }
            return;
        }

        self.doc.active_deck_load_seq = self.doc.active_deck_load_seq.wrapping_add(1);
        let my_seq = self.doc.active_deck_load_seq;
        self.doc.active_deck_loading = true;
        self.status_text = SharedString::from(format!("Parsing slide deck {norm_rel} off-thread…"));
        cx.notify();

        let rt = self.rt.clone();
        let rel_bg = norm_rel.clone();
        let (tx, rx) = tokio::sync::oneshot::channel();
        rt.spawn_blocking(move || {
            let _ = tx.send(load_deck_file(&canon, &rel_bg));
        });
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |app, cx| {
                    if app.doc.active_deck_load_seq != my_seq {
                        return;
                    }
                    app.doc.active_deck_loading = false;
                    match res {
                        Ok(doc) => app.apply_loaded_deck(doc, None, cx),
                        Err(err) => {
                            app.doc.active_deck = None;
                            app.status_text =
                                SharedString::from(format!("Slide deck load failed: {err}"));
                            cx.notify();
                        }
                    }
                });
            }
        })
        .detach();
    }


    pub(crate) fn apply_loaded_deck(
        &mut self,
        doc: LoadedDeckDoc,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let total = doc.slide_count().max(1);
        if self.doc.active_deck_slide >= total {
            self.doc.active_deck_slide = 0;
        }
        let rel = doc.rel_path.clone();
        let kind_lbl = doc.kind.label();
        let words = doc.total_words;
        let ms = doc.parse_ms;
        let md = doc.slide_markdown(self.doc.active_deck_slide, self.doc.active_deck_show_notes);
        self.doc.active_deck = Some(doc);
        self.doc.active_deck_loading = false;
        self.doc.content = SharedString::from(md);
        self.sync_doc_views(window, cx);
        self.reset_doc_md_scroll(cx);
        self.refresh_predictive_sources();
        if self.workspace.editing_file.is_none() {
            self.on_prompt_changed(cx);
        }
        self.status_text = SharedString::from(format!(
            "Opened {rel} ({kind_lbl} • {total} slides • {words} words • {ms:.1} ms • Read-Only)"
        ));
        cx.notify();
    }


    pub(crate) fn select_deck_slide(
        &mut self,
        slide_idx: usize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.doc.active_deck.as_ref() else {
            return;
        };
        let total = doc.slide_count();
        if total == 0 {
            return;
        }
        let clamped = slide_idx.min(total - 1);
        let md = doc.slide_markdown(clamped, self.doc.active_deck_show_notes);
        let label = doc
            .slide(clamped)
            .map(|s| s.breadcrumb_label(total))
            .unwrap_or_else(|| format!("Slide {} / {total}", clamped + 1));
        let changed = self.doc.active_deck_slide != clamped;
        self.doc.active_deck_slide = clamped;
        if self.workspace.dataspace_depth == 0 {
            self.workspace.dataspace_depth = 1;
        }
        self.doc.content = SharedString::from(md);
        self.sync_doc_views(window, cx);
        if changed {
            self.reset_doc_md_scroll(cx);
        }
        self.status_text = SharedString::from(label);
        cx.notify();
    }


    pub(crate) fn toggle_deck_notes(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.active_deck.as_ref() else {
            return;
        };
        self.doc.active_deck_show_notes = !self.doc.active_deck_show_notes;
        let md = doc.slide_markdown(self.doc.active_deck_slide, self.doc.active_deck_show_notes);
        self.doc.content = SharedString::from(md);
        self.sync_doc_views(window, cx);
        self.status_text = SharedString::from(if self.doc.active_deck_show_notes {
            "Speaker notes shown"
        } else {
            "Speaker notes hidden"
        });
        cx.notify();
    }


    /// Universal dataspace jump (`/go <addr>`) and optional jump-and-pluck (`/yank <addr>`).
    /// Supports canonical `file::path.to["Special Name"][0]`, axes (`row[2]`, `col[revenue]`,
    /// `cell[B2]`, `range[A1:D4]`, `section[slug]`, `page[3]`, `slide[2]`, `L12..L28`), and
    /// backwards-compatible shorthands.
    pub(crate) fn navigate_to_dataspace_address(
        &mut self,
        raw: &str,
        pluck_into_editor: bool,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        let q = raw.trim();
        if q.is_empty() {
            self.status_text = SharedString::from(if pluck_into_editor {
                "Usage: /yank <address> (e.g. budget.xlsx::Projections.row[2], pricing.json::tiers[1], section[overview])"
            } else {
                "Usage: /go <address> (e.g. budget.xlsx::Projections.cell[B2], deck.pptx::slide[2], section[overview], L15)"
            });
            cx.notify();
            return false;
        }

        // 0. Bare workspace filename without `::` (e.g. `/yank budget.xlsx` or `/go notes.md`)
        if !q.contains("::")
            && let Some(resolved_file) = self.resolve_workspace_rel_by_name(q)
        {
            if self.workspace.active_doc.as_deref() != Some(resolved_file.as_str()) {
                if pluck_into_editor {
                    let _ = self.stash_active_editor_if_dirty(cx);
                }
                self.open_workspace_doc(&resolved_file, window.as_deref_mut(), cx);
            }
            if pluck_into_editor
                && let Some(win) = window
            {
                self.start_edit_ws_file_in_prompt(Some(resolved_file), win, cx);
            }
            return true;
        }

        let parsed = DataspaceAddress::parse(q);
        // 1. If a `file::` anchor is present, switch Document Column (auto-stashing if yanking!)
        if let Some(ref addr) = parsed
            && let Some(ref raw_target_file) = addr.file
        {
            let resolved_file = self
                .resolve_workspace_rel_by_name(raw_target_file)
                .unwrap_or_else(|| raw_target_file.clone());
            if self.workspace.active_doc.as_deref() != Some(resolved_file.as_str()) {
                if pluck_into_editor {
                    let _ = self.stash_active_editor_if_dirty(cx);
                }
                self.open_workspace_doc(&resolved_file, window.as_deref_mut(), cx);
            }
            if self.doc.active_table_loading {
                self.doc.pending_table_action = Some(if addr.segments.is_empty() && pluck_into_editor {
                    PendingTableAction::OpenEditor
                } else {
                    PendingTableAction::Navigate {
                        raw: q.to_string(),
                        pluck: pluck_into_editor,
                    }
                });
                return true;
            }
            if addr.segments.is_empty() {
                if pluck_into_editor
                    && let Some(win) = window
                {
                    self.start_edit_ws_file_in_prompt(Some(resolved_file), win, cx);
                }
                return true;
            }
        }
        if self.doc.active_table_loading {
            self.doc.pending_table_action = Some(PendingTableAction::Navigate {
                raw: q.to_string(),
                pluck: pluck_into_editor,
            });
            return true;
        }

        // 2a-tree. Hierarchical MarkdownTree resolution (dotted paths, nested lists/blocks,
        // `#slug`, `section[slug]`, `L42`, and optional `.sentence[N]` / `.word[N]` tail).
        // Multi-paragraph ranges (`para[1..2]`) fall through to 2a's range handler below.
        if self.is_plain_prose_doc() {
            if self.doc.active_md_tree.is_empty()
                && let Some(rel) = self.workspace.active_doc.clone()
            {
                let raw_doc = self.doc.content.clone();
                self.refresh_active_md_sections(&rel, raw_doc.as_ref());
            }
            let sub_q = q
                .split_once("::")
                .map(|(_, rest)| rest.trim())
                .unwrap_or(q);
            let is_multi_para_range = parsed
                .as_ref()
                .map(|a| a.to_markdown_prose_query())
                .is_some_and(|pq| pq.para_range.is_some_and(|(a, b)| a != b));
            if !sub_q.is_empty() && !is_multi_para_range {
                if sub_q.eq_ignore_ascii_case("all") || sub_q == "0" {
                    self.select_md_node(None, window.as_deref_mut(), cx);
                    if pluck_into_editor && let Some(win) = window {
                        self.start_edit_ws_file_in_prompt(None, win, cx);
                    }
                    return true;
                }
                if let Some((node_id, sent_range, word_range)) =
                    self.doc.active_md_tree.resolve_with_prose_tail(sub_q)
                {
                    let valid_prose = if sent_range.is_some() || word_range.is_some() {
                        self.doc
                            .active_md_tree
                            .slice_for_node_target(
                                node_id,
                                sent_range,
                                word_range,
                                self.doc.content.as_ref(),
                            )
                            .is_some()
                    } else {
                        true
                    };
                    if valid_prose {
                        self.select_md_node(Some(node_id), window.as_deref_mut(), cx);
                        if let Some((s1, _)) = sent_range {
                            self.select_md_sent(Some(s1), window.as_deref_mut(), cx);
                        }
                        if let Some((w1, _)) = word_range {
                            self.select_md_word(Some(w1), window.as_deref_mut(), cx);
                        }
                        if pluck_into_editor && let Some(win) = window {
                            let _ = self.stash_active_editor_if_dirty(cx);
                            self.start_edit_ws_snippet_in_prompt(Some(sub_q), win, cx);
                        }
                        return true;
                    }
                }
            }
        }

        // 2a. Phase 1.2 Dataspace v2: Markdown / Plain-Text prose depth (`para[N]`, `para[A..B]`, `sent[N]`)
        if self.is_plain_prose_doc()
            && let Some(ref addr) = parsed
        {
            let pq = addr.to_markdown_prose_query();
            if pq.has_prose_target() {
                if let Some(ref sec_q) = pq.section {
                    if let Some(sec) =
                        find_markdown_section(&self.doc.active_md_sections, sec_q).cloned()
                    {
                        self.select_md_section(Some(sec.index), window.as_deref_mut(), cx);
                    } else {
                        self.status_text = SharedString::from(format!(
                            "No Markdown section matching '{sec_q}'"
                        ));
                        cx.notify();
                        return false;
                    }
                } else {
                    self.doc.active_md_section = None;
                }
                let active_sec = self
                    .doc
                    .active_md_section
                    .and_then(|i| self.doc.active_md_sections.get(i))
                    .cloned();
                let resolved_slice = extract_markdown_prose_slice(
                    self.doc.content.as_ref(),
                    active_sec.as_ref(),
                    pq.para_range,
                    pq.sent_range,
                    pq.word_range,
                );
                if resolved_slice.is_none() {
                    self.status_text = SharedString::from(format!(
                        "No matching paragraph/sentence/word for '{q}'"
                    ));
                    cx.notify();
                    return false;
                }
                if let Some((p1, _)) = pq.para_range {
                    self.select_md_para(Some(p1), window.as_deref_mut(), cx);
                }
                if let Some((s1, _)) = pq.sent_range {
                    if self.doc.active_md_para.is_none() {
                        let paras = self.active_md_paragraphs();
                        let mut acc = 0usize;
                        for p in &paras {
                            let sents = index_paragraph_sentences(self.doc.content.as_ref(), p);
                            if s1 <= acc + sents.len() {
                                self.select_md_para(Some(p.index), window.as_deref_mut(), cx);
                                self.select_md_sent(
                                    Some(s1 - acc),
                                    window.as_deref_mut(),
                                    cx,
                                );
                                break;
                            }
                            acc += sents.len();
                        }
                    } else {
                        self.select_md_sent(Some(s1), window.as_deref_mut(), cx);
                    }
                }
                if let Some((w1, _)) = pq.word_range
                    && self.doc.active_md_sent.is_some()
                {
                    self.select_md_word(Some(w1), window.as_deref_mut(), cx);
                }
                if pluck_into_editor && let Some(win) = window {
                    let _ = self.stash_active_editor_if_dirty(cx);
                    self.start_edit_ws_snippet_in_prompt(Some(q), win, cx);
                }
                return true;
            }
        }

        // 2. Translate canonical address into the active document's native target query
        let translated = if let Some(ref addr) = parsed {
            if self.doc.active_table.is_some() {
                addr.to_table_query()
            } else if let Some(doc) = self.doc.active_structured.as_ref() {
                addr.to_structured_query(doc.format == StructuredFormat::Xml)
            } else if self.doc.active_pdf.is_some() || self.doc.active_deck.is_some() {
                addr.to_page_or_slide_query()
            } else if self.doc.active_html.is_some() || self.doc.active_word.is_some() {
                addr.to_section_query()
            } else if self.is_plain_prose_doc() {
                q.split_once("::")
                    .map(|(_, rest)| rest.trim().to_string())
                    .unwrap_or_else(|| q.to_string())
            } else {
                q.to_string()
            }
        } else {
            q.to_string()
        };

        let effective_q = if translated.trim().is_empty() {
            q.to_string()
        } else {
            translated
        };

        // 3. Jump Document Column to the exact target
        let jumped = if self.doc.active_pdf.is_some()
            || self.doc.active_html.is_some()
            || self.doc.active_word.is_some()
            || self.doc.active_deck.is_some()
        {
            self.jump_to_page_or_section(&effective_q, window.as_deref_mut(), cx);
            true
        } else {
            self.jump_to_structured_target(&effective_q, cx)
        };

        // 4. `/yank` jumps AND plucks the resolved target straight into the Prompt editor!
        if pluck_into_editor && let Some(win) = window {
            let _ = self.stash_active_editor_if_dirty(cx);
            self.start_edit_ws_snippet_in_prompt(Some(&effective_q), win, cx);
        }
        jumped
    }


    /// Unified `/export <docx|pdf|html|md> [preset] [target] [out]` command (Phase 15 & Phase 26).
    pub(crate) fn run_unified_export_command(
        &mut self,
        raw_arg: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let trimmed = raw_arg.trim();
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let head = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        let rest = parts.next().unwrap_or("").trim();

        match head.as_str() {
            "docx" | "word" => self.run_workspace_export(ExportFormat::Docx, rest, window, cx),
            "pdf" => self.run_workspace_export(ExportFormat::Pdf, rest, window, cx),
            "html" | "htm" => self.run_workspace_export(ExportFormat::Html, rest, window, cx),
            "md" | "markdown" | "" => {
                let Some(root) = self.workspace.dir.clone() else {
                    let msg = "Attach a Workspace folder first to export".to_string();
                    self.status_text = SharedString::from(msg.clone());
                    cx.notify();
                    return Err(msg);
                };
                match export_manuscript_markdown(&root, rest) {
                    Ok((out_rel, ch_n, words)) => {
                        self.refresh_workspace_files();
                        self.open_workspace_doc(&out_rel, window, cx);
                        let msg = format!("Exported {ch_n} chapters ({words} words) → {out_rel}");
                        self.status_text = SharedString::from(msg.clone());
                        cx.notify();
                        Ok(msg)
                    }
                    Err(err) => {
                        let msg = format!("Export failed: {err}");
                        self.status_text = SharedString::from(msg.clone());
                        cx.notify();
                        Err(msg)
                    }
                }
            }
            other if other.ends_with(".docx") => {
                self.run_workspace_export(ExportFormat::Docx, trimmed, window, cx)
            }
            other if other.ends_with(".pdf") => {
                self.run_workspace_export(ExportFormat::Pdf, trimmed, window, cx)
            }
            other if other.ends_with(".html") || other.ends_with(".htm") => {
                self.run_workspace_export(ExportFormat::Html, trimmed, window, cx)
            }
            _ => {
                let msg = "Usage: /export <docx | pdf | html | md> [clean|business|manuscript|all] [out]".to_string();
                self.status_text = SharedString::from(msg.clone());
                cx.notify();
                Err(msg)
            }
        }
    }


    /// 2D Dataspace Navigation — Breadth (Prev/Next sibling at current depth).
    pub(crate) fn dataspace_step_breadth(
        &mut self,
        delta: i32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.current_overlay_state() != OverlayState::None {
            return;
        }
        match self.current_document_view_state() {
            DocumentViewState::ApprovalDiff => return,
            DocumentViewState::Closed => {
                self.workspace.dataspace_depth = 0;
                self.cycle_workspace_doc(delta as isize, window, cx);
                return;
            }
            DocumentViewState::Preview => {
                if self.workspace.active_doc.is_none() || self.workspace.dataspace_depth == 0 {
                    self.workspace.dataspace_depth = 0;
                    self.cycle_workspace_doc(delta as isize, window, cx);
                    return;
                }
            }
        }

        // 1. Tables (.xlsx / .csv / .tsv): Depth 1 = Sheets, Depth 2 = Rows, Depth 3 = Cells (Cols)
        if let Some(wb) = self.doc.active_table.as_ref() {
            let num_sheets = wb.sheets.len();
            if self.workspace.dataspace_depth == 1 {
                if num_sheets > 1 {
                    let next = (self.doc.active_table_sheet as i32 + delta).rem_euclid(num_sheets as i32)
                        as usize;
                    let name = wb.sheets[next].name.clone();
                    let rel = wb.rel_path.clone();
                    self.doc.active_table_sheet = next;
                    self.doc.active_table_page = 0;
                    self.doc.active_table_selected_col = None;
                    self.doc.active_table_selected_row = None;
                    self.doc.active_table_selected_cell = None;
                    self.doc.table_scroll.scroll_to_item(0);
                    self.doc.table_h_scroll.set_offset(point(px(0.), px(0.)));
                    self.doc.pending_table_scroll = None;
                    self.doc.pending_table_h_col = None;
                    self.refresh_predictive_sources();
                    self.status_text = SharedString::from(format!(
                        "Worksheet: {rel}::{}",
                        format_dataspace_ident(&name)
                    ));
                    cx.notify();
                } else {
                    // Single-sheet CSV/TSV at depth 1 -> step rows smoothly!
                    self.workspace.dataspace_depth = 2;
                    self.dataspace_step_breadth(delta, window, cx);
                }
                return;
            }
            if let Some(sh) = wb.active_sheet(self.doc.active_table_sheet) {
                let rows = sh.rows.len();
                let cols = sh.columns.len();
                let rel = wb.rel_path.clone();
                let sh_ident = format_dataspace_ident(&sh.name);
                let has_header = sh.has_header;
                if self.workspace.dataspace_depth == 2 {
                    // Column axis: step columns cleanly (col[1] <-> col[2] ...)
                    let is_col_mode = (self.doc.active_table_axis_is_col
                        && self.doc.active_table_selected_row.is_none())
                        || (self.doc.active_table_selected_col.is_some()
                            && self.doc.active_table_selected_row.is_none());
                    if is_col_mode && cols > 0 {
                        let cur_c = self.doc.active_table_selected_col.unwrap_or(0) as i32;
                        let next_c = (cur_c + delta).clamp(0, cols as i32 - 1) as usize;
                        let col_key = sh
                            .columns
                            .get(next_c)
                            .map(|c| c.key.clone())
                            .unwrap_or_else(|| excel_col_letter(next_c));
                        self.doc.active_table_axis_is_col = true;
                        self.doc.active_table_selected_col = Some(next_c);
                        self.doc.active_table_selected_row = None;
                        self.doc.active_table_selected_cell = None;
                        self.scroll_table_row_col_into_view(None, Some(next_c), false);
                        self.status_text = SharedString::from(format!(
                            "{rel}::{sh_ident}.column[{col_key}]"
                        ));
                        cx.notify();
                        return;
                    }
                    // Row axis: step rows cleanly (row[1] <-> row[2] ...)
                    if rows > 0 {
                        let cur = self.doc.active_table_selected_row.unwrap_or(0) as i32;
                        let next = (cur + delta).clamp(0, rows as i32 - 1) as usize;
                        self.doc.active_table_axis_is_col = false;
                        self.doc.active_table_selected_row = Some(next);
                        self.doc.active_table_selected_col = None;
                        self.doc.active_table_selected_cell = None;
                        self.scroll_table_row_col_into_view(Some(next), None, false);
                        self.status_text = SharedString::from(format!(
                            "{rel}::{sh_ident}.row[{}]",
                            next + 1
                        ));
                        cx.notify();
                        return;
                    }
                }
                if self.workspace.dataspace_depth >= 3 && cols > 0 && rows > 0 {
                    if self.doc.active_table_axis_is_col {
                        // Symmetric Column-anchored Depth 3: Alt+←/→ steps cells DOWN/UP the active column!
                        let c = self
                            .doc
                            .active_table_selected_cell
                            .map(|(_, cc)| cc)
                            .or(self.doc.active_table_selected_col)
                            .unwrap_or(0)
                            .min(cols.saturating_sub(1));
                        let cur_r = self
                            .doc
                            .active_table_selected_cell
                            .map(|(rr, _)| rr)
                            .or(self.doc.active_table_selected_row)
                            .unwrap_or(0) as i32;
                        let next_r = (cur_r + delta).clamp(0, rows as i32 - 1) as usize;
                        self.doc.active_table_selected_row = Some(next_r);
                        self.doc.active_table_selected_col = Some(c);
                        self.doc.active_table_selected_cell = Some((next_r, c));
                        self.scroll_table_row_col_into_view(Some(next_r), Some(c), false);
                        let coord = format!(
                            "{}{}",
                            excel_col_letter(c),
                            if has_header { next_r + 2 } else { next_r + 1 }
                        );
                        self.status_text = SharedString::from(format!(
                            "{rel}::{sh_ident}.cell[{coord}]"
                        ));
                        cx.notify();
                        return;
                    }
                    // Row-anchored Depth 3: Alt+←/→ steps cells ACROSS the active row!
                    let r = self
                        .doc
                        .active_table_selected_cell
                        .map(|(rr, _)| rr)
                        .or(self.doc.active_table_selected_row)
                        .unwrap_or(0)
                        .min(rows.saturating_sub(1));
                    let cur_c = self
                        .doc
                        .active_table_selected_cell
                        .map(|(_, cc)| cc)
                        .or(self.doc.active_table_selected_col)
                        .unwrap_or(0) as i32;
                    let next_c = (cur_c + delta).clamp(0, cols as i32 - 1) as usize;
                    self.doc.active_table_selected_row = Some(r);
                    self.doc.active_table_selected_col = Some(next_c);
                    self.doc.active_table_selected_cell = Some((r, next_c));
                    self.scroll_table_row_col_into_view(Some(r), Some(next_c), false);
                    let coord = format!(
                        "{}{}",
                        excel_col_letter(next_c),
                        if has_header { r + 2 } else { r + 1 }
                    );
                    self.status_text = SharedString::from(format!(
                        "{rel}::{sh_ident}.cell[{coord}]"
                    ));
                    cx.notify();
                    return;
                }
            }
        }

        // 2. Slide Decks (.pptx / .odp): Prev / Next slide
        if let Some(deck) = self.doc.active_deck.as_ref() {
            let total = deck.slide_count();
            if total > 0 {
                let next = (self.doc.active_deck_slide as i32 + delta).clamp(0, total as i32 - 1) as usize;
                self.select_deck_slide(next, Some(window), cx);
            }
            return;
        }

        // 3. PDF: Prev / Next page
        if let Some(pdf) = self.doc.active_pdf.as_ref() {
            let total = pdf.page_count();
            if total > 0 {
                let next = (self.doc.active_pdf_page as i32 + delta).clamp(0, total as i32 - 1) as usize;
                self.select_pdf_page(next, Some(window), cx);
            }
            return;
        }

        // 4. HTML: Prev / Next sibling heading at the active hierarchy level
        if let Some(html) = self.doc.active_html.as_ref()
            && !html.sections.is_empty()
        {
            let levels: Vec<usize> = html.sections.iter().map(|s| s.level as usize).collect();
            let next_opt = if let Some(cur) = self.doc.active_html_section {
                let chain = heading_ancestor_chain(&levels, cur);
                let parent = chain.len().checked_sub(2).and_then(|i| chain.get(i).copied());
                let siblings = heading_direct_children(&levels, parent);
                siblings
                    .iter()
                    .position(|&i| i == cur)
                    .map(|pos| siblings[(pos as i32 + delta).rem_euclid(siblings.len() as i32) as usize])
                    .or_else(|| siblings.first().copied())
            } else {
                let roots = heading_direct_children(&levels, None);
                if delta >= 0 {
                    roots.first().copied()
                } else {
                    roots.last().copied()
                }
            };
            if let Some(next) = next_opt {
                self.select_html_section(Some(next), Some(window), cx);
            }
            return;
        }

        // 4b. Word / OpenDocument (.docx/.odt): Prev / Next sibling heading at the active hierarchy level
        if let Some(word) = self.doc.active_word.as_ref()
            && !word.sections.is_empty()
        {
            let levels: Vec<usize> = word.sections.iter().map(|s| s.level as usize).collect();
            let next_opt = if let Some(cur) = self.doc.active_word_section {
                let chain = heading_ancestor_chain(&levels, cur);
                let parent = chain.len().checked_sub(2).and_then(|i| chain.get(i).copied());
                let siblings = heading_direct_children(&levels, parent);
                siblings
                    .iter()
                    .position(|&i| i == cur)
                    .map(|pos| siblings[(pos as i32 + delta).rem_euclid(siblings.len() as i32) as usize])
                    .or_else(|| siblings.first().copied())
            } else {
                let roots = heading_direct_children(&levels, None);
                if delta >= 0 {
                    roots.first().copied()
                } else {
                    roots.last().copied()
                }
            };
            if let Some(next) = next_opt {
                self.select_word_section(Some(next), Some(window), cx);
            }
            return;
        }

        // 5. Structured Data (JSON / YAML / TOML / XML): Prev / Next sibling ONLY at the active level
        if let Some(doc) = self.doc.active_structured.as_ref()
            && !doc.nodes.is_empty()
        {
            let chain = self.structured_ancestor_chain();
            let siblings = if chain.is_empty() {
                Self::structured_direct_children(doc, None)
            } else {
                let parent = chain.len().checked_sub(2).and_then(|i| chain.get(i).copied());
                Self::structured_direct_children(doc, parent)
            };
            if !siblings.is_empty() {
                let next_idx = match self
                    .doc.active_structured_node
                    .and_then(|cur| siblings.iter().position(|&i| i == cur))
                {
                    Some(pos) => {
                        siblings[(pos as i32 + delta).rem_euclid(siblings.len() as i32) as usize]
                    }
                    None => {
                        if delta >= 0 {
                            siblings[0]
                        } else {
                            *siblings.last().unwrap()
                        }
                    }
                };
                let (path, line, span_lines, depth) = {
                    let n = &doc.nodes[next_idx];
                    (
                        n.path.clone(),
                        n.line_start,
                        n.line_end.saturating_sub(n.line_start) + 1,
                        n.depth,
                    )
                };
                self.doc.active_structured_node = Some(next_idx);
                self.workspace.dataspace_depth = (depth as u8).max(1);
                self.scroll_structured_line_into_view(line, span_lines, false);
                self.status_text = SharedString::from(format!("Dataspace: {path} (L{line})"));
                cx.notify();
            }
            return;
        }

        // 6. Markdown & Plain Prose: Word -> Sentence -> Document-Order Tree sibling breadth
        if self.is_plain_prose_doc() {
            if let Some(cur_word) = self.doc.active_md_word {
                let words = self.active_md_words();
                if !words.is_empty() {
                    let pos = cur_word.saturating_sub(1);
                    let next = ((pos as i32 + delta).rem_euclid(words.len() as i32) as usize) + 1;
                    self.select_md_word(Some(next), Some(window), cx);
                }
                return;
            }
            if let Some(cur_sent) = self.doc.active_md_sent {
                let sents = self.active_md_sentences();
                if !sents.is_empty() {
                    let pos = cur_sent.saturating_sub(1);
                    let next = ((pos as i32 + delta).rem_euclid(sents.len() as i32) as usize) + 1;
                    self.select_md_sent(Some(next), Some(window), cx);
                }
                return;
            }
            if !self.doc.active_md_tree.is_empty() {
                let next_opt = if let Some(cur) = self.doc.active_md_node {
                    let siblings = self.doc.active_md_tree.siblings_of(cur);
                    siblings
                        .iter()
                        .position(|&i| i == cur)
                        .map(|pos| {
                            siblings
                                [(pos as i32 + delta).rem_euclid(siblings.len() as i32) as usize]
                        })
                        .or_else(|| siblings.first().copied())
                } else {
                    let roots = &self.doc.active_md_tree.roots;
                    if delta >= 0 {
                        roots.first().copied()
                    } else {
                        roots.last().copied()
                    }
                };
                if let Some(next) = next_opt {
                    self.select_md_node(Some(next), Some(window), cx);
                }
                return;
            }
        }

        self.cycle_workspace_doc(delta as isize, window, cx);
    }


    /// 2D Dataspace Navigation — Depth (Ascend parent ↔ Descend child).
    pub(crate) fn dataspace_step_depth(
        &mut self,
        ascend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.current_overlay_state() != OverlayState::None {
            return;
        }
        if !self.layout.doc_col_open {
            self.toggle_doc_column(cx);
            return;
        }

        // Tables: File(0) <-> Sheet(1) <-> Row|Col(2) <-> Cell(3)
        if let Some(wb) = self.doc.active_table.as_ref() {
            let rel = wb.rel_path.clone();
            let num_sheets = wb.sheets.len();
            let sh = wb.active_sheet(self.doc.active_table_sheet);
            let sh_name = sh.map(|s| s.name.clone()).unwrap_or_default();
            let col_keys: Vec<String> = sh
                .map(|s| s.columns.iter().map(|col| col.key.clone()).collect())
                .unwrap_or_default();
            let col_key_at = |c: usize| -> String {
                col_keys
                    .get(c)
                    .cloned()
                    .unwrap_or_else(|| excel_col_letter(c))
            };
            if ascend {
                let next_d = if self.workspace.dataspace_depth == 2 && num_sheets <= 1 {
                    0
                } else {
                    self.workspace.dataspace_depth.saturating_sub(1)
                };
                self.workspace.dataspace_depth = next_d;
                if next_d <= 1 {
                    self.doc.active_table_selected_cell = None;
                    self.doc.active_table_selected_row = None;
                    self.doc.active_table_selected_col = None;
                } else if next_d == 2 {
                    if self.doc.active_table_axis_is_col {
                        // Symmetric Column-anchored ascend: Cell(3) -> Col(2) keeps the active column!
                        let kept_col = self
                            .doc
                            .active_table_selected_cell
                            .map(|(_, c)| c)
                            .or(self.doc.active_table_selected_col)
                            .or(Some(0));
                        self.doc.active_table_selected_cell = None;
                        self.doc.active_table_selected_row = None;
                        self.doc.active_table_selected_col = kept_col;
                    } else {
                        // Row-anchored ascend: Cell(3) -> Row(2) keeps the active row!
                        let kept_row = self
                            .doc
                            .active_table_selected_cell
                            .map(|(r, _)| r)
                            .or(self.doc.active_table_selected_row)
                            .or(Some(0));
                        self.doc.active_table_selected_cell = None;
                        self.doc.active_table_selected_col = None;
                        self.doc.active_table_selected_row = kept_row;
                    }
                }
                if next_d == 0 {
                    self.status_text = SharedString::from(sc_hint(format!(
                        "Depth 0 (Files): {rel} — Alt+←/→ cycles files"
                    )));
                } else if next_d == 1 {
                    self.status_text = SharedString::from(sc_hint(format!(
                        "Depth 1 (Sheets): {rel}::{} — Alt+←/→ cycles worksheets",
                        format_dataspace_ident(&sh_name)
                    )));
                } else if self.doc.active_table_axis_is_col {
                    let ck = col_key_at(self.doc.active_table_selected_col.unwrap_or(0));
                    self.status_text = SharedString::from(sc_hint(format!(
                        "Depth 2 (Columns): {rel}::{}.column[{ck}] — Alt+←/→ cycles columns",
                        format_dataspace_ident(&sh_name),
                    )));
                } else {
                    self.status_text = SharedString::from(sc_hint(format!(
                        "Depth 2 (Rows): {rel}::{}.row[{}] — Alt+←/→ cycles rows",
                        format_dataspace_ident(&sh_name),
                        self.doc.active_table_selected_row.unwrap_or(0) + 1
                    )));
                }
            } else {
                let next_d = if self.workspace.dataspace_depth == 0 && num_sheets <= 1 {
                    2
                } else {
                    (self.workspace.dataspace_depth + 1).min(3)
                };
                self.workspace.dataspace_depth = next_d;
                if next_d == 1 {
                    self.doc.active_table_selected_cell = None;
                    self.doc.active_table_selected_row = None;
                    self.doc.active_table_selected_col = None;
                } else if next_d == 2 {
                    self.doc.active_table_selected_cell = None;
                    if self.doc.active_table_selected_row.is_none()
                        && self.doc.active_table_selected_col.is_none()
                    {
                        if self.doc.active_table_axis_is_col {
                            self.doc.active_table_selected_col = Some(0);
                        } else {
                            self.doc.active_table_selected_row = Some(0);
                        }
                    }
                } else if next_d >= 3 {
                    let r = self.doc.active_table_selected_row.unwrap_or(0);
                    let c = self.doc.active_table_selected_col.unwrap_or(0);
                    self.doc.active_table_selected_row = Some(r);
                    self.doc.active_table_selected_col = Some(c);
                    self.doc.active_table_selected_cell = Some((r, c));
                }
                if next_d >= 2 {
                    self.scroll_table_row_col_into_view(
                        self.doc.active_table_selected_row,
                        self.doc.active_table_selected_col,
                        false,
                    );
                }
                self.status_text = SharedString::from(match next_d {
                    1 => format!("Depth 1 (Sheets): {rel}::{}", format_dataspace_ident(&sh_name)),
                    2 if self.doc.active_table_axis_is_col => format!(
                        "Depth 2 (Columns): {rel}::{}.column[{}]",
                        format_dataspace_ident(&sh_name),
                        col_key_at(self.doc.active_table_selected_col.unwrap_or(0))
                    ),
                    2 => format!(
                        "Depth 2 (Rows): {rel}::{}.row[{}]",
                        format_dataspace_ident(&sh_name),
                        self.doc.active_table_selected_row.unwrap_or(0) + 1
                    ),
                    _ => format!("Depth 3 (Cells): {rel}::{}", format_dataspace_ident(&sh_name)),
                });
            }
            cx.notify();
            return;
        }

        // Structured Data: ascend to parent node (or Depth 0 File), descend to first child node
        if let Some(doc) = self.doc.active_structured.as_ref()
            && !doc.nodes.is_empty()
        {
            if ascend {
                if let Some(cur_idx) = self.doc.active_structured_node {
                    let cur_depth = doc.nodes[cur_idx].depth;
                    if let Some(parent_idx) = (0..cur_idx)
                        .rev()
                        .find(|&i| doc.nodes[i].depth < cur_depth)
                    {
                        let (path, line_start, span_lines, depth) = {
                            let n = &doc.nodes[parent_idx];
                            (
                                n.path.clone(),
                                n.line_start,
                                n.line_end.saturating_sub(n.line_start) + 1,
                                n.depth,
                            )
                        };
                        self.doc.active_structured_node = Some(parent_idx);
                        self.workspace.dataspace_depth = (depth as u8).max(1);
                        self.scroll_structured_line_into_view(line_start, span_lines, false);
                        self.status_text = SharedString::from(format!(
                            "Ascended → {path} (L{line_start})"
                        ));
                    } else {
                        self.doc.active_structured_node = None;
                        self.workspace.dataspace_depth = 0;
                        self.status_text = SharedString::from(format!(
                            "Depth 0 (Files): {} — Alt+←/→ cycles files",
                            doc.rel_path
                        ));
                    }
                } else {
                    self.workspace.dataspace_depth = 0;
                    self.status_text = SharedString::from(format!(
                        "Depth 0 (Files): {} — Alt+←/→ cycles files",
                        doc.rel_path
                    ));
                }
            } else {
                let next_idx = if let Some(cur_idx) = self.doc.active_structured_node {
                    Self::structured_direct_children(doc, Some(cur_idx))
                        .into_iter()
                        .next()
                } else {
                    Self::structured_direct_children(doc, None)
                        .into_iter()
                        .next()
                };
                if let Some(ni) = next_idx {
                    let (path, line_start, span_lines, depth) = {
                        let n = &doc.nodes[ni];
                        (
                            n.path.clone(),
                            n.line_start,
                            n.line_end.saturating_sub(n.line_start) + 1,
                            n.depth,
                        )
                    };
                    self.doc.active_structured_node = Some(ni);
                    self.workspace.dataspace_depth = (depth as u8).max(1);
                    self.scroll_structured_line_into_view(line_start, span_lines, false);
                    self.status_text = SharedString::from(format!(
                        "Descended → {path} (L{line_start})"
                    ));
                } else {
                    self.status_text = SharedString::from("Already at leaf node");
                }
            }
            cx.notify();
            return;
        }

        // Markdown & Plain Prose: File(0) <-> Document-Order AST nodes (Sections, Lists, Items,
        // Paragraphs, Quotes, Code, Tables, Rows) <-> sentence[N] <-> word[N]
        if self.is_plain_prose_doc() {
            if ascend {
                if self.doc.active_md_word.is_some() {
                    self.select_md_word(None, Some(window), cx);
                } else if self.doc.active_md_sent.is_some() {
                    self.select_md_sent(None, Some(window), cx);
                } else if let Some(cur) = self.doc.active_md_node {
                    if let Some(parent_id) =
                        self.doc.active_md_tree.get(cur).and_then(|n| n.parent)
                    {
                        self.select_md_node(Some(parent_id), Some(window), cx);
                    } else {
                        self.select_md_node(None, Some(window), cx);
                        self.workspace.dataspace_depth = 0;
                        let fname = self.workspace.active_doc.as_deref().unwrap_or("Workspace");
                        self.status_text = SharedString::from(sc_hint(format!(
                            "Depth 0 (Files): {fname} — Alt+←/→ cycles files"
                        )));
                        cx.notify();
                    }
                } else {
                    self.workspace.dataspace_depth = 0;
                    let fname = self.workspace.active_doc.as_deref().unwrap_or("Workspace");
                    self.status_text = SharedString::from(sc_hint(format!(
                        "Depth 0 (Files): {fname} — Alt+←/→ cycles files"
                    )));
                    cx.notify();
                }
            } else if self.doc.active_md_word.is_some() {
                self.status_text = SharedString::from("Already at word level");
                cx.notify();
            } else if self.doc.active_md_sent.is_some() {
                let words = self.active_md_words();
                if !words.is_empty() {
                    self.select_md_word(Some(1), Some(window), cx);
                } else {
                    self.status_text = SharedString::from("No words in this sentence");
                    cx.notify();
                }
            } else if let Some(cur) = self.doc.active_md_node {
                let first_child = self
                    .doc
                    .active_md_tree
                    .get(cur)
                    .and_then(|n| n.children.first().copied());
                if let Some(child_id) = first_child {
                    self.select_md_node(Some(child_id), Some(window), cx);
                } else if self
                    .doc
                    .active_md_tree
                    .get(cur)
                    .is_some_and(|n| n.supports_prose_descent())
                {
                    let sents = self.active_md_sentences();
                    if !sents.is_empty() {
                        self.select_md_sent(Some(1), Some(window), cx);
                    } else {
                        self.status_text = SharedString::from("No sentences in this block");
                        cx.notify();
                    }
                } else {
                    self.status_text = SharedString::from("Already at leaf block");
                    cx.notify();
                }
            } else if let Some(&first_root) = self.doc.active_md_tree.roots.first() {
                self.select_md_node(Some(first_root), Some(window), cx);
            } else {
                self.status_text = SharedString::from("No blocks indexed in this document");
                cx.notify();
            }
            return;
        }

        if let Some(html) = self.doc.active_html.as_ref()
            && !html.sections.is_empty()
        {
            let levels: Vec<usize> = html.sections.iter().map(|s| s.level as usize).collect();
            if ascend {
                if let Some(cur) = self.doc.active_html_section {
                    let chain = heading_ancestor_chain(&levels, cur);
                    if chain.len() >= 2 {
                        self.select_html_section(Some(chain[chain.len() - 2]), Some(window), cx);
                    } else {
                        self.select_html_section(None, Some(window), cx);
                        self.workspace.dataspace_depth = 0;
                        cx.notify();
                    }
                } else {
                    self.workspace.dataspace_depth = 0;
                    cx.notify();
                }
            } else if let Some(cur) = self.doc.active_html_section {
                if let Some(first_child) = heading_direct_children(&levels, Some(cur)).into_iter().next() {
                    self.select_html_section(Some(first_child), Some(window), cx);
                } else {
                    self.status_text = SharedString::from("Already at leaf heading");
                    cx.notify();
                }
            } else if let Some(first_root) = heading_direct_children(&levels, None).into_iter().next() {
                self.select_html_section(Some(first_root), Some(window), cx);
            }
            return;
        }

        if let Some(word) = self.doc.active_word.as_ref()
            && !word.sections.is_empty()
        {
            let levels: Vec<usize> = word.sections.iter().map(|s| s.level as usize).collect();
            if ascend {
                if let Some(cur) = self.doc.active_word_section {
                    let chain = heading_ancestor_chain(&levels, cur);
                    if chain.len() >= 2 {
                        self.select_word_section(Some(chain[chain.len() - 2]), Some(window), cx);
                    } else {
                        self.select_word_section(None, Some(window), cx);
                        self.workspace.dataspace_depth = 0;
                        cx.notify();
                    }
                } else {
                    self.workspace.dataspace_depth = 0;
                    cx.notify();
                }
            } else if let Some(cur) = self.doc.active_word_section {
                if let Some(first_child) = heading_direct_children(&levels, Some(cur)).into_iter().next() {
                    self.select_word_section(Some(first_child), Some(window), cx);
                } else {
                    self.status_text = SharedString::from("Already at leaf heading");
                    cx.notify();
                }
            } else if let Some(first_root) = heading_direct_children(&levels, None).into_iter().next() {
                self.select_word_section(Some(first_root), Some(window), cx);
            }
            return;
        }

        // PDF / Slide Deck / Plain prose: Depth 0 (Files) <-> Depth 1 (Pages / Slides)
        if ascend {
            self.workspace.dataspace_depth = 0;
            let fname = self.workspace.active_doc.as_deref().unwrap_or("Workspace");
            self.status_text = SharedString::from(sc_hint(format!(
                "Depth 0 (Files): {fname} — Alt+←/→ cycles files"
            )));
            cx.notify();
        } else {
            self.workspace.dataspace_depth = 1;
            if let Some(deck) = self.doc.active_deck.as_ref() {
                self.status_text = SharedString::from(sc_hint(format!(
                    "Depth 1 (Slides): {}::slide[{}] — Alt+←/→ steps slides",
                    deck.rel_path,
                    self.doc.active_deck_slide + 1
                )));
                cx.notify();
            } else if let Some(pdf) = self.doc.active_pdf.as_ref() {
                self.status_text = SharedString::from(sc_hint(format!(
                    "Depth 1 (Pages): {}::page[{}] — Alt+←/→ steps pages",
                    pdf.rel_path,
                    self.doc.active_pdf_page + 1
                )));
                cx.notify();
            }
        }
    }


    /// Computes the canonical Phase 15 dataspace address of whatever node/item is currently focused
    /// in Column 2 (across Files, Tables, JSON/YAML/TOML/XML, Markdown, HTML, PDF, and Slide Decks).
    pub(crate) fn focused_dataspace_address(&self, include_file_anchor: bool) -> Option<String> {
        if !self.layout.doc_col_open {
            return None;
        }
        let rel = self.workspace.active_doc.as_deref()?;
        if self.workspace.dataspace_depth == 0 {
            return Some(rel.to_string());
        }

        let node_part: Option<String> = if let Some(wb) = self.doc.active_table.as_ref() {
            let sh = wb.active_sheet(self.doc.active_table_sheet)?;
            let include_sheet = !wb.kind.is_delimited() || wb.sheets.len() > 1;
            let sh_ident = format_dataspace_ident(&sh.name);
            let prefix = |tail: String| {
                if include_sheet {
                    format!("{sh_ident}.{tail}")
                } else {
                    tail
                }
            };
            if let Some((r, c)) = self.doc.active_table_selected_cell {
                let coord = format!(
                    "{}{}",
                    excel_col_letter(c),
                    if sh.has_header { r + 2 } else { r + 1 }
                );
                Some(prefix(format!("cell[{coord}]")))
            } else if let Some(r) = self.doc.active_table_selected_row {
                Some(prefix(format!("row[{}]", r + 1)))
            } else if self.workspace.dataspace_depth == 1 && include_sheet {
                Some(sh_ident)
            } else if let Some(c) = self.doc.active_table_selected_col {
                if let Some(col) = sh.columns.get(c) {
                    Some(prefix(format!("column[{}]", col.key)))
                } else {
                    Some(prefix(format!("column[{}]", excel_col_letter(c))))
                }
            } else if include_sheet {
                Some(sh_ident)
            } else {
                None
            }
        } else if let Some(doc) = self.doc.active_structured.as_ref() {
            self.doc.active_structured_node
                .and_then(|i| doc.nodes.get(i))
                .map(|n| {
                    if doc.format == StructuredFormat::Xml {
                        n.path
                            .trim_start_matches('/')
                            .replace('/', ".")
                            .replace("[@", "[")
                    } else {
                        n.path.clone()
                    }
                })
        } else if self.doc.active_pdf.is_some() {
            Some(format!("page[{}]", self.doc.active_pdf_page + 1))
        } else if self.doc.active_deck.is_some() {
            Some(format!("slide[{}]", self.doc.active_deck_slide + 1))
        } else if let Some(html) = self.doc.active_html.as_ref() {
            self.doc.active_html_section
                .and_then(|i| html.sections.get(i))
                .map(|s| format!("section[{}]", s.slug))
        } else if let Some(word) = self.doc.active_word.as_ref() {
            self.doc.active_word_section
                .and_then(|i| word.sections.get(i))
                .map(|s| format!("section[{}]", s.slug))
        } else if self.is_plain_prose_doc() {
            let mut parts: Vec<String> = Vec::new();
            if let Some(node) = self
                .doc
                .active_md_node
                .and_then(|id| self.doc.active_md_tree.get(id))
            {
                parts.push(node.path.clone());
            } else {
                if let Some(sec) = self
                    .doc
                    .active_md_section
                    .and_then(|i| self.doc.active_md_sections.get(i))
                {
                    parts.push(sec.slug.trim_start_matches('#').to_string());
                }
                if let Some(p) = self.doc.active_md_para {
                    parts.push(format!("para[{p}]"));
                }
            }
            if let Some(s) = self.doc.active_md_sent {
                parts.push(format!("sentence[{s}]"));
            }
            if let Some(w) = self.doc.active_md_word {
                parts.push(format!("word[{w}]"));
            }
            if parts.is_empty() {
                None
            } else {
                Some(parts.join("."))
            }
        } else {
            None
        };

        Some(match node_part {
            Some(np) if include_file_anchor => format!("{rel}::{np}"),
            Some(np) => np,
            None => rel.to_string(),
        })
    }


    /// Inserts the focused Column 2 dataspace address (`Alt+.` concise / `Alt+Shift+.` full `file::node`)
    /// cleanly at the active cursor in the Prompt (or `Ctrl+I` AI Drawer) without disturbing existing text.
    pub(crate) fn insert_focused_dataspace_path(
        &mut self,
        include_file_anchor: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let overlay = self.current_overlay_state();
        if overlay != OverlayState::None && overlay != OverlayState::CommandPopup {
            return;
        }
        let Some(addr) = self.focused_dataspace_address(include_file_anchor) else {
            self.status_text = SharedString::from(
                "Open a document in Column 2 (Ctrl+P) before inserting a dataspace path (Alt+.)",
            );
            cx.notify();
            return;
        };

        let splice_with_smart_spaces = |existing: &str, cursor: usize, token: &str| -> (String, usize) {
            let mut cur = cursor.min(existing.len());
            while cur > 0 && !existing.is_char_boundary(cur) {
                cur -= 1;
            }
            let before = &existing[..cur];
            let after = &existing[cur..];
            let need_leading_space = before.chars().last().is_some_and(|ch| {
                !ch.is_whitespace() && !matches!(ch, '(' | '[' | '"' | '\'' | ':' | '`')
            });
            let need_trailing_space = after.chars().next().is_some_and(|ch| {
                !ch.is_whitespace()
                    && !matches!(ch, '.' | ',' | ';' | ':' | ')' | ']' | '?' | '!' | '"' | '\'' | '`')
            });
            let mut out = String::with_capacity(existing.len() + token.len() + 2);
            out.push_str(before);
            if need_leading_space {
                out.push(' ');
            }
            out.push_str(token);
            let next_cur = out.len();
            if need_trailing_space {
                out.push(' ');
            }
            out.push_str(after);
            (out, next_cur)
        };

        if self.ai_drawer.open {
            let (cur_val, cur_pos) = {
                let inp = self.ai_drawer.input.read(cx);
                (inp.value().to_string(), inp.cursor())
            };
            let (next_val, next_cur) = splice_with_smart_spaces(&cur_val, cur_pos, &addr);
            self.ai_drawer.input.update(cx, |inp, cx| {
                inp.set_value(next_val, window, cx);
                inp.set_selections(vec![(next_cur..next_cur, false)], cx);
                inp.focus(window, cx);
            });
            self.on_ai_drawer_changed(cx);
            self.status_text = SharedString::from(format!("Inserted `{addr}` into Smart Popup"));
            cx.notify();
            return;
        }

        // If the Prompt is currently hosting a Document or Table Editor, copy non-destructively instead of mutating file content.
        if self.workspace.editing_file.is_some() || self.doc.active_table_editor.is_some() {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(addr.clone()));
            self.status_text = SharedString::from(format!(
                "Copied `{addr}` to clipboard (editor active)"
            ));
            cx.notify();
            return;
        }

        let (cur_val, cur_pos) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.cursor())
        };
        let (next_val, next_cur) = splice_with_smart_spaces(&cur_val, cur_pos, &addr);
        self.set_prompt_text_at(next_val, next_cur, true, window, cx);
        self.on_prompt_changed(cx);
        self.sync_vim_cursor(cx);
        self.status_text = SharedString::from(format!("Inserted `{addr}` at cursor"));
        cx.notify();
    }


    pub(crate) fn focus_structured_post_save(
        &mut self,
        target: Option<&str>,
        line: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.doc.active_structured.as_ref() else {
            return;
        };
        if let Some(tgt) = target
            && let Some(node) = doc.find_node_by_target(tgt)
        {
            let idx = doc.nodes.iter().position(|n| {
                n.path == node.path
                    && n.line_start == node.line_start
                    && n.entry_start == node.entry_start
            });
            let line_start = node.line_start;
            let span_lines = node.line_end.saturating_sub(node.line_start) + 1;
            self.doc.active_structured_node = idx;
            self.scroll_structured_line_into_view(line_start, span_lines, false);
            self.refresh_predictive_sources();
            cx.notify();
            return;
        }
        if let Some(l) = line {
            let clamped = l.clamp(1, doc.line_index.line_count().max(1));
            let node_idx = doc.innermost_node_at_line(clamped);
            let span_lines = node_idx
                .and_then(|i| doc.nodes.get(i))
                .map(|n| n.line_end.saturating_sub(n.line_start) + 1)
                .unwrap_or(1);
            self.doc.active_structured_node = node_idx;
            self.scroll_structured_line_into_view(clamped, span_lines, false);
            self.refresh_predictive_sources();
            cx.notify();
        }
    }


    /// Extracts a breadth-first, capped (<= 260) structural symbol list from ONLY the
    /// currently focused & visible Document Column file (JSON/YAML/TOML/XML paths & tags,
    /// CSV/TSV/Excel sheets & column keys, Markdown headings). Purged when unfocused/closed.
    pub(crate) fn build_active_doc_structures(&self) -> Vec<String> {
        const MAX_DOC_STRUCTURES: usize = 260;
        if !self.layout.doc_col_open || self.workspace.active_doc.is_none() {
            return Vec::new();
        }
        let mut out: Vec<String> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut push = |raw: &str, cap: usize| -> bool {
            let s = raw.trim();
            let quoted_ok = s.contains("[\"");
            if s.len() < 2 || s.len() > 80 || (!quoted_ok && s.chars().any(char::is_whitespace)) {
                return out.len() < cap;
            }
            if out.len() < cap && seen.insert(s.to_ascii_lowercase()) {
                out.push(s.to_string());
            }
            out.len() < cap
        };

        if let Some(wb) = self.doc.active_table.as_ref() {
            let include_sheet = !wb.kind.is_delimited() || wb.sheets.len() > 1;
            // Active sheet first: canonical Phase 15 dot / bracket-quoted paths + axes (zero `/` inside structures!)
            if let Some(sheet) = wb.active_sheet(self.doc.active_table_sheet) {
                let sh_ident = format_dataspace_ident(&sheet.name);
                if include_sheet {
                    push(&sh_ident, MAX_DOC_STRUCTURES);
                    push(&format!("{sh_ident}.row[1]"), MAX_DOC_STRUCTURES);
                    push(&format!("{sh_ident}.cell[A1]"), MAX_DOC_STRUCTURES);
                    for col in &sheet.columns {
                        push(&join_dataspace_segment(&sh_ident, &col.key), MAX_DOC_STRUCTURES);
                        push(&format!("{sh_ident}.column[{}]", col.key), MAX_DOC_STRUCTURES);
                    }
                }
                push("row[1]", MAX_DOC_STRUCTURES);
                push("cell[A1]", MAX_DOC_STRUCTURES);
                for col in &sheet.columns {
                    push(&format!("column[{}]", col.key), MAX_DOC_STRUCTURES);
                    push(&col.key, MAX_DOC_STRUCTURES);
                }
            }
            for (idx, sheet) in wb.sheets.iter().enumerate() {
                if idx == self.doc.active_table_sheet {
                    continue;
                }
                let sh_ident = format_dataspace_ident(&sheet.name);
                push(&sh_ident, MAX_DOC_STRUCTURES);
                push(&format!("{sh_ident}.row[1]"), MAX_DOC_STRUCTURES);
                push(&format!("{sh_ident}.cell[A1]"), MAX_DOC_STRUCTURES);
                for col in &sheet.columns {
                    push(&join_dataspace_segment(&sh_ident, &col.key), MAX_DOC_STRUCTURES);
                    push(&format!("{sh_ident}.column[{}]", col.key), MAX_DOC_STRUCTURES);
                    push(&col.key, MAX_DOC_STRUCTURES);
                }
            }
            return out;
        }

        if let Some(doc) = self.doc.active_structured.as_ref() {
            let fmt_node = |p: &str| -> String {
                if doc.format == StructuredFormat::Xml {
                    p.trim_start_matches('/')
                        .replace('/', ".")
                        .replace("[@", "[")
                } else {
                    p.to_string()
                }
            };
            // 1. Prioritize currently selected node & its immediate children
            if let Some(sel) = self
                .doc.active_structured_node
                .and_then(|i| doc.nodes.get(i))
            {
                push(&fmt_node(&sel.path), MAX_DOC_STRUCTURES);
                if let Some(alt) = sel.alt_path.as_deref() {
                    push(&fmt_node(alt), MAX_DOC_STRUCTURES);
                }
                if doc.format == StructuredFormat::Xml {
                    push(&format!("<{}>", sel.key), MAX_DOC_STRUCTURES);
                }
                let child_prefix_dot = format!("{}.", sel.path);
                let child_prefix_idx = format!("{}[", sel.path);
                let child_prefix_slash = format!("{}/", sel.path);
                for n in &doc.nodes {
                    if n.depth == sel.depth + 1
                        && (n.path.starts_with(&child_prefix_dot)
                            || n.path.starts_with(&child_prefix_idx)
                            || n.path.starts_with(&child_prefix_slash))
                    {
                        push(&fmt_node(&n.path), MAX_DOC_STRUCTURES);
                        if doc.format == StructuredFormat::Xml {
                            push(&format!("<{}>", n.key), MAX_DOC_STRUCTURES);
                        }
                    }
                }
            }

            // 2. Breadth-first scan across all indexed nodes (shallower paths first so Fish steps cleanly!)
            let mut order: Vec<usize> = (0..doc.nodes.len()).collect();
            order.sort_by_key(|&i| (doc.nodes[i].depth, doc.nodes[i].line_start));
            for i in order {
                let n = &doc.nodes[i];
                if !push(&fmt_node(&n.path), MAX_DOC_STRUCTURES) {
                    break;
                }
                if let Some(alt) = n.alt_path.as_deref() {
                    push(&fmt_node(alt), MAX_DOC_STRUCTURES);
                }
                if doc.format == StructuredFormat::Xml {
                    push(&format!("<{}>", n.key), MAX_DOC_STRUCTURES);
                } else if n.key.contains('_') || n.key.contains('-') {
                    push(&n.key, MAX_DOC_STRUCTURES);
                }
            }
            return out;
        }

        if let Some(pdf) = self.doc.active_pdf.as_ref() {
            for p in pdf.pages.iter().take(60) {
                if !push(&format!("page[{}]", p.page_num), MAX_DOC_STRUCTURES) {
                    break;
                }
            }
            return out;
        }

        if let Some(html) = self.doc.active_html.as_ref() {
            for sec in html.sections.iter().take(80) {
                if let Some(id) = sec.id.as_deref() {
                    push(&format!("section[{id}]"), MAX_DOC_STRUCTURES);
                }
                if !push(&format!("section[{}]", sec.slug), MAX_DOC_STRUCTURES) {
                    break;
                }
            }
            return out;
        }

        if let Some(word) = self.doc.active_word.as_ref() {
            for sec in word.sections.iter().take(80) {
                if !push(&format!("section[{}]", sec.slug), MAX_DOC_STRUCTURES) {
                    break;
                }
            }
            return out;
        }

        if let Some(deck) = self.doc.active_deck.as_ref() {
            for slide in deck.slides.iter().take(60) {
                if !push(&format!("slide[{}]", slide.slide_num), MAX_DOC_STRUCTURES) {
                    break;
                }
            }
            return out;
        }

        // 3. Markdown hierarchical document-order paths (`section.sub.list[1].item[2]`, etc.)
        if !self.doc.active_md_tree.is_empty() {
            // 3a. Prioritize currently focused node & its immediate children
            if let Some(cur_id) = self.doc.active_md_node
                && let Some(cur) = self.doc.active_md_tree.get(cur_id)
            {
                push(&cur.path, MAX_DOC_STRUCTURES);
                for &cid in &cur.children {
                    if let Some(ch) = self.doc.active_md_tree.get(cid) {
                        push(&ch.path, MAX_DOC_STRUCTURES);
                    }
                }
                if cur.supports_prose_descent() {
                    let sents = self.active_md_sentences();
                    for s in sents.iter().take(16) {
                        push(&format!("{}.sentence[{}]", cur.path, s.index), MAX_DOC_STRUCTURES);
                    }
                    let words = self.active_md_words();
                    if let Some(s_idx) = self.doc.active_md_sent {
                        for w in words.iter().take(16) {
                            push(
                                &format!("{}.sentence[{}].word[{}]", cur.path, s_idx, w.index),
                                MAX_DOC_STRUCTURES,
                            );
                        }
                    }
                }
            }
            // 3b. Breadth-first scan across all MarkdownTree nodes (shallower paths first)
            let mut order: Vec<usize> = (0..self.doc.active_md_tree.nodes.len()).collect();
            order.sort_by_key(|&i| (self.doc.active_md_tree.ancestor_chain(i).len(), i));
            for i in order {
                let n = &self.doc.active_md_tree.nodes[i];
                if !push(&n.path, MAX_DOC_STRUCTURES) {
                    break;
                }
            }
        } else {
            for sec in self.doc.active_md_sections.iter().take(80) {
                let bare = sec.slug.trim_start_matches('#');
                push(&format!("section[{bare}]"), MAX_DOC_STRUCTURES);
                if !push(&sec.slug, MAX_DOC_STRUCTURES) {
                    break;
                }
            }
        }
        if self.is_plain_prose_doc() {
            let sents = self.active_md_sentences();
            for s in sents.iter().take(16) {
                if !push(&format!("sentence[{}]", s.index), MAX_DOC_STRUCTURES) {
                    break;
                }
            }
            let words = self.active_md_words();
            for w in words.iter().take(16) {
                if !push(&format!("word[{}]", w.index), MAX_DOC_STRUCTURES) {
                    break;
                }
            }
        }
        out
    }


    pub(crate) fn resolve_workspace_rel_by_name(&self, query: &str) -> Option<String> {
        let q = query.trim().trim_start_matches("./");
        if q.is_empty() {
            return None;
        }
        if let Some(e) = self
            .workspace.files
            .iter()
            .find(|f| f.rel.eq_ignore_ascii_case(q))
        {
            return Some(e.rel.clone());
        }
        self.workspace.files
            .iter()
            .find(|f| {
                std::path::Path::new(&f.rel)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(q))
            })
            .map(|f| f.rel.clone())
    }


    /// Lazily extracts canonical Phase 15 structural symbols for any workspace file (used for
    /// cross-file `file::...` autopredict when the user addresses a file other than the active doc).
    pub(crate) fn extract_structures_for_workspace_file(&mut self, file_query: &str) -> Vec<String> {
        let Some(rel) = self.resolve_workspace_rel_by_name(file_query) else {
            return Vec::new();
        };
        if self.workspace.active_doc.as_deref() == Some(rel.as_str()) {
            return self.prompt.cached_doc_structures.clone();
        }
        let cache_key = rel.to_ascii_lowercase();
        if let Some(cached) = self.prompt.cached_file_structures.get(&cache_key) {
            return cached.clone();
        }
        let Some(root) = self.workspace.dir.as_ref() else {
            return Vec::new();
        };
        const MAX_SYMBOLS: usize = 160;
        let mut out: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut push = |raw: &str| -> bool {
            let s = raw.trim();
            let quoted_ok = s.contains("[\"");
            if s.len() < 2 || s.len() > 80 || (!quoted_ok && s.chars().any(char::is_whitespace)) {
                return out.len() < MAX_SYMBOLS;
            }
            if out.len() < MAX_SYMBOLS && seen.insert(s.to_ascii_lowercase()) {
                out.push(s.to_string());
            }
            out.len() < MAX_SYMBOLS
        };

        let p = std::path::Path::new(&rel);
        if let Ok((abs, norm_rel)) = resolve_workspace_path(root, &rel, true) {
            let file_bytes = std::fs::metadata(&abs).map(|m| m.len()).unwrap_or(u64::MAX);
            if file_bytes <= 512 * 1024 {
                if is_table_path(p) {
                    let cfg = self.doc.table_delim_configs.get(&norm_rel).copied();
                    if let Ok(wb) = load_workbook_file(&abs, &norm_rel, cfg) {
                        let include_sheet = !wb.kind.is_delimited() || wb.sheets.len() > 1;
                        for (idx, sheet) in wb.sheets.iter().enumerate() {
                            let sh_ident = format_dataspace_ident(&sheet.name);
                            if include_sheet {
                                push(&sh_ident);
                                push(&format!("{sh_ident}.row[1]"));
                                push(&format!("{sh_ident}.cell[A1]"));
                                for col in &sheet.columns {
                                    push(&join_dataspace_segment(&sh_ident, &col.key));
                                    push(&format!("{sh_ident}.column[{}]", col.key));
                                }
                            }
                            if idx == 0 {
                                push("row[1]");
                                push("cell[A1]");
                                for col in &sheet.columns {
                                    push(&format!("column[{}]", col.key));
                                    push(&col.key);
                                }
                            }
                        }
                    }
                } else if is_pdf_path(p) {
                    if let Ok(pdf) = load_pdf_file(&abs, &norm_rel) {
                        for pg in pdf.pages.iter().take(60) {
                            if !push(&format!("page[{}]", pg.page_num)) {
                                break;
                            }
                        }
                    }
                } else if is_deck_path(p) {
                    if let Ok(deck) = load_deck_file(&abs, &norm_rel) {
                        for sl in deck.slides.iter().take(60) {
                            if !push(&format!("slide[{}]", sl.slide_num)) {
                                break;
                            }
                        }
                    }
                } else if is_word_doc_path(p) {
                    if let Ok(word) = load_word_doc_file(&abs, &norm_rel) {
                        for sec in word.sections.iter().take(80) {
                            if !push(&format!("section[{}]", sec.slug)) {
                                break;
                            }
                        }
                    }
                } else if let Ok((_, content)) = read_workspace_file(root, &norm_rel) {
                    if is_html_path(p) {
                        let html = parse_html_document(&norm_rel, &content);
                        for sec in html.sections.iter().take(80) {
                            if let Some(id) = sec.id.as_deref() {
                                push(&format!("section[{id}]"));
                            }
                            if !push(&format!("section[{}]", sec.slug)) {
                                break;
                            }
                        }
                    } else if let Some(fmt) = StructuredFormat::from_path(p) {
                        let doc = analyze_structured_doc(&norm_rel, &content, fmt);
                        let fmt_node = |path: &str| -> String {
                            if fmt == StructuredFormat::Xml {
                                path.trim_start_matches('/')
                                    .replace('/', ".")
                                    .replace("[@", "[")
                            } else {
                                path.to_string()
                            }
                        };
                        let mut order: Vec<usize> = (0..doc.nodes.len()).collect();
                        order.sort_by_key(|&i| (doc.nodes[i].depth, doc.nodes[i].line_start));
                        for i in order {
                            let n = &doc.nodes[i];
                            if !push(&fmt_node(&n.path)) {
                                break;
                            }
                            if let Some(alt) = n.alt_path.as_deref() {
                                push(&fmt_node(alt));
                            }
                        }
                    } else {
                        let tree = parse_markdown_tree(&content);
                        let mut order: Vec<usize> = (0..tree.nodes.len()).collect();
                        order.sort_by_key(|&i| (tree.ancestor_chain(i).len(), i));
                        for i in order {
                            if !push(&tree.nodes[i].path) {
                                break;
                            }
                        }
                    }
                }
            }
        }
        self.prompt.cached_file_structures
            .insert(cache_key.clone(), out.clone());
        let query_key = file_query.trim().to_ascii_lowercase();
        if query_key != cache_key {
            self.prompt.cached_file_structures
                .insert(query_key, out.clone());
        }
        out
    }


    /// Returns the appropriate structural symbol list for the current cursor token:
    /// - If typing `<file>::<rest>`, returns `<file>`'s canonical structures (even cross-file!)
    /// - Otherwise, returns the active Document Column file's structures when Column 2 is open.
    pub(crate) fn doc_structures_for_prompt_cursor(&mut self, prompt: &str, cursor: usize) -> Vec<String> {
        let (ws, _, _) = token_at_cursor(prompt, cursor);
        let safe_cur = cursor.min(prompt.len());
        let typed = if safe_cur >= ws && prompt.is_char_boundary(ws) && prompt.is_char_boundary(safe_cur) {
            &prompt[ws..safe_cur]
        } else {
            ""
        };
        if let Some((file_part, _)) = typed.split_once("::") {
            let trimmed_f = file_part.trim();
            if !trimmed_f.is_empty() {
                let syms = self.extract_structures_for_workspace_file(trimmed_f);
                if !syms.is_empty() {
                    return syms;
                }
            }
        }
        if self.layout.doc_col_open {
            self.prompt.cached_doc_structures.clone()
        } else {
            Vec::new()
        }
    }


    /// Returns `(canonical_go_address, tooltip)` for the Document Panel navigation breadcrumb
    /// above the filename dropdown — matches the exact syntax typed after `/go` (e.g.
    /// `fulfillment_order.xml::order.items.item[2].title`, `ledger.csv::row[12]`, `guide.md::section[intro]`).
    pub(crate) fn doc_breadcrumb_address(&self) -> (String, String) {
        if let Some(pending) = self.current_pending_ws_approval() {
            let addr = pending.rel_path.clone();
            let tip = format!(
                "Reviewing proposed edit to {} (+{} / -{}) — Alt+Y Approve • Alt+N Reject",
                pending.rel_path, pending.diff.added, pending.diff.removed
            );
            return (addr, tip);
        }
        if let Some(addr) = self.focused_dataspace_address(true) {
            let tip = sc_hint(format!("Insert path into Prompt: {addr} (Alt+Shift+.)"));
            return (addr, tip);
        }
        (
            self.doc.title.to_string(),
            if cfg!(target_os = "macos") {
                "Document preview — attach a Workspace (⌘⌥W) or press ⌘P to open files".to_string()
            } else {
                "Document preview — attach a Workspace (Alt+W) or press Ctrl+P to open files"
                    .to_string()
            },
        )
    }

    /// Returns direct child indices of `parent_idx` (or top-level root nodes when `None`)
    /// inside a preorder `LoadedStructuredDoc`.
    pub(crate) fn structured_direct_children(
        doc: &LoadedStructuredDoc,
        parent_idx: Option<usize>,
    ) -> Vec<usize> {
        if doc.nodes.is_empty() {
            return Vec::new();
        }
        match parent_idx {
            None => {
                let min_d = doc.nodes.iter().map(|n| n.depth).min().unwrap_or(1);
                doc.nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| n.depth == min_d)
                    .map(|(i, _)| i)
                    .collect()
            }
            Some(pi) => {
                let Some(parent) = doc.nodes.get(pi) else {
                    return Vec::new();
                };
                let p_depth = parent.depth;
                let mut descendants = Vec::new();
                for (i, n) in doc.nodes.iter().enumerate().skip(pi + 1) {
                    if n.depth <= p_depth {
                        break;
                    }
                    descendants.push((i, n.depth));
                }
                let Some(min_child_d) = descendants.iter().map(|&(_, d)| d).min() else {
                    return Vec::new();
                };
                descendants
                    .into_iter()
                    .filter(|&(_, d)| d == min_child_d)
                    .map(|(i, _)| i)
                    .collect()
            }
        }
    }

    /// Returns the enclosing ancestor chain `[root_idx, ..., active_idx]` for the active
    /// structured node (empty at Depth 0 or when no node is selected).
    pub(crate) fn structured_ancestor_chain(&self) -> Vec<usize> {
        if self.workspace.dataspace_depth == 0 {
            return Vec::new();
        }
        let Some(doc) = self.doc.active_structured.as_ref() else {
            return Vec::new();
        };
        let Some(mut cur) = self
            .doc
            .active_structured_node
            .filter(|&i| i < doc.nodes.len())
        else {
            return Vec::new();
        };
        let mut chain = vec![cur];
        let mut cur_d = doc.nodes[cur].depth;
        while cur > 0 {
            if let Some(parent) = (0..cur).rev().find(|&i| doc.nodes[i].depth < cur_d) {
                chain.push(parent);
                cur = parent;
                cur_d = doc.nodes[parent].depth;
            } else {
                break;
            }
        }
        chain.reverse();
        chain
    }

    /// Returns ONLY the sibling nodes at `level` along the active structured ancestor chain
    /// (`level == 0` = top-level roots; `level == chain.len()` = direct children of active node).
    pub(crate) fn structured_siblings_at_level(&self, level: usize) -> Vec<usize> {
        let Some(doc) = self.doc.active_structured.as_ref() else {
            return Vec::new();
        };
        if level == 0 {
            return Self::structured_direct_children(doc, None);
        }
        let chain = self.structured_ancestor_chain();
        if let Some(&parent_idx) = chain.get(level - 1) {
            Self::structured_direct_children(doc, Some(parent_idx))
        } else {
            Vec::new()
        }
    }

    /// Computes a clean per-level segment label relative to its parent node
    /// (e.g. `milestones` -> `q1` -> `initial_skus`, or `channels` -> `[0]` -> `name`).
    pub(crate) fn structured_segment_label(
        doc: &LoadedStructuredDoc,
        idx: usize,
        parent_idx: Option<usize>,
    ) -> String {
        let Some(node) = doc.nodes.get(idx) else {
            return String::new();
        };
        let raw_path = if doc.format == StructuredFormat::Xml {
            node.path
                .trim_start_matches('/')
                .replace('/', ".")
                .replace("[@", "[")
        } else {
            node.path.clone()
        };
        if let Some(pi) = parent_idx
            && let Some(parent) = doc.nodes.get(pi)
        {
            let parent_path = if doc.format == StructuredFormat::Xml {
                parent
                    .path
                    .trim_start_matches('/')
                    .replace('/', ".")
                    .replace("[@", "[")
            } else {
                parent.path.clone()
            };
            if let Some(rest) = raw_path.strip_prefix(&parent_path) {
                let cleaned = rest.strip_prefix('.').unwrap_or(rest);
                if !cleaned.is_empty() {
                    return cleaned.to_string();
                }
            }
        }
        raw_path
    }

    /// Returns the document-order Markdown AST ancestor chain `[root_id, ..., active_node_id]`
    /// (empty at Depth 0).
    pub(crate) fn md_ancestor_chain(&self) -> Vec<usize> {
        if self.workspace.dataspace_depth == 0 || self.doc.active_md_tree.is_empty() {
            return Vec::new();
        }
        let Some(cur) = self
            .doc
            .active_md_node
            .filter(|&id| id < self.doc.active_md_tree.nodes.len())
        else {
            return Vec::new();
        };
        self.doc.active_md_tree.ancestor_chain(cur)
    }

    pub(crate) fn md_siblings_at_level(&self, level: usize) -> Vec<usize> {
        if self.doc.active_md_tree.is_empty() {
            return Vec::new();
        }
        if level == 0 {
            return self.doc.active_md_tree.roots.clone();
        }
        let chain = self.md_ancestor_chain();
        if let Some(&parent) = chain.get(level - 1) {
            self.doc.active_md_tree.children_of(Some(parent)).to_vec()
        } else {
            Vec::new()
        }
    }

    /// Returns the heading ancestor chain `[h1_idx, ..., active_idx]` for HTML (empty at Depth 0).
    pub(crate) fn html_ancestor_chain(&self) -> Vec<usize> {
        if self.workspace.dataspace_depth == 0 {
            return Vec::new();
        }
        let Some(html) = self.doc.active_html.as_ref() else {
            return Vec::new();
        };
        let Some(cur) = self
            .doc
            .active_html_section
            .filter(|&i| i < html.sections.len())
        else {
            return Vec::new();
        };
        let levels: Vec<usize> = html.sections.iter().map(|s| s.level as usize).collect();
        heading_ancestor_chain(&levels, cur)
    }

    pub(crate) fn html_siblings_at_level(&self, level: usize) -> Vec<usize> {
        let Some(html) = self.doc.active_html.as_ref() else {
            return Vec::new();
        };
        let levels: Vec<usize> = html.sections.iter().map(|s| s.level as usize).collect();
        if level == 0 {
            return heading_direct_children(&levels, None);
        }
        let chain = self.html_ancestor_chain();
        if let Some(&parent) = chain.get(level - 1) {
            heading_direct_children(&levels, Some(parent))
        } else {
            Vec::new()
        }
    }

    /// Returns the heading ancestor chain `[h1_idx, ..., active_idx]` for Word/ODT (empty at Depth 0).
    pub(crate) fn word_ancestor_chain(&self) -> Vec<usize> {
        if self.workspace.dataspace_depth == 0 {
            return Vec::new();
        }
        let Some(word) = self.doc.active_word.as_ref() else {
            return Vec::new();
        };
        let Some(cur) = self
            .doc
            .active_word_section
            .filter(|&i| i < word.sections.len())
        else {
            return Vec::new();
        };
        let levels: Vec<usize> = word.sections.iter().map(|s| s.level as usize).collect();
        heading_ancestor_chain(&levels, cur)
    }

    pub(crate) fn word_siblings_at_level(&self, level: usize) -> Vec<usize> {
        let Some(word) = self.doc.active_word.as_ref() else {
            return Vec::new();
        };
        let levels: Vec<usize> = word.sections.iter().map(|s| s.level as usize).collect();
        if level == 0 {
            return heading_direct_children(&levels, None);
        }
        let chain = self.word_ancestor_chain();
        if let Some(&parent) = chain.get(level - 1) {
            heading_direct_children(&levels, Some(parent))
        } else {
            Vec::new()
        }
    }

}

/// Returns a clear 1-based indexing hint if a query targets a 0-based table/doc axis
/// (`col[0]`, `row[0]`, `section[0]`, `page[0]`, `slide[0]`).
pub(crate) fn zero_based_axis_hint(raw: &str) -> Option<&'static str> {
    let low = raw.trim().to_ascii_lowercase();
    if low.contains("column[0]") || low.ends_with("column 0") || low == "column 0" {
        Some("Columns are 1-based — use column[1], column[A], or column[<header>]")
    } else if low.contains("row[0]") || low.ends_with("row 0") || low == "row 0" {
        Some("Rows are 1-based — use row[1] for the first data row")
    } else if low.contains("section[0]") || low == "#0" {
        Some("Sections are 1-based — use section[1] or section[<slug>]")
    } else if low.contains("paragraph[0]") {
        Some("Paragraphs are 1-based — use paragraph[1]")
    } else if low.contains("sentence[0]") {
        Some("Sentences are 1-based — use sentence[1]")
    } else if low.contains("word[0]") {
        Some("Words are 1-based — use word[1]")
    } else if low.contains("page[0]") || low.contains("slide[0]") {
        Some("Pages and slides are 1-based — use page[1] or slide[1]")
    } else {
        None
    }
}

/// Computes the enclosing heading ancestor chain `[root_idx, ..., active_idx]` from heading levels.
pub(crate) fn heading_ancestor_chain(levels: &[usize], active_idx: usize) -> Vec<usize> {
    if active_idx >= levels.len() {
        return Vec::new();
    }
    let mut chain = vec![active_idx];
    let mut cur_lvl = levels[active_idx];
    for i in (0..active_idx).rev() {
        if levels[i] < cur_lvl {
            chain.push(i);
            cur_lvl = levels[i];
        }
    }
    chain.reverse();
    chain
}

/// Computes ONLY the direct child headings of `parent_idx` (or top-level root headings when `None`).
pub(crate) fn heading_direct_children(
    levels: &[usize],
    parent_idx: Option<usize>,
) -> Vec<usize> {
    match parent_idx {
        None => {
            let mut roots = Vec::new();
            let mut min_so_far = usize::MAX;
            for (i, &lvl) in levels.iter().enumerate() {
                if lvl <= min_so_far {
                    roots.push(i);
                    min_so_far = lvl;
                }
            }
            roots
        }
        Some(pi) => {
            let Some(&p_lvl) = levels.get(pi) else {
                return Vec::new();
            };
            let mut children = Vec::new();
            let mut min_child = usize::MAX;
            for (i, &lvl) in levels.iter().enumerate().skip(pi + 1) {
                if lvl <= p_lvl {
                    break;
                }
                if lvl <= min_child {
                    children.push(i);
                    min_child = lvl;
                }
            }
            children
        }
    }
}
