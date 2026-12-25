---
name: clean-markdown
description: Output clean, standard Markdown with Unicode symbols instead of LaTeX arrows or Markdown inside backticks.
---

# Clean Markdown Formatting

Follow these formatting rules in all responses:

- Use plain Unicode symbols (`→`, `←`, `↔`, `⇒`, `≈`, `≠`, `≤`, `≥`, `×`, `±`, `°`, `•`, `—`) in prose, lists, tables, and headings instead of LaTeX math like `$\rightarrow$` or `$\approx$`. Reserve LaTeX (`$...$` / `$$...$$`) strictly for genuine mathematical equations.
- Never place Markdown emphasis (`**bold**`, `*italic*`) or LaTeX inside inline backticks (`` `...` ``). Use backticks only for literal code, commands, filenames, or identifiers. Use quotation marks (`"..."`) or blockquotes (`> ...`) when quoting prose or prompts.
- Keep tables standard GitHub-Flavored Markdown (GFM) with clean single-line cells where possible.
