<!-- help-ids: Toolbox, operandi.toolbox.mode, operandi.toolbox.buttons, operandi.toolbox.tabOrder, Tool Tabs ; template: panel ; since: 0.1.0 -->
# The tool bar

The tool bar on the left holds your tools. The tabs down its side pick which ones
show.

## Make it smaller

Drag its right edge.

| Size | What you see |
| --- | --- |
| **Open** | Every tool with its icon and name, and **Tool Properties** underneath |
| **Compact** | One column of icons |
| **Collapsed** | Only the tabs. Point at one to see its tools |

You can also choose one from **Layout > Tool Bar**. In the two small sizes, **Tool
Properties** opens in its own panel when you pick a tool. Drag its title to move it.

## Find a tool

- Roll the mouse wheel over the tools to scroll, or press anywhere on them, even on
  a button, and drag up or down. Let go with a flick and they keep rolling. Click to
  stop them.
- Rest the pointer on a button to see its name and keys.
- A button with a small corner mark holds more tools. Hold it down, or right-click
  it, to pick another.
- Some buttons change while you hold **Alt**: **Array** becomes **Instance Array**.

## Compensation on the Setup tabs

With the **Setup** tools showing, a **Compensation** checkbox sits under **Mesh
Cleanup** and **New Mesh**, whichever tab is open. Turn it on to keep items where
they are when you parent, unparent or constrain them. In **Compact** and
**Collapsed** it's in the **Hierarchy** section of the first Setup tab.

## Open tools at the pointer

Press a key to open a set of tools beside the pointer. Press it again to close them.

| Key | Tools |
| --- | --- |
| **F2** | Modeling |
| **F3** | Brushes |
| **F4** | Setup |

## Reorder the tabs

Drag a tab up or down. To go back, right-click any tab and choose **Reset Tab
Order**.

## Show names instead of icons

1. Open **System > Form Editor**.
2. In the **Look** section, find **Tool Bar Buttons**.
3. Pick **Icons only**, **Icons + Text** or **Text only** for **Compact** and for
   **Collapsed**. Each shows one tool to a row.

For **Collapsed** you can also pick **Same as Open**, which puts the tools side by
side.

## Keep Tool Properties somewhere else

Click **+** beside the **Items** tab and choose **Tool Properties**. It leaves the
tool bar and stays in that panel until you close it.

## Settings

These are in **Preferences > Defaults > UI**.

| Setting | What it does | Default |
| --- | --- | --- |
| **Compact Tool Name Delay** | How soon a tool in **Compact** shows its name | 250 ms |
| **Button Stack Hold Time** | How long to hold a button before its list opens | 350 ms |
| **Tool Bar Scroll Bars** | Shows a scroll bar when the tools don't all fit | Off |
| **Auto-Show Tool Properties** | Opens the settings by themselves in the small sizes. When off, press **Space** to see them | On |

## Keys

| Key | What it does |
| --- | --- |
| **Control+Tab**, **Control+Shift+Tab** | Next or previous tab |
| **Y**, **W**, **E**, **R** | Transform, Move, Rotate, Scale, at any size |

From a script, use `operandi.toolbox.mode`, `operandi.toolbox.buttons` and
`operandi.toolbox.tabOrder`. See [Commands](../reference/commands.md).

## Related

- [Tool Properties](../panels/tool-properties.md)
- [Panels and docking](panels.md)
- [The Form Editor](form-editor.md)
