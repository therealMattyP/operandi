//! Image sequences: the spec's acceptance lists (IMS section 10), loading
//! (IMS-01..07), and what the scene shows, saves and brings back.
use super::*;
use crate::shader_tree::{ClipEdit, NewLayer, ShaderTreeEdit};
use crate::{Command, Editor};
use std::path::PathBuf;

/// A new empty folder holding `names`.
fn folder(tag: &str, names: &[String]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-ims-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in names {
        std::fs::write(dir.join(name), b"picture").unwrap();
    }
    dir
}

fn numbered(numbers: impl IntoIterator<Item = i64>) -> Vec<String> {
    numbers
        .into_iter()
        .map(|n| format!("seq.{n:04}.png"))
        .collect()
}

/// A sequence with these files, not on disk.
fn with_files(numbers: impl IntoIterator<Item = i64>) -> ImageSequence {
    let files: Vec<SequenceFile> = numbers
        .into_iter()
        .map(|number| SequenceFile { number, digits: 4 })
        .collect();
    ImageSequence {
        pattern: "seq.[####].png".into(),
        settings: SequenceSettings {
            first_frame: files[0].number,
            last_frame: files[files.len() - 1].number,
            fps_multiplier: 1.,
            start_frame: 0,
            end_behavior: EndBehavior::Hold,
            frame_hold: FrameHold::On,
        },
        files,
        blank: false,
    }
}

/// The files shown at scene frames 0, 1, 2..., as the spec writes them.
fn check(sequence: &ImageSequence, want: &str) {
    let got: Vec<String> = (0..want.split(' ').count())
        .map(|f| {
            sequence
                .file_at(f as f64)
                .map_or("-".into(), |f| f.number.to_string())
        })
        .collect();
    assert_eq!(got.join(" "), want, "{:?}", sequence.settings);
}

#[test]
fn the_specs_frame_lists() {
    use EndBehavior::*;
    // End Behavior, Start Frame, speed, First, Last, files shown.
    for (end, start, speed, first, last, want) in [
        (Hold, 3, 1., 1, 5, "1 1 1 1 2 3 4 5 5"),
        (Hold, -2, 1., 1, 5, "3 4 5 5"),
        (Hold, 0, 0.5, 1, 5, "1 2 2 3 3 4 4 5"),
        (Hold, 4, 0.5, 1, 5, "1 1 1 1 1 1 1 1 1 2 2 3 3"),
        (Hold, 4, 2., 1, 5, "1 1 1 3 5"),
        (Hold, 4, 1.5, 1, 5, "1 1 1 2 3 5 5"),
        (Repeat, 0, 1., 1, 5, "1 2 3 4 5 1 2 3 4 5 1"),
        (Repeat, 3, 1., 1, 5, "1 1 1 1 2 3 4 5 1 2 3 4 5"),
        (Mirror, 0, 1., 1, 5, "1 2 3 4 5 4 3 2 1 2 3 4 5"),
        (Mirror, 3, 1., 1, 5, "1 1 1 1 2 3 4 5 4 3 2 1 2"),
        (Hold, 0, 1., 2, 4, "2 3 4 4 4 4"),
        (Repeat, 0, 1., 2, 4, "2 3 4 2 3 4 2"),
        (Mirror, 0, 1., 2, 4, "2 3 4 3 2 3 4"),
        (Hold, 0, 1., 0, 9, "1 1 2 3 4 5 5"),
        // IMS-12: Last below First is one frame.
        (Hold, 0, 1., 4, 2, "4 4 4"),
        (Mirror, 0, 1., 4, 2, "4 4 4"),
    ] {
        let mut s = with_files(1..=5);
        s.settings = SequenceSettings {
            first_frame: first,
            last_frame: last,
            fps_multiplier: speed,
            start_frame: start,
            end_behavior: end,
            frame_hold: FrameHold::On,
        };
        check(&s, want);
    }
}

#[test]
fn missing_numbers_and_late_first_numbers() {
    let mut s = with_files([1, 2, 5, 6]);
    check(&s, "1 2 2 2 5 6");
    s.settings.frame_hold = FrameHold::Off;
    check(&s, "1 2 - - 5 6");

    let mut s = with_files(45..=50);
    let at = |s: &ImageSequence, f: f64| s.file_at(f).unwrap().number;
    let hold = [0., 1., 2., 45., 50.].map(|f| at(&s, f));
    assert_eq!(hold, [45, 46, 47, 50, 50]);
    s.settings.end_behavior = EndBehavior::Repeat;
    check(&s, "45 46 47 48 49 50 45 46");
    s.settings.end_behavior = EndBehavior::Mirror;
    check(&s, "45 46 47 48 49 50 49 48 47 46 45 46");
}

/// IMS-16: between frames the same rule, rounded at the half.
#[test]
fn between_frames_and_with_rounding() {
    let mut s = with_files(1..=5);
    s.settings.start_frame = 2;
    let at = |s: &ImageSequence, f: f64| s.file_at(f).unwrap().number;
    assert_eq!((at(&s, 2.49), at(&s, 2.5)), (1, 2));
    // Frame 5 as a time in seconds and back may land just under 5.
    s.settings.start_frame = 0;
    s.settings.fps_multiplier = 0.5;
    assert_eq!(at(&s, 5. - 1e-9), at(&s, 5.));
}

/// IMS-02: the last digits before the extension are the number.
#[test]
fn which_digits_are_the_number() {
    for (name, pattern, first, last) in [
        ("seq.0001.png", "seq.[####].png", 1, 1),
        ("seq_0001.png", "seq_[####].png", 1, 1),
        ("seq0001.png", "seq[####].png", 1, 1),
        ("0001.png", "[####].png", 1, 1),
        ("shot2_v03_0001.png", "shot2_v03_[####].png", 1, 1),
        ("seq.0001.v2.png", "seq.0001.v[#].png", 2, 2),
        ("tex.1001.png", "tex.[####].png", 1001, 1001),
        ("seq.-001.png", "seq.-[###].png", 1, 1),
        ("solo.0007.png", "solo.[####].png", 7, 7),
        ("héllo é0003.png", "héllo é[####].png", 3, 3),
    ] {
        let dir = folder("names", &[name.into()]);
        let s = ImageSequence::load(&dir.join(name)).unwrap();
        assert_eq!(s.pattern, pattern);
        assert_eq!(
            (s.settings.first_frame, s.settings.last_frame),
            (first, last)
        );
        assert_eq!(s.file_name_at(0.).as_deref(), Some(name));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// IMS-01, 03, 04, 06: which files belong.
#[test]
fn which_files_belong() {
    let range = |dir: &Path, name: &str| {
        let s = ImageSequence::load(&dir.join(name)).unwrap();
        (
            s.settings.first_frame,
            s.settings.last_frame,
            s.file_count(),
        )
    };
    let mut names: Vec<String> = (1..=12).map(|n| format!("seq.{n}.png")).collect();
    // Neighbours that don't match.
    names.extend(["seq.5.jpg", "other.6.png", "seq.x7.png", "seq.png"].map(String::from));
    let dir = folder("widths", &names);
    assert_eq!(range(&dir, "seq.1.png"), (1, 9, 9));
    assert_eq!(range(&dir, "seq.10.png"), (1, 12, 12));
    let s = ImageSequence::load(&dir.join("seq.10.png")).unwrap();
    assert_eq!(s.file_name_at(0.).as_deref(), Some("seq.1.png"));
    assert!(ImageSequence::load(&dir.join("seq.png")).is_err());
    assert!(ImageSequence::load(&dir.join("seq.99.png")).is_err());
    std::fs::remove_dir_all(dir).unwrap();

    let dir = folder(
        "wide",
        &(9998..=10001)
            .map(|n| format!("seq.{n}.png"))
            .collect::<Vec<_>>(),
    );
    assert_eq!(range(&dir, "seq.9998.png"), (9998, 9999, 2));
    assert_eq!(range(&dir, "seq.10000.png"), (9998, 10001, 4));
    std::fs::remove_dir_all(dir).unwrap();

    let dir = folder("gaps", &numbered([1, 2, 5, 6]));
    assert_eq!(range(&dir, "seq.0005.png"), (1, 6, 4));
    std::fs::remove_dir_all(dir).unwrap();
}

fn load_into(e: &mut Editor, dir: &Path, name: &str) -> u64 {
    let path = dir.join(name);
    let sequence = Box::new(ImageSequence::load(&path).unwrap());
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Clip(
        ClipEdit::AddSequence {
            path: path.to_string_lossy().into_owned(),
            sequence,
            width: 4,
            height: 2,
        },
    )))
    .unwrap();
    e.scene.images.last().unwrap().id
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

fn shown(scene: &Scene, id: u64) -> String {
    let path = &scene.image(id).unwrap().path;
    let name = Path::new(path).file_name().unwrap();
    name.to_str().unwrap().to_owned()
}

fn change(e: &mut Editor, image: u64, f: impl FnOnce(&mut SequenceSettings)) {
    let mut settings = e
        .scene
        .image(image)
        .unwrap()
        .sequence
        .as_ref()
        .unwrap()
        .settings;
    f(&mut settings);
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Clip(
        ClipEdit::SetSequence { image, settings },
    )))
    .unwrap();
}

/// The time picks the file for the scene, for renders of another frame
/// (nothing else animated), and after an undo made at another time.
#[test]
fn the_scene_shows_the_file_of_its_time() {
    let dir = folder("time", &numbered(1..=5));
    let mut e = Editor::default();
    go_to(&mut e, 0);
    let id = load_into(&mut e, &dir, "seq.0003.png");
    assert_eq!(e.scene.image(id).unwrap().name, "seq.[####]");
    assert_eq!(shown(&e.scene, id), "seq.0001.png");
    go_to(&mut e, 3);
    assert_eq!(shown(&e.scene, id), "seq.0004.png");
    let other = crate::animation::evaluate_at(&e.scene, e.scene.time.rate.tick_of(1));
    assert_eq!(shown(&other, id), "seq.0002.png");
    let render = e.evaluated_at(
        e.scene.time.rate.tick_of(2),
        crate::evaluate::Purpose::Final,
    );
    assert_eq!(shown(&render, id), "seq.0003.png");

    change(&mut e, id, |s| s.start_frame = 2);
    assert_eq!(shown(&e.scene, id), "seq.0002.png");
    go_to(&mut e, 4);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(shown(&e.scene, id), "seq.0005.png");
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(shown(&e.scene, id), "seq.0003.png");

    // IMS-07: the same files again are a second image.
    let again = load_into(&mut e, &dir, "seq.0001.png");
    assert_ne!(again, id);
    assert_eq!(e.scene.image(again).unwrap().name, "seq.[####] (2)");
    std::fs::remove_dir_all(dir).unwrap();
}

/// Picking a sequence for a layer uses that sequence, at any frame.
#[test]
fn a_layer_picks_the_sequence_and_hides_with_nothing_to_show() {
    let dir = folder("layer", &numbered([1, 2, 5, 6]));
    let mut e = Editor::default();
    go_to(&mut e, 1);
    load_into(&mut e, &dir, "seq.0001.png");
    let id = load_into(&mut e, &dir, "seq.0001.png");
    let layer = e.scene.shader_tree.add(NewLayer::ImageMap, None).unwrap();
    let image = e.scene.image(id).unwrap();
    let pick = Some((image.pick_text(), image.width, image.height));
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::SetImage {
        node: layer,
        image: pick,
    }))
    .unwrap();
    assert_eq!(e.scene.shader_tree.layer_image(layer), Some(id));
    assert_eq!(e.scene.images.len(), 2);

    change(&mut e, id, |s| s.frame_hold = FrameHold::Off);
    let drawn = |e: &Editor| e.scene.shading_tree().layer_image(layer);
    assert_eq!(drawn(&e), Some(id));
    go_to(&mut e, 2);
    assert_eq!(drawn(&e), None, "nothing shows");
    assert_eq!(
        e.scene.shader_tree.layer_image(layer),
        Some(id),
        "the layer keeps it"
    );
    go_to(&mut e, 4);
    assert_eq!(drawn(&e), Some(id));
    assert_eq!(shown(&e.scene, id), "seq.0005.png");
    std::fs::remove_dir_all(dir).unwrap();
}

/// Saved, reopened, and reopened with the files gone and back again
/// (IMS-20, IMS-21).
#[test]
fn saves_reopens_and_recovers_missing_files() {
    let dir = folder("save", &numbered(1..=5));
    let file = dir.join("scene.opscene");
    let mut e = Editor::default();
    go_to(&mut e, 1);
    let id = load_into(&mut e, &dir, "seq.0001.png");
    change(&mut e, id, |s| {
        s.end_behavior = EndBehavior::Mirror;
        s.fps_multiplier = 2.;
    });
    crate::persistence::save(&file, &e.scene).unwrap();
    let mut open = crate::persistence::load(&file).unwrap();
    assert_eq!(open.images, e.scene.images);

    std::fs::remove_file(dir.join("seq.0003.png")).unwrap();
    assert_eq!(shown(&open, id), "seq.0003.png");
    refresh(&mut open);
    assert_eq!(shown(&open, id), "seq.0002.png");

    for n in [1, 2, 4, 5] {
        std::fs::remove_file(dir.join(format!("seq.{n:04}.png"))).unwrap();
    }
    let mut open = crate::persistence::load(&file).unwrap();
    let image = open.image(id).unwrap();
    let settings = image.sequence.as_ref().unwrap().settings;
    assert_eq!(
        settings,
        e.scene
            .image(id)
            .unwrap()
            .sequence
            .as_ref()
            .unwrap()
            .settings
    );
    assert!(!image.is_blank());
    assert_eq!(shown(&open, id), "seq.0003.png", "names the file it wants");
    std::fs::write(dir.join("seq.0004.png"), b"picture").unwrap();
    refresh(&mut open);
    assert_eq!(shown(&open, id), "seq.0004.png");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A preset or copied item brings its sequence, once.
#[test]
fn another_scenes_sequence_is_adopted_as_one() {
    let dir = folder("adopt", &numbered(1..=5));
    let mut from = Editor::default();
    go_to(&mut from, 0);
    let id = load_into(&mut from, &dir, "seq.0001.png");
    let image = from.scene.image(id).unwrap().clone();
    let mut to = Scene::default();
    to.time.current = to.time.rate.tick_of(2);
    let a = to.adopt_image(&image).unwrap();
    let b = to.adopt_image(&image).unwrap();
    assert_eq!((a, to.images.len()), (b, 1));
    assert_eq!(shown(&to, a), "seq.0003.png");
    // A still of the file showing now is an image of its own.
    let path = to.image(a).unwrap().path.clone();
    assert_ne!(to.image_for_path(&path, 4, 2).unwrap(), a);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_sequence_is_not_painted_on() {
    let dir = folder("paint", &numbered(1..=2));
    let mut e = Editor::default();
    let id = load_into(&mut e, &dir, "seq.0001.png");
    assert!(e.image_pixels(id).unwrap_err().contains("image sequence"));
    std::fs::remove_dir_all(dir).unwrap();
}
