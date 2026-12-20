//! Opt-in timing of a whole sculpt stroke on a big mesh, split into the
//! parts the app runs: the press (`Stroke::begin`), each frame (dabs, the
//! flush into the scene while the viewport still holds last frame's mesh,
//! the stroke's own pick) and the release (`Command::SculptStroke`: the
//! undo step). Original analytic geometry only, never user scenes.
//!
//! `OPERANDI_SCULPT_PROBE_N=1000 cargo test --release -p operandi-core --lib sculpt_speed_probe -- --ignored --nocapture`
use super::*;
use crate::{Command, Editor, Face};
use std::time::Instant;

/// Default grid size: 1000 × 1000 = 1M quads, about a sculpting mesh.
const DEFAULT_N: u32 = 1000;
/// Frames in the measured stroke; each lays `DABS_PER_FRAME` dabs.
const FRAMES: usize = 60;
const DABS_PER_FRAME: usize = 3;
/// Brush radius on the 1 m wide grid (about 8k points under it at 1M).
const RADIUS: f64 = 0.05;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

/// `n` × `n` quads, 1 m wide, gently waved, each with a material name like
/// an imported mesh (a polygon copy then allocates like a real one).
pub(crate) fn wavy_grid(n: u32) -> Mesh {
    let mut mesh = Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (i as f64 / n as f64 - 0.5, j as f64 / n as f64 - 0.5);
            let z = 0.01 * (x * 40.).sin() * (y * 30.).cos();
            mesh.vertices.push(DVec3::new(x, y, z));
        }
    }
    let faces = &mut *mesh.faces;
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            faces.push(Face {
                vertices: vec![a, a + 1, a + n + 2, a + n + 1],
                uv: None,
                material: "Default".into(),
                smooth: true,
                part: None,
                material_label: None,
            });
        }
    }
    mesh
}

#[test]
#[ignore = "opt-in sculpt stroke timing on a 1M-quad mesh (release)"]
fn sculpt_speed_probe() {
    let n = std::env::var("OPERANDI_SCULPT_PROBE_N")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_N);
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    e.scene.active_mut().unwrap().mesh = wavy_grid(n).into();
    // A first command, so history holds the mesh like a real session.
    e.scene.item(id).unwrap().mesh.edge_counts();
    println!(
        "mesh: {} points, {} polygons",
        e.scene.item(id).unwrap().mesh.vertices.len(),
        e.scene.item(id).unwrap().mesh.faces.len()
    );
    let cases = [
        ("Push", SculptBrush::Push, Symmetry::OFF),
        ("Push again", SculptBrush::Push, Symmetry::OFF),
        ("Push, symmetry X", SculptBrush::Push, Symmetry::x()),
        (
            "Push, topology symmetry",
            SculptBrush::Push,
            Symmetry {
                topology: true,
                ..Symmetry::x()
            },
        ),
        ("Smooth", SculptBrush::Smooth, Symmetry::OFF),
        ("Clay", SculptBrush::Clay, Symmetry::OFF),
    ];
    for (round, brush, symmetry) in cases {
        let mut setup = StrokeSetup {
            brush,
            settings: brush.defaults(),
            ctrl: false,
            shift: false,
            symmetry,
            falloff: None,
            lock_borders: false,
            lock_corners: true,
            radius: RADIUS,
            weight_map: None,
        };
        setup.settings.offset_amount = 0.2;
        let t = Instant::now();
        let mut s = Stroke::begin(&e.scene, &[id], setup).unwrap().unwrap();
        let begin = ms(t);
        let (mut dab, mut flush, mut pick) = (0., 0., 0.);
        let mut worst: f64 = 0.;
        for k in 0..FRAMES {
            let frame = Instant::now();
            let t = Instant::now();
            for j in 0..DABS_PER_FRAME {
                let x =
                    -0.4 + 0.8 * (DABS_PER_FRAME * k + j) as f64 / (FRAMES * DABS_PER_FRAME) as f64;
                s.dab(Dab {
                    center: DVec3::new(x, 0.1 * (x * 6.).sin(), 0.),
                    radius: RADIUS,
                    view: DVec3::Z,
                    normal: DVec3::Z,
                    pressure: 1.,
                });
            }
            dab += ms(t);
            // The viewport holds last frame's mesh while the stroke writes.
            let held = e.scene.item(id).unwrap().mesh.clone();
            let t = Instant::now();
            s.flush(&mut e.scene);
            flush += ms(t);
            drop(held);
            let t = Instant::now();
            s.pick(DVec3::new(0., 0., 3.), -DVec3::Z);
            pick += ms(t);
            worst = worst.max(ms(frame));
        }
        let t = Instant::now();
        let edit = s.edit();
        let edit_ms = ms(t);
        let moved = edit.items.first().map_or(0, |i| i.points.len());
        let t = Instant::now();
        s.restore(&mut e.scene);
        let restore = ms(t);
        let t = Instant::now();
        e.dispatch(Command::SculptStroke(Box::new(edit))).unwrap();
        let commit = ms(t);
        let f = FRAMES as f64;
        println!(
            "{round}: press {begin:.1} ms | per frame: {DABS_PER_FRAME} dabs {:.2} ms, flush {:.2} ms, pick {:.3} ms, worst frame {worst:.1} ms | release: edit {edit_ms:.1} ms ({moved} points), restore {restore:.1} ms, undo step {commit:.1} ms",
            dab / f,
            flush / f,
            pick / f,
        );
    }
}
