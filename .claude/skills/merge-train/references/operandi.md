# Merge train: Operandi

The commands, step by step: "Merge it" in `docs/agents/COMMON_REQUESTS.md`. Who can approve, the owner lanes and the check tiers: `AGENTS.md`. What to look for in a review: `docs/CODE_REVIEW.md`. This page adds what those don't say.

## Good to know
- `scripts/merge-train.sh` needs git 2.38 or newer and a local `main` equal to `origin/main`.
- `scripts/merge-check.sh` ignores a branch name given as an argument. Set `OPERANDI_MERGE_CHECK_COMMIT`.
- Tag letters go on after z: aa, ab. If the tag push is refused, land anyway once everything else is green, and give the maintainer the one line that pushes it.
- Built the train by hand? Regenerate the command guide and the bridge doc if a command changed, as well as running `scene-features.py record`.
- Name every icon or picture change, one by one, in the review.
- After landing, add a "Things to try" card for each change that needs a hand check.

## Traps we hit
- **"Merge what is ready" was read too widely**, and a pull request nobody had approved landed. That is why the list freezes.
- **A cancelled Linux job hid a real slowdown.** A tool went from 0.7 to 12 seconds, and the job was cut off at 60 minutes instead of failing. The cloud Linux job is advisory, so no script stops you: look at its result on the exact commit yourself before landing.
- **A timing test failed on a very busy machine**, and passed alone. Rerun it on a quiet one and say so.
- **A full check makes the Mac too slow to work on.** Ask first if the maintainer is using it.
- **Shared text files clashed in every train.** Each pull request now has its own file in `docs/notes/`, `docs/questions/` and, for new saved data, `scene-features/`.
- **A pull request with a conflict gets no cloud checks**, and it looks the same as "not finished yet".
- **The bug fixer's pull requests (`bug-loop/*`) sat for days** because nobody was told. Look for them after every train.
- **The quick check compares too much when local `main` is stale.** Update it first.
- **The Cycles interface version can change in a train.** Every machine then reruns `scripts/build-cycles.sh`; say so in the report.
