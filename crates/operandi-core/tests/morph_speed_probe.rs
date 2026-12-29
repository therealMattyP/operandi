//! How fast a point drag and a sculpt stroke run on a dense mesh with and
//! without a picked morph (morph maps, PR 1's before/after numbers).
//! Ignored: run by hand in release,
//! `cargo test --release -p operandi-core --test all morph_speed_probe -- --ignored --nocapture`.
use glam::DVec3;
use operandi_core::evaluate::Purpose;
use operandi_core::morph_maps::MorphKind;
use operandi_core::*;
use std::time::{Duration, Instant};

/// Points per side of the probe grid (a million points).
const SIDE: u32 = 1000;
/// Drag frames timed per case.
const FRAMES: usize = 30;

fn grid() -> Mesh {
    let vertices = (0..SIDE * SIDE)
        .map(|i| DVec3::new((i % SIDE) as f64 * 0.01, 0., (i / SIDE) as f64 * 0.01))
        .collect();
    let faces: Vec<Face> = (0..SIDE - 1)
        .flat_map(|r| (0..SIDE - 1).map(move |c| (r, c)))
        .map(|(r, c)| {
            let a = r * SIDE + c;
            Face {
                vertices: vec![a, a + SIDE, a + SIDE + 1, a + 1],
                uv: None,
                material: "Default".into(),
                smooth: true,
                part: None,
                material_label: None,
            }
        })
        .collect();
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

fn editor(morph: Option<MorphKind>) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = grid().into();
    if let Some(kind) = morph {
        e.dispatch(Command::NewMorph {
            name: "M".into(),
            kind,
            init: true,
        })
        .unwrap();
    }
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    // A 32 x 32 patch in the middle.
    let mid = SIDE / 2;
    e.scene.selection.vertices = (0..32u32)
        .flat_map(|r| (0..32u32).map(move |c| (mid + r) * SIDE + mid + c))
        .collect::<Vec<_>>()
        .into();
    e
}

fn median(mut t: Vec<Duration>) -> Duration {
    t.sort();
    t[t.len() / 2]
}

/// One drag frame (the Move tool's preview) and the redraw's shown scene.
fn drag(e: &mut Editor) -> (Duration, Duration) {
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut frame = Vec::new();
    let mut draw = Vec::new();
    for f in 0..FRAMES {
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.delta = DVec3::new(0., 0.001 * (f + 1) as f64, 0.);
        let t = Instant::now();
        e.dispatch(Command::Preview(p)).unwrap();
        frame.push(t.elapsed());
        let t = Instant::now();
        let shown = e.evaluated(Purpose::Display { base_edit: None });
        std::hint::black_box(shown.items.len());
        draw.push(t.elapsed());
    }
    e.dispatch(Command::Drop).unwrap();
    (median(frame), median(draw))
}

/// A sculpt stroke's set-aside and its commit (5,000 points moved).
fn stroke(e: &mut Editor) -> Duration {
    let id = e.scene.active().unwrap().id;
    let t = Instant::now();
    let stash = e.begin_morph_stroke();
    let points: Vec<(u32, DVec3)> = (0..5000u32)
        .map(|v| {
            (
                v * 100,
                e.scene.active().unwrap().mesh.vertices[(v * 100) as usize] + DVec3::Y * 0.01,
            )
        })
        .collect();
    if let Some(stash) = stash {
        e.end_morph_stroke(stash);
    }
    e.dispatch(Command::SculptStroke(Box::new(SculptEdit {
        label: "Push Stroke".into(),
        items: vec![sculpt::SculptItemEdit { item: id, points }],
    })))
    .unwrap();
    t.elapsed()
}

#[test]
#[ignore = "timing probe, run by hand in release"]
fn morph_speed_probe() {
    for (label, morph, pick) in [
        ("no morph", None, false),
        (
            "relative morph, not picked",
            Some(MorphKind::Relative),
            false,
        ),
        ("relative morph, picked", Some(MorphKind::Relative), true),
        ("absolute morph, picked", Some(MorphKind::Absolute), true),
    ] {
        let mut e = editor(morph);
        if !pick {
            e.dispatch(Command::PickMorphs(Vec::new())).unwrap();
        }
        let (frame, draw) = drag(&mut e);
        let stroke = stroke(&mut e);
        println!(
            "{label:28} drag frame {:>7.2} ms | shown scene {:>7.2} ms | stroke commit {:>7.2} ms",
            frame.as_secs_f64() * 1e3,
            draw.as_secs_f64() * 1e3,
            stroke.as_secs_f64() * 1e3
        );
    }
}
