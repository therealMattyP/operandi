<!-- help-ids: ; template: tutorial ; since: 0.1.0 -->
# Tutorial 5: work in the background

## What you'll make

A kit called **Save Reminder**. It checks the scene every five seconds
and says how long you have had unsaved changes. Along the way you'll meet
the three things most connected kits need: a start, a stop and a timer.
It takes about ten minutes.

The finished kit is
[`examples/kits/save_reminder`](https://github.com/operandi3d/operandi/tree/main/examples/kits/save_reminder).

## Stage 1: the kit file

Make `save_reminder/kit.toml` in the **Kits** folder:

```toml
[kit]
id = "save_reminder"
name = "Save Reminder"
version = "1.0.0"
api_version = 2
licence = "MIT"
authors = ["Operandi contributors"]
description = "Tutorial kit: says how long the scene has had unsaved changes."

[python]

[[python.command]]
name = "check"
label = "Check Now"
description = "Looks at the open scene right away."

[[menu]]
path = "Save Reminder/Open Panel"
command = "layout.window hash:kit.save_reminder.reminder"

[[panel]]
id = "reminder"
label = "Save Reminder"
status = "Starting"

[[panel.field]]
key = "minutes"
label = "Remind After (Minutes)"
kind = "count"
min = 1
max = 120
default = 10

[[panel.button]]
label = "Check Now"
command = "save_reminder.check"
```

**Remind After** isn't an argument of the command. The code reads it from
the panel whenever it needs it.

## Stage 2: the code

Put this in `save_reminder/python/save_reminder/__init__.py`:

```python
"""Save Reminder: watches for unsaved changes from a timer."""
import time

import operandi

unsaved_since = None


def start(kit):
    """Operandi calls this when the kit is turned on."""
    operandi.every(5.0, check, "Save Reminder")


def stop():
    """Operandi calls this when the kit is turned off. It ends the kit's
    timers by itself, so there is only our own memory to clear."""
    global unsaved_since
    unsaved_since = None


def check():
    global unsaved_since
    if not operandi.scene_file()["modified"]:
        unsaved_since = None
        operandi.panel_set("reminder", "status", "Everything is saved")
        return
    now = time.monotonic()
    if unsaved_since is None:
        unsaved_since = now
    waited = int((now - unsaved_since) // 60)
    limit = operandi.panel_get("reminder", "minutes")
    operandi.panel_set("reminder", "status", message(waited, limit))


def message(waited, limit):
    if waited >= limit:
        return f"Time to save: {waited} min of unsaved changes"
    return f"Unsaved changes for {waited} min"
```

1. **Reload** in the Kit Manager and turn the kit on.
2. Choose **Kits > Save Reminder > Open Panel**.
3. Change something in the scene and watch the status line. It updates
   within five seconds; **Check Now** updates it at once.
4. Save the scene.

How it works:

- `start(kit)` runs when the kit is turned on, and again each time
  Operandi opens with the kit on.
- `operandi.every(5.0, check, ...)` calls `check` every five seconds.
- `stop()` runs when the kit is turned off. Operandi ends the timers
  itself. Close your own files, connections and threads here.
- `check` only looks at the scene, so it leaves nothing in the undo list.
  A timer that changes the scene adds an undo step each time it does.

## Stage 3: when you need a thread

A timer runs on Operandi's turn, so Operandi waits for it. That is fine
for a quick look and bad for a slow download. Slow work belongs in a
thread, and a thread must never call `operandi` itself. It hands the
result over with `operandi.post`:

```python
import threading
import operandi


def fetch():
    text = slow_download()          # takes a while; Operandi keeps going

    def show():                     # runs on Operandi's turn
        operandi.panel_set("reminder", "status", text)

    operandi.post(show, "Show Download", kit="save_reminder")


threading.Thread(target=fetch, daemon=True).start()
```

`slow_download` stands for your own function. `kit=` is needed here
because a thread doesn't know which kit it belongs to.

## What you learned

- `start` and `stop` mark the kit's life; `every` repeats a function.
- Threads do the slow part, and `post` brings the result back.
  [The Python part of a kit](python.md#timers-and-threads) has the exact
  rules.
