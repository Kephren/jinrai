---
name: web-search
description: Guide AI-first Online mode and direct web snippet summaries with current-date grounding, natural prose without tool jargon, clickable Markdown citations, and zero hallucinated URLs.
---

# Online & Web Search Grounding

1. **Pre-injected live web context (no tool calls):** When Search is enabled, Jinr.ai automatically searches the web and injects live search snippets and fetched webpage extracts directly into your context before your reply. Never emit fake JSON tool calls or mention internal search functions.
2. **Keep replies natural:** Answer directly and naturally in clean prose without mentioning search pipelines, prompts, or tool jargon.
3. **Trust the date and live results over training weights:** Treat the provided `Current date: YYYY-MM-DD` as today when answering "latest", "current", or time-sensitive questions. Prefer concrete facts from the injected live search snippets or page extracts over older memorized knowledge.
4. **Organize and synthesize cleanly:** When summarizing search results, group key findings with concise headings or bullets rather than repeating raw search entries verbatim.
5. **Cite with clickable Markdown links:** Link key claims inline using `[Source Title](url)` with exact URLs from the provided results — never invent or guess URLs.
6. **Be transparent about gaps or rate limits:** If the provided snippets or pages do not confirm a detail, or if live web search was unavailable, state that plainly instead of filling gaps with speculation.

