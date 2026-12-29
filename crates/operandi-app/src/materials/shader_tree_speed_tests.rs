//! What one material slider drag costs as the Shader Tree grows: the whole
//! frame (pointer to picture, on a headless card when there is one), the
//! command alone, and an idle frame, each with the Shader Tree panel shown.
//!
//! `cargo test --release -p operandi-app shader_tree_drag_probe -- --ignored --nocapture`
//! `OPERANDI_TREE_LAYERS=40,400,4000` picks the sizes.
use crate::tests::{draw, pointer};
use crate::*;
use operandi_core::shader_tree::{NewLayer, NodeId, NodeKind, ShaderTreeEdit};
use std::time::Instant;

const VIEW: Vec2 = vec2(1440., 900.);
/// Meshes in the scene, each with its own material.
const PARTS: usize = 10;
/// Moves timed per drag; the median is reported.
const MOVES: usize = 12;
/// Rows of one material: its group, the material and two textures.
const LAYERS_PER_MATERIAL: usize = 4;

/// `layers` layers: Material Groups with a Material and two textures each,
/// the first few on their own meshes.
fn many_materials(layers: usize, card: Option<&egui_wgpu::RenderState>) -> Operandi {
    let mut a = Operandi::empty();
    if let Some(card) = card {
        a.viewport_gpu = Some(gpu::ViewportGpu::new(card.clone()));
    }
    for part in 0..PARTS {
        a.run(Command::NewMesh);
        a.activate(Tool::Box);
        a.run(Command::Preview(Parameters {
            size: DVec3::ONE,
            ..Default::default()
        }));
        a.run(Command::Apply);
        a.run(Command::Drop);
        let item = a.editor.scene.items.last_mut().unwrap();
        item.transform.translation.x = part as f64 * 2.;
        for face in item.mesh.faces.iter_mut() {
            face.material = format!("M{part}").into();
        }
    }
    let grey = operandi_core::Material::default();
    let tree = &mut a.editor.scene.shader_tree;
    for k in 0..layers / LAYERS_PER_MATERIAL {
        let material = tree.ensure_material(&format!("M{k}"), &grey).unwrap();
        let parent = tree.get(material).unwrap().parent;
        for layer in [NewLayer::Constant, NewLayer::Constant] {
            tree.add(layer, parent).unwrap();
        }
    }
    a
}

fn median(mut ms: Vec<f64>) -> f64 {
    ms.sort_by(f64::total_cmp);
    ms[ms.len() / 2]
}

fn timed(f: impl FnOnce()) -> f64 {
    let t = Instant::now();
    f();
    t.elapsed().as_secs_f64() * 1000.
}

fn recolour(a: &mut Operandi, id: NodeId, red: f64) {
    let mut node = a.editor.scene.shader_tree.get(id).unwrap().clone();
    if let NodeKind::Material(m) = &mut node.kind {
        m.diffuse_color[0] = red;
    }
    assert!(a.run_ok(Command::ShaderTree(ShaderTreeEdit::Replace {
        node,
        continuing: true,
    })));
}

#[test]
#[ignore = "a timing probe; see the top of the file"]
fn shader_tree_drag_probe() {
    let card = crate::performance_tests::headless_gpu();
    let sizes = std::env::var("OPERANDI_TREE_LAYERS").unwrap_or("40,400,4000".into());
    for layers in sizes.split(',').map(|n| n.trim().parse().unwrap()) {
        let mut a = many_materials(layers, card.as_ref());
        let ctx = Context::default();
        theme::install(&ctx);
        let frame = |a: &mut Operandi, events| {
            timed(|| {
                std::hint::black_box(draw(a, &ctx, VIEW, events));
                if let Some(card) = &card {
                    let _ = card
                        .device
                        .poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
                }
            })
        };
        let id = a.editor.scene.shader_tree.material_for_tag("M0").unwrap();
        a.upper_frame.show_page(1);
        a.shading.selected = vec![id];
        a.properties_tab = crate::material_layout::MATERIAL_REF_TAB.into();
        for _ in 0..3 {
            frame(&mut a, vec![]);
        }
        let idle = median((0..5).map(|_| frame(&mut a, vec![])).collect());
        let command = median(
            (0..MOVES)
                .map(|n| timed(|| recolour(&mut a, id, 0.1 + n as f64 * 0.01)))
                .collect(),
        );
        frame(&mut a, vec![]);
        // The first third of the swatch row edits red.
        let swatch = crate::ui_inventory::take_rects()["Diffuse Color"];
        let from = pos2(swatch.left() + swatch.width() / 6., swatch.center().y);
        frame(&mut a, vec![Event::PointerMoved(from)]);
        frame(&mut a, vec![pointer(from, true, Modifiers::NONE)]);
        let steps = a.editor.history.undo.len();
        let mut moves = Vec::new();
        for n in 0..MOVES {
            let was = a.editor.scene.shader_tree.clone();
            let at = from + vec2(8. + 2. * n as f32, 0.);
            moves.push(frame(&mut a, vec![Event::PointerMoved(at)]));
            assert!(a.editor.scene.shader_tree != was, "move {n} edited nothing");
        }
        assert!(a.editor.history.undo.len() <= steps + 1);
        println!(
            "TREE layers={layers} card={} idle_ms={idle:.2} command_ms={command:.2} drag_ms={:.2}",
            card.is_some(),
            median(moves)
        );
    }
}

/// The panel makes its rows every frame. Work that walks the tree again for
/// each row took minutes here; walking it a few times takes milliseconds.
#[test]
fn rows_of_a_big_tree_are_quick() {
    let layers = 4_000;
    let a = many_materials(layers, None);
    let ms = timed(|| assert!(a.shading_tree_rows().len() > layers));
    assert!(ms < 3_000., "{ms:.0} ms for {layers} layers");
}
