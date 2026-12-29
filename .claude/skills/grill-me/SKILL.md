---
name: grill-me
description: A relentless interview to sharpen a plan or design before anything is built. Use when scoping a new feature or when the maintainer says "grill me".
argument-hint: "The plan, idea or decision to stress-test"
disable-model-invocation: true
---

> Adapted from the `grill-me` and `grilling` skills in [mattpocock/skills](https://github.com/mattpocock/skills) (MIT, Copyright (c) 2026 Matt Pocock). Licence text: `LICENSES/MIT-mattpocock-skills.txt`. Operandi changes: the two upstream skills are merged into one, and the clean-room and plain-language rules below are added.

Interview the maintainer relentlessly until you reach a shared understanding of the plan. Map it as a **design tree**: every decision branches into the decisions that hang off it.

Work the tree in **rounds**. The **frontier** is every decision whose prerequisites are already settled: the questions you can ask _now_ without guessing at answers you haven't heard yet. Ask the whole frontier in one round: number each question and give your recommended answer. Then wait for the answers before the next round.

Format a round like so:

```
❓ **Q1** - **<question title>**: <question body, might be multiple paragraphs, including multiple choices>

➡️ <your recommended answer>

---

❓ **Q2** - **<question title>**: <question body>

➡️ <your recommended answer>
```

Word each question so "yes" accepts your recommended answer.

Each round the answers reshape the tree: settled decisions push the frontier outward and unblock questions that depended on them. Recompute the frontier and ask the next round. A question whose answer depends on another question still open in this round belongs to a _later_ round.

Finding _facts_ is your job, never the maintainer's. When a question needs a fact from the repository (what exists, what a tool does today, which area owns it, what `docs/PROGRESS.md`, `docs/notes/`, `docs/questions/` or `docs/SPECIFICATION_QUESTIONS.md` already say), look it up, or have a sub-agent with a fresh context look it up. The _decisions_ are the maintainer's: put each to them and wait.

## Operandi rules for a grilling

- Plain language, no developer-speak; the maintainer is new to Git and code. Keep questions short.
- Ask about scope as well as design: what is in, what is explicitly out, and whether it fits the current feature freeze (see the maintainer's standing rules). Where a question touches the UI, name the UI bible rule (`docs/UI_BIBLE.md`, UIC-nn).
- Behaviour questions the specs should answer are not for the maintainer to guess at: if a spec is missing, log it in `docs/questions/` as AGENTS.md says and recommend asking for research. Never offer a guess as the answer.
- Obey the clean-room boundary in `AGENTS.md`: never look up facts from Modo, its guide, kits or SDK.

The session is done when the frontier is empty: every branch visited, every fact looked up, nothing silently assumed. End with a short summary of what was decided and what is out of scope. Do not act on it (no code, no branch, no tickets) until the maintainer confirms you have reached a shared understanding.
