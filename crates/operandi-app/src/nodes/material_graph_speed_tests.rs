//! What dragging one value of a MaterialX graph costs as the graph grows:
//! the whole frame (edit to picture, on a headless card when there is one)
//! with the Schematic shut and open, an idle frame, the 3D view's part
//! without the drawing (`look_ms`), and what reading the graph costs.
//!
//! `cargo test --release -p operandi-app material_graph_drag_probe -- --ignored --nocapture`
//! `OPERANDI_GRAPH_NODES=10,400` picks the sizes, `OPERANDI_OTHER_GRAPHS=0,20`
//! how many graphs nobody touches sit beside the dragged one, and
//! `OPERANDI_OTHERS_WORN=1` puts each of those on a box of its own.
use crate::tests::draw;
use crate::*;
use operandi_core::materialx::source::NodeAt;
use operandi_core::node_graph::{GraphMaterial, MaterialXGraph, StoredGraph};
use operandi_core::nodes::graph_layer_edit::{Gesture, GraphEdit};
use operandi_core::shader_tree::ShaderTreeEdit;
use std::fmt::Write as _;
use std::time::Instant;

const VIEW: Vec2 = vec2(1440., 900.);
/// Moves timed per drag; the median is reported.
const MOVES: usize = 12;

/// A graph of about `nodes` nodes: a tree of vector sums over positions
/// into the base colour, and a plain roughness, the value dragged.
fn graph_text(nodes: usize, roughness: f64) -> String {
    let mut out = String::from("<?xml version=\"1.0\"?>\n<materialx version=\"1.39\">\n");
    let inner = (nodes / 2).max(1);
    for n in (1..=inner * 2 + 1).rev() {
        if n > inner {
            let _ = writeln!(out, "  <position name=\"n{n}\" type=\"vector3\" />");
            continue;
        }
        let kind = if n % 2 == 0 { "multiply" } else { "add" };
        let _ = writeln!(
            out,
            "  <{kind} name=\"n{n}\" type=\"vector3\">\n    <input name=\"in1\" type=\"vector3\" nodename=\"n{}\" />\n    <input name=\"in2\" type=\"vector3\" nodename=\"n{}\" />\n  </{kind}>",
            n * 2,
            n * 2 + 1
        );
    }
    let _ = write!(
        out,
        "  <convert name=\"colour\" type=\"color3\">\n    <input name=\"in\" type=\"vector3\" nodename=\"n1\" />\n  </convert>\n  <open_pbr_surface name=\"surface\" type=\"surfaceshader\">\n    <input name=\"base_color\" type=\"color3\" nodename=\"colour\" />\n    <input name=\"specular_roughness\" type=\"float\" value=\"{roughness}\" />\n  </open_pbr_surface>\n  <surfacematerial name=\"M\" type=\"material\">\n    <input name=\"surfaceshader\" type=\"surfaceshader\" nodename=\"surface\" />\n  </surfacematerial>\n</materialx>\n"
    );
    out
}

fn stored(nodes: usize, roughness: f64) -> StoredGraph {
    let text = graph_text(nodes, roughness);
    StoredGraph {
        id: 1,
        material: GraphMaterial {
            name: "M".into(),
            output: "Material Output".into(),
            nodes: Vec::new(),
            links: Vec::new(),
            exposed: Vec::new(),
            groups_used: Vec::new(),
            extra: Default::default(),
        },
        groups: Vec::new(),
        source: Default::default(),
        licence: Default::default(),
        materialx: Some(MaterialXGraph::new("M", std::path::Path::new(""), text)),
    }
}

/// A new box wearing material `tag`.
fn add_box(a: &mut Operandi, tag: &str) {
    a.run(Command::NewMesh);
    a.activate(Tool::Box);
    a.run(Command::Preview(Parameters {
        size: DVec3::ONE,
        ..Default::default()
    }));
    a.run(Command::Apply);
    a.run(Command::Drop);
    let item = a.editor.scene.items.last_mut().unwrap();
    for face in item.mesh.faces.iter_mut() {
        face.material = tag.into();
    }
}

/// A box wearing a graph of `nodes` nodes, and `others` graphs like it on
/// materials nothing wears, or on a box each. Returns the first box's graph.
fn graph_scene(
    nodes: usize,
    others: usize,
    card: Option<&egui_wgpu::RenderState>,
) -> (Operandi, u64) {
    let mut a = Operandi::empty();
    if let Some(card) = card {
        a.viewport_gpu = Some(gpu::ViewportGpu::new(card.clone()));
    }
    let worn = std::env::var("OPERANDI_OTHERS_WORN").is_ok_and(|v| v == "1");
    for k in 0..if worn { others } else { 0 } {
        add_box(&mut a, &format!("Other {k}"));
    }
    add_box(&mut a, "M");
    let scene = &mut a.editor.scene;
    scene
        .put_node_graph_for_tag("M", stored(nodes, 0.3))
        .unwrap();
    let id = scene.shader_tree.node_graphs.graphs[0].id;
    for k in 0..others {
        scene
            .put_node_graph_for_tag(&format!("Other {k}"), stored(nodes, 0.4))
            .unwrap();
    }
    (a, id)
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

/// One drag step: the graph's roughness set, as the Schematic sends it.
fn set_roughness(a: &mut Operandi, graph: u64, value: f64) {
    let edit = GraphEdit::SetValue {
        node: NodeAt::top("surface"),
        input: "specular_roughness".into(),
        value: Some(value.to_string()),
    };
    assert!(
        a.run_ok(Command::ShaderTree(ShaderTreeEdit::Graph {
            graph,
            edit,
            gesture: Gesture::Continue,
        })),
        "{}",
        a.status
    );
}

/// One drag step's work for the 3D view before the card draws anything: the
/// materials folded again and the boxes coloured with them.
fn look_ms(a: &mut Operandi, id: u64) -> f64 {
    let mut resident = gpu_scene::Resident::default();
    let step = |a: &mut Operandi, resident: &mut gpu_scene::Resident, value: f64| {
        set_roughness(a, id, value);
        let scene = &a.editor.scene;
        resident.sync_materials(scene, false);
        for item in scene.items.iter().filter(|i| i.is_mesh()) {
            let world = scene.world_matrix(item.id).unwrap();
            std::hint::black_box(resident.item(item, world, None, None, &Default::default()));
        }
        std::hint::black_box(resident.gpu_materials());
    };
    step(a, &mut resident, 0.6);
    let ms = (0..MOVES)
        .map(|n| timed(|| step(a, &mut resident, 0.61 + 0.01 * n as f64)))
        .collect();
    median(ms)
}

fn sizes(name: &str, default: &str) -> Vec<usize> {
    std::env::var(name)
        .unwrap_or(default.into())
        .split(',')
        .map(|n| n.trim().parse().unwrap())
        .collect()
}

#[test]
#[ignore = "a timing probe; see the top of the file"]
fn material_graph_drag_probe() {
    let card = crate::performance_tests::headless_gpu();
    for nodes in sizes("OPERANDI_GRAPH_NODES", "10,400") {
        parts(nodes);
        for others in sizes("OPERANDI_OTHER_GRAPHS", "0,20") {
            drag(nodes, others, card.as_ref());
        }
    }
}

/// One reading of the text, one translation and one Schematic view of it.
fn parts(nodes: usize) {
    use operandi_core::materialx::{cycles, doc, view};
    let text = graph_text(nodes, 0.3);
    let d = doc::parse(&text).unwrap();
    let of = |f: &dyn Fn()| median((0..MOVES).map(|_| timed(f)).collect());
    println!(
        "GRAPH nodes={nodes} kilobytes={} read_ms={:.3} translate_ms={:.3} view_ms={:.3}",
        text.len() / 1024,
        of(&|| drop(std::hint::black_box(doc::parse(&text)))),
        of(&|| {
            let t = cycles::translate(&d, Some("M"), std::path::Path::new(""));
            assert!(std::hint::black_box(t).is_ok());
        }),
        of(&|| assert!(std::hint::black_box(view::graph(&d, Some("M"))).is_ok())),
    );
}

fn drag(nodes: usize, others: usize, card: Option<&egui_wgpu::RenderState>) {
    let (mut a, id) = graph_scene(nodes, others, card);
    let ctx = Context::default();
    theme::install(&ctx);
    let frame = |a: &mut Operandi| {
        std::hint::black_box(draw(a, &ctx, VIEW, vec![]));
        if let Some(card) = card {
            let _ = card
                .device
                .poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
        }
    };
    let mut line = format!("DRAG nodes={nodes} others={others} card={}", card.is_some());
    for schematic in [false, true] {
        if schematic {
            a.open_graph_window(id, None);
        }
        for _ in 0..4 {
            frame(&mut a);
        }
        let idle = median((0..MOVES).map(|_| timed(|| frame(&mut a))).collect());
        let step = median(
            (0..MOVES)
                .map(|n| {
                    let value = 0.31 + 0.01 * n as f64 + 0.2 * f64::from(u8::from(schematic));
                    timed(|| {
                        set_roughness(&mut a, id, value);
                        frame(&mut a);
                    })
                })
                .collect(),
        );
        let _ = write!(
            line,
            " | schematic={schematic} idle_ms={idle:.2} drag_ms={step:.2}"
        );
    }
    let _ = write!(line, " | look_ms={:.2}", look_ms(&mut a, id));
    println!("{line}");
}
