//! Guide strands (`StrandDesc::guides`): only the strands rooted at the
//! guide roots are simulated; every other strand (a child) follows the
//! guides nearest its root at the end of each frame. Dense fur costs
//! about as much as its guides.
//!
//! A child keeps its own root where the cloth holds it (pinned, attached
//! or tracked), and its shape relative to that root is its rest shape
//! plus how its guides have bent, each guide's change turned by how far
//! the guide's root frame turned:
//!
//! `child(u) = root_now + Σ w · (guide_now(u) − guide_root_now + R (child_rest(u) − guide_rest(u)))`
//!
//! with `u` the share of the way along each strand, guides weighted by
//! the inverse square of their roots' rest distance. Children have no
//! inverse mass during the substeps, so the springs and rods leave them
//! be; their velocity is how far they moved over the frame.
//!
//! Own design, after the usual guide-and-interpolate grooming. Children,
//! guides and points in index order: the same input gives the same bits.

use parry3d::math::Rotation;
use rapier3d::math::Vector;

use crate::cloth::ClothFrame;

/// How many guides each child follows.
pub(crate) const GUIDES_PER_CHILD: usize = 3;
/// Rest distances below this count as this (a child on a guide's root).
const NEAR: f32 = 1.0e-6;

/// A strand as guides and children see it: its points from the root out
/// and each one's share of the way along.
#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub points: Vec<u32>,
    pub along: Vec<f32>,
    /// Its index in `StrandRun`'s roots.
    pub root: u32,
}

/// One child: its line and its guides with their weights.
#[derive(Clone, Debug)]
struct Child {
    line: Line,
    guides: Vec<(u32, f32)>,
}

/// A cloth's guides and the children that follow them.
#[derive(Clone, Debug)]
pub(crate) struct Guides {
    guides: Vec<Line>,
    children: Vec<Child>,
    /// The rest points.
    rest: Vec<Vector>,
}

impl Guides {
    /// The strands `lines` split into guides (rooted at a point of
    /// `guide_roots`) and children, over the rest points `rest`; `None`
    /// when nothing is a guide or nothing a child.
    pub(crate) fn new(lines: Vec<Line>, guide_roots: &[u32], rest: &[Vector]) -> Option<Guides> {
        let (guides, children): (Vec<Line>, Vec<Line>) =
            (lines.into_iter()).partition(|l| guide_roots.binary_search(&l.points[0]).is_ok());
        if guides.is_empty() || children.is_empty() {
            return None;
        }
        let root_of = |l: &Line| rest[l.points[0] as usize];
        let children = (children.into_iter())
            .map(|line| {
                let at = root_of(&line);
                let mut near: Vec<(u32, f32)> = (guides.iter().enumerate())
                    .map(|(g, l)| (g as u32, (root_of(l) - at).length_squared()))
                    .collect();
                // Nearest first; ties by guide order.
                near.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
                near.truncate(GUIDES_PER_CHILD);
                let w: Vec<f32> = near.iter().map(|n| 1.0 / n.1.max(NEAR * NEAR)).collect();
                let sum: f32 = w.iter().sum();
                let guides = near.iter().zip(w).map(|(n, w)| (n.0, w / sum)).collect();
                Child { line, guides }
            })
            .collect();
        Some(Guides {
            guides,
            children,
            rest: rest.to_vec(),
        })
    }

    /// Every child's point (the roots excepted): the simulation doesn't
    /// move them.
    pub(crate) fn child_points(&self) -> impl Iterator<Item = u32> + '_ {
        (self.children.iter()).flat_map(|c| c.line.points[1..].iter().copied())
    }

    /// At the end of a frame of `seconds`: each child where its guides
    /// say, `turn` giving each root's turn from rest.
    pub(crate) fn drive(
        &self,
        cloth: &mut ClothFrame,
        turn: impl Fn(u32) -> Rotation,
        seconds: f32,
    ) {
        let x: Vec<Vector> = cloth
            .positions
            .iter()
            .map(|p| Vector::from_array(*p))
            .collect();
        let turns: Vec<Rotation> = self.guides.iter().map(|g| turn(g.root)).collect();
        for child in &self.children {
            let root_now = x[child.line.points[0] as usize];
            let root_rest = self.rest[child.line.points[0] as usize];
            for (k, &i) in child.line.points.iter().enumerate().skip(1) {
                let u = child.line.along[k];
                let own = self.rest[i as usize] - root_rest;
                let mut at = root_now;
                for &(g, w) in &child.guides {
                    let guide = &self.guides[g as usize];
                    let (now, rest) = (sample(guide, &x, u), sample(guide, &self.rest, u));
                    let g_root_now = x[guide.points[0] as usize];
                    let g_root_rest = self.rest[guide.points[0] as usize];
                    let bent = now - g_root_now;
                    let shape = turns[g as usize] * (own - (rest - g_root_rest));
                    at += (bent + shape) * w;
                }
                let i = i as usize;
                if seconds > 0.0 {
                    cloth.velocities[i] = ((at - x[i]) / seconds).to_array();
                }
                cloth.positions[i] = at.to_array();
            }
        }
    }
}

/// The point `u` of the way along `line`, with its points at `x`.
fn sample(line: &Line, x: &[Vector], u: f32) -> Vector {
    let a = &line.along;
    let k = a.partition_point(|&s| s < u).clamp(1, a.len() - 1);
    let (s0, s1) = (a[k - 1], a[k]);
    let t = if s1 > s0 {
        ((u - s0) / (s1 - s0)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (p0, p1) = (x[line.points[k - 1] as usize], x[line.points[k] as usize]);
    p0 + (p1 - p0) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(first: u32, n: u32, root: u32) -> Line {
        Line {
            points: (first..first + n).collect(),
            along: (0..n).map(|k| k as f32 / (n - 1) as f32).collect(),
            root,
        }
    }

    #[test]
    fn a_child_between_two_guides_bends_as_they_do() {
        // Two vertical guides 2 cm apart and a child between them; the
        // guides swing 90° about Z at the root, the child follows.
        let up = |x: f32, k: u32| Vector::new(x, k as f32 * 0.1, 0.0);
        let mut rest = Vec::new();
        for x in [0.0, 0.02, 0.01] {
            rest.extend((0..3).map(|k| up(x, k)));
        }
        let lines = vec![line(0, 3, 0), line(3, 3, 1), line(6, 3, 2)];
        let guides = Guides::new(lines, &[0, 3], &rest).unwrap();
        let swing = Rotation::from_rotation_z(-std::f32::consts::FRAC_PI_2);
        let mut cloth = ClothFrame {
            positions: rest.iter().map(|p| p.to_array()).collect(),
            velocities: vec![[0.0; 3]; 9],
            ..Default::default()
        };
        for g in [0usize, 3] {
            for k in 1..3 {
                let r = rest[g];
                cloth.positions[g + k] = (r + swing * (rest[g + k] - r)).to_array();
            }
        }
        guides.drive(&mut cloth, |_| swing, 1.0);
        let tip = Vector::from_array(cloth.positions[8]);
        let want = Vector::new(0.01 + 0.2, 0.0, 0.0);
        assert!(
            (tip - want).length() < 1e-5,
            "the child's tip is at {tip:?}"
        );
    }
}
