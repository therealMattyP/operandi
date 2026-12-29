//! Cable Geometry as a Mesh Stack op (`cable.geometry`, Operandi's own id;
//! from Leonard Billeke's qkCableKit for Modo, ported with the author's
//! consent under MIT; notice in `docs/licenses/qkcablekit/LICENSE`).
//!
//! The op turns the curves and polylines of the mesh into cable meshes:
//! round or profiled tubes with bevelled caps, sheaths whose wires fan out
//! of a hollow mouth, packed bundles with cable ties (`cable_bundle`,
//! `cable_ties`), stripped ends with a bare or stranded conductor. The
//! drawn curves go (Keep Curves keeps them). Every count depends only on
//! the input topology and the values, so an animated input (Cable Grow,
//! Cable Sim, a deformer) keeps the cable's point order.
//!
//! Inputs on the drawn curves (point maps): weight `cable_radius` (or Cable
//! Sim's `cable_sim_radius`) in millimetres, or as a factor of Radius;
//! colour `cable_normal`, Cable Sim's material frame. A face polygon with
//! the part `qk_profile` is the Custom profile (drawn in XY around the
//! origin) and is left out of the result; so are face polygons with the
//! part `qk_tie`, a user's cable tie (modelled round the origin, cable
//! along +Z) that Bundle Count stamps instead of the built-in zip tie.
//! Curves with the part `strand` (the op's own output) aren't read.
//!
//! What runs: `cable_build::build` with the kit's geometry core
//! (`cable_*` files). The kit's Modo glue (channels, mesh access, the
//! Check Geometry and Assign Slots commands) is rewritten here against
//! Operandi's mesh. Assign Slots: the op notes the slot order that sorts
//! the wires by exit angle, and `cable.assignSlots` (the Properties
//! panel's button) writes it into Slot Order. The kit's Check Geometry
//! report is left out; the op's notes carry its warnings.
use crate::cable_build::{self, CablePath, Settings};
use crate::cable_bundle::{self, BundleSettings, TieSettings};
use crate::cable_inputs::{self, RadiusMode};
use crate::cable_materials::{self, Assign, PathTags};
use crate::cable_profiles::{self, ProfileKind};
use crate::cable_sections::OutputKind;
use crate::cable_strands::StripMode;
use crate::cable_ties::{self, PackRef, Template};
use crate::curves::{self, CurveKind};
use crate::mesh_stack_builtin::{check, choice, count, distance};
use crate::meshop_curve_common::{drop_faces, kind_of, points_of};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, OpNote, Typed, TypedOp};
use crate::{Face, Mesh, PolygonRepresentation, Result};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;

pub const ID: &str = "cable.geometry";
/// The note that carries Assign Slots' suggestion: the slot order that
/// sorts the wires round each mouth by their exit angle.
pub const SLOT_NOTE: &str = "Assign Slots would set Slot Order to ";
/// Radius maps tried when Radius Map is empty: Cable Sim's output first.
pub const RADIUS_AUTO: [&str; 2] = ["cable_sim_radius", "cable_radius"];
/// Radius Map value for "no map".
pub const NO_MAP: &str = "(none)";
/// Cable Sim's material frame (a colour map holding a direction).
pub const NORMAL_MAP: &str = "cable_normal";
/// The op's own strand output is never input again.
pub const STRAND_PART: &str = "strand";
/// The face polygon of a Custom profile.
pub const PROFILE_PART: &str = "qk_profile";
/// The face polygons of a user's cable tie.
pub const TIE_PART: &str = "qk_tie";
/// Samples per span when a drawn curve is measured before it is cut into
/// even pieces.
const DENSE_STEPS: usize = 32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct CableGeometryOp {
    /// Empty = automatic (`cable_sim_radius`, else `cable_radius`), `(none)`.
    pub radius_map: String,
    /// 0 Millimetres, 1 Factor.
    pub radius_mode: u32,
    pub radius_scale: f64,
    pub radius: f64,
    /// Paths branching off another get this radius (no map); 0 = off.
    pub wire_radius: f64,
    /// 0 Round, 1 Flat Oval, 2 Rectangle, 3 Twin, 4 Ribbon, 5 Custom.
    pub profile: u32,
    pub profile_points: u32,
    pub profile_aspect: f64,
    pub profile_corner: f64,
    pub profile_conductors: u32,
    /// Radians.
    pub profile_rotation: f64,
    pub keep_curves: bool,
    /// 0 = Auto (at most ~12° per ring on drawn curves; polylines 1).
    pub subdivide: u32,
    pub curve_segments: u32,
    pub sides: u32,
    pub core_sides: u32,
    pub wall: f64,
    /// Multiples of the sheath radius.
    pub insert_depth: f64,
    /// Multiples of the sheath radius.
    pub fan_length: f64,
    pub open_ends: bool,
    /// 0 None, 1 Free Ends, 2 Start, 3 End, 4 Both.
    pub strip_ends: u32,
    pub strip_length: f64,
    pub conductor_ratio: f64,
    /// 0 Coarse, 1 Tubes, 2 Polylines.
    pub strand_detail: u32,
    pub strand_count: u32,
    /// Lay length in conductor diameters.
    pub strand_lay: f64,
    pub strand_rings: u32,
    pub strand_jitter: f64,
    pub strand_splay: f64,
    pub seed: u32,
    /// `"3,1,2@40; 7,6"`: wire order per mouth, start angle in degrees.
    pub slot_order: String,
    pub cable_materials: String,
    pub conductor_material: String,
    /// 0 Faces, 1 Subdivision, 2 Catmull-Clark.
    pub output: u32,
    pub edge_width: f64,
    pub up_vector_x: f64,
    pub up_vector_y: f64,
    pub up_vector_z: f64,
    /// Degrees per metre.
    pub twist: f64,
    /// Use Cable Sim's `cable_normal` frame when the polylines carry it.
    pub sim_frames: bool,
    /// Cables per guide path; 0 = no bundles.
    pub bundle_count: u32,
    /// Degrees per metre.
    pub bundle_twist: f64,
    pub bundle_connect: bool,
    pub bundle_snap: f64,
    pub tie_enable: bool,
    pub tie_spacing: f64,
    pub tie_offset: f64,
    /// Radians.
    pub tie_rotation: f64,
    pub tie_jitter: f64,
    pub tie_scale: f64,
    /// The bundle diameter a user's tie was modelled for; 0 = its extent.
    pub tie_fit_diameter: f64,
    pub tie_bulge: f64,
    pub tie_tail: f64,
    pub tie_auto_size: bool,
    pub tie_material: String,
}
impl Default for CableGeometryOp {
    fn default() -> Self {
        Self {
            radius_map: String::new(),
            radius_mode: 0,
            radius_scale: 1.,
            radius: 0.003,
            wire_radius: 0.,
            profile: 0,
            profile_points: 32,
            profile_aspect: 3.,
            profile_corner: 0.3,
            profile_conductors: 3,
            profile_rotation: 0.,
            keep_curves: false,
            subdivide: 0,
            curve_segments: 8,
            sides: 12,
            core_sides: 8,
            wall: 0.2,
            insert_depth: 3.,
            fan_length: 4.,
            open_ends: false,
            strip_ends: 1,
            strip_length: 0.008,
            conductor_ratio: 0.55,
            strand_detail: 0,
            strand_count: 19,
            strand_lay: 12.,
            strand_rings: 8,
            strand_jitter: 0.15,
            strand_splay: 0.2,
            seed: 1,
            slot_order: String::new(),
            cable_materials: String::new(),
            conductor_material: String::new(),
            output: 0,
            edge_width: 0.06,
            up_vector_x: 0.,
            up_vector_y: 1.,
            up_vector_z: 0.,
            twist: 0.,
            sim_frames: true,
            bundle_count: 0,
            bundle_twist: 0.,
            bundle_connect: true,
            bundle_snap: 0.005,
            tie_enable: true,
            tie_spacing: 0.05,
            tie_offset: 0.,
            tie_rotation: 0.,
            tie_jitter: 0.,
            tie_scale: 1.,
            tie_fit_diameter: 0.,
            tie_bulge: 0.,
            tie_tail: 0.02,
            tie_auto_size: true,
            tie_material: String::new(),
        }
    }
}

/// One drawn path as read from the mesh.
struct Entry {
    face: usize,
    tags: PathTags,
    /// A polyline (Cable Sim, Cable Grow), not a drawn curve.
    line: bool,
}

fn output_kind(i: u32) -> OutputKind {
    match i {
        1 => OutputKind::Subd,
        2 => OutputKind::CatmullClark,
        _ => OutputKind::Faces,
    }
}

/// `n` points evenly spaced by arc length along the polyline `dense`.
pub(crate) fn even_by_length(dense: &[DVec3], n: usize) -> Vec<DVec3> {
    let s = crate::cable_frames::arc_length(dense);
    let total = s.last().copied().unwrap_or(0.);
    if dense.len() < 2 || n < 2 || total <= 0. {
        return vec![dense.first().copied().unwrap_or_default(); n.max(1)];
    }
    (0..n)
        .map(|i| {
            let (a, f) = crate::cable_frames::interp_index(&s, total * i as f64 / (n - 1) as f64);
            dense[a] + (dense[a + 1] - dense[a]) * f
        })
        .collect()
}

impl CableGeometryOp {
    fn settings(&self) -> Settings {
        Settings {
            sides: self.sides as usize,
            core_sides: self.core_sides as usize,
            subdivide: self.subdivide.max(1) as usize,
            kind: output_kind(self.output),
            edge: self.edge_width,
            up: DVec3::new(self.up_vector_x, self.up_vector_y, self.up_vector_z),
            twist: self.twist,
            wall: self.wall,
            insert_depth: self.insert_depth,
            fan_length: self.fan_length,
            open_ends: self.open_ends,
            slot_order: self.slot_order.clone(),
            strip_ends: StripMode::from_index(self.strip_ends),
            strip_length: self.strip_length,
            conductor_ratio: self.conductor_ratio,
            strand_detail: self.strand_detail.min(2),
            strand_count: self.strand_count as usize,
            strand_lay: self.strand_lay,
            strand_rings: self.strand_rings as usize,
            strand_jitter: self.strand_jitter,
            strand_splay: self.strand_splay,
            seed: i64::from(self.seed),
            ..Default::default()
        }
        .checked()
    }

    fn check_values(&self) -> Result<()> {
        crate::mesh_stack_builtin::finite(
            &[
                self.radius,
                self.radius_scale,
                self.wire_radius,
                self.profile_aspect,
                self.profile_corner,
                self.profile_rotation,
                self.wall,
                self.insert_depth,
                self.fan_length,
                self.strip_length,
                self.conductor_ratio,
                self.strand_lay,
                self.strand_jitter,
                self.strand_splay,
                self.edge_width,
                self.up_vector_x,
                self.up_vector_y,
                self.up_vector_z,
                self.twist,
                self.bundle_twist,
                self.bundle_snap,
                self.tie_spacing,
                self.tie_offset,
                self.tie_rotation,
                self.tie_jitter,
                self.tie_scale,
                self.tie_fit_diameter,
                self.tie_bulge,
                self.tie_tail,
            ],
            "Cable Geometry",
        )?;
        if self.radius <= 0. {
            return Err("Radius must be more than 0".into());
        }
        Ok(())
    }
}

impl CableGeometryOp {
    /// The tie: the faces with the part `qk_tie`, else the built-in one.
    fn tie_template(&self, input: &Mesh, faces: &[usize]) -> Template {
        if faces.is_empty() {
            return cable_ties::builtin().clone();
        }
        let mut index_of = std::collections::HashMap::new();
        let mut points = Vec::new();
        let polys = faces
            .iter()
            .map(|&f| {
                input.faces[f]
                    .vertices
                    .iter()
                    .map(|&v| {
                        *index_of.entry(v).or_insert_with(|| {
                            points.push(input.vertices[v as usize]);
                            points.len() - 1
                        })
                    })
                    .collect()
            })
            .collect();
        Template {
            points,
            polys,
            material: input.faces[faces[0]].material.to_string(),
            wrap: None,
        }
    }

    /// Stamps the ties onto `geo` (their polygons point at path `index`).
    /// Returns the ties' material, `None` when there are none.
    #[allow(clippy::too_many_arguments)]
    fn stamp_ties(
        &self,
        ctx: &OpContext,
        seen: &mut BTreeSet<String>,
        input: &Mesh,
        tie_faces: &[usize],
        x: &cable_bundle::Expanded,
        geo: &mut cable_build::Geometry,
        index: usize,
    ) -> Option<String> {
        let tpl = self.tie_template(input, tie_faces);
        if tpl.points.is_empty() {
            return None;
        }
        let lo = tpl
            .points
            .iter()
            .fold(DVec3::splat(f64::MAX), |a, p| a.min(*p));
        let hi = tpl
            .points
            .iter()
            .fold(DVec3::splat(f64::MIN), |a, p| a.max(*p));
        let ext = hi - lo;
        let tie_scale = self.tie_scale.max(1e-6);
        let t = TieSettings {
            spacing: self.tie_spacing.max(0.),
            offset: self.tie_offset,
            twist_deg_m: self.bundle_twist,
            rotation_deg: self.tie_rotation.to_degrees(),
            jitter: self.tie_jitter,
            seed: i64::from(self.seed),
        };
        let base = geo.points.len() as u32;
        let (list, clipped, stamped) = if let Some(wrap) = &tpl.wrap {
            // The flat built-in tie, bent round each bundle at real size.
            let margins = vec![0.5 * ext.z * tie_scale; x.guides.len()];
            let (list, clipped) = cable_bundle::ties(&x.guides, &t, &margins);
            let refs: Vec<PackRef> = x
                .guides
                .iter()
                .map(|g| PackRef {
                    offsets: g.offsets.clone(),
                    r_max: g.r_max,
                })
                .collect();
            let s = cable_ties::stamp_wrap(
                base,
                &list,
                &refs,
                &tpl,
                wrap,
                tie_scale,
                self.tie_tail.max(0.),
                self.tie_auto_size,
            );
            if s.short > 0 {
                say(
                    ctx,
                    seen,
                    format!(
                        "{} tie(s) do not reach around: the bundle is thicker than the tie's \
                         strap (turn on Tie Auto Length?)",
                        s.short
                    ),
                );
            }
            if s.sized > 0 {
                let what = if wrap.module.is_some() {
                    "got a longer strap"
                } else {
                    "auto-sized up"
                };
                say(
                    ctx,
                    seen,
                    format!("{} tie(s) {what} to close around a thick bundle", s.sized),
                );
            }
            (list, clipped, s)
        } else {
            let mid = 0.5 * (lo + hi);
            let centred = Template {
                points: tpl.points.iter().map(|p| *p - mid).collect(),
                ..tpl.clone()
            };
            let mut fit = self.tie_fit_diameter;
            if fit <= 0. {
                fit = ext.x.min(ext.y).max(1e-6);
                say(
                    ctx,
                    seen,
                    format!(
                        "Tie Fits Diameter is 0: using the tie's smaller X/Y extent, {:.1} mm. \
                         Set it to the bundle diameter the tie was modelled for",
                        1e3 * fit
                    ),
                );
            }
            let margins: Vec<f64> = x
                .guides
                .iter()
                .map(|g| {
                    let r_hi = g.cl.radius.iter().copied().fold(0., f64::max);
                    0.5 * ext.z * tie_scale * 2. * (g.rho_max + r_hi) / fit
                })
                .collect();
            let (list, clipped) = cable_bundle::ties(&x.guides, &t, &margins);
            let scales: Vec<f64> = list
                .iter()
                .map(|i| tie_scale * 2. * (x.guides[i.guide].rho_max + i.radius) / fit)
                .collect();
            let s = cable_ties::stamp(base, &list, &scales, &centred);
            (list, clipped, s)
        };
        if clipped {
            say(
                ctx,
                seen,
                format!(
                    "More than {} ties on one cable: check Tie Spacing; the extra ties are skipped",
                    cable_bundle::MAX_TIES
                ),
            );
        }
        geo.points.extend(stamped.points);
        geo.poly_path
            .extend(std::iter::repeat_n(index, stamped.polys.len()));
        geo.polys.extend(stamped.polys);
        (!list.is_empty()).then_some(tpl.material)
    }
}

fn say(ctx: &OpContext, seen: &mut BTreeSet<String>, text: String) {
    if seen.insert(text.clone()) {
        ctx.note(OpNote {
            item: 0,
            text,
            problem: false,
        });
    }
}

/// The tags a drawn path hands to its cable.
fn tags_of(face: &Face) -> PathTags {
    PathTags {
        material: face.material.to_string(),
        part: face.part.map(Into::into),
    }
}

/// One cable polygon over `points`, tagged as its path was (an untagged
/// path's cable takes the default material).
fn cable_face(points: &[u32], tags: PathTags) -> Face {
    Face {
        vertices: points.to_vec(),
        uv: None,
        material: if tags.material.is_empty() {
            crate::material::DEFAULT_MATERIAL.into()
        } else {
            tags.material.into()
        },
        smooth: true,
        part: tags.part.map(Into::into),
        material_label: None,
    }
}

impl TypedOp for CableGeometryOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        self.check_values()?;
        let input = ctx.input;
        let mut seen = BTreeSet::new();

        // The drawn paths, in element order (with no Selection, every one).
        let chosen: BTreeSet<u32> = ctx.chosen_or_all()?.into_iter().collect();
        let mut entries = Vec::new();
        let mut profile_faces = Vec::new();
        let mut tie_faces = Vec::new();
        for (f, face) in input.faces.iter().enumerate() {
            if face.part.as_deref() == Some(PROFILE_PART) && !input.is_polyline(f) {
                profile_faces.push(f);
                continue;
            }
            if face.part.as_deref() == Some(TIE_PART) && !input.is_polyline(f) {
                tie_faces.push(f);
                continue;
            }
            if !input.is_polyline(f) || !chosen.contains(&(f as u32)) {
                continue;
            }
            if face.part.as_deref() == Some(STRAND_PART) || face.vertices.len() < 2 {
                continue;
            }
            entries.push(Entry {
                face: f,
                tags: tags_of(face),
                line: kind_of(input, f).0 == CurveKind::Line,
            });
        }
        if entries.is_empty() {
            return Ok(input.clone());
        }

        // Radius map: empty = automatic, "(none)" = none.
        let chosen_map = self.radius_map.trim();
        let weights = &input.attributes.point_weights;
        let map = if chosen_map == NO_MAP {
            None
        } else if chosen_map.is_empty() {
            RADIUS_AUTO.iter().find_map(|n| weights.get(*n))
        } else {
            let m = weights.get(chosen_map);
            if m.is_none() {
                say(
                    ctx,
                    &mut seen,
                    format!(
                        "Radius map '{chosen_map}' is missing in the mesh: the Radius value applies"
                    ),
                );
            }
            m
        };
        let normals = if self.sim_frames {
            input.attributes.point_colors.get(NORMAL_MAP)
        } else {
            None
        };
        let mode = if self.radius_mode == 1 {
            RadiusMode::Factor
        } else {
            RadiusMode::Millimetres
        };
        let scale = self.radius_scale.max(1e-6);
        let segments = self.curve_segments.clamp(1, 32) as usize;
        let auto_sub = self.subdivide == 0;

        let mut paths = Vec::with_capacity(entries.len());
        for e in &entries {
            let ids = &input.faces[e.face].vertices;
            let (kind, closed) = kind_of(input, e.face);
            let mut ctrl = points_of(input, e.face);
            let mut ids: Vec<u32> = ids.clone();
            if closed && kind == CurveKind::Line {
                ctrl.push(ctrl[0]);
                ids.push(ids[0]);
            }
            let raw: Vec<Option<f64>> = ids
                .iter()
                .map(|v| map.and_then(|m| m.get(v).copied()))
                .collect();
            let rad: Vec<f64> = cable_inputs::radii(&raw, mode, self.radius)
                .into_iter()
                .map(|r| r * scale)
                .collect();
            let mut path = CablePath {
                points: ctrl.clone(),
                radius: rad.clone(),
                normals: None,
                subdivide: None,
            };
            if kind == CurveKind::Line {
                // Polylines (Cable Sim, Cable Grow) keep Auto at 1: a shape
                // dependent factor would change the ring count over time.
                if let Some(nm) = normals {
                    let n: Option<Vec<DVec3>> = ids
                        .iter()
                        .map(|v| nm.get(v).map(|c| c.truncate()))
                        .collect();
                    path.normals = n;
                }
            } else {
                // Even pieces along the drawn curve, a fixed count per
                // control point; the ends pinned to the end control points so
                // snapped junctions are found.
                let mut dense = curves::sample(&ctrl, kind, closed, DENSE_STEPS);
                if closed && let Some(&first) = dense.first() {
                    dense.push(first);
                }
                let n = (ctrl.len() - 1) * segments + 1;
                let samples = even_by_length(&dense, n);
                let (first, last) = if closed {
                    (dense[0], dense[0])
                } else {
                    (ctrl[0], ctrl[ctrl.len() - 1])
                };
                path.points = cable_inputs::pin_ends(&samples, first, last, segments);
                path.radius = cable_inputs::chord_interp(&ctrl, &rad, n);
                path.subdivide = Some(if auto_sub {
                    cable_inputs::auto_subdivide(&path.points, 12., 8)
                } else {
                    self.subdivide as usize
                });
            }
            paths.push(path);
        }

        // Slivers (pieces of Cable Grow not grown yet) and duplicate points.
        let (kept, dropped, merged) = cable_inputs::condition(paths, 0.75);
        if dropped > 0 || merged > 0 {
            say(
                ctx,
                &mut seen,
                format!(
                    "{dropped} path(s) shorter than 3/4 diameter skipped, {merged} duplicate \
                     point(s) merged"
                ),
            );
        }
        if kept.is_empty() {
            return Ok(input.clone());
        }
        let entries: Vec<&Entry> = kept.iter().map(|(i, _)| &entries[*i]).collect();
        let mut paths: Vec<CablePath> = kept.into_iter().map(|(_, p)| p).collect();
        let n_bundle = self.bundle_count as usize;
        if self.wire_radius > 0. && map.is_none() && n_bundle < 1 {
            // A radius map always wins; bundles have their own lead logic.
            cable_inputs::assign_wire_radius(&mut paths, self.wire_radius * scale);
        }
        cable_inputs::junction_radius(&mut paths);

        let mut settings = self.settings();
        let prof_kind = ProfileKind::from_index(self.profile);
        if prof_kind != ProfileKind::Round && n_bundle >= 1 {
            say(
                ctx,
                &mut seen,
                "Profile: bundles stay round (set Bundle Count 0 for profiled cables)".into(),
            );
        } else if prof_kind != ProfileKind::Round {
            let custom: Option<Vec<[f64; 2]>> = if prof_kind == ProfileKind::Custom {
                if profile_faces.len() > 1 {
                    say(
                        ctx,
                        &mut seen,
                        format!(
                            "Profile: {} polygons carry the part '{PROFILE_PART}'; the one with \
                             the most points is used",
                            profile_faces.len()
                        ),
                    );
                }
                profile_faces
                    .iter()
                    .max_by_key(|&&f| input.faces[f].vertices.len())
                    .map(|&f| points_of(input, f).iter().map(|p| [p.x, p.y]).collect())
            } else {
                None
            };
            match cable_profiles::get(
                prof_kind,
                self.profile_points as usize,
                self.profile_aspect,
                self.profile_corner,
                self.profile_conductors as usize,
                self.profile_rotation.to_degrees(),
                custom.as_deref(),
            ) {
                Ok(p) => settings.profile = Some(p),
                Err(e) => say(
                    ctx,
                    &mut seen,
                    format!("Profile: {e}; the cables stay round"),
                ),
            }
        }

        // Bundles: every guide becomes Bundle Count packed cables, leads
        // fan onto them; then the ties.
        let mut path_tags: Vec<PathTags> = entries.iter().map(|e| e.tags.clone()).collect();
        let spacing = self.tie_spacing.max(0.);
        let ties_on = self.tie_enable && spacing > 0.;
        let mut bundle = None;
        if n_bundle >= 1 {
            settings.structure = false; // every guide is plain
            let x = cable_bundle::expand(
                &paths,
                &BundleSettings {
                    count: n_bundle,
                    twist_deg_m: self.bundle_twist,
                    up: settings.up,
                    subdivide: settings.subdivide,
                    tie_spacing: if ties_on { spacing } else { 0. },
                    tie_offset: self.tie_offset,
                    bulge: if ties_on { self.tie_bulge } else { 0. },
                    fan_length: settings.fan_length,
                    connect: self.bundle_connect,
                    snap: self.bundle_snap.max(0.),
                },
            );
            let mut cables = x.cables.clone();
            if auto_sub {
                // The bundle's cables come with Subdivide 1; the bend into a
                // lead only exists now. Cables of drawn guides get Auto on
                // their final path; polylines stay at 1 (ring count fixed
                // over time).
                for (c, &src) in cables.iter_mut().zip(&x.sources) {
                    if entries.get(src).is_some_and(|e| !e.line) {
                        c.subdivide = Some(cable_inputs::auto_subdivide(&c.points, 12., 8));
                    }
                }
            }
            path_tags = x
                .sources
                .iter()
                .map(|&i| path_tags.get(i).cloned().unwrap_or_default())
                .collect();
            paths = cables;
            bundle = Some(x);
        }

        let mut geo = cable_build::build(&paths, &settings);
        let n_cable_polys = geo.polys.len();
        let squeeze = |t: &str| t.split_whitespace().collect::<String>();
        if !geo.slot_suggestion.is_empty()
            && squeeze(&geo.slot_suggestion) != squeeze(&self.slot_order)
        {
            say(
                ctx,
                &mut seen,
                format!("{SLOT_NOTE}{}", geo.slot_suggestion),
            );
        }

        let mut tie_index = None;
        let mut cables_info = std::collections::BTreeMap::new();
        if let Some(x) = &bundle {
            for note in &x.notes {
                say(ctx, &mut seen, note.clone());
            }
            for (pi, slot) in x.slots.iter().enumerate() {
                if let Some(sl) = slot {
                    let leads = sl.leads.map(|l| {
                        l.and_then(|i| entries.get(i))
                            .map(|e| e.tags.material.clone())
                    });
                    cables_info.insert(pi, (sl.slot, leads));
                }
            }
            if ties_on {
                let index = path_tags.len();
                if let Some(material) =
                    self.stamp_ties(ctx, &mut seen, input, &tie_faces, x, &mut geo, index)
                {
                    tie_index = Some(index);
                    path_tags.push(PathTags {
                        material,
                        part: None,
                    });
                }
            }
        }
        let (tags, poly_path) = cable_materials::assign(
            &path_tags,
            &geo.poly_path,
            &geo.poly_elem,
            &Assign {
                cores: Some(&geo.cores),
                cables: cables_info,
                cable_names: cable_materials::names(&self.cable_materials),
                conductor: self.conductor_material.clone(),
                tie_index,
                tie_material: self.tie_material.clone(),
            },
        );
        if let Some(prof) = &settings.profile {
            let round: Vec<String> = (0..paths.len())
                .filter(|k| !geo.profiled.contains(k))
                .take(8)
                .map(|k| k.to_string())
                .collect();
            if !round.is_empty() {
                say(
                    ctx,
                    &mut seen,
                    format!(
                        "Profile {} applies to single cables: sheaths and wires stay round \
                         (path(s) {})",
                        prof.name(),
                        round.join(", ")
                    ),
                );
            }
        }
        for note in &geo.notes {
            say(ctx, &mut seen, note.clone());
        }

        // The result: the input without the drawn paths (unless kept) and
        // the profile template, plus the cables.
        let rep = match settings.kind {
            OutputKind::Faces => PolygonRepresentation::Face,
            OutputKind::Subd => PolygonRepresentation::Subdivs,
            OutputKind::CatmullClark => PolygonRepresentation::CatmullClark,
        };
        let faces: Vec<Face> = geo
            .polys
            .iter()
            .zip(&poly_path)
            .map(|(p, &path)| cable_face(p, tags.get(path).cloned().unwrap_or_default()))
            .collect();
        let n_faces = faces.len();
        let mut cables = Mesh {
            vertices: geo.points,
            faces: faces.into(),
            ..Default::default()
        };
        if rep != PolygonRepresentation::Face {
            // Ties stay faces in every mode.
            let mut r = vec![rep; n_faces];
            r[n_cable_polys..].fill(PolygonRepresentation::Face);
            cables.attributes.representations = r;
        }
        let mut gone: BTreeSet<usize> = profile_faces.into_iter().chain(tie_faces).collect();
        if !self.keep_curves {
            gone.extend(entries.iter().map(|e| e.face));
        }
        let mut out = drop_faces(input, &gone)?;
        let first = out.faces.len() as u32;
        crate::append_mesh(&mut out, cables)?;
        let n = out.faces.len() as u32;
        ctx.tag(&mut out, "cable", first..n);
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    vec![Arc::new(
        Typed::<CableGeometryOp>::new(
            ID,
            "Cable Geometry",
            "Curves",
            true,
            vec![
                Field::new("radiusMap", "Radius Map", FieldKind::Text),
                choice("radiusMode", "Radius Map Units", &["Millimetres", "Factor"]),
                Field::new("radiusScale", "Radius Scale", FieldKind::Percent),
                distance("radius", "Radius"),
                distance("wireRadius", "Wire Radius"),
                choice(
                    "profile",
                    "Profile",
                    &[
                        "Round",
                        "Flat Oval",
                        "Rectangle",
                        "Twin",
                        "Ribbon",
                        "Custom",
                    ],
                ),
                count("profilePoints", "Profile Points", 8, 256),
                Field::new("profileAspect", "Profile Aspect", FieldKind::Number),
                Field::new("profileCorner", "Profile Corner", FieldKind::Percent),
                count("profileConductors", "Profile Conductors", 1, 32),
                Field::new("profileRotation", "Profile Rotation", FieldKind::Angle),
                check("keepCurves", "Keep Curves"),
                count("subdivide", "Subdivide (0 = Auto)", 0, 8),
                count("curveSegments", "Curve Segments", 1, 32),
                count("sides", "Sides", 4, 32),
                count("coreSides", "Wire Sides", 4, 32),
                Field::new("wall", "Sheath Wall", FieldKind::Percent),
                Field::new("insertDepth", "Insert Depth", FieldKind::Number),
                Field::new("fanLength", "Fan Length", FieldKind::Number),
                check("openEnds", "Open Ends"),
                choice(
                    "stripEnds",
                    "Strip Ends",
                    &["None", "Free Ends", "Start", "End", "Both"],
                ),
                distance("stripLength", "Strip Length"),
                Field::new("conductorRatio", "Conductor Ratio", FieldKind::Percent),
                choice(
                    "strandDetail",
                    "Strand Detail",
                    &["Coarse", "Tubes", "Polylines"],
                ),
                count("strandCount", "Strand Count", 7, 37),
                Field::new("strandLay", "Strand Lay", FieldKind::Number),
                count("strandRings", "Strand Rings", 3, 32),
                Field::new("strandJitter", "Strand Jitter", FieldKind::Percent),
                Field::new("strandSplay", "Strand Splay", FieldKind::Percent),
                count("seed", "Seed", 0, 99_999),
                Field::new("slotOrder", "Slot Order", FieldKind::Text),
                Field::new("cableMaterials", "Cable Materials", FieldKind::Text),
                Field::new("conductorMaterial", "Conductor Material", FieldKind::Text),
                choice(
                    "output",
                    "Output",
                    &["Faces", "Subdivision", "Catmull-Clark"],
                ),
                Field::new("edgeWidth", "Edge Width", FieldKind::Percent),
                Field::new("upVectorX", "Up Vector X", FieldKind::Number),
                Field::new("upVectorY", "Up Vector Y", FieldKind::Number),
                Field::new("upVectorZ", "Up Vector Z", FieldKind::Number),
                Field::new("twist", "Twist (°/m)", FieldKind::Number),
                check("simFrames", "Use Sim Frames"),
                count("bundleCount", "Bundle Count", 0, 37),
                Field::new("bundleTwist", "Bundle Twist (°/m)", FieldKind::Number),
                check("bundleConnect", "Connect Leads"),
                distance("bundleSnap", "Lead Snap"),
                check("tieEnable", "Ties"),
                distance("tieSpacing", "Tie Spacing"),
                distance("tieOffset", "Tie Offset"),
                Field::new("tieRotation", "Tie Rotation", FieldKind::Angle),
                Field::new("tieJitter", "Tie Jitter", FieldKind::Percent),
                Field::new("tieScale", "Tie Scale", FieldKind::Percent),
                distance("tieFitDiameter", "Tie Fits Diameter"),
                Field::new("tieBulge", "Tie Bulge", FieldKind::Percent),
                distance("tieTail", "Tie Tail"),
                check("tieAutoSize", "Tie Auto Length"),
                Field::new("tieMaterial", "Tie Material", FieldKind::Text),
            ],
        )
        .with_groups(&[("cable", "Cables")]),
    )]
}

/// The slot order a Cable Geometry step's last run suggests, from its
/// status; `None` when there is nothing to sort or it is already sorted.
pub fn slot_suggestion(status: Option<&crate::mesh_stack::OpStatus>) -> Option<String> {
    match status {
        Some(crate::mesh_stack::OpStatus::Noted(notes)) => notes
            .iter()
            .find_map(|n| n.text.strip_prefix(SLOT_NOTE).map(str::to_owned)),
        _ => None,
    }
}

/// `cable.assignSlots`: writes the slot order the step notes (wires
/// sorted by exit angle at the current time) into Slot Order, one undo
/// step. The op doesn't sort by itself in every run: that would not stay
/// put over time.
pub(crate) fn assign_slots_command(
    e: &crate::Editor,
    op: crate::mesh_stack_editor::OpRef,
) -> Result<crate::Command> {
    let item = e.scene.item(op.item).ok_or("The item is gone")?;
    let stack = item
        .mesh_stack
        .as_ref()
        .ok_or("The item has no Mesh Stack")?;
    let index = stack.index_of(op.op).ok_or("The mesh operation is gone")?;
    if stack.ops[index].kind.type_id() != ID {
        return Err("Only a Cable Geometry mesh operation can assign slots".into());
    }
    let evaluated = e
        .mesh_stack
        .current(&e.scene, item)
        .ok_or("The Mesh Stack could not be evaluated")?;
    let Some(slots) = slot_suggestion(evaluated.statuses.get(index)) else {
        return Err(
            "Nothing to assign: no sheath with wires, or Slot Order already sorts them by exit angle"
                .into(),
        );
    };
    let mut values = serde_json::Map::new();
    values.insert("slotOrder".into(), slots.into());
    Ok(crate::Command::MeshOpSet { op, values })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_pieces_by_length() {
        let p = even_by_length(&[DVec3::ZERO, DVec3::X, DVec3::new(3., 0., 0.)], 4);
        assert_eq!(p.len(), 4);
        assert!((p[1].x - 1.).abs() < 1e-12 && (p[2].x - 2.).abs() < 1e-12);
    }
}
