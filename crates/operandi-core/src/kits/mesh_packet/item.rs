//! `operandi.mesh_read` and `operandi.mesh_write`: a mesh item whole, with
//! all its maps, as one packet, and back as one
//! undo step.
//!
//! Reading only takes hold of the mesh on the editor's thread; the packet
//! is made wherever it is wanted ([`MeshRead::encode`]), so a big mesh
//! doesn't hold up the app.
use super::{Outgoing, Place, apply};
use crate::script_mesh::{ensure_materials, mesh_item, put_mesh};
use crate::subdivision::{SubdivisionSettings, display_surface};
use crate::{Editor, Mesh, Result, Shared};
use glam::DMat4;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeSet;

/// The most levels `subdivided` takes, as in the bridge's `mesh_get`.
const MOST_LEVELS: u8 = 6;

/// Which form of the mesh to read: the bridge's `mesh_get` options.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct ReadOptions {
    /// After its Mesh Stack, as renders and exports read it.
    pub evaluated: bool,
    pub subdivided: Subdivided,
    /// In world space instead of the item's.
    pub world: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub enum Subdivided {
    #[default]
    No,
    /// At the levels the item shows.
    AsShown,
    Level(u8),
}

/// A mesh taken for a packet.
#[derive(Clone, Debug)]
pub struct MeshRead {
    mesh: Shared<Mesh>,
    /// The mesh's content stamp; 0 for a form that can't be written back.
    basis: u64,
    place: Place,
    subdivide: Option<SubdivisionSettings>,
    world: bool,
}

/// Takes `item`'s mesh (default the active item) for a packet.
pub fn packet_read(e: &Editor, item: Option<u64>, options: ReadOptions) -> Result<MeshRead> {
    let id = mesh_item(e, item)?;
    let item = e.scene.item(id).expect("checked");
    let mesh = if options.evaluated && item.mesh_stack.is_some() {
        e.mesh_stack
            .current(&e.scene, item)
            .ok_or("The Mesh Stack could not be evaluated")?
            .mesh
    } else {
        item.mesh.open();
        item.mesh.open_handle().expect("just opened").clone()
    };
    let settings = || item.subdivision.clone().unwrap_or_default();
    let subdivide = match options.subdivided {
        Subdivided::No => None,
        Subdivided::AsShown => Some(settings()),
        Subdivided::Level(level) if level <= MOST_LEVELS => Some(SubdivisionSettings {
            subdivision_level: level,
            catmull_clark_level: level,
            ..settings()
        }),
        Subdivided::Level(_) => {
            return Err(format!(
                "subdivided is True or a level from 0 to {MOST_LEVELS}"
            ));
        }
    };
    let plain = options == ReadOptions::default();
    Ok(MeshRead {
        mesh,
        basis: if plain { item.mesh.stamp() } else { 0 },
        place: Place {
            item: id,
            name: item.name.clone(),
            world: e.scene.world_matrix(id)?,
        },
        subdivide,
        world: options.world,
    })
}

impl MeshRead {
    /// The packet's bytes.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut mesh = Cow::Borrowed(&*self.mesh);
        let mut cage = None;
        if let Some(settings) = &self.subdivide {
            let (surface, sources) = display_surface(&mesh, settings)?;
            mesh = Cow::Owned(surface);
            cage = Some(sources);
        }
        if self.world && self.place.world != DMat4::IDENTITY {
            let moved = crate::duplicate::transformed_copy(&mesh, self.place.world, false);
            mesh = Cow::Owned(moved);
        }
        Outgoing {
            place: Some(&self.place),
            cage: cage.as_deref(),
            ..Outgoing::new(&mesh, self.basis)
        }
        .encode()
    }
}

/// A kit's packet on its way into the scene.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct PacketWrite {
    /// The item the kit's mesh was read from: what its packet leaves alone
    /// comes from there.
    pub source: Option<u64>,
    /// The item to write; `None` is the active one.
    pub target: Option<u64>,
    #[serde(with = "super::as_bytes")]
    pub packet: Vec<u8>,
}

/// What a write did.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Written {
    /// The target's new content stamp, when the kit's mesh can go on being
    /// written: its points and polygons are still numbered alike.
    pub basis: Option<u64>,
    /// What couldn't follow, for the person.
    pub notes: Vec<String>,
}

impl Editor {
    /// Puts a kit's mesh on an item, as one undo step.
    pub fn write_mesh_packet(&mut self, write: &PacketWrite) -> Result<Written> {
        let id = mesh_item(self, write.target)?;
        let source = match write.source {
            Some(source) if self.scene.item(source).is_none() => {
                return Err(format!(
                    "The item the mesh was read from ({source}) is gone; read it again"
                ));
            }
            source => mesh_item(self, Some(source.unwrap_or(id)))?,
        };
        let (applied, tags) = {
            let slot = &self.scene.item(source).expect("checked").mesh;
            let old = slot.open();
            let applied = apply(&write.packet, old, slot.stamp())?;
            applied.mesh.validate_explained()?;
            let target = self.scene.item(id).expect("checked").mesh.open();
            let tags = new_tags(target, &applied.mesh);
            (applied, tags)
        };
        // Lock, hide and selection number the target's own elements.
        let same_elements = applied.same_elements && source == id;
        let mesh = applied.mesh;
        self.anim_step("Set Mesh Data", move |e| {
            ensure_materials(e, &tags)?;
            put_mesh(e, id, mesh, !same_elements);
            Ok(true)
        })?;
        let now = self.scene.item(id).expect("checked").mesh.stamp();
        Ok(Written {
            basis: same_elements.then_some(now),
            notes: applied.notes,
        })
    }
}

/// The material tags `new` has and `old` doesn't.
fn new_tags(old: &Mesh, new: &Mesh) -> BTreeSet<String> {
    let old: BTreeSet<_> = old.faces.iter().map(|f| f.material).collect();
    let new: BTreeSet<_> = new.faces.iter().map(|f| f.material).collect();
    new.difference(&old).map(|tag| tag.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use operandi_kit_api::mesh_packet::{Label, MAIN, Packet, Writer, domain, stream};

    fn at(kind: u32, domain: u32) -> Label {
        Label::new(MAIN, kind, domain)
    }

    /// An active quad with a weight map, a UV map, a selection set, a locked
    /// polygon and a selected point.
    fn quad() -> (Editor, u64) {
        let mut e = Editor::default();
        crate::command_line::run_line(&mut e, "mesh.new")
            .unwrap()
            .unwrap();
        let id = e.scene.selection.item.unwrap();
        e.set_mesh_data(
            None,
            vec![[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]],
            Some(vec![vec![0, 1, 2, 3]]),
        )
        .unwrap();
        let mut mesh = e.scene.item(id).unwrap().mesh.open().clone();
        mesh.uv_maps.insert(
            "Texture".into(),
            vec![vec![Some(glam::DVec2::ONE), None, None, None]],
        );
        let a = &mut *mesh.attributes;
        a.point_weights.insert("Bend".into(), [(1, 0.5)].into());
        a.vertex_sets.insert("Tip".into(), [2].into());
        e.scene.item_mut(id).unwrap().mesh = mesh.into();
        e.scene.selection.vertices.push(3);
        (e, id)
    }

    fn packet(e: &Editor, item: Option<u64>, options: ReadOptions) -> Vec<u8> {
        packet_read(e, item, options).unwrap().encode().unwrap()
    }

    fn points(bytes: &[u8]) -> Vec<[f64; 3]> {
        let packet = Packet::read(bytes).unwrap();
        let found = packet.find(MAIN, stream::POSITIONS).unwrap();
        packet.rows(found).unwrap().collect()
    }

    /// The read mesh with its points lifted by `y`, one more tag, the UV map
    /// kept and the weight map left out.
    fn lifted(read: &[u8], y: f64) -> Vec<u8> {
        let basis = Packet::read(read).unwrap().basis;
        let mut w = Writer::new(basis, 1);
        let moved = points(read).into_iter().map(|p| [p[0], p[1] + y, p[2]]);
        w.write(
            at(stream::POSITIONS, domain::POINT),
            moved.collect::<Vec<_>>(),
        );
        w.keep(at(stream::FACE_OFFSETS, domain::POLYGON));
        w.keep(at(stream::CORNER_POINTS, domain::CORNER));
        let tag = w.string("Copper").unwrap();
        w.write(at(stream::FACE_MATERIAL, domain::POLYGON), [[tag]]);
        let name = w.string("Texture").unwrap();
        w.keep(at(stream::MAP_UV, domain::CORNER).named(name));
        w.finish()
    }

    fn write(source: Option<u64>, target: Option<u64>, packet: Vec<u8>) -> PacketWrite {
        PacketWrite {
            source,
            target,
            packet,
        }
    }

    #[test]
    fn a_write_is_one_undo_step_and_keeps_what_it_says() {
        let (mut e, id) = quad();
        let before = e.scene.item(id).unwrap().mesh.open().clone();
        let steps = e.history.undo.len();
        let read = packet(&e, None, ReadOptions::default());
        let written = e
            .write_mesh_packet(&write(Some(id), None, lifted(&read, 2.0)))
            .unwrap();
        assert_eq!(e.history.undo.len(), steps + 1);
        let mesh = e.scene.item(id).unwrap().mesh.open().clone();
        assert_eq!(mesh.vertices[2].y, 3.0);
        assert_eq!(mesh.uv_maps, before.uv_maps);
        assert_eq!(mesh.attributes.vertex_sets, before.attributes.vertex_sets);
        assert!(mesh.attributes.point_weights.is_empty(), "left out: gone");
        assert!(e.scene.selection.vertices.contains(&3), "same points");
        assert!(e.scene.shader_tree.nodes.iter().any(|n| {
            matches!(&n.kind, crate::shader_tree::NodeKind::Group(g)
                if g.tag == crate::shader_tree::TagMask::Name("Copper".into()))
        }));
        // The same mesh can be written on from there.
        assert_eq!(
            written.basis,
            Some(e.scene.item(id).unwrap().mesh.stamp()),
            "still numbered alike"
        );
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(*e.scene.item(id).unwrap().mesh.open(), before);
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(*e.scene.item(id).unwrap().mesh.open(), mesh);
    }

    #[test]
    fn a_mesh_that_changed_after_it_was_read_is_not_overwritten() {
        let (mut e, id) = quad();
        let read = packet(&e, None, ReadOptions::default());
        let packet = lifted(&read, 2.0);
        e.scene.item_mut(id).unwrap().mesh.vertices[0].x = -1.0;
        let before = e.scene.clone();
        let steps = e.history.undo.len();
        let why = e
            .write_mesh_packet(&write(Some(id), None, packet))
            .unwrap_err();
        assert!(why.contains("read it again"), "{why}");
        assert!(e.scene == before && e.history.undo.len() == steps);
        let why = e
            .write_mesh_packet(&write(Some(99), Some(id), lifted(&read, 1.0)))
            .unwrap_err();
        assert!(why.contains("is gone"), "{why}");
    }

    #[test]
    fn a_mesh_goes_to_another_item_with_what_was_kept() {
        let (mut e, id) = quad();
        let read = packet(&e, Some(id), ReadOptions::default());
        crate::command_line::run_line(&mut e, "mesh.new")
            .unwrap()
            .unwrap();
        let other = e.scene.selection.item.unwrap();
        assert_ne!(other, id);
        let written = e
            .write_mesh_packet(&write(Some(id), Some(other), lifted(&read, 1.0)))
            .unwrap();
        assert_eq!(written.basis, None);
        let copy = e.scene.item(other).unwrap().mesh.open();
        let first = e.scene.item(id).unwrap().mesh.open();
        assert_eq!(copy.uv_maps, first.uv_maps);
        assert_eq!(copy.vertices[0].y, 1.0);
        assert_eq!(first.vertices[0].y, 0.0);
    }

    #[test]
    fn the_other_forms_of_a_mesh_are_read() {
        let (mut e, id) = quad();
        let item = e.scene.item_mut(id).unwrap();
        item.transform.translation.y = 10.0;
        let mut mesh = item.mesh.open().clone();
        mesh.attributes.representations = vec![crate::PolygonRepresentation::Subdivs];
        item.mesh = mesh.into();
        let world = packet(
            &e,
            None,
            ReadOptions {
                world: true,
                ..Default::default()
            },
        );
        assert_eq!(points(&world)[2], [1.0, 11.0, 0.0]);
        let smooth = packet(
            &e,
            None,
            ReadOptions {
                subdivided: Subdivided::Level(1),
                ..Default::default()
            },
        );
        let read = Packet::read(&smooth).unwrap();
        assert_eq!(read.basis, 0, "can't be written back as it is");
        let cage = read.find(MAIN, stream::SOURCE_POLYGONS).unwrap();
        let cage: Vec<[u32; 1]> = read.rows(cage).unwrap().collect();
        assert_eq!(cage, [[0]; 4]);
        let too_deep = ReadOptions {
            subdivided: Subdivided::Level(MOST_LEVELS + 1),
            ..Default::default()
        };
        assert!(packet_read(&e, None, too_deep).is_err());
        assert!(packet_read(&e, Some(99), ReadOptions::default()).is_err());
    }
}
