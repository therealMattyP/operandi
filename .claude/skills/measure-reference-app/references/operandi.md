# Measure a reference app: Operandi

## Which side are you on?
**Working in this repository for the maintainer? You are on the build side.** Don't open Modo, its docs or screenshots of it, and don't look for the research. Use this skill for two things only:
- writing a good question (step 1) for `docs/questions/<topic>.md`, then asking the maintainer for research;
- reading a spec's source marks, and sending back numbered questions (step 8).

The rest is for the research side, which works in a separate, private project. Contributors don't have to split the work this way, but the limits in `docs/CLEAN_ROOM.md` apply to everyone.

## What never goes in this repository
Specs, measurements, raw results, and screenshots of the reference app. A pull request cites rule numbers and says in our own words what Operandi does.

## Rule numbers
A short prefix per topic (`XMP-01`), questions as `XMP-Q01`. Never renumber or reuse one (`docs/questions/README.md`).

## Decisions
The question "can this be merged?" names each place that departs from, or goes beyond, what was measured. The maintainer decides, and the answer is recorded with its date.

## Traps we hit
- **Two rules agreed until the test case was uneven.** The simple cases couldn't tell them apart, and a builder had already started on the wrong one.
- **A scripted command and the tool on screen behaved differently.** Check by hand before a decision rests on it.
- **"It was on" wasn't the default.** An earlier session had switched it on. Reset first.
- **Two sessions shared one copy of the app** and got each other's answers. One at a time, and label every result.
- **Documentation was wrong once.** Spot check it.
- **A shared spec lost its ending** when someone replaced part of it without reading it.
