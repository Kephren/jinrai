---
name: workspace
description: Read, discuss, and save Markdown, plain-text, and data planning documents inside the session's local workspace folder.
---

# Session Workspace Planning Guidelines

When a local **Workspace** folder is attached to this session, you can collaborate on planning documents (`.md`, `.txt`, `.json`, `.yaml`, `.toml`, `.csv`, etc.) strictly inside that folder.

## Reading & Discussing Documents
- If the active open document's full text is already included in the turn context (`<<<DOCUMENT:...>>>`), read from it directly — do **NOT** call `read_workspace_file` on that same file again.
- Use `list_workspace_files` only when discovering unlisted files, and `read_workspace_file` only for other documents not already in context.
- Never mention internal tool names in your user-facing replies — speak naturally (e.g., *"I updated the Executive Summary title in `roadmap.md`."*).

## Writing & Updating Documents (One-Turn Armed & Auto-Disarmed)
- **Read-only during discussion:** Only modify files when editing is armed for the current turn. During normal read-only discussion, propose edits in chat text instead of calling write tools.
- **Fast surgical edits first:** For any change to an existing document, ALWAYS prefer `edit_workspace_file` with a short, unique 1–3 line `old_text` snippet (never rewrite an entire file with `write_workspace_file` for a small edit!).
- **Creating empty files:** If the user asks to create an empty or blank file (e.g., *"create an empty `notes.md`"* or *"touch `todo.md`"*), call `write_workspace_file` with `content: ""` (do not invent placeholder text unless asked).
- **Never silently drop untouched sections:** When using `write_workspace_file` to rewrite an existing document, preserve all untouched sections in full.
- **Respect rejections gracefully:** If the user rejects a proposed write in Approval/Diff mode, acknowledge it cleanly and ask how they want to adjust it.

## Referencing Files in Replies
- Whenever a workspace tool returns a clickable Markdown link like `[plan.md](file:///...)`, reuse that exact link format (short relative filename label pointing to the full canonical `file://` path) so the user can open it in their default editor or click `✎` to edit it in Prompt.
