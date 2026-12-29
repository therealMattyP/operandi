//! Select More in Vertex and Edge modes (SMR-01..12): which edge comes next
//! at the point a walk has reached. Only connectivity and the polygons'
//! corner counts matter, never angles (SMR-04). Select Loop is a different
//! walk on purpose (SMR-15), and so are Select Between's steps.
use super::selection_continuation::Topology;
use crate::{Mode, Result};

/// Where a walk stands, ready for its next step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// Arrived at point `at` along `edge`.
    Path { edge: usize, at: u32 },
    /// Crossing polygons side to side: `edge` leads into `face`, or into
    /// nothing at the end of the ring.
    Ring { edge: usize, face: Option<usize> },
}

/// The element one gap past the last pick. The gap is the shortest way
/// along a walk from `previous` to `last` (SMR-10, SMR-12).
pub(super) fn next_pick(
    topology: &Topology,
    mode: Mode,
    previous: usize,
    last: usize,
) -> Result<usize> {
    let (stride, mut way) = shortest_way(topology, mode, previous, last)?;
    let mut element = last;
    // The walk may pass the point where a loop closes (SMR-11); the caller
    // stops only when it lands on something already selected.
    for _ in 0..stride {
        (way, element) = topology
            .advance(mode, way)
            .ok_or("Select More: the loop ends before the next element")?;
    }
    Ok(element)
}

fn shortest_way(
    topology: &Topology,
    mode: Mode,
    previous: usize,
    last: usize,
) -> Result<(usize, Way)> {
    // Edges that meet at a point give the direction themselves, also where
    // the walk would have turned the other way there (SMR-03).
    if mode == Mode::Edge
        && let Some(at) = topology.far_end(previous, last)
    {
        return Ok((1, Way::Path { edge: last, at }));
    }
    let limit = topology.component_count(mode);
    let mut best: Option<(usize, Way)> = None;
    let mut tied = false;
    for (mut way, mut element, mut stride) in topology.starts(mode, previous) {
        // A walk can end up circling without coming back to its start;
        // the marker, moved ever further on, notices.
        let (mut marker, mut move_marker_at) = (way, 1);
        while element != last {
            if stride >= best.map_or(limit, |(shortest, _)| shortest) {
                break;
            }
            let Some((next_way, next_element)) = topology.advance(mode, way) else {
                break;
            };
            if next_way == marker {
                break;
            }
            (way, element) = (next_way, next_element);
            stride += 1;
            if stride == move_marker_at {
                marker = way;
                move_marker_at *= 2;
            }
        }
        if element != last {
            continue;
        }
        match best {
            Some((shortest, _)) if shortest < stride => {}
            Some((shortest, _)) if shortest == stride => tied = true,
            _ => {
                best = Some((stride, way));
                tied = false;
            }
        }
    }
    if tied {
        return Err("Select More: the last two picks are equally far apart both ways around; pick a nearer pair".into());
    }
    best.ok_or_else(|| "Select More: the last two picks are not on one loop or ring".into())
}

impl Topology {
    fn component_count(&self, mode: Mode) -> usize {
        match mode {
            Mode::Vertex => self.vertex_edges.len(),
            _ => self.edges.len(),
        }
    }

    /// Every way to leave `element`, with the element each stands on and the
    /// steps taken so far.
    fn starts(&self, mode: Mode, element: usize) -> Vec<(Way, usize, usize)> {
        if mode == Mode::Vertex {
            return self.vertex_edges[element]
                .iter()
                .map(|&edge| {
                    let at = self.other_end(edge, element as u32);
                    (Way::Path { edge, at }, at as usize, 1)
                })
                .collect();
        }
        let edge = element;
        let (a, b) = self.edges[edge];
        let paths = [a, b].map(|at| Way::Path { edge, at });
        let rings = self.edge_faces[edge].iter().map(|&f| Way::Ring {
            edge,
            face: Some(f),
        });
        paths
            .into_iter()
            .chain(rings)
            .map(|way| (way, edge, 0))
            .collect()
    }

    /// One step on, with the element it lands on.
    fn advance(&self, mode: Mode, way: Way) -> Option<(Way, usize)> {
        match way {
            Way::Path { edge, at } => {
                let edge = self.next_on_path(edge, at)?;
                let at = self.other_end(edge, at);
                let element = if mode == Mode::Vertex {
                    at as usize
                } else {
                    edge
                };
                Some((Way::Path { edge, at }, element))
            }
            Way::Ring { edge, face } => {
                let face = face?;
                let edge = self.opposite_in(face, edge)?;
                let face = self.other_face(edge, face);
                Some((Way::Ring { edge, face }, edge))
            }
        }
    }

    /// If the two edges meet at a point, the other end of `last`.
    fn far_end(&self, previous: usize, last: usize) -> Option<u32> {
        let (a, b) = self.edges[previous];
        let (c, d) = self.edges[last];
        if previous == last {
            None
        } else if c == a || c == b {
            Some(d)
        } else if d == a || d == b {
            Some(c)
        } else {
            None
        }
    }

    /// The next edge of a walk that arrives at `at` along `edge` (SMR-03).
    fn next_on_path(&self, edge: usize, at: u32) -> Option<usize> {
        // Curves, edges with three or more polygons and points where the
        // polygons don't form one fan were not measured: the older rule.
        self.measured_step(edge, at)
            .unwrap_or_else(|| self.continue_loop(edge, at))
    }

    /// `None` where SMR-03 doesn't apply.
    fn measured_step(&self, edge: usize, at: u32) -> Option<Option<usize>> {
        let edges_here = self.vertex_edges[at as usize].len();
        match *self.edge_faces[edge].as_slice() {
            // Following an open border: its next edge.
            [face] => {
                let fan = self.edges_around(edge, at, face)?;
                (fan.len() + 1 == edges_here).then(|| fan.last().copied())
            }
            [a, b] if a != b => {
                let (one, other) = (
                    self.edges_around(edge, at, a)?,
                    self.edges_around(edge, at, b)?,
                );
                let inside = one.last() == Some(&edge);
                if inside {
                    // The fan closes on `edge` itself.
                    if one.len() != edges_here {
                        return None;
                    }
                    // An even count makes both sides meet at the opposite edge.
                    let half = edges_here / 2;
                    let side =
                        if edges_here.is_multiple_of(2) || self.turn_side(edge, at, a, b)? == a {
                            one
                        } else {
                            other
                        };
                    return Some(half.checked_sub(1).map(|i| side[i]));
                }
                // Arriving at an open border from inside: turn onto it.
                if one.len() + other.len() + 1 != edges_here {
                    return None;
                }
                let side = if self.turn_side(edge, at, a, b)? == a {
                    one
                } else {
                    other
                };
                Some(side.last().copied())
            }
            _ => None,
        }
    }

    /// The edges met going round `at` from `edge`, first across `face`, up to
    /// an open border or back to `edge` (which then ends the list). `None`
    /// at an edge or polygon the walk can't cross plainly.
    fn edges_around(&self, edge: usize, at: u32, mut face: usize) -> Option<Vec<usize>> {
        let mut met = Vec::new();
        let mut current = edge;
        while met.len() < self.vertex_edges[at as usize].len() {
            let mut here = self.face_edges[face]
                .iter()
                .copied()
                .filter(|&e| e != current && (self.edges[e].0 == at || self.edges[e].1 == at));
            current = match (here.next(), here.next()) {
                (Some(e), None) => e,
                _ => return None,
            };
            met.push(current);
            if current == edge || self.edge_faces[current].len() == 1 {
                return Some(met);
            }
            face = self.other_face(current, face)?;
        }
        None
    }

    /// Which of the two polygons beside `edge` the walk turns toward: the one
    /// with more corners, or the left one seen from outside (SMR-03).
    fn turn_side(&self, edge: usize, at: u32, a: usize, b: usize) -> Option<usize> {
        match self.face_edges[a].len().cmp(&self.face_edges[b].len()) {
            std::cmp::Ordering::Greater => Some(a),
            std::cmp::Ordering::Less => Some(b),
            // Corners run counterclockwise seen from outside, so the left
            // polygon is the one that runs along `edge` toward `at`. Flipped
            // neighbours have no left.
            std::cmp::Ordering::Equal => {
                match (self.runs_toward(a, edge, at), self.runs_toward(b, edge, at)) {
                    (true, false) => Some(a),
                    (false, true) => Some(b),
                    _ => None,
                }
            }
        }
    }

    /// Whether `face`'s corner order passes along `edge` toward `at`.
    fn runs_toward(&self, face: usize, edge: usize, at: u32) -> bool {
        let sides = &self.face_edges[face];
        sides.iter().position(|&e| e == edge).is_some_and(|i| {
            let (a, b) = self.edges[sides[(i + 1) % sides.len()]];
            a == at || b == at
        })
    }
}
