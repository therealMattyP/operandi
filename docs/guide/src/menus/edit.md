<!-- help-ids: menu.edit ; template: panel ; since: 0.1.0 -->
<!-- Written by crates/operandi-app/src/commands/guide_menus_tests.rs from the app's menus. Don't edit by hand: run OPERANDI_BLESS_GUIDE=1 scripts/check-fast.sh guide_menus -->
# Edit menu

The entries of the **Edit** menu, in order. A **▸** opens a submenu. Keys in brackets run the entry; the `code` is the command it runs.

- **Undo** (**Ctrl+Z**) · `app.undo`
- **Redo** (**Shift+Ctrl+Z**) · `app.redo`
- **Reset Tool Attributes** (**Control+D**) · `Reset Tool Attributes`
- **Snapping ▸**
  - **Snaps and Precision** · `Snaps and Precision`
  - **Snapping Options…** (**F11**) · `Snapping Options`
  - **Snapping** (**X**) · `Snapping Toggle`
  - **Mesh Constraints…** · `Mesh Constraints`
  - **Guides** · `Guides`
- **Center Selected ▸**
  - **All** · `vert.center all`
  - **X** · `vert.center x`
  - **Y** · `vert.center y`
  - **Z** · `vert.center z`
  - **XY** · `vert.center xy`
  - **YZ** · `vert.center yz`
  - **ZX** · `vert.center zx`
- **Center to Bounding Box ▸**
  - **Center** · `operandi.center.toBounds side:center`
  - **Top** · `operandi.center.toBounds side:top`
  - **Bottom** · `operandi.center.toBounds side:bottom`
  - **Left** · `operandi.center.toBounds side:left`
  - **Right** · `operandi.center.toBounds side:right`
  - **Front** · `operandi.center.toBounds side:front`
  - **Back** · `operandi.center.toBounds side:back`
- **Pivot to Bounding Box ▸**
  - **Center** · `operandi.pivot.toBounds side:center`
  - **Top** · `operandi.pivot.toBounds side:top`
  - **Bottom** · `operandi.pivot.toBounds side:bottom`
  - **Left** · `operandi.pivot.toBounds side:left`
  - **Right** · `operandi.pivot.toBounds side:right`
  - **Front** · `operandi.pivot.toBounds side:front`
  - **Back** · `operandi.pivot.toBounds side:back`
- **Lock Selected** (**J**) · `Lock Selected`
- **Lock Unselected** (**Shift+J**) · `Lock Unselected`
- **Lock Invert** (**Ctrl+J**) · `Lock Invert`
- **Unlock** (**I**) · `Unlock`
- **Input Map…** · `operandi.inputMap`
- **Preferences…** (**Ctrl+,**) · `Preferences`
- **Reset Preferences…** · `Reset Preferences`

## Related

- [Menus](index.md)
- [Keyboard shortcuts](../reference/keyboard-shortcuts.md)
