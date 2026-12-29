# Bug check: Operandi

The commands, step by step: "Check for bug reports" in `docs/agents/COMMON_REQUESTS.md`. How reports are sorted and labelled: `docs/DISCORD_BUGS.md`. Checks to run: `docs/agents/CHECKS.md`. This page adds what those don't say.

## What "correct" means
- Modo behaviour comes from the specs or from research (`docs/CLEAN_ROOM.md`). The maintainer's build agents never open Modo, its docs, or a reporter's screenshot of it; someone on the research side describes the picture in words.
- No spec? It goes in the "measure first" pile. Today's behaviour stays, and the question goes in `docs/questions/<topic>.md`.
- Interface changes follow `docs/UI_BIBLE.md` (UIC-nn).

## Good to know
- `possible duplicate` is the sorting bot's hunch. Compare it with the original yourself.
- Public comments beyond claiming need the maintainer's OK. So does closing.
- An old report nobody can reproduce, with no answer for more than a day, can be put forward for closing, with an invitation to reopen.
- Comments on GitHub don't reach people who reported on Discord. They need a message there.
- Bugs in one batch can still be separate pull requests. That gives each its own undo line.

## Traps we hit
- **The "bug" was an old build.** Ask which build first.
- **A sweep for dead buttons reported live ones.** Try the button before filing it.
- **A bug that no automatic test could show** appeared after one key press in the real app.
- **"Fixes #n" stayed in an old commit** after the description was changed to "Part of #n", and closed the issue anyway.
- **Two heavy builds at once run a machine out of memory**, and worktrees that share a build folder can pick up each other's stale code.
- **A spec was corrected hours after it was sent.** Check for a newer version before opening the pull request.
