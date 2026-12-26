<p align="center">
  <img src="assets/jinrai-banner.png" alt="Jinr.ai — Thunderclap local AI workstation" width="100%" />
</p>

# Jinrai (`jinr.ai`)

> **迅雷 (*Jinrai*)** — *Thunderclap speed. Local-first, private, and built to fly.*  
> A native GPU-accelerated local-first AI workstation for **Ollama**, **External LLM Providers** *(opt-in via Global Online)*, **Planning Workspaces**, and **Local/LAN/Remote ComfyUI Diffusion**, written in **Rust + GPUI**.

---

## Table of Contents

- [Why Jinrai?](#why-jinrai)
- [Screenshots](#screenshots)
- [How Jinrai Works — Visual Guides & Real-World Workflows](#how-jinrai-works--visual-guides--real-world-workflows)
  - [1. Local-First Privacy Gate & Hybrid Provider Routing](#1-local-first-privacy-gate--hybrid-provider-routing)
  - [2. Safe Document Editing, Cross-LLM Normalization & 1-Shot Validator Repair](#2-safe-document-editing-cross-llm-normalization--1-shot-validator-repair)
  - [3. 2D Multidimensional Dataspace Navigation (`Alt+Arrows`)](#3-2d-multidimensional-dataspace-navigation-altarrows-across-every-format)
  - [4. Image Creation, Prompt Cards & Local/Remote ComfyUI Diffusion](#4-image-creation-prompt-cards--localremote-comfyui-diffusion)
- [Core Capabilities](#core-capabilities)
  - [1. Sessions, Providers, Telemetry & Instant Search](#1-sessions-providers-telemetry--instant-search)
  - [2. Prompt Power-User Engine & Modal Vim](#2-prompt-power-user-engine--modal-vim)
  - [3. Local Planning Workspaces & Document Column](#3-local-planning-workspaces--document-column)
  - [4. Local, LAN & Remote ComfyUI Diffusion](#4-local-lan--remote-comfyui-diffusion)
  - [5. Private Web Search & Extensible Skills](#5-private-web-search--extensible-skills)
  - [6. Native Themes, Typography & Omarchy Sync](#6-native-themes-typography--omarchy-sync)
- [Detailed Usage Examples](#detailed-usage-examples)
  - [Chat, Providers & Prompt Power Tools](#chat-providers--prompt-power-tools)
  - [Planning Workspaces, Unified Dataspace & Multi-Format Editing](#planning-workspaces-unified-dataspace--multi-format-editing)
  - [Image Creation & ComfyUI Diffusion](#image-creation--comfyui-diffusion)
- [Reference](#reference)
  - [Slash Commands](#slash-commands)
  - [Keyboard Shortcuts](#keyboard-shortcuts)
  - [Storage & Configuration](#storage--configuration)
- [Building & Installing](#building--installing)
- [Architecture](#architecture)
- [License](#license)

---

## Why Jinrai?

Jinrai is designed for fast, keyboard-first daily work with local models—zero Electron bloat, instant session switching, sub-millisecond full-text search across every conversation, and seamless integration between local LLMs, Markdown workspaces, and LAN image generation.

- **Native Speed & Zero-Hitch UI:** Built with Rust + GPUI (`gpui-kit`) for smooth 60–120fps rendering, lazy Markdown/Raw/Image view caching, and off-thread PNG thumbnail generation so large sessions never stall the UI.
- **Local-First & Private by Default (Global `Online` Mode):** Everything lives on your machine—SQLite WAL + FTS5 for sessions, human-readable TOML for configuration, a separate `0600` `secrets.toml` for API keys, and plain local files for your workspace documents and rendered PNGs. The top-left **Global `Online`** toggle defaults to **Local Only** (strictly allowing loopback, RFC1918 LAN, `*.local` mDNS, and Tailscale `100.64.0.0/10` / `*.ts.net`, and blocking all external provider hosts until you explicitly confirm the Privacy Warning). Per-session **`Search`** (`Ctrl+Shift+W`) for web/photo lookups stays independently toggleable and SSRF-guarded.
- **Keyboard-Driven Power Editing:** Fish-style inline ghost predictions, cursor-anchored `Ctrl+Space` completions (session vocabulary, workspace files, rendered images, and Hunspell typo suggestions), reverse prompt history (`Ctrl+R`), live `/` slash commands, and a full modal **Vim** engine with line numbers and `:` Ex commands.
- **Planning Workspaces with Safe Inline Diffs:** Attach a local folder per session, preview documents in a dedicated full-height Document Column, edit files directly in the Prompt with live preview, or ask Ollama to propose edits reviewed via Tree-sitter unified diffs (`Alt+Y` approve / `Alt+N` reject) with automatic rolling backups.
- **First-Class LAN ComfyUI Diffusion:** Drop your ComfyUI API-format workflow JSONs into `~/.config/jinrai/comfy-workflows/`, switch workflows per session, craft or render snippets with one keystroke, run sequential VRAM-friendly batches (`×1..×4`), and watch live WebSocket node/step progress directly in the status bar.

---

## Screenshots

### Dogfooding Jinrai — Designing & Rendering Its Own Logo Banner
*Jinrai's Planning Workspace (`design_concept.md`) paired side-by-side with LAN ComfyUI (`moss-quality`) to design and render the project's own README hero banner:*

<p align="center">
  <img src="assets/screenshots/dogfooding-banner.png" alt="Jinrai dogfooding — ComfyUI rendering the Jinr.ai banner alongside design_concept.md" width="100%" />
</p>

### Local-First Privacy Gate & Unified Providers Modal (`Alt+A` / `Alt+G`)
*Top-left Global `Online` switch defaulting to `Local Only` (showing the `Online OFF` lock badge when an external provider is selected), 2-tab `Providers & Credentials` modal (`LLM Providers` | `ComfyUI / Diffusion`), Browser OAuth 2.0 PKCE, and `0600` `secrets.toml` credential isolation:*

<p align="center">
  <img src="assets/screenshots/providers-online.png" alt="Jinrai Unified Providers and Credentials modal with Local-Only privacy gate and Google Gemini preset" width="100%" />
</p>

### Planning Workspaces, Collapsible Thinking, Live Intent Pill & Modal Prompt Vim
*Full-height Document Column (`architecture.md`), partitioned Provider/Model + ComfyUI bar, expandable Thinking traces, live `⌘ /yank` Intent Pill beside Send, and Modal Vim with line numbers and block cursor:*

<p align="center">
  <img src="assets/screenshots/workspace-vim.png" alt="Jinrai Planning Workspace, Rust syntax highlighting, live Intent Pill, and Modal Vim line numbers" width="100%" />
</p>

### High-Performance CSV & Excel Table Engine (`.csv`, `.tsv`, `.xlsx`)
*Tight single-line (`nowrap`) windowed grid preview with clickable `Header`/`Quotes` switches, live Column Summary Bar (`count / sum / avg / min / max`), 1-click `→ .xlsx` export, and compact Results tables with inline `Copy CSV` & `↓ Save .csv` actions:*

<p align="center">
  <img src="assets/screenshots/table-engine.png" alt="Jinrai CSV & Excel Table Engine with delimited controls, live column summary stats, and Copy CSV Results table" width="100%" />
</p>

### Structured Data & Unified `file::path` Dataspace Indexing (`JSON`, `YAML`, `TOML`, `XML`)
*Line-numbered syntax viewer with live `Valid JSON ✓` badge, inline Dataspace Breadcrumb (`pricing_model.json / company (L2)`), `Pluck` (`Alt+Shift+E`) & `Format` toolbar controls, and snippet-only surgical `jinrai-splice` edits addressed via `pricing_model.json::pricing.tiers[1].annual`:*

<p align="center">
  <img src="assets/screenshots/structured-dataspace.png" alt="Jinrai Structured Data viewer with Dataspace Breadcrumb, unified file::path syntax, and surgical jinrai-splice block" width="100%" />
</p>

### Instant Global FTS5 Search Across All Sessions (`Ctrl+Shift+F`)
*Sub-millisecond SQLite FTS5 search with highlighted match snippets across multiple sessions, model badges, and home-row `Ctrl+J` / `Ctrl+K` navigation:*

<p align="center">
  <img src="assets/screenshots/global-search.png" alt="Jinrai Global FTS5 Search across all sessions" width="100%" />
</p>

### Zero-Scroll Keyboard Shortcuts Cheatsheet (`Ctrl+/`)
*Searchable 4-rule keyboard layout with monotonic build version badge, 2D `Alt+Arrows` Dataspace navigation, and Vim cheatsheet toggle:*

<p align="center">
  <img src="assets/screenshots/shortcuts-cheatsheet.png" alt="Jinrai Keyboard Shortcuts cheatsheet modal" width="100%" />
</p>

---

## Core Capabilities

### 1. Sessions, Providers, Telemetry & Instant Search
- **Multi-Session Sidebar (`Ctrl+B`), Full-Area Panel Sizing & Expand/Contract (`Alt+F`):** Sort sessions ascending/descending by **Name** or **Last Accessed**, launch automatically into your most recently accessed session, rename inline (`F2`), duplicate (`Ctrl+Shift+D`), reorder (`Alt+Shift+↑` / `Alt+Shift+↓`), and persist panel widths & visibility independently per session. Every split resizer (Sessions, Document/Deck, Prompt, Timeline, Zen Companion & Reference) scales dynamically up to the full workspace area (down to a `72px` opposite-pane floor), and every primary pane includes a top-corner **Expand/Restore** button (`Alt+F` / `⌘⌥F` on macOS) with zero-drift restore.
- **Foldable Horizontal Timeline & Render Queue Strip (`Ctrl+Shift+B` / `⌘⇧B`):** An NLE-style full-width bottom filmstrip (folded by default for zero layout shift; toggle from the top-bar bottom-panel icon beside Sessions, clicking the `+N queued` status pill, or `Ctrl+Shift+B`). Scrub smoothly with the horizontal scrollbar, mouse wheel, header `◄`/`NOW`/`►` buttons, or `←`/`→`/`Home`/`End` across **Past Milestones** (`All | Renders | Prompts | Files | Queue` — user prompts, LLM prompt cards, render thumbnails, and Workspace `.jinrai-backups/` snapshots) → **NOW Playhead** (live progress + **Skip Current**) → **Up Next Queue**. Clicking any past milestone jumps straight to that turn in Results and automatically opens **Deck → Inspect** (for renders) or **Document History diff** (for file backups) without overwriting your Prompt draft; right-clicking offers non-destructive **Restore Prompt & Settings**, **Re-render (Keep Original)**, and **Fork Session from Here** branching.
- **Top-Left Global `Online` Mode (Inverse of Steam's Offline Mode):** Defaults to **`Local Only`** (allowing loopback, RFC1918 LAN, `*.local`, and Tailscale `100.64.0.0/10` / `*.ts.net` while hard-blocking external LLM & ComfyUI hosts at the HTTP client layer). Clicking it to go **`ONLINE`** displays an explicit Privacy Warning modal before unlocking external providers and turns the top-left badge prominent **amber (`ONLINE`)**; clicking it again locks back to Local-Only immediately. Persists across restarts (`config.toml`).
- **Unified `Providers` Modal (`Alt+A` / `Alt+G`), Browser OAuth PKCE & `0600` Secrets:** Configure multiple **LLM Providers** (**Ollama**, **OpenAI-Compatible** [OpenAI, OpenRouter, Groq, Mistral, DeepSeek, LM Studio, vLLM, llama.cpp], **Anthropic**, and **Google Gemini**) and multiple **ComfyUI Server Presets** (Local, LAN GPU, Tailscale, and Remote HTTPS with optional Bearer / Basic / Custom Header auth + workflow settings) in one 2-tab modal with searchable dropdowns so you can switch servers without losing your local setup. Supports **Sign in with Browser** via localhost loopback OAuth PKCE (`127.0.0.1:<port>/callback`) for **OpenRouter** (zero-config key exchange) and **Google Gemini** (OAuth 2.0 Desktop Client ID + silent refresh tokens), plus 1-click **Get Key** console deep-links for API-key providers. Non-secret provider profiles live in `config.toml`, while API keys, OAuth tokens, and per-server ComfyUI secrets are isolated in a separate `0600` `secrets.toml` (supporting `env:VAR_NAME` indirection and standard env-var fallbacks like `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GEMINI_API_KEY`).
- **Cross-LLM Output Normalization & 1-Shot Validator Repair:** Every finished or stopped assistant turn is normalized before saving to SQLite (preserving code/data block interiors while fixing glued GFM tables, accidental outer ```` ```markdown ```` wrappers, unclosed `<think>`/code fences, and Jinrai fence tag drift across local & cloud models). Supports 4-backtick (` ```` `) and tilde (`~~~`) edit fences for Markdown files containing code blocks, cleans messy image prompt cards into ready-to-render captions with inline **`[● Set Active] · [◈ Render] · [↑ Yank] · [⧉ Copy]`** links in Results, and runs a strictly bounded **1-shot validator repair** on invalid `jinrai-splice` / `jinrai-table` edits (silent auto-repair once on Local/LAN providers; explicit 1-click **`[↻ Retry Repair]`** on External paid providers to avoid surprise cloud token spend).
- **Single-Bar `LLM ⇄ Comfy` Mode Switcher, Per-Provider Model Memory & Live GPU Telemetry:** Switch the unified control bar cleanly between **LLM** (`[Preload*] [Provider ▼] [Model ▼] [Ctx*] [Temp*] [Rep*] [Refresh]`) and **ComfyUI** (`[Reload] [Server ▼] [Workflow ▼] [AR] [MP] [Batch] [Steps] [CFG] [Sampler] [Scheduler] [Negative ⊖]`) with one `⇄` click—every Comfy parameter saves automatically per workflow (`workflow_profiles`) and clicking any parameter icon resets it to workflow default (`✦`). Each session remembers the last selected model independently for **every provider you use** (`provider_models_json` in SQLite, surviving restarts and session duplication), caches verified cloud model catalogs, and surfaces clear `Locked (Online OFF)` badges when an external provider is selected in Local-Only mode.
- **Zero-Context Friendly Error Cards & 1-Click Recovery:** When an LLM call or ComfyUI render fails (rate limit, `limit: 0`, auth/proxy rejection, VRAM OOM, cold-start timeout, host unreachable, or Global Online lock), Jinrai records a visual-only failure card right beneath your prompt—strictly excluded from LLM context (0 tokens wasted) and FTS5 search. Each card translates the error into a plain-English headline + actionable hint (including parsed `Retry-After` wait hints), hides raw payloads behind `[+ Technical details]`, and surfaces contextual 1-click recovery links (**`[↻ Retry]`** / **`[↻ Retry Render]`**, **`[↻ Retry at 1mp]`** on VRAM OOM, **`[⇄ Retry on Local]`** when an external LLM fails, **`[⚙ Open Providers]`** / **`[⚙ Comfy Settings]`**, **`[⚡ Unlock Online]`**, and **`[✕ Dismiss]`**).
- **In-Session Find & Global FTS5 Search:** Search the active session (`Ctrl+F`) with optional regex (`.*`) and case matching (`Aa`), or search across **every session** instantaneously (`Ctrl+Shift+F`) using SQLite FTS5 with highlighted match snippets and optional metadata matching (`All`).
- **In-Place Edit, Re-Run & Compaction:** Edit any previous user prompt (`Ctrl+Shift+E` or per-entry **Edit**) and re-execute in place—re-streaming Ollama turns or re-rendering ComfyUI entries directly where they live. Compact older context into a clean summary anytime (`Ctrl+Shift+K` or `/compact`).
- **Smart Results Autoscroll:** Follows streaming output and newly loaded images automatically; pauses when you scroll up manually and shows a floating jump-to-bottom button to resume.

### 2. Prompt Power-User Engine & Modal Vim
- **Reverse History (`Ctrl+R`) & Draft-Preserving Recall (`Ctrl+↑` / `Ctrl+↓`):** Fuzzy-search per-session prompt history or step through previous prompts without losing your current draft (pressing `↑` on a blank non-Vim prompt starts history recall, while arrows inside Vim Normal/Visual mode always stay strictly Vim motions).
- **Fish Ghost Text & Floating Completions (`Ctrl+Space`):** Inline dimmed suggestions accepted with `Tab` or `→`, plus a cursor-anchored menu ranking session vocabulary, attached workspace filenames, rendered session images, Hunspell dictionary prefix/typo completions, and **focus-scoped document structural symbols (`[node]`)** (active JSON/YAML/TOML paths, XML `<tag>`/XPaths, CSV/Excel sheets & column keys, and Markdown `#headings`) using **English-first progressive completion** (`colu` → `column` → `Tab` → `column_1`; `prici` → `pricing` → `Tab` → `pricing.tiers` → `Tab` → `pricing.tiers[0]`) that purges immediately when the file is unfocused or Column 2 closes.
- **Hunspell Live Spellcheck (`/spell`) & Quiet Grammar (`/grammar` / `Alt+Shift+G`):** Quiet mid-word spelling underlines (right-click suggestions + **Learn Spelling** saved to `~/.config/jinrai/dictionary.txt`) paired with local offline Harper grammar diagnostics (`Proofread` / `Draft` modes) and zero-flicker surgical editor updates.
- **Offline English Dictionary & Thesaurus Workbench (`Alt+L` / Vim `K`):** Instant `<1 ms` local SQLite lookup combining Open English WordNet, Moby Thesaurus II, and optional streamed English Wiktionary (IPA, etymology, idioms, register tags; supports `--insecure` / UI TLS override for corporate proxy certs), live standalone word search, synonym word-hopping (`→`) with `← Back` history (`b`), automatic Workspace `glossary.md` pinning, 4 non-destructive register lenses (`Prose` / `Ideation` / `Literary` / `Technical`), in-place case-matched replacement or scratch insertion (`Enter`), **`Ask AI`** (`n`), and **`AI Fit`** (`a`).
- **Modal Prompt Vim (`/vim`):** Normal (solid block cursor), Insert (bar cursor), Visual (`v`/`V`), and focused Ex (`:`) command bar with line numbers (brightened on the active cursor line), count prefixes (`2dd`, `5j`), `W`/`B`/`E` WORD motions, `gg`/`G`/`5G`, text objects (`iw`/`aw`/`i"`/`a(`/`i{`), clipboard-synced yank/paste, context-aware `Ctrl+R` redo, `Ctrl+[` = `Esc`, and `Ctrl+W`/`Ctrl+U` Insert deletions. Press `?` in Normal mode or `:help` for the Vim cheatsheet.

### 3. Local Planning Workspaces & Document Column
- **Per-Session Folder Attachment (`Alt+W`):** Pick any local folder via your OS file dialog, create new folders or Markdown files, and switch documents with `Ctrl+P` or `Alt+Left` / `Alt+Right`.
- **Canonical Path Jail & Rolling Backups:** Workspace file operations are strictly confined to the attached folder, blocking path traversal and hidden/code files outside your docs, and saving timestamped backups under `.jinrai-backups/` before every write.
- **Two Edit Modes & Multi-File Approval Queue:**
  - **Approval / Diff (default):** LLM edits to one or multiple files in a single prompt appear in an inline **Approval Queue** (`1 of N`) inside the Document Column—step with `←` / `→`, press `Alt+Y` to approve the active diff, `Alt+Shift+Y` to approve all queued diffs at once, or `Alt+N` to reject.
  - **YOLO:** Applies single or multi-file LLM edits directly to disk while still preserving rolling `.jinrai-backups/`.
- **High-Performance CSV & Excel Table Engine, Copy-Only Preview & Prompt Grid Editor (`.csv`, `.tsv`, `.xlsx` Read & Write; `.xls`/`.ods` Read-Only):** Pure-Rust streaming parser (`csv` + `calamine` + `rust_xlsxwriter`) with off-thread parsing for large files, tight single-line (`nowrap`) windowed 200-row Document Column preview (strictly **Copy-Only** with cell/row/TSV copy + clickable column summary stats), **Prompt-Area Interactive Table Editor (`Alt+E`)** with click-to-focus preview sync, full untruncated formula bar (`=B2-C2`), keyboard/Vim grid navigation (`Tab`/Arrows/`hjkl`), `+Row`/`−Row`/`+Col`, multi-step `Ctrl+Z` undo, **universal delimited paste** (`Ctrl+V` auto-detecting Excel/Calc TSV, quoted CSV, pipe `|`, semicolon `;`, and Markdown pipe tables), direct `Ctrl+Enter` save with rolling `.jinrai-backups/`, and tight **zero-wrap, zero-truncation** LLM table rendering in Results with 1-click **Copy CSV** & **Save `.csv`** actions (tied cleanly to the `Ctrl+Shift+R` Rich toggle).
- **Structured Data Formats & Multidimensional Dataspace Indexing (`.json`, `.yaml`/`.yml`, `.toml`, `.xml` — Read & Write):** Pure-Rust parser, validator, formatter, and `<1 ms` Structural Address Index (`serde_json` + `yaml-rust2` + `toml` + `quick-xml`). Opens in a windowed 300-line monospace viewer with right-aligned line numbers, syntax highlighting, live validation badge (`Valid JSON ✓` or clickable `JSON error at L42:12`), inline **Dataspace Breadcrumb** (`[ model.json ▼ ] / [ pricing.tiers[1] ▼ ]`), and unified **Rich** (`Ctrl+Shift+R`) Structured ↔ Raw view toggle. When you mention a key path, XML `<tag>` / XPath, or line range (`L12–L28`), Jinrai sends Ollama only a compact top-level outline plus the addressed subtree, validates the returned `jinrai-splice` locally, splices it into the exact byte span without disturbing the rest of the file, and queues a crisp unified diff (`Alt+Y` / `Alt+N`). Includes `/validate`, `/format`, and `/path`.
- **Read-Only PDF & HTML Rendering + Page/Section-Indexed LLM Context (`.pdf`, `.html`, `.htm`):** Pure-Rust page-indexed PDF extraction (`lopdf`, off-thread `spawn_blocking` for large PDFs up to 50 MiB, optional `pdftoppm` crisp page-image preview with 1-click **Image / Text** toggle and `pdftotext` fallback) plus pure-Rust HTML → structured Markdown & section-indexed rendering (headings, lists, links, tables, code blocks — zero browser/WebKit bloat). Integrates into the unified **Dataspace Breadcrumb** (`[ report.pdf ▼ ] / [ Page 1 / 3 ▼ ]` and `[ brief.html ▼ ] / [ All sections ▼ ]`), `/page <N|section>` jump, focus-scoped `p.1..N` / `#section` autopredict, unified **`Ctrl+Shift+R`** Rich ↔ Extracted Text / Raw HTML flip, and strictly budgeted page/section-sliced LLM context (never dumping a 200-page PDF raw into VRAM).
- **Polished PDF & Standalone HTML Export (`/export-pdf`, `/export-html` & Document Column Export Picker):** Zero-dependency pure-Rust publishing engine generating print-ready multi-page PDFs (`lopdf` + `flate2` + `image`) and standalone single-file HTML (with `@media print` CSS and inline base64 data-URI images) in `<15 ms` with three presets (**Clean**, **Business Plan** with Cover Page + TOC + navy financial tables + page numbers, and **Manuscript** with double-spaced serif submission typography + indented prose + running header). Works on Markdown, CSV/Excel tables (auto-appending numeric Column Summary tables), structured JSON/YAML/TOML/XML, HTML, slide decks (`.pptx`/`.odp` multi-slide handouts with speaker notes), or whole-project compilation (`all`), and opens the result straight into Jinrai's PDF/HTML viewer for instant inspection.
- **Microsoft Word (`.docx`) & OpenDocument (`.odt`) Support + Pure-Rust `.docx` Export:** Pure-Rust ZIP + XML (`zip` + `quick-xml`) reader extracting headings, lists, tables, links, comments/annotations, and tracked changes into a clean read-only Document Column viewer with toggleable comments, section outline navigation (`Alt+Arrows` / `/go`), budgeted LLM context slicing, 1-click **"Edit as .md copy"**, and offline `/export docx` export.
- **Read-Only Slide Decks (`.pptx`, `.odp`):** Pure-Rust ZIP + XML (`zip` + `quick-xml`) parser extracting canonical slide order, titles, nested bullets, native slide tables, speaker notes, and embedded media in `<20 ms` (off-thread `spawn_blocking` for large decks up to 50 MiB). Includes a slide-by-slide Document Column deck viewer (`Slide N / M`, `«` / `»` controls, 1-click **Notes** toggle, unified `Ctrl+Shift+R` Slide ↔ Plain Text flip), inline **Dataspace Breadcrumb** (`[ investor_deck.pptx ▼ ] / [ Slide 1 / 3 ▼ ]`), `/page` & `/path` navigation (`s.2`, `slide 3`, or title search), focus-scoped `s.1..N` autopredict, read-only overwrite guards, **slide-indexed LLM critique & summarization** (sending a compact Slide Index plus only addressed or keyword-matched slides), and 1-click `/export pdf` / `/export html` handout export.
- **Batch File Creation & Project Scaffolds (`/new`, `/scaffold`):** Create multiple files in one shot (`/new pitch.md financials.csv glossary.md`) or scaffold ready-to-write workspaces with `/scaffold story` (Short Story pack with reading time & target word-count progress), `/scaffold business` (Business Plan pack with KV-cache pinned `assumptions.yaml`, `01-executive-summary.md`, and `glossary.md`), or `/scaffold novel` (full Manuscript structure).
- **Prompt File-Editor Mode (`Alt+E` or `/edit <file>`):** Pull the active document directly into the Prompt editor with live preview in the Document Column (`:w` saves in place, `Ctrl+Enter` / `:wq` commits & returns to chat, `Ctrl+L` / `:q!` discards).
- **Long-Form & Novel Authoring (`bible/`, `outline/`, `chapters/`):** Turn any Workspace into a plain-Markdown novel project with `/manuscript init` (zero lock-in, Git-friendly). When working in a manuscript workspace, Jinrai automatically:
  - Assembles a **KV-cache-ordered Context Pack** (`bible/style-guide.md` → `outline/summaries.md` → scene-matched `bible/` entries → active chapter) so Ollama reuses its cached prefix across turns instead of re-prefilling your whole book.
  - Tracks **book word count, chapter count, and live session delta** (`Book: 42,180 words (+640) • 12 ch`) right in the Document Column footer.
  - Syncs your `bible/style-guide.md` `Register:` setting straight into the offline Dictionary & Thesaurus lens.
  - Provides instant zero-token **Prose Radar** (`/radar`: echoes, filter words, `-ly` adverbs, sentence cadence monotony, dialogue ratio, and style-guide banned words), rolling chapter summaries (`/summarize` → `outline/summaries.md`), cross-manuscript **Continuity Search** (`/continuity <term>`), and single-file **Manuscript Export** (`/export`).
- **Focus / Zen Writing Mode (`Ctrl+Shift+Z` / `F11` / `/zen`) & Unified Command & AI Popup (`Alt+I`, `⌘+⌥+I` on macOS):** Collapse all chrome into a calm, centered book-width writing canvas with a built-in theme toggle, full-height AI Assistant companion panel, Working vs. Reference document split (`Alt+D` preview + workspace/external read-only reference tabs), Vim, Hunspell, Quiet Grammar, offline Lexicon (`K`/`Alt+L`), and `Ctrl+S` save. Summon the floating **`Alt+I` Command & AI Popup** anytime—including while the Prompt Table Editor or Markdown Editor is open—with full slash-command parity, **Session (Results)** ↔ **Scratchpad** destination toggle, live unsaved grid/prose awareness, and inline `Alt+Y` / `Alt+N` diff approval.

### 4. Local, LAN & Remote ComfyUI Diffusion
- **Multi-Server Presets, Single-Bar Controls & Workflow Auto-Discovery:** Save multiple ComfyUI servers (Local, LAN GPU, Tailscale, Comfy Cloud, or Remote HTTPS serverless GPU endpoints like Modal with Bearer / Basic / Custom Header auth), flip the top bar (`⇄`) straight into Comfy render controls (Server, Workflow, AR, MP, Batch, Steps, CFG, Sampler, Scheduler, Negative Prompt — all persisted per workflow in `config.toml`), and drop API-format ComfyUI workflow JSONs in `~/.config/jinrai/comfy-workflows/`. Jinrai auto-detects `KSampler`, seed, `ResolutionSelector`, `Empty*LatentImage`, positive & negative `CLIPTextEncode`, and `CacheCleaner` nodes.
- **Living Active Image Prompt & 3-Back Automatic Context Folding:** Every LLM prompt card, manual `Alt+Enter` / `/comfy` render, or 1-click **Pin** updates the session's persisted **Active Image Prompt** (`● Active` strip above the editor with Yank, Pin/Sync without rendering, Session Negative, and Clear; plus `● Active` / `[● Set Active]` rewind actions in Results and right-click menus). In LLM context, Jinrai injects one canonical `[Current Active Image Prompt]` (+ `[Current Negative Prompt]`) so manual edits are never overwritten, keeps the last **3** prompt cards unfolded for comparison, and folds older superseded ` ```prompt ` blocks into 1-line stubs while leaving Results and Deck untouched.
- **Dual-Layer Negative Prompt Support (`⊖`):** Edit a **Workflow Baseline** negative prompt per workflow from the Comfy Top Bar (`✦` resets to the workflow JSON's built-in negative) and/or a **Session Override** from the Active Prompt strip, with automatic detection and warning banners for workflows without a negative input (e.g. Flux / Qwen-Image). Precedence: ` ```prompt ` `negative:` directive → Session Override → Workflow Profile → Workflow JSON Default (`✦`).
- **Independent ComfyUI FIFO Render Queue:** ComfyUI renders execute on an independent background queue rather than locking Prompt or hiding options while busy—keep typing, chatting, or queueing more renders from Prompt (`Alt+Enter` previews **`Queue Comfy`**), Image & Spark context menus (**Queue Re-render** / **Queue in ComfyUI**), Deck `r`, and Matrix (**Queue Matrix**). Drop or reorder individual waiting jobs (`↑` Move Next / `×` Drop), **Pause/Resume** the queue, or **Skip Current** right from the Timeline strip or the live Results **Up Next** footer.
- **Deck Collage, Matrix Sweeps, Interactive Lightbox & Unified Context Menus:** Inspect renders in Deck **Gallery** (dynamically scaling `2–6` columns as you resize or expand Deck), streamlined **Inspect** (cursor-anchored mouse-wheel zoom `1.0×–8.0×`, click-drag pan, `Frame` Fit reset, live zoom readout, and unified `⋯` menu), **A/B Compare**, **Matrix** sweeps (editable Matrix prompt, **Yank** button, and **Recent Renders** strip), **Word-Web**, and **Spark**. Double-click any image to open a centered **Lightbox Popover** (zoom, pan, fullscreen, Fit, `←`/`→` stepping, `f` Fav, `c` Copy, `y` Yank, `Esc`/unfocus dismiss), or right-click images, Word-Web nodes, and Spark cards for unified context menus (including **Copy Image**, **Set as Active Prompt**, **Swap/Clear Compare**, and **Open Moodboard**). When Deck has focus, single-key shortcuts drive Gallery/Inspect/Compare/Word-Web/Spark directly (`←`/`→`/`h`/`l`, `Enter`, `i`, `f`, `y`, `p`, `c`, `r`, `a`/`b`, `x`, `Del`, `+`/`-`/`0`, `1`–`4`).
- **Live `Alt`-Held Comfy Preview, VRAM-Aware Batches & Zero-Chatter WebSocket Progress:** Hold `Alt` while Diffusion is ON to preview direct-to-Comfy routing live across the Paintbrush button, Intent pill, and `Send → Comfy` button (press `Alt+Enter` to skip the LLM). Streams `ws://` / `wss://` TLS node/step progress (`KSampler`, `VAEDecode`, `step 12/20 • 60%`) with VRAM cache eviction between workflows/final batch items and instant `Ctrl+.` / `Esc` GPU interrupt (`POST /interrupt`).

### 5. Private Web Search & Extensible Skills
- **Independent Per-Session `Search` Toggle (`Ctrl+Shift+W`):** Runs SSRF-guarded live DuckDuckGo Lite web search (`/web` or `Ctrl+Shift+Enter`) and Wikipedia/Wikimedia Commons free-license photo lookup (`/pic`) per session—**completely independent** of the top-left Global `Online` toggle so you can search the web while keeping all LLM & ComfyUI traffic strictly local.
- **Skills Manager (`Alt+K`):** Automatically loads bundled skills (`web-search`, `image-search`, `comfyui`, `workspace`) plus any custom `SKILL.md` skills you add under `~/.config/jinrai/skills/`, with per-session enable/disable overrides.

### 6. Native Themes, Typography & Omarchy Sync
- Automatically syncs with `~/.local/state/omarchy/current/theme/colors.toml` on Omarchy desktops (configurable in `config.toml`), with instant Dark/Light toggle (`Ctrl+Shift+L`), lockstep UI/Prompt font zoom (`Ctrl+=` / `Ctrl+-` / `Ctrl+0`), and a live **Typography & Fonts** modal (`/font` or **Font** in the top bar) for independent **UI**, **Prompt/Mono**, and **Document/Prose** fonts plus **Document reading scale**.

---

## How Jinrai Works — Visual Guides & Real-World Workflows

### 1. Local-First Privacy Gate & Hybrid Provider Routing
*How Jinrai keeps private work strictly on your machine or LAN/Tailscale by default, unlocks external cloud providers only when you explicitly opt in, and lets per-session web search run independently ([vector SVG source](assets/diagrams/jinrai-privacy-routing.svg)):*

<p align="center">
  <img src="assets/diagrams/jinrai-privacy-routing.png" alt="Jinrai Local-First Privacy Gate and Hybrid Provider Routing Diagram" width="100%" />
</p>

- **Why it works this way:** Think of the top-left **`Online`** switch as the **inverse of Steam's offline mode**. By default, Jinrai starts in **`Local Only`** mode: every request to `localhost`, your home/office LAN (`192.168.x.x` / `10.x.x.x` / `*.local`), or your private Tailscale mesh (`100.64.0.0/10` / `*.ts.net`) works out of the box, while external cloud hosts are hard-blocked at the HTTP client layer (`0` packets leave your network).
- **Real-world scenario — hybrid work without accidental leaks:**
  1. You open a session for a confidential client proposal attached to your local `Ollama` server (`gemma4:latest` or `qwen3:32b`). Because **Global `Online`** is OFF, even if another session points at OpenAI or Gemini, Jinrai shows `Locked (Online OFF)` and refuses to send data to external hosts.
  2. You still want current pricing benchmarks from the web, so you toggle per-session **`Search`** ON (`Ctrl+Shift+W`) and ask `/web 2026 cloud GPU pricing`. Jinrai fetches public results through its SSRF guard and feeds them to your **local** LLM—no cloud LLM ever sees your workspace.
  3. Later, you switch to a brainstorming session and flip **Global `Online`** ON (confirming the Privacy Warning). Now **OpenAI**, **Anthropic**, **Google Gemini** (with per-key model verification so dead/`limit: 0` catalog entries stay hidden), **OpenRouter**, and remote HTTPS **ComfyUI** endpoints unlock. Each session independently remembers the exact model you last picked for every provider—and if a cloud provider rate-limits or errors out, you get a clean zero-context error card with **`[⇄ Retry on Local]`** in one click.

### 2. Safe Document Editing, Cross-LLM Normalization & 1-Shot Validator Repair
*How Jinrai edits Markdown, Excel/CSV tables, and JSON/YAML/TOML/XML cleanly across any local or cloud model—validating locally before touching disk ([vector SVG source](assets/diagrams/jinrai-safe-editing-pipeline.svg)):*

<p align="center">
  <img src="assets/diagrams/jinrai-safe-editing-pipeline.png" alt="Jinrai Safe Document Editing, Output Normalizer, and 1-Shot Validator Repair Pipeline" width="100%" />
</p>

- **Why it works this way:** Different LLMs have different formatting quirks—some wrap entire replies in ```` ```markdown ````, glue GFM tables straight onto prose, misspell fence tags (`jinrai_splice`), or drop a trailing comma in JSON. Rather than trusting raw LLM output to overwrite your files, every reply passes through Jinrai's **Pre-SQLite Output Normalizer** and **pure-Rust local validators** before a single byte touches disk.
- **Real-world scenario — editing a live pricing config & Excel sheet safely:**
  1. You type: `Update pricing.json::pricing.tiers[1].annual to 240 and increase budget.xlsx::Q1.row[2].revenue by 10%`. Jinrai's **Budgeted Context Slicer** sends the model only a compact structural outline plus those two targeted slices—never dumping huge spreadsheets or unrelated config sections into VRAM.
  2. Before saving to SQLite, `normalize_assistant_output` cleans up any formatting quirks (including 4-backtick ```` ````jinrai-file ```` fences when editing Markdown files that themselves contain ` ``` ` code blocks) without ever altering code/data interiors.
  3. Pure-Rust validators check the patched JSON and Excel workbook locally.
     - **If valid:** Both diffs enter the **Approval Queue** (`1 of 2`) in Column 2; press `Alt+Y` (or `Alt+Shift+Y` for all) to commit with automatic rolling `.jinrai-backups/` and preserved Excel `=` formulas.
     - **If a local model made a syntax slip** (e.g. a trailing comma at `L14:9`): Jinrai silently runs a **single bounded auto-repair (`1/1`)** sending back only the exact error and offending block, then queues the fixed diff.
     - **If an external paid provider made a slip:** Jinrai **never auto-spends cloud tokens**—it surfaces the exact `L14:9` error plus a 1-click **`[↻ Retry Repair]`** link so you stay in control.

### 3. 2D Multidimensional Dataspace Navigation (`Alt+Arrows` Across Every Format)
*One consistent `file::path` grammar and one 2D keyboard compass across Markdown, CSV/Excel, JSON/YAML/TOML, XML, PDFs, HTML, and PowerPoint/ODP slide decks ([vector SVG source](assets/diagrams/jinrai-dataspace-2d-nav.svg)):*

<p align="center">
  <img src="assets/diagrams/jinrai-dataspace-2d-nav.png" alt="Jinrai 2D Multidimensional Dataspace Navigation Cheat Card" width="100%" />
</p>

- **Why it works this way:** Instead of memorizing different hotkeys for Excel sheets, PowerPoint slides, PDF pages, JSON trees, and Markdown headings, Jinrai maps every workspace file onto the same 2D compass: **`Alt+Left` / `Alt+Right`** moves across **Breadth** (siblings at your current level) and **`Alt+Up` / `Alt+Down`** moves across **Depth** (zooming out to parent or diving into child nodes). *(On macOS: `Cmd+Option+Arrows`; flip axes anytime with `dataspace_arrows = "tabs" | "tree"` in `config.toml`.)*
- **Real-world scenario — hopping across a multi-format project without losing your draft:**
  1. You are editing `budget.xlsx` inside the Prompt Table Grid (`Alt+E`), updating formulas in `Projections`.
  2. Halfway through, you want to double-check a customer tier in `order.xml` and a margin number on Slide 2 of `investor_deck.pptx`. You use `Alt+Left/Right` or `/go investor_deck.pptx::slide[2]` to inspect it, or press `Alt+Shift+G` to drop the focused node's canonical path straight into your prompt.
  3. Need to edit a specific XML element directly? Run `/yank order.xml::order.customer[id="CUST-88"].name`—Jinrai jumps to the node, stashes your unsaved spreadsheet edits safely in `DraftStash` (marked with `●`), and pulls just that element into the editor (`Ctrl+Enter` commits with XML validation and snaps you right back).
  4. Need to ask the LLM a question or edit a third file while your grid is still open? Press **`Ctrl+I`** to summon the Command & AI Popup without closing your editor.

### 4. Image Creation, Prompt Cards & Local/Remote ComfyUI Diffusion
*How `/draft`, `/draw`, and `/comfy` flow through the Prompt Card Cleaner, workflow auto-patcher, zero-chatter `ws://`/`wss://` progress stream, and friendly OOM/cold-start recovery ([vector SVG source](assets/diagrams/jinrai-comfyui-workflow.svg)):*

<p align="center">
  <img src="assets/diagrams/jinrai-comfyui-workflow.png" alt="Jinrai ComfyUI Image Creation, Prompt Cards, and Failure Recovery Workflow" width="100%" />
</p>

- **Why it works this way:** Great image generation alternates between **iterating on language** (where you don't want to wait for a GPU render on every tweak) and **fast manual editing & rendering** (where you don't want an LLM overwriting changes you already perfected, or flooding context with 20 stale prompt drafts). Jinrai pairs a **Living Active Image Prompt** with **3-back automatic context folding**, dual-layer **Negative Prompts**, and **`[● Set Active] · [◈ Render] · [↑ Yank] · [⧉ Copy]`** right on every prompt card.
- **Real-world scenario — designing a banner from rough idea to high-res final:**
  1. Run `/draft moody cyberpunk ramen stall in rain, warm lantern glow` (with any local or cloud LLM). Jinrai sets it as the **Active Image Prompt** in the slim strip above your Prompt box while ComfyUI stays idle.
  2. Want to tweak adjectives by hand without waiting on the LLM? Click **`Yank`** on the Active Prompt strip (or `[↑ Yank]` on any card), edit directly in the Prompt box, and either press **`Alt+Enter`** (holding `Alt` previews `Comfy` live on the Send button) to render immediately, or click **`Pin`** to sync your edits straight into the LLM's Active Prompt context without rendering first.
  3. Set a per-workflow baseline **Negative Prompt** from the Comfy Top Bar (`⇄` → `⊖`) or a scene-specific **Session Override** from the Active Prompt strip (`⊖`), then double-click any rendered image in Results or Deck to inspect it in the zoom/pan **Lightbox**, or right-click any earlier render to **Set as Active Prompt**, **Compare A/B**, or **Yank Prompt**.
  4. Hit a GPU VRAM limit on a huge `4mp` batch? Jinrai shows a plain-English error card right beneath your prompt (0 LLM context tokens) with a 1-click **`[↻ Retry at 1mp]`** link that re-renders in place and replaces the error card with the finished image.

---

## Detailed Usage Examples

### Chat, Providers & Prompt Power Tools

#### Working with Local & Cloud AI Models & Results
- **Ask, iterate, and pull results back into the prompt:**
  1. Pick your session's **Provider** and **Model** (`Alt+M`)—each session remembers the last model you selected for **every provider** you use, and hides retired/`limit: 0` cloud models automatically.
  2. Type a prompt and press `Ctrl+Enter` to stream a response. If an API call fails, Jinrai shows a plain-English zero-context error card right beneath your prompt with 1-click **`[↻ Retry]`**, **`[⇄ Retry on Local]`**, or **`[✕ Dismiss]`** so failed calls never waste context tokens.
  3. Toggle **Brief** (`Ctrl+Shift+H`) to collapse long `<think>` blocks into clickable expandable summaries showing live elapsed seconds while thinking and word/token counts when done.
  4. Press `Ctrl+Shift+↑` to pull the latest snippet (or latest reply) straight into your Prompt input for fast refinement, or `Ctrl+Shift+Y` to copy it to your clipboard.
  5. Made a typo in your last prompt? Press `Ctrl+Shift+E` to edit it in place and hit `Ctrl+Enter` to re-run without cluttering the thread.
  6. When a session gets long, press `Ctrl+Shift+K` (or run `/compact`) to summarize older turns and free context window.

#### Exploring Words with the Offline Lexicon Workbench
1. **Test a word outside your prompt (scratch lookup + fuzzy spelling recovery):**
   - Place your cursor on blank space (or an empty Prompt) and press `Alt+L` (or `K` in Vim Normal mode).
   - Because there is no word under the cursor, the search input inside the Lexicon popover auto-focuses. Type any word (e.g., `resilient`) and press `Enter` to view its definitions and synonyms instantly (`<1 ms` local SQLite).
   - **Misspelled or partial word?** Type `resiliant` (or `brght`) and press `Enter`—Jinrai displays a selectable **Did you mean…** list ranked by fuzzy edit distance and Hunspell spelling hints. Pick the intended word with `↑`/`↓` + `Enter` (or click) to immediately load its definitions and navigate its synonyms!
   - *(Already opened `Alt+L` on a word in your prompt? Press `/` to jump into the search bar and test another word without closing the popover.)*
2. **Follow chains of meaning (synonym hopping):**
   - Click the `→` button on the right edge of any synonym row (e.g., `tenacious`) to jump straight to that word's definitions and synonyms.
   - Click `← Back` (or press `b` when the prompt has focus) to step back through your lookup history.
3. **Compare nuance & register with your local LLM (never written to disk):**
   - Press `r` (or click the register pill) to switch lenses (`Prose`, `Literary`, `Ideation`, `Technical`) and press `Tab` to flip between Synonyms and Full Definitions + Etymology.
   - Click **Ask AI** (or press `n`) to stream a tight 3-bullet breakdown (connotation, register fit, and an example sentence) grounded in the exact local dictionary entry right inside the popover.
   - Click **AI Fit** (or press `a`) when you have a sentence in your Prompt to rerank the verified local synonyms specifically for your surrounding sentence.
4. **Insert or replace:**
   - Use `↑`/`↓` (or `Ctrl+J`/`Ctrl+K`) to highlight a candidate and press `Enter`:
     - If you opened Lexicon on a word in your Prompt and stayed on it, `Enter` replaces that word in place while preserving capitalization (`Bright` → `Luminous`).
     - If you opened on blank space or hopped/searched a scratch word, `Enter` inserts the chosen word cleanly at your cursor.

#### Private Web Search & Photo Lookup
1. Enable **Search** (`Ctrl+Shift+W`) for the current session (works completely independently of Global `Online`).
2. Run a direct web search + page extraction + AI synthesis by typing your query and pressing `Ctrl+Shift+Enter`, or using `/web`:
   ```text
   /web latest Rust 2024 edition release notes
   ```
3. Pull real, free-license Wikipedia/Wikimedia Commons photos without triggering diffusion:
   ```text
   /pic Mount Fuji snow cap sunrise
   ```

#### Modal Vim Workflow in the Prompt
1. Enable Vim mode via `/vim` or the right-rail `>_` icon (line numbers appear automatically, with the cursor line highlighted).
2. Navigate with `h`/`j`/`k`/`l`, `w`/`b`/`e`, `W`/`B`/`E`, `gg`/`G`/`5G`, `%`, and `f{c}`/`t{c}`.
3. Edit with counts and text objects (`2dd`, `ciw`, `da"`, `ci(`, `yy`, `p`), undo with `u`, and redo with `Ctrl+R` (in Normal mode) or `U`.
4. Press `:` to focus the Ex command bar:
   ```text
   :%s/old term/new term/g
   :wq
   ```
5. Press `Ctrl+Enter` from *any* mode (Normal, Insert, or Visual) to submit immediately, or press `?` in Normal mode for the Vim reference sheet.

### Planning Workspaces, Unified Dataspace & Multi-Format Editing

#### Creating Multiple Files & Reviewing the Approval Queue
1. Attach a workspace folder with `Alt+W`.
2. **Batch-create blank files in one command:**
   ```text
   /new notes/pitch.md financials.csv glossary.md
   ```
   (You can also paste space- or comma-separated filenames into the **New file** box inside the `Alt+W` Workspace modal.)
3. **Generate or update multiple files from a single LLM prompt:**
   Ask Ollama to create or edit several files at once—for example:
   ```text
   /write Draft 01-executive-summary.md, 02-market-icp.md, and assumptions.yaml for a local-first privacy analytics tool targeting indie SaaS founders
   ```
4. **Review & approve via the Approval Queue (Approval mode):**
   - The Document Column opens showing `Proposed edits (1 of 3): 01-executive-summary.md (+34 / -0)` with a highlighted unified diff.
   - Click `←` / `→` in the approval bar to inspect each queued file before deciding.
   - Press `Alt+Y` (or click **Approve**) to write the current file and advance to the next diff, `Alt+N` (or **Reject**) to skip a single file, or `Alt+Shift+Y` (or click **All (N)**) to approve and save every remaining file at once (all writes keep rolling `.jinrai-backups/`).
   - *(Tip: The same approval queue bar also works in Focus / Zen Mode and inside the `Ctrl+I` AI Drawer.)*

#### Business Planning & Short Story Scaffolds (`/scaffold`)
1. **Short Story workflow:**
   - Attach an empty folder (`Alt+W`) and run `/scaffold story`.
   - Jinrai creates `style-guide.md` (with `Target words: 3500` and `Register: Prose`), `premise.md`, `characters.md`, `beats.md`, and opens `draft.md`.
   - Watch the Document Column footer automatically track estimated reading time and your target word-count progress (e.g., `Markdown • 1,240 words • ~5 min read • Target: 1240/3500 (35%)`). Edit `Target words:` in `style-guide.md` anytime to change your goal.
   - Press `Ctrl+Shift+Z` (or `F11`) to enter Focus / Zen Writing Mode on `draft.md`, press `Ctrl+S` to save in place, and press `Ctrl+I` for the floating AI Drawer (`/radar`, `/continuity`, or targeted prose revisions).
2. **Business Plan workflow:**
   - Attach a folder (`Alt+W`) and run `/scaffold business`.
   - Jinrai creates `01-executive-summary.md`, `02-market-icp.md`, `03-product-moat.md`, `04-go-to-market.md`, `05-financials.csv`, `assumptions.yaml`, and `glossary.md`, opening `01-executive-summary.md`.
   - Whenever you chat or run `/write` in this workspace, Jinrai automatically KV-cache-pins `assumptions.yaml`, `01-executive-summary.md`, and `glossary.md` in a stable prefix so every downstream section stays consistent with your numbers and terminology.

#### Working with CSV & Excel Spreadsheets (`.csv`, `.tsv`, `.xlsx`)
1. **Inspecting & configuring delimited files (`.csv` / `.tsv`):**
   - Attach a workspace (`Alt+W`) containing CSV/TSV files (or run `/scaffold business` which creates `05-financials.csv`), then press `Ctrl+P` and open a `.csv` or `.tsv` file.
   - Jinrai auto-detects the delimiter (`,`, `Tab`, `|`, `;`), double-quote handling, and whether row 1 is a header, then renders a windowed interactive grid in the Document Column.
   - **Custom delimiter or headerless flat file?** Use the compact toolbar above the grid:
     - Open the **Delimiter** dropdown to pick Comma (`,`), Tab (`\t`), Pipe (`|`), Semicolon (`;`), Space, Colon (`:`), Caret (`^`), Tilde (`~`) — or type any single custom ASCII character into the dropdown's search bar and press `Enter` (or run `/table delim ^`).
     - Use the left-justified delimited toolbar controls (hover any symbol for its full description): **Header** (`PanelTop`) toggles first-row header ON/OFF (OFF generates lowercase `col_1`, `col_2`, … keys), **Quotes** (`Quote`) toggles double-quoted string parsing, and the **Quote on Write** (`TextQuote`) tri-state dropdown selects `All`, `Minimal` *(default)*, or `Never`.
   - Click any column header to highlight it and inspect its live **Column Summary Bar** at the bottom (`count / sum / avg / min / max` for numeric/currency/percent columns, or `count / unique / empty` for text). Toggle the top **Rich** switch (`Ctrl+Shift+R`) anytime to flip between the Table Grid and raw delimited text, or click **→ .xlsx** (shown only when that `.xlsx` file does not already exist) to convert the CSV straight into an Excel workbook.
2. **Multi-sheet Excel (`.xlsx`) & surgical LLM edits through the Approval Queue:**
   - Open any `.xlsx` workbook via `Ctrl+P` (or create one via `/new budget.xlsx` or clicking **→ .xlsx** on a CSV). Use the inline breadcrumb dropdown right beside the filename (`budget.xlsx / Projections (12) ▼`) to switch worksheets (or run `/table sheet <name>`).
   - Ask Ollama questions or request targeted slices without dumping huge sheets raw into context:
     ```text
     Analyze Projections!A1:D12 and summarize margin trends across rows 1..12
     ```
   - Ask Ollama to update cells, formulas, rows, columns, or add new sheets in one prompt:
     ```text
     /write Add a Net Profit column using =B2-C2 formulas, append a Q4 projection row, and add a Summary sheet with total revenue
     ```
   - Ollama emits a surgical `jinrai-table` patch block. Jinrai applies it in memory and opens a clear unified diff in the Document Column **Approval Queue**—press **`Alt+Y`** to approve and write a real `.xlsx` workbook (with bold headers, typed numbers, live Excel formulas, auto-fit column widths, and a rolling `.jinrai-backups/` backup of the previous file), or **`Alt+N`** to reject.
   - Need a quick text snapshot or export? Run `/table` to print the full schema + column stats to Results, or `/table export summary.csv` to export the active sheet to CSV.
3. **Direct Cell / Row / Column / Range Snippet Editing on Excel (`.xlsx`) & CSV/TSV (`Alt+Shift+E` / `/yank` / `/go`):**
   - For Excel workbooks, the **worksheet is part of the unified Dataspace address** (`budget.xlsx::Projections.cell[D2]`, `Projections.row[2].revenue`, `["Q1 / Q2 Budget"]["Revenue ($)"]` — omit `file::` for the active file, and focus-scoped autopredict offers canonical paths while the workbook is open).
   - Click any row `#` cell to select a row, click any column header to select a column, or jump directly with `/go` (or jump + pluck in one shot with `/yank`):
     ```text
     /go Projections.cell[D2]
     /go Projections.row[2]
     /go Projections.row[2].revenue
     /go Projections.col[revenue]
     /go Projections.range[A1:D4]
     /yank budget.xlsx::Projections.row[2]
     ```
   - Press **`Alt+Shift+E`** (or click **`Pluck row N`** / **`Pluck col B`** in the summary bar, or run `/yank <address>` / `/edit <coord>`):
     - **Single cell (`/yank Projections.cell[D2]` or `/edit D2`):** pulls the exact raw value or live Excel formula (e.g. `=B2-C2`) into the Prompt.
     - **Full row (click row `#` → `Alt+Shift+E` or `/yank Projections.row[2]`):** pulls clean `column_key: raw_value` lines (`month: 2026-02`, `revenue: 46500`, `gross_profit: =B3-C3`).
     - **Full column (click header → `Alt+Shift+E` or `/yank Projections.col[revenue]`):** pulls A1-keyed lines (`B1: Revenue`, `B2: 42000`, `B3: 46500`).
     - **Rectangular range (`/yank Projections.range[A1:D4]`):** pulls a clean tab-separated raw grid.
   - Edit with full Prompt / Vim controls and press **`Ctrl+Enter`** (`:wq`) to commit back to `.xlsx` / `.csv` / `.tsv` with a rolling `.jinrai-backups/` backup and instant live grid reload (`Ctrl+S`/`:w` saves in place, `Ctrl+L`/`:q!` discards).

#### Navigating & Section-Splicing Markdown Documents (`.md`)
1. **Inline Markdown Dataspace Breadcrumb & `/go`:**
   - Open any Markdown file with `#` headings (`Ctrl+P`). The Document Column header automatically shows the **Dataspace Breadcrumb** (`[ design_concept.md ▼ ] / [ All sections (4) ▼ ]`, cleanly ignoring `# comments` inside fenced code blocks).
   - Step between headings with `Alt+Left` / `Alt+Right` (`⌘+⌥+←`/`→` on macOS), pick any heading from the dropdown, or jump with `/go`:
     ```text
     /go section[visual-themes]
     /go notes.md::section[risks]
     /go L24
     /go all
     ```
   - Focusing a section displays ONLY that section in the Document Column with **`Pluck`** (`Alt+Shift+E`) and **`Show All`** (`/go all`) buttons.
2. **Pluck & Splice a Markdown Section (`Alt+Shift+E` / `/yank`):**
   - Press **`Alt+Shift+E`** on the focused section—or run `/yank notes.md::section[dark-mode]` to jump and pluck in one command—to pull ONLY that section into the Prompt editor while keeping the rest of the file untouched.
   - Press **`Ctrl+Enter`** (`:wq`) to splice the edited section cleanly back into the full file on disk (preserving surrounding sections, blank separators, and rolling `.jinrai-backups/`).

#### Navigating & Surgically Editing Structured Data (`JSON`, `YAML`, `TOML`, `XML`)
1. **Open any structured file & navigate its Dataspace Breadcrumb:**
   - Attach your Workspace (`Alt+W`) and open a `.json`, `.yaml` / `.yml`, `.toml`, or `.xml` file (`Ctrl+P` or `Alt+Up` then `Alt+Left`/`Alt+Right`).
   - The Document Column displays a windowed 300-line monospace viewer with right-aligned line numbers, lightweight syntax coloring, a live validation pill (`Valid JSON ✓` or red `JSON error at L14:9`), and the **Dataspace Breadcrumb** right in the header bar: `[ pricing_model.json ▼ ] / [ pricing.tiers[1] (L12–L18) ▼ ]`.
   - Click the second breadcrumb dropdown—or use the zero-token **`/go`** command—to jump straight to any nested key, array item, TOML section, XML attribute selector, or line number (even across 300-line pages):
     ```text
     /go pricing.tiers[1]
     /go order.xml::order.customer[id="CUST-88"].name
     /go L315
     ```
   - Click any line in the viewer to select its innermost structural node, or press **`Ctrl+Shift+R`** (the top **Rich** toggle) anytime to flip between the line-numbered Structured Viewer and plain Raw text.
2. **Use Focus-Scoped English-First Progressive Autopredict (`Tab` / `Ctrl+Space`):**
   - While a file is open and visible in Column 2, Jinrai indexes up to 260 breadth-first canonical symbols from **only that active file** (JSON/YAML/TOML paths, XML dot paths, CSV/Excel sheets & column keys with `["..."]` quoting when names contain spaces/slashes, Markdown `section[...]`, PDF `page[N]`, Slide `slide[N]`).
   - **Normal English words always win first**, and hitting `Tab` steps cleanly into structural identifiers just like Fish shell path completion:
     - With `pricing_model.json` open, type `Update prici` → English **`pricing`** ghosts first → press `Tab` → prompt becomes `Update pricing` and the next ghost immediately offers **`.currency`** / **`.tiers`** → press `Tab` → next ghost offers **`pricing.tiers[0]`**.
     - With a table open (`revenue_model.csv`), type `Check gros` → English **`gross`** → `Tab` → **`gross_margin_pct`** (or type `col_` → **`col_1`** immediately).
     - Press **`Ctrl+Space`** anytime to browse all matching symbols with a highlighted `[node]` badge (or type `/go ` or `/yank ` then `Ctrl+Space` to list the active file's nodes).
   - Switch to another file (`Ctrl+P` / `Alt+Arrows`) or close Column 2 (`Alt+D`) and the previous file's structural symbols purge instantaneously.
3. **Pluck & Splice a highlighted snippet manually (`Alt+Shift+E` / `/yank`):**
   - Highlight any node in the Document Column (click a line, use `Alt+Arrows`, use the Dataspace Breadcrumb, or run `/go channels[1]`).
   - Press **`Alt+Shift+E`** (or click **`Pluck`** in the structured toolbar, or run `/yank pricing.tiers[1]`).
   - **Only** that exact subtree loads into the Prompt editor (`Editing snippet: pricing_model.json :: pricing.tiers[1]` banner), while the full file stays visible and highlighted in Column 2.
   - Edit with full Prompt / Vim ergonomics (`ciw`, `:%s/...`, `Alt+L`), then press **`Ctrl+Enter`** (or `:wq`):
     - Jinrai runs the same `apply_structured_splice()` + native parser validator used for LLM edits **before** touching disk—if you accidentally broke a quote, comma, or tag, the write is blocked with the exact `L{line}:{col}` error in the status bar while your snippet stays open so you can fix it.
     - Valid edits strip stray trailing blank/whitespace-only lines (preserving blank separator lines between sections cleanly), write with a rolling `.jinrai-backups/` backup, re-index & re-highlight the updated node in Column 2, and restore your previous chat draft.
   - Use **`Ctrl+S`** (`:w`) to save in place without leaving snippet mode, press **`Alt+Shift+E`** again with no edits for quick undo, or press **`Ctrl+L`** (`:q!`) to discard unsaved edits.
4. **Validate syntax & pretty-format cleanly:**
   - If a file has a syntax error, click the red validation badge (or run `/validate`) to jump directly to the failing line and post the exact `L{line}:C{col}` error + offending line excerpt to Results.
   - Click **Format** in the structured toolbar (or run `/format`) to pretty-format minified or messy JSON, XML, TOML, or YAML—the formatted diff routes through the Approval Queue (`Alt+Y` to apply with a rolling `.jinrai-backups/` backup, or `Alt+N` to reject).
5. **Snippet-only surgical LLM edits (`jinrai-splice`):**
   - Reference a specific key path, XML tag, or line range in your prompt (works in main chat and in the `Ctrl+I` AI Drawer):
     ```text
     Update channels[1].share_pct to 40
     ```
     ```text
     /write Update pricing_model.json::pricing.tiers[1] to price 69 and add an annual field set to 690
     ```
     ```text
     /write Update fulfillment_order.xml::order.shipping to Express method at cost 24.99
     ```
     ```text
     Review lines 10..28 in service_config.toml and tighten the retry timeouts
     ```
   - The moment you send, Jinrai highlights the addressed node in Column 2 and sends Ollama **only** the live on-disk targeted snippet (+ 2 lines of surrounding parent context, stamped as authoritative live disk state)—keeping context razor-tight even on compact files.
   - Ollama emits a surgical ```` ```jinrai-splice path="..." target="..." ```` block. Jinrai validates the spliced document locally (auto-preserving YAML/TOML scalar indentation and blocking malformed syntax), skips no-op edits cleanly (`Already up to date: <target>`), and opens a crisp unified diff in the **Approval Queue**.
   - Press **`Alt+Y`** to commit (or **`Alt+N`** to reject)—Column 2 immediately reloads, re-indexes, and **auto-jumps to highlight the updated line**.

#### Reading & Querying PDFs and HTML Reports (`.pdf`, `.html`, `.htm` — Read-Only)
1. **Page-by-page PDF reading & visual previews:**
   - Open any `.pdf` in your attached Workspace (`Ctrl+P`, e.g., `executive_summary.pdf`). PDFs larger than 512 KiB parse automatically off the UI thread so the window never stutters.
   - Use **`Alt+Left` / `Alt+Right`** (`⌘+⌥+←`/`→` on macOS), the inline **Dataspace Breadcrumb** (`[ executive_summary.pdf ▼ ] / [ Page 1 / 3 ▼ ]`), the **`«` / `»`** toolbar buttons, or **`/go`** commands to navigate:
     ```text
     /go page[2]
     /go next
     /go last
     ```
   - When Poppler (`pdftoppm`) is installed, Jinrai renders crisp cached **Page Images** off-thread; click **`Text`** in the PDF toolbar anytime to switch to selectable/copyable Markdown text, or press **`Ctrl+Shift+R`** to view plain extracted page text.
2. **Section-indexed HTML reading:**
   - Open any `.html` / `.htm` file (`Ctrl+P`, e.g., `market_brief.html`). Jinrai converts headings, lists, links, tables, and code blocks into clean readable Markdown in `<1 ms` (stripping `<script>`/`<style>` noise).
   - Step sections with **`Alt+Left` / `Alt+Right`**, pick any heading from the **Dataspace Breadcrumb** (`[ market_brief.html ▼ ] / [ ## Competitor Snapshot ▼ ]`), or run `/go section[competitors]` to focus a single section (click **Show All** or `/go all` to return to the full document), and press **`Ctrl+Shift+R`** to toggle between Rich view and Raw HTML source.
3. **Smart budgeted LLM Q&A & extraction into new workspace files:**
   - Ask Ollama targeted questions citing specific pages or sections (autopredicted via `page[1]`, `page[2]`, `section[competitors]`):
     ```text
     Summarize the financial highlights on page[2] of executive_summary.pdf
     ```
     ```text
     Compare pages 1..3 of executive_summary.pdf and write key takeaways into notes/summary.md
     ```
   - For large multi-page PDFs or long HTML docs, Jinrai never dumps the entire file raw into context—it injects a compact Page/Section Index plus **only** the explicitly requested pages/sections (or your active visible page + top keyword-matched pages). Read-only PDF/HTML files are strictly protected against accidental overwrites (`Alt+E` and LLM writes are blocked).

#### Exporting Polished HTML & Print-Ready PDFs (`/export <pdf|html|md>`)
1. **1-click Export Picker from the Document Column:**
   - Open any Workspace document (`.md`, `.csv`, `.tsv`, `.xlsx`, `.json`, `.yaml`, `.toml`, `.xml`, `.pptx`, `.odp`, or `.html`) via `Ctrl+P`, then click the **Export** (`↓`) icon button in the Document Column header bar.
   - Choose a format and preset (`PDF — Business Plan (Cover + TOC)`, `PDF — Manuscript (Submission Serif)`, `HTML — Standalone`, or `Compile entire project (all)`).
   - Jinrai generates the file offline in `<15 ms` (saving rolling backups in `.jinrai-backups/` if overwriting a prior export) and **immediately opens the generated `.pdf` or `.html` right inside Jinrai's Document Column** for instant visual inspection.
2. **Export with exact presets & paths from Prompt (or the `Ctrl+I` AI Drawer):**
   - **Business Plan PDF with Cover Page, Table of Contents, styled tables & page numbers:**
     ```text
     /export pdf business exports/growth-plan.pdf
     ```
   - **Standalone HTML (self-contained CSS, `@media print` rules, and local images embedded inline as base64 data URIs):**
     ```text
     /export html business exports/growth-plan.html
     ```
   - **Short Story / Novel Manuscript PDF (classic 1-inch margins, serif font, indented prose paragraphs, centered chapter headings & running header):**
     ```text
     /export pdf manuscript story_draft.md exports/story_submission.pdf
     ```
   - **Export a CSV or multi-sheet Excel workbook straight to a formatted PDF/HTML report** (includes every worksheet plus an auto-generated numeric Column Summary table):
     ```text
     /export pdf business business_plan_budget.xlsx exports/budget-report.pdf
     ```
   - **Compile an entire Manuscript (`chapters/*.md`) or Business Plan workspace into one file:**
     ```text
     /export pdf all
     /export html all exports/complete-plan.html
     /export md book.md
     ```

#### Reviewing & Critiquing Read-Only Slide Decks (`.pptx`, `.odp`)
1. **Open any PowerPoint (`.pptx`) or OpenDocument Presentation (`.odp`) in your Workspace:**
   - Press `Ctrl+P` and select a presentation (for example `investor_deck.pptx` or `product_roadmap.odp`).
   - Compact decks parse in `<5 ms`; larger media-heavy decks extract off-thread via `spawn_blocking` so scrolling and typing never hitch.
2. **Navigate slides & toggle Speaker Notes:**
   - Press **`Alt+Left` / `Alt+Right`** (`⌘+⌥+←`/`→` on macOS) to step slides, click the inline **Dataspace Breadcrumb** (`[ investor_deck.pptx ▼ ] / [ Slide 1 / 3 ▼ ]`) to fuzzy-jump by number or title, use `«` / `»` in the viewer toolbar, or run `/go`:
     ```text
     /go slide[2]
     /go next
     /go investor_deck.pptx::slide[3]
     /go traction
     ```
   - Click **Notes** in the toolbar to show or hide speaker notes inline below the slide body.
   - Press `Ctrl+Shift+R` (or click **Rich**) to flip between the formatted slide view and clean copy-ready Plain Text.
3. **Slide-indexed LLM critique, rewriting suggestions & handout export:**
   - Type `slide[` in the Prompt to get focus-scoped slide autopredict (`slide[1]`, `slide[2]`, `slide[3]`), then ask Ollama to critique specific slides or synthesize notes into a new Markdown doc:
     ```text
     Critique slide[2] and slide[3] of investor_deck.pptx — flag weak proof points and draft sharper speaker notes into notes/deck_feedback.md
     ```
   - Jinrai injects a compact Slide Index plus **only** the addressed slides (with bullets, tables, media list, and speaker notes) so large decks never bloat VRAM, while blocking accidental overwrites on read-only `.pptx`/`.odp` files.
   - Click the Document Column **Export** (`↓`) button or run `/export pdf business` to compile all slides + speaker notes into a print-ready multi-page PDF handout with page breaks between slides.

#### Unified 2D Dataspace Navigation, Live Intent Pill & Non-Disruptive Draft Stashing
1. **Navigate any file in 2D (`Alt+Arrows` on Linux/Windows, `⌘+⌥+Arrows` on macOS):**
   - **Breadth (`Alt+Left` / `Alt+Right`)** steps across siblings at your current depth:
     - **Depth 0 (Files):** previous / next file in the workspace.
     - **Depth 1 (Containers):** Excel worksheets, PDF pages, PPTX/ODP slides, Markdown/HTML sections, or top-level JSON/YAML/TOML/XML keys.
     - **Depth 2 (Items):** table rows or nested structured keys.
     - **Depth 3 (Leaves):** individual table cells.
   - **Depth (`Alt+Up` / `Alt+Down`)** ascends toward workspace files (`Alt+Up`) or descends into the focused container/row/cell (`Alt+Down`).
   - **Drop Path at Cursor (`Alt+.` / `Alt+Shift+.`):** Once you land on a node with `Alt+Arrows`, press **`Alt+.`** (`⌘+⌥+.` on macOS) to insert its concise Dataspace address (`Projections.row[2]`, `section[risks]`, `slide[2]`) cleanly at your Prompt cursor (or `Ctrl+I` AI Drawer cursor) with smart spacing and without disturbing existing text—or **`Alt+Shift+.`** for the full `file::node` form. Press **`Alt+Shift+E`** instead to yank the node's content into the editor.
   - *(Want tree-style `Left/Right = Depth`, `Up/Down = Breadth`? Set `dataspace_arrows = "tree"` in `[ui]` inside `config.toml`; default is `"tabs"`.)*
2. **Pre-Send Intent Pill & Strict Question Guard:**
   - As you type in the Prompt, the clickable **Intent Pill** right next to **Send** shows the exact deterministic route before you hit `Ctrl+Enter`: `▸ Chat`, `✎ Edit <file>`, `◈ Render`, `⊕ Web Search`, or `⌘ /cmd`.
   - Questions (`What should we change in pricing.json?`, `Should I render a castle?`) are strictly guarded as `▸ Chat` and never accidentally arm file writes or image renders.
   - Click the pill anytime to override the route for that message (e.g., force `▸ Chat` or force `✎ Edit <file>`).
3. **Cross-File LLM Edits & Non-Disruptive `DraftStash` (`●`):**
   - Suppose you are actively editing `notes.md` (or a live table grid) in the Prompt editor, and you open **`Ctrl+I`** to ask Ollama to edit **`pricing.json`** (File B).
   - Your unsaved edit in `notes.md` stays untouched in the Prompt editor while Column 2 shows the unified **`ApprovalDiff`** for `pricing.json`.
   - Press **`Alt+Y`** (Approve) or **`Alt+N`** (Reject) — `pricing.json` writes to disk and Column 2 **automatically snaps right back to `notes.md`**.
   - Prefer to manually edit `pricing.json` instead? Click **`Edit pricing.json`** in the approval bar (or `/yank pricing.json::...`). Jinrai automatically stashes your unsaved `notes.md` draft in memory, marks it with **`●`** in `Ctrl+P`, and shows a 1-click **`← notes.md ●`** chip in the editor header to swap right back without losing a single keystroke.

#### Interactive Prompt Table Editor, Universal Delimited Paste & `Ctrl+I` While Editing
1. **Inspect & Copy in the Document Column (Strictly Copy-Only Preview):**
   - Open any `.csv`, `.tsv`, or `.xlsx` via `Ctrl+P` (e.g., `business_plan_budget.xlsx` or `revenue_model.csv`).
   - Click any cell, row `#`, or column header to inspect its full value/formula and summary stats, then click **Copy** in the bottom summary bar to copy that cell, row, or full sheet as spreadsheet-ready TSV.
2. **Edit Interactively in the Prompt Grid (`Alt+E`):**
   - Press `Alt+E` (or click the Pencil icon) to swap the Prompt pane into the compact **Interactive Table Editor** while keeping the Document Column live beside it.
   - Click any cell in the Document Column preview to jump straight to that exact cell in the Prompt Grid.
   - Move with `Tab` / `Shift+Tab`, Arrows, or Vim `h`/`j`/`k`/`l`; press `Enter` or `i` (or double-click) to edit values or Excel formulas (`=B2-C2`) in the full-width untruncated `fx` bar.
   - Use **`+Row`**, **`−Row`**, **`+Col`**, **`Ctrl+Z` / `u`** (multi-step undo), and **`Ctrl+V` / Paste** to paste blocks from **any** supported delimited format (Excel/Calc TSV, quoted CSV, pipe `|`, semicolon `;`, or Markdown pipe tables) starting at the active cell.
   - Press `Ctrl+S` to save in place, `Ctrl+Enter` to commit & return to chat (with rolling `.jinrai-backups/`), or `Ctrl+L` to discard.
   - Flip the **Rich** toggle (`Ctrl+Shift+R`) OFF anytime to see 100% raw untruncated data with zero truncation anywhere.
3. **Talk to Ollama or Run Any `/command` Without Leaving the Table Editor (`Ctrl+I`):**
   - Press `Ctrl+I` (or click **AI (`Ctrl+I`)**) while the Table Editor is open. The popup automatically sees your **live unsaved grid + active cell** (`Live Grid • budget.csv (Sheet1!B3)`).
   - Keep **Session** active to send prompts or any `/command` (`/table`, `/export pdf`, `/new`, etc.) straight into Results without disturbing your open grid, or switch to **Scratchpad** for an ephemeral side-question with 1-click **Insert** into the active cell. Press `Esc` to return focus straight to your active cell.
4. **Tight LLM Tables in Results (`Copy CSV` & `Save .csv`):**
   - When Ollama replies with a Markdown table in Results, Jinrai renders it with tight single-line (`nowrap`) rows, **zero data truncation**, and smooth horizontal scrolling, plus inline **Copy CSV** and **Save `.csv`** links right on the reply header.

#### Drafting & Editing Docs in a Planning Workspace
1. Press `Alt+W` (or click **Workspace**) and choose a folder (e.g., `~/Documents/project-notes`).
2. Press `Ctrl+P` to pick a file (e.g., `architecture.md`), or type `/new roadmap.md` to create a new document.
3. Ask Ollama to update the open document in natural language or explicitly with `/write`:
   ```text
   /write Add a deployment section covering Arch PKGBUILD and systemd user services
   ```
   Or reference any file in the workspace using predictive completion (`Tab` / `Ctrl+Space`):
   ```text
   Update the Main Heading in architecture.md to System Architecture
   ```
4. Inspect the unified diff right in the Document Column and press `Alt+Y` to apply (or `Alt+N` to reject).
5. To make manual edits yourself with live Markdown preview, press `Alt+E` (loads the file into Prompt), edit with or without Vim mode, press `:w` / `Ctrl+S` to save while staying in editor mode, or `Ctrl+Enter` / `:wq` to commit and return to chat. If you haven't made any edits yet, pressing `Alt+E` a second time acts as a quick undo—clearing the prompt and exiting editor mode (if you *have* made unsaved edits, `Alt+E` warns you in the status bar and reminds you to use `Ctrl+L` to discard).

#### Writing a Novel or Long-Form Book
1. Attach an empty or existing folder with `Alt+W`, then run `/manuscript init` to scaffold `bible/` (`style-guide.md`, `characters.md`, `world.md`, `glossary.md`), `outline/` (`plot.md`, `summaries.md`), and `chapters/01-opening.md`.
2. Write directly in `chapters/*.md` (`Alt+E` to edit in Prompt with live Markdown preview and Vim/`Alt+L` Thesaurus), or ask Ollama to draft/revise scenes—Jinrai automatically sends the KV-cache-ordered **Context Pack** (`style-guide` + rolling `summaries` + only the `bible/` entries mentioned in the current chapter).
3. Run `/radar` anytime for instant zero-token prose diagnostics (word echoes, filter words, `-ly` adverbs, cadence streaks, dialogue %, and banned words from `style-guide.md`).
4. Run `/summarize` when finishing a chapter to append/update its rolling summary in `outline/summaries.md`.
5. Run `/continuity <name or item>` to trace every mention across `bible/`, `outline/`, and `chapters/`, or `/export md book.md` to stitch all chapters into one Markdown file.

### Image Creation & ComfyUI Diffusion

#### Crafting & Rendering Images with Local, LAN & Remote ComfyUI
1. Put one or more API-format workflow JSON files into `~/.config/jinrai/comfy-workflows/` (for example `moss-turbo.json` and `moss-quality.json`).
2. Press `Alt+G` (or click **Providers → ComfyUI / Diffusion**), configure your Local, LAN, Tailscale, Comfy Cloud, or Remote HTTPS server preset (with optional Bearer / Basic / Custom Header auth), click **Test**, pick your default workflow, batch size, and resolution cap, then toggle **Diffusion** ON (`Ctrl+Shift+G`). You can switch ComfyUI servers anytime directly from the Model Bar.
3. **Draft a render snippet with any LLM (without rendering yet):**
   ```text
   /draft stormy mountain peak at night with electric blue lightning
   ```
   Click **`[◈ Render]`**, **`[↑ Pull]`**, or **`[⧉ Copy]`** directly on the assistant turn header in Results.
4. **Render the latest snippet with on-the-fly overrides:**
   ```text
   /render 2mp 16:9 x2 seed=424242 moss-quality
   ```
   Or press `Alt+Shift+Enter` to render immediately using the session's selected workflow.
5. **Send a literal prompt directly to ComfyUI (skipping the LLM completely):**
   Type your visual caption and press `Alt+Enter`, or use:
   ```text
   /comfy A 35mm night photograph of a cedar ramen shop in pouring rain
   ```
6. **Craft + auto-render in one step:**
   ```text
   /draw minimalist cobalt glass teapot on dark slate, soft window light
   ```
7. **Re-render a specific image in place:**
   Type a natural update referencing the saved image filename (autocompleted via `Ctrl+Space` / `Tab`):
   ```text
   Update the prompt for moss-turbo_20261217_091533_01.png to golden hour fog over alpine pines
   ```

---

## Reference

### Slash Commands

Type `/` in the Prompt for live autocomplete:

| Command | Description |
| --- | --- |
| `/render [opts]` | Render latest snippet in ComfyUI (optional: `2mp`, `16:9`, `x4`, `seed=...`, workflow) |
| `/comfy <prompt>` | Send exact literal text directly to ComfyUI (skips AI model) |
| `/draw <idea>` | Ask AI to craft a snippet and auto-render once in ComfyUI |
| `/draft <idea>` | Draft or refine an image render snippet only (ComfyUI locked off) |
| `/workflow <name>` | Switch active session's ComfyUI workflow preset |
| `/web <query>` | Search the live web & read pages (never triggers diffusion) |
| `/pic <query>` | Look up real photos on Wikipedia/Wikimedia Commons (never draws) |
| `/ws` | Open/toggle session Workspace & Document column |
| `/write <change>` | Ask AI to edit/update the active Workspace document |
| `/new <f1> [f2 ...]` | Create one or multiple empty Workspace files in one shot |
| `/scaffold <kind>` | Scaffold a workspace: `story` (short story), `business` (business plan), or `novel` |
| `/read <file>` | Discuss a Workspace document with AI |
| `/go <address>` | Unified Dataspace jump (`file::sheet.row[2]`, `pricing.tiers[1]`, `section[slug]`, `page[2]`, `slide[3]`, `L42`, `all`) |
| `/yank <address>` | Jump to any Dataspace address AND pluck it into the Prompt editor in one command |
| `/edit <file\|target>` | Edit a Workspace file, or pluck a Markdown section, Table cell/row/col/range, or structured node |
| `/save <file.md>` | Save the latest reply straight to a Workspace file |
| `/open <file>` | Open a Workspace document in your default OS editor |
| `/table [subcmd]` | Inspect active CSV/Excel stats, switch `sheet`, set `delim`/`header`/`quotes`/`write-quotes`, or `export` |
| `/validate` | Validate active JSON/YAML/TOML/XML file with exact `line:col` error reporting & jump |
| `/format` | Pretty-format active JSON/YAML/TOML/XML file (respects Approval Queue / YOLO) |
| `/manuscript [init]` | Show novel stats/chapters, or scaffold `bible/`, `outline/`, `chapters/` |
| `/radar` | Instant zero-token Prose Radar on the active chapter (echoes, filters, adverbs, cadence, banned words) |
| `/summarize` | Summarize active chapter into `outline/summaries.md` (rolling KV-cache context) |
| `/continuity <term>` | Search every mention of a character, place, or item across `bible/`, `outline/`, and `chapters/` |
| `/export <docx\|pdf\|html\|md> [preset] [target] [out]` | Unified export: Word `.docx`, print-ready PDF, standalone HTML (`clean`/`business`/`manuscript`, `all`), or compiled Markdown |
| `/copy` | Copy latest snippet (or last reply) to clipboard |
| `/compact` | Compact older context messages into a summary (`Ctrl+Shift+K`) |
| `/font` | Open Typography & Fonts modal (UI, Prompt/Mono, Document font & scale) |
| `/zen` | Toggle distraction-free Focus / Zen Writing Mode (`Ctrl+Shift+Z` / `F11`) |
| `/vim` | Toggle modal Vim editing in Prompt (`?` opens Vim Help) |
| `/spell` | Toggle live Hunspell spellcheck in Prompt |
| `/grammar` | Toggle local Quiet Grammar diagnostics (`Alt+Shift+G`; cycle mode `Alt+Shift+M`) |

---

### Keyboard Shortcuts

Jinrai uses a conflict-free **4-rule layout**—press `Ctrl+/` (or `⌘+/` on macOS) anytime inside the app for the searchable, fuzzy-filterable cheatsheet:

- **`Ctrl` (or `⌘` on macOS)** — Prompt, Search, Panels & App basics
- **`Ctrl+Shift` (or `⌘+Shift` on macOS)** — View/AI Toggles, Sessions & Latest-Result actions
- **`Alt` (`⌥ Option` on macOS)** — Model Bar, Pickers, Modals & Workspace (`Alt+Shift` resets to Auto)
- **Home-row Vim/Linux** — `Ctrl+J`/`Ctrl+K` in all popups & pickers, `Ctrl+[` = `Esc`, `Ctrl+W`/`Ctrl+U`/`Ctrl+R`/`Ctrl+Space` stay on `Ctrl` on macOS too so Vim & terminal muscle memory works identically everywhere

#### Prompt, Send & Navigation (`Ctrl`)
| Shortcut | Action |
| --- | --- |
| `Ctrl+Enter` | Send prompt (or Commit doc / Update entry) |
| `Ctrl+Shift+Enter` | Direct web search + AI summary (when session `Search` is ON) |
| `Alt+Enter` | Direct ComfyUI render (skips Ollama LLM) |
| `Alt+Shift+Enter` | Render latest snippet in ComfyUI (`/render`) |
| `Ctrl+.` | Stop streaming generation or interrupt ComfyUI |
| `Esc` | Close popup / cancel edit / Vim Normal / stop active job |
| `Ctrl+[` | Alias for `Esc` (Vim Normal / close overlay / stop active job) |
| `Ctrl+L` | Clear prompt (press twice to restore; `:q!` in file editor) |
| `Ctrl+W` | Delete previous word in Prompt Insert mode |
| `Ctrl+U` | Delete to start of line in Prompt Insert mode |
| `Ctrl+R` | Reverse prompt history (Insert / non-Vim) or Vim Redo (Normal) |
| `Ctrl+Up` | Recall previous prompt in session history |
| `Ctrl+Down` | Recall next prompt in session history |
| `Ctrl+Space` | Open floating predictive menu (words, workspace docs, `[node]` document symbols) |
| `Alt+L` | Open offline Dictionary & Thesaurus for word under cursor (Vim `K`) |
| `Ctrl+J` | Next item in active popup, picker, or search list |
| `Ctrl+K` | Previous item in active popup, picker, or search list |
| `Tab` | Accept Fish ghost, slash, or predictive suggestion |
| `Right` | Accept Fish ghost suggestion at end of line |
| `Ctrl+Shift+V` | Paste into Prompt or active input |
| `/` | Open live slash-command autocomplete in Prompt |

#### Search, Panels & App (`Ctrl`)
| Shortcut | Action |
| --- | --- |
| `Ctrl+F` | Find in active session Results (`.*` regex, `Aa` case) |
| `Ctrl+Shift+F` | Global FTS5 Search across all sessions |
| `Ctrl+B` | Toggle Sessions sidebar |
| `Ctrl+Shift+B` | Toggle bottom Timeline & Render Queue strip (`⌘+⇧+B` on macOS) |
| `Alt+F` | Expand / restore active pane (`⌘+⌥+F` on macOS) |
| `Ctrl+P` | Open Workspace file switcher |
| `Ctrl+Shift+Z` | Toggle Focus / Zen Writing Mode (also `F11`) |
| `Alt+I` | Open floating inline AI Command Drawer (`⌘+⌥+I` on macOS) |
| `Ctrl+S` | Save active Workspace file or yanked snippet in place (`:w` in Vim) |
| `Ctrl+Shift+[` | Switch to previous session (also `Ctrl+PageUp`) |
| `Ctrl+Shift+]` | Switch to next session (also `Ctrl+PageDown`) |
| `Ctrl+=` | Zoom font in |
| `Ctrl+-` | Zoom font out |
| `Ctrl+0` | Reset font zoom |
| `Ctrl+/` | Open / close Keyboard Shortcuts cheatsheet |
| `Ctrl+Q` | Quit Jinr.ai |

#### Toggles, Sessions & Latest Result (`Ctrl+Shift`)
| Shortcut | Action |
| --- | --- |
| `Ctrl+Shift+R` | Toggle Rich (Formatted / Table Grid / Structured) vs Raw view |
| `Ctrl+Shift+H` | Toggle Brief mode (collapse thinking traces) |
| `Ctrl+Shift+I` | Toggle inline Images |
| `Ctrl+Shift+T` | Toggle Thinking mode |
| `Ctrl+Shift+G` | Toggle Diffusion / ComfyUI |
| `Ctrl+Shift+W` | Toggle per-session `Search` (web & Wikimedia photos; independent of Global Online) |
| `Ctrl+Shift+L` | Toggle Dark / Light theme |
| `Ctrl+Shift+E` | Edit immediate last user entry in place |
| `Ctrl+Shift+C` | Copy selected text (or latest snippet / reply if none) |
| `Ctrl+Shift+Y` | Copy latest snippet (or latest reply) |
| `Ctrl+Shift+Up` | Yank latest snippet (or latest reply) into Prompt |
| `Ctrl+Shift+Down` | Jump Results to bottom & resume autoscroll |
| `Ctrl+Shift+K` | Compact older context into summary (`/compact`) |
| `Ctrl+Shift+N` | New session |
| `Ctrl+Shift+D` | Duplicate active session |
| `Ctrl+Shift+Backspace` | Delete active session (with confirmation) |
| `F2` | Rename active session inline |

#### Model Bar, Modals & Workspace (`Alt`)
| Shortcut | Action |
| --- | --- |
| `Alt+A` | Open Unified Providers modal (LLM Providers tab) |
| `Alt+M` | Focus Model dropdown |
| `Alt+S` | Open Session picker dropdown |
| `Alt+P` | Preload active model into VRAM |
| `F5` | Refresh models & GPU VRAM |
| `Alt+C` | Cycle Context size (`Ctx`) |
| `Alt+Shift+C` | Reset Context size to Auto |
| `Alt+T` | Cycle Temperature (`Temp`) |
| `Alt+Shift+T` | Reset Temperature to Auto |
| `Alt+R` | Cycle Repeat penalty (`Rep`) |
| `Alt+Shift+R` | Reset Repeat penalty to Auto |
| `Alt+K` | Open Skills Manager modal |
| `Alt+G` | Open Unified Providers modal (ComfyUI / Diffusion tab) |
| `Alt+D` | Toggle Document column |
| `Alt+Shift+D` | Toggle Conversation ↔ Collage layout (`Results` + `Deck` over `Prompt` + `Document`) |
| `Alt+[` / `Alt+]` | Cycle Workspace documents (`⌘+⌥+[` / `]` on macOS) |
| `Alt+Shift+[` / `Alt+Shift+]` | Cycle Deck views (`⌘+⌥+⇧+[` / `]` on macOS) |
| `Alt+W` | Open Workspace Manager modal |
| `Alt+E` | Edit active Workspace file in Prompt |
| `Alt+Shift+E` | Yank focused snippet (MD section, Table row/col/cell, or JSON/YAML/TOML/XML node) into Prompt |
| `Alt+Shift+G` | Toggle Quiet Grammar diagnostics (`Alt+Shift+M` cycles mode) |
| `Alt+Left` / `Alt+Right` | 2D Dataspace Breadth: prev / next sibling at current depth (Files, Sheets, Pages, Slides, Sections, Rows, Cells — `⌘+⌥+←`/`→` on macOS) |
| `Alt+Up` / `Alt+Down` | 2D Dataspace Depth: ascend to parent / descend into child (`⌘+⌥+↑`/`↓` on macOS) |
| `Alt+.` | Insert focused Dataspace node address at Prompt / `Ctrl+I` cursor without disturbing draft (`⌘+⌥+.` on macOS) |
| `Alt+Shift+.` | Insert full `file::node` canonical Dataspace address at cursor (`⌘+⌥+Shift+.` on macOS) |
| `Alt+Y` | Approve inline Workspace diff (auto-snaps Column 2 back to active editor) |
| `Alt+Shift+Y` | Approve all queued inline Workspace diffs |
| `Alt+N` | Reject inline Workspace diff |
| `Alt+Shift+Up` | Move active session up in sidebar (`⌘+⌥+Shift+↑` on macOS) |
| `Alt+Shift+Down` | Move active session down in sidebar (`⌘+⌥+Shift+↓` on macOS) |

#### Deck, Lightbox & Timeline (When Focused)
| Shortcut | Action |
| --- | --- |
| `←` / `→` / `h` / `l` | Step Gallery/Inspect/Lightbox renders or scrub horizontal Timeline |
| `Home` / `End` | Jump Timeline to oldest milestone (`Home`) or NOW & Queue (`End`) |
| `Enter` / `Space` | Open Lightbox (Gallery/Inspect) or insert Word-Web node |
| `i` / `f` / `c` / `y` / `p` / `r` | Toggle Inspect · Favorite · Copy Image · Yank Prompt · Set Active · Re-render (queues if busy) |
| `a` / `b` / `x` / `Del` | Assign Compare A / B · Swap Compare A ↔ B · Move to Deck Trash (or Restore) |
| `+` / `-` / `0` | Zoom in / out / Fit to Frame (Inspect & Lightbox) |
| `1`–`4` / `r` / `y` | Pin Spark card 1–4 · Reroll unpinned · Yank Spark selection (Spark view) |
| `Esc` | Close Lightbox/menu, or return focus to Prompt |

---

### Storage & Configuration

Jinrai separates human-readable configuration from fast indexed session history using standard OS directories (`directories::ProjectDirs`):

- **`<config>`** — Linux: `~/.config/jinrai` • macOS: `~/Library/Application Support/ai.jinr.jinrai` • Windows: `%APPDATA%\jinr\jinrai\config`
- **`<data>`** — Linux: `~/.local/share/jinrai` • macOS: `~/Library/Application Support/ai.jinr.jinrai` • Windows: `%APPDATA%\jinr\jinrai\data`

| Location | Purpose |
| --- | --- |
| `<config>/config.toml` | Global `Online` setting, non-secret LLM & ComfyUI profiles, theme, fonts, Vim & spellcheck |
| `<config>/secrets.toml` | Mode `0600` credential store for LLM API keys, OAuth tokens & ComfyUI tokens (`env:VAR_NAME` supported) |
| `<config>/comfy-workflows/*.json` | API-format ComfyUI workflow presets |
| `<config>/skills/<name>/SKILL.md` | Custom user skills (also scans `~/.agents/skills/`, merged with bundled skills) |
| `<config>/dictionary.txt` | Personal Hunspell dictionary (learned words) |
| `<data>/jinrai.db` | SQLite WAL + FTS5 database for sessions, turns, per-provider models, usability cache & layout |
| `<data>/lexicon.db` | Optional offline English Dictionary & Thesaurus (`jinrai lexicon install [--full]`) |
| `~/Pictures/jinrai/<session>/` | Saved ComfyUI PNG outputs (configurable in Providers → ComfyUI) |

---

## Building & Installing

### Prebuilt Binaries & Self-Contained Installers (GitHub Releases)
Download the latest release (`jinrai-v0.<phase>.<build>-<YYYY-MM-DD>`, e.g. `jinrai-v0.15.0-2026-12-19`) from the [GitHub Releases](https://github.com/Kephren/jinrai/releases) page—every installer bundles built-in skills, icons, and desktop/app launchers with zero Rust toolchain required:

- **Linux (`x86_64`):**
  - **1-file self-contained installer (`.run`)** — installs binary, desktop entry, icons, and skills to `~/.local` (supports `--prefix DIR`, `--system`, and `--uninstall`):
    ```sh
    chmod +x jinrai-v0.15.0-2026-12-19-linux-x86_64.run && ./jinrai-v0.15.0-2026-12-19-linux-x86_64.run
    ```
  - **Arch Linux / Omarchy (`.pkg.tar.zst`):** `sudo pacman -U jinrai-v0.15.0-2026-12-19-linux-x86_64.pkg.tar.zst`
  - **Debian / Ubuntu (`.deb`):** `sudo apt install ./jinrai-v0.15.0-2026-12-19-linux-x86_64.deb`
  - **Portable tarball (`.tar.gz`):** extract and run `./jinrai/install.sh` (or run `./jinrai/jinrai` directly).
- **macOS (Apple Silicon `arm64` & Intel `x86_64`, macOS 13+):**
  - Open `jinrai-v0.15.0-2026-12-19-macos-arm64.dmg` (or `-macos-x86_64.dmg`) and drag **Jinr.ai.app** into **Applications**.
  - *(Unsigned build: if macOS Gatekeeper prompts on first launch, run `xattr -dr com.apple.quarantine /Applications/Jinr.ai.app` or right-click → Open.)*
- **Windows (`x86_64`):**
  - Run `jinrai-v0.15.0-2026-12-19-windows-x86_64.msi` for a full Start Menu + Desktop install with uninstaller, or extract `jinrai-v0.15.0-2026-12-19-windows-x86_64.zip` to run portably.
- Verify downloads against `jinrai-v0.<phase>.<build>-<YYYY-MM-DD>-SHA256SUMS.txt`, and check your installed version anytime via `jinrai --version`, the `⚡ jinr.ai` hover tooltip, or the `Ctrl+/` Help modal header (`<build>` increments monotonically from `git rev-list --count HEAD` and never resets to `0`).

### Prerequisites (Building from Source)
- Rust toolchain (`stable`, edition 2024)
- A running [Ollama](https://ollama.com) instance (local or LAN)
- *(Optional)* A local/LAN [ComfyUI](https://github.com/comfyanonymous/ComfyUI) instance for image generation
- *(Optional)* Poppler (`pdftoppm` / `pdftotext`) for rasterized PDF page-image previews (pure-Rust PDF text extraction and PDF export work without it)

### Run from Source (Linux & macOS)
```sh
cargo run --release -p jinrai-app --bin jinrai
```

### Install Locally on Linux / Omarchy
Installs `~/.local/bin/jinrai`, the `Jinr.ai` desktop entry, hicolor PNG icons, and bundled skills:
```sh
cargo build --release -p jinrai-app --bin jinrai && ./packaging/linux/install-local.sh
```

### Build & Install on macOS (Apple Silicon & Intel, macOS 13+)
1. **Install macOS prerequisites:**
   ```sh
   xcode-select --install
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   brew install ollama
   # Optional: crisp PDF page-image previews (Finder-launched .app finds Homebrew automatically)
   brew install poppler
   ```
2. **Build the native Metal `.app` bundle & `.dmg` installer** (automatically builds a Retina `jinrai.icns` icon via `sips`/`iconutil` and bundles built-in skills inside `Jinr.ai.app/Contents/Resources/skills/`):
   ```sh
   ./packaging/macos/bundle-macos.sh
   ```
3. **Install into `/Applications`** (or open `target/release/bundle/jinrai-v0.15.0-2026-12-19-macos-arm64.dmg` and drag **Jinr.ai.app** to Applications):
   ```sh
   cp -R target/release/bundle/Jinr.ai.app /Applications/
   ```
   *(If macOS Gatekeeper warns on a locally built unsigned `.app`, clear the quarantine attribute with `xattr -dr com.apple.quarantine /Applications/Jinr.ai.app` or right-click → Open.)*
4. **Optional — install the offline English Dictionary & Thesaurus CLI pack on macOS** (or trigger it in-app on first `⌥+L` / Vim `K`):
   ```sh
   /Applications/Jinr.ai.app/Contents/MacOS/jinrai lexicon install --full
   ```

### Optional: Offline English Dictionary & Thesaurus (Linux / PATH)
Install the local `en-US` lexicon (or trigger it in-app the first time you press `Alt+L` / Vim `K`):
```sh
# Core pack: Open English WordNet + Moby Thesaurus II (~22 MB)
jinrai lexicon install

# Full pack: Core + streamed English Wiktionary (IPA, etymology & register tags, ~75 MB)
jinrai lexicon install --full
```

### Packaging & Cutting a GitHub Release
- **Linux self-contained `.run` / `.deb` / `.tar.gz`:** `./packaging/linux/package-linux.sh`
- **Arch Linux / Omarchy:** `packaging/arch/PKGBUILD`
- **macOS `.app` / `.dmg` / `.tar.gz`:** `./packaging/macos/bundle-macos.sh` (`packaging/macos/Info.plist`)
- **Windows `.msi` (WiX):** `packaging/windows/jinrai.wxs`
- **One-command local + GitHub Release (`jinrai-v0.<phase>.<build>-<YYYY-MM-DD>`):**
  ```sh
  # Auto-assigns <phase> (from PLAN.md), monotonic <build> (from git commit count, never 0),
  # and today's date; builds & installs locally, packages Linux/macOS installers, commits,
  # tags, and pushes to GitHub so Actions builds & publishes Linux, macOS (arm64 + x86_64),
  # and Windows (.msi + .zip):
  ./packaging/release.sh
  # Optional: stream GitHub Actions live until the release is published:
  ./packaging/release.sh --watch
  # Optional: local-only build & tag without pushing:
  ./packaging/release.sh --no-push
  ```
  You can also click **Run workflow** on the **CI & Cross-Platform Release** workflow in GitHub Actions (`bump: build` or `phase`).

### Running Tests
```sh
# Headless core tests (SQLite/FTS5, Ollama streaming, ComfyUI WS & patching, Online SSRF, Vim, Workspace jail)
cargo test -p jinrai-core

# Headless GPUI UI tests (keyboard shortcuts, pickers, global search, autoscroll, Vim, ComfyUI progress)
cargo test -p jinrai-app
```

---

## Architecture

Jinrai isolates all business logic in a zero-UI core crate so the engine remains 100% headless, unit-testable, and decoupled from the GPU presentation layer:

### Interaction State Machine, Trigger Contract & Unified Dataspace
*3-Region Orthogonal FSM (`OverlayState` + `PromptWorkbenchState` with `DraftStash` + independent `DocumentViewState`), deterministic Trigger Classifier, and unified `::` / `.` / `["..."]` Dataspace addressing ([vector SVG source](assets/diagrams/jinrai-fsm-architecture.svg)):*

<p align="center">
  <img src="assets/diagrams/jinrai-fsm-architecture.png" alt="Jinrai 3-Region Orthogonal FSM, Trigger Contract, and Unified Dataspace Architecture Diagram" width="100%" />
</p>

```text
jinrai/
├── crates/
│   ├── jinrai-core/   # Headless engine: SQLite WAL + FTS5 + per-provider model/availability cache,
│   │                  # Ollama + OpenAI/Anthropic/Gemini schema adapters, output normalizer & error UX,
│   │                  # ComfyUI ws/wss TLS WebSocket & workflow patching, SSRF-safe Online search,
│   │                  # Skills loader, Hunspell spellcheck, Modal Vim, Omarchy palette, Workspace + diffs
│   └── jinrai-app/    # Native GPUI + gpui-kit desktop shell (Linux Wayland/X11, macOS, Windows)
├── packaging/         # Arch/Omarchy PKGBUILD, Linux .desktop + install-local.sh, macOS bundle
├── assets/            # Banner, icons, screenshots, and architecture diagrams (assets/diagrams/)
└── skills/            # Bundled self-contained skills (web-search, image-search, comfyui, workspace)
```

---

## License

Jinrai is licensed under the [MIT License](LICENSE).

