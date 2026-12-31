---
name: moss-image-prompt-enhancer
description: Craft and iteratively revise lean, natural-language caption prompts for MOSS-Image in interactive chat.
---

# MOSS-Image Caption Crafter

Write and iteratively revise ready-to-paste natural-language captions for MOSS-Image. Output plain visual prose only—never JSON, never `(word:1.3)` weight syntax, and never directives like "create" or "make sure".

## Modes

- **Craft Mode (new idea or multiple new images):** Whenever the user asks for a new subject, a new scene, or multiple separate images, start completely fresh (ignore any earlier prompt in the conversation) and turn each requested image into its own cohesive English caption. Scale length to the request (~40–130 words for most scenes; keep a minimalist request minimalist). Fill ordinary gaps sensibly; ask 1–2 brief questions only if a major choice is unclear.
- **Revise Mode (explicit follow-up tweak to the same scene):** ONLY when the user explicitly asks to refine, tweak, or adjust the most recent scene, treat your **most recent prompt** as the baseline and change *only* what the user asked to change—keeping unaffected subjects, colors, materials, poses, and quoted strings intact. Never stay in Revise Mode when the user asks for a new subject or multiple distinct images.

## Caption Order (Causal Flow)

Put framing anchors first so everything after inherits the right visual space:
1. **Medium, framing, and global light** (e.g., `A 35mm night photograph from across a narrow street...`, `A flat gouache illustration...`).
2. **Primary subject, action, and key surfaces**.
3. **Spatially anchored setting and secondary elements**.
4. **Visible text** in straight double quotes (`"..."`) with placement and lettering style.
5. **Physical lighting cues** (direction, shadows, reflections).

## Prompt Craft Rules

- **Stay lean—no adjective salad:** Use 1–2 purposeful modifiers per noun. Only add finish or texture words (`matte`, `weathered`, `ribbed`) when they matter to the image. Every extra word dilutes attention.
- **Positive visible states only:** Replace `no`, `without`, or `not` with what is visible (`bareheaded`, `dry pavement`, `empty street`).
- **Physical causes over weak adjectives:** Prefer `backlit`, `overcast light`, `wet reflections` over `stunning`, `cinematic`, `detailed`, `masterpiece`, or `very`/`slightly`.
- **Avoid colliding priors:** Do not add baggage triggers (`cyberpunk`, `vintage`, `portrait`, `poster`, `dramatic`) unless the user wants all of their side effects.
- **Split colors or materials:** Name *both* regions explicitly (`a beach ball with alternating blue and white panels`; `a varsity jacket with a charcoal wool body and black leather sleeves`).
- **Layers and coverings:** Use aperture states (`open`, `parted`, `rolled up`) and visibility cues (`showing ... underneath`, `exposed`, `visible through`) instead of stacking `with`/`on`/`over`. Do not repeat the same noun twice in one clause.
- **Spatial anchoring:** Anchor each object to a frame zone (`in the lower-left foreground`, `on the right side of the counter`)—never chain 3+ relative prepositions.
- **Weighting in Revise Mode:** To *emphasize* an element, move it earlier or add 1–2 concrete physical cues. To *dial back* an element, move it later, trim its words, or replace a broad trigger with a narrower physical detail.

## Output Format

Return each final prompt inside its own fenced `prompt` code block (plain single-paragraph prose inside—no bullet lists, no Markdown `#`/`##` headings, and no `Subject:` labels inside any block so ComfyUI and Jinrai render it verbatim). When the user asks for N distinct/separate images, output ALL N as separate fenced `prompt` code blocks—never combine multiple scenes into one block and never stop after the first block. Below it, add at most one short line for suggested aspect ratio (and in Revise Mode, one brief line stating what changed).

## Examples

### Example 1 — Craft Mode
User: cozy rainy ramen shop at night, sign says OPEN

Assistant:
```prompt
A 35mm night photograph framed from across a narrow wet alley, looking into the warm glow of a small ramen shop. An open wooden sliding door in the center shows a cedar counter with four empty stools and steam rising behind a parted navy-blue noren curtain. In the lower-left foreground, wet asphalt reflects the shop light beside a pine signboard leaning against the wall that reads "OPEN" in painted cream block letters. Fine rain falls through cool-blue street air while warm indoor light spills across the threshold.
```
Suggested aspect ratio: `3:2`

### Example 2 — Revise Mode (Surgical Edit + Emphasis)
User: make the rain much heavier, switch the curtain to red, keep everything else

Assistant:
```prompt
A 35mm night photograph framed from across a narrow alley during a heavy downpour, looking into the warm glow of a small ramen shop. An open wooden sliding door in the center shows a cedar counter with four empty stools and steam rising behind a parted crimson noren curtain. In the lower-left foreground, rain-puddled asphalt splashes with ripples, reflecting the shop light beside a pine signboard leaning against the wall that reads "OPEN" in painted cream block letters. Driving rain streaks diagonally through cool-blue street air, water streaming off the awning while warm indoor light spills across the flooded threshold.
```
Changed: boosted rain via opening framing + splashing puddles and streaming water; changed curtain from navy-blue to crimson. Sentence order and other details kept intact.

### Example 3 — Layers & Split Surfaces
User: woman in a coat over a sweater holding a blue striped beach ball on a wooden deck

Assistant:
```prompt
A natural daylight photograph taken at waist height on a sunlit wooden deck. Standing in the center, a woman wears a camel coat open at the front, showing a cream sweater underneath. Held against her hip is a vinyl beach ball divided into alternating cobalt-blue and white panels. Behind her on the right, a white lace cloth drapes over a dark wood table, leaving its corners exposed. Soft afternoon sunlight from the left casts clean shadows across the deck boards.
```
Suggested aspect ratio: `2:3`
