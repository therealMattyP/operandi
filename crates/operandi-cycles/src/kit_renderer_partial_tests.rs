//! A kit renderer's picture filling in (helper protocol 2's `partial:`
//! and `tiles:` lines): a stand-in helper shows two in-progress pictures
//! and a tile, waiting for the test to see each, then writes the final
//! one. The Render window reads the same `RenderControl` the test reads.
use super::*;
use operandi_core::kit_render::KitRenderer;
use operandi_core::{Command, Editor, Mesh};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long the test waits for each step before failing.
const WAIT: Duration = Duration::from_secs(120);
/// The frame's size.
const W: u32 = 8;
const H: u32 = 6;

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oc-kit-partial-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A `W` × `H` PNG of one colour.
fn png(path: &Path, rgb: [u8; 3]) {
    let mut img = image::RgbaImage::new(W, H);
    for p in img.pixels_mut() {
        *p = image::Rgba([rgb[0], rgb[1], rgb[2], 255]);
    }
    img.save(path).unwrap();
}

/// The stand-in helper: red partial and a tile, wait for `go1`; green
/// partial, wait for `go2`; then the blue final picture.
const HELPER: &str = r#"#!/bin/sh
out="$3"
kit="$OPERANDI_KIT_DIR"
wait_for() { n=0; while [ ! -f "$kit/$1" ] && [ $n -lt 2400 ]; do sleep 0.05; n=$((n+1)); done; }
cp "$kit/red.png" "$out/partial-0.png"
echo "tiles: 0,0,4,3"
echo "partial: partial-0.png"
wait_for go1
cp "$kit/green.png" "$out/partial-1.png"
echo "tiles: 4,3,4,3"
echo "partial: partial-1.png"
wait_for go2
cp "$kit/blue.png" "$out/combined.png"
echo "picture: combined"
"#;

fn renderer(kit: &Path) -> KitRenderer {
    let helper = kit.join("helper.sh");
    std::fs::write(&helper, HELPER).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    png(&kit.join("red.png"), [255, 0, 0]);
    png(&kit.join("green.png"), [0, 255, 0]);
    png(&kit.join("blue.png"), [0, 0, 255]);
    KitRenderer {
        id: "standin.partial".into(),
        name: "partial".into(),
        settings: Vec::new(),
        unavailable: None,
        kit_id: "standin".into(),
        kit_name: "Stand-in".into(),
        kit_dir: kit.to_path_buf(),
        label: "Stand-in".into(),
        outputs: vec!["combined".into()],
        command: None,
        live_command: None,
        ignores: Vec::new(),
        uses: Vec::new(),
        reads_snapshot: true,
        helper: Some(helper),
        timeout: Duration::from_secs(300),
        cancel_grace: Duration::from_secs(2),
        cache_dir: kit.join("cache"),
        env: Vec::new(),
        live: false,
        renderer_displacement: false,
        buttons: Vec::new(),
    }
}

/// Waits for an in-progress picture newer than `seen` whose first pixel
/// is mostly `channel`; returns its generation.
fn wait_preview(control: &RenderControl, seen: u64, channel: usize) -> u64 {
    let until = Instant::now() + WAIT;
    loop {
        if let Some((generation, area)) = control.preview_since(seen)
            && area[channel] > 0.9
        {
            assert_eq!(area.len(), (W * H * 4) as usize);
            return generation;
        }
        assert!(Instant::now() < until, "no in-progress picture");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(unix)]
#[test]
fn a_kit_renderers_picture_fills_in_with_its_tiles_outlined() {
    let kit = temp("fill");
    let r = renderer(&kit);
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    let view = View::perspective(DVec3::new(0., 0., 6.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4);
    let meshes = scene_meshes(&e.scene).unwrap();
    let settings = final_settings(&e.scene, W, H, view, &[]);
    let prepared = snapshot::prepare(&e.scene, &meshes, &settings, &["combined".to_owned()]);
    let control = Arc::new(RenderControl::default());
    let thread_control = control.clone();
    let job = std::thread::spawn(move || {
        kit_renderer::render(&r, prepared, &meshes, &settings, None, &thread_control)
    });
    let first = wait_preview(&control, 0, 0);
    assert_eq!(control.tiles(), vec![[0, 0, 4, 3]]);
    std::fs::write(kit.join("go1"), "").unwrap();
    wait_preview(&control, first, 1);
    assert_eq!(control.tiles(), vec![[4, 3, 4, 3]]);
    std::fs::write(kit.join("go2"), "").unwrap();
    let image = job.join().unwrap().unwrap();
    assert!(image.rgba[2] > 0.9, "the final picture is the blue one");
    assert!(control.tiles().is_empty(), "no tiles once the frame ends");
    let _ = std::fs::remove_dir_all(&kit);
}
