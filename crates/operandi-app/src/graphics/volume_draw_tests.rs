//! A VDB Volume draws in the viewport (volume_gpu.rs), and geometry in
//! front of it hides it: the ray march stops at the meshes' depth. Its
//! deformers move what is drawn (volume_stack.rs, VDB-Q2), and turned
//! off they show it as read.
use crate::camera::View;
use crate::*;
use operandi_core::channels::{self, Target};
use operandi_core::item_list::AddItemKind;
use serde_json::json;

/// A 40 m square floor at height `y`, filling the view.
fn floor(y: f64) -> operandi_core::Mesh {
    let mut mesh = operandi_core::Mesh::default();
    for (x, z) in [(-20., -20.), (20., -20.), (20., 20.), (-20., 20.)] {
        mesh.vertices.push(DVec3::new(x, y, z));
    }
    mesh.faces.push(Face {
        vertices: vec![0, 3, 2, 1],
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    });
    mesh
}

/// The Top view's picture of a floor at `y`, with or without the fixture
/// sphere volume (1.1 m across, at the origin).
fn picture(y: f64, volume: bool) -> Option<Vec<u8>> {
    deformed_picture(y, volume, None).map(|(rgba, _)| rgba)
}

/// [`picture`] with a Transform deformer of `values` on the volume, on
/// or off (`(values, on)`).
fn deformed_picture(
    y: f64,
    volume: bool,
    deform: Option<(serde_json::Value, bool)>,
) -> Option<(Vec<u8>, [u32; 2])> {
    op_picture(y, volume, "deform.transform.item", deform)
}

/// The move and scale in `values` (`posX`.., `sclX`..), which now belong
/// to the step's effector item (MFP-05), and the step's other values
/// (shaping settings are flushed onto the effector after, EFX-01).
fn effector_moves(
    values: &serde_json::Value,
) -> (
    operandi_core::scene::Transform,
    serde_json::Map<String, serde_json::Value>,
) {
    let mut t = operandi_core::scene::Transform::default();
    let mut own = serde_json::Map::new();
    for (k, v) in values.as_object().unwrap() {
        let n = v.as_f64().unwrap_or_default();
        match k.as_str() {
            "posX" => t.translation.x = n,
            "posY" => t.translation.y = n,
            "posZ" => t.translation.z = n,
            "sclX" => t.scale.x = n,
            "sclY" => t.scale.y = n,
            "sclZ" => t.scale.z = n,
            _ => {
                own.insert(k.clone(), v.clone());
            }
        }
    }
    (t, own)
}

/// Puts effector `fx` at rest at the origin (where the fixture volume
/// is), then moves it by `to`.
fn place_effector(a: &mut Operandi, fx: u64, to: operandi_core::scene::Transform) {
    let item = a.editor.scene.item_mut(fx).unwrap();
    item.common.effector.as_mut().unwrap().rest = Default::default();
    a.editor
        .dispatch(Command::ItemTransform {
            item: fx,
            transform: to,
        })
        .unwrap();
}

/// [`deformed_picture`] with deformer `op` (a Mesh Stack op id).
fn op_picture(
    y: f64,
    volume: bool,
    op: &str,
    deform: Option<(serde_json::Value, bool)>,
) -> Option<(Vec<u8>, [u32; 2])> {
    let state = crate::performance_tests::headless_gpu()?;
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = floor(y).into();
    if volume {
        a.run(Command::AddItem(AddItemKind::Volume));
        let id = a.editor.scene.selection.item.unwrap();
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/volumes/sphere.vdb"
        );
        channels::set(&mut a.editor, Target::Item(id), "vdbFile", file).unwrap();
        if let Some((values, on)) = &deform {
            a.run(Command::MeshOpCreate(op.into()));
            let (moves, own) = effector_moves(values);
            let item = a.editor.scene.item_mut(id).unwrap();
            let step = &mut item.mesh_stack.as_mut().unwrap().ops[0];
            step.kind = step.kind.with_values(&own).unwrap();
            step.enabled = *on;
            let fx = operandi_core::meshop_effector::effector_of(&step.kind);
            // Shaping settings (a Bend's angle) live on the effector item
            // (EFX-01): move them there as opening or MeshOpSet would.
            operandi_core::meshop_effector_settings::flush_all(&mut a.editor.scene);
            if let Some(fx) = fx {
                place_effector(&mut a, fx, moves);
            }
        }
        // Unselected, so only the volume's smoke differs, not its box.
        a.editor.scene.selection.item = None;
        let v = a.editor.scene.item(id).unwrap().volume.clone().unwrap();
        let state = a.volumes.get_blocking(&v.source_key());
        assert!(
            matches!(state, Some(crate::volume_cache::VolumeState::Ready(_))),
            "the fixture reads"
        );
        if deform.as_ref().is_some_and(|(_, on)| *on) {
            // Until the field is made in the background and shown (the
            // app's frame polls the cache; the test draw doesn't).
            for _ in 0..1000 {
                crate::tests::draw(&mut a, &ctx, vec2(600., 400.), vec![]);
                a.volumes.poll();
                if a.volumes.deforms.shown(id).is_some() && !a.volumes.deforms.deforming(id) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(a.volumes.deforms.shown(id).is_some(), "the field is made");
        }
    }
    a.display.settings.drawing.grid = false;
    a.display.settings.drawing.grid_axes = false;
    a.camera.view = View::Top;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 3.;
    for _ in 0..3 {
        crate::tests::draw(&mut a, &ctx, vec2(600., 400.), vec![]);
    }
    let views = a.viewport_gpu.as_ref().unwrap().read_views();
    // The biggest view is the viewport (smaller ones are previews).
    views
        .into_iter()
        .max_by_key(|(_, [w, h], _)| w * h)
        .map(|(_, size, rgba)| (rgba, size))
}

/// How many pixels differ between two pictures.
fn changed(a: &[u8], b: &[u8]) -> usize {
    a.chunks(4)
        .zip(b.chunks(4))
        .filter(|(p, q)| p.iter().zip(*q).any(|(x, y)| x.abs_diff(*y) > 2))
        .count()
}

#[test]
fn a_volume_draws_over_geometry_behind_it_and_not_through_geometry_in_front() {
    let Some(behind_off) = picture(-1., false) else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let behind_on = picture(-1., true).unwrap();
    let pixels = behind_on.len() / 4;
    // The sphere covers roughly a fifth of the view's height.
    assert!(
        changed(&behind_off, &behind_on) > pixels / 100,
        "the smoke should show over the floor below it ({} of {pixels})",
        changed(&behind_off, &behind_on)
    );
    let front_off = picture(1., false).unwrap();
    let front_on = picture(1., true).unwrap();
    assert_eq!(
        changed(&front_off, &front_on),
        0,
        "the floor above the volume should hide it"
    );
}

/// How many pixels the smoke changes against `floor` (the picture
/// without it), and their middle in pixels.
fn smoke(floor: &[u8], with: &[u8], width: u32) -> (usize, [f64; 2]) {
    let mut n = 0;
    let mut sum = [0.0; 2];
    for (i, (p, q)) in floor.chunks(4).zip(with.chunks(4)).enumerate() {
        if p.iter().zip(q).any(|(x, y)| x.abs_diff(*y) > 2) {
            n += 1;
            sum[0] += (i as u32 % width) as f64;
            sum[1] += (i as u32 / width) as f64;
        }
    }
    (n, sum.map(|s| s / n.max(1) as f64))
}

#[test]
fn a_deformer_moves_the_drawn_volume_and_turned_off_shows_it_as_read() {
    let Some((floor, [width, height])) = deformed_picture(-1., false, None) else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let plain = picture(-1., true).unwrap();
    let moved = json!({ "posZ": 0.8 });
    let (off, _) = deformed_picture(-1., true, Some((moved.clone(), false))).unwrap();
    assert_eq!(changed(&plain, &off), 0, "a step turned off moves nothing");
    let (on, _) = deformed_picture(-1., true, Some((moved, true))).unwrap();
    let (n_plain, at_plain) = smoke(&floor, &plain, width);
    let (n_on, at_on) = smoke(&floor, &on, width);
    assert!(n_plain > 0);
    // The same smoke, 0.8 m along Z (down the narrow view, so none of it
    // leaves the picture), and half as far for 0.4 m: about a third of
    // the view's height (the Top view at distance 3 shows a little over
    // 3 m).
    let shift = at_on[1] - at_plain[1];
    let metre = f64::from(height) / 3.0;
    assert!(
        shift.abs() > 0.8 * metre * 0.8 && shift.abs() < 0.8 * metre * 1.1,
        "moved {at_plain:?} -> {at_on:?}"
    );
    assert!(
        (at_on[0] - at_plain[0]).abs() < 2.0,
        "{at_plain:?} -> {at_on:?}"
    );
    let (half, _) = deformed_picture(-1., true, Some((json!({ "posZ": 0.4 }), true))).unwrap();
    let (_, at_half) = smoke(&floor, &half, width);
    assert!(
        ((at_half[1] - at_plain[1]) * 2.0 - shift).abs() < 2.0,
        "half the move: {at_half:?}, the whole {shift} px"
    );
    assert!(
        n_on.abs_diff(n_plain) < n_plain / 10,
        "as much smoke ({n_plain} -> {n_on})"
    );
    // A step that moves nothing draws the volume where it was, as big
    // (the samples start at the field's box, a little before the bricks',
    // so single pixels differ a little).
    let (back, _) = deformed_picture(-1., true, Some((json!({}), true))).unwrap();
    let (n_back, at_back) = smoke(&floor, &back, width);
    assert!(
        (at_back[0] - at_plain[0]).abs() < 1.0 && (at_back[1] - at_plain[1]).abs() < 1.0,
        "{at_plain:?} vs {at_back:?}"
    );
    assert!(
        n_back.abs_diff(n_plain) < n_plain / 20,
        "as much smoke ({n_plain} vs {n_back})"
    );
}

/// The smoke's extent in pixels against `floor`: (width, height).
fn smoke_extent(floor: &[u8], with: &[u8], width: u32) -> [u32; 2] {
    let (mut lo, mut hi) = ([u32::MAX; 2], [0u32; 2]);
    for (i, (p, q)) in floor.chunks(4).zip(with.chunks(4)).enumerate() {
        if p.iter().zip(q).any(|(x, y)| x.abs_diff(*y) > 2) {
            let at = [i as u32 % width, i as u32 / width];
            for k in 0..2 {
                lo[k] = lo[k].min(at[k]);
                hi[k] = hi[k].max(at[k]);
            }
        }
    }
    [0, 1].map(|k| hi[k].saturating_sub(lo[k]))
}

/// Writes `rgba` as a PNG into `$OPERANDI_VOLUME_PICTURES`, when set, so
/// a person can look at what the test compares.
fn keep_picture(name: &str, rgba: &[u8], [w, h]: [u32; 2]) {
    if let Some(dir) = std::env::var_os("OPERANDI_VOLUME_PICTURES") {
        let path = std::path::Path::new(&dir).join(format!("{name}.png"));
        image::save_buffer(&path, rgba, w, h, image::ExtendedColorType::Rgba8).unwrap();
    }
}

/// The deformers change the drawn shape, not only where it is: stretched
/// half as long again along Z (down the tall view, so it stays in the
/// picture), the sphere's smoke is drawn that much longer and as wide;
/// bent, the picture changes.
#[test]
fn a_deformer_changes_the_drawn_shape_not_only_its_place() {
    let Some((floor, size)) = deformed_picture(-1., false, None) else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let plain = picture(-1., true).unwrap();
    keep_picture("1-as-read", &plain, size);
    let (long, _) = deformed_picture(-1., true, Some((json!({ "sclZ": 1.5 }), true))).unwrap();
    keep_picture("2-transform-scale-z-1.5", &long, size);
    let [w0, h0] = smoke_extent(&floor, &plain, size[0]);
    let [w1, h1] = smoke_extent(&floor, &long, size[0]);
    assert!(h0 > 20, "the sphere shows ({h0} px)");
    let ratio = f64::from(h1) / f64::from(h0);
    assert!(
        (1.35..1.65).contains(&ratio),
        "half as long again: {h0} -> {h1} px"
    );
    assert!(w1.abs_diff(w0) <= 4, "as wide: {w0} -> {w1} px");

    let (bent, _) = op_picture(
        -1.,
        true,
        "deform.bend.item",
        Some((json!({ "angle": std::f64::consts::FRAC_PI_2 }), true)),
    )
    .unwrap();
    keep_picture("3-bend-90", &bent, size);
    assert!(
        changed(&plain, &bent) > changed(&floor, &plain) / 10,
        "bending changes the picture"
    );
}

/// The Top view of the fixture sphere's fire (its upper half is hot)
/// over a dark floor far below, with `sets` channels set on the volume.
fn fire_picture(sets: &[(&str, &str)]) -> Option<Vec<u8>> {
    fire_picture_sized(sets).map(|(rgba, _)| rgba)
}

fn fire_picture_sized(sets: &[(&str, &str)]) -> Option<(Vec<u8>, [u32; 2])> {
    let state = crate::performance_tests::headless_gpu()?;
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = floor(-10.).into();
    a.run(Command::AddItem(AddItemKind::Volume));
    let id = a.editor.scene.selection.item.unwrap();
    let t = Target::Item(id);
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/volumes/sphere.vdb"
    );
    channels::set(&mut a.editor, t, "vdbFile", file).unwrap();
    for (name, value) in [("vdbEmission", "0.5"), ("vdbDensity", "0.05")]
        .iter()
        .chain(sets)
    {
        channels::set(&mut a.editor, t, name, value).unwrap();
    }
    a.editor.scene.selection.item = None;
    let v = a.editor.scene.item(id).unwrap().volume.clone().unwrap();
    let state = a.volumes.get_blocking(&v.source_key());
    assert!(matches!(
        state,
        Some(crate::volume_cache::VolumeState::Ready(_))
    ));
    a.display.settings.drawing.grid = false;
    a.display.settings.drawing.grid_axes = false;
    a.camera.view = View::Top;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 3.;
    for _ in 0..3 {
        crate::tests::draw(&mut a, &ctx, vec2(600., 400.), vec![]);
    }
    let views = a.viewport_gpu.as_ref().unwrap().read_views();
    views
        .into_iter()
        .max_by_key(|(_, [w, h], _)| w * h)
        .map(|(_, size, rgba)| (rgba, size))
}

/// Red and blue summed over the picture.
fn red_and_blue(rgba: &[u8]) -> [u64; 2] {
    rgba.chunks(4).fold([0, 0], |[r, b], p| {
        [r + u64::from(p[0]), b + u64::from(p[2])]
    })
}

#[test]
fn a_flame_core_turns_the_hottest_fire_its_colour() {
    let Some((plain, size)) = fire_picture_sized(&[]) else {
        eprintln!("skipped: no graphics device");
        return;
    };
    keep_picture("fire_plain", &plain, size);
    let cored = fire_picture(&[("vdbFlameCore", "100%"), ("vdbCoreColor", "0,0.3,1")]).unwrap();
    let off = fire_picture(&[("vdbCoreColor", "0,0.3,1")]).unwrap();
    keep_picture("fire_cored", &cored, size);
    assert_eq!(
        changed(&plain, &off),
        0,
        "a Core Color without a Flame Core draws as before"
    );
    let [r0, b0] = red_and_blue(&plain);
    let [r1, b1] = red_and_blue(&cored);
    assert!(
        b1 > b0 && r1 < r0,
        "the core is blue: red {r0} -> {r1}, blue {b0} -> {b1}"
    );
}
