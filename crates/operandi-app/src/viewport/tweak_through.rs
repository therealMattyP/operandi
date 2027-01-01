//! What Element Move grabs with Always Raycast off, where the far side is in
//! reach: near and far points and edges alike, and everything that lines up
//! under the pointer (EMV-20..26).
use super::tweak_view::{ElementSearch, TweakPick};
use super::wireframe_click::SAME_EDGE_DISTANCE;
use super::*;
use operandi_core::{TweakElement, TweakMode};

/// Points this close together on screen, in pixels, count as exactly lined
/// up (EMV-23), as for edges.
const LINED_UP: f32 = SAME_EDGE_DISTANCE;

impl Operandi {
    /// The grab at `p` among `wires`, the points and edges within reach.
    /// Nothing hides any of them.
    pub(super) fn pick_through(
        &self,
        p: Pos2,
        wires: &PickCandidates,
        mode: TweakMode,
    ) -> Option<TweakPick> {
        let nearest = self.nearest_candidate(p, wires, |_| true)?;
        let mut pick = self.pick_on_wire(p, wires, nearest)?;
        let grabbed = match pick.grab.element {
            // EMV-21: Mode Vertex takes every point within reach.
            TweakElement::Vertex(_) if mode == TweakMode::Vertex => {
                points_where(wires, |q| q.distance(p) < self.pick_radius())
            }
            // EMV-20/23: the closest point and those lined up with it.
            TweakElement::Vertex(v) => {
                let on = wires
                    .points
                    .iter()
                    .find(|c| (c.0, c.1) == (nearest.0, v))?
                    .2;
                points_where(wires, |q| q.distance(on) <= LINED_UP)
            }
            _ => closest_edges(p, wires),
        };
        // One drag edits one mesh.
        let grabbed = grabbed.into_iter().filter(|g| g.0 == pick.grab.item);
        let mut elements: Vec<TweakElement> = grabbed.map(|g| g.1).collect();
        if !mode.grabs_vertices() && !mode.grabs_edges() {
            let item = self.grabbed_item(pick.grab.item)?;
            elements = polygons_at(&item.mesh, &elements);
            pick.grab.element = *elements.first()?;
        }
        elements.retain(|&e| e != pick.grab.element);
        pick.more = elements;
        Some(pick)
    }

    /// Of the points or edges lined up under `p` in a reach-through `pick`,
    /// the one nearest the eye alone: the Element Action Center takes one
    /// element (ELP-21, our own rule).
    pub(super) fn front_of_lined_up(&self, p: Pos2, r: Rect, pick: TweakPick) -> TweakPick {
        if pick.more.is_empty() {
            return pick;
        }
        let item = pick.grab.item;
        let search = ElementSearch {
            mode: TweakMode::AutoCenter,
            ids: &[item],
            only: &[],
            through: true,
        };
        let wires = self.element_candidates(p, r, &search);
        let (_, _, _, forward) = self.camera.basis();
        let lined_up = pick.elements().filter_map(|element| {
            let component = match element {
                TweakElement::Vertex(v) => Component::Vertex(v),
                TweakElement::Edge(a, b) => Component::Edge(a, b),
                TweakElement::Polygon(_) => return None,
            };
            self.pick_on_wire(p, &wires, (item, component))
        });
        let front = lined_up.min_by(|x, y| x.at.dot(forward).total_cmp(&y.at.dot(forward)));
        front.unwrap_or(TweakPick {
            more: Vec::new(),
            ..pick
        })
    }
}

fn points_where(wires: &PickCandidates, wanted: impl Fn(Pos2) -> bool) -> Vec<(u64, TweakElement)> {
    let points = wires.points.iter().filter(|c| wanted(c.2));
    points.map(|c| (c.0, TweakElement::Vertex(c.1))).collect()
}

/// EMV-22: the edge closest to `p` on screen, whatever its depth, with those
/// equally close.
fn closest_edges(p: Pos2, wires: &PickCandidates) -> Vec<(u64, TweakElement)> {
    let distance = |ends: &[(Pos2, f64); 2]| input::segment_distance(p, ends[0].0, ends[1].0);
    let distances = wires.edges.iter().map(|c| distance(&c.3));
    let limit = distances.fold(f32::INFINITY, f32::min) + SAME_EDGE_DISTANCE;
    let mut out = Vec::new();
    for (item, a, b, ends, _) in &wires.edges {
        let edge = (*item, TweakElement::Edge(*a, *b));
        // A smooth edge is several drawn pieces of one edge.
        if distance(ends) <= limit && !out.contains(&edge) {
            out.push(edge);
        }
    }
    out
}

/// EMV-25: every polygon that shares one of `wires`, each once.
fn polygons_at(mesh: &operandi_core::Mesh, wires: &[TweakElement]) -> Vec<TweakElement> {
    let (faces, edge_faces) = (mesh.point_faces(), mesh.edge_faces());
    let mut out: Vec<u32> = Vec::new();
    for wire in wires {
        match *wire {
            TweakElement::Vertex(v) => out.extend(faces.of(v)),
            TweakElement::Edge(a, b) => {
                let sides = edge_faces.get(&(a.min(b), a.max(b)));
                out.extend(sides.into_iter().flatten().map(|&f| f as u32));
            }
            TweakElement::Polygon(f) => out.push(f),
        }
    }
    out.sort_unstable();
    out.dedup();
    out.into_iter().map(TweakElement::Polygon).collect()
}
