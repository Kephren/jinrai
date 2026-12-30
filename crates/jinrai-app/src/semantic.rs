//! Offline-First, Zero-VRAM Local Semantic Embeddings orchestration for:
//! - Lexicon Reverse Dictionary Tier 3 (`headword_embeddings` in `lexicon.db`)
//! - Opt-In Workspace Concept Search (`workspace_chunk_embeddings` in `jinrai.db`)
//! - Dedicated **Semantic Search** tab inside the Providers modal (`Alt+A` → Semantic Search)
//!   offering Fast (`Model2Vec`), Hybrid Cascade (`Fast + Precision`), and Precision (`Candle CPU`).
//!
//! Strictly 0 MB VRAM, 100% pure Rust (`Model2Vec` + `Candle` CPU), and zero reliance on Ollama
//! or any external LLM/cloud API.

use crate::*;

/// Default cap for curated Lexicon Tier 3 headwords (high-value WordNet/Wiktionary vocabulary).
pub(crate) const LEXICON_SEMANTIC_HEADWORD_CAP: usize = 12_000;

impl JinraiApp {
    /// Refreshes cached `(embedded, total)` counters for BOTH local CPU models (`Fast` Model2Vec
    /// and `Precision` Candle CPU) without touching SQLite inside `render()`.
    /// Lazily loads `lexicon.db` if installed on disk so Lexicon stats are always accurate even
    /// before the user opens `Alt+L`.
    pub(crate) fn refresh_semantic_index_stats(&mut self, cx: &mut Context<Self>) {
        if let Some(root) = self.workspace.dir.as_deref() {
            // Never contend on a SQLite write lock with active background workspace indexing
            if !self.semantic.ws_busy {
                let _ = self.store.sync_workspace_index(root);
            }
            self.semantic.last_ws_fast_stats = self
                .store
                .workspace_embedding_stats(root, LOCAL_MODEL_KEY_FAST)
                .unwrap_or((0, 0));
            self.semantic.last_ws_prec_stats = self
                .store
                .workspace_embedding_stats(root, LOCAL_MODEL_KEY_PRECISION)
                .unwrap_or((0, 0));
        } else {
            self.semantic.last_ws_fast_stats = (0, 0);
            self.semantic.last_ws_prec_stats = (0, 0);
        }

        let _ = self.ensure_lexicon_loaded();
        if let Some(st) = self.lexicon.store.as_ref() {
            self.semantic.last_lex_fast_stats =
                st.semantic_index_stats(LOCAL_MODEL_KEY_FAST, LEXICON_SEMANTIC_HEADWORD_CAP);
            self.semantic.last_lex_prec_stats =
                st.semantic_index_stats(LOCAL_MODEL_KEY_PRECISION, LEXICON_SEMANTIC_HEADWORD_CAP);
        } else {
            self.semantic.last_lex_fast_stats = (0, 0);
            self.semantic.last_lex_prec_stats = (0, 0);
        }

        match self.config.embeddings.mode {
            SemanticEngineMode::Fast => {
                self.semantic.last_ws_stats = self.semantic.last_ws_fast_stats;
                self.semantic.last_lex_stats = self.semantic.last_lex_fast_stats;
            }
            SemanticEngineMode::Precision => {
                self.semantic.last_ws_stats = self.semantic.last_ws_prec_stats;
                self.semantic.last_lex_stats = self.semantic.last_lex_prec_stats;
            }
            SemanticEngineMode::Hybrid => {
                // In Hybrid mode, surface the lower of the two installed engines so the top-level
                // summary never claims 100% until BOTH Fast and Precision are indexed.
                let prec_installed = is_local_model_installed(
                    &self.semantic.models_dir,
                    LocalModelKind::PrecisionCandleBge,
                );
                if prec_installed {
                    self.semantic.last_ws_stats = (
                        self.semantic
                            .last_ws_fast_stats
                            .0
                            .min(self.semantic.last_ws_prec_stats.0),
                        self.semantic
                            .last_ws_fast_stats
                            .1
                            .max(self.semantic.last_ws_prec_stats.1),
                    );
                    self.semantic.last_lex_stats = (
                        self.semantic
                            .last_lex_fast_stats
                            .0
                            .min(self.semantic.last_lex_prec_stats.0),
                        self.semantic
                            .last_lex_fast_stats
                            .1
                            .max(self.semantic.last_lex_prec_stats.1),
                    );
                } else {
                    self.semantic.last_ws_stats = self.semantic.last_ws_fast_stats;
                    self.semantic.last_lex_stats = self.semantic.last_lex_fast_stats;
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn set_embeddings_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.embeddings.enabled = enabled;
        self.persist_config();
        self.refresh_semantic_index_stats(cx);
        if enabled {
            self.status_text = SharedString::from(
                "Offline Semantic Search enabled (CPU-only, 0 MB VRAM) — download a local pack & build index when ready",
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

    pub(crate) fn set_semantic_engine_mode(
        &mut self,
        mode: SemanticEngineMode,
        cx: &mut Context<Self>,
    ) {
        if self.config.embeddings.mode == mode {
            return;
        }
        self.config.embeddings.mode = mode;
        self.persist_config();
        self.refresh_semantic_index_stats(cx);
        self.status_text = SharedString::from(format!(
            "Semantic Search engine switched to {} (0 MB VRAM · cached indexes preserved)",
            mode.label()
        ));
        cx.notify();
    }

    pub(crate) fn stop_workspace_semantic_indexing(&mut self, cx: &mut Context<Self>) {
        self.semantic.ws_cancel.store(true, Ordering::SeqCst);
        self.semantic.ws_busy = false;
        self.semantic.ws_status = SharedString::from("Workspace semantic indexing stopped");
        self.refresh_semantic_index_stats(cx);
    }

    pub(crate) fn stop_lexicon_semantic_indexing(&mut self, cx: &mut Context<Self>) {
        self.semantic.lex_cancel.store(true, Ordering::SeqCst);
        self.semantic.lex_busy = false;
        self.semantic.lex_status = SharedString::from("Lexicon meaning indexing stopped");
        self.refresh_semantic_index_stats(cx);
    }

    /// Returns the ordered list of installed local CPU models that should be indexed for the
    /// active `SemanticEngineMode`:
    /// - `Fast` → `[FastModel2Vec]`
    /// - `Precision` → `[PrecisionCandleBge]`
    /// - `Hybrid` → `[FastModel2Vec, PrecisionCandleBge]` (Fast first in `< 0.5 s`, then Precision!)
    fn target_index_kinds_for_active_mode(&self) -> Vec<LocalModelKind> {
        let fast_ready =
            is_local_model_installed(&self.semantic.models_dir, LocalModelKind::FastModel2Vec);
        let prec_ready = is_local_model_installed(
            &self.semantic.models_dir,
            LocalModelKind::PrecisionCandleBge,
        );
        let mut out = Vec::new();
        match self.config.embeddings.mode {
            SemanticEngineMode::Fast => {
                if fast_ready {
                    out.push(LocalModelKind::FastModel2Vec);
                }
            }
            SemanticEngineMode::Precision => {
                if prec_ready {
                    out.push(LocalModelKind::PrecisionCandleBge);
                }
            }
            SemanticEngineMode::Hybrid => {
                if fast_ready {
                    out.push(LocalModelKind::FastModel2Vec);
                }
                if prec_ready {
                    out.push(LocalModelKind::PrecisionCandleBge);
                }
            }
        }
        out
    }

    /// Downloads one of the offline CPU model packs (`potion-retrieval-32M` or `bge-small-en-v1.5`)
    /// into `self.semantic.models_dir` with live progress streaming and optional TLS cert fallback.
    pub(crate) fn start_local_model_download(
        &mut self,
        kind: LocalModelKind,
        insecure_tls: bool,
        cx: &mut Context<Self>,
    ) {
        let already_busy = match kind {
            LocalModelKind::FastModel2Vec => self.semantic.dl_fast_busy,
            LocalModelKind::PrecisionCandleBge => self.semantic.dl_prec_busy,
        };
        if already_busy {
            return;
        }
        match kind {
            LocalModelKind::FastModel2Vec => {
                self.semantic.dl_fast_busy = true;
                self.semantic.dl_fast_error = None;
                self.semantic.dl_fast_status = SharedString::from(format!(
                    "Downloading {} ({})…",
                    kind.short_name(),
                    kind.approx_size_label()
                ));
            }
            LocalModelKind::PrecisionCandleBge => {
                self.semantic.dl_prec_busy = true;
                self.semantic.dl_prec_error = None;
                self.semantic.dl_prec_status = SharedString::from(format!(
                    "Downloading {} ({})…",
                    kind.short_name(),
                    kind.approx_size_label()
                ));
            }
        }
        cx.notify();

        let models_dir = self.semantic.models_dir.clone();
        let cache = self.semantic.cache.clone();
        let rt = self.rt.clone();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();

        let dl_handle = rt.spawn(async move {
            download_local_model(&models_dir, kind, insecure_tls, |prog| {
                let msg = if let Some(tot) = prog.bytes_total
                    && tot > 0
                {
                    let pct = ((prog.bytes_done as f64 / tot as f64) * 100.0)
                        .round()
                        .clamp(0.0, 100.0) as u32;
                    let mb_done = prog.bytes_done as f64 / (1024.0 * 1024.0);
                    let mb_tot = tot as f64 / (1024.0 * 1024.0);
                    format!(
                        "Downloading {} ({}/{}) · {pct}% ({mb_done:.1}/{mb_tot:.1} MB)…",
                        prog.file_name, prog.file_idx, prog.file_count
                    )
                } else {
                    let mb_done = prog.bytes_done as f64 / (1024.0 * 1024.0);
                    format!(
                        "Downloading {} ({}/{}) · {mb_done:.1} MB…",
                        prog.file_name, prog.file_idx, prog.file_count
                    )
                };
                let _ = tx.send(msg);
            })
            .await
        });

        cx.spawn(async move |this, cx| {
            while let Some(status_line) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    match kind {
                        LocalModelKind::FastModel2Vec => {
                            app.semantic.dl_fast_status = SharedString::from(status_line);
                        }
                        LocalModelKind::PrecisionCandleBge => {
                            app.semantic.dl_prec_status = SharedString::from(status_line);
                        }
                    }
                    cx.notify();
                });
            }
            let res = dl_handle
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!("model download join error: {e}")));
            let _ = this.update(cx, |app, cx| {
                cache.unload_model(kind);
                match (kind, res) {
                    (LocalModelKind::FastModel2Vec, Ok(_)) => {
                        app.semantic.dl_fast_busy = false;
                        app.semantic.dl_fast_error = None;
                        app.semantic.dl_fast_status =
                            SharedString::from("Ready offline (0 MB VRAM)");
                    }
                    (LocalModelKind::FastModel2Vec, Err(err)) => {
                        app.semantic.dl_fast_busy = false;
                        app.semantic.dl_fast_error = Some(err.to_string());
                        app.semantic.dl_fast_status = SharedString::from(err.to_string());
                    }
                    (LocalModelKind::PrecisionCandleBge, Ok(_)) => {
                        app.semantic.dl_prec_busy = false;
                        app.semantic.dl_prec_error = None;
                        app.semantic.dl_prec_status =
                            SharedString::from("Ready offline (0 MB VRAM)");
                    }
                    (LocalModelKind::PrecisionCandleBge, Err(err)) => {
                        app.semantic.dl_prec_busy = false;
                        app.semantic.dl_prec_error = Some(err.to_string());
                        app.semantic.dl_prec_status = SharedString::from(err.to_string());
                    }
                }
                app.refresh_semantic_index_stats(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Clears cached Workspace & Lexicon vectors for a single local CPU engine (without touching
    /// the other local model's cache or deleting model weights).
    pub(crate) fn clear_semantic_cache_for_kind(
        &mut self,
        kind: LocalModelKind,
        cx: &mut Context<Self>,
    ) {
        let mk = kind.model_key();
        let mut removed_ws = 0usize;
        if let Some(root) = self.workspace.dir.as_deref() {
            removed_ws = self
                .store
                .clear_workspace_embeddings_for_model(root, mk)
                .unwrap_or(0);
        }
        let mut removed_lex = 0usize;
        if let Ok(rw) = LexiconStore::open_readwrite(&self.lexicon.db_path) {
            removed_lex = rw.clear_semantic_index_for_model(mk).unwrap_or(0);
        }
        self.semantic.cache.invalidate_workspace();
        self.semantic.cache.invalidate_lexicon();
        self.results.global_search_ws_semantic_hits.clear();
        self.semantic.ws_status = SharedString::default();
        self.semantic.lex_status = SharedString::default();
        self.refresh_semantic_index_stats(cx);
        self.status_text = SharedString::from(format!(
            "Cleared {} cache ({removed_ws} workspace chunks, {removed_lex} lexicon words)",
            kind.short_name()
        ));
        cx.notify();
    }

    /// Incrementally embeds unembedded workspace chunks strictly on local CPU (0 MB VRAM).
    /// In `Hybrid` mode, indexes **both** `Fast` (`potion-retrieval-32M`, `< 0.5 s`) and
    /// `Precision` (`bge-small-en-v1.5`) seamlessly in sequence so both caches reach 100%!
    pub(crate) fn start_workspace_semantic_indexing(&mut self, cx: &mut Context<Self>) {
        if self.semantic.ws_busy {
            return;
        }
        let Some(ws_root) = self.workspace.dir.clone() else {
            self.semantic.ws_status = SharedString::from("Attach a Workspace folder first");
            cx.notify();
            return;
        };
        let kinds = self.target_index_kinds_for_active_mode();
        if kinds.is_empty() {
            let need = self.config.embeddings.mode.primary_model_kind();
            self.semantic.ws_status = SharedString::from(format!(
                "Download {} above first (one-time offline pack, 0 MB VRAM)",
                need.short_name()
            ));
            cx.notify();
            return;
        }

        let _ = self.store.sync_workspace_index(&ws_root);
        let db_path = self.store.db_path().to_path_buf();
        let models_dir = self.semantic.models_dir.clone();
        let cache = self.semantic.cache.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.semantic.ws_cancel = cancel.clone();
        self.semantic.ws_busy = true;
        self.semantic.ws_status = SharedString::from(if kinds.len() > 1 {
            "Indexing workspace on CPU (Fast + Precision, 0 MB VRAM)…".to_string()
        } else {
            format!(
                "Indexing workspace on CPU via {} (0 MB VRAM)…",
                kinds[0].short_name()
            )
        });
        cx.notify();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(LocalModelKind, usize, usize)>();
        let rt = self.rt.clone();
        let cancel_bg = cancel.clone();
        let cache_bg = cache.clone();
        let kinds_bg = kinds.clone();

        let job = rt.spawn_blocking(move || -> anyhow::Result<Vec<(LocalModelKind, usize, usize)>> {
            let store = JinraiStore::open(&db_path)?;
            let mut summary = Vec::new();
            for kind in kinds_bg {
                if cancel_bg.load(Ordering::SeqCst) {
                    break;
                }
                let batch_size: usize = match kind {
                    LocalModelKind::FastModel2Vec => 512,
                    LocalModelKind::PrecisionCandleBge => 8,
                };
                let mk = kind.model_key();
                let (mut emb, tot) = store.workspace_embedding_stats(&ws_root, mk)?;
                // Pre-fetch all pending chunks ONCE instead of repeating LEFT JOIN every batch
                let pending = store.list_unembedded_workspace_chunks(&ws_root, mk, 200_000)?;
                let mut last_emit = std::time::Instant::now()
                    .checked_sub(Duration::from_secs(1))
                    .unwrap_or_else(std::time::Instant::now);
                for chunk in pending.chunks(batch_size) {
                    if cancel_bg.load(Ordering::SeqCst) {
                        break;
                    }
                    let texts: Vec<String> = chunk.iter().map(|p| p.3.clone()).collect();
                    let vecs = cache_bg.embed_texts_local(&models_dir, kind, &texts)?;
                    let mut dim = 0usize;
                    let mut encoded: Vec<(i64, Vec<u8>)> = Vec::with_capacity(vecs.len());
                    for ((chunk_id, _, _, _), v) in chunk.iter().zip(vecs.into_iter()) {
                        if let Some(q8) = quantize_l2_normalized(&v) {
                            dim = q8.len();
                            encoded.push((*chunk_id, q8));
                        }
                    }
                    let written =
                        store.upsert_workspace_chunk_embeddings(&ws_root, mk, dim, &encoded)?;
                    emb = (emb + written).min(tot);
                    if last_emit.elapsed() >= Duration::from_millis(150) || emb >= tot {
                        last_emit = std::time::Instant::now();
                        let _ = tx.send((kind, emb, tot));
                    }
                    // Polite breather between CPU transformer batches so UI & desktop stay 60fps
                    if kind == LocalModelKind::PrecisionCandleBge && !cfg!(test) {
                        std::thread::sleep(Duration::from_millis(12));
                    }
                }
                cache_bg.invalidate_workspace();
                let (final_emb, final_tot) = store.workspace_embedding_stats(&ws_root, mk)?;
                let _ = tx.send((kind, final_emb, final_tot));
                summary.push((kind, final_emb, final_tot));
            }
            Ok(summary)
        });

        cx.spawn(async move |this, cx| {
            while let Some((kind, emb, tot)) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    match kind {
                        LocalModelKind::FastModel2Vec => app.semantic.last_ws_fast_stats = (emb, tot),
                        LocalModelKind::PrecisionCandleBge => {
                            app.semantic.last_ws_prec_stats = (emb, tot)
                        }
                    }
                    app.semantic.ws_status = SharedString::from(format!(
                        "Indexing workspace ({}): {emb} / {tot} chunks…",
                        kind.short_name()
                    ));
                    cx.notify();
                });
            }
            let res = job
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!("workspace embedding task error: {e}")));
            let _ = this.update(cx, |app, cx| {
                let was_cancelled = cancel.load(Ordering::SeqCst);
                app.semantic.ws_busy = false;
                app.semantic.cache.invalidate_workspace();
                match res {
                    Ok(summary) if !was_cancelled => {
                        let parts: Vec<String> = summary
                            .iter()
                            .map(|(k, e, t)| format!("{}: {e}/{t}", k.short_name()))
                            .collect();
                        app.semantic.ws_status = SharedString::from(format!(
                            "Workspace indexed ({})",
                            parts.join(" · ")
                        ));
                    }
                    Ok(_) => {
                        app.semantic.ws_status =
                            SharedString::from("Workspace indexing paused (progress saved)");
                    }
                    Err(err) => {
                        app.semantic.ws_status = SharedString::from(err.to_string());
                    }
                }
                app.refresh_semantic_index_stats(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Incrementally builds Tier 3 meaning embeddings in `lexicon.db` strictly on local CPU
    /// (0 MB VRAM). In `Hybrid` mode, indexes **both** `Fast` (`12,000` words in `< 0.5 s`) and
    /// `Precision` (`bge-small-en-v1.5`, resumable anytime via Stop) in sequence!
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
        let kinds = self.target_index_kinds_for_active_mode();
        if kinds.is_empty() {
            let need = self.config.embeddings.mode.primary_model_kind();
            self.semantic.lex_status = SharedString::from(format!(
                "Download {} above first (one-time offline pack, 0 MB VRAM)",
                need.short_name()
            ));
            cx.notify();
            return;
        }

        let lex_db_path = self.lexicon.db_path.clone();
        let models_dir = self.semantic.models_dir.clone();
        let cache = self.semantic.cache.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.semantic.lex_cancel = cancel.clone();
        self.semantic.lex_busy = true;
        self.semantic.lex_status = SharedString::from(if kinds.len() > 1 {
            "Building Lexicon index on CPU (Fast + Precision, 0 MB VRAM)…".to_string()
        } else {
            format!(
                "Building Lexicon index on CPU via {} (0 MB VRAM)…",
                kinds[0].short_name()
            )
        });
        cx.notify();

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(LocalModelKind, usize, usize)>();
        let rt = self.rt.clone();
        let cancel_bg = cancel.clone();
        let cache_bg = cache.clone();
        let kinds_bg = kinds.clone();

        let job = rt.spawn_blocking(move || -> anyhow::Result<Vec<(LocalModelKind, usize, usize)>> {
            let store = LexiconStore::open_readwrite(&lex_db_path)?;
            let mut summary = Vec::new();
            for kind in kinds_bg {
                if cancel_bg.load(Ordering::SeqCst) {
                    break;
                }
                let batch_size: usize = match kind {
                    LocalModelKind::FastModel2Vec => 2048,
                    LocalModelKind::PrecisionCandleBge => 16,
                };
                let mk = kind.model_key();
                let (mut emb, tot) = store.semantic_index_stats(mk, LEXICON_SEMANTIC_HEADWORD_CAP);
                // Fetch ALL remaining headwords ONCE instead of 375x 180k-row LEFT JOIN scans!
                let pending = store.list_unembedded_headwords(
                    mk,
                    LEXICON_SEMANTIC_HEADWORD_CAP,
                    LEXICON_SEMANTIC_HEADWORD_CAP,
                )?;
                let mut last_emit = std::time::Instant::now()
                    .checked_sub(Duration::from_secs(1))
                    .unwrap_or_else(std::time::Instant::now);
                for chunk in pending.chunks(batch_size) {
                    if cancel_bg.load(Ordering::SeqCst) {
                        break;
                    }
                    let texts: Vec<String> = chunk.iter().map(|c| c.embed_text()).collect();
                    let vecs = cache_bg.embed_texts_local(&models_dir, kind, &texts)?;
                    let mut dim = 0usize;
                    let mut encoded: Vec<(LexiconEmbedCandidate, Vec<u8>)> =
                        Vec::with_capacity(vecs.len());
                    for (cand, v) in chunk.iter().zip(vecs.into_iter()) {
                        if let Some(q8) = quantize_l2_normalized(&v) {
                            dim = q8.len();
                            encoded.push((cand.clone(), q8));
                        }
                    }
                    let written = store.upsert_headword_embeddings(mk, dim, &encoded)?;
                    emb = (emb + written).min(tot);
                    if last_emit.elapsed() >= Duration::from_millis(150) || emb >= tot {
                        last_emit = std::time::Instant::now();
                        let _ = tx.send((kind, emb, tot));
                    }
                    // Polite breather between CPU transformer batches so UI & desktop stay 60fps
                    if kind == LocalModelKind::PrecisionCandleBge && !cfg!(test) {
                        std::thread::sleep(Duration::from_millis(12));
                    }
                }
                cache_bg.invalidate_lexicon();
                let (final_emb, final_tot) =
                    store.semantic_index_stats(mk, LEXICON_SEMANTIC_HEADWORD_CAP);
                let _ = tx.send((kind, final_emb, final_tot));
                summary.push((kind, final_emb, final_tot));
            }
            Ok(summary)
        });

        cx.spawn(async move |this, cx| {
            while let Some((kind, emb, tot)) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    match kind {
                        LocalModelKind::FastModel2Vec => {
                            app.semantic.last_lex_fast_stats = (emb, tot)
                        }
                        LocalModelKind::PrecisionCandleBge => {
                            app.semantic.last_lex_prec_stats = (emb, tot)
                        }
                    }
                    app.semantic.lex_status = SharedString::from(format!(
                        "Building Lexicon ({}): {emb} / {tot} words…",
                        kind.short_name()
                    ));
                    cx.notify();
                });
            }
            let res = job
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!("lexicon embedding task error: {e}")));
            let _ = this.update(cx, |app, cx| {
                let was_cancelled = cancel.load(Ordering::SeqCst);
                app.semantic.lex_busy = false;
                app.semantic.cache.invalidate_lexicon();
                match res {
                    Ok(summary) if !was_cancelled => {
                        let parts: Vec<String> = summary
                            .iter()
                            .map(|(k, e, t)| format!("{}: {e}/{t}", k.short_name()))
                            .collect();
                        app.semantic.lex_status = SharedString::from(format!(
                            "Lexicon indexed ({})",
                            parts.join(" · ")
                        ));
                    }
                    Ok(_) => {
                        app.semantic.lex_status =
                            SharedString::from("Lexicon indexing paused (progress saved)");
                    }
                    Err(err) => {
                        app.semantic.lex_status = SharedString::from(err.to_string());
                    }
                }
                app.refresh_semantic_index_stats(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Triggers async Tier 3 Offline Local CPU Semantic Reverse Lookup in `Alt+L` Lexicon
    /// (`Fast`, `Hybrid Cascade`, or `Precision` — 0 MB VRAM) and blends hits with instant Tier 1
    /// FTS5 results via Reciprocal Rank Fusion.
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
        let mode = self.config.embeddings.mode;
        let models_dir = self.semantic.models_dir.clone();
        let has_fast = is_local_model_installed(&models_dir, LocalModelKind::FastModel2Vec);
        let has_prec = is_local_model_installed(&models_dir, LocalModelKind::PrecisionCandleBge);
        // While heavy background indexing is running, serve instant Stage 1 (Fast) matches in
        // Hybrid mode instead of piling another Candle CPU batch onto the background worker.
        let effective_mode = if (self.semantic.lex_busy || self.semantic.ws_busy)
            && mode == SemanticEngineMode::Hybrid
            && has_fast
        {
            SemanticEngineMode::Fast
        } else {
            mode
        };
        let can_run = match effective_mode {
            SemanticEngineMode::Fast => has_fast,
            SemanticEngineMode::Precision => has_prec,
            SemanticEngineMode::Hybrid => has_fast || has_prec,
        };
        if !can_run {
            self.semantic.lex_query_busy = false;
            return;
        }

        let lex_db_path = self.lexicon.db_path.clone();
        let register = self.lexicon.register;
        let cache = self.semantic.cache.clone();
        let rt = self.rt.clone();
        let q_for_embed = clean_desc.clone();
        self.semantic.lex_query_busy = true;

        cx.spawn(async move |this, cx| {
            let res: anyhow::Result<Vec<ReverseLookupHit>> = rt
                .spawn_blocking(move || {
                    cache.lexicon_semantic_search(
                        &models_dir,
                        &lex_db_path,
                        effective_mode,
                        &q_for_embed,
                        register,
                        0.25,
                        16,
                    )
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
                        "Reverse Lookup: {total} match{} (FTS + {} · 0 VRAM) for “{clean_desc}”",
                        if total == 1 { "" } else { "es" },
                        mode.label()
                    ));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Triggers debounced opt-in Offline Local CPU Workspace Concept Search (`Ctrl+Shift+F`) over
    /// hot RAM + SQLite `workspace_chunk_embeddings`, deduplicating against exact FTS5 matches.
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
        let mode = self.config.embeddings.mode;
        let models_dir = self.semantic.models_dir.clone();
        let has_fast = is_local_model_installed(&models_dir, LocalModelKind::FastModel2Vec);
        let has_prec = is_local_model_installed(&models_dir, LocalModelKind::PrecisionCandleBge);
        let effective_mode = if (self.semantic.lex_busy || self.semantic.ws_busy)
            && mode == SemanticEngineMode::Hybrid
            && has_fast
        {
            SemanticEngineMode::Fast
        } else {
            mode
        };
        let can_run = match effective_mode {
            SemanticEngineMode::Fast => has_fast,
            SemanticEngineMode::Precision => has_prec,
            SemanticEngineMode::Hybrid => has_fast || has_prec,
        };
        if !can_run {
            self.semantic.ws_query_busy = false;
            self.results.global_search_ws_semantic_hits.clear();
            return;
        }

        let db_path = self.store.db_path().to_path_buf();
        let cache = self.semantic.cache.clone();
        let rt = self.rt.clone();
        let q_trimmed = query.trim().to_string();
        self.semantic.ws_query_busy = true;

        cx.spawn(async move |this, cx| {
            if !cfg!(test) {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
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
                .spawn_blocking(move || {
                    cache.workspace_semantic_search(
                        &models_dir,
                        &db_path,
                        &ws_root,
                        effective_mode,
                        &q_trimmed,
                        0.25,
                        10,
                    )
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

    /// Computes exact mode-aware `(badge_text, badge_bg, badge_fg, button_label, button_disabled, tooltip)`
    /// for Workspace or Lexicon indexing so the UI NEVER contradicts the pack cache counts!
    #[allow(clippy::too_many_arguments)]
    fn compute_index_row_ui(
        &self,
        theme: &Theme,
        mode: SemanticEngineMode,
        noun: &'static str,
        build_verb: &'static str,
        has_source: bool,
        busy: bool,
        fast_ready: bool,
        prec_ready: bool,
        fast_stats: (usize, usize),
        prec_stats: (usize, usize),
    ) -> (String, Hsla, Hsla, String, bool, String) {
        let tot = fast_stats.1.max(prec_stats.1);
        let fast_emb = fast_stats.0;
        let prec_emb = prec_stats.0;
        let fast_pending = tot.saturating_sub(fast_emb);
        let prec_pending = tot.saturating_sub(prec_emb);

        if !has_source {
            return (
                format!("No {noun}"),
                theme.muted,
                theme.muted_foreground,
                build_verb.to_string(),
                true,
                format!("Attach or install {noun} first"),
            );
        }
        if busy {
            return (
                "Indexing…".to_string(),
                theme.primary.opacity(0.18),
                theme.primary,
                "Stop".to_string(),
                false,
                "Stop active CPU indexing (completed batches stay cached)".to_string(),
            );
        }
        if tot == 0 {
            return (
                "Empty".to_string(),
                theme.muted,
                theme.muted_foreground,
                build_verb.to_string(),
                true,
                format!("No {noun} items available to index"),
            );
        }

        match mode {
            SemanticEngineMode::Fast => {
                if !fast_ready {
                    return (
                        "Download Fast pack".to_string(),
                        theme.warning.opacity(0.20),
                        theme.warning,
                        build_verb.to_string(),
                        true,
                        "Download potion-retrieval-32M above first".to_string(),
                    );
                }
                if fast_pending == 0 {
                    (
                        format!("✓ Indexed ({fast_emb}/{tot})"),
                        theme.success.opacity(0.18),
                        theme.success,
                        "Indexed".to_string(),
                        true,
                        "Fast Model2Vec cache is 100% up to date".to_string(),
                    )
                } else if fast_emb > 0 {
                    (
                        format!("{fast_emb}/{tot} · +{fast_pending} left"),
                        theme.warning.opacity(0.20),
                        theme.warning,
                        format!("Update (+{fast_pending})"),
                        false,
                        "Index remaining items with Fast Model2Vec on CPU".to_string(),
                    )
                } else {
                    (
                        format!("0/{tot} · Not indexed"),
                        theme.muted,
                        theme.muted_foreground,
                        build_verb.to_string(),
                        false,
                        "Build Fast Model2Vec index on CPU (< 1 s)".to_string(),
                    )
                }
            }
            SemanticEngineMode::Precision => {
                if !prec_ready {
                    return (
                        "Download Precision pack".to_string(),
                        theme.warning.opacity(0.20),
                        theme.warning,
                        build_verb.to_string(),
                        true,
                        "Download bge-small-en-v1.5 above first".to_string(),
                    );
                }
                if prec_pending == 0 {
                    (
                        format!("✓ Indexed ({prec_emb}/{tot})"),
                        theme.success.opacity(0.18),
                        theme.success,
                        "Indexed".to_string(),
                        true,
                        "Precision Candle CPU cache is 100% up to date".to_string(),
                    )
                } else if prec_emb > 0 {
                    (
                        format!("{prec_emb}/{tot} · {prec_pending} left"),
                        theme.warning.opacity(0.20),
                        theme.warning,
                        "Resume Precision".to_string(),
                        false,
                        "Resume Precision Candle CPU indexing from saved progress".to_string(),
                    )
                } else {
                    (
                        format!("0/{tot} · Not indexed"),
                        theme.muted,
                        theme.muted_foreground,
                        "Index Precision".to_string(),
                        false,
                        "Build Precision Candle CPU index (0 MB VRAM)".to_string(),
                    )
                }
            }
            SemanticEngineMode::Hybrid => {
                if !fast_ready && !prec_ready {
                    return (
                        "Download both packs".to_string(),
                        theme.warning.opacity(0.20),
                        theme.warning,
                        "Index Both".to_string(),
                        true,
                        "Download Fast and Precision packs above first".to_string(),
                    );
                }
                if !fast_ready {
                    return (
                        "Download Fast pack".to_string(),
                        theme.warning.opacity(0.20),
                        theme.warning,
                        "Index Precision".to_string(),
                        prec_pending == 0,
                        "Download Fast (potion-retrieval-32M) above for Stage 1 recall".to_string(),
                    );
                }
                if !prec_ready {
                    if fast_pending == 0 {
                        return (
                            format!("Fast ✓ · Download Precision"),
                            theme.warning.opacity(0.20),
                            theme.warning,
                            "Download Precision".to_string(),
                            true,
                            "Fast Stage 1 is indexed — download bge-small-en-v1.5 above for Stage 2 reranking"
                                .to_string(),
                        );
                    }
                    return (
                        format!("Fast {fast_emb}/{tot} · Precision missing"),
                        theme.warning.opacity(0.20),
                        theme.warning,
                        "Index Fast".to_string(),
                        false,
                        "Index Fast Stage 1 now; download Precision above for full Hybrid"
                            .to_string(),
                    );
                }

                // Both packs are installed! Only show green when BOTH Fast AND Precision are 100%!
                if fast_pending == 0 && prec_pending == 0 {
                    (
                        format!("✓ Both Indexed ({tot}/{tot})"),
                        theme.success.opacity(0.18),
                        theme.success,
                        "Indexed".to_string(),
                        true,
                        "Both Fast (Stage 1) and Precision (Stage 2) caches are 100% up to date"
                            .to_string(),
                    )
                } else if fast_pending == 0 && prec_pending > 0 {
                    let lbl = if prec_emb > 0 {
                        "Resume Precision".to_string()
                    } else {
                        format!("Index Precision (+{prec_pending})")
                    };
                    (
                        format!("Fast ✓ · Precision {prec_emb}/{tot}"),
                        theme.warning.opacity(0.20),
                        theme.warning,
                        lbl,
                        false,
                        "Fast recall works now; click to finish caching Precision vectors on CPU (resumable anytime)"
                            .to_string(),
                    )
                } else {
                    (
                        format!("Fast {fast_emb}/{tot} · Precision {prec_emb}/{tot}"),
                        theme.muted,
                        theme.muted_foreground,
                        "Index Both".to_string(),
                        false,
                        "Indexes Fast (< 1 s) followed by Precision on CPU (0 MB VRAM)"
                            .to_string(),
                    )
                }
            }
        }
    }

    /// Dedicated Offline-First, 0-VRAM **Semantic Search** tab content inside the Providers modal
    /// (`Alt+A` → Semantic Search). Zero scroll needed, zero word-wrap clutter, 100% honest counts.
    #[inline(never)]
    pub(crate) fn render_semantic_settings_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let enabled = self.config.embeddings.enabled;
        let mode = self.config.embeddings.mode;
        let fast_ready =
            is_local_model_installed(&self.semantic.models_dir, LocalModelKind::FastModel2Vec);
        let prec_ready = is_local_model_installed(
            &self.semantic.models_dir,
            LocalModelKind::PrecisionCandleBge,
        );

        let (ws_badge_txt, ws_badge_bg, ws_badge_fg, ws_btn_lbl, ws_btn_disabled, ws_btn_tip) =
            self.compute_index_row_ui(
                theme,
                mode,
                "workspace",
                "Index Workspace",
                self.workspace.dir.is_some(),
                self.semantic.ws_busy,
                fast_ready,
                prec_ready,
                self.semantic.last_ws_fast_stats,
                self.semantic.last_ws_prec_stats,
            );

        let (lex_badge_txt, lex_badge_bg, lex_badge_fg, lex_btn_lbl, lex_btn_disabled, lex_btn_tip) =
            self.compute_index_row_ui(
                theme,
                mode,
                "lexicon",
                "Build Lexicon Index",
                self.lexicon.store.is_some()
                    || self.semantic.last_lex_fast_stats.1 > 0
                    || self.semantic.last_lex_prec_stats.1 > 0,
                self.semantic.lex_busy,
                fast_ready,
                prec_ready,
                self.semantic.last_lex_fast_stats,
                self.semantic.last_lex_prec_stats,
            );

        // Engine mode toggle row: Fast (Model2Vec) | Hybrid Cascade | Precision (Candle CPU)
        let mut mode_row = div().flex().flex_wrap().items_center().gap_1p5();
        for (id_suffix, m) in [
            ("fast", SemanticEngineMode::Fast),
            ("hybrid", SemanticEngineMode::Hybrid),
            ("precision", SemanticEngineMode::Precision),
        ] {
            let active = mode == m;
            let mut btn = Button::new(SharedString::from(format!("semantic-mode-{id_suffix}")))
                .large()
                .h(px(28.))
                .px_3()
                .label(m.label())
                .tooltip(compact_tooltip(m.summary()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_semantic_engine_mode(m, cx);
                }));
            btn = if active { btn.primary() } else { btn.outline() };
            mode_row = mode_row.child(btn);
        }

        // Compact non-wrapping 2-column pack row (role + cache left, Download/Clear pinned right)
        let render_pack_row = |kind: LocalModelKind,
                               id_key: &'static str,
                               short_title: &'static str,
                               role_label: &'static str,
                               is_active_role: bool,
                               installed: bool,
                               busy: bool,
                               status: &SharedString,
                               err_opt: &Option<String>,
                               ws_stats: (usize, usize),
                               lex_stats: (usize, usize)| {
            let disk_mb = if installed {
                let b = local_model_disk_bytes(&self.semantic.models_dir, kind);
                format!("{:.0} MB", b as f64 / (1024.0 * 1024.0))
            } else {
                kind.approx_size_label().to_string()
            };
            let (badge_txt, badge_bg, badge_fg) = if busy {
                (
                    "Downloading…".to_string(),
                    theme.primary.opacity(0.18),
                    theme.primary,
                )
            } else if installed {
                (
                    format!("✓ Ready · {disk_mb}"),
                    theme.success.opacity(0.18),
                    theme.success,
                )
            } else {
                (disk_mb, theme.muted, theme.muted_foreground)
            };
            let has_cached = ws_stats.0 > 0 || lex_stats.0 > 0;
            let cache_note = format!(
                "Cached · Workspace {}/{} · Lexicon {}/{}",
                ws_stats.0, ws_stats.1, lex_stats.0, lex_stats.1
            );
            let show_tls_retry = err_opt.as_deref().is_some_and(is_tls_cert_error);

            div()
                .id(SharedString::from(format!("semantic-pack-row-{id_key}")))
                .test_support()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(theme.background.opacity(0.72))
                .border_1()
                .border_color(if is_active_role {
                    theme.primary.opacity(0.55)
                } else {
                    theme.border.opacity(0.7)
                })
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .whitespace_nowrap()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(theme.foreground)
                                                .child(short_title),
                                        )
                                        .child(
                                            div()
                                                .px_1p5()
                                                .py(px(1.))
                                                .rounded_sm()
                                                .bg(if is_active_role {
                                                    theme.primary.opacity(0.16)
                                                } else {
                                                    theme.muted
                                                })
                                                .whitespace_nowrap()
                                                .text_base()
                                                .font_medium()
                                                .text_color(if is_active_role {
                                                    theme.primary
                                                } else {
                                                    theme.muted_foreground
                                                })
                                                .child(role_label),
                                        )
                                        .child(
                                            div()
                                                .px_1p5()
                                                .py(px(1.))
                                                .rounded_sm()
                                                .bg(badge_bg)
                                                .whitespace_nowrap()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(badge_fg)
                                                .child(badge_txt),
                                        ),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_base()
                                        .text_color(theme.muted_foreground)
                                        .child(cache_note),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .when(!installed, |row| {
                                    row.child(
                                        Button::new(SharedString::from(format!(
                                            "semantic-dl-{id_key}-btn"
                                        )))
                                        .primary()
                                        .large()
                                        .h(px(28.))
                                        .px_2p5()
                                        .disabled(busy)
                                        .label(if busy { "Downloading…" } else { "Download" })
                                        .tooltip(compact_tooltip(format!(
                                            "One-time offline download of {} ({})\nCPU-only, 0 MB VRAM",
                                            kind.short_name(),
                                            kind.approx_size_label()
                                        )))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.start_local_model_download(kind, false, cx);
                                        })),
                                    )
                                    .when(show_tls_retry, |row| {
                                        row.child(
                                            Button::new(SharedString::from(format!(
                                                "semantic-dl-{id_key}-insecure-btn"
                                            )))
                                            .danger()
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .disabled(busy)
                                            .label("Retry (Ignore TLS)")
                                            .tooltip("Retry download ignoring TLS errors\nFor corporate proxy / custom CA")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.start_local_model_download(kind, true, cx);
                                            })),
                                        )
                                    })
                                })
                                .when(installed && has_cached, |row| {
                                    row.child(
                                        Button::new(SharedString::from(format!(
                                            "semantic-clear-cache-{id_key}-btn"
                                        )))
                                        .outline()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .label("Clear Cache")
                                        .tooltip(format!(
                                            "Clear cached {} vectors\nKeeps the other engine's cache intact",
                                            kind.short_name()
                                        ))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.clear_semantic_cache_for_kind(kind, cx);
                                        })),
                                    )
                                }),
                        ),
                )
                .when(!status.is_empty(), |col| {
                    col.child(
                        div()
                            .text_base()
                            .text_color(if err_opt.is_some() {
                                theme.danger
                            } else {
                                theme.primary
                            })
                            .child(status.clone()),
                    )
                })
        };

        let (fast_role, fast_active, prec_role, prec_active) = match mode {
            SemanticEngineMode::Fast => ("Active", true, "Standby", false),
            SemanticEngineMode::Hybrid => ("Stage 1 · Recall", true, "Stage 2 · Rerank", true),
            SemanticEngineMode::Precision => ("Standby", false, "Active", true),
        };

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
            .gap_2p5()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1p5()
                            .child(Icon::new(IconName::Search).small().text_color(theme.primary))
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child("Offline Semantic Search"),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py(px(1.))
                                    .rounded_sm()
                                    .bg(theme.background)
                                    .border_1()
                                    .border_color(theme.border)
                                    .whitespace_nowrap()
                                    .text_base()
                                    .text_color(theme.muted_foreground)
                                    .child("Pure-Rust CPU · 0 MB VRAM"),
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
                        "100% offline local CPU search for Workspace concepts (Ctrl+Shift+F) and Lexicon meaning lookup (Alt+L).",
                    ),
            )
            .when(enabled, |card| {
                card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(mode_row)
                        .child(
                            div()
                                .text_base()
                                .text_color(theme.muted_foreground)
                                .child(mode.summary()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(render_pack_row(
                            LocalModelKind::FastModel2Vec,
                            "fast",
                            "potion-retrieval-32M",
                            fast_role,
                            fast_active,
                            fast_ready,
                            self.semantic.dl_fast_busy,
                            &self.semantic.dl_fast_status,
                            &self.semantic.dl_fast_error,
                            self.semantic.last_ws_fast_stats,
                            self.semantic.last_lex_fast_stats,
                        ))
                        .child(render_pack_row(
                            LocalModelKind::PrecisionCandleBge,
                            "precision",
                            "bge-small-en-v1.5",
                            prec_role,
                            prec_active,
                            prec_ready,
                            self.semantic.dl_prec_busy,
                            &self.semantic.dl_prec_status,
                            &self.semantic.dl_prec_error,
                            self.semantic.last_ws_prec_stats,
                            self.semantic.last_lex_prec_stats,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .pt_2()
                        .border_t_1()
                        .border_color(theme.border.opacity(0.6))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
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
                                        .whitespace_nowrap()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .child("Workspace"),
                                )
                                .child(
                                    div()
                                        .id("semantic-ws-status-badge")
                                        .test_support()
                                        .px_1p5()
                                        .py(px(1.))
                                        .rounded_sm()
                                        .bg(ws_badge_bg)
                                        .whitespace_nowrap()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(ws_badge_fg)
                                        .child(ws_badge_txt),
                                ),
                        )
                        .child(
                            div().flex_shrink_0().child(if self.semantic.ws_busy {
                                Button::new("semantic-ws-stop-btn")
                                    .danger()
                                    .large()
                                    .h(px(28.))
                                    .px_3()
                                    .label("Stop")
                                    .tooltip(compact_tooltip(&ws_btn_tip))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.stop_workspace_semantic_indexing(cx);
                                    }))
                            } else {
                                let mut btn = Button::new("semantic-ws-index-btn")
                                    .large()
                                    .h(px(28.))
                                    .px_3()
                                    .label(ws_btn_lbl)
                                    .disabled(ws_btn_disabled)
                                    .tooltip(compact_tooltip(&ws_btn_tip))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_workspace_semantic_indexing(cx);
                                    }));
                                btn = if !ws_btn_disabled {
                                    btn.primary()
                                } else {
                                    btn.outline()
                                };
                                btn
                            }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .pt_2()
                        .border_t_1()
                        .border_color(theme.border.opacity(0.6))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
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
                                        .whitespace_nowrap()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .child("Lexicon"),
                                )
                                .child(
                                    div()
                                        .id("semantic-lex-status-badge")
                                        .test_support()
                                        .px_1p5()
                                        .py(px(1.))
                                        .rounded_sm()
                                        .bg(lex_badge_bg)
                                        .whitespace_nowrap()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(lex_badge_fg)
                                        .child(lex_badge_txt),
                                ),
                        )
                        .child(
                            div().flex_shrink_0().child(if self.semantic.lex_busy {
                                Button::new("semantic-lex-stop-btn")
                                    .danger()
                                    .large()
                                    .h(px(28.))
                                    .px_3()
                                    .label("Stop")
                                    .tooltip(compact_tooltip(&lex_btn_tip))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.stop_lexicon_semantic_indexing(cx);
                                    }))
                            } else {
                                let mut btn = Button::new("semantic-lex-index-btn")
                                    .large()
                                    .h(px(28.))
                                    .px_3()
                                    .label(lex_btn_lbl)
                                    .disabled(lex_btn_disabled)
                                    .tooltip(compact_tooltip(&lex_btn_tip))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_lexicon_semantic_indexing(cx);
                                    }));
                                btn = if !lex_btn_disabled {
                                    btn.primary()
                                } else {
                                    btn.outline()
                                };
                                btn
                            }),
                        ),
                )
                .child({
                    let status_line = if !self.semantic.ws_status.is_empty()
                        && !self.semantic.lex_status.is_empty()
                    {
                        format!(
                            "{}  ·  {}",
                            self.semantic.ws_status, self.semantic.lex_status
                        )
                    } else if !self.semantic.ws_status.is_empty() {
                        self.semantic.ws_status.to_string()
                    } else if !self.semantic.lex_status.is_empty() {
                        self.semantic.lex_status.to_string()
                    } else {
                        "Idle · Both model caches persist independently on disk (switching modes never rebuilds)."
                            .to_string()
                    };
                    div()
                        .pt_1()
                        .min_h(px(22.))
                        .truncate()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child(status_line)
                })
            })
            .into_any_element()
    }
}
