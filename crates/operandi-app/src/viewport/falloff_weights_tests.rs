//! Falloff shading on big meshes: it shows, it follows every change, and
//! what is left out is said.
use super::*;
use crate::tests::box_app;
use crate::view_display::Style;
use operandi_core::{LinearFalloff, RadialFalloff};

/// A flat grid of `side` × `side` quads, 1 m wide, centred on the origin.
fn grid(side: u32) -> Mesh {
    let row = side + 1;
    let at = |i: u32| f64::from(i) / f64::from(side) - 0.5;
    let mut mesh = Mesh {
        vertices: (0..row * row)
            .map(|i| DVec3::new(at(i % row), 0., at(i / row)))
            .collect(),
        ..Default::default()
    };
    *mesh.faces = (0..side * side)
        .map(|k| {
            let a = k / side * row + k % side;
            operandi_core::Face {
                vertices: vec![a, a + row, a + row + 1, a + 1],
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            }
        })
        .collect();
    mesh
}

fn linear(end: f64) -> Falloff {
    Falloff::Linear(LinearFalloff {
        start: DVec3::new(-0.5, 0., 0.),
        end: DVec3::new(end, 0., 0.),
        ..Default::default()
    })
}

pub(crate) fn app(side: u32) -> Operandi {
    let mut a = box_app();
    a.editor.scene.active_mut().unwrap().mesh = grid(side).into();
    a.run(Command::Mode(Mode::Polygon));
    a.run(Command::SpatialFalloff(Some(linear(0.5))));
    a
}

fn tint(a: &Operandi) -> Arc<[f32]> {
    a.falloff_tint().expect("falloff shading").weights
}

/// Greg, 2026-12-29: subdividing a model past 20,000 points made its
/// falloff shading go away with Show Falloffs still ticked.
#[test]
fn falloff_shading_stays_when_a_mesh_grows_past_20_000_points() {
    let mut a = app(100);
    assert!(a.falloff_tint().is_some());
    a.execute("poly.subdivide flat");
    let points = a.editor.scene.active().unwrap().mesh.vertices.len();
    assert!(points > 20_000, "{points}: {}", a.status);
    let weights = tint(&a);
    assert_eq!(weights.len(), points);
    let mesh = a.editor.scene.active().unwrap().mesh.clone();
    for (v, w) in mesh.vertices.iter().zip(weights.iter()) {
        assert!((f64::from(*w) - (0.5 - v.x)).abs() < 1e-5, "{v}: {w}");
    }
    assert!(a.falloff_notes().is_empty());
}

/// The weights are worked out once, and again after each thing they
/// depend on changes.
#[test]
fn falloff_weights_are_kept_until_something_changes() {
    let mut a = app(20);
    let first = tint(&a);
    assert!(
        Arc::ptr_eq(&first, &tint(&a)),
        "worked out again for nothing"
    );
    let changed = |a: &Operandi, last: &Arc<[f32]>, what: &str| {
        let now = tint(a);
        assert_ne!(now, *last, "{what}");
        now
    };
    a.run(Command::SpatialFalloff(Some(linear(0.2))));
    let last = changed(&a, &first, "the falloff");
    a.editor.scene.selection.faces = vec![0].into();
    let last = changed(&a, &last, "the selection");
    a.editor.scene.selection.faces = Default::default();
    let last = changed(&a, &last, "the selection cleared");
    a.editor.scene.active_mut().unwrap().transform.translation.x = 0.25;
    let last = changed(&a, &last, "the item's place");
    a.editor.scene.active_mut().unwrap().mesh.vertices[0].x += 0.01;
    let last = changed(&a, &last, "a point");
    a.run(Command::AddedFalloffs(vec![(
        Falloff::Radial(RadialFalloff::default()),
        operandi_core::MixMode::Multiply,
    )]));
    assert_eq!(a.editor.added_falloffs.len(), 1, "{}", a.status);
    changed(&a, &last, "an added falloff");
    a.run(Command::SpatialFalloff(None));
    assert!(a.falloff_tint().is_none());
    assert!(a.falloff_weights_memo.0.borrow().is_none(), "holds a mesh");
}

/// A drag that changes the falloff shades the mesh as it goes, big or
/// small; only a falloff worked out by walking a big mesh waits for the end.
#[test]
fn shading_follows_a_falloffs_drag() {
    let soft = |radius: f64| {
        Falloff::SoftSelection(operandi_core::SoftSelectionFalloff {
            radius,
            ..Default::default()
        })
    };
    for (side, from, to, live) in [
        (20, linear(0.5), linear(0.2), true),
        (320, linear(0.5), linear(0.2), true),
        (20, soft(0.1), soft(0.3), true),
        (320, soft(0.1), soft(0.3), false),
    ] {
        let mut a = app(side);
        a.editor.scene.selection.faces = vec![0].into();
        if from != linear(0.5) {
            a.run(Command::SpatialFalloff(Some(from)));
        }
        let before = tint(&a);
        a.editor.begin_falloff_edit();
        a.editor.spatial_falloff = Some(to);
        assert_eq!(tint(&a) != before, live, "during the drag");
        a.editor.finish_falloff_edit();
        assert!(tint(&a) != before, "after the drag");
    }
}

/// A view has nothing to leave out, and nothing to say, on a big mesh.
#[test]
fn a_big_meshs_falloff_shows_whole() {
    let mut a = app(150);
    assert!(a.falloff_notes().is_empty(), "a shaded view");
    a.display.set_style(Style::Wireframe, false);
    assert!(a.falloff_notes().is_empty(), "a wireframe one");
    a.display.set_style(Style::Shaded, false);
    a.editor.scene.active_mut().unwrap().mesh = Mesh {
        vertices: vec![DVec3::ZERO; 600_000],
        ..Default::default()
    }
    .into();
    assert!(
        a.falloff_tint().is_some(),
        "500,000 points was once the most"
    );
    assert!(a.falloff_notes().is_empty());
}
