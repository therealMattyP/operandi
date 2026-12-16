//! Pointer-to-viewport timings. No pixels are read back or written.
use super::*;
use crate::tests::pointer;
use operandi_core::shader_tree::NodeKind;

const STEPS: usize = 24;
// Start above the drag threshold, then advance along a short section of the field.
const FIRST_MOVE: f32 = 8.;
const STEP: f32 = 2.;

fn colour(a: &Operandi, id: u64) -> [f64; 3] {
    let NodeKind::Material(m) = &a.editor.scene.shader_tree.get(id).unwrap().kind else {
        panic!("expected a material")
    };
    m.diffuse_color
}

fn stale(a: &Operandi) -> usize {
    a.editor
        .scene
        .items
        .iter()
        .filter(|i| a.resident_cache.looks_changed(i))
        .count()
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}

fn timed(run: &Run, a: &mut Operandi, events: Vec<Event>, label: &str, n: usize) -> f64 {
    let counters = a.rebuild_totals();
    let draws = draw_calls(a);
    let start = Instant::now();
    let output = crate::tests::draw(a, &run.ctx, VIEW, events);
    drop(std::hint::black_box(output));
    let cpu = ms(start);
    run.device
        .poll(egui_wgpu::wgpu::PollType::wait_indefinitely())
        .unwrap();
    let total = ms(start);
    let now = a.rebuild_totals();
    println!(
        "SLIDER {label} n={n} total_ms={total:.3} cpu_ms={cpu:.3} wait_ms={:.3} builds={} upload_mb={:.3} draws={} stale={} behind={}",
        total - cpu,
        now.gpu_meshes - counters.gpu_meshes,
        (now.uploaded - counters.uploaded) as f64 / MB,
        draw_calls(a) - draws,
        stale(a),
        a.resident_cache.building_behind()
    );
    total
}

/// `dir`: the drag's direction (one point long).
fn drag(run: &mut Run, a: &mut Operandi, id: u64, from: Pos2, dir: Vec2, name: &str) {
    run.frame(a, vec![Event::PointerMoved(from)]);
    run.frame(a, vec![pointer(from, true, Modifiers::NONE)]);
    run.measure(a, name, |run, a| {
        let mut frames = Vec::new();
        for n in 0..STEPS {
            let old = colour(a, id);
            let p = from + dir * (FIRST_MOVE + STEP * n as f32);
            frames.push(timed(run, a, vec![Event::PointerMoved(p)], name, n));
            assert_ne!(old, colour(a, id), "{name} move {n} missed its widget");
        }
        (frames, 0)
    });
    let to = from + dir * (FIRST_MOVE + STEP * (STEPS - 1) as f32);
    run.measure(a, &format!("{name}_release"), |run, a| {
        let mut frames = vec![timed(
            run,
            a,
            vec![pointer(to, false, Modifiers::NONE)],
            "release",
            0,
        )];
        frames.extend(shown(run, a));
        assert_eq!(stale(a), 0, "the final colour did not finish");
        (frames, 0)
    });
}

pub(super) fn run(run: &mut Run, a: &mut Operandi) {
    let mut coverage = BTreeMap::<String, (u64, usize)>::new();
    let mut total = 0;
    for item in &a.editor.scene.items {
        let summary = item.mesh.face_summary();
        total += summary.plain_triangles;
        for tag in &summary.materials {
            if !operandi_core::material::is_default_name(tag) {
                let entry = coverage.entry(tag.clone()).or_default();
                entry.0 += summary.plain_triangles;
                entry.1 += 1;
            }
        }
    }
    // Changes invalidate whole mesh entries, including mixed-material meshes.
    let (tag, (triangles, items)) = coverage
        .into_iter()
        .max_by_key(|(_, counts)| *counts)
        .unwrap();
    println!(
        "SLIDER-SCENE triangles={total} affected_item_triangles={triangles} affected_items={items}"
    );
    let tree = &mut a.editor.scene.shader_tree;
    tree.ensure_material(&tag, &operandi_core::Material::default())
        .unwrap();
    let id = tree.material_for_tag(&tag).unwrap();
    a.shading.selected = vec![id];
    a.upper_frame.show_page(1);
    a.properties_tab = crate::material_layout::MATERIAL_REF_TAB.into();
    a.import_message = None;
    shown(run, a);
    run.frame(a, vec![]);
    let swatch = crate::ui_inventory::take_rects()["Diffuse Color"];
    // The first third of the row edits red; green and blue stay fixed.
    let from = pos2(swatch.left() + swatch.width() / 6., swatch.center().y);
    run.measure(a, "slider_idle", |run, a| {
        (
            (0..STEPS)
                .map(|n| timed(run, a, vec![], "idle", n))
                .collect(),
            0,
        )
    });
    drag(run, a, id, from, vec2(1., 0.), "swatch_drag");
    crate::colour_picker::saturation_strip_for_test();
    run.frame(
        a,
        vec![
            Event::PointerMoved(from),
            pointer(from, true, Modifiers::NONE),
        ],
    );
    run.frame(a, vec![pointer(from, false, Modifiers::NONE)]);
    for _ in 0..3 {
        run.frame(a, vec![]);
    }
    assert!(
        crate::colour_picker::is_open(),
        "swatch did not open its picker"
    );
    let strip = crate::colour_picker::strip_rect_for_test().expect("picker strip drawn");
    let from = pos2(strip.center().x, strip.bottom() - strip.height() * 0.2);
    run.frame(a, vec![Event::PointerMoved(from)]);
    // The strip stands beside the picker area: drag it upwards.
    drag(run, a, id, from, vec2(0., -1.), "saturation_drag");
}
