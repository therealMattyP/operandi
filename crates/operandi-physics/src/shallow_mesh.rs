//! The water of a [`ShallowFrame`] as a mesh to show and render: a point
//! over every cell's centre at the surface, two triangles between every
//! four that have water. Where a corner is dry its point carries the
//! water's level on under a bank, or sinks a little under the ground on
//! the flat, so the ground cuts the mesh along a smooth shore instead of
//! the cells' steps.
//!
//! Each point carries the water's depth, speed and foam there, for
//! shading (deep water darker, foam white, wet sand where it is thin).

use crate::setup::Vec3;
use crate::shallow::ShallowFrame;
use crate::shallow_grid::DRY;

/// How far under the ground a dry corner's point sits, as a share of a
/// cell: deep enough not to show through it, shallow enough that the
/// shore doesn't slope.
const SINK_SHARE: f32 = 0.25;

/// A water surface mesh with values per point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaterMesh {
    pub positions: Vec<Vec3>,
    /// Counter-clockwise seen from above.
    pub triangles: Vec<[u32; 3]>,
    /// Per point: water depth (m), speed (m/s) and foam (0 to 1).
    pub depth: Vec<f32>,
    pub speed: Vec<f32>,
    pub foam: Vec<f32>,
    /// Per point: the water's velocity (for motion blur).
    pub velocity: Vec<Vec3>,
}

impl ShallowFrame {
    /// The water as a mesh. Only points that a triangle uses are kept.
    pub fn surface_mesh(&self) -> WaterMesh {
        let (nx, nz) = (self.nx as usize, self.nz as usize);
        if nx < 2 || nz < 2 {
            return WaterMesh::default();
        }
        let wet = |c: usize| self.depth[c] > DRY;
        let mut index = vec![u32::MAX; nx * nz];
        let mut mesh = WaterMesh::default();
        let mut point = |c: usize, mesh: &mut WaterMesh| -> u32 {
            if index[c] == u32::MAX {
                index[c] = mesh.positions.len() as u32;
                let (i, j) = (c % nx, c / nx);
                let x = self.corner[0] + (i as f32 + 0.5) * self.cell;
                let z = self.corner[1] + (j as f32 + 0.5) * self.cell;
                let y = self.shown_height(c);
                let [u, w] = self.velocity_at(c);
                mesh.positions.push([x, y, z]);
                mesh.depth.push(self.depth[c]);
                mesh.speed.push((u * u + w * w).sqrt());
                mesh.foam.push(self.foam.get(c).copied().unwrap_or(0.0));
                mesh.velocity.push([u, 0.0, w]);
            }
            index[c]
        };
        for j in 0..nz - 1 {
            for i in 0..nx - 1 {
                let corners = [
                    i + j * nx,
                    i + 1 + j * nx,
                    i + 1 + (j + 1) * nx,
                    i + (j + 1) * nx,
                ];
                if !corners.iter().any(|&c| wet(c)) {
                    continue;
                }
                let [a, b, c, d] = corners.map(|c| point(c, &mut mesh));
                // X right, Z towards the viewer: a, d, c and a, c, b turn
                // counter-clockwise seen from +Y.
                mesh.triangles.push([a, d, c]);
                mesh.triangles.push([a, c, b]);
            }
        }
        mesh
    }
}

/// What the eight cells around one hold: the summed level of open water
/// (wet, no body in it) and how many, and the summed depth and how many
/// are wet, this cell included.
#[derive(Default)]
struct Around {
    level: f32,
    open: u32,
    depth: f32,
    wet: u32,
    cells: u32,
}

impl ShallowFrame {
    fn lifted(&self, c: usize) -> bool {
        self.lift.get(c).is_some_and(|&l| l > 0.0)
    }

    /// The height the mesh shows over cell `c`. Open water shows its
    /// surface. Under a body it shows the open water around, so the
    /// body's push doesn't poke out beside it. A dry cell's point sinks
    /// under the ground by less the more water is around it, so the
    /// ground cuts the shore between cells rather than along their
    /// steps, and under a bank it carries the water's level on.
    fn shown_height(&self, c: usize) -> f32 {
        let wet = self.depth[c] > DRY;
        if wet && !self.lifted(c) {
            return self.surface[c];
        }
        let near = self.around(c);
        let level = (near.open > 0).then(|| near.level / near.open as f32);
        if wet {
            let free = self.surface[c] - self.lift[c];
            return level.unwrap_or(free);
        }
        let share = near.wet as f32 / near.cells as f32;
        let depth = near.depth / near.cells as f32;
        let sunk = self.surface[c] + depth - SINK_SHARE * self.cell * (1.0 - share);
        level.map_or(sunk, |level| level.min(sunk))
    }

    fn around(&self, c: usize) -> Around {
        let (nx, nz) = (self.nx as i64, self.nz as i64);
        let (i, j) = (c as i64 % nx, c as i64 / nx);
        let mut near = Around::default();
        for dj in -1..=1 {
            for di in -1..=1 {
                let (a, b) = (i + di, j + dj);
                if a < 0 || b < 0 || a >= nx || b >= nz {
                    continue;
                }
                let k = (a + b * nx) as usize;
                near.cells += 1;
                if self.depth[k] <= DRY {
                    continue;
                }
                near.wet += 1;
                near.depth += self.depth[k];
                if k != c && !self.lifted(k) {
                    near.level += self.surface[k];
                    near.open += 1;
                }
            }
        }
        near
    }
}
