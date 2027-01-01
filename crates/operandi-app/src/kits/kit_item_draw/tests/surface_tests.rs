//! Ray marched surfaces in kit item drawings (`sdf` entries), the items a
//! drawing is made from (`draw_inputs`) and the kit's redraw call.
//!
//! Acceptance criteria (KIT_PLATFORM 4.5):
//! 1. A surface is kept with its numbers; a value change asks once, and
//!    the kit may leave out a shader text Operandi holds (`shaders`).
//! 2. A shader that doesn't compile leaves the item its box and says why.
//! 3. With `draw_inputs = ["children"]`, a child's change asks again and
//!    moving the drawn item with its children doesn't; undo asks again.
//! 4. `operandi.kit.itemRedraw` asks once more; the scene doesn't change.
//! 5. After a driver reset the kit's surfaces stay off (its boxes, one
//!    message naming the kit) until `operandi.kit.surfaces` turns them on.
//! 6. A click inside a surface's box picks the item.
//! 7. On a graphics card: the surface draws, follows its numbers, hides
//!    behind a mesh, takes the selection fill and sharpens after a change.
use super::*;
use operandi_core::kits::kit_manifest::DrawInput;

/// A sphere of radius `kit_params[0].x`, red.
const SPHERE: &str = "fn kit_map(p: vec3<f32>) -> vec4<f32> { return vec4<f32>(length(p) - kit_params[0].x, 0.9, 0.05, 0.05); }\nfn kit_dist(p: vec3<f32>) -> f32 { return kit_map(p).x; }";

/// A sphere of the item's radius, sending its shader text only when
/// Operandi doesn't hold it yet.
fn sphere(arguments: &Value) -> Vec<DrawPrimitive> {
    let radius = arguments["values"]["radius"].as_f64().unwrap() as f32;
    let held = arguments["shaders"]
        .as_array()
        .is_some_and(|ids| ids.iter().any(|id| id == "sphere"));
    vec![mark(
        Space::ItemMetres,
        Depth::Tested,
        Primitive::Sdf {
            shader_id: "sphere".into(),
            shader: (!held).then(|| SPHERE.to_owned()),
            params: vec![radius, 0., 0., 0.],
            params_packet: None,
            bounds: [[-1.; 3], [1.; 3]],
        },
    )]
}

/// A rig whose kind lists `inputs` as its `draw_inputs`.
fn rig_with_inputs(tag: &str, inputs: Vec<DrawInput>, draw: Answer) -> Rig {
    let rig = Rig::new(tag, false, draw);
    let mut kinds = kind_manifest(&rig.kit, false);
    for kind in &mut kinds {
        kind.draw_inputs.clone_from(&inputs);
    }
    kit_items::set_worker_item_kinds(&rig.kit, kinds);
    rig
}

/// A frame after a change made straight to the scene (no command): the
/// history didn't move, so the items are looked at again by hand.
fn frame_after_edit(rig: &mut Rig) {
    rig.a.kit_pythons.item_draws.swept = None;
    rig.frame();
}

fn last_call(rig: &Rig) -> Value {
    rig.fake.0.borrow().calls.last().cloned().unwrap()
}

#[test]
fn a_surface_keeps_its_numbers_and_its_shader_is_sent_once() {
    let mut rig = Rig::new("surface", false, Box::new(sphere));
    let id = rig.add();
    rig.frame();
    assert_eq!(rig.calls(), 1);
    assert_eq!(last_call(&rig)["shaders"], json!([]));
    let first = rig.a.kit_pythons.item_draws.drawing(id).unwrap().clone();
    assert_eq!(first.surfaces.len(), 1);
    assert_eq!(first.surfaces[0].params[0], 0.5);
    assert_eq!(&*first.surfaces[0].shader, SPHERE);
    // The list keeps the surface's place, without its text and numbers.
    assert!(matches!(
        &first.list[0].primitive,
        Primitive::Sdf { shader: None, params, .. } if params.is_empty()
    ));
    rig.a.execute(&format!("item.channel radius 0.8 item:{id}"));
    rig.frame();
    assert_eq!(rig.calls(), 2, "one value change, one call");
    assert_eq!(last_call(&rig)["shaders"], json!(["sphere"]));
    let second = rig.a.kit_pythons.item_draws.drawing(id).unwrap().clone();
    assert_eq!(second.surfaces[0].params[0], 0.8);
    assert!(Arc::ptr_eq(
        &first.surfaces[0].shader,
        &second.surfaces[0].shader
    ));
    assert!(
        second.changed && !first.changed,
        "a replacement is a change"
    );
    // The surface's text and numbers count towards the kit's budget.
    assert!(second.bytes >= SPHERE.len() + 16);
}

#[test]
fn a_shader_that_does_not_compile_leaves_the_box_and_says_why() {
    let broken = |_: &Value| {
        vec![mark(
            Space::ItemMetres,
            Depth::Tested,
            Primitive::Sdf {
                shader_id: "broken".into(),
                shader: Some("fn kit_map(p: vec3<f32>) -> vec4<f32> { return 1.0; }".into()),
                params: Vec::new(),
                params_packet: None,
                bounds: [[-1.; 3], [1.; 3]],
            },
        )]
    };
    let mut rig = Rig::new("broken", false, Box::new(broken));
    let id = rig.add();
    rig.frame();
    assert!(!rig.drawn(id));
    let reports = rig.a.kit_pythons.item_draws.take_reports();
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert!(reports[0].contains("broken") && reports[0].contains("compile"));
}

#[test]
fn a_child_change_asks_again_and_moving_the_parent_does_not() {
    let mut rig = rig_with_inputs("children", vec![DrawInput::Children], Box::new(sphere));
    let id = rig.add();
    let mesh = rig.a.editor.scene.items[0].id;
    rig.a.editor.scene.item_mut(mesh).unwrap().parent = Some(id);
    rig.frame();
    assert_eq!(rig.calls(), 1);
    let inputs = last_call(&rig)["inputs"].clone();
    assert_eq!(inputs.as_array().unwrap().len(), 1, "{inputs}");
    assert_eq!(inputs[0]["id"], json!(mesh));
    assert_eq!(inputs[0]["kind"], json!("mesh"));
    assert!(inputs[0]["mesh_revision"].is_string());
    // The drawn item moves with its child: nothing it reads changed.
    rig.a
        .editor
        .scene
        .item_mut(id)
        .unwrap()
        .transform
        .translation = DVec3::new(2., 0., 0.);
    frame_after_edit(&mut rig);
    assert_eq!(rig.calls(), 1, "moving the drawn item never asks again");
    // The child moves on its own: asked again, with its new placement.
    rig.a
        .editor
        .scene
        .item_mut(mesh)
        .unwrap()
        .transform
        .translation = DVec3::new(0., 1., 0.);
    frame_after_edit(&mut rig);
    assert_eq!(rig.calls(), 2);
    assert_eq!(
        last_call(&rig)["inputs"][0]["matrix"][3],
        json!([0., 1., 0.])
    );
    // An edit to its points asks again; undoing it shows the drawing kept.
    rig.a.execute("item.channel radius 0.7");
    rig.frame();
    let before_undo = rig.calls();
    rig.a.run(Command::Undo);
    rig.frame();
    assert_eq!(rig.calls(), before_undo, "undo shows the kept answer");
}

#[test]
fn an_item_without_draw_inputs_gets_none() {
    let mut rig = Rig::new("noinputs", false, Box::new(sphere));
    let id = rig.add();
    let mesh = rig.a.editor.scene.items[0].id;
    rig.a.editor.scene.item_mut(mesh).unwrap().parent = Some(id);
    rig.frame();
    assert!(last_call(&rig).get("inputs").is_none());
    rig.a
        .editor
        .scene
        .item_mut(mesh)
        .unwrap()
        .transform
        .translation = DVec3::new(0., 1., 0.);
    frame_after_edit(&mut rig);
    assert_eq!(rig.calls(), 1, "children aren't read without draw_inputs");
}

#[test]
fn a_drawing_with_inputs_knows_the_items_above_it_and_is_asked_again_when_they_change() {
    let mut rig = rig_with_inputs("ancestors", vec![DrawInput::Children], Box::new(sphere));
    let id = rig.add();
    rig.frame();
    assert_eq!(last_call(&rig)["ancestors"], json!([]));
    let mesh = rig.a.editor.scene.items[0].id;
    rig.a.editor.scene.item_mut(id).unwrap().parent = Some(mesh);
    frame_after_edit(&mut rig);
    assert_eq!(rig.calls(), 2);
    let above = &last_call(&rig)["ancestors"];
    assert_eq!(above[0]["id"], json!(mesh));
    assert_eq!(above[0]["kind"], json!("mesh"));
}

#[test]
fn redraw_asks_once_more_and_changes_nothing_else() {
    let mut rig = Rig::new("redraw", false, Box::new(sphere));
    let id = rig.add();
    rig.frame();
    let serial = rig.a.editor.history.history_serial;
    rig.a.execute(&format!("operandi.kit.itemRedraw item:{id}"));
    rig.frame();
    rig.frame();
    assert_eq!(rig.calls(), 2);
    assert_eq!(rig.a.editor.history.history_serial, serial, "no undo step");
    let mesh = rig.a.editor.scene.items[0].id;
    rig.a
        .execute(&format!("operandi.kit.itemRedraw item:{mesh}"));
    assert!(
        rig.a.status.contains("doesn't draw itself") || rig.a.status.contains("not a kit item")
    );
}

#[test]
fn after_a_driver_reset_the_kits_surfaces_stay_off_until_turned_on() {
    let mut rig = Rig::new("surfoff", false, Box::new(sphere));
    let id = rig.add();
    rig.frame();
    let draws = &mut rig.a.kit_pythons.item_draws;
    assert_eq!(draws.surfacing_kits(), [rig.kit.clone()].into());
    // What the restarted copy reads from kit-surfaces-off.json.
    draws.set_surfaces_off([rig.kit.clone()].into());
    rig.frame();
    assert!(!rig.drawn(id), "its box");
    let reports = rig.a.kit_pythons.item_draws.take_reports();
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert!(reports[0].contains(&rig.kit) && reports[0].contains("operandi.kit.surfaces"));
    rig.a
        .kit_pythons
        .item_draws
        .set_surfaces_off(Default::default());
    rig.frame();
    assert!(rig.drawn(id), "on again");
}

#[test]
fn the_surfaces_command_saves_the_kits_kept_off() {
    let mut a = Operandi::empty();
    let path = a.environment.paths().kit_surfaces_off();
    let kit = format!("surfaces_cmd_{}", std::process::id());
    a.execute(&format!("operandi.kit.surfaces id:{kit} on:false"));
    assert!(surfaces::read_off(&path).contains(&kit), "{}", a.status);
    a.execute(&format!("operandi.kit.surfaces id:{kit} on:true"));
    assert!(!surfaces::read_off(&path).contains(&kit), "{}", a.status);
}

#[test]
fn a_click_inside_a_surfaces_box_picks_the_item() {
    let mut rig = Rig::new("surfpick", false, Box::new(sphere));
    let id = rig.add();
    rig.frame();
    let item = rig.a.editor.scene.item(id).unwrap().clone();
    let r = view_rect();
    let world = rig.a.editor.scene.world_matrix(id).unwrap();
    let centre = rig
        .a
        .camera
        .project(world.transform_point3(DVec3::ZERO), r)
        .unwrap()
        .0;
    assert_eq!(rig.a.kit_item_drawing_distance(&item, r, centre), Some(0.));
    let far = centre + vec2(300., 250.);
    assert_ne!(rig.a.kit_item_drawing_distance(&item, r, far), Some(0.));
}

/// The 3D view as the graphics card drew it, after a few frames.
fn picture(a: &mut Operandi, ctx: &Context) -> image::RgbaImage {
    for _ in 0..3 {
        crate::tests::draw(a, ctx, vec2(640., 480.), vec![]);
    }
    let (_, [w, h], rgba) = a.viewport_gpu.as_ref().unwrap().read_views().remove(0);
    image::RgbaImage::from_raw(w, h, rgba).unwrap()
}

/// How many pixels are clearly red (the sphere's colour).
fn red_pixels(img: &image::RgbaImage) -> usize {
    img.pixels()
        .filter(|p| p[0] > 120 && u32::from(p[0]) > u32::from(p[1]) * 2 + 20)
        .count()
}

/// As if `item`'s changed drawing had come at `came`, so that a slow
/// machine can't let its coarse moment pass before the picture is taken.
fn drawing_came_at(a: &mut Operandi, item: u64, came: std::time::Instant) {
    let entry = a.kit_pythons.item_draws.entries.get_mut(&item).unwrap();
    let shown = entry.shown.clone().unwrap();
    let (_, drawing) = entry
        .answers
        .iter_mut()
        .find(|(key, _)| *key == shown)
        .unwrap();
    assert!(drawing.changed, "it replaced an earlier drawing");
    Arc::get_mut(drawing).expect("only the item holds it").came = came;
}

/// A rig on a graphics card with its sphere drawn; `None` without a card.
fn gpu_rig(tag: &str) -> Option<(Rig, u64, Context)> {
    let state = crate::performance_tests::headless_gpu()?;
    let mut rig = Rig::new(tag, false, Box::new(sphere));
    // No box mesh: the sphere alone.
    let mesh = rig.a.editor.scene.items[0].id;
    rig.a.execute(&format!("item.delete item:{mesh}"));
    let id = rig.add();
    rig.a.run(Command::ClearSelection);
    rig.frame();
    let a = &mut rig.a;
    a.kit_pythons.item_draws.stand_in = true;
    a.camera.view = crate::camera::View::Perspective;
    a.display.settings.drawing.grid = false;
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    let ctx = Context::default();
    theme::install(&ctx);
    Some((rig, id, ctx))
}

#[test]
fn on_the_graphics_card_a_surface_draws_and_follows_its_numbers() {
    let Some((mut rig, id, ctx)) = gpu_rig("surfgpu") else {
        eprintln!("kit surface test skipped: no graphics adapter");
        return;
    };
    let small = picture(&mut rig.a, &ctx);
    if let Some(folder) = std::env::var_os("OPERANDI_KIT_MARCH_CAPTURE_DIR") {
        small
            .save(PathBuf::from(folder).join("kit-surface.png"))
            .unwrap();
    }
    let small = red_pixels(&small);
    assert!(small > 100, "the sphere shows ({small} red pixels)");
    rig.a.viewport_preferences.kit_half_res_moving = false;
    rig.a.execute(&format!("item.channel radius 0.9 item:{id}"));
    rig.frame();
    let big = red_pixels(&picture(&mut rig.a, &ctx));
    assert!(
        big > small * 2,
        "a bigger radius covers more ({small} -> {big})"
    );
    // Selected, it takes the selection fill: fewer plain red pixels.
    rig.a.editor.scene.select_item(Some(id));
    let selected = red_pixels(&picture(&mut rig.a, &ctx));
    assert!(
        selected < big / 2,
        "{big} red, {selected} red when selected"
    );
}

#[test]
fn on_the_graphics_card_a_mesh_in_front_covers_the_surface() {
    let Some((mut rig, _, ctx)) = gpu_rig("surfcover") else {
        eprintln!("kit surface test skipped: no graphics adapter");
        return;
    };
    let alone = red_pixels(&picture(&mut rig.a, &ctx));
    // A box around the sphere hides it completely.
    let a = &mut rig.a;
    a.run(Command::NewMesh);
    a.activate(Tool::Box);
    a.run(Command::Preview(Parameters {
        size: DVec3::splat(4.),
        ..Default::default()
    }));
    a.run(Command::Apply);
    a.run(Command::Drop);
    a.editor.scene.select_item(None);
    let covered = red_pixels(&picture(&mut rig.a, &ctx));
    assert!(
        alone > 100 && covered < alone / 20,
        "{alone} red pixels alone, {covered} behind the box"
    );
}

#[test]
fn on_the_graphics_card_a_changed_surface_sharpens_once_it_rests() {
    let Some((mut rig, id, ctx)) = gpu_rig("surfhalf") else {
        eprintln!("kit surface test skipped: no graphics adapter");
        return;
    };
    let _ = picture(&mut rig.a, &ctx);
    rig.a.execute(&format!("item.channel radius 0.7 item:{id}"));
    rig.frame();
    // Not yet over, however long the picture takes, and then long over.
    let now = std::time::Instant::now();
    drawing_came_at(&mut rig.a, id, now + std::time::Duration::from_secs(3600));
    let moving = picture(&mut rig.a, &ctx);
    drawing_came_at(&mut rig.a, id, now - std::time::Duration::from_secs(1));
    let rested = picture(&mut rig.a, &ctx);
    let (m, r) = (red_pixels(&moving), red_pixels(&rested));
    assert!(
        r > 100 && m.abs_diff(r) < r / 10,
        "the same surface ({m} vs {r})"
    );
    // Half resolution repeats every pixel in 2 x 2 blocks; sharp doesn't.
    let blocky = |img: &image::RgbaImage| {
        let (mut same, mut all) = (0, 0);
        for y in (0..img.height() - 1).step_by(2) {
            for x in (0..img.width() - 1).step_by(2) {
                let p = img.get_pixel(x, y);
                if !(p[0] > 120 && u32::from(p[0]) > u32::from(p[1]) * 2 + 20) {
                    continue;
                }
                all += 1;
                same += usize::from(img.get_pixel(x + 1, y) == p && img.get_pixel(x, y + 1) == p);
            }
        }
        same as f64 / all.max(1) as f64
    };
    assert!(blocky(&moving) > 0.9, "moving: {}", blocky(&moving));
    assert!(
        blocky(&rested) < blocky(&moving) - 0.2,
        "rested: {}",
        blocky(&rested)
    );
}
