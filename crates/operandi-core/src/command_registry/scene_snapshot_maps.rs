//! `maps:` for `operandi.scene.snapshot` (kit hooks P1, B2): a mesh's
//! vertex maps by name, for bridges whose renderer reads more than the
//! first UV map (Octane's UV sets, weight and colour attributes).
//!
//! - `maps:all`, or map names (a list, or comma-separated), applies to the
//!   meshes named in `geometry:`. Without `maps:` the answer is as before.
//! - Each such mesh gets `maps`, one entry per map in the mesh's vertex
//!   map order (VMO-01): `name`, `kind` (`uv`, `weight`, `color`),
//!   `domain` (`point`: one value per entry of `points`; `corner`: one per
//!   polygon corner, in `polygons` order) and `values`. UV maps also say
//!   whether they are the `selected` (current) UV map.
//! - `null` is "no value here", not 0. Values are as stored: weights are
//!   not clamped, colours are linear RGBA (an RGB map gets alpha 1).
//! - Values follow the evaluated surface the snapshot sends. On a
//!   subdivided mesh every map comes per corner: UV maps as the render
//!   surface carries them (smoothed, or linear with Linear UVs), weight and
//!   colour maps linearly subdivided per polygon as renders carry them
//!   (#446, VM-Q02). A corner whose value mixes in a corner without one is
//!   `null`.
//! - A map that isn't sent is listed in the mesh's `notes` (`name`, `kind`,
//!   `reason`): morph, normal and other kinds for now, or a map that
//!   doesn't line up with the surface. Values never go out misaligned.
use crate::scene_items::vertex_map_order::ordered_map_names;
use crate::statistics::MapKind;
use crate::subdivision::{self, SubdivisionSettings};
use crate::{Mesh, TypedMap};
use glam::DVec4;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// Which vertex maps the answer carries for each geometry mesh.
pub(super) enum Wanted {
    None,
    All,
    Some(BTreeSet<String>),
}

impl Wanted {
    pub(super) fn any(&self) -> bool {
        !matches!(self, Wanted::None)
    }

    fn wants(&self, name: &str) -> bool {
        match self {
            Wanted::None => false,
            Wanted::All => true,
            Wanted::Some(names) => names.contains(name),
        }
    }
}

/// `maps:` absent or null (as before), `all`, or map names: a list, or
/// one string with names separated by commas.
pub(super) fn maps_arg(a: &Map<String, Value>) -> Result<Wanted, String> {
    let names: Vec<String> = match a.get("maps") {
        None | Some(Value::Null) => return Ok(Wanted::None),
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("all") => {
            return Ok(Wanted::All);
        }
        Some(Value::String(s)) => s.split(',').map(str::to_owned).collect(),
        Some(Value::Array(list)) => list
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("maps: {v} isn't a map name"))
            })
            .collect::<Result<_, _>>()?,
        Some(other) => {
            return Err(format!(
                "maps: {other} isn't \"all\" or a list of map names"
            ));
        }
    };
    let names: BTreeSet<String> = names
        .into_iter()
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .collect();
    Ok(if names.is_empty() {
        Wanted::None
    } else {
        Wanted::Some(names)
    })
}

/// A mesh's surface at its render subdivision level, and where each of its
/// polygons came from.
pub(super) struct Surface {
    pub(super) mesh: Mesh,
    sources: Vec<usize>,
    settings: SubdivisionSettings,
}

/// The render-level surface of `cage`, if it has smooth polygons and
/// subdivides, with the cage's UV maps carried onto it.
pub(super) fn render_surface(
    cage: &Mesh,
    settings: Option<&SubdivisionSettings>,
) -> Option<Surface> {
    if !subdivision::has_smooth(cage) {
        return None;
    }
    let mut settings = settings.cloned().unwrap_or_default();
    settings.subdivision_level = settings.subdivision_render_level;
    settings.catmull_clark_level = settings.catmull_clark_render_level;
    let (mesh, sources, _) = subdivision::display_surface_edges(cage, &settings).ok()?;
    Some(Surface {
        mesh,
        sources,
        settings,
    })
}

/// Adds `maps` (and `notes`, when a map is left out) to a geometry mesh's
/// answer `o`. `cage` is the evaluated mesh before subdivision; `surface`
/// the one the answer's points and polygons come from, if subdivided.
pub(super) fn insert(
    o: &mut Map<String, Value>,
    cage: &Mesh,
    surface: Option<&Surface>,
    wanted: &Wanted,
) {
    if !wanted.any() {
        return;
    }
    let selected_uv = crate::uv_tools::target_uv_map(cage, None);
    let mut maps = Vec::new();
    let mut notes = Vec::new();
    for (kind, name) in ordered_map_names(cage) {
        if !wanted.wants(&name) || is_internal(cage, &name) {
            continue;
        }
        let entry = match source(cage, kind, &name) {
            Some(src) => match surface {
                None => Ok(on_cage(cage, &src)),
                Some(s) => on_surface(cage, s, &src, &name),
            },
            None => Err("this kind of map isn't sent yet"),
        };
        match entry {
            Ok((domain, values)) => {
                let mut m = json!({
                    "name": name,
                    "kind": kind.word(),
                    "domain": domain,
                    "values": values,
                });
                if kind == MapKind::Uv {
                    m["selected"] = json!(cage.uv_maps.contains_key(&name) && name == selected_uv);
                }
                maps.push(m);
            }
            Err(reason) => notes.push(json!({"name": name, "kind": kind.word(), "reason": reason})),
        }
    }
    o.insert("maps".into(), Value::Array(maps));
    if !notes.is_empty() {
        o.insert("notes".into(), Value::Array(notes));
    }
}

/// Operandi's own bookkeeping maps (Rig Clay's polygon ids), not a
/// user's vertex map.
fn is_internal(cage: &Mesh, name: &str) -> bool {
    name == crate::geometry::mesh_attributes::CLAY_POLYGON_ID
        && cage.attributes.typed_maps.contains_key(name)
}

/// Where a map's values live, read as `dim` numbers per value.
enum Stored<'a> {
    /// `Mesh::uv_maps`: per polygon corner.
    Uv(&'a [Vec<Option<glam::DVec2>>]),
    Weight,
    Color,
    Typed(&'a TypedMap),
}

struct Source<'a> {
    stored: Stored<'a>,
    name: &'a str,
    /// Numbers per value in the answer: 2 (UV), 1 (weight), 4 (colour).
    dim: usize,
}

/// The map `name` of `kind`, if its kind is one `maps:` sends.
fn source<'a>(cage: &'a Mesh, kind: MapKind, name: &'a str) -> Option<Source<'a>> {
    let a = &cage.attributes;
    let typed = a.typed_maps.get(name);
    let (stored, dim) = match kind {
        MapKind::Uv => match cage.uv_maps.get(name) {
            Some(rows) => (Stored::Uv(rows.as_slice()), 2),
            None => (Stored::Typed(typed?), 2),
        },
        MapKind::Weight
            if a.point_weights.contains_key(name) || a.corner_weights.contains_key(name) =>
        {
            (Stored::Weight, 1)
        }
        MapKind::Color
            if a.point_colors.contains_key(name) || a.corner_colors.contains_key(name) =>
        {
            (Stored::Color, 4)
        }
        MapKind::Weight => (Stored::Typed(typed?), 1),
        MapKind::Color => (Stored::Typed(typed?), 4),
        MapKind::Morph | MapKind::Normal | MapKind::Other => return None,
    };
    Some(Source { stored, name, dim })
}

impl Source<'_> {
    /// Whether some polygon corner has a value of its own (a discontinuous
    /// map), so the map can't go out one value per point.
    fn per_corner(&self, cage: &Mesh) -> bool {
        let a = &cage.attributes;
        fn any<T>(rows: Option<&Vec<Vec<Option<T>>>>) -> bool {
            rows.is_some_and(|r| r.iter().flatten().any(Option::is_some))
        }
        match self.stored {
            Stored::Uv(_) => true,
            Stored::Weight => any(a.corner_weights.get(self.name)),
            Stored::Color => any(a.corner_colors.get(self.name)),
            Stored::Typed(m) => m.corners.iter().flatten().any(Option::is_some),
        }
    }

    /// The value at point `p`, for a map without corner values.
    fn at_point(&self, cage: &Mesh, p: u32) -> Option<Vec<f64>> {
        let a = &cage.attributes;
        let v = match self.stored {
            Stored::Uv(_) => None,
            Stored::Weight => a
                .point_weights
                .get(self.name)
                .and_then(|w| w.get(&p))
                .map(|w| vec![*w]),
            Stored::Color => a
                .point_colors
                .get(self.name)
                .and_then(|c| c.get(&p))
                .map(|c| c.to_array().to_vec()),
            Stored::Typed(m) => m
                .points
                .get(&p)
                .cloned()
                .or_else(|| m.zero_default.then(|| vec![0.; m.dimension as usize])),
        };
        v.map(|v| self.widen(v))
    }

    /// The value at corner `c` of cage polygon `f`: its own, else its
    /// point's.
    fn at_corner(&self, cage: &Mesh, f: usize, c: usize) -> Option<Vec<f64>> {
        let a = &cage.attributes;
        let point = || cage.faces.get(f)?.vertices.get(c).copied();
        let v = match self.stored {
            Stored::Uv(rows) => rows
                .get(f)
                .and_then(|r| r.get(c).copied().flatten())
                .map(|uv| uv.to_array().to_vec()),
            Stored::Weight => a
                .corner_weights
                .get(self.name)
                .and_then(|w| w.get(f)?.get(c).copied().flatten())
                .map(|w| vec![w])
                .or_else(|| self.at_point(cage, point()?)),
            Stored::Color => a
                .corner_colors
                .get(self.name)
                .and_then(|w| w.get(f)?.get(c).copied().flatten())
                .map(|c| c.to_array().to_vec())
                .or_else(|| self.at_point(cage, point()?)),
            Stored::Typed(m) => m.effective(cage, f, c),
        };
        v.map(|v| self.widen(v))
    }

    /// The value at a cage corner as `dim` numbers and a presence (1, or 0
    /// with zeros where there is no value), padded to `groups` × 4.
    fn channels(&self, cage: &Mesh, f: usize, c: usize, groups: usize) -> Vec<f64> {
        let mut all = match self.at_corner(cage, f, c) {
            Some(mut v) => {
                v.resize(self.dim, 0.);
                v.push(1.);
                v
            }
            None => vec![0.; self.dim + 1],
        };
        all.resize(groups * 4, 0.);
        all
    }

    /// An RGB value as RGBA with alpha 1; others as they are.
    fn widen(&self, mut v: Vec<f64>) -> Vec<f64> {
        if self.dim == 4 && v.len() == 3 {
            v.push(1.);
        }
        v
    }
}

/// A map on an unsubdivided mesh: per point when it has no corner values
/// of its own, else per corner.
fn on_cage(cage: &Mesh, src: &Source) -> (&'static str, Value) {
    if !src.per_corner(cage) {
        let values = (0..cage.vertices.len() as u32)
            .map(|p| value_json(src.at_point(cage, p)))
            .collect();
        return ("point", Value::Array(values));
    }
    let mut values = Vec::new();
    for (f, face) in cage.faces.iter().enumerate() {
        for c in 0..face.vertices.len() {
            values.push(value_json(src.at_corner(cage, f, c)));
        }
    }
    ("corner", Value::Array(values))
}

/// A map on the subdivided surface, per surface corner.
fn on_surface(
    cage: &Mesh,
    surface: &Surface,
    src: &Source,
    name: &str,
) -> Result<(&'static str, Value), &'static str> {
    const MISALIGNED: &str = "its values don't line up with the subdivided surface";
    let faces = &surface.mesh.faces;
    let mut values = Vec::new();
    if let Stored::Uv(_) = src.stored {
        // The render surface's own UVs (smoothed, or linear with Linear UVs).
        let rows = surface.mesh.uv_maps.get(name).ok_or(MISALIGNED)?;
        if rows.len() != faces.len() {
            return Err(MISALIGNED);
        }
        for (row, face) in rows.iter().zip(faces.iter()) {
            if row.len() != face.vertices.len() {
                return Err(MISALIGNED);
            }
            values.extend(
                row.iter()
                    .map(|uv| value_json(uv.map(|uv| uv.to_array().to_vec()))),
            );
        }
        return Ok(("corner", Value::Array(values)));
    }
    let carried = carry(cage, surface, src).ok_or(MISALIGNED)?;
    if carried.len() != faces.len() {
        return Err(MISALIGNED);
    }
    for (row, face) in carried.iter().zip(faces.iter()) {
        if row.len() != face.vertices.len() {
            return Err(MISALIGNED);
        }
        values.extend(row.iter().cloned().map(value_json));
    }
    Ok(("corner", Value::Array(values)))
}

/// `src`'s cage corner values carried onto the surface's corners by
/// [`subdivision::carry_corner_values`], with a presence channel beside
/// the numbers: a surface corner has a value only when every cage corner
/// it blends has one.
fn carry(cage: &Mesh, surface: &Surface, src: &Source) -> Option<Vec<Vec<Option<Vec<f64>>>>> {
    // The value's numbers, then presence (1 or 0), in groups of four.
    let channels = src.dim + 1;
    let groups = channels.div_ceil(4);
    let mut per_group = Vec::with_capacity(groups);
    for g in 0..groups {
        let (settings, sources) = (&surface.settings, &surface.sources);
        let rows = subdivision::carry_corner_values(cage, settings, sources, |f| {
            let n = cage.faces.get(f).map_or(0, |face| face.vertices.len());
            (0..n)
                .map(|c| DVec4::from_slice(&src.channels(cage, f, c, groups)[g * 4..g * 4 + 4]))
                .collect()
        })?;
        per_group.push(rows);
    }
    let out = (0..per_group[0].len())
        .map(|f| {
            (0..per_group[0][f].len())
                .map(|c| {
                    let all: Vec<f64> = per_group
                        .iter()
                        .flat_map(|rows| rows[f][c].to_array())
                        .collect();
                    // Bilinear weights are positive and sum to one, so the
                    // presence is 1 only where every blended corner had a value.
                    (all[src.dim] > 1. - PRESENT_TOLERANCE).then(|| all[..src.dim].to_vec())
                })
                .collect()
        })
        .collect();
    Some(out)
}

/// How far below 1 a carried presence may be from rounding alone.
const PRESENT_TOLERANCE: f64 = 1e-9;

/// One value as JSON: a weight as a number, others as a list; `null`
/// where there is none.
fn value_json(v: Option<Vec<f64>>) -> Value {
    match v {
        None => Value::Null,
        Some(v) if v.len() == 1 => json!(v[0]),
        Some(v) => json!(v),
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene_snapshot::answer;
    use crate::{Editor, Mesh, PolygonRepresentation};
    use glam::{DVec2, DVec3, DVec4};
    use serde_json::{Value, json};

    /// A cube with UV maps "Zeta" and "Alpha", weight map "Mask" (0.5 on
    /// points 0 to 3, the others unset) and a per-corner RGBA map "Dirt".
    fn cube() -> Mesh {
        let mut m = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).expect("box");
        m.uv_maps.clear();
        for (shift, name) in [(0., "Zeta"), (1., "Alpha")] {
            let rows = m
                .faces
                .iter()
                .enumerate()
                .map(|(f, face)| {
                    (0..face.vertices.len())
                        .map(|c| Some(DVec2::new(c as f64 * 0.25 + shift, f as f64 * 0.1)))
                        .collect()
                })
                .collect();
            m.uv_maps.insert(name.into(), rows);
        }
        let mask = (0..4).map(|p| (p, 0.5)).collect();
        m.attributes.point_weights.insert("Mask".into(), mask);
        let dirt = m
            .faces
            .iter()
            .enumerate()
            .map(|(f, face)| {
                (0..face.vertices.len())
                    .map(|c| Some(DVec4::new(f as f64 * 0.1, c as f64 * 0.2, 0.25, 0.5)))
                    .collect()
            })
            .collect();
        m.attributes.corner_colors.insert("Dirt".into(), dirt);
        m
    }

    fn editor(mesh: Mesh) -> Editor {
        let mut e = Editor::default();
        e.scene.new_mesh().expect("a mesh");
        e.scene.active_mut().expect("active").mesh = mesh.into();
        e.synchronize_identities().expect("ids");
        e
    }

    fn smooth(mut mesh: Mesh) -> Mesh {
        mesh.attributes.representations =
            vec![PolygonRepresentation::CatmullClark; mesh.faces.len()];
        mesh
    }

    fn ask(e: &Editor, args: Value) -> Value {
        let Value::Object(a) = args else {
            unreachable!()
        };
        let text = answer(e, "operandi.scene.snapshot", &a)
            .expect("answers")
            .expect("ok");
        serde_json::from_str(&text).expect("json")
    }

    fn corners(mesh: &Value) -> usize {
        mesh["polygons"]
            .as_array()
            .expect("polygons")
            .iter()
            .map(|p| p.as_array().expect("polygon").len())
            .sum()
    }

    fn summary(maps: &Value) -> Vec<(String, String, String)> {
        maps.as_array()
            .expect("maps")
            .iter()
            .map(|m| {
                let s = |k: &str| m[k].as_str().expect(k).to_owned();
                (s("name"), s("kind"), s("domain"))
            })
            .collect()
    }

    fn triple(name: &str, kind: &str, domain: &str) -> (String, String, String) {
        (name.into(), kind.into(), domain.into())
    }

    #[test]
    fn all_maps_come_with_their_domains_and_unset_values_as_null() {
        let e = editor(cube());
        let s = ask(&e, json!({"geometry": "all", "maps": "all"}));
        let m = &s["meshes"][0];
        assert_eq!(
            summary(&m["maps"]),
            vec![
                triple("Mask", "weight", "point"),
                triple("Alpha", "uv", "corner"),
                triple("Zeta", "uv", "corner"),
                triple("Dirt", "color", "corner"),
            ],
            "the mesh's vertex map order: weights, UVs, colours; by name within a kind"
        );
        assert!(m.get("notes").is_none());
        let maps = m["maps"].as_array().unwrap();
        let mask = maps[0]["values"].as_array().unwrap();
        assert_eq!(mask.len(), m["points"].as_array().unwrap().len());
        assert!(mask[..4].iter().all(|v| v == &json!(0.5)));
        assert!(mask[4..].iter().all(Value::is_null), "unset is null, not 0");
        // "Alpha" is the current UV map: the first by name, with no
        // "Texture" map and none chosen (VMO-05).
        assert_eq!(maps[1]["selected"], json!(true));
        assert_eq!(maps[2]["selected"], json!(false));
        assert!(maps[0].get("selected").is_none());
        for uv in &maps[1..3] {
            assert_eq!(uv["values"].as_array().unwrap().len(), corners(m));
        }
        assert_eq!(maps[2]["values"][1], json!([0.25, 0.0]));
        let dirt = maps[3]["values"].as_array().unwrap();
        assert_eq!(dirt.len(), corners(m));
        assert_eq!(
            dirt[5],
            json!([0.1, 0.2, 0.25, 0.5]),
            "linear RGBA, as stored"
        );
    }

    #[test]
    fn named_maps_come_alone_and_in_map_order() {
        let e = editor(cube());
        let s = ask(
            &e,
            json!({"geometry": "all", "maps": ["Dirt", "Zeta", "Nope"]}),
        );
        assert_eq!(
            summary(&s["meshes"][0]["maps"]),
            vec![
                triple("Zeta", "uv", "corner"),
                triple("Dirt", "color", "corner")
            ]
        );
        let s = ask(&e, json!({"geometry": "all", "maps": "Mask, Zeta"}));
        assert_eq!(s["meshes"][0]["maps"].as_array().unwrap().len(), 2);
    }

    /// The typed line, as Python's `scene_snapshot(maps=[...])` sends it.
    #[test]
    fn a_typed_line_takes_names_separated_by_commas() {
        let mut e = editor(cube());
        let line = "operandi.scene.snapshot geometry:all maps:{Mask,Zeta}";
        let text = crate::command_line::run_line(&mut e, line)
            .expect("a headless query")
            .expect("ok")
            .expect("an answer");
        let s: Value = serde_json::from_str(&text).expect("json");
        assert_eq!(
            summary(&s["meshes"][0]["maps"]),
            vec![
                triple("Mask", "weight", "point"),
                triple("Zeta", "uv", "corner")
            ]
        );
    }

    #[test]
    fn without_maps_the_answer_is_as_before() {
        let e = editor(cube());
        let before = ask(&e, json!({"geometry": "all"}));
        assert!(before["meshes"][0].get("maps").is_none());
        assert_eq!(ask(&e, json!({"geometry": "all", "maps": null})), before);
        let mut with = ask(&e, json!({"geometry": "all", "maps": "all"}));
        with["meshes"][0].as_object_mut().unwrap().remove("maps");
        assert_eq!(with, before, "maps adds only `maps`");
        // Only meshes named in `geometry` get maps.
        let s = ask(&e, json!({"maps": "all"}));
        assert!(s["meshes"][0].get("maps").is_none());
    }

    #[test]
    fn a_subdivided_mesh_gets_its_maps_per_surface_corner() {
        let e = editor(smooth(cube()));
        let before = ask(&e, json!({"geometry": "all"}));
        let s = ask(&e, json!({"geometry": "all", "maps": "all"}));
        let m = &s["meshes"][0];
        let mut without = m.clone();
        without.as_object_mut().unwrap().remove("maps");
        assert_eq!(
            without, before["meshes"][0],
            "points, polygons and `uvs` as before"
        );
        assert_eq!(corners(m), 6 * 4 * 4 * 4, "level 2: each quad is 16 quads");
        assert!(m.get("notes").is_none());
        let maps = m["maps"].as_array().unwrap();
        assert!(maps.iter().all(|map| map["domain"] == json!("corner")));
        for map in maps {
            assert_eq!(map["values"].as_array().unwrap().len(), corners(m));
        }
        // UVs and colours are set everywhere; the weight only where every
        // blended cage corner has one, and then it is exactly 0.5.
        for map in [&maps[1], &maps[2], &maps[3]] {
            assert!(
                map["values"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|v| !v.is_null())
            );
        }
        let mask = maps[0]["values"].as_array().unwrap();
        assert!(mask.iter().any(Value::is_null));
        assert!(mask.iter().any(|v| v == &json!(0.5)));
        assert!(mask.iter().all(|v| v.is_null() || v == &json!(0.5)));
    }

    /// `uvs` is the first UV map on the surface sent, smoothed or not.
    #[test]
    fn a_subdivided_mesh_gets_its_uvs() {
        let e = editor(smooth(cube()));
        let s = ask(&e, json!({"geometry": "all", "maps": "all"}));
        let m = &s["meshes"][0];
        let uvs = m["uvs"].as_array().expect("uvs");
        assert_eq!(uvs.len(), corners(m));
        let maps = m["maps"].as_array().unwrap();
        let first = maps.iter().find(|m| m["kind"] == json!("uv")).unwrap();
        assert_eq!(&first["values"], &m["uvs"]);
    }

    #[test]
    fn a_map_kind_not_sent_yet_is_noted() {
        let mut mesh = cube();
        let smile = (0..8).map(|p| (p, DVec3::Y)).collect();
        mesh.attributes
            .relative_morphs
            .insert("Smile".into(), smile);
        let e = editor(mesh);
        let s = ask(&e, json!({"geometry": "all", "maps": "all"}));
        let m = &s["meshes"][0];
        assert_eq!(m["maps"].as_array().unwrap().len(), 4);
        assert_eq!(m["notes"][0]["name"], json!("Smile"));
        assert_eq!(m["notes"][0]["kind"], json!("morph"));
    }

    #[test]
    fn a_bad_maps_value_is_refused() {
        let e = editor(cube());
        for bad in [json!(3), json!([1, 2]), json!({"a": 1})] {
            let Value::Object(a) = json!({"geometry": "all", "maps": bad}) else {
                unreachable!()
            };
            let reply = answer(&e, "operandi.scene.snapshot", &a).expect("answers");
            assert!(reply.is_err(), "{bad} is refused");
        }
    }

    #[test]
    fn the_maps_survive_save_and_reopen() {
        for mesh in [cube(), smooth(cube())] {
            let e = editor(mesh);
            let args = json!({"geometry": "all", "maps": "all"});
            let before = ask(&e, args.clone());
            let dir = std::env::temp_dir().join(format!(
                "operandi-snapshot-maps-{}-{}",
                std::process::id(),
                before["meshes"][0]["polygons"].as_array().unwrap().len()
            ));
            std::fs::create_dir_all(&dir).expect("scratch");
            let path = dir.join("maps.opscene");
            crate::persistence::save(&path, &e.scene).expect("save");
            let back = Editor {
                scene: crate::persistence::load(&path).expect("load"),
                ..Default::default()
            };
            let after = ask(&back, args);
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(after["meshes"][0]["maps"], before["meshes"][0]["maps"]);
        }
    }
}
