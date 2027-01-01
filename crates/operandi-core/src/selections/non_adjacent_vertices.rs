//! Seeded selection of vertices that do not share an edge.
use crate::{Mesh, Result};

/// Settings for nonadjacent vertex selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NonAdjacentVertexOptions {
    pub number: u32,
    pub percentage: f64,
    pub seed: u32,
}

impl Default for NonAdjacentVertexOptions {
    fn default() -> Self {
        Self {
            number: 0,
            percentage: 10.,
            seed: 0,
        }
    }
}

/// A longer request takes a longer prefix of the same seeded selection.
pub fn select(mesh: &Mesh, options: NonAdjacentVertexOptions) -> Result<Vec<u32>> {
    if !options.percentage.is_finite() || !(0. ..=100.).contains(&options.percentage) {
        return Err("Percentage must be between 0 and 100".into());
    }
    let n = mesh.vertices.len();
    let target = if options.number == 0 {
        (n as f64 * options.percentage / 100.).round() as usize
    } else {
        options.number as usize
    };
    let mut order: Vec<u32> = (0..n as u32).collect();
    order.sort_unstable_by_key(|&v| {
        let key = (u64::from(options.seed) << 32) | u64::from(v);
        (crate::vertex_map_texture::random01(key).to_bits(), v)
    });
    let mut neighbours = vec![Vec::new(); n];
    for (a, b) in mesh.edges() {
        neighbours[a as usize].push(b);
        neighbours[b as usize].push(a);
    }
    let mut blocked = vec![false; n];
    let mut picked = Vec::new();
    for v in order {
        if picked.len() >= target {
            break;
        }
        if blocked[v as usize] {
            continue;
        }
        picked.push(v);
        blocked[v as usize] = true;
        for &other in &neighbours[v as usize] {
            blocked[other as usize] = true;
        }
    }
    Ok(picked)
}
