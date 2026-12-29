//! Load Audio to Timeline from the menu's file panel, a project's own copy
//! and the question about a missing file.
use super::*;
use crate::file_chooser::HeldAnswer;
use operandi_core::anim::timeline_audio::REMOVE;
use std::fs;

const RATE: u32 = 8_000;

/// A tenth of a second of silence, as the smallest plain WAV.
fn wav() -> Vec<u8> {
    let data = vec![0u8; RATE as usize / 10 * 2];
    let mut out = b"RIFF".to_vec();
    out.extend((36 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    // PCM, one channel.
    out.extend([1, 0, 1, 0]);
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    // Two bytes a sample, 16 bits.
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out
}

/// An empty folder of this test's own, deleted after it.
struct Folder(PathBuf);

impl Folder {
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn folder(name: &str) -> Folder {
    let name = format!("operandi-audio-{}-{name}", std::process::id());
    let path = std::env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    Folder(path)
}

fn hold(app: &mut Operandi) -> HeldAnswer {
    let answer = HeldAnswer::default();
    app.held_panel = Some(answer.clone());
    answer
}

fn reply(app: &mut Operandi, answer: &HeldAnswer, path: Option<PathBuf>) {
    *answer.borrow_mut() = Some(path);
    app.poll_choice(&eframe::egui::Context::default());
    assert!(app.choosing.is_none());
}

fn clip(app: &Operandi) -> Option<&str> {
    let clip = app.editor.scene.animation.audio.clip.as_ref();
    clip.map(|c| c.file.as_str())
}

#[test]
fn the_panel_loads_a_wav_and_cancel_or_a_bad_file_changes_nothing() {
    let dir = folder("panel");
    let mut app = Operandi::empty_at(dir.path().join("data"));
    let voice = dir.path().join("voice.wav");
    fs::write(&voice, wav()).unwrap();
    let text = dir.path().join("notes.wav");
    fs::write(&text, "not a sound").unwrap();
    let answer = hold(&mut app);

    for refused in [None, Some(text)] {
        let steps = app.editor.history_mark();
        app.execute(LOAD);
        assert!(app.choosing.is_some(), "{}", app.status);
        reply(&mut app, &answer, refused);
        assert_eq!(clip(&app), None);
        assert_eq!(app.editor.history_mark(), steps);
    }
    assert!(app.status.contains("isn't a WAV"), "{}", app.status);

    app.execute(LOAD);
    reply(&mut app, &answer, Some(voice.clone()));
    assert_eq!(clip(&app), voice.to_str(), "{}", app.status);

    app.execute(REMOVE);
    assert_eq!(clip(&app), None);
    app.execute("undo");
    assert_eq!(clip(&app), voice.to_str());
}

#[test]
fn a_scene_with_a_missing_wav_opens_and_offers_another() {
    let dir = folder("missing");
    let mut app = Operandi::empty_at(dir.path().join("data"));
    let voice = dir.path().join("voice.wav");
    fs::write(&voice, wav()).unwrap();
    app.load_timeline_audio(&voice).unwrap();
    let scene = dir.path().join("shot.opscene");
    operandi_core::persistence::save(&scene, &app.editor.scene).unwrap();

    let mut app = Operandi::empty_at(dir.path().join("data2"));
    app.open(scene.clone());
    assert!(app.file_error.is_none());

    fs::remove_file(&voice).unwrap();
    let mut app = Operandi::empty_at(dir.path().join("data3"));
    app.open(scene);
    assert_eq!(app.status, "Scene opened");
    assert!(
        app.missing_audio()
            .unwrap()
            .contains(voice.to_str().unwrap())
    );
    assert!(app.has_modal());

    // Not Now leaves the scene and its link; Choose… opens the panel.
    let before = clip(&app).map(str::to_owned);
    let ctx = eframe::egui::Context::default();
    let press = |app: &mut Operandi, key| {
        for events in [vec![], vec![crate::tests::key(key)], vec![]] {
            crate::tests::draw(app, &ctx, eframe::egui::vec2(1200., 800.), events);
        }
    };
    press(&mut app, eframe::egui::Key::Escape);
    assert!(app.anim_ui.sound.ui.missing.is_none());
    assert_eq!(clip(&app).map(str::to_owned), before);

    app.report_missing_audio();
    let other = dir.path().join("other.wav");
    fs::write(&other, wav()).unwrap();
    let answer = hold(&mut app);
    press(&mut app, eframe::egui::Key::Enter);
    assert!(app.choosing.is_some(), "{}", app.status);
    reply(&mut app, &answer, Some(other.clone()));
    assert_eq!(clip(&app), other.to_str());
}

#[test]
fn a_project_gets_its_own_copy_but_not_of_a_refused_file() {
    let dir = folder("project");
    let mut app = Operandi::empty_at(dir.path().join("data"));
    let root = dir.path().join("Show");
    app.project = Some(operandi_core::Project::create(&root, "Show").unwrap());
    let voice = dir.path().join("voice.wav");
    fs::write(&voice, wav()).unwrap();
    let text = dir.path().join("notes.wav");
    fs::write(&text, "not a sound").unwrap();

    app.load_timeline_audio(&voice).unwrap();
    let copy = root.join("references").join("voice.wav");
    assert_eq!(clip(&app), copy.to_str());
    app.load_timeline_audio(&text).unwrap_err();
    assert!(!root.join("references/notes.wav").exists());
    assert!(voice.is_file());
}
