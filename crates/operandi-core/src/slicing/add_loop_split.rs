//! Add Loop's entry point with every option (ME-T08). The placement
//! itself lives in `edges/edge_insert.rs`; with Split on, the cut is made
//! by Loop Slice's engine, which already has Split, Cap Sections and Gap
//! (AL-Q02). Keep Quads changes nothing on Add Loop (AL-Q01, measured: a
//! loop's stops are the same with it on or off, and a straight ring never
//! turns a corner). This sits in the
//! slicing area so edges never reach up into slicing.
use super::loop_slice_select::{added, renumbered};
use super::slice::{LoopSliceCut, RingReach, loop_slice_cut};
use crate::edge_insert::{
    EdgeInsertOptions, add_loop_placed, add_loop_preflight, clamp_t, placements,
};
use crate::{Mesh, Mode, Result};
use std::collections::BTreeSet;

/// Add a loop through the band crossing `a`–`b` at `t`, with every Add
/// Loop option. Returns the mesh and the new edges of every loop.
pub fn add_loop_with(
    mesh: &Mesh,
    a: u32,
    b: u32,
    t: f64,
    options: &EdgeInsertOptions,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    add_loop_cut(mesh, (a, b), t, options, None).map(|r| (r.mesh, r.new_edges))
}

/// `add_loop_with`, cutting only the polygons `within` when given (SAS-30).
/// The pieces named are the new polygons; without Split the cut ones keep
/// their numbers.
fn add_loop_cut(
    mesh: &Mesh,
    (a, b): (u32, u32),
    t: f64,
    options: &EdgeInsertOptions,
    within: Option<&BTreeSet<usize>>,
) -> Result<LoopSliceCut> {
    if options.split {
        add_loop_preflight(mesh, a, b, t, options, within)?;
        return add_loop_sliced(mesh, (a, b), t, options, within);
    }
    let (out, new_edges) = add_loop_placed(mesh, a, b, t, options, within)?;
    let pieces = (mesh.faces.len() as u32..out.faces.len() as u32).collect();
    Ok(LoopSliceCut {
        mesh: out,
        new_edges,
        pieces,
        faces_after: None,
    })
}

/// Add Loop with Split: the same cut made by Loop Slice's
/// engine, which already has those options (and Cap Sections and Gap),
/// with the ring's edge as its one ring and Add Loop's placements.
fn add_loop_sliced(
    mesh: &Mesh,
    (a, b): (u32, u32),
    t: f64,
    o: &EdgeInsertOptions,
    within: Option<&BTreeSet<usize>>,
) -> Result<LoopSliceCut> {
    let (t1, t2) = placements(mesh, a, b, t, o);
    // At the middle Both Sides' two loops coincide and one is made (AL-05).
    let limit = |t| if o.absolute { clamp_t(t) } else { t };
    let both = o.both_sides && (limit(t1) - limit(t2)).abs() >= 1e-9;
    let mut positions = vec![t];
    let mut distances = Vec::new();
    if o.absolute {
        distances.push((o.distance1, o.from_end));
        if both {
            distances.push((o.distance2, !o.from_end));
        }
    } else if both {
        positions.push(1. - t);
    }
    let slice = crate::LoopSlice {
        positions,
        distances,
        rings: vec![(a, b)],
        preserve_curvature: o.preserve_curvature,
        tension: o.tension,
        split: o.split,
        cap_sections: o.cap_sections,
        gap: if o.split { o.gap } else { 0. },
        ..Default::default()
    };
    let reach = within.map_or(RingReach::Picked, RingReach::Within);
    loop_slice_cut(mesh, &slice, &[], reach)
}

impl crate::Editor {
    /// The Add Loop tool on the active mesh. With polygons selected in
    /// Polygon mode, only those are cut, and what the loop made is added to
    /// the selection: its points, its edges and the pieces (SAS-30, 32).
    pub(crate) fn add_edge_loop(
        &mut self,
        a: u32,
        b: u32,
        t: f64,
        options: &EdgeInsertOptions,
    ) -> Result<()> {
        self.add_loop_on_active((a, b), t, options, true)
    }

    /// Add Loop through the whole ring, whatever is selected (Topology Pen,
    /// and the command without options).
    pub(crate) fn add_edge_loop_whole_ring(&mut self, a: u32, b: u32, t: f64) -> Result<()> {
        self.add_loop_on_active((a, b), t, &Default::default(), false)
    }

    fn add_loop_on_active(
        &mut self,
        (a, b): (u32, u32),
        t: f64,
        options: &EdgeInsertOptions,
        keep_to_selection: bool,
    ) -> Result<()> {
        let item = self.edge_insert_target("Add Loop")?;
        let options = self.local_insert_options(item, options);
        let mesh = &self.scene.active().ok_or("Select a mesh")?.mesh;
        let s = &self.scene.selection;
        let within: Option<BTreeSet<usize>> =
            (keep_to_selection && s.mode == Mode::Polygon && !s.faces.is_empty())
                .then(|| s.faces.iter().map(|&f| f as usize).collect());
        if let Some(within) = &within
            && !(mesh.edge_faces().get(&crate::topology::edge_key(a, b)))
                .is_some_and(|faces| faces.iter().any(|f| within.contains(f)))
        {
            return Err(
                "Add Loop cuts only the selected polygons: click one of their edges".into(),
            );
        }
        let old_points = mesh.vertices.len() as u32;
        let made = add_loop_cut(mesh, (a, b), t, &options, within.as_ref())?;
        let points = old_points..made.mesh.vertices.len() as u32;
        let (edges, pieces, after) = (made.new_edges, made.pieces, made.faces_after);
        self.publish_edge_edit_selecting(item, made.mesh, "Add Loop", |s| {
            if let Some(after) = &after {
                s.faces = renumbered(&s.faces, after).into();
            }
            if within.is_some() {
                s.vertices = added(&s.vertices, points).into();
                s.edges = added(&s.edges, edges).into();
                s.faces = added(&s.faces, pieces).into();
            } else if s.mode == Mode::Edge {
                s.edges = edges.into();
            }
        })
    }
}
