# Hydra H0 + H1 — GUI check (about 5 minutes)

QA build from branch `hydra-h0-h1` (`OPERANDI_CYCLES=1 scripts/bundle-dev.sh`).
Mac only.

1. New scene (it has a camera, a directional light and the Environment),
   add a cube. Select **Render** at the top of the Shader Tree; in
   **Settings**, open **Renderer**: it offers **Storm (Hydra)** beside
   Cycles, with no "(not available …)" after it.
2. Pick **Storm (Hydra)** and press F9. Within a few seconds the Render
   window shows the cube lit by the light, the Environment's grey
   gradient behind it, framed exactly as a Cycles render of the same
   camera. The status line's notes include "Storm can't draw shadows on
   macOS yet (an OpenUSD limit); use Cycles for shadows".
3. Give the cube a red material with an image map on its colour (any
   PNG) and render again: the cube is red with the image on it.
4. Turn on Render Range over 3 frames with the cube keyed moving: three
   pictures, the cube in its place in each.
5. Run `operandi.kit.list`: `hydra 0.1.0 (on, bundled, renderers
   hydra.storm)`. Run `operandi.kit.disable id:hydra`: the Renderer shows
   `hydra.storm (missing)` in red and F9 says the kit isn't installed or
   is turned off. `operandi.kit.enable id:hydra` brings it back.
6. Quit, start Operandi with `OPERANDI_HYDRA_DUMP_USDA=1` in its
   environment, render with Storm: a note names `last-scene.usda` in the
   kit cache folder; it opens in a USD viewer and shows the same scene.

# Hydra H2 — GUI check (about 10 minutes)

QA build from branch `hydra-h2` (`OPERANDI_CYCLES=1 scripts/bundle-dev.sh`).
Mac only.

1. **Normal maps (imported USD).** Import Apple's toy biplane
   (`~/Developer/Operandi-Content/usd-samples/apple/toy_biplane_realistic.usdz`),
   F9 with Cycles: the paint shows its small dents and scratches. Pick
   **Storm (Hydra)**, F9: the same dents show. (Reference pictures:
   `development/hydra/qa/biplane-normal-{cycles,storm}.png` in the
   worktree.)
2. **The Renderer list.** Render item ▸ **Settings** ▸ **Renderer**: Storm
   (Hydra) is listed once, as before. (Another Hydra renderer, if you have
   one installed beside the kit, shows as "<name> (Hydra)".)
3. **Storm's settings.** With **Storm (Hydra)** chosen, a **Renderer
   Settings** section sits right under **Renderer** with six rows (Enable
   Tiny Prim Culling, Maximum Number of Lights, two volume Step Size rows,
   two memory rows, Enable Exposure Compensation). Labels are Title Case,
   right-aligned; long ones end in "…" and show in full in the tooltip.
   Switch to **Cycles**: the section goes away.
4. **A setting changes the render.** Back on Storm, set **Maximum Number of
   Lights** to 0, F9: the cube is black (no lights). Ctrl+Z puts 16 back
   (one undo step); F9 lights it again. The status circle shows a
   non-default value while it's 0.
5. **Saved with the scene.** Set Maximum Number of Lights to 4, save,
   reopen: still 4. Switch to Cycles and back to Storm: still 4.
6. **Outputs.** Add Render Outputs **Depth**, **Shading Normal**,
   **Segment ID** and **UV Coordinates**, render with Storm: Depth,
   Shading Normal and Segment ID come back filled (Depth dark near the
   camera, Segment flat colours per item); the notes say Storm doesn't
   make UV Coordinates, which stays empty.
7. **No shadows (known).** A cube over a plane under a directional light
   renders without a shadow in Storm; the notes still say "Storm draws no
   shadows in this version".
8. **Script.** `operandi.render.rendererSetting` (with Storm chosen) prints
   the settings as JSON; `operandi.render.rendererSetting key:maxLights
   value:8` sets one; with Cycles chosen it says Cycles has no renderer
   settings of its own.

# Hydra H4 — GUI check (about 10 minutes)

QA build from branch `hydra-h4` (`OPERANDI_CYCLES=1 scripts/bundle-dev.sh`).
Mac only.

1. **The entry.** In a 3D view, open the **Display** menu: **Storm** is
   listed under the shading styles, after a separator. Pick it: the
   Display button says **Storm**, the lower-left corner says "Storm:
   Starting Storm… N s", then the view shows Storm's picture (a few
   seconds the first time) and the corner says **Storm**.
2. **Overlays.** In Item mode, select an item: its wire draws over
   Storm's picture in the selection colour. The grid shows around
   objects but not through them. Switch to Polygons and select a few:
   the selection fills and edges show. Move tool handles draw and drag
   as usual.
3. **Tumbling.** Orbit, pan and zoom with the usual keys: smooth, Storm's
   picture follows (it may trail by a frame while the camera moves).
4. **Edits.** Move an item: Storm shows it moved. Bevel a few polygons:
   the change shows when the tool updates. Change a material's colour in
   the Shader Tree: Storm shows it (the whole scene is sent again, a
   little slower). Undo: Storm follows.
5. **Notes.** Hover **Storm** in the corner: it lists what Storm can't
   draw (in a scene with a directional light: "Storm can't draw shadows
   on macOS yet … use Cycles for shadows"). In a scene with no lights,
   it says the view is lit from the camera.
6. **Back.** Pick **Default** in the Display menu: Operandi's own shading
   returns. `operandi.view.hydra` in the command entry toggles Storm
   again.
7. **Two views.** Split the view (View ▸ Split View); turn Storm on in one
   only: the other keeps its own style. Close the Storm view: nothing
   else changes.
8. **Restart.** With Storm on, quit its helper from Activity Monitor
   (`operandi-hydra`): the corner says **Storm stopped** (hover for why)
   and shows **Restart**; Operandi keeps working. Click **Restart**: the
   picture comes back.
9. **Big scene.** Import the Kitchen Set
   (`~/Developer/Operandi-Content/usd-samples/kitchen-set/Kitchen_set/Kitchen_set.usd`),
   turn Storm on, tumble: note how it feels (the measured numbers are in
   the H4 report).
10. **Kit off.** `operandi.kit.disable id:hydra`: Storm leaves the view and
    the Display menu. `operandi.kit.enable id:hydra` brings the entry back.

# Hydra H5 (Linux) — GUI check (about 10 minutes)

On the Linux box (x86_64, a GPU with Mesa or a vendor driver). Build the
kit with `scripts/build-hydra-helper.sh`, then run Operandi with
`OPERANDI_BUNDLED_KITS=$PWD/development/hydra/kit` and its own
`OPERANDI_DEV_DATA` folder.

1. **Renderer list.** Render item ▸ Settings ▸ Renderer lists **Storm
   (Hydra)** without "(not available on this computer)".
2. **F9.** A cube on a ground plane under a directional light, Renderer
   Storm, F9: the picture comes in within a few seconds, the cube is lit
   and **casts a shadow** on the ground; the notes don't mention shadows.
3. **Storm view.** Display ▸ **Storm**: the view is drawn by Storm with
   the shadow; grid, selection wire and handles draw over it; tumbling is
   smooth.
4. **Edit live.** Move the cube: the shadow follows on the next picture.
5. **Restart.** `pkill operandi-hydra`: the corner says **Storm stopped**;
   **Restart** brings the picture back.

# Hydra H5 (Windows) — checks (about 15 minutes)

On a Windows x64 PC, in Git Bash with Visual Studio 2022's C++ build
tools. Build the kit with `scripts/build-hydra-helper.sh`. On a PC with a
real graphics card skip step 1. On a VM with only "Microsoft Basic
Display Adapter" Storm can't draw at all; for testing, use Mesa's
software OpenGL:

1. **Mesa (VM only, testing only).** Extract mesa-dist-win's
   `mesa3d-<version>-release-msvc.7z` somewhere outside the repo, copy
   its `x64/opengl32.dll` and `x64/libgallium_wgl.dll` into
   `development/hydra/kit/hydra/bin/windows-x86_64/`, and
   `export GALLIUM_DRIVER=llvmpipe`. Never commit them.
2. **Smoke test.** `scripts/test-hydra-helper.sh` passes (red cube).
3. **Tests.** `cargo test --locked --workspace -- hydra` and
   `-- storm`: the real-helper tests pass, including
   `the_hydra_kit_draws_storm_shadows_off_the_mac` and
   `a_live_storm_session_follows_the_camera_and_the_scene`.
4. **No GPU message.** Without step 1 on the VM, `operandi-hydra.exe usd
   kits/hydra/helper/tests/cube.usda out.png` fails with "OpenGL can't
   start … Vulkan can't start either"; Operandi lists the renderer as
   "(not available on this computer)".
5. **GUI.** Run Operandi with
   `OPERANDI_BUNDLED_KITS=$PWD/development/hydra/kit` (and its own
   `OPERANDI_DEV_DATA`), then do the Linux list's steps 1-5 (F9 with a
   shadow, Storm view, edit live, restart: end `operandi-hydra.exe` in
   Task Manager).

# Hydra H6 (Arnold, Mac) — checks (about 10 minutes)

Needs the Arnold SDK unpacked (the guide's "Arnold" step 1), the QA app
of branch hydra-arnold-kit (`scripts/bundle-dev.sh`) with its own
`OPERANDI_DEV_DATA`, and the Arnold kit's `.opkit`
(`operandi-kit-arnold/dist/arnold-0.1.0-macos-aarch64.opkit`, from its
`scripts/release.sh`). Open the `.opkit` in Operandi and choose **Install
and Turn On**; **Preferences > Rendering > Renderer Libraries** shows
**Arnold Folder** with the SDK's folder and "Arnold 7.5.4.2, found
automatically".

1. **Choice.** Select the Render item: **Renderer** lists **Arnold
   (Hydra)** after Storm. Pick it: **Renderer Settings** shows Arnold's
   rows (AA Samples, GI Diffuse Samples …).
2. **F9.** A new scene with a cube, its material's colour set to red:
   F9 renders a red, lit cube with a shadow (and Arnold's watermark
   without a licence) after about 10 s.
3. **Settings.** Set AA Samples to 1, F9 again: noisier. Back to 3.
4. **Outputs.** Add a Depth output: F9 fills it.
5. **Live view.** The Display menu still offers only **Storm**.
6. **Kit off.** `operandi.kit.disable id:arnold`: **Renderer** no longer
   lists Arnold (Hydra). `operandi.kit.enable id:arnold` brings it back.
7. **Folder.** Preferences > Rendering > Arnold Folder > **Choose...**,
   pick your home folder: the note says it has no bin/libai.dylib and
   Arnold leaves the Renderer choice. **Automatic** brings it back.
8. **Filling in** (branch render-progress). F9 with Arnold at 640 × 480:
   the Render window shows the picture coming in, getting sharper about
   twice a second, before the final one. Cycles at 4096 × 3000: a thin
   white outline round the tile Cycles is rendering moves across the
   picture, and the finished picture arrives (it used to fail with
   "Cycles finished without producing an image"); at 1920 × 1080 (one
   tile) there is no outline.

# 3Delight kit (Mac) — checks (about 5 minutes)

Needs 3Delight 2.9 installed (`/Applications/3Delight`), the QA app of
branch hydra-3delight with its own `OPERANDI_DEV_DATA`, and the kit's
`.opkit` (`operandi-kit-3delight/dist/delight-0.1.0-macos-aarch64.opkit`).

1. **Get.** Preferences > Rendering > Renderer Libraries shows **Get
   3Delight Kit…** under Get Arnold Kit…, with a tooltip naming
   operandi3d/operandi-kit-3delight. (Until that repository has a release,
   open the `.opkit` instead.) After **Install and Turn On** the button
   goes and **3Delight Folder** reads "3Delight 2.9.220, found
   automatically".
2. **F9.** Renderer > **3Delight (Hydra)**; a red cube with a light
   renders red and lit (not black), close to Storm's picture.
3. **Folder.** 3Delight Folder > **Choose...** your home folder: the note
   says it has no lib/lib3delight.dylib and 3Delight leaves the Renderer
   choice; **Automatic** brings it back.
