//! Use Scene Lights (volume_scene_lights.rs): in the Advanced view a VDB
//! Volume takes the scene's lights and the meshes' shadows, and with it
//! off (or no scene light) the item's own light, as before.
use crate::camera::View;
use crate::*;
use operandi_core::camera_light::{LightSettings, look_at_rotation};
use operandi_core::channels::{self, Target};
use operandi_core::item_list::AddItemKind;

fn set(app: &mut Operandi, setting: &str, value: &str) {
    app.execute(&format!("operandi.view3d.{setting} {value}"));
}

/// An Advanced view, from the front, of the fixture sphere volume (1.1 m
/// across, at the origin) under a red light shining straight down.
/// Returns the volume.
fn lit_volume(app: &mut Operandi) -> u64 {
    let light = LightSettings {
        color: [1.0, 0.0, 0.0],
        intensity: 1.0,
        ..Default::default()
    };
    let down = look_at_rotation(DVec3::ZERO, DVec3::new(0.02, -1.0, 0.0));
    volume_under(app, light, DVec3::ZERO, down)
}

/// [`lit_volume`] under `light`, placed at `at` and turned by `rotation`.
fn volume_under(app: &mut Operandi, light: LightSettings, at: DVec3, rotation: DVec3) -> u64 {
    app.run(Command::AddItem(AddItemKind::Volume));
    let id = app.editor.scene.selection.item.unwrap();
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/volumes/sphere.vdb"
    );
    channels::set(&mut app.editor, Target::Item(id), "vdbFile", file).unwrap();
    let v = app.editor.scene.item(id).unwrap().volume.clone().unwrap();
    let state = app.volumes.get_blocking(&v.source_key());
    assert!(
        matches!(state, Some(crate::volume_cache::VolumeState::Ready(_))),
        "the fixture reads"
    );
    let light = app
        .editor
        .scene
        .add_light(
            light,
            operandi_core::Transform {
                translation: at,
                rotation,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(app.editor.scene.item(light).is_some());
    app.editor.scene.select_item(None);
    app.display.settings.active.style = view_display::Style::Advanced;
    app.display.settings.inactive.style = view_display::Style::Advanced;
    app.display.settings.drawing.grid = false;
    app.display.settings.drawing.grid_axes = false;
    set(app, "advancedDither", "Off");
    set(app, "advancedLighting", "Scene");
    set(app, "advancedDisplay", "{Without Wireframe and Widgets}");
    app.execute("view3d.showGnzShadows true");
    app.camera.view = View::Front;
    app.camera.target = DVec3::ZERO;
    app.camera.distance = 3.;
    id
}

/// The mean colour of the view's middle, where the smoke is thickest.
fn middle(app: &mut Operandi, ctx: &Context) -> [f64; 3] {
    patches(app, ctx, &[0.0])[0]
}

/// The mean colours of small patches across the view's middle row, each
/// `x` (-1 to 1) along it.
fn patches(app: &mut Operandi, ctx: &Context, xs: &[f64]) -> Vec<[f64; 3]> {
    for _ in 0..3 {
        crate::tests::draw(app, ctx, vec2(600., 400.), vec![]);
    }
    let ([w, h], rgba) = app
        .viewport_gpu
        .as_ref()
        .unwrap()
        .read_view(app.active_view)
        .unwrap();
    const HALF: u32 = 4;
    xs.iter()
        .map(|t| {
            let cx = (f64::from(w) * (0.5 + 0.5 * t)) as u32;
            let mut sum = [0.0; 3];
            for y in h / 2 - HALF..h / 2 + HALF {
                for x in cx - HALF..cx + HALF {
                    let i = ((y * w + x) * 4) as usize;
                    for (c, s) in sum.iter_mut().enumerate() {
                        *s += f64::from(rgba[i + c]);
                    }
                }
            }
            sum.map(|s| s / f64::from(4 * HALF * HALF))
        })
        .collect()
}

#[test]
fn scene_lights_colour_the_smoke_and_meshes_shadow_it() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let ctx = Context::default();
    theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    let id = lit_volume(&mut app);
    // Off: the item's own warm white light, whatever the scene's lights.
    let own = middle(&mut app, &ctx);
    assert!((own[0] - own[1]).abs() < 20.0, "a grey smoke: {own:?}");
    channels::set(&mut app.editor, Target::Item(id), "vdbSceneLights", "true").unwrap();
    let red = middle(&mut app, &ctx);
    assert!(red[0] > red[1] + 15.0, "the red light colours it: {red:?}");
    // A slab over the volume, in the light's way.
    app.run(Command::NewMesh);
    let slab = app.editor.scene.active_mut().unwrap();
    slab.mesh = operandi_core::MeshSlot::from(
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::new(4.0, 0.05, 4.0)).unwrap(),
    );
    slab.transform.translation = DVec3::new(0.0, 1.2, 0.0);
    app.editor.scene.select_item(None);
    let shaded = middle(&mut app, &ctx);
    assert!(
        shaded[0] < red[0] - 20.0,
        "the slab's shadow darkens it: {shaded:?} against {red:?}"
    );
    // The view's lights off: the item's own light again.
    set(&mut app, "advancedLighting", "Environment");
    let fallback = middle(&mut app, &ctx);
    assert!(
        (fallback[0] - fallback[1]).abs() < 20.0,
        "no scene light: the item's own light: {fallback:?}"
    );
}

#[test]
fn a_point_light_beside_the_smoke_lights_its_near_side() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let ctx = Context::default();
    theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    let light = LightSettings {
        intensity: 1.5,
        ..LightSettings::new(operandi_core::camera_light::LightKind::Point)
    };
    let id = volume_under(&mut app, light, DVec3::new(1.5, 0.0, 0.0), DVec3::ZERO);
    channels::set(&mut app.editor, Target::Item(id), "vdbSceneLights", "true").unwrap();
    let sides = patches(&mut app, &ctx, &[-0.15, 0.15]);
    assert!(
        sides[1][0] > sides[0][0] + 10.0,
        "the side toward the light is brighter: {sides:?}"
    );
    // Moved to the other side, the other side is.
    let light = (app.editor.scene.items.iter())
        .find(|i| i.light.is_some())
        .unwrap()
        .id;
    app.editor
        .scene
        .item_mut(light)
        .unwrap()
        .transform
        .translation
        .x = -1.5;
    let moved = patches(&mut app, &ctx, &[-0.15, 0.15]);
    assert!(
        moved[0][0] > moved[1][0] + 10.0,
        "the light moved, so did the bright side: {moved:?}"
    );
}

/// The whole view's picture after the draws settle, with `events` first.
fn view_picture(app: &mut Operandi, ctx: &Context, events: Vec<egui::Event>) -> Vec<u8> {
    crate::tests::draw(app, ctx, vec2(600., 400.), events);
    for _ in 0..3 {
        crate::tests::draw(app, ctx, vec2(600., 400.), vec![]);
    }
    let gpu = app.viewport_gpu.as_ref().unwrap();
    gpu.read_view(app.active_view).unwrap().1
}

/// The mean and largest difference between two pictures' colours.
fn difference(a: &[u8], b: &[u8]) -> (f64, u8) {
    let each = || a.iter().zip(b).map(|(x, y)| x.abs_diff(*y));
    let changed = each().filter(|d| *d > 0).count().max(1);
    let sum: f64 = each().map(f64::from).sum();
    (sum / changed as f64, each().max().unwrap_or(0))
}

/// A folder for one test, gone after it.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = format!("operandi-scene-lights-{}-{n}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A lumpy ball of smoke, 96 voxels and 1.2 m across, in a file of its own.
fn lumpy_smoke(folder: &std::path::Path) -> String {
    const N: u32 = 96;
    let at = |i: u32| (f64::from(i) + 0.5) / f64::from(N) * 2.0 - 1.0;
    let mut values = Vec::new();
    for (z, y, x) in (0..N).flat_map(|z| (0..N).flat_map(move |y| (0..N).map(move |x| (z, y, x)))) {
        let p = DVec3::new(at(x), at(y), at(z));
        let lumps = (p.x * 9.0).sin() * (p.y * 11.0).sin() * (p.z * 7.0).cos();
        values.push(((0.8 - p.length()) * 2.0 + 0.8 * lumps).clamp(0.0, 0.2) as f32);
    }
    let path = folder.join("lumps.vdb");
    let grid = operandi_core::vdb_write::DenseGrid {
        name: "density",
        dims: [N; 3],
        values: &values,
        background: 0.0,
    };
    let (corner, size) = (DVec3::splat(-0.6), 1.2 / f64::from(N));
    operandi_core::vdb_write::write_vdb(&path, corner, size, &[grid], 0.0).unwrap();
    path.to_string_lossy().into_owned()
}

/// The lumpy smoke under the white scene light `light`, lit by it.
fn lumpy_under(
    app: &mut Operandi,
    folder: &std::path::Path,
    light: LightSettings,
    at: DVec3,
    rotation: DVec3,
) -> u64 {
    let id = volume_under(app, light, at, rotation);
    let smoke = lumpy_smoke(folder);
    for (channel, value) in [
        ("vdbFile", smoke.as_str()),
        ("vdbLightColor", "1,1,1"),
        ("vdbSceneLights", "true"),
    ] {
        channels::set(&mut app.editor, Target::Item(id), channel, value).unwrap();
    }
    let v = app.editor.scene.item(id).unwrap().volume.clone().unwrap();
    assert!(app.volumes.get_blocking(&v.source_key()).is_some());
    id
}

/// The doubled light grid against the step by step one: a white scene light
/// from where the item's own white light comes from shades the same.
#[test]
fn a_scene_light_shades_as_the_own_light_from_the_same_side() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let ctx = Context::default();
    theme::install(&ctx);
    let folder = Folder::new();
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    let toward = DVec3::from_array(operandi_core::volume::Volume::default().light_dir);
    let light = LightSettings {
        intensity: 1.0,
        color: [1.0; 3],
        ..Default::default()
    };
    let turned = look_at_rotation(DVec3::ZERO, -toward);
    let id = lumpy_under(&mut app, &folder.0, light, DVec3::ZERO, turned);
    let scene = view_picture(&mut app, &ctx, vec![]);
    channels::set(&mut app.editor, Target::Item(id), "vdbSceneLights", "false").unwrap();
    let own = view_picture(&mut app, &ctx, vec![]);
    channels::set(&mut app.editor, Target::Item(id), "vdbShadow", "0").unwrap();
    let unshadowed = view_picture(&mut app, &ctx, vec![]);
    let (near, far) = (difference(&scene, &own), difference(&unshadowed, &own));
    eprintln!("scene against own {near:?}, no shadow against own {far:?}");
    assert!(far.1 > 40, "the smoke shadows itself: {far:?}");
    assert!(near.0 < 4.0 && near.1 < 24, "the same shading: {near:?}");
}

/// While the mouse is down a moved light's grid is coarser; let go, the
/// picture is the one a light put there at once gives.
#[test]
fn a_dragged_light_is_drawn_in_full_once_let_go() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let ctx = Context::default();
    theme::install(&ctx);
    let folder = Folder::new();
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    let light = LightSettings {
        intensity: 1.5,
        ..LightSettings::new(operandi_core::camera_light::LightKind::Point)
    };
    let there = DVec3::new(-1.5, 0.4, 0.5);
    lumpy_under(&mut app, &folder.0, light, there, DVec3::ZERO);
    let at_once = view_picture(&mut app, &ctx, vec![]);
    let id = (app.editor.scene.items.iter())
        .find(|i| i.light.is_some())
        .unwrap()
        .id;
    let put = |app: &mut Operandi, at| {
        app.editor.scene.item_mut(id).unwrap().transform.translation = at;
    };
    put(&mut app, DVec3::new(1.5, 0.4, 0.5));
    let other = view_picture(&mut app, &ctx, vec![]);
    let button = |pressed| egui::Event::PointerButton {
        pos: pos2(1., 1.),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    put(&mut app, there);
    let held = view_picture(&mut app, &ctx, vec![button(true)]);
    let let_go = view_picture(&mut app, &ctx, vec![button(false)]);
    assert_ne!(other, at_once, "the light moved");
    assert_ne!(held, at_once, "coarser while held");
    let coarse = difference(&held, &at_once);
    eprintln!("held against full {coarse:?}");
    assert_eq!(let_go, at_once, "in full once let go");
}

/// The same without the mouse, as a script or playback moves things: one
/// change draws in full at once, a run of them coarser, and the view asks
/// for the frame that draws the last one in full.
#[test]
fn a_light_that_keeps_moving_is_drawn_in_full_once_it_stops() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let ctx = Context::default();
    theme::install(&ctx);
    let folder = Folder::new();
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    let light = LightSettings {
        intensity: 1.5,
        ..LightSettings::new(operandi_core::camera_light::LightKind::Point)
    };
    let places = [-1.2, -1.3, -1.4, -1.5].map(|x| DVec3::new(x, 0.4, 0.5));
    lumpy_under(&mut app, &folder.0, light, places[0], DVec3::ZERO);
    let id = (app.editor.scene.items.iter())
        .find(|i| i.light.is_some())
        .unwrap()
        .id;
    // One frame with the light at `places[i]`.
    let frame = |app: &mut Operandi, i: usize| {
        let at = &mut app.editor.scene.item_mut(id).unwrap().transform;
        at.translation = places[i];
        // Its other reasons to draw again (the materials) settle first.
        let out = crate::tests::draw(app, &ctx, vec2(600., 400.), vec![]);
        let soon = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        let gpu = app.viewport_gpu.as_ref().unwrap();
        let picture = gpu.read_view(app.active_view).unwrap().1;
        (picture, soon.is_zero())
    };
    frame(&mut app, 3);
    frame(&mut app, 3);
    let (full, _) = frame(&mut app, 3);
    frame(&mut app, 0);
    frame(&mut app, 0);
    let single = frame(&mut app, 3);
    assert_eq!(single.0, full, "a single change is drawn in full");
    frame(&mut app, 0);
    frame(&mut app, 1);
    frame(&mut app, 2);
    let (moving, again) = frame(&mut app, 3);
    assert_ne!(moving, full, "coarser while it keeps moving");
    assert!(again, "the view asks for another frame");
    let (stopped, _) = frame(&mut app, 3);
    assert_eq!(stopped, full, "in full once it stops");
    // egui runs one more frame after each ask; then the view rests.
    let rests = (0..5).any(|_| !frame(&mut app, 3).1);
    assert!(rests, "no more frames once it is drawn in full");
}
