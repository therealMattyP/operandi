//! Render snapshots ("ORS", `operandi_core::render_snapshot`) from the
//! data the Cycles hand-off already computes (KIT-2: one evaluated scene).
//!
//! Geometry comes from the same `RenderMesh`es Cycles gets
//! (`scene_meshes`: deformers, Mesh Stack, Replicators and subdivision at
//! render level already applied), the camera from the same `View`, the
//! world from the same `EnvironmentLayer`s and the materials from the
//! same `Principled` surfaces the Cycles shaders are compiled from (each
//! also written as its MaterialX document). Lights are given in
//! Operandi's own terms and units, read from the same evaluated light
//! items `scene_lights` reads, rather than in Cycles' converted ones; core
//! describes them (`render_snapshot::lights`) so the kit query
//! `operandi.scene.snapshot` gives the same values.
//!
//! The one thing done here that Cycles does itself is displacement
//! (snapshot_displacement.rs): the renderers get triangles already moved.
//!
//! This is the adapter route of the renderer-kits spec ("One source of
//! truth"): nothing here evaluates the scene a second time.
use super::geometry_share::ShapeHashes;
use super::snapshot_bake::{Surfaces, Unbaked};
use super::snapshot_displacement::{self, Displacement};
use super::{
    EnvironmentLayer, EnvironmentTextureSource, RenderMesh, Settings, View, mix_of_code,
    snapshot_network,
};
use glam::{DMat3, DMat4};
use operandi_core::render_snapshot::{
    self as ors, F32s, ImageFile, ImageRead, Instances, Material, Mesh, Param, Snapshot, U32s,
    WorldLayer, WorldTexture, absolute, frame_rows,
};
use operandi_core::scene::Scene;
use operandi_core::shader_eval::{Expr, ImageLookup, Input, Mix, NodeUse, Principled};
use operandi_core::sky_placement::SkyReading;
use operandi_core::texture_locator::Tiling;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Everything of a snapshot that reads the scene, made on the calling
/// thread; [`finish`] adds the geometry (which only reads the meshes) on
/// the render thread.
#[derive(Clone, Debug)]
pub struct Prepared {
    pub snapshot: Snapshot,
    /// Per mesh: its index into `snapshot.materials`.
    mesh_material: Vec<usize>,
    /// Mesh index to the light it glows for (cylinder and mesh lights).
    light_of_mesh: Vec<Option<usize>>,
    displacement: Option<Displacement>,
    /// Materials whose network needs pictures nobody made yet.
    unbaked: Option<Unbaked>,
}

impl Prepared {
    /// Whether [`finish`] may take a while to bake pictures.
    pub(super) fn needs_baking(&self) -> bool {
        self.unbaked.is_some()
    }

    /// For a live view, whose camera moves without a new snapshot.
    fn for_live_view(mut self) -> Self {
        if let Some(d) = &mut self.displacement {
            d.for_live_view();
        }
        self
    }
}

/// The snapshot of `scene` (evaluated) as `meshes` and `settings` render
/// it, asking the renderer for `outputs` (`combined` first).
pub fn snapshot(
    scene: &Scene,
    meshes: &[RenderMesh],
    settings: &Settings,
    outputs: &[String],
) -> Snapshot {
    finish(prepare(scene, meshes, settings, outputs), meshes)
}

/// The scene-reading part of [`snapshot`].
pub fn prepare(
    scene: &Scene,
    meshes: &[RenderMesh],
    settings: &Settings,
    outputs: &[String],
) -> Prepared {
    prepare_for_renderer(scene, meshes, settings, outputs, false)
}

/// Select by the receiving renderer. A viewport may have a different renderer from the scene.
pub fn prepare_for_renderer(
    scene: &Scene,
    meshes: &[RenderMesh],
    settings: &Settings,
    outputs: &[String],
    renderer_displacement: bool,
) -> Prepared {
    let mut s = Snapshot {
        frame: scene.time.current_frame(),
        time: scene.time.current.seconds(),
        ..Default::default()
    };
    s.render = render_section(scene, settings, outputs);
    s.camera = camera(scene, &settings.view);
    let mut images = Images::default();
    s.world = ors::World {
        layers: settings
            .world
            .iter()
            .map(|w| world_layer(w, &mut images))
            .collect(),
        dome_radiance: settings.dome,
    };
    s.lights = ors::lights(scene, &mut s.notes);
    // Materials: one per distinct surface, the clay first when used.
    let Surfaces {
        surfaces,
        of_mesh: mesh_material,
    } = Surfaces::of(meshes);
    let mut to_bake = Vec::new();
    for (k, surface) in surfaces.iter().enumerate() {
        let p = &surface.principled;
        let name = meshes
            .iter()
            .zip(&mesh_material)
            .find(|(_, m)| **m == k)
            .map_or_else(String::new, |(m, _)| m.material_name.clone());
        s.materials
            .push(material(scene, k, &name, p.as_deref(), &mut images));
        to_bake.extend(surface.to_bake(k, meshes));
    }
    // Glowing surfaces of cylinder and mesh lights.
    let light_of_mesh = meshes
        .iter()
        .map(|m| {
            s.lights
                .iter()
                .position(|l| l.id == m.item_id && matches!(l.kind.as_str(), "cylinder" | "mesh"))
        })
        .collect();
    s.images = images.files(scene);
    if meshes.iter().any(crate::strand_export::is_strands) {
        s.notes
            .push("Hair is left out: only Cycles draws strands".to_string());
    }
    s.render.renderer_displacement = renderer_displacement;
    let displacement =
        (!renderer_displacement).then(|| Displacement::new(scene, meshes, settings, &mut s.notes));
    Prepared {
        displacement,
        snapshot: s,
        mesh_material,
        light_of_mesh,
        unbaked: Unbaked::new(scene, to_bake),
    }
}

/// Adds the meshes (and instances where the hand-off repeated one mesh
/// under several transforms) to a prepared snapshot, and bakes the pictures
/// its materials still need.
pub fn finish(mut prepared: Prepared, meshes: &[RenderMesh]) -> Snapshot {
    if let Some(unbaked) = prepared.unbaked.take() {
        unbaked.bake_into(&mut prepared.snapshot);
    }
    finish_geometry(prepared, meshes)
}

/// [`finish`] with the materials as they are.
fn finish_geometry(prepared: Prepared, meshes: &[RenderMesh]) -> Snapshot {
    let Prepared {
        mut snapshot,
        mesh_material,
        light_of_mesh,
        displacement,
        unbaked: _,
    } = prepared;
    // Replicator copies come from the hand-off as clones of their
    // prototype's mesh with their own transform: send each such
    // geometry once and the copies as instances of it.
    let mut first_of: std::collections::HashMap<u64, Vec<usize>> = Default::default();
    let mut instances: BTreeMap<usize, Instances> = BTreeMap::new();
    let mut object_ids: BTreeMap<u64, u32> = BTreeMap::new();
    // Per snapshot mesh: the hand-off mesh it came from.
    let mut sources: Vec<usize> = Vec::new();
    let mut shapes = ShapeHashes::default();
    for (n, m) in meshes.iter().enumerate() {
        // The hand-off can't carry curves yet (`prepare` notes it).
        if crate::strand_export::is_strands(m) {
            continue;
        }
        let material = mesh_material[n];
        let key = geometry_key(m, material, &mut shapes);
        let copied = m.transform.is_some() && snapshot_displacement::copies_alike(m);
        if copied
            && let Some(&proto) = first_of.get(&key).and_then(|candidates| {
                candidates
                    .iter()
                    .find(|&&p| same_geometry(&meshes[sources[p]], m))
            })
        {
            let entry = instances.entry(proto).or_insert_with(|| Instances {
                prototype: proto,
                ..Default::default()
            });
            entry
                .transforms
                .0
                .push(m.transform.unwrap_or(ors::IDENTITY));
            entry.ids.push(m.item_id);
            entry.names.push(m.name.clone());
            continue;
        }
        let next = object_ids.len() as u32 + 1;
        let object_id = *object_ids.entry(m.item_id).or_insert(next);
        let index = snapshot.meshes.len();
        snapshot.meshes.push(mesh(m, material, object_id));
        sources.push(n);
        if copied {
            first_of.entry(key).or_default().push(index);
        }
        if let Some(light) = light_of_mesh[n]
            && snapshot.lights[light].mesh.is_none()
        {
            snapshot.lights[light].mesh = Some(index);
        }
    }
    if let Some(d) = displacement {
        displace(&d, &mut snapshot, meshes, &sources, &instances);
    }
    snapshot.instances = instances.into_values().collect();
    snapshot
}

/// Swaps in the displaced triangles of the snapshot's meshes whose surface
/// moves. `sources`: the hand-off mesh each came from.
fn displace(
    displacement: &Displacement,
    snapshot: &mut Snapshot,
    meshes: &[RenderMesh],
    sources: &[usize],
    instances: &BTreeMap<usize, Instances>,
) {
    let placed: Vec<(&RenderMesh, Vec<DMat4>)> = sources
        .iter()
        .enumerate()
        .map(|(k, &n)| {
            let own = meshes[n].transform.unwrap_or(ors::IDENTITY);
            let copies = instances.get(&k).map_or(&[][..], |i| &i.transforms.0);
            let places = std::iter::once(&own).chain(copies).map(matrix);
            (&meshes[n], places.collect())
        })
        .collect();
    for (k, moved) in displacement.apply(&placed, &mut snapshot.notes) {
        let (material, object_id) = (snapshot.meshes[k].material, snapshot.meshes[k].object_id);
        snapshot.meshes[k] = mesh(&moved, material, object_id);
    }
}

/// A row-major 3x4 matrix as the 4x4 it stands for.
fn matrix(rows: &[f32; 12]) -> DMat4 {
    let r = rows.map(f64::from);
    DMat4::from_cols_array(&[
        r[0], r[4], r[8], 0., r[1], r[5], r[9], 0., r[2], r[6], r[10], 0., r[3], r[7], r[11], 1.,
    ])
}

pub(super) fn same_surface(a: &Option<Arc<Principled>>, b: &Option<Arc<Principled>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
        _ => false,
    }
}

/// A hash of what makes two pieces the same geometry (not where they are).
fn geometry_key<'a>(m: &'a RenderMesh, material: usize, shapes: &mut ShapeHashes<'a>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    material.hash(&mut h);
    shapes.of(m).hash(&mut h);
    m.uvs.len().hash(&mut h);
    m.light_set.hash(&mut h);
    h.finish()
}

pub(super) fn same_geometry(a: &RenderMesh, b: &RenderMesh) -> bool {
    a.positions == b.positions
        && a.triangles == b.triangles
        && a.uvs == b.uvs
        && a.normals == b.normals
        && a.attributes == b.attributes
        && a.smooth == b.smooth
        && a.light_set == b.light_set
        && same_surface(&a.principled, &b.principled)
}

fn mesh(m: &RenderMesh, material: usize, object_id: u32) -> Mesh {
    let corners = m.triangles.len() * 3;
    let mut uvs = BTreeMap::new();
    if m.uvs.len() == corners && corners > 0 {
        let name = m
            .shader
            .as_ref()
            .and_then(|s| s.uv_map.clone())
            .unwrap_or_else(|| "default".into());
        uvs.insert(name, F32s(m.uvs.to_owned_value()));
    }
    let mut attributes = BTreeMap::new();
    if let Some(names) = m.shader.as_ref().map(|s| &s.attributes)
        && !names.is_empty()
        && m.attributes.len() == corners * names.len()
    {
        for (k, name) in names.iter().enumerate() {
            let values = m
                .attributes
                .iter()
                .skip(k)
                .step_by(names.len())
                .copied()
                .collect();
            attributes.insert(name.clone(), F32s(values));
        }
    }
    let shader = m.shader.as_ref();
    Mesh {
        id: m.item_id,
        name: m.name.clone(),
        material,
        transform: m.transform.unwrap_or(ors::IDENTITY),
        positions: F32s(m.positions.to_owned_value()),
        triangles: U32s(m.triangles.to_owned_value()),
        corner_normals: (m.normals.len() == corners && corners > 0)
            .then(|| F32s(m.normals.to_owned_value())),
        uvs,
        attributes,
        smooth: U32s(m.smooth.iter().map(|&s| [u32::from(s)]).collect()),
        visibility: ors::MeshVisibility {
            camera: shader.is_none_or(|s| s.visible_to_camera),
            diffuse: shader.is_none_or(|s| s.visible_to_diffuse),
            glossy: shader.is_none_or(|s| s.visible_to_glossy),
            transmission: shader.is_none_or(|s| s.visible_to_transmission),
            shadow: shader.is_none_or(|s| s.cast_shadows),
        },
        light_set: m.light_set,
        object_id,
        segment_color: m.segment_color,
    }
}

fn render_section(scene: &Scene, settings: &Settings, outputs: &[String]) -> ors::RenderSection {
    let r = &scene.render;
    let mut names = vec!["combined".to_owned()];
    for o in outputs {
        if !names.contains(o) {
            names.push(o.clone());
        }
    }
    ors::RenderSection {
        renderer_displacement: false,
        width: settings.width,
        height: settings.height,
        pixel_aspect: 1.0,
        region: settings.region.map(|g| [g.x, g.y, g.width, g.height]),
        samples: settings.samples,
        colour_space: ors::WORKING_SPACE.into(),
        outputs: names,
        transparent_film: settings.transparent,
        time_limit_seconds: f64::from(settings.time_limit),
        // No motion blur in Operandi's renders yet.
        motion_blur: None,
        ray_depths: ors::RayDepths {
            diffuse: settings.rays.depths[0],
            glossy: settings.rays.depths[1],
            transmission: settings.rays.depths[2],
            volume: settings.rays.depths[2],
            total: settings.rays.max_bounces,
        },
        denoise: settings.denoise,
        adaptive_threshold: f64::from(settings.adaptive_threshold),
        max_radiance: r.max_radiance,
        renderer_settings: operandi_core::kit_render::sent_settings(r),
    }
}

fn camera(scene: &Scene, view: &View) -> ors::Camera {
    let item = scene
        .render_camera()
        .and_then(|id| scene.items.iter().find(|i| i.id == id))
        // The view is the render camera's when their places agree.
        .filter(|i| {
            operandi_core::camera_light::item_frame(scene, i.id)
                .is_some_and(|f| f.position.distance(view.position) < 1e-6)
        });
    let projection = match (view.orthographic, view.panorama) {
        (Some(_), _) => "orthographic",
        (None, Some(p)) if p.cylindrical => "cylindrical",
        (None, Some(_)) => "spherical",
        (None, None) => "perspective",
    };
    let settings_camera = item.and_then(|i| i.camera.as_ref());
    ors::Camera {
        id: item.map(|i| i.id),
        name: item.map_or_else(|| "Viewport camera".into(), |i| i.name.clone()),
        transform: frame_rows(view.position, view.right, view.up, view.forward),
        projection: projection.into(),
        fov_degrees: (projection == "perspective")
            .then(|| (2.0 * view.half_height_tan.atan()).to_degrees()),
        ortho_height: view.orthographic.map(|h| 2.0 * h),
        film_shift: view.shift,
        clip: [view.clip.0, view.clip.1],
        dof: view.dof.map(|d| {
            let f_stop = settings_camera.map_or(0.0, |c| c.dof.f_stop);
            ors::Dof {
                focus_distance: d.focus_distance,
                f_stop,
                aperture_radius: d.aperture_radius,
                blades: d.blades,
                rotation_degrees: d.blades_rotation.to_degrees(),
            }
        }),
        // Millimetres; Operandi keeps them in metres.
        focal_length_mm: settings_camera.map(|c| c.focal_length * 1000.0),
        film_width_mm: settings_camera.map(|c| c.film_width * 1000.0),
        panorama_centred: view.panorama.is_some_and(|p| p.vr),
    }
}

fn world_layer(w: &EnvironmentLayer, images: &mut Images) -> WorldLayer {
    use operandi_core::environment::EnvironmentType as T;
    let m = &w.material;
    let kind = match (m.kind, &w.sky) {
        (_, Some(_)) => "sky",
        (T::Constant, _) => "constant",
        (T::TwoColor, _) => "gradient2",
        (T::FourColor | T::Physical, _) => "gradient4",
        (T::Overcast, _) => "overcast",
    };
    let c = |v: [f64; 3]| v.map(|x| x as f32);
    WorldLayer {
        kind: kind.into(),
        intensity: w.intensity,
        colours: vec![c(m.zenith), c(m.sky), c(m.ground), c(m.nadir)],
        exponents: Some([m.sky_exponent as f32, m.ground_exponent as f32]),
        sky: w.sky.as_ref().map(|s| ors::Sky {
            toward_sun: s.toward_sun.as_vec3().to_array(),
            sun_size: s.sun_size,
            ground_albedo: s.ground_albedo,
            aerosol: s.aerosol,
        }),
        visibility: w.visible,
        opacity: w.material_opacity,
        textures: w
            .layers
            .iter()
            .map(|t| {
                let (kind, image, colour) = match &t.source {
                    EnvironmentTextureSource::Constant(c) => ("constant", None, Some(*c)),
                    EnvironmentTextureSource::Image(path) => {
                        let path = absolute(path);
                        images.add(&path);
                        ("image", Some(path), None)
                    }
                };
                WorldTexture {
                    kind: kind.into(),
                    image,
                    colour,
                    projection: match t.reading {
                        SkyReading::LatLong => "latlong",
                        SkyReading::MirrorBall => "mirror_ball",
                        SkyReading::AngularMap => "angular_map",
                    }
                    .into(),
                    to_image: mat3_rows(t.to_image),
                    opacity: t.opacity,
                    blend: format!("{:?}", mix_of_code(t.mix)).to_lowercase(),
                    invert: t.invert,
                }
            })
            .collect(),
    }
}

fn mat3_rows(m: DMat3) -> [f32; 9] {
    let mut out = [0f32; 9];
    for r in 0..3 {
        let row = m.row(r);
        out[r * 3..r * 3 + 3].copy_from_slice(&row.as_vec3().to_array());
    }
    out
}

/// Every image path a snapshot names, once each.
#[derive(Default)]
struct Images(Vec<String>);
impl Images {
    fn add(&mut self, path: &str) {
        if !path.is_empty() && !self.0.iter().any(|p| p == path) {
            self.0.push(path.to_owned());
        }
    }
    fn files(&self, scene: &Scene) -> Vec<ImageFile> {
        self.0
            .iter()
            .map(|p| {
                let (w, h) = scene
                    .images
                    .iter()
                    .find(|i| absolute(&i.path) == *p)
                    .map_or((0, 0), |i| (i.width, i.height));
                ImageFile::of(p, w, h)
            })
            .collect()
    }
}

/// The OpenPBR parameter each principled input fills, and a factor from
/// Operandi's number to OpenPBR's (Specular IOR Level 0.5 is weight 1).
fn openpbr_name(input: Input) -> (&'static str, f64) {
    use Input::*;
    match input {
        BaseColor => ("base_color", 1.0),
        Metallic => ("base_metalness", 1.0),
        Roughness => ("specular_roughness", 1.0),
        Ior => ("specular_ior", 1.0),
        Alpha => ("geometry_opacity", 1.0),
        DiffuseRoughness => ("base_diffuse_roughness", 1.0),
        SubsurfaceWeight => ("subsurface_weight", 1.0),
        SubsurfaceRadius => ("subsurface_radius_scale", 1.0),
        SubsurfaceScale => ("subsurface_radius", 1.0),
        SpecularIorLevel => ("specular_weight", 2.0),
        SpecularTint => ("specular_color", 1.0),
        Anisotropic => ("specular_roughness_anisotropy", 1.0),
        TransmissionWeight => ("transmission_weight", 1.0),
        SheenWeight => ("fuzz_weight", 1.0),
        CoatWeight => ("coat_weight", 1.0),
        CoatRoughness => ("coat_roughness", 1.0),
        EmissionColor => ("emission_color", 1.0),
        // Radiance in W/sr/m² per unit colour, Cycles' Emission Strength;
        // not OpenPBR's nits.
        EmissionStrength => ("emission_strength", 1.0),
        SubsurfaceAnisotropy => ("subsurface_scatter_anisotropy", 1.0),
        CoatTint => ("coat_color", 1.0),
        CoatIor => ("coat_ior", 1.0),
        SheenTint => ("fuzz_color", 1.0),
        SheenRoughness => ("fuzz_roughness", 1.0),
        ThinFilmThickness => ("thin_film_thickness", 1.0),
        ThinFilmIor => ("thin_film_ior", 1.0),
        DispersionScale => ("transmission_dispersion_scale", 1.0),
        DispersionAbbe => ("transmission_dispersion_abbe_number", 1.0),
    }
}

fn material(
    scene: &Scene,
    k: usize,
    name: &str,
    p: Option<&Principled>,
    images: &mut Images,
) -> Material {
    let id = format!("m{k}");
    let Some(p) = p else {
        // The studio clay Cycles renders untouched polygons with.
        return Material {
            id,
            name: if name.is_empty() {
                "Clay".into()
            } else {
                name.into()
            },
            materialx: None,
            openpbr: [
                ("base_weight".to_owned(), Param::Number(1.0)),
                ("base_color".to_owned(), Param::Colour([0.8; 3])),
                ("specular_roughness".to_owned(), Param::Number(0.5)),
            ]
            .into(),
            approximate: false,
            network: None,
            network_notes: Vec::new(),
            light_links: None,
            shader: None,
            materialx_text: None,
        };
    };
    // Every image the surface reads is listed, flat form or not, so a
    // renderer can load (and cache) them all up front.
    let mut ids = Vec::new();
    for (_, expr) in &p.inputs {
        expr.images(&mut ids);
    }
    for expr in [&p.bump, &p.normal_map, &p.displacement]
        .into_iter()
        .flatten()
    {
        expr.images(&mut ids);
    }
    for id in ids {
        if let Some(i) = scene.images.iter().find(|i| i.id == id) {
            images.add(&absolute(&i.path));
        }
    }
    let mut approximate = false;
    let mut openpbr = BTreeMap::new();
    openpbr.insert("base_weight".to_owned(), Param::Number(1.0));
    for (input, expr) in &p.inputs {
        let (key, factor) = openpbr_name(*input);
        let colour = input.is_colour();
        let space = if colour { "srgb" } else { "raw" };
        let (value, exact) = flatten(expr, colour, factor, space, scene, images);
        approximate |= !exact;
        openpbr.insert(key.to_owned(), value);
    }
    if let Some(s) = &p.see_through {
        let (amount, exact_a) = flatten(&s.amount, false, 1.0, "raw", scene, images);
        let (tint, exact_c) = flatten(&s.color, true, 1.0, "srgb", scene, images);
        approximate |= !(exact_a && exact_c);
        match s.kind {
            operandi_core::shader_eval::SeeThroughKind::Glass => {
                openpbr.insert("transmission_weight".into(), amount);
                openpbr.insert("transmission_color".into(), tint);
            }
            // A see-through part that doesn't bend light: opacity.
            operandi_core::shader_eval::SeeThroughKind::Transparent => {
                let opacity = match amount {
                    Param::Number(a) => Param::Number(1.0 - a),
                    Param::Image(mut read) => {
                        read.invert = true;
                        Param::Image(read)
                    }
                    other => other,
                };
                openpbr.insert("geometry_opacity".into(), opacity);
            }
        }
    }
    if p.thin_walled {
        openpbr.insert("geometry_thin_walled".into(), Param::Flag(true));
    }
    if let Some(e) = &p.normal_map {
        let (value, exact) = flatten(e, true, 1.0, "raw", scene, images);
        approximate |= !exact;
        openpbr.insert("geometry_normal".into(), value);
    }
    let shader = kit_shader(p, scene, images, &mut openpbr, &mut approximate);
    // Bump and Node Materials have no exact flat form; a
    // MaterialX graph's simple inputs (constants, image reads) still give
    // the nearest one.
    // Displacement is in the triangles (snapshot_displacement.rs), but for
    // what only a renderer can work out.
    approximate |= p.bump.is_some()
        || p.node.is_some()
        || p.displacement
            .as_ref()
            .is_some_and(operandi_core::displaced_mesh::needs_a_renderer);
    if let Some(node) = &p.node {
        node_flat(scene, node, images, &mut openpbr);
    }
    let mx_name = if name.is_empty() {
        id.clone()
    } else {
        name.to_owned()
    };
    // The whole material for renderers that take MaterialX's standard
    // nodes; the flat form above stays for the rest, and as the fallback.
    let (network, network_notes) = match snapshot_network::standard(scene, p, &mx_name) {
        Ok(s) => {
            for path in &s.pictures {
                images.add(path);
            }
            (Some(s.network), s.left_out)
        }
        Err(why) => (None, vec![why]),
    };
    Material {
        materialx: Some(format!("{}/{id}.mtlx", ors::MATERIALS_DIR)),
        materialx_text: Some(operandi_core::materialx::tree::write(p, scene, &mx_name)),
        id,
        name: mx_name,
        light_links: super::ShaderLightRule::of(&p.shader, scene)
            .link
            .map(|(mode, items)| {
                use operandi_core::camera_light::LinkMode;
                ors::LightLinks {
                    mode: match mode {
                        LinkMode::Include => "include",
                        LinkMode::Exclude => "exclude",
                    }
                    .into(),
                    items,
                }
            }),
        shader,
        openpbr,
        approximate,
        network,
        network_notes,
    }
}

/// The kit's Shading Model on `p`, for its renderer: its values here, and in
/// `openpbr` every OpenPBR input as the Material sets it. One mixed with
/// another Material leaves the form of the blend.
fn kit_shader(
    p: &Principled,
    scene: &Scene,
    images: &mut Images,
    openpbr: &mut BTreeMap<String, Param>,
    approximate: &mut bool,
) -> Option<ors::KitShader> {
    let k = p.kit.as_ref()?;
    let kind = operandi_core::kits::kit_materials::kind(&k.kind)?;
    kind.renderer.as_ref()?;
    if !k.mixed {
        // The see-through part of index 1 is opacity in the Principled form;
        // OpenPBR transmits through it.
        if let Some((_, alpha)) = p.inputs.iter().find(|(i, _)| *i == Input::Alpha) {
            let (value, _) = flatten(alpha, false, 1.0, "raw", scene, images);
            openpbr.insert("geometry_opacity".into(), value);
        }
        for (param, expr) in &k.inputs {
            let colour = param.kind() == operandi_core::openpbr::Kind::Color3;
            let space = if colour { "srgb" } else { "raw" };
            let (value, exact) = flatten(expr, colour, 1.0, space, scene, images);
            *approximate |= !exact;
            openpbr.insert(param.name().to_owned(), value);
        }
    }
    Some(ors::KitShader {
        version: k.version,
        values: kind.values_of(&k.values),
        kind: k.kind.clone(),
        mixed: k.mixed,
    })
}

/// A Node Material's flat form, read from its MaterialX graph as far as
/// simple chains go (`materialx::import::surface_partial`): the graph's
/// constants and image reads replace the values of the layers under it,
/// which a graph covering the surface hides. Without it a material made
/// of a graph (as USD files from Reality Composer and other MaterialX
/// tools import) is a plain grey to a renderer that takes the flat form.
/// A graph that isn't MaterialX, or covers nothing, leaves them.
fn node_flat(
    scene: &Scene,
    node: &NodeUse,
    images: &mut Images,
    openpbr: &mut BTreeMap<String, Param>,
) {
    use operandi_core::materialx::import::{Src, surface_partial};
    use operandi_core::openpbr::{Kind, STRENGTH_PER_NIT, Value};
    if node
        .coverage
        .constant()
        .is_some_and(|c| c.iter().all(|v| *v <= 0.0))
    {
        return;
    }
    let Some(graph) = scene
        .shader_tree
        .node_graphs
        .get(node.graph)
        .and_then(|g| g.materialx.as_ref())
    else {
        return;
    };
    let Ok(doc) = graph.document() else { return };
    let folder = std::path::Path::new(&graph.folder);
    let Ok((_, surface)) = surface_partial(&doc, Some(&graph.material), folder) else {
        return;
    };
    for (p, v) in &surface.values.0 {
        let (key, value) = match (p.name(), v) {
            // OpenPBR's luminance in nits; the snapshot's strength is
            // Cycles' radiance per unit colour.
            ("emission_luminance", Value::Float(f)) => {
                ("emission_strength", Param::Number(f * STRENGTH_PER_NIT))
            }
            (key, Value::Float(f)) => (key, Param::Number(*f)),
            (key, Value::Color(c)) => (key, Param::Colour(*c)),
            _ => continue,
        };
        openpbr.insert(key.to_owned(), value);
    }
    for (p, src) in &surface.images {
        let Src::Layers { under, layers } = src else {
            continue;
        };
        // The bottom picture; pictures multiplied over it (occlusion)
        // have no flat form.
        let Some((img, _, _)) = layers.first() else {
            continue;
        };
        if img.invert || img.flip.iter().chain(&img.negate).any(|f| *f) {
            continue;
        }
        let colour = p.kind() == Kind::Color3;
        let key = match (p.name(), img.normal) {
            ("geometry_normal", Some(_)) => "geometry_normal",
            ("geometry_normal", None) | ("emission_luminance", _) => continue,
            (key, _) => key,
        };
        let normal = key == "geometry_normal";
        let space = match img.colorspace.as_deref() {
            _ if normal => "raw",
            Some(s) if operandi_core::materialx::colour::is_srgb_encoded(s) => "srgb",
            Some(_) if colour => "linear",
            Some(_) => "raw",
            None if colour => "srgb",
            None => "raw",
        };
        let channel = match img.channel {
            Some(k) => ["r", "g", "b", "alpha"][usize::from(k).min(3)],
            None if colour || normal => "rgb",
            None => "r",
        };
        let path = absolute(&img.file.to_string_lossy());
        images.add(&path);
        openpbr.insert(
            key.to_owned(),
            Param::Image(Box::new(ImageRead {
                image: path,
                uv: img.uv_map.clone(),
                transform: [img.repeat[0], img.repeat[1], img.rotate],
                offset: moved(img.offset),
                colour_space: space.into(),
                channel: channel.into(),
                wrap: "repeat".into(),
                scale: (img.scale != 1.0 && !normal).then_some([img.scale; 3]),
                under: under
                    .as_ref()
                    .map(|c| [0, 1, 2].map(|k| c.get(k).or(c.first()).copied().unwrap_or(0.0))),
                invert: false,
            })),
        );
    }
}

/// An expression as a flat parameter: a number or colour when it is
/// constant, an image read when it is one image through the mesh UVs, else
/// the nearest value (`false`: approximate).
fn flatten(
    e: &Expr,
    colour: bool,
    factor: f64,
    space: &str,
    scene: &Scene,
    images: &mut Images,
) -> (Param, bool) {
    let constant = |c: [f64; 3]| {
        let c = c.map(|v| v * factor);
        if colour {
            Param::Colour(c)
        } else {
            Param::Number(c[0])
        }
    };
    if let Some(c) = e.constant() {
        return (constant(c), true);
    }
    // An image layer over the surface's colour: the image blended over a
    // constant by its own alpha. A data map layer (metalness, roughness)
    // reads one channel of its picture, blended by that picture's alpha.
    let mut under = None;
    let e = match e {
        Expr::Mix {
            mode: Mix::Blend,
            fac,
            a,
            b,
        } => match (fac.as_ref(), a.constant()) {
            (Expr::ImageAlpha(fl), Some(c)) if picture_of(b) == Some(&**fl) => {
                under = Some(c.map(|v| v * factor));
                b.as_ref()
            }
            _ => e,
        },
        _ => e,
    };
    let rgb = |k: u8| ["r", "g", "b"][usize::from(k).min(2)];
    let (lookup, channel) = match e {
        Expr::ImageColor(l) => (Some(l), if colour { "rgb" } else { "luma" }),
        Expr::ImageAlpha(l) => (Some(l), "alpha"),
        Expr::Luma(inner) => match inner.as_ref() {
            Expr::ImageColor(l) => (Some(l), "luma"),
            // One channel is already a grey: its luminance is itself.
            Expr::Channel(c, k) => match c.as_ref() {
                Expr::ImageColor(l) => (Some(l), rgb(*k)),
                _ => (None, ""),
            },
            _ => (None, ""),
        },
        Expr::Channel(inner, k) => match inner.as_ref() {
            Expr::ImageColor(l) => (Some(l), rgb(*k)),
            _ => (None, ""),
        },
        _ => (None, ""),
    };
    if let Some(l) = lookup
        && let Some((uv, transform, offset)) = mesh_uv(&l.vector)
        && let Some(image) = scene.images.iter().find(|i| i.id == l.image)
    {
        let path = absolute(&image.path);
        images.add(&path);
        let wrap = match l.extension {
            Tiling::Repeat => "repeat",
            Tiling::Mirror => "mirror",
            Tiling::Edge => "extend",
            Tiling::Reset => "clip",
        };
        return (
            Param::Image(Box::new(ImageRead {
                image: path,
                uv,
                transform,
                offset: moved(offset),
                colour_space: space.into(),
                channel: channel.into(),
                wrap: wrap.into(),
                scale: (factor != 1.0).then_some([factor; 3]),
                under,
                invert: false,
            })),
            true,
        );
    }
    // A layer that changes the one below it rather than covering it (an
    // ambient occlusion map multiplied over the colour, as imported USD
    // materials have) has no flat form: the image read below is nearer
    // than a grey.
    if let Expr::Mix { mode, a, .. } = e
        && *mode != Mix::Blend
        && let (below @ Param::Image(_), _) = flatten(a, colour, factor, space, scene, images)
    {
        return (below, false);
    }
    // The nearest a flat value can give: images read as mid grey.
    let v = e.eval(&|_, _| [0.5, 0.5, 0.5, 1.0]);
    (constant(v), false)
}

/// `offset` as an image read carries it: nothing when it is none.
fn moved(offset: [f64; 2]) -> Option<[f64; 2]> {
    (offset != [0.0; 2]).then_some(offset)
}

/// The picture an image read (whole, one channel, or its luminance)
/// looks up.
fn picture_of(e: &Expr) -> Option<&ImageLookup> {
    match e {
        Expr::ImageColor(l) => Some(l),
        Expr::Channel(inner, _) | Expr::Luma(inner) => picture_of(inner),
        _ => None,
    }
}

/// The UV set, (repeat u, repeat v, rotation) and offset of a plain mesh-UV
/// lookup vector. A second repeat after the turn has no flat form.
fn mesh_uv(v: &Expr) -> Option<(Option<String>, [f64; 3], [f64; 2])> {
    let read = v.uv_read().filter(|r| r.stretch == [1.0; 2])?;
    let transform = [read.repeat[0], read.repeat[1], read.rotation];
    Some((read.map, transform, read.offset))
}

/// The builder `operandi_core::render_snapshot::build` calls: the scene's
/// render camera at its render size, the scene's outputs that `request`'s
/// renderer makes.
pub fn build(scene: &Scene, request: &ors::Request) -> operandi_core::Result<Snapshot> {
    let id = scene
        .render_camera()
        .ok_or("A render snapshot needs a render camera in the scene")?;
    let [w, h] = render_size(scene, id);
    let view = super::camera_view(scene, id, f64::from(w) / f64::from(h.max(1)))
        .ok_or("The render camera can't render (check its settings)")?;
    let all = scene.shading_tree().render_outputs();
    let plan = super::kit_outputs::plan(&all, &request.outputs, &request.label);
    let meshes = super::scene_meshes(scene)?;
    let settings = super::final_settings(scene, w, h, view, &plan.outputs);
    let prepared = prepare_for_renderer(
        scene,
        &meshes,
        &settings,
        &plan.names,
        request.renderer_displacement,
    );
    let mut snapshot = finish(prepared, &meshes);
    snapshot.notes.extend(plan.notes);
    Ok(snapshot)
}

/// The snapshot a live view sends (Hydra step H4, `kit_live`): the scene
/// (evaluated) through `view` at `width` × `height`, only `combined`, from
/// the same meshes, lights, world and materials a final render reads
/// (KIT-2), with subdivision surfaces at their viewport level. A live
/// renderer gets its camera separately, every time it moves.
///
/// Pictures a material needs that aren't on disk are left out and given
/// back, to be baked where it holds nobody up (`live_snapshots`).
pub fn live(
    scene: &Scene,
    view: View,
    width: u32,
    height: u32,
) -> operandi_core::Result<(Snapshot, Option<Unbaked>)> {
    live_for_renderer(scene, view, width, height, false)
}

/// Build a viewport or Preview snapshot for the receiving kit.
pub fn live_for_renderer(
    scene: &Scene,
    view: View,
    width: u32,
    height: u32,
    renderer_displacement: bool,
) -> operandi_core::Result<(Snapshot, Option<Unbaked>)> {
    let picture = super::Picture {
        view,
        width,
        height,
    };
    let meshes = super::scene_meshes_for(scene, false, None, picture)?;
    let settings = super::final_settings(scene, width, height, view, &[]);
    let mut prepared = prepare_for_renderer(
        scene,
        &meshes,
        &settings,
        &["combined".to_owned()],
        renderer_displacement,
    )
    .for_live_view();
    let unbaked = prepared
        .unbaked
        .take()
        .and_then(|u| u.use_baked(&mut prepared.snapshot));
    Ok((finish_geometry(prepared, &meshes), unbaked))
}

/// A camera item's render size: its Resolution Override, else the Render
/// item's frame.
pub fn render_size(scene: &Scene, camera: u64) -> [u32; 2] {
    scene
        .item(camera)
        .and_then(|i| i.camera.as_ref())
        .map_or(scene.render.frame, |c| c.render_size(scene.render.frame))
}
