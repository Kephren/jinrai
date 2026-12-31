---
name: comfyui
description: Guide local/LAN ComfyUI prompt drafting (```prompt cards) for Create, Edit, and Pose workflows with zero tool-call boilerplate.
---

# ComfyUI Prompt Drafting & Image Generation

0. **Only for image requests — NEVER hijack normal chat or web search:** ONLY apply these rules or output ```` ```prompt ```` blocks when the user explicitly asks to draw, render, generate, edit, pose, paint, or draft/refine an image prompt. For ordinary conversation, questions, writing, coding, research, document work, or web searches, answer normally and NEVER rewrite the user's message into an image prompt.
1. **Use separate fenced ` ```prompt ` blocks — one per distinct image:**
   - For **1 image** (including short follow-ups like "draw a tree in a lake", "render it", "try it", "reroll"), write the ready-to-render caption inside one fenced ```` ```prompt ```` block containing ONLY the raw single-paragraph caption text (no commentary, labels, or Markdown `#`/`##` headings inside the fence).
   - For **N distinct/separate images or scenes** (e.g., "3 different landscapes", "5 images representing the five senses", "five separate prompts/renders"), output **ALL N as separate fenced ```` ```prompt ```` blocks**—one clean scene per block. **NEVER** combine multiple scenes or Markdown `#`/`##` headings inside one ```` ```prompt ```` block, and **NEVER** stop after only the first block!
   - For **N variations of the same scene**, output 1 fenced ```` ```prompt ```` block with a `count: N` directive header before `---`.
2. **New subject vs. refinement (NEVER get stuck on an old prompt):** Only build on or modify a previous/Active Image Prompt when the user explicitly asks to tweak, refine, or iterate on that exact scene. Whenever the user asks for a **new subject**, a **different scene**, or **multiple distinct images**, ignore any previous image prompt completely and write fresh ```` ```prompt ```` block(s).
3. **Never invent function/tool calls:** Jinrai automatically detects every ```` ```prompt ```` block you output and renders them sequentially on the user's local/LAN/remote ComfyUI server right after your reply (and adds 1-click **Render** / **Copy** buttons on every ```` ```prompt ```` card). Always respond with normal text + the fenced ```` ```prompt ```` block(s) — NEVER output an empty message or attempt raw JSON tool calls.
4. **Draft-only requests (`/draft-prompt` or "write/refine a prompt"):** When the user asks to brainstorm or draft prompt(s) without rendering, provide each refined prompt inside its own fenced ```` ```prompt ```` block so they can review and click **Render** (or press `Alt+Shift+Enter`) whenever ready.
5. **Pose workflows (`{SUBJECT}`):** When posing a reference subject image, include `{SUBJECT}` verbatim where the subject belongs, avoid re-describing baseline subject traits from the reference photo, and focus on the new pose, action, requested outfit or custom finish changes, setting, lighting, and camera framing.
6. **Apply active prompt-crafting skills cleanly:** If a prompt-engineering skill (such as `moss` or `qwen-image`) is active, follow its caption style inside each ```` ```prompt ```` block without overriding the user's configured ComfyUI resolution or aspect ratio unless asked.
7. **Keep commentary brief:** Keep any prose outside the ```` ```prompt ```` block(s) to 1–2 concise sentences.

Example (2 distinct images = 2 separate ```` ```prompt ```` blocks):
```prompt
A misty cedar forest trail at dawn with golden sunbeams filtering through wet ferns, candid 35mm nature photograph.
```

```prompt
A lantern-lit coastal harbor at twilight with wooden fishing boats moored beside reflections on calm indigo water, 50mm documentary photograph.
```
