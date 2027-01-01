//! Create panel Edit group (BEHAVIOR-CLIPBOARD.md): Cut, Copy and Paste of
//! the selected vertices, edges or polygons, and the one-shot paste the
//! Paste Tool makes.
//!
//! - One app-wide clipboard (CLP-01, CLP-12: not the system clipboard). It
//!   holds the copied geometry in world space, so a paste keeps the world
//!   position (CLP-08), and the selection mode it was copied in.
//! - Vertices copy as loose points; edges as two-point lines (CLP-04);
//!   polygons with their UVs, material, part and polygon type (CLP-08).
//! - Cut removes what Copy takes (CLP-09): vertices leave their polygons
//!   (which lose that corner; fewer than three corners and the polygon
//!   goes), edges take the polygons that use them, polygons go. Points no
//!   longer used by anything go too; points that were loose stay.
//! - Paste adds a copy to the selected mesh (a new mesh when none is
//!   selected; provisional, CLP-11), not welded to anything (CLP-10), and
//!   selects only the pasted elements, in the mode they were copied in.
//! - Cut and Paste are one undo step each; Copy changes nothing (CLP-14).
//! - Nothing selected in Vertex, Edge or Polygon mode: Cut and Copy take
//!   the whole active mesh, polygons and loose points alike (the shared
//!   "nothing selected = everything" rule, Jason 2026-12-06). Hidden
//!   geometry counts too, as for the other "nothing selected" tools.
//! - Cut and Copy take the mesh as it is deformed at the current frame,
//!   not its stored points (CPD-01..11, clipboard/shown_shape.rs). Cut
//!   takes the polygons out of the stored mesh, whose other points stay
//!   where they are; geometry a Mesh Stack makes is copied and nothing is
//!   removed.
use crate::{Editor, Face, Mesh, Mode, PolygonRepresentation, Result};
use glam::{DMat4, DVec3};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// What Cut or Copy last took, in world space.
#[derive(Clone, Debug, PartialEq)]
pub struct Clipboard {
    pub mode: Mode,
    pub mesh: Mesh,
    /// Item mode (#1467): the copied items with their branches, materials
    /// and animation, as an Assembly preset holds them (`mesh` is empty;
    /// clipboard/item_clipboard.rs).
    pub items: Option<Box<crate::Scene>>,
}

/// Where and how big the Paste Tool puts a copy (PST-04): the copy's
/// bounding-box centre lands on `center` (world space, PST-Q05 decided),
/// scaled per axis by `size` (1 = 100%) about that centre, then moved by
/// `bias`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PastePlacement {
    pub center: DVec3,
    pub size: DVec3,
    pub bias: DVec3,
}
impl Default for PastePlacement {
    fn default() -> Self {
        Self {
            center: DVec3::ZERO,
            size: DVec3::ONE,
            bias: DVec3::ZERO,
        }
    }
}

pub(crate) use crate::geometry::mesh_carry::KeptFace;

/// A new mesh made of some of `source`'s polygons (or fewer of their
/// corners) and the points they use, plus `extra_points`. Per-polygon,
/// per-corner and per-point data follow their element; data of dropped
/// elements goes, and a polygon that keeps only some corners leaves its
/// polygon sets (the shared helper's `WholeOnly`). Returns the mesh and
/// each source point's new index.
pub(crate) fn subset(
    source: &Mesh,
    faces: &[KeptFace],
    extra_points: &BTreeSet<u32>,
) -> Result<(Mesh, Vec<Option<u32>>)> {
    use crate::geometry::mesh_carry::PartialPolygonRecords;
    let (mut out, point) = crate::geometry::mesh_carry::subset(
        source,
        faces,
        extra_points,
        PartialPolygonRecords::WholeOnly,
    );
    // The bad edges the taken polygons already had come along (MC-Q4).
    out.keep_bad_edges_of(source, |v| point[v as usize]);
    out.validate()?;
    Ok((out, point))
}

pub(crate) fn whole_faces(mesh: &Mesh, keep: impl Fn(usize) -> bool) -> Vec<KeptFace> {
    (0..mesh.faces.len())
        .filter(|&f| keep(f))
        .map(|f| KeptFace {
            source: f,
            corners: (0..mesh.faces[f].vertices.len()).collect(),
        })
        .collect()
}

mod item_clipboard;
mod shown_shape;
/// The function before its split, against the split one.
#[cfg(test)]
mod subset_old_vs_new_tests;

fn loose_points(mesh: &Mesh) -> BTreeSet<u32> {
    mesh.used_points()
        .iter()
        .enumerate()
        .filter(|(_, used)| !**used)
        .map(|(v, _)| v as u32)
        .collect()
}

fn transformed(mut mesh: Mesh, m: DMat4) -> Mesh {
    for v in &mut mesh.vertices {
        *v = m.transform_point3(*v);
    }
    mesh
}

/// The selected elements of `mesh` as their own mesh (local space).
/// Polygons in `gone` (torn or burnt away by a cloth simulation) aren't
/// copied.
fn copied(
    mesh: &Mesh,
    mode: Mode,
    sel: &crate::scene::Selection,
    gone: &BTreeSet<usize>,
) -> Result<Mesh> {
    match mode {
        Mode::Vertex => {
            let points: BTreeSet<u32> = sel.vertices.iter().copied().collect();
            Ok(subset(mesh, &[], &points)?.0)
        }
        Mode::Edge => {
            let mut out = Mesh::default();
            let mut at: BTreeMap<u32, u32> = BTreeMap::new();
            for &(a, b) in &sel.edges {
                let mut index = |v: u32| {
                    *at.entry(v).or_insert_with(|| {
                        out.vertices.push(mesh.vertices[v as usize]);
                        out.vertices.len() as u32 - 1
                    })
                };
                let (a, b) = (index(a), index(b));
                out.faces.push(Face {
                    vertices: vec![a, b],
                    uv: None,
                    material: Default::default(),
                    smooth: false,
                    part: None,
                    material_label: None,
                });
                out.attributes
                    .representations
                    .push(PolygonRepresentation::Polyline {
                        closed: false,
                        curve: Default::default(),
                    });
            }
            out.validate()?;
            Ok(out)
        }
        Mode::Polygon => {
            let faces: BTreeSet<usize> = sel.faces.iter().map(|&f| f as usize).collect();
            Ok(subset(
                mesh,
                &whole_faces(mesh, |f| faces.contains(&f) && !gone.contains(&f)),
                &BTreeSet::new(),
            )?
            .0)
        }
        Mode::Item | Mode::Center | Mode::Pivot => {
            Err("Cut and Copy work on vertices, edges or polygons; use Duplicate for items".into())
        }
    }
}

/// `mesh` with the selected elements cut away (CLP-09).
fn cut_away(mesh: &Mesh, mode: Mode, sel: &crate::scene::Selection) -> Result<Mesh> {
    if nothing_selected(mode, sel) {
        // Everything goes; the mesh keeps its map and set names, empty.
        return Ok(subset(mesh, &[], &BTreeSet::new())?.0);
    }
    let loose = loose_points(mesh);
    let faces = match mode {
        Mode::Vertex => {
            let gone: BTreeSet<u32> = sel.vertices.iter().copied().collect();
            (0..mesh.faces.len())
                .filter_map(|f| {
                    let corners: Vec<usize> = mesh.faces[f]
                        .vertices
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| !gone.contains(v))
                        .map(|(c, _)| c)
                        .collect();
                    let min = if mesh.is_polyline(f) { 2 } else { 3 };
                    (corners.len() >= min).then_some(KeptFace { source: f, corners })
                })
                .collect::<Vec<_>>()
        }
        Mode::Edge => {
            let gone: BTreeSet<(u32, u32)> = sel
                .edges
                .iter()
                .map(|&(a, b)| (a.min(b), a.max(b)))
                .collect();
            whole_faces(mesh, |f| {
                !mesh
                    .element_spans(f)
                    .any(|(a, b)| gone.contains(&(a.min(b), a.max(b))))
            })
        }
        Mode::Polygon => {
            let gone: BTreeSet<u32> = sel.faces.iter().copied().collect();
            whole_faces(mesh, |f| !gone.contains(&(f as u32)))
        }
        Mode::Item | Mode::Center | Mode::Pivot => {
            return Err("Cut works on vertices, edges or polygons".into());
        }
    };
    let keep_loose: BTreeSet<u32> = match mode {
        Mode::Vertex => loose
            .into_iter()
            .filter(|v| !sel.vertices.contains(v))
            .collect(),
        _ => loose,
    };
    Ok(subset(mesh, &faces, &keep_loose)?.0)
}

/// What Cut says when a Mesh Stack makes the geometry (CPD-11).
pub const CUT_ONLY_COPIED: &str = "Copied, nothing removed: a Mesh Stack makes this geometry. \
     Turn on Edit Base Mesh to cut from the Base Mesh";

/// What Cut or Copy takes from the active mesh, in world space.
struct Taken {
    item: u64,
    mode: Mode,
    mesh: Mesh,
    /// `ShownShape::from_stack`.
    from_stack: bool,
}

fn nothing_selected(mode: Mode, sel: &crate::scene::Selection) -> bool {
    match mode {
        Mode::Vertex => sel.vertices.is_empty(),
        Mode::Edge => sel.edges.is_empty(),
        Mode::Polygon => sel.faces.is_empty(),
        Mode::Item | Mode::Center | Mode::Pivot => false,
    }
}

impl Editor {
    fn clipboard_source(&mut self, what: &str) -> Result<Taken> {
        self.require_idle()?;
        if self.selection_start.is_some() {
            return Err(format!("Finish the selection gesture before {what}"));
        }
        let mode = self.scene.selection.mode;
        if mode == Mode::Item {
            return Err(format!(
                "{what} works on vertices, edges or polygons; for items use Copy, or Duplicate"
            ));
        }
        if self.scene.active().is_some_and(crate::Item::is_cloth) {
            // What the app does on every redraw: a script that changes the
            // cloth or the frame and copies at once gets the change too.
            self.physics_sync_now();
            self.physics_show_current(false);
        }
        let item = self
            .scene
            .active()
            .filter(|i| i.is_mesh())
            .ok_or_else(|| format!("Select a mesh before {what}"))?;
        let shown = self.shown_shape(item);
        let mesh = if nothing_selected(mode, &shown.selection) {
            // Nothing selected = everything: the whole mesh, as it is shown.
            let mut whole = shown.mesh.into_owned();
            if !shown.gone.is_empty() {
                whole.remove_faces(&shown.gone)?;
            }
            whole
        } else {
            copied(&shown.mesh, mode, &shown.selection, &shown.gone)?
        };
        if mesh.vertices.is_empty() {
            return Err(format!(
                "The mesh is empty; nothing to {}",
                what.to_lowercase()
            ));
        }
        let world = self.scene.world_matrix(item.id)?;
        Ok(Taken {
            item: item.id,
            mode,
            mesh: transformed(mesh, world),
            from_stack: shown.from_stack,
        })
    }

    /// Copy: the clipboard takes the selection; the scene doesn't change.
    pub fn copy_selection(&mut self) -> Result<()> {
        if self.scene.selection.mode == Mode::Item {
            return self.copy_items();
        }
        let Taken { mode, mesh, .. } = self.clipboard_source("Copy")?;
        self.clipboard = Some(Arc::new(Clipboard {
            mode,
            mesh,
            items: None,
        }));
        // Deselect Elements after Copying (Preferences > Mesh Items).
        if crate::user_defaults::current().deselect_after_copy {
            let before = self.scene.clone();
            let sel = &mut self.scene.selection;
            sel.vertices.clear();
            sel.edges.clear();
            sel.faces.clear();
            sel.on_stack = None;
            if before != self.scene {
                self.record("Copy".into(), before);
            }
        }
        Ok(())
    }

    pub(crate) fn cut_selection(&mut self) -> Result<()> {
        let Taken {
            item,
            mode,
            mesh,
            from_stack,
        } = self.clipboard_source("Cut")?;
        if from_stack {
            self.clipboard = Some(Arc::new(Clipboard {
                mode,
                mesh,
                items: None,
            }));
            self.stack_selection_note = Some(CUT_ONLY_COPIED.into());
            return Ok(());
        }
        let source = &self.scene.active().ok_or("Select a mesh")?.mesh;
        let rest = cut_away(source, mode, &self.scene.selection)?;
        let before = self.scene.clone();
        let ids_before = self.identities.current.clone();
        self.scene.active_mut().ok_or("Select a mesh")?.mesh = rest.into();
        let sel = &mut self.scene.selection;
        sel.vertices.clear();
        sel.edges.clear();
        sel.faces.clear();
        if let Err(e) = self
            .scene
            .validate()
            .and_then(|()| self.identities.invalidate_mesh(&self.scene, item))
        {
            self.scene = before;
            self.identities.current = ids_before;
            return Err(e);
        }
        self.clipboard = Some(Arc::new(Clipboard {
            mode,
            mesh,
            items: None,
        }));
        self.record("Cut".into(), before);
        Ok(())
    }

    /// Paste (`placement` None: where it was copied) or one Paste Tool copy.
    pub(crate) fn paste(&mut self, placement: Option<PastePlacement>) -> Result<()> {
        self.require_idle()?;
        if self.selection_start.is_some() {
            return Err("Finish the selection gesture before Paste".into());
        }
        let clip = self
            .clipboard
            .clone()
            .ok_or("Nothing to paste; Cut or Copy first")?;
        if let Some(items) = &clip.items {
            return self.paste_items((**items).clone(), placement);
        }
        let mut mesh = clip.mesh.clone();
        if let Some(p) = placement {
            if !(p.center.is_finite() && p.size.is_finite() && p.bias.is_finite())
                || p.size.min_element() <= 0.
            {
                return Err("Paste Tool: Size must be above 0% and values finite".into());
            }
            let (lo, hi) = mesh.vertices.iter().fold(
                (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
                |(lo, hi), v| (lo.min(*v), hi.max(*v)),
            );
            let mid = (lo + hi) / 2.;
            for v in &mut mesh.vertices {
                *v = p.center + (*v - mid) * p.size + p.bias;
            }
        }
        let before = self.scene.clone();
        let ids_before = self.identities.current.clone();
        let mut scene = self.scene.clone();
        let target = match scene.active().filter(|i| i.is_mesh() && scene.shows(i)) {
            Some(i) => i.id,
            None => {
                let next = scene.next_id.max(self.next_item_id);
                if next >= u64::MAX - 1 || scene.items.len() >= crate::MAX_SCENE_ITEMS {
                    return Err("Scene item/identity budget exhausted".into());
                }
                scene.next_id = next;
                scene.new_mesh()?;
                scene.active().ok_or("Missing new mesh")?.id
            }
        };
        let world = scene.world_matrix(target)?;
        if world.determinant().abs() < 1e-15 {
            return Err("The mesh's transform is flat; Paste can't place geometry in it".into());
        }
        let local = transformed(mesh, world.inverse());
        let item = scene.item_mut(target).ok_or("Missing paste target")?;
        let (points, faces) = (
            item.mesh.vertices.len() as u32,
            item.mesh.faces.len() as u32,
        );
        let (added_points, added_faces) = (local.vertices.len() as u32, local.faces.len() as u32);
        let edges: Vec<(u32, u32)> = if clip.mode == Mode::Edge {
            // Every edge of what was copied: the copied lines, or every
            // edge of a whole mesh copied with nothing selected.
            let spans: BTreeSet<(u32, u32)> = (0..local.faces.len())
                .flat_map(|f| local.element_spans(f).collect::<Vec<_>>())
                .map(|(a, b)| (a.min(b) + points, a.max(b) + points))
                .collect();
            spans.into_iter().collect()
        } else {
            Vec::new()
        };
        crate::append_mesh(&mut item.mesh, local)?;
        // Copy and Paste preferences: whether the old selection goes first
        // and whether the pasted elements are selected (both on so far).
        let rules = crate::user_defaults::current();
        if scene.selection.mode != clip.mode || rules.deselect_before_paste {
            scene.selection.vertices.clear();
            scene.selection.edges.clear();
            scene.selection.faces.clear();
        }
        scene.selection.mode = clip.mode;
        if rules.select_pasted {
            match clip.mode {
                Mode::Vertex => scene
                    .selection
                    .vertices
                    .extend(points..points + added_points),
                Mode::Edge => scene.selection.edges.extend(edges),
                _ => scene.selection.faces.extend(faces..faces + added_faces),
            }
        }
        self.scene = scene;
        self.next_item_id = self.next_item_id.max(self.scene.next_id);
        if let Err(e) = self
            .scene
            .validate()
            .and_then(|()| self.identities.invalidate_mesh(&self.scene, target))
        {
            self.scene = before;
            self.identities.current = ids_before;
            return Err(e);
        }
        self.record(
            if placement.is_some() {
                "Paste Tool"
            } else {
                "Paste"
            }
            .into(),
            before,
        );
        Ok(())
    }
}
