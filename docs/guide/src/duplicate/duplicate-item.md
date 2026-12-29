<!-- help-ids: Duplicate Item, Duplicate Hierarchy ; template: tool ; since: 0.1.0 -->
# Duplicate and Duplicate Hierarchy

**Duplicate** copies the selected item in place; **Duplicate Hierarchy** copies each selected item with all its children.

## How to use

1. Select items in the **Items list** or the view.
2. Click **Duplicate** or **Duplicate Hierarchy** on the **Duplicate** tool
   tab.

With no active tool, press **Control+D** to run **Duplicate Hierarchy**:
in Item mode wherever the pointer is, and in any selection mode with the
pointer over the **Items list**. While a tool is active, **Control+D** is
**Reset Tool Attributes** instead. In Item mode, with no active tool,
**Control+Alt+D** runs **Duplicate**. Both keys can be changed in the
Input Map.

**Duplicate** names the copy *Name (2)* and selects it; the item's children
stay with the original. **Duplicate Hierarchy** copies every child too and
keeps the links between them; the copies are selected.

A copy made with **Duplicate**, **Duplicate Hierarchy** or **Instance** joins
every item group its source is in. Copied children join their own sources'
groups.

In-place duplicates and item instances keep the source item's center and
pivot, including when the source came from an imported scene.

## Related

- [Drag out copies (Duplicate Mode)](duplicate-mode.md): **Control**+**Shift**+drag with Move, on a handle or anywhere in the view, to copy and move in one go
- [Duplicate tab](index.md): copies, instances, Instancers and Transform versions
- [Interface](../interface/window.md): the **Items list**
