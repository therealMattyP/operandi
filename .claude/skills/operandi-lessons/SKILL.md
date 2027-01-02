---
name: operandi-lessons
description: Teach someone Operandi inside the app, or write a lesson that ships with it. Use when someone asks where a tool is, how to do something in Operandi, says they are stuck in a lesson, wants to learn what you just built for them, or asks for a new or repaired lesson file.
argument-hint: "What should it teach? (a tool, or something you just made)"
---

# Operandi Lessons

A lesson has the person do something once, in a practice scene, and ticks each step off when the scene shows it is done. It is one small data file with no code in it.

## Which job is this?

| They want | Do |
|---|---|
| "Where is Bevel?" | `help_point` with the command. No lesson. |
| "Which handle is it?" | `help_point` with a `mark`, such as `{"handle": "Inset"}`. |
| "How do I bevel?" | `lesson` `play` with `about`. If there is no built-in lesson, write one and hand it over. |
| "I'm stuck" | `lesson` `status` first. See **When they are stuck**. |
| To learn what you just built | Write a lesson and hand it over. |
| A lesson that ships with Operandi | Write a file in the repo. See **Shipping it**. |

`help_point` and `lesson` are tools of Operandi's MCP bridge and need the app running. If you don't have them, say so, and explain in words instead. Don't claim you pointed at something.

Answer a quick question quickly. Offer a lesson when doing it teaches more than reading it, and ask before you start one the person didn't ask for.

## Rules that never bend

- **Never guess what a tool or setting does.** Look it up (`command_help`, the User Guide's command list) or try it, and read what changed. A lesson that teaches something false is worse than none.
- **Work it out somewhere safe.** Never try commands in the person's own scene. The lesson's practice scene is separate, and handing a lesson over rehearses it for you.
- **Never name another 3D app.**
- **Never type a key or say where a button is.** Write `{key:Bevel}` and the app fills in that person's own key. Show Me Where finds the button.
- **The check passing is not the lesson being good.** Say which of the two you have checked.

## 1. Pick one result

One goal you can see in the 3D view, 3 to 7 steps, about two minutes. "Give the cube a raised top", not "Learn Bevel".

- More than seven steps: two lessons.
- No steps needed: a sentence, or a tip.
- Every option explained: that is the User Guide's job.

## 2. Find the real commands

Do the whole thing once as commands before you write a word. `show` needs the exact lines.

- A button or menu entry is its own name: `Bevel`, `Polygons`, `Drop`.
- A drag comes down to `tool.attr <tool> <setting> <value>`, ten or more times with growing values, so Show Me looks like a drag.
- Holding Shift to start the next bevel is `tool.apply`, then the next values.
- A click on the mesh is `operandi.select.elements layer:1 type:polygon mode:set numbers:5`. The numbers count from 0 and depend on the practice scene, so find the right one. On a `Cube Unit`, 5 is the top.
- By hand, the Command History (F5) shows what each click and drag came down to.

Values are in meters, whatever unit the panel shows.

## 3. Write it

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
    },
    {
      "text": "Click the top of the cube.",
      "why": "With nothing selected, Bevel would take every polygon.",
      "short": "Press {key:Polygons} and click the top of the cube.",
      "at": "3D View",
      "mark": { "polygon": 5 },
      "show": ["operandi.select.elements layer:1 type:polygon mode:set numbers:5"],
      "done": { "mode": "Polygons", "selected": 1, "facing": "up" },
      "hints": [
        {
          "if": { "mode": "Polygons", "facing": "side" },
          "say": "That's a side polygon. Click the top one."
        }
      ]
    }
  ]
}
```

That is the start of the built-in Bevel lesson, not all of it.

- `about`: the one command it teaches.
- `scene`: command lines that build the practice scene in an empty mesh. It starts in Items mode.
- `level`: `beginner` (the default), `intermediate` or `advanced`. A beginner's lesson starts **Detailed**, the others **Short**. The person can switch.
- `text` with `why` is **Detailed** and `short` is **Short**. `goal` has to be enough on its own: after the last step the person can try it again with nothing else. A `short` covers its step and the ones before it, back to the last `short`. The last step needs one.
- `at`: what Show Me Where points at. A command, or `3D View`.
- `mark`: with `3D View`, the exact spot to ring: `{"polygon": 5}`, `{"edge": [2, 6]}`, `{"point": 3}`, `{"item": "Mesh"}` or `{"handle": "Inset"}`. Give one whenever the step is about one thing. A handle goes by its tooltip's name and its tool has to be open when the step begins; `"Size 2"` is the second one from the top. Leave it out for a drag that can start anywhere.
- `mouse`: only for a drag or a click with a key held in the 3D view: `{"drag": "up right", "hold": ["Shift"]}`. Show Me plays it once with a drawn pointer, from the `mark` or the middle of the view. `drag` is `up`, `down`, `left`, `right` or two of them, `hold` takes `Shift`, `Ctrl`, `Alt`, and `button` can be `right` or `middle`. A plain click has the ring; a menu command gets its path by itself.
- `show`: the lines that do the step. Show Me, Skip Step and the check all run them.
- `done`: what is true afterwards. All of it must hold.
- `hints`: what to say when something is off. The first whose `if` holds shows.

### What `done` and `if` can look at

| Write | True when |
|---|---|
| `mode` | The selection mode is `Vertices`, `Edges`, `Polygons` or `Items` |
| `tool` | This command's tool is open, or `none` |
| `selected`, `selectedOver` | Exactly this many, or more than this many, are selected |
| `facing` | Every selected polygon faces `up`, `down` or `side` |
| `heightOver`, `heightUnder` | The middle of the selected polygons is higher, or lower, than this, in meters |
| `areaUnder` | The selected polygons cover less than this, in square meters |
| `polygonsOver` | The mesh has more polygons than this |
| `falloff` | This falloff is on, as its button says it, or `none` |
| `meshStack` | The Mesh Stack has these steps, such as `["Polygon Bevel"]` |

Nothing else exists. If a step can't be seen with these, pick a result that can, or say that the app needs another check. Don't fake it with one that is always true.

### Words

Write it the way you would say it to someone sitting next to you.

- Start with the action, one per step: "Click the top of the cube."
- The reason goes in `why`, in one or two short sentences.
- Call things what the screen calls them, with the same capitals.
- No "simply", no "just", no cheering. "Done. That's a bevel."

## 4. The mistakes that come up

- **A step ticks off too early.** The player goes by the last step whose `done` holds. "No tool open" is true before the lesson starts, so the last step also says what the mesh looks like by then.
- **`done` is too tight.** People drag by eye. Check "higher than 0.52", never the exact height your `show` lines make.
- **A hint scolds at the start.** No hint may hold when its step begins.
- **Only the way you would do it counts.** `done` looks at the result, so a key, a button and a menu all work. Don't write a step that says "use the button".
- **The hint for the likeliest mistake is missing.** Do the step wrong in your head: wrong polygon, nothing selected, dragged the other way. Write a hint for those the checks above can see.

## 5. Hand it over

```json
{"tool": "lesson", "arguments": {"action": "play", "lesson": { ... }}}
```

The app checks it and rehearses every step before the person sees any of it. If something is off, the answer names the step and the reason: mend that and send it again. After three tries that fail on the same step, stop and say what doesn't work.

- At most 64 KB, 30 steps and 200 command lines.
- `scene` and `show` take only commands that change the scene as an undo step. Files, settings, scripts, macros and a kit's own Python are refused.
- It is refused while the person is in the middle of a lesson. Leave that one alone and tell them.

The person sees that AI wrote it, and it isn't kept. Then let them work. Don't do the steps for them, and don't use `stop` unless they ask.

## When they are stuck

1. `lesson` `status`. `step` is what they are reading now, `not_so_yet` is what it still lacks, `hint` is what the app already told them.
2. Say what is missing in one sentence, in your own words. Don't read the step back to them: they have read it.
3. If they can't find something, `help_point` with the step's `at`, and its `mark` if it has one.
4. Still stuck: they can press **Show Me** to watch the step, or **Skip Step** to move on.

If `status` and what they describe don't match, believe them and say the lesson may be wrong.

## Shipping it

For a lesson in Operandi itself, work in a clone of `operandi3d/operandi`, on your own branch from `main`.

- [ ] Read `crates/operandi-app/assets/lessons/README.md`. It wins where it differs from this skill.
- [ ] Add `crates/operandi-app/assets/lessons/<name>.json`. One lesson per command.
- [ ] Add `<name>.png` beside it for the list, 192 x 128: the 3D view at the end of the lesson.
- [ ] Run the check and fix what it names:

```bash
OPERANDI_LESSONS_STRICT=1 scripts/check-fast.sh every_lesson_plays
```

- [ ] Start the app again (lessons are built into it) and play it with the mouse: Detailed, Short, and the last round without steps. Then do a step wrong on purpose.
- [ ] Open a pull request and say what was played by a person and what only the check has seen.

To repair a broken lesson, change that step's `show`, `done` or words to what Operandi does now. If Operandi itself looks wrong, report that instead of teaching around it.

## Done when

The person did it themselves, or the lesson passes the check and a person has played it. Until someone has, say so.
