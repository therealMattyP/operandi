# Update check — GUI check

Build: the QA app named in the thread (`scripts/bundle-dev.sh`). Use its
own data folder (`OPERANDI_DEV_DATA`) so your real preferences are
untouched.

The check sends one plain GET to `api.github.com` (the public
`operandi3d/operandi` releases) with the system's `curl`, and nothing
about you. With **Install Updates** off, nothing is downloaded or
installed by the app: OK only opens the release page in your browser.
With it on (the default since 2026-12-19), see "Installing an update"
at the end.

## Faking a newer build

`OPERANDI_UPDATE_FEED=<file>` makes the app read that JSON file instead
of asking GitHub. Make these two files somewhere (e.g. `/tmp`):

`test-newer.json` (Test channel, for macOS, Windows and Linux; the time is
far in the future, so it is always newer):

```json
{"tag_name": "test-build", "prerelease": true,
 "body": "- **macOS**: `Operandi-Test-macOS.zip`, built from [`1a2b3c4d`](https://example.com)\n<!-- operandi-build mac=1a2b3c4d mac_time=4102444800 windows=1a2b3c4d windows_time=4102444800 linux=1a2b3c4d linux_time=4102444800 -->"}
```

A platform with an empty value in that line (`linux= linux_time=`) has no
test build yet: the check offers nothing for it.

`release-newer.json` (Release channel):

```json
[{"tag_name": "v9.0.0", "draft": false, "prerelease": true},
 {"tag_name": "v9.1.0", "draft": true},
 {"tag_name": "test-build", "draft": false, "prerelease": true}]
```

Start the QA app from Terminal with the variable set, for example:

```bash
OPERANDI_UPDATE_FEED=/tmp/test-newer.json OPERANDI_DEV_DATA=/tmp/operandi-qa "/path/to/Operandi update-check <commit>.app/Contents/MacOS/operandi-app"
```

## Steps

1. Preferences (Cmd+,) > Defaults > Application: an **Updates** section
   under Names and Files with **Update Channel** (a dropdown: Release,
   Test; default Test for now) and the checkbox **Check for Updates on Launch**
   (box then text, on). Leave Update Channel on Test. Quit.
2. Start with `test-newer.json` as above. Once the window is up an
   **Update Available** dialog opens: "A newer test build is available,
   built Jan 1 from 1a2b3c4d. You have <commit>, built <date>. OK
   downloads it." Buttons on the right: OK (Ret), Cancel (Esc), Skip
   This Build.
3. Press Return: the browser downloads
   `https://github.com/operandi3d/operandi/releases/download/test-build/Operandi-Test-macOS.zip`
   (the Windows or Linux file on those platforms).
4. Quit and start again: the prompt comes back. Press **Skip This Build**.
   Quit and start again: no prompt.
5. Help > **Check for Updates** (no "…"): the prompt shows even though the
   build was skipped. Esc closes it and nothing changes.
6. Untick Check for Updates on Launch, quit, start: no prompt. Help >
   Check for Updates still works. Tick it again.
7. Set Update Channel to Release, quit, start with
   `OPERANDI_UPDATE_FEED=/tmp/release-newer.json`: "Operandi 9.0.0 is
   available. You have 0.1.0. OK opens the download page." (The draft
   9.1.0 and test-build are ignored.) OK opens `.../releases/tag/v9.0.0`.
8. With Preferences open, choose Help > Check for Updates from the menu
   bar: the prompt waits until Preferences is closed, then opens.
9. Start with `OPERANDI_UPDATE_FEED=/tmp/missing.json` (no such file):
   nothing at launch. Help > Check for Updates: "Couldn't check for
   updates: Couldn't read OPERANDI_UPDATE_FEED (…)."
10. Without the variable, Wi-Fi off: nothing at launch; Help > Check for
    Updates says GitHub could not be reached. Wi-Fi on, Release channel:
    "You have the newest release." (or the offer, if a newer release is
    out).
11. On Linux (the AppImage), steps 2-7 work the same: the Test channel
    reads the `linux=` fields, or the "- **Linux**: ... built from" line
    when the hidden line has none. Change the feed to `linux= linux_time=`:
    Help > Check for Updates says there is no test build for this platform
    yet.
12. Type `operandi.update.check` on the command line: same as the menu.
    Type `pref.value updates.channel Test` and `pref.value
    updates.check_on_launch false`: the Preferences rows follow.

A development build with uncommitted changes (`+dirty` in About) can't
compare commits, so with a test-build feed that has no hidden
`operandi-build` line it says nothing at launch, and the menu check says
why.

## Installing an update (Install Updates, 2026-12-19)

Use a copy you don't mind replacing: an older test build unzipped into a
folder of its own (not your everyday copy), opened from there. A build
made by `cargo run` or `bundle-dev.sh` into `development/` counts as a
development build only on Windows/Linux; a Mac `.app` anywhere works.

1. Preferences > Defaults > Application > Updates shows **Install
   Updates**, on. Hover it: the tooltip says what OK does either way.
2. Help > Check for Updates on the Test channel against the real feed
   (no `OPERANDI_UPDATE_FEED`): **Update Available** ends "OK downloads
   it, then asks to restart Operandi to install it." Click OK.
3. A small **Downloading the Update** window near the bottom shows the
   import window's bar with a percent and "N of N MB". Keep modelling
   meanwhile: nothing stalls, and it drags out of the way. **Hide**: the
   status line counts "Downloading the update… N%" instead; Help > Check
   for Updates brings the window back. After the last byte it says
   "Checking the download…", then "Unpacking the update…". Try **Cancel**
   once: the status line says nothing changed, and Check for Updates
   offers the update again.
4. **Update Ready** opens (OK over Cancel, Ret/Esc shown; UIC-84/97).
   Make a change to the scene first, then click OK: the save question
   appears. Click Cancel there: Operandi keeps running and the status
   line says the update installs when you quit.
5. Quit (Cmd-Q / Alt-F4), answering Don't Save. Operandi closes and does
   NOT reopen. Open the folder: the old copy is gone and the new one is
   there (Mac test builds: the app's name now shows the new commit).
   Open it: the status line says "Operandi was updated (now <commit>)".
   About shows the new commit.
6. Repeat 2-4 with an even older copy, and this time click OK on
   **Update Ready** with nothing unsaved: Operandi quits and the new
   copy opens by itself within a few seconds.
7. Your preferences, layout and recent scenes are as they were in both
   cases.
8. **Mac only, the important one:** does macOS let step 5 happen? If
   macOS shows "Operandi was prevented from modifying apps on your Mac"
   (App Management), or the new copy doesn't open: the next launch must
   say "The update couldn't be installed: ..." and the old copy must
   still open. Note what macOS said in the PR.
9. Turn **Install Updates** off: Update Available ends "OK downloads it."
   again and OK goes to the browser.
10. Can't-install cases (each falls back to the browser and a message
    says why): a Mac copy opened straight from Downloads after
    unzipping in Safari (macOS runs it from a temporary place); on Linux the binary run outside the
    AppImage.
11. **Windows, a copy under `C:\Program Files`:** Update Ready adds that
    Windows asks for permission. OK, then **Yes** on Windows' question:
    the new copy opens by itself, and Task Manager > Details (Elevated
    column) says No for it. Once more with **No**: the old copy opens and
    says Windows didn't get permission. Nothing named `.previous` or
    `.update` is left beside the folder either time.
