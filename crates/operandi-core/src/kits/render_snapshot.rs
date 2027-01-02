//! The render snapshot, "ORS" version 1: the evaluated scene as plain data
//! for an outside renderer (renderer kits, KIT-2, KIT-3;
//! docs/guide/src/kits/ors.md is the published format).
//!
//! A snapshot is a folder: `scene.json` (UTF-8 JSON), `scene.bin`
//! (little-endian arrays the JSON points into) and `materials/<id>.mtlx`
//! (each material's MaterialX document). Image files are named by
//! absolute path, never copied: a renderer reads them where they are, and
//! each carries a fingerprint so a renderer can keep what it made of an
//! image (a mip-mapped copy, a GPU upload) until the file changes.
//!
//! This module holds the format ([`Snapshot`] and its parts), its writer
//! and a reader that round-trips it (used by the tests, and a model for
//! readers in other languages). The snapshot itself is built from the same
//! evaluated data the Cycles translator uses, in `operandi-cycles`
//! (`snapshot.rs`); core reaches that builder through [`set_builder`].
pub use super::render_snapshot_lights::{absolute, frame_rows, light, lights};
use crate::Result;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// `scene.json`'s `format`.
pub const FORMAT: &str = "operandi-render-snapshot";
/// The snapshot version this build writes. New optional keys don't change
/// it; a change of meaning does.
pub const VERSION: u32 = 1;
/// The JSON file's name in a snapshot folder.
pub const SCENE_JSON: &str = "scene.json";
/// The binary arrays' file name.
pub const SCENE_BIN: &str = "scene.bin";
/// The materials' folder.
pub const MATERIALS_DIR: &str = "materials";

/// The outputs a renderer may make, under their published names
/// (docs/guide/src/kits/ors.md, "Outputs"). Each is one of the raw pictures Render
/// Outputs are made from, so a kit's pictures go through the same output
/// processing and saving as Cycles' (`operandi-cycles` maps each name to
/// its pass). `combined` is the beauty picture with coverage in alpha;
/// the colour outputs are RGB, the rest (`depth`, `ao`, `incidence`,
/// `sample_count`) one channel.
pub const OUTPUT_NAMES: [&str; 22] = [
    "combined",
    "depth",
    "normal",
    "uv",
    "albedo",
    "diffuse_direct",
    "diffuse_indirect",
    "glossy_direct",
    "glossy_indirect",
    "glossy_color",
    "transmission_direct",
    "transmission_indirect",
    "transmission_color",
    "emission",
    "ao",
    "incidence",
    "object_position",
    "segment",
    "volume_direct",
    "volume_indirect",
    "background",
    "sample_count",
];

/// Outputs with one channel (`Y` or `R` in the file).
pub const SCALAR_OUTPUTS: [&str; 4] = ["depth", "ao", "incidence", "sample_count"];

/// Operandi's working colour space: every colour in a snapshot is linear
/// Rec.709 (`materialx::colour`).
pub const WORKING_SPACE: &str = "lin_rec709";

// ------------------------------------------------------------ arrays

thread_local! {
    /// The `scene.bin` being written, while [`write`] serialises.
    static WRITING: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
    /// The `scene.bin` being read, while [`read`] deserialises.
    static READING: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

/// Where an array lies in `scene.bin`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BinRef {
    offset: u64,
    count: u64,
    #[serde(rename = "type")]
    kind: String,
}

/// A run of `N`-float elements stored in `scene.bin` (`f32`, `f32x2`,
/// `f32x3`, `f32x4`, `f32x12`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct F32s<const N: usize>(pub Vec<[f32; N]>);

/// A run of `N`-integer elements stored in `scene.bin` (`u32`, `u32x3`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct U32s<const N: usize>(pub Vec<[u32; N]>);

fn type_name(base: &str, n: usize) -> String {
    if n == 1 {
        base.to_owned()
    } else {
        format!("{base}x{n}")
    }
}

/// Appends `bytes` to the bin being written, 16-byte aligned; its offset.
fn push_bin(bytes: &[u8]) -> std::result::Result<u64, String> {
    WRITING.with(|w| {
        let mut w = w.borrow_mut();
        let bin = w
            .as_mut()
            .ok_or("render snapshot arrays are written only by render_snapshot::write")?;
        while !bin.len().is_multiple_of(16) {
            bin.push(0);
        }
        let offset = bin.len() as u64;
        bin.extend_from_slice(bytes);
        Ok(offset)
    })
}

/// The bytes of an array read back from the bin being read.
fn read_bin(r: &BinRef, want: &str, element: usize) -> std::result::Result<Vec<u8>, String> {
    if r.kind != want {
        return Err(format!("array type {} where {want} was expected", r.kind));
    }
    if !r.offset.is_multiple_of(16) {
        return Err(format!("array offset {} isn't 16-byte aligned", r.offset));
    }
    READING.with(|b| {
        let b = b.borrow();
        let bin = b
            .as_ref()
            .ok_or("render snapshot arrays are read only by render_snapshot::read")?;
        let len = (r.count as usize)
            .checked_mul(element)
            .ok_or("array too long")?;
        let start = r.offset as usize;
        bin.get(start..start.checked_add(len).ok_or("array too long")?)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| format!("array at {} runs past the end of scene.bin", r.offset))
    })
}

macro_rules! bin_array {
    ($ty:ident, $elem:ty, $base:literal) => {
        impl<const N: usize> Serialize for $ty<N> {
            fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
                let mut bytes = Vec::with_capacity(self.0.len() * N * 4);
                for e in &self.0 {
                    for v in e {
                        bytes.extend_from_slice(&v.to_le_bytes());
                    }
                }
                let offset = push_bin(&bytes).map_err(serde::ser::Error::custom)?;
                BinRef {
                    offset,
                    count: self.0.len() as u64,
                    kind: type_name($base, N),
                }
                .serialize(s)
            }
        }
        impl<'de, const N: usize> Deserialize<'de> for $ty<N> {
            fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
                let r = BinRef::deserialize(d)?;
                let bytes =
                    read_bin(&r, &type_name($base, N), N * 4).map_err(serde::de::Error::custom)?;
                Ok($ty(bytes
                    .chunks_exact(N * 4)
                    .map(|e| {
                        std::array::from_fn(|k| {
                            <$elem>::from_le_bytes(e[k * 4..k * 4 + 4].try_into().unwrap())
                        })
                    })
                    .collect()))
            }
        }
    };
}
bin_array!(F32s, f32, "f32");
bin_array!(U32s, u32, "u32");

// ------------------------------------------------------------ the format

/// A whole snapshot: what `scene.json` holds, with its arrays in memory.
/// Field meanings are in docs/guide/src/kits/ors.md.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub format: String,
    pub version: u32,
    pub operandi_version: String,
    pub units: String,
    pub up: String,
    pub handedness: String,
    pub frame: i64,
    /// Seconds.
    pub time: f64,
    pub render: RenderSection,
    pub camera: Camera,
    #[serde(default)]
    pub lights: Vec<Light>,
    #[serde(default)]
    pub world: World,
    #[serde(default)]
    pub meshes: Vec<Mesh>,
    #[serde(default)]
    pub instances: Vec<Instances>,
    #[serde(default)]
    pub materials: Vec<Material>,
    /// Every image file the materials, lights and world name.
    #[serde(default)]
    pub images: Vec<ImageFile>,
    /// What Operandi couldn't carry over into the snapshot, for the
    /// renderer to show or log.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            format: FORMAT.into(),
            version: VERSION,
            operandi_version: env!("CARGO_PKG_VERSION").into(),
            units: "metres".into(),
            up: "+Y".into(),
            handedness: "right".into(),
            frame: 0,
            time: 0.0,
            render: RenderSection::default(),
            camera: Camera::default(),
            lights: Vec::new(),
            world: World::default(),
            meshes: Vec::new(),
            instances: Vec::new(),
            materials: Vec::new(),
            images: Vec::new(),
            notes: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderSection {
    /// True only if the receiving renderer takes responsibility for displacement.
    #[serde(default)]
    pub renderer_displacement: bool,
    pub width: u32,
    pub height: u32,
    pub pixel_aspect: f64,
    /// x, y, width, height in pixels from the top-left, or null.
    pub region: Option<[u32; 4]>,
    pub samples: u32,
    pub colour_space: String,
    /// The outputs to write, `combined` first.
    pub outputs: Vec<String>,
    pub transparent_film: bool,
    /// 0 = no limit.
    pub time_limit_seconds: f64,
    /// Shutter open and close in frames, or null.
    pub motion_blur: Option<[f64; 2]>,
    pub ray_depths: RayDepths,
    /// Hints: whether Operandi would denoise, its adaptive noise threshold
    /// (0 = off) and its indirect clamp (0 = off).
    pub denoise: bool,
    pub adaptive_threshold: f64,
    pub max_radiance: f64,
    /// The chosen kit renderer's own settings the user changed, by the
    /// keys it declared (`kit_render::RendererSetting`); left out when
    /// there are none. Optional in version 1: readers ignore unknown keys.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub renderer_settings: std::collections::BTreeMap<String, crate::render_settings::SettingValue>,
}

impl Default for RenderSection {
    fn default() -> Self {
        Self {
            renderer_displacement: false,
            width: 0,
            height: 0,
            pixel_aspect: 1.0,
            region: None,
            samples: 1,
            colour_space: WORKING_SPACE.into(),
            outputs: vec!["combined".into()],
            transparent_film: false,
            time_limit_seconds: 0.0,
            motion_blur: None,
            ray_depths: RayDepths::default(),
            denoise: false,
            adaptive_threshold: 0.0,
            max_radiance: 0.0,
            renderer_settings: Default::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RayDepths {
    pub diffuse: u32,
    pub glossy: u32,
    pub transmission: u32,
    pub volume: u32,
    pub total: u32,
}

/// The camera. Its `transform` places a camera looking down its own −Z
/// with +Y up.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    /// The camera item, or null for the viewport's view.
    pub id: Option<u64>,
    pub name: String,
    pub transform: [f32; 12],
    /// `perspective`, `orthographic`, `spherical` or `cylindrical`.
    pub projection: String,
    /// Vertical field of view (perspective).
    pub fov_degrees: Option<f64>,
    /// The picture's height in metres (orthographic).
    pub ortho_height: Option<f64>,
    /// Film offset in half-widths (x) and half-heights (y).
    pub film_shift: [f64; 2],
    /// Near and far, metres.
    pub clip: [f64; 2],
    pub dof: Option<Dof>,
    pub focal_length_mm: Option<f64>,
    pub film_width_mm: Option<f64>,
    /// Panoramas: centred on the view direction (VR) rather than behind it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub panorama_centred: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Dof {
    /// Metres.
    pub focus_distance: f64,
    pub f_stop: f64,
    /// Metres (focal length ÷ 2 f-stop): what a thin-lens renderer wants.
    pub aperture_radius: f64,
    /// 0 = round.
    pub blades: u32,
    pub rotation_degrees: f64,
}

/// One light item.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub id: u64,
    pub name: String,
    /// `distant`, `point`, `spot`, `area`, `cylinder`, `dome`, `mesh`,
    /// `photometric` or `portal`. Readers skip kinds they don't know.
    pub kind: String,
    pub transform: [f32; 12],
    /// Linear, in the working space.
    pub colour: [f32; 3],
    pub intensity: f64,
    /// `W/m2` (distant: irradiance), `W/sr` (point, spot, photometric:
    /// radiant intensity) or `W/sr/m2` (area, cylinder, mesh, dome:
    /// radiance).
    pub intensity_unit: String,
    /// 0..1: how much Dissolve dims it (already left out of `intensity`).
    pub dissolve: f64,
    /// Area: width and height in metres (the item's scale applied).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    /// Area: `rectangle` or `ellipse`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    /// Point, spot, cylinder: metres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// Cylinder: length along its local X, metres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    /// Distant: the sun's angular diameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle_degrees: Option<f64>,
    /// Spot: the full cone and the soft band inside its edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cone_degrees: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_degrees: Option<f64>,
    /// `inverse_square`, `linear` or `none`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub falloff: Option<String>,
    /// Photometric: the IES file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ies_path: Option<String>,
    pub shadows: bool,
    /// The light material's Shadow Color, linear: what the light's shadows
    /// are tinted with. Black (also when a snapshot lacks it) is a plain
    /// shadow.
    #[serde(default)]
    pub shadow_colour: [f32; 3],
    pub visibility: LightVisibility,
    /// The light's own pass name (LPE Label), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light_group: Option<String>,
    /// Light linking, or null: the items it lights (include) or leaves
    /// out (exclude).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub links: Option<LightLinks>,
    /// Cylinder and mesh lights: the `meshes[]` index of the glowing
    /// surface, which already carries the light as its material's
    /// emission. Use the mesh or the light, not both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<usize>,
    /// The light item's user channels now, by name: a number, a list with
    /// one number for each component, or text. How a kit's own per-light
    /// settings reach its renderer.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub user_channels: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LightVisibility {
    pub camera: bool,
    pub diffuse: bool,
    pub specular: bool,
    pub reflection: bool,
    pub refraction: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LightLinks {
    /// `include` or `exclude`.
    pub mode: String,
    pub items: Vec<u64>,
}

/// The environment.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct World {
    /// Added together in order.
    pub layers: Vec<WorldLayer>,
    /// Dome lights' even radiance, added to the world everywhere.
    pub dome_radiance: [f32; 3],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WorldLayer {
    /// `constant`, `gradient` (two colour), `gradient4` (four colour) or
    /// `sky` (a physical daylight sky).
    pub kind: String,
    pub intensity: f32,
    /// Constant: the colour. Gradients: zenith, sky, ground, nadir.
    pub colours: Vec<[f32; 3]>,
    /// Gradients: sky and ground exponents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exponents: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sky: Option<Sky>,
    /// Seen by camera, diffuse, reflection and refraction rays.
    pub visibility: [bool; 4],
    /// The layer blends over black by this.
    pub opacity: f32,
    /// Texture layers over it, bottom first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub textures: Vec<WorldTexture>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sky {
    /// World direction toward the sun (unit).
    pub toward_sun: [f32; 3],
    /// Radians; 0 = no disc.
    pub sun_size: f32,
    pub ground_albedo: f32,
    pub aerosol: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WorldTexture {
    /// `image` or `constant`.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<[f32; 3]>,
    /// `latlong` (equirectangular), `mirror_ball` or `angular_map` (a disc,
    /// the angle from its middle growing evenly to 180° at the rim).
    pub projection: String,
    /// World direction to the image's frame (+Y its pole, longitude 0
    /// toward +Z), row-major 3×3.
    pub to_image: [f32; 9],
    pub opacity: f32,
    /// How it blends over what is under it: `normal`, `add`, `multiply`,
    /// `subtract`, `screen`, ... (Operandi's blend modes in lower case).
    pub blend: String,
    pub invert: bool,
}

/// One mesh: points and triangles in its own space, placed by
/// `transform`, all with one material.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    /// The item it comes from.
    pub id: u64,
    pub name: String,
    /// Index into `materials`.
    pub material: usize,
    pub transform: [f32; 12],
    pub positions: F32s<3>,
    pub triangles: U32s<3>,
    /// The shading normal at each triangle corner (3 per triangle).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_normals: Option<F32s<3>>,
    /// UV set name to one UV per triangle corner.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub uvs: BTreeMap<String, F32s<2>>,
    /// Corner attribute name (vertex maps, weights) to RGBA per corner.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, F32s<4>>,
    /// 1 per smooth-shaded triangle, 0 flat.
    pub smooth: U32s<1>,
    pub visibility: MeshVisibility,
    /// 0 = lit by every light; otherwise the light-linking set.
    pub light_set: u32,
    /// 1-based; equal for the pieces of one item.
    pub object_id: u32,
    /// The Segment output's colour for this piece.
    pub segment_color: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshVisibility {
    pub camera: bool,
    pub diffuse: bool,
    pub glossy: bool,
    pub transmission: bool,
    pub shadow: bool,
}

impl Default for MeshVisibility {
    fn default() -> Self {
        Self {
            camera: true,
            diffuse: true,
            glossy: true,
            transmission: true,
            shadow: true,
        }
    }
}

/// More copies of a mesh (Replicators and the like). The prototype also
/// renders at its own transform.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Instances {
    /// Index into `meshes`.
    pub prototype: usize,
    pub transforms: F32s<12>,
    /// The copy items, one per transform.
    pub ids: Vec<u64>,
    pub names: Vec<String>,
}

/// One material.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Material {
    /// Lights included or excluded by this surface's evaluated Shader.
    /// This limits illumination only. The light's own item links still apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light_links: Option<LightLinks>,
    /// Unique in the snapshot (`m0`, `m1`, ...); the `.mtlx` file's name.
    pub id: String,
    pub name: String,
    /// `materials/<id>.mtlx` relative to the snapshot folder, or null
    /// (the studio clay).
    pub materialx: Option<String>,
    /// The kit's own Shading Model, for its renderer. `openpbr` then has
    /// every OpenPBR input as the Material sets it. Absent for Operandi's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader: Option<KitShader>,
    /// OpenPBR parameter name to value: a number, an RGB triple or an
    /// image read ([`Param`]).
    pub openpbr: BTreeMap<String, Param>,
    /// Some value is the nearest a flat form can give (a procedural, a
    /// layered blend): the MaterialX document has the whole material.
    pub approximate: bool,
    /// The whole material in standard MaterialX nodes
    /// (`materialx::network::json`), for renderers that take MaterialX but
    /// not Operandi's own nodes: Hydra's. Absent for the clay, and for a
    /// material that has no such form yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<serde_json::Value>,
    /// What `network` leaves out, or why there is none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub network_notes: Vec<String>,
    /// The MaterialX text, written to `materialx`.
    #[serde(skip)]
    pub materialx_text: Option<String>,
}

/// A Shading Model a kit adds (`[[material]] renderer`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KitShader {
    /// `<kit id>.<name>`.
    pub kind: String,
    pub version: u32,
    pub values: serde_json::Value,
    /// Mixed with another Material: `openpbr` is the Principled surface and
    /// the values can't apply to it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub mixed: bool,
}

/// An OpenPBR parameter's value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Param {
    Flag(bool),
    Number(f64),
    Colour([f64; 3]),
    Image(Box<ImageRead>),
}

/// A parameter read from an image.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImageRead {
    /// Absolute path; also listed in `images`.
    pub image: String,
    /// The UV set, null for the mesh's own.
    pub uv: Option<String>,
    /// UV repeat u, v and rotation in degrees.
    pub transform: [f64; 3],
    /// Added to the UVs after `transform` (absent: nothing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f64; 2]>,
    /// `srgb` (colour: decode to linear), `linear` (float files) or `raw`
    /// (data, read as it is).
    pub colour_space: String,
    /// `rgb`, `alpha` or `luma` for scalar parameters.
    pub channel: String,
    /// `repeat`, `mirror`, `extend` or `clip`.
    pub wrap: String,
    /// The value read multiplies this (1 when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<[f64; 3]>,
    /// Where the image's alpha is below 1 it lies over this colour
    /// (`mix(under, image.rgb, image.a)`); absent: the image alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub under: Option<[f64; 3]>,
    /// The parameter is 1 minus all of the above: a picture of how
    /// see-through a surface is, read as its opacity.
    #[serde(default, skip_serializing_if = "is_false")]
    pub invert: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// An image file a snapshot names.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ImageFile {
    pub path: String,
    /// Changes whenever the file does (its size and modification time):
    /// a renderer may keep what it made of the image while this stays.
    pub fingerprint: String,
    pub width: u32,
    pub height: u32,
}

impl ImageFile {
    /// The entry for a file on disk; a missing file's fingerprint is
    /// `missing`.
    pub fn of(path: &str, width: u32, height: u32) -> Self {
        Self {
            path: path.into(),
            fingerprint: fingerprint(Path::new(path)),
            width,
            height,
        }
    }
}

/// A file's size and modification time, as `<bytes>-<nanoseconds>`.
pub fn fingerprint(path: &Path) -> String {
    let Ok(meta) = std::fs::metadata(path) else {
        return "missing".into();
    };
    let nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    format!("{}-{nanos}", meta.len())
}

/// Row-major 3×4 identity.
pub const IDENTITY: [f32; 12] = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];

// ------------------------------------------------------------ files

/// Write `snapshot` into `folder` (made if needed): `scene.json`,
/// `scene.bin` and the materials' `.mtlx` files.
pub fn write(snapshot: &Snapshot, folder: &Path) -> Result<()> {
    let fail = |e: std::io::Error| format!("Can't write the render snapshot: {e}");
    std::fs::create_dir_all(folder.join(MATERIALS_DIR)).map_err(fail)?;
    WRITING.with(|w| *w.borrow_mut() = Some(Vec::new()));
    let json = serde_json::to_vec_pretty(snapshot);
    let bin = WRITING.with(|w| w.borrow_mut().take()).unwrap_or_default();
    let json = json.map_err(|e| format!("Can't write the render snapshot: {e}"))?;
    std::fs::write(folder.join(SCENE_BIN), bin).map_err(fail)?;
    for m in &snapshot.materials {
        if let (Some(rel), Some(text)) = (&m.materialx, &m.materialx_text) {
            std::fs::write(folder.join(rel), text).map_err(fail)?;
        }
    }
    // The JSON last: a reader that sees it sees a whole snapshot.
    std::fs::write(folder.join(SCENE_JSON), json).map_err(fail)
}

/// Read a snapshot folder back (materials' text included).
pub fn read(folder: &Path) -> Result<Snapshot> {
    let fail = |what: &str, e: std::io::Error| format!("Can't read {what}: {e}");
    let json = std::fs::read(folder.join(SCENE_JSON)).map_err(|e| fail(SCENE_JSON, e))?;
    let bin = std::fs::read(folder.join(SCENE_BIN)).map_err(|e| fail(SCENE_BIN, e))?;
    READING.with(|r| *r.borrow_mut() = Some(bin));
    let parsed = serde_json::from_slice::<Snapshot>(&json);
    READING.with(|r| *r.borrow_mut() = None);
    let mut snapshot = parsed.map_err(|e| format!("{SCENE_JSON}: {e}"))?;
    if snapshot.format != FORMAT {
        return Err(format!("{SCENE_JSON} isn't a render snapshot"));
    }
    for m in &mut snapshot.materials {
        if let Some(rel) = &m.materialx {
            m.materialx_text =
                Some(std::fs::read_to_string(folder.join(rel)).map_err(|e| fail(rel, e))?);
        }
    }
    Ok(snapshot)
}

// ------------------------------------------------------------ the builder

/// What a snapshot is made for.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub renderer_displacement: bool,
    /// The renderer's declared outputs (`combined` always comes along).
    pub outputs: Vec<String>,
    /// The renderer's name, for the notes ("MoonRay doesn't make: ...").
    pub label: String,
}

/// Builds a snapshot of an evaluated scene through its render camera;
/// `operandi-cycles` provides it (`set_builder`), so the snapshot is made
/// from the data Cycles renders.
pub type Builder = fn(&crate::Scene, &Request) -> Result<Snapshot>;

static BUILDER: std::sync::OnceLock<Builder> = std::sync::OnceLock::new();

/// Register the snapshot builder (once; later calls are ignored).
pub fn set_builder(builder: Builder) {
    let _ = BUILDER.set(builder);
}

/// Build a snapshot of `scene` (evaluated) for `request`.
pub fn build(scene: &crate::Scene, request: &Request) -> Result<Snapshot> {
    let builder = BUILDER
        .get()
        .ok_or("Render snapshots need the renderer bridge, which this program doesn't include")?;
    builder(scene, request)
}

/// `operandi.render.snapshot path:<folder> [frame:<n>]`: write the
/// snapshot the scene's renderer would get, without rendering. Returns
/// the answer line.
pub fn write_for_editor(e: &crate::Editor, folder: &Path, frame: Option<i64>) -> Result<String> {
    let id = e.scene.render.renderer.as_str();
    let request = match crate::kit_render::renderer(id) {
        Some(r) => Request {
            renderer_displacement: r.renderer_displacement,
            outputs: r.outputs.clone(),
            label: r.label.clone(),
        },
        // Cycles, or a kit that's off: every output.
        None => Request {
            renderer_displacement: false,
            outputs: OUTPUT_NAMES.iter().map(|s| (*s).to_owned()).collect(),
            label: crate::kit_render::label_of(id),
        },
    };
    let snapshot = match frame {
        // Another frame: the scene posed there, the editor left as it is.
        Some(f) if f != e.scene.time.current_frame() => {
            let t = e.scene.time.rate.tick_of(f);
            if t.seconds().abs() > crate::scene_time::MAX_SECONDS {
                return Err("frame is out of range".into());
            }
            let mut posed = e.scene.clone();
            posed.time.current = t;
            crate::animation::pose(&mut posed, t);
            let shown = crate::evaluate::evaluate(
                &posed,
                &e.mesh_stack,
                &e.eval,
                t,
                crate::evaluate::Purpose::Final,
            );
            build(&shown, &request)?
        }
        _ => build(&e.evaluated(crate::evaluate::Purpose::Final), &request)?,
    };
    write(&snapshot, folder)?;
    let triangles: usize = snapshot.meshes.iter().map(|m| m.triangles.0.len()).sum();
    Ok(format!(
        "Render snapshot of frame {} written to {}: {} meshes ({triangles} triangles), {} instances, {} lights, {} materials, {} images",
        snapshot.frame,
        folder.display(),
        snapshot.meshes.len(),
        snapshot.instances.len(),
        snapshot.lights.len(),
        snapshot.materials.len(),
        snapshot.images.len()
    ))
}

/// A new, empty folder for one render's snapshot or pictures, under the
/// system's temporary folder.
pub fn scratch_folder(what: &str) -> Result<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "operandi-{what}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Can't make {}: {e}", dir.display()))?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrays_round_trip_aligned_and_typed() {
        let mut s = Snapshot::default();
        s.meshes.push(Mesh {
            id: 7,
            name: "Cube".into(),
            positions: F32s(vec![[0., 1., 2.], [3., 4., 5.], [6., 7., 8.]]),
            triangles: U32s(vec![[0, 1, 2]]),
            smooth: U32s(vec![[1]]),
            uvs: [("Texture".into(), F32s(vec![[0., 0.], [1., 0.], [0., 1.]]))].into(),
            ..Default::default()
        });
        s.instances.push(Instances {
            prototype: 0,
            transforms: F32s(vec![IDENTITY, IDENTITY]),
            ids: vec![8, 9],
            names: vec!["a".into(), "b".into()],
        });
        s.materials.push(Material {
            shader: None,
            id: "m0".into(),
            name: "Default".into(),
            materialx: Some("materials/m0.mtlx".into()),
            materialx_text: Some("<materialx/>".into()),
            network: Some(serde_json::json!({"nodes": [], "graphs": [], "terminal": "surface"})),
            network_notes: vec!["bump heights".into()],
            light_links: None,
            openpbr: [
                ("base_weight".into(), Param::Number(1.0)),
                ("base_color".into(), Param::Colour([0.5, 0.25, 1.0])),
            ]
            .into(),
            approximate: false,
        });
        let dir = scratch_folder("ors-test").unwrap();
        write(&s, &dir).unwrap();
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join(SCENE_JSON)).unwrap()).unwrap();
        let tri = &json["meshes"][0]["triangles"];
        assert_eq!(tri["type"], "u32x3");
        assert_eq!(tri["count"], 1);
        for key in ["positions", "triangles", "smooth"] {
            assert_eq!(json["meshes"][0][key]["offset"].as_u64().unwrap() % 16, 0);
        }
        assert_eq!(json["instances"][0]["transforms"]["type"], "f32x12");
        assert_eq!(read(&dir).unwrap(), s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn material_light_links_round_trip_and_stay_absent_without_a_rule() {
        let mut material = Material::default();
        let plain = serde_json::to_value(&material).unwrap();
        assert!(plain.get("light_links").is_none());
        assert_eq!(serde_json::from_value::<Material>(plain).unwrap(), material);

        material.light_links = Some(LightLinks {
            mode: "include".into(),
            items: vec![12, 47],
        });
        let linked = serde_json::to_value(&material).unwrap();
        assert_eq!(
            linked["light_links"],
            serde_json::json!({"mode": "include", "items": [12, 47]})
        );
        assert_eq!(
            serde_json::from_value::<Material>(linked).unwrap(),
            material
        );
    }

    #[test]
    fn readers_ignore_unknown_keys_and_refuse_other_files() {
        let dir = scratch_folder("ors-test").unwrap();
        write(&Snapshot::default(), &dir).unwrap();
        let mut json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join(SCENE_JSON)).unwrap()).unwrap();
        json["a_later_key"] = serde_json::json!({"x": 1});
        json["camera"]["a_later_camera_key"] = serde_json::json!(true);
        std::fs::write(dir.join(SCENE_JSON), json.to_string()).unwrap();
        assert!(read(&dir).is_ok());
        json["format"] = "something-else".into();
        std::fs::write(dir.join(SCENE_JSON), json.to_string()).unwrap();
        assert!(read(&dir).unwrap_err().contains("isn't a render snapshot"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fingerprints_follow_the_file() {
        let dir = scratch_folder("ors-test").unwrap();
        let f = dir.join("a.png");
        assert_eq!(fingerprint(&f), "missing");
        std::fs::write(&f, b"one").unwrap();
        let first = fingerprint(&f);
        assert!(first.starts_with("3-"), "{first}");
        std::fs::write(&f, b"three").unwrap();
        assert_ne!(fingerprint(&f), first);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
