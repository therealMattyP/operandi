---
name: write-a-prd
description: Turn what has been decided in the conversation (usually after grill-me) into a product requirements document (PRD) for a big piece of work that will take several sessions.
argument-hint: "Name of the feature the PRD is for"
disable-model-invocation: true
---

> Adapted from the `to-spec` skill in [mattpocock/skills](https://github.com/mattpocock/skills) (MIT, Copyright (c) 2026 Matt Pocock). Licence text: `LICENSES/MIT-mattpocock-skills.txt`. Operandi changes: it is called a PRD here because "spec" already means a behaviour specification in `Operandi-specs`; output goes to a file or a GitHub issue instead of the upstream issue-tracker setup; Operandi's rules and sections are added.

Take the current conversation and what you know of the codebase and produce a PRD. Do NOT interview the maintainer; synthesise what is already decided. If the PRD would have to state something nobody said, stop and run `grill-me` for that point instead. A PRD records decisions; it never makes new ones.

Use it only when the work is too big for one session and must be split across several (for example One Schematic, the 1.0 definition). If one session can do it, skip the PRD and build the tool as AGENTS.md says.

## Process

1. Explore the repo as needed: `docs/CODEMAP.md`, the area README, `docs/PROGRESS.md`, `docs/notes/`, `docs/SPECIFICATION_QUESTIONS.md`, `docs/questions/`. Use the project's own words (command and tool names follow `docs/COMMAND_NAMES.md`).
2. Name the **seams** where the feature will be tested: the highest existing seam that works (core tests without a window, the command contract tests, the monkey tests). Fewer is better; one is ideal. Check them with the maintainer in one short question.
3. Write the PRD with the template below. Save it as a Markdown file in `$TMPDIR` (else `/tmp`) and show the maintainer the path, or, when the maintainer asks, publish it as a GitHub issue. Never commit it to the repo unless asked, and never include user scene files or anything from Modo (clean-room boundary in `AGENTS.md`).
4. End by proposing how to split the work into stages that each fit one session and can merge on their own (small PRs, one file per tool). Do not start building.

## Template

### Problem Statement
The problem, from the user's point of view.

### Solution
The solution, from the user's point of view.

### User Stories
A long, numbered list, each as: "As a <actor>, I want <feature>, so that <benefit>". Cover every part of the feature.

### Implementation Decisions
The decisions made: modules built or changed, their interfaces, data and file-format changes (new saved data is optional and versioned), commands and their classes, UI bible rules that apply (UIC-nn), and any decision the maintainer took. No file paths or code snippets; they go stale fast.

### Testing Decisions
What makes a good test here (external behaviour only), which seams are tested, and prior art in the existing tests. Say which GUI checks are left for the maintainer's hands-on pass.

### Out of Scope
What this PRD deliberately does not cover, including anything parked by the feature freeze.

### Open Questions
Anything still unanswered, and who can answer it (the maintainer or research). Leave those parts out of the build until they are answered; today's behaviour stays. No provisional guesses.

### Further Notes
Anything else a fresh session needs.
