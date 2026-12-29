//! Phase 1.1B: Shared Semantic Embeddings orchestration for:
//! - Lexicon Reverse Dictionary Tier 3 (`headword_embeddings` in `lexicon.db`)
//! - Opt-In Workspace Concept Search (`workspace_chunk_embeddings` in `jinrai.db`)
//! - Compact "Semantic Search (Opt-In)" settings card inside the Providers modal (`Alt+A`).

use crate::*;

/// Default cap for curated Lexicon Tier 3 headwords (high-value WordNet/Wiktionary vocabulary).
pub(crate) const LEXICON_SEMANTIC_HEADWORD_CAP: usize = 12_000;

impl JinraiApp {
    /// Resolves `(provider, model, api_key, model_key)` for the configured Semantic Search engine.
    pub(crate) fn resolve_active_embedding_target(
        &self,
    ) -> Option<(LlmProviderConfig, String, Option<String>, String)> {
        let installed_names: Vec<String> = self.llm.models.iter().map(|m| m.name.clone()).collect();
        let (provider, model) = resolve_embedding_target(
            &self.config.embeddings,
            &self.config.providers.llm,
            &self.llm.active_provider_id,
            &installed_names,
        )?;
        let api_key = self.llm.secrets.resolve_llm_api_key(&provider);
        let model_key = embedding_model_key(provider.protocol, &model);
        Some((provider, model, api_key, model_key))
    }

    /// Refreshes cached `(embedded, total)` counters for Workspace and Lexicon without hitting
    /// SQLite inside `render()`. Syncs lightweight file timestamps first so edited/added workspace
    /// files immediately surface as needing an incremental reindex—never auto-embedding on its own.
    pub(crate) fn refresh_semantic_index_stats(&mut self, cx: &mut Context<Self>) {
        let model_key = self
            .resolve_active_embedding_target()
            .map(|(_, _, _, mk)| mk)
            .unwrap_or_default();

        self.semantic.last_ws_stats = if let Some(root) = self.workspace.dir.as_deref() {
            let _ = self.store.sync_workspace_index(root);
            self.store
                .workspace_embedding_stats(root, &model_key)
                .unwrap_or((0, 0))
        } else {
            (0, 0)
        };

        self.semantic.last_lex_stats = if let Some(st) = self.lexicon.store.as_ref() {
            st.semantic_index_stats(&model_key, LEXICON_SEMANTIC_HEADWORD_CAP)
        } else {
            (0, 0)
        };
        cx.notify();
    }

    pub(crate) fn set_embeddings_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.embeddings.enabled = enabled;
        self.persist_config();
        self.refresh_semantic_index_stats(cx);
        if enabled {
            self.status_text = SharedString::from(
                "Semantic Search enabled — click Index Workspace or Build Lexicon Index when ready",
            );
        } else {
            self.stop_workspace_semantic_indexing(cx);
            self.stop_lexicon_semantic_indexing(cx);
            self.results.global_search_ws_semantic_hits.clear();
            self.semantic.ws_query_error = None;
            self.status_text = SharedString::from("Semantic Search disabled");
        }
        cx.notify();
    }

    pub(crate) fn set_embeddings_provider(
        &mut self,
        provider_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.embeddings.provider_id = provider_id;
        // Clear stale model override when switching protocols unless user explicitly types one
        self.config.embeddings.model.clear();
        self.semantic.model_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
        self.persist_config();
        self.refresh_semantic_index_stats(cx);
        cx.notify();
    }

    pub(crate) fn set_embeddings_model(
        &mut self,
        model: String,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let clean = model.trim().to_string();
        self.config.embeddings.model = clean.clone();
        if let Some(w) = window {
            self.semantic.model_input.update(cx, |inp, cx| {
                inp.set_value(clean, w, cx);
            });
        }
        self.persist_config();
        self.refresh_semantic_index_stats(cx);
        cx.notify();
    }

    pub(crate) fn stop_workspace_semantic_indexing(&mut self, cx: &mut Context<Self>) {
        self.semantic.ws_cancel.store(true, Ordering::SeqCst);
        self.semantic.ws_busy = false;
        self.semantic.ws_status = SharedString::from("Workspace semantic indexing stopped");
        cx.notify();
    }

    pub(crate) fn stop_lexicon_semantic_indexing(&mut self, cx: &mut Context<Self>) {
        self.semantic.lex_cancel.store(true, Ordering::SeqCst);
        self.semantic.lex_busy = false;
        self.semantic.lex_status = SharedString::from("Lexicon meaning indexing stopped");
        cx.notify();
    }

    /// Pulls the selected Ollama embedding model via `POST /api/pull` in 1 click without
    /// requiring the user to open a terminal.
    pub(crate) fn pull_selected_ollama_embedding_model(&mut self, cx: &mut Context<Self>) {
        if self.semantic.pull_busy {
            return;
        }
        let Some((provider, model, api_key, _)) = self.resolve_active_embedding_target() else {
            return;
        };
        if provider.protocol != LlmProtocol::Ollama {
            return;
        }
        let global_online = self.config.providers.global_online;
        self.semantic.pull_busy = true;
        self.semantic.pull_status = SharedString::from(format!(
            "Pulling `{model}` into Ollama (usually ~270 MB, a few seconds)…"
        ));
        cx.notify();

        let rt = self.rt.clone();
        let base_url = provider.base_url.clone();
        let mdl = model.clone();
        cx.spawn(async move |this, cx| {
            let res: anyhow::Result<()> = rt
                .spawn(async move {
                    pull_ollama_model(&base_url, api_key.as_deref(), &mdl, global_online).await
                })
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!("pull task error: {e}")));

            let _ = this.update(cx, |app, cx| {
                app.semantic.pull_busy = false;
                match res {
                    Ok(()) => {
                        app.semantic.pull_status = SharedString::from(format!(
                            "Installed `{model}` in Ollama — click Index Workspace or Build Lexicon Index when ready"
                        ));
                        app.refresh_models(cx);
                        app.refresh_semantic_index_stats(cx);
                    }
                    Err(err) => {
                        app.semantic.pull_status = SharedString::from(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Incrementally embeds any unembedded workspace chunks in background batches of 24.
    pub(crate) fn start_workspace_semantic_indexing(&mut self, cx: &mut Context<Self>) {
        if self.semantic.ws_busy {
            return;
        }
        let Some(ws_root) = self.workspace.dir.clone() else {
            self.semantic.ws_status = SharedString::from("Attach a Workspace folder first");
            cx.notify();
            return;
        };
        let Some((provider, model, api_key, model_key)) = self.resolve_active_embedding_target()
        else {
            self.semantic.ws_status = SharedString::from(
                "No embedding-capable provider configured (use Ollama, OpenAI, or Gemini)",
            );
            cx.notify();
            return;
        };
        let global_online = self.config.providers.global_online;
        if let Err(err) = enforce_global_online_gate(&provider.base_url, global_online, &provider.name)
        {
            self.semantic.ws_status = SharedString::from(err.to_string());
            cx.notify();
            return;
        }

        // Ensure FTS5 chunks exist first so new files have rows in `workspace_chunks`
        let _ = self.store.sync_workspace_index(&ws_root);
        let db_path = self.store.db_path().to_path_buf();
        let cancel = Arc::new(AtomicBool::new(false));
        self.semantic.ws_cancel = cancel.clone();
        self.semantic.ws_busy = true;
        self.semantic.ws_status = SharedString::from(format!("Indexing workspace via {model}…"));
        cx.notify();

        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            loop {
                if cancel.load(Ordering::SeqCst) {
                    let _ = this.update(cx, |app, cx| {
                        app.semantic.ws_busy = false;
                        app.refresh_semantic_index_stats(cx);
                    });
                    break;
                }
                let db_p = db_path.clone();
                let ws_r = ws_root.clone();
                let mk = model_key.clone();
                let prov = provider.clone();
                let mdl = model.clone();
                let key = api_key.clone();

                let batch_res: anyhow::Result<(usize, usize, usize)> = rt
                    .spawn(async move {
                        let store = JinraiStore::open(&db_p)?;
                        let pending = store.list_unembedded_workspace_chunks(&ws_r, &mk, 24)?;
                        if pending.is_empty() {
                            let (emb, tot) = store.workspace_embedding_stats(&ws_r, &mk)?;
                            return Ok((0, emb, tot));
                        }
                        let texts: Vec<String> = pending.iter().map(|p| p.3.clone()).collect();
                        let vecs = embed_texts(&prov, key.as_deref(), &mdl, &texts, global_online)
                            .await?;
                        let mut dim = 0usize;
                        let mut encoded: Vec<(i64, Vec<u8>)> = Vec::with_capacity(vecs.len());
                        for ((chunk_id, _, _, _), v) in pending.into_iter().zip(vecs.into_iter()) {
                            if let Some(q8) = quantize_l2_normalized(&v) {
                                dim = q8.len();
                                encoded.push((chunk_id, q8));
                            }
                        }
                        let written = store.upsert_workspace_chunk_embeddings(&ws_r, &mk, dim, &encoded)?;
                        let (emb, tot) = store.workspace_embedding_stats(&ws_r, &mk)?;
                        Ok((written, emb, tot))
                    })
                    .await
                    .unwrap_or_else(|e| Err(anyhow::anyhow!("embedding task join error: {e}")));

                match batch_res {
                    Ok((written, emb, tot)) => {
                        let _ = this.update(cx, |app, cx| {
                            app.semantic.last_ws_stats = (emb, tot);
                            if written == 0 || emb >= tot {
                                app.semantic.ws_busy = false;
                                app.semantic.ws_status = SharedString::from(format!(
                                    "Workspace ready: {emb} / {tot} chunks indexed ({model})"
                                ));
                            } else {
                                app.semantic.ws_status = SharedString::from(format!(
                                    "Indexing workspace: {emb} / {tot} chunks…"
                                ));
                            }
                            cx.notify();
                        });
                        if written == 0 || emb >= tot {
                            break;
                        }
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        let _ = this.update(cx, |app, cx| {
                            app.semantic.ws_busy = false;
                            app.semantic.ws_status = SharedString::from(msg);
                            cx.notify();
                        });
                        break;
                    }
                }
            }
        })
        .detach();
    }

    /// Incrementally builds Tier 3 meaning embeddings in `lexicon.db` in batches of 48 curated
    /// headwords (up to `LEXICON_SEMANTIC_HEADWORD_CAP`). Safe to pause/resume anytime.
    pub(crate) fn start_lexicon_semantic_indexing(&mut self, cx: &mut Context<Self>) {
        if self.semantic.lex_busy {
            return;
        }
        if !self.ensure_lexicon_loaded() {
            self.semantic.lex_status =
                SharedString::from("Install offline Lexicon first (Alt+L → Install)");
            cx.notify();
            return;
        }
        let Some((provider, model, api_key, model_key)) = self.resolve_active_embedding_target()
        else {
            self.semantic.lex_status = SharedString::from(
                "No embedding-capable provider configured (use Ollama, OpenAI, or Gemini)",
            );
            cx.notify();
            return;
        };
        let global_online = self.config.providers.global_online;
        if let Err(err) = enforce_global_online_gate(&provider.base_url, global_online, &provider.name)
        {
            self.semantic.lex_status = SharedString::from(err.to_string());
            cx.notify();
            return;
        }

        let lex_db_path = self.lexicon.db_path.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.semantic.lex_cancel = cancel.clone();
        self.semantic.lex_busy = true;
        self.semantic.lex_status =
            SharedString::from(format!("Building Lexicon meaning index via {model}…"));
        cx.notify();

        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            loop {
                if cancel.load(Ordering::SeqCst) {
                    let _ = this.update(cx, |app, cx| {
                        app.semantic.lex_busy = false;
                        app.refresh_semantic_index_stats(cx);
                    });
                    break;
                }
                let lp = lex_db_path.clone();
                let mk = model_key.clone();
                let prov = provider.clone();
                let mdl = model.clone();
                let key = api_key.clone();

                let batch_res: anyhow::Result<(usize, usize, usize)> = rt
                    .spawn(async move {
                        let store = LexiconStore::open_readwrite(&lp)?;
                        let pending =
                            store.list_unembedded_headwords(&mk, LEXICON_SEMANTIC_HEADWORD_CAP, 48)?;
                        if pending.is_empty() {
                            let (emb, tot) =
                                store.semantic_index_stats(&mk, LEXICON_SEMANTIC_HEADWORD_CAP);
                            return Ok((0, emb, tot));
                        }
                        let texts: Vec<String> = pending.iter().map(|c| c.embed_text()).collect();
                        let vecs = embed_texts(&prov, key.as_deref(), &mdl, &texts, global_online)
                            .await?;
                        let mut dim = 0usize;
                        let mut encoded: Vec<(LexiconEmbedCandidate, Vec<u8>)> =
                            Vec::with_capacity(vecs.len());
                        for (cand, v) in pending.into_iter().zip(vecs.into_iter()) {
                            if let Some(q8) = quantize_l2_normalized(&v) {
                                dim = q8.len();
                                encoded.push((cand, q8));
                            }
                        }
                        let written = store.upsert_headword_embeddings(&mk, dim, &encoded)?;
                        let (emb, tot) =
                            store.semantic_index_stats(&mk, LEXICON_SEMANTIC_HEADWORD_CAP);
                        Ok((written, emb, tot))
                    })
                    .await
                    .unwrap_or_else(|e| Err(anyhow::anyhow!("lexicon embedding task error: {e}")));

                match batch_res {
                    Ok((written, emb, tot)) => {
                        let _ = this.update(cx, |app, cx| {
                            app.semantic.last_lex_stats = (emb, tot);
                            if written == 0 || emb >= tot {
                                app.semantic.lex_busy = false;
                                app.semantic.lex_status = SharedString::from(format!(
                                    "Lexicon meaning index ready: {emb} / {tot} words ({model})"
                                ));
                            } else {
                                app.semantic.lex_status = SharedString::from(format!(
                                    "Building Lexicon meaning index: {emb} / {tot} words…"
                                ));
                            }
                            cx.notify();
                        });
                        if written == 0 || emb >= tot {
                            break;
                        }
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        let _ = this.update(cx, |app, cx| {
                            app.semantic.lex_busy = false;
                            app.semantic.lex_status = SharedString::from(msg);
                            cx.notify();
                        });
                        break;
                    }
                }
            }
        })
        .detach();
    }

    /// Triggers async Tier 3 Semantic Reverse Lookup in `Alt+L` Lexicon and smoothly blends
    /// meaning-based hits with instant Tier 1 FTS5 results via Reciprocal Rank Fusion.
    pub(crate) fn trigger_lexicon_semantic_reverse(
        &mut self,
        clean_desc: String,
        base_fts_hits: Vec<ReverseLookupHit>,
        cx: &mut Context<Self>,
    ) {
        self.semantic.lex_query_seq = self.semantic.lex_query_seq.wrapping_add(1);
        let seq = self.semantic.lex_query_seq;
        if !self.config.embeddings.enabled || !self.config.embeddings.lexicon_semantic_enabled {
            self.semantic.lex_query_busy = false;
            return;
        }
        let Some((provider, model, api_key, model_key)) = self.resolve_active_embedding_target()
        else {
            return;
        };
        let (embedded_cnt, _) = self
            .lexicon
            .store
            .as_ref()
            .map(|st| st.semantic_index_stats(&model_key, LEXICON_SEMANTIC_HEADWORD_CAP))
            .unwrap_or((0, 0));
        if embedded_cnt == 0 {
            return;
        }
        let global_online = self.config.providers.global_online;
        if enforce_global_online_gate(&provider.base_url, global_online, &provider.name).is_err() {
            return;
        }

        self.semantic.lex_query_busy = true;
        let lex_db_path = self.lexicon.db_path.clone();
        let register = self.lexicon.register;
        let rt = self.rt.clone();
        let q_for_embed = clean_desc.clone();

        cx.spawn(async move |this, cx| {
            let res: anyhow::Result<Vec<ReverseLookupHit>> = rt
                .spawn(async move {
                    let vecs = embed_texts(
                        &provider,
                        api_key.as_deref(),
                        &model,
                        &[q_for_embed],
                        global_online,
                    )
                    .await?;
                    let Some(q8) = vecs.first().and_then(|v| quantize_l2_normalized(v)) else {
                        return Ok(Vec::new());
                    };
                    let store = LexiconStore::open_readonly(&lex_db_path)?;
                    Ok(store.reverse_lookup_semantic(&q8, &model_key, register, 0.25, 16))
                })
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!("semantic reverse join error: {e}")));

            let _ = this.update(cx, |app, cx| {
                if app.semantic.lex_query_seq != seq {
                    return;
                }
                app.semantic.lex_query_busy = false;
                if let Ok(sem_hits) = res
                    && !sem_hits.is_empty()
                    && app.lexicon.reverse_query.as_deref() == Some(clean_desc.as_str())
                {
                    let blended = merge_reverse_hits_hybrid(&base_fts_hits, &sem_hits, 16);
                    let total = blended.len();
                    app.lexicon.reverse_hits = blended;
                    app.lexicon.selected_idx = app
                        .lexicon
                        .selected_idx
                        .min(total.saturating_sub(1));
                    app.status_text = SharedString::from(format!(
                        "Reverse Lookup: {total} match{} (FTS + Meaning) for “{clean_desc}”",
                        if total == 1 { "" } else { "es" }
                    ));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Triggers debounced opt-in Workspace Concept Search (`Ctrl+Shift+F`) over cached
    /// `workspace_chunk_embeddings`, deduplicating against exact FTS5 workspace matches.
    pub(crate) fn trigger_workspace_concept_search(
        &mut self,
        query: String,
        cx: &mut Context<Self>,
    ) {
        self.semantic.ws_query_seq = self.semantic.ws_query_seq.wrapping_add(1);
        let seq = self.semantic.ws_query_seq;
        self.semantic.ws_query_error = None;

        if !self.config.embeddings.enabled
            || !self.config.embeddings.workspace_search_enabled
            || query.trim().chars().count() < 3
        {
            self.semantic.ws_query_busy = false;
            self.results.global_search_ws_semantic_hits.clear();
            return;
        }
        let Some(ws_root) = self.workspace.dir.clone() else {
            self.semantic.ws_query_busy = false;
            self.results.global_search_ws_semantic_hits.clear();
            return;
        };
        let Some((provider, model, api_key, model_key)) = self.resolve_active_embedding_target()
        else {
            self.semantic.ws_query_busy = false;
            self.results.global_search_ws_semantic_hits.clear();
            return;
        };
        let (embedded_cnt, _) = self
            .store
            .workspace_embedding_stats(&ws_root, &model_key)
            .unwrap_or((0, 0));
        if embedded_cnt == 0 {
            self.semantic.ws_query_busy = false;
            self.results.global_search_ws_semantic_hits.clear();
            return;
        }
        let global_online = self.config.providers.global_online;
        if let Err(err) =
            enforce_global_online_gate(&provider.base_url, global_online, &provider.name)
        {
            self.semantic.ws_query_busy = false;
            self.results.global_search_ws_semantic_hits.clear();
            self.semantic.ws_query_error = Some(SharedString::from(err.to_string()));
            return;
        }

        self.semantic.ws_query_busy = true;
        let db_path = self.store.db_path().to_path_buf();
        let rt = self.rt.clone();
        let q_trimmed = query.trim().to_string();

        cx.spawn(async move |this, cx| {
            if !cfg!(test) {
                cx.background_executor()
                    .timer(Duration::from_millis(220))
                    .await;
            }
            let still_current = this
                .read_with(cx, |app, _| {
                    app.semantic.ws_query_seq == seq && app.results.global_search_open
                })
                .unwrap_or(false);
            if !still_current {
                return;
            }
            let res: anyhow::Result<Vec<(WorkspaceSearchHit, f32)>> = rt
                .spawn(async move {
                    let vecs = embed_texts(
                        &provider,
                        api_key.as_deref(),
                        &model,
                        &[q_trimmed],
                        global_online,
                    )
                    .await?;
                    let Some(q8) = vecs.first().and_then(|v| quantize_l2_normalized(v)) else {
                        return Ok(Vec::new());
                    };
                    let store = JinraiStore::open(&db_path)?;
                    store.search_workspace_semantic(&ws_root, &model_key, &q8, 0.25, 10)
                })
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!("concept search join error: {e}")));

            let _ = this.update(cx, |app, cx| {
                if app.semantic.ws_query_seq != seq {
                    return;
                }
                app.semantic.ws_query_busy = false;
                match res {
                    Ok(hits) => {
                        let existing: HashSet<(String, String)> = app
                            .results
                            .global_search_ws_hits
                            .iter()
                            .map(|h| (h.rel_path.clone(), h.node_addr.clone()))
                            .collect();
                        app.results.global_search_ws_semantic_hits = hits
                            .into_iter()
                            .filter(|(h, _)| {
                                !existing.contains(&(h.rel_path.clone(), h.node_addr.clone()))
                            })
                            .collect();
                    }
                    Err(err) => {
                        app.results.global_search_ws_semantic_hits.clear();
                        app.semantic.ws_query_error = Some(SharedString::from(err.to_string()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn accept_workspace_semantic_hit(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((hit, _)) = self.results.global_search_ws_semantic_hits.get(idx).cloned() else {
            return;
        };
        self.results.global_search_open = false;
        if !self.layout.doc_col_open {
            self.layout.doc_col_open = true;
            self.persist_session_layout();
        }
        let addr = hit.canonical_address();
        self.navigate_to_dataspace_address(&addr, false, Some(window), cx);
        self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        cx.notify();
    }

    /// Compact "Semantic Search (Opt-In)" settings card inside the Providers modal (`Alt+A` → LLM tab).
    #[inline(never)]
    pub(crate) fn render_semantic_settings_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let enabled = self.config.embeddings.enabled;
        let resolved = self.resolve_active_embedding_target();
        let active_proto = resolved
            .as_ref()
            .map(|(p, _, _, _)| p.protocol)
            .unwrap_or(LlmProtocol::Ollama);
        let active_model_label = resolved
            .as_ref()
            .map(|(_, m, _, _)| m.clone())
            .unwrap_or_else(|| "nomic-embed-text".to_string());
        let ollama_model_installed = active_proto == LlmProtocol::Ollama
            && self.llm.models.iter().any(|m| {
                let n = m.name.to_ascii_lowercase();
                let target = active_model_label.to_ascii_lowercase();
                n == target || n.starts_with(&format!("{target}:"))
            });
        let show_ollama_pull = active_proto == LlmProtocol::Ollama && !ollama_model_installed;
        let (ws_emb, ws_tot) = self.semantic.last_ws_stats;
        let (lex_emb, lex_tot) = self.semantic.last_lex_stats;
        let ws_pending = ws_tot.saturating_sub(ws_emb);
        let lex_pending = lex_tot.saturating_sub(lex_emb);

        let (ws_badge_txt, ws_badge_bg, ws_badge_fg) = if self.workspace.dir.is_none() {
            (
                "No workspace".to_string(),
                theme.muted,
                theme.muted_foreground,
            )
        } else if self.semantic.ws_busy {
            (
                "Indexing…".to_string(),
                theme.primary.opacity(0.18),
                theme.primary,
            )
        } else if ws_tot == 0 {
            ("Empty".to_string(), theme.muted, theme.muted_foreground)
        } else if ws_pending == 0 {
            (
                "✓ Up to date".to_string(),
                theme.success.opacity(0.18),
                theme.success,
            )
        } else if ws_emb > 0 {
            (
                format!("Reindex suggested · {ws_pending} new/edited"),
                theme.warning.opacity(0.20),
                theme.warning,
            )
        } else {
            (
                "Not indexed".to_string(),
                theme.muted,
                theme.muted_foreground,
            )
        };

        let (lex_badge_txt, lex_badge_bg, lex_badge_fg) = if self.semantic.lex_busy {
            (
                "Building…".to_string(),
                theme.primary.opacity(0.18),
                theme.primary,
            )
        } else if lex_tot == 0 {
            (
                "Lexicon not installed".to_string(),
                theme.muted,
                theme.muted_foreground,
            )
        } else if lex_pending == 0 {
            (
                "✓ Indexed".to_string(),
                theme.success.opacity(0.18),
                theme.success,
            )
        } else if lex_emb > 0 {
            (
                format!("Partial · {lex_pending} left"),
                theme.warning.opacity(0.20),
                theme.warning,
            )
        } else {
            (
                "Not indexed".to_string(),
                theme.muted,
                theme.muted_foreground,
            )
        };

        let mut provider_row = div().flex().flex_wrap().items_center().gap_1p5();
        let is_auto = self.config.embeddings.provider_id.trim().is_empty();
        let mut auto_btn = Button::new("semantic-prov-auto")
            .small()
            .label("Auto")
            .tooltip("Auto-select local Ollama or your active embedding-capable provider")
            .on_click(cx.listener(|this, _, window, cx| {
                this.set_embeddings_provider(String::new(), window, cx);
            }));
        auto_btn = if is_auto {
            auto_btn.primary()
        } else {
            auto_btn.outline()
        };
        provider_row = provider_row.child(auto_btn);

        for prov in self
            .config
            .providers
            .llm
            .iter()
            .filter(|p| p.enabled && p.protocol != LlmProtocol::Anthropic)
        {
            let pid = prov.id.clone();
            let selected = self.config.embeddings.provider_id == pid;
            let mut btn = Button::new(SharedString::from(format!("semantic-prov-{}", prov.id)))
                .small()
                .label(prov.name.clone())
                .tooltip(format!(
                    "Use {} ({}) for Semantic Search",
                    prov.name,
                    prov.protocol.label()
                ))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_embeddings_provider(pid.clone(), window, cx);
                }));
            btn = if selected { btn.primary() } else { btn.outline() };
            provider_row = provider_row.child(btn);
        }

        let mut preset_row = div().flex().flex_wrap().items_center().gap_1();
        for preset in embedding_presets_for_protocol(active_proto) {
            let p_str = (*preset).to_string();
            let active = active_model_label.eq_ignore_ascii_case(preset);
            let mut btn = Button::new(SharedString::from(format!("semantic-preset-{preset}")))
                .small()
                .label(*preset)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_embeddings_model(p_str.clone(), Some(window), cx);
                }));
            btn = if active { btn.primary() } else { btn.outline() };
            preset_row = preset_row.child(btn);
        }

        div()
            .id("jinrai-semantic-settings-card")
            .test_support()
            .w_full()
            .p_3()
            .rounded_md()
            .bg(theme.secondary.opacity(0.65))
            .border_1()
            .border_color(if enabled {
                theme.primary.opacity(0.55)
            } else {
                theme.border
            })
            .flex()
            .flex_col()
            .gap_2()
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
                            .child(Icon::new(IconName::Search).small().text_color(theme.primary))
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child("Semantic Search (Opt-In)"),
                            ),
                    )
                    .child(
                        Switch::new("semantic-enable-switch")
                            .checked(enabled)
                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                this.set_embeddings_enabled(*checked, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .text_base()
                    .text_color(theme.muted_foreground)
                    .child(
                        "Search your Workspace by concept (Ctrl+Shift+F) and find tip-of-the-tongue words by meaning in Lexicon (Alt+L). Works locally via Ollama or with OpenAI/Gemini when Global Online is ON.",
                    ),
            )
            .when(enabled, |card| {
                card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_base()
                                .font_medium()
                                .text_color(theme.muted_foreground)
                                .child("Embedding Provider"),
                        )
                        .child(provider_row),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(100.))
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child("Model"),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.semantic.model_input)
                                            .id("semantic-model-input")
                                            .aria_label("Embedding model override")
                                            .text_base(),
                                    ),
                                )
                                .child(
                                    Button::new("semantic-model-apply-btn")
                                        .outline()
                                        .small()
                                        .label("Apply")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let val = this
                                                .semantic
                                                .model_input
                                                .read(cx)
                                                .value()
                                                .to_string();
                                            this.set_embeddings_model(val, None, cx);
                                        })),
                                )
                                .when(show_ollama_pull, |row| {
                                    row.child(
                                        Button::new("semantic-ollama-pull-btn")
                                            .primary()
                                            .small()
                                            .disabled(self.semantic.pull_busy)
                                            .label(if self.semantic.pull_busy {
                                                "Pulling…".to_string()
                                            } else {
                                                format!("Pull {active_model_label}")
                                            })
                                            .tooltip(format!(
                                                "Download `{active_model_label}` into local Ollama now (no terminal needed)"
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.pull_selected_ollama_embedding_model(cx);
                                            })),
                                    )
                                }),
                        )
                        .child(preset_row)
                        .when(!self.semantic.pull_status.is_empty(), |col| {
                            col.child(
                                div()
                                    .text_base()
                                    .text_color(theme.primary)
                                    .child(self.semantic.pull_status.clone()),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .pt_1()
                        .border_t_1()
                        .border_color(theme.border.opacity(0.6))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    Switch::new("semantic-ws-switch")
                                        .checked(self.config.embeddings.workspace_search_enabled)
                                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                            this.config.embeddings.workspace_search_enabled =
                                                *checked;
                                            this.persist_config();
                                            if !*checked {
                                                this.results.global_search_ws_semantic_hits.clear();
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .text_color(theme.foreground)
                                        .child(format!("Workspace ({ws_emb} / {ws_tot} chunks)")),
                                )
                                .child(
                                    div()
                                        .id("semantic-ws-status-badge")
                                        .test_support()
                                        .px_1p5()
                                        .py(px(1.))
                                        .rounded_sm()
                                        .bg(ws_badge_bg)
                                        .text_base()
                                        .font_semibold()
                                        .text_color(ws_badge_fg)
                                        .child(ws_badge_txt),
                                ),
                        )
                        .child(if self.semantic.ws_busy {
                            Button::new("semantic-ws-stop-btn")
                                .danger()
                                .small()
                                .label("Stop")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.stop_workspace_semantic_indexing(cx);
                                }))
                        } else {
                            let ws_done = self.workspace.dir.is_some()
                                && ws_tot > 0
                                && ws_pending == 0;
                            let ws_lbl = if ws_done {
                                "Indexed".to_string()
                            } else if ws_emb > 0 && ws_pending > 0 {
                                format!("Update Index (+{ws_pending})")
                            } else {
                                "Index Workspace".to_string()
                            };
                            let mut btn = Button::new("semantic-ws-index-btn")
                                .small()
                                .label(ws_lbl)
                                .disabled(self.workspace.dir.is_none() || ws_tot == 0 || ws_done)
                                .tooltip(if ws_done {
                                    "All workspace files are indexed and up to date"
                                } else {
                                    "Manually index new or edited chunks in the active Workspace"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_workspace_semantic_indexing(cx);
                                }));
                            btn = if !ws_done && self.workspace.dir.is_some() && ws_tot > 0 {
                                btn.primary()
                            } else {
                                btn.outline()
                            };
                            btn
                        }),
                )
                .when(!self.semantic.ws_status.is_empty(), |c| {
                    c.child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(self.semantic.ws_status.clone()),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .pt_1()
                        .border_t_1()
                        .border_color(theme.border.opacity(0.6))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    Switch::new("semantic-lex-switch")
                                        .checked(self.config.embeddings.lexicon_semantic_enabled)
                                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                            this.config.embeddings.lexicon_semantic_enabled =
                                                *checked;
                                            this.persist_config();
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    div()
                                        .text_base()
                                        .text_color(theme.foreground)
                                        .child(format!("Lexicon ({lex_emb} / {lex_tot} words)")),
                                )
                                .child(
                                    div()
                                        .id("semantic-lex-status-badge")
                                        .test_support()
                                        .px_1p5()
                                        .py(px(1.))
                                        .rounded_sm()
                                        .bg(lex_badge_bg)
                                        .text_base()
                                        .font_semibold()
                                        .text_color(lex_badge_fg)
                                        .child(lex_badge_txt),
                                ),
                        )
                        .child(if self.semantic.lex_busy {
                            Button::new("semantic-lex-stop-btn")
                                .danger()
                                .small()
                                .label("Stop")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.stop_lexicon_semantic_indexing(cx);
                                }))
                        } else {
                            let lex_done = lex_tot > 0 && lex_pending == 0;
                            let lex_lbl = if lex_done {
                                "Indexed"
                            } else if lex_emb > 0 {
                                "Resume Index"
                            } else {
                                "Build Lexicon Index"
                            };
                            let mut btn = Button::new("semantic-lex-index-btn")
                                .small()
                                .label(lex_lbl)
                                .disabled(lex_tot == 0 || lex_done)
                                .tooltip(if lex_done {
                                    "Lexicon meaning index is complete and saved permanently on disk"
                                } else {
                                    "Build or resume Tier 3 meaning index for Reverse Lookup"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_lexicon_semantic_indexing(cx);
                                }));
                            btn = if !lex_done && lex_tot > 0 {
                                btn.primary()
                            } else {
                                btn.outline()
                            };
                            btn
                        }),
                )
                .when(!self.semantic.lex_status.is_empty(), |c| {
                    c.child(
                        div()
                            .text_base()
                            .text_color(theme.muted_foreground)
                            .child(self.semantic.lex_status.clone()),
                    )
                })
                .child(
                    div()
                        .pt_1()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child("Each provider/model caches its own index permanently on disk (switching providers never erases earlier indexes, and changing your Chat provider never invalidates your local index)."),
                )
            })
            .into_any_element()
    }
}
