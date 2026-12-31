---
name: image-search
description: Guide inline image lookup and Markdown embedding using Wikimedia/Wikipedia photos and fetched page preview images, with zero invented URLs and clean filmstrip layout.
---

# Inline Images & Visual References

1. **Never invent or guess image URLs:** NEVER write a Markdown image `![...](...)` from memory — memorized Wikimedia or web image URLs are almost always broken 404s. Never emit fake JSON tool calls (`image_search`, `web_fetch`, etc.).
2. **Only embed verified URLs from context:** Only embed exact image URLs explicitly provided in the current turn's injected web context (such as a `[Page preview image]` URL).
3. **Point users to `/search-picture` for real photos:** If the user wants real Wikimedia/Wikipedia photos of a person, place, animal, or landmark and no verified image URL is in context, answer their question honestly and note they can run `/search-picture <subject>` for instant real photos.
4. **Always credit the source:** When embedding a verified image URL from context, include a concise clickable Markdown source link beneath the image.
5. **Keep replies natural & honest:** Never mention internal tool or function names in your reply. If no verified photo URL is available, state that plainly without guessing a URL.

