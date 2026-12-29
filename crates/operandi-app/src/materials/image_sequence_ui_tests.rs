//! Load Sequence, its settings and Reload, through their command lines,
//! with real picture files.
use super::*;
use std::path::{Path, PathBuf};

/// Three pictures, red, green and blue: fire.0001.png to fire.0003.png.
fn fire(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-ims-ui-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (n, rgb) in [[255, 0, 0], [0, 255, 0], [0, 0, 255]].iter().enumerate() {
        write(&dir, n + 1, *rgb);
    }
    dir
}

fn write(dir: &Path, number: usize, rgb: [u8; 3]) {
    image::RgbImage::from_pixel(4, 2, image::Rgb(rgb))
        .save(dir.join(format!("fire.{number:04}.png")))
        .unwrap();
}

fn load(a: &mut Operandi, dir: &Path) {
    let file = dir.join("fire.0002.png");
    a.execute(&format!("{ADD} filename:{{{}}}", file.display()));
}

fn go_to(a: &mut Operandi, frame: i64) {
    let t = a.editor.scene.time.rate.tick_of(frame);
    a.editor.set_current_time(t, false).unwrap();
}

fn showing(a: &Operandi) -> String {
    let path = Path::new(&a.editor.scene.images[0].path);
    path.file_name().unwrap().to_string_lossy().into_owned()
}

fn settings(a: &Operandi) -> SequenceSettings {
    a.editor.scene.images[0].sequence.as_ref().unwrap().settings
}

#[test]
fn loads_changes_and_undoes_one_step_each() {
    let dir = fire("load");
    let mut a = Operandi::empty();
    go_to(&mut a, 0);
    let steps = a.editor.history.undo.len();
    load(&mut a, &dir);
    let image = a.editor.scene.images[0].clone();
    assert_eq!(image.name, "fire.[####]", "{}", a.status);
    assert_eq!((image.width, image.height), (4, 2));
    assert_eq!(a.images_panel.picked, Some(image.id));
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    assert_eq!(showing(&a), "fire.0001.png");

    a.execute(&format!(
        "{SET} image:{{fire.[####]}} first:2 speed:0.5 start:-1 end:Mirror hold:off"
    ));
    let s = settings(&a);
    assert_eq!((s.first_frame, s.last_frame, s.start_frame), (2, 3, -1));
    assert_eq!(s.fps_multiplier, 0.5);
    assert_eq!(
        (s.end_behavior, s.frame_hold),
        (EndBehavior::Mirror, FrameHold::Off)
    );
    assert_eq!(a.editor.history.undo.len(), steps + 2);

    // What it can't read changes nothing.
    for bad in ["first:x", "end:sideways", "size:3", "speed:nan"] {
        a.execute(&format!("{SET} image:{{fire.[####]}} {bad}"));
        assert_eq!(settings(&a), s, "{bad}");
        assert_eq!(a.editor.history.undo.len(), steps + 2, "{bad}");
    }
    a.run(Command::Undo);
    assert_eq!(settings(&a).first_frame, 1);
    a.run(Command::Undo);
    assert!(a.editor.scene.images.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

/// The rows' own line sets exactly what the rows changed.
#[test]
fn the_rows_line_reads_back_as_the_same_settings() {
    let dir = fire("line");
    let mut a = Operandi::empty();
    load(&mut a, &dir);
    let old = settings(&a);
    let new = SequenceSettings {
        first_frame: -3,
        last_frame: 12,
        fps_multiplier: 1.25,
        start_frame: 7,
        end_behavior: EndBehavior::Repeat,
        frame_hold: FrameHold::Off,
    };
    a.execute(&settings_line("fire.[####]", &old, &new));
    assert_eq!(settings(&a), new, "{}", a.status);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_picture_without_a_number_says_why() {
    let dir = fire("plain");
    let plain = dir.join("wood.png");
    std::fs::copy(dir.join("fire.0001.png"), &plain).unwrap();
    let mut a = Operandi::empty();
    a.execute(&format!("{ADD} filename:{{{}}}", plain.display()));
    assert!(a.editor.scene.images.is_empty());
    assert!(a.status.contains("no number"), "{}", a.status);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Reload finds files rendered since, and forgets deleted ones (IMS-20).
#[test]
fn reload_looks_for_files_again() {
    let dir = fire("reload");
    let mut a = Operandi::empty();
    go_to(&mut a, 0);
    load(&mut a, &dir);
    a.execute(&format!("{SET} image:{{fire.[####]}} last:4"));
    go_to(&mut a, 3);
    assert_eq!(showing(&a), "fire.0003.png");
    write(&dir, 4, [9, 9, 9]);
    a.execute("clip.reload {fire.[####]}");
    assert_eq!(showing(&a), "fire.0004.png", "{}", a.status);
    std::fs::remove_file(dir.join("fire.0004.png")).unwrap();
    a.execute("clip.reload all");
    assert_eq!(showing(&a), "fire.0003.png");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A layer shows the sequence, and the viewport's material reads the shown frame's own pixels.
#[test]
fn the_viewport_reads_the_frames_picture() {
    let dir = fire("view");
    let mut a = Operandi::empty();
    go_to(&mut a, 0);
    load(&mut a, &dir);
    // The viewport reads pictures only for a scene with materials of its own.
    let layer = operandi_core::shader_tree::NewLayer::ImageMap;
    let layer = a.editor.scene.shader_tree.add(layer, None).unwrap();
    a.execute(&format!(
        "texture.setIMap image:{{fire.[####]}} layer:{layer}"
    ));
    let id = a.editor.scene.images[0].id;
    let picked = a.editor.scene.shader_tree.layer_image(layer);
    assert_eq!(picked, Some(id), "{}", a.status);
    let mut colours = Vec::new();
    for frame in 0..3 {
        go_to(&mut a, frame);
        a.resident_cache.sync_materials(&a.editor.scene, false);
        colours.push(a.resident_cache.shown_average(id).expect("read"));
    }
    let brightest = |c: &[f64; 4]| (0..3).max_by(|&x, &y| c[x].total_cmp(&c[y])).unwrap();
    assert_eq!(colours.iter().map(brightest).collect::<Vec<_>>(), [0, 1, 2]);
    std::fs::remove_dir_all(dir).unwrap();
}
