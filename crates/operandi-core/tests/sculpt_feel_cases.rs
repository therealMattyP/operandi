//! Sculpt feel (spec sculpt-feel-2026-12-04, SF-01..31): the reference's
//! measured cases, driven through the sculpt stroke the way the app drives
//! it (press, pointer samples, dab spacing), on the spec's fixtures.
//!
//! Every case is run and reported (`--nocapture` prints the table). The
//! cases in `MUST_MATCH` must match within the spec's tolerance; the rest
//! are open questions or provisional fits, logged in
//! docs/SPECIFICATION_QUESTIONS.md (SF-Q1..Q9).
use glam::{DVec3, Vec2};
use operandi_core::brush_engine::{DabPlace, Spacing};
use operandi_core::sculpt::{Dab, DensityMode, OffsetMode, SmoothMode, Stroke, StrokeSetup};
use operandi_core::*;
use serde_json::Value;

/// The fixture grid: 64 × 64 quads over 2 m, centred, normals +Y.
const QUADS: u32 = 64;
const SIZE: f64 = 2.;
/// Section 8: metres per pixel in the reference's Top view.
const METRES_PER_PIXEL: f64 = 0.00268;
/// Section 8: a per-sample "dab" starts one spacing before the point and
/// moves 1 px per sample to this many spacings past the start.
const SAMPLE_DAB_SPACINGS: f64 = 1.4;
/// The spec's tolerance: 5 % of the reference, or this, whichever is
/// larger.
const TOLERANCE_ABS: f64 = 0.0005;
const TOLERANCE_REL: f64 = 0.05;

/// Cases that must match today (every metric the case measures).
const MUST_MATCH: &[&str] = &[
    // SF-01, SF-06: one dab's peak and its scaling with Amount and R;
    // holding still adds nothing (SF-03).
    "push-flat-dab",
    "push-dab-amt10",
    "push-dab-amt100",
    "push-dab-R0125",
    "push-dab-R05",
    "push-hold30",
    "inflate-flat-dab",
    "inflate-dab-amt10",
    "inflate-dab-amt100",
    "inflate-dab-R0125",
    "inflate-dab-R05",
    "inflate-hold30",
    "carve-flat-dab",
    "carve-dab-amt10",
    "carve-dab-amt100",
    "carve-dab-R0125",
    "carve-dab-R05",
    "carve-hold30",
    // SF-08 Absolute.
    "push-absolute-dab",
    // SF-10, SF-11, SF-13, SF-14: lines, Attenuated and Additive.
    "push-line-dense",
    "inflate-line-dense",
    "carve-line-dense",
    "carve-line-sparse",
    "push-attenuated-twice",
    "push-additive-twice",
    "push-dens-additive-hold",
    // SF-12 Maximum Stroke.
    "push-dens-max-hold",
    "push-max-twice",
    // SF-07 step.
    "push-step100-dense",
    "push-step20-dense",
    "push-additive-step20-dense",
    // SF-17 Smooth on a bump.
    "smooth-bump-dab",
    // SF-20 Fold.
    "fold-flat-dab",
    "fold-dab-amt10",
    "fold-dab-amt100",
    "fold-dab-R0125",
    "fold-dab-R05",
    "fold-hold30",
    // SF-21 Scar, one dab.
    "scar-flat-dab",
    "scar-dab-amt10",
    "scar-dab-R0125",
    "scar-dab-R05",
    "scar-hold30",
    // SF-22 Flatten, one dab.
    "flatten-bump-dab",
    "flatten-dab-amt10",
    "flatten-dab-amt100",
    "flatten-dab-R0125",
    "flatten-dab-R05",
    "flatten-hold30",
    // SF-23 Clay.
    "clay-flat-dab",
    "clay-dab-amt10",
    "clay-dab-amt100",
    "clay-dab-R0125",
    "clay-dab-R05",
    "clay-hold30",
    // SF-25 Emboss.
    "emboss-flat-dab",
    "emboss-dab-amt10",
    "emboss-dab-amt100",
    "emboss-dab-R05",
    "emboss-hold30",
    "emboss-line-dense",
    "emboss-line-sparse",
    // SF-30 Move.
    "move-flat-dab",
    "move-dab-amt10",
    "move-dab-amt100",
    "move-dab-R0125",
    "move-dab-R05",
    "move-line-dense",
    "move-line-sparse",
];

fn cases() -> Value {
    let path = format!(
        "{}/specifications/sculpt-feel-2026-12-04/cases.json",
        env!("OPERANDI_SPECS_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

/// The fixture's height at (x, z), grid indices (i, j) (SF section 8).
fn height(fixture: &str, x: f64, z: f64, i: u32, j: u32) -> f64 {
    let even = (i + j).is_multiple_of(2);
    let i = i as f64;
    let pi = std::f64::consts::PI;
    match fixture {
        "flat" => 0.,
        "checker" => {
            if even {
                0.01
            } else {
                -0.01
            }
        }
        "stripes4" => 0.01 * (pi * i / 2.).cos(),
        "stripes8" => 0.01 * (pi * i / 4.).cos(),
        "stripes16" => 0.01 * (pi * i / 8.).cos(),
        "stripes32" => 0.01 * (pi * i / 16.).cos(),
        "bump" => 0.1 * (-(x * x + z * z) / 0.16).exp(),
        "ridge" => 0.05 * (-z * z / 0.01).exp(),
        other => panic!("unknown fixture {other}"),
    }
}

fn grid(fixture: &str) -> Mesh {
    let mut mesh = Mesh::default();
    let step = SIZE / QUADS as f64;
    for j in 0..=QUADS {
        for i in 0..=QUADS {
            let (x, z) = (i as f64 * step - SIZE / 2., j as f64 * step - SIZE / 2.);
            mesh.vertices
                .push(DVec3::new(x, height(fixture, x, z, i, j), z));
        }
    }
    let n = QUADS;
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            // Wound so the normals face +Y.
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

fn setup(brush: SculptBrush, case: &Value) -> StrokeSetup {
    let mut settings = brush.defaults();
    let attrs = &case["attrs"];
    if let Some(v) = attrs["offset_amount"].as_f64() {
        settings.offset_amount = v;
    }
    if let Some(v) = attrs["smooth_amount"].as_f64() {
        settings.smooth_amount = v;
    }
    if let Some(v) = attrs["step"].as_f64() {
        settings.step = v;
    }
    if let Some(v) = attrs["offset_distance"].as_f64() {
        settings.offset_distance = v;
    }
    if attrs["offset_mode"] == "Absolute" {
        settings.offset_mode = OffsetMode::Absolute;
    }
    match attrs["density_mode"].as_str() {
        Some("Additive") => settings.density_mode = DensityMode::Additive,
        Some("Maximum Stroke") => settings.density_mode = DensityMode::MaxStroke,
        Some(other) => panic!("density {other}"),
        None => {}
    }
    if attrs["smooth_mode"] == "Uniform" {
        settings.smooth_mode = SmoothMode::Uniform;
    }
    let mods: Vec<&str> = case["mods"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap())
        .collect();
    StrokeSetup {
        brush,
        settings,
        ctrl: mods.contains(&"ctrl"),
        shift: mods.contains(&"shift"),
        symmetry: Symmetry::OFF,
        falloff: None,
        lock_borders: false,
        lock_corners: true,
        radius: case["R"].as_f64().unwrap(),
        weight_map: None,
    }
}

fn brush_of(name: &str) -> SculptBrush {
    SculptBrush::from_command(&format!("sculpt.{name}")).unwrap_or_else(|| panic!("{name}"))
}

/// The smooth surface under (x, z): the ripple fixtures count as flat.
fn surface(fixture: &str, x: f64, z: f64) -> f64 {
    match fixture {
        "bump" | "ridge" => height(fixture, x, z, 0, 0),
        _ => 0.,
    }
}

/// A dab (or sample) at surface point (x, z) of the fixture.
fn dab_at(fixture: &str, x: f64, z: f64, radius: f64) -> Dab {
    Dab {
        center: DVec3::new(x, surface(fixture, x, z), z),
        radius,
        view: DVec3::Y,
        normal: DVec3::Y,
        pressure: 1.,
    }
}

/// Runs a case's stroke the way the app does; returns the points after.
fn run(case: &Value) -> (Vec<DVec3>, Vec<DVec3>) {
    let fixture = case["fixture"].as_str().unwrap();
    let brush = brush_of(case["brush"].as_str().unwrap());
    let radius = case["R"].as_f64().unwrap();
    let xz: Vec<(f64, f64)> = case["xz"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap()))
        .collect();
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = grid(fixture).into();
    let id = e.scene.active().unwrap().id;
    let before = e.scene.item(id).unwrap().mesh.vertices.clone();
    let setup = setup(brush, case);
    let gap_px = setup.settings.spacing() * radius / METRES_PER_PIXEL;
    let mut stroke = Stroke::begin(&e.scene, &[id], setup).unwrap().unwrap();
    let dab = |x: f64, z: f64| dab_at(fixture, x, z, radius);
    let moving = xz.windows(2).any(|w| w[0] != w[1]);
    let (x0, z0) = xz[0];
    if stroke.is_grab() {
        stroke.press(dab(x0, z0));
        for &(x, z) in &xz[1..] {
            if brush == SculptBrush::Emboss {
                stroke.emboss_to(x - x0, 1.);
            } else {
                stroke.grab_to(DVec3::new(x - x0, 0., z - z0), 1.);
            }
        }
    } else if !moving {
        // A "dab" (and holding still after it, which adds nothing):
        // section 8's drive, a press one spacing before the point and a
        // move of 1 px a sample to 1.4 spacings, which lays one spaced
        // dab exactly at the point.
        let gap = gap_px * METRES_PER_PIXEL;
        let samples = (SAMPLE_DAB_SPACINGS * gap_px).round() as usize;
        let start = x0 - gap;
        stroke.press(dab(start, z0));
        let mut dabbed = false;
        for k in 1..=samples {
            let x = start + k as f64 * METRES_PER_PIXEL;
            if stroke.per_sample() {
                stroke.dab(dab(x, z0));
            } else if !dabbed && x >= x0 - 1e-9 {
                stroke.dab(dab(x0, z0));
                dabbed = true;
            }
        }
    } else {
        stroke.press(dab(x0, z0));
        let screen = |x: f64, z: f64| {
            Vec2::new((x / METRES_PER_PIXEL) as f32, (z / METRES_PER_PIXEL) as f32)
        };
        let place = |x: f64, z: f64| DabPlace {
            screen: screen(x, z),
            point: dab(x, z).center,
            normal: DVec3::Y,
            pressure: 1.,
        };
        let mut spacer = Spacing {
            last: Some(place(x0, z0)),
            carry: 0.,
        };
        let mut last = (x0, z0);
        for &(x, z) in &xz[1..] {
            if stroke.per_sample() {
                if (x, z) != last {
                    stroke.dab(dab(x, z));
                }
            } else {
                for p in spacer.advance(place(x, z), || gap_px, 10_000) {
                    stroke.dab(Dab {
                        center: p.point,
                        ..dab(p.point.x, p.point.z)
                    });
                }
            }
            last = (x, z);
        }
    }
    stroke.flush(&mut e.scene);
    let after = e.scene.item(id).unwrap().mesh.vertices.clone();
    (before, after)
}

/// The case's measures from our result (the names `reference` uses).
fn measure(case: &Value, before: &[DVec3], after: &[DVec3]) -> Vec<(&'static str, f64)> {
    let mut max_disp = 0f64;
    let mut max_dy = 0f64;
    let mut max_tangential = 0f64;
    for (b, a) in before.iter().zip(after) {
        let d = *a - *b;
        max_disp = max_disp.max(d.length());
        if d.y.abs() > max_dy.abs() {
            max_dy = d.y;
        }
        max_tangential = max_tangential.max((d.x * d.x + d.z * d.z).sqrt());
    }
    let centre = (QUADS / 2 * (QUADS + 1) + QUADS / 2) as usize;
    let mut out = vec![
        ("max_disp", max_disp),
        ("max_dy", max_dy),
        ("max_tangential", max_tangential),
    ];
    let r = &case["reference"];
    if r.get("centre_height_after").is_some() {
        out.push(("centre_height_after", after[centre].y));
    }
    if r.get("centre_residual").is_some() && before[centre].y != 0. {
        out.push(("centre_residual", after[centre].y / before[centre].y));
    }
    out
}

fn within(got: f64, want: f64) -> bool {
    (got - want).abs() <= (want.abs() * TOLERANCE_REL).max(TOLERANCE_ABS)
}

#[test]
fn sculpt_feel_reference_cases() {
    let root = cases();
    let mut report = String::new();
    let mut failures = Vec::new();
    let mut matched = 0;
    let all = root["cases"].as_array().unwrap();
    for case in all {
        let id = case["id"].as_str().unwrap();
        let (before, after) = run(case);
        let mut ok = true;
        let mut line = format!("{id:32}");
        for (name, got) in measure(case, &before, &after) {
            let Some(want) = case["reference"][name].as_f64() else {
                continue;
            };
            let good = within(got, want);
            ok &= good;
            line += &format!(" {name}={got:.5}/{want:.5}{}", if good { "" } else { "!" });
        }
        report += &format!("{} {line}\n", if ok { "ok  " } else { "MISS" });
        if ok {
            matched += 1;
        } else if MUST_MATCH.contains(&id) {
            failures.push(line);
        }
    }
    println!("{report}{matched} of {} cases match", all.len());
    if let Ok(path) = std::env::var("OPERANDI_SCULPT_FEEL_REPORT") {
        std::fs::write(path, &report).unwrap();
    }
    assert!(
        failures.is_empty(),
        "cases that must match:\n{}",
        failures.join("\n")
    );
}
