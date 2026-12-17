---
name: image-search
description: Guide inline image lookup and Markdown embedding using Wikimedia/Wikipedia photos and fetched page preview images, with zero invented URLs and clean filmstrip layout.
---

# Inline Images & Visual References

1. **Mandatory tool call for visual or appearance questions:** Whenever the user asks to see a picture/photo OR asks what a person, place, animal, landmark, or object looks like, you MUST immediately call `image_search` FIRST before writing your answer.
2. **Never simulate tool calls or invent URLs:** NEVER write a Markdown image `![...](...)` from memory — memorized Wikimedia or web image URLs are almost always broken 404s. Only embed exact URLs returned by `image_search` (or a `[Page preview image]` from `web_fetch`) in the current turn.
3. **Embed cleanly in a compact row:** After `image_search` returns results, copy 1 to 3 of the exact `Markdown embed:` strings verbatim onto a single line separated by spaces so they render side-by-side as a horizontal filmstrip.
4. **Always credit the source:** Include a concise clickable Markdown source link (e.g. `[Wikipedia](source_page_url)` or `[Wikimedia Commons](source_page_url)`) beneath the images.
5. **Use webpage preview images selectively:** If `web_fetch` returns a `[Page preview image: url]` hero image, embed it only when it is visually relevant to the user's question (for example, hardware/product launches, visual news, or when Wikimedia has no photo) — skip generic site banners on purely text-based lookups.
6. **Keep replies natural & honest:** Never mention internal tool or function names in your reply to the user. If no free-license photo is available (such as copyrighted movie stills or obscure items), state that plainly without guessing a URL.

