# Changelog

All notable user-facing changes, new features, workflow improvements, and bug fixes for **Jinr.ai** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Pre-1.0 versions follow `0.<phase>.<build>` where `<phase>` tracks the current roadmap milestone and `<build>` increases monotonically across every release.

## [Unreleased]

## [0.29.250] — 2026-12-25

### Highlights
- **Holistic Shortcuts, Commands & Help Ergonomics Audit (Phase 29):** Trimmed the `/` command popup from 46 → 34 categorized commands (keeping all 12 retired commands working as silent aliases), standardized every macOS `Alt` shortcut onto `⌘⌥` with platform-native Help badges, added missing ComfyUI Bar & Negative Prompt shortcuts, and refreshed iconography across the entire app.

### Added
- **ComfyUI Bar Swap (`Alt+X` / `⌘⌥X`):** Instantly flip the top configuration bar between LLM Model controls and ComfyUI Render controls from anywhere.
- **Negative Prompt Shortcut (`Alt+Shift+N` / `⌘⌥⇧N`):** Toggle the Negative Prompt popover directly (opening in `Workflow` scope when the ComfyUI bar is active, or `Session` scope otherwise).
- **Help Tab Switching (`Tab` / `Shift+Tab`):** Cycle forward and backward across all 5 Help tabs (`Shortcuts`, `Vim`, `Lexicon`, `Guides`, `What's New`) with `Tab` / `Shift+Tab` while keeping immediate `Esc` dismissal.
- **Categorized `/` Command Menu & Expanded Subcommands:** Added category badges (`Comfy`, `Web`, `Workspace`, `Dataspace`, `Tables`, `Creative`, `Writing`, `App`) to the `/` command popup and folded `/pin clear|off`, `/history undo`, and `/format check` directly into their parent commands.

### Changed
- **Standardized macOS Keybindings & Platform-Native Help Badges:** Moved all remaining macOS `Alt+*` shortcuts to `⌘⌥*` to prevent Option dead-key conflicts, and rendered clean `⌘` / `⌥` / `⌃` badges on macOS vs. `Ctrl` / `Alt` on Linux and Windows (removing inline `(macOS: ...)` clutter).
- **Updated `/guide` & Help Knowledge Registry:** Registered LLM/Comfy Bar Swap, Active Image Prompt, Negative Prompt, Expand Pane (`Alt+F`), Timeline & Queue Strip (`Ctrl+Shift+B`), and What's New in the FTS5 App Knowledge Index and fixed drifted shortcut descriptions (`Alt+A`, `Ctrl+Shift+W`, `Ctrl+Shift+F`, `F1`).
- **Whole-App Iconography Audit & Refresh:** Replaced overloaded and ambiguous symbols across the entire UI—**Providers** (`PlugZap`), **Skills** (`Puzzle`), **Yank** (`HandGrab`) vs. **Edit Full File/Table** (`FilePen`), **Zen Mode** (`Leaf`), **Document Panel** (`PanelRight` completing the `PanelLeft` / `PanelBottom` / `PanelRight` / `Grid2x2` spatial family), **Rich** (`Eye`), **Brief** (`FoldVertical`), **Web Search** (`Compass`), **Timeline Queue controls** (`Play` / `Pause` / `SkipForward` / `LocateFixed` / `ArrowUpToLine`), **Structured Format** (`Code`), **AI Companion/Drawer** (`MessageSquareText`), and **What's New** (`Newspaper`)—reserving `Sparkles` exclusively for Creative Sparks.

## [0.28.249] — 2026-12-25

### Highlights
- **In-App "What's New" & Automated Release Notes:** Browse searchable release history directly inside Jinr.ai (`F1` → **What's New**, or **About → What's New**) and read clean per-version notes automatically published on every GitHub Release.

### Added
- **Full `CHANGELOG.md` Backfill (`0.1.0` → `0.28.249`):** Documented every major milestone, feature addition, behavior change, and bug fix from initial foundation through Phase 28B in Keep-a-Changelog format.
- **Searchable In-App "What's New" Tab:** Added a 5th `F1` Help tab and an **About → What's New** shortcut backed by a pure-Rust changelog parser with live multi-token filtering across versions, dates, and features.
- **Automated GitHub Release Notes & Bundled Changelog:** Wired `.github/workflows/release.yml` to extract the matching version's changelog section onto each GitHub Release, added `.github/release.yml` bot-commit filtering, and bundled `CHANGELOG.md` inside portable Linux, macOS, and Windows release archives.

## [0.28.248] — 2026-12-25

### Highlights
- **Foldable Horizontal Timeline & Queue Strip (`Ctrl+Shift+B` / `⌘⇧B`):** Scrub left-to-right across session milestones (prompts, prompt cards, rendered images, and Workspace `.jinrai-backups/` snapshots), watch the live **NOW** playhead, and manage upcoming ComfyUI renders without losing your place.
- **Granular Per-Item ComfyUI Queue Control:** Pause or resume the queue, move any waiting render up next (`↑`), yank its prompt back into the editor, drop individual waiting jobs (`×`), or skip only the currently running render.

### Added
- **Foldable Bottom Timeline Strip:** Opens cleanly above the status bar with a drag-resizable top edge, expandable full-area toggle (`Alt+F`), always-visible horizontal scrollbar, mouse-wheel horizontal scrubbing, `◄` / `NOW` / `►` steppers, keyboard navigation (`←`/`→`, `h`/`l`, `Home`/`End`), and filter pills (`All | Renders | Prompts | Files | Queue`).
- **Click-to-Jump Navigation:** Clicking a Timeline card scrolls **Results** straight to the matching turn and opens **Deck Inspect** (for renders) or **Document Backup History** (for file snapshots) automatically—without overwriting your in-progress Prompt draft.
- **Non-Destructive Timeline Context Menu:** Right-click any Timeline milestone to **Restore Prompt & Settings**, **Re-render (Keep Original)**, **Fork Session from Here**, **Open Popover**, or **Inspect Backup Diff**.
- **Folded-State Discoverability:** Added a `PanelBottom` Timeline toggle in the top header beside Sessions, a clickable `+N queued` status-bar pill, and a live **Up Next** queue bar inside Results with per-item `[↑]` / `[×]` and `[Timeline]` controls.

### Fixed
- **Timeline Horizontal Overflow & Vertical Card Clipping:** Resolved content width measurement and card height flexing so long timelines scroll cleanly edge-to-edge without cutting off render thumbnails or labels.

## [0.28.247] — 2026-12-25

### Highlights
- **Full-Area Panel Resizing & Expand/Contract (`Alt+F` / `⌘⌥F`):** Drag any pane divider across the entire window (with a `72px` opposite-pane safety floor) or click the top-corner Expand/Contract button on Results, Deck, Document, Prompt, Zen Companion, or Zen Reference.
- **Independent ComfyUI Render Queue:** Submit new renders from the Prompt (`Alt+Enter`), image context menus, Deck (`r`), or Matrix while another image is already generating—jobs run sequentially in FIFO order without blocking your workflow.

### Added
- **Unified Right-Click Context Menus Across Deck & Creative Views:** Streamlined Deck Inspect's `⋯` menu onto the shared image context menu, added **Swap Compare A ↔ B**, **Clear Compare**, and **Open Moodboard** quick actions, and added cursor-anchored right-click menus to **Word-Web** nodes and **Spark** cards.
- **Deck & Lightbox Keyboard Shortcuts:** Added single-key navigation and actions when Deck or the image Lightbox is focused (`←`/`→`/`h`/`l`/`j`/`k`, `Enter`/`Space`, `i` inspect, `f`/`s` favorite, `y` yank, `p` set active prompt, `c` copy image, `r` re-render, `a`/`b` compare slots, `x` swap, `Del` trash, `+`/`-`/`0` zoom/fit, `Esc` return to Prompt).
- **Responsive Deck Gallery & Matrix Recent Strip:** Gallery columns now scale dynamically (`2..=6` columns) as you resize the Deck pane, and Deck Matrix shows a live Recent Renders strip with double-click Lightbox and right-click menus.

### Changed
- **Cleaner Deck Inspect Header:** Trimmed redundant top-bar buttons in Inspect down to `← Gallery`, filename, Favorite, Yank, and the unified `⋯` menu.

## [0.27.245] — 2026-12-25

### Added
- **Starter Workspace Creation:** Added a 1-click button on empty sessions to create a starter workspace (`Documents/jinrai/<session>`) pre-seeded with `example.md` explaining core shortcuts across Linux, macOS, and Windows.
- **Copy Image Context Action:** Added **Copy Image** to right-click image context menus across Results, Deck, and the Lightbox so rendered PNGs can be pasted directly into other apps.
- **Quick Document & Deck Cycling Shortcuts:** Bound `Alt+[` / `Alt+]` to cycle Workspace documents and `Alt+Shift+[` / `Alt+Shift+]` to cycle Deck views.

### Fixed
- **Zero-Shift Grammar Hover Popover:** Converted the inline grammar diagnostic tooltip into a floating overlay so hovering over a grammar underline no longer shifts surrounding editor text.

## [0.27.243] — 2026-12-25

### Added
- **Bundled Prompting & Writing Skills:** Packaged `moss`, `qwen-image`, and `clean-markdown` skills directly inside Jinr.ai installers and added automatic discovery for bundled optional skills in the Skills modal (`Alt+K`).

## [0.27.241] — 2026-12-25

### Added
- **Responsive Wrapping Header Bars:** Updated top toolbars and panel headers to wrap cleanly on narrower displays instead of clipping or overflowing controls.
- **Online-Only Model Indicators:** Cloud-only models are now clearly marked with an online icon and muted styling while **Global Online** is OFF.

### Fixed
- **macOS Document Handling & Shortcuts:** Fixed `.xlsx` workbook rendering, Dataspace header breadcrumbs, `Edit`/`Yank` actions, and macOS modifier keybindings (`⌘`/`⌥`).

## [0.27.239] — 2026-12-23

### Changed
- **Zen Editor Prompt Stability Parity:** Ported all prompt editing stability improvements (caret stability, Vim mode switches, ghost predictions, and diagnostic underlines) into the Zen Mode writing editor.
- **Faster Cross-Platform Releases:** Enabled native Linux-hosted Windows `.msi`/`.zip` cross-compilation (`cargo-xwin` + `wixl`) alongside self-hosted Linux and Apple Silicon macOS release builders.

## [0.27.237] — 2026-12-23

### Highlights
- **Living Active Image Prompt & Automatic 3-Back Context Folding:** Keep iterating on an image prompt manually without the LLM undoing your edits or flooding context with repeated prompt drafts.
- **Dual-Layer Negative Prompts:** Set workflow baseline negatives in `config.toml` and session-specific negative overrides via a dedicated popover (`Workflow Baseline` / `Session Override`).
- **Large Zoomable Image Lightbox:** Double-click any rendered image in Results, Deck Gallery, Inspect, or Compare to inspect it in a large centered Lightbox with zoom, pan, fit-to-frame, fullscreen, and `Esc` dismiss.

### Added
- **Active Prompt Bar & Context Folding:** Added a fixed-height Active Image Prompt strip above the Prompt box (Yank, Pin/Sync without rendering, Negative Prompt, Clear), `● Active` badges and `[● Set Active]` rewind links in Results, and automatic folding of prompt cards older than 3 turns back into 1-line stubs in LLM context (leaving Results & SQLite untouched).
- **Unified Image Interactions:** Double-click opens the zoomable Lightbox, single left-click stays conflict-free, right-click opens a cursor-anchored context menu (`Inspect`, `Yank`, `Set as Active Prompt`, `Open Externally`, `Compare A/B`, `Favorite`, `Trash`), and Deck Inspect shares the same zoom/pan/fit footer controls.
- **Editable Matrix Prompt & Yank:** Matrix now lets you edit your prompt directly and includes a **Yank** button (`ArrowLeftFromLine`) pulling from Active Prompt, Prompt, or the latest prompt card.
- **Live `Alt`-Held Comfy Preview:** Holding `Alt` while Diffusion is enabled previews the direct-to-ComfyUI action live on the Send button and Intent Pill with zero layout shift.

### Fixed
- **Prompt Flicker & History Bleed:** Fixed font shifting/flickering during Vim Normal/Insert transitions with ghost predictions and grammar underlines, and prevented arrow keys in Vim Normal mode from scrolling prompt history unless the prompt is blank.

## [0.26.234] — 2026-12-23

### Added
- **Single-Bar LLM ↔ ComfyUI Configuration Swap:** Swap the main configuration bar between LLM settings and live ComfyUI controls (Server, Workflow, Resolution/AR, Steps, CFG, Sampler, Scheduler, Seed) with per-workflow profiles and click-icon-to-reset-to-default (`✦`), removing the need to dig into the Providers modal for routine render tweaks.

## [0.26.232] — 2026-12-22

### Added
- **Pure-Rust `.docx` & `.odt` Document Support (Phase 26):** Open and search Microsoft Word (`.docx`) and OpenDocument (`.odt`) files directly inside Workspace, Dataspace heading outlines, FTS5 Global Search, Context Pins, and Zen Mode Reference Pane—including Comments, tracked changes, and budgeted LLM context slicing.
- **Pure-Rust `.docx` Export & Editable Copy:** Added `/export docx` (Clean, Business, Manuscript, and Whole-Project presets) and 1-click **"Edit as .md copy"** to spin off an editable Markdown copy without altering original `.docx`/`.odt` files.
- **Empty Document Header Workspace Picker:** Added a right-justified folder button on the empty `"No document open"` header to attach a Workspace directly.

## [0.25.229] — 2026-12-22

### Highlights
- **Zen Mode Refinement (Phase 25):** Distraction-free centered writing column (`zero CLS`) with a docked right-side AI Companion + Creative (`Web` / `Spark`) pane, reference document support, and a keyboard-first Writing Ladder.

### Added
- **Keyboard Writing Ladder:** Upgraded `Ctrl+Space` with recent-typo auto-targeting on the current line (`Learn word` / `Mute grammar rule`), added unified spelling+grammar stepping (`F8` / `Shift+F8`) and Vim `]s` / `[s` / `z=` / `zg`.
- **Docked Zen AI Companion & Reference Pane:** Docked the multi-turn AI Companion cleanly beside your manuscript (selection-aware rewording, Insert / Replace Selection / Copy, Proofread/Tighten/Radar/Continue, plus `Web` and `Spark` tabs) and added a calm Zen Reference document pane (`Alt+I`, theme toggle, still on-demand Preview `Alt+D`).
- **Editorial Redline `/proofread` Review:** Added in-place editorial redline approval for `/proofread` edits.

### Fixed
- **Cross-Platform Spellcheck Fallback:** Embedded a built-in English dictionary fallback when system Hunspell files are absent on macOS and Windows.
- **TLS & Lexicon Downloads:** Trusted OS native root CAs and added a TLS override option for offline lexicon pack installation.
- **Async Brief Rendering & Theme Consistency:** Always repaint after async `>4KB` Markdown parses, collapse live inline `<think>` blocks cleanly, and routed all buttons, menus, and diagnostic popovers through canonical `ThemeConfig` tokens.
- **Sentence-Start Spell Ranking:** Merged lowercase Hunspell + Harper frequency ranking so capitalized sentence-start typos suggest the right word first.

## [0.24.210] — 2026-12-20

### Added
- **Quiet Local Grammar & Proofreading Engine (Phase 24):** Pure-Rust offline grammar checker (`harper-core`) with `Light` / `Standard` / `Strict` modes, configurable English dialects, persistent rule muting, native inline amber/cyan diagnostic underlines, right-click quick fixes, instant 0-token `/grammar` reports, and voice-preserving `/proofread`.

## [0.23.206] — 2026-12-20

### Added
- **Live App Introspection & `/guide` (Phase 23):** Built a compile-time capability & playbook registry synced into SQLite FTS5 (`app_guide_fts`) powering hybrid `/guide <question>` answers with clickable yank/open deep links, a **Guides** tab in `F1` Help, and an **App Guide** section in `Ctrl+Shift+F` Global Search.

## [0.22.202] — 2026-12-20

### Added
- **Inline Mermaid & Declarative Charts (Phase 22):** Pure-Rust SVG rendering for Mermaid (`flowchart`, `sequenceDiagram`, `stateDiagram-v2`, `pie`, `mindmap`) and ```` ```chart ```` blocks inside Rich Results, Document previews, HTML exports, and 2× DPI PDF exports.
- **Interactive Native Table Charts, Filtering & Cross-Sheet Formulas:** Added native GPU `Bar`, `Line`, `Area`, `Pie`, and `Scatter` charts (`/chart`), click-header sorting, `/filter` expressions, and workbook-wide multi-pass Excel formula evaluation (`SUMIF`, `COUNTIF`, `IFERROR`, cross-sheet references).
- **Time-Travel Backup History UI:** Browse provenance-tagged `.jinrai-backups/` snapshots (`/history`, `/undo-edit`), compare inline text or `.xlsx` diffs, and safely restore prior versions.

### Changed
- **Unified Toolbar Separation & `Yank` Terminology:** Separated top-bar view modes (`Zen`, `Document`, `Collage`), Document file tools, and Breadcrumb prompt-transfer actions; standardized all token readouts (`tk` / `tk/s`), `Yank` terminology, and uniform outline symbol buttons.

## [0.21.198] — 2026-12-20

### Added
- **Creative & Ideation Toolkit (Phase 21):** Added 4-lens Divergent Perspective cards (`/diverge`), zero-token offline Creative Spark cards (`/spark`), an interactive 2D **Associative Word-Web** (`w` in Lexicon) with sensory texture lenses, 3-frame visual storyboards (`/mood`), and a living Workspace `moodboard.md` (`/board`).

## [0.20.195] — 2026-12-20

### Added
- **Collage Layout & Render Deck (Phase 20):** Added the 2×2 **Collage** layout (`Alt+Shift+D` / `/collage`) pairing Prompt + Document on the bottom with Results + **Deck** on top.
- **Deck Views (`Gallery`, `Inspect`, `Compare`, `Matrix`) & Recoverable Trash:** Fast PNG ComfyUI metadata inspection, Favorites, side-by-side A/B Compare with metadata diffing, 1-axis seed/workflow/aspect-ratio Matrix sweeps (`/deck matrix`), and recoverable `.trash/` restore.

## [0.19.193] — 2026-12-19

### Added
- **Unified Workspace + Sessions FTS5 Search (`Ctrl+Shift+F`, Phase 19):** Instant grouped search across Workspace documents, chat history, and metadata (`ws:`, `chat:`, `meta:`) with canonical `file::node` jump targets.
- **Multi-File Context Pin Tray & Smart Disk File Watcher:** Pin multiple files or slices above the Prompt with live token counts (`/pin`, `/unpin`), and automatically reload externally updated view-only files (with a safe conflict banner when actively editing).

## [0.18.192] — 2026-12-19

### Added
- **Per-Model Sampling Profiles, `StreamGuard` & Turn Branching (Phase 18):** Remembers `(Ctx, Temp, Rep)` per `(provider, model)` with family hints, guards against runaway repetition loops or 16k thinking spirals with 1-click recovery, and adds `[⑂ Fork]` branching on any assistant turn.

## [0.17.191] — 2026-12-19

### Changed
- **Modular App Architecture (Phase 17):** Refactored `jinrai-app` into 24 domain modules and 10 cohesive state sub-structs to support rapid feature development and isolated UI testing.

## [0.16.153] — 2026-12-19

### Highlights
- **Global `Online` Toggle & Unified Multi-Provider Support (Phase 16):** Added an app-wide **Global Online** switch (OFF by default—strictly Local/LAN/Tailscale until explicitly unlocked) alongside dedicated protocol adapters for **Ollama**, **OpenAI-Compatible**, **Anthropic**, and **Google Gemini**, plus multi-preset ComfyUI servers with `wss://` TLS WebSocket progress.

### Added
- **Unified Providers Modal (`Alt+A` / `Alt+G`):** Centralized LLM and ComfyUI server configuration with `0600` `secrets.toml` credential storage, loopback OAuth PKCE (OpenRouter & Google Gemini), per-session/per-provider model memory, and automatic per-key model usability probing.
- **Cross-LLM Output Normalization & Friendly Failure Cards:** Normalized Markdown fences/tables across local and cloud LLMs, added 1-shot local syntax auto-repair on structured/table edits, and replaced raw stack errors with zero-context recovery cards (`Retry`, `Retry at 1mp`, `Retry on Local`, `Open Providers`).

### Changed
- Renamed the per-session `Online` toggle to **`Search`** (`Ctrl+Shift+W`) so web/photo search stays independent of the app-wide **Global Online** network lock.

## [0.15.0] — 2026-12-19

### Added
- **Unified Dataspace Grammar & 2D Arrow Navigation (Phase 15):** Introduced canonical `file::path` addressing across all formats, 2D breadth/depth arrow navigation (`Alt+Arrows` / `⌘⌥+Arrows`), `/go`, `/yank`, `/draft`, unified `/export <pdf|html|md>`, a live clickable **Intent Pill** with Question Guard, and a clean 3-region focus/draft-stash FSM.

## [0.14.0] — 2026-12-19

### Added
- **Interactive Prompt Table Editor & Tight Tables (Phase 14):** Edit `.csv`/`.tsv`/`.xlsx` grids directly inside the Prompt (`Alt+E`) with universal delimited paste (Excel TSV, CSV, pipe, semicolon, Markdown), live formulas, multi-step Undo, upgraded `Ctrl+I` Session/Scratchpad Command popup, and tight zero-wrap table rendering in Results and Document previews.

## [0.13.0] — 2026-12-19

### Added
- **Read-Only Slide Decks (`.pptx`, `.odp`, Phase 13):** Pure-Rust slide deck viewer with slide navigation, speaker notes toggle, Dataspace slide breadcrumbs, budgeted LLM critique/summarization, and PDF/HTML handout export.

## [0.12.0] — 2026-12-18

### Added
- **Polished Pure-Rust PDF & Standalone HTML Export (Phase 12):** Export Markdown, tables, structured data, or full projects into print-ready PDFs (`Clean`, `Business Plan` with cover page & TOC, `Manuscript`) and self-contained HTML files in milliseconds.

## [0.11.0] — 2026-12-18

### Added
- **Read-Only PDF & HTML Viewer (Phase 11):** Off-thread PDF text/page extraction (with optional page raster preview) and pure-Rust HTML-to-Markdown rendering with page/section breadcrumbs and keyword-sliced LLM context.

## [0.10.0] — 2026-12-18

### Added
- **Structured Data Formats & Surgical Splicing (Phase 10):** Full read/write support for `.json`, `.yaml`, `.toml`, and `.xml` with line-numbered validation, `<1 ms` Dataspace path indexing, snippet-only LLM splicing, focus-scoped English-first progressive autopredict, and `Alt+Shift+E` snippet yanking across all document formats.

## [0.9.0] — 2026-12-18

### Added
- **High-Performance Table Engine (Phase 9):** Pure-Rust `.csv`, `.tsv`, and `.xlsx`/`.ods` reader/writer with auto-detected delimiters, header controls, off-thread parsing, windowed 200-row GPU grid rendering, column summary stats, 1-click `.xlsx`/`.csv` conversion, and diffable `jinrai-table` LLM edits.

## [0.8.0] — 2026-12-18

### Added
- **Lexicon Workbench, Multi-File Approval Queue & Scaffolds (Phase 8):** Standalone searchable Lexicon popover with misspelling recovery, word-hopping, and local AI nuance notes; multi-file LLM edit Approval Queues (`Alt+Y` / `Alt+Shift+Y` / `Alt+N`); and `/scaffold story|business|novel` project templates.

## [0.7.0] — 2026-12-18

### Added
- **Offline Lexicon, Manuscript Engine & Zen Mode (Phase 7):** Local `<1 ms` English dictionary/thesaurus (`Alt+L` / Vim `K`, WordNet + Moby + optional Wiktionary), long-form Manuscript Engine (`/manuscript init`, `/radar`, `/summarize`, `/continuity`), live Typography modal (`/font`), and distraction-free Focus/Zen Mode (`Ctrl+Shift+Z` / `F11`) with the `Ctrl+I` AI Command Drawer.

## [0.6.0] — 2026-12-18

### Added
- **Theme Polish, Skills Manager & Cross-Platform Packaging (Phase 6):** Live Omarchy `colors.toml` theme sync, font zoom (`Ctrl+=`/`-`/`0`), bundled & user Skills Manager (`Alt+K`), floating Shortcuts (`Ctrl+/`) & Vim (`?`) help modals, and native Linux/macOS/Windows packaging.

## [0.5.0] — 2026-12-17

### Added
- **Private LAN ComfyUI Diffusion & Online Search (Phase 5):** Local ComfyUI workflow inspection/patching, VRAM-friendly sequential batches, prompt-card `Render` pills, `/render` / `/comfy` / `/draw` / `/workflow` commands, plus opt-in SSRF-guarded `/web` search and `/pic` Wikimedia photo lookups.

## [0.4.0] — 2026-12-17

### Added
- **Planning Workspace & Inline Diff Approval (Phase 4):** Path-jailed per-session Workspaces (`Alt+W`), single-pass active-document AI edits with inline unified diffs (`Alt+Y` Approve / `Alt+N` Reject) and rolling `.jinrai-backups/`, and Prompt File-Editor mode (`Alt+Shift+E`).

## [0.3.0] — 2026-12-17

### Added
- **Power-User Prompt Engine (Phase 3):** Reverse history search (`Ctrl+R`), 18+ live `/` slash commands, Fish-style inline ghost completions, cursor-anchored `Ctrl+Space` predictive menu, pure-Rust Hunspell spellchecking with red wavy underlines, and a full modal Vim engine (`Normal`/`Insert`/`Visual`/`:` Ex commands).

## [0.2.0] — 2026-12-17

### Added
- **Rich Transcripts, Search & Context Telemetry (Phase 2):** In-Results Find (`Ctrl+F`), Global FTS5 Search (`Ctrl+Shift+F`), in-place turn editing (`Alt+E`), live Ollama VRAM & context usage meters, collapsible per-turn Thinking blocks, code-block `Copy` pills, and manual/auto context compaction (`/compact`).

## [0.1.0] — 2026-12-17

### Added
- **Core Native Workstation & Foundation (Phases 0–1):** Native Rust + GPUI desktop app with SQLite WAL + FTS5 persistence, streaming Ollama `/api/chat`, multi-axis resizable Sessions / Results / Document / Prompt panes, `config.toml` settings, and Lucide vector iconography.

---

*Browse full binary releases and checksums on [GitHub Releases](https://github.com/Kephren/jinrai/releases).*
