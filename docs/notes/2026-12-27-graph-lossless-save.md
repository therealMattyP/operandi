## What's new

- A material graph from a MaterialX file keeps everything in it: comments,
  slider ranges and nodes that aren't wired up. **Export Material as
  MaterialX…** writes the same graph back out.

## Build log

- First step of editable material graphs. `materialx/source.rs` holds a
  stored graph's text as a tree that is edited in place and written back
  with everything else unchanged; `MaterialXGraph::with_source` stores the
  result. Import of a graph and export of a graph layer now go through it
  instead of `write.rs`, which keeps only what a render needs.
- An exported graph layer carries `operandi_graph="true"` on its root, so
  a graph simple enough for plain layers still comes back as a graph.
- No new saved data: the scene file stores the same field.
- Tests: `materialx/source_tests.rs`. Nothing in the app edits a graph yet.
