//! The hints a kit renderer gives its settings (`<helper> list`;
//! docs/guide/src/kits/renderers.md): choices, a range, tabs, sections and
//! what greys a row out or hides it; and that a bad hint never hides a
//! setting.
#![cfg(unix)]
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_render::{self, KitRenderer, SettingValue};
use operandi_core::render_settings::RenderSettings;
use operandi_core::{Command, Editor};
use std::os::unix::fs::PermissionsExt;

/// A kit whose helper lists one renderer, `moon.fast`, with `settings`.
fn listed(tag: &str, settings: &str) -> KitRenderer {
    let root = std::env::temp_dir().join(format!("operandi-hints-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let kit = root.join("Kits/moon");
    std::fs::create_dir_all(&kit).unwrap();
    std::fs::write(
        kit.join("kit.toml"),
        "[kit]\nid = \"moon\"\nname = \"Moon\"\nversion = \"1.0.0\"\napi_version = 3\nlicence = \"MIT\"\n\n\
         [[renderer]]\nname = \"fast\"\nlabel = \"Fast\"\ndiscover = true\n\n[renderer.helper]\nany = \"run.sh\"\n",
    )
    .unwrap();
    let helper = kit.join("run.sh");
    std::fs::write(
        &helper,
        format!(
            "#!/bin/sh\ncat <<'JSON'\n{{\"renderers\": [{{\"name\": \"fast\", \"label\": \"Fast\", \"settings\": {settings}}}]}}\nJSON\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut state = KitState::default();
    state.enabled.insert("moon".into());
    let found = kit_folder::discover(&root.join("Kits"));
    let mut report = kit_render::load(&found, &state, &root.join("caches"));
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    let _ = std::fs::remove_dir_all(&root);
    report.renderers.remove(0)
}

fn text(t: &str) -> SettingValue {
    SettingValue::Text(t.into())
}

const SETTINGS: &str = r#"[
 {"key": "mode", "label": "Mode", "type": "string", "default": "path", "tab": "Kernel",
  "choices": ["path", {"value": "pt", "label": "Photon Tracing"}]},
 {"key": "quality", "label": "Quality", "type": "int", "default": 1, "section": "Speed",
  "choices": [{"value": 0, "label": "Draft"}, {"value": 1, "label": "Final"}]},
 {"key": "photons", "label": "Photons", "type": "int", "default": 100, "min": 1, "max": 1000,
  "tab": "Kernel", "section": "Light", "enabled_by": {"key": "mode", "is": ["pt"]}},
 {"key": "fog", "label": "Fog", "type": "bool", "default": false, "tab": "Kernel", "section": "Light"},
 {"key": "thickness", "label": "Thickness", "type": "float", "default": 0.5, "min": 0, "max": 1,
  "unit": "percent", "tab": "Kernel", "section": "Light", "enabled_by": "fog"},
 {"key": "plain", "label": "Plain", "type": "float", "default": 2, "enabled_by": "!fog"}]"#;

#[test]
fn values_outside_the_choices_or_the_range_are_refused() {
    let r = listed("accept", SETTINGS);
    let mut s = RenderSettings::new_scene();
    let mut set = |key: &str, typed: &str| {
        let setting = r.setting(key).unwrap();
        let value = setting
            .parse(typed)
            .ok_or_else(|| format!("{} takes {}", setting.label, setting.takes()))?;
        kit_render::set_setting_value(&mut s, &r.id, setting, &value)?;
        Ok::<_, String>(kit_render::setting_value(&s, &r.id, setting))
    };
    // A choice by its value or by the name people see, in any case.
    assert_eq!(set("mode", "pt").unwrap(), text("pt"));
    assert_eq!(set("mode", "photon tracing").unwrap(), text("pt"));
    assert_eq!(set("quality", "Draft").unwrap(), SettingValue::Int(0));
    assert_eq!(set("quality", "1").unwrap(), SettingValue::Int(1));
    assert_eq!(set("photons", "1000").unwrap(), SettingValue::Int(1000));
    for (key, typed, why) in [
        ("mode", "warp", "Mode takes one of path, Photon Tracing"),
        ("quality", "2", "Quality takes one of Draft, Final"),
        (
            "photons",
            "0",
            "Photons takes a whole number from 1 to 1000",
        ),
        ("thickness", "1.5", "Thickness takes a number from 0 to 1"),
    ] {
        assert_eq!(set(key, typed).unwrap_err(), why);
    }
}

#[test]
fn a_scene_from_another_version_of_the_kit_is_brought_into_range() {
    let r = listed("fit", SETTINGS);
    let mut e = Editor::default();
    e.scene.render.renderer = r.id.clone();
    let kept = [
        ("photons", SettingValue::Int(5000)),
        ("mode", text("gone")),
        ("quality", SettingValue::Int(0)),
        ("retired", SettingValue::Bool(true)),
    ];
    let kept = kept.map(|(k, v)| (k.to_owned(), v)).into();
    e.scene.render.renderer_settings.insert(r.id.clone(), kept);
    let value =
        |key: &str| kit_render::setting_value(&e.scene.render, &r.id, r.setting(key).unwrap());
    assert_eq!(value("photons"), SettingValue::Int(1000));
    assert_eq!(
        value("mode"),
        text("path"),
        "no longer a choice: the default"
    );
    let _turn = super::kit_renderers::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    // The kit is off: everything goes as the scene has it.
    kit_render::set_kit_renderers(Vec::new());
    assert_eq!(kit_render::sent_settings(&e.scene.render).len(), 4);
    kit_render::set_kit_renderers(vec![r]);
    let sent = kit_render::sent_settings(&e.scene.render);
    kit_render::set_kit_renderers(Vec::new());
    // The renderer gets what the panel shows; what the kit no longer
    // lists goes as it is.
    assert_eq!(sent["photons"], SettingValue::Int(1000));
    assert_eq!(sent["quality"], SettingValue::Int(0));
    assert_eq!(sent["retired"], SettingValue::Bool(true));
    assert!(!sent.contains_key("mode"));
    // Reading changed nothing in the scene.
    assert_eq!(e.scene.render.renderer_settings["moon.fast"].len(), 4);
}

#[test]
fn settings_sit_in_the_tabs_and_sections_they_name() {
    let r = listed("place", SETTINGS);
    assert_eq!(r.setting_tabs(), ["Kernel"]);
    let place = |tab: Option<&str>| -> Vec<(Option<String>, Vec<String>)> {
        r.setting_sections(tab)
            .into_iter()
            .map(|s| (s.name, s.settings.into_iter().map(|s| s.key).collect()))
            .collect()
    };
    // Rows without a section come first, wherever the kit lists them.
    let keys = |k: &[&str]| k.iter().map(|k| (*k).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        place(None),
        [
            (None, keys(&["plain"])),
            (Some("Speed".into()), keys(&["quality"]))
        ]
    );
    assert_eq!(
        place(Some("Kernel")),
        [
            (None, keys(&["mode"])),
            (Some("Light".into()), keys(&["photons", "fog", "thickness"]))
        ]
    );
}

#[test]
fn a_setting_is_greyed_out_until_the_one_it_names_allows_it() {
    let mut r = listed("grey", SETTINGS);
    let mut s = RenderSettings::new_scene();
    let why =
        |r: &KitRenderer, s: &RenderSettings, key: &str| r.greyed_out(s, r.setting(key).unwrap());
    let set = |r: &KitRenderer, s: &mut RenderSettings, key: &str, v: SettingValue| {
        kit_render::set_setting_value(s, &r.id, r.setting(key).unwrap(), &v).unwrap();
    };
    assert_eq!(
        why(&r, &s, "photons").unwrap(),
        "Used while Mode is Photon Tracing"
    );
    assert_eq!(why(&r, &s, "thickness").unwrap(), "Used while Fog is on");
    assert_eq!(why(&r, &s, "plain"), None);
    set(&r, &mut s, "mode", text("pt"));
    set(&r, &mut s, "fog", SettingValue::Bool(true));
    assert_eq!(why(&r, &s, "photons"), None);
    assert_eq!(why(&r, &s, "thickness"), None);
    assert_eq!(why(&r, &s, "plain").unwrap(), "Used while Fog is off");
    // A row under a greyed-out switch is greyed out with it.
    let fog = r.settings.iter_mut().find(|s| s.key == "fog").unwrap();
    fog.enabled_by = Some(serde_json::from_str(r#"{"key": "mode", "is": ["path"]}"#).unwrap());
    assert_eq!(why(&r, &s, "thickness").unwrap(), "Used while Mode is path");
    // Two that name each other end (and stay usable here: both are on).
    let fog = r.settings.iter_mut().find(|s| s.key == "fog").unwrap();
    fog.enabled_by = Some(serde_json::from_str("\"thickness\"").unwrap());
    assert_eq!(why(&r, &s, "thickness"), None);
}

/// A view with looks of its own: `npr` shows `look`, which shows `size` or
/// `tint`; `soft` greys out with its switch.
const LOOKS: &str = r#"[
 {"key": "view", "label": "View", "type": "string", "default": "plain", "choices": ["plain", "npr"]},
 {"key": "look", "label": "Look", "type": "string", "default": "ink", "choices": ["ink", "toon"],
  "shown_by": {"key": "view", "is": ["npr"]}},
 {"key": "size", "label": "Size", "type": "float", "default": 2, "section": "Ink",
  "shown_by": {"key": "look", "is": ["ink"]}},
 {"key": "hatch", "label": "Hatch", "type": "bool", "default": false, "section": "Ink",
  "shown_by": {"key": "look", "is": ["ink"]}},
 {"key": "soft", "label": "Soft", "type": "float", "default": 1, "section": "Ink",
  "enabled_by": "hatch", "shown_by": {"key": "look", "is": ["ink"]}},
 {"key": "r", "label": "R", "type": "float", "default": 1, "tab": "Toon",
  "shown_by": {"key": "look", "is": ["toon"]}, "color": {"label": "Tint", "green": "g", "blue": "b"}},
 {"key": "g", "label": "G", "type": "float", "default": 1},
 {"key": "b", "label": "B", "type": "float", "default": 1}]"#;

#[test]
fn a_setting_is_hidden_until_the_one_it_names_shows_it() {
    let mut r = listed("looks", LOOKS);
    r.buttons = serde_json::from_str(
        r#"[{"label": "Reset", "command": "x", "section": "Help", "shown_by": {"key": "view", "is": ["npr"]}}]"#,
    )
    .unwrap();
    let mut s = RenderSettings::new_scene();
    let set = |s: &mut RenderSettings, key: &str, v: SettingValue| {
        kit_render::set_setting_value(s, &r.id, r.setting(key).unwrap(), &v).unwrap();
    };
    let shown = |s: &RenderSettings, tab: Option<&str>| -> Vec<String> {
        r.shown_sections(s, tab)
            .into_iter()
            .map(|part| {
                let keys: Vec<String> = part.settings.into_iter().map(|s| s.key).collect();
                format!("{}:{}", part.name.unwrap_or_default(), keys.join(" "))
            })
            .collect()
    };
    // Look is at Ink, but it is hidden, so its rows are too. A section and
    // a tab without rows are gone.
    assert_eq!(shown(&s, None), [":view"]);
    assert!(r.shown_tabs(&s).is_empty());
    set(&mut s, "view", text("npr"));
    assert_eq!(
        shown(&s, None),
        [":view look", "Ink:size hatch soft", "Help:"]
    );
    // Showing a row doesn't enable it.
    let soft = r.setting("soft").unwrap();
    assert_eq!(r.greyed_out(&s, soft).unwrap(), "Used while Hatch is on");
    set(&mut s, "size", SettingValue::Float(5.));
    set(&mut s, "look", text("toon"));
    assert_eq!(shown(&s, None), [":view look", "Help:"]);
    // A colour's three numbers hide and show together.
    assert_eq!(r.shown_tabs(&s), ["Toon"]);
    assert_eq!(shown(&s, Some("Toon")), [":r g b"]);
    // A hidden setting keeps its value and is still sent.
    s.renderer.clone_from(&r.id);
    let sent = kit_render::sent_settings(&s);
    assert_eq!(sent.get("size"), Some(&SettingValue::Float(5.)));
}

#[test]
fn no_rule_hides_a_setting_for_good() {
    let r = listed(
        "stuck",
        r#"[
 {"key": "a", "label": "A", "type": "bool", "default": false, "shown_by": "b"},
 {"key": "b", "label": "B", "type": "bool", "default": false, "shown_by": "a"},
 {"key": "c", "label": "C", "type": "bool", "default": false, "shown_by": "c"},
 {"key": "d", "label": "D", "type": "bool", "default": false, "shown_by": "nobody"},
 {"key": "e", "label": "E", "type": "int", "default": 1, "min": 1, "max": 3},
 {"key": "f", "label": "F", "type": "bool", "default": false, "shown_by": {"key": "e", "is": [7]}},
 {"key": "g", "label": "G", "type": "bool", "default": false, "shown_by": {"key": "e", "is": []}},
 {"key": "h", "label": "H", "type": "bool", "default": false, "shown_by": ["e"]},
 {"key": "r", "label": "R", "type": "float", "default": 1, "shown_by": "g1",
  "color": {"label": "Tint", "green": "g1", "blue": "b1"}},
 {"key": "g1", "label": "G", "type": "float", "default": 1},
 {"key": "b1", "label": "B", "type": "float", "default": 1}]"#,
    );
    let ruled: Vec<&str> = r
        .settings
        .iter()
        .filter(|s| s.shown_by.is_some())
        .map(|s| s.key.as_str())
        .collect();
    assert_eq!(ruled, ["b"], "only B names a setting above it");
}

#[test]
fn a_bad_hint_is_left_out_and_the_setting_stays() {
    let r = listed(
        "bad",
        r#"[
 {"key": "a", "label": "A", "type": "int", "default": 5, "min": 9, "max": 1, "tab": 7, "unit": " "},
 {"key": "b", "label": "B", "type": "string", "default": "x", "choices": ["y", "z"], "min": 0},
 {"key": "c", "label": "C", "type": "bool", "default": true, "choices": [true], "enabled_by": "nobody"},
 {"key": "d", "label": "D", "type": "float", "default": 1, "choices": "many", "enabled_by": "d",
  "someday": {"new": true}},
 {"key": "e", "label": "E", "type": "int", "default": 1, "min": 0.5},
 {"key": "r", "label": "R", "type": "float", "default": 1, "tab": "Look",
  "color": {"label": "Tint", "green": "g", "blue": "bl"}},
 {"key": "g", "label": "G", "type": "float", "default": 1},
 {"key": "bl", "label": "Bl", "type": "float", "default": 1}]"#,
    );
    assert_eq!(r.settings.len(), 8);
    for s in &r.settings[..5] {
        assert!(
            s.choices.is_empty() && s.min.is_none() && s.max.is_none(),
            "{s:?}"
        );
        assert!(
            s.tab.is_none() && s.unit.is_none() && s.enabled_by.is_none(),
            "{s:?}"
        );
    }
    // A colour's three numbers sit together, where the red one says.
    assert!(
        r.settings[5..]
            .iter()
            .all(|s| s.tab.as_deref() == Some("Look"))
    );
}

#[test]
fn the_commands_list_the_hints_and_take_a_choice_by_name() {
    let r = listed("commands", SETTINGS);
    let _turn = super::kit_renderers::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    kit_render::set_kit_renderers(vec![r]);
    let mut e = Editor::default();
    let mut run = |line: &str| {
        operandi_core::command_line::run_line(&mut e, line)
            .expect("a headless command line")
            .map(Option::unwrap_or_default)
    };
    run("operandi.render.renderer name:moon.fast").unwrap();
    run("operandi.render.rendererSetting key:mode value:{Photon Tracing}").unwrap();
    let refused = run("operandi.render.rendererSetting key:photons value:0");
    let list = run("operandi.render.rendererSetting");
    kit_render::set_kit_renderers(Vec::new());
    assert!(refused.unwrap_err().contains("from 1 to 1000"));
    assert_eq!(
        e.scene.render.renderer_settings["moon.fast"]["mode"],
        text("pt")
    );
    let list = list.unwrap();
    assert!(
        list.contains("Photon Tracing") && list.contains("enabled_by"),
        "{list}"
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.render.renderer_settings.is_empty());
}

#[test]
fn the_render_item_is_named_after_the_kit_renderer() {
    let _turn = super::kit_renderers::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let r = listed("name", "[]");
    let with = |label: &str| {
        kit_render::set_kit_renderers(vec![KitRenderer {
            label: label.into(),
            ..r.clone()
        }]);
        kit_render::render_item_name("moon.fast")
    };
    assert_eq!(with("Octane"), "Octane Renderer");
    assert_eq!(with("Silica Render"), "Silica Render");
    assert_eq!(kit_render::render_item_name("cycles"), "Render");
    kit_render::set_kit_renderers(Vec::new());
    // Missing: its name isn't known.
    assert_eq!(kit_render::render_item_name("moon.fast"), "Render");
}

const LIVE: &str = r#"[
 {"key": "config", "label": "Config", "type": "string", "default": "", "file": true,
  "extensions": [".ocio", "cube"]},
 {"key": "cache", "label": "Cache", "type": "string", "default": "", "file": true, "folder": true,
  "extensions": ["txt"]},
 {"key": "view", "label": "View", "type": "string", "default": "", "choices_change": true,
  "enabled_by": "config"},
 {"key": "level", "label": "Level", "type": "int", "default": 1, "choices": [1, 2],
  "choices_change": true, "tab": "Look"},
 {"key": "mode", "label": "Mode", "type": "string", "default": "a", "choices": ["a", "b"]},
 {"key": "n", "label": "N", "type": "float", "default": 1, "file": true, "choices_change": true}]"#;

#[test]
fn a_file_setting_names_what_browse_offers() {
    let r = listed("file", LIVE);
    let setting = |key: &str| r.setting(key).unwrap();
    assert!(setting("config").file && !setting("config").folder);
    assert_eq!(setting("config").extensions, ["ocio", "cube"]);
    assert!(setting("cache").folder && setting("cache").extensions.is_empty());
    // Hints that don't fit a number are left out.
    assert!(!setting("n").file && !setting("n").choices_change);
}

#[test]
fn choices_change_while_the_scene_keeps_its_value() {
    let r = listed("change", LIVE);
    let _turn = super::kit_renderers::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    kit_render::set_kit_renderers(vec![r.clone()]);
    let mut e = Editor::default();
    let mut run = |line: &str| {
        operandi_core::command_line::run_line(&mut e, line)
            .expect("a headless command line")
            .map(Option::unwrap_or_default)
    };
    let labels = |key: &str| -> Vec<String> {
        let r = kit_render::renderer("moon.fast").unwrap();
        let choices = &r.setting(key).unwrap().choices;
        choices.iter().map(|c| c.label.clone()).collect()
    };
    run("operandi.render.renderer name:moon.fast").unwrap();
    // Before the kit names any, there is the default.
    assert_eq!(labels("view"), ["Default"]);
    // A value it hasn't offered (yet) is taken and sent as it is.
    run("operandi.render.rendererSetting key:view value:Filmic").unwrap();
    let choose =
        |choices: &str| format!("operandi.render.rendererChoices key:view choices:{{{choices}}}");
    run(&choose(r#"["", {"value": "std", "label": "Standard"}]"#)).unwrap_err();
    run(&choose(
        r#"[{"value": "", "label": "Config Default"}, {"value": "std", "label": "Standard"}]"#,
    ))
    .unwrap();
    assert_eq!(labels("view"), ["Config Default", "Standard"]);
    assert_eq!(
        run("operandi.render.rendererSetting key:view").unwrap(),
        "Filmic"
    );
    run("operandi.render.rendererSetting key:view value:standard").unwrap();
    assert_eq!(
        run("operandi.render.rendererSetting key:view").unwrap(),
        "std"
    );
    run(r#"operandi.render.rendererChoices key:level choices:{[1, 5]}"#).unwrap();
    assert_eq!(labels("level"), ["1", "5"]);
    for (line, why) in [
        ("key:mode choices:{[\"a\"]}", "choices_change"),
        ("key:view choices:{[\"std\"]}", "need its default"),
        ("key:view choices:lots", "are a list"),
        ("key:gone choices:{[1]}", "no setting gone"),
    ] {
        let said = run(&format!("operandi.render.rendererChoices {line}")).unwrap_err();
        assert!(said.contains(why), "{said}");
    }
    // Another kit is turned on: the kit keeps running, and so its choices.
    kit_render::set_kit_renderers(vec![r.clone()]);
    assert_eq!(labels("level"), ["1", "5"]);
    // Turned off and on, or a version that declares it another way: it
    // names them anew.
    kit_render::set_kit_renderers(Vec::new());
    kit_render::set_kit_renderers(vec![r]);
    assert_eq!(labels("level"), ["1", "2"]);
    kit_render::set_kit_renderers(Vec::new());
}

#[test]
fn buttons_sit_under_the_rows_of_their_tab_and_section() {
    let mut r = listed("buttons", LIVE);
    r.buttons = serde_json::from_str(
        r#"[{"label": "All", "command": "x"},
            {"label": "Look Defaults", "command": "x", "tab": "Look", "enabled_by": "config"},
            {"label": "About", "command": "x", "tab": "Help", "section": "Links"}]"#,
    )
    .unwrap();
    assert_eq!(r.setting_tabs(), ["Look", "Help"]);
    let look = r.setting_sections(Some("Look"));
    assert_eq!((look[0].settings.len(), look[0].buttons.len()), (1, 1));
    let help = r.setting_sections(Some("Help"));
    assert!(help[0].settings.is_empty() && help[0].name.as_deref() == Some("Links"));
    let mut s = RenderSettings::new_scene();
    let why = |s: &RenderSettings| r.not_enabled(s, r.buttons[1].enabled_by.as_ref());
    assert_eq!(why(&s).unwrap(), "Used while Config is set");
    let config = r.setting("config").unwrap();
    kit_render::set_setting_value(&mut s, &r.id, config, &text("/a.ocio")).unwrap();
    assert_eq!(why(&s), None);
}

#[test]
fn a_file_inside_the_project_moves_with_it() {
    let root = std::env::temp_dir().join(format!("operandi-hints-project-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let project = operandi_core::Project::create(&root.join("Show"), "Show").unwrap();
    let path = |p: &std::path::Path| SettingValue::Text(p.to_string_lossy().into_owned());
    let (inside, outside) = (project.root().join("luts/a.cube"), root.join("b.cube"));
    let mut scene = operandi_core::Scene::default();
    let values = [
        ("lut", path(&inside)),
        ("other", path(&outside)),
        ("name", text("a/b")),
    ];
    let values = values.map(|(k, v)| (k.to_owned(), v)).into();
    // No kit is on: the scene knows its files by itself.
    scene
        .render
        .renderer_settings
        .insert("moon.fast".into(), values);
    let file = project.root().join("scenes/shot.opscene");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    operandi_core::persistence::save(&file, &scene).unwrap();
    let moved = root.join("Moved");
    std::fs::rename(project.root(), &moved).unwrap();
    let back = operandi_core::persistence::load(&moved.join("scenes/shot.opscene")).unwrap();
    let values = &back.render.renderer_settings["moon.fast"];
    assert_eq!(values["lut"], path(&moved.join("luts/a.cube")));
    assert_eq!(values["other"], path(&outside));
    assert_eq!(values["name"], text("a/b"));
    let _ = std::fs::remove_dir_all(&root);
}
