//! The same materials sent to every renderer: a layer or setting that
//! changes what Cycles is sent must change what Hydra (Storm, Arnold,
//! 3Delight) is sent too.
//!
//! Each case (`cases.rs`) is one scene in two versions that differ in one
//! thing: another picture, another pattern size, another value. Both go
//! through the real hand-offs, `scene_meshes` for Cycles and `snapshot` for
//! Hydra. For each part of the surface that differs between the versions
//! for Cycles, the matching part must:
//!
//! - differ for Hydra too,
//! - still vary over the surface if it does for Cycles, so a flat average
//!   doesn't count,
//! - read every picture Cycles reads.
//!
//! No renderer runs, so this needs neither Cycles nor OpenUSD and runs in
//! cloud CI. It finds what gets *lost*, not what looks different: a value
//! sent upside down passes here.
//!
//! What is missing on purpose or not built yet is in `known_missing.txt`.
//! That list only shrinks: fixing an entry fails the test until its line is
//! taken out.
use super::*;
use operandi_core::evaluate::Purpose;
use operandi_core::render_snapshot::{self as ors, Material as SentMaterial, Mesh as SentMesh};
use operandi_core::shader_eval::Input;
use operandi_core::{Editor, materialx::tree};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};

mod cases;
mod known;

/// One part of a surface as a renderer is sent it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Part {
    /// Differs when anything feeding this part differs.
    fingerprint: u64,
    /// Whether it can differ from one spot of the surface to the next.
    varies: bool,
    pictures: BTreeSet<String>,
}
impl Part {
    fn of(value: &impl std::fmt::Debug) -> Self {
        Part {
            fingerprint: fingerprint(value),
            ..Default::default()
        }
    }
    /// Takes in a part this one is computed from.
    fn feed(&mut self, from: &Part) {
        self.fingerprint = fingerprint(&(self.fingerprint, from.fingerprint));
        self.varies |= from.varies;
        self.pictures.extend(from.pictures.iter().cloned());
    }
}

fn fingerprint(value: &impl std::fmt::Debug) -> u64 {
    let mut h = DefaultHasher::new();
    format!("{value:?}").hash(&mut h);
    h.finish()
}

type Parts = BTreeMap<String, Part>;

/// What both renderers are sent for one scene.
struct Sent {
    cycles: Parts,
    hydra: Parts,
}

fn sent(e: &Editor) -> Sent {
    let scene = e.evaluated(Purpose::Final);
    let meshes = scene_meshes(&scene).unwrap();
    let view = View::perspective(DVec3::new(0., 1., 8.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4);
    let settings = final_settings(&scene, 16, 16, view, &[]);
    let s = snapshot::snapshot(&scene, &meshes, &settings, &["combined".into()]);
    let cycles = meshes[0].shader.as_ref().map(cycles_parts);
    let mesh = &s.meshes[0];
    Sent {
        cycles: cycles.unwrap_or_default(),
        hydra: hydra_parts(&s.materials[mesh.material], mesh),
    }
}

// ------------------------------------------------------------------ Cycles

/// The parts of a compiled Cycles shader, by the names `hydra_names` knows.
fn cycles_parts(s: &RenderShader) -> Parts {
    let ops = op_parts(s);
    let mut out = Parts::new();
    let mut node = |name: &str, op: i32| {
        if let Ok(op) = usize::try_from(op) {
            out.insert(name.into(), ops[op].clone());
        }
    };
    for (input, name) in tree::INPUTS {
        node(name, s.inputs[input as usize]);
    }
    node("bump", s.bump);
    node("normal_map", s.normal_map);
    node("displacement", s.displacement);
    node("see_through_amount", s.transparency_amount);
    node("see_through_color", s.transparency_color);
    node("see_through_ior", s.refraction_ior);
    node("see_through_roughness", s.refraction_roughness);
    if s.bump >= 0 || s.normal_map >= 0 {
        out.insert("coat_bump".into(), Part::of(&s.coat_bump));
    }
    if let Some(g) = &s.node_graph {
        out.insert("node_graph".into(), graph_part(g, &ops));
    }
    // Plain settings: there only when they do something, so a renderer
    // isn't asked for a fog the scene doesn't have.
    let visible = [
        s.visible_to_camera,
        s.visible_to_diffuse,
        s.visible_to_glossy,
        s.visible_to_transmission,
        s.cast_shadows,
    ];
    let settings = [
        ("visibility", Part::of(&visible), true),
        ("shadow_catcher", Part::of(&()), s.shadow_catcher),
        (
            "alpha_held_out",
            Part::of(&s.look.holdout),
            s.look.holdout != 0.,
        ),
        ("fog", Part::of(&s.look.fog), s.look.fog.is_some()),
        (
            "rounded_edge",
            Part::of(&s.rounded_edge),
            s.rounded_edge != 0.,
        ),
        ("absorption", Part::of(&s.absorption), s.absorption.1 != 0.),
        ("scatter", Part::of(&s.scatter), s.scatter.1 != 0.),
        ("thin_walled", Part::of(&()), s.thin_wall),
    ];
    for (name, part, on) in settings {
        if on {
            out.insert(name.into(), part);
        }
    }
    out
}

/// Each op with everything it reads; ops only read earlier ones.
fn op_parts(s: &RenderShader) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::with_capacity(s.ops.len());
    for o in &s.ops {
        let mut part = Part::of(&(o.op, o.mode, o.value, o.xform));
        let mut reads = vec![o.a, o.b, o.fac];
        let at = o.image as usize;
        match o.op {
            ShaderOp::IMAGE_COLOR | ShaderOp::IMAGE_ALPHA => {
                part.varies = true;
                part.pictures.insert(ors::absolute(&s.images[at]));
                // The test pictures are PNGs, whose colours Cycles reads as
                // sRGB when nothing says otherwise.
                let space = match s.image_raw[at] {
                    0 => 2,
                    said => said,
                };
                part.feed(&Part::of(&(
                    &s.images[at],
                    s.image_filters[at],
                    space,
                    s.image_extensions[at],
                )));
                reads.push(s.image_vectors[at]);
            }
            ShaderOp::RAMP_COLOR | ShaderOp::RAMP_ALPHA => {
                part.feed(&Part::of(&&s.ramps[at..at + o.mode as usize]));
            }
            ShaderOp::ATTRIBUTE_COLOR | ShaderOp::ATTRIBUTE_ALPHA => {
                part.varies = true;
                part.feed(&Part::of(&s.attributes[at]));
            }
            ShaderOp::NODE => {
                // `a` is a node of the graph here, not an op.
                reads.clear();
                part.feed(&Part::of(&(o.a, o.image)));
                if let Some(g) = &s.node_graph {
                    part.feed(&graph_part(g, &out));
                }
            }
            ShaderOp::OCCLUSION => {
                part.varies = true;
                part.feed(&Part::of(&o.image));
            }
            ShaderOp::LOCATOR
            | ShaderOp::UV
            | ShaderOp::NORMAL
            | ShaderOp::GEOMETRY
            | ShaderOp::DISTANCE
            | ShaderOp::LOCATOR_INCIDENCE => part.varies = true,
            _ => {}
        }
        for r in reads.into_iter().filter(|r| *r >= 0) {
            part.feed(&out[r as usize]);
        }
        out.push(part);
    }
    out
}

/// A node list with the ops driving it. Ops it reads that come later than
/// `ops` (while they are still being gathered) are left out.
fn graph_part(g: &RenderGraph, ops: &[Part]) -> Part {
    let mut part = Part::of(&g.graph);
    part.varies = true;
    for d in g.drivers.iter().chain([&g.mix]) {
        if let Some(op) = usize::try_from(*d).ok().and_then(|d| ops.get(d)) {
            part.feed(op);
        }
    }
    part
}

// ------------------------------------------------------------------- Hydra

/// The parts of a snapshot material and its mesh, as the Hydra helper
/// takes them: the `network`, or the flat form for a material without one.
/// The MaterialX text beside them is in Operandi's own nodes, which the
/// helper doesn't read.
fn hydra_parts(m: &SentMaterial, mesh: &SentMesh) -> Parts {
    let mut out = match &m.network {
        Some(json) => {
            let net = NetworkRead { json, mesh };
            net.surface(json["terminal"].as_str().unwrap())
        }
        None => m.openpbr.iter().map(flat_part).collect(),
    };
    out.insert(MESH_POINTS.into(), Part::of(&mesh.positions.0));
    out.insert(MESH_VISIBILITY.into(), Part::of(&mesh.visibility));
    out
}

fn flat_part((name, value): (&String, &ors::Param)) -> (String, Part) {
    let mut part = Part::of(value);
    if let ors::Param::Image(read) = value {
        part.varies = true;
        part.pictures.insert(read.image.clone());
    }
    (name.clone(), part)
}

/// Standard nodes whose value differs over a surface by themselves; all
/// others only pass on what they read.
const VARYING_NODES: [&str; 13] = [
    "image",
    "tiledimage",
    "texcoord",
    "position",
    "normal",
    "tangent",
    "bitangent",
    "viewdirection",
    "geomcolor",
    "ambientocclusion",
    "facingratio",
    "bump",
    "heighttonormal",
];

/// A snapshot material's `network` (docs/guide/src/kits/ors.md).
struct NetworkRead<'a> {
    json: &'a Json,
    mesh: &'a SentMesh,
}
impl NetworkRead<'_> {
    /// The inputs of surface node `name`. A node that mixes surfaces gives
    /// each part of both, with the mix.
    fn surface(&self, name: &str) -> Parts {
        let mut out = Parts::new();
        let mut mix = Part::default();
        let node = self.find("nodes", name, None);
        for input in inputs(node) {
            let ty = input["type"].as_str().unwrap();
            if let ("surfaceshader", Some(from)) = (ty, input["connect"].as_str()) {
                for (name, part) in self.surface(from) {
                    out.entry(name).or_default().feed(&part);
                }
            } else if node["id"].as_str().unwrap().contains("open_pbr_surface") {
                let name = input["name"].as_str().unwrap();
                out.insert(name.into(), self.input(input, None));
            } else {
                mix.feed(&self.input(input, None));
            }
        }
        if mix != Part::default() {
            out.values_mut().for_each(|p| p.feed(&mix));
        }
        out
    }
    /// The entry of `list` called `name`, in node graph `graph`.
    fn find(&self, list: &str, name: &str, graph: Option<&str>) -> &Json {
        let all = self.json[list].as_array().unwrap();
        all.iter()
            .find(|n| n["name"] == name && n["graph"].as_str() == graph)
            .unwrap_or_else(|| panic!("the network has no {name} in its {list}"))
    }
    /// What an input (or a node graph's output) of `graph` reads.
    fn input(&self, input: &Json, graph: Option<&str>) -> Part {
        let mut part = Part::of(&(&input["value"], &input["colorspace"], &input["output"]));
        if let (Some("filename"), Some(file)) = (input["type"].as_str(), input["value"].as_str()) {
            part.pictures.insert(file.into());
        }
        if let Some(node) = input["connect"].as_str() {
            part.feed(&self.node(self.find("nodes", node, graph), graph));
        }
        if let Some(name) = input["interface"].as_str() {
            let owner = self.find("graphs", graph.unwrap(), None);
            let outer = inputs(owner).find(|i| i["name"] == name);
            part.feed(&self.input(outer.unwrap(), None));
        }
        if let Some(inner) = input["graph"].as_str() {
            let outputs = &self.find("graphs", inner, None)["outputs"];
            let mut outputs = outputs.as_array().unwrap().iter();
            let output = outputs.find(|o| o["name"] == input["output"]);
            part.feed(&self.input(output.unwrap(), Some(inner)));
        }
        part
    }
    fn node(&self, node: &Json, graph: Option<&str>) -> Part {
        let id = node["id"].as_str().unwrap();
        let mut part = Part::of(&id);
        let kind = id.trim_start_matches("ND_").split('_').next().unwrap();
        part.varies = VARYING_NODES.contains(&kind) || kind.starts_with("noise");
        for input in inputs(node) {
            part.feed(&Part::of(&input["name"]));
            part.feed(&self.input(input, graph));
            // A vertex map counts only when the mesh brings it.
            if kind == "geompropvalue"
                && let Some(map) = input["value"].as_str()
            {
                let m = self.mesh;
                part.varies |= m.attributes.contains_key(map) || m.uvs.contains_key(map);
            }
        }
        part
    }
}

fn inputs(node: &Json) -> impl Iterator<Item = &Json> {
    node["inputs"].as_array().unwrap().iter()
}

const MESH_POINTS: &str = "mesh points";
const MESH_VISIBILITY: &str = "mesh visibility";

/// Where part `name` of a Cycles shader may arrive in Hydra: OpenPBR's
/// parameters by its specification, or the mesh. Any one of them counts.
/// Empty: OpenPBR and the mesh have no place for it.
fn hydra_names(name: &str) -> &'static [&'static str] {
    if let Some((input, _)) = tree::INPUTS.iter().find(|(_, n)| *n == name) {
        return input_names(*input);
    }
    match name {
        "bump" | "normal_map" => &["geometry_normal"],
        "coat_bump" => &["geometry_coat_normal"],
        // The points are moved before they are sent.
        "displacement" => &[MESH_POINTS],
        "see_through_amount" => &["transmission_weight", "geometry_opacity"],
        "see_through_color" => &["transmission_color"],
        "see_through_ior" => &["specular_ior"],
        "see_through_roughness" => &["specular_roughness"],
        "absorption" => &["transmission_depth"],
        "scatter" => &["transmission_scatter", "transmission_scatter_anisotropy"],
        "thin_walled" => &["geometry_thin_walled"],
        "visibility" => &[MESH_VISIBILITY],
        // A graph can reach any part of the surface.
        "node_graph" => &[
            "base_color",
            "base_metalness",
            "specular_roughness",
            "geometry_opacity",
            "geometry_normal",
            "emission_color",
        ],
        "shadow_catcher" | "alpha_held_out" | "fog" | "rounded_edge" => &[],
        other => panic!("say where Hydra gets {other}"),
    }
}

fn input_names(input: Input) -> &'static [&'static str] {
    use Input::*;
    match input {
        BaseColor => &["base_color"],
        Metallic => &["base_metalness"],
        Roughness => &["specular_roughness"],
        Ior => &["specular_ior"],
        Alpha => &["geometry_opacity"],
        DiffuseRoughness => &["base_diffuse_roughness"],
        SubsurfaceWeight => &["subsurface_weight"],
        SubsurfaceRadius => &["subsurface_radius_scale"],
        SubsurfaceScale => &["subsurface_radius"],
        SpecularIorLevel => &["specular_weight"],
        SpecularTint => &["specular_color"],
        Anisotropic => &["specular_roughness_anisotropy"],
        TransmissionWeight => &["transmission_weight"],
        SheenWeight => &["fuzz_weight"],
        CoatWeight => &["coat_weight"],
        CoatRoughness => &["coat_roughness"],
        EmissionColor => &["emission_color"],
        // The flat form's own name, and OpenPBR's.
        EmissionStrength => &["emission_strength", "emission_luminance"],
        SubsurfaceAnisotropy => &["subsurface_scatter_anisotropy"],
        CoatTint => &["coat_color"],
        CoatIor => &["coat_ior"],
        SheenTint => &["fuzz_color"],
        SheenRoughness => &["fuzz_roughness"],
        ThinFilmThickness => &["thin_film_thickness"],
        ThinFilmIor => &["thin_film_ior"],
        DispersionScale => &["transmission_dispersion_scale"],
        DispersionAbbe => &["transmission_dispersion_abbe_number"],
    }
}

// -------------------------------------------------------------- comparison

/// What Hydra loses between the two versions of a case, as Cycles part and
/// what is wrong; `None` when the versions are the same to Cycles, so the
/// case tests nothing.
fn losses(before: &Sent, after: &Sent) -> Option<Vec<(String, String)>> {
    let names: BTreeSet<&String> = before.cycles.keys().chain(after.cycles.keys()).collect();
    let changed: Vec<&String> = names
        .into_iter()
        .filter(|n| before.cycles.get(*n) != after.cycles.get(*n))
        .collect();
    if changed.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for name in changed {
        if let Some(why) = loss(name, before, after) {
            out.push((name.clone(), why));
        }
    }
    Some(out)
}

fn loss(name: &str, before: &Sent, after: &Sent) -> Option<String> {
    let places = hydra_names(name);
    let arrived: Vec<&&str> = places
        .iter()
        .filter(|p| before.hydra.get(**p) != after.hydra.get(**p))
        .collect();
    // A plain value that only now plays a part (the refraction of a surface
    // that just became see-through) may have been sent all along.
    let new_value = !before.cycles.contains_key(name)
        && after.cycles.get(name).is_some_and(|p| !p.varies)
        && places.iter().any(|p| after.hydra.contains_key(*p));
    if new_value {
        return None;
    }
    if arrived.is_empty() {
        return Some("isn't sent".into());
    }
    // Moved points hold their picture already.
    if places == [MESH_POINTS] {
        return None;
    }
    let want = after.cycles.get(name)?;
    let got: Vec<&Part> = arrived
        .iter()
        .filter_map(|p| after.hydra.get(**p))
        .collect();
    if want.varies && !got.iter().any(|p| p.varies) {
        return Some("is sent as one flat value".into());
    }
    let read: BTreeSet<&String> = got.iter().flat_map(|p| &p.pictures).collect();
    let missing = want.pictures.iter().any(|p| !read.contains(p));
    missing.then(|| "misses a picture".into())
}

/// A case's name without its situation: "Noise, as a number: Size" tests
/// "Noise: Size".
fn subject(case: &str) -> String {
    let Some((what, rest)) = case.split_once(", ") else {
        return case.into();
    };
    let setting = rest.find(": ").map_or("", |at| &rest[at..]);
    format!("{what}{setting}")
}

/// Fails with `what` and the entries of `found` that `allowed` lacks.
fn none_beyond(found: &BTreeSet<String>, allowed: &BTreeSet<String>, what: &str) {
    let extra: Vec<&str> = found.difference(allowed).map(String::as_str).collect();
    assert!(extra.is_empty(), "{what}\n{}", extra.join("\n"));
}

#[test]
fn every_layer_that_reaches_cycles_reaches_hydra() {
    let mut lost: BTreeSet<String> = BTreeSet::new();
    let mut names: BTreeSet<String> = BTreeSet::new();
    // Settings that change what Cycles is sent in some situation, and those
    // that don't in at least one.
    let mut heard: BTreeSet<String> = BTreeSet::new();
    let mut quiet: BTreeSet<String> = BTreeSet::new();
    cases::each(&mut |name, before, after| {
        assert!(names.insert(name.into()), "two cases are called {name}");
        let Some(found) = losses(&sent(&before), &sent(&after)) else {
            quiet.insert(subject(name));
            return;
        };
        heard.insert(subject(name));
        for (part, why) in found {
            lost.insert(format!("{name}: {part} {why}"));
        }
    });
    let known = known::lost();
    none_beyond(
        &lost,
        &known,
        "These reach Cycles but get lost on the way to Hydra (Storm, Arnold, 3Delight).\n\
         Send them there too, or if that has to wait, add these lines to known_missing.txt\n\
         with the reason:",
    );
    none_beyond(
        &known,
        &lost,
        "Hydra gets these now, or gets more of them than before. Take the lines out of\n\
         known_missing.txt so they can't get lost again:",
    );
    let quiet: BTreeSet<String> = quiet.difference(&heard).cloned().collect();
    let not_in_cycles = known::not_in_cycles();
    none_beyond(
        &quiet,
        &not_in_cycles,
        "These no longer change the material Cycles is sent. If a layer stopped working in\n\
         Cycles, fix that; if the setting really does nothing there, add it to\n\
         not_in_cycles.txt:",
    );
    none_beyond(
        &not_in_cycles,
        &quiet,
        "Cycles gets these now. Take them out of not_in_cycles.txt:",
    );
}
