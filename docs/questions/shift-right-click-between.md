# Shift + right-click fills between: a tool that is on, several meshes

- **SRB-Q01 (open).** What does Shift + right-click do while Move or another
  tool is on? Not measured. Until then the click does what it did before
  (`viewport/select_click.rs` `fill_between_click`, 2026-12-29).
- **SRB-Q02 (open).** With elements already selected on several meshes, does
  the click fill on its own mesh when the last pick was there too? SRB-06
  only covers a last pick on another mesh. Operandi keeps the pick order per
  mesh, so it can't tell which mesh had the last pick, and only adds the
  element (`selections/select_between_click.rs`, 2026-12-29).
