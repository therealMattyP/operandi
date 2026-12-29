//! Whole meshes for kits: a [`Mesh`] with all its vertex maps written as one
//! binary packet, and a kit's packet put back onto the mesh it came from
//! (`mesh_packet/reply.rs`). The bytes themselves are
//! `operandi_kit_api::mesh_packet`; the layout and the rules a kit author
//! needs are in docs/guide/src/kits/mesh-packet.md.
//!
//! Every way a kit gets a mesh uses this one packet: Mesh Stack steps with
//! `effect = "mesh"` or `data = "full"`, a kit's tools, and `operandi.mesh_read` and
//! `mesh_write`.
use crate::duplication::replicator::{MEMBER_MAP, ROTATION_MAP, SCALE_MAP};
use crate::meshop_types::{OpContext, SelElement};
use crate::{CurveKind, Mesh, PolygonRepresentation, Result, TypedMap};
use glam::{DMat4, DVec3};
use operandi_kit_api::mesh_packet::{
    Label, MAIN, NONE, Writer, domain, face_flag, face_kind, flag, stream,
};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};

pub mod as_bytes;
pub mod item;
mod reply;
#[cfg(test)]
mod tests;
pub use reply::{Applied, Picked, apply, picked};

/// A mesh linked to a step, already in the space of the step's item.
pub struct LinkedMesh {
    pub mesh: Mesh,
    /// The linked item's own place in the world.
    pub place: Place,
}

/// The item a mesh was read from.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub item: u64,
    pub name: String,
    pub world: DMat4,
}

/// What a packet to a kit holds.
pub struct Outgoing<'a> {
    pub mesh: &'a Mesh,
    /// Names this state of the mesh; 0 when a reply can't refer to it.
    pub basis: u64,
    /// What the step works on; `None` is the whole mesh.
    pub selection: Option<(SelElement, &'a [u32])>,
    /// The step's falloff at each point; `None` is 1 everywhere.
    pub falloff: Option<Vec<f64>>,
    /// Each point's mirror partner, for a tool with symmetry on.
    pub partners: Option<&'a [Option<u32>]>,
    pub links: Vec<LinkedMesh>,
    pub place: Option<&'a Place>,
    /// For a subdivided mesh, the cage polygon each polygon came from.
    pub cage: Option<&'a [usize]>,
}

impl<'a> Outgoing<'a> {
    pub fn new(mesh: &'a Mesh, basis: u64) -> Self {
        Self {
            mesh,
            basis,
            selection: None,
            falloff: None,
            partners: None,
            links: Vec::new(),
            place: None,
            cage: None,
        }
    }

    /// Everything a Mesh Stack step gets.
    pub fn step(ctx: &'a OpContext<'_>) -> Result<Self> {
        let falloff = ctx.point_weights();
        if falloff.iter().flatten().any(|w| !(0.0..=1.0).contains(w)) {
            return Err("Mesh operation falloffs produced an invalid weight".into());
        }
        Ok(Self {
            mesh: ctx.input,
            basis: next_basis(),
            selection: ctx.selection.map(|picked| (ctx.element, picked)),
            falloff,
            partners: None,
            links: ctx
                .sources()?
                .into_iter()
                .map(|source| LinkedMesh {
                    mesh: source.local_mesh(),
                    place: Place {
                        item: source.item,
                        name: source.name.clone(),
                        world: source.world,
                    },
                })
                .collect(),
            place: None,
            cage: None,
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut out = Encoder {
            writer: Writer::new(self.basis, 1 + self.links.len() as u32),
            names: HashMap::new(),
        };
        out.mesh(MAIN, self.mesh)?;
        if let Some((element, picked)) = self.selection {
            out.selection(self.mesh, element, picked);
        }
        if let Some(weights) = &self.falloff {
            out.writer.write(
                Label::new(MAIN, stream::FALLOFF, domain::POINT),
                weights.iter().map(|&w| [w]),
            );
        }
        if let Some(partners) = self.partners {
            out.writer.write(
                Label::new(MAIN, stream::MIRROR_POINTS, domain::POINT),
                partners.iter().map(|partner| [partner.unwrap_or(NONE)]),
            );
        }
        if let Some(place) = self.place {
            out.place(MAIN, place)?;
        }
        if let Some(cage) = self.cage {
            out.writer.write(
                Label::new(MAIN, stream::SOURCE_POLYGONS, domain::POLYGON),
                cage.iter().map(|&f| [f as u32]),
            );
        }
        for (index, link) in self.links.iter().enumerate() {
            let at = index as u32 + 1;
            out.mesh(at, &link.mesh)?;
            out.place(at, &link.place)?;
        }
        Ok(out.writer.finish())
    }
}

/// A basis no other packet of a step has. Scene meshes use their slot's
/// content stamp instead, which counts separately; the two never meet, since
/// a step's reply is only ever compared with its own request.
pub(super) fn next_basis() -> u64 {
    static BASIS: AtomicU64 = AtomicU64::new(1);
    BASIS.fetch_add(1, Ordering::Relaxed)
}

struct Encoder {
    writer: Writer,
    /// The strings written so far.
    names: HashMap<String, u32>,
}

impl Encoder {
    fn name(&mut self, text: &str) -> Result<u32> {
        if let Some(&index) = self.names.get(text) {
            return Ok(index);
        }
        let index = self.writer.string(text)?;
        self.names.insert(text.to_owned(), index);
        Ok(index)
    }

    fn place(&mut self, at: u32, place: &Place) -> Result<()> {
        let name = self.name(&place.name)?;
        self.writer.write(
            Label::new(at, stream::ITEM_ID, domain::NONE).named(name),
            [[place.item]],
        );
        self.writer.write(
            Label::new(at, stream::ITEM_WORLD, domain::NONE),
            [place.world.to_cols_array()],
        );
        Ok(())
    }

    fn mesh(&mut self, at: u32, mesh: &Mesh) -> Result<()> {
        let label = |kind, domain| Label::new(at, kind, domain);
        let corners: usize = mesh.faces.iter().map(|f| f.vertices.len()).sum();
        if u32::try_from(corners).is_err() {
            return Err("The mesh has too many polygon corners for one packet".into());
        }
        self.writer.reserve(
            mesh.vertices.len() * size_of::<DVec3>()
                + (corners + 4 * mesh.faces.len()) * size_of::<u32>(),
        );
        self.writer.write(
            label(stream::POSITIONS, domain::POINT),
            mesh.vertices.iter().map(|p| p.to_array()),
        );
        let mut end = 0;
        let ends = mesh.faces.iter().map(|f| {
            end += f.vertices.len() as u32;
            [end]
        });
        self.writer.write(
            label(stream::FACE_OFFSETS, domain::POLYGON),
            std::iter::once([0]).chain(ends),
        );
        self.writer.write(
            label(stream::CORNER_POINTS, domain::CORNER),
            mesh.faces.iter().flat_map(|f| &f.vertices).map(|&p| [p]),
        );
        self.tags(at, mesh)?;
        self.maps(at, mesh)?;
        self.edges(at, mesh);
        Ok(())
    }

    fn tags(&mut self, at: u32, mesh: &Mesh) -> Result<()> {
        let label = |kind| Label::new(at, kind, domain::POLYGON);
        // Neighbouring polygons mostly share a tag, and equal tags are the
        // same number, so few of them reach the string table.
        let mut last = None;
        let mut materials = Vec::with_capacity(mesh.faces.len());
        for face in &mesh.faces {
            let index = match last {
                Some((tag, index)) if tag == face.material => index,
                _ => self.name(&face.material)?,
            };
            last = Some((face.material, index));
            materials.push([index]);
        }
        self.writer.write(label(stream::FACE_MATERIAL), materials);
        let mut parts = Vec::with_capacity(mesh.faces.len());
        for face in &mesh.faces {
            parts.push([match &face.part {
                Some(part) => self.name(part)?,
                None => NONE,
            }]);
        }
        self.writer.write(label(stream::FACE_PART), parts);
        let kinds = &mesh.attributes.representations;
        let kind = |f: usize| kinds.get(f).copied().unwrap_or_default();
        self.writer.write(
            label(stream::FACE_KIND),
            (0..mesh.faces.len()).map(|f| [kind_code(kind(f))]),
        );
        self.writer.write(
            label(stream::FACE_FLAGS),
            mesh.faces
                .iter()
                .enumerate()
                .map(|(f, face)| [flags_of(face.smooth, kind(f))]),
        );
        Ok(())
    }

    fn maps(&mut self, at: u32, mesh: &Mesh) -> Result<()> {
        let a = &mesh.attributes;
        let points = mesh.vertices.len();
        let current = crate::uv_tools::target_uv_map(mesh, None);
        for (name, rows) in &mesh.uv_maps {
            let flags = if *name == current { flag::CURRENT } else { 0 };
            let label = Label::new(at, stream::MAP_UV, domain::CORNER)
                .named(self.name(name)?)
                .flags(flags);
            self.writer.write_sparse(
                label,
                rows.iter().flatten().map(|uv| uv.map(|uv| uv.to_array())),
            );
        }
        for (name, map) in &a.point_weights {
            let name = self.name(name)?;
            self.point_map(at, stream::MAP_WEIGHT, name, 0, points, map, |w| [*w]);
        }
        for (name, rows) in &a.corner_weights {
            let label = Label::new(at, stream::MAP_WEIGHT, domain::CORNER).named(self.name(name)?);
            self.writer
                .write_sparse(label, rows.iter().flatten().map(|w| w.map(|w| [w])));
        }
        let rgba = |name: &String| {
            if a.rgba_colors.contains(name) {
                flag::RGBA
            } else {
                0
            }
        };
        for (name, map) in &a.point_colors {
            let (name, flags) = (self.name(name)?, rgba(name));
            self.point_map(at, stream::MAP_COLOR, name, flags, points, map, |c| {
                c.to_array()
            });
        }
        for (name, rows) in &a.corner_colors {
            let label = Label::new(at, stream::MAP_COLOR, domain::CORNER)
                .named(self.name(name)?)
                .flags(rgba(name));
            self.writer.write_sparse(
                label,
                rows.iter().flatten().map(|c| c.map(|c| c.to_array())),
            );
        }
        for (name, map) in &a.relative_morphs {
            let flags = if a.absolute_morphs.contains(name) {
                flag::ABSOLUTE
            } else {
                0
            };
            let name = self.name(name)?;
            self.point_map(at, stream::MAP_MORPH, name, flags, points, map, |d| {
                d.to_array()
            });
        }
        for replica in REPLICA_MAPS {
            let Some(map) = replica.of(&a.typed_maps) else {
                continue;
            };
            if replica.dimension == 1 {
                self.point_map(at, replica.stream, NONE, 0, points, &map.points, |v| [v[0]]);
            } else {
                self.point_map(at, replica.stream, NONE, 0, points, &map.points, |v| {
                    [v[0], v[1], v[2]]
                });
            }
        }
        Ok(())
    }

    /// A sparse point map as one row per point.
    #[allow(clippy::too_many_arguments)]
    fn point_map<T, const N: usize>(
        &mut self,
        at: u32,
        kind: u32,
        name: u32,
        flags: u32,
        points: usize,
        map: &BTreeMap<u32, T>,
        row: impl Fn(&T) -> [f64; N],
    ) {
        let label = Label::new(at, kind, domain::POINT).named(name).flags(flags);
        let mut values = map.iter().peekable();
        self.writer.write_sparse(
            label,
            (0..points as u32).map(|p| Some(row(values.next_if(|(at, _)| **at == p)?.1))),
        );
    }

    fn edges(&mut self, at: u32, mesh: &Mesh) {
        let creases = &mesh.attributes.creases;
        if creases.is_empty() {
            return;
        }
        let label = |kind| Label::new(at, kind, domain::EDGE);
        self.writer.write(
            label(stream::CREASE_EDGES),
            creases.iter().map(|c| [c.a, c.b]),
        );
        self.writer.write(
            label(stream::CREASE_WEIGHTS),
            creases.iter().map(|c| [c.weight]),
        );
    }

    fn selection(&mut self, mesh: &Mesh, element: SelElement, picked: &[u32]) {
        let label = |domain| Label::new(MAIN, stream::SELECTED, domain);
        let single = picked.iter().map(|&i| [i]);
        match element {
            SelElement::Polygon => self.writer.write(label(domain::POLYGON), single),
            SelElement::Point => self.writer.write(label(domain::POINT), single),
            SelElement::Edge => {
                let edges = mesh.edges();
                self.writer.write(
                    label(domain::EDGE),
                    picked.iter().map(|&e| edges[e as usize].into()),
                );
            }
        }
    }
}

/// A typed map with a stream of its own.
struct Replica {
    stream: u32,
    map: &'static str,
    kind: &'static str,
    dimension: u8,
}

/// The maps a Replicator reads from a point cloud, in the shapes a Python
/// Mesh Op makes them (`meshop_python_data.rs`).
const REPLICA_MAPS: [Replica; 3] = [
    Replica {
        stream: stream::ROTATIONS,
        map: ROTATION_MAP,
        kind: "vector3",
        dimension: 3,
    },
    Replica {
        stream: stream::SCALES,
        map: SCALE_MAP,
        kind: "vector3",
        dimension: 3,
    },
    Replica {
        stream: stream::MEMBERS,
        map: MEMBER_MAP,
        kind: "weight1",
        dimension: 1,
    },
];

impl Replica {
    /// This map, when it has the shape the stream does. A map of the same
    /// name in another shape is left out and stays with its points.
    fn of<'a>(&self, maps: &'a BTreeMap<String, TypedMap>) -> Option<&'a TypedMap> {
        maps.get(self.map).filter(|m| m.dimension == self.dimension)
    }
}

fn kind_code(kind: PolygonRepresentation) -> u8 {
    match kind {
        PolygonRepresentation::Face => face_kind::FACE,
        PolygonRepresentation::Subdivs => face_kind::SUBDIVISION,
        PolygonRepresentation::CatmullClark => face_kind::CATMULL_CLARK,
        PolygonRepresentation::Patch => face_kind::PATCH,
        PolygonRepresentation::Polyline { closed, curve } => {
            // Each closed kind is the number after its open one.
            u8::from(closed)
                + match curve {
                    CurveKind::Line => face_kind::LINE,
                    CurveKind::Curve { .. } => face_kind::CURVE,
                    CurveKind::BSpline => face_kind::BSPLINE,
                    CurveKind::Bezier => face_kind::BEZIER,
                }
        }
    }
}

fn kind_of(code: u8) -> Option<PolygonRepresentation> {
    let line = |closed, curve| PolygonRepresentation::Polyline { closed, curve };
    let curve = CurveKind::Curve {
        start_control: false,
        end_control: false,
    };
    Some(match code {
        face_kind::FACE => PolygonRepresentation::Face,
        face_kind::SUBDIVISION => PolygonRepresentation::Subdivs,
        face_kind::CATMULL_CLARK => PolygonRepresentation::CatmullClark,
        face_kind::PATCH => PolygonRepresentation::Patch,
        face_kind::LINE => line(false, CurveKind::Line),
        face_kind::CLOSED_LINE => line(true, CurveKind::Line),
        face_kind::CURVE => line(false, curve),
        face_kind::CLOSED_CURVE => line(true, curve),
        face_kind::BSPLINE => line(false, CurveKind::BSpline),
        face_kind::CLOSED_BSPLINE => line(true, CurveKind::BSpline),
        face_kind::BEZIER => line(false, CurveKind::Bezier),
        face_kind::CLOSED_BEZIER => line(true, CurveKind::Bezier),
        _ => return None,
    })
}

fn flags_of(smooth: bool, kind: PolygonRepresentation) -> u8 {
    let bit = |on: bool, bit: u8| if on { bit } else { 0 };
    let mut flags = bit(smooth, face_flag::SMOOTH);
    if let PolygonRepresentation::Polyline {
        curve: CurveKind::Curve {
            start_control,
            end_control,
        },
        ..
    } = kind
    {
        flags |= bit(start_control, face_flag::START_CONTROL);
        flags |= bit(end_control, face_flag::END_CONTROL);
    }
    flags
}
