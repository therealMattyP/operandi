<!-- help-ids: Text, prim.text ; template: tool ; since: 0.1.0 -->
# Text

**Text** turns words you type into flat polygons, in the font you pick.

![The word Operandi made with Text, with its Tool Properties](../images/text.png)

## How to use

1. Select the mesh you want to add to in the **Items list**. With no
   mesh selected, the shape goes into the mesh you selected last. If
   there is none, a new **Mesh** item appears to hold it; drop the tool
   without drawing and that empty mesh goes away again.
2. Click **Text** in the **Primitives** section of the **Main** tool tab.
3. Type your words in the **Text** field of **Tool Properties**.
4. Drag in the **3D view** to move the text, or drag one of the arrows at its
   centre to move it along just X, Y or Z.
5. Click **Drop** to keep it as polygons, or **Apply** to keep it and type
   more.

## Adding a plane

While you hold **Shift**, the **Text** button turns into a plane. Click it
then to add a 1 m square plane, facing up, as a new mesh item at the
center of the **Work Plane** (the scene's origin, unless you moved it). There is no drag and no tool to drop. Typing `Plane Item`
on the command line does the same.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Text** | The words to make. | empty |
| **Font** | The typeface. Open the list and type in **Filter** to find a font by name. | Ubuntu Light |
| **Size** | The height of the letters. | 1 m |
| **Tracking** | Extra space between letters. | 0 m |
| **Position** | Where the text starts (X, Y, Z). | 0 m |
| **Location** | Which part of the letters sits on **Position**: **Top**, **Middle** or **Bottom**. | Bottom |
| **Justification** | Which end of the line sits on **Position**: **Left**, **Center** or **Right**. | Left |
| **Split** | Cuts the text into pieces by **Line**, **Word** or **Char**. Letters are always separate polygons in Operandi, so the shape doesn't change. | Line |
| **Axis** | The axis the text faces along. | Z |
| **Flip** | Mirrors the text so it reads from the other side. | Off |
| **Make UVs** | Gives the letters a UV layout. | Off |
| **Output Type** | **Polygon** fills the letters. **Bezier** draws each letter's outline as a closed Bezier curve instead (an **o** gives two: outside and inside). Curves get no UVs. | Polygon |
| **Quads** | Fills the letters with four-sided polygons only, as few as it can. Each letter's polygons are joined, so it bevels, extrudes and subdivides as one piece. Off, a letter is filled with a few many-sided polygons. Greyed while **Output Type** is **Bezier**. | Off |

- **Apply** adds the text to the mesh and keeps the tool, so you can
  make another.
- **Drop** adds it and closes the tool.
- **Cancel** throws the preview away.
- **Reset** puts every value back to its starting value.

## Tips

- Once dropped, text is ordinary polygons: you can't edit it as text
  again.
- With **Text** empty, **Drop** adds nothing.
- Turn on **Quads** before you bevel or smooth letters. The outline keeps
  its shape: **Quads** only adds points along it, never moves it. Fancy
  signs can take more polygons than plain letters.
- In a few fonts a sign's outline crosses itself. **Quads** can't fill
  that sign, so it keeps its ordinary polygons.

## Related

- [Primitives](../interface/window.md): the **Toolbox** on the **Main** tab
- [Interface](../interface/window.md): the **Work Plane** and **Tool Properties**
