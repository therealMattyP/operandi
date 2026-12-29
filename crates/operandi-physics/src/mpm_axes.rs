//! Which nodes of a material body's lattice its grid keeps (stage 8).
//!
//! A domain with open sides has no end there, and its material may lie in
//! pieces far apart. The lattice of such a domain is far bigger than any
//! grid could be, so the grid keeps only the planes of nodes, across each
//! axis, that some point's stencil reaches, side by side: a grain flying
//! off alone adds three planes an axis, not the room between. A stencil's
//! three nodes are always neighbours on the grid as on the lattice, so the
//! transfers work on the kept grid as if it were whole.
//!
//! A domain with six walls keeps its whole lattice, as it is.

/// The kept planes of one axis.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Axis {
    /// Each lattice plane's place on the grid ([`NONE`]: not kept).
    to: Vec<u32>,
    /// Each grid plane's place on the lattice.
    from: Vec<u32>,
}

const NONE: u32 = u32::MAX;

impl Axis {
    /// Keeps the planes `lo..hi` of `n`.
    pub fn range(n: usize, lo: usize, hi: usize) -> Axis {
        Axis::of((0..n).map(|i| i >= lo && i < hi))
    }

    fn of(kept: impl Iterator<Item = bool>) -> Axis {
        let mut from = Vec::new();
        let to = kept
            .enumerate()
            .map(|(i, keep)| {
                if !keep {
                    return NONE;
                }
                from.push(i as u32);
                from.len() as u32 - 1
            })
            .collect();
        Axis { to, from }
    }

    /// Keeps the three planes from each marked one on.
    pub fn stencils(marked: &[bool]) -> Axis {
        Axis::of((0..marked.len()).map(|i| marked[i.saturating_sub(2)..=i].contains(&true)))
    }

    /// How many planes it keeps.
    pub fn len(&self) -> usize {
        self.from.len()
    }

    /// The grid plane of lattice plane `at`, which it keeps.
    #[inline(always)]
    pub fn on_grid(&self, at: usize) -> usize {
        self.to[at] as usize
    }

    /// The lattice plane of grid plane `at`.
    #[inline(always)]
    pub fn on_lattice(&self, at: usize) -> usize {
        self.from[at] as usize
    }

    /// Whether the stencil that starts at `at` is kept whole.
    fn holds(&self, at: usize) -> bool {
        self.to[at] != NONE && self.to.get(at + 2).is_some_and(|&t| t == self.to[at] + 2)
    }

    /// The start of the kept stencil nearest to one that starts at `at`.
    pub fn nearest(&self, at: usize) -> Option<usize> {
        (0..self.to.len()).find_map(|off| {
            let below = at.checked_sub(off).filter(|&b| self.holds(b));
            below.or_else(|| Some(at + off).filter(|&b| b < self.to.len() && self.holds(b)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_planes_lie_side_by_side_and_lead_back() {
        let mut marked = vec![false; 1000];
        for at in [3, 4, 500, 997] {
            marked[at] = true;
        }
        let axis = Axis::stencils(&marked);
        // 3..7, 500..503 and 997..1000.
        assert_eq!(axis.len(), 10);
        for at in [3, 4, 500, 997] {
            let first = axis.on_grid(at);
            for step in 0..3 {
                assert_eq!(axis.on_grid(at + step), first + step);
                assert_eq!(axis.on_lattice(first + step), at + step);
            }
            assert_eq!(axis.nearest(at), Some(at));
        }
        // 5 and 6 are kept, but not the three planes from there.
        assert_eq!(axis.nearest(6), Some(4));
        assert_eq!(axis.nearest(499), Some(500));
        assert_eq!(axis.nearest(700), Some(500));
    }

    #[test]
    fn a_whole_axis_is_the_lattice() {
        let axis = Axis::range(20, 0, 20);
        assert!((0..20).all(|i| axis.on_grid(i) == i && axis.on_lattice(i) == i));
        let part = Axis::range(20, 5, 12);
        assert_eq!(
            (part.len(), part.on_grid(5), part.nearest(0)),
            (7, 0, Some(5))
        );
    }
}
