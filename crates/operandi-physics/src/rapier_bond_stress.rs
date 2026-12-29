//! How a hit spreads through the bonds of a rigid compound on Rapier
//! (physics stage 8b, PHYS-Q19): which bonds carry how much of it.
//!
//! Rapier moves a compound as one rigid body, so it never says what holds
//! its pieces together. After a substep we know, for every piece, the
//! impulse that reached it from outside (contacts and force fields) and
//! the impulse it needed to move as the compound did (its mass times its
//! velocity change). Where those differ, the bonds made up the
//! difference. Many sets of bond impulses do that; we take the smallest
//! (least squares), which is the flow of a network of equal conductors:
//! solve `L φ = b` for the bond graph's Laplacian `L`, and a bond carries
//! `φa − φb`. A piece held by a joint to the world or a static body
//! drains into it like one more bond, so a wall bolted to the ground
//! passes a hit down to its foundation. A compound held by nothing passes
//! a hit only into its own mass: the part of `b` every piece shares by
//! mass is taken out first.
//!
//! Only the pieces' linear impulses count: a twist through the compound
//! loads no bond of its own. Our own model, *provisional*.

use crate::rapier_bonds::BondSlot;

type Vec3 = [f32; 3];

/// Conjugate gradient stops once the residual is this share of `b`.
const TOLERANCE: f32 = 1e-4;
/// And after at most this many iterations (a 2000-piece compound
/// converges in about a hundred).
const MAX_ITERATIONS: usize = 400;

/// Per bond, the impulse it carries (N·s; 0 for a broken bond).
/// `unbalanced[i]` is piece `i`'s outside impulse less its mass times its
/// velocity change, `masses[i]` its mass, `anchored[i]` whether a joint
/// holds it to something that doesn't move with the compound.
pub(crate) fn bond_impulses(
    unbalanced: &[Vec3],
    masses: &[f32],
    anchored: &[bool],
    bonds: &[BondSlot],
    alive: &[bool],
) -> Vec<f32> {
    let n = unbalanced.len();
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (bond, _) in bonds.iter().zip(alive).filter(|(_, alive)| **alive) {
        around[bond.a].push(bond.b);
        around[bond.b].push(bond.a);
    }
    let b = balanced(unbalanced, masses, anchored, &around);
    let diagonal: Vec<f32> = (0..n)
        .map(|i| around[i].len() as f32 + f32::from(u8::from(anchored[i])))
        .collect();
    let potentials: Vec<Vec<f32>> = (0..3)
        .map(|axis| {
            let rhs: Vec<f32> = b.iter().map(|v| v[axis]).collect();
            solve(&around, &diagonal, &rhs)
        })
        .collect();
    (bonds.iter().zip(alive))
        .map(|(bond, &alive)| {
            if !alive {
                return 0.0;
            }
            let d = [0, 1, 2].map(|a| potentials[a][bond.a] - potentials[a][bond.b]);
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        })
        .collect()
}

/// `unbalanced` with, in every island held by no anchor, each piece's
/// mass share of the island's total taken out: what moves the whole
/// island alike (gravity in free fall, an even push) strains nothing,
/// and the system has a solution.
fn balanced(
    unbalanced: &[Vec3],
    masses: &[f32],
    anchored: &[bool],
    around: &[Vec<usize>],
) -> Vec<Vec3> {
    let n = unbalanced.len();
    let mut island = vec![usize::MAX; n];
    let mut b = unbalanced.to_vec();
    let mut stack = Vec::new();
    let mut members = Vec::new();
    for start in 0..n {
        if island[start] != usize::MAX || around[start].is_empty() {
            continue;
        }
        island[start] = start;
        stack.push(start);
        members.clear();
        while let Some(i) = stack.pop() {
            members.push(i);
            for &j in &around[i] {
                if island[j] == usize::MAX {
                    island[j] = start;
                    stack.push(j);
                }
            }
        }
        if members.iter().any(|&i| anchored[i]) {
            continue;
        }
        let mass: f32 = members.iter().map(|&i| masses[i]).sum();
        if mass <= 0.0 {
            continue;
        }
        let mut total = [0.0f32; 3];
        for &i in &members {
            for a in 0..3 {
                total[a] += unbalanced[i][a];
            }
        }
        for &i in &members {
            for a in 0..3 {
                b[i][a] -= total[a] * masses[i] / mass;
            }
        }
    }
    // A piece outside every bond carries nothing.
    for (i, v) in b.iter_mut().enumerate() {
        if around[i].is_empty() {
            *v = [0.0; 3];
        }
    }
    b
}

/// `(L + anchors) x = rhs` by conjugate gradient with Jacobi
/// preconditioning; `L` is singular on a free island, but `rhs` has no
/// part along its null space there, so the iteration still converges.
fn solve(around: &[Vec<usize>], diagonal: &[f32], rhs: &[f32]) -> Vec<f32> {
    let n = rhs.len();
    let apply = |x: &[f32], out: &mut [f32]| {
        for i in 0..n {
            let mut v = diagonal[i] * x[i];
            for &j in &around[i] {
                v -= x[j];
            }
            out[i] = v;
        }
    };
    let precondition = |r: &[f32], z: &mut [f32]| {
        for i in 0..n {
            z[i] = if diagonal[i] > 0.0 {
                r[i] / diagonal[i]
            } else {
                0.0
            };
        }
    };
    let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    let mut x = vec![0.0; n];
    let mut r = rhs.to_vec();
    let limit = TOLERANCE * dot(rhs, rhs).sqrt();
    if limit == 0.0 {
        return x;
    }
    let mut z = vec![0.0; n];
    precondition(&r, &mut z);
    let mut p = z.clone();
    let mut rz = dot(&r, &z);
    let mut ap = vec![0.0; n];
    for _ in 0..MAX_ITERATIONS {
        apply(&p, &mut ap);
        let pap = dot(&p, &ap);
        if pap <= 0.0 {
            break;
        }
        let step = rz / pap;
        for i in 0..n {
            x[i] += step * p[i];
            r[i] -= step * ap[i];
        }
        if dot(&r, &r).sqrt() <= limit {
            break;
        }
        precondition(&r, &mut z);
        let next = dot(&r, &z);
        let beta = next / rz;
        rz = next;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constraint::ConstraintId;

    fn chain(n: usize) -> Vec<BondSlot> {
        (0..n - 1)
            .map(|i| BondSlot {
                id: ConstraintId(i as u64),
                a: i,
                b: i + 1,
                break_force: 1.0,
            })
            .collect()
    }

    #[test]
    fn a_free_chain_pushed_at_one_end_strains_most_near_the_push() {
        // Four equal pieces, the first pushed: each bond carries what the
        // pieces past it need to keep up, 3/4, 2/4 and 1/4 of the push.
        let bonds = chain(4);
        let mut b = vec![[0.0; 3]; 4];
        b[0] = [4.0, 0.0, 0.0];
        let loads = bond_impulses(&b, &[1.0; 4], &[false; 4], &bonds, &[true; 3]);
        for (load, want) in loads.iter().zip([3.0, 2.0, 1.0]) {
            assert!((load - want).abs() < 1e-3, "{loads:?}");
        }
    }

    #[test]
    fn an_even_push_strains_nothing() {
        let bonds = chain(5);
        let b = vec![[0.0, -2.0, 1.0]; 5];
        let loads = bond_impulses(&b, &[1.0; 5], &[false; 5], &bonds, &[true; 4]);
        assert!(loads.iter().all(|&l| l < 1e-4), "{loads:?}");
    }

    #[test]
    fn an_anchored_chain_carries_the_whole_hit_to_its_anchor() {
        // A hit on the free end of a chain whose other end is bolted
        // down: every bond carries all of it.
        let bonds = chain(4);
        let mut b = vec![[0.0; 3]; 4];
        b[3] = [0.0, 0.0, 5.0];
        let mut anchored = [false; 4];
        anchored[0] = true;
        let loads = bond_impulses(&b, &[1.0; 4], &anchored, &bonds, &[true; 3]);
        assert!(loads.iter().all(|&l| (l - 5.0).abs() < 1e-3), "{loads:?}");
    }

    #[test]
    fn a_broken_bond_carries_nothing_and_cuts_the_flow() {
        let bonds = chain(4);
        let mut b = vec![[0.0; 3]; 4];
        b[0] = [2.0, 0.0, 0.0];
        let alive = [true, false, true];
        let loads = bond_impulses(&b, &[1.0; 4], &[false; 4], &bonds, &alive);
        assert!((loads[0] - 1.0).abs() < 1e-3, "{loads:?}");
        assert_eq!(loads[1], 0.0);
        assert!(loads[2] < 1e-4, "{loads:?}");
    }
}
