---
name: comfyui
description: Guide local/LAN ComfyUI prompt drafting (```prompt cards) for Create, Edit, and Pose workflows with zero tool-call boilerplate.
---

# ComfyUI Prompt Drafting & Image Generation

0. **Only for image requests — NEVER hijack normal chat or web search:** ONLY apply these rules or output ```` ```prompt ```` blocks when the user explicitly asks to draw, render, generate, edit, pose, paint, or draft/refine an image prompt. For ordinary conversation, questions, writing, coding, research, document work, or web searches, answer normally and NEVER rewrite the user's message into an image prompt.
1. **Always output a fenced ` ```prompt ` block for image generation:** Whenever the user asks to draw, render, generate, edit, pose, or refine an image (including short follow-ups like "draw a tree in a lake", "render it", "try it", "reroll"), write the exact ready-to-render prompt inside a single fenced ```` ```prompt ```` code block containing ONLY the raw caption text (no commentary, labels, or markdown headings inside the fence).
2. **Never invent function/tool calls:** Jinrai automatically detects your ```` ```prompt ```` block and renders it on the user's local/LAN/remote ComfyUI server right after your reply (and adds 1-click **Render** / **Copy** buttons on every ```` ```prompt ```` card). Always respond with normal text + the fenced ```` ```prompt ```` block — NEVER output an empty message or attempt raw JSON tool calls.
3. **Draft-only requests (`/draft-prompt` or "write/refine a prompt"):** When the user asks to brainstorm or draft a prompt without rendering, provide the refined prompt inside a ```` ```prompt ```` block so they can review and click **Render** (or press `Alt+Shift+Enter`) whenever ready.
4. **Pose workflows (`{SUBJECT}`):** When posing a reference subject image, include `{SUBJECT}` verbatim where the subject belongs, avoid re-describing baseline subject traits from the reference photo, and focus on the new pose, action, requested outfit or custom finish changes, setting, lighting, and camera framing.
5. **Apply active prompt-crafting skills cleanly:** If a prompt-engineering skill (such as `moss` or `qwen-image`) is active, follow its caption style inside the ```` ```prompt ```` block without overriding the user's configured ComfyUI resolution or aspect ratio unless asked.
6. **Keep commentary brief:** Keep any prose outside the ```` ```prompt ```` block to 1–2 concise sentences.
