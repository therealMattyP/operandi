<!-- help-ids: Tool Presets ; template: panel ; since: 0.1.1 -->
# Tool Presets

A tool preset is a tool started with its helpers already set: an action
center, an action axis, a falloff or snapping, then the tool with its
values. **Soft Move**, **Flex** and **Flare** are tool presets. The
**Tool Presets** panel lists every preset and shows the one you pick as a
form, so you can read how it is built and make your own. Add it to a panel
group with **+** > **Editors** > **Tool Presets**.

## Parts

| Part | What it does |
|---|---|
| Search field | Shows only the presets whose name contains what you type. |
| Preset list | Every preset, by toolbox group. Your own presets come first, under **User**. The built-in ones are locked. Click one to show it below; double-click it to start it. |
| **Start** | Starts the shown preset, as its toolbox button does. |
| **Duplicate** | Makes an editable copy of the shown preset under **User**, named "<name> Copy". |
| **Graph** | Shows the preset as a graph on the **Schematic** (see below). |
| **Delete** | Removes the shown preset. Only your own presets can be deleted. |
| **Preset** section | The name (**Label**), the script name (**Id**), the **Tooltip**, the **Icon**, the toolbox **Group**, and **Auto-Activate** (whether starting it also turns the tool on: the tool's own choice, **On** or **Off**). |
| **Layers** section | The helpers, in the order they run, each with its own values: **Action Center** (its center), **Action Axis** (its axis), **Falloff** (its kind and shape) and **Snapping**. The arrows move a layer earlier or later, **✕** removes it, and **Add Layer** adds a helper the preset doesn't have yet. |
| **Tool** section | The tool the preset ends with and the values it starts with. |
| **Exposed** section | Every value of the preset, with a check box: a checked value is *exposed*, meant to show on the preset's own panel when it runs. The others are fixed by the preset. |

The form of a built-in preset is greyed out: duplicate it to change it.

## Common tasks

- **Make your own version of a preset**: pick it, click **Duplicate**,
  then change the copy's form. Each change is saved as soon as it is
  valid. If a change would make the preset invalid, for example an empty
  name or a name another preset already uses, the form shows why in red
  and keeps the last valid version.
- **Start your preset**: click **Start**, double-click it in the list, or
  type `tool.set <id> on` in the command line, where `<id>` is the
  preset's **Id** (your copies start with `user.`).
- **Remove your preset**: pick it and click **Delete**. If it is the tool
  in use, the tool is dropped first.

Your presets are saved in the file `tool-presets.toml` in Operandi's user
data folder, so they are there in every scene. Every change to them, from
the form or the graph, Duplicate and Delete too, is one undo step: **Undo**
puts the preset back as it was and saves the file again. Typing in one
field is one step. Your presets don't get a toolbox button yet.

## The preset as a graph

Picking a preset in the list also shows it on an open **Schematic**, in a
preset tab (**Graph** opens the Schematic if it is closed). The tab
behaves like a Mesh Stack's: an unpinned tab shows the preset you pick,
a pinned tab keeps its preset, and a preset is never in two tabs. The
breadcrumb reads **Tool Presets › <name>**.

The graph is a chain: the **Tool** node, then one node per layer in the
order they run (each numbered), then the **Preset** node. A Falloff
layer has its own falloff node under it, wired into it, holding the
falloff's kind, shape and **Start at Tool**. The Preset node lists the
layers left to you ("From the user") and the exposed values. Each value
is a row of its node, its name on the left and its value in a field; an
exposed value's name is orange.

- **Change a value**: edit it in its field. Drag a number, or click it
  and type (**Enter** keeps, **Esc** drops); click a check box or pick
  from a list. Each change is one undo step.
- **Expose a value**: click the port at the left of its row. A small
  editor opens with the value and an **Exposed** check box. **Close** or
  **Esc** closes it.
- **Change the order**: drag a layer node onto a wire of the chain; it
  moves there. Dragging any node elsewhere just moves it, and the preset
  keeps where you put it. **Arrange** puts every node back in line.
- **Add a layer**: right-click empty space to add it at the end of the
  chain, or right-click a chain wire (or press **Tab** with a wire
  selected) to add it into that wire. Only the layers the preset doesn't
  have yet are offered.
- **Select several nodes**: drag a box (or a lasso, from **Select** in
  the toolbar) on empty space, or **Shift**-click or **Cmd**-click nodes
  to add or take them out. Dragging a selected node moves the others with
  it, as one undo step. Dropping a layer on a chain wire moves it there
  only when it is dragged alone.
- **Remove layers**: select them and press **Delete**, as one undo step.
  The Tool and Preset nodes stay.
- **Start** in the toolbar starts the preset, to try it.

Wires can't be drawn or cut by hand: a preset is a straight chain, so the
canvas says why and nothing changes. A built-in preset's graph is read only: a
banner says so, with a **Duplicate** button, and lights up when you try to
change something.

## Commands

| Command | What it does |
|---|---|
| `operandi.toolPreset.duplicate preset:<id>` | Makes an editable copy of a preset. |
| `operandi.toolPreset.save preset:<id> row:<json>` | Replaces one of your presets with the given form values. |
| `operandi.toolPreset.delete preset:<id>` | Removes one of your presets. |
| `operandi.graph.openLevel level:preset:<id>` | Shows a preset's graph on the Schematic. |

## See also

- [Tool Properties](tool-properties.md)
- [Schematic](../rigging/schematic.md)
