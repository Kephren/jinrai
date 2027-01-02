<p align="center">
  <img src="assets/jinrai-banner.png" alt="Jinr.ai — Local-first native AI workstation" width="100%" />
</p>

# Jinrai (`jinr.ai`)

> **迅雷 (*Jinrai*)** — *Thunderclap speed. Local-first, private, and built to fly.*  
> A native, GPU-accelerated desktop AI workstation written in **Rust + GPUI** for local and opt-in cloud LLMs, multi-format project workspaces, **Shosai (書斎)** writing, spreadsheets & charts, and **Kōbō (工房)** image creation and editing.

---

## Overview

Jinrai brings chat, structured documents, spreadsheets, long-form writing, and ComfyUI media workflows into a single native desktop application with sub-millisecond SQLite FTS5 search and strict local-first privacy.

### Three Integrated Workspaces
- **Chat & Planning Workspace:** Connect to local or LAN inference servers (**Ollama**, **llama.cpp**, **LM Studio**, **vLLM**, **MLX**, and more) alongside opt-in cloud providers (**OpenAI**, **Anthropic**, **Google Gemini**, **OpenRouter**, **Groq**, **Mistral**, **DeepSeek**). Every session attaches an automatic OS-native workspace (`<Documents>/jinrai/<session>/`) with safe approval diffs, time-travel backups, recoverable trash, and native support for `.md`, `.txt`, `.csv`, `.tsv`, `.xlsx`, `.json`, `.yaml`, `.toml`, `.xml`, plus offline reading of `.docx`, `.odt`, `.pdf`, `.html`, `.pptx`, and `.odp`.
- **Shosai (書斎) Writing Mode (`Ctrl+Alt+Z`):** A distraction-free, book-width writing study with side-by-side preview or reference documents, a docked Writing Companion (`Alt+I`), word-level editorial redlines, offline dictionary and reverse lookup (`Alt+L`), scoped project dictionaries, quiet grammar and pre-flight checks (`/preflight`), and manuscript scaffolding (`/scaffold novel`).
- **Kōbō (工房) Media Mode (`Ctrl+Alt+K`):** A persistent media workspace backed by local, LAN, or remote ComfyUI. Ships with 12 API workflow templates covering **Create**, **Edit** (1–4 reference images), **Pose** (1–4 references), **Inpaint**, **Outpaint**, **Erase Object** (generative removal + optional fast spot-heal), **Cutout**, and **Upscale**, plus local 0-VRAM **Crop**, multi-track branching milestone timelines with Undo-to-Fork and selective replay, branch-tip gallery stacks, and a lightweight double-click preview lightbox.

### Built-In Privacy, Data & Ergonomics
- **Local-First by Default:** The top-left **Global `Online`** switch defaults to **Local Only** (loopback, RFC1918 LAN, `*.local`, and Tailscale `*.ts.net`) and blocks external hosts at the HTTP client layer until explicitly enabled. Credentials are stored in mode-`0600` `secrets.toml`.
- **Spreadsheets, Charts & Offline Publishing:** Sort, filter, and edit `.csv`/`.xlsx` tables with cross-sheet Excel formulas, plot interactive GPU charts (`/chart`) and inline Mermaid diagrams, and export clean `.docx`, `.pdf`, `.html`, `.xlsx`, or `.md` files offline (`/export`).
- **Keyboard-First & Self-Documenting:** Unified 2D document navigation (`Alt+Arrows`), inline `/` and `Ctrl+K` command launcher, optional modal Vim editing, instant global search (`Ctrl+Shift+F`), and an interactive **`F1` Help Hub** (**Guides**, **Commands**, **Shortcuts**, **Prompt Vim**, **Lexicon**, and **What's New**) with live shortcut rebinding.

---

## Showcase

*Designing and rendering Jinrai's own banner inside the workspace alongside LAN ComfyUI:*

<p align="center">
  <img src="assets/screenshots/dogfooding-banner.png" alt="Jinrai workspace and ComfyUI rendering the project banner" width="100%" />
</p>

<details>
<summary><strong>More Screenshots</strong> (Providers & Privacy Gate · Planning & Structured Data · Shosai Writing Mode · Tables & Charts)</summary>

<p align="center">
  <img src="assets/screenshots/providers-online.png" alt="Unified Providers and Credentials modal with Local-Only privacy gate" width="100%" />
</p>
<p align="center">
  <img src="assets/screenshots/workspace-vim.png" alt="Planning Workspace with collapsible thinking traces and modal editor" width="100%" />
</p>
<p align="center">
  <img src="assets/screenshots/zen-mode.png" alt="Shosai Writing Mode with side-by-side preview and Writing Companion" width="100%" />
</p>
<p align="center">
  <img src="assets/screenshots/charts-mermaid.png" alt="Interactive GPU chart and inline Mermaid diagram rendering" width="100%" />
</p>

</details>

---

## Quick Start

### 1. Install
Download the latest release for your platform from [GitHub Releases](https://github.com/Kephren/jinrai/releases) (or see [Building from Source](#building-from-source)):
- **Linux (`x86_64`):** Run the self-contained `.run` installer, install `.pkg.tar.zst` (Arch/Omarchy) or `.deb` (Debian/Ubuntu), or extract `.tar.gz`.
- **macOS (`arm64` / `x86_64`, macOS 13+):** Open the `.dmg` and drag **Jinr.ai.app** into **Applications**. On unsigned builds, run `xattr -dr com.apple.quarantine /Applications/Jinr.ai.app` (or right-click → Open) and allow Local Network access if connecting to LAN servers.
- **Windows (`x86_64`):** Run the `.msi` installer or extract the portable `.zip`.

### 2. Connect a Model
- **Local / LAN (Zero API Keys):** Start [Ollama](https://ollama.com/download) (or LM Studio, `llama-server`, vLLM, MLX) and press **`F5`** in Jinrai. For LAN or Tailscale hosts, open **Providers** (`Alt+A`) and click **Scan LAN**.
- **Cloud Providers (Opt-In):** Toggle **Global `Online`** **ON** (top-left), open **Providers** (`Alt+A`), pick a preset, paste your API key (or sign in via browser for OpenRouter), and click **Test → Use in Session → Save**.

### 3. Optional Add-Ons
- **Kōbō (ComfyUI):** Open **Providers → Kōbō (ComfyUI)** (`Alt+G`), click **Scan LAN** or enter your server URL, and verify connection. Twelve API workflow templates are seeded automatically on first launch (`comfy-workflows/README.md` lists required checkpoints and custom nodes).
- **Offline Dictionary & Thesaurus:** Press **`Alt+L`** in the Prompt and click **Install Core Pack** (~22 MB one-time download; runs 100% offline afterward).

---

## Essential Shortcuts

Press **`F1`** anytime inside Jinrai for the full searchable **Guides**, **Commands**, **Shortcuts** (all live-rebindable), **Prompt Vim**, **Lexicon**, and **What's New** reference.

| Action | Linux / Windows | macOS |
| --- | --- | --- |
| Send prompt / Commit edit | `Ctrl+Enter` | `⌘Enter` |
| Open Command Popover | `/` or `Ctrl+K` | `/` or `⌘K` |
| Open **Help & Guides** / **Shortcuts** | `F1` / `Ctrl+/` | `F1` / `⌘/` |
| Global Search (Workspace, Sessions, Guides) | `Ctrl+Shift+F` | `⌘⇧F` |
| Toggle **Shosai (書斎)** Writing Mode | `Ctrl+Alt+Z` | `⌘⌥Z` |
| Toggle **Kōbō (工房)** Media Mode | `Ctrl+Alt+K` | `⌘⌥K` |
| Cycle Top Bar (`Chat` / `Create` / `Edit` / `Pose` / `Inpaint` / `Cutout` / `Upscale`) | `Alt+X` | `⌘⌥X` |
| Open **Providers** (`Chat` / `Kōbō`) | `Alt+A` / `Alt+G` | `⌘⌥A` / `⌘⌥G` |
| Open **Workspace Manager** / **Skills** / **Lexicon** | `Alt+W` / `Alt+K` / `Alt+L` | `⌘⌥W` / `⌘⌥K` / `⌘⌥L` |
| Navigate Document Structure (2D Dataspace) | `Alt+Arrows` | `⌘⌥Arrows` |

---

## Storage & Configuration

Jinrai stores configuration and data in standard OS directories (`directories::ProjectDirs` & `UserDirs`):

- **`<config>`** — Linux: `~/.config/jinrai` • macOS: `~/Library/Application Support/ai.jinr.jinrai` • Windows: `%APPDATA%\jinr\jinrai\config`
- **`<data>`** — Linux: `~/.local/share/jinrai` • macOS: `~/Library/Application Support/ai.jinr.jinrai` • Windows: `%APPDATA%\jinr\jinrai\data`

| Path | Purpose |
| --- | --- |
| `<config>/config.toml` | Privacy gate, custom keybindings, provider profiles, workflow profiles, theme, and editor preferences |
| `<config>/secrets.toml` | Mode `0600` credential store for API keys and tokens (`env:VAR_NAME` supported) |
| `<config>/comfy-workflows/*.json` | API-format ComfyUI workflow templates (seeded automatically; existing files are never overwritten) |
| `<config>/skills/<name>/SKILL.md` | Custom skills merged with bundled skills |
| `<data>/jinrai.db` | SQLite WAL + FTS5 database for sessions, turns, workspace index, Kōbō milestone timelines, and guides |
| `<data>/lexicon.db` | Optional offline dictionary, thesaurus, and reverse-lookup index |
| `<Documents>/jinrai/<session>/` | Auto-managed per-session workspace folders (with `.jinrai-backups/` and `.jinrai-trash/`) |
| `<Pictures>/jinrai/<session>/` | Saved ComfyUI outputs (configurable in Providers → Kōbō) |

---

## Building from Source

### Prerequisites
- Rust toolchain (`stable`, edition 2024)
- *(Optional)* [Ollama](https://ollama.com) or any OpenAI-compatible local server for local LLMs
- *(Optional)* [ComfyUI](https://github.com/comfyanonymous/ComfyUI) for Kōbō image workflows
- *(Optional)* Poppler (`pdftoppm` / `pdftotext`) for rasterized PDF page previews (pure-Rust PDF text extraction and PDF export work without it)

### Commands
```sh
# Run from source (Linux & macOS)
cargo run --release -p jinrai-app --bin jinrai

# Build, bump continuous build number, and install locally on Linux / Omarchy
./packaging/build.sh --install

# Build native macOS .app bundle & .dmg installer
./packaging/macos/bundle-macos.sh

# Install offline English Dictionary & Thesaurus via CLI (or in-app via Alt+L)
jinrai lexicon install          # Core pack (~22 MB)
jinrai lexicon install --full   # Core + Wiktionary (~75 MB)

# Run full workspace test suite
cargo test --workspace
```

---

## Architecture

Business logic is isolated in a headless core crate so parsing, routing, storage, providers, and image utilities stay independent of the GPU desktop layer:

```text
jinrai/
├── crates/
│   ├── jinrai-core/   # Headless engine: SQLite WAL + FTS5, provider adapters, ComfyUI patcher & WS client,
│   │                  # workspace jail & backups, table/formula/structured editors, offline readers & export,
│   │                  # spellcheck, grammar, lexicon, modal Vim, Kōbō image & milestone timeline utilities
│   └── jinrai-app/    # Native GPUI desktop interface (Linux Wayland/X11, macOS, Windows)
├── comfy-workflows/   # Bundled ComfyUI API workflow templates & setup notes
├── skills/            # Bundled skills (web-search, image-search, comfyui, workspace, moss, qwen-image, clean-markdown)
├── packaging/         # Linux (.run, .deb, Arch PKGBUILD), macOS (.app, .dmg), and Windows (.msi) packaging
├── assets/            # App branding, icons, screenshots, and architecture diagrams
└── CHANGELOG.md       # Release history (also powers the in-app What's New tab)
```

---

## License

Jinrai is licensed under the [MIT License](LICENSE).
