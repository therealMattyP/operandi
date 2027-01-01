//! Clay's build-up (spec brush-fixes-2027-01-01 CLAY, CLB-01..11), against
//! the numbers the spec's rule gives.
use glam::DVec3;
use operandi_core::sculpt::{Dab, Stroke, StrokeSetup};
use operandi_core::*;

const SIZE: f64 = 2.;
const BUMP: f64 = 0.3;
const RADIUS: f64 = 0.249375;
/// How far apart the spec's dabs are.
const GAP: f64 = 0.0263;
/// The spec: the build lands within 2 % of the rule.
const TOLERANCE: f64 = 0.02;

/// `n` × `n` quads over 2 m in XZ with a smooth bump `height` high in the
/// middle, normals +Y.
fn grid(n: u32, height: f64) -> Mesh {
    let mut mesh = Mesh::default();
    let at = |k: u32| k as f64 * SIZE / n as f64 - SIZE / 2.;
    for j in 0..=n {
        for i in 0..=n {
            let (x, z) = (at(i), at(j));
            let y = height * (-(x * x + z * z) / 0.16).exp();
            mesh.vertices.push(DVec3::new(x, y, z));
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            mesh.faces.push(Face {
                vertices: vec![a, a + n + 1, a + n + 2, a + 1],
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    mesh
}

fn clay(radius: f64) -> StrokeSetup {
    StrokeSetup {
        brush: SculptBrush::Clay,
        settings: SculptBrush::Clay.defaults(),
        ctrl: false,
        shift: false,
        symmetry: Symmetry::OFF,
        falloff: None,
        lock_borders: false,
        lock_corners: true,
        radius,
        weight_map: None,
    }
}

/// How far each point moved: `dabs` dabs `gap` apart along +x from
/// (`x`, 0), seen from the top, each on the surface as it is then.
fn moves(mesh: Mesh, setup: StrokeSetup, x: f64, gap: f64, dabs: usize) -> Vec<DVec3> {
    pressed(mesh, setup, x, gap, dabs, 1.)
}

fn pressed(
    mesh: Mesh,
    setup: StrokeSetup,
    x: f64,
    gap: f64,
    dabs: usize,
    pressure: f64,
) -> Vec<DVec3> {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    let id = e.scene.active().unwrap().id;
    let before = e.scene.item(id).unwrap().mesh.vertices.clone();
    let radius = setup.radius;
    let mut s = Stroke::begin(&e.scene, &[id], setup).unwrap().unwrap();
    for k in 0..dabs {
        let from = DVec3::new(x + gap * k as f64, 5., 0.);
        let hit = s.pick(from, -DVec3::Y).unwrap();
        s.dab(Dab {
            center: hit.point,
            radius,
            view: DVec3::Y,
            normal: hit.normal,
            pressure,
        });
        s.flush(&mut e.scene);
    }
    let after = &e.scene.item(id).unwrap().mesh.vertices;
    after.iter().zip(&before).map(|(a, b)| *a - *b).collect()
}

fn largest(moves: &[DVec3]) -> f64 {
    moves.iter().map(|m| m.length()).fold(0., f64::max)
}

fn close(got: f64, want: f64, case: &str) {
    // The spec's numbers have four decimals.
    let slack = want * TOLERANCE + 0.00005;
    assert!(
        (got - want).abs() <= slack,
        "{case}: {got:.5}, want {want:.5}"
    );
}

/// CLB-05: one dab on a flat mesh raises the middle by 0.1 × Offset Amount
/// × R.
#[test]
fn one_dab_rises_by_level_and_amount() {
    for (amount, want) in [(0.1, 0.0025), (0.5, 0.0125), (1., 0.025)] {
        let mut st = clay(0.25);
        st.settings.offset_amount = amount;
        let out = moves(grid(64, 0.), st, 0., GAP, 1);
        close(largest(&out), want, &format!("Amount {amount}"));
    }
}

/// CLB-01..07: a drag keeps building, as far as the rule says.
#[test]
fn drags_build_up_like_the_rule() {
    for (n, height, x, dabs, want) in [
        (8, BUMP, 0., 1, 0.0125),
        (8, BUMP, 0., 2, 0.0228),
        (8, BUMP, 0., 5, 0.0344),
        (8, BUMP, 0., 10, 0.0543),
        (8, BUMP, 0., 20, 0.0657),
        (16, BUMP, 0., 1, 0.0070),
        (16, BUMP, 0., 2, 0.0137),
        (16, BUMP, 0., 5, 0.0270),
        (16, BUMP, 0., 10, 0.0440),
        (16, BUMP, 0., 20, 0.0502),
        (8, 0., -0.6, 46, 0.0668),
        (8, BUMP, -0.6, 46, 0.0675),
        (16, BUMP, -0.6, 46, 0.0540),
        (64, BUMP, -0.6, 46, 0.0543),
    ] {
        let out = moves(grid(n, height), clay(RADIUS), x, GAP, dabs);
        let case = format!("N {n}, height {height}, {dabs} dabs from {x}");
        close(largest(&out), want, &case);
    }
    let out = moves(grid(64, 0.), clay(0.25), -0.4, 0.025, 33);
    close(largest(&out), 0.0596, "N 64 flat, 33 dabs");
}

/// CLB-06: the fade belongs to the stroke: a second stroke builds again.
#[test]
fn a_new_stroke_builds_from_zero() {
    let first = moves(grid(16, 0.), clay(RADIUS), 0., 0., 200);
    let limit = 0.35 * RADIUS;
    assert!(largest(&first) <= limit + 1e-9);
    let mut risen = grid(16, 0.);
    for (v, m) in risen.vertices.iter_mut().zip(&first) {
        *v += *m;
    }
    let second = moves(risen, clay(RADIUS), 0., 0., 200);
    assert!(largest(&second) > 0.1 * limit, "{}", largest(&second));
}

/// CLB-10: pressure scales the rise last.
#[test]
fn pressure_scales_the_rise() {
    let run = |pressure| largest(&pressed(grid(16, 0.), clay(RADIUS), 0., 0., 1, pressure));
    assert!((run(0.5) - run(1.) / 2.).abs() < 1e-12);
    assert_eq!(run(0.), 0.);
}

/// CLB-08: Ctrl keeps the rule it had before the build-up: these are the
/// depths main gave on 2027-01-01.
#[test]
fn ctrl_cuts_as_before() {
    for (height, x, dabs, want) in [
        (0., 0., 200, 0.040766611961),
        (BUMP, 0., 5, 0.069711389068),
        (BUMP, -0.6, 46, 0.083951853998),
    ] {
        let mut st = clay(RADIUS);
        st.ctrl = true;
        let out = moves(
            grid(16, height),
            st,
            x,
            if x == 0. { 0. } else { GAP },
            dabs,
        );
        let got = largest(&out);
        assert!((got - want).abs() < 1e-9, "{got}, want {want}");
    }
}

/// CLB-01: seen from the side, a dab's spot is still looked up on the press
/// surface, so a stroke at a slant builds as evenly as one from above.
#[test]
fn a_slanted_view_builds_as_much() {
    let run = |view: DVec3| {
        let mut e = Editor::default();
        e.dispatch(Command::NewMesh).unwrap();
        e.scene.active_mut().unwrap().mesh = grid(32, 0.).into();
        let id = e.scene.active().unwrap().id;
        let mut s = Stroke::begin(&e.scene, &[id], clay(RADIUS))
            .unwrap()
            .unwrap();
        for _ in 0..40 {
            let hit = s.pick(view * 5., -view).unwrap();
            s.dab(Dab {
                center: hit.point,
                radius: RADIUS,
                view,
                normal: hit.normal,
                pressure: 1.,
            });
            s.flush(&mut e.scene);
        }
        e.scene.item(id).unwrap().mesh.vertices.clone()
    };
    let above = run(DVec3::Y);
    let slanted = run(DVec3::new(0.8, 0.6, 0.));
    for (a, b) in above.iter().zip(&slanted) {
        assert!(a.distance(*b) < 1e-9, "{a} {b}");
    }
}
