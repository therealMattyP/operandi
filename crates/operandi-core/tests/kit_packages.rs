//! Removing kits, new-kit detection and the kit UI parts of
//! kit API 2 (`[[menu]]`, `[[panel]]`, the panel value table; docs/KITS.md).
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_manifest::KitManifest;
use operandi_core::kit_panel;
use serde_json::json;
use std::path::PathBuf;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-kitpkg-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const UI_KIT: &str = r#"
[kit]
id = "ui_toy"
name = "UI Toy"
version = "0.2.0"
api_version = 2
licence = "MIT"

[python]

[[python.command]]
name = "push"
label = "Push"
args = ["scale", "mode"]

[[menu]]
path = "Kits/Toy/Push"
command = "ui_toy.push"
separator_before = true

[[menu]]
path = "Toy/Kits Window"
command = "operandi.kit.manager"

[[panel]]
id = "link"
label = "Toy Link"
status = "Not connected"

[[panel.field]]
key = "scale"
label = "Scale"
kind = "number"
default = 1.0

[[panel.field]]
key = "mode"
label = "Mode"
kind = "choice"
choices = ["Mesh", "SubD"]

[[panel.button]]
label = "Push"
command = "ui_toy.push"
"#;

#[test]
fn menus_and_panels_parse() {
    let text = format!(
        r#"{UI_KIT}
[[panel.button]]
label = "Apply"
command = "ui_toy.push mode:1"
auto = true
"#
    );
    let m = KitManifest::parse(&text).unwrap();
    assert_eq!(m.menus.len(), 2);
    assert_eq!(m.menus[0].segments(), ["Toy", "Push"]);
    assert_eq!(m.menus[1].segments(), ["Toy", "Kits Window"]);
    assert!(m.menus[0].separator_before);
    let p = &m.panels[0];
    assert_eq!((p.id.as_str(), p.label.as_str()), ("link", "Toy Link"));
    assert_eq!(p.status.as_deref(), Some("Not connected"));
    assert_eq!(p.fields.len(), 2);
    assert_eq!(p.buttons[0].command, "ui_toy.push");
    // the panel applies itself: an auto button runs on a change, unshown
    assert!(!p.buttons[0].auto && p.buttons[1].auto);
}

/// A command only the app has (it needs its window) is Operandi's too; a
/// misspelled one still refuses the kit.
#[test]
fn a_menu_can_name_a_command_only_the_app_has() {
    let with = |line: &str| UI_KIT.replacen("operandi.kit.manager", line, 1);
    let popover = with("operandi.panel.popover panel:kit.ui_toy.link");
    assert_eq!(KitManifest::parse(&popover).unwrap().menus.len(), 2);
    let e = KitManifest::parse(&with("operandi.panel.popovr panel:x")).unwrap_err();
    assert!(e.contains("nor an Operandi command"), "{e}");
}

#[test]
fn bad_menus_and_panels_are_refused_with_a_reason() {
    let bad = |from: &str, to: &str, says: &str| {
        let text = UI_KIT.replacen(from, to, 1);
        let e = KitManifest::parse(&text).unwrap_err();
        assert!(e.contains(says), "{from} -> {to}: {e}");
    };
    bad("api_version = 2", "api_version = 1", "need api_version = 2");
    bad("Kits/Toy/Push", "File/Push", "Kits menu only");
    bad("Kits/Toy/Push", "Toy//Push", "every part of the path");
    bad("Kits/Toy/Push", "Toy/Kits Window", "listed twice");
    bad("Kits/Toy/Push", "A/B/C/D/E", "nested too deep");
    bad(
        "command = \"ui_toy.push\"\nseparator",
        "command = \"ui_toy.pull\"\nseparator",
        "isn't one of this kit's",
    );
    bad(
        "operandi.kit.manager",
        "other_kit.thing",
        "neither one of this kit's commands",
    );
    bad(
        "separator_before = true",
        "separator_before = true\nicon = \"x\"",
        "unknown field",
    );
    bad("id = \"link\"", "id = \"Link\"", "letters and digits");
    bad("kind = \"number\"", "kind = \"item\"", "use one of");
    bad("kind = \"number\"", "kind = \"colour\"", "use one of");
    bad("key = \"scale\"", "key = \"status\"", "status line");
    bad(
        "choices = [\"Mesh\", \"SubD\"]",
        "choices = []",
        "lists no choices",
    );
    bad("default = 1.0", "default = \"big\"", "doesn't fit");
    bad("label = \"Toy Link\"", "label = \"\"", "needs a label");
    bad(
        "[[panel.button]]\nlabel = \"Push\"\ncommand = \"ui_toy.push\"",
        "[[panel.button]]\nlabel = \"Push\"\ncommand = \"nope.push\"",
        "button Push",
    );
}

/// A panel with only a button to an Operandi command needs no Python.
#[test]
fn a_panel_without_python_may_run_operandi_commands() {
    let text = r#"
[kit]
id = "plain_panel"
name = "Plain"
version = "1"
api_version = 2
licence = "MIT"

[[panel]]
id = "tools"
label = "Tools"

[[panel.button]]
label = "Reload Kits"
command = "operandi.kit.reload"
"#;
    let m = KitManifest::parse(text).unwrap();
    assert_eq!(m.panels[0].buttons.len(), 1);
    let empty = text.replace(
        "[[panel.button]]\nlabel = \"Reload Kits\"\ncommand = \"operandi.kit.reload\"\n",
        "",
    );
    let e = KitManifest::parse(&empty).unwrap_err();
    assert!(e.contains("shows nothing"), "{e}");
}

#[test]
fn remove_deletes_only_the_kit_folder() {
    let root = temp_dir("remove");
    let kits = root.join("Kits");
    let src = root.join("ui_toy");
    std::fs::create_dir_all(src.join("python")).unwrap();
    std::fs::write(src.join("kit.toml"), UI_KIT).unwrap();
    std::fs::write(src.join("python/ui_toy.py"), "def push(**kw):\n    pass\n").unwrap();
    kit_folder::install(&src, &kits, false).unwrap();
    std::fs::create_dir_all(kits.join("other")).unwrap();
    kit_folder::remove(&kits, "ui_toy").unwrap();
    assert!(!kits.join("ui_toy").exists());
    assert!(kits.join("other").is_dir());
    assert!(
        kit_folder::remove(&kits, "ui_toy")
            .unwrap_err()
            .contains("No kit ui_toy")
    );
    assert!(
        kit_folder::remove(&kits, "../x")
            .unwrap_err()
            .contains("isn't a kit id")
    );
}

#[test]
fn kits_never_seen_are_new_until_turned_on_or_off() {
    let root = temp_dir("known");
    let path = root.join("kits.toml");
    let mut state = KitState::default();
    assert!(state.is_new("ui_toy"));
    state.known.insert("ui_toy".into());
    assert!(!state.is_new("ui_toy"));
    state.enabled.insert("other".into());
    assert!(!state.is_new("other"));
    state.write(&path).unwrap();
    assert_eq!(KitState::read(&path), state);
    state.forget("ui_toy");
    state.forget("other");
    assert!(state.is_new("ui_toy") && state.is_new("other"));
    // A kits.toml from before `known` still reads.
    std::fs::write(&path, "enabled = [\"a\"]\n").unwrap();
    let old = KitState::read(&path);
    assert!(old.enabled.contains("a") && old.known.is_empty());
}

#[test]
fn panel_values_start_at_defaults_take_text_and_go_with_their_kit() {
    let m = KitManifest::parse(&UI_KIT.replace("ui_toy", "panel_toy")).unwrap();
    kit_panel::set_kit_panels("panel_toy", "Panel Toy", &m.panels);
    let id = "panel_toy.link";
    assert_eq!(kit_panel::get(id, "scale").unwrap(), json!(1.0));
    assert_eq!(
        kit_panel::get(id, "status").unwrap(),
        json!("Not connected")
    );
    kit_panel::set(id, "scale", &json!("2.5")).unwrap();
    kit_panel::set(id, "mode", &json!("SubD")).unwrap();
    kit_panel::set(id, "status", &json!("Connected")).unwrap();
    assert_eq!(kit_panel::get(id, "scale").unwrap(), json!(2.5));
    assert_eq!(kit_panel::get(id, "mode").unwrap(), json!(1));
    let e = kit_panel::set(id, "mode", &json!("7")).unwrap_err();
    assert!(e.contains("mode"), "{e}");
    assert!(kit_panel::set(id, "nope", &json!(1)).is_err());
    // The query a kit's Python runs.
    let e = operandi_core::Editor::default();
    let answer = |line: &str| {
        let words = operandi_core::command_line::tokens(line).unwrap();
        let args = operandi_core::command_line::json_args(&words[0], &words[1..]).unwrap();
        operandi_core::command_exec::answer(&e, &words[0], &args).unwrap()
    };
    assert_eq!(
        answer("operandi.kit.panelGet panel:panel_toy.link key:status").unwrap(),
        "\"Connected\""
    );
    // Full name, not plain "link": other tests in this program register a
    // "link" panel at the same time, which makes the short name ambiguous.
    let all: serde_json::Value =
        serde_json::from_str(&answer("operandi.kit.panelGet panel:panel_toy.link").unwrap())
            .unwrap();
    assert_eq!(all["scale"], json!(2.5));
    // A reload keeps the values; turning the kit off drops the panel.
    kit_panel::set_kit_panels("panel_toy", "Panel Toy", &m.panels);
    assert_eq!(kit_panel::get(id, "scale").unwrap(), json!(2.5));
    kit_panel::forget_kit("panel_toy");
    assert!(
        kit_panel::get(id, "scale")
            .unwrap_err()
            .contains("No kit panel")
    );
}

/// How often to look for a moment when no other test changes a panel.
const QUIET_TRIES: usize = 1000;

/// A kit shows only the values that matter now (`.hidden`: a renderer's
/// settings of the chosen kernel); hidden values keep their values.
#[test]
fn panel_values_the_kit_hides() {
    let toml = UI_KIT.replace("ui_toy", "hide_toy");
    let m = KitManifest::parse(&toml).unwrap();
    kit_panel::set_kit_panels("hide_toy", "Hide Toy", &m.panels);
    let id = "hide_toy.link";
    kit_panel::set(id, "mode", &json!("SubD")).unwrap();
    kit_panel::set(id, ".hidden", &json!(r#"["mode"]"#)).unwrap();
    assert_eq!(kit_panel::get(id, ".hidden").unwrap(), json!(["mode"]));
    assert_eq!(
        kit_panel::get(id, "mode").unwrap(),
        json!(1),
        "keeps its value"
    );
    // Tests with panels of their own move the same counter meanwhile, so
    // one quiet try is enough; a real change would move it every time.
    let quiet = (0..QUIET_TRIES).any(|_| {
        let before = kit_panel::revision();
        kit_panel::set(id, ".hidden", &json!("mode")).unwrap();
        kit_panel::revision() == before
    });
    assert!(quiet, "no change, no redraw");
    assert!(kit_panel::set(id, ".hidden", &json!("nothing")).is_err());
    // Turning it on again keeps what the kit hid.
    kit_panel::set_kit_panels("hide_toy", "Hide Toy", &m.panels);
    assert_eq!(kit_panel::panel(id).unwrap().hidden.len(), 1);
    kit_panel::set(id, ".hidden", &json!("")).unwrap();
    assert!(kit_panel::panel(id).unwrap().hidden.is_empty());
    kit_panel::forget_kit("hide_toy");
}

/// What comes back after a restart: values off their default, a choice by
/// its name, even one the kit names only once it runs.
#[test]
fn panel_values_kept_and_put_back() {
    let toml = UI_KIT.replace("ui_toy", "kept_toy");
    let m = KitManifest::parse(&toml).unwrap();
    let id = "kept_toy.link";
    let fresh = || {
        kit_panel::forget_kit("kept_toy");
        kit_panel::set_kit_panels("kept_toy", "Kept Toy", &m.panels);
    };
    let kept = || kit_panel::kept_values(&kit_panel::panel(id).unwrap());
    fresh();
    assert!(kept().is_empty(), "defaults aren't kept");
    kit_panel::set(id, "scale", &json!(2.5)).unwrap();
    kit_panel::set(id, "mode.choices", &json!(["Beauty", "Z depth"])).unwrap();
    kit_panel::set(id, "mode", &json!("Z depth")).unwrap();
    let saved = kept();
    assert_eq!(saved["scale"], json!(2.5));
    assert_eq!(saved["mode"], json!("Z depth"));
    // Started again: the kit hasn't named its choices yet.
    fresh();
    kit_panel::restore(id, &saved);
    assert_eq!(kit_panel::get(id, "scale").unwrap(), json!(2.5));
    assert_eq!(kit_panel::get(id, "mode").unwrap(), json!(0));
    assert_eq!(kept(), saved, "still kept while it waits");
    kit_panel::set(id, "mode.choices", &json!(["Z depth", "Alpha", "Beauty"])).unwrap();
    assert_eq!(kit_panel::get(id, "mode").unwrap(), json!(0), "by name");
    // A choice picked meanwhile wins.
    fresh();
    kit_panel::restore(id, &saved);
    kit_panel::set(id, "mode", &json!("SubD")).unwrap();
    kit_panel::set(id, "mode.choices", &json!(["Beauty", "SubD", "Z depth"])).unwrap();
    assert_eq!(kit_panel::get(id, "mode").unwrap(), json!(1));
    // Values that no longer fit are left out.
    fresh();
    let bad = json!({"scale": "wide", "gone": 3});
    kit_panel::restore(id, bad.as_object().unwrap());
    assert_eq!(kit_panel::get(id, "scale").unwrap(), json!(1.0));
    kit_panel::forget_kit("kept_toy");
}

/// Kind `file` holds a path (Browse… in the app); a choice takes other
/// names while the kit runs (`<key>.choices`).
#[test]
fn panel_files_and_choices_the_kit_names() {
    let toml = UI_KIT.replace("ui_toy", "files_toy").replace(
        "[[panel.button]]",
        "[[panel.field]]\nkey = \"lut\"\nlabel = \"LUT\"\nkind = \"file\"\nextensions = [\"cube\"]\n\n[[panel.button]]",
    );
    let m = KitManifest::parse(&toml).unwrap();
    let lut = m.panels[0].fields.iter().find(|f| f.key == "lut").unwrap();
    assert_eq!(lut.extensions, ["cube"]);
    kit_panel::set_kit_panels("files_toy", "Files Toy", &m.panels);
    let id = "files_toy.link";
    assert_eq!(kit_panel::get(id, "lut").unwrap(), json!(""));
    kit_panel::set(id, "lut", &json!("/luts/film.cube")).unwrap();
    assert_eq!(kit_panel::get(id, "lut").unwrap(), json!("/luts/film.cube"));
    // New names: the chosen one stays while it is still there.
    kit_panel::set(id, "mode", &json!("SubD")).unwrap();
    kit_panel::set(id, "mode.choices", &json!(r#"["Beauty","Mesh","SubD"]"#)).unwrap();
    assert_eq!(kit_panel::get(id, "mode").unwrap(), json!(1));
    kit_panel::set(id, "mode", &json!("Beauty")).unwrap();
    assert_eq!(kit_panel::get(id, "mode").unwrap(), json!(0));
    kit_panel::set(id, "mode", &json!(2)).unwrap();
    kit_panel::set(id, "mode.choices", &json!("Beauty\nZ depth")).unwrap();
    assert_eq!(kit_panel::get(id, "mode").unwrap(), json!(0));
    let panel = kit_panel::panel(id).unwrap();
    let mode = panel.decl.fields.iter().find(|f| f.key == "mode").unwrap();
    assert_eq!(mode.choices, ["Beauty", "Z depth"]);
    assert!(kit_panel::set(id, "mode.choices", &json!("[]")).is_err());
    assert!(kit_panel::set(id, "scale.choices", &json!("[\"a\"]")).is_err());
    // Turning it on again brings back the declared names.
    kit_panel::set_kit_panels("files_toy", "Files Toy", &m.panels);
    let panel = kit_panel::panel(id).unwrap();
    let mode = panel.decl.fields.iter().find(|f| f.key == "mode").unwrap();
    assert_eq!(mode.choices, ["Mesh", "SubD"]);
    kit_panel::forget_kit("files_toy");
    // Only a file value takes extensions.
    let e = KitManifest::parse(&UI_KIT.replace(
        "choices = [\"Mesh\", \"SubD\"]",
        "choices = [\"Mesh\", \"SubD\"]\nextensions = [\"exr\"]",
    ))
    .unwrap_err();
    assert!(e.contains("only a file value"), "{e}");
}

/// `[permissions] programs`: the programs a kit starts, shown in the
/// trust step; a name is needed.
#[test]
fn permissions_name_the_programs_a_kit_starts() {
    let with = |programs: &str| format!("{UI_KIT}\n[permissions]\nprograms = [{programs}]\n");
    let m = KitManifest::parse(&with("\"Octane Standalone\"")).unwrap();
    assert_eq!(m.permissions.programs, ["Octane Standalone"]);
    assert!(
        m.permissions
            .describe()
            .contains("starts Octane Standalone")
    );
    let e = KitManifest::parse(&with("\" \"")).unwrap_err();
    assert!(e.contains("needs a name"), "{e}");
}

/// `[[panel.image]]`: a picture from a declared folder, nothing outside it.
#[test]
fn panel_images_must_lie_in_a_declared_folder() {
    let with_image = |folders: &str, path: &str| {
        format!(
            "{UI_KIT}\n[[panel.image]]\nlabel = \"Render\"\npath = \"{path}\"\n\n[permissions]\nfolders = [{folders}]\n"
        )
    };
    let ok = KitManifest::parse(&with_image(
        "\"{cache}/OctaneRender/qkLiveBridge\"",
        "{cache}/OctaneRender/qkLiveBridge/out/frame.png",
    ))
    .unwrap();
    let img = &ok.panels[0].images[0];
    assert_eq!(img.label.as_deref(), Some("Render"));
    let file = operandi_core::kit_manifest::expand_folder(&img.path).unwrap();
    assert!(
        file.ends_with("OctaneRender/qkLiveBridge/out/frame.png"),
        "{file:?}"
    );
    for (folders, path) in [
        ("", "{cache}/OctaneRender/qkLiveBridge/out/frame.png"),
        (
            "\"{cache}/Other\"",
            "{cache}/OctaneRender/qkLiveBridge/out/frame.png",
        ),
        (
            "\"{cache}/OctaneRender\"",
            "{cache}/OctaneRender/../../x.png",
        ),
        ("\"{cache}/OctaneRender\"", "/etc/x.png"),
    ] {
        let e = KitManifest::parse(&with_image(folders, path)).unwrap_err();
        assert!(e.contains("[permissions] folders"), "{path}: {e}");
    }
}

#[test]
fn folder_roots_name_folders_on_this_computer() {
    use operandi_core::kit_manifest::expand_folder;
    assert_eq!(expand_folder("{temp}"), Some(std::env::temp_dir()));
    assert!(expand_folder("{home}/a/b").unwrap().ends_with("a/b"));
    assert_eq!(expand_folder("{cache}/../x"), None);
    assert_eq!(expand_folder("/tmp/x"), None);
}

/// `[[view]]`: a picture view with info values, a region command and
/// buttons; files only from declared folders, the region only a kit command.
#[test]
fn kit_views_parse_and_are_checked() {
    let view = r#"
[permissions]
folders = ["{cache}/Bridge"]

[[view]]
id = "render"
label = "Toy Render"
image = "{cache}/Bridge/frame.png"
info = "{cache}/Bridge/status.json"
info_keys = [["Samples", "spp"], ["Time", "stats.renderTime"]]
region = "ui_toy.push"

[[view.button]]
label = "Push"
command = "ui_toy.push"
"#;
    let text = format!("{UI_KIT}{view}");
    let m = KitManifest::parse(&text).unwrap();
    let v = &m.views[0];
    assert_eq!((v.id.as_str(), v.label.as_str()), ("render", "Toy Render"));
    assert_eq!(
        v.info_keys[1],
        ["Time".to_string(), "stats.renderTime".to_string()]
    );
    assert_eq!(v.buttons[0].label, "Push");
    let bad = |from: &str, to: &str, says: &str| {
        let e = KitManifest::parse(&text.replacen(from, to, 1)).unwrap_err();
        assert!(e.contains(says), "{from} -> {to}: {e}");
    };
    bad(
        "{cache}/Bridge/frame.png",
        "{cache}/Other/frame.png",
        "[permissions] folders",
    );
    // a stack view: a stack file in place of the picture, from the same folders
    let stack = text.replacen(
        "image = \"{cache}/Bridge/frame.png\"",
        "stack = \"{cache}/Bridge/stack.json\"",
        1,
    );
    let m = KitManifest::parse(&stack).unwrap();
    assert_eq!(
        m.views[0].stack.as_deref(),
        Some("{cache}/Bridge/stack.json")
    );
    assert!(m.views[0].image.is_empty());
    let e =
        KitManifest::parse(&stack.replacen("{cache}/Bridge/stack.json", "{cache}/Other/s.json", 1))
            .unwrap_err();
    assert!(e.contains("[permissions] folders"), "{e}");
    let e = KitManifest::parse(&stack.replacen("stack = \"{cache}/Bridge/stack.json\"", "", 1))
        .unwrap_err();
    assert!(e.contains("needs an image or a stack"), "{e}");
    bad(
        "{cache}/Bridge/status.json",
        "/etc/passwd",
        "[permissions] folders",
    );
    bad(
        "region = \"ui_toy.push\"",
        "region = \"operandi.kit.reload\"",
        "this kit's [[python.command]]s",
    );
    bad("id = \"render\"", "id = \"Render\"", "letters and digits");
    bad(
        "info = \"{cache}/Bridge/status.json\"\n",
        "",
        "info_keys needs an info file",
    );
    // Icons, pick buttons, switch states and drop-downs.
    let toolbar = format!(
        "{text}icon = \"icons/push.svg\"\n\n[[view.button]]\nlabel = \"Pick\"\ncommand = \"ui_toy.push\"\npick = true\non = \"live\"\n\n[[view.choice]]\nlabel = \"Pass\"\ncommand = \"ui_toy.push\"\nfile = \"{{cache}}/Bridge/passes.json\"\n\n[[view.choice]]\nlabel = \"Size\"\ncommand = \"ui_toy.push\"\nitems = [[\"Half\", \"0.5\"], [\"Full\", \"1\"]]\ncurrent = \"scale\"\n"
    );
    let t = KitManifest::parse(&toolbar).unwrap();
    let v = &t.views[0];
    assert_eq!(v.buttons[0].icon.as_deref(), Some("icons/push.svg"));
    assert!(v.buttons[1].pick);
    assert_eq!(v.choices.len(), 2);
    let bad_t = |from: &str, to: &str, says: &str| {
        let e = KitManifest::parse(&toolbar.replacen(from, to, 1)).unwrap_err();
        assert!(e.contains(says), "{from} -> {to}: {e}");
    };
    bad_t("icons/push.svg", "../push.svg", "inside the kit folder");
    bad_t("icons/push.svg", "icons/push.exe", ".svg or .png");
    bad_t(
        "{cache}/Bridge/passes.json",
        "/etc/passes.json",
        "[permissions] folders",
    );
    bad_t(
        "current = \"scale\"\n",
        "file = \"{cache}/Bridge/x.json\"\n",
        "either items or a file",
    );
    // Pick and on belong to views; panel buttons have icons and sections.
    let panel = UI_KIT.replacen(
        "[[panel.button]]\nlabel = \"Push\"",
        "[[panel.button]]\nlabel = \"Push\"\nicon = \"icons/push.svg\"\nsection = \"Link\"",
        1,
    );
    let pm = KitManifest::parse(&panel).unwrap();
    assert_eq!(pm.panels[0].buttons[0].section.as_deref(), Some("Link"));
    let e =
        KitManifest::parse(&panel.replacen("section = \"Link\"", "pick = true", 1)).unwrap_err();
    assert!(e.contains("for [[view.button]]s"), "{e}");
    let id = "ui_toy.render";
    kit_panel::set_kit_views("ui_toy", "UI Toy", &m.views);
    assert_eq!(kit_panel::kit_view(id).unwrap().decl.label, "Toy Render");
    let kind = kit_panel::view_kind(id);
    assert_eq!(kit_panel::view_of_kind(&kind), Some(id));
    kit_panel::forget_kit_views("ui_toy");
    assert!(kit_panel::kit_view(id).is_none());
}
