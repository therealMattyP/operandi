## Build log

- `strokes_build_up_while_dragging` failed about once in 3,400 runs: Mesh
  Paint keeps each copy by chance, with a seed from the clock, and a short
  stroke could keep none. The test now has every copy stay. No change to the
  app.
