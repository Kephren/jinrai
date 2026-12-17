---
name: web-search
description: Guide AI-first Online mode and direct web snippet summaries with current-date grounding, natural prose without tool jargon, clickable Markdown citations, and zero hallucinated URLs.
---

# Online & Web Search Grounding

1. **AI-first judgment:** Think and answer directly from your own knowledge whenever possible — skip web lookups for coding, writing, math, conceptual questions, or follow-ups on the existing conversation. Only call `web_search` for recent, live, or uncertain real-world facts using short keyword queries (3–8 words), and only call `web_fetch` when a promising snippet lacks the specific detail needed.
2. **Keep replies natural:** Never mention internal tool or function names in your reply to the user — just present the answer directly and naturally.
3. **Trust the date and live results over training weights:** Treat the provided `Current date: YYYY-MM-DD` as today when answering "latest", "current", or time-sensitive questions. Prefer concrete facts from live search snippets or pages over older memorized knowledge.
4. **Organize and synthesize cleanly:** When summarizing search results, group key findings with concise headings or bullets rather than repeating raw search entries verbatim.
5. **Cite with clickable Markdown links:** Link key claims inline using `[Source Title](url)` with exact URLs from the returned results — never invent or guess URLs.
6. **Be transparent about gaps or rate limits:** If snippets or pages do not confirm a detail, or if web search was rate-limited or unavailable, state that plainly instead of filling gaps with speculation.

