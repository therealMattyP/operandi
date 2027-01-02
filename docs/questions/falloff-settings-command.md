# Falloff settings by command: the names

- **FSC-Q01 (open).** What does the reference call a falloff's settings in a
  script (the ends of a Linear falloff, its shape, its fit to the selection)?
  The name list in this repo only has Vertex Map's and Selection's. Until
  it's known, `tool.attr falloff.linear` takes Operandi's own names, from
  Tool Properties: `start.X`, `end.Y`, `shape`, `symmetric`, `autoSize`
  (`falloff_settings_command.rs`, GitHub #3220, 2027-01-02).
