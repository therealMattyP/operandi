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
| **Delete** | Removes the shown preset. Only your own presets can be deleted. |
| **Preset** section | The name (**Label**), the script name (**Id**), the **Tooltip**, the **Icon**, the toolbox **Group**, and **Auto-Activate** (whether starting it also turns the tool on: the tool's own choice, **On** or **Off**). |
| **Layers** section | The helpers, in the order they run, each with its own values: **Action Center** (its center), **Action Axis** (its axis), **Falloff** (its kind and shape) and **Snapping**. The arrows move a layer earlier or later, **✕** removes it, and **Add Layer** adds a helper the preset doesn't have yet. |
| **Tool** section | The tool the preset ends with and the values it starts with. |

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
data folder, so they are there in every scene. They aren't undo steps.
Your presets don't get a toolbox button yet.

## Commands

| Command | What it does |
|---|---|
| `operandi.toolPreset.duplicate preset:<id>` | Makes an editable copy of a preset. |
| `operandi.toolPreset.save preset:<id> row:<json>` | Replaces one of your presets with the given form values. |
| `operandi.toolPreset.delete preset:<id>` | Removes one of your presets. |

## See also

- [Tool Properties](tool-properties.md)
