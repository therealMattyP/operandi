---
name: test-build
description: Build the app for testers from one known commit, open it to prove it starts, write a list of what to check, and publish only after the maintainer approves that exact build. Use when someone asks for a test build, a private build to try, or to publish a build that has been tried.
argument-hint: "Private or for testers? Which branch or commit?"
---

# Test Build

One commit in, one set of files out. Tried by hand, then published unchanged.

## Before you start

Read `references/operandi.md`: where the commands are, and the traps we hit. `AGENTS.md` and `docs/agents/` win where they differ from this skill.

## Rules that never bend

- **Building is not publishing.** Asking for a build gets a build.
- **Every publish needs its own yes**, from the maintainer, for this exact build, after it exists. Last week's yes is used up.
- **Publish the files that were tried.** Never rebuild "the same thing" in between.
- **One commit for every system.** Never mix.
- **"Built" isn't "opened".** Say which one is true, for each system.
- **Leave the maintainer's things alone:** don't quit their apps, use their settings folder, or replace a build they're testing.

## 1. Which kind?

| | Private build | Tester build |
|---|---|---|
| For | The maintainer, to try something | Everyone testing |
| From | Any branch, even unfinished | The main branch, fully checked |
| Systems | Usually one | All of them |
| Published | Never | After a yes |

If it isn't clear, make a private one. It can't hurt anybody.

## 2. Pin the commit

- [ ] Look at the server's main branch, not your local copy. Write down the full commit.
- [ ] For testers: the full check passed **on this commit**, with nothing cancelled or skipped.
- [ ] No half-finished saved-file changes. Testers' files made with it must open later.
- [ ] Main may move while you build. You stay on your commit.

## 3. Get the machines ready

- [ ] Ask before taking a shared machine or its screen, and check nobody is mid-task.
- [ ] Enough disk space, signed in, and libraries matching what this commit expects.
- [ ] Pause background jobs if needed. Write down how to resume them, and resume them even if the build fails.
- [ ] Build in a fresh work folder of its own.

## 4. Build

Give a private build its own name and its own settings folder, so it can't touch real work. Keep the logs. Check that the finished files contain only what should be shared. If one system fails, fix it and build again from the same commit, or start over with a new commit for all.

## 5. Open it

On every system you can reach, unpack the real file a tester would get, and start it:

- [ ] It opens, and stays open for a minute or two
- [ ] It reports the right commit
- [ ] It found the graphics card
- [ ] One basic thing works
- [ ] It closes cleanly, with no crash report

**Doesn't start? Nothing gets published.** Not even for the systems that work.

## 6. Write the check list

Compare with the last build testers got:

- **Must work:** about seven things, the ones that would hurt most if broken. What to click, what you should see.
- **Nice to try:** the rest of what changed.
- **Not covered:** what neither you nor the list has tested, by name.

Then tell the maintainer where the build is, what is in it, and what you couldn't test. Stop there.

## 7. Publish, after the yes

- [ ] The yes is about this commit. If something was fixed since, that is a new build and a new yes.
- [ ] Preview the announcement. It covers the last **announced** build up to this one: nothing missing, nothing that landed later, and only things users notice.
- [ ] Keep the previous build's files somewhere, as the way back.
- [ ] Upload the exact files.

## 8. Check what people see

- [ ] Download page: right commit, right file sizes, all systems there
- [ ] The app's own updater sees the new build
- [ ] The announcement went out once, with a working link
- [ ] Download one file and open it

Broken? Put the previous build back first, then work out why.

## 9. Tidy up

Resume what you paused, give the machines back, remove your work folders (except one a running test build still needs), and record: commit, time, where the files are, and how to go back.

## Report

```text
<Private / tester> build of <commit>, <date>. Published: <yes / no, waiting for you>
<System>: built, opened, <result>
<System>: built, NOT opened, because <reason>
Try first: <link to the list>
Not covered: <list>
```

## Done when

The files, the page, the updater and the announcement all name the same commit, or it's a private build and nothing left the building. Either way, the report doesn't claim a test nobody did.
