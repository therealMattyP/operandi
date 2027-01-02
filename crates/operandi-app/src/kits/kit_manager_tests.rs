//! Kits without typing: the install dialog for a package, Install Only,
//! removing, new kits, the Kits menu and kit panels (kit_manager.rs,
//! kit_ui.rs; docs/KITS.md).
use crate::*;
use operandi_core::kit_folder::{self, KitState};
use std::path::{Path, PathBuf};

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-kitman-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Each test uses its own kit id: the kit panel table is one per
/// process and tests run in parallel.
///
/// A kit with no Python: a Kits menu entry and a panel whose button sets
/// the panel's own status line, so the whole route runs in a test.
fn manifest(id: &str, version: &str) -> String {
    format!(
        r#"[kit]
id = "{id}"
name = "Menu Toy"
version = "{version}"
api_version = 2
licence = "MIT"
authors = ["Tester"]
description = "Adds a menu and a panel."

[permissions]
network = ["localhost:9100"]

[[menu]]
path = "Toy/Kit Manager"
command = "operandi.kit.manager"

[[menu]]
path = "Toy/Reload"
command = "operandi.kit.reload"
separator_before = true

[[panel]]
id = "tools"
label = "Toy Tools"
status = "Idle"

[[panel.field]]
key = "note"
label = "Note"
kind = "text"
default = "hello"

[[panel.button]]
label = "Mark"
command = "operandi.kit.panelSet panel:{id}.tools key:status value:Marked"
"#
    )
}

fn package(root: &Path, id: &str, version: &str) -> PathBuf {
    let dir = root.join(format!("src-{id}-{version}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("kit.toml"), manifest(id, version)).unwrap();
    let out = root.join(format!("{id}-{version}-macos-aarch64.opkit"));
    kit_folder::write_package(&dir, &out).unwrap();
    out
}

fn app(root: &Path) -> (Operandi, PathBuf) {
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let mut a = Operandi::empty_at(data.clone());
    a.load_palettes();
    (a, data)
}

/// Reading kits replaces the process-wide kit renderer table, which
/// render_item_ui_tests and render_kit_tests set and read: take turns.
fn kit_table_turn() -> std::sync::MutexGuard<'static, ()> {
    crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn state(data: &Path) -> KitState {
    KitState::read(&data.join("kits.toml"))
}

#[test]
fn opening_a_package_asks_then_install_and_turn_on_trusts_it() {
    let _turn = kit_table_turn();
    let root = temp("open");
    let (mut a, data) = app(&root);
    let pkg = package(&root, "toy_open", "1.0.0");
    // Finder and a window drop both end here.
    a.request_open_path(pkg.clone());
    let message = a
        .kit_manager
        .install_message()
        .expect("the install dialog")
        .to_owned();
    for part in [
        "Menu Toy 1.0.0",
        "By Tester",
        "Licence MIT",
        "Adds a menu and a panel.",
        "menu entries Kits > Toy > Kit Manager, Kits > Toy > Reload",
        "panels Toy Tools",
        "connects to localhost:9100",
        "run programs",
    ] {
        assert!(message.contains(part), "{part}: {message}");
    }
    assert!(a.has_modal(), "the dialog owns the screen");
    assert!(
        !data.join("Kits/toy_open").exists(),
        "nothing before the answer"
    );
    a.answer_install_kit(true);
    assert!(!a.has_modal());
    assert!(data.join("Kits/toy_open/kit.toml").is_file());
    let s = state(&data);
    assert!(s.enabled.contains("toy_open"), "{}", a.status);
    assert!(s.known.contains("toy_open"));
    // Its UI is there at once, no restart: the menu and the panel palette.
    assert_eq!(a.kit_ui.menus.len(), 2);
    assert!(a.palettes.find("kit.toy_open.tools").is_some());
}

#[test]
fn install_only_leaves_it_off_and_a_second_version_says_it_replaces() {
    let _turn = kit_table_turn();
    let root = temp("only");
    let (mut a, data) = app(&root);
    a.ask_install_kit(&package(&root, "toy_only", "1.0.0"));
    a.answer_install_kit(false);
    let s = state(&data);
    assert!(!s.enabled.contains("toy_only") && s.known.contains("toy_only"));
    assert!(a.kit_ui.menus.is_empty(), "off: no menu");
    assert!(a.palettes.find("kit.toy_only.tools").is_none());
    a.ask_install_kit(&package(&root, "toy_only", "1.1.0"));
    let message = a.kit_manager.install_message().unwrap().to_owned();
    assert!(
        message.contains("Replaces the installed version 1.0.0"),
        "{message}"
    );
    a.answer_install_kit(false);
    assert_eq!(
        kit_folder::installed(&data.join("Kits"), "toy_only")
            .unwrap()
            .kit
            .version,
        "1.1.0"
    );
}

#[test]
fn a_package_that_cant_be_read_says_why() {
    let _turn = kit_table_turn();
    let root = temp("bad");
    let (mut a, data) = app(&root);
    let dir = root.join("newer");
    std::fs::create_dir_all(&dir).unwrap();
    let junk = root.join("junk.opkit");
    std::fs::write(&junk, "not a zip").unwrap();
    a.request_open_path(junk);
    assert!(a.kit_manager.install_message().is_none());
    let notice = a.kit_manager.ask_message().unwrap().to_owned();
    assert!(notice.contains("can't be installed"), "{notice}");
    assert!(!data.join("Kits").exists());
}

#[test]
fn turning_off_and_on_adds_and_drops_the_menu_and_panel() {
    let _turn = kit_table_turn();
    let root = temp("toggle");
    let (mut a, _data) = app(&root);
    a.ask_install_kit(&package(&root, "toy_toggle", "1.0.0"));
    a.answer_install_kit(true);
    let titles = |a: &Operandi| -> Vec<String> {
        let item = |action, title: String, why, checked, _key: String| {
            crate::app_menu::Entry::Item(crate::app_menu::Item {
                action,
                enabled: true,
                title,
                why,
                checked,
                command_key: String::new(),
            })
        };
        let mut menus = vec![crate::app_menu::Menu {
            id: "menu.help".into(),
            title: "Help".into(),
            entries: Vec::new(),
        }];
        a.kit_menus(&mut menus, &item);
        menus.iter().map(|m| m.title.clone()).collect()
    };
    assert_eq!(titles(&a), ["Kits", "Help"], "before Help");
    a.palettes.open.insert("kit.toy_toggle.tools".into());
    a.execute("operandi.kit.disable id:toy_toggle");
    assert_eq!(titles(&a), ["Help"]);
    assert!(a.palettes.find("kit.toy_toggle.tools").is_none());
    assert!(
        !a.palettes.open.contains("kit.toy_toggle.tools"),
        "its window closes"
    );
    a.execute("operandi.kit.enable id:toy_toggle");
    assert_eq!(titles(&a), ["Kits", "Help"]);
}

#[test]
fn the_kits_menu_nests_by_path_with_separators() {
    let _turn = kit_table_turn();
    let decl = |path: &str, sep: bool| crate::kit_ui::KitMenu {
        kit: "k".into(),
        decl: operandi_core::kit_manifest::MenuDecl {
            path: path.into(),
            command: "operandi.kit.reload".into(),
            key: None,
            separator_before: sep,
        },
        python: false,
    };
    let entries = [
        decl("Kits/Plasticity/Refresh", false),
        decl("Plasticity/Live Link", true),
        decl("Kit Help", false),
    ];
    let item = |_: &crate::kit_ui::KitMenu, label: &str| {
        crate::app_menu::Entry::Item(crate::app_menu::Item {
            action: crate::app_menu::line_action("operandi.kit.reload"),
            title: label.into(),
            enabled: true,
            why: None,
            checked: false,
            command_key: String::new(),
        })
    };
    let menu = crate::kit_ui::kits_menu(&entries, &item).unwrap();
    assert_eq!(menu.title, "Kits");
    let crate::app_menu::Entry::Submenu(plasticity) = &menu.entries[0] else {
        panic!("a Plasticity submenu");
    };
    assert_eq!(plasticity.title, "Plasticity");
    assert_eq!(plasticity.entries.len(), 3, "Refresh, separator, Live Link");
    assert!(matches!(
        plasticity.entries[1],
        crate::app_menu::Entry::Separator
    ));
    assert_eq!(menu.leaves().len(), 3);
    assert!(
        crate::kit_ui::kits_menu(&[], &item).is_none(),
        "no entries, no menu"
    );
}

#[test]
fn a_panel_button_runs_its_line_and_the_panel_shows_the_new_status() {
    let _turn = kit_table_turn();
    let root = temp("panel");
    let (mut a, _data) = app(&root);
    a.ask_install_kit(&package(&root, "toy_panel", "1.0.0"));
    a.answer_install_kit(true);
    let id = "toy_panel.tools";
    let p = operandi_core::kit_panel::panel(id).unwrap();
    let (rows, values) = crate::kit_ui::panel_form(&p);
    assert_eq!(rows[0].label, "Status: Idle");
    assert_eq!(values.text("note"), "hello");
    a.press_kit_panel_button(id, 0);
    assert_eq!(
        operandi_core::kit_panel::get(id, "status").unwrap(),
        serde_json::json!("Marked")
    );
    // Values are passed only to arguments the command takes.
    let line = crate::kit_ui::button_line(&p, 0, &crate::kit_ui::Takes::untyped(&["note".into()]))
        .unwrap();
    assert!(line.ends_with(" note:{hello}"), "{line}");
    let line = crate::kit_ui::button_line(&p, 0, &[]).unwrap();
    assert!(!line.contains("note:"), "{line}");
    a.execute(&format!(
        "operandi.kit.panelSet panel:{id} key:note value:{{two words}}"
    ));
    assert_eq!(
        operandi_core::kit_panel::get(id, "note").unwrap(),
        serde_json::json!("two words")
    );
    a.execute(&format!(
        "operandi.kit.panelSet panel:{id} key:nope value:1"
    ));
    assert!(a.status.contains("no value nope"), "{}", a.status);
}

#[test]
fn remove_stops_the_kit_deletes_its_folder_and_forgets_it() {
    let _turn = kit_table_turn();
    let root = temp("remove");
    let (mut a, data) = app(&root);
    a.ask_install_kit(&package(&root, "toy_remove", "1.0.0"));
    a.answer_install_kit(true);
    a.ask_remove_kit("toy_remove");
    assert!(
        a.kit_manager
            .ask_message()
            .unwrap()
            .contains("Its folder is deleted")
    );
    a.kit_manager = Default::default();
    a.execute("operandi.kit.remove id:toy_remove");
    assert!(a.status.contains("Removed kit toy_remove"), "{}", a.status);
    assert!(!data.join("Kits/toy_remove").exists());
    assert!(state(&data).is_new("toy_remove"), "forgotten");
    assert!(a.kit_ui.menus.is_empty());
    assert!(operandi_core::kit_panel::panel("toy_remove.tools").is_none());
    a.execute("operandi.kit.remove id:toy_remove");
    assert!(a.status.contains("No kit toy_remove"), "{}", a.status);
}

#[test]
fn a_kit_copied_in_by_hand_is_new_and_stays_off() {
    let _turn = kit_table_turn();
    let root = temp("new");
    let (_, data) = app(&root);
    let dir = data.join("Kits/hand_kit");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("kit.toml"), manifest("hand_kit", "1.0.0")).unwrap();
    let mut a = Operandi::empty_at(data.clone());
    a.load_kits();
    assert!(
        a.status.contains("1 new kit found — System > Kits…"),
        "{}",
        a.status
    );
    assert!(
        !state(&data).enabled.contains("hand_kit"),
        "never on by itself"
    );
    // The Kit Manager offers Turn On…, which asks first.
    a.kit_manager_pressed("hand_kit.turnOn", &form::Values::default());
    assert!(
        a.kit_manager
            .ask_message()
            .unwrap()
            .contains("run programs")
    );
    a.kit_manager = Default::default();
    a.execute("operandi.kit.enable id:hand_kit");
    let mut b = Operandi::empty_at(data.clone());
    b.load_kits();
    assert!(!b.status.contains("new kit"), "{}", b.status);
}

#[test]
fn the_kit_manager_is_a_palette_opened_by_its_command() {
    let _turn = kit_table_turn();
    let root = temp("window");
    let (mut a, _data) = app(&root);
    assert!(!a.palette_open(crate::kit_manager::WINDOW_HASH));
    a.execute("operandi.kit.manager");
    assert!(
        a.palette_open(crate::kit_manager::WINDOW_HASH),
        "{}",
        a.status
    );
    a.execute("operandi.kit.manager");
    assert!(!a.palette_open(crate::kit_manager::WINDOW_HASH));
}

/// Finder opens .opkit packages in Operandi: the app bundle declares the
/// type (merged into Info.plist beside .opscene).
#[test]
fn macos_bundle_declares_opkit() {
    let _turn = kit_table_turn();
    let plist = include_str!("../../../../assets/macos/opkit-document-type.plist");
    for part in [
        "<string>org.operandi3d.opkit</string>",
        "<string>opkit</string>",
        "<key>LSHandlerRank</key><string>Owner</string>",
    ] {
        assert!(plist.contains(part), "{part}");
    }
    let script = include_str!("../../../../scripts/macos-app-bundle.sh");
    assert!(script.contains("assets/macos/opkit-document-type.plist"));
}

/// `[[panel.image]]` draws the file and loads it again once it changes.
#[test]
fn a_panel_image_follows_its_file() {
    let root = temp("panel-image");
    let file = root.join("frame.png");
    let write = |rgb: [u8; 3]| {
        image::RgbImage::from_pixel(8, 4, image::Rgb(rgb))
            .save(&file)
            .unwrap();
    };
    // The picture's path as a kit names it: under {temp}.
    let rel = file
        .strip_prefix(std::env::temp_dir())
        .expect("test folder under temp")
        .to_string_lossy()
        .replace('\\', "/");
    let img = operandi_core::kit_manifest::PanelImage {
        path: format!("{{temp}}/{rel}"),
        label: None,
    };
    let ctx = egui::Context::default();
    let draw = || {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::kit_ui::panel_image(ui, &img);
            });
        });
    };
    let size = || crate::kit_ui::panel_image_size(&file);
    draw();
    assert_eq!(size(), None, "no file yet: no picture");
    write([255, 0, 0]);
    std::thread::sleep(crate::kit_ui::IMAGE_CHECK);
    draw();
    assert_eq!(size(), Some([8, 4]));
    image::RgbImage::from_pixel(16, 4, image::Rgb([0, 0, 255]))
        .save(&file)
        .unwrap();
    std::thread::sleep(crate::kit_ui::IMAGE_CHECK);
    draw();
    assert_eq!(size(), Some([16, 4]), "a new frame replaces the picture");
}

/// A panel's `[[panel.image]]` draws right under its last button, inside
/// the window: the form takes all the room there is (#3205).
#[test]
fn a_panel_picture_shows_under_the_buttons() {
    let _turn = kit_table_turn();
    let root = temp("panel-picture");
    let file = root.join("frame.png");
    image::RgbImage::from_pixel(8, 4, image::Rgb([255, 0, 0]))
        .save(&file)
        .unwrap();
    let rel = file
        .strip_prefix(std::env::temp_dir())
        .expect("test folder under temp")
        .to_string_lossy()
        .replace('\\', "/");
    let decl = serde_json::from_value(serde_json::json!({
        "id": "p", "label": "P", "status": "Idle",
        "button": [{"label": "Go", "command": "select.all"}],
        "image": [{"path": format!("{{temp}}/{rel}")}],
    }))
    .unwrap();
    operandi_core::kit_panel::set_kit_panels("picture_toy", "Picture Toy", &[decl]);
    let (mut a, _data) = app(&root);
    let size = egui::vec2(320., 360.);
    // In its own window, and docked or popped over, where it scrolls.
    for scrolls in [false, true] {
        let ctx = egui::Context::default();
        let mut shapes = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if scrolls {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| a.kit_panel_ui(ui, "picture_toy.p"));
                    } else {
                        a.kit_panel_ui(ui, "picture_toy.p");
                    }
                });
            });
            shapes = out.shapes;
        }
        let button = shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Go" => {
                    Some(s.shape.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("the button");
        let (picture, clip) = shapes
            .iter()
            .find_map(|s| {
                let rect = s.shape.visual_bounding_rect();
                let pictured = s.shape.texture_id() != egui::TextureId::default();
                pictured.then_some((rect, s.clip_rect))
            })
            .expect("the picture");
        let note = format!("scrolls {scrolls}: {picture:?} under {button:?} in {clip:?}");
        assert!(picture.top() >= button.bottom(), "{note}");
        assert!(picture.top() < button.bottom() + 30., "{note}");
        assert!(clip.contains_rect(picture), "{note}");
        assert!(
            (picture.width() / picture.height() - 2.).abs() < 0.01,
            "{note}"
        );
        assert!(picture.width() > size.x * 0.8, "{note}");
    }
    operandi_core::kit_panel::forget_kit("picture_toy");
}

/// The kit view's sums: where the picture goes, the info line's values and
/// the region command's line.
#[test]
fn kit_view_places_the_picture_and_reads_its_values() {
    use crate::kit_view::{ViewState, info_value, picture_rect, region_line};
    let area = egui::Rect::from_min_size(egui::pos2(0., 0.), egui::vec2(200., 100.));
    let fit = picture_rect(area, [400, 100], &ViewState::default());
    assert_eq!(fit.size(), egui::vec2(200., 50.), "fits the wider side");
    let zoomed = ViewState {
        zoom: Some(2.0),
        pan: egui::vec2(10., 0.),
        ..Default::default()
    };
    let r = picture_rect(area, [10, 10], &zoomed);
    assert_eq!(r.center(), egui::pos2(110., 50.));
    assert_eq!(r.size(), egui::vec2(20., 20.));
    let doc = serde_json::json!({"spp": 64, "stats": {"renderTime": 1.234, "octane": "X"}});
    assert_eq!(info_value(&doc, "spp").as_deref(), Some("64"));
    assert_eq!(
        info_value(&doc, "stats.renderTime").as_deref(),
        Some("1.23")
    );
    assert_eq!(info_value(&doc, "stats.nothing"), None);
    let rect = egui::Rect::from_min_max(egui::pos2(0.1, 0.2), egui::pos2(0.5, 1.2));
    assert_eq!(
        region_line("kit.region", Some(rect)),
        "kit.region x0:0.1000 y0:0.2000 x1:0.5000 y1:1.0000"
    );
    assert_eq!(region_line("kit.region", None), "kit.region");
}

/// The info file's `click` makes the picture a button, for the kit's own
/// commands only (Leo, 2026-12-10: click the play symbol to start).
#[test]
fn a_view_picture_click_runs_only_the_kits_own_command() {
    use crate::kit_view::click_line;
    let text = manifest("click_toy", "1.0.0").replace(
        "network = [\"localhost:9100\"]",
        "network = [\"localhost:9100\"]\nfolders = [\"{temp}/kc\"]",
    ) + "\n[[view]]\nid = \"pic\"\nlabel = \"Picture\"\nimage = \"{temp}/kc/a.png\"\n";
    let m = operandi_core::kit_manifest::KitManifest::parse(&text).unwrap();
    let view = operandi_core::kit_panel::KitView {
        kit: "click_toy".into(),
        kit_name: "Click Toy".into(),
        decl: m.views[0].clone(),
    };
    let doc = |line: &str| serde_json::json!({ "click": line });
    assert_eq!(
        click_line(&view, Some(&doc("click_toy.live on:true"))).as_deref(),
        Some("click_toy.live on:true")
    );
    assert_eq!(click_line(&view, Some(&doc("operandi.file.quit"))), None);
    assert_eq!(click_line(&view, Some(&doc("click_toyx.live"))), None);
    assert_eq!(click_line(&view, Some(&serde_json::json!({}))), None);
    assert_eq!(click_line(&view, None), None);
}

/// A view's tool row: switch states from the info file, drop-down entries
/// fixed or from the kit's file, and a pick button's line.
#[test]
fn kit_view_tool_row_reads_states_and_choices() {
    use crate::kit_view::{choice_items, info_true, pick_line};
    use operandi_core::kit_manifest::ViewChoice;
    let doc = serde_json::json!({"live": true, "paused": 0, "mode": "clay", "scale": 0.5});
    assert!(info_true(Some(&doc), "live"));
    assert!(!info_true(Some(&doc), "paused"));
    assert!(info_true(Some(&doc), "mode"));
    assert!(!info_true(Some(&doc), "nothing"));
    assert!(!info_true(None, "live"));
    let fixed = ViewChoice {
        label: "Size".into(),
        command: "kit.size".into(),
        items: vec![["Half".into(), "0.5".into()], ["Full".into(), "1".into()]],
        file: None,
        current: Some("scale".into()),
        tabs: false,
    };
    let (items, current) = choice_items(&fixed, Some(&doc));
    assert_eq!(items[0], ("Half".to_string(), "0.5".to_string()));
    assert_eq!(current.as_deref(), Some("0.50"));
    let dir = std::env::temp_dir().join("operandi-kit-choice-test");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("passes.json");
    std::fs::write(
        &file,
        r#"{"items": [{"label": "Beauty", "value": 0}, {"value": 1003}], "current": 1003}"#,
    )
    .unwrap();
    let from_file = ViewChoice {
        label: "Pass".into(),
        command: "kit.pass".into(),
        items: Vec::new(),
        file: Some("{temp}/operandi-kit-choice-test/passes.json".into()),
        current: None,
        tabs: true,
    };
    let (items, current) = choice_items(&from_file, None);
    assert_eq!(
        items,
        vec![
            ("Beauty".to_string(), "0".to_string()),
            ("1003".to_string(), "1003".to_string())
        ]
    );
    assert_eq!(current.as_deref(), Some("1003"));
    // A bare list of [label, value] pairs reads too.
    std::fs::write(&file, r#"[["Beauty", "Beauty"], ["Z-Depth", "Z-Depth"]]"#).unwrap();
    let (items, current) = choice_items(&from_file, None);
    assert_eq!(items[1], ("Z-Depth".to_string(), "Z-Depth".to_string()));
    assert_eq!(current, None);
    assert_eq!(
        pick_line("kit.pick ", egui::pos2(0.25, 0.5), egui::Modifiers::NONE),
        "kit.pick x:0.2500 y:0.5000"
    );
    let both = egui::Modifiers {
        shift: true,
        command: true,
        ..Default::default()
    };
    assert_eq!(
        pick_line("kit.pick", egui::pos2(0.25, 0.5), both),
        "kit.pick x:0.2500 y:0.5000 with:shift+command"
    );
}

/// A panel's fields in their sections, the status rows first.
#[test]
fn kit_panel_fields_sit_in_their_sections() {
    let text = manifest("sec_toy", "1.0.0")
        + "\n[[panel]]\nid = \"p\"\nlabel = \"P\"\nstatus = \"Idle\"\n\n[[panel.field]]\nkey = \"a\"\nlabel = \"A\"\nkind = \"check\"\n\n[[panel.field]]\nkey = \"b\"\nlabel = \"B\"\nkind = \"check\"\nsection = \"Colour\"\n\n[[panel.field]]\nkey = \"c\"\nlabel = \"C\"\nkind = \"text\"\nsection = \"Colour\"\n";
    let m = operandi_core::kit_manifest::KitManifest::parse(&text).unwrap();
    let p = operandi_core::kit_panel::KitPanel {
        kit: "sec_toy".into(),
        kit_name: "Sec Toy".into(),
        decl: m.panels.iter().find(|p| p.id == "p").unwrap().clone(),
        values: Default::default(),
        status: Some("Idle".into()),
        hidden: Default::default(),
        waiting: Default::default(),
    };
    let (sections, _) = crate::kit_ui::panel_sections(&p);
    let names: Vec<Option<String>> = sections.iter().map(|s| s.name.clone()).collect();
    assert_eq!(names, vec![None, Some("Colour".to_string())]);
    assert_eq!(sections[0].rows.len(), 2, "the status line and A");
    assert_eq!(sections[1].rows.len(), 2);
}

/// Hidden values aren't drawn; a section with none left goes.
#[test]
fn hidden_kit_panel_values_and_their_empty_sections_go() {
    let text = manifest("hid_toy", "1.0.0")
        + "\n[[panel]]\nid = \"p\"\nlabel = \"P\"\n\n[[panel.field]]\nkey = \"a\"\nlabel = \"A\"\nkind = \"check\"\n\n[[panel.field]]\nkey = \"b\"\nlabel = \"B\"\nkind = \"check\"\nsection = \"PMC\"\n";
    let m = operandi_core::kit_manifest::KitManifest::parse(&text).unwrap();
    let mut p = operandi_core::kit_panel::KitPanel {
        kit: "hid_toy".into(),
        kit_name: "Hid Toy".into(),
        decl: m.panels.iter().find(|p| p.id == "p").unwrap().clone(),
        values: Default::default(),
        status: None,
        hidden: Default::default(),
        waiting: Default::default(),
    };
    assert_eq!(crate::kit_ui::panel_sections(&p).0.len(), 2);
    p.hidden.insert("b".into());
    let (sections, _) = crate::kit_ui::panel_sections(&p);
    assert_eq!(sections.len(), 1, "the PMC section goes with its value");
    assert_eq!(sections[0].rows.len(), 1);
}

/// A file value has a Browse… button; the path chosen there becomes the
/// value (Leo, 2026-12-10: a browse button wherever a path goes).
#[test]
fn a_file_value_browses_for_its_path() {
    let _turn = kit_table_turn();
    let text = manifest("file_toy", "1.0.0")
        + "\n[[panel]]\nid = \"p\"\nlabel = \"P\"\nstatus = \"Idle\"\n\n[[panel.field]]\nkey = \"lut\"\nlabel = \"LUT File\"\nkind = \"file\"\nextensions = [\"cube\"]\nsection = \"Colour\"\n\n[[panel.button]]\nlabel = \"Apply\"\nauto = true\ncommand = \"operandi.kit.panelSet panel:file_toy.p key:status value:Applied\"\n";
    let m = operandi_core::kit_manifest::KitManifest::parse(&text).unwrap();
    operandi_core::kit_panel::set_kit_panels("file_toy", "File Toy", &m.panels);
    let p = operandi_core::kit_panel::panel("file_toy.p").unwrap();
    let (rows, _) = crate::kit_ui::panel_form(&p);
    let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["Status: Idle", "LUT File", "Browse…"]);
    let root = temp("browse");
    let (mut a, _data) = app(&root);
    let answer: crate::file_chooser::HeldAnswer = Default::default();
    a.held_panel = Some(answer.clone());
    a.browse_kit_panel_file(&p, "lut");
    assert!(matches!(
        a.kit_ui.browsing.as_ref(),
        Some((panel, key)) if panel == "file_toy.p" && key == "lut"
    ));
    *answer.borrow_mut() = Some(Some(PathBuf::from("/luts/film.cube")));
    a.poll_choice(&egui::Context::default());
    assert_eq!(
        operandi_core::kit_panel::get("file_toy.p", "lut").unwrap(),
        serde_json::json!("/luts/film.cube")
    );
    assert!(a.kit_ui.browsing.is_none());
    assert_eq!(
        operandi_core::kit_panel::get("file_toy.p", "status").unwrap(),
        serde_json::json!("Applied")
    );
    operandi_core::kit_panel::forget_kit("file_toy");
}

/// The content arrow's command puts a kit view in a view-area slot; the
/// layout keeps its kind.
#[test]
fn a_view_area_slot_shows_a_kit_view() {
    let text = manifest("kv_toy", "1.0.0").replace(
        "network = [\"localhost:9100\"]",
        "network = [\"localhost:9100\"]\nfolders = [\"{temp}/kv\"]",
    ) + "\n[[view]]\nid = \"pic\"\nlabel = \"Picture\"\nimage = \"{temp}/kv/a.png\"\n";
    let m = operandi_core::kit_manifest::KitManifest::parse(&text).unwrap();
    operandi_core::kit_panel::set_kit_views("kv_toy", "KV Toy", &m.views);
    let root = temp("kit-view");
    let (mut a, _) = app(&root);
    let key = a.active_view;
    a.set_panel_kind("Kit View kv_toy.pic", Some(i64::from(key)))
        .unwrap();
    let pane = a
        .views
        .panes()
        .into_iter()
        .find(|p| matches!(p, operandi_layout::Pane::Missing(_)))
        .expect("the slot now holds the kit view");
    assert_eq!(a.views.title_of(pane), "Kit View kv_toy.pic");
    assert!(a.set_panel_kind("Kit View kv_toy.nope", None).is_err());
    operandi_core::kit_panel::forget_kit_views("kv_toy");
}

/// `settings_below`: the drop-downs and Fit … To Render Window sit in a
/// row under the picture; the top row keeps the buttons (Leo, 2026-12-10).
#[test]
fn a_kit_views_settings_can_sit_below_the_picture() {
    let text = manifest("kv_below", "1.0.0").replace(
        "network = [\"localhost:9100\"]",
        "network = [\"localhost:9100\"]\nfolders = [\"{temp}/kvb\"]",
    ) + "\n[[view]]\nid = \"pic\"\nlabel = \"Picture\"\nimage = \"{temp}/kvb/a.png\"\nsettings_below = true\n\n[[view.button]]\nlabel = \"Live\"\ncommand = \"operandi.kit.manager\"\n\n[[view.choice]]\nlabel = \"Size\"\ncommand = \"operandi.kit.manager\"\nitems = [[\"Small\", \"s\"], [\"Large\", \"l\"]]\n";
    let m = operandi_core::kit_manifest::KitManifest::parse(&text).unwrap();
    assert!(m.views[0].settings_below);
    operandi_core::kit_panel::set_kit_views("kv_below", "KV Below", &m.views);
    let root = temp("kit-view-below");
    let (mut a, _) = app(&root);
    let ctx = egui::Context::default();
    let key = 778u32;
    let size = egui::vec2(1200., 500.);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        ..Default::default()
    };
    let mut picture = egui::Rect::NOTHING;
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            a.kit_view_pane(ui, key, "kv_below.pic");
            picture = ctx
                .read_response(egui::Id::new(("kit-view", key)))
                .expect("picture interaction")
                .rect;
        });
    });
    let text_at = |label: &str| {
        output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect()),
            _ => None,
        })
    };
    let live = text_at("Live").expect("the button");
    let fit = text_at("Fit").expect("Fit");
    assert!(
        live.bottom() <= picture.top(),
        "the button stays above: {live:?} {picture:?}"
    );
    assert!(
        fit.top() >= picture.bottom(),
        "Fit goes below: {fit:?} {picture:?}"
    );
    operandi_core::kit_panel::forget_kit_views("kv_below");
}

/// A tool row wider than its view wraps onto more lines instead of being
/// cut off at the right edge.
#[test]
fn a_kit_views_tool_row_wraps_in_a_narrow_view() {
    let mut buttons = String::new();
    for i in 0..12 {
        buttons += &format!(
            "\n[[view.button]]\nlabel = \"Button number {i}\"\ncommand = \"operandi.kit.manager\"\n"
        );
    }
    let text = manifest("kv_wrap", "1.0.0").replace(
        "network = [\"localhost:9100\"]",
        "network = [\"localhost:9100\"]\nfolders = [\"{temp}/kvw\"]",
    ) + "\n[[view]]\nid = \"pic\"\nlabel = \"Picture\"\nimage = \"{temp}/kvw/a.png\"\n"
        + &buttons;
    let m = operandi_core::kit_manifest::KitManifest::parse(&text).unwrap();
    operandi_core::kit_panel::set_kit_views("kv_wrap", "KV Wrap", &m.views);
    let root = temp("kit-view-wrap");
    let (mut a, _) = app(&root);
    let ctx = egui::Context::default();
    let key = 777u32;
    let mut draw = |size: egui::Vec2, events| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let mut body_top = 0.;
        let mut picture = egui::Rect::NOTHING;
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                body_top = ui.max_rect().top() + crate::viewport_buttons::HEADER_CLEARANCE;
                a.kit_view_pane(ui, key, "kv_wrap.pic");
                picture = ctx
                    .read_response(egui::Id::new(("kit-view", key)))
                    .expect("picture interaction")
                    .rect;
            });
        });
        let last_visible = output.shapes.iter().any(|s| {
            matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "To Render Window"
                && s.clip_rect.contains_rect(t.visual_bounding_rect()))
        });
        (picture.top() - body_top, picture, last_visible)
    };
    let (wide, _, _) = draw(egui::vec2(3000., 400.), vec![]);
    let (narrow, _, _) = draw(egui::vec2(300., 400.), vec![]);
    assert!(
        wide > 0. && wide < 40.,
        "one line when there's room: {wide}"
    );
    assert!(
        narrow > wide * 2.,
        "wraps onto more lines: {narrow} vs {wide}"
    );

    // The same controls must remain reachable when the pane is also short.
    let short = egui::vec2(300., 120.);
    let (_, picture, last_visible) = draw(short, vec![]);
    assert!(picture.is_positive() && picture.bottom() <= short.y);
    assert!(!last_visible, "last control starts below the fold");
    let pointer = egui::pos2(picture.center().x, picture.top() - 10.);
    draw(short, vec![egui::Event::PointerMoved(pointer)]);
    draw(
        short,
        vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0., -600.),
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(
        (0..60).any(|_| draw(short, vec![]).2),
        "scroll to the last control"
    );
    operandi_core::kit_panel::forget_kit_views("kv_wrap");
}

/// The example kit's panel button runs its own `[[command]]` with the
/// panel's values as arguments: two meshes named from the fields.
#[test]
fn the_example_kits_panel_runs_its_kit_command_with_the_values() {
    let _turn = kit_table_turn();
    let root = temp("example");
    let (mut a, _data) = app(&root);
    let src =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/kits/command_macro");
    let pkg = root.join("command_macro.opkit");
    kit_folder::write_package(&src, &pkg).unwrap();
    a.ask_install_kit(&pkg);
    a.answer_install_kit(true);
    assert!(
        a.palettes.find("kit.command_macro.pair").is_some(),
        "{}",
        a.status
    );
    let id = "command_macro.pair";
    a.execute(&format!(
        "operandi.kit.panelSet panel:{id} key:first value:Wheel"
    ));
    let before = a.editor.scene.items.len();
    a.press_kit_panel_button(id, 0);
    let names: Vec<&str> = a.editor.scene.items[before..]
        .iter()
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(names, ["Wheel", "Right"], "{}", a.status);
}

/// A status of several lines shows one row per line (a compositor's
/// layer list), the first with "Status:".
#[test]
fn a_multi_line_status_is_a_row_per_line() {
    let _turn = kit_table_turn();
    let root = temp("lines");
    let (mut a, _data) = app(&root);
    a.ask_install_kit(&package(&root, "toy_lines", "1.0.0"));
    a.answer_install_kit(true);
    let id = "toy_lines.tools";
    a.execute(&format!(
        "operandi.kit.panelSet panel:{id} key:status value:{{Two layers}}"
    ));
    operandi_core::kit_panel::set(id, "status", &serde_json::json!("Two layers\nBeauty\nGlow"))
        .unwrap();
    let p = operandi_core::kit_panel::panel(id).unwrap();
    let (rows, _) = crate::kit_ui::panel_form(&p);
    let labels: Vec<&str> = rows.iter().take(3).map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["Status: Two layers", "Beauty", "Glow"]);
}

#[test]
fn the_kits_menu_knows_python_entries_without_reading_the_disk() {
    // The menu is built every frame: it must not open kit.toml files then.
    let _turn = kit_table_turn();
    let root = temp("pymenu");
    let (mut a, data) = app(&root);
    let src = root.join("src-py_menu");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("kit.toml"),
        "[kit]\nid = \"py_menu\"\nname = \"Py Menu\"\nversion = \"1.0.0\"\napi_version = 2\n\
         licence = \"MIT\"\nauthors = [\"Tester\"]\n\n[python]\n\n[[python.command]]\n\
         name = \"go\"\nlabel = \"Go\"\n\n[[menu]]\npath = \"Py/Go\"\ncommand = \"py_menu.go\"\n\n\
         [[menu]]\npath = \"Py/Reload\"\ncommand = \"operandi.kit.reload\"\n",
    )
    .unwrap();
    let out = root.join("py_menu-1.0.0-macos-aarch64.opkit");
    kit_folder::write_package(&src, &out).unwrap();
    a.ask_install_kit(&out);
    a.answer_install_kit(true);
    let flags: Vec<(String, bool)> = a
        .kit_ui
        .menus
        .iter()
        .filter(|m| m.kit == "py_menu")
        .map(|m| (m.decl.command.clone(), m.python))
        .collect();
    assert_eq!(
        flags,
        [
            ("py_menu.go".to_owned(), true),
            ("operandi.kit.reload".to_owned(), false)
        ]
    );
    let why = |a: &Operandi| -> Vec<Option<String>> {
        let item = |_action, _title: String, why, _checked, _key: String| {
            crate::app_menu::Entry::Item(crate::app_menu::Item {
                action: crate::app_menu::line_action(""),
                enabled: true,
                title: String::new(),
                why,
                checked: false,
                command_key: String::new(),
            })
        };
        let mut menus = Vec::new();
        a.kit_menus(&mut menus, &item);
        let mut out = Vec::new();
        fn walk(e: &[crate::app_menu::Entry], out: &mut Vec<Option<String>>) {
            for e in e {
                match e {
                    crate::app_menu::Entry::Item(i) => out.push(i.why.clone()),
                    crate::app_menu::Entry::Submenu(m) => walk(&m.entries, out),
                    _ => {}
                }
            }
        }
        for m in &menus {
            walk(&m.entries, &mut out);
        }
        out
    };
    let before = why(&a);
    std::fs::remove_dir_all(data.join("Kits").join("py_menu")).unwrap();
    assert_eq!(why(&a), before, "the menu didn't look at the kit folder");
}

#[test]
fn the_kit_manager_counts_what_a_kit_adds() {
    // Listing every name ran to many lines over the buttons (Leo,
    // 2026-12-01); the names stay in the install dialog and the tip.
    let m =
        operandi_core::kit_manifest::KitManifest::parse(&manifest("toy_count", "1.0.0")).unwrap();
    assert_eq!(
        crate::kit_manager::kit_adds_counted(&m),
        ["2 menu entries", "1 panel"]
    );
}

/// A package whose kit.toml says `min_operandi = "<min>"`.
fn package_needing(root: &Path, id: &str, min: &str) -> PathBuf {
    let dir = root.join(format!("src-{id}"));
    std::fs::create_dir_all(&dir).unwrap();
    let text = manifest(id, "1.0.0").replace(
        "api_version = 2",
        &format!("api_version = 2\nmin_operandi = \"{min}\""),
    );
    std::fs::write(dir.join("kit.toml"), text).unwrap();
    let out = root.join(format!("{id}-1.0.0-any.opkit"));
    kit_folder::write_package(&dir, &out).unwrap();
    out
}

// A kit for a later Operandi is refused by Package::read, the same way as
// a newer kit API (core tests/kits.rs, min_operandi_says_which_operandi_a_kit_needs),
// so the drop shows a_package_that_cant_be_read_says_why's notice.
#[test]
fn the_install_dialog_says_which_operandi_a_kit_works_with() {
    let _turn = kit_table_turn();
    let root = temp("works_with");
    let (mut a, _data) = app(&root);
    a.request_open_path(package_needing(&root, "toy_works", "0.0.1"));
    let message = a.kit_manager.install_message().unwrap().to_owned();
    assert!(
        message.contains("Works with Operandi 0.0.1 or newer"),
        "{message}"
    );
}

/// A kit's `notice` (a known issue) shows in the install and Turn On Kit
/// dialogs, before the trust step; a kit without one shows no note.
#[test]
fn a_kit_s_notice_shows_before_it_is_turned_on() {
    use operandi_core::kit_manifest::KitManifest;
    let toml = |notice: &str| {
        format!(
            "[kit]\nid = \"noted\"\nname = \"Noted\"\nversion = \"0.1.1\"\napi_version = 1\n\
             licence = \"MIT\"\n{notice}"
        )
    };
    let noted =
        KitManifest::parse(&toml("notice = \"Renders materials too shiny for now.\"\n")).unwrap();
    for message in [
        crate::kit_manager::install_message(&noted, None),
        crate::kit_manager::turn_on_message(&noted),
    ] {
        let note = message
            .find("Note: Renders materials too shiny for now.")
            .unwrap_or_else(|| panic!("{message}"));
        assert!(note < message.find("run programs").unwrap(), "{message}");
    }
    let mut plain = KitManifest::parse(&toml("")).unwrap();
    let message = crate::kit_manager::install_message(&plain, None);
    assert!(!message.contains("Note:"));
    assert!(message.contains("Adds nothing yet"));
    // A worker's tools and callbacks are listed with its review instead.
    plain.kit.api_version = 4;
    assert!(!crate::kit_manager::turn_on_message(&plain).contains("Adds nothing"));
}

#[test]
fn kit_worker_kit_manager_installs_off_and_requires_review_of_current_bytes() {
    let _turn = kit_table_turn();
    let root = temp("worker-trust");
    let (mut a, data) = app(&root);
    let source = root.join("source");
    std::fs::create_dir(&source).unwrap();
    let manifest = include_str!("../../../../fixtures/kit-api/v1/contract.toml")
        .replace("id = \"loom\"", "id = \"loom_manager_test\"");
    std::fs::write(source.join("kit.toml"), &manifest).unwrap();
    let archive = root.join("worker.opkit");
    kit_folder::write_package(&source, &archive).unwrap();
    a.request_open_path(archive);
    a.answer_install_kit(true);
    let installed = data.join("Kits/loom_manager_test");
    assert!(installed.is_dir());
    assert!(!state(&data).enabled.contains("loom_manager_test"));
    a.ask_turn_on_kit("loom_manager_test");
    assert!(
        a.kit_manager
            .ask_message()
            .unwrap()
            .contains("Installed SHA-256")
    );

    let reviewed =
        operandi_core::kits::kit_worker_package::WorkerPackage::read(&installed).unwrap();
    std::fs::write(
        installed.join("kit.toml"),
        manifest.replace("1.0.0", "1.0.1"),
    )
    .unwrap();
    a.enable_reviewed_worker("loom_manager_test".into(), reviewed.digest);
    assert!(a.status.contains("review") || a.status.contains("Review"));
    assert!(!a.kit_pythons.workers.status("loom_manager_test").0);
}

/// An API 4 manifest with a command, menu entry and panel; `more` follows
/// its `[kit]` fields.
fn api_4_parts(id: &str, more: &str) -> String {
    format!(
        r#"
[kit]
id = "{id}"
name = "One File"
version = "1.0.0"
api_version = 4
licence = "MIT"
{more}
[[command]]
name = "{id}.pair"
help = "Adds two meshes."
run = ["mesh.new name:A", "mesh.new name:B"]

[[menu]]
path = "One File/Add Pair"
command = "{id}.pair"

[[panel]]
id = "main"
label = "One File"
[[panel.button]]
label = "Add Pair"
command = "{id}.pair"
"#
    )
}

/// Installs `manifest` as kit `id` and turns it on the way the Turn On
/// Kit dialog does. Returns its installed folder.
fn install_and_approve(a: &mut Operandi, root: &Path, id: &str, manifest: &str) -> PathBuf {
    let source = root.join(format!("{id}-source"));
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("kit.toml"), manifest).unwrap();
    a.execute(&format!(
        "operandi.kit.install path:{{{}}}",
        source.display()
    ));
    let installed = a.environment.paths().kits().join(id);
    let package = operandi_core::kits::kit_worker_package::WorkerPackage::read(&installed).unwrap();
    a.enable_reviewed_worker(id.into(), package.digest);
    installed
}

/// What kit `id` has registered: commands, menu entries, panels.
fn parts_on(a: &Operandi, id: &str) -> [usize; 3] {
    [
        a.kits.commands.iter().filter(|c| c.kit_id == id).count(),
        a.kit_ui.menus.iter().filter(|m| m.kit == id).count(),
        // This app's own list: the panel table is one per process, so an
        // earlier app's panel may still be in it.
        a.palettes
            .list
            .iter()
            .filter(|p| p.hash == crate::kits::kit_ui::palette_hash(&format!("{id}.main")))
            .count(),
    ]
}

#[test]
fn an_api_4_kit_without_a_worker_adds_its_parts_once_approved() {
    let _turn = kit_table_turn();
    let root = temp("one-file");
    let (mut a, _) = app(&root);
    let id = "one_file_test";
    let installed = install_and_approve(&mut a, &root, id, &api_4_parts(id, ""));
    assert_eq!(parts_on(&a, id), [1; 3], "{}", a.status);
    assert_eq!(a.kit_pythons.workers.status(id), (true, "On"));
    let before = a.editor.scene.items.len();
    a.execute(&format!("{id}.pair"));
    assert_eq!(a.editor.scene.items.len(), before + 2);

    a.execute("operandi.kit.reload");
    assert_eq!(parts_on(&a, id), [1; 3]);
    // Files changed since the approval: everything it added goes.
    let text = std::fs::read_to_string(installed.join("kit.toml")).unwrap();
    std::fs::write(installed.join("kit.toml"), format!("{text}\n# edited")).unwrap();
    a.execute("operandi.kit.reload");
    assert_eq!(parts_on(&a, id), [0; 3]);
    assert!(a.kit_pythons.workers.status(id).1.contains("Changed since"));

    std::fs::write(installed.join("kit.toml"), &text).unwrap();
    let package = operandi_core::kits::kit_worker_package::WorkerPackage::read(&installed).unwrap();
    a.enable_reviewed_worker(id.into(), package.digest);
    assert_eq!(parts_on(&a, id), [1; 3]);
    a.execute(&format!("operandi.kit.disable id:{id}"));
    assert_eq!(parts_on(&a, id), [0; 3]);
}

/// The test program isn't a kit worker, so starting it as one fails: the
/// parts that need no worker stay.
#[test]
fn an_api_4_kits_parts_outlive_its_failed_worker() {
    let _turn = kit_table_turn();
    let root = temp("worker-fails");
    let (mut a, _) = app(&root);
    let id = "worker_fails_test";
    let echo = "required_capabilities = [\"fixture.echo@1\"]";
    install_and_approve(&mut a, &root, id, &api_4_parts(id, echo));
    let ctx = Context::default();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while a.kit_pythons.workers.status(id).0 {
        assert!(std::time::Instant::now() < end, "the worker never failed");
        a.kit_worker_frame(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(parts_on(&a, id), [1; 3]);
}

/// A new app on the same data folder, once its kits' files are checked.
fn next_start(data: &Path) -> Operandi {
    let mut a = Operandi::empty_at(data.to_owned());
    a.load_palettes();
    a.load_kits();
    let ctx = Context::default();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    a.kit_worker_frame(&ctx);
    while a.kit_pythons.workers.checking() {
        assert!(std::time::Instant::now() < end, "the check never ended");
        std::thread::sleep(std::time::Duration::from_millis(5));
        a.kit_worker_frame(&ctx);
    }
    a
}

#[test]
fn an_approval_lasts_until_the_kits_files_change() {
    let _turn = kit_table_turn();
    let root = temp("remembered");
    let (mut a, data) = app(&root);
    let id = "remembered_test";
    let text = api_4_parts(id, "");
    let installed = install_and_approve(&mut a, &root, id, &text);
    drop(a);

    assert_eq!(parts_on(&next_start(&data), id), [1; 3]);
    std::fs::write(installed.join("kit.toml"), format!("{text}\n# edited")).unwrap();
    let mut changed = next_start(&data);
    assert_eq!(parts_on(&changed, id), [0; 3]);
    let (on, why) = changed.kit_pythons.workers.status(id);
    assert!(
        !on && why.contains("Changed since you approved it"),
        "{why}"
    );
    // The approved files are back: they need no second review.
    std::fs::write(installed.join("kit.toml"), &text).unwrap();
    let mut back = next_start(&data);
    assert_eq!(parts_on(&back, id), [1; 3]);
    // Off is off at the next start too.
    back.execute(&format!("operandi.kit.disable id:{id}"));
    assert_eq!(parts_on(&next_start(&data), id), [0; 3]);
}

#[test]
fn a_kit_being_developed_stays_approved_until_an_install_replaces_it() {
    let _turn = kit_table_turn();
    let root = temp("developing");
    let (mut a, data) = app(&root);
    let id = "developing_test";
    let text = api_4_parts(id, "");
    let installed = install_and_approve(&mut a, &root, id, &text);
    a.ask_develop_kit(id);
    assert!(
        a.kit_manager
            .ask_message()
            .unwrap()
            .contains("you write yourself")
    );
    a.set_kit_developing(id, true);
    let edited = format!("{text}\n# edited");
    std::fs::write(installed.join("kit.toml"), &edited).unwrap();
    a.execute("operandi.kit.reload");
    assert_eq!(parts_on(&a, id), [1; 3]);
    assert_eq!(parts_on(&next_start(&data), id), [1; 3]);

    // Somebody's package over it isn't the author's edit.
    let other = root.join("other");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("kit.toml"), format!("{text}\n# other")).unwrap();
    let line = format!(
        "operandi.kit.install path:{{{}}} replace:true",
        other.display()
    );
    a.execute(&line);
    assert!(!state(&data).developing.contains(id));
    assert_eq!(parts_on(&a, id), [0; 3]);
}

#[test]
fn switching_developing_off_stops_edits_nobody_reviewed() {
    let _turn = kit_table_turn();
    let root = temp("developing-off");
    let (mut a, _) = app(&root);
    let id = "developing_off_test";
    let text = api_4_parts(id, "");
    let installed = install_and_approve(&mut a, &root, id, &text);
    a.set_kit_developing(id, true);
    a.set_kit_developing(id, false);
    assert_eq!(parts_on(&a, id), [1; 3]);
    a.set_kit_developing(id, true);
    std::fs::write(installed.join("kit.toml"), format!("{text}\n# edited")).unwrap();
    a.execute("operandi.kit.reload");
    assert_eq!(parts_on(&a, id), [1; 3]);
    a.set_kit_developing(id, false);
    assert_eq!(parts_on(&a, id), [0; 3]);
}

/// `navigate`: the 3D view's own navigation drag (Alt+drag orbits) on the
/// picture turns the active 3D view, which a renderer that follows it then
/// shows; the picture itself doesn't pan (Leo, 2026-12-17). Without
/// `navigate` the same drag pans the picture as before.
#[test]
fn alt_drag_on_a_navigate_kit_view_orbits_the_3d_view() {
    for navigate in [true, false] {
        let kit = if navigate { "kv_nav" } else { "kv_nonav" };
        let folder = std::env::temp_dir().join(kit);
        std::fs::create_dir_all(&folder).unwrap();
        image::RgbaImage::from_pixel(64, 36, image::Rgba([90, 90, 90, 255]))
            .save(folder.join("a.png"))
            .unwrap();
        let text = manifest(kit, "1.0.0").replace(
            "network = [\"localhost:9100\"]",
            &format!("network = [\"localhost:9100\"]\nfolders = [\"{{temp}}/{kit}\"]"),
        ) + &format!(
            "\n[[view]]\nid = \"pic\"\nlabel = \"Picture\"\nimage = \"{{temp}}/{kit}/a.png\"\nnavigate = {navigate}\n"
        );
        let m = operandi_core::kit_manifest::KitManifest::parse(&text).unwrap();
        assert_eq!(m.views[0].navigate, navigate);
        operandi_core::kit_panel::set_kit_views(kit, "KV Nav", &m.views);
        let root = temp(kit);
        let (mut a, _) = app(&root);
        let yaw = a.camera.yaw;
        let ctx = egui::Context::default();
        let key = 779u32;
        let id = format!("{kit}.pic");
        let alt = egui::Modifiers {
            alt: true,
            ..Default::default()
        };
        let press = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: alt,
        };
        let frames: Vec<Vec<egui::Event>> = vec![
            vec![],
            vec![egui::Event::PointerMoved(egui::pos2(400., 250.))],
            vec![press(egui::pos2(400., 250.), true)],
            vec![egui::Event::PointerMoved(egui::pos2(420., 250.))],
            vec![egui::Event::PointerMoved(egui::pos2(460., 250.))],
            vec![egui::Event::PointerMoved(egui::pos2(500., 250.))],
            vec![press(egui::pos2(500., 250.), false)],
            vec![],
        ];
        for events in frames {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800., 500.),
                )),
                modifiers: alt,
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| a.kit_view_pane(ui, key, &id));
            });
        }
        let pan = crate::kits::kit_view::state_of(key).pan;
        if navigate {
            assert!((a.camera.yaw - yaw).abs() > 1e-3, "the 3D view turned");
            assert_eq!(pan, egui::Vec2::ZERO, "the picture stayed put");
            assert!(
                crate::kits::kit_view::state_of(key).nav.is_none(),
                "the drag ended"
            );
        } else {
            assert_eq!(a.camera.yaw, yaw, "the 3D view stays");
            assert!(pan.x > 10., "the picture panned: {pan:?}");
        }
        operandi_core::kit_panel::forget_kit_views(kit);
    }
}

/// What a kit remembers goes with it, unless the person ticks Keep Its
/// Settings, which the dialog offers only for a kit that has some.
#[test]
fn removing_a_kit_forgets_its_settings_unless_they_are_kept() {
    use operandi_core::kits::kit_settings;
    let _turn = kit_table_turn();
    let root = temp("settings");
    let (mut a, data) = app(&root);
    let folder = data.join("kit-settings");
    for keep in [false, true] {
        a.ask_install_kit(&package(&root, "toy_keeps", "1.0.0"));
        a.answer_install_kit(true);
        kit_settings::set(&folder, "toy_keeps", "path", Some("/a".into())).unwrap();
        a.ask_remove_kit("toy_keeps");
        let ctx = egui::Context::default();
        let dialog = a.kit_manager.remove_dialog().unwrap();
        assert!(!dialog.values.bool("keep-settings"));
        dialog.values.set("keep-settings", form::Value::Bool(keep));
        let ok = egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [vec![], vec![ok]] {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| a.kit_manager_dialogs(ctx));
        }
        assert!(a.status.contains("Removed kit toy_keeps"), "{}", a.status);
        assert_eq!(kit_settings::has_any(&folder, "toy_keeps"), keep);
    }
    a.execute("operandi.kit.remove id:toy_keeps keepSettings:maybe");
    assert!(a.status.contains("true or false"), "{}", a.status);
}
