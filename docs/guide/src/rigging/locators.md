<!-- help-ids: item.create locator ; template: tool ; since: 0.1.2 -->
# Locators and locator shapes

A **Locator** is an item with a position, rotation and scale but no geometry. Use it as a rig control, a constraint or IK target, or a marker you can grab in the viewport. Locators show only in 3D views: they never render.

By default a Locator draws as a small three-axis cross. Its **Shape** settings can draw it as a box, sphere, circle and more, filled or as lines, so a rig's controls are easy to tell apart and easy to click. A **Group Locator** has the same settings.

## How to use

1. Choose **Item > Create Locator**, press **L** (in Items mode, or anywhere with the pointer over the Items list), or pick **Add Item > Locators > Locator** in the Items list. The new Locator sits at the origin, named **Locator** (then **Locator (2)** and so on). **Create Locator** and **L** put it at the top level, whatever is selected, so it never follows another item until you parent it.
2. Move, rotate, scale and parent it like any item.
3. In Properties, on the **Locator** tab (the **Group Locator** tab for a Group Locator), set **Shape** to **Custom** and pick a **Custom Shape**.
4. Set its **Size**, **Radius**, **Axis** and **Offset**. Settings that don't apply to the chosen shape are greyed out.

Every change is one undo step, and everything saves with the scene.

## The default drawing

With **Shape** set to **Default**, a Locator draws a cross of three lines through its centre along its own axes. The positive half of each line takes the axis colour (X red, Y green, Z blue).

- **Display Size 0** keeps the cross about 20 pixels each way on screen, however far you zoom.
- **Display Size** above 0 makes it a real size: each half-line is half the Display Size in metres, so **2** gives a cross 2 m across that grows and shrinks as you zoom.

A Group Locator draws its corner brackets the same way: a constant size on screen at 0, **Display Size** metres across above 0.

Display Size never changes a custom shape.

## Mesh origins

With **Show Locators** on, a mesh item has a small cross at its origin,
even when the mesh is empty. In Item mode, click the cross to select the
mesh and use **Move** to move the item.

## Custom shapes

Every shape is drawn in the locator's own space, centred on it plus **Offset**, so it moves, turns and scales with the item. "Along the axis" means along the chosen **Axis**.

| Shape | What it draws | Uses |
|---|---|---|
| **Box** | A box **Size** X by Y by Z, centred. | Size X, Y, Z |
| **Pyramid** | A rectangular base at the back end and a point at the front end, along the axis. | Size X, Y, Z |
| **Rhombus** | A double pyramid: a rectangle across the middle and two points along the axis. Its tips sit at plus and minus the axis's Size, so it is twice as long as a box. | Size X, Y, Z |
| **Cylinder** | Two end circles and eight lines between them, **Radius** around the axis and the axis's Size long. | Radius, Size along the axis |
| **Cone** | A base circle at the back end and ten lines to a point at the front end. | Radius, Size along the axis |
| **Sphere** | Three circles of **Radius**, one in each of the locator's planes. | Radius |
| **Plane** | A rectangle lying across the axis. | The two Sizes across the axis |
| **Circle** | A circle of **Radius** lying across the axis. | Radius |
| **Point** | A small dot. | Nothing |

## Properties

| Name | What it does | Default |
|---|---|---|
| **Display Size** | Size of the default drawing: 0 is a constant size on screen; above 0 it is metres across. | 0 |
| **Shape** | **Default** draws the cross (or a Group Locator's brackets); **Custom** draws the custom shape. Switching back and forth keeps the custom settings. | Default |
| **Style** | **Add** draws the custom shape and the default drawing; **Replace** draws only the custom shape. | Replace |
| **Custom Shape** | Which shape to draw (see the table above). | Box |
| **Solid** | Draws the shape filled and lit; off draws only its lines. A Plane fills as a sheet and a Circle as a disc. Point ignores it. | On |
| **Align to View** | Turns the shape so its axis points at you, wherever you look from. The locator's position and Offset still place it. | Off |
| **Axis** | The axis a Pyramid, Rhombus, Cylinder or Cone points along, and a Plane or Circle lies across. | Z |
| **Offset** | Moves the shape away from the locator's centre, in its own axes. | 0, 0, 0 |
| **Size** | The shape's size along X, Y and Z. | 1 m each |
| **Radius** | The radius of a Cylinder, Cone, Sphere or Circle. | 0.5 m |

The custom rows stay greyed while **Shape** is **Default**.

## Set viewport colours

1. Select a Locator or Group Locator and open the **Display** tab in Properties.
2. Click **Add Draw Options**.
3. Set **Wireframe** to colour the default drawing, a wire custom shape, or a Point.
4. Set **Fill** to colour the lit faces of a custom shape with **Solid** on.

Both menus offer **Default** for the usual drawing, **User** for your own RGB colour, and **Background Light** or **Background Dark** for the theme's light or dark line colours. Choose **User** to edit **Wireframe Color** or **Fill Color**. Clear **Enable** to use the usual colours while keeping your settings.

For a solid custom shape with **Style** set to **Add**, **Wireframe** colours the default glyph and **Fill** colours the faces. The selected locator uses the selection colour. These settings save with the scene.

Scripts can add Draw Options with `item.channel drawOptions true item:<id>` and set the solid colour with `item.channel fill User item:<id>` and `item.channel fillColor 0.2,0.6,1 item:<id>`.

## Tips

- Click any line of a locator's shape, or a face of a solid one, to select it in Item mode.
- A selected locator draws in the selection colour.
- Scripts and the test bridge set the settings with `item.channel` using these names: `size`, `drawShape`, `isStyle`, `isShape`, `isSolid`, `isAlign`, `isAxis`, `isOffset.X` (`.Y`, `.Z`), `isSize.X` (`.Y`, `.Z`) and `isRadius`. For example `item.channel name:isShape value:Sphere item:<id>`. Make a Locator with `item.create locator`.
- The settings can't be animated yet.

## Related

- [Item menu](../menus/item.md)
- [Items list](../panels/items-list.md)
- [Auto Rig](auto-rig.md)
