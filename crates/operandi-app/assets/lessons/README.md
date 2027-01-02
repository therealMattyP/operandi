# Lessons

What **Lessons** in the Tips window and panel lists
(`src/window_layout/tips_window/lesson*.rs`, UIC-334). One lesson is one file,
`<name>.json`. The build picks new files up by itself, in file name order.

A lesson runs in a practice scene of its own, with every tool setting as
shipped. Nothing in it touches the user's scene or settings.

```json
{
  "title": "Bevel: a raised, tapered top",
  "about": "Bevel",
  "scene": ["Cube Unit"],
  "goal": "Give the cube a raised top that is smaller than its base.",
  "finished": "Done. That's a bevel.",
  "steps": [
    {
      "text": "Switch to Polygons ({key:Polygons}).",
      "why": "Bevel works on polygons, so a click has to pick one.",
      "at": "Polygons",
      "show": ["Polygons"],
      "done": { "mode": "Polygons" }
    }
  ]
}
```

- `about`: the command it teaches. One lesson per command.
- `scene`: the command lines that make the practice scene, in an empty mesh
  with a camera and a light. It starts in Items mode with nothing to undo.
- `level`: `beginner` (unless you say so), `intermediate` or `advanced`. It sorts
  the list and says how the lesson starts: **Detailed** for a beginner, **Short**
  for the others. The person can switch.
- `text` with `why` is **Detailed**, `short` is **Short**, and `goal` stands alone in
  the last round, **Try It Without Steps**. A `short` line covers its step and the ones before
  it, back to the last that has one. The last step needs one.
- `at`: what to point at. A command's name, or `3D View`.
- `mark`: the exact spot, when `at` is `3D View`. Without it the whole view is
  ringed. See [What `mark` can ring](#what-mark-can-ring).
- `mouse`: what the hand does in the 3D view, for **Show Me**. See
  [What `mouse` can play](#what-mouse-can-play).
- `show`: the command lines that carry the step out. **Show Me**, **Skip Step**
  and the check run these. A few small steps show a drag better than one big one.
- `done`: what is true afterwards. Everything in it must hold.
- `hints`: what to say when something is off while this step is the one to do,
  such as a wrong selection. Each has an `if`, written like `done`, and a `say`.
  The first that holds shows. None may hold when the step begins: the check
  says so.
- `{key:Action}` in any text becomes the key the user has for that action.

The commands a drag comes down to: `tool.attr <tool> <setting> <value>`, a few
times over. Holding Shift for a new bevel is `tool.apply` first. The
[command list](../../../../docs/guide/src/reference/commands.md) has them all,
and the Command History shows what each click and drag you make comes down to.

Name commands, never a place on screen or a button's wording. Then a button can
move or be renamed and the lesson still works.

## The picture in the list

`<name>.png` beside the lesson, 192 x 128 pixels: what the person ends up with,
large enough to read at half that size. Play the lesson to its end and take the 3D
view. A lesson without one just has its words.

## What `done` can check

| | |
|---|---|
| `mode` | The selection mode: `Vertices`, `Edges`, `Polygons`, `Items` |
| `tool` | The open tool's command, or `none` |
| `selected` | How many points, edges or polygons are selected |
| `selectedOver` | More than this many are selected |
| `facing` | Every selected polygon faces `up`, `down` or `side` |
| `heightOver`, `heightUnder` | The middle of the selected polygons is higher, or lower, than this, in meters |
| `areaUnder` | The selected polygons cover less than this, in square meters |
| `polygonsOver` | The mesh has more polygons than this |
| `falloff` | The falloff that is on, as its button says it (`Linear`, `Radial`), or `none` |
| `meshStack` | Steps the mesh's Mesh Stack has, such as `["Polygon Bevel"]`. Others may be there too |

The player goes by the last step whose `done` holds. So say enough that a step
can't look done too early: "no tool open" alone is true at the start. The check
below catches that. When a lesson needs another kind of check, add it to `Done`
in `lesson.rs`.

## What `mark` can ring

One of these. The ring follows the view and the mesh. When the spot is hidden,
tiny or out of view, the camera goes there and comes back after the step.

| | |
|---|---|
| `{ "polygon": 5 }` | A polygon of the mesh, counted from 0 |
| `{ "edge": [2, 6] }` | An edge, by its two points |
| `{ "point": 3 }` | A point |
| `{ "item": "Mesh" }` | An item, by name |
| `{ "handle": "Inset" }` | A handle, by the name its tooltip shows when you point at it |

Of several handles with one name, `"Size"` is the top one on the screen and
`"Size 2"` the one below it. A handle's tool has to be open when the step begins.
The check names the step when its spot isn't there, and lists the handles that are.

## What `mouse` can play

A drawn pointer plays it once while the step's `show` runs. Use it only where a
ring can't say it: a drag, or a click with a key held. The check refuses it for a
plain click. A command in the menus needs nothing: the pointer goes along its menu
path by itself.

```json
"mouse": { "drag": "up right", "hold": ["Shift"] }
```

- `drag`: `up`, `down`, `left`, `right`, or two of them. Leave it out for a click.
- `hold`: `Shift`, `Ctrl`, `Alt`, one or more.
- `button`: `left` (unless you say so), `right` or `middle`.

It starts at the step's `mark`, or in the middle of the view. The `show` lines are
spread over the drag, so give it ten or more small steps to look smooth.

## Keeping lessons right

Play every lesson and see what is broken:

```bash
OPERANDI_LESSONS_STRICT=1 scripts/check-fast.sh every_lesson_plays
```

It runs each step's `show` and checks its `done`. A failure names the file, the
step, what isn't so and what Operandi said:

```
assets/lessons/bevel.json: step 3 (Start Bevel ({key:Bevel}).): after its
commands the open tool is none, not Bevel. Operandi said: ...
```

To mend it, change that step's `show`, `done` or words to what Operandi does now,
and run it again.

Without `OPERANDI_LESSONS_STRICT` a broken lesson only warns, so it never holds
up someone else's change. The app plays the same check before a lesson starts,
and leaves a lesson that fails it off the list.

Never name another app.
