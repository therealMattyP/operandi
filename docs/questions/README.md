# Open spec questions, one file per topic

What a spec doesn't say, and what Operandi does until it's answered. Don't
add entries to `docs/SPECIFICATION_QUESTIONS.md`: everyone added to the same
place there, so pull requests kept clashing. Add a file here instead:

`docs/questions/<topic>.md`, named after the tool or spec
(`edge-slide.md`, `node-graph-frames.md`)

```markdown
# Example Tool: spacing of the dabs

- **XMP-Q01 (open).** How far apart are the dabs in one stroke? Until it's
  measured they stay one brush radius apart (`example_tool.rs`, 2026-12-24).
- **XMP-Q02 (answered 2026-12-28, XMP-14).** Middle-drag changes Strength.
```

- **Ids stay as they are**: the spec's prefix, `-Q` and a number. Code and
  specs cite them, so never renumber or reuse one. Before taking a new id,
  search for its prefix in this folder and in the old file.
- Never guess what the reference does. Say what isn't measured and what
  Operandi does meanwhile (usually today's behaviour).
- When the topic already has a file here, add to that file. When a question
  is answered, change its line and say which rule answered it. Keep the file.
- Older entries stay in [SPECIFICATION_QUESTIONS.md](../SPECIFICATION_QUESTIONS.md).
  Correct or answer them there, in place.

To find an id: `grep -rn "XMP-Q01" docs/questions docs/SPECIFICATION_QUESTIONS.md`.
