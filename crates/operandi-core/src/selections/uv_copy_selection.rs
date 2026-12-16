//! Picking single UV copies in a UV view (#758; spec
//! uv-component-pick-copy UVP-01..11).
//!
//! A seam point has several UV positions ("copies"), one per island side.
//! A pick in a 3D view selects the point, so every copy follows it
//! (UVP-02). A pick in a UV view selects only the copy under the pointer
//! (UVP-01): the point joins `Selection::vertices` (so 3D views and 3D
//! tools see it, UVP-03) and `Selection::uv_copies` remembers which of its
//! corners were picked. UV tools then move only those corners' UVs
//! (UVP-08, through `uv_pipe::map_selection`).
//!
//! The record is trusted only while the point list is the one it was made
//! for: a selection change that doesn't know about copies (Select All,
//! Grow, a mode change ...) turns every copy pick into a whole point, the
//! safe reading. 3D clicks keep the other points' copy picks
//! (`carry_uv_copies`, UVP-06).
//!
//! Provisional (docs/SPECIFICATION_QUESTIONS.md, #758):
//! - UVP-Q03: Ctrl-picking one copy of a point selected whole (in 3D)
//!   leaves the point selected whole.
//! - UVP-09: a pick takes every copy of the point drawn at the picked
//!   spot, since they can't be told apart.
//! - Not saved: a reopened scene has the points selected whole.
use crate::selections::shared_list::SharedList;
use crate::{Component, Mode, Result, Selection};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

type Edge = (u32, u32);

/// The UV sides picked for selected mesh edges, on one map.
#[derive(Debug, PartialEq, Eq)]
pub struct UvEdgePicks {
    item: Option<u64>,
    map: String,
    edges: SharedList<Edge>,
    faces: Arc<BTreeMap<Edge, u32>>,
}

impl UvEdgePicks {
    pub fn face(&self, edge: Edge) -> Option<u32> {
        self.faces.get(&edge).copied()
    }
}

impl Selection {
    pub fn uv_edge_picks(&self, map: &str) -> Option<&Arc<UvEdgePicks>> {
        self.uv_edge_picks.as_ref().filter(|picks| {
            self.mode == Mode::Edge
                && self.item == picks.item
                && map == picks.map
                && SharedList::same(&self.edges, &picks.edges)
        })
    }

    /// Selection gestures can reorder the same edges when symmetry is on.
    pub(crate) fn carry_uv_edge_pick_order(&mut self, before: &SharedList<Edge>) {
        if let Some(picks) = &self.uv_edge_picks
            && SharedList::same(before, &picks.edges)
            && !SharedList::same(before, &self.edges)
        {
            self.uv_edge_picks = Some(Arc::new(UvEdgePicks {
                item: picks.item,
                map: picks.map.clone(),
                edges: self.edges.clone(),
                faces: picks.faces.clone(),
            }));
        }
    }
}

impl crate::Editor {
    /// Record the picked UV faces as part of the edge selection gesture.
    pub(crate) fn remember_uv_edge_picks(
        &mut self,
        map: String,
        previous: Option<Arc<UvEdgePicks>>,
        remove: bool,
        hits: Vec<(Edge, u32)>,
    ) -> Result<()> {
        self.require_idle()?;
        let sel = &mut self.scene.selection;
        let mut faces = previous.map_or_else(Arc::default, |picks| picks.faces.clone());
        sel.uv_edge_picks = None;
        let picked_faces = Arc::make_mut(&mut faces);
        for (edge, face) in hits {
            if remove {
                picked_faces.remove(&edge);
            } else {
                picked_faces.insert(edge, face);
            }
        }
        sel.uv_edge_picks = (sel.mode == Mode::Edge && !sel.edges.is_empty() && !faces.is_empty())
            .then(|| {
                Arc::new(UvEdgePicks {
                    item: sel.item,
                    map,
                    edges: sel.edges.clone(),
                    faces,
                })
            });
        Ok(())
    }
}

/// One polygon corner: (polygon, corner index in the polygon).
pub type Corner = (u32, u32);

/// Whether the UV copy at polygon `face`, corner `corner` of a selected
/// `point` is selected, given `uv_copy_picks`: the point is selected
/// whole, or that copy was picked.
pub fn corner_picked(
    picks: Option<&BTreeMap<u32, BTreeSet<Corner>>>,
    point: u32,
    face: u32,
    corner: u32,
) -> bool {
    picks
        .and_then(|m| m.get(&point))
        .is_none_or(|c| c.contains(&(face, corner)))
}

/// Points selected as some of their UV copies.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UvCopyPick {
    /// `Selection::vertices` when the record was made; the record holds
    /// only while it is unchanged.
    vertices: SharedList<u32>,
    /// For each point picked by copy, the corners of the picked copies.
    corners: BTreeMap<u32, BTreeSet<Corner>>,
}

/// A UV view pick of one UV copy (`Command::SelectUvCopy`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UvCopyClick {
    pub item: u64,
    pub point: u32,
    /// The copy's corners: every corner of `point` drawn at the picked
    /// spot (UVP-09).
    pub corners: Vec<Corner>,
    pub replace: bool,
    pub remove: bool,
}

impl Selection {
    /// The copy record, when it still describes this selection.
    fn live_uv_copies(&self) -> Option<&UvCopyPick> {
        self.uv_copies
            .as_deref()
            .filter(|c| self.mode == Mode::Vertex && c.vertices == self.vertices)
    }

    /// The points selected by UV copy only, with their picked corners.
    /// Points not in it are selected whole (or not at all). Look it up
    /// once per pass: checking that it is current reads the point list.
    pub fn uv_copy_picks(&self) -> Option<&BTreeMap<u32, BTreeSet<Corner>>> {
        self.live_uv_copies().map(|c| &c.corners)
    }

    /// The live copy picks, to hand to `carry_uv_copies` after a selection
    /// change.
    pub(crate) fn take_uv_copies(&self) -> Option<BTreeMap<u32, BTreeSet<Corner>>> {
        self.live_uv_copies().map(|c| c.corners.clone())
    }

    /// After a 3D pick of `hit`: the copy picks of points still selected
    /// carry over, except the picked point, which is now whole (UVP-02,
    /// UVP-06).
    pub(crate) fn carry_uv_copies(
        &mut self,
        before: Option<BTreeMap<u32, BTreeSet<Corner>>>,
        hit: Component,
    ) {
        let mut corners = before.unwrap_or_default();
        if let Component::Vertex(v) = hit {
            corners.remove(&v);
        }
        corners.retain(|v, _| self.vertices.contains(v));
        self.set_uv_copies(corners);
    }

    fn set_uv_copies(&mut self, corners: BTreeMap<u32, BTreeSet<Corner>>) {
        self.uv_copies = (!corners.is_empty() && self.mode == Mode::Vertex).then(|| {
            Box::new(UvCopyPick {
                vertices: self.vertices.clone(),
                corners,
            })
        });
    }

    /// Apply a UV copy pick (UVP-01, UVP-04, UVP-05) to this selection,
    /// already in Vertex mode on the picked item.
    fn pick_uv_copy(&mut self, click: &UvCopyClick) {
        let mut corners = self.take_uv_copies().unwrap_or_default();
        let mut points: Vec<u32> = self.vertices.iter().copied().collect();
        let picked: BTreeSet<Corner> = click.corners.iter().copied().collect();
        let p = click.point;
        let had = points.contains(&p);
        if click.replace {
            points = vec![p];
            corners = BTreeMap::from([(p, picked)]);
        } else if click.remove {
            // A point selected whole stays whole (UVP-Q03, provisional).
            if let Some(left) = corners.get_mut(&p) {
                left.retain(|c| !picked.contains(c));
                if left.is_empty() {
                    corners.remove(&p);
                    points.retain(|&v| v != p);
                }
            }
        } else if !had {
            points.push(p);
            corners.insert(p, picked);
        } else if let Some(have) = corners.get_mut(&p) {
            have.extend(picked);
        }
        self.vertices = points.into_iter().collect();
        self.set_uv_copies(corners);
    }
}

impl crate::Editor {
    /// `Command::SelectUvCopy`: one selection step (or part of a paint or
    /// lasso gesture between Begin/EndSelection).
    pub(crate) fn select_uv_copy(&mut self, click: UvCopyClick) -> Result<()> {
        self.require_idle()?;
        let sel = &self.scene.selection;
        if sel.mode != Mode::Vertex || sel.item != Some(click.item) {
            return Err("UV copies are picked in Vertex mode on the active mesh".into());
        }
        let item = self.scene.active().ok_or("Select a mesh")?;
        let mesh = &item.mesh;
        let valid = (click.point as usize) < mesh.vertices.len()
            && click.corners.iter().all(|&(f, c)| {
                mesh.faces
                    .get(f as usize)
                    .and_then(|face| face.vertices.get(c as usize))
                    == Some(&click.point)
            });
        if !valid {
            return Err("Invalid UV copy pick".into());
        }
        let before = self.selection_start.is_none().then(|| self.scene.clone());
        self.scene.selection.pick_uv_copy(&click);
        if let Some(before) = before
            && self.scene != before
        {
            self.record_selection("Selection".into(), before);
        }
        Ok(())
    }
}
