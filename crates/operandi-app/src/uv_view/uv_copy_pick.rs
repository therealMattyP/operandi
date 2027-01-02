//! Point picks in a UV view select single UV copies (#758, spec
//! uv-component-pick-copy UVP-01..09): a click, paint or lasso takes the
//! dots under the pointer, not every UV position of their 3D points. The
//! core keeps the record (`operandi_core::uv_copy_selection`).
use super::*;
use operandi_core::click_select::ClickHow;
use operandi_core::uv_copy_selection::{Corner, UvCopyClick};

/// How near (screen pixels) a click must land to a UV point's dot, as for
/// every other UV view pick.
pub(super) const POINT_PICK_PX: f32 = 10.;

/// Dots of one point closer than this (screen pixels) are one drawn dot:
/// copies that sit on the same spot can't be told apart, so a pick takes
/// them together (UVP-09, build guess).
const SAME_DOT_PX: f32 = 0.5;

/// One UV copy under the pointer: a point and its corners at one dot.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct CopyHit {
    pub point: u32,
    pub corners: Vec<Corner>,
}

/// Every corner of `point` drawn at screen spot `at`.
fn corners_at(
    polygons: &[(u32, Vec<u32>, Vec<DVec2>)],
    point: u32,
    at: Pos2,
    screen: impl Fn(DVec2) -> Pos2,
) -> Vec<Corner> {
    polygons
        .iter()
        .flat_map(|(f, v, q)| {
            v.iter()
                .zip(q)
                .enumerate()
                .map(move |(k, (&p, &w))| (*f, k as u32, p, w))
        })
        .filter(|&(_, _, p, w)| p == point && (screen(w) - at).length() <= SAME_DOT_PX)
        .map(|(f, k, _, _)| (f, k))
        .collect()
}

/// The UV copy whose dot is nearest `p`, within `POINT_PICK_PX`.
pub(super) fn copy_at(
    geometry: &UvGeometry,
    p: Pos2,
    screen: impl Fn(DVec2) -> Pos2,
) -> Option<CopyHit> {
    let (point, dot) = geometry
        .shown()
        .flat_map(|(_, v, q)| v.iter().zip(q))
        .map(|(&v, &q)| (v, screen(q)))
        .map(|(v, s)| (v, s, (s - p).length()))
        .filter(|(_, _, d)| *d <= POINT_PICK_PX)
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(v, s, _)| (v, s))?;
    let corners = corners_at(&geometry.polygons, point, dot, &screen);
    Some(CopyHit { point, corners })
}

/// Every UV copy whose dot `inside` accepts, one hit per drawn dot.
pub(super) fn copies_inside(
    geometry: &UvGeometry,
    screen: impl Fn(DVec2) -> Pos2,
    inside: impl Fn(Pos2) -> bool,
) -> Vec<CopyHit> {
    let mut taken = std::collections::BTreeSet::new();
    let mut hits = Vec::new();
    for (f, v, q) in geometry.shown() {
        for (k, (&p, &w)) in v.iter().zip(q).enumerate() {
            let dot = screen(w);
            if taken.contains(&(*f, k as u32)) || !inside(dot) {
                continue;
            }
            let corners = corners_at(&geometry.polygons, p, dot, &screen);
            taken.extend(corners.iter().copied());
            hits.push(CopyHit { point: p, corners });
        }
    }
    hits
}

/// Whether every corner of `hit` is selected now.
pub(super) fn copy_selected(sel: &operandi_core::Selection, hit: &CopyHit) -> bool {
    let picks = sel.uv_copy_picks();
    sel.vertices.contains(&hit.point)
        && hit
            .corners
            .iter()
            .all(|&(f, k)| operandi_core::uv_copy_selection::corner_picked(picks, hit.point, f, k))
}

impl Operandi {
    /// Select (or add, or remove) one UV copy of the active mesh `item`.
    pub(super) fn select_uv_copy(&mut self, item: u64, hit: CopyHit, how: ClickHow) {
        self.run(Command::SelectUvCopy(UvCopyClick {
            item,
            point: hit.point,
            corners: hit.corners,
            replace: how == ClickHow::Replace,
            remove: how == ClickHow::Remove,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two quads; point 1 has a copy at (0.5, 0) on the left and (1, 0) on
    /// the right; screen = UV * 100.
    fn two_quads() -> UvGeometry {
        let q = DVec2::new;
        let mut geometry = uv_geometry(&operandi_core::Mesh::default(), "Texture", vec![]);
        geometry.polygons = vec![
            (
                0,
                vec![0, 1, 4, 3],
                vec![q(0., 0.), q(0.5, 0.), q(0.5, 0.5), q(0., 0.5)],
            ),
            (
                1,
                vec![1, 2, 5, 4],
                vec![q(1., 0.), q(1.5, 0.), q(1.5, 0.5), q(1., 0.5)],
            ),
        ];
        geometry
    }

    fn screen(q: DVec2) -> Pos2 {
        Pos2::new(q.x as f32 * 100., q.y as f32 * 100.)
    }

    #[test]
    fn a_click_takes_the_copy_under_the_pointer_only() {
        let hit = copy_at(&two_quads(), Pos2::new(98., 2.), screen).unwrap();
        assert_eq!(
            hit,
            CopyHit {
                point: 1,
                corners: vec![(1, 0)]
            }
        );
        let hit = copy_at(&two_quads(), Pos2::new(50., 49.), screen).unwrap();
        assert_eq!(
            hit,
            CopyHit {
                point: 4,
                corners: vec![(0, 2)]
            }
        );
    }

    #[test]
    fn a_lasso_takes_each_dot_inside_once() {
        let hits = copies_inside(&two_quads(), screen, |p| p.x > 90. && p.y < 10.);
        let points: Vec<u32> = hits.iter().map(|h| h.point).collect();
        assert_eq!(points, [1, 2]);
    }
}
