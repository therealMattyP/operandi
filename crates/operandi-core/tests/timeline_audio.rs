//! The sound on the timeline (TA-01..13): one linked WAV, its settings,
//! saving, moved folders, a missing file and refused files.
use operandi_core::anim::timeline_audio::{TimelineAudio, missing_message};
use operandi_core::time_tick::{FrameRate, Tick};
use operandi_core::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const SAMPLES: u32 = 800;

/// A short mono 16-bit WAV.
fn wav(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 8_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut out = hound::WavWriter::create(path, spec).unwrap();
    for i in 0..SAMPLES {
        out.write_sample(i as i16).unwrap();
    }
    out.finalize().unwrap();
}

fn run(e: &mut Editor, name: &str, args: Value) -> std::result::Result<(), String> {
    command_exec::run(e, name, args.as_object().unwrap()).map(|_| ())
}

fn set(e: &mut Editor, args: Value) {
    run(e, "operandi.audio.settings", args).unwrap();
}

fn load(e: &mut Editor, path: &Path) {
    run(e, "operandi.audio.load", json!({"filename": path})).unwrap();
}

fn audio(e: &Editor) -> &TimelineAudio {
    &e.scene.animation.audio
}

fn clip_of(scene: &Scene) -> PathBuf {
    PathBuf::from(&scene.animation.audio.clip.as_ref().unwrap().file)
}

/// Scene range 0 to 5 s at 24 frames a second.
fn editor() -> Editor {
    let mut e = Editor::default();
    let args = json!({"fps": 24, "start": 0, "end": 120});
    run(&mut e, "operandi.time.settings", args).unwrap();
    e
}

fn start_seconds(e: &Editor) -> f64 {
    audio(e).start.seconds()
}

#[test]
fn a_new_scene_has_no_sound_and_the_starting_settings() {
    let e = Editor::default();
    let a = audio(&e);
    assert_eq!((a.start, a.scrub, a.mute), (Tick::ZERO, true, false));
    assert!(a.clip.is_none());
    assert_eq!(missing_message(&e.scene), None);
}

#[test]
fn start_time_keeps_part_frames_and_stays_in_the_scene_range_when_set() {
    let mut e = editor();
    set(&mut e, json!({"start": 10.5}));
    assert!((start_seconds(&e) - 10.5 / 24.).abs() < 1e-9);
    set(&mut e, json!({"start": -12}));
    assert_eq!(audio(&e).start, Tick::ZERO);
    set(&mut e, json!({"startTime": 24}));
    assert_eq!(start_seconds(&e), 5.);
    // TA-06: a later range leaves it alone.
    run(&mut e, "operandi.time.settings", json!({"end": 48})).unwrap();
    assert_eq!(start_seconds(&e), 5.);
    // TA-05: a range from below 0 lets it start there.
    run(&mut e, "operandi.time.settings", json!({"start": -24})).unwrap();
    set(&mut e, json!({"start": -12}));
    assert_eq!(start_seconds(&e), -0.5);
}

#[test]
fn a_new_frame_rate_keeps_the_moment() {
    let mut e = editor();
    set(&mut e, json!({"start": 48}));
    run(&mut e, "operandi.time.settings", json!({"fps": 30})).unwrap();
    assert_eq!(e.scene.time.rate, FrameRate::FPS_30);
    assert_eq!(start_seconds(&e), 2.);
}

#[test]
fn every_change_undoes_and_redoes_and_settings_outlive_the_clip() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.wav"), dir.path().join("b.wav"));
    wav(&a);
    wav(&b);
    let mut e = editor();
    let mut states = vec![audio(&e).clone()];
    let mut step = |e: &mut Editor, name: &str, args: Value| {
        run(e, name, args).unwrap();
        states.push(audio(e).clone());
    };
    step(&mut e, "operandi.audio.settings", json!({"start": 12}));
    step(&mut e, "operandi.audio.settings", json!({"scrub": false}));
    step(&mut e, "operandi.audio.settings", json!({"mute": true}));
    step(&mut e, "operandi.audio.load", json!({"filename": a}));
    step(&mut e, "operandi.audio.load", json!({"filename": b}));
    step(&mut e, "operandi.audio.remove", json!({}));
    // TA-01b: loading, replacing and removing leave the settings alone.
    for state in &states[3..] {
        assert_eq!(
            (state.start.seconds(), state.scrub, state.mute),
            (0.5, false, true)
        );
    }
    assert_eq!(states[5].clip.as_ref().unwrap().file, b.to_str().unwrap());
    assert!(states[6].clip.is_none());
    for state in states.iter().rev().skip(1) {
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(audio(&e), state);
    }
    for state in &states[1..] {
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(audio(&e), state);
    }
    run(&mut e, "operandi.audio.remove", json!({})).unwrap_err();
}

#[test]
fn a_file_that_is_not_a_whole_wav_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("good.wav");
    wav(&good);
    let bytes = std::fs::read(&good).unwrap();
    let mut e = editor();
    load(&mut e, &good);
    let before = e.scene.clone();
    let steps = e.history_mark();
    let cases: [(&str, &[u8], &str); 4] = [
        ("text.wav", b"hello, I am a text file", "isn't a WAV"),
        ("empty.wav", b"", "isn't a WAV"),
        ("cut.wav", &bytes[..bytes.len() - 10], "ends before"),
        ("header.wav", &bytes[..20], "isn't a WAV"),
    ];
    for (name, content, says) in cases {
        let path = dir.path().join(name);
        std::fs::write(&path, content).unwrap();
        let args = json!({"filename": path});
        let error = run(&mut e, "operandi.audio.load", args).unwrap_err();
        assert!(error.contains(says) && error.contains(name), "{error}");
    }
    let gone = json!({"filename": dir.path().join("gone.wav")});
    let error = run(&mut e, "operandi.audio.load", gone).unwrap_err();
    assert!(error.contains("no file"), "{error}");
    assert_eq!(e.scene, before);
    assert_eq!(e.history_mark(), steps);
}

/// A scene at `scene` using the WAV at `sound`, with every setting changed.
fn saved(scene: &Path, sound: &Path) -> Scene {
    wav(sound);
    std::fs::create_dir_all(scene.parent().unwrap()).unwrap();
    let mut e = editor();
    load(&mut e, sound);
    set(&mut e, json!({"start": 10.5, "scrub": false, "mute": true}));
    persistence::save(scene, &e.scene).unwrap();
    e.scene
}

#[test]
fn the_sound_and_its_settings_save_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("shot.opscene");
    let scene = saved(&file, &dir.path().join("voice.wav"));
    assert_eq!(persistence::load(&file).unwrap(), scene);
}

/// TA-09: the folder holding both moves; `project` makes it a project.
fn moved_folder_still_finds_its_sound(project: bool) {
    let layouts = [
        ("shot.opscene", "voice.wav"),
        ("shot.opscene", "sound/voice.wav"),
        ("scenes/a/shot.opscene", "sound/voice.wav"),
    ];
    for (scene, sound) in layouts {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("old"), dir.path().join("else/new"));
        if project {
            Project::create(&old, "Show").unwrap();
        }
        let before = saved(&old.join(scene), &old.join(sound));
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::rename(&old, &new).unwrap();
        let back = persistence::load(&new.join(scene)).unwrap();
        let same = |a: &Path, b: &Path| a.canonicalize().unwrap() == b.canonicalize().unwrap();
        assert!(same(&clip_of(&back), &new.join(sound)), "{sound}");
        assert_eq!(missing_message(&back), None);
        assert_eq!(
            back.animation.audio.start, before.animation.audio.start,
            "the settings come along"
        );
    }
}

#[test]
fn a_moved_folder_outside_any_project_still_finds_its_sound() {
    moved_folder_still_finds_its_sound(false);
}

#[test]
fn a_moved_project_still_finds_its_sound() {
    moved_folder_still_finds_its_sound(true);
}

#[test]
fn part_of_a_project_moved_out_still_finds_its_sound() {
    let dir = tempfile::tempdir().unwrap();
    let show = dir.path().join("Show");
    Project::create(&show, "Show").unwrap();
    let shot = show.join("scenes/s1");
    saved(&shot.join("shot.opscene"), &shot.join("voice.wav"));
    let out = dir.path().join("s1");
    std::fs::rename(&shot, &out).unwrap();
    let back = persistence::load(&out.join("shot.opscene")).unwrap();
    assert_eq!(clip_of(&back), out.join("voice.wav"));
}

#[test]
fn a_scene_moved_alone_still_finds_the_sound_it_left_behind() {
    let dir = tempfile::tempdir().unwrap();
    let sound = dir.path().join("sounds/voice.wav");
    let file = dir.path().join("shot.opscene");
    saved(&file, &sound);
    let far = dir.path().join("a/b/shot.opscene");
    std::fs::create_dir_all(far.parent().unwrap()).unwrap();
    std::fs::rename(&file, &far).unwrap();
    assert_eq!(clip_of(&persistence::load(&far).unwrap()), sound);
}

/// TA-10, TA-13: opened and saved while the WAV is away, wherever it then
/// comes back.
#[test]
fn a_missing_sound_is_named_and_survives_a_save() {
    for back_in_new_place in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("old"), dir.path().join("new"));
        let before = saved(&old.join("shot.opscene"), &old.join("voice.wav"));
        std::fs::remove_file(old.join("voice.wav")).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        let file = new.join("shot.opscene");
        std::fs::rename(old.join("shot.opscene"), &file).unwrap();

        let missing = persistence::load(&file).unwrap();
        let message = missing_message(&missing).unwrap();
        assert!(message.contains(new.join("voice.wav").to_str().unwrap()));
        persistence::save(&file, &missing).unwrap();
        let again = persistence::load(&file).unwrap();
        assert_eq!(again, missing, "a save loses neither place");
        let settings = |s: &Scene| {
            let a = &s.animation.audio;
            (a.start, a.scrub, a.mute)
        };
        assert_eq!(settings(&again), settings(&before));

        let place = if back_in_new_place { &new } else { &old };
        wav(&place.join("voice.wav"));
        let found = persistence::load(&file).unwrap();
        assert_eq!(clip_of(&found), place.join("voice.wav"));
        assert_eq!(missing_message(&found), None);
        assert_eq!(found.animation.audio.clip.as_ref().unwrap().beside, None);
    }
}

#[test]
fn a_scene_without_sound_saves_as_before_and_one_with_it_needs_the_new_version() {
    let version = scene_features::version_of("timeline_audio").unwrap();
    let written = |scene: &Scene| -> Value {
        serde_json::from_slice(&persistence::encode(scene).unwrap()).unwrap()
    };
    let mut e = editor();
    let plain = written(&e.scene);
    assert!(plain["version"].as_u64().unwrap() < u64::from(version));
    assert!(!plain.to_string().contains("\"audio\""));
    set(&mut e, json!({"mute": true}));
    assert_eq!(written(&e.scene)["version"], version);
}

#[test]
fn the_query_reads_the_sound_back() {
    let dir = tempfile::tempdir().unwrap();
    let sound = dir.path().join("voice.wav");
    wav(&sound);
    let mut e = editor();
    load(&mut e, &sound);
    set(&mut e, json!({"start": 12}));
    let ask = |e: &Editor| -> Value {
        let answer = anim::timeline_audio::answer(e, "operandi.audio.query");
        serde_json::from_str(&answer.unwrap().unwrap()).unwrap()
    };
    let now = ask(&e);
    assert_eq!(now["file"], json!(sound));
    assert_eq!(
        (&now["start"], &now["missing"]),
        (&json!(12.), &json!(false))
    );
    std::fs::remove_file(&sound).unwrap();
    assert_eq!(ask(&e)["missing"], true);
}
