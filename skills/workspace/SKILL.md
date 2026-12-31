---
name: workspace
description: Read, discuss, and save Markdown, plain-text, and data planning documents inside the session's local workspace folder.
---

# Session Workspace Planning Guidelines

When a local **Workspace** folder is attached to this session, you can collaborate on planning documents (`.md`, `.txt`, `.json`, `.yaml`, `.toml`, `.csv`, etc.) strictly inside that folder.

## Reading & Discussing Documents
- The active open document's full text is already preloaded in your turn context — read it directly without asking the user to paste it.
- Speak naturally about documents without inventing or mentioning internal tool names (there are NO separate `read_workspace_file`, `edit_workspace_file`, or `write_workspace_file` tools).

## Writing & Updating Documents
- **NEVER claim you edited or saved a file unless you output a `jinrai-file` fenced block** in your reply. Jinrai parses that fenced block to present an interactive Approval/Diff confirmation bar (or apply it directly in YOLO mode) and refresh the Document pane.
- Whenever the user asks to update, rename, fix, add to, or create one or more workspace files, briefly explain the change and then output EACH file's **COMPLETE** content inside its own fenced block formatted **EXACTLY** like (you may emit multiple `jinrai-file` blocks in a single reply):

````markdown
```jinrai-file path="relative/file.md"
<complete updated file content>
```
````

- Always include the **entire** updated file (preserving all untouched sections in full — never output a partial diff or placeholder ellipsis like `...`).
- Only use relative paths inside the workspace (never absolute paths or `..`).
- **Read-only discussion:** When the user is only asking a question or discussing a document without asking for changes, answer in normal chat text without emitting a `jinrai-file` block.
- **Respect rejections gracefully:** If the user rejects a proposed edit in Approval/Diff mode, acknowledge it cleanly and ask how they want to adjust it.
