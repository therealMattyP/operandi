# Kit Manager and kit packages: GUI checklist

Branch `kit-manager-main`. Use a QA build (`scripts/bundle-dev.sh`) with
its own data folder (`OPERANDI_DEV_DATA`). Make packages with
`scripts/package-kit.sh examples/kits/off_import` and
`scripts/package-kit.sh examples/kits/command_macro`; they land in
`development/kits/` as `.opkit` files.

## Installing a package

1. Finder: double-click `off_import-…opkit` (run `lsregister -f` on the QA app first if Finder doesn't offer Operandi). Operandi comes forward with the **Install Kit** dialog: name and version, By, Licence, description, "Adds File > Import reads .off", the trust sentence. Buttons top to bottom: Install and Turn On (Ret), Cancel (Esc), Install Only (UIC-83/84).
2. Cancel: nothing in the Kits folder; status "Kit not installed".
3. Drop the same `.opkit` on the window: the same dialog. Install and Turn On: File > Import lists OFF files at once (no restart); `cube.off` imports.
4. System > Install Kit…: the file panel shows `.opkit`/`.zip`; pick the Command Macro package; the dialog lists its commands, "menu entries Kits > Command Macro > Add Pair, …" and "panels Mesh Pair". Install Only: installed, off, no Kits menu.
5. Install the same package again: the dialog says "Replaces the installed …"; installing keeps the kit's on/off state.
6. Drop a broken package (rename any file to `x.opkit`): a notice says why ("neither a kit package…"); nothing installed. A package with `api_version = 9` says "needs kit API 9".
7. With the install dialog open, a second drop does nothing.

## Kit Manager

8. System > Kits… opens the Kit Manager window; Layout > Windows/Palettes lists and ticks it; the same entry closes it.
9. Each kit has a section titled name + version: On switch, Version · Licence, Adds…, Folder, Show Folder, Remove….
10. Switch Command Macro On: the Turn On Kit question shows the summary and the trust sentence; Turn On turns it on, Cancel leaves it off (the switch goes back).
11. Switch a kit Off: its file types, commands, Kits menu entries and panel go at once.
12. Remove… asks "Remove kit …? Its folder is deleted"; Remove deletes the folder, the kit leaves the list, its menu and panel go; Cancel keeps it.
13. Quit, copy a kit folder into the Kits folder by hand, start: the status line says "1 new kit found — System > Kits…"; the Kit Manager shows it as New with Turn On…; it stays off until you confirm.
14. Reload, Show Kits Folder and Show Folder do what they say; each button's line shows in the Command History.

## Kit menus and panels

15. With Command Macro on: a **Kits** menu sits before Help with Command Macro > Add Pair, a separator, Pair Panel. Add Pair adds two meshes, Left and Right, as one undo step.
16. Kits > Command Macro > Pair Panel (or Layout > Windows/Palettes > Mesh Pair) opens the panel: First Name, Second Name, Add Pair. Type Wheel in First Name, press Add Pair: meshes Wheel and Right.
17. `operandi.kit.panelSet panel:command_macro.pair key:first value:Hub` on the command line: the open panel shows Hub without moving the mouse over it.
18. Turn the kit off: the Kits menu disappears; the open panel closes.
19. Light and dark themes: the dialog, the Kit Manager and the panel use the shared form look (UIC-94).
