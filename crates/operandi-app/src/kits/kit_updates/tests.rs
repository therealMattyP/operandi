//! Real kit packages and the normal install dialog, with no network.
use super::*;
use crate::Operandi;
use operandi_core::{kit_folder, kits::kit_get};
use serde_json::json;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

const REPO: &str = "example/sketch";
const ID: &str = "sketch";
const WAIT: Duration = Duration::from_secs(20);

fn write(dir: &Path, id: &str, version: &str, repo: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("helper"), "fixture").unwrap();
    fs::write(
        dir.join("kit.toml"),
        format!(
            r#"
[kit]
id = "{id}"
name = "Sketch"
version = "{version}"
api_version = 3
licence = "MIT"
update_repo = "{repo}"
[[renderer]]
name = "fast"
label = "Fast"
[renderer.helper]
any = "helper"
"#
        ),
    )
    .unwrap();
}

fn reload(app: &mut Operandi, on: bool) {
    let paths = app.environment.paths();
    let found = kit_folder::discover(&paths.kits());
    let mut state = KitState::default();
    if on {
        state.enabled.insert(ID.into());
    }
    app.kit_manager.updates.reload(paths, &found, &state);
}

fn app(label: &str) -> (Operandi, PathBuf) {
    let root =
        std::env::temp_dir().join(format!("operandi-updates-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let data = root.join("data");
    fs::create_dir_all(&data).unwrap();
    let mut app = Operandi::empty_at(data);
    write(&app.environment.paths().kits().join(ID), ID, "1.0", REPO);
    reload(&mut app, true);
    (app, root)
}

fn serve(
    app: &mut Operandi,
    root: &Path,
    id: &str,
    version: &str,
    corrupt: bool,
) -> Arc<Mutex<Vec<String>>> {
    let dir = root.join("src");
    write(&dir, id, version, REPO);
    let file = format!("sketch-2.0-{}.opkit", this_platform());
    let package = root.join(&file);
    kit_folder::write_package(&dir, &package).unwrap();
    let mut bytes = fs::read(package).unwrap();
    let sums = format!("{}  {file}\n", kit_get::sha256_hex(&bytes));
    if corrupt {
        bytes.push(0);
    }
    let asset = |name: &str| json!({"name":name,"browser_download_url":format!("https://github.com/{REPO}/releases/download/v2/{name}")});
    let list = json!([{"tag_name":"v2","assets":[asset(&file),asset(kit_get::SUMS_FILE)]}]);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let log = calls.clone();
    app.kit_manager.get.set_fetch(Arc::new(move |url, _| {
        log.lock().unwrap().push(url.to_owned());
        if url == releases_url(REPO) {
            Ok(list.to_string().into_bytes())
        } else if url.ends_with(kit_get::SUMS_FILE) {
            Ok(sums.as_bytes().to_vec())
        } else if url.ends_with(&file) {
            Ok(bytes.clone())
        } else {
            Err(format!("Unexpected URL {url}"))
        }
    }));
    calls
}

fn wait(app: &mut Operandi) {
    let until = Instant::now() + WAIT;
    let ctx = egui::Context::default();
    while app.kit_manager.updates.busy() {
        app.poll_kit_updates(&ctx);
        assert!(Instant::now() < until, "check timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn daily_requires_consent_for_this_source_and_survives_restarts() {
    let (mut app, root) = app("daily");
    let calls = serve(&mut app, &root, ID, "2.0", false);
    let ctx = egui::Context::default();
    app.poll_kit_updates(&ctx);
    assert!(!app.kit_manager.updates.busy());
    app.kit_manager.updates.set_daily(ID, true).unwrap();
    app.poll_kit_updates(&ctx);
    wait(&mut app);
    assert_eq!(*calls.lock().unwrap(), [releases_url(REPO)]);
    reload(&mut app, true);
    let updates = &app.kit_manager.updates;
    let checked = updates.prefs.0[ID].checked.unwrap();
    assert!(updates.prefs.0[ID].offer.is_some());
    assert!(updates.due(checked + DAY - 1).is_none());
    assert_eq!(updates.due(checked + DAY).as_deref(), Some(ID));
    reload(&mut app, false);
    assert!(app.kit_manager.updates.sources.is_empty());
    write(
        &app.environment.paths().kits().join(ID),
        ID,
        "1.0",
        "elsewhere/sketch",
    );
    reload(&mut app, true);
    let saved = &app.kit_manager.updates.prefs.0[ID];
    assert!(!saved.daily && saved.offer.is_none());
}

#[test]
fn checking_only_reads_metadata_and_downloading_stops_at_confirmation() {
    let (mut app, root) = app("confirm");
    let calls = serve(&mut app, &root, ID, "2.0", false);
    app.execute("operandi.kit.get id:sketch check:true");
    wait(&mut app);
    assert_eq!(*calls.lock().unwrap(), [releases_url(REPO)]);
    assert!(!app.kit_manager.dialog_open());
    app.execute("operandi.kit.get id:sketch update:true install:true");
    assert!(app.status.contains("Choose just one"), "{}", app.status);
    assert_eq!(*calls.lock().unwrap(), [releases_url(REPO)]);
    assert!(!app.kit_manager.dialog_open());
    assert!(!app.kit_manager.updates.busy());
    app.execute("operandi.kit.get id:sketch update:true");
    wait(&mut app);
    assert_eq!(calls.lock().unwrap().len(), 3);
    assert!(
        app.kit_manager
            .install_message()
            .unwrap()
            .contains("Sketch 2.0")
    );
    assert_eq!(
        kit_folder::installed(&app.environment.paths().kits(), ID)
            .unwrap()
            .kit
            .version,
        "1.0"
    );
}

#[test]
fn wrong_package_or_checksum_never_opens_install() {
    for (id, version, corrupt, why) in [
        ("other", "2.0", false, "ID"),
        (ID, "1.0", false, "version"),
        (ID, "2.0", true, "checksum"),
    ] {
        let (mut app, root) = app(why);
        serve(&mut app, &root, id, version, corrupt);
        app.execute("operandi.kit.get id:sketch check:true");
        wait(&mut app);
        app.execute("operandi.kit.get id:sketch update:true");
        wait(&mut app);
        assert!(!app.kit_manager.dialog_open());
        assert!(app.kit_manager.updates.notes[ID].contains(why));
    }
}

/// Exercise the actual Preferences controls (UIC-116) and the command
/// dispatch they share with the command line.
fn click(app: &mut Operandi, label: &str) {
    let ctx = egui::Context::default();
    let mut frame = |events| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800., 800.),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    rows::scope(ui, "Rendering", |ui| app.kit_updates_ui(ui));
                });
            },
        )
    };
    let _ = frame(vec![]);
    let output = frame(vec![]);
    let at = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {label}"));
    let _ = frame(vec![egui::Event::PointerMoved(at)]);
    for pressed in [true, false] {
        let _ = frame(vec![egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
    }
}

#[test]
fn preferences_can_check_and_download_without_turning_on_daily_access() {
    let (mut app, root) = app("controls");
    serve(&mut app, &root, ID, "2.0", false);
    click(&mut app, "Check for Updates");
    wait(&mut app);
    click(&mut app, "Download 2.0…");
    wait(&mut app);
    assert!(app.kit_manager.install_message().is_some());
    assert!(!app.kit_manager.updates.prefs.0[ID].daily);
}

#[test]
fn failed_checks_are_throttled_and_removal_discards_a_pending_offer() {
    let (mut app, root) = app("offline");
    app.kit_manager
        .get
        .set_fetch(Arc::new(|_, _| Err("Offline".into())));
    app.kit_manager.updates.set_daily(ID, true).unwrap();
    app.poll_kit_updates(&egui::Context::default());
    wait(&mut app);
    assert_eq!(app.kit_manager.updates.notes[ID], "Offline");
    reload(&mut app, true);
    assert!(app.kit_manager.updates.due(now()).is_none());
    serve(&mut app, &root, ID, "2.0", false);
    app.execute("operandi.kit.get id:sketch check:true");
    assert!(app.kit_manager.updates.busy());
    reload(&mut app, false);
    wait(&mut app);
    assert!(!app.kit_manager.dialog_open());
    assert!(app.kit_manager.updates.prefs.0[ID].offer.is_none());
}
