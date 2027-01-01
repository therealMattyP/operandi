<!-- help-ids: menu.window ; template: panel ; since: 0.1.0 -->
<!-- Written by crates/operandi-app/src/commands/guide_menus_tests.rs from the app's menus. Don't edit by hand: run OPERANDI_BLESS_GUIDE=1 scripts/check-fast.sh guide_menus -->
# Window menu

The entries of the **Window** menu, in order. A **▸** opens a submenu. Keys in brackets run the entry; the `code` is the command it runs.

- **Layouts ▸**
  - **Model** · `layout.restore Model`
  - **UV** · `layout.restore UV`
  - **Animate** · `layout.restore Animate`
- **Panels ▸**
  - **Items** (**5**) · `operandi.panel.show kind:{Items}`
  - **Shader Tree** · `operandi.panel.show kind:{Shader Tree}`
  - **Groups** · `operandi.panel.show kind:{Groups}`
  - **Properties** · `operandi.panel.show kind:{Properties}`
  - **Mesh Stack** · `operandi.panel.show kind:{Mesh Stack}`
  - **Images** · `operandi.panel.show kind:{Images}`
  - **UV Maps** · `operandi.panel.show kind:{UV Maps}`
  - **Vertex Maps** · `operandi.panel.show kind:{Vertex Maps}`
  - **Channels** · `operandi.panel.show kind:{Channels}`
  - **Preset Browser** · `operandi.panel.show kind:{Preset Browser}`
  - **Command History** · `operandi.panel.show kind:{Command History}`
  - **Vertex Normal Tools** · `operandi.panel.show kind:{Vertex Normal Tools}`
  - **Smoothing Group Manager** · `operandi.panel.show kind:{Smoothing Group Manager}`
  - **Statistics** · `operandi.panel.show kind:{Statistics}`
  - **Tips** · `operandi.panel.show kind:{Tips}`
  - **Tool Presets** · `operandi.panel.show kind:{Tool Presets}`
  - **Import Structure** · `operandi.panel.show kind:{Import Structure}`
  - **Render Passes** · `operandi.panel.show kind:{Render Passes}`
  - **Bake Items** · `operandi.panel.show kind:{Bake Items}`
  - **Shots** · `operandi.panel.show kind:{Shots}`
  - **Tool Properties** (**K**) · `operandi.panel.show kind:{Tool Properties}`
  - **Node View** (**Ctrl+Shift+N**) · `operandi.window.nodeView`
  - **Schematic** · `operandi.panel.show kind:{Schematic}`
  - **Preview** (**F8**) · `operandi.panel.show kind:{Preview}`
  - **Render** (**F9**) · `operandi.panel.show kind:{Render}`
- **Diagnostics** · `operandi.window.diagnostics`
- **Frame Time** · `operandi.window.frameTime`
- **MCP Bridge** · `operandi.mcp.bridge`
- **Copy MCP Setup** · `operandi.mcp.copySetup`
- **Compact** · `operandi.window.size size:compact`
- **Standard** · `operandi.window.size size:standard`

## Related

- [Menus](index.md)
- [Keyboard shortcuts](../reference/keyboard-shortcuts.md)
