<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# The render snapshot (ORS)

A **render snapshot** ("ORS", version 1) is the evaluated scene as plain
data, written for one frame for an outside renderer to read
([Renderers and helper protocol 2](renderers.md)). This page is the whole
format: you can write a reader from it alone. The Rust writer and a
reader that round-trips it are in
`crates/operandi-core/src/kits/render_snapshot.rs`; the example
renderer's reader is in
[`examples/kits/snapshot_preview/helper/src/main.rs`](https://github.com/operandi3d/operandi/tree/main/examples/kits/snapshot_preview).

The snapshot is made from **the same evaluated data Cycles renders**:
deformers, the Mesh Stack, Replicators and subdivision at render level
are already applied, materials are the same surfaces Cycles' shaders are
compiled from. What you read is what Cycles would have rendered.

`operandi.render.snapshot path:<folder> [frame:<n>]` writes one without
rendering.

## Files

A snapshot is a folder:

| File | Holds |
|---|---|
| `scene.json` | Everything, as UTF-8 JSON. Written last, so if it's there, the snapshot is whole. |
| `scene.bin` | Little-endian binary arrays the JSON points into. |
| `materials/<id>.mtlx` | Each material's MaterialX document. |

Image files are **not** in the folder: materials and the world name them
by absolute path.

### Arrays

Big arrays live in `scene.bin`. The JSON gives each as

```json
{ "offset": 96, "count": 12, "type": "u32x3" }
```

`offset` is in bytes from the start of `scene.bin`, always a multiple of
16. `count` is the number of **elements**. `type` is one of:

| Type | One element |
|---|---|
| `f32` | one 32-bit float |
| `f32x2` | 2 floats (a UV) |
| `f32x3` | 3 floats (a point, a normal) |
| `f32x4` | 4 floats (an RGBA corner attribute) |
| `f32x12` | a row-major 3×4 transform |
| `u32` | one unsigned 32-bit integer |
| `u32x3` | 3 integers (a triangle's point indices) |

### Rules

- **Readers must ignore keys they don't know.** New optional keys can
  appear without the version changing; a change of meaning changes
  `version`, and Operandi writes the version a kit's manifest asks for
  (only 1 exists).
- **Units and axes.** Metres, +Y up, right-handed (top level `units`,
  `up`, `handedness`).
- **Colours** are linear, in the working colour space named once in
  `render.colour_space` (`lin_rec709`).
- **Transforms** are row-major 3×4 (`[r0c0, r0c1, r0c2, r0c3, r1c0, ...]`):
  a point `p` lands at `M · (p, 1)`. Cameras and lights look down their
  own −Z with +Y up, so their transform's columns are right, up, back
  (−forward) and position, all unit length.
- **Ids.** Every camera, light and mesh carries `id` (Operandi's stable
  item id) and `name`, so a later live-update protocol can refer to them.

## Top level

| Key | Meaning |
|---|---|
| `format` | Always `"operandi-render-snapshot"`. |
| `version` | `1`. |
| `operandi_version` | The Operandi that wrote it. |
| `units`, `up`, `handedness` | `"metres"`, `"+Y"`, `"right"`. |
| `frame` | The frame number. |
| `time` | The frame's time in seconds. |
| `render`, `camera`, `lights`, `world`, `meshes`, `instances`, `materials`, `images` | The sections below. |
| `notes` | What Operandi couldn't carry over, as lines to log or show (left out when there are none). |

## render

| Key | Meaning |
|---|---|
| `width`, `height` | The picture, in pixels. |
| `pixel_aspect` | Pixel width over height (1). |
| `region` | `[x, y, width, height]` in pixels from the top-left, or `null`. Write the full picture; only the region's pixels are used. |
| `samples` | Samples per pixel the user asked for. |
| `colour_space` | The working space (`lin_rec709`). Write pictures in it. |
| `outputs` | The pictures to write, `combined` first ([Outputs](#outputs)). |
| `transparent_film` | The background leaves alpha 0 (it still lights the scene). The user can set it while your renderer is picked once the renderer lists `"transparent_background"` in [`uses`](renderers.md). |
| `time_limit_seconds` | Stop after this long and keep what you have; 0 is none. |
| `motion_blur` | Shutter open and close in frames, or `null` (always `null` for now). |
| `ray_depths` | `diffuse`, `glossy`, `transmission`, `volume`, `total`: hints from the Render item. |
| `denoise`, `adaptive_threshold`, `max_radiance` | Hints: whether Cycles would denoise, its noise threshold (0 off) and its indirect clamp (0 off). |
| `renderer_displacement` | True when the receiving renderer asked to apply displacement itself. False leaves displacement to Operandi. Older snapshots lack this flag. |
| `renderer_settings` | Optional. The chosen renderer's own settings the user changed, key to value (`true`, a number or text), as the renderer declared them ([Renderer settings](renderers.md#renderer-settings)). Absent when there are none; settings left out are at the renderer's defaults. |

## camera

| Key | Meaning |
|---|---|
| `id`, `name` | The camera item, or `null` and `"Viewport camera"` for the view. |
| `transform` | Where it is; it looks down its −Z. |
| `projection` | `perspective`, `orthographic`, `spherical` or `cylindrical`. |
| `fov_degrees` | Perspective: the vertical field of view. |
| `ortho_height` | Orthographic: the picture's height in metres. |
| `film_shift` | `[x, y]`: the picture moved by this many half-widths and half-heights. |
| `clip` | `[near, far]` in metres. |
| `dof` | `null`, or `focus_distance` (m), `f_stop`, `aperture_radius` (m), `blades` (0 = round), `rotation_degrees`. |
| `focal_length_mm`, `film_width_mm` | A camera item's lens, for renderers that want a physical camera. |
| `panorama_centred` | Panoramas: centred on the view direction (VR) instead of behind it. |

## lights

One entry per light item that renders. Readers skip kinds they don't
know. The kit query `operandi.scene.snapshot` gives the same values
for the keys it shares with this list (see
[Read lights from a scene snapshot](scene-data.md#read-lights-from-a-scene-snapshot)).

| Key | Meaning |
|---|---|
| `id`, `name` | The light item. |
| `kind` | `distant`, `point`, `spot`, `area`, `cylinder`, `dome`, `mesh`, `photometric` or `portal`. |
| `transform` | The light shines down its −Z. |
| `colour` | Linear RGB. |
| `intensity`, `intensity_unit` | Operandi's own value and unit, not converted: `W/m2` (distant: irradiance), `W/sr` (point, spot, photometric: radiant intensity), `W/sr/m2` (area, cylinder, mesh, dome: radiance). Dissolve and the light material's opacity are already applied. |
| `dissolve` | How much Dissolve dims it (0..1), for reference. |
| `size`, `shape` | Area and portal: `[width, height]` in metres (the item's scale applied), `rectangle` or `ellipse`. |
| `radius` | Point, spot, cylinder, photometric: metres. |
| `length` | Cylinder: along its local X, metres. |
| `angle_degrees` | Distant: the sun's angular diameter. |
| `cone_degrees`, `edge_degrees` | Spot: the full cone, and the soft band inside its edge. |
| `falloff` | Point, spot, area: `inverse_square`, `linear` or `none`. |
| `ies_path` | Photometric: the IES file's absolute path. |
| `shadows` | Casts shadows. |
| `shadow_colour` | Linear RGB: the color the light's shadows are tinted with, from the light's **Shadow Color**. Black is a plain shadow. Older snapshots lack it: read that as black. The row shows once your renderer lists `"shadow_color"` in [`uses`](renderers.md). |
| `visibility` | `camera`, `diffuse`, `specular`, `reflection`, `refraction`. |
| `light_group` | The light's own pass name, if any. |
| `links` | Light linking, or absent: `mode` (`include` or `exclude`) and `items` (item ids). |
| `mesh` | Cylinder and mesh lights: the `meshes` index of the glowing surface. That mesh already carries the light as its material's emission: use the mesh or the light, not both. |
| `user_channels` | The light's [user channels](forms-and-keys.md#rows-that-add-their-channel) by name, or absent without any: a number, a list with one number for each component (a colour is linear `[r, g, b]`), or text. Keys and links are already applied. |

## world

`layers` are added together in order; `dome_radiance` (linear RGB) is
added everywhere on top, from dome lights.

Each layer:

| Key | Meaning |
|---|---|
| `kind` | `constant`, `gradient2`, `gradient4`, `overcast` or `sky`. |
| `intensity` | Multiplies the layer. |
| `colours` | `[zenith, sky, ground, nadir]`, linear RGB. |
| `exponents` | `[sky, ground]`. |
| `sky` | `sky` only: `toward_sun` (unit), `sun_size` (radians, 0 no disc), `ground_albedo`, `aerosol`. |
| `visibility` | Seen by `[camera, diffuse, reflection, refraction]` rays. |
| `opacity` | The layer blends over black by this. |
| `textures` | Texture layers over it, bottom first: `kind` (`image` or `constant`), `image` (path) or `colour`, `projection` (`latlong`, `mirror_ball` or `angular_map`), `to_image` (row-major 3×3 from world direction to the image's frame: +Y its pole, longitude 0 toward +Z), `opacity`, `blend` (`blend`, `add`, `multiply`, ...), `invert`. |

The colour at height `s` (the sine of the elevation, −1 straight down
to 1 straight up), before textures:

- `constant`: zenith.
- `gradient2`: mix(nadir, zenith, (1 + s) / 2).
- `gradient4`: above the horizon mix(zenith, sky, (1 − s)^sky_exponent),
  below mix(nadir, ground, (1 − |s|)^ground_exponent).
- `overcast`: above zenith × (1 + 2s) / 3, below nadir.
- `sky`: a physical daylight sky toward `toward_sun`; the colours give
  the 4-colour approximation if you have no sky model.

## meshes

One per item and surface: an item whose polygons use two materials is
two meshes with the same `id`.

| Key | Meaning |
|---|---|
| `id`, `name` | The item (a light's glowing surface: the light). |
| `material` | Index into `materials`. |
| `transform` | Places the points. |
| `positions` | `f32x3`: points in the mesh's own space. |
| `triangles` | `u32x3`: point indices, counter-clockwise seen from the front. |
| `corner_normals` | `f32x3`, three per triangle (its corners): the shading normal as the viewport shades it. Absent: average the triangles around each point. |
| `uvs` | UV set name to `f32x2`, one per triangle corner. The mesh's own set is named `default`. |
| `attributes` | Name to `f32x4`, one per triangle corner: vertex maps, weights, variation numbers. |
| `smooth` | `u32`, one per triangle: 1 smooth, 0 flat. |
| `visibility` | `camera`, `diffuse`, `glossy`, `transmission`, `shadow`. |
| `light_set` | 0 = lit by every light; otherwise its light-linking set. |
| `object_id` | 1-based, the same for every piece of one item. |
| `segment_color` | The Segment output's colour for this piece. |

A renderer that declares `"renderer_displacement": true` in its [helper list](renderers.md)
gets evaluated meshes before displacement, including the usual subdivision,
deformers and Mesh Stack. Read the height input from the material document.
The renderer handles all displacement, including any unsupported inputs it must
report. Check that `render.renderer_displacement` is true before using this path,
since older hosts ignore the request. This applies to final renders, Preview
and the renderer selected in each viewport separately.

By default, subdivision surfaces, displacement, deformers and the Mesh Stack are
already in the triangles. A displaced surface arrives split and moved, cut
as finely as Settings > Geometry says for the picture it is for (a live
view's is cut the same wherever its camera is). (A later version may send
subdivision cages un-diced, as an optional `subdivision` key.)

## instances

More copies of a mesh, where Operandi already shares one between copies
(Replicators): `prototype` (index into `meshes`), `transforms`
(`f32x12`, one per copy), `ids` and `names` (the copy items). The
prototype also renders at its own transform. A copy whose displacement
depends on where it stands is a mesh of its own instead.

Curves (hair, strands) aren't in version 1 yet.

## materials

| Key | Meaning |
|---|---|
| `id` | `m0`, `m1`, ...: unique in the snapshot. |
| `name` | The material's name. |
| `light_links` | Optional Shader light linking. `mode` is `include` or `exclude`. The `items` array holds item IDs to match against each light's `id`. |
| `materialx` | `materials/<id>.mtlx`, or `null` for the studio clay (untouched polygons). |
| `openpbr` | A flat OpenPBR form: parameter name to a value. |
| `shader` | Optional. The kit's own [Shading Model](materials.md#a-shading-model-of-your-own) on this material: its `kind`, `version` and `values`, with defaults for any the scene doesn't have. `openpbr` then has every OpenPBR input as the Material sets it, also those the Principled form leaves out. `mixed: true` means another Material layer is blended with it: `openpbr` is then the usual form of the blend. `materialx` and `network` stay the Principled form. |
| `approximate` | Some value is only the nearest the flat form can give (a procedural, a layered blend, or bump): the MaterialX document has the whole material. |
| `network` | Optional. The whole material in standard MaterialX nodes ([below](#the-network)). Absent for the clay. A part MaterialX has no node for is a picture Operandi baked (Occlusion, Gabor Noise, Stitch Holes) or one flat value, which `network_notes` names. |
| `network_notes` | Optional. What `network` leaves out, as text; when `network` is absent, why. |

The Shader Tree has already resolved masks and inheritance for each
surface. A light can illuminate the surface when **both** the light's
`links` permit the mesh item and the material's `light_links` permit the
light. An absent rule places no restriction. An empty include group allows
no lights and an empty exclude group allows all lights. The material rule
selects receivers only. Keep shadow casting independent of this rule.
Older kits may ignore the optional field.

A renderer may use any of the three forms. The MaterialX document is the one
Operandi itself keeps for the material: it uses Operandi's own
`operandi_*` nodes, each one Operandi's exact sums, with standard
MaterialX nodes where MaterialX has the same sums. The flat form is
there so a renderer can start with a few lines of code.

### The network

For renderers that take MaterialX but not Operandi's own nodes; the Hydra
kit uses it. Every node is one from MaterialX 1.39's libraries, unless an
imported graph brought its own. It has three parts:

| Key | Meaning |
|---|---|
| `nodes` | Each has a `name`, its MaterialX definition in `id` (`ND_multiply_color3`), its output `type`, its `inputs`, `outputs` when it has several, and `graph` when it sits inside a node graph. |
| `graphs` | Node graphs: `name`, `inputs` and `outputs`. Often empty. |
| `terminal` | The name of the surface node. |

An input has a `name`, a MaterialX `type`, and one of these:

| Key | The input reads |
|---|---|
| `value` | This value, as MaterialX text (`"0.5"`, `"1, 0, 0"`). An image file is an absolute path, also listed in `images`. |
| `connect` | The node of this name in the same graph; `output` names the output when it has several. |
| `graph` | The node graph of this name; `output` names the output. |
| `interface` | This input of the node graph it sits in. |

`colorspace` on an image file or colour is MaterialX's name for its colour
space (`srgb_texture`). Nodes may carry a `pos`, their place in a node
editor. A `geompropvalue` node names a UV set or one of the mesh's
`attributes`.

### The flat form

Each value is a number, an RGB triple, or an **image read**:

```json
{
  "image": "/Users/me/textures/oak_basecolor.png",
  "uv": null,
  "transform": [1.0, 1.0, 0.0],
  "colour_space": "srgb",
  "channel": "rgb",
  "wrap": "repeat",
  "under": [0.6, 0.6, 0.6]
}
```

| Key | Meaning |
|---|---|
| `image` | The file's absolute path, also listed in `images`. |
| `uv` | The UV set, `null` for the mesh's own (`default`). |
| `transform` | UV repeat u, repeat v, rotation in degrees, about (0, 0). |
| `offset` | Optional: u and v added after `transform`. A picture repeated or turned about its middle has one. |
| `colour_space` | `srgb` for colour parameters (decode 8- and 16-bit files from sRGB; float files are already linear), `raw` for data (read the numbers as they are). |
| `channel` | `rgb`, `alpha`, `luma`, `r`, `g` or `b`. |
| `wrap` | `repeat`, `mirror`, `extend` or `clip`. |
| `scale` | The value read multiplies this, when present. |
| `under` | When present, the image lies over this colour by its own alpha: mix(under, image.rgb, image.a). |
| `invert` | When `true`, the parameter is 1 minus all of the above. |

The parameters written (each only when the material sets it):
`base_weight`, `base_color`, `base_metalness`, `base_diffuse_roughness`,
`specular_weight`, `specular_color`, `specular_roughness`,
`specular_roughness_anisotropy`, `specular_ior`, `transmission_weight`,
`transmission_color`, `transmission_dispersion_scale`,
`transmission_dispersion_abbe_number`, `subsurface_weight`,
`subsurface_radius`, `subsurface_radius_scale`,
`subsurface_scatter_anisotropy`, `coat_weight`, `coat_color`,
`coat_roughness`, `coat_ior`, `fuzz_weight`, `fuzz_color`,
`fuzz_roughness`, `thin_film_thickness` (nm), `thin_film_ior`,
`emission_color`, `emission_strength`, `geometry_opacity`,
`geometry_thin_walled` (`true`), `geometry_normal` (a tangent-space normal map,
read raw).

`emission_strength` is not OpenPBR's luminance: it is Cycles' Emission
Strength, the radiance in W/sr/m² per unit of `emission_color`.

## images

Every image file the snapshot names, once each:

| Key | Meaning |
|---|---|
| `path` | Absolute. |
| `fingerprint` | Changes whenever the file does (`<bytes>-<modified time in ns>`, `missing` when there's no file). |
| `width`, `height` | As Operandi last read them (0 if unknown). |

Keep what you make of an image (a mip-mapped copy, a GPU texture) keyed
by path and fingerprint, in the folder `OPERANDI_KIT_CACHE` names, and
reuse it while the fingerprint stays the same: Operandi never copies or
re-encodes an image for you, and a Render Range sends unchanged images
with unchanged fingerprints.

## Outputs

`render.outputs` lists the pictures to write: the scene's enabled Render
Outputs that your renderer can make (from its manifest's `outputs`),
plus `combined`. Each name is one of the raw pictures Render Outputs are
made from; Operandi makes the outputs from them exactly as it does from
Cycles' passes.

| Name | Channels | What it is | Render Outputs that use it |
|---|---|---|---|
| `combined` | RGBA | The beauty picture; alpha is coverage. | Final Color, Alpha, Light Path Expressions with Combined |
| `depth` | 1 | Distance from the camera along its view axis, metres. | Depth |
| `normal` | RGB | World-space shading normal. | Shading Normal, Geometric Normal |
| `uv` | RGB | The UV (u, v, 0). | UV Coordinates |
| `albedo` | RGB | Diffuse colour. | Diffuse Color, Diffuse Shading |
| `diffuse_direct`, `diffuse_indirect` | RGB | Diffuse light arriving (without the surface colour). | Diffuse Shading, Illumination |
| `glossy_direct`, `glossy_indirect`, `glossy_color` | RGB | Glossy light and colour. | Specular Shading, Reflection Shading |
| `transmission_direct`, `transmission_indirect`, `transmission_color` | RGB | Transmitted light and colour. | Transparent Shading |
| `emission` | RGB | Light the surfaces give off. | Luminous Shading |
| `ao` | 1 | Ambient occlusion, 0..1. | Ambient Occlusion |
| `incidence` | 1 | 0 facing the camera to 1 edge-on. | Shading Incidence |
| `object_position` | RGB | Object-space position. | Object Coordinates |
| `segment` | RGB | Each mesh's `segment_color`. | Segment ID |
| `volume_direct`, `volume_indirect` | RGB | Light scattered in volumes. | Light Path Expressions |
| `background` | RGB | The world seen directly. | Light Path Expressions |
| `sample_count` | 1 | Samples taken over samples asked for, 0..1. | Shaded AA Samples |

Render Outputs no kit can feed yet (material values, Cryptomatte,
Material Group coverage, unshadowed light and light groups) are left out
of a kit render with a note.

## A worked example

A 1 m cube at the origin, one distant light, seen from 8 m away, asking
for `combined` and `depth`. `scene.json` (long number lists folded onto
one line):

```json
{
  "format": "operandi-render-snapshot",
  "version": 1,
  "operandi_version": "0.1.0",
  "units": "metres",
  "up": "+Y",
  "handedness": "right",
  "frame": 0,
  "time": 0.0,
  "render": {
    "width": 640, "height": 480, "pixel_aspect": 1.0, "region": null,
    "samples": 16, "colour_space": "lin_rec709",
    "outputs": ["combined", "depth"],
    "transparent_film": false, "time_limit_seconds": 0.0,
    "motion_blur": null,
    "ray_depths": { "diffuse": 7, "glossy": 7, "transmission": 7, "volume": 7, "total": 7 },
    "denoise": true, "adaptive_threshold": 0.0, "max_radiance": 10.0
  },
  "camera": {
    "id": null, "name": "Viewport camera",
    "transform": [1, 0, 0, 0,  0, 1, 0, 1,  0, 0, 1, 8],
    "projection": "perspective", "fov_degrees": 43.6028,
    "ortho_height": null, "film_shift": [0, 0], "clip": [0.01, 100000],
    "dof": null, "focal_length_mm": null, "film_width_mm": null
  },
  "lights": [
    {
      "id": 2, "name": "Directional Light", "kind": "distant",
      "transform": [0.8776, -0.3439, 0.3340, 0,  0, 0.6967, 0.7174, 0,  -0.4794, -0.6295, 0.6114, 0],
      "colour": [1, 1, 1], "intensity": 3.0, "intensity_unit": "W/m2",
      "dissolve": 0.0, "angle_degrees": 0.0, "shadows": true, "shadow_colour": [0.0, 0.0, 0.0],
      "visibility": { "camera": false, "diffuse": true, "specular": true, "reflection": false, "refraction": false }
    }
  ],
  "world": { "layers": [], "dome_radiance": [0, 0, 0] },
  "meshes": [
    {
      "id": 1, "name": "Cube", "material": 0,
      "transform": [1, 0, 0, 0,  0, 1, 0, 0,  0, 0, 1, 0],
      "positions": { "offset": 0, "count": 8, "type": "f32x3" },
      "triangles": { "offset": 96, "count": 12, "type": "u32x3" },
      "corner_normals": { "offset": 240, "count": 36, "type": "f32x3" },
      "smooth": { "offset": 672, "count": 12, "type": "u32" },
      "visibility": { "camera": true, "diffuse": true, "glossy": true, "transmission": true, "shadow": true },
      "light_set": 0, "object_id": 1, "segment_color": [0.1652, 0.0, 0.5112]
    }
  ],
  "instances": [],
  "materials": [
    {
      "id": "m0", "name": "Clay", "materialx": null,
      "openpbr": { "base_color": [0.8, 0.8, 0.8], "base_weight": 1.0, "specular_roughness": 0.5 },
      "approximate": false
    }
  ],
  "images": []
}
```

`scene.bin` is 720 bytes: 8 points (96 bytes), 12 triangles (144 bytes,
ending at 240), 36 corner normals (432 bytes, ending at 672) and 12
smooth flags (48 bytes). Each array starts on a 16-byte boundary.

The light's third column, `(0.3340, 0.7174, 0.6114)`, is its back: the
sun shines the other way, down and toward −Z.

## Related

- [Renderers and helper protocol 2](renderers.md)
- [kit.toml reference](manifest.md)
