<!-- Operandi User Guide: Particle Surface (physics stage 11). Help ids: operandi.physics.surface.add, operandi.physics.surface.set, operandi.physics.surface.freeze. Provisional names and defaults: PHYS-Q22; values as weight maps: PHYS-Q46. -->
<!-- requires-feature: physics -->
# Particle Surface

A **Particle Surface** wraps particles in one smooth, closed mesh at every frame. Use it to render simulated water as a body of water instead of a cloud of dots, to turn a sand pile into one solid heap, or to make a blob of goo from a particle system.

The surface is a mesh item of its own. It follows its source frame by frame, and it renders, exports and freezes like any other mesh.

## Add a surface

1. Simulate some [liquid, sand, snow or soil](sand-snow-liquids.md), or a [Particles](particles.md) item.
2. Select it and click **Add Particle Surface** on its tab, or choose **Animate > Dynamics > Materials > Add Particle Surface**.

A new mesh item named after the source (for example "Water Surface") appears and is selected. Its polygons take the source mesh's material, so it renders straight away. On the solver's start frame, and on the frames before it, the surface wraps the particles the simulation starts with, so a shot that begins on the start frame already shows the full liquid or sand. Before anything is simulated there are no particles, so the surface is empty until you play or simulate.

The source can also be any mesh: then its points are wrapped, which turns a point cloud into a closed mesh.

Hide the source if you only want to see the surface. The source keeps simulating while it is hidden.

## The Particle Surface tab

**Surface**
- **Enable**: off shows the item's own mesh (usually empty) instead of the surface.
- **Source**: the item whose particles are wrapped. Simulated items are listed first.
- **Material**: the material the surface's polygons get.

**Shape**
- **Particle Radius**: how big one particle's ball is. It starts at the particles' own radius, a bit more than half of sand's or snow's **Resolution**, or 0.9 of a liquid's, which closes the gaps between its particles.
- **Use Particle Size**: each particle's own size scales its radius.
- **Voxel Size**: the grid the surface is built on. Smaller is finer and slower: half the size is about eight times the work. Half the radius is a good start.
- **Reach**: how far each particle pulls the surface, times its radius. More joins particles that are farther apart into one sheet; less keeps single drops round.
- **Smoothing**: smoothing passes over the finished surface. They round off the grid's stair steps without shrinking the body.

**Blobs**
- **Point Smoothing**: moves each particle towards its neighbours before the surface is built, from 0 (where they are) to 1 (all the way to the middle of their neighbours). It takes away the grain of single particles, most of all where few particles lie side by side: splash sheets, crowns and thin streams turn smooth instead of following every particle. A lone drop has no neighbours and stays where it is.
- **Blob Shape**: **Round** gives every particle a ball. **Stretched** shapes each particle's blob like its neighbours spread: flat along a sheet, long along a thread. Thin sheets, crowns and pouring streams then stay thin and smooth instead of breaking into beads.
- **Stretch**: how much longer than wide a stretched blob may get. 4 suits most liquids; more makes very thin sheets smoother, but single blobs can then stick out like spikes.
- **Only Where**: type a [value's](particles.md#values) name to wrap only the particles whose value is from **Only Where From** to **Only Where To**. A particle without the value counts as 0. Leave it empty to wrap them all. For example `kind` from 1 to 1 wraps only a [whitewater's](whitewater.md) foam, and `wet` from 0.5 to 1 only the particles a rule marked wet. Several surfaces on one source can each take another part.

A surface on a liquid starts with Point Smoothing 0.9 and Stretched blobs. Surfaces on particles, sand and meshes start Round with no Point Smoothing, so grains keep their look.

**Freeze Surface** turns the surface at the current frame into the item's own polygons. The item then stops following the particles, and you can edit it like any mesh. It is one undo step. If the current frame isn't simulated yet, Freeze simulates up to it first.

## Tips

- Water looks flat on top when the radius is a little more than the distance between particles. If the surface looks like a heap of balls, raise **Particle Radius** or **Reach**; if only thin sheets look grainy, raise **Point Smoothing**.
- If a splash's thin sheet breaks into beads, set **Blob Shape** to **Stretched**.
- Point Smoothing and Stretched blobs pull a body's surface in a little, up to most of a particle's radius. On a liquid that puts it nearer where the water really ends; if it looks too small, raise **Particle Radius**.
- If thin streams break into drops, lower **Voxel Size**.
- Every frame's surface is kept once it is built, so scrubbing or playing over frames you have seen only fetches the finished mesh. While Operandi is otherwise idle it builds the frames after the current one in the background, so playback gets smoother the longer the scene sits. The kept surfaces use up to about 1 GB of memory; past that, the ones shown longest ago are dropped and built again when needed.
- A hidden surface (its eye off, or hidden in the 3D views) isn't built for the viewport at all. Renders and exports still build it.
- If playback still skips frames on a heavy surface, turn off **Play Real Time** in the timeline's options: then every frame is shown, only more slowly.

## Colour the surface by the particles' values

Every [value](particles.md#values) the particles carry becomes a weight map of the same name on the surface. Each point of the surface takes the values of the particles around it, blended the same way as the surface itself. Material points' values ([sand, snow and soil](sand-snow-liquids.md)) work the same way.

To use one in a material, add a **Vertex Map** texture layer to the surface's material and pick the map: it is listed as soon as the value is given, before you simulate. A Vertex Map texture reads weights from 0 to 1, so scale a value with a rule first. For example, with a value **temp**, a second value **heat** set by the rule `clamp((@temp - 300) / 900, 0, 1)` goes from 0 at 300 to 1 at 1200, and a gradient on **heat** colours the hot parts.

The maps also show in the [Vertex Maps](../panels/vertex-maps.md) list and stay on the mesh when you freeze the surface.

## Animate and wire the settings

**Enable**, **Radius**, **Voxel Size**, **Reach**, **Smoothing**, **Use Particle Size**, **Point Smoothing**, **Blob Shape** and **Stretch** are channels (`surfaceRadius`, `surfaceReach`…): key them, set them with `item.channel`, or map them on the surface's node in the **Schematic**. The surface is built for each frame you see, so a keyed Radius grows or shrinks it as the animation plays.

## Scripts

`operandi.physics.surface.add` (on the selected source), `operandi.physics.surface.set attr:<setting> value:<v>` (enable, source, radius, voxelSize, reach, smoothing, useSizes, material, pointSmoothing, blobShape `round` or `stretched`, stretch, onlyValue (`none` clears it), onlyFrom, onlyTo) and `operandi.physics.surface.freeze`. `operandi.physics.query` lists the surfaces under `particleSurfaces`.

## Good to know

- The surface has no UVs yet.
- A value blended between particles is a mean, so a value that only counts (like **member**) shows in-between numbers where two kinds of particles meet.
- In a render with motion blur the surface moves with its particles, each part at the speed of the particles around it. It keeps the shape of the frame shown, so a splash that changes shape fast within one frame blurs as it moves, not as it changes.
- Very large splashes far from the main body cost only the grid around them, but a very small **Voxel Size** over a wide spread is refused with a message.
- Names, defaults and ranges are Operandi's own and may still change.

## Related

- [Sand, snow, soil and liquids](sand-snow-liquids.md)
- [Particles](particles.md)
