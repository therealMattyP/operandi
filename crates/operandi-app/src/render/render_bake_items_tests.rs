//! Bake items in the app (render_bake_items.rs), through a stand-in for
//! Cycles.
use crate::Operandi;
use eframe::egui;
use operandi_cycles::bake::{BakeMeshes, BakeSetup, Baked};
use operandi_cycles::{Image, RenderControl, Settings};
use std::path::PathBuf;
use std::time::Duration;

const SIDE: u32 = 128;
/// The stand-in's UV island: this many columns at the picture's left.
const ISLAND: usize = 16;

/// Stands in for Cycles: the island is white with alpha 0.5, the rest red
/// where a baker leaves rubbish. 100 samples wait to be cancelled.
fn fake(
    _meshes: &BakeMeshes,
    _setup: &BakeSetup,
    s: &Settings,
    control: &RenderControl,
) -> operandi_core::Result<Baked> {
    if s.samples == 100 {
        while !control.cancelled() {
            std::thread::sleep(Duration::from_millis(5));
        }
        return Err("Cancelled".into());
    }
    let (w, h) = (s.width as usize, s.height as usize);
    let covered: Vec<bool> = (0..w * h).map(|i| i % w < ISLAND).collect();
    let pixel = |&c: &bool| {
        if c {
            [1.0, 1.0, 1.0, 0.5]
        } else {
            [1.0, 0.0, 0.0, 0.3]
        }
    };
    let picture: Vec<f32> = covered.iter().flat_map(pixel).collect();
    let image = Image {
        width: s.width,
        height: s.height,
        rgba: picture.clone(),
        device: "Test".into(),
        used_gpu: false,
        denoised: false,
        samples: s.samples,
        light_groups: Vec::new(),
        passes: s.passes.iter().map(|&p| (p, picture.clone())).collect(),
        values: s.values.iter().map(|&v| (v, picture.clone())).collect(),
        cryptomatte_manifests: Vec::new(),
    };
    Ok(Baked { image, covered })
}

/// The box with one bake item into its UV map, saving to the folder.
fn app(name: &str) -> (Operandi, egui::Context, PathBuf) {
    let (mut a, ctx, folder) = crate::render_ui::tests::app(&format!("bake-{name}"));
    a.render.baker = fake;
    std::fs::create_dir_all(&folder).unwrap();
    let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
    let polygon = |f: &operandi_core::Face| {
        let corners = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
        let uv = |i: usize| Some(glam::DVec2::from(corners[i % 4]));
        (0..f.vertices.len()).map(uv).collect::<Vec<_>>()
    };
    let map: Vec<_> = mesh.faces.iter().map(polygon).collect();
    mesh.uv_maps.insert("Bake".into(), map);
    let set = format!(
        "operandi.bake.item.add uvMap:Bake width:{SIDE} height:{SIDE} save:true \
         folder:{{{}}} pattern:{{wall[_<output>]}}",
        folder.display()
    );
    run(&mut a, &set);
    (a, ctx, folder)
}

fn run(a: &mut Operandi, line: &str) {
    a.execute(line);
    assert_eq!(a.last_failure, None, "{line}: {}", a.status);
}

/// Runs frames until nothing bakes.
fn wait(a: &mut Operandi, ctx: &egui::Context) {
    for _ in 0..12_000 {
        a.bake_frame();
        if a.render.bakes.is_none() {
            return;
        }
        a.poll_render(ctx);
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the bake never finished: {}", a.status);
}

#[test]
fn a_bake_saves_each_output_with_its_border_and_joins_the_render_window() {
    let (mut a, ctx, folder) = app("files");
    run(&mut a, "operandi.render.addOutput effect:Depth");
    run(&mut a, "operandi.bake.item.bake");
    wait(&mut a, &ctx);
    assert_eq!(a.status, "Finished 1 bake");
    let mut files: Vec<String> = (std::fs::read_dir(&folder).unwrap())
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|f| f.ends_with(".png"))
        .collect();
    files.sort();
    assert_eq!(files.len(), 2, "{files:?}");
    let color = files.iter().find(|f| f.contains("Final Color")).unwrap();
    let picture = image::open(folder.join(color)).unwrap().to_rgba8();
    let last = ISLAND as u32 + operandi_core::bake_items::DEFAULT_BORDER - 2;
    assert_eq!(picture.get_pixel(0, 5).0[3], 255);
    assert_eq!(picture.get_pixel(last, 5), picture.get_pixel(0, 5));
    assert_eq!(picture.get_pixel(last + 1, 5).0, [0; 4]);
    let slot = a.render.picture.as_ref().unwrap().slot.unwrap();
    let slot = a.render.history.get(slot).unwrap();
    assert_eq!((slot.width, slot.height), (SIDE, SIDE));
    assert_eq!(slot.outputs.len(), 2);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn one_layered_file_per_udim_tile_and_nothing_without_save() {
    let (mut a, ctx, folder) = app("tiles");
    run(&mut a, "operandi.render.addOutput effect:Depth");
    run(&mut a, "operandi.bake.item.set save:false");
    run(&mut a, "operandi.bake.item.bake");
    wait(&mut a, &ctx);
    assert_eq!(a.status, "Finished 1 bake");
    run(
        &mut a,
        "operandi.bake.item.set save:true udim:true udimEnd:1002 format:{OpenEXR Multilayer}",
    );
    run(&mut a, "operandi.bake.item.bake");
    wait(&mut a, &ctx);
    assert_eq!(a.status, "Finished 2 bakes");
    let mut files: Vec<String> = (std::fs::read_dir(&folder).unwrap())
        .filter(|f| f.as_ref().unwrap().path().is_file())
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    assert_eq!(files, ["wall_1001.exr", "wall_1002.exr"]);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn an_item_that_cannot_bake_is_named_and_the_others_bake() {
    let (mut a, ctx, folder) = app("skipped");
    run(&mut a, "operandi.bake.item.add name:Lost uvMap:Gone");
    run(&mut a, "operandi.bake.item.bake");
    wait(&mut a, &ctx);
    assert_eq!(
        a.status,
        "Finished 1 bake · Lost: No mesh has a UV map named Gone"
    );
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn cancel_stops_the_running_bake_and_the_waiting_ones() {
    let (mut a, ctx, folder) = app("cancel");
    a.editor.scene.render.samples = 100;
    run(&mut a, "operandi.bake.item.set udim:true udimEnd:1005");
    run(&mut a, "operandi.bake.item.bake");
    a.bake_frame();
    assert!(a.render.busy());
    run(&mut a, "operandi.bake.item.bake cancel:true");
    wait(&mut a, &ctx);
    assert_eq!(a.status, "Baking cancelled after 0 bakes");
    let _ = std::fs::remove_dir_all(&folder);
}

/// The stand-in's normals all point one way; what it leaves empty is flat.
#[test]
fn a_tangent_normal_map_is_solid_and_stored_as_it_is() {
    let (mut a, ctx, folder) = app("tangent");
    run(&mut a, "operandi.bake.item.set tangentNormal:true");
    run(&mut a, "operandi.bake.item.bake");
    wait(&mut a, &ctx);
    assert_eq!(a.status, "Finished 1 bake");
    let file = folder.join("wall_Tangent Normal.png");
    let picture = image::open(file).unwrap().to_rgba8();
    let border = operandi_core::bake_items::DEFAULT_BORDER;
    assert_ne!(picture.get_pixel(0, 5).0, [128, 128, 255, 255]);
    let outside = ISLAND as u32 + border;
    assert_eq!(picture.get_pixel(outside, 5).0, [128, 128, 255, 255]);
    let _ = std::fs::remove_dir_all(&folder);
}

/// The whole way with Cycles itself: a bake item's file shows the box's
/// top, the one side with UVs.
#[cfg(feature = "cycles")]
#[test]
fn cycles_bakes_an_item_to_its_file() {
    let (mut a, ctx, folder) = app("cycles");
    a.render.baker = operandi_cycles::render_card::bake_final;
    a.editor.scene.render.samples = 4;
    let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
    let is_top = |f: &operandi_core::Face| {
        let height = |&v: &u32| mesh.vertices[v as usize].y;
        f.vertices.iter().all(|v| height(v) > 0.0)
    };
    let tops: Vec<bool> = mesh.faces.iter().map(is_top).collect();
    assert_eq!(tops.iter().filter(|&&top| top).count(), 1);
    for (corners, top) in mesh.uv_maps.get_mut("Bake").unwrap().iter_mut().zip(tops) {
        if !top {
            corners.fill(None);
        }
    }
    // The box app's scene is dark; light it as a new scene is.
    a.editor.scene.add_default_camera_and_light().unwrap();
    run(
        &mut a,
        "operandi.bake.item.set width:64 height:64 pattern:wall",
    );
    run(&mut a, "operandi.bake.item.bake");
    wait(&mut a, &ctx);
    assert_eq!(a.status, "Finished 1 bake");
    let picture = image::open(folder.join("wall.png")).unwrap().to_rgba8();
    for (x, y, pixel) in picture.enumerate_pixels() {
        assert_eq!(pixel.0[3], 255, "at {x}, {y}");
    }
    let middle = picture.get_pixel(32, 32);
    assert!(middle.0[..3].iter().any(|&c| c > 20), "{middle:?}");
    let _ = std::fs::remove_dir_all(&folder);
}
