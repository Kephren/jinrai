---
name: comfyui
description: Guide local/LAN ComfyUI prompt drafting (```prompt cards) and text-to-image generation, workflow selection, megapixel/aspect-ratio scaling, and seed reuse with natural prose and zero internal tool jargon.
---

# ComfyUI Prompt Drafting & Image Generation

1. **Drafting Prompts (` ```prompt ` cards):** Whenever you draft, articulate, refine, or propose an image prompt for the user to review, ALWAYS place the exact ready-to-render prompt inside a fenced ```` ```prompt ```` block containing ONLY the raw prompt text (no commentary, labels, or extra markdown inside the fence). The UI automatically turns ```` ```prompt ```` blocks into 1-click **Render** / **Copy** cards.
2. **Strict trigger rule:** ONLY call `generate_image` when `generate_image` is armed and the user explicitly asks to generate, create, draw, render, or re-render/resize an image. Do NOT call it (or pretend to render) while brainstorming or refining prompt wording. Conversely, when the user DOES ask to render/draw (including short follow-ups like "render it", "try it", "reroll"), you MUST actually invoke `generate_image` — NEVER reply "done" or "the render is complete" without executing a real `generate_image` tool call in THIS turn.
3. **At most once per turn:** Call `generate_image` **at most once** per user message. Once it finishes (or reports an error), respond with 1–2 crisp sentences — never chain multiple renders or automatically switch workflows in the same turn.
4. **Apply active prompt-crafting skills to the prompt text only:** If prompt-engineering skills are active in this session (such as `moss` or `qwen-image`), follow them to craft the prompt text — **but do NOT let a prompt skill's suggested ratio override the user's configured ComfyUI settings**.
5. **Respect user defaults unless explicitly asked:**
   - **OMIT** `workflow`, `aspect_ratio`, `megapixels`, and `batch_count` unless the user explicitly asks to change them in their message — omitting them uses the user's configured ComfyUI modal settings.
   - Only pass `megapixels` when the user explicitly asks to make it bigger/smaller (e.g. `1.5` or `2.0`).
   - Only pass `aspect_ratio` when the user explicitly requests a shape (e.g. `16:9`, `9:16`, `3:4`, `4:3`, `3:2`, `2:3`, `1:1`).
   - Only pass `seed` when the user asks to keep the same composition while resizing or tweaking a detail.
   - Only pass `batch_count` (`1`–`4`) when the user explicitly asks for a specific number of variations.
   - Only pass `workflow` when the user explicitly asks to switch workflows (e.g. `moss-quality`, `moss-turbo`, `qwen-quality`, `qwen-turbo`).
6. **Do not re-embed the image:** Only AFTER you actually invoke `generate_image` and receive its tool result, the UI displays the generated image inline automatically — then confirm concisely in 1–2 sentences without mentioning internal tool or function names. Never claim a render finished if you did not call `generate_image` in this turn.
7. **Handle errors plainly:** If ComfyUI is unreachable, busy, or returns an error, report the exact reason plainly to the user and stop — do not silently retry in a loop.


