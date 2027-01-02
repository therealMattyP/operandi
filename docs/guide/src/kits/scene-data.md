<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Reading the scene

A kit that exports, renders or checks a scene has to read it first. There
are two ways:

- **Item by item**, with functions such as `operandi.items()`,
  `operandi.item_get()` and `operandi.mesh_get()`. Best when you know which
  item you want. They are on the
  [Python reference](../scripting/python-reference.md).
- **All at once**, with a scene snapshot. Best for a renderer or an
  exporter: it describes the scene as a render sees it, after mesh stacks,
  deformers and animation.

Everything on this page only reads. Nothing changes and nothing is added
to the undo list. [Tutorial 6](item-tutorial.md) uses a snapshot to write
a file.

## What a snapshot holds

```python
import operandi

scene = operandi.scene_snapshot()
print(scene["render"], len(scene["meshes"]))
```

| Key | Holds |
|---|---|
| `time` | The current time, frame rate, start and end. |
| `render` | The render size and samples. |
| `camera` | The render camera. |
| `materials` | Each material tag's main values and image files. |
| `environment` | The visible environment, or `null`. [More](#read-the-environment-from-a-scene-snapshot). |
| `lights` | Every light that renders. [More](#read-lights-from-a-scene-snapshot). |
| `meshes` | Every mesh: `id`, `name`, `visible`, `world` and `revision`. Points and polygons come only when you ask. |
| `scatters` | The copies an Instancer makes: `count`, `revision` and a matrix per copy. |
| `kit_items` | Items of [kinds that kits add](items.md#in-the-snapshot). |
| `kit_layers` | [Kit material](materials.md) layers. |
| `outputs` | The Render Outputs that are on. |

`world` is a matrix of four rows. The first three are the item's X, Y and
Z axes, scale included. The last one starts with its position, so
`mesh["world"][3][:3]` is where a mesh is.

These choose what comes back:

| Argument | What it does |
|---|---|
| `geometry=[12, 15]` or `"all"` | Adds points, polygons, materials, UVs and normals for those mesh items. Ask only when a mesh's `revision` changed. |
| `maps="all"` or a list of names | Adds vertex maps to that geometry. |
| `time=2.5` | Reads the scene at that many seconds, without moving the timeline. |
| `transforms=True` | Only where the camera, lights and meshes are. Small enough to ask for many times a second. |
| `matrices="none"` | Leaves out the position of every scattered copy. |
| `job="4"` | The scene as it was when that render started. A kit that [renders with a command](renderers.md#render-with-a-command) gets it from `job.scene_snapshot()`. |

## Follow scene changes from a render bridge

Use `operandi.scene_snapshot(transforms=True)` in Python or run
`operandi.scene.snapshot transforms:true` to read the document's camera,
lights and mesh transforms during a move. Items moved by a channel link, a
constraint or an expression are where the rig puts them, as in the full
answer. This mode always reads the
current document and ignores `time`, `geometry`, `matrices` and `lxo`.
For a bridge that follows the 3D view, `operandi.view_camera()` also includes the `camera` item ID
while you look through a scene camera. Its eye follows the view during
navigation.

To check Instancer changes, call `operandi.scene_snapshot(matrices="none")`
or run `operandi.scene.snapshot matrices:none`. Each scatter still gives its
`count` and `revision`. When a scatter's revision changes, pass its
`<instancer>|<source>` ID to `matrices` to retrieve its world matrices.
The default snapshot includes the matrices for every scatter.

## Read every vertex map from a scene snapshot

A bridge whose renderer reads more than one UV map, or weight and colour
maps, asks for them with the meshes' geometry. Call
`operandi.scene_snapshot(geometry="all", maps="all")` in Python, or run
`operandi.scene.snapshot geometry:all maps:all`. To get only some maps,
pass their names instead of `"all"`, for example
`maps=["Texture", "Dirt"]` or `maps:Texture,Dirt`.

Each mesh named in `geometry` then has a `maps` list, in the order the
Vertex Maps list shows the mesh's maps. Each entry has:

- `name` and `kind`: `uv`, `weight` or `color`.
- `domain`: `point` gives one value per entry of `points`; `corner` gives
  one value per polygon corner, in the order of `polygons`.
- `values`: a UV is `[u, v]`, a weight is a number and a colour is linear
  `[r, g, b, a]` (an RGB map has alpha 1). `null` means that point or
  corner has no value, which is not the same as 0.
- `selected` (UV maps only): `true` for the mesh's current UV map.

The values follow the surface the snapshot sends. On a subdivided mesh
every map comes per corner of the subdivided polygons. UV maps are
smoothed as the render smooths them, and weight and colour maps are
blended across each polygon as renders blend them. A corner that blends
in a corner without a value is `null`.

Morph, normal and other map kinds aren't sent yet. Each map that is left
out is listed in the mesh's `notes` with its `name`, `kind` and the
`reason`. Without `maps`, the answer is the same as before, and `uvs`
still carries the first UV map as it always has.

Large meshes give large answers, so ask for maps only when a mesh's
`revision` changed.

## Save into the user's project

Call `operandi.project_paths()` in Python, or run
`operandi.project.paths`, to find where the active project keeps things.
It answers `None` (`null`) without a project; otherwise the project's
`name`, `root` and `folders`, such as `folders["renders"]` and
`folders["cache"]`, as full paths. Save renders and caches there when a
project is set, so they land next to the user's other files. It only
reads: a kit can't change the project.

`operandi.scene_file()` (`operandi.scene.file`) tells where the open scene
is saved: its `path` and `name`, both `None` before its first save, and
`modified`, True when it has unsaved changes. Name what the kit writes
after the scene with it, such as `chair.usdc` for `chair_v003.opscene`.

## Read the environment from a scene snapshot

Call `operandi.scene_snapshot()` in Python or run `operandi.scene.snapshot`.
The `environment` field describes the top visible environment. An image
environment gives you its image path and intensity. A material environment
gives you the gradient colours, `sky_exponent` and `ground_exponent`.

For daylight, `sun_light` is the scene item ID of the assigned sun, or
`null` if you have not assigned one. Read `sun` for the direction toward
the sun. The material also supplies `haze`, `disc_size` (1 means 100%),
`disc_color`, `disc_in_scatter`, `sky_gamma`, `clamp_sky_brightness`
and `ground_albedo`. With all environments hidden, `environment` is `null`.

## Read lights from a scene snapshot

Call `operandi.scene_snapshot()` in Python or run `operandi.scene.snapshot`.
`lights` lists every light that renders. Each light gives its `kind`,
`world` rows (it shines down its local −Z), `intensity` (Dissolve and
the light material's opacity already applied; 0 with the light material's
Enable off), `color`, `shadows`, `visible_to_camera` and its raw sizes and
angles (`radius`, `width`, `height`, `length`, `spread_angle`,
`cone_angle`, `soft_edge` in degrees, `ellipse`).

The full snapshot also gives what a [render snapshot](ors.md#lights)
says about the light, under the same names and with the same values:

| Key | Meaning |
|---|---|
| `intensity_unit` | `W/m2` (directional), `W/sr` (point, spot, photometric) or `W/sr/m2` (area, portal, cylinder, mesh, dome). |
| `dissolve` | How much Dissolve dims it (0..1). |
| `size`, `shape` | Area and portal: `[width, height]` in metres with the item's scale applied, and `rectangle` or `ellipse`. |
| `falloff` | Point, spot, area: `inverse_square`, `linear` or `none`. |
| `shadow_color` | Linear RGB: the color the light's shadows are tinted with. Black is a plain shadow. A render snapshot calls it `shadow_colour`. |
| `visibility` | `camera`, `diffuse`, `specular`, `reflection`, `refraction`. |
| `light_group` | The light's own pass name (LPE Label), if it has one. |
| `links` | Light linking, if it is on: `mode` (`include` or `exclude`) and `items` (item IDs). |
| `user_channels` | The light's user channels by name, if it has any: a number, a list with one number for each component, or text. |
| `mesh`, `use_mesh_transform` | Mesh light: the item ID of the mesh that glows, or `null` without one, and whether the glow stays where that mesh is (otherwise the light's transform places the mesh's shape). A render draws that mesh as the light, not as itself: send the mesh or the light, not both. |
| `radiance` | Dome light: the even light it adds from every direction, linear RGB (colour × intensity, with Dissolve and the light material's opacity applied). |

When a light uses a group, `links.items` holds the current members. Adding or
removing a member changes the live picture for renderers that support light
linking, even if the settings on the light stay the same.

A key a light kind doesn't use is left out. `intensity` keeps its old
meaning: the light material's opacity is not in it (a render snapshot's
`intensity` has it). `transforms:true` answers stay as small as before and
don't carry these keys.

## Related

- [Python reference](../scripting/python-reference.md)
- [The render snapshot (ORS)](ors.md), what a `[[renderer]]` helper gets
- [Item kinds](items.md)
