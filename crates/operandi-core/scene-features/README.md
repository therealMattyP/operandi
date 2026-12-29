# New kinds of saved data

One small file here per new kind of saved data. It gets its scene file
version when it lands on `main`, not when it is written, so two pull
requests never want the same number.

## Adding one

1. Make the field optional (`#[serde(default, skip_serializing_if = …)]`),
   as always.
2. Write a check beside your feature, in its own area: a
   `pub(crate) fn has_…(scene: &Scene) -> bool` that says whether a scene
   uses it. It runs on every save, so it must not open packed meshes: look
   at `mesh.read_attributes()`, `mesh.polygon_count()` or `mesh.read()`,
   never at `mesh.attributes` or `mesh.faces`.
3. Add `<your_feature>.feature` here (lower case, digits and `_`):

   ```
   # A Smoke Flow force moves things with a Smoke Domain's air.
   check: crate::physics_forces::has_flow_forces
   holds: a Smoke Flow force
   ```

   `check` is the function's full path. `holds` finishes the sentence
   "This scene holds …", which is what someone reads when a file is damaged.

That is all. Saving, the refusal of a file that claims too low a version
and "saved by a newer Operandi" follow from the list. **Never write the
number down**, in code, tests, comments or docs, and don't edit
`numbers.txt`:

- in core: `crate::scene_features::YOUR_FEATURE` (for example
  `doc.version < scene_features::YOUR_FEATURE` when older files need
  converting);
- in tests: `operandi_core::scene_features::version_of("your_feature")`.

## How the number is given

`numbers.txt` lists the features that have landed, oldest first.
`scripts/merge-train.sh` adds the new ones at the end after it has merged a
train's branches (`scripts/scene-features.py record`), so only landing
writes that file. Until then a feature counts as the next number after the
list, so a branch builds, saves and tests like any other.

- A number on `main` is never changed or used again, even if its feature is
  backed out: files saved with it exist. The same feature keeps its number
  if it comes back.
- Versions 1 to 203 came before this list. They stay as constants in
  `src/commands/persistence.rs`, with 193 and 194 left unused for good.
- A train put together by hand: commit the merges, then run
  `git merge --ff-only "$(scripts/scene-features.py record)"`. If
  `numbers.txt` clashes when `main` is merged in, take `main`'s and run it
  again.
- Test builds of `main`, publishing one and releases stop if a feature has no
  number yet (`test-build.sh`, `release.sh`).
- A scene saved by a branch's own test build may carry a number that
  another feature got in the end. Keep those for testing only, as before.

## Converting a branch that already claims a number

1. Merge `main` in. Take `main`'s side for the version lines in
   `persistence.rs`: `CURRENT_VERSION` is gone from there.
2. Delete the branch's `…_VERSION` constant, its line in
   `native_version_from_96` and its "requires native version" refusal.
3. Move its `has_…` check beside the feature, as `pub(crate)`, and add the
   `.feature` file.
4. In its tests, replace the number with `version_of("…")`. For the test
   that an older version is refused, use that minus one.
