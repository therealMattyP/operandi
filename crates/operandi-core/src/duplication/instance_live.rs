//! Mesh Instances follow an edit while it is still going on (#3167). The
//! document's instances take their source's mesh when a step is recorded
//! ([`Scene::sync_instances`]); until then a live tool or a brush stroke
//! has changed one item only. What is *shown* meanwhile (the views and
//! renders, through `Editor::evaluated`) is the document with every
//! instance already taking the mesh the step would give it.
//!
//! Only the shown scene differs: the tool, undo, cancel, picking and saving
//! keep reading the document. The shown instances share the edited mesh's
//! storage, so the graphics card patches one set of lists for all of them
//! (gpu_scene.rs `Others::Follow`).
use crate::scene_items::stamped_items::StampedItems;
use crate::{Editor, MeshSlot, Scene, Shared};
use std::borrow::Cow;
use std::sync::{Arc, Mutex, PoisonError};

/// What the last asked-for edit in progress shows, kept so that frames
/// between two changes get the very same item list (equal stamps, so the
/// views rebuild nothing), and the scene a brush stroke began on.
#[derive(Clone, Default)]
pub struct LiveInstances {
    shown: Arc<Mutex<Option<Kept>>>,
    /// A stroke edits the document without a live tool to hold its start.
    stroke: Option<Scene>,
}

impl PartialEq for LiveInstances {
    /// A cache, not document state: editors compare equal whatever it holds.
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

struct Kept {
    /// The stamps of the document's items and of those before the edit.
    key: (u64, u64),
    /// `None`: the edit changes nothing an instance shows.
    shown: Option<Followed>,
}

/// An item list whose instances follow the edit.
#[derive(Clone)]
struct Followed {
    items: StampedItems,
    /// The instances whose points or polygons are numbered anew: what is
    /// selected, hidden or locked on them numbers the old ones.
    renumbered: Vec<u64>,
}

impl LiveInstances {
    /// `scene` as it is before a brush stroke edits it directly.
    pub fn begin_stroke(&mut self, scene: &Scene) {
        self.stroke = has_instances(scene).then(|| scene.clone());
    }

    /// The stroke is over: recorded as a step, or taken back.
    pub fn end_stroke(&mut self) {
        self.stroke = None;
    }

    /// `now` with its instances following what changed since `before`.
    fn follow<'a>(&self, now: &'a Scene, before: &Scene) -> Cow<'a, Scene> {
        let key = (now.items.stamp(), before.items.stamp());
        let mut kept = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.as_ref().is_none_or(|k| k.key != key) {
            let shown = followed(now, before);
            *kept = Some(Kept { key, shown });
        }
        match kept.as_ref().and_then(|k| k.shown.as_ref()) {
            Some(shown) => Cow::Owned(shown.clone().into_scene(now)),
            None => Cow::Borrowed(now),
        }
    }

    /// Lets go of the last edit's meshes.
    fn forget(&self) {
        *self.shown.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl Followed {
    fn into_scene(self, now: &Scene) -> Scene {
        let mut out = now.clone();
        out.items = self.items;
        for id in self.renumbered {
            out.selection.take_components(id);
        }
        out
    }
}

fn has_instances(scene: &Scene) -> bool {
    scene.items.iter().any(|i| i.instance_of.is_some())
}

/// The edited meshes as (source, mesh its instances show): the rule of
/// [`Scene::sync_instances`], where the source's own edit goes first, then
/// the instance with the lowest id.
fn edited_sources(now: &Scene, before: &Scene) -> Vec<(u64, MeshSlot)> {
    let all = || (0..now.items.len() as u32).collect();
    let indexes: Vec<u32> = now.items.may_differ(&before.items).unwrap_or_else(all);
    let mut edited: Vec<(u64, bool, u64, MeshSlot)> = indexes
        .into_iter()
        .filter_map(|n| now.items.get(n as usize))
        .filter(|i| i.is_mesh())
        .filter(|i| {
            before
                .item(i.id)
                .is_some_and(|was| !MeshSlot::same(&i.mesh, &was.mesh))
        })
        .map(|i| {
            let source = now.instance_source(i.id).unwrap_or(i.id);
            (source, source != i.id, i.id, i.mesh.clone())
        })
        .collect();
    edited.sort_by_key(|&(source, instance, id, _)| (source, instance, id));
    edited.dedup_by_key(|e| e.0);
    edited
        .into_iter()
        .map(|(s, _, _, mesh)| (s, mesh))
        .collect()
}

/// Whether what is selected, hidden or locked on `old` still names the same
/// points and polygons of `new`.
fn same_numbers(old: &MeshSlot, new: &MeshSlot) -> bool {
    if old.polygon_count() != new.polygon_count() {
        return false;
    }
    let (old, new) = (old.shared(), new.shared());
    old.vertices.len() == new.vertices.len()
        && (Shared::same(&old.faces, &new.faces) || old.faces == new.faces)
}

/// `None` when no instance shows anything else than it does in `now`.
fn followed(now: &Scene, before: &Scene) -> Option<Followed> {
    if !has_instances(now) {
        return None;
    }
    let mut items = now.items.clone();
    let mut renumbered = Vec::new();
    let mut changed = false;
    for (source, mesh) in edited_sources(now, before) {
        // Asked once per edited mesh: every instance showed the same one.
        let mut same = None;
        for (n, item) in now.items.iter().enumerate() {
            let member = item.id == source
                || item.instance_of == Some(source)
                || (item.instance_of.is_some() && now.instance_source(item.id) == Some(source));
            if !member || MeshSlot::same(&item.mesh, &mesh) {
                continue;
            }
            changed = true;
            items[n].mesh = mesh.clone();
            if !*same.get_or_insert_with(|| same_numbers(&item.mesh, &mesh)) {
                items[n].elements = Default::default();
                renumbered.push(item.id);
            }
        }
    }
    changed.then_some(Followed { items, renumbered })
}

impl Scene {
    /// This scene, made from `before` by an edit not recorded yet, with its
    /// instances following the edit (module comment).
    pub(crate) fn with_live_instances(self, before: &Scene) -> Scene {
        match followed(&self, before) {
            Some(shown) => shown.into_scene(&self),
            None => self,
        }
    }
}

impl Editor {
    /// The document as it is shown: an edit in progress reaches the Mesh
    /// Instances of what it edits.
    pub(crate) fn document_with_live_instances(&self) -> Cow<'_, Scene> {
        let live = self.session.live.as_ref().map(|l| &l.base);
        match live.or(self.live_instances.stroke.as_ref()) {
            Some(before) => self.live_instances.follow(&self.scene, before),
            None => {
                self.live_instances.forget();
                Cow::Borrowed(&self.scene)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::evaluate::Purpose;
    use crate::mesh_stack::{MeshOp, MeshStack, OpKind};
    use crate::{Command, Editor, Mesh, MeshSlot, Mode, Scene, Tool};
    use glam::DVec3;

    const SHOWN: Purpose = Purpose::Display { base_edit: None };

    /// A box and two instances of it, the second through the first.
    fn editor() -> (Editor, [u64; 3]) {
        let mut scene = Scene::default();
        for _ in 0..3 {
            scene.new_mesh().unwrap();
        }
        let ids = [0, 1, 2].map(|n: usize| scene.items[n].id);
        scene.items[0].mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
        scene.items[1].instance_of = Some(ids[0]);
        scene.items[2].instance_of = Some(ids[1]);
        scene.sync_instances(None);
        let editor = Editor {
            scene,
            ..Default::default()
        };
        (editor, ids)
    }

    fn edit(e: &mut Editor, id: u64, mode: Mode) {
        e.scene.select_item(Some(id));
        e.scene.selection.mode = mode;
        match mode {
            Mode::Vertex => e.scene.selection.vertices = vec![0].into(),
            _ => e.scene.selection.faces = vec![0].into(),
        }
    }

    /// Drags what is selected along X without letting go.
    fn drag(e: &mut Editor, by: f64) {
        if e.session.live.is_none() {
            e.dispatch(Command::Activate(Tool::Move)).unwrap();
        }
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.delta = DVec3::X * by;
        e.preview(p, false).unwrap();
    }

    fn mesh(scene: &Scene, id: u64) -> &MeshSlot {
        &scene.item(id).unwrap().mesh
    }

    #[test]
    fn instances_follow_a_drag_before_it_is_let_go() {
        for edited in 0..3 {
            let (mut e, ids) = editor();
            let was = mesh(&e.scene, ids[0]).vertices[0];
            edit(&mut e, ids[edited], Mode::Vertex);
            drag(&mut e, 0.5);
            let moved = was + DVec3::X * 0.5;
            for purpose in [SHOWN, Purpose::Final] {
                let shown = e.evaluated(purpose);
                for id in ids {
                    assert_eq!(mesh(&shown, id).vertices[0], moved, "{purpose:?}");
                    assert!(MeshSlot::same(mesh(&shown, id), mesh(&shown, ids[0])));
                }
            }
            // The document waits for the step, which ends as it was shown.
            for id in ids.into_iter().filter(|&id| id != ids[edited]) {
                assert_eq!(mesh(&e.scene, id).vertices[0], was);
            }
            e.dispatch(Command::Drop).unwrap();
            assert!(
                ids.iter()
                    .all(|&id| mesh(&e.scene, id).vertices[0] == moved)
            );
            assert!(e.evaluated_display().is_none());
            e.dispatch(Command::Undo).unwrap();
            assert!(ids.iter().all(|&id| mesh(&e.scene, id).vertices[0] == was));
        }
    }

    #[test]
    fn cancel_takes_the_instances_back() {
        let (mut e, ids) = editor();
        let before = e.scene.clone();
        edit(&mut e, ids[0], Mode::Vertex);
        let started = e.scene.clone();
        drag(&mut e, 0.5);
        e.dispatch(Command::Cancel).unwrap();
        assert!(e.scene == started);
        assert!(e.evaluated_display().is_none());
        assert!(
            ids.iter()
                .all(|&id| mesh(&e.scene, id) == mesh(&before, id))
        );
    }

    /// An open tool that isn't being dragged costs the views nothing: they
    /// get the same item list again.
    #[test]
    fn frames_between_two_changes_show_the_same_list() {
        let (mut e, ids) = editor();
        edit(&mut e, ids[0], Mode::Vertex);
        drag(&mut e, 0.5);
        let stamp = |e: &Editor| e.evaluated_display().unwrap().items.stamp();
        let first = stamp(&e);
        assert_eq!(stamp(&e), first);
        drag(&mut e, 0.6);
        assert_ne!(stamp(&e), first);
    }

    #[test]
    fn nothing_is_copied_without_instances_of_the_edited_mesh() {
        let (mut e, ids) = editor();
        e.scene.new_mesh().unwrap();
        let other = e.scene.items.last().unwrap().id;
        e.scene.item_mut(other).unwrap().mesh = mesh(&e.scene, ids[0]).clone();
        edit(&mut e, other, Mode::Vertex);
        drag(&mut e, 0.5);
        assert!(e.evaluated_display().is_none());
    }

    /// A tool that adds or removes polygons: what is hidden on an instance
    /// numbers the old ones, so the shown scene must still be a valid one.
    #[test]
    fn new_polygons_reach_an_instance_with_hidden_ones() {
        let (mut e, ids) = editor();
        let hidden = &mut e.scene.item_mut(ids[1]).unwrap().elements.hidden;
        hidden.faces = [5].into_iter().collect();
        edit(&mut e, ids[0], Mode::Polygon);
        let start = e.scene.clone();
        let mut made = start.clone();
        made.item_mut(ids[0]).unwrap().mesh =
            Mesh::box_mesh(DVec3::ZERO, DVec3::new(1., 2., 3.), 1)
                .unwrap()
                .into();
        let shown = made.with_live_instances(&start);
        assert!(!shown.item(ids[1]).unwrap().elements.is_empty(), "moved");
        let mut made = start.clone();
        let fewer = mesh(&start, ids[0]).shared();
        let mut fewer = Mesh::clone(fewer);
        fewer.faces = vec![fewer.faces[0].clone()].into();
        made.item_mut(ids[0]).unwrap().mesh = fewer.into();
        let shown = made.with_live_instances(&start);
        shown.validate().unwrap();
        assert!(shown.item(ids[1]).unwrap().elements.is_empty());
        assert_eq!(mesh(&shown, ids[2]).polygon_count(), 1);
    }

    /// Editing the Base Mesh of a mesh with a stack: its instances show the
    /// stack's result on the mesh as it is being edited.
    #[test]
    fn instances_of_a_stacked_mesh_follow_its_result() {
        let (mut e, ids) = editor();
        let step = MeshOp {
            name: None,
            id: 0,
            enabled: true,
            kind: OpKind::new("prim.cube.item").unwrap(),
            selection: Vec::new(),
            falloffs: Vec::new(),
            stash: None,
            unplugged: false,
            past_end: false,
        };
        e.scene.item_mut(ids[0]).unwrap().mesh_stack = Some(MeshStack {
            ops: vec![step],
            next_id: 1,
            ..Default::default()
        });
        edit(&mut e, ids[0], Mode::Vertex);
        let reach = |e: &Editor| {
            let shown = e.evaluated(Purpose::Final);
            ids.map(|id| mesh(&shown, id).shared().bounds().unwrap().0.x)
        };
        let still = reach(&e);
        drag(&mut e, -0.5);
        let dragged = reach(&e);
        assert!(dragged[0] < still[0]);
        assert_eq!(dragged, [dragged[0]; 3]);
    }

    #[test]
    fn a_stroke_reaches_the_instances_until_it_ends() {
        let (mut e, ids) = editor();
        e.live_instances.begin_stroke(&e.scene);
        e.scene.item_mut(ids[0]).unwrap().mesh.vertices[0] = DVec3::splat(9.);
        let shown = e.evaluated_display().unwrap();
        assert_eq!(mesh(&shown, ids[2]).vertices[0], DVec3::splat(9.));
        e.live_instances.end_stroke();
        assert!(e.evaluated_display().is_none());
    }

    /// Ellipsoid and its kind preview in a scene of their own.
    #[test]
    fn a_numeric_primitive_shows_on_the_instances() {
        let (mut e, ids) = editor();
        e.scene.select_item(Some(ids[0]));
        e.dispatch(Command::ArmEllipsoid).unwrap();
        e.dispatch(Command::ConfigureEllipsoid(Default::default()))
            .unwrap();
        let shown = e.shown_display().unwrap();
        assert!(mesh(&shown, ids[0]).polygon_count() > 6);
        assert!(MeshSlot::same(mesh(&shown, ids[0]), mesh(&shown, ids[2])));
        assert_eq!(mesh(&e.scene, ids[2]).polygon_count(), 6);
    }
}
