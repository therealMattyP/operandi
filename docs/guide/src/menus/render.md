<!-- help-ids: menu.render ; template: panel ; since: 0.1.0 -->
<!-- Written by crates/operandi-app/src/commands/guide_menus_tests.rs from the app's menus. Don't edit by hand: run OPERANDI_BLESS_GUIDE=1 scripts/check-fast.sh guide_menus -->
# Render menu

The entries of the **Render** menu, in order. A **▸** opens a submenu. Keys in brackets run the entry; the `code` is the command it runs.

- **Render** (**F9**) · `render`
- **Render Selected** (**Shift+F9**) · `Render Selected`
- **Preview** (**F8**) · `Preview`
- **Open Render Window** (**Alt+Shift+F9**) · `Open Render Window`
- **Render Passes** · `operandi.panel.show kind:{Render Passes}`
- **Render Passes of Current Group** · `operandi.pass.render`
- **Bake Items** · `operandi.panel.show kind:{Bake Items}`
- **Shots** · `operandi.panel.show kind:Shots`
- **Render Marked Shots** · `operandi.shot.render`
- **Add Per-Light Render Outputs** · `operandi.render.addPerLightOutputs`

## Related

- [Menus](index.md)
- [Keyboard shortcuts](../reference/keyboard-shortcuts.md)
