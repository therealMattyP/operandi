//! One cloth's frame on the graphics card (`cloth_gpu.rs`): VBD cloth
//! that no drive or Surface force reaches, without ropes, pressure, keep shape,
//! tethers or a strain limit, touching bodies the card can take
//! (`cloth_gpu_shapes.rs`).
//! Everything else steps on the CPU, and so does a frame the card gives
//! up on (a point flung further in a substep than its grid allows).

use std::sync::atomic::Ordering;

use rapier3d::math::Vector;

use super::{ClothRun, ClothWorld, PosedCollider, array, pin_pose};
use crate::cloth::{ClothFrame, ClothSolver};
use crate::cloth_drive::Drive;
use crate::cloth_gpu::{COLLIDER_WORDS, ClothJob, ClothLists, ClothParams, colour};
use crate::results::FrameState;

/// Jacobi rounds of the self-collision passes a substep: Jacobi spreads a
/// push more slowly than the CPU's one Gauss-Seidel sweep. Provisional.
const SURFACE_ITERATIONS: u32 = 2;
/// The surface passes' grid cell in mean edge lengths, as on the CPU.
const CELL_EDGES: f32 = 2.0;

impl ClothWorld {
    /// Whether `run` can step on the card at all.
    fn fits_card(&self, run: &ClothRun, drive: Option<&Drive>) -> bool {
        let d = &run.desc;
        matches!(d.solver, ClothSolver::Vbd { .. })
            && run.springs.is_some()
            && drive.is_none()
            && d.pressure.is_none()
            && d.strain_limit.is_none()
            && run.rest.is_empty()
            && run.tethers.is_empty()
            && d.lines.is_empty()
            && !d.triangles.is_empty()
            && (!d.collide || self.card_shapes.shapes.iter().all(Option::is_some))
            && run.extensions.iter().all(|e| e.on_gpu())
        // Push Bodies alone doesn't keep it off the card: each frame the
        // cloth steps on the CPU only when a body it could push is in
        // reach, or liquid, sand or another cloth meets it
        // (`ClothWorld::step`). Kept off here whenever it collided, a
        // cloth with the app's defaults never stepped on the card, though
        // it touched only colliders.
    }

    /// Steps `run` into the next frame on the graphics card. False (and
    /// `cloth` untouched) when it steps on the CPU.
    pub(super) fn step_on_gpu(
        &self,
        run: &ClothRun,
        drive: Option<&Drive>,
        cloth: &mut ClothFrame,
        (before, now): (&FrameState, &FrameState),
        frame: i32,
    ) -> bool {
        let Some(gpu) = &self.gpu else {
            return false;
        };
        if !self.fits_card(run, drive) {
            return false;
        }
        let d = &run.desc;
        let substeps = d.substeps.max(1);
        let h = self.frame_seconds / substeps as f32;
        let n = cloth.positions.len();
        if n != run.mass.len() {
            return false;
        }
        let Some(forces) = self.forces.card_words(crate::setup::BodyId(d.id.0), frame) else {
            return false;
        };
        let mut lists = self.card_lists(run, cloth, (before, now), frame);
        lists.forces = forces;
        lists.times = (0..substeps)
            .map(|k| self.forces.elapsed(frame, (k + 1) as f32 / substeps as f32))
            .collect();
        let ClothSolver::Vbd { passes } = d.solver else {
            return false;
        };
        let mean = mean_edge(run, &cloth.positions);
        let gap = 2.0 * d.thickness;
        let params = ClothParams {
            passes: passes.max(1),
            bodies: d.collide && !self.colliders.is_empty(),
            self_collide: d.self_collide && d.thickness > 0.0,
            air: d.drag_normal > 0.0 || d.drag_tangent > 0.0,
            iterations: SURFACE_ITERATIONS,
            h,
            keep: 1.0 / (1.0 + d.damping * h),
            thickness: d.thickness,
            gap,
            gravity: array(self.gravity * d.gravity_scale * h),
            friction: d.friction,
            drag_normal: d.drag_normal,
            drag_tangent: d.drag_tangent,
            surf_cell: (CELL_EDGES * mean).max(gap).max(1.0e-6),
        };
        let x: Vec<[f32; 4]> = (cloth.positions.iter().zip(&run.inv_mass))
            .map(|(p, w)| [p[0], p[1], p[2], *w])
            .collect();
        let v: Vec<[f32; 4]> = (cloth.velocities.iter().zip(&run.mass))
            .map(|(p, m)| [p[0], p[1], p[2], *m])
            .collect();
        let job = ClothJob {
            params,
            substeps,
            lists: &lists,
            x: &x,
            v: &v,
        };
        let Some((positions, velocities)) = gpu.step_frame(&job) else {
            return false;
        };
        cloth.positions = positions;
        cloth.velocities = velocities;
        self.used_gpu.store(true, Ordering::Relaxed);
        true
    }

    /// The card's path, when it stepped any frame.
    pub fn compute_path(&self) -> Option<crate::solver::ComputePath> {
        let gpu = self.gpu.as_ref()?;
        self.used_gpu.load(Ordering::Relaxed).then(|| gpu.path())
    }

    /// The springs, colours, topology, bodies and pins of `run`'s frame
    /// as the card takes them.
    fn card_lists(
        &self,
        run: &ClothRun,
        cloth: &ClothFrame,
        (before, now): (&FrameState, &FrameState),
        frame: i32,
    ) -> ClothLists {
        let d = &run.desc;
        let n = cloth.positions.len();
        let mut l = ClothLists::default();
        if let Some(springs) = &run.springs {
            l.spring_start.push(0);
            for i in 0..n {
                for &(j, rest, k) in springs.of(i) {
                    let key = ((i as u32).min(j), (i as u32).max(j));
                    let edge = run.neighbours.contains(&key);
                    l.springs
                        .push([j, rest.to_bits(), k.to_bits(), u32::from(edge)]);
                }
                l.spring_start.push(l.springs.len() as u32);
                l.reach.push(springs.reach(i));
            }
            (l.order, l.colors) = colour(n, |i| springs.of(i).iter().map(|s| s.0).collect());
        }
        let piece = crate::cloth_self::pieces(n, &run.edges);
        l.rest = (d.points.iter().zip(&piece))
            .map(|(p, k)| (*p, *k))
            .collect();
        let mut around: Vec<Vec<u32>> = vec![Vec::new(); n];
        for (t, tri) in d.triangles.iter().enumerate() {
            for &i in tri {
                around[i as usize].push(t as u32);
            }
        }
        l.tri_start.push(0);
        for a in &around {
            l.tri_list.extend(a);
            l.tri_start.push(l.tri_list.len() as u32);
        }
        l.tris = d.triangles.clone();
        l.edges = run.edges.iter().map(|&(a, b, _)| [a, b]).collect();
        let substeps = d.substeps.max(1);
        let mut posed = Vec::new();
        for k in 0..substeps {
            let t = (k + 1) as f32 / substeps as f32;
            let pose = pin_pose(d, frame, t);
            let q = pose.rotation;
            l.poses
                .push((array(pose.translation), [q.x, q.y, q.z, q.w]));
            if d.collide {
                self.collider_poses(before, now, t, &mut posed);
                l.colliders_per_substep = posed.len() as u32;
                for p in &posed {
                    l.colliders.extend(self.card_collider(p));
                }
            }
        }
        if d.collide {
            l.shapes.clone_from(&self.card_shapes.words);
        }
        l.pins = (run.pins.iter())
            .map(|&(i, local)| (i, array(local)))
            .collect();
        l
    }

    /// One posed collider as the kernel's words.
    fn card_collider(&self, (ci, pose, lin, ang, _): &PosedCollider) -> [u32; COLLIDER_WORDS] {
        let f = f32::to_bits;
        let s = (self.card_shapes.shapes.get(*ci).copied().flatten()).unwrap_or_default();
        let (kind, a, b, size) = (s.kind, s.a, s.b, s.size);
        let (t, q) = (pose.translation, pose.rotation);
        [
            f(t.x),
            f(t.y),
            f(t.z),
            kind,
            f(q.x),
            f(q.y),
            f(q.z),
            f(q.w),
            f(lin.x),
            f(lin.y),
            f(lin.z),
            f(a),
            f(ang.x),
            f(ang.y),
            f(ang.z),
            f(b),
            f(size[0]),
            f(size[1]),
            f(size[2]),
            s.at,
        ]
    }
}

/// The cloth's mean edge length at `positions`.
fn mean_edge(run: &ClothRun, positions: &[[f32; 3]]) -> f32 {
    if run.edges.is_empty() {
        return 0.0;
    }
    let p = |i: u32| Vector::from(positions[i as usize]);
    let sum: f64 = (run.edges.iter())
        .map(|&(a, b, _)| f64::from((p(a) - p(b)).length()))
        .sum();
    (sum / run.edges.len() as f64) as f32
}
