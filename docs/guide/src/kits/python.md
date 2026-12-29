<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# The Python part of a kit

A kit (API 2) can carry Python that Operandi runs while the kit is on.
Use it for anything that has to look at the scene, work something out,
or talk to another program. [Tutorial 2](python-panel.md) builds one step
by step; this page is the reference.

Python comes inside Operandi on macOS, Windows and Linux. The functions
your code can call are on the
[Python reference](../scripting/python-reference.md).

## Files

```toml
[kit]
id = "my_kit"
name = "My Kit"
version = "1.0.0"
api_version = 2
licence = "MIT"

[python]
path = "python"        # optional; this is the default

[[python.command]]
name = "tidy"
label = "Tidy Scene"
description = "Removes empty meshes."
args = ["keep"]
```

Operandi puts the kit's `python` folder on Python's search path and
imports the module named like the kit's id. That is either
`python/my_kit/__init__.py` or `python/my_kit.py`.

A Python package your kit needs can go in the same folder. A package with
compiled parts must match the user's system and Operandi's Python
version, so ship one kit package per system.

## Starting and stopping

| Function | When Operandi calls it |
|---|---|
| `start(kit)` | The kit is turned on, Operandi opens with it on, or it is reloaded. |
| `stop()` | The kit is turned off or reloaded. |

Both are optional. `kit` has `id`, `name`, `folder` (the installed kit)
and `python_folder`.

After you change the code, click **Reload** in the Kit Manager. It stops
the kit, reads its module again and starts it. Other files of your kit
that the module imports are only read again when Operandi restarts, so
keep code you are still changing in the main file.

## Commands

Each `[[python.command]]` is the command `<kit id>.<name>`. It calls the
function of the same name.

| Field | Required | What it does |
|---|---|---|
| `name` | yes | Letters and digits, starting lower case. Also the function's name. |
| `label` | yes | Its name in the undo list, after the kit's name. |
| `description` | no | One sentence about it. |
| `args` | no | The names of the values it takes. |
| `answers` | no | `true` hands the function's return value to the script that ran the command. |
| `effect` | no | `edit` (the default), or `query` for a command that only [answers](#commands-that-only-answer). |
| `needs` | no | When the command can run. Its buttons are grey otherwise: see [Grey out a button](#grey-out-or-light-a-button). |

- Give values by name: `my_kit.tidy keep:Camera`. Values by position
  aren't read.
- **Every value arrives as text.** Convert it: `int(count)`,
  `float(size)`, `on == "true"`.
- A value the person leaves out isn't passed, so give each argument a
  default in Python. A name that isn't in `args` is refused before your
  code runs.
- The command waits its turn and then runs as one undo step, named after
  the kit and the label. If it changes nothing, there is no undo step.
- What the function returns is not used, unless the command says
  `answers = true`. Then a script that runs it with `operandi.run` gets
  the returned value back.

### Commands that only answer

`effect = "query"` says the command looks something up and changes
nothing:

```toml
[[python.command]]
name = "status"
label = "Status"
effect = "query"
```

- `operandi.query("my_kit.status")` and `operandi.run` both return what the
  function returned, so `answers` isn't needed. Typed, its answer shows on
  the status line.
- It never adds an undo step.
- Operandi refuses any change it tries to make to the scene, and the
  function gets a `CommandError`.

### Grey out or light a button

Say in `kit.toml` what a command needs, and Operandi greys its buttons and
menu entries until the scene fits. The kit's code isn't asked:

```toml
[[python.command]]
name = "bridge"
label = "Bridge"
needs = { modes = ["edge"], selection = 2 }
```

The tooltip then says what is missing, such as "Needs Edge mode" or
"Select at least 2 edges first". The parts of `needs` are in the
[reference](manifest.md#needs).

For anything else, such as a connection that is off, call
`operandi.command_state` when it changes:

```python
def start(kit):
    operandi.command_state("sync", enabled=False, reason="Turn on Link first")

def link(on="true"):
    linked = on == "true"
    operandi.command_state("link", lit=linked)
    operandi.command_state("sync", enabled=linked,
                           reason=None if linked else "Turn on Link first")
```

- `enabled=False` greys the command, with `reason` as the tooltip.
  `enabled=True` clears it. `lit=True` shows the button as on, and ticks
  the menu entry. What you leave out stays as it was.
- A grey command doesn't run from a key, a typed line or a script either.
  They get the same reason.
- Operandi remembers what you said until the kit stops or is reloaded, so
  set the starting state in `start`.
- A kit can only change its own commands.
- Buttons that run one of Operandi's own commands don't change.

### Errors

Raise `operandi.CommandError("Select a mesh first")` to stop with a
message. Any other Python error stops the command as well. The status line
shows the last line of either, and **System > Script Console** shows all
of it.

### What `print` does

Text from `print` goes to the Script Console, from commands, timers and
threads alike.

## Timers and threads

| Call | What it does |
|---|---|
| `operandi.every(seconds, fn, label)` | Calls `fn` again and again, at most 20 times a second. Returns a timer with `.stop()`. |
| `operandi.on(kind, fn)` | Calls `fn(event)` after something changed ([recipe](recipes.md#do-something-when-the-scene-changes)). `fn` can read but not edit. Returns a listener with `.close()`. |
| `operandi.post(fn, label, kit="my_kit")` | Calls `fn` once, as soon as Operandi is free. Any thread may call it. |

- Only code on Operandi's turn may call `operandi`: commands, `start`,
  `stop`, and functions run by `every` and `post`. A thread of your own
  must use `post`.
- Each call that changes the scene is its own undo step, named by
  `label`.
- A timer skips a beat while its last call is still waiting. It doesn't
  pile up.
- Turning the kit off ends its timers. End your own threads in `stop()`.
- Keep these functions short. Operandi waits for them.
- `kit=` can be left out in code the kit itself runs, but not in a thread.

## Permissions

```toml
[permissions]
network = ["localhost:8980"]
folders = ["{cache}/my_kit"]
programs = ["My Renderer"]
```

The person sees these when they turn the kit on.

| Field | Allowed values |
|---|---|
| `network` | `localhost`, `127.0.0.1` or `[::1]`, with a port. No other computers. |
| `folders` | A folder that starts with `{cache}`, `{data}`, `{documents}`, `{home}` or `{temp}`. |
| `programs` | The names of programs the kit starts. |

Operandi doesn't stop a kit's Python from doing more than it declares.
The list is your promise to the person, so keep it complete.

## What Python can reach

- A mesh with all its maps: [Whole meshes](mesh-packet.md).
- Any command line, with `operandi.run`, and any question, with
  `operandi.query`.
- Items, channels, tags, meshes, materials, lights, cameras and
  animation, with the functions on the
  [Python reference](../scripting/python-reference.md).
- Which items are selected: `selected` in `operandi.items()`. Which points,
  edges or polygons are: `operandi.selection()`.
- The scene as a renderer sees it: [Reading the
  scene](scene-data.md).

- The person, with a message, a question, a file picker or a progress
  window: `operandi.message`, `operandi.ask`, `operandi.ask_values`,
  `operandi.pick_file` and `operandi.progress`.
