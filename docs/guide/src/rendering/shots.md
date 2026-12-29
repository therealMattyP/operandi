<!-- help-ids: Shots, operandi.shot.add, operandi.shot.delete, operandi.shot.duplicate, operandi.shot.move, operandi.shot.set, operandi.shot.current, operandi.shot.enter, operandi.shot.leave, operandi.shot.skip, operandi.shot.template, operandi.shot.showGroup, operandi.shot.hideGroup, operandi.shot.showActor, operandi.shot.hideActor, operandi.shot.render, operandi.shot.exportCsv, operandi.shot.importCsv ; template: panel ; since: 0.1.2 -->
# Shots

The **Shots** panel lists the shots of a scene, one row per shot: its camera, its frames, the render passes it uses, the actions its actors play, a note, a status, and the file names its renders get.

Open it with **Render › Shots**.

## A shot only picks

A shot stores no scene changes of its own. It picks things the scene already has: a camera, a frame range, one pass in each [pass group](render-passes.md) and one [action](../animation/actors-and-actions.md) of each actor the list shows as a column. If you move a light while a shot is entered, you move it for every shot, exactly as without shots; if a pass is active, the change goes into that pass and every shot that picks the pass sees it.

## Parts of the panel

1. **Add Shot**: a new shot below the selected row, coded `SH010`, `SH020` and so on.
2. **Show Pass Group**: adds a pass group as a column. Right-click a column's title and choose **Hide Column** to take it away again; the pass group itself stays.
3. **Show Actor**: adds an actor as a column, where each shot picks the action the actor plays. Right-click the column's title and choose **Hide Column** to take it away; a hidden column's picks don't count.
4. **Render Marked (n)**: renders every ticked shot. **Stop** ends the batch after the current picture.
5. **CSV**: export the list, or import one (see below).
6. **Names**: the template render files are named from.
7. **The rows**: the **Render** tick, **▶** to enter the shot, then **Code**, **Name**, **Frames**, **Camera**, one column per shown pass group and actor, **Status** and **Renders** (how many renders the shot makes).
8. **Below the rows**: the selected shot's **Move Up**, **Move Down**, **Duplicate**, **Delete** and its **Note**.

Click a shot's code to select it. Every change is one undo step, and the list is saved with the scene.

## Common tasks

### Set up a shot

1. Press **Add Shot**.
2. Type a **Name** and the **Frames**, for example `1-120`, or one frame such as `1` for a still. Leave **Frames** empty to keep the scene's range.
3. Pick a **Camera**. **(scene)** keeps the scene's render camera.
4. In each pass group column, pick the pass the shot uses. **(as is)** leaves that group as it is.

### Pick an action per shot

1. Choose the actor under **Show Actor**.
2. In its column, pick the action the actor plays in each shot. **(none)** plays the animation outside every action. **(as is)** leaves the actor as it was before the shot.

Every frame of a shot renders with the action it picks.

### Look through a shot

1. Press **▶** on its row. Its passes become active, its actors play their actions, its camera becomes the render camera and the timeline shows its frames.
2. Press **●** on the same row to leave. The frame range, render camera and actions come back; the passes stay as they are, as after any pass switch.

Pressing **▶** on another row switches straight to that shot.

### Render product stills in several variants

Tick more than one pass in a column, for example **Oak** and **Walnut** in Material and **Studio** and **Daylight** in Lighting. The shot then renders once per combination: four renders here, as **Renders** shows. To leave a combination out, run `operandi.shot.skip shot:PS100 combo:{Walnut|Daylight}`.

### Name the renders

The **Names** field holds a template; each word in braces is filled in per render:

| Word | Becomes |
|---|---|
| `{code}` | the shot's code |
| `{name}` | its name |
| `{status}` | its status |
| `{passes}` | the passes it renders, joined with `_` |
| `{Material}` | the pass picked in the pass group called Material (any shown group's name works) |
| `{Robot}` | the action picked for the actor called Robot (any shown actor's name works) |
| `{client}` | a column of an imported CSV that the list has no column of its own for |

Empty uses `{code}_{passes}`. A still renders to `<name>_0001.png`, a shot to one file per frame. If two renders would get the same name, **Render Marked** refuses and says so: add `{code}` or a pass group.

### Exchange the list with a spreadsheet

**CSV › Export CSV…** writes one row per shot. **Export CSV for German Spreadsheet…** separates the fields with `;`.

**CSV › Import CSV…** reads one back. Rows are matched by **code**: a code the list has updates that shot, a new code adds one. Before anything changes, the panel shows what the import would do; **Import** applies it as one undo step.

The columns are `code`, `name`, `frames`, `camera`, `status`, `note`, `render`, one per pass group, named like the group, and one per actor, named `action:` and the actor, such as `action:Robot`. Several passes in one cell are split with `|`, never with a comma, so a row never splits in the wrong place:

```
code,name,frames,camera,Material,Lighting,status,note
SH010,Chair reveal,1-120,Cam_A,Oak,Studio,,Slow push-in
PS100,Catalogue,1,Cam_Product,Oak|Walnut|Black,Studio|Daylight,approved,
```

An actor's cell holds an action's name, `none` for **(none)**, or nothing for **(as is)**. An import never makes actors or actions; it says which ones the scene doesn't have.

A pass the group doesn't have yet is made, empty. A column called `group:Lighting` makes the pass group Lighting when there is none. Any other column is kept on the shots for the **Names** template.

## Related

- [Actors, actions and poses](../animation/actors-and-actions.md)
- [Render passes](render-passes.md)
- [Render menu](../menus/render.md)
