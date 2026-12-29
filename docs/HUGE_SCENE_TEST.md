# The huge-scene test

A nightly pass-or-fail test that catches "this got slow or fat on a huge
scene" the night it is written (guardrails G1-G3, Jason 2026-12-06).
Huge-scene work merges only with before and after numbers from it.

## The scenes

Generated when a run starts, never checked in, the same every time (fixed
seed; `crates/operandi-app/src/tools/huge_scene_shapes.rs`):

| Scene | What | Triangles |
|---|---|---|
| `a_one_mesh` | one editable mesh, a 3,162 x 3,162 wavy grid (OBJ) | 20.0 M |
| `b_many_parts` | 2,000 named lumpy parts (OBJ) | 20.0 M |
| `c_instanced` | 4 meshes shown by 5,000 items (Operandi scene) | 20.0 M drawn |

They are kept in `development/huge-scene/scenes` (about 2.5 GB) and
reused. The OBJ files also serve the same timing in other applications.

## The actions

`crates/operandi-app/src/tools/huge_scene_tests.rs`, one scene per process
(so its memory peak is its own), on a real graphics card with nothing on
screen: import, first picture (every item drawn), orbit (a full turn,
120 frames), Polygon mode (frames until no mesh is still being made
ready to edit behind them), select one polygon (a click), first edit (the first point
drag and drop on the freshly loaded scene, then undone), select all, hide, unhide, move
one point (Move tool drag, 30 frames), drop, undo, redo, journal write,
save, close, and the whole run. Between redo and the journal write, the
scene is left alone until the idle packer (`items/idle_packer.rs`) has
packed every mesh nobody is editing (`idle_pack`, with a `PACKED` line
and a memory readout), then orbits a full turn again (`orbit_packed`):
a packed mesh the view opened again would show there. After the save a
`REOPENS` line counts every packed mesh opened again since the scene
came in; it should stay near zero. Set
`OPERANDI_IDLE_PACK=0` to turn the packer, and these two, off. `picture_in_view` is when no item inside
the view still waits as a box (before the whole fill ends). Scene b is
then imported again and filled with an orbit drag held through every
frame (`fill_orbiting`): its longest frame is what a user feels turning
the view while it loads. Last, scene b opens once more in a fresh app
seen from straight above and close up, about 16 of its 2,000 parts in
view (`import_zoomed`, `first_picture_zoomed`, `picture_in_view_zoomed`):
the only picture with most items off screen, where building what's on
screen first pays. Then a copy of scene b with one of 15 material tags
on each part (a file of its own, `huge_b_many_parts_tagged`) opens in a
fresh app, the whole scene in view: a Shader Tree group is made for each
tag (`materials_create`), one material's colour is changed
(`material_edit`: a fifteenth of the parts show it; then
`material_edit_again`, without the first change's one-off shader compile)
and the Base Material's (`base_material_edit`: no part shows it), then
every material's at once (`all_materials_edit`: every part is built
again, as for a material most of a model shows), then
the view turns a quarter (`material_orbit`: the edited scene must draw as
fast as before). Limits: the Windows box since its 2026-12-20 baseline;
the Mac's come with its next one. `OPERANDI_HUGE_ONLY=materials` runs
only these, and `OPERANDI_HUGE_MATERIALS_FILE=<model>` runs them on a
model of your own with its own material tags (never check one in).

With `OPERANDI_HUGE_WIRES=1` the run adds two more full turns after
`orbit`, to show what the wire over the fills costs: `orbit_no_fade`
(Fade Wireframe on Small Polygons off, so every stroke is drawn) and
`orbit_no_wire` (no wire at all). `orbit` less `orbit_no_wire` is the
wire's share of a frame. They are not part of the nightly and have no
limits; a run with them has a longer `whole_run`, so don't compare that
one against the limits.

With `OPERANDI_HUGE_FULL_FILL=1` meshes are drawn the way they were
before 2026-12-24 (every corner hands its pixels the full set of values),
to time a "before" from the same build. The scenes' meshes are plain (no
UVs, vertex maps or materials); `OPERANDI_HUGE_FULL_CORNERS=1` keeps them
in the full corners a mesh with UVs has, to time that kind of mesh with
and without `OPERANDI_HUGE_FULL_FILL=1`.

The any-file probe (`perf_big_scene`, `OPERANDI_PERF_FILE=<scene>`) has the
same switches as `OPERANDI_PERF_FULL_FILL=1` and
`OPERANDI_PERF_FULL_CORNERS=1`, and `OPERANDI_PERF_SURFACE=1`
adds turns with no wire that each change one thing (one smoothing sample,
half the window, the flat style, no outline or grid, no meshes), to see
where a frame's time goes.

For a held colour drag, set both `OPERANDI_HUGE_ONLY=materials` and
`OPERANDI_HUGE_SLIDER_DRAG=1` and run scene b. The probe picks the tag
whose meshes contain the most triangles, drags the Diffuse Color swatch
and the picker's Saturation strip, and checks that every move edits the
material. The log records each move through GPU completion and how many
mesh entries still show an old colour. Release is timed separately until
the final colour settles. The same private-model override applies.

The app's build spreading is on throughout: each frame builds for at
most `FILL_TIME`, and while items still wait the test pauses 33 ms between
frames as the app does. An action's time runs until its picture is whole.

Each prints a `HUGE <scene> <action>` line with:

- `seconds`;
- `stall_ms`: the longest single frame;
- `frame_ms` and `frame_p95_ms`: typical (median) and worst-5% frame time;
- `peak_mb`: the most memory the process held during the action (commit
  on Windows, physical footprint on macOS, resident on Linux;
  `graphics/process_memory.rs`); for `whole_run`, the system's own peak
  (its `seconds` leave out the idle packer's own steps, `idle_pack` and
  `orbit_packed`, which have their own lines);
- `card_mb`: the card's memory after it, where the driver says;
- `uploaded_mb`: bytes sent to the card; `written_mb`: bytes on disk;
- `draws`: mesh draw calls per drawn frame (`graphics/draw_calls.rs`;
  overlays, grid and backdrop aren't counted), where the action draws
  frames. Limits hold it too (floor 16).

After the first picture, select all and redo, a `MEMORY <scene> <after>`
line says where the memory goes by category (G4,
`graphics/memory_readout.rs`): points, polygons, UV maps, normal maps,
other attributes, packed meshes, items, undo history, CPU-side drawing
lists and picking trees, each shared mesh counted once, then the process's
own figure and `unaccounted_mb`, what no category explains. They aren't
limits; the report lists the first run's. The same readout is the
`operandi.debug.memory` command in the app (status line and log).

## Running it

```sh
scripts/huge-scene-test.sh --machine mac --repeat 3  # check against limits
scripts/huge-scene-test.sh --scale 0.01              # a quick try, no check
scripts/huge-scene-test.sh --machine mac --repeat 2  # run-to-run noise
```

`development/huge-scene/report.md` has a table per scene.

Nightly, on main:

- **Windows box** (3 AM Central): `.github/workflows/huge-scene-nightly.yml`
  on its self-hosted runner; the report is the run's summary.
- **Mac** (5 AM, after the nightly test run): its own scheduler, with no
  GitHub runner, because a runner on a public repository would let a pull
  request run code on the Mac. `scripts/huge-scene-nightly.sh` waits until
  no nightly test run, merge check or other cargo build is going (and
  skips the night if they still are at 7 AM), then runs three times a
  scene against the Mac's limits. Result:
  `~/Developer/Operandi-Test-Results/huge-scene/latest.md`, whose first
  line says how the night went: `passed`, `OVER LIMITS or failed`,
  `skipped` (the Mac was busy) or `FAILED TO RUN` (it could not fetch or
  set up `main`; the reason follows, and counts as a failed night). The
  report names the commit it tested. Switch it on
  with `scripts/huge-scene-nightly-install.sh`, off with
  `scripts/huge-scene-nightly-install.sh remove`.

### UV Move

`scripts/huge-scene-test.sh --machine mac --scenes uv --repeat 3` runs
an optional generated map in the shipped UV and 3D layout. The grid
has 40,401 quads in 25 UV islands. Move drags the four UVs of its
one-quad corner island on the U handle. Each frame checks the new UV
and its seam neighbour, draws both panels offscreen, and waits for the
GPU. The report times idle, the first pointer movement after pressing
the handle, and 30 subsequent movements separately. It excludes tool
activation and display refresh. `--scale 4` uses 160,801 quads and
81 islands with the same selection. The regular upload and draw counters
cover the 3D mesh. The `UV` log line also reports UV layer buffer uploads
in bytes over the action. Frame times include both panes.

### Particle Instancer snapshots

`scripts/huge-scene-test.sh --machine mac --scenes instancers --repeat 3`
generates two frames of 200,000 particles and instances a cube on each
particle. It times the full snapshot a render bridge polls, first on a
cold frame, then five times on the still frame, and then after the
particles move. The test checks the matrix count and movement outside
the timed calls. The frame columns report query durations and the log
includes each response size. This probe uses the headless command
interface, with no GPU or physics simulation time in the timings.

## Limits

`crates/operandi-app/src/tools/huge_scene_limits.txt`, one line per
machine, scene, action and number: the first night's numbers plus 20%,
with floors (0.25 s, 50 ms a frame, 64 MB) so a fast action's noise can't
fail. The nightly runs each scene three times and checks each number's
middle run, so one noisy run can't fail it; a night over any limit fails
and names the action.

- `--write-limits` (or "write limits" when running the workflow by hand)
  records a machine's limits from its run; commit them in a pull request.
- Pull requests may only **lower** a limit or add one
  (`scripts/huge-scene-limits-check.py`, the "Huge-scene limits" check).
  Raising one needs Jason's OK and the `raise-limits` label.
- A pull request that makes a huge scene faster or smaller lowers its
  limits in the same pull request, so the gain can't quietly be lost.
