# Test build: Operandi

The commands, step by step: "Make a test build" in `docs/agents/COMMON_REQUESTS.md` and "Test builds" in `docs/RELEASING.md`. This page adds what those don't say.

## Good to know
- `scripts/bundle-dev.sh` deletes older builds with the same `OPERANDI_DEV_NAME`. Use a new name while one is being tried, and give each its own `OPERANDI_DEV_DATA` folder.
- A build from a train that hasn't landed is provisional. Tell whoever is trying it if the checks fail later.
- Never merge a throwaway branch made to combine open pull requests.
- The Cycles interface version must match on every machine that builds. After a change, rerun `scripts/build-cycles.sh` there.
- Keep the previous published folder, for going back.

## Launch check
Before publishing, unpack the Windows zip fresh and run it for about 100 seconds. Look for the commit in the log, the right graphics card and a clean exit. Run it on a signed-in desktop with the monitor on: without one it can fail, or pick another graphics card, for that reason alone.

## Announcement
The hidden `operandi-build` line on the release page holds the last build's commits and times. The updater and the Discord post both read it.
- Preview the change list from the last **announced** build to this one. Only app features and bug fixes belong in it.
- A release runs the workflow as it was at the tag's commit, so a workflow fix counts only once the tag has moved past it.
- Read the run's log afterwards. A post has gone missing before, and a list has been cut short.

## Traps we hit
- **A build "did nothing" on one tester's computer** and opened fine on ours. The cause was a graphics driver. Ask for the crash file and log before guessing.
- **Local `main` moved during a build.** Pin the commit.
- **"The fix is in" was said before the build was out.** Name the build, not the merge.
