//! A small smooth mesh that moves as a whole (a playing morph, skin or
//! cloth) draws as patches on the graphics card from then on
//! (subdivision_view.rs `moves`), and nothing on screen tells: the picture
//! is the stored surface's, wire included.
use crate::*;
use operandi_core::subdivision::Toggle;

/// A ball of `sides` × `sides` polygons with bumps, smoothed by `kind`.
fn ball(sides: u32, kind: Toggle) -> operandi_core::Mesh {
    let mut mesh = operandi_core::globe_geometry(
        DVec3::ZERO,
        RadialParameters {
            radius: DVec3::ONE,
            sides,
            segments: sides,
        },
    )
    .unwrap();
    for p in mesh.vertices.iter_mut() {
        *p *= 1. + 0.05 * (p.x * 7.).sin() * (p.y * 5.).cos();
    }
    operandi_core::subdivision::toggle(&mesh, &[], kind).unwrap()
}

/// `mesh` as a playing morph shapes it at `t`: every point moved.
fn shaped(mesh: &operandi_core::Mesh, t: f64) -> operandi_core::Mesh {
    let mut out = mesh.clone();
    for p in out.vertices.iter_mut() {
        *p += DVec3::new(0.1, 0.2 * (p.x * 3.).cos(), 0.05) * t;
    }
    out
}

fn show(a: &mut Operandi, mesh: operandi_core::Mesh) {
    a.editor.scene.items.last_mut().unwrap().mesh = mesh.into();
}

/// The view after `mesh` was shown in each of `shapes` in turn, and how
/// many items drew as patches in the end.
fn picture(
    mesh: &operandi_core::Mesh,
    shapes: &[f64],
    setup: &dyn Fn(&mut Operandi),
) -> Option<(Vec<u8>, usize)> {
    let state = crate::performance_tests::headless_gpu()?;
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.camera.view = crate::camera::View::Perspective;
    a.run(Command::NewMesh);
    show(&mut a, mesh.clone());
    a.run(Command::Mode(Mode::Item));
    a.display.settings.drawing.item_mode_wireframe = true;
    a.frame(false);
    setup(&mut a);
    for &t in shapes {
        show(&mut a, shaped(mesh, t));
        for _ in 0..2 {
            crate::tests::draw(&mut a, &ctx, vec2(900., 600.), vec![]);
        }
    }
    let gpu = a.viewport_gpu.as_ref().unwrap();
    let drawn = gpu.patched_items();
    let (_, _, rgba) = gpu.read_views().into_iter().next()?;
    Some((rgba, drawn))
}

/// The share of the pixels of `a` and `b` more than `least`/255 apart.
fn apart(a: &[u8], b: &[u8], least: u8) -> f64 {
    let far = a
        .chunks(4)
        .zip(b.chunks(4))
        .filter(|(p, q)| p.iter().zip(*q).any(|(x, y)| x.abs_diff(*y) > least));
    far.count() as f64 / (a.len() / 4) as f64
}

/// Moved, the mesh draws on the card and looks as the stored surface of
/// that very shape does: with a dense wire (which patches otherwise fade on
/// small polygons), selected or not, and in every selection mode.
#[test]
fn a_moving_smooth_mesh_looks_as_it_does_at_rest() {
    type Setup = Box<dyn Fn(&mut Operandi)>;
    let select = |mode: Mode| -> Setup {
        Box::new(move |a| {
            a.run(Command::Mode(mode));
            let edges = &a.editor.scene.active().unwrap().mesh.faces[300].vertices;
            let edge = operandi_core::topology::edge_key(edges[0], edges[1]);
            let points = edges.clone();
            let selection = &mut a.editor.scene.selection;
            match mode {
                Mode::Vertex => selection.vertices = points.into(),
                Mode::Edge => selection.edges = vec![edge].into(),
                _ => selection.faces = vec![300, 301, 340].into(),
            }
        })
    };
    let cases: Vec<(&str, u32, Setup)> = vec![
        ("dense wire", 90, Box::new(|_| {})),
        (
            "not selected",
            90,
            Box::new(|a| a.editor.scene.select_item(None)),
        ),
        ("points", 36, select(Mode::Vertex)),
        ("edges", 36, select(Mode::Edge)),
        ("polygons", 36, select(Mode::Polygon)),
    ];
    /// The most pixels a little and far off.
    const OFF: f64 = 0.004;
    const FAR: f64 = 0.0002;
    let mut worst: f64 = 0.;
    for kind in [Toggle::Subdivision, Toggle::CatmullClark] {
        for (name, sides, setup) in &cases {
            let mesh = ball(*sides, kind);
            let (Some(moved), Some(rest), Some(before)) = (
                picture(&mesh, &[0., 0.5, 1.], setup.as_ref()),
                picture(&mesh, &[1.], setup.as_ref()),
                picture(&mesh, &[0.], setup.as_ref()),
            ) else {
                println!("no graphics device");
                return;
            };
            let what = format!("{name}, {kind:?}");
            assert_eq!((moved.1, rest.1), (1, 0), "{what}: moving on the card");
            // A stroke along a curve and one of short pieces cover a pixel
            // here and there a little differently.
            let (off, far) = (apart(&moved.0, &rest.0, 8), apart(&moved.0, &rest.0, 80));
            let change = apart(&rest.0, &before.0, 8);
            println!("{what}: {:.3}% off, {:.3}% far off", off * 100., far * 100.);
            if let Some(dir) = std::env::var_os("OPERANDI_KEEP_PICTURES") {
                for (part, rgba) in [("moved", &moved.0), ("rest", &rest.0)] {
                    let name = format!("{what} {part}.rgba").replace([' ', ','], "_");
                    std::fs::write(std::path::Path::new(&dir).join(name), rgba).unwrap();
                }
            }
            worst = worst.max(off / OFF).max(far / FAR);
            assert!(change > 0.02, "{what}: the move shows");
        }
    }
    assert!(worst <= 1., "the pictures differ (above)");
}

/// Which meshes go to the card: one whose points mostly move, until its
/// polygons change. Not one with a few points moving (its stored surface
/// updates near them), and none whose patches would look different.
#[test]
fn only_a_mesh_moving_as_a_whole_goes_to_the_card() {
    for kind in [Toggle::Subdivision, Toggle::CatmullClark] {
        let mesh = ball(24, kind);
        let start = |mesh: &operandi_core::Mesh, patterned: bool| {
            let mut a = Operandi::empty();
            a.run(Command::NewMesh);
            show(&mut a, mesh.clone());
            let shown = a.editor.scene.active().unwrap();
            let cache = &a.subdivision_cache;
            cache.plan(1, std::iter::once(shown), [].into_iter(), patterned, false);
            assert!(cache.patches(shown).is_none(), "at rest it is stored");
            assert!(cache.get(shown).is_some());
            a
        };
        let on_card = |a: &Operandi| {
            let shown = a.editor.scene.active().unwrap();
            a.subdivision_cache.patches(shown).is_some()
        };
        // A few points: stored.
        let mut a = start(&mesh, false);
        let mut few = mesh.clone();
        few.vertices[40].z += 0.1;
        show(&mut a, few);
        assert!(!on_card(&a), "{kind:?}: a small drag");
        // All of them: on the card, and no surface worked out for it.
        let full = a.subdivision_cache.full_builds();
        for t in [0.3, 0.6, 0.9] {
            show(&mut a, shaped(&mesh, t));
            assert!(on_card(&a), "{kind:?}: playing");
        }
        assert_eq!(a.subdivision_cache.full_builds(), full);
        // It stops where it is, and stays as it is.
        assert!(on_card(&a), "{kind:?}: stopped");
        // A polygon goes: modelling again, stored.
        let mut cut = shaped(&mesh, 0.9);
        cut.faces.pop();
        cut.attributes.representations.pop();
        show(&mut a, cut);
        assert!(!on_card(&a), "{kind:?}: modelled");

        // A crease, a procedural layer, a locked polygon.
        let mut creased = mesh.clone();
        let edge = &mesh.faces[50].vertices;
        creased.attributes.creases.push(operandi_core::MeshCrease {
            a: edge[0].min(edge[1]),
            b: edge[0].max(edge[1]),
            weight: 1.,
        });
        let mut a = start(&creased, false);
        show(&mut a, shaped(&creased, 1.));
        assert!(!on_card(&a), "{kind:?}: creased");
        let mut a = start(&mesh, true);
        show(&mut a, shaped(&mesh, 1.));
        assert!(!on_card(&a), "{kind:?}: a procedural layer");
        let mut a = start(&mesh, false);
        a.editor.scene.active_mut().unwrap().elements.locked.faces = [3].into_iter().collect();
        show(&mut a, shaped(&mesh, 1.));
        assert!(!on_card(&a), "{kind:?}: a locked polygon");
    }
}
