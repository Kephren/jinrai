<p align="center">
  <img src="assets/jinrai-banner.png" alt="Jinr.ai — Thunderclap local AI workstation" width="100%" />
</p>

# Jinrai (`jinr.ai`)

> **迅雷 (*Jinrai*)** — *Thunderclap speed. Local-first, private, and built to fly.*  
> A native GPU-accelerated local-first AI workstation for **Ollama**, **Opt-In Cloud LLM Providers**, **Multi-Format Planning Workspaces**, **Zen Manuscript Writing**, **Interactive Spreadsheets & Charts**, and **Local/LAN/Remote ComfyUI Diffusion**, written in **Rust + GPUI**.

---

## Table of Contents

- [Why Jinrai?](#why-jinrai)
- [Quick Start (2-Minute First-Time Setup)](#quick-start-2-minute-first-time-setup)
- [Real-World Journeys & Showcase](#real-world-journeys--showcase)
  - [Dogfooding Hero — Designing & Rendering Its Own Logo](#dogfooding-hero--designing--rendering-its-own-logo)
  - [1. Core Setup, Privacy Gate & Human Provider Auth](#1-core-setup-privacy-gate--human-provider-auth)
  - [2. Project Planning, Workspaces, 2D Dataspace & Safety](#2-project-planning-workspaces-2d-dataspace--safety)
  - [3. Writing, Manuscripts, Lexicon & Zen Mode](#3-writing-manuscripts-lexicon--zen-mode)
  - [4. Visual Studio, Active Directive, Deck Collage & Timeline Queue](#4-visual-studio-active-directive-deck-collage--timeline-queue)
  - [5. Spreadsheets, Interactive GPU Charts, Mermaid & Publishing](#5-spreadsheets-interactive-gpu-charts-mermaid--publishing)
  - [6. Progressive In-App Guides & Conflict-Free Shortcuts](#6-progressive-in-app-guides--conflict-free-shortcuts)
- [How Jinrai Works — Architecture & Workflow Diagrams](#how-jinrai-works--architecture--workflow-diagrams)
- [Reference](#reference)
  - [Slash Commands](#slash-commands)
  - [Keyboard Shortcuts](#keyboard-shortcuts)
  - [Storage & Configuration](#storage--configuration)
- [Building & Installing](#building--installing)
- [Architecture](#architecture)
- [License](#license)

---

## Why Jinrai?

Jinrai is built for fast, hands-on-keyboard creative and analytical work—zero Electron bloat, sub-millisecond SQLite FTS5 search, seamless local-first privacy, and deep cohesion between chat, documents, spreadsheets, diagrams, and image generation.

- **Native Rust + GPUI Speed:** 60–120 fps GPU rendering, lazy Markdown/Raw/Image view caching, off-thread PDF/PPTX/DOCX/XLSX parsing, and disk-cached PNG thumbnails so large sessions never hitch.
- **Local-First by Default (Global `Online` Gate):** Everything stays on your machine—SQLite WAL + FTS5 for sessions, human-readable `config.toml`, mode-`0600` `secrets.toml` for API keys/OAuth tokens, and plain OS folders for workspaces (`<Documents>/jinrai/<session>/`) and renders (`<Pictures>/jinrai/<session>/`). The top-left **Global `Online`** toggle defaults to **Local Only** (loopback, LAN, `*.local`, and Tailscale `100.64.0.0/10` / `*.ts.net`) and blocks external hosts at the HTTP client layer until you explicitly confirm. Per-session **`Search`** (`Ctrl+Shift+W`) runs independently with SSRF guards.
- **Zero-Friction Cross-Platform Setup:** Fresh sessions work out of the box—saving or scaffolding lazily creates an OS-native workspace folder on demand, ComfyUI workflows import with one click (**Import…**), and the de-jargoned Providers modal guides you with **Paste** auto-trim, cross-provider key-mismatch detection, a 4-step visual preflight check, and confirmation-protected deletion.
- **One Cohesive Keyboard Language:** Unified 2D Dataspace navigation (`Alt+Arrows` / `⌘⌥Arrows`), live Pre-Send Intent Pill, Modal Vim with line numbers & `:` Ex commands, Fish-style ghost completions, offline Hunspell + Quiet Harper Grammar, `<1 ms` offline Dictionary/Thesaurus (`Alt+L` / Vim `K`), full-area pane expansion (`Alt+F`), and interactive `F1` Journey Guides (`Beginner → Intermediate → Advanced`).

---

## Quick Start (2-Minute First-Time Setup)

New to Jinrai? Follow these four steps to go from install to your first local or cloud chat, workspace document, and optional ComfyUI render:

### 1. Install & Launch
Download the installer for your OS from [GitHub Releases](https://github.com/Kephren/jinrai/releases) (or see [Building & Installing](#building--installing) below):
- **Linux:** Run the single-file `.run` installer, install `.pkg.tar.zst` (Arch/Omarchy) or `.deb` (Debian/Ubuntu), or extract `.tar.gz`.
- **macOS (Apple Silicon / Intel, macOS 13+):** Open the `.dmg`, drag **Jinr.ai.app** to **Applications**, and on first launch (unsigned build) run `xattr -dr com.apple.quarantine /Applications/Jinr.ai.app` (or right-click → Open). Allow the macOS Local Network prompt if you use LAN Ollama or ComfyUI.
- **Windows:** Run the `.msi` installer or extract the portable `.zip`.

### 2. Connect Your First AI Model *(Local, Cloud, or Both)*
Jinrai starts in **Local Only** mode by default (top-left **Global `Online`** switch is OFF) so nothing ever leaves your LAN until you opt in.

- **Path A — 100% Local / LAN *(Zero API Keys, Works Immediately)*:**
  1. Install and start [Ollama](https://ollama.com/download) (e.g., `ollama pull qwen3:8b`), or enable the local server in **LM Studio** (`:1234`), **llama-server** (`:8080`), **vLLM**, **Jan**, or **MLX**.
  2. In Jinrai, press **`F5`** (or click **Check Local Models** on the welcome card). For a server on another machine on your LAN/Tailscale network, open **Providers** (`Alt+A` / `⌘⌥A`) and click **Scan LAN** (100% offline) → **Add** or **Use URL**.
- **Path B — Cloud Providers *(OpenAI, Anthropic, Google Gemini, OpenRouter, Groq, Mistral, DeepSeek)*:**
  1. Toggle **Global `Online`** **ON** (top-left) and confirm the privacy prompt. *(Per-session **Search** `Ctrl+Shift+W` / `⌘⇧W` for `/search-web` and `/search-picture` is separate.)*
  2. Open **Providers** (`Alt+A` / `⌘⌥A`), pick a provider from **`+ Add Preset…`**, and click **Get Key** (or **Sign in with Browser** on OpenRouter).
  3. Click **Paste** (auto-trims whitespace/quotes and warns if a key belongs to another provider), adjust **Timeout** if you use slow links or long reasoning models (`Auto ✦`, presets, `Unlimited ∞`), and click **Test** → **Use in Session** → **Save**.

### 3. Optional Add-Ons *(30 Seconds Each)*
- **Documents & Workspaces:** Zero setup — every session automatically creates and attaches `<Documents>/jinrai/<session>/` (migrating cleanly on session rename), or press **`Alt+W` (`⌘⌥W`)** to attach any existing folder or recover files from **Workspace Trash** (`.jinrai-trash/`). Run `/new-file notes.md`, `/scaffold business`, or `/scaffold novel` anytime.
- **Studio (ComfyUI) Image Generation:** Open **Providers → Studio (ComfyUI)** (`Alt+G` / `⌘⌥G`), click **Scan LAN** or enter your ComfyUI URL, and set **Timeout** if needed. Eight sample **MOSS-Image** and **Qwen-Image** workflow templates (`moss-quality`, `moss-turbo`, `qwen-quality`, `qwen-turbo`, `qwen-edit-quality`, `qwen-edit-turbo`, `qwen-pose-quality`, and `qwen-pose-turbo` in `comfy-workflows/`) are pre-seeded automatically on first launch (or restore anytime with **`✦`** beside **Import…**), and you can click **Import…** to add any ComfyUI workflow exported via **File → Export (API)**. Swap the top bar with **`Alt+X` (`⌘⌥X`)** and render directly with **`Alt+Enter` (`⌥Enter`)**.
- **Offline Dictionary, Synonyms & Reverse Lookup:** Press **`Alt+L` (`⌘⌥L`)** inside the Prompt and click **Install Core Pack** (~22 MB one-time download; works completely offline afterward).

### 4. First 5 Shortcuts to Remember
| Action | Linux / Windows | macOS |
| --- | --- | --- |
| Send prompt / Commit edit | `Ctrl+Enter` | `⌘Enter` |
| Open cursor Command Popover | `/` or `Ctrl+K` | `/` or `⌘K` |
| Open interactive **Guides** & **Help** | `F1` (`Tab` switches tabs) | `F1` (`Tab` switches tabs) |
| Open **Shortcuts** cheatsheet | `Ctrl+/` | `⌘/` |
| Open **Providers** (Chat / Studio) | `Alt+A` / `Alt+G` | `⌘⌥A` / `⌘⌥G` |

---

## Real-World Journeys & Showcase

### Dogfooding Hero — Designing & Rendering Its Own Logo
*Jinrai's Planning Workspace (`design_concept.md`) paired side-by-side with LAN ComfyUI (`moss-quality`) to design and render the project's own README hero banner—featuring the Living Active Prompt strip, refreshed iconography, and inline turn actions:*

<p align="center">
  <img src="assets/screenshots/dogfooding-banner.png" alt="Jinrai dogfooding — ComfyUI rendering the Jinr.ai banner alongside design_concept.md" width="100%" />
</p>

---

### 1. Core Setup, Privacy Gate & Human Provider Auth
- **Local-Only Default & Muted Cloud Indicators:** Loopback, RFC1918 LAN, mDNS (`*.local`), and Tailscale (`*.ts.net`) work immediately. External cloud models and servers display a muted Globe icon until you unlock **Global `Online`** (top-left, with explicit privacy confirmation).
- **De-Jargoned Providers Modal (`Alt+A` Chat | `Alt+G` Studio (ComfyUI) | **Semantic**), Per-Provider Timeouts & Smart Local/LAN Discovery:** Reorder Chat (LLM) & Studio (ComfyUI) profiles (`↑`/`↓`), pin your **Default** (`★`), configure per-provider **Timeout** via a searchable preset dropdown (`Auto ✦`, `15s`–`30m` / `60s`–`1h`, `Unlimited ∞`, or custom seconds) + **`−`/`+`** steppers (never hidden behind Advanced), and pick from pre-configured **Local / LAN** presets (**Ollama** `:11434`, **llama.cpp / llama-server** `:8080`, **LM Studio** `:1234`, **vLLM** `:8000`, **Jan** `:1337`, **LocalAI** `:8080`, **KoboldCpp** `:5001`, **TabbyAPI / oobabooga** `:5000`, **SGLang** `:30000`, **MLX** `:8080`) or **Cloud** presets (**OpenAI**, **Anthropic**, **Google Gemini**, **OpenRouter**, **Groq**, **Mistral**, **DeepSeek**). Built-in **Local & LAN Discovery** automatically detects your local `/24` subnet, probes `localhost` on open, offers 1-click **Scan LAN** (100% offline) with server fingerprinting + **Add / Use URL**, and provides `localhost` / `LAN (<subnet>…)` host chips beside Base URL. Standard cloud presets hide fixed Protocol/URL/OAuth plumbing under `▸ Advanced settings`, offer 1-click **Get Key** / **Sign in with Browser** (localhost loopback OAuth PKCE), **Paste** with auto-trim & wrong-provider key detection (`sk-ant-`, `sk-or-v1-`, `AIza`, `gsk_`, `sk-proj-`), a **4-Step Connection Preflight** (*Network → Server → Credentials → Models*) with inline **Unlock Global Online & Test**, and confirmation-protected red **Delete**. The dedicated **`Semantic`** tab configures Jinr.ai's **100% offline, 0-VRAM pure-Rust CPU embedding engine** (`Fast` Model2Vec `potion-retrieval-32M`, `Hybrid Cascade`, and `Precision` Candle CPU `bge-small-en-v1.5`) with independent SQLite + RAM caches and zero Ollama VRAM switching.
- **Per-Provider Model Memory, Model-Aware Thinking & StreamGuard:** Each session independently remembers your last model per provider, automatically detects thinking capability per model (via Ollama `/api/show`, OpenRouter `supported_parameters`, and `llama-server` `/props`, turning Thinking OFF for non-thinking models while preserving manual per-session overrides on thinking models), hides retired/`limit: 0` cloud models per key, tunes per-model `Ctx` / `Temp` / `Rep` profiles, and guards against runaway thinking/repetition loops (`16k` ceiling) with zero-context recovery cards (`[↻ Retry]`, `[Thinking OFF]`, `[Retry on Local]`).
- **Ergonomic Desktop Polish:** Movable & 8-edge resizable modals (double-click title bar or edge to reset), always-visible scrollbars across every scrollable pane and modal, structured bordered-checkbox **Skills Manager (`Alt+K`)** with live active counts, and local `YYYY-MM-DD HH:MM` timestamps + **`Relevance` / `Newest`** sorting across Global Search (`Ctrl+Shift+F`), Results, and Timeline.

<p align="center">
  <img src="assets/screenshots/providers-online.png" alt="Jinrai Unified Providers and Credentials modal on Google Gemini with Local-Only privacy gate" width="100%" />
</p>

---

### 2. Project Planning, Workspaces, 2D Dataspace & Safety
- **Automatic Per-Session Workspaces, Recoverable Workspace Trash & Document Context Menu:** Every session automatically creates and attaches `<Documents>/jinrai/<session>/` (migrating cleanly on session rename while preserving custom attached folders). Right-click anywhere inside an open **Document** (or any file row in `Alt+W`) for categorized actions (**`Edit in Prompt`**, **`View Raw Source`**, **`Zen Writing Mode`**, **Context** `Pin` / `Tag`, **History** `Backup History` / `Undo`, **File** `Open Externally` / `Copy`, and recoverable **`Move to Trash`** into `.jinrai-trash/` with a full Trash view + Restore / Empty Trash in `Alt+W`). Read & write `.md`, `.txt`, `.csv`, `.tsv`, `.xlsx`, `.json`, `.yaml`, `.toml`, and `.xml`, and read/query `.docx`, `.odt`, `.pdf`, `.html`, `.pptx`, and `.odp` offline with budgeted page/slide/section LLM slicing (plus 1-click **Edit as `.md` copy** for Word/ODT). Broken JSON/YAML/TOML/XML and CSV/TSV files open directly into raw edit mode at the syntax error line on click or double-click, and double-clicking the Document header/breadcrumb empty strip, empty tail, or **`Shift + Double-click`** always yanks the full file into Prompt.
- **Unified `/` + `Ctrl+K` Cursor Command Popover, Docked `/cmd` Function Header & Vim `:` Completion:** Press `/` (at whitespace boundaries) or **`Ctrl+K`** (`⌘K`) anywhere in Prompt—or run `:cmd` with **`Tab`/`Shift+Tab`** autocomplete in Prompt Vim—to launch the cursor-anchored Command Popover and hand off cleanly to a docked lowercase `/kebab-case` horizontal function bar inside the top border of Prompt (0 px layout shift, arrowless parameter dropdowns, 2-row `image:` picker with thumbnails + filenames, automatic collapse of skipped `✦` defaults, and clean unquoted plain-text prose below). Clicking **`[✎ Edit]`**, **`[◈ Re-render]`** (inheriting your current top-row settings), **`Ctrl+R`** history commands, **`F1 → Commands`**, **`F1 → Guides`**, or lint pills all enter command mode cleanly, while **`Ctrl+Space`** remains dedicated strictly to text, spelling, grammar, document, and image autocomplete. Assistants can also emit protocol-level JSON Schema structured outputs and Rust-validated ```` ```jinrai-action ```` blocks—read-only view commands auto-run while file-writing commands surface in a 1-click confirmation bar.
- **Collapsible Edit Snippets, Pretty Color-Coded Data & Protected `.xlsx` Patching:** `jinrai-table`, `jinrai-splice`, and `jinrai-file` edit blocks in Results and `Alt+I` start **collapsed** as a compact 1-line summary toggle (`[+ Table Patch · budget.xlsx (Projections) · set B6 = 69502]`) and expand on click into **pretty-formatted, Tree-Sitter color-coded** `json`/`yaml`/`toml`/`xml`/`markdown` blocks, matched by token-level syntax highlighting in the Document structured viewer. Binary `.xlsx` workbooks are hard-protected from plain-text overwrites with strict slice-only LLM context, self-healing chat history, and automatic 1-shot missing-patch Validator Repair (`Alt+Y` approve / `Alt+Shift+Y` approve all / `Alt+N` reject).
- **Zero-LLM Natural-Language Rollback, Time-Travel Backups (`/history`) & Scoped Global Search (`Ctrl+Shift+F`):** Every write keeps up to 30 integrity-verified snapshots in `.jinrai-backups/` (including `.xlsx` workbooks) with colored diffs and undoable `Pre-Restore` snapshots. Type natural rollback commands (`roll back budget.xlsx`, `undo the last edit`, `revert notes.md`) to restore directly in Rust with **0 LLM tokens**, or use 1-click **`Restore Last Backup`**, **`Browse History…`**, and **`Smart Fix`** buttons on broken-file banners. `Ctrl+Shift+F` features clickable & `Tab`/`Shift+Tab`-navigable **`All` | `Guides` | `Workspace` | `Sessions` | `Meta`** scope filter tabs with live match counts, exact filename/heading/session-name ranking boosts, optional inline prefixes (`ws:`, `concept:`, `meaning:`, `chat:`, `meta:`, `guide:`), **`Relevance` / `Newest`** sort, 1-click **Pin** to the Context Pin Tray (`/pin`), and optional **Workspace (By Meaning)** concept search (opt-in via `Alt+A` → **Semantic Search (Offline CPU · 0 MB VRAM)**—pure-Rust `Model2Vec` + `Candle` CPU with Hybrid Cascade reranking, independent SQLite + RAM caches, and zero Ollama/cloud dependency).

<p align="center">
  <img src="assets/screenshots/workspace-vim.png" alt="Jinrai Planning Workspace, collapsible thinking, live Intent Pill, and Modal Vim with line numbers" width="100%" />
</p>

<p align="center">
  <img src="assets/screenshots/structured-dataspace.png" alt="Jinrai Structured JSON viewer with line numbers, Valid JSON badge, Dataspace Breadcrumb, and surgical splice" width="100%" />
</p>

<p align="center">
  <img src="assets/screenshots/global-search.png" alt="Jinrai Instant Global FTS5 Search across Workspace files, Sessions, and App Guides" width="100%" />
</p>

---

### 3. Writing, Manuscripts, Lexicon & Zen Mode
- **Focus / Zen Writing Mode (`Ctrl+Alt+Z` / `F11`):** Collapses chrome into a centered book-width writing canvas with a live side-by-side **Preview or Reference Document** (`Alt+D` / `Alt+Shift+P`), docked **Writing Companion** (`Alt+I` — Assistant, Word-Web, Spark), word-level cherry-pickable **Editorial Redlines** (`Alt+Y` / `Alt+Shift+Y`) for both workspace files and scratchpads (including highlighted selections), and `Ctrl+S` save in place.
- **Prompt-Aware `Alt+I` Commands & Per-Change Cherry-Pick Review:** `Alt+I` automatically detects what you are working on (**Selection → Prompt Draft → Active Document**) with a clickable **Target** pill to flip scope anytime. Running `/proofread`, `/grammar`, `/radar`, or rewrite instructions (*"tighten this"*, *"reword"*) runs silently without cluttering Session chat—in Normal Mode, suggested prompt or document revisions open an interactive **Per-Change Cherry-Pick** review in the **Document** panel (`✓`/`×` per change, **`All`/`None`** bulk toggles, **`Apply (N/M)`** / `Alt+Y`, live materialized preview, and Reject `Alt+N`), updating your Prompt in place without touching disk; in Zen Mode, they open inline **Editorial Redlines**.
- **Manuscript Engine (`/scaffold novel` | `/scaffold story`):** Creates plain-Markdown `bible/`, `outline/`, and `chapters/` with automatic KV-cache-ordered Context Packs, book/session word counters, zero-token **Prose Radar** (`/radar`), rolling chapter summaries (`/summarize`), and cross-book continuity lookup (`/continuity <term>`).
- **Offline Lexicon + Reverse Dictionary (`Alt+L` / Vim `K`), Scoped/Project Dictionaries, Triage Walk Bar (`F8`) & Pre-Flight Checklist (`/preflight`):**
  - **Offline Lexicon & 3-Tier Reverse Dictionary:** Instant `<1 ms` local WordNet + Moby (+ optional Wiktionary) lookup with 4 register lenses (`Alt+R`: `Prose`, `Ideation`, `Literary`, `Technical`), `Ctrl+E` full definitions, synonym hopping, 2D **Word-Web**, and **Reverse Dictionary Lookup**—type a description like `the sound a frog makes` for live `<5 ms` offline FTS5 matches, opt into **Tier 3 Offline CPU Meaning Search** (`Alt+A` → **Semantic Search** tab, 0 MB VRAM pure-Rust `Model2Vec` / `Hybrid Cascade` / `Candle CPU`) for metaphorical/feeling descriptions (*"bittersweet ache of missing home"* → `nostalgia` with a **`Meaning`** badge, insertable via keyboard `Enter`), or press **`Alt+Enter`** for **`Smart Lookup`** (`Smart ✓`).
  - **Scoped & Auto-Harvested Project Dictionaries + Format-Aware Smart-Skip:** Keeps **Global** (`<config>/dictionary.txt`), **Project** (`<workspace>/.jinrai/dictionary.txt`), and **Session Ignore** cleanly separated (available in right-click spelling menus, `Ctrl+Space` Quick-Fix, and Triage). Automatically harvests character names, places, and glossary terms from `characters.md`, `glossary.md`, `story-bible/`, `bible/`, and Markdown headings—accepting exact terms everywhere and catching near-miss **Project Typos** (*"Did you mean `Kaelith` from `characters.md`?"*). Strictly skips code fences, inline code, URLs, `@file::node` addresses, YAML/JSON/TOML keys, XML tags, and Excel `=FORMULA`s while checking prose and catching broken internal `#heading` links and unclosed `**bold`.
  - **Persistent Interactive Hover Cards, Live `style-guide.md` Rules, Acronym & Clarity Checkers, Triage Walk Bar (`F8`) & `/preflight`:** Hovering over any spelling typo (red underline) or grammar/style note (amber/blue underline) opens a persistent, interactive card with vertically stacked, high-contrast suggestion rows that stays open as you move your pointer onto it—offering 1-click **Apply**, **`+ Project Dict`**, **`+ Global Dict`**, **`Ignore`**, **`Lexicon`**, and **`Mute Rule`** actions right in place. Enforces `style-guide.md` banned/avoid words and Third-Person POV drift (skipping dialogue quotes), flags undefined first-use acronyms and 32 bureaucratic phrases (`utilize` → `use`, `make a decision` → `decide`), and joins quiet Harper grammar (`Alt+Shift+G`), Consistency, Confusables, Inline Echoes, Voice Fingerprint, and Backspace-undoable Safe Auto-Correct. Press **`F8`** to enter focused **Triage Mode** (`1–3` fix, `d` Project Dict, `D` Global, `i` Session Ignore, `r` Mute, `l` Lexicon, `a` Smart Rewrite, `n`/`p` step, `e`/`Esc` back to typing), or run **`/preflight`** (or click the ShieldCheck button) for an instant 0-tk **Pre-Flight Proofread Checklist** with clickable line jumps. Also includes offline **Spark** constraints and `/diverge` & `/storyboard` ideation.

<p align="center">
  <img src="assets/screenshots/zen-mode.png" alt="Jinrai Focus Zen Writing Mode with side-by-side Preview, Chapter 1 draft, and live Prose Radar in Writing Companion" width="100%" />
</p>

---

### 4. Visual Studio, Active Directive, Deck Collage & Timeline Queue
- **Deterministic Turn Router (`TurnRoute`), Layer 3 Image Resolution, 5-Mode Top Bar (`Alt+X`) & Studio (ComfyUI):** Fresh sessions start with Diffusion enabled (`Ctrl+Shift+G` toggles per session). Cycle the unified far-left top bar through **Chat → Create → Edit → Pose → Upscale** (`Alt+X`) with dedicated **Studio (ComfyUI)** Providers tabs (`Alt+G`) for **Create**, **Edit** (`qwen-edit-quality`, `qwen-edit-turbo`), **Pose** (subject-agnostic `qwen-pose-quality` & `qwen-pose-turbo` — write `SUBJECT` in ALL CAPS where the reference belongs, auto-prepended if omitted, strictly **one-shot** so later plain chat is never hijacked), and **Upscale** (`seedvr2-upscale`, `hybrid-upscale`). A pure 5-tier **TurnRoute** engine powers both the pre-send Intent Pill / Send button and execution with live routing trace tooltips, paired with zero-sigil **Layer 3 natural-language image resolution** (human 2–3 word slugs, `Active` / `A` / `B` / `Favorite`, `HH:MM` timestamps, workflow recency, and strict tie-guarding). A 0-ms offline **ComfyUI Image-Prompt Linter** tailored to **Qwen-Image**, **MOSS-Image**, **Pose**, and generic workflows underlines craft issues in both plain Prompt and command mode with **Hover**, **`Ctrl+Space`**, and **`F8` Triage** quick-fixes (plus an amber **`⚠ N`** pill on LLM-generated ```` ```prompt ```` cards).
- **Hybrid Multimodal Vision Input & 256K Context (`Ctrl+V` Paste, Mode-Aware Drop & 1-Click Vision Actions):** Attach up to 4 images across **Ollama**, **OpenAI-Compatible**, **Anthropic**, and **Google Gemini** via clipboard paste (`Ctrl+V` / `⌘V`), drag-and-drop, Prompt rail attach, Active Image `👁`, Lightbox `👁`, or right-click **Vision → Attach to Prompt** — with live `/api/show` vision detection, auto-`1536px` downscaling, 2-turn vision history pruning, persisted SQLite + clickable Results thumbnails, and up to **`256k`** context. Run 1-click **`/describe`**, **`/critique`**, **`/reverse-prompt`** (auto-syncing straight to the **Active Directive**), **`/compare`** (or 1-click **`👁` Compare A & B** in Deck Compare with parameter diffs), and **1-click flips** between Vision chat, Studio Edit, and Studio Pose.
- **Aligned `Active` / `Pinned` / `Attached` Rows, Single-Home Directive Control & Top-Row Re-Render:** Every `/draft-prompt`, `/draw-image`, manual `Alt+Enter` / `/create-image` render, or Prompt-bar **`Compass`** click updates the session's persisted **Active Directive** row above Prompt alongside the aligned **Active Image** and **Vision** rows (each with aligned leading heading icons, thumbnails right before filenames, and a separated far-right `×` close button), automatic 3-back context folding, and **`[◈ Re-render]`** priming command mode using your **current top-row settings**.
- **Collage Layout (`Alt+Shift+D`), Fluid Full-Res Compare & Inspect, Categorized Image Menu & Lightbox:** Cycle **Gallery** (with multi-file **Import** & drag-and-drop), **Inspect** (fluid full-resolution viewport scaling, wheel zoom `1×–8×`, pan, `Frame` Fit), **A/B Compare** (fluid side-by-side scaling, parameter diff, and 1-click **`👁` Vision Compare**), **Matrix** sweeps, **Word-Web**, and **Spark** (`Alt+Shift+[/]`). Double-click any image anywhere (including **`/search-picture`** inline cached Wikimedia thumbnails!) for the zoom/pan **Lightbox** (`Esc` closes); right-click for the Style #1 categorized menu (**Studio**: `Re-render`, `Edit Image`, `Pose Subject`, `Upscale` with live top-row workflow hints; **Vision**: `Attach to Prompt`, `Describe`, `Critique`, `Reverse-Prompt`; **Compare**; **File**; and recoverable **`Move to Trash`**).
- **Non-Blocking FIFO Render Queue, Foldable Timeline Strip (`Ctrl+Shift+B`) & Confirmed Forking:** Queue additional renders while ComfyUI is busy (`Alt+Enter` previews **Queue Comfy**), manage waiting jobs (**Bump**, **Drop**, **Pause/Resume**, **Skip Current**), and scrub **Past Milestones** (`Prompts`, `Renders`, `Files`) → **NOW** → **Up Next** along the bottom filmstrip. Clicking a milestone jumps straight to that turn, render, or backup diff without touching your Prompt draft; right-clicking offers **Restore Settings**, **Re-render (Keep Original)** (priming command mode), or confirmation-protected **Fork Session from Here**.

<p align="center">
  <img src="assets/screenshots/collage-deck.png" alt="Jinrai Collage layout with ComfyUI Alt+X config bar, Deck Gallery, inline renders, and Living Active Prompt strip" width="100%" />
</p>

<p align="center">
  <img src="assets/screenshots/timeline-queue.png" alt="Jinrai Foldable Horizontal Timeline and Queue strip showing Past Milestones and NOW playhead" width="100%" />
</p>

---

### 5. Spreadsheets, Interactive GPU Charts, Mermaid & Publishing
- **Pure-Rust Table Engine (`.csv`, `.tsv`, `.xlsx` Read & Write; `.xls`/`.ods` Read-Only):** Tight `nowrap` windowed preview with clickable column sorting, non-destructive `/filter` queries (`price > 20 region=west`), live column summary stats (`count / sum / avg / min / max`), and keyboard-driven **Prompt Table Editor** (`Alt+E`) with cross-sheet Excel formulas (`=SUMIF`, `=IF`, `=IFERROR`), universal delimited paste (`Ctrl+V`), multi-step undo (`Ctrl+Z`), and `Alt+I` live-grid assistant queries.
- **Interactive GPU Charts (`/chart`) & Inline Mermaid Diagrams:** Plot `Bar`, `Line`, `Area`, `Pie`, and `Scatter` charts right inside Document with hover tooltips, SVG save, and `+ Board` pinning—and render fenced ```` ```mermaid ```` (`flowchart`, `sequenceDiagram`, `stateDiagram-v2`, `pie`, `mindmap`) and ```` ```chart ```` blocks inline with theme-matched typography in both Results and Document.
- **Offline Publishing (`/export <docx|pdf|html|md>`):** Generate Word `.docx`, print-ready multi-page PDFs (Cover Page + TOC + financial tables or serif Manuscript submission format), standalone single-file HTML (with vector `<svg>` diagrams and base64 images), Excel `.xlsx`, or CSV in `<15 ms`—and preview exports right inside Jinrai.

<p align="center">
  <img src="assets/screenshots/table-engine.png" alt="Jinrai CSV and Excel Table Engine with live Column Summary Bar and Copy CSV Results table" width="100%" />
</p>

<p align="center">
  <img src="assets/screenshots/charts-mermaid.png" alt="Jinrai Interactive GPU Table Bar Chart alongside inline Mermaid Flowchart rendering" width="100%" />
</p>

---

### 6. Progressive In-App Guides & Conflict-Free Shortcuts
- **6-Tab `F1` Help Hub (`Tab` / `Shift+Tab` cycles, `Esc` closes):** Switch effortlessly between **Shortcuts**, **Prompt Vim**, **Lexicon**, **Commands** (searchable slash-command reference with category chips & 1-click multiline Yank examples, also via `?` in `/` popup or `/commands`), **Guides**, and **What's New** (searchable release changelog).
- **Journey-Organized Guides (`F1 → Guides` & `/guide`):** Filter 23 interactive playbooks (starting with **First-Time Setup**) across **Core**, **Planning**, **Writing**, **Visual**, and **Data**, ordered cleanly **Beginner → Intermediate → Advanced** with live zero-drift typed command signatures & examples synced straight from `COMMAND_SCHEMAS`, `Next →` hints, platform-native shortcut badges, and 1-click **Yank** / **Open** buttons.

<p align="center">
  <img src="assets/screenshots/guides-journeys.png" alt="Jinrai F1 Workflow Guides organized by Journey pills and Beginner Intermediate Advanced maturity badges" width="100%" />
</p>

<p align="center">
  <img src="assets/screenshots/shortcuts-cheatsheet.png" alt="Jinrai searchable Keyboard Shortcuts cheatsheet modal with 1.0 build badge" width="100%" />
</p>

---

## How Jinrai Works — Architecture & Workflow Diagrams

### 1. Local-First Privacy Gate & Hybrid Provider Routing
*Local/LAN/Tailscale allowed by default, opt-in cloud providers with 4-step preflight, `0600` credential isolation, StreamGuard, and independent SSRF-guarded search ([vector SVG](assets/diagrams/jinrai-privacy-routing.svg)):*

<p align="center">
  <img src="assets/diagrams/jinrai-privacy-routing.png" alt="Jinrai Local-First Privacy Gate and Hybrid Provider Routing Diagram" width="100%" />
</p>

### 2. Safe Document Editing, Output Normalizer & 1-Shot Validator Repair
*Budgeted context slicing, cross-LLM output normalization, local Rust validation, Approval Diff Queue, Time-Travel Backup History, and zero-auto-spend cloud repair ([vector SVG](assets/diagrams/jinrai-safe-editing-pipeline.svg)):*

<p align="center">
  <img src="assets/diagrams/jinrai-safe-editing-pipeline.png" alt="Jinrai Safe Document Editing, Output Normalizer, and 1-Shot Validator Repair Pipeline" width="100%" />
</p>

### 3. 2D Multidimensional Dataspace Navigation (`Alt+Arrows` / `⌘⌥Arrows`)
*One `file::path.sub[idx]` grammar and one 2D keyboard compass across Markdown, CSV/Excel, JSON/YAML/TOML, XML, Word/ODT, PDF/HTML, and Slide Decks ([vector SVG](assets/diagrams/jinrai-dataspace-2d-nav.svg)):*

<p align="center">
  <img src="assets/diagrams/jinrai-dataspace-2d-nav.png" alt="Jinrai 2D Multidimensional Dataspace Navigation Cheat Card" width="100%" />
</p>

### 4. Active Directive, ComfyUI FIFO Queue, Deck Collage & Timeline
*Active Directive with 3-back folding, `Alt+X` bar swap, dual-layer Negative Prompts (`Alt+Shift+N`), background FIFO queue, Foldable Timeline (`Ctrl+Shift+B`), and Deck Collage ([vector SVG](assets/diagrams/jinrai-comfyui-workflow.svg)):*

<p align="center">
  <img src="assets/diagrams/jinrai-comfyui-workflow.png" alt="Jinrai Active Image Prompt, ComfyUI Queue, Deck Collage, and Timeline Workflow" width="100%" />
</p>

### 5. Orthogonal 3-Region FSM, `ActivePopover` Router & Trigger Contract
*Single-owner `ActivePopover` event isolation, deterministic trigger classification, non-disruptive `DraftStash`, and orthogonal Document/Deck/Timeline panes ([vector SVG](assets/diagrams/jinrai-fsm-architecture.svg)):*

<p align="center">
  <img src="assets/diagrams/jinrai-fsm-architecture.png" alt="Jinrai Orthogonal FSM, ActivePopover Router, and Unified Dataspace Architecture Diagram" width="100%" />
</p>

---

## Reference

### Slash Commands

Type `/` in Prompt (or `Alt+I` Smart Command Popup) for categorized live autocomplete — or press `F1 → Commands` (`/commands`) for searchable multiline examples *(all 42 primary commands below; retired legacy names like `/unpin`, `/undo-edit`, `/validate`, `/workflow`, `/collage`, `/ws`, `/copy`, `/read`, `/vim`, `/spell`, `/font`, `/commands`, `/help`, and `/manuscript` continue working as silent aliases)*:

| Category | Command | Description |
| --- | --- | --- |
| **Studio** | `/render [opts]` | Re-render latest prompt card or Active Image in active ComfyUI mode (`2mp`, `16:9`, `x4`, workflow) |
| **Studio** | `/create-image [opts] ↵ <prompt>` | Send exact literal prompt on Line 2+ directly to ComfyUI (skips LLM; queues if busy) |
| **Studio** | `/edit-image [wf] [mp] [batch] ↵ <edit>` | Edit the Active Image in ComfyUI using your edit instruction on Line 2+ |
| **Studio** | `/pose-image [wf] [ar] [mp] [batch] ↵ <prompt>` | Re-pose the Active / staged subject image(s) using `{SUBJECT}` in your Line 2+ prompt |
| **Studio** | `/upscale-image [wf] [scale]` | Upscale the Active Image in ComfyUI (optional workflow & `1.5x`–`4x` scale) |
| **Studio** | `/draw-image [opts] ↵ <idea>` | Craft an optimized prompt and render an image once in ComfyUI |
| **Studio** | `/draft-prompt [opts] ↵ <idea>` | Draft or refine an image prompt without rendering (ComfyUI locked off) |
| **Vision** | `/describe [focus]` | Describe attached Vision image(s) (or Active Image) in detail / verbatim OCR |
| **Vision** | `/critique [focus]` | Critique attached Vision image(s) (or Active Image) for flaws & concrete edit fixes |
| **Vision** | `/reverse-prompt [target] [notes]` | Reverse-engineer a ready-to-render prompt (`qwen\|moss\|flux\|sdxl\|general`) → auto-syncs to Active Directive |
| **Vision** | `/compare [focus]` | Compare Deck A/B images (or 2+ attached Vision images) side-by-side with parameter diffs |
| **Web** | `/search-web <query>` | Search the live web & read pages (SSRF-guarded; never renders images) |
| **Web** | `/search-picture <query>` | Look up real free-license photos on Wikipedia/Wikimedia Commons with inline cached thumbnails |
| **Workspace** | `/write-file <change>` | Propose an assisted edit/update to the active Workspace document (opens approval diff) |
| **Workspace** | `/new-file <f1> [f2 ...]` | Create one or more empty Workspace files (auto-creates session workspace if needed) |
| **Workspace** | `/scaffold <story\|business\|novel>` | Scaffold a structured project workspace (auto-creates session folder if needed) |
| **Workspace** | `/edit-file <file\|address>` | Open a Workspace file, table grid, or node directly in the local Prompt editor (0 tokens) |
| **Workspace** | `/save-file <file.md>` | Save the latest reply straight to a Workspace file |
| **Workspace** | `/open-file <file>` | Open a Workspace document in your external default OS application |
| **Workspace** | `/pin [target\|off\|clear]` | Pin a file/node to the Context Pin Tray, unpin one, or clear all pins |
| **Workspace** | `/history [undo]` | Browse `.jinrai-backups/` file snapshots with colored diffs or revert the latest file edit |
| **Workspace** | `/export <docx\|pdf\|html\|md> [preset] [out]` | Export active doc or entire project (`all`) to Word, PDF, HTML, or Markdown |
| **Dataspace** | `/go <address>` | Jump Document to any `file::path`, `section`, `paragraph`, `sentence`, `word`, `column`, `row`, `cell`, `page`, `slide`, or `L42` |
| **Dataspace** | `/yank <address>` | Jump to any Dataspace address or range (`paragraph[1..3]`, `row[2..5]`, `column[1..3]`) AND yank it into Prompt |
| **Dataspace** | `/format [check]` | Pretty-format or validate the active JSON, YAML, TOML, or XML file |
| **Tables** | `/table [subcmd]` | Inspect/configure active CSV/Excel table (`delim`, `header`, `quotes`, `sheet`, `export`) |
| **Tables** | `/chart [type] [x] [y]` | Render interactive GPU / SVG chart (`bar`, `line`, `area`, `pie`, `scatter`) |
| **Tables** | `/filter <query\|clear>` | Filter active table rows non-destructively (e.g., `price > 20 region=west`) |
| **Creative** | `/deck [view\|matrix ...]` | Switch Deck view (`gallery`, `inspect`, `compare`, `matrix`, `web`, `spark`, `trash`) |
| **Creative** | `/diverge [--story\|--visual\|--product] <idea>` | Generate 4 contrasting creative lenses with Yank, Branch & `+ Board` actions |
| **Creative** | `/spark [category]` | Roll offline creative spark cards (`constraint`, `visual`, `story`, `palette`, `all`) |
| **Creative** | `/storyboard [--go] <concept>` | Draft a 3-frame visual storyboard (pass `--go` to auto-render all 3 frames) |
| **Creative** | `/moodboard [open\|add\|palette\|pin]` | Open or append notes, color palettes, and renders to `moodboard.md` |
| **Writing** | `/radar` | Instant zero-token Prose Radar (echoes, filter words, `-ly` adverbs, cadence, banned words) |
| **Writing** | `/summarize` | Summarize active chapter into `outline/summaries.md` for rolling KV-cache context |
| **Writing** | `/continuity <term>` | Search every mention of a character, place, or item across `bible/`, `outline/`, and `chapters/` |
| **Writing** | `/grammar [doc\|light\|standard\|strict\|off\|--ai]` | Run offline Harper grammar check or change strictness profile |
| **Writing** | `/proofread [focus]` | Voice-preserving editorial review of active Prompt, selection, or open doc (per-change cherry-pick / redlines) |
| **Writing** | `/preflight` | Instant 0-tk Pre-Flight Proofread Checklist (typos, grammar, Comfy lint, acronyms, clarity, echoes, style-guide, structure) |
| **App** | `/compact` | Compact older context messages into a summary (`Ctrl+Shift+K`) |
| **App** | `/zen` | Toggle distraction-free Focus / Zen Writing Mode (`Ctrl+Alt+Z` / `F11`) |
| **App** | `/guide [--fast] [question]` | Ask Jinrai how to use any feature or browse interactive Journey Guides |

---

### Keyboard Shortcuts

Jinrai uses a conflict-free **4-rule layout** — press `F1` or `Ctrl+/` (`⌘/` on macOS) anytime for platform-native badges, and **click any shortcut pill across `Shortcuts`, `Prompt Vim`, or `Lexicon` (including Deck, Lightbox & Spark) to rebind it live** (saved automatically under `[keybindings]` in `config.toml`, with scope-aware `⚠` conflict detection, 1-click **Swap / Rebind / Undo**, per-row `↺` reset, `Backspace` reset, per-tab **Reset `<Tab>`**, and **Reset All**):

- **`Ctrl` (`⌘` on macOS)** — Prompt, Search, Panels & App basics
- **`Ctrl+Shift` (`⌘⇧` on macOS)** — View/AI Toggles, Sessions & Latest-Result actions (`⌃⇧D` Document panel, `⌃⇧V` Vim mode, `⌃⇧P`/`⌃⇧N` Prompt history on macOS to stay 100% clear of macOS Dock & Rectangle's Default `⌃⌥` bindings)
- **`Alt` (`⌘⌥` on macOS)** — Model Bar, ComfyUI, Modals, Workspace & 2D Dataspace (`Alt+Shift` / `⌘⌥⇧` resets to Auto or secondary action; `⌥Enter` / `⌥⇧Enter` for ComfyUI on macOS)
- **Home-row Vim/Linux (`⌃` on macOS too)** — `Ctrl+J`/`Ctrl+K` in all popups & pickers, `Ctrl+[` = `Esc`, `Ctrl+W`/`Ctrl+U`/`Ctrl+R`/`Ctrl+Space` stay on `Ctrl` everywhere

#### Prompt, Send, Focus & App
| Shortcut | Action |
| --- | --- |
| `Ctrl+Enter` | Send prompt / Commit doc or table / Update entry |
| `Ctrl+Shift+Enter` | Direct web search + Smart summary (when session `Search` is ON) |
| `Alt+Enter` | Direct ComfyUI render or queue (hold `Alt` to preview live; skips LLM) |
| `Alt+Shift+Enter` | Render latest snippet in ComfyUI (`/render`) |
| `Ctrl+.` | Stop streaming generation or interrupt ComfyUI |
| `Esc` / `Ctrl+[` | Close overlay / Vim Normal / stop active job |
| `Ctrl+L` | Clear prompt (press twice to restore; `:q!` in file editor) |
| `Ctrl+W` / `Ctrl+U` | Delete previous word / delete to start of line (Insert mode) |
| `Ctrl+R` | Reverse prompt history (Insert • macOS: `⌘R`) / Redo (Vim Normal) |
| `Ctrl+↑` / `Ctrl+↓` | Recall previous / next prompt in session history (macOS: `⌃⇧P` / `⌃⇧N`) |
| `Ctrl+Space` | Text, spelling, grammar, workspace doc & session image completions (never opens commands; macOS: `⌘⇧Space` / `⌃Space`) |
| `F8` / `Shift+F8` | Open Triage Walk Bar & step next / previous Spelling or Grammar note |
| `Ctrl+K` / `/` | Open cursor Command Popover in Prompt (in active popups, `Ctrl+J`/`Ctrl+K` steps next/prev) |
| `Tab` / `→` | Accept Fish ghost, slash, or completion (`Tab`/`Shift+Tab` cycles Global Search scope tabs) |
| `Ctrl+Z` | Undo in Prompt / input (macOS: `⌘Z`) |
| `Ctrl+Shift+Z` / `Ctrl+Y` | Redo in Prompt / input (macOS: `⌘⇧Z`) |
| `Ctrl+V` / `Ctrl+Shift+V` | Paste text or screenshot/image into Prompt for Vision chat (macOS: `⌘V`) |
| `Ctrl+Tab` / `F6` | Jump focus out of Prompt & cycle UI regions (`Tab`/`Space` walks & activates controls) |
| `Ctrl+Alt+Z` / `F11` | Toggle Focus / Zen Writing Mode (macOS: `⌘⌥Z`) |
| `Ctrl+S` | Save active Workspace file or yanked snippet in place (`:w`) |
| `Ctrl+=` / `-` / `0` | Zoom UI & editor font in / out / reset |
| `F1` / `Ctrl+/` | Open Help (`Tab` / `Shift+Tab` switches tabs) / Shortcuts cheatsheet |
| `Ctrl+Q` | Quit Jinr.ai |

#### Toggles, Sessions, Search & Timeline
| Shortcut | Action |
| --- | --- |
| `Ctrl+Shift+R` | Toggle Rich (Formatted / Grid / Structured) vs Raw view |
| `Ctrl+Shift+H` | Toggle Brief mode (collapse thinking traces) |
| `Ctrl+Shift+I` | Toggle inline Images |
| `Ctrl+Shift+T` | Toggle Thinking mode |
| `Ctrl+Shift+G` | Toggle Diffusion / ComfyUI |
| `Ctrl+Shift+W` | Toggle per-session `Search` (`/search-web` & `/search-picture`; independent of Global Online) |
| `Ctrl+Shift+L` | Toggle Dark / Light theme |
| `Ctrl+Shift+E` | Edit last user entry in place |
| `Ctrl+Shift+C` / `Ctrl+Shift+Y` | Copy selection (or latest reply) / Yank latest snippet or reply into Prompt |
| `Ctrl+Shift+↓` | Jump Results to bottom & resume autoscroll |
| `Ctrl+Shift+K` | Compact older context into summary (`/compact`) |
| `Ctrl+B` / `Ctrl+Shift+B` | Toggle Sessions sidebar / Toggle bottom Timeline & Queue strip |
| `Alt+S` | Open Session picker dropdown |
| `Ctrl+F` / `Ctrl+Shift+F` | Find in Results (`.*` regex, `Aa` case) / Global FTS5 Search |
| `Ctrl+Shift+N` / `D` / `BkSp` | New / Duplicate / Delete active session (with confirmation) |
| `F2` | Rename active session inline |
| `Ctrl+Shift+[` / `]` | Switch previous / next session (also `Ctrl+PgUp` / `Ctrl+PgDn`) |
| `Alt+Shift+↑` / `↓` | Move active session up / down in sidebar |

#### Model Bar, ComfyUI, Modals & 2D Dataspace
| Shortcut | Action |
| --- | --- |
| `Alt+X` | Cycle top configuration bar: `Chat` → `Create` → `Edit` → `Pose` → `Upscale` |
| `Alt+A` / `Alt+G` | Open Unified Providers modal (`Chat` tab / `Studio (ComfyUI)` tab) |
| `Alt+Shift+N` | Open Negative Prompt popover (Workflow baseline / Session override) |
| `Alt+M` / `Alt+P` / `F5` | Open Model dropdown / Preload model into VRAM / Refresh models & VRAM |
| `Alt+C` / `T` / `R` | Cycle Ctx / Temp / Rep (`Alt+Shift+C/T/R` resets to Auto `✦`) |
| `Alt+K` / `Alt+L` / `Alt+I` | Skills Manager / Offline Dictionary & Thesaurus (Vim `K`) / Smart Companion Popup |
| `Alt+Shift+V` / `S` / `G` / `M` | Toggle Prompt Vim (macOS: `⌃⇧V`) / Spellcheck / Quiet Grammar / Cycle Grammar strictness |
| `Alt+D` / `Alt+Shift+D` / `Alt+F` | Toggle Document panel (macOS: `⌃⇧D`) / Toggle Collage layout / Expand or restore active pane |
| `Alt+[` / `Alt+]` | Cycle Workspace documents |
| `Alt+Shift+[` / `Alt+Shift+]` | Cycle Deck views (`Gallery` · `Inspect` · `Compare` · `Matrix` · `Web` · `Spark`) |
| `Alt+W` / `Ctrl+P` / `Alt+Shift+P` | Workspace Manager / File switcher / Zen Reference document picker |
| `Alt+E` / `Alt+Shift+E` | Edit full file or Table Grid / Yank focused slice (`section`, `paragraph`, `sentence`, `word`, `column`, `row`, `cell`) |
| `Alt+←/→` & `Alt+↑/↓` | 2D Dataspace Breadth (siblings) & Depth (`file ↔ section ↔ paragraph ↔ sentence ↔ word` / `sheet ↔ column/row ↔ cell`) |
| `Alt+/` / `Alt+B` | Open active breadcrumb dropdown / Return to previous Document (backlink) |
| `Alt+.` / `Alt+Shift+.` | Insert focused node / full `file::node` address at Prompt cursor |
| `Alt+Y` / `Alt+Shift+Y` / `Alt+N` | Approve Workspace diff / Approve all queued diffs / Reject diff |

#### Deck, Lightbox & Timeline (When Focused)
| Shortcut | Action |
| --- | --- |
| `←` / `→` / `h` / `l` | Step Gallery/Inspect/Lightbox renders or scrub horizontal Timeline |
| `Home` / `End` | Jump Timeline to oldest milestone (`Home`) or NOW & Queue (`End`) |
| `Enter` / `Space` | Open Lightbox (Gallery/Inspect) or insert Word-Web node |
| `i` / `f` / `c` / `y` / `p` / `r` | Inspect · Favorite · Copy Image · Yank Prompt · Set Active · Re-render (queues if busy) |
| `a` / `b` / `x` / `Del` | Assign Compare A / B · Swap Compare A ↔ B · Move to Trash (or Restore) |
| `+` / `-` / `0` | Zoom in / out / Fit to Frame (Inspect & Lightbox) |
| `1`–`4` / `r` / `y` | Pin Spark card 1–4 · Reroll unpinned · Yank Spark selection |

---

### Storage & Configuration

Jinrai uses standard OS directories (`directories::ProjectDirs` & `directories::UserDirs`):

- **`<config>`** — Linux: `~/.config/jinrai` • macOS: `~/Library/Application Support/ai.jinr.jinrai` • Windows: `%APPDATA%\jinr\jinrai\config`
- **`<data>`** — Linux: `~/.local/share/jinrai` • macOS: `~/Library/Application Support/ai.jinr.jinrai` • Windows: `%APPDATA%\jinr\jinrai\data`

| Location | Purpose |
| --- | --- |
| `<config>/config.toml` | Global `Online` setting, `[keybindings]` custom shortcuts, non-secret LLM & ComfyUI profiles, workflow profiles, theme, fonts & editor settings |
| `<config>/secrets.toml` | Mode `0600` credential store for LLM API keys, OAuth tokens & ComfyUI tokens (`env:VAR_NAME` supported) |
| `<config>/comfy-workflows/*.json` | API-format ComfyUI workflow presets (importable via 1-click **Import…** button) |
| `<config>/skills/<name>/SKILL.md` | Custom user skills (also scans `~/.agents/skills/`, merged with bundled skills) |
| `<config>/dictionary.txt` | Global personal spellcheck dictionary (project-scoped words live in `<workspace>/.jinrai/dictionary.txt`) |
| `<data>/jinrai.db` | SQLite WAL + FTS5 database for sessions, turns, workspace chunks + optional semantic embeddings, App Guides & layout |
| `<data>/lexicon.db` | Optional offline English Dictionary, Thesaurus & Tier 3 meaning index (`jinrai lexicon install [--full]`) |
| `<Documents>/jinrai/<session>/` | Lazy auto-managed session workspaces (created on first file/save/scaffold/board unless repointed) |
| `<Pictures>/jinrai/<session>/` | Saved ComfyUI PNG outputs (configurable in Providers → ComfyUI) |

---

## Building & Installing

### Prebuilt Binaries & Self-Contained Installers (GitHub Releases)
Download the latest release (`jinrai-v1.4.<build>-<YYYY-MM-DD>`) from [GitHub Releases](https://github.com/Kephren/jinrai/releases) — every installer bundles built-in skills, sample ComfyUI workflows, `CHANGELOG.md`, icons, and launchers with zero Rust toolchain required:

- **Linux (`x86_64`):**
  - **1-file self-contained installer (`.run`):** `chmod +x jinrai-v1.4.*-linux-x86_64.run && ./jinrai-v1.4.*-linux-x86_64.run`
  - **Arch Linux / Omarchy (`.pkg.tar.zst`):** `sudo pacman -U jinrai-v1.4.*-linux-x86_64.pkg.tar.zst`
  - **Debian / Ubuntu (`.deb`):** `sudo apt install ./jinrai-v1.4.*-linux-x86_64.deb`
  - **Portable tarball (`.tar.gz`):** extract and run `./jinrai/install.sh` (or `./jinrai/jinrai` directly).
- **macOS (Apple Silicon `arm64` & Intel `x86_64`, macOS 13+):**
  - Open `jinrai-v1.4.*-macos-arm64.dmg` (or `-macos-x86_64.dmg`) and drag **Jinr.ai.app** into **Applications**.
  - *(Unsigned build: if macOS Gatekeeper prompts on first launch, run `xattr -dr com.apple.quarantine /Applications/Jinr.ai.app` or right-click → Open. Allow the Local Network prompt if connecting to LAN Ollama or ComfyUI.)*
- **Windows (`x86_64`):**
  - Run `jinrai-v1.4.*-windows-x86_64.msi` for Start Menu + Desktop install with uninstaller, or extract `jinrai-v1.4.*-windows-x86_64.zip` to run portably.
- Verify checksums against `*-SHA256SUMS.txt`, and check your version anytime via `jinrai --version`, the `⚡ jinr.ai` hover tooltip, or the `F1` Help modal header (`<build>` increments monotonically on every release build and never resets).

### Prerequisites (Building from Source)
- Rust toolchain (`stable`, edition 2024)
- *(Recommended)* [Ollama](https://ollama.com) for 100% local LLM inference, or any configured cloud provider
- *(Optional)* [ComfyUI](https://github.com/comfyanonymous/ComfyUI) (local, LAN, Tailscale, or remote HTTPS) for diffusion
- *(Optional)* Poppler (`pdftoppm` / `pdftotext`) for rasterized PDF page-image previews (pure-Rust PDF text extraction and PDF export work without it)

### Build, Install & Test from Source
```sh
# Run from source (Linux & macOS)
cargo run --release -p jinrai-app --bin jinrai

# Build & auto-increment <build> across Cargo.toml and packaging manifests, then install locally on Linux / Omarchy
./packaging/build.sh --install

# Build native macOS .app bundle & .dmg installer
./packaging/macos/bundle-macos.sh

# Optional: install offline English Dictionary & Thesaurus (or trigger in-app via Alt+L / Vim K)
jinrai lexicon install          # Core pack: WordNet + Moby (~22 MB)
jinrai lexicon install --full   # Full pack: Core + English Wiktionary (~75 MB)

# Run full workspace test suite (headless core + GPUI real-input UI tests)
cargo test --workspace
```

---

## Architecture

Jinrai isolates all business logic in a zero-UI core crate so the engine stays 100% headless, unit-testable, and decoupled from the GPU presentation layer:

```text
jinrai/
├── crates/
│   ├── jinrai-core/   # Headless engine: SQLite WAL + FTS5 + App Guides + Changelog parser,
│   │                  # Ollama + OpenAI/Anthropic/Gemini adapters, StreamGuard, normalizer & preflight,
│   │                  # ComfyUI ws/wss TLS & workflow patcher, SSRF-safe search, Skills, Hunspell,
│   │                  # Harper grammar, Lexicon, Modal Vim, Workspace jail + Time-Travel backups,
│   │                  # CSV/XLSX formulas, JSON/YAML/TOML/XML splice, DOCX/ODT/PDF/HTML/PPTX readers,
│   │                  # Mermaid/Chart SVG+PNG engine, and pure-Rust DOCX/PDF/HTML export
│   └── jinrai-app/    # Native GPUI + gpui-kit desktop shell (Linux Wayland/X11, macOS, Windows)
├── packaging/         # Arch/Omarchy PKGBUILD, Linux .run/.deb, macOS .app/.dmg, Windows .msi (WiX)
├── assets/            # Banner, icons, screenshots (assets/screenshots/), and diagrams (assets/diagrams/)
├── comfy-workflows/   # Bundled sample ComfyUI API templates (MOSS & Qwen Create, Edit, and Pose)
├── skills/            # Bundled self-contained skills (web-search, image-search, comfyui, workspace, moss, qwen-image, clean-markdown)
└── CHANGELOG.md       # Keep-a-Changelog release history (powers GitHub Releases & in-app What's New)
```

---

## License

Jinrai is licensed under the [MIT License](LICENSE).
