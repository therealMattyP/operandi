//! The liquid's pressure solve on the graphics card (stage 10), when
//! Compute is GPU.
//!
//! The CPU builds the liquid's pressure system as before
//! (`flip_pressure.rs`: ghost-fluid surface, partly open faces, surface
//! tension, volume correction). For the card it is laid out over the
//! whole box as the smoke's is, one row per voxel (its diagonal and its
//! weights to the next voxel along x, y and z, zero in the air), and the
//! smoke's multigrid-preconditioned conjugate gradients solve it there
//! (`smoke_multigrid.rs`, `smoke_gpu_pressure.rs`). Aggregation multigrid
//! takes the partly open faces' fractional weights and the surface's
//! large ghost-fluid diagonals as they come: they are all in the fine
//! matrix. The card works in f32; the result is within the solve's
//! tolerance of the CPU's MIC(0) one and the same twice on the same
//! machine.
//!
//! Bodies the liquid pushes (`flip_couple.rs`) add a low-rank term per
//! body, `R M Rᵀ` (`R`: what the body's six ways of moving add to each
//! voxel's flow; `M`: the body's inverse mass and inertia times a voxel's
//! mass), that the card's matrix `A` doesn't hold. They go in by the
//! Sherman-Morrison-Woodbury identity in the form that needs no inverse
//! of `M` (a body may not turn, say): with `z = A⁻¹ b` and `Y = A⁻¹ R`,
//! the pressure is `z − Y (I + M Rᵀ Y)⁻¹ M Rᵀ z`. That is one solve on
//! the card for `b` and six per body, so only a few bodies go to the
//! card ([`MAX_CARD_FLOATERS`]); with more the CPU solves.
//!
//! [`box_rows`] needs no card: a CPU multigrid solve can take the same
//! rows.

/// The box-wide rows of a liquid pressure system: per voxel its diagonal
/// (zero without an unknown) and its weights to the next voxel along x,
/// y and z (`-A(c, c + axis)`, zero for no link), as
/// [`crate::smoke_multigrid::Multigrid::new`] takes them.
#[cfg_attr(not(feature = "gpu"), allow(dead_code))]
pub(crate) fn box_rows(diag: &[f64], link: &[[f64; 3]]) -> Vec<[f32; 4]> {
    diag.iter()
        .zip(link)
        .map(|(&d, l)| [d as f32, l[0] as f32, l[1] as f32, l[2] as f32])
        .collect()
}

/// Iterations between two looks at the residual: each look waits for the
/// card, and the liquid's solve takes tens of iterations.
#[cfg(feature = "gpu")]
const CHECK_EVERY: u32 = 8;

/// The most bodies the liquid pushes for which the card still solves:
/// each costs six more solves.
#[cfg(feature = "gpu")]
pub(crate) const MAX_CARD_FLOATERS: usize = 4;

/// One pushed body's low-rank term: per voxel with an unknown, what its
/// six ways of moving add to the voxel's flow (voxel order), and `M`.
#[cfg(feature = "gpu")]
pub(crate) struct LowRank {
    pub rows: Vec<(u32, [f64; 6])>,
    pub light: [[f64; 6]; 6],
}

/// Solves the system of `rows` over a box of `n` voxels, plus the
/// bodies' terms `low`, for the box-wide right-hand side `rhs` (zero where
/// there is no unknown) on the card: the pressure per voxel and the
/// iterations of the main solve, or `None` when the card can't (the CPU
/// then solves).
#[cfg(feature = "gpu")]
pub(crate) fn solve_on_card(
    card: &crate::smoke_gpu::SmokeGpu,
    n: [usize; 3],
    rows: Vec<[f32; 4]>,
    (rhs, low): (&[f64], &[LowRank]),
    iterations: u32,
    tolerance: f64,
) -> Option<(Vec<f64>, u32)> {
    let mg = crate::smoke_multigrid::Multigrid::new(n, rows);
    let solve = |b: &[f64]| {
        let (p, taken) =
            card.solve_pressure_checking(&mg, b, iterations, (tolerance, CHECK_EVERY))?;
        p.iter().all(|v| v.is_finite()).then_some((p, taken))
    };
    let (mut p, taken) = solve(rhs)?;
    if low.is_empty() {
        return Some((p, taken));
    }
    // Y = A⁻¹ R, a column per body and way of moving.
    let mut columns = Vec::with_capacity(6 * low.len());
    for term in low {
        for way in 0..6 {
            let mut b = vec![0.0f64; rhs.len()];
            for (c, row) in &term.rows {
                b[*c as usize] = row[way];
            }
            columns.push(solve(&b)?.0);
        }
    }
    let k = columns.len();
    // Rᵀ v for each body's six rows.
    let pull = |v: &[f64]| -> Vec<f64> {
        (low.iter())
            .flat_map(|t| {
                (0..6).map(move |w| t.rows.iter().map(|(c, r)| r[w] * v[*c as usize]).sum())
            })
            .collect()
    };
    // M times a vector of all bodies' six entries, body by body.
    let times_m = |v: &[f64]| -> Vec<f64> {
        (low.iter().enumerate())
            .flat_map(|(f, t)| {
                (0..6).map(move |a| (0..6).map(|b| t.light[a][b] * v[6 * f + b]).sum())
            })
            .collect()
    };
    let rz = times_m(&pull(&p));
    let ry: Vec<Vec<f64>> = columns.iter().map(|y| times_m(&pull(y))).collect();
    // (I + M Rᵀ Y), column j being M Rᵀ y_j.
    let mut system = vec![vec![0.0f64; k]; k];
    for (j, col) in ry.iter().enumerate() {
        for (i, v) in col.iter().enumerate() {
            system[i][j] = v + if i == j { 1.0 } else { 0.0 };
        }
    }
    let w = dense_solve(system, rz)?;
    for (y, wj) in columns.iter().zip(&w) {
        for (p, y) in p.iter_mut().zip(y) {
            *p -= wj * y;
        }
    }
    p.iter().all(|v| v.is_finite()).then_some((p, taken))
}

/// Solves the small dense system `a x = b` by Gaussian elimination with
/// partial pivoting; `None` when it is singular.
#[cfg(feature = "gpu")]
fn dense_solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let pivot = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1.0e-300 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        let (top, below) = a.split_at_mut(col + 1);
        let pivot_row = &top[col];
        for (k, row) in below.iter_mut().enumerate() {
            let f = row[col] / pivot_row[col];
            for (x, p) in row[col..].iter_mut().zip(&pivot_row[col..]) {
                *x -= f * p;
            }
            b[col + 1 + k] -= f * b[col];
        }
    }
    let mut x = vec![0.0f64; n];
    for row in (0..n).rev() {
        let rest: f64 = (row + 1..n).map(|c| a[row][c] * x[c]).sum();
        x[row] = (b[row] - rest) / a[row][row];
    }
    Some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "gpu")]
    #[test]
    fn a_small_dense_system_solves() {
        let x = dense_solve(vec![vec![0.0, 2.0], vec![3.0, 1.0]], vec![4.0, 5.0]).unwrap();
        assert!((x[0] - 1.0).abs() < 1e-12 && (x[1] - 2.0).abs() < 1e-12);
        assert!(dense_solve(vec![vec![1.0, 2.0], vec![2.0, 4.0]], vec![1.0, 2.0]).is_none());
    }

    #[test]
    fn rows_keep_the_diagonal_then_the_three_links() {
        let rows = box_rows(&[3.0, 0.0], &[[0.5, 0.25, 1.0], [0.0; 3]]);
        assert_eq!(rows, vec![[3.0, 0.5, 0.25, 1.0], [0.0; 4]]);
    }
}
