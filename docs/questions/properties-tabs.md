# Properties: several tabs on show

- **PT-Q2 (open).** Which tab does One Tab's "(new ...)" save when several
  tabs are picked, and which saved presets does the menu list? Until it's
  measured, "(new ...)" is greyed and the menu lists the presets of every tab
  on show (`panel_presets.rs`, 2026-12-29).
- **PT-15 (measured, not built).** With items of different kinds selected
  together, the strip shows the tabs of all of them. Operandi shows the
  primary item's tabs, as before (`workspace.rs` `property_tabs`, 2026-12-29).
