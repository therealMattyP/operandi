---
name: measure-reference-app
description: Work out exactly how another application behaves by measuring it from the outside, then write a behaviour-only spec that builders can follow without ever seeing that application. Use when a feature should match a reference app, when a spec has a gap, or when someone is about to guess.
argument-hint: "Which tool or behaviour, and what does the builder need to know?"
---

# Measure a Reference App

Find out what the reference app really does, prove it with numbers, and hand over rules in your own words. No guessing, and nothing copied.

## Before you start

Read `references/operandi.md` first: **if you are building Operandi from this repository, you are on the build side and don't measure anything yourself.** `docs/CLEAN_ROOM.md` and `AGENTS.md` win where they differ from this skill. This is a way of working, not legal advice.

## Two sides, one wall

- **Research side:** may use the reference app. Writes no product code.
- **Build side:** writes the product. Never sees the app, its docs, its screenshots or your raw notes.
- **Only the behaviour spec crosses over.**

Know which side you're on before you open anything. If you have been building this feature, someone else measures it.

**Fine:** using the app as a normal user, its public documentation, its public scripting interface, its plain-text settings files for default values, and studying a file format so that you can open and save it.

**Not fine:** taking the program apart (decompiling, disassembling, debugging, reading its program files), or copying its code, icons, wording, presets or sample files.

## The no-guessing rule

A tool's name tells you nothing about what it does. Every rule carries where it came from:

| Mark | Means |
|---|---|
| measured (script) | A command was run and the numbers read back |
| measured (by hand) | A person or agent did it on screen |
| documented | The public docs say so |
| derived | Follows from measured rules; say which |
| ours | Our own choice, on purpose |
| unknown | Nobody knows yet |

**Unknown is a good answer.** Builders leave that part as it is today, and the question gets logged. "Probably" is not a mark.

## 1. Pin down the questions

Write what the builder must know as yes/no or number questions. Then list the cases to try:

- [ ] The exact case the user reported, and the simplest possible one
- [ ] Option on, option off, and the starting values
- [ ] Zero, small, very large, and exactly at any limit
- [ ] **Uneven cases.** Different lengths, angles, weights. Even ones make wrong rules look right
- [ ] Two separate pieces at once, corners, open borders, nothing selected
- [ ] Undo, repeat, and switching tools halfway, for interactive tools

Check first whether an older spec already answers it.

## 2. Choose how to look

1. Public documentation. Cheap, sometimes wrong, so spot check it.
2. The app's own scripting. Exact and repeatable. Do everything you can here.
3. By hand, on screen. For what scripts can't show: dragging, handles, held keys, what lights up.

**A scripted command isn't always the tool.** The two can behave differently. If the rule is about what a user sees when dragging, confirm at least one case by hand. Collect hand checks into one sitting, most wanted first, instead of asking for the screen ten times.

## 3. Set up clean

- [ ] Your own copy of the app and a new empty scene. Never someone's open work.
- [ ] Note the app version. Don't mix versions in one spec.
- [ ] Reset the tool and print its starting values. "On when I looked" isn't "on by default".
- [ ] Switch off helpers that change the result (snapping, symmetry, falloffs) unless they're the question.
- [ ] One user at a time. Label every result with its case, inside the result itself.
- [ ] Know what crashes or freezes it, and save before those steps.

## 4. Measure

Change one thing at a time, in small steps. Record the numbers that matter (positions, counts, the value on screen), not "looks right". Keep the scripts and raw output on the research side so anyone can rerun them.

Something odd? Repeat it with a different step size, and from a fresh start. Odd results are often the test setup, a leftover setting, or an answer that belongs to the previous question.

## 5. Find the rule, then attack it

Write the simplest rule that fits. Then:

- [ ] Run it against **every** case and list each one that doesn't fit.
- [ ] Invent a case where your rule and the next best rule disagree. Measure that one.
- [ ] No rule fits? Hand over the table of results and mark it unknown.

## 6. Sort out the faults

The reference app has bugs too. When it does something no user would want, don't quietly copy it and don't quietly fix it. Write what it does, then `RECOMMENDATION: ...` with your reason. The maintainer decides. Record the decision and the date as a **deliberate difference**, and don't ask again.

## 7. Write the spec

Behaviour only, in your own words. Short rules with permanent numbers builders can cite:

```markdown
# <Tool>, <question> (v1, <date>)
Behaviour only. Measured by script: <n> cases. By hand: <n>.
<The answer in one or two sentences.>

## The rules
- **ABC-01** <setup, action, result, with numbers>. [measured (script)]
- **ABC-02** ... [ours: <why>]

## Test cases
| Case | Do | Expect |

## Deliberate differences
## Open: ABC-Q01 <what isn't known, and what to do meanwhile>
```

Before it crosses the wall:

- [ ] A builder could write a failing test from every rule.
- [ ] No screenshots, links, copied wording, internal names or raw logs.
- [ ] A question raised by reading **our own** code has been tried in our app too.

## 8. Stay available

Builders send back numbered questions. Answer each as measured, derived or unknown. If you find a mistake, publish a new version with the change on top, never reuse a rule number, and **tell everyone who already built from the old one**.

After it is built, replay the same cases in your product. Each comes out as match, deliberate difference, or open bug. Check the recording before you accuse the product.

## Done when

Every question has a marked answer or an honest unknown, the rule survived every case, departures from the reference have been put to the maintainer by name, and the app is closed with the machine handed back.
