//! Show Edge Weights (Jason, 2026-12-22): a view draws its weighted edges in
//! the Edge Weight colour only while the setting is on or the Edge Weight
//! tool is live, in every selection mode. Checked on the painter's path and
//! read back from the graphics card.
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(900., 600.);
const MODES: [Mode; 4] = [Mode::Vertex, Mode::Edge, Mode::Polygon, Mode::Item];

/// A cube whose first four edges weigh 80 %, nothing selected.
fn weighted_cube() -> (Operandi, Context) {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let cube = operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    let edges = cube.edges();
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::edge_crease_geometry(&cube, &edges[..4], 0.8, false)
            .unwrap()
            .into();
    a.camera.view = View::Perspective;
    a.frame(false);
    (a, ctx)
}

fn show(a: &mut Operandi, on: bool) {
    a.execute(&format!("operandi.view3d.showEdgeWeights {on}"));
    assert_eq!(a.display.settings.drawing.edge_weights, on, "{}", a.status);
}

/// How many weighted-edge lines the painter drew this frame.
fn painted(a: &mut Operandi, ctx: &Context) -> usize {
    use crate::viewport::weighted_edge_color;
    let color = weighted_edge_color(0.8);
    draw(a, ctx, SIZE, vec![]);
    draw(a, ctx, SIZE, vec![])
        .shapes
        .iter()
        .filter(|s| matches!(&s.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == color))
        .count()
}

#[test]
fn weighted_edges_draw_only_while_shown_in_every_mode() {
    let (mut a, ctx) = weighted_cube();
    for mode in MODES {
        a.run(Command::Mode(mode));
        show(&mut a, false);
        assert_eq!(painted(&mut a, &ctx), 0, "{mode:?}, off");
        show(&mut a, true);
        assert!(painted(&mut a, &ctx) > 0, "{mode:?}, on");
    }
}

#[test]
fn the_edge_weight_tool_shows_them_while_live() {
    let (mut a, ctx) = weighted_cube();
    a.run(Command::Mode(Mode::Edge));
    assert_eq!(painted(&mut a, &ctx), 0);
    a.execute("Edge Weight");
    assert!(painted(&mut a, &ctx) > 0, "{}", a.status);
    // The tool leaves the setting alone, so dropping it hides them again.
    a.run(Command::Drop);
    assert!(!a.display.settings.drawing.edge_weights);
    assert_eq!(painted(&mut a, &ctx), 0);
}

fn picture(a: &mut Operandi, ctx: &Context) -> Vec<u8> {
    for _ in 0..3 {
        let _ = draw(a, ctx, SIZE, vec![]);
    }
    a.viewport_gpu.as_ref().unwrap().read_views().remove(0).2
}

fn differing(p: &[u8], q: &[u8]) -> usize {
    p.chunks(4)
        .zip(q.chunks(4))
        .filter(|(p, q)| p.iter().zip(*q).any(|(a, b)| a.abs_diff(*b) > 12))
        .count()
}

#[test]
fn the_graphics_card_draws_them_only_while_shown() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let (mut a, ctx) = weighted_cube();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    for mode in MODES {
        a.run(Command::Mode(mode));
        show(&mut a, false);
        let off = picture(&mut a, &ctx);
        show(&mut a, true);
        let on = picture(&mut a, &ctx);
        let changed = differing(&off, &on);
        assert!(changed > 200, "{mode:?}: {changed} pixels");
        show(&mut a, false);
        let back = picture(&mut a, &ctx);
        assert!(differing(&off, &back) < 20, "{mode:?}: off again");
    }
}
