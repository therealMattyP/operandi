## Build log

- `material_parity_tests` (operandi-cycles) sends over 900 small materials to
  Cycles and to Hydra, one difference at a time, and fails when a difference
  Cycles is sent doesn't reach Hydra: every layer type, pattern, blend mode,
  projection, effect and setting, from the tree's own lists. It compares what
  is sent, so it needs no renderer and runs in cloud CI. It finds losses,
  not wrong looks: a value sent upside down passes.
- `known_missing.txt` beside it lists what Hydra doesn't get yet, by reason.
  Fixing one fails the test until its line is taken out.
- Found with it: a picture's own Color Space was ignored in the standard
  MaterialX form (fixed in `hydra-full-material`).
- `material_start_time_tests` (ignored: run by name) measures how long a
  material of 0 to 40 picture layers takes to a first picture in Storm and in
  Cycles, and marks a picture drawn without its layers. It found that
  OpenUSD follows every wire of the network again for each reader, which
  took Storm on an M1 Max to 50 s at 40 layers. With `hydra-full-material`'s
  fix it is 4.1 s, and 1.6 s the second time. Cycles takes about 1 s at
  every size.
