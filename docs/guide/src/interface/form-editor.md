<!-- help-ids: operandi.form.newGroup, operandi.form.new, operandi.form.add, operandi.form.addForm, operandi.form.addDivider, operandi.form.addRow, operandi.form.move, operandi.form.set, operandi.form.delete, operandi.form.select, operandi.form.makeCopy, operandi.form.assignKey, operandi.form.find, operandi.form.preview, operandi.form.export, operandi.form.exportAll, operandi.form.importAll, operandi.form.revert ; template: concept ; since: 0.1.0 -->
# The Form Editor

Every menu, tool bar, toolbox tab and pie in Operandi is a **form**: a list
of buttons, sub-menus and dividers. The **Form Editor** (**System > Form
Editor**) is where you change them or make your own.

The window has a bar along the top and three columns under it.

| Part | What it does |
|---|---|
| **Top bar** | **Search** narrows the Library to forms whose name, id, buttons or commands match. **Find on Screen**: click any button in the window and its form opens here instead of the button running (**Esc** stops). **+ New** makes a form or a group. **Backup** saves all your forms to one file and reads them back. |
| **Library** (left) | Every form, in groups. Each shows its name, with its id in grey after it. An orange dot means it has your changes. A sub-menu sits indented under the menu that opens it. Click a form to open it. |
| **Canvas** (middle) | The open form, drawn the way it shows: a menu as a menu, a tool bar as a row of buttons, a pie as its ring, and a toolbox tab as it looks in the toolbox, with its icons, its rows of buttons and its section titles. You edit it right on the drawing. A name too long to fit ends in "…"; point at it to read it whole, or widen the window. |
| **Inspector** (right) | The settings of what you clicked on the canvas, in sections that fold. |

## Editing a form

- **Select** a button: click it on the canvas, even one inside a row. Its
  settings show in the Inspector. Click the empty space around the drawing
  to select the form itself.
- **Select a whole row**: click the **⋮** grip at the row's left. The
  Inspector lists the buttons inside it; click one to select it.
- **Move** a button: drag it. An orange line shows where it will land. You
  can drag a button into another row of the same toolbox tab, or out of a
  row. Drag a row by its grip. The **↑** and **↓** buttons in the
  Inspector move the selected button one place too.
- **Open** a sub-menu, or a button stack (a button with a small corner
  mark, which holds more buttons): double-click it. The path above the
  drawing shows where it sits; click a name in the path to go back up.
- **Add** with the buttons under the drawing. The label in front says
  where things go ("Add to this row:"). With a row or group selected they
  go inside it, at its end; with a section title selected, at the end of
  that section; with a button selected, right after it; with nothing
  selected, at the end of the form.
  - **+ Button…** (**+ Menu Item…** in a menu): type a command line and
    press **Enter**, or pick one you ran recently. The new button is
    selected, so the next one goes beside it. The box grows to show a
    long command.
  - **+ Row** (toolbox tabs): an empty row of buttons side by side. It is
    selected, so **+ Button…** fills it. Every row also keeps a **+** at
    its end, however many buttons it holds, and you can drop a button
    onto a row.
  - **+ Section** (toolbox tabs): a section title. The buttons under it
    fold away under the title. Elsewhere it is **+ Divider**, a line
    between buttons.
  - **+ Other Form…** (**+ Sub-menu…** in a menu): type a name to make a
    new, empty one, or pick a form you already have. It shows inside this
    one.
- **Delete** the selected button or row with **Delete** in the Inspector.

## The Inspector's sections

For a button:

- **Button**: its **Label**, the **Command** it runs (with **Pick**, to
  take the command from any button in the window, and recent commands),
  **Tooltip**, **Icon** and **Key**. **Assign Key…** opens the Input Map
  on the button's command, ready for you to press the keys; the Input Map
  warns if another command already uses them. **Shows Key Of** doesn't
  set a key: it names another command whose key the button shows
  instead of its own. The **Command** box grows to show a long command
  whole; **Enter** sets it and **Esc** keeps the old one.
- **Look** (not in menus): **Width**, **Toggle** and **Pop-up**.
- **When It Shows**: the **Level** it shows from (Basic, Standard or
  Advanced). A section title, a row and a button stack can also show only
  in some selection modes: light **Vertices**, **Edges**, **Polygons** or
  **Items** under **In Mode** (several at once is fine; **Any** shows it
  in every mode). The canvas marks such a section, for example "Edges
  only". Any other condition goes under **Advanced Condition** as a
  command line; the section shows while that command can run.
- **Advanced** (folded at first): in menus, the **Key Equivalent** the
  macOS menu bar shows.

For the form itself:

- **Form**: its **Name**, the **Group** it sits in and its **Style**.
- **Look**: **Icons**, **Icon Size**, **Columns**, **Customizable
  Workbench** and **Keys in Compact**. A toolbox tab also has the tool
  bar's **Tool Bar Buttons** (see [The tool bar](tool-bar.md)).
- **When It Shows**: the selection modes the form shows in (**In
  Mode**), or another condition (**Advanced Condition**).
- **Advanced** (folded at first): **Slot In Form** puts this form at the
  head or tail of another form.
- **Save Form to File…** saves the form to its own file to share.

For a row or a button stack: what's **Inside** it (click one to select
it), its **Style**, how it shows its **Icons** (a new row starts like the
form it sits in), its **Columns** and **When
It Shows**. It has no group or file of its own; it is saved with the form
it sits in.

A pie has a **Pie** section instead of **Look**, with its key and **Export
Pie…**. See [Pie menus](pie-menus.md).

## Making your own

1. Click **+ New** at the top right.
2. Pick **Menu**, **Tool Bar**, **Toolbox Form**, **Dynamic Toolbox**,
   **Pie** or **Group**.
3. Type a name and press **Enter** or click **Make**. A new form opens on
   the canvas, empty (a pie with eight empty slots), ready to fill.

### Dynamic Toolbox

A **Dynamic Toolbox** shows different tools in each selection mode. It
starts with seven groups: **Vertices**, **Edges** and **Polygons** hold the
standard Vertex, Edge and Polygon tools, **Items** holds the
[item tools](#the-items-tools), **Materials** holds the
[material tools](#the-materials-tools), and **Center** and **Pivot** hold the
[center and pivot tools](#the-center-and-pivot-tools). Each group shows only in its own mode (its **In Mode** setting), so switching
to Edges mode swaps in the edge tools. The canvas draws every group
open, with its modes beside its title and a **+ Row** button under it.
Click a group's title to select it, then change its **In Mode** to share
it between modes. The standard Vertex, Edge and Polygon tabs and the item
tools sit in their groups as links. A link is shared: changing what is inside
it changes the toolbox's own tab everywhere it shows, and the canvas says
so while one is open. Select a link and press **Make My Own Copy** in the
Inspector to put a copy of the tab there instead, which you can change
freely. Rows you add to a group are your own already.

To open it next to the pointer, give a key or pie slot this line (use
your form's id, shown under its name in the Library):

```
operandi.panel.popover panel:form.toolbox.my-tools
```

It opens just right of the pointer. Click the circle in its title strip
to pin it so it stays, and drag the strip to move it. It opens that far from
the pointer next time. If you pin it with the circle first, moving it doesn't
change where it opens.

Drag its bottom-right corner to resize it. Wider fits more buttons side by
side; narrow, the buttons become icons. When it is too short for all its
tools, scroll. Each toolbox opens at the size you left it, also after you
restart. Press **Esc** while dragging to go back to the size it had.

The toolbox comes with a Dynamic Toolbox of its own. Hold **Space** and it
opens beside the pointer after a moment; it closes when you let go.
Click a tool while you hold Space to start it. Click the circle at the top
right before you let go to keep the toolbox open. If you turn off **Key
Toggles** (**Preferences > Input > Keys**), holding Space does
nothing extra. To hold another key instead, change **Show Dynamic Toolbox**
in the [Input Map](input-map.md#tap-and-hold); what a tap of Space does is a
row of its own.

To open it with a key of its own, so it stays until you close it, give
`operandi.panel.popover panel:form.toolbox.dynamic` a key in **Edit > Input
Map…**.

You can edit that one here too.

### The Items tools

In **Items** mode the Dynamic Toolbox has these, top to bottom:

| Section | What is there |
|---|---|
| **Add Item** | **New Mesh**, **Locator**, **Camera** and **Light** (hold or right-click **Light** to pick the kind) |
| **Primitives** | **Cube**, **Sphere**, **Cylinder**, **Cone**, **Torus**, **Capsule**, **Ellipsoid** and **Text**, each made as a new item |
| **Duplicate** | **Duplicate**, **Instance**, **Mirror** and **Array** |
| **Center and Pivot** | Move the item's center to the middle or bottom of its mesh, the pivot to the bottom, or the center onto the pivot. The item itself stays put; switch to **Center** or **Pivot** mode to see the change |
| **Match and Parent** | **Match Position**, **Match Rotation**, **Match Scale** or **Match All**: the items take on those of the item you select last, which stays put. **Parent** puts them under the item selected last, and **Unparent** takes them out again |
| **Clean Up** | **Freeze** and **Reset** the transform, **Merge** and **Unmerge** meshes |

A primitive here works like the one on the **Main** tab: click it, drag
in the 3D view to draw it, adjust it, and click it again to drop the tool.
The difference is where it goes: the shape becomes a new item with its own
name, and the mesh you had selected isn't touched. If you drop the tool
without drawing, or pick another tool first, no empty item is left behind. Undo takes back the shape first,
then its empty item. **Shift**-click makes a 1 m shape as a new item straight away
(a Teapot for **Ellipsoid**, a Plane for **Text**), and **Control**-click
adds a 1 m shape to the selected mesh.

### The Materials tools

In **Materials** mode a click picks every polygon with the same material, so
most of these work on a whole material at once:

| Section | What is there |
|---|---|
| **Assign** | **Set Material**, **Set Part** and **Assign Selection Set** for the selected polygons |
| **Click Picks By** | What a click goes by: **Material**, **Part** or **Selection Set** |
| **Select** | **All**, **None**, **Invert**, and **Outline**, which selects the edges around the selection and switches to **Edges** mode |
| **Show** | **Hide Selected**, **Unhide** and **Hide Unselected** |
| **Edit** | **Cut**, **Copy**, **Paste** and **Delete** |
| **Shape** | **Bevel**, **Extrude**, **Smooth Shift**, **Thicken** and **Flip** |

The other polygon tools work in this mode too; they are on the **Polygon**
tab. A Dynamic Toolbox without a **Materials** group shows its **Polygons**
group here instead.

### The Center and Pivot tools

In **Center** mode these change the selected items' centers, in **Pivot**
mode their pivots:

| Section | What is there |
|---|---|
| **Center to Bounding Box** or **Pivot to Bounding Box** | **Middle**, **Top**, **Bottom**, **Left**, **Right**, **Front** and **Back** of each mesh's own bounding box |
| **Match** | **Match Position** and **Match Rotation**: the centers or pivots take on that of the item you select last |

See [Centers and Pivots](../modeling/center-pivot.md) for what moves along.

### Turning a form into a Dynamic Toolbox

Select a toolbox form of your own and tick **Dynamic Toolbox** in the
Inspector's **Look** section. Every selection mode starts with all the tools
the form has now, so nothing goes missing; then remove or add tools mode by
mode. Clear the tick to show the tools in every mode again: modes you
didn't change become one list, and changed ones stay as separate groups. A
Workbench can be turned into one too, once its Tool Properties rows are
deleted. The other way, tick **Customizable Workbench** to make a form a
workbench.

### Changing its tools in place

You don't need the Form Editor to change a Dynamic Toolbox:

1. Open it (hold **Space**) and click the pencil at the left of its title
   bar (**Edit Toolbox**). It pins itself and lists the tools for the
   selection mode you are in.
2. Click **Pick to Add**, then click any tool in the toolbox, a menu entry
   or a Command History line to add it. Clicking a tab or a tool set opens
   it, so you can get to the tools inside. To add a button that opens a tab
   or a tool set, right-click it and choose **Add This Button**. **Esc**
   stops picking.
3. Drag a tool to move it. Right-click one to rename, duplicate or delete
   it.
4. Switch selection mode to edit that mode's tools, and click **Done** when
   you finish.

**Undo Edit** takes back the last change. **Revert** goes back to the
Dynamic Toolbox that came with Operandi, in every mode. Your changes stay
in this toolbox: the **Vertex**, **Edge** and **Polygon** tabs keep their
own tools. Once you change a mode's tools, that mode keeps your list and no
longer follows its tab.

### The Workbench

The **Workbench** tool set is an empty toolbox for your own tools. Click
**Edit Workbench** and it opens in its own panel beside the toolbox, which
goes back to the tools you had open. Then use **Pick to Add**, drag and
right-click as above; the Workbench also takes Tool Properties rows and
presets. **Done** closes the panel and shows the Workbench in the toolbox
again.

### Using a toolbox: tab or float

Select a toolbox form (one of your own, or the Dynamic Toolbox) and open
**Use It** in the Inspector:

- **Add as Toolbox Tab ▸** puts it in the toolbox as a tab of the tool set
  you pick, after that set's own tabs, and opens it. Drag the tab along
  the strip to move it like any other tab.
- **Remove From Toolbox** takes the tab away again. The form stays here.
- **Float It** opens it beside the pointer, pinned, so it stays open
  while you work. Click the circle in its title strip to close it.

**Import Pie…** in the same pop-up reads a pie file saved with **Export
Pie…**.

## Backing up your forms

**Backup > Export All Forms…** saves every form you changed or made
(menus, tool bars, toolbox tabs, pies, with their rows and button
stacks), your Library groups and any custom icon pictures your buttons
use, all in one JSON file. Keep it somewhere safe, or take it to another
computer.

**Backup > Import Forms…** reads such a file back. Its forms become your
copies, and its groups join yours. If you have since changed one of those
forms again, Operandi asks first: **Replace** uses the file's version,
**Keep Mine** leaves yours and brings in the rest.

## Undo, Revert and Try It

Above the drawing:

- The form's name, and whether it is **Shipped** (it came with Operandi),
  **Shipped · edited**, or **Your form**. A form a kit added says which
  kit it is from.
- **Undo Edit** takes the last change to this form back.
- **Revert to Shipped** drops all your changes to a form Operandi came
  with. On a form you made, the same button is **Delete Form**.
- **Try It** shows the form working under the drawing, so you can click
  its buttons and see what they do.

Your changes are kept as your own copy of the form, in Operandi's data
folder. The shipped form is never changed, so **Revert to Shipped** always
works. A kit's form works the same way, with **Revert to the Kit's**; your
copy stays when you turn the kit off.

## Related

- [The tool bar](tool-bar.md)
- [Pie menus](pie-menus.md)
- [Menus](../menus/index.md)
- [Commands](../reference/commands.md)
