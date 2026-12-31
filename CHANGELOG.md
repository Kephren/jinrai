# Changelog

All notable user-facing changes, new features, workflow improvements, and bug fixes for **Jinr.ai** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions follow `<major>.<phase>.<build>` where `<build>` increases monotonically across every release (never resetting across phases or major versions).

## [Unreleased]

## [1.3.283] — 2026-12-30

### Highlights
- **Hybrid Multimodal Vision Input & 256K Context Ceiling (`Ctrl+V` Paste, Drag-and-Drop, All 4 Protocols & 1-Click Vision Actions — `Phase 1.3B`):** Attach up to 4 images per turn via clipboard paste (`Ctrl+V` / `⌘V`), mode-aware drag-and-drop, Prompt rail attach, Active Image `👁`, Lightbox `👁`, or right-click **Ask Vision** across **Ollama**, **OpenAI-Compatible**, **Anthropic**, and **Google Gemini** with live `/api/show` & `/props` vision detection, auto-`1536px` downscaling, 2-turn vision history pruning, persistent SQLite + clickable Results thumbnails, a **`256k` (`262144`)** context preset, built-in **`/describe`**, **`/critique`**, **`/reverse-prompt`** (auto-syncing to Active Directive), and **`/compare`** (plus 1-click **`👁` Vision Compare** in Deck A/B Compare and 1-click **`👁 ↔ ✎`** flips between Vision, Edit, and Pose).
- **Mode-Aware Top Bar, Temporary Prompt Overrides & ComfyUI Image Edit / Pose / Upscale Studio (`Alt+X` 5-Mode Bar, Multi-Image Pose Staging & 8 Bundled Templates — `Phase 1.3A` & `1.3C`):** The top configuration bar automatically switches to fit the active mode (**Edit**, **Pose**, **Vision → LLM**, and **Diffusion → Create / LLM**) while keeping the Edit & Pose strips directly above the prompt as **true temporary per-staged-session overrides** (`✦ Default` inheriting top-bar defaults without modifying saved profiles), alongside chained Image Edit (`native`–`4mp`), subject-agnostic Pose with 1–4 multi-angle references (`Add to Pose (N/4)` / `Remove from Pose ✓`), `{SUBJECT}` safety net, post-render ComfyUI VRAM cache clearing, **mode-aware Re-render**, and all **8** sanitized MOSS & Qwen templates embedded with `0.85` Lightning LoRA strength across all 3 Qwen Turbo workflows.
- **Unstuck Active Directive & Clean Multi-Image Generation:** Smart gating prevents an earlier **Active Directive** from hijacking brand-new subjects or multi-image requests (`"draw 5 different images..."`, `"Create five random images..."`), raises multi-card auto-rendering up to **8 images**, defensively splits multi-section `## Heading` prompt blocks into clean separate renders, and updates bundled diffusion skills to stop locking local models onto a single block.
- **Independent Deck & Document Panels, Instant Full-Res Inspect / Compare / Lightbox, Permanent Trash Delete & `Ctrl+R` Prompt History Management:** Toggle **Deck / Gallery** (`Alt+Shift+D`) and **Document** (`Alt+D`) completely independently for Chat-only, **Full-height Deck**, **Full-height Document**, or **2×2 Collage** layouts; enjoy single-frame instant scaling across Inspect, Compare, and Lightbox; permanently delete individual Deck Trash items; prune individual entries or confirm-clear session prompt history in `Ctrl+R` (with auto-pruning when Results entries are deleted); toggle Compare A/B unassign; cherry-pick Normal Mode `/proofread` changes; and enjoy standard Prompt Undo/Redo.
- **Standardized `Studio` Slash Commands, Cross-Platform Multiline Contract & Workflow-Aware ComfyUI Prompt Linter:** Standardized backend-agnostic commands (**`/create-image`**, **`/edit-image`**, **`/pose-image`**, **`/upscale-image`**, **`/draw-image`**, **`/draft-prompt`**, **`/find-picture`**, **`/storyboard`**, **`/moodboard`**) under the **`Studio`** category with full cross-OS line-ending support (`LF`, Windows `CRLF`, classic `CR`, Unicode `\u{2028}`/`\u{2029}`), steady Line-1/Line-2 syntax bar with 1-click **`↵ Move to Line 2`**, 0-ms offline ComfyUI Prompt Linter (Qwen, MOSS, Pose `{SUBJECT}`), searchable `F1 → Commands` hub (`/commands`), and automated per-build manifest syncing (`packaging/build.sh`).

### Added
- **Included from `1.3.x` Minor Series (`Phase 1.3A`, `1.3B` & `1.3C`):**
  - **Prompt History Deletion, Clear Confirmation Popover & Auto-Pruning (`Ctrl+R`)**, **Permanent Single-Item Delete in Deck Trash**, **Multi-Image Gallery Staging for Pose (`Add to Pose (N/4)` & `Remove from Pose ✓`)**, **Toggleable Compare A/B Unassign**, **ComfyUI Image Pose / Edit / Upscale Studio**, **Hybrid Multimodal Vision Chat (`256k` context)**, **Per-Change `/proofread` Cherry-Picking**, **Mode-Aware Re-Render**, **Prompt Linter**, **`F1 → Commands`**, **Multi-File Import** & **Prompt Undo/Redo**.

### Changed
- **`Active Directive:` Strip Label:** Renamed the `● Active (LLM)` / `● Active (edited)` strip label above the prompt (along with image context menu, tooltips, and status messages) to **`Active Directive:`** (and **`Active Directive (edited):`** when pinned/edited) to align cleanly with **`Active Image:`**.
- **Included from `1.3.x` Minor Series:** Independent Deck & Document Panels (Full-Height Deck, Full-Height Document, or 2×2 Collage); Mode-Aware Top Bar & Temporary Prompt-Strip Overrides; automated per-build manifest syncing (`packaging/build.sh`); standardized `Studio` slash commands; tightened Providers & Credentials modal (`LLM | Create · Edit · Pose · Upscale | Semantic`); dedicated Active Image row & font-aware ComfyUI dropdown widths; vertically stacked Grammar/Spelling hover cards; unified far-left `Alt+X` switcher; Zen Mode shortcut moved to `Ctrl+Alt+Z` on Linux/Windows (`F11` unchanged).

### Fixed
- **Stuck Active Directive & Multi-Image Prompt Separation:** Fixed multiple compounding causes that locked local LLMs onto an earlier image prompt and ignored new subjects or multi-image requests:
  - Gated `[Current Active Image Prompt]` injection (`should_inject_active_comfy_prompt`) so brand-new subjects (`"draw an image of a puppy"`), fresh-start requests, and multi-image requests (`"draw 5 different images..."`, `"five separate prompts"`) no longer inject the previous Active Directive, while iterative refinements (`"make it darker"`, `"change the lighting"`, `"reroll 3 variations"`) still carry full Active Directive context.
  - Updated `skills/comfyui/SKILL.md`, `skills/qwen-image/SKILL.md`, `skills/moss/SKILL.md`, and live draw/draft system prompts to remove conflicting single-block / locked-baseline directives, add explicit multi-card examples, and raise the auto-render multi-card cap (`MAX_AUTO_RENDER_IMAGES`) from `4` to `8`.
  - Added defensive multi-section splitting in `extract_structured_prompt_cards` so if a model ever places multiple `## Heading` scenes inside one ` ```prompt ` block, Jinr.ai strips the `#`/`##` Markdown headings and renders each scene separately.
  - Excluded orphaned direct ComfyUI slash-command user turns (`/create-image`, `/edit-image`, `/pose-image`, `/upscale-image`) from LLM chat context even if their render turn was deleted or cancelled, preventing stale edit commands from hijacking later chat turns.
  - Broadened `detect_natural_render_intent` to recognize spelled-out counts up to `ten`, descriptive adjectives (`"Create five random images..."`), and explicit multi-image follow-ups (`"I wanted 5 different separate images."`) while still rejecting non-visual requests (`"Create five JSON files..."`).
- **Included from `1.3.x` Minor Series:** Instant Deck Inspect & Lightbox resize matching A/B Compare; CI self-hosted macOS runner reliability; duplicate prompt history merge & Inspect Empty-Trash fallback; cross-platform multiline command line-ending support; per-trigger ComfyUI dropdown anchor isolation & viewport-bounded Image Context Menu; app-wide 56-column / `400px` tooltip wrapping; immediate Gallery thumbnail hydration & clickable Results context menu for pasted Vision images.

## [1.3.280] — 2026-12-30

### Highlights
- **Hybrid Multimodal Vision Input & 256K Context Ceiling (`Ctrl+V` Paste, Drag-and-Drop, All 4 Protocols & 1-Click Vision Actions — `Phase 1.3B`):** Attach up to 4 images per turn via clipboard paste (`Ctrl+V` / `⌘V`), mode-aware drag-and-drop, Prompt rail attach, Active Image `👁`, Lightbox `👁`, or right-click **Ask Vision** across **Ollama**, **OpenAI-Compatible**, **Anthropic**, and **Google Gemini** with live `/api/show` & `/props` vision detection, auto-`1536px` downscaling, 2-turn vision history pruning, persistent SQLite + clickable Results thumbnails, a **`256k` (`262144`)** context preset, built-in **`/describe`**, **`/critique`**, **`/reverse-prompt`** (auto-syncing to Living Active Prompt), and **`/compare`** (plus 1-click **`👁` Vision Compare** in Deck A/B Compare and 1-click **`👁 ↔ ✎`** flips between Vision, Edit, and Pose).
- **Mode-Aware Top Bar, Temporary Prompt Overrides & ComfyUI Image Edit / Pose / Upscale Studio (`Alt+X` 5-Mode Bar, Multi-Image Pose Staging & 8 Bundled Templates — `Phase 1.3A` & `1.3C`):** The top configuration bar now automatically switches to fit the active mode (**Edit**, **Pose**, **Vision → LLM**, and **Diffusion → Create / LLM**) while keeping the Edit & Pose strips directly above the prompt as **true temporary per-staged-session overrides** (`✦ Default` inheriting top-bar defaults without modifying saved profiles), alongside chained Image Edit (`native`–`4mp`), subject-agnostic Pose with 1–4 multi-angle references (`Add to Pose (N/4)` / `Remove from Pose ✓`), `{SUBJECT}` safety net, post-render ComfyUI VRAM cache clearing, **mode-aware Re-render**, and all **8** sanitized MOSS & Qwen templates embedded with `0.85` Lightning LoRA strength across all 3 Qwen Turbo workflows.
- **Independent Deck & Document Panels, Instant Full-Res Inspect / Compare / Lightbox, Permanent Trash Delete & `Ctrl+R` Prompt History Management:** Toggle **Deck / Gallery** (`Alt+Shift+D`) and **Document** (`Alt+D`) completely independently for Chat-only, **Full-height Deck**, **Full-height Document**, or **2×2 Collage** layouts; enjoy single-frame instant scaling across Inspect, Compare, and Lightbox; permanently delete individual Deck Trash items; prune individual entries or confirm-clear session prompt history in `Ctrl+R` (with auto-pruning when Results entries are deleted); toggle Compare A/B unassign; cherry-pick Normal Mode `/proofread` changes; and enjoy standard Prompt Undo/Redo.
- **Standardized `Studio` Slash Commands, Cross-Platform Multiline Contract & Workflow-Aware ComfyUI Prompt Linter:** Standardized backend-agnostic commands (**`/create-image`**, **`/edit-image`**, **`/pose-image`**, **`/upscale-image`**, **`/draw-image`**, **`/draft-prompt`**, **`/find-picture`**, **`/storyboard`**, **`/moodboard`**) under the **`Studio`** category with full cross-OS line-ending support (`LF`, Windows `CRLF`, classic `CR`, Unicode `\u{2028}`/`\u{2029}`), steady Line-1/Line-2 syntax bar with 1-click **`↵ Move to Line 2`**, 0-ms offline ComfyUI Prompt Linter (Qwen, MOSS, Pose `{SUBJECT}`), searchable `F1 → Commands` hub (`/commands`), and automated per-build manifest syncing (`packaging/build.sh`).

### Added
- **Included from `1.3.x` Minor Series (`Phase 1.3A`, `1.3B` & `1.3C`):**
  - **Prompt History Deletion, Clear Confirmation Popover & Auto-Pruning (`Ctrl+R`):** Delete individual entries in `Ctrl+R` via row `🔥` or `Shift+Delete`, clear session history via a **Clear Prompt History?** confirmation popover, and automatically prune deleted Results chat/render prompts.
  - **Permanent Single-Item Delete in Deck Trash:** Permanently delete individual trashed renders via 2-click card `🔥`, Inspect `Delete → Confirm Delete / Cancel`, or right-click **`Delete Permanently`**.
  - **Multi-Image Gallery Staging for Pose (`Add to Pose (N/4)` & `Remove from Pose ✓`):** Append up to 4 multi-angle Pose references directly from the right-click Image Context Menu.
  - **Toggleable Compare A/B Unassign, ComfyUI Image Pose / Edit / Upscale Studio, Hybrid Multimodal Vision Chat (`256k` context), Per-Change `/proofread` Cherry-Picking, Mode-Aware Re-Render, Prompt Linter, `F1 → Commands`, Multi-File Import & Prompt Undo/Redo.**

### Changed
- **Independent Deck & Document Panels (Full-Height Deck, Full-Height Document, or 2×2 Collage):** Toggle **Deck / Gallery** (`Alt+Shift+D` / `Images` icon / `×`) and **Document** (`Alt+D` / `PanelRight` icon / `×`) completely independently—open Deck alone for a full-height Gallery/Inspect/Compare right column, Document alone for a full-height Document column, or both together for the 2×2 Collage layout.
- **Mode-Aware Top Bar & Temporary Prompt-Strip Overrides:** The top configuration bar now automatically switches to match the active mode (**Edit**, **Pose**, **Vision → LLM**, and **Diffusion toggle → Create / LLM**), restoring the previous bar mode when Edit or Pose is dismissed while `Alt+X` still cycles manually anytime. The Edit and Pose strips directly above the prompt now act as **true temporary per-staged-session overrides** (`✦ Default` inheriting the top bar, highlighted when overridden, and cleared cleanly on dismiss without modifying your saved top-bar defaults).
- **Included from `1.3.x` Minor Series:** Automated per-build manifest syncing (`packaging/build.sh`); standardized `Studio` slash commands; tightened Providers & Credentials modal (`LLM | Create · Edit · Pose · Upscale | Semantic`); dedicated Active Image row & font-aware ComfyUI dropdown widths; vertically stacked Grammar/Spelling hover cards; unified far-left `Alt+X` switcher; Zen Mode shortcut moved to `Ctrl+Alt+Z` on Linux/Windows (`F11` unchanged).

### Fixed
- **Instant Deck Inspect & Lightbox Resize (Matches Compare):** Removed the redundant nested `div().size_full()` wrapper inside a non-flex stage container and removed stateful `.id(...)` on `img(...)` in Deck Inspect and Image Lightbox so closing the Document panel or maximizing the Deck/window resizes Inspect in a single instant frame just like A/B Compare.
- **CI macOS Runner Reliability:** Moved `main` CI's macOS core tests and Metal/GPUI compile check onto the self-hosted Apple Silicon runner (keeping GitHub-hosted `macos-15` fallback for fork PRs / manual fallback) to eliminate recurring 15-minute GitHub-hosted `macos-15` capacity cancellations.
- **Included from `1.3.x` Minor Series:** Duplicate prompt history merge & Inspect Empty-Trash fallback; cross-platform multiline command line-ending support; per-trigger ComfyUI dropdown anchor isolation & viewport-bounded Image Context Menu; app-wide 56-column / `400px` tooltip wrapping; immediate Gallery thumbnail hydration & clickable Results context menu for pasted Vision images.

## [1.3.276] — 2026-12-30

### Highlights
- **Hybrid Multimodal Vision Input & 256K Context Ceiling (`Ctrl+V` Paste, Drag-and-Drop, All 4 Protocols & 1-Click Vision Actions — `Phase 1.3B`):** Attach up to 4 images per turn via clipboard paste (`Ctrl+V` / `⌘V`), mode-aware drag-and-drop, Prompt rail attach, Active Image `👁`, Lightbox `👁`, or right-click **Ask Vision** across **Ollama**, **OpenAI-Compatible**, **Anthropic**, and **Google Gemini** with live `/api/show` & `/props` vision detection, auto-`1536px` downscaling, 2-turn vision history pruning, persistent SQLite + clickable Results thumbnails, a **`256k` (`262144`)** context preset, built-in **`/describe`**, **`/critique`**, **`/reverse-prompt`** (auto-syncing to Living Active Prompt), and **`/compare`** (plus 1-click **`👁` Vision Compare** in Deck A/B Compare and 1-click **`👁 ↔ ✎`** flips between Vision, Edit, and Pose).
- **ComfyUI Image Edit, Subject-Agnostic Pose & Upscale Studio (`Alt+X` 5-Mode Bar, Multi-Image Pose Staging, `{SUBJECT}` Safety Net, Mode-Aware Re-Render & 8 Bundled Templates — `Phase 1.3A` & `1.3C`):** Cycle the unified far-left `Alt+X` bar through **`LLM → Create → Edit → Pose → Upscale`** with dedicated tightened Providers tabs (`LLM | Create · Edit · Pose · Upscale | Semantic`), chained Image Edit (`native`, `0.5mp`–`4mp`), subject-agnostic Pose (`qwen-pose-quality` multi-angle `MultiSelectSubjectImages` & `qwen-pose-turbo` for people, animals, vehicles, products, or objects while leaving outfits/styling and custom paint/colorway finishes editable via `{SUBJECT}`), 1–4 pinned subject reference images with right-click **`Add to Pose (N/4)`** & **`Remove from Pose ✓`**, automatic post-render ComfyUI VRAM cache clearing, **mode-aware Re-render** across all 4 roles, and all **8** sanitized MOSS & Qwen templates embedded with balanced `0.85` Lightning LoRA strength across all 3 Qwen Turbo workflows.
- **Standardized `Studio` Slash Commands, Cross-Platform Multiline Contract & Workflow-Aware ComfyUI Prompt Linter:** Standardized backend-agnostic commands (**`/create-image`**, **`/edit-image`**, **`/pose-image`**, **`/upscale-image`**, **`/draw-image`**, **`/draft-prompt`**, **`/find-picture`**, **`/storyboard`**, **`/moodboard`**) under the **`Studio`** category with full cross-OS line-ending support (`LF`, Windows `CRLF`, classic `CR`, Unicode `\u{2028}`/`\u{2029}`), a steady Line-1/Line-2 syntax bar with 1-click **`↵ Move to Line 2`**, a 0-ms offline ComfyUI Prompt Linter (Qwen, MOSS, Pose `{SUBJECT}`), and a searchable `F1 → Commands` hub (`/commands`) with 1-click multiline Yank examples.
- **Fluid Full-Res Compare / Inspect / Lightbox, Permanent Trash Delete, `Ctrl+R` Prompt History Management, Per-Change Cherry-Pick `/proofread` & Standard Prompt Undo/Redo:** Upgraded Deck **Compare**, **Inspect**, and **Lightbox** to scale fluidly on a single frame at full resolution when maximized, added 1-click Compare A/B unassign toggling, **permanent single-item deletion in Deck Trash**, **`Ctrl+R` prompt history deletion, Clear History confirmation popover & auto-pruning on Results entry deletion**, Normal Mode `/proofread` **per-change cherry-picking** (`✓`/`×`, `All`/`None`, `Apply (N/M)`, live preview), vertically stacked high-contrast Grammar & Spelling hover cards, multi-file Gallery import + OS drag-and-drop across Deck/Prompt/Document/Providers, customizable Prompt Undo/Redo (`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y`, macOS `⌘Z` / `⌘⇧Z`), bounded tooltip wrapping, and automated single-source-of-truth build numbering (`packaging/build.sh`).

### Added
- **Prompt History Deletion, Clear Confirmation Popover & Auto-Pruning (`Ctrl+R`):** Delete individual entries directly inside the `Ctrl+R` History popup via each row's `🔥` button or `Shift+Delete`, clear a session's entire prompt history via the header `🔥` button with a **Clear Prompt History?** confirmation popover, and automatically prune deleted Results entries (chat prompts & ComfyUI render prompts) from `prompt_history` so deleted content never resurrects in `Ctrl+R` or `↑`/`↓`.
- **Permanent Single-Item Delete in Deck Trash:** Permanently delete individual trashed renders without emptying the entire Trash—via the 2-click `🔥` flame button on Trash Gallery cards, the `Delete → Confirm Delete / Cancel` controls in Deck Inspect, or right-click **`Delete Permanently`** in the Image Context Menu.
- **Multi-Image Gallery Staging for Pose (`Add to Pose (N/4)` & `Remove from Pose ✓`):** Right-clicking additional images in Gallery, Results, Inspect, or Lightbox while 1–3 Pose reference images are staged now offers **`Add to Pose (N/4)`** to append directly to the Pose strip (up to 4 multi-angle references) and **`Remove from Pose ✓`** on already-staged images.
- **Included from `1.3.x` Minor Series (`Phase 1.3A`, `1.3B` & `1.3C`):**
  - **Toggleable Compare A/B Unassign:** Clicking an already-assigned `a`/`b` button in Gallery, pressing `a`/`b` on the keyboard, clicking `Unassign Compare A/B ✓` in the right-click menu, or clicking `×` on Compare slot headers unassigns that slot cleanly (`Clear Compare` shows whenever either slot is assigned).
  - **ComfyUI Image Pose Studio:** `Alt+X` 5-mode top bar, `Alt+G → Pose` tab, `Focus` Pose icon, 1–4 pinned subject reference images, `{SUBJECT}` chip/safety net/linter/LLM guidance, `/pose-image`, and all 8 sanitized MOSS & Qwen sample templates embedded for first-run seeding (`0.85` Lightning LoRA across all 3 Qwen Turbo templates).
  - **Hybrid Multimodal Vision Chat & 256K Context:** 4-protocol multimodal wire encoding (Ollama, OpenAI-Compatible, Anthropic, Gemini), live vision probing, `Ctrl+V` / `⌘V` image paste, `/describe`, `/critique`, `/reverse-prompt`, `/compare`, 1-click Vision/Edit/Pose flips, Deck Compare 1-click `👁`, `1536px` downscaling, 2-turn history pruning, and `256k` (`262144`) context preset.
  - **Per-Change Cherry-Picking for Normal Mode `/proofread` & Mode-Aware Re-Render:** Interactive per-change approval cards (`✓`/`×`, `All`/`None`, `Apply (N/M)`, live materialized preview) in the Document panel, plus mode-aware Re-render across Create, Edit, Pose, and Upscale.
  - **ComfyUI Image Edit & Upscale Studio, Prompt Linter, `F1 → Commands`, Multi-File Import & Prompt Undo/Redo:** Chained Image Edit (`native`–`4mp`), Upscale workflows, 0-ms offline Qwen/MOSS/Pose prompt linter, categorized searchable Slash Commands Help hub with 1-click Yank examples, multi-file Gallery import + OS drag-and-drop across Deck/Prompt/Document/Providers, and customizable standard Prompt Undo/Redo.

### Changed
- **Included from `1.3.x` Minor Series:** Automated per-build manifest syncing (`packaging/build.sh`); standardized `Studio` slash commands (`/create-image`, `/draw-image`, `/draft-prompt`, `/find-picture`, `/storyboard`, `/moodboard`; `/scaffold` in `Workspace`); tightened Providers & Credentials modal (`LLM | Create · Edit · Pose · Upscale | Semantic`); fluid full-resolution Compare/Inspect/Lightbox scaling; dedicated Active Image row & font-aware ComfyUI dropdown widths; vertically stacked Grammar/Spelling hover cards; steady multiline command syntax bar with `↵ Move to Line 2`; unified far-left `Alt+X` switcher; Zen Mode shortcut moved to `Ctrl+Alt+Z` on Linux/Windows (`F11` unchanged).

### Fixed
- **Duplicate Prompt History Merge & Inspect Empty-Trash Fallback:** Prevented `merge_session_prompt_history` from duplicating turns already recorded in `prompt_history`, and ensured `Empty Trash` while in Deck Inspect cleanly returns to Grid view.
- **Included from `1.3.x` Minor Series:** Cross-platform multiline command line-ending support (`LF`, Windows `CRLF`, classic `CR`, Unicode `\u{2028}`/`\u{2029}`); per-trigger ComfyUI dropdown anchor isolation & viewport-bounded Image Context Menu; eliminated Inspect/Lightbox Fit resize lag and per-frame disk dimension reads; app-wide 56-column / `400px` tooltip wrapping; immediate Gallery thumbnail hydration & full clickable Results context menu for pasted Vision images; reliable Image Edit & Upscale dispatch.

## [1.3.272] — 2026-12-30

### Highlights
- **Hybrid Multimodal Vision Input & 256K Context Ceiling (`Ctrl+V` Paste, Drag-and-Drop, All 4 Protocols & 1-Click Vision Actions — `Phase 1.3B`):** Attach up to 4 images per turn via clipboard paste (`Ctrl+V` / `⌘V`), mode-aware drag-and-drop, Prompt rail attach, Active Image `👁`, Lightbox `👁`, or right-click **Ask Vision** across **Ollama**, **OpenAI-Compatible**, **Anthropic**, and **Google Gemini** with live `/api/show` & `/props` vision detection, auto-`1536px` downscaling, 2-turn vision history pruning, persistent SQLite + clickable Results thumbnails, a **`256k` (`262144`)** context preset, built-in **`/describe`**, **`/critique`**, **`/reverse-prompt`** (auto-syncing to Living Active Prompt), and **`/compare`** (plus 1-click **`👁` Vision Compare** in Deck A/B Compare and 1-click **`👁 ↔ ✎`** flips between Vision, Edit, and Pose).
- **ComfyUI Image Edit, Subject-Agnostic Pose & Upscale Studio (`Alt+X` 5-Mode Bar, `{SUBJECT}` Safety Net, Mode-Aware Re-Render & 8 Bundled Templates — `Phase 1.3A` & `1.3C`):** Cycle the unified far-left `Alt+X` bar through **`LLM → Create → Edit → Pose → Upscale`** with dedicated tightened Providers tabs (`LLM | Create · Edit · Pose · Upscale | Semantic`), chained Image Edit (`native`, `0.5mp`–`4mp`), subject-agnostic Pose (`qwen-pose-quality` multi-angle `MultiSelectSubjectImages` & `qwen-pose-turbo` for people, animals, vehicles, products, or objects while leaving outfits/styling and custom paint/colorway finishes editable via `{SUBJECT}`), 1–4 pinned subject reference images, automatic post-render ComfyUI VRAM cache clearing, **mode-aware Re-render** across all 4 roles, and all **8** sanitized MOSS & Qwen templates embedded with balanced `0.85` Lightning LoRA strength across all 3 Qwen Turbo workflows.
- **Standardized `Studio` Slash Commands, Cross-Platform Multiline Contract & Workflow-Aware ComfyUI Prompt Linter:** Standardized backend-agnostic commands (**`/create-image`**, **`/edit-image`**, **`/pose-image`**, **`/upscale-image`**, **`/draw-image`**, **`/draft-prompt`**, **`/find-picture`**, **`/storyboard`**, **`/moodboard`**) under the **`Studio`** category with full cross-OS line-ending support (`LF`, Windows `CRLF`, classic `CR`, Unicode `\u{2028}`/`\u{2029}`), a steady Line-1/Line-2 syntax bar with 1-click **`↵ Move to Line 2`**, a 0-ms offline ComfyUI Prompt Linter (Qwen, MOSS, Pose `{SUBJECT}`), and a searchable `F1 → Commands` hub (`/commands`) with 1-click multiline Yank examples.
- **Fluid Full-Res Compare / Inspect / Lightbox, Toggleable Compare A/B Unassign, Per-Change Cherry-Pick `/proofread`, Multi-File Import & Standard Prompt Undo/Redo:** Upgraded Deck **Compare**, **Inspect**, and **Lightbox** to scale fluidly on a single frame at full resolution when maximized, added 1-click Compare A/B unassign toggling across Gallery, right-click menu, keyboard shortcuts, and Compare slot headers, added Normal Mode `/proofread` **per-change cherry-picking** (`✓`/`×`, `All`/`None`, `Apply (N/M)`, live preview), vertically stacked high-contrast Grammar & Spelling hover cards, multi-file Gallery import + OS drag-and-drop across Deck/Prompt/Document/Providers, customizable Prompt Undo/Redo (`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y`, macOS `⌘Z` / `⌘⇧Z`), bounded tooltip wrapping, and per-release-build monotonic build numbering.

### Added
- **Included from `1.3.x` Minor Series (`Phase 1.3A`, `1.3B` & `1.3C`):**
  - **Toggleable Compare A/B Unassign:** Clicking an already-assigned `a`/`b` button in Gallery, pressing `a`/`b` on the keyboard, clicking `Unassign Compare A/B ✓` in the right-click menu, or clicking `×` on Compare slot headers unassigns that slot cleanly (`Clear Compare` shows whenever either slot is assigned).
  - **ComfyUI Image Pose Studio:** `Alt+X` 5-mode top bar, `Alt+G → Pose` tab, `Focus` Pose icon, 1–4 pinned subject reference images, `{SUBJECT}` chip/safety net/linter/LLM guidance, `/pose-image`, and all 8 sanitized MOSS & Qwen sample templates embedded for first-run seeding (`0.85` Lightning LoRA across all 3 Qwen Turbo templates).
  - **Hybrid Multimodal Vision Chat & 256K Context:** 4-protocol multimodal wire encoding (Ollama, OpenAI-Compatible, Anthropic, Gemini), live vision probing, `Ctrl+V` / `⌘V` image paste, `/describe`, `/critique`, `/reverse-prompt`, `/compare`, 1-click Vision/Edit/Pose flips, Deck Compare 1-click `👁`, `1536px` downscaling, 2-turn history pruning, and `256k` (`262144`) context preset.
  - **Per-Change Cherry-Picking for Normal Mode `/proofread` & Mode-Aware Re-Render:** Interactive per-change approval cards (`✓`/`×`, `All`/`None`, `Apply (N/M)`, live materialized preview) in the Document panel, plus mode-aware Re-render across Create, Edit, Pose, and Upscale.
  - **ComfyUI Image Edit & Upscale Studio, Prompt Linter, `F1 → Commands`, Multi-File Import & Prompt Undo/Redo:** Chained Image Edit (`native`–`4mp`), Upscale workflows, 0-ms offline Qwen/MOSS/Pose prompt linter, categorized searchable Slash Commands Help hub with 1-click Yank examples, multi-file Gallery import + OS drag-and-drop across Deck/Prompt/Document/Providers, and customizable standard Prompt Undo/Redo.

### Changed
- **Automated Per-Build Manifest Syncing (`packaging/build.sh`):** Added `./packaging/build.sh` (`--install`, `--no-bump`, `--bump-only`) which automatically increments `<build>` in `Cargo.toml` (the sole source of truth across machines, forks, and CI) and syncs `Cargo.lock`, `PKGBUILD`, `Info.plist`, and `jinrai.wxs` before compiling—simplifying `build.rs` to read `CARGO_PKG_VERSION` directly with zero hidden counter files.
- **Included from `1.3.x` Minor Series:** Standardized `Studio` slash commands (`/create-image`, `/draw-image`, `/draft-prompt`, `/find-picture`, `/storyboard`, `/moodboard`; `/scaffold` in `Workspace`); tightened Providers & Credentials modal (`LLM | Create · Edit · Pose · Upscale | Semantic`); fluid full-resolution Compare/Inspect/Lightbox scaling; dedicated Active Image row & font-aware ComfyUI dropdown widths; vertically stacked Grammar/Spelling hover cards; steady multiline command syntax bar with `↵ Move to Line 2`; unified far-left `Alt+X` switcher; Zen Mode shortcut moved to `Ctrl+Alt+Z` on Linux/Windows (`F11` unchanged).

### Fixed
- **Included from `1.3.x` Minor Series:** Cross-platform multiline command line-ending support (`LF`, Windows `CRLF`, classic `CR`, Unicode `\u{2028}`/`\u{2029}`); per-trigger ComfyUI dropdown anchor isolation & viewport-bounded Image Context Menu; eliminated Inspect/Lightbox Fit resize lag and per-frame disk dimension reads; app-wide 56-column / `400px` tooltip wrapping; immediate Gallery thumbnail hydration & full clickable Results context menu for pasted Vision images; reliable Image Edit & Upscale dispatch.

## [1.3.271] — 2026-12-30

### Highlights
- **Hybrid Multimodal Vision Input & 256K Context Ceiling (`Ctrl+V` Paste, Drag-and-Drop, All 4 Protocols & 1-Click Vision Actions — `Phase 1.3B`):** Attach up to 4 images per turn via clipboard paste (`Ctrl+V` / `⌘V`), mode-aware drag-and-drop, Prompt rail attach, Active Image `👁`, Lightbox `👁`, or right-click **Ask Vision** across **Ollama**, **OpenAI-Compatible**, **Anthropic**, and **Google Gemini** with live `/api/show` & `/props` vision detection, auto-`1536px` downscaling, 2-turn vision history pruning, persistent SQLite + clickable Results thumbnails, a **`256k` (`262144`)** context preset, built-in **`/describe`**, **`/critique`**, **`/reverse-prompt`** (auto-syncing to Living Active Prompt), and **`/compare`** (plus 1-click **`👁` Vision Compare** in Deck A/B Compare and 1-click **`👁 ↔ ✎`** flips between Vision, Edit, and Pose).
- **ComfyUI Image Edit, Subject-Agnostic Pose & Upscale Studio (`Alt+X` 5-Mode Bar, `{SUBJECT}` Safety Net, Mode-Aware Re-Render & 8 Bundled Templates — `Phase 1.3A` & `1.3C`):** Cycle the unified far-left `Alt+X` bar through **`LLM → Create → Edit → Pose → Upscale`** with dedicated tightened Providers tabs (`LLM | Create · Edit · Pose · Upscale | Semantic`), chained Image Edit (`native`, `0.5mp`–`4mp`), subject-agnostic Pose (`qwen-pose-quality` multi-angle `MultiSelectSubjectImages` & `qwen-pose-turbo` for people, animals, vehicles, products, or objects while leaving outfits/styling and custom paint/colorway finishes editable via `{SUBJECT}`), 1–4 pinned subject reference images, automatic post-render ComfyUI VRAM cache clearing, **mode-aware Re-render** across all 4 roles, and all **8** sanitized MOSS & Qwen templates embedded with balanced `0.85` Lightning LoRA strength across all 3 Qwen Turbo workflows.
- **Standardized `Studio` Slash Commands, Cross-Platform Multiline Contract & Workflow-Aware ComfyUI Prompt Linter:** Standardized backend-agnostic commands (**`/create-image`**, **`/edit-image`**, **`/pose-image`**, **`/upscale-image`**, **`/draw-image`**, **`/draft-prompt`**, **`/find-picture`**, **`/storyboard`**, **`/moodboard`**) under the **`Studio`** category with full cross-OS line-ending support (`LF`, Windows `CRLF`, classic `CR`, Unicode `\u{2028}`/`\u{2029}`), a steady Line-1/Line-2 syntax bar with 1-click **`↵ Move to Line 2`**, a 0-ms offline ComfyUI Prompt Linter (Qwen, MOSS, Pose `{SUBJECT}`), and a searchable `F1 → Commands` hub (`/commands`) with 1-click multiline Yank examples.
- **Fluid Full-Res Compare / Inspect / Lightbox, Toggleable Compare A/B Unassign, Per-Change Cherry-Pick `/proofread`, Multi-File Import & Standard Prompt Undo/Redo:** Upgraded Deck **Compare**, **Inspect**, and **Lightbox** to scale fluidly on a single frame at full resolution when maximized, added 1-click Compare A/B unassign toggling across Gallery, right-click menu, keyboard shortcuts, and Compare slot headers, added Normal Mode `/proofread` **per-change cherry-picking** (`✓`/`×`, `All`/`None`, `Apply (N/M)`, live preview), vertically stacked high-contrast Grammar & Spelling hover cards, multi-file Gallery import + OS drag-and-drop across Deck/Prompt/Document/Providers, customizable Prompt Undo/Redo (`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y`, macOS `⌘Z` / `⌘⇧Z`), and bounded tooltip wrapping.

### Added
- **Toggleable Compare A/B Unassign Across Gallery, Context Menu, Shortcuts & Compare View:**
  - Clicking an already-assigned **`a`** or **`b`** button in Deck Gallery (or pressing `a`/`b` on the keyboard, or clicking **`Unassign Compare A ✓`** / **`Unassign Compare B ✓`** in the right-click Image Context Menu) now unassigns that slot cleanly without jumping out of Gallery, **`Clear Compare`** appears whenever *either* slot is assigned, and Deck Compare slot headers now include **`×`** buttons to unassign Slot A or Slot B directly.
- **Included from `1.3.x` Minor Series (`Phase 1.3A`, `1.3B` & `1.3C`):**
  - **ComfyUI Image Pose Studio:** `Alt+X` 5-mode top bar, `Alt+G → Pose` tab, `Focus` Pose icon, 1–4 pinned subject reference images, `{SUBJECT}` chip/safety net/linter/LLM guidance, `/pose-image`, and all 8 sanitized MOSS & Qwen sample templates embedded for first-run seeding (`0.85` Lightning LoRA across all 3 Qwen Turbo templates).
  - **Hybrid Multimodal Vision Chat & 256K Context:** 4-protocol multimodal wire encoding (Ollama, OpenAI-Compatible, Anthropic, Gemini), live vision probing, `Ctrl+V` / `⌘V` image paste, `/describe`, `/critique`, `/reverse-prompt`, `/compare`, 1-click Vision/Edit/Pose flips, Deck Compare 1-click `👁`, `1536px` downscaling, 2-turn history pruning, and `256k` (`262144`) context preset.
  - **Per-Change Cherry-Picking for Normal Mode `/proofread` & Mode-Aware Re-Render:** Interactive per-change approval cards (`✓`/`×`, `All`/`None`, `Apply (N/M)`, live materialized preview) in the Document panel, plus mode-aware Re-render across Create, Edit, Pose, and Upscale.
  - **ComfyUI Image Edit & Upscale Studio, Prompt Linter, `F1 → Commands`, Multi-File Import & Prompt Undo/Redo:** Chained Image Edit (`native`–`4mp`), Upscale workflows, 0-ms offline Qwen/MOSS/Pose prompt linter, categorized searchable Slash Commands Help hub with 1-click Yank examples, multi-file Gallery import + OS drag-and-drop across Deck/Prompt/Document/Providers, and customizable standard Prompt Undo/Redo.

### Changed
- **Included from `1.3.x` Minor Series:**
  - **Standardized, Backend-Agnostic Slash Commands & `Studio` Category:** Renamed `/comfy` → **`/create-image`**, `Comfy` → **`Studio`**, `/draw` → **`/draw-image`**, `/draft` → **`/draft-prompt`**, `/pic` → **`/find-picture`**, `/mood` → **`/storyboard`**, `/board` → **`/moodboard`**; moved `/scaffold` to **`Workspace`**; tightened and clarified command descriptions across `/` autocomplete, `F1 → Commands`, and docs.
  - **Tightened Providers & Credentials Modal (`Alt+A` / `Alt+G`):** Concise divider-grouped tabs (**`LLM` | `Create` · `Edit` · `Pose` · `Upscale` | `Semantic`**) with wrap protection, uniform `108px` label columns, uncluttered `Create` `Max MP` / `Workflows` rows, full Pose tab parity (including `.json` drop import), and responsive Discovery & Semantic Search rows.
  - **Fluid Full-Resolution Compare, Inspect & Lightbox Scaling, Dedicated Active Image Row, High-Contrast Hover Cards & Steady Multiline Syntax Bar:** Single-frame flex Fit scaling when maximized, dedicated Active Image row & font-aware ComfyUI dropdown widths, vertically stacked Grammar/Spelling hover cards, steady Line-1/Line-2 syntax bar with `↵ Move to Line 2`, unified far-left `Alt+X` mode switcher, and Zen Mode shortcut on Linux/Windows moved to `Ctrl+Alt+Z` (`F11` unchanged).

### Fixed
- **Cross-Platform Multiline Command Line-Ending Support (Linux, macOS & Windows):**
  - Hardened `parse_comfy_multiline_command`, live `inspect_command_at_cursor` signature help, and `extract_comfy_lint_segments` to handle LF (`\n`), Windows CRLF (`\r\n`), classic Mac bare CR (`\r`), and Unicode Line/Paragraph Separators (`\u{2028}`/`\u{2029}`) identically—preserving exact underline byte offsets and normalizing multi-paragraph bodies cleanly to LF.
- **Included from `1.3.x` Minor Series:** Per-trigger ComfyUI dropdown anchor isolation & viewport-bounded Image Context Menu; eliminated Inspect/Lightbox Fit resize lag and per-frame disk dimension reads; app-wide 56-column / `400px` tooltip wrapping; immediate Gallery thumbnail hydration & full clickable Results context menu for pasted Vision images; reliable Image Edit & Upscale dispatch.

## [1.3.270] — 2026-12-30

### Highlights
- **Standardized, Backend-Agnostic Slash Commands & `Studio` Category:** Replaced vendor-specific `/comfy` with **`/create-image`** (completing the uniform `/create-image`, `/edit-image`, `/pose-image`, `/upscale-image` quartet), renamed the **`Comfy`** command category to **`Studio`**, renamed `/draw` → **`/draw-image`**, `/draft` → **`/draft-prompt`**, `/pic` → **`/find-picture`**, `/mood` → **`/storyboard`**, and `/board` → **`/moodboard`**, moved **`/scaffold`** to **`Workspace`**, and tightened command descriptions across `/` autocomplete, `F1 → Commands`, and docs.
- **ComfyUI Image Pose Studio (`Alt+X` 5-Mode Bar, `/pose-image`, `{SUBJECT}` Safety Net & 8 Bundled Templates — `Phase 1.3C`):** First-class **Image Pose** alongside **Create**, **Edit**, and **Upscale** in the unified far-left `Alt+X` top bar (`LLM → Create → Edit → Pose → Upscale`) and Providers (`Alt+G → Image Pose`), complete with a dedicated `Focus` Pose icon, 1–4 pinned subject reference images, subject-agnostic bundled `qwen-pose-quality` (multi-angle `MultiSelectSubjectImages`) and `qwen-pose-turbo` templates (for people, animals, vehicles, products, or objects while leaving outfits/styling and custom paint/colorway finishes editable by your scene prompt), clickable `+ {SUBJECT}` / `✓ {SUBJECT}` chip, auto-prepend `{SUBJECT}` safety net, offline linter checks, multiline `/pose-image`, and all **8** sanitized MOSS & Qwen templates embedded with balanced `0.85` Lightning LoRA strength across all three Qwen Turbo workflows.
- **Hybrid Multimodal Vision Input & 256K Context Ceiling (`Ctrl+V` Paste, Drag-and-Drop, All 4 Protocols & 1-Click Vision Actions — `Phase 1.3B`):** Attach up to 4 images per turn via clipboard paste (`Ctrl+V` / `⌘V`), mode-aware drag-and-drop, Prompt rail attach, Active Image `👁`, Lightbox `👁`, or right-click **Ask Vision** across **Ollama**, **OpenAI-Compatible**, **Anthropic**, and **Google Gemini** with live `/api/show` & `/props` vision detection, auto-`1536px` downscaling, 2-turn vision history pruning, persistent SQLite + clickable Results thumbnails, a **`256k` (`262144`)** context preset, built-in **`/describe`**, **`/critique`**, **`/reverse-prompt`** (auto-syncing to Living Active Prompt), and **`/compare`** (plus 1-click **`👁` Vision Compare** in Deck A/B Compare and 1-click **`👁 ↔ ✎`** flips between Vision, Edit, and Pose).
- **ComfyUI Image Edit & Upscale Studio, Mode-Aware Re-Render, Fluid Full-Res Compare / Inspect & Per-Change Cherry-Pick `/proofread` (`Phase 1.3A` + Polish):** Dedicated **Image Create**, **Image Edit**, **Image Pose**, and **Image Upscale** provider tabs (`Alt+G`), chained Image Edit mode (`native`, `0.5mp`–`4mp`), dedicated full-width **Active Image** row, multiline `/create-image`, `/edit-image`, `/pose-image`, `/draw-image`, and `/draft-prompt` commands with a steady Line-1/Line-2 syntax bar and 1-click **`↵ Move to Line 2`**, automatic post-render ComfyUI VRAM cache cleanup, **mode-aware Re-render** across all 4 ComfyUI roles, **fluid full-resolution Deck A/B Compare, Inspect & Lightbox** scaling, Normal Mode `/proofread` **per-change cherry-picking** (`✓`/`×`, `All`/`None`, `Apply (N/M)`, live preview), vertically stacked high-contrast Grammar & Spelling hover cards, 0-ms offline ComfyUI Prompt Linter, searchable `F1 → Commands` hub, multi-file Gallery import & OS drag-and-drop, customizable Prompt Undo/Redo, and bounded tooltip wrapping.

### Added
- **Included from `1.3.x` Minor Series (`Phase 1.3A`, `1.3B` & `1.3C`):**
  - **ComfyUI Image Pose Studio:** `Alt+X` 5-mode top bar (`LLM → Create → Edit → Pose → Upscale`), `Alt+G → Image Pose` tab, `Focus` Pose icon, 1–4 pinned subject reference images, `{SUBJECT}` chip/safety net/linter/LLM guidance, `/pose-image`, and all 8 sanitized MOSS & Qwen sample workflows embedded for first-run seeding (`0.85` Lightning LoRA across all 3 Qwen Turbo templates).
  - **Hybrid Multimodal Vision Chat & 256K Context:** 4-protocol multimodal wire encoding (Ollama, OpenAI-Compatible, Anthropic, Gemini), live vision probing, `Ctrl+V` / `⌘V` image paste, `/describe`, `/critique`, `/reverse-prompt`, `/compare`, 1-click Vision/Edit/Pose flips, Deck Compare 1-click `👁`, `1536px` downscaling, 2-turn history pruning, and `256k` (`262144`) context preset.
  - **Per-Change Cherry-Picking for Normal Mode `/proofread` & Mode-Aware Re-Render:** Interactive per-change approval cards (`✓`/`×`, `All`/`None`, `Apply (N/M)`, live materialized preview) in the Document panel, plus mode-aware Re-render across Create, Edit, Pose, and Upscale.
  - **ComfyUI Image Edit & Upscale Studio, Prompt Linter, `F1 → Commands`, Multi-File Import & Prompt Undo/Redo:** Chained Image Edit (`native`–`4mp`), Upscale workflows, 0-ms offline Qwen/MOSS/Pose prompt linter, categorized searchable Slash Commands Help hub with 1-click Yank examples, multi-file Gallery import + OS drag-and-drop across Deck/Prompt/Document/Providers, and customizable standard Prompt Undo/Redo (`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y`, macOS `⌘Z` / `⌘⇧Z`).

### Changed
- **Standardized, Backend-Agnostic Slash Commands & `Studio` Category:**
  - Renamed `/comfy` → **`/create-image`** (completing the uniform `/create-image`, `/edit-image`, `/pose-image`, `/upscale-image` quartet) and renamed the **`Comfy`** command category to **`Studio`** across `/` autocomplete and `F1 → Commands`.
  - Renamed `/draw` → **`/draw-image`**, `/draft` → **`/draft-prompt`**, `/pic` → **`/find-picture`**, `/mood` → **`/storyboard`**, and `/board` → **`/moodboard`** (clean cut with no legacy clutter).
  - Moved **`/scaffold`** from `Writing` to **`Workspace`**, removed redundant inline usage syntax and leftover `"AI"` phrasing across slash-command descriptions, and clarified `/open` (external OS app), `/history` (`.jinrai-backups/` snapshots), and `/edit` (local editor) vs `/write` (assisted document edits).
- **Tightened Providers & Credentials Modal Layout (`Alt+A` / `Alt+G`):**
  - Shortened the 6 Providers tab labels to crisp, grouped controls (**`LLM` | `Create` · `Edit` · `Pose` · `Upscale` | `Semantic`**) with flex-wrap protection so tabs never overflow at any font scale or window width.
  - Unified label columns (`108px`), split the crowded ComfyUI Create `Max MP / Thumb px / Workflows` row into two clean rows, brought the **Pose** tab to full layout parity with **Edit** and **Upscale** (including `.json` drag-and-drop import, detected-defaults pill, inline `Negative…`, and empty-state guidance), and enabled responsive wrapping across Discovery and Semantic Search rows.
- **Included from `1.3.x` Minor Series:** Fluid full-resolution Deck Compare, Inspect & Lightbox scaling; dedicated full-width Active Image row & font-aware ComfyUI dropdown widths; vertically stacked high-contrast Grammar & Spelling hover cards; steady multiline command syntax bar with 1-click `↵ Move to Line 2`; unified far-left `Alt+X` mode switcher; Zen Mode shortcut moved to `Ctrl+Alt+Z` on Linux & Windows (`F11` unchanged).

### Fixed
- **Included from `1.3.x` Minor Series:** Per-trigger ComfyUI dropdown anchor isolation & viewport-bounded Image Context Menu; eliminated Inspect/Lightbox Fit resize lag and per-frame disk dimension reads; app-wide 56-column / `400px` tooltip wrapping; immediate Gallery thumbnail hydration & full Results context menu for pasted Vision images; reliable Image Edit & Upscale dispatch.

## [1.3.269] — 2026-12-30

### Highlights
- **ComfyUI Image Pose Studio (`Alt+X` 5-Mode Bar, `/pose-image`, `{SUBJECT}` Safety Net & 8 Bundled Templates — `Phase 1.3C`):** Added first-class **Image Pose** alongside **Create**, **Edit**, and **Upscale** in the unified far-left `Alt+X` top bar (`LLM → Create → Edit → Pose → Upscale`) and Providers (`Alt+G → Image Pose`), complete with a dedicated `Focus` Pose icon, 1–4 pinned subject reference images (keeping original likeness locked across repeated renders), subject-agnostic bundled `qwen-pose-quality` (multi-angle `MultiSelectSubjectImages`) and `qwen-pose-turbo` templates (for people, animals, vehicles, products, or objects while leaving outfits/styling and custom paint/colorway finishes editable by your scene prompt), a clickable `+ {SUBJECT}` / `✓ {SUBJECT}` chip, auto-prepend `{SUBJECT}` safety net, offline linter checks, multiline `/pose-image`, and all **8** sanitized MOSS & Qwen templates embedded for first-run seeding with balanced `0.85` Lightning LoRA strength across all three Qwen Turbo workflows.
- **Hybrid Multimodal Vision Input & 256K Context Ceiling (`Ctrl+V` Paste, Drag-and-Drop, All 4 Protocols & 1-Click Vision Actions — `Phase 1.3B`):** Attach up to 4 images per turn via clipboard paste (`Ctrl+V` / `⌘V`), mode-aware drag-and-drop, Prompt rail attach, Active Image `👁`, Lightbox `👁`, or right-click **Ask Vision** across **Ollama**, **OpenAI-Compatible**, **Anthropic**, and **Google Gemini** with live `/api/show` & `/props` vision detection, auto-`1536px` downscaling, 2-turn vision history pruning, persistent SQLite + clickable Results thumbnails, a **`256k` (`262144`)** context preset, built-in **`/describe`**, **`/critique`**, **`/reverse-prompt`** (auto-syncing to Living Active Prompt), and **`/compare`** (plus 1-click **`👁` Vision Compare** in Deck A/B Compare and 1-click **`👁 ↔ ✎`** flips between Vision, Edit, and Pose).
- **ComfyUI Image Edit & Upscale Studio, Mode-Aware Re-Render & Fluid Full-Res Compare / Inspect (`Phase 1.3A` + Polish):** Dedicated **Image Create**, **Image Edit**, **Image Pose**, and **Image Upscale** provider tabs (`Alt+G`), chained Image Edit mode (`native`, `0.5mp`–`4mp`), dedicated full-width **Active Image** row paired with Active Prompt, multiline **`/edit-image`**, **`/pose-image`**, and **`/upscale-image`** slash commands with a steady Line-1/Line-2 syntax bar and 1-click **`↵ Move to Line 2`**, automatic post-render ComfyUI VRAM cache cleanup, **mode-aware Re-render** across all 4 ComfyUI roles, and **fluid full-resolution Deck A/B Compare & Inspect** scaling cleanly to fill maximized panes and windows.
- **Per-Change Cherry-Pick `/proofread` Review, Workflow-Aware ComfyUI Prompt Linter, Slash Commands Help Hub (`F1 → Commands`), Multi-File Gallery Import & Standard Prompt Undo/Redo:** Added interactive per-change cherry-picking (`✓`/`×`, `All`/`None`, `Apply (N/M)`, live preview) to Normal Mode `/proofread` & text approvals, vertically stacked high-contrast Grammar & Spelling hover cards, a 0-ms offline ComfyUI prompt linter for **Qwen-Image**, **MOSS-Image**, **Image Pose**, and generic workflows, a searchable 6th `F1 → Commands` tab (`/commands`) covering all **42** slash commands with 1-click Yank multiline examples, multi-file Gallery import & OS drag-and-drop across Deck/Prompt/Document/Providers, customizable standard Prompt Undo/Redo (`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y`, macOS `⌘Z` / `⌘⇧Z`), and app-wide bounded tooltip wrapping.

### Added
- **ComfyUI Image Pose Workflow (`WorkflowRole::Pose`, `Alt+X` 5-Mode Bar, `/pose-image` & `{SUBJECT}` Safety Net — `Phase 1.3C`):**
  - First-class **Image Pose** role alongside Create, Edit, and Upscale: cycles through the far-left top bar (`LLM → Create → Edit → Pose → Upscale` via `Alt+X`) with canvas Aspect Ratio, Megapixels, Batch, Steps, CFG, Sampler, Scheduler, and Negative Prompt controls, a dedicated **`Image Pose`** tab in Providers (`Alt+G`), a crisp **`Focus`** Pose icon across all Pose controls, and subject-agnostic bundled **`qwen-pose-quality.json`** (multi-angle `MultiSelectSubjectImages`) and **`qwen-pose-turbo.json`** templates that work across people, animals, vehicles, products, and objects—preserving structural identity while leaving outfits/styling and custom paint/colorway finishes open to your scene prompt.
  - **Pose Reference Strip (`jinrai-pose-image-bar`) & Persistent Subject Pinning:** Arm 1–4 subject reference images from the right-click **Image Context Menu**, **Active Image** row, **Lightbox**, **Vision strip flip**, or mode-aware Prompt drag-and-drop. Unlike chained Image Edit, Pose keeps your original subject reference(s) pinned across repeated renders so subject likeness never drifts while updating the **Active Image** to each new output.
  - **`{SUBJECT}` Token Safety Net, Live Chip, Linter & LLM Awareness:** Automatically traces linked prompt graphs (`TextEncodeQwenImage21Multi` → `StringReplace` → `StringConcatenate` → `PrimitiveStringMultiline`), provides a clickable **`+ {SUBJECT}` / `✓ {SUBJECT}`** chip in the Pose strip, normalizes lowercase `{subject}` → `{SUBJECT}` and auto-prepends `{SUBJECT}, ` if omitted at dispatch, flags missing `{SUBJECT}` in the offline ComfyUI Linter while exempting `{SUBJECT}` / `{image1}` / `<image1>` from typo rules, and guides LLMs to preserve `{SUBJECT}` verbatim without re-describing locked baseline traits from the reference photo.
  - **Multiline `/pose-image [workflow] [aspect] [mp] [batch] ↵ <prompt>` Slash Command:** Full typed signature completions, strict Line-1/Line-2 contract, and searchable examples in `F1 → Commands` & Global Search (`Ctrl+Shift+F`) (42 primary slash commands total).
- **Per-Change Cherry-Picking for Normal Mode `/proofread` & Text Approvals:**
  - Reviewing `/proofread` or rewrite proposals in Normal Mode now opens interactive per-change cards inside the **Document** approval panel with surrounding context, individual **`✓` / `×`** accept/skip toggles, **`All` / `None`** bulk controls, live **`Apply (N/M)`** counter, and a live materialized preview—matching Zen Mode's cherry-pickable inline redlines.
- **Mode-Aware ComfyUI Re-render Across All 4 Roles:**
  - Re-rendering from Results (`[◈ Re-render]`), Gallery/Deck right-click (`Re-render` / `r`), Timeline (`Re-render`), `/render`, natural `"re-render"`, `/draw` auto-render, and `Alt+Enter` now honors the active ComfyUI mode (**Create**, **Edit**, **Pose**, or **Upscale**) and dispatches the matching pipeline automatically.
- **All 8 Bundled ComfyUI Templates Embedded for First-Run Seeding:**
  - Added sanitized **`qwen-edit-quality.json`** and **`qwen-edit-turbo.json`** alongside the Create and Pose templates in `SAMPLE_COMFY_WORKFLOWS` (8 templates total) and standardized Lightning LoRA strength at **`0.85`** across all three Qwen Turbo templates (`qwen-turbo`, `qwen-edit-turbo`, `qwen-pose-turbo`).
- **Included from `1.3.x` Minor Series (`Phase 1.3A` & `1.3B`):**
  - **Hybrid Multimodal Vision Chat & 256K Context:** 4-protocol multimodal wire encoding across Ollama, OpenAI-Compatible, Anthropic, and Google Gemini; live `/api/show` & `llama-server /props` vision probing; `Ctrl+V` / `⌘V` clipboard image paste; Vision attachment strip with 1-click **`/describe`**, **`/critique`**, **`/reverse-prompt`**, **`/compare`**, and `👁 ↔ ✎` Edit/Pose flips; Deck Compare 1-click **`👁` Compare A & B**; `1536px` auto-downscaling, 2-turn vision history pruning, persistent SQLite + Results thumbnails, and `256k` (`262144`) context preset.
  - **ComfyUI Image Edit & Upscale Studio:** Dedicated **Image Create**, **Image Edit**, and **Image Upscale** tabs in Providers (`Alt+G`), chained Image Edit strip (`native`–`4mp`), multiline `/edit-image` & `/upscale-image` commands, and post-render ComfyUI VRAM cache clearing.
  - **Workflow-Aware ComfyUI Image-Prompt Linter:** 0-ms offline pure-Rust linter for Qwen-Image, MOSS-Image, Image Pose, and generic workflows plugged into Hover Cards, `Ctrl+Space`, `F8` Triage Walk Bar, `/preflight`, and an amber `⚠ N` pill on LLM-generated ```` ```prompt ```` cards.
  - **Slash Commands Help Popover (`F1 → Commands` & `/commands`), Multi-File Gallery Import & Standard Prompt Undo/Redo:** Categorized searchable slash-command reference with 1-click Yank multiline examples indexed into `app_guide_fts`; Gallery **Import** + native OS drag-and-drop across Deck, Prompt, Document, and Providers; customizable Prompt Undo/Redo (`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y`, macOS `⌘Z` / `⌘⇧Z`).

### Changed
- **Fluid Full-Resolution Deck A/B Compare, Inspect & Lightbox Scaling:**
  - Upgraded **Deck → Compare**, **Deck → Inspect**, and **Image Lightbox** (at Fit zoom) to scale fluidly on a single frame via native flex layout to fill maximized panes and windows at full image resolution while docking bounded scrollable parameter-diff and prompt strips cleanly at the bottom.
- **Dedicated Active Image Row & Font-Aware ComfyUI Dropdown Widths:**
  - Promoted the **Active Image** strip into its own full-width row above Prompt (with thumbnail Lightbox preview and quick actions) and dynamically sized ComfyUI workflow, aspect-ratio, edit-resolution, and upscale-scale dropdown triggers to fit active UI font size and label length without clipping.
- **Vertically Stacked, High-Contrast Grammar & Spelling Hover Cards:**
  - Stacked every Grammar and Spelling suggestion onto its own full-width vertical row separated from utility buttons, using high-contrast themed surfaces with clear `Apply` cues for immediate readability.
- **Steady Multiline Command Syntax Bar with 1-Click `↵ Move to Line 2`:**
  - Prevented Line-1 option chips from flashing on Space when typing prose for multiline commands (`/comfy`, `/edit-image`, `/pose-image`, `/draw`, `/draft`), showing an un-truncated amber hint and a 1-click **`↵ Move to Line 2`** fix button instead.
- **Included from `1.3.x` Minor Series:** Unified far-left Top Bar Mode Switcher (`Alt+X`) with Refresh positioned between Provider and Model dropdowns; Zen Mode shortcut on Linux & Windows moved to `Ctrl+Alt+Z` (`F11` unchanged) to free `Ctrl+Shift+Z` for Prompt Redo; strict Line-1/Line-2 multiline Comfy prompt contract.

### Fixed
- **Per-Trigger Dropdown Anchor Isolation & Viewport-Bounded Image Context Menu:**
  - Isolated top-bar ComfyUI dropdown triggers from Prompt-strip Edit/Pose dropdown triggers so clicking a top-bar selector never opens or highlights the strip above Prompt, and bounded the right-click Image Context Menu to viewport height with smooth scrolling.
- **Inspect Resize Lag & Per-Frame Disk Reads:**
  - Eliminated jerky 1-frame-lagged resizing when maximizing Deck Inspect or Lightbox at Fit zoom and removed per-frame synchronous `read_image_dimensions` disk reads from Inspect rendering.
- **Included from `1.3.x` Minor Series:** App-wide 56-column / `400px` tooltip wrapping preventing off-screen clipping; immediate Gallery thumbnail hydration and full clickable Results context menu for pasted Vision images; reliable Image Edit & Upscale dispatch (selected Upscale workflow only, hybrid upscaler scale overrides, clean syntax-popup dismissal, and LLM edit-loop guards).

## [1.3.268] — 2026-12-30

### Highlights
- **Hybrid Multimodal Vision Input & 256K Context Ceiling (`Ctrl+V` Paste, Drag-and-Drop, All 4 Protocols & 1-Click Vision Actions):** Attach up to 4 images per turn via clipboard paste (`Ctrl+V` / `⌘V`), mode-aware drag-and-drop, Prompt rail attach, Active Image `👁`, Lightbox `👁`, or right-click **Ask Vision** — working across **Ollama**, **OpenAI-Compatible**, **Anthropic**, and **Google Gemini** with live `/api/show` vision capability detection, automatic `1536px` downscaling, 2-turn vision history pruning, persistent SQLite + Results thumbnails (with right-click menu & Lightbox), and a **`256k` (`262144`)** context preset. Includes built-in **`/describe`**, **`/critique`**, **`/reverse-prompt`** (auto-syncing straight into the Living Active Image Prompt), and **`/compare`** (plus a **1-click `👁` Vision Compare** button in Deck A/B Compare and **1-click `👁 ↔ ✎` Vision / ComfyUI Edit flip** buttons).
- **ComfyUI Image Edit & Upscale Studio (`Alt+X` 4-Mode Bar, Active Image, `/edit-image` & `/upscale-image`):** Expanded the ComfyUI pipeline with dedicated **Image Create**, **Image Edit**, and **Image Upscale** tabs in Providers (`Alt+G`), a unified 4-mode far-left top-bar switcher (`LLM → Create → Edit → Upscale` via `Alt+X`), chained **Image Edit** mode (`Editing: <file>`) with resolution targets (`native`, `0.5mp`–`4mp`), **Living Active Image** chip paired with Active Prompt, multiline **`/edit-image`** and **`/upscale-image`** slash commands with live typed signature completions, automatic post-render ComfyUI VRAM cache clearing, and bundled `qwen-edit-quality` / `qwen-edit-turbo` templates.
- **Workflow-Aware ComfyUI Image-Prompt Linter, Dedicated Slash Commands Help (`F1 → Commands`), Multi-File Gallery Import & Standard Prompt Undo/Redo:** Added a 0-ms offline ComfyUI prompt linter for **Qwen-Image**, **MOSS-Image**, and generic workflows; a dedicated searchable **Slash Commands & Examples** tab (`F1 → Commands` / `?` in `/` popup / `/commands`) with category chips and 1-click multiline Yank examples; multi-file Gallery import & native OS drag-and-drop across Deck, Prompt, Document, and Providers; standard customizable **Prompt Undo/Redo** (`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y` on Linux & Windows, `⌘Z` / `⌘⇧Z` on macOS); and app-wide bounded tooltip wrapping.

### Added
- **Hybrid Multimodal Vision Chat & 256K Context (`Phase 1.3B`):**
  - Full 4-protocol multimodal wire encoding across **Ollama** (`images`), **OpenAI-Compatible** (`image_url` data URIs), **Anthropic** (`image` base64 blocks), and **Google Gemini** (`inlineData`), with live `/api/show` and `llama-server /props` vision capability probing cached alongside thinking capabilities (never silently swaps models).
  - **Vision Attachment Strip** above Prompt (`👁 Vision (N/4):` ready badge vs amber `No Vision:` warning), clickable thumbnails, remove `×`, 1-click **`✎`** flip into chained ComfyUI Image Edit (and matching **`👁`** flip back on the Image Edit strip), plus automatic `1536px` long-edge downscaling and 2-turn vision history pruning.
  - **4 Vision Slash Commands & 1-Click Actions:** **`/describe [focus]`**, **`/critique [focus]`**, **`/reverse-prompt [qwen|moss|flux|sdxl|general] [notes]`** (emits a fenced ```` ```prompt ```` card that auto-syncs to Living Active Prompt), and **`/compare [focus]`** (auto-loads Deck A/B images + ComfyUI parameter diffs). Accessible via compact icon buttons on the Vision strip, right-click **Image Context Menu**, and the **1-click `👁` Compare A & B** button in Deck Compare.
  - **Clipboard Image Paste (`Ctrl+V` / `⌘V`):** Paste screenshots or copied image files directly into the Prompt editor while preserving normal plain-text paste untouched; persisted per-turn in SQLite (`turns.images_json`) and rendered in Results as linked clickable thumbnails.
  - **256K Max Context Preset:** Added `256k` (`262144`) to `Ctx` presets for modern long-context vision models.
- **ComfyUI Image Edit & Upscale Studio (`Phase 1.3A`):**
  - Dedicated **Image Create**, **Image Edit**, and **Image Upscale** provider tabs (`Alt+G`), 4-mode `Alt+X` top configuration bar (`LLM → Create → Edit → Upscale`), **Living Active Image** chip (`👁` Ask Vision, `✎` Edit, `Scaling` Upscale, `×` Clear), chained Image Edit bar with workflow & MP (`native`–`4mp`) pickers, and post-render ComfyUI cache cleanup.
  - Typed multiline **`/edit-image [workflow] [mp] [batch]`** (Line 2+: edit instruction) and **`/upscale-image [workflow] [scale]`** slash commands, plus bundled `qwen-edit-quality.json` and `qwen-edit-turbo.json` workflow templates.
- **Workflow-Aware ComfyUI Image-Prompt Linter (`Qwen-Image`, `MOSS-Image` & Generic Workflows):**
  - Runs automatically in `< 0.2 ms` (100% offline pure Rust) inside **Prompt** drafts whenever Diffusion is armed, `/comfy`/`/draw`/`/draft` is typed, or a fenced ```` ```prompt ```` block is present—and stays completely quiet during normal chat or document writing when Diffusion is OFF.
  - Catches legacy SD `(word:1.3)` / `((...))` weight syntax and buzzword spam (`8k`, `masterpiece`, `best quality`, `trending on artstation` — always skipping text inside straight `"..."` quotes), meta-directive filler preambles, negative-prompt leakage, contradictory visual directives, domain typos (`bokeh`, `chiaroscuro`, `gouache`, `vignette`, `silhouette`, `terracotta`, etc.), Qwen-Image unquoted signage, structural `Subject:`/bullet bleed, and MOSS-Image hype adjectives & >160-word bloat.
  - Plugs straight into **Hover Cards**, **`Ctrl+Space`**, **`F8` / `]s` / `[s` Triage Walk Bar**, and **`/preflight`**, plus an unobtrusive amber **`⚠ N`** lint pill on LLM-generated ```` ```prompt ```` cards in Results.
- **Dedicated Slash Commands Help Popover (`F1 → Commands` & `/commands`):**
  - Added a 6th tab to the `F1` Help hub (also reachable via `?` inside the `/` popup, `/commands`, `/help`, and searchable in Global Search `Ctrl+Shift+F` / `/guide`) displaying all 41 slash commands by category (**Comfy**, **Vision**, **Web**, **Workspace**, **Dataspace**, **Tables**, **Creative**, **Writing**, **App**) with live search and 1-click **Yank** multiline examples.
  - Indexed every slash command's usage examples, Vision playbooks, ComfyUI Edit/Upscale playbooks, and the Slash Commands Help hub into SQLite `app_guide_fts` for instant Global Search & `/guide` discovery.
- **Multi-File Gallery Import & Native OS Drag-and-Drop:**
  - Added **Import** buttons in Deck Gallery header and empty state, plus native OS drag-and-drop (`ExternalPaths`) across **Deck** (multi-image import), **Prompt** (mode-aware: attaches Vision images in LLM/Create/Upscale mode, arms chained Image Edit on single-image drop in Edit mode), **Document** (attaches dropped folders or imports Markdown files), and **Providers ComfyUI** workflow tabs.
- **Customizable Standard Prompt Undo / Redo Shortcuts:**
  - Registered **`Ctrl+Z`** (Undo) and **`Ctrl+Shift+Z` / `Ctrl+Y`** (Redo) on Linux & Windows (macOS **`⌘Z` / `⌘⇧Z`**) as first-class customizable actions in `Ctrl+/`.

### Changed
- **Unified Top Bar Mode Switcher & Refresh Placement:** Combined the far-left mode indicator (`LLM` / `Create` / `Edit` / `Upscale`) and mode switcher (`⇄`) into a single far-left control (`Alt+X`), and positioned the model/workflow Refresh button directly between the Provider/Server and Model/Workflow dropdowns.
- **Zen Mode Shortcut on Linux & Windows Moved to `Ctrl+Alt+Z` (`F11` unchanged):** Freed `Ctrl+Shift+Z` on Linux & Windows for standard Prompt Redo while keeping Linux/Windows symmetrical with macOS (`⌘⌥Z`).
- **Strict Multiline Comfy Prompt Contract:** Enforced Line 1 settings / Line 2+ prompt body for `/comfy`, `/edit-image`, `/draw`, and `/draft` to prevent accidental LLM fallthrough or prompt-setting collisions.

### Fixed
- **App-Wide Tooltip Wrapping & Overflow Prevention:** Added automatic 56-column wrapping and a `400px` max-width cap across all tooltips so long prompts, file paths, and Active Image hints never clip off-screen.
- **Immediate Gallery Thumbnails & Full Results Context Menu for Pasted Vision Images:** Fixed pasted/dropped Vision images showing a placeholder icon in Gallery by triggering async thumbnail hydration (`hydrate_visible_deck_items`) immediately on attach, and fixed user-attached Vision images in Results to emit linked Markdown images (`[![fname](uri)](uri)`) so right-click Image Context Menu and double-click Lightbox work identically to ComfyUI renders.
- **Image Edit & Upscale Dispatch Reliability:** Fixed right-click Upscale to use only the active selected Upscale workflow, fixed scale-factor overrides on hybrid upscalers, prevented `/comfy` syntax popups from lingering after edits, and guarded against LLM edit loops.

## [1.2.267] — 2026-12-29

### Highlights
- **Full User-Customizable Keyboard Shortcuts Across Shortcuts, Prompt Vim & Lexicon (`Ctrl+/` / `⌘/`) & Rectangle-Safe macOS Defaults:** Click any shortcut pill across all three reference tabs (**165 actions** — global chords, case-sensitive Prompt Vim Normal/Visual keys, Lexicon popover chords, and Deck/Lightbox/Spark keys) to rebind live with zero restart, persistent `[keybindings]` in `config.toml`, scope-aware `⚠` conflict detection with 1-click **Swap / Rebind Other / Undo**, and per-shortcut, per-tab (**`Reset <Tab>`**), and **`Reset All`** controls. Moved colliding macOS defaults off Rectangle's `⌃⌥` namespace onto **`⌃⇧D`** (Document panel), **`⌃⇧V`** (Prompt Vim), and **`⌃⇧P`/`⌃⇧N`** (Prompt History) while leaving Linux and Windows untouched.
- **Semantic Search Overhaul — 100% Offline, 0-VRAM Pure-Rust CPU Engine (`Model2Vec` + `Candle CPU` + Hybrid Cascade):** Built a strictly offline, zero-VRAM, pure-Rust CPU semantic search engine (`Alt+A → Semantic Search`) with independent dual-model SQLite + RAM caches, zero mid-session Ollama VRAM eviction, zero-freeze throttled background indexing, cleaner **`Smart`** / **`Companion`** terminology, and `Alt+Enter` (`⌥Enter`) keyboard **Smart Lookup** inside Lexicon (`Alt+L`).
- **Phase 1.2 — Typed Command IDE, Dataspace v2 Prose Depth & Scoped Global Search:** Live typed slash-command signature strip with semantic badges (`[document]`, `[section]`, `[paragraph]`, `[sentence]`, `[word]`, `[column]`, `[row]`, `[cell]`) across Prompt, `Alt+I`, and Zen Companion, Rust-validated ```` ```jinrai-action ```` blocks, full-word Dataspace v2 prose navigation & range slicing, and **`All` | `Guides` | `Workspace` | `Sessions` | `Meta`** scope filter tabs in Global Search (`Ctrl+Shift+F`).

### Added
- **Full User-Customizable Keyboard Shortcuts Across Shortcuts, Prompt Vim & Lexicon (`Ctrl+/` / `⌘/` & `[keybindings]` in `config.toml`):**
  - Click any shortcut badge across all three reference tabs — **Shortcuts** (all 92 global chords including readline `Ctrl+W`/`Ctrl+U`, popup navigation `Ctrl+J`/`K`, paste, and `Ctrl+[`), **Prompt Vim** (all 48 case-sensitive Normal/Visual keys & writing-ladder commands, respecting literal targets like `fa`/`rx`/`ciw`), and **Lexicon** (Lexicon popover chords plus all 22 Deck, Lightbox & Spark single-key controls) — to record a new key or combo live with instant hot-reload (no restart required) and automatic persistence to `[keybindings]` in `config.toml`.
  - **Scope-Aware Conflict Detection & 1-Click Resolution:** Collisions are checked strictly per scope (`Global`, `Lexicon`, case-sensitive `VimNormal`, `Deck`, `Spark`), highlighting colliding pills persistently with amber **`⚠`** badges and a live header conflict counter, plus an interactive banner with 1-click **`⇄ Swap`**, **`Rebind <Other>`**, and **`↺ Undo`**.
  - **Granular Reset Controls:** Press `Esc` to cancel recording without closing the modal, `Backspace` or per-row `↺` to reset a single shortcut, **`Reset <Tab> (N)`** to reset only the active tab, or **`Reset All (N)`** to restore every tab to defaults.
- **Included from `1.2.x` Minor Series:** Offline 0-VRAM pure-Rust CPU Semantic Search (`Model2Vec` Fast, `Candle CPU` Precision, and two-stage Hybrid Cascade with dual-model caches), `Alt+Enter` (`⌥Enter`) Lexicon Smart Lookup, Typed Command IDE & Rust-validated ```` ```jinrai-action ```` blocks, Dataspace v2 (`paragraph`/`sentence`/`word`/`column` depth & ranges), and Global Search scope tabs (`Ctrl+Shift+F`).

### Changed
- **Rectangle-Safe macOS Default Shortcuts (`⌃⇧` instead of `⌃⌥`):** Moved the colliding macOS defaults off Rectangle's Default `⌃⌥` namespace — **Toggle Document panel** (`⌃⇧D`), **Toggle Prompt Vim mode** (`⌃⇧V`), and **Prompt History Prev/Next** (`⌃⇧P` / `⌃⇧N`) — leaving Linux and Windows shortcuts 100% unchanged.
- **Included from `1.2.x` Minor Series:** Removed Ollama/OpenAI/Gemini semantic backends in favor of 100% offline CPU indexing, widened `Alt+A` Providers modal to `820px` with dedicated `Semantic Search` tab, and standardized everyday in-app labels to **`Smart`** / **`Companion`** terminology.

### Fixed
- **Included from `1.2.x` Minor Series:** Eliminated UI lockups during CPU indexing via capped thread pools & SQLite `busy_timeout`, fixed honest Hybrid mode index status badges, fixed `Enter` acceptance & live debounced reverse search inside `Alt+L` Lexicon, and switched GitHub Actions macOS CI from deprecated `macos-15-intel` to `macos-15`.

## [1.2.266] — 2026-12-29

### Highlights
- **Semantic Search Overhaul — 100% Offline, 0-VRAM Pure-Rust CPU Engine (`Model2Vec` + `Candle CPU` + Hybrid Cascade):** Completely ripped out Ollama, OpenAI, and Gemini semantic embedding backends and rebuilt Semantic Search from the ground up as a strictly offline, zero-VRAM, pure-Rust CPU engine with zero C++ native libraries, zero API keys, and zero mid-session Ollama VRAM eviction.
- **Dedicated `Semantic Search` Tab (`Alt+A`) & Independent Dual-Model Caches:** Moved Semantic Search into its own dedicated **`Semantic Search`** tab alongside **LLM Providers** and **ComfyUI / Diffusion** inside `Alt+A`, with a clean `820px` non-wrapping layout, right-pinned action buttons, live per-model cache counters, 1-click offline pack downloads, and honest mode-aware index badges.
- **Zero-Freeze Background Indexing, Cleaner `Smart` Terminology & Keyboard-First Lexicon (`Alt+L` / `Alt+Enter`):** Capped background Candle/Rayon CPU thread pools (leaving 2/3+ of cores free for the UI and OS), eliminated repeated 180k-row SQLite full-table scans, added `Alt+Enter` (`⌥Enter` on macOS) for instant keyboard **Smart Lookup** inside Lexicon, rebranded everyday in-app `"AI ..."` labels to crisp **`Smart`** / **`Companion`** terminology, fixed `Enter` acceptance on reverse/meaning hits, and added live debounced reverse lookup as you type.

### Added
- **Three Local CPU Semantic Search Modes (`Alt+A → Semantic Search`):**
  - **Fast (`Model2Vec` · `minishlab/potion-retrieval-32M`):** Pure-Rust 512-dim static embeddings (`0 MB VRAM`) that index 12,000 Lexicon headwords in `< 0.5 s` and answer queries in `< 0.1 ms`.
  - **Hybrid Cascade (`Fast + Precision Rerank`):** Combines instant Stage 1 `Model2Vec` recall (`< 1 ms`) with deep Stage 2 `Candle CPU` (`BAAI/bge-small-en-v1.5`) reranking on top candidates, indexes **both** engines seamlessly in sequence (Fast first, then resumable Precision), and automatically self-warms the Precision SQLite + RAM cache on every search.
  - **Precision (`Candle CPU` · `BAAI/bge-small-en-v1.5`):** Pure-Rust `candle` BERT transformer pinned strictly to `Device::Cpu` (`384-dim`, `0 MB VRAM`, zero C++/ONNX runtime dependencies) for maximum offline sentence-level accuracy.
- **Two-Layer Dual-Model Cache & Offline Pack Manager:**
  - Independent persistent SQLite caches per model (`local:potion-retrieval-32m` and `local:bge-small-en-v1.5`), hot contiguous RAM `q8` slabs (`< 0.5 ms` cosine scan across 12k words), and a 128-entry query embedding LRU cache so switching modes never wipes or rebuilds earlier indexes.
  - Dedicated `Alt+A → Semantic Search` tab with active role pills (`Active`, `Standby`, `Stage 1 · Recall`, `Stage 2 · Rerank`), 1-click Hugging Face offline pack downloads with live MB/% progress + TLS fallback, and independent per-model **Clear Cache** controls.
- **`Alt+Enter` (`⌥Enter`) Keyboard Shortcut for Lexicon Smart Lookup:** Pressing `Alt+Enter` inside `Alt+L` Lexicon immediately commits any typed description and runs **Smart Lookup** without touching the mouse (strictly isolated from `SendDirectComfy`).

### Changed
- **Removed Ollama, OpenAI, and Gemini Semantic Search Backends:** Semantic Search is now 100% offline-first and CPU-only (`0 MB VRAM`), never evicting your running Ollama chat model from VRAM and never requiring an external LLM or cloud API.
- **Cleaner "Smart" Terminology Across Everyday UI & Docs:** Rebranded everyday writing/workflow buttons, guides, and README from generic `"AI ..."` labels to natural **`Smart`** / **`Companion`** terminology (`Smart Lookup`, `Smart ✓`, `Smart Nuance`, `Smart Rank`, `Smart Fix`, `Smart Rewrite`, `Smart Action`, `Smart Command Popup`, `Smart Writing Companion`), while keeping Providers & Credentials terminology explicit and clear.
- **Wider, Cleaner Providers Modal (`820px`):** Widened `Alt+A` from `660px` to `820px`, replaced wrapping button rows with crisp 2-column non-wrapping rows across Local Discovery and Semantic Search, and added a fixed-height status footer to prevent modal layout jumps on click.

### Fixed
- **Prevented UI Lockups During Heavy CPU Indexing:** Capped `CANDLE_NUM_THREADS` / `RAYON_NUM_THREADS` to `(cores / 3).clamp(2, 4)` and `CANDLE_BARRIER_POOL_SPIN_LIMIT` to `200`, added `PRAGMA busy_timeout = 5000` to SQLite connections, cached the static 180k-row Lexicon candidate count in memory (`< 0.1 ms`), switched indexing to single-shot candidate prefetch with polite batch breathers, and routed live interactive Hybrid queries to instant Stage 1 (`Model2Vec`) while Precision indexing runs in the background.
- **Honest Hybrid Index Badges & Lazy Lexicon Stats:** Fixed `Alt+A` showing `0/0` for Lexicon before `Alt+L` was opened, and fixed Hybrid mode showing green `✓ Indexed` while Precision still had unembedded chunks (now displays amber `Fast ✓ · Precision X/Y` with an enabled **`Index Precision`** / **`Resume Precision`** button until both engines are 100%).
- **Lexicon (`Alt+L`) Keyboard Acceptance & Live Reverse Search:** Fixed `Enter` failing to insert reverse/meaning lookup hits when focus left the search box (`route_popover_enter`), and added 180ms live-debounced reverse lookup as you type so matches stream in automatically without requiring mouse clicks.
- **macOS CI Runner Queue Timeout:** Switched GitHub Actions macOS CI checks and hosted fallback in `.github/workflows/release.yml` from deprecated `macos-15-intel` to native Apple Silicon `macos-15`.

## [1.2.264] — 2026-12-28

### Highlights
- **IDE-Style Typed Slash Command Help, Semantic Autocomplete & Safe AI Actions:** Typing any slash command in the main Prompt, floating `Alt+I` AI / Prompt Popover, or Zen Companion opens a live signature strip highlighting the active parameter slot, checking off already-set options, and resolving live workspace files, Dataspace paths, active CSV/Excel columns & sheets, and ComfyUI workflows with full-word semantic badges (`[document]`, `[section]`, `[paragraph]`, `[sentence]`, `[word]`, `[column]`, `[row]`, `[cell]`, `[option]`, `[command]`) synced zero-drift into `F1 → Guides` and `/guide`. Assistants can emit Rust-validated ```` ```jinrai-action ```` blocks (auto-executing safe read-only view commands while surfacing file-writing `/export` or `/board` actions as 1-click confirmation buttons).
- **Dataspace v2 (Paragraph/Sentence/Word Prose Depth, Full-Word Axes & Range Slicing):** Drill deeper inside Markdown and plain-text documents (`section[slug]` → `paragraph[N]` → `sentence[N]` → `word[N]`) with `Alt+↓`/`Alt+↑`/`Alt+←`/`Alt+→`, per-level `paragraph[N] ▾` / `sentence[N] ▾` / `word[N] ▾` breadcrumb pickers (`Alt+/`), full-word **`column[...]`**, **`paragraph[...]`**, **`sentence[...]`**, and **`word[...]`** autocomplete, and surgical range `/yank` + splice-back across `paragraph[1..3]`, `row[2..5]`, and `column[1..3]`.
- **Global Search Scope Filter Tabs & Exact-Title Ranking (`Ctrl+Shift+F`):** Filter instantly across **`All` | `Guides` | `Workspace` | `Sessions` | `Meta`** tabs with live per-scope match counts, `Tab` / `Shift+Tab` keyboard tab cycling, and boosted ranking for exact filenames, headings, and session names.

### Added
- **Typed Command IDE & Rust-Validated LLM Actions:**
  - Unified `COMMAND_SCHEMAS` covering all 35 slash commands powering a live signature bar with active-slot highlighting, clickable quick-completion chips, and live-resolved typed `Ctrl+Space` / Dataspace (`file::node`) completions across the main Prompt, the floating `Alt+I` AI / Prompt Popover, and the Zen AI Companion.
  - Rust-validated ```` ```jinrai-action ```` block extractor that runs strictly non-destructive commands (`/chart`, `/filter`, `/deck`, `/go`, `/pin`, `/preflight`, `/radar`, `/spark`) automatically, surfaces file-writing actions (`/export`, `/board`) in a 1-click confirmation strip, and blocks all unsafe/invalid commands.
  - Generated `F1 → Guides`, `/guide`, and `Ctrl+Shift+F` command entries now include live typed signatures and parameter hints directly from the schema.
- **Dataspace v2 Prose Depth, Full-Word Axes & Range Slicing:**
  - Full-word axes across breadcrumbs, autocomplete, parser, and `/go`/`/yank`: **`paragraph[N]`**, **`sentence[N]`**, **`word[N]`**, and **`column[...]`**.
  - Drill all the way through Markdown and plain-text documents (`section` → `paragraph` → `sentence` → `word`, respecting abbreviations, decimals, and fenced code blocks) with per-level breadcrumb dropdowns and surgical splice-back into `.jinrai-backups/`.
  - Multi-paragraph (`paragraph[1..3]`), multi-word (`word[1..4]`), multi-row (`row[2..5]`), and multi-column (`column[1..3]` / `column[B..D]`) range slicing for `/go`, `/yank`, and surgical edits.
- **Global Search Scope Tabs (`Ctrl+Shift+F`):**
  - Added clickable & `Tab`/`Shift+Tab`-navigable **`All`**, **`Guides`**, **`Workspace`**, **`Sessions`**, and **`Meta`** scope filter tabs with live match counts and exact filename/stem/heading/session-name ranking boosts.

### Fixed
- **Persistent, Interactive Spelling & Grammar Hover Cards:** Hovering over any spelling typo or grammar/style underline now opens a persistent card that stays open as you move your pointer up across the gap and onto the card (with a forgiving grace delay and survival across background grammar refreshes), and provides 1-click **Apply Fix**, **+ Project Dict**, **+ Global Dict**, **Ignore**, **Lexicon**, and **Mute Rule** buttons directly inside the popover.

## [1.1.263] — 2026-12-28

### Fixed
- **Multi-Provider Semantic Index Caching (Zero Rebuilds When Switching Providers):** Upgraded `workspace_chunk_embeddings` and `headword_embeddings` to composite primary keys `(chunk_id, model_key)` and `(word_lower, model_key)` with automatic zero-loss migration, normalized `:latest` tags, and pinned `Auto` embedding selection to stable local Ollama first—so switching Chat providers never invalidates your local index, and switching Semantic Search providers keeps every model's vectors cached side-by-side for instant `0 ms` switching back.

## [1.1.262] — 2026-12-28

### Highlights
- **Smart Writing Foundation & Triage (100% Local, 0 Tokens):** Scoped Global / Project (`.jinrai/dictionary.txt`) / Session dictionaries, auto-harvested Story-Bible & Workspace project terms (`characters.md`, `glossary.md`, headings → *"Did you mean `Kaelith` from `characters.md`?"*), format-aware smart-skip across YAML/JSON/TOML/XML/Markdown/Excel formulas, live `style-guide.md` enforcement (banned words + Third-Person POV drift outside dialogue), acronym first-use & clarity/plain-English checkers, focused keyboard **Triage Walk Bar** (`F8`), and instant **Pre-Flight Proofread Checklist** (`/preflight`).
- **Opt-In Search by Meaning (Shared Local & Cloud Semantic Embeddings):** Power both **Tip-of-the-Tongue Meaning Search** inside `Alt+L` Lexicon (Tier 3) and **Workspace Concept Search** inside `Ctrl+Shift+F` Global Search using one shared, manual-only, privacy-gated engine (local Ollama `/api/embed` with 1-click model pull, OpenAI-Compatible `/v1/embeddings`, or Google Gemini `:batchEmbedContents` / `:embedContent`).

### Added
- **Shared Opt-In Semantic Search (Lexicon Tier 3 + Workspace Concept Search):**
  - Configure in **Providers (`Alt+A`) → Semantic Search (Opt-In)** (strictly OFF by default; respects **Global Online** for cloud providers and runs 100% locally via Ollama with a 1-click **Pull \<model\>** button when an embedding model isn't downloaded yet).
  - **Manual-Only Indexing with Clear Status Badges:** Indexes persist permanently in SQLite on disk and never run automatically—both Workspace and Lexicon show live **`Not indexed`**, **`✓ Up to date`** / **`✓ Indexed`**, **`Reindex suggested · N new/edited`**, or **`Partial · N left`** status badges so you always know when updating is helpful.
  - **Lexicon Meaning Lookup (`Alt+L`):** Build a compact quantized meaning index in `lexicon.db` so abstract or metaphorical tip-of-the-tongue descriptions (*"bittersweet ache of missing a place you can't return to"* → *nostalgia, wistful*) blend seamlessly alongside instant offline FTS5 results with a **`Meaning`** badge.
  - **Workspace Concept Search (`Ctrl+Shift+F`):** Caches compact chunk embeddings in SQLite (auto-invalidating changed files) and surfaces a **`Workspace (By Meaning)`** group (or via `concept:` / `meaning:` prefix) with similarity `% match` badges and 1-click jumps straight to `file::node`.
- **Scoped Dictionaries & Auto-Harvested Project Dictionary:**
  - Three clean dictionary scopes: **Global** (`~/.config/jinrai/dictionary.txt`), **Project** (`<workspace>/.jinrai/dictionary.txt`, automatically reloaded on workspace attach), and **Session Ignore** (clears on session switch/new session)—available in right-click spelling menus, `Ctrl+Space` Quick-Fix, and Triage Mode.
  - Automatically harvests proper nouns, character names, places, and glossary terms from `characters.md`, `glossary.md`, `story-bible/`, `bible/`, and Markdown headings—accepting exact matches everywhere and catching near-miss **Project Typos** (e.g. `Kaelit` → *"Did you mean `Kaelith` from `characters.md`?"*).
- **Format-Aware Smart-Skip & Structural Markdown Checks:**
  - Spellcheck and grammar now strictly skip fenced/inline code, URLs, `@file::node` addresses, Markdown link destinations, YAML/JSON/TOML keys, XML tags, and Excel `=FORMULA` expressions while checking prose values, headings, and text cells.
  - Flags broken internal Markdown `#heading-anchor` links (suggesting the closest real heading slug) and unclosed `**bold` spans.
- **Live `style-guide.md` Rules, Acronym First-Use & Plain-English Clarity:**
  - Enforces `style-guide.md` banned/avoid words and Third-Person POV drift (strictly skipping quoted dialogue).
  - Flags undefined 2–6 letter uppercase acronyms on first use (skipping universal acronyms like `API`, `PDF`, `JSON`, `HTTP`, `URL`, `SQL`) as well as redundant re-expansions.
  - Suggests 1-click case-matched tightenings for 32 high-precision bureaucratic phrases and nominalizations (`make a decision` → `decide`, `utilize` → `use`, `in order to` → `to`).
- **Triage Walk Bar (`F8` / `Shift+F8` / `]s` / `[s`) & Pre-Flight Proofread Checklist (`/preflight`):**
  - Pressing `F8` (or clicking the Grammar status pill) opens and focuses a clearly bordered **Triage Walk Bar** (`TRIAGE KEYS` badge) right above the Prompt / Zen editor so single-key triage (`1–3` apply fix, `d` Project Dict, `D` Global Dict, `i` Session Ignore, `r` Mute rule, `l` Lexicon, `a` Ask AI, `n`/`p` step) works hands-free, while `e`, `Enter`, `Esc`, or clicking the editor returns straight to normal typing.
  - Run `/preflight` (or click the ShieldCheck button beside the grammar pill) for a 0-tk **Pre-Flight Proofread Checklist** (`typos • grammar • acronyms • clarity • echoes • style-guide • structure`) with clickable line jumps straight into the editor.

### Changed
- **Brighter Untoggled Toggle Switches (App-Wide):** Set explicit high-contrast `switch.background` and `switch.thumb.background` tokens harmonized across Dark, Light, and Omarchy themes so OFF switches stand out clearly on every panel.

## [1.0.261] — 2026-12-28

### Highlights
- **Collision-Free macOS Shortcuts (Zero Impact on Linux & Windows):** Eliminated every macOS system, Services, and text-editor shortcut conflict (`⌃⌥D` for Document panel off macOS Dock, `⌘⇧Space` for Predictive/Quick-Fix off Spotlight, `⌘⌥Z` for Zen Mode off Redo/`F11` Show Desktop, `⌃⇧L`/`⌃⇧Y`/`⌃⇧↑/↓` off Services & Editor selection, and `⌃⌥V` for Vim off Paste & Match Style) while keeping Linux & Windows bindings 100% unchanged.

### Fixed
- **Collision-Free macOS Shortcuts (Zero Impact on Linux & Windows):** Remapped macOS shortcuts that collided with macOS system, Services, and text-editor defaults—while leaving Linux and Windows bindings 100% unchanged:
  - **Toggle Document panel:** `⌘⌥D` (macOS Show/Hide Dock) → **`⌃⌥D`** (keeps `D`)
  - **Predictive menu & Quick-Fix:** dropped `⌘⌥Space` (Spotlight Finder) → **`⌘⇧Space`** (easy Spacebar combo, plus `⌃Space` on single-layout Macs)
  - **Toggle Zen Mode:** `⌘⇧Z` (native Redo) & `F11` (Show Desktop) → **`⌘⌥Z`**
  - **Toggle Theme / Yank Last Reply / Pull & Jump Results:** `⌘⇧L` (Search With Google), `⌘⇧Y` (Sticky Note), `⌘⇧↑/↓` (Select to edge) → **`⌃⇧L`**, **`⌃⇧Y`**, **`⌃⇧↑/↓`**
  - **Toggle Vim Mode:** `⌘⌥⇧V` (Paste & Match Style) → **`⌃⌥V`**

## [1.0.260] — 2026-12-28

### Highlights
- **Discussed-Document Auto-Focus, `[↩ prev_doc] |` Backlink (`Alt+B`) & Clickable Results Links:** Talking about another workspace document (by `file::node`, filename, or unambiguous humanized name) or receiving an LLM reply/edit focused on it automatically opens and shows it in Column 2, with a clean `[↩ prev_doc] |` return button to the left of the breadcrumbs (`Alt+B` / `⌘⌥B` shortcut) and clickable `jinrai://open-doc/…` links in Results.
- **Full Keyboard-First Chrome Navigation (`Alt+/`, `Ctrl+Tab` / `F6`, `Tab` / `Space`):** Open the active breadcrumb dropdown anytime with `Alt+/`, hop focus out of Prompt across workspace regions with `Ctrl+Tab` / `F6` (keeping plain `Tab` inside Prompt for autocomplete), and walk every button, crumb, and trapped modal with `Tab` / `Space`.
- **Unified Depth-2 Table Axes (`Columns & Rows`), Consistent 1-Based Indexing & Lexicon Headword/Scroll Polish:** Columns and rows share Depth 2 with symmetric column-down/row-across cell drilling, `col[1]`/`row[1]`/`section[1]` work consistently across formats, and Lexicon (`Alt+L`) selects the originating headword at index `0` with smooth in-viewport arrow scrolling.

### Added
- **Discussed-Document Auto-Focus, Backlink (`Alt+B`) & Clickable Results Links:**
  - **Clickable `file` & `file::node` Links in Results:** Every workspace file mention (`assumptions.yaml`, `chapters/01.md`) and dataspace node address (`budget.xlsx::Projections.col[revenue]`, bare or backticked) in both your prompts and LLM replies renders as a clickable link (`jinrai://open-doc/…`) that opens the Document panel straight to that file and node (while skipping fenced code blocks, existing Markdown links, external URLs, and non-workspace filenames).
  - **Instant Document Panel Auto-Focus on Prompts & LLM Replies:** Referencing another workspace document in your prompt (by `file::node` address, filename, or unambiguous humanized name like `"business plan budget"` / `"assumptions"`)—or receiving an LLM reply/edit focused on another workspace file—automatically opens and switches Column 2 straight to that document and node (while staying safely paused during active edits, pending approval diffs, or Zen mode).
  - **Left-of-Breadcrumbs Backlink (`[↩ prev_doc] |`) & `Alt+B` (`⌘⌥B` on macOS) Shortcut:** Whenever chat or an LLM reply switches your open document, a compact `↩ <previous>` return button appears cleanly to the left of the breadcrumbs separated by a vertical divider, so you can return in one click, via `Alt+B` (`⌘⌥B`), or via `Tab` + `Space`.
- **Full Keyboard-First Chrome Navigation (`Alt+/`, `Ctrl+Tab` / `F6`, `Tab` / `Space`):**
  - **`Alt+/` (`⌘⌥/` on macOS):** Opens the scoped sibling dropdown for whichever breadcrumb level is currently active on the tail (`WorkspaceDoc`, `TableSheet`, `TableAxis`, `TableCell`, `StructuredLevel`, `MarkdownLevel`, `HtmlLevel`, `WordLevel`, `PdfPage`, `DeckSlide`).
  - **`Ctrl+Tab` / `Ctrl+Shift+Tab` (plus `F6` / `Shift+F6`):** Jumps keyboard focus cleanly out of the Prompt and cycles across major UI regions (**Prompt → Top Config Bar → Document Breadcrumbs & Toolbar → Prompt Bar → Sessions Sidebar → Prompt**) while keeping plain `Tab` inside the Prompt 100% dedicated to autocomplete and snippet indentation.
  - **`Tab` / `Shift+Tab` + `Space` / `Enter` across UI chrome & modals:** Renders a crisp primary focus ring across buttons, toggles, switches, picker triggers, single-stop breadcrumb crumbs, and trapped modal/Lexicon controls; `Space` / `Enter` activates the focused control without leaking keystrokes into the Prompt, and `Esc` returns cleanly to the Prompt.

### Changed
- **Zero-Conflict Lexicon Popover Keys (`Alt+R` Register, `Ctrl+E` Definitions, `Tab` Controls):** Rebound Lexicon's Cycle Register from `Ctrl+Tab` to **`Alt+R`** (`⌘⌥R` on macOS) so `Ctrl+Tab` works globally everywhere; rebound Expand/Collapse Definitions to **`Ctrl+E`**; and enabled `Tab` / `Shift+Tab` + `Space` traversal across Lexicon's controls.
- **Unified Depth-2 Table Axis (`Columns & Rows`) & Symmetric Cell Drilling:** Columns and Rows are now true peers at Depth 2 inside spreadsheets—clicking the Depth-2 breadcrumb dropdown (`row[…] ▾` or `col[…] ▾`) lists both Columns (`col[key]`) and Rows (`row[n]`) together so you can switch axes anytime from keyboard or mouse. Descending (`Alt+↓`) from `col[revenue]` drills symmetrically down that column (`Sheet ▾ . col[revenue] ▾ . [cell[B2] | ▾]` with `Alt+←/→` stepping `B2 ↔ B3 ↔ B4` and `TableCell` listing that column's cells), while descending from `row[2]` drills across the row (`A3 ↔ B3 ↔ C3`).

### Fixed
- **Lexicon Popover Headword Selection & Smooth Arrow-Key Scrolling (`Alt+L`):** Made the originating headword index `0` of the Lexicon selection (so typing a word and pressing `Enter` twice inserts the word itself, while `↓` steps into its synonyms and `↑` returns cleanly to the headword), and fixed arrow-key scrolling inside the Lexicon popover jumping around or scrolling the selected row out of view—`ScrollHandle::scroll_to_item` now targets the exact direct-child index after header/definition blocks and keeps working after expanding full definitions (`Ctrl+E`).
- **Consistent 1-Based Numeric Indexing Across Docs & Tables (`col[1]`, `row[1]`, `section[1]`):** Aligned Markdown `section[N]` with HTML/Word/PDF/Slides/Tables so bare numbers resolve by 1-based section index (while `L12` / `line 12` stays line-based); added clear 1-based hints when `col[0]`, `row[0]`, `section[0]`, `page[0]`, or `slide[0]` is entered; and prevented failed 0-based axes from recycling into Fish prompt-history autocomplete.

## [1.0.259] — 2026-12-27

### Highlights
- **True Per-Level Document Breadcrumbs & Restored `Alt+Arrows` Navigation:** Every active hierarchy level now has its own independent sibling dropdown (`file ▾ :: sheet ▾ . row[2] ▾ . [cell[B3] | ▾]`, `file ▾ :: milestones ▾ . q1 ▾ . [initial_skus | ▾]`, `guide.md ▾ :: Plan ▾ . Summary ▾ . [section[milestones] | ▾]`), with `Alt+↓` revealing the next level crumb, `Alt+←/→` iterating siblings at that level (and staying sticky at Depth 0 across files), and `Alt+↑` dropping the tail level cleanly.
- **Auto-Sizing & Resizable Dropdown Popovers Across the Entire App:** All searchable pickers, `Select` menus, and context menus now auto-size to their content and font scale (with hover tooltips and draggable edge/corner resize handles).
- **Rich Help Inline Markdown & Formatted Fenced Markdown in Results:** Fixed raw backticks/bold/italic in `F1 → Guides` and `What's New`, and fixed fenced ```` ```markdown ```` blocks from any LLM rendering as raw text in Results and live streaming.

### Fixed
- **Auto-Sizing & Resizable Dropdown Popovers Across the Entire App:** Audited and upgraded every dropdown popover, `Select` menu, and context menu so text no longer gets cut off at default or larger font scales:
  - All 37 searchable dropdown pickers (`Model`, `Provider`, `Timeout`, `Workflow`, `Aspect Ratio`, `Workspace Files`, `Structured Outline`, `Markdown/Word/PDF/HTML/Slide` sections, `Backup Snapshots`, `Export`, `Fonts`, `Table` options, `Sessions`, etc.) now **auto-size to their longest item, header, and active UI font scale** (up to `760px`, clamped cleanly to the viewport), show full-text hover tooltips on every row, and include **draggable edge & corner resize handles** (remembered per dropdown; double-click any edge to snap back to auto-fit).
  - All 13 top-bar, Deck, Lexicon, and ComfyUI `Select` dropdown menus now scale proportionally with UI font size with generous menu widths so labels like `Auto ✦ (32k)`, `Atmospheric`, `Aspect Ratios`, and `All Categories` never clip.
  - All 4 right-click context menus (Image, Word-Web, Spark, Timeline) and the Turn Actions popover now auto-fit their content with font-scaled minimum widths and viewport clamping.
- **Rich Inline Code, Bold & Italic Formatting in Help (`F1 → Guides` & `What's New`):** Fixed raw backticks (`` `...` ``), bold (`**...**`), and italic (`*...*`) showing as literal punctuation inside `F1 → Guides` (goals, steps, next-steps, and matching control/command summaries) and `F1 → What's New` changelog entries—all inline Markdown now renders cleanly with tinted code highlights and macOS-localized shortcuts.
- **Formatted Fenced Markdown Blocks in Results Across All LLMs (Live & Saved):** Fixed replies from any LLM (Claude, GPT, Gemini, Qwen, Llama, DeepSeek, Gemma) that wrap Markdown inside ```` ```markdown ```` / ```` ```md ```` / ```` ```gfm ```` / ```` ~~~markdown ```` fences—even with preamble/postscript prose around the block, nested ```` ```bash ````/```` ```rust ```` code blocks inside, or while live-streaming—rendering as raw monospace text instead of formatted headings, bold, lists, and tables.
- **True Per-Level Document Breadcrumbs & Restored `Alt+Arrows` (`⌘⌥+Arrows` on macOS) 2D Navigation:** Replaced flat rolled-up document dropdowns with true per-level breadcrumbs where every active level in the hierarchy has its own independent sibling dropdown (`budget.xlsx ▾ :: Projections ▾ . row[2] ▾ . [cell[B3] | ▾]`, `assumptions.yaml ▾ :: milestones ▾ . q1 ▾ . [initial_skus | ▾]`, `guide.md ▾ :: Plan ▾ . Summary ▾ . [section[milestones] | ▾]`, `report.pdf ▾ :: [page[3] | ▾]`). Bound `Alt+←/→/↑/↓` (and macOS `⌘⌥+←/→/↑/↓`) across `Editor` and `Input` contexts so Prompt never steals navigation: `Alt+↓` reveals the next level crumb on the tail, `Alt+←/→` steps siblings at that active level only (and stays sticky at Depth 0 across all files), and `Alt+↑` ascends to the parent crumb so the tail level drops cleanly off. Also protected double-click yank against header-wrap row shifts, and updated the insert-path button to a crisp `↵` (`CornerDownLeft`) icon with a clear tooltip (`Insert path into Prompt: <path>`).

## [1.0.258] — 2026-12-27

### Highlights
- **Pre-Bundled Sample MOSS-Image & Qwen-Image ComfyUI Workflows:** Fresh installs on Linux, macOS, and Windows now ship with four ready-to-use ComfyUI API-format workflow templates (`moss-quality`, `moss-turbo`, `qwen-quality`, `qwen-turbo`) seeded automatically on first run and restorable anytime with one click (`✦`) in **Providers → ComfyUI (`Alt+G`)**.

### Added
- **Bundled Sample ComfyUI Workflow Templates (`MOSS-Image` & `Qwen-Image`):** Shipped four sanitized ComfyUI API-format workflow templates (`moss-quality.json`, `moss-turbo.json`, `qwen-quality.json`, `qwen-turbo.json` + `comfy-workflows/README.md`) in the repository, embedded inside the binary, and bundled in every Linux (`.deb`, `.pkg.tar.zst`, `.run`, `.tar.gz`), macOS (`.dmg`, `.tar.gz`), and Windows (`.msi`, `.zip`) installer. Fresh installs automatically seed `comfy-workflows/` on first launch without ever overwriting existing user files, and **Providers → ComfyUI (`Alt+G`)** includes a 1-click **Install Sample Templates (`✦`)** button beside **Import…** to restore any missing templates anytime.

## [1.0.257] — 2026-12-27

### Highlights
- **Help, Guides & App Meta Always Searchable and Visible in `Ctrl+Shift+F`:** Global Search now surfaces **Help & Guides** right at the top above Workspace and Session hits, indexes all core Help/About hubs (**Workflow Guides**, **Keyboard Shortcuts**, **Prompt Vim**, **Lexicon Guide**, **What's New**, and **About Jinr.ai**) plus all 19 Playbooks and per-provider `timeout` controls, supports `help:` and empty `guide:`/`help:` browsing, and includes App Meta under `meta:` queries.

### Fixed
- **Help, Guides & App Meta Always Searchable and Visible in Global Search (`Ctrl+Shift+F`):** Fixed Global Search burying App Guides below dozens of session/workspace rows and missing core Help/About hubs. **Help & Guides** now renders right at the top of `Ctrl+Shift+F` results (above Workspace and Sessions, with keyboard selection and `Enter` kept in sync), indexes all core Help & Meta hubs (**Workflow Guides**, **Keyboard Shortcuts**, **Prompt Vim Reference**, **Lexicon Guide**, **What's New**, and **About Jinr.ai**) alongside all 19 Playbooks (now tagged with `guide`/`playbook`/`help` aliases) and per-provider `timeout` settings, preserves `"about"` and `"what's new"` in FTS5 query tokenization, supports `help:` and empty `guide:`/`help:` browsing, includes App Meta inside `meta:` queries, resets `F1 → Guides` journey filters when opening a Playbook hit, and localizes shortcut badges for macOS.

## [1.0.256] — 2026-12-27

### Highlights
- **Immediate Scrolling Across What's New, Help, Providers & All Modals + Clear First-Time Setup Onboarding:** Fixed modal/popover height clamping so **About → What's New**, all `F1` Help tabs, and **Providers & Credentials** size cleanly inside laptop viewports and scroll on Frame 1 with zero fumbling; added a front-and-center **Quick Start** in `README.md`, upgraded the initial empty-session setup card & welcome screen with a clickable **Setup Guide (`F1`)** button, added **First-Time Setup** as Playbook #1 in `F1 → Guides`, and localized Guide shortcuts for macOS.

### Changed
- **Clearer First-Time Setup Across README, Welcome Screen, Guides & Providers:** Added a front-and-center **Quick Start (2-Minute First-Time Setup)** section to `README.md` (covering Linux/macOS/Windows install, Local/LAN vs. Cloud + Global `Online` setup, Timeout controls, ComfyUI workflow import, Workspaces, and offline Lexicon), upgraded the initial empty-session setup card with a 3-step onboarding checklist and clickable **Setup Guide (`F1`)** button (opening `Guides → Core`), added a dedicated **First-Time Setup** playbook as Guide #1 in `F1 → Guides`, updated cloud Provider setup hints to call out the **Global `Online`** privacy switch up front, and localized shortcut badges and step text inside `F1 → Guides` for macOS (`⌘`/`⌥`).

### Fixed
- **Immediate Viewport-Clamped Sizing & Scrolling Across All Modals, Help / What's New & Popovers:** Fixed the flex-height sizing bug where **About → What's New** (and other Help tabs: Shortcuts, Vim, Lexicon Guide, Workflow Guides) opened with an unbounded height that pushed the header/footer off-screen and prevented scrolling until the user manually resized the modal. `ModalKind::Help` now opens at a definite viewport-clamped height (`720px`, capped at 90% viewport height / 94% width) with pinned header/footer, immediate scrolling, and automatic scroll-to-top when switching tabs; **Providers & Credentials** (`LLM` and `ComfyUI` tabs) now scroll cleanly inside a pinned header/footer body on shorter laptop viewports; and all movable modals (`Workspace`, `Skills`, `Fonts`, `About`, `AI Drawer`) and floating popovers (`Lexicon`, `History`, `Predictive`, `Slash`, `Negative Prompt`) clamp cleanly within the window bounds.

## [1.0.255] — 2026-12-27

### Highlights
- **Per-Provider Configurable Timeouts (LLM & ComfyUI):** No more hardcoded network or render timeouts — every LLM provider and ComfyUI server now has its own **Timeout** preset dropdown (`Auto ✦`, `15s`–`30m` / `60s`–`1h`, `Unlimited (∞)`, plus custom second counts in the filter box) and **`−` / `+`** increment buttons persisted in `config.toml`.

### Added
- **Per-Provider Configurable Timeouts (LLM & ComfyUI, Including Unlimited):** Exposed a **`Timeout`** preset dropdown (`Auto ✦`, `15s`–`30m` / `60s`–`1h`, `Unlimited (∞)`, plus typing any custom seconds in the dropdown filter) paired with **`−` / `+`** increment buttons directly on both the **LLM Providers** (`Alt+A`) and **ComfyUI / Diffusion** (`Alt+G`) tabs—never hidden behind Advanced—and persisted per provider (`timeout_secs`) in `config.toml`. Every LLM streaming client (Ollama, OpenAI-Compatible, Anthropic, Gemini), metadata/preload call, and ComfyUI render/HTTP client honors the provider's configured timeout (and `Unlimited` remains immediately cancellable anytime via `Esc` / `Stop`).

## [1.0.254] — 2026-12-27

### Highlights
- **macOS Native Polish & Platform Reliability Release:** Clean app quit (`⌘Q`, red close button, and Dock Quit without Force-Quit), native macOS `Edit` menu for `⌘C`/`⌘V`/`⌘X`/`⌘A` inside file panels, percent-encoded `file://` URIs for paths with spaces (such as `~/Library/Application Support/...` and iCloud Drive), collision-free macOS shortcuts (`⌘R`, `⌃⌥↑/↓`, `⌥Esc`), real OS config/data paths in UI hints, `NSLocalNetworkUsageDescription` for macOS Sequoia/Sonoma LAN access, and macOS-native `⌘`/`⌥`/`⌃`/`⇧` tooltips and status messages across the entire app.

### Fixed
- **Clean macOS & Cross-Platform App Quit (No More Force-Quit):** Registered a global `Quit` action handler (`cx.on_action`), added a native macOS **Jinr.ai → Quit Jinr.ai (`⌘Q`)** application menu (`cx.set_menus`), wired `cx.on_window_closed` to call `cx.quit()` when the last window closes (so clicking the red close button exits cleanly instead of leaving a zombie Dock app), activated the app on launch, and bounded Tokio runtime shutdown (`shutdown_timeout(250ms)` + `exit(0)`) so background tasks can never stall exit.
- **Native macOS `Edit` Menu for System File Dialogs:** Added standard `Edit` menu items (`Undo`, `Redo`, `Cut`, `Copy`, `Paste`, `Select All`) wired to GPUI's native `OsAction` hooks so `⌘C`, `⌘V`, `⌘X`, and `⌘A` work inside macOS `NSOpenPanel` / `NSSavePanel` dialogs (e.g. pasting paths or naming exported files).
- **Spaces & Special Characters in `file://` Markdown Image URIs:** Added `path_to_file_uri()` and `percent_decode_file_path()` across ComfyUI renders, materialized diagrams, Moodboards, table charts, thumbnail extraction, and HTML/PDF exports so local images under `~/Library/Application Support/ai.jinr.jinrai/...`, iCloud Drive (`Mobile Documents/com~apple~CloudDocs`), or any folder containing spaces, `#`, `?`, or parentheses render and export cleanly instead of breaking Markdown image links.
- **macOS System Shortcut Collisions & Lexicon `⌘1`/`⌘2`/`⌘3`:** Added collision-free macOS bindings `⌘R` (History Search), `⌃⌥↑`/`⌃⌥↓` (Prompt History prev/next, avoiding Mission Control `⌃↑` / Application Windows `⌃↓`), and `⌥Esc` / `⌘⌥Space` (Predictive & Quick-Fix menu, avoiding macOS Input Source switcher `⌃Space`), and enabled `⌘1`/`⌘2`/`⌘3` alongside `⌃1`/`⌃2`/`⌃3` for Lexicon tab switching.
- **macOS App Bundle Metadata & Local Network Privacy Prompt (`Info.plist` / `bundle-macos.sh`):** Added `NSLocalNetworkUsageDescription` (so macOS Sequoia/Sonoma cleanly requests LAN permission for local Ollama, LM Studio, llama-server, and ComfyUI discovery instead of silently blocking sockets), added `LSApplicationCategoryType` (`public.app-category.productivity`), and fixed `CFBundleVersion` in `bundle-macos.sh` to stay a valid dot-separated numeric version (`1.0.254`) per Apple's `Info.plist` spec.
- **OS-Native Config & Data Paths in UI Hints:** Replaced hardcoded `~/.config/jinrai/...` and `~/.local/share/jinrai/...` strings in the welcome card, Providers/Secrets hints, Skills modal, Typography settings, ComfyUI workflow tooltips, and slash command messages with real OS-resolved `~`-abbreviated paths (`~/Library/Application Support/ai.jinr.jinrai/...` on macOS).
- **Consistent macOS Shortcut Glyphs (`⌘` / `⌥` / `⌃` / `⇧`) Across All Tooltips & Status Hints:** Centralized inline shortcut localization (`sc_hint`) across the top bar, picker triggers, toggle switches, prompt rail, Zen workspace, Document panel, Deck, modals, and live status bars so macOS users see native `⌘`/`⌥`/`⌃`/`⇧` chords everywhere instead of Linux `Ctrl+`/`Alt+` labels.

## [1.0.253] — 2026-12-27

### Highlights
- **Rock-Solid Dropdown Isolation, Faster Google Gemini Streaming & Always-On Live Feedback, Strict Per-Session Gallery/Trash/Rename Migration, and Intent-Scoped FSM Skill Routing** — eliminating mouse/click-through leaks behind dropdowns, hidden 30s+ Gemini thinking stalls, cross-session Gallery/skill leaks, and image-prompt rewrite loops.

### Fixed
- **Intent-Scoped FSM Skill & Active Prompt Routing (No More Image-Rewrite Loops):** The prompt FSM now scopes Diffusion/image-prompt skills (`comfyui`, `moss`, `qwen-image`) and `active_comfy_prompt` strictly to image-related turns (`ComfyRender`, `/draw`, `/prompt`, `/comfy`, or explicit visual/prompt refinement) instead of injecting them on every turn—so having Diffusion or `moss`/`qwen-image` enabled empowers visual work without ever hijacking normal chat, document edits, or web searches. Added natural-language web-search intent detection (`"do a web search…"`, `"search the web for…"`, `"look up online…"`) in `classify_prompt_intent()` when the per-session **Search** toggle is ON (and a clear status hint when **Search** is OFF, without auto-toggling), and made `Chat` / `Web` / `Edit` Intent Pill overrides cleanly suppress Diffusion context for that turn.
- **New Session Clean Slate for Manual Skills & Active Image Prompt:** Creating, duplicating, or deleting a session now synchronizes `manual_skills`, `active_comfy_prompt`, `active_comfy_negative`, and pending workspace state via a single `sync_session_skills_and_comfy_state()` helper—preventing prompt-rewriting skills (e.g. `moss` / `qwen-image`) or the previous session's Active Image Prompt from leaking into a brand-new session and hijacking ordinary chat or web searches; also tightened the auto-loaded `comfyui` skill so Diffusion ON never rewrites non-image chat or web-search requests.
- **Per-Session Deck Gallery, Favorites, Trash & Session Rename Migration:** `Favorites` (`DeckScope::Starred`) and `Trash` (`DeckScope::Trash`) now scope strictly to the active session (with `All` still available for explicit cross-session browsing), emptying Trash permanently deletes only the current session's trashed renders without touching other sessions, switching sessions resets Deck Scope to `Session` and clears stale Compare A/B slots and thumbnails immediately, and renaming a session automatically migrates its rendered image subfolder, trashed renders, Favorites keys, and inline Results image paths so images never go missing after a rename.
- **Complete Mouse, Scroll & Keyboard Isolation Across All Dropdowns:** Mounted a full-window occluding backdrop (`jinrai-select-backdrop` at `POPUP_PRIORITY - 1`) plus a priority-99 pointer-release shield (`swallow_pointer_until_up`) observed across all 15 `gpui_kit::Select` dropdowns, all 35 `PickerKind` dropdowns (including Document Breadcrumbs, LLM bar, and ComfyUI bar), Deck Matrix multiselect, all 4 context menus, Lexicon, and Negative Prompt popovers, preventing trailing `MouseUp` events after `MouseDown` dismissal from firing Markdown links, text selection, or document/Results interactions behind any open dropdown, suppressing background Grammar hover popovers, and guarding all background keyboard actions behind `has_open_dropdown(cx)`.
- **Google Gemini & Cloud SSE Streaming Reliability, Faster Low-Thinking Config & Live Waiting Feedback:** Replaced the 300-second silent total timeout on cloud SSE streams (`Gemini`, `Anthropic`, `OpenAI-Compatible`) with a 15s connect / 60s per-chunk `read_timeout` and `Accept: text/event-stream`, added immediate `cancel` polling on both initial headers and every stream chunk so `Esc` / `⌘.` / Stop interrupts stalled requests immediately, added short trailing drain after Gemini `finishReason` (and Anthropic `message_stop`) so HTTP/1.1 keep-alive / macOS proxies never hang waiting for TCP EOF, parsed inline SSE `error` / `promptFeedback.blockReason` / plain-JSON proxy fallbacks and trailing non-newline chunks, fixed Gemini `Thinking OFF` payloads so `gemini-3-*` sends `thinkingLevel: MINIMAL/LOW` and `gemini-2.5-pro` sends minimum `thinkingBudget: 128` (and `gemini-2.5-flash-lite` enables `thinkingBudget: -1` with `includeThoughts: true` when Thinking is ON) instead of silently defaulting to 30s+ hidden thinking, added an always-on animated `Waiting for <model> — Ns…` / `Thinking — Ns…` banner in Results and live elapsed timer in the status bar across both thinking and non-thinking models, and added a terminal-event safety guard in `send_prompt_from_text` so the UI can never remain stuck busy.

## [1.0.251] — 2026-12-27

### Highlights
- **Jinr.ai 1.0 Launch Release (Phases 29B & 30):** Frictionless zero-config cross-platform setup, de-jargoned Provider auth with 4-step preflight & confirmation-protected deletion, cohesive Journey-based interactive Guides (`Beginner → Intermediate → Advanced`), regenerated architecture diagrams, fresh `1.0` screenshots, and a streamlined, conflict-free `README.md`.

### Added
- **Collapsible Edit Snippets & Pretty Color-Coded Data Formats:** `jinrai-table`, `jinrai-splice`, and `jinrai-file` edit blocks in Results and `Alt+I`/Zen Companion now start **collapsed** as a clean 1-line non-pretty summary toggle (e.g., `[+ Table Patch · budget.xlsx (Projections) · set B6 = 69502] · {"ops":[...]}`) and expand on click into **pretty-formatted, Tree-Sitter color-coded** `json`/`yaml`/`toml`/`xml`/`markdown` blocks (without altering stored turns in SQLite). Standalone minified `json`/`xml` code fences and yanked minified JSON/XML snippets auto-pretty-format cleanly, and the Document panel's structured viewer (`render_structured_code_line`) now performs full token-level color coding across keys, strings, numbers, booleans/`null`, XML tags/attributes, comments, and inline objects/arrays.
- **Universal Double-Click-to-Yank Across All Editable Documents:** Double-clicking inside the Document panel now immediately yanks the clicked target into the Prompt editor across every editable file type: **Spreadsheets (`.xlsx`, `.csv`, `.tsv`)** yank the double-clicked cell, row, or column; **Structured files (`.json`, `.yaml`, `.toml`, `.xml`)** yank the double-clicked node/key/element for surgical splice-back; and **Markdown (`.md`) & Plain Text (`.txt`)** yank the focused section or full document (while keeping image double-clicks opening the Lightbox and read-only PDFs/DOCX/PPTX untouched).
- **Zero-LLM Natural-Language Rollback & 1-Click Broken-Document Recovery:** Typing explicit rollback phrasing like `roll back business_plan_budget.xlsx`, `undo the last edit`, or `revert notes.md` now routes directly to Rust's `.jinrai-backups/` snapshot engine (0 LLM tokens, works on binary `.xlsx` and text alike, saving a `Pre-Restore` snapshot first). Broken spreadsheet cards (`jinrai-table-error`) now show 1-click **`Restore Last Backup`** and **`Browse History…`** buttons (plus **`Ask AI to Fix Syntax`** for text CSV/TSV), and invalid JSON/YAML/TOML/XML files display **`Ask AI to Fix`** and **`Restore Backup`** right beside the syntax badge while injecting the exact parser error line window and line-range `jinrai-splice` repair instructions into LLM context.
- **Reverse Dictionary Lookup (`Alt+L` — Offline FTS5 + Verified AI Reverse):** Type a tip-of-the-tongue description directly into the Lexicon search box (e.g., `the sound a frog makes` → `croak` / `ribbit`, `fear of heights` → `acrophobia`, `smell of rain on dry earth` → `petrichor`, or prefix any query with `?:` / `reverse:`) for instant `<5 ms` zero-token matches powered by a Porter-stemmed SQLite FTS5 index with 1-hop concept expansion (automatically built once on existing `lexicon.db` installs). Drill into any candidate's full entry via **Define →** (with `← Back` history), insert with `Enter` or click, or press **AI Reverse** to ask your active model for fuzzy/conceptual matches that are cross-verified against your local dictionary (`AI ✓` with real POS/IPA/gloss vs. `AI` coinages).
- **Editorial Craft Essentials (Zero-Token Local Proofreading Suite):**
  - **Real-Time Consistency Linter:** Detects in-document and cross-workspace spelling & quote-style drift (`gray/grey`, `color/colour`, `email/e-mail`, `OK/okay`, `toward/towards`, straight vs. curly quotes, etc.) with 1-click standardization to project majority usage.
  - **Confusable-Word & Homophone Context Guard:** Catches valid English words used wrongly in context (`form/from`, `defiantly/definitely`, `pubic/public`, `peak/peek/pique`, `loose/lose`, `breath/breathe`, `affect/effect`, `then/than`, `your/you're`, `their/there/they're`, `principal/principle`, `stationary/stationery`, `should of`, etc.) while skipping code, URLs, and `@` references.
  - **Inline Echo & Proximity Radar + Lexicon Jump:** Flags unintentional content-word repetitions within 40 words in `Standard`/`Strict` modes with inline offline Lexicon synonym suggestions and 1-click **Synonyms in Lexicon (`Alt+L`)** from the hover popover, right-click menu, and `Ctrl+Space`.
  - **Local Voice Fingerprint & Personal Typo Analytics:** Persists recurring personal typo pairs, crutch-word counts, average sentence cadence, and muted rules 100% locally in SQLite—promoting your recurring fixes to suggestion #1, auto-graduating 3× pairs into safe auto-correct, and surfacing a compact Voice Fingerprint section inside `/radar` (clearable anytime with `/radar reset` or `/grammar reset-analytics`).
  - **Opt-In Safe Auto-Correct (`Backspace`-Undoable):** Toggle right from the Prompt vertical rail (`rail-autocorrect-btn`), Zen Writing Ladder (`zen-autocorrect-btn`), or `/grammar autocorrect on|off`; fixes unambiguous fat-finger typos (`teh → the`, `dont → don't`), double-cap slips (`THis → This`), and 3× learned personal typo pairs on space/punctuation, while a single immediate `Backspace` reverts the word verbatim without deleting it.
- **Automatic Model-Aware Thinking Toggle:** Jinr.ai now detects whether each selected model supports thinking traces via live server metadata (`POST /api/show` `capabilities`/`template` on Ollama, `supported_parameters` on OpenRouter, `GET /props` on local `llama-server`) plus broadened model-family rules. Selecting a non-thinking model (e.g. `llama3.2`, `mistral`, `gemma3`, `gpt-4.1`, `gemini-2.0-flash`) automatically turns Thinking OFF and omits `"think"` from Ollama requests (with an automatic retry fallback if a server ever rejects it), while switching back to a thinking model automatically restores your saved session preference—so explicitly toggling Thinking OFF on a thinking model stays saved to the session.
- **Local Timestamps & `Newest` Sort in Global Search (`Ctrl+K`), Timeline & Results:** Global Search rows now display fixed compact local `YYYY-MM-DD HH:MM` timestamps for **Sessions**, **Metadata**, and **Workspace** file hits (using existing SQLite `turns.created_at`, `sessions.updated_at`, and `workspace_files_meta.mtime_ns` retroactively with zero migration), plus a **`Relevance` / `Newest`** sort toggle button in the Search bar. Results turn headers show the compact local timestamp on `[prompt]` and standalone turns (keeping paired replies uncluttered), and the foldable **Timeline** strip (`Ctrl+Shift+Y`) now converts timestamps to local time and automatically includes `MM-DD` for multi-day or older sessions.
- **Smarter Providers Modal — Reordering, Expanded Local LLM Presets & Offline Local/LAN Discovery:** Added `↑`/`↓` reorder buttons and `★` **Default** pinning for both LLM Providers and ComfyUI servers; expanded `+ Add Preset…` with distinct local server presets and default ports (**Ollama** `:11434`, **llama.cpp / llama-server** `:8080`, **LM Studio** `:1234`, **vLLM** `:8000`, **Jan** `:1337`, **LocalAI** `:8080`, **KoboldCpp** `:5001`, **TabbyAPI / oobabooga** `:5000`, **SGLang** `:30000`, **MLX** `:8080`); added pure-Rust local `/24` subnet detection with quick `localhost` / `LAN (<subnet>…)` host chips beside Base URL (preserving ports and `/v1`), automatic `<150 ms` localhost probing on open, and a 1-click offline **Scan LAN** discovery card with server fingerprinting and **Use URL / + Add** actions.
- **Code-Block Fence Language Pill Badge & Clear Header Band:** Styled fenced code-block language tags (`markdown`, `rust`, `json`, `diff`, etc.) and `● Active` prompt badges inside bordered UI-font pills beside `Render`/`Copy`, lifted neatly into a dedicated top header band with reserved top padding so badges and action buttons never overlap expanded or long lines of fenced text (including in the `Alt+I` Command & AI Popup).
- **Prompt-Aware `Alt+I` Commands & Document-Panel Prompt Diffs:** `Alt+I` now detects and displays your active target (**Selection → Prompt Draft → Active Document**) via a clickable **Target** pill so `/proofread`, `/grammar`, `/radar`, and rewrite requests (*"tighten this"*, *"reword"*) act on your regular Prompt or highlighted selection without polluting Session chat. In Normal Mode, suggested prompt revisions open a unified diff in the **Document** panel with **Approve (`Alt+Y`) / Reject (`Alt+N`)** that updates the Prompt in place (restoring your prior Document view and panel visibility afterward); in Zen Mode, `/proofread` and rewrites trigger in-place word-level **Editorial Redlines** reliably for both workspace files and scratchpads (including selections).
- **Progressive Journey Guides (`F1 → Guides` & `/guide`):** Re-organized 18 playbooks into 5 filterable workflow tracks (**Planning**, **Writing**, **Visual**, **Data**, **Core**) with color-coded maturity stages (**Beginner → Intermediate → Advanced**), platform-native shortcut badges, and `Next →` progression hints, adding new guides for Active Image Prompts & Negative Prompts, the Foldable Timeline & Render Queue, and Word (`.docx`/`.odt`) workflows.
- **Lazy Auto-Managed Session Workspaces & OS-Native Paths:** Running `/new`, `/save`, `/scaffold`, or `/board` in a fresh session automatically initializes `<OS Documents>/jinrai/<session-slug>/` on first write (zero clutter for chat-only sessions, zero *"Attach a Workspace folder first"* dead ends), and ComfyUI defaults to your OS-native Pictures directory (`UserDirs::picture_dir()/jinrai`).
- **1-Click Workflow Import & Open Folder:** Added **Import…** (native `.json` picker) and **Open Folder** buttons in Providers → ComfyUI and Workspace settings so you never have to hunt for hidden config/data folders on Linux, macOS, or Windows.
- **Human Provider Auth, 4-Step Preflight & Confirm-Delete:** De-jargoned Providers modal hides fixed cloud `Protocol`, `Base URL`, and Google Cloud OAuth fields inside a collapsible **Advanced** section, adds **Paste** (auto-trimming stray spaces/quotes), warns with a 1-click **Move to <Provider>** button if an API key prefix belongs to another provider (`sk-ant-`, `sk-or-v1-`, `AIza`, `gsk_`, `sk-proj-`), offers an inline **Unlock Global Online & Test** button when locked, renders a 4-step preflight checklist with direct **Open API Keys**, **Open Billing**, and **Download Ollama** actions, and protects provider deletion behind a confirmation modal matching session/entry deletes.
- **Calm First-Run Setup Card:** Empty sessions with no connected models now display a clean two-path setup card (**Configure Providers** / **Check Local Models** / **Install Ollama**).
- **Pre-Built Core Lexicon Fast-Path & Clean Error Copy:** Added a fast-path check for a pre-built compressed Core SQLite pack (falling back seamlessly to upstream WordNet + Moby) and plain-English GUI download errors.

### Changed
- **Clearer Yank Icon (`Hand`):** Replaced `HandGrab` with the taller, cleaner full-palm **`Hand`** icon across all 15 Yank controls (Document panel, Active Prompt, Deck Inspect/Compare/Matrix/Sparks, Mood/Diverge cards, and Timeline/Image/Spark context menus) for sharper legibility at 12–14px symbol-button size.
- **Clearer `Commit & Ask…` Edit Action:** Renamed `Commit & Discuss` to **`Commit & Ask…`** in the Prompt edit banner, switched its pre-filled reference from prose (`Let's discuss …`) to the canonical structural address (e.g., `budget.xlsx::["Q1 2026 Budget"].col[revenue] `), and automatically focused the Prompt editor with the cursor at the end ready to type.
- **Unified Interactive `::` Document Breadcrumb & Polarized Action Strip:** Eliminated the duplicated filename/section row at the top of the Document panel by merging compact, borderless, content-fitted inline Document and parent-node/sheet/section crumbs directly into a single non-wrapping Row 1 `::` navigation bar (`[⌖]` `file ▾ :: parent ▾ . [leaf]`) with a consistent clickable tinted leaf pill at the tail across **every** format (`.xlsx`/`.csv` cells/rows/cols, `.json`/`.yaml`/`.toml`/`.xml` keys/elements, `.md`/`.html`/`.docx` sections, `.pdf` pages, and `.pptx`/`.odp` slides — clicking the leaf pill inserts the full canonical `file::path` address into Prompt, while 3+ segment paths auto-collapse intermediate ancestors into a clickable `… ▾` crumb), moving `Expand` (`Alt+F`) and `Close` (`Alt+D`) to Row 1's top-right corner to match Results and Deck, and organizing Row 2 into a clean polarized action strip (Prompt-transfer controls `Pin`/`Copy`/`Yank`/`Edit` on the left facing chat; Document utilities `Filter`/`Chart`/`History`/`Export`/`Open External` on the right).
- **Movable & 8-Edge Resizable Modals:** Every interactive modal (**Providers & ComfyUI**, **Session Skills**, **Workspace Manager**, **Typography & Fonts**, **Help / Guides / What's New**, **About**, and **Command & AI Popup `Alt+I`**) can now be moved by dragging its title bar, resized from any edge or corner (with 1:1 cursor tracking and bottom-right corner grip), and reset to its centered default position and size by double-clicking the title bar or any edge.
- **Always-Visible Scrollbars Across All Scrollable Surfaces:** Set `ScrollbarMode::Always` globally in the app theme and attached explicit vertical/horizontal `Scrollbar` handles to every scrollable pane and modal across the app (Sessions sidebar, Skills modal, Workspace modal, Provider Discovery list, Help & Guides modal, Zen Companion results & slash list, Deck Inspect/Compare/Matrix, Table Preview/Editor horizontal & vertical grids, and PDF image viewer) so scrollable areas are never invisible.
- **Structured Skills Manager (`Alt+K`):** Redesigned the Session Skills modal with a compact **Auto-Active** pill strip, live filter input, **Clear** & **Folder** controls, full-width bordered checkbox rows showing skill descriptions and `~tk` pills, and a top-bar `Skills (N)` active count indicator.
- **Diffusion Enabled by Default:** New sessions and fresh configs now start with **Diffusion** enabled (`Ctrl+Shift+G` toggles per session) so `Alt+Enter` direct ComfyUI rendering and visual commands work out of the box without an extra toggle step.
- **Cleaner LLM Bar & Consistent Provider Delete:** Removed the redundant orange `Online OFF` pill from the LLM bar (locked cloud items stay clearly indicated by the muted Globe icon and top-bar Online switch), and standardized LLM & ComfyUI provider delete buttons to red `.danger()` with `Flame` + `Delete` beside `+ Add Preset…`.
- **1.0 Documentation, Diagrams & Screenshots:** Audited and streamlined `README.md` for `1.0`, regenerated all 5 workflow & architecture diagrams, and refreshed the feature screenshots (including Collage/Deck, Foldable Timeline & Queue, Zen Mode with Companion & Prose Radar, Interactive Charts & Mermaid, and Journey Guides).

### Fixed
- **Systemic Cross-Format Document Edit Resilience & Inline Snippet Recovery Banner (`.xlsx`/`.csv`, `.json`, `.yaml`, `.toml`, `.xml`, `.md`):** Audited and hardened every document splice/patch parser and manual snippet commit path against real-world LLM and human editing quirks: added resilient `serde(alias)` op & field synonyms across all 9 `TableEditOp` variants (e.g. `set_column_name`/`column`/`value` alongside `rename_column`/`col`/`new_header`), explicit 1-line JSON field syntax in table system prompts, and proper Excel row-1 (`B1`) header renaming in `set_cell`; fixed mid-line YAML sequence-item keys (`  - name: ...`), YAML scalar list items (`  - coffee`), automatic quoting of YAML special-character scalars (`: `) and bare TOML strings, `jinrai_splice`/`jinrai_file` case/underscore drift, `selector=`/`xpath=`/`field=`/`section=` target aliases, accidental `12 | ...` line-number prefixes, stray JSON trailing commas, wrapped `{"key": val}` JSON scalars, bare unquoted JSON strings, multi-line YAML indentation, bare XML leaf text, and Markdown section splices via `jinrai-splice`. If a manual snippet commit still fails validation, the Prompt edit banner now displays an inline actionable recovery strip (**`Ask AI to Fix`**, **`Open Full File`**, **`Revert Snippet`**, and dismiss) instead of leaving users at a dead-end status error.
- **Protected Binary `.xlsx` Workbooks, Slice-Only Table Context, Missing-Patch Auto-Repair & Self-Healing History:** Fixed the full chain that caused LLMs to emit raw SpreadsheetML XML or hollow prose-only replies on `.xlsx`/structured edits: (1) address-first prompts (`budget.xlsx::Projections.cell[B8] add 1`) now arm write intent properly, (2) `build_table_context_for_llm` switches to strict **slice-only mode** with exact live cell values & coordinates when addressed via `::` (skipping full-sheet dumps) and suppresses conflicting `jinrai-file` prompts, (3) `build_llm_context_messages` excludes poisoned binary-`jinrai-file` XML pairs and hollow prose-only document edit pairs from LLM context (and folds stale large `jinrai-file` blocks) so prior errors never few-shot-contaminate future turns, (4) when write intent is armed for a writable table or structured file and the model emits bare prose with zero edit block, Jinr.ai no longer silently swallows it—routing directly into 1-shot Validator Repair (carrying the original request + live slice, with `sheet="..."` on `jinrai-table` repairs) that auto-repairs and replaces the hollow turn on local providers or surfaces `[↻ Retry Repair]` on cloud providers, (5) `extract_table_patches` also resiliently accepts valid `{"ops": [...]}` patches inside ```` ```json ```` fences for writable tables, and (6) plain-text writes to binary formats are hard-blocked while rollback validates container magic bytes so corrupt snapshots are never restored or saved as `Pre-Restore`.
- **Hallucinated JSON Tool-Call Unwrapping & Zero-LLM Pure Re-Render Fast Path:** Prevented ChatGPT-distilled LLMs from leaking fake tool-call envelopes (e.g., `{"action": "dalle.text2im", "action_input": "{ \"prompt\": \"...\" }"}`) into Results, ComfyUI, or your Active Image Prompt. Jinr.ai now recursively unwraps JSON tool-call envelopes into canonical ```` ```prompt ```` cards across draw-turn normalization, prompt sanitization, and Active Image Prompt persistence (auto-healing previously saved sessions on load and refusing un-unwrappable raw JSON blobs), while pure re-render commands (`render it`, `draw it`, `reroll 2mp 16:9`) dispatch your Active Image Prompt straight to ComfyUI with zero LLM round-trip.
- **Unified Spellcheck Dictionary Layer & Zero-Setup Cross-Platform Polish (macOS / Windows / Linux):** Resolved split-brain false positives where real words served by Jinr.ai's own Lexicon (e.g., `ribbit`, `petrichor`, `sonder`) were underlined red because conservative system Hunspell dictionaries (`en_US-large.dic`) omit them. `JinraiSpellChecker` now validates across a memoized 4-layer stack (Personal/Tech → optional Hunspell including `~/Library/Spelling` on macOS & `%APPDATA%\hunspell` on Windows → statically embedded Harper Curated → case-aware, misspelling/surname-guarded `lexicon.db` with POS-gated regular inflections), drops/reloads handles cleanly across `Core → Full` upgrades & Windows atomic swaps, builds Porter-stemmed `senses_fts` on pre-built Core packs immediately with `PRAGMA busy_timeout`, supports macOS smart-quote apostrophes (`’`) in cursor word selection, fixes `⌘⌥←` Lexicon history navigation and platform-native Help/rail shortcut badges on macOS, and adds `Menlo`/`Monaco`/`Helvetica` SVG font fallbacks for stock macOS diagrams.
- **Mermaid & Chart SVG Text Rendering on Linux/Omarchy:** Configured `usvg::fontdb` generic `sans-serif` and `monospace` family fallbacks to resolve against actually installed system fonts (e.g., `Adwaita Sans`, `Inter`, `Noto Sans`, `Liberation Sans`) so rasterized Mermaid diagrams and declarative charts always render crisp node and axis labels.
- **Live Key-Mismatch Detection & Picker Occlusion:** Subscribed `provider_key_input` to live `InputEvent::Change` notifications so typing or `Ctrl+V`-pasting updates the mismatch banner immediately, and added `.occlude()` + right/middle click isolation to `jinrai-picker-backdrop`.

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
