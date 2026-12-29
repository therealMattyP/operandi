//! The separate solids inside one Boolean input (booleans/BOOLEAN-TYPES.md,
//! BTY-xx): a mesh can hold several closed pieces that run into each other.
//! Union All joins them (BTY-01), and a driver's count as one solid (BTY-12).
use crate::boolean::{
    Gathered, Input, Tri, bbox, boolmesh_union, closed, engines_agree, guarded, manifold_join,
    volume_slack,
};
use crate::{Mesh, Result};
use glam::DVec3;

/// Slack in telling whether two pieces' boxes touch, as a share of the
/// input's size. Too much only costs an extra engine step.
const TOUCH_SHARE: f64 = 1e-9;
/// How much of a full turn a shell must fill, seen from a point, for the
/// point to be inside it (0 outside, 1 inside, a half on the surface).
const INSIDE: f64 = 0.5;

/// One connected piece of an input, in world space.
struct Piece {
    faces: Vec<usize>,
    lo: DVec3,
    hi: DVec3,
    volume: f64,
}

/// `input`'s solids: each connected piece, together with the walls of the
/// cavities inside it. In the order their first polygon has in the mesh.
/// The pieces aren't checked here; `preflight` does that.
pub(crate) fn solids(g: &Gathered, input: &Input) -> Vec<Vec<usize>> {
    merged(g, input).into_iter().map(|p| p.faces).collect()
}

/// [`solids`], with each stray piece that has no volume (a flat polygon, a
/// line) by itself after them, for picking out the ones that take part.
pub(crate) fn parts(g: &Gathered, input: &Input) -> Vec<Vec<usize>> {
    let (outer, flat) = sorted_out(g, input);
    outer.into_iter().map(|p| p.faces).chain(flat).collect()
}

/// `input` as the fewest inputs in which no two solids touch, so each one
/// can go into the engines whole. A later solid is never in an earlier
/// layer than one it touches: layers joined in order keep the mesh's order
/// (BTY-06).
pub(crate) fn layers(g: &Gathered, input: &Input) -> Vec<Input> {
    let pieces = merged(g, input);
    let earlier = touching_earlier(&pieces);
    let mut layer_of = vec![0; pieces.len()];
    for i in 0..pieces.len() {
        layer_of[i] = earlier[i]
            .iter()
            .map(|&j| layer_of[j] + 1)
            .max()
            .unwrap_or(0);
    }
    let count = layer_of.iter().max().map_or(0, |&l| l + 1);
    let mut faces = vec![Vec::new(); count];
    for (piece, layer) in pieces.into_iter().zip(layer_of) {
        faces[layer].extend(piece.faces);
    }
    faces
        .into_iter()
        .map(|mut faces| {
            faces.sort_unstable();
            input.with_faces(faces)
        })
        .collect()
}

/// For each piece, the pieces before it whose boxes touch its own.
fn touching_earlier(pieces: &[Piece]) -> Vec<Vec<usize>> {
    let corners: Vec<DVec3> = pieces.iter().flat_map(|p| [p.lo, p.hi]).collect();
    let mut earlier = vec![Vec::new(); pieces.len()];
    if corners.is_empty() {
        return earlier;
    }
    let (lo, hi) = bbox(&corners);
    let slack = (hi - lo).length() * TOUCH_SHARE;
    // Sweep along x, so many small parts don't all meet each other.
    let mut order: Vec<usize> = (0..pieces.len()).collect();
    order.sort_by(|&a, &b| pieces[a].lo.x.total_cmp(&pieces[b].lo.x));
    for (at, &i) in order.iter().enumerate() {
        for &j in &order[at + 1..] {
            let (a, b) = (&pieces[i], &pieces[j]);
            if b.lo.x > a.hi.x + slack {
                break;
            }
            if (a.lo - slack).cmple(b.hi).all() && (b.lo - slack).cmple(a.hi).all() {
                earlier[i.max(j)].push(i.min(j));
            }
        }
    }
    earlier
}

pub(crate) fn world(g: &Gathered, v: u32) -> DVec3 {
    g.to_world.transform_point3(g.combined.vertices[v as usize])
}

/// The connected pieces of `input`, with every cavity's walls moved to the
/// solid around them.
fn merged(g: &Gathered, input: &Input) -> Vec<Piece> {
    let (mut outer, flat) = sorted_out(g, input);
    let flat: Vec<usize> = flat.into_iter().flatten().collect();
    // Stray polygons with no volume go with the first piece: `preflight`
    // leaves zero-area ones out (BOOL-20) and refuses open ones (BOOL-19).
    match outer.first_mut() {
        Some(first) => first.faces.extend(flat),
        None if !flat.is_empty() => outer.push(Piece {
            faces: flat,
            lo: DVec3::ZERO,
            hi: DVec3::ZERO,
            volume: 0.,
        }),
        None => {}
    }
    for p in &mut outer {
        p.faces.sort_unstable();
    }
    outer.sort_by_key(|p| p.faces[0]);
    outer
}

/// The connected pieces of `input` with a volume, each with its cavities'
/// walls, and the pieces without one.
fn sorted_out(g: &Gathered, input: &Input) -> (Vec<Piece>, Vec<Vec<usize>>) {
    let mut outer: Vec<Piece> = Vec::new();
    let mut inward: Vec<Piece> = Vec::new();
    let mut flat: Vec<Vec<usize>> = Vec::new();
    for faces in connected(&g.combined, input) {
        let points: Vec<DVec3> = (faces.iter())
            .flat_map(|&f| &g.combined.faces[f].vertices)
            .map(|&v| world(g, v))
            .collect();
        let (lo, hi) = bbox(&points);
        let volume = volume(g, &faces, lo);
        let size = (hi - lo).length();
        let piece = Piece {
            faces,
            lo,
            hi,
            volume,
        };
        if volume.abs() <= 1e-15 * size.powi(3) || !volume.is_finite() {
            flat.push(piece.faces);
        } else if volume < 0. {
            inward.push(piece);
        } else {
            outer.push(piece);
        }
    }
    for shell in inward {
        match around(g, &outer, &shell) {
            Some(i) => outer[i].faces.extend(shell.faces),
            // Nothing round it: inside out, which `preflight` says.
            None => outer.push(shell),
        }
    }
    (outer, flat)
}

fn connected(mesh: &Mesh, input: &Input) -> Vec<Vec<usize>> {
    let mut wanted = vec![false; mesh.faces.len()];
    for &f in &input.faces {
        wanted[f] = true;
    }
    crate::item_merge::pieces(mesh)
        .into_iter()
        .map(|mut piece| {
            piece.retain(|&f| wanted[f]);
            piece
        })
        .filter(|piece| !piece.is_empty())
        .collect()
}

/// The polygon's corners as a fan of world-space triangles seen from `from`.
fn fan(g: &Gathered, face: usize, from: DVec3) -> impl Iterator<Item = [DVec3; 3]> {
    let v = &g.combined.faces[face].vertices;
    (1..v.len().saturating_sub(1)).map(move |i| [v[0], v[i], v[i + 1]].map(|p| world(g, p) - from))
}

fn volume(g: &Gathered, faces: &[usize], from: DVec3) -> f64 {
    (faces.iter())
        .flat_map(|&f| fan(g, f, from))
        .map(|[a, b, c]| a.dot(b.cross(c)))
        .sum::<f64>()
        / 6.
}

/// The smallest of `outer` that has the whole of `shell` inside it.
fn around(g: &Gathered, outer: &[Piece], shell: &Piece) -> Option<usize> {
    let point = world(g, g.combined.faces[shell.faces[0]].vertices[0]);
    let mut found: Vec<usize> = (0..outer.len())
        .filter(|&i| {
            let o = &outer[i];
            o.volume > 0. && o.lo.cmple(shell.lo).all() && o.hi.cmpge(shell.hi).all()
        })
        .collect();
    found.sort_by(|&a, &b| outer[a].volume.total_cmp(&outer[b].volume));
    found
        .into_iter()
        .find(|&i| turns(g, &outer[i].faces, point) > INSIDE)
}

/// How often the closed `faces` wind round `point` (1 inside a solid, 0
/// outside it): the solid angle they cover.
fn turns(g: &Gathered, faces: &[usize], point: DVec3) -> f64 {
    let covered: f64 = (faces.iter())
        .flat_map(|&f| fan(g, f, point))
        .map(|[a, b, c]| {
            let (la, lb, lc) = (a.length(), b.length(), c.length());
            let over = a.dot(b.cross(c));
            let under = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
            2. * over.atan2(under)
        })
        .sum();
    covered / (4. * std::f64::consts::PI)
}

/// Every one of `solids` joined to one skin (BTY-01), by both engines. Where
/// two sides lie on each other the earlier solid's stays (BTY-06).
pub(crate) fn join_checked(solids: &[Tri], size: f64) -> Result<Tri> {
    let volumes: Vec<f64> = solids.iter().map(Tri::volume).collect();
    let largest = volumes.iter().copied().fold(0., f64::max);
    let total: f64 = volumes.iter().sum();
    let primary = guarded(|| manifold_join(solids))?;
    if !closed(&primary) {
        return Err("the result wasn't a closed solid".into());
    }
    let slack = volume_slack(total);
    if primary.volume() < largest - slack || primary.volume() > total + slack {
        return Err("the result's volume was impossible for this operation".into());
    }
    let second = guarded(|| boolmesh_union(solids))?;
    if !engines_agree(&primary, &second, total, 0., size) {
        return Err(
            "the two geometry engines got different results here, so it can't be trusted".into(),
        );
    }
    Ok(primary)
}

/// `items` joined two by two, neighbours first, so many small solids don't
/// each run against everything joined before them. The order is kept.
pub(crate) fn join_in_order<T>(
    mut items: Vec<T>,
    join: impl Fn(&T, &T) -> Result<T>,
) -> Result<Option<T>> {
    while items.len() > 1 {
        let mut next = Vec::with_capacity(items.len().div_ceil(2));
        let mut rest = items.into_iter();
        while let Some(a) = rest.next() {
            next.push(match rest.next() {
                Some(b) => join(&a, &b)?,
                None => a,
            });
        }
        items = next;
    }
    Ok(items.pop())
}
