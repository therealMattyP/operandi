//! Reference-style kits (kits phase 2, step 2; docs/KITS.md
//! "Reference-style kits"): reading index.cfg, its conditions and imports,
//! classifying the parts, and the port report. The kits here are written
//! by hand (`fixtures/kits/reference_demo` and the small ones below);
//! nothing in them runs.
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_reference::{self, KitFiles, PortReport, Status};
use std::path::{Path, PathBuf};

fn demo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kits/reference_demo")
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-refkit-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A kit made of (path, text) files.
fn kit(files: &[(&str, &str)]) -> KitFiles {
    KitFiles::from_list(
        files
            .iter()
            .map(|(p, t)| (p.to_string(), t.as_bytes().to_vec()))
            .collect(),
    )
}

fn index(attrs: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<configuration kit=\"Tiny\" {attrs}>\n{body}\n</configuration>\n"
    )
}

fn read_on(files: &KitFiles, os: &str) -> Result<PortReport, String> {
    kit_reference::read(files, None, os)
}

#[test]
fn the_demo_kits_report() {
    let report = kit_reference::check(&demo()).unwrap();
    let text = report.text();
    println!("{text}");
    assert!(
        text.starts_with("DemoTools (demotools 1.2), reference-style kit\n"),
        "{text}"
    );
    assert_eq!(report.id, "demotools");
    assert!(report.platform_ok);
    assert_eq!(report.licence, None);
    let row = |kind: &str| {
        report
            .parts
            .iter()
            .find(|p| p.kind == kind)
            .unwrap_or_else(|| panic!("no {kind} row in\n{text}"))
    };
    // index.cfg, the Configs folder's two files, extra.cfg (forms.cfg
    // imported twice, read once).
    let config = row("config");
    assert_eq!(config.status, Status::Works);
    assert_eq!(config.label, "index.cfg, 3 imports");
    assert_eq!(
        config.files,
        [
            "Configs/forms.cfg",
            "Configs/more/keys.cfg",
            "index.cfg",
            "scripts/extra.cfg"
        ]
    );
    assert_eq!(row("Attributes").label, "2 forms (Attributes)");
    assert_eq!(row("Attributes").step, Some(4));
    assert_eq!(row("Attributes").files, ["Configs/forms.cfg:3"]);
    assert_eq!(row("CommandHelp").count, 2);
    assert_eq!(
        row("InputRemapping").label,
        "2 key mappings (InputRemapping)"
    );
    assert_eq!(row("ScriptSystem").step, Some(3));
    assert_eq!(row("UserValues").step, Some(6));
    assert_eq!(row("script").files, ["scripts/demo_script.py"]);
    assert_eq!(row("script").step, Some(5));
    assert_eq!(row("lxserv").files, ["lxserv/demo_cmd.py"]);
    assert_eq!(row("lxserv").step, Some(6));
    assert_eq!(row("other_script").status, Status::Never);
    let compiled = row("compiled");
    assert_eq!(compiled.status, Status::Never);
    assert_eq!(compiled.count, 2, "the .lx file and the Extensions64 atom");
    assert_eq!(compiled.files, ["Configs/more/keys.cfg:15", "bin/demo.lx"]);
    // Forms are Sheets; key mappings Regions; mouse words (Event) apart.
    assert_eq!(row("Attributes").count, 2);
    assert_eq!(row("InputRemapping").count, 2);
    let mouse = row("InputRemapping.Event");
    assert_eq!(mouse.label, "1 mouse mappings (InputRemapping)");
    assert_eq!(mouse.status, Status::NotYet);
    assert_eq!(row("UIElements").label, "1 icons (UIElements)");
    assert_eq!(row("UIElements.Image").label, "1 images (UIElements)");
    // `ref` embeds a view; `sub` and `div` don't count.
    let views = row("Attributes.view");
    assert_eq!(views.count, 1);
    assert_eq!(views.files, ["Configs/forms.cfg:15"]);
    let mystery = row("Mystery");
    assert_eq!(mystery.status, Status::NotYet);
    assert_eq!(mystery.label, "1 Mystery entries");
    // Notes: the version test, the import outside the folder.
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("version test and=\"ver]900\" taken as true")),
        "{:?}",
        report.notes
    );
    assert!(
        report
            .notes
            .iter()
            .any(|n| n == "index.cfg:7: import ../outside.cfg is outside the kit folder (refused)"),
        "{:?}",
        report.notes
    );
    // Commands: forms, key mappings and lx.eval literals.
    let unknown: Vec<(&str, usize, &str)> = report
        .unknown
        .iter()
        .map(|u| (u.name.as_str(), u.count, u.first_seen.as_str()))
        .collect();
    assert_eq!(
        unknown,
        [
            ("demo.missing", 4, "Configs/forms.cfg:7"),
            ("@nowhere.py", 1, "Configs/forms.cfg:9"),
            ("demo.ask", 1, "scripts/demo_script.py:6"),
            ("demo.unknownThing", 1, "scripts/demo_script.py:5"),
            // A tool in Operandi, not a registry command.
            ("poly.bevel", 1, "scripts/demo_script.py:4"),
        ]
    );
    assert!(
        report.known.contains(&"poly.flip".to_owned()),
        "{:?}",
        report.known
    );
    assert!(report.known.contains(&"@demo_script.py".to_owned()));
    // `!!` and `+` go before the first word; `?+` after it doesn't matter.
    for known in ["tool.set", "tool.doApply", "poly.flip"] {
        assert!(
            report.known.contains(&known.to_owned()),
            "{known}: {:?}",
            report.known
        );
    }
    // tool.set ids: prim.cube is a tool, demo.noSuchTool isn't.
    let tools: Vec<(&str, usize, &str)> = report
        .unknown_tools
        .iter()
        .map(|u| (u.name.as_str(), u.count, u.first_seen.as_str()))
        .collect();
    assert_eq!(tools, [("demo.noSuchTool", 1, "Configs/forms.cfg:12")]);
    assert!(
        text.contains("  Tools: 1 unknown:\n    demo.noSuchTool (1, Configs/forms.cfg:12)"),
        "{text}"
    );
    assert!(text.contains(&format!(
        "Commands: {} used, {} known, 5 unknown:",
        report.known.len() + 5,
        report.known.len()
    )));
    assert!(
        text.contains("    demo.missing (4, Configs/forms.cfg:7)"),
        "{text}"
    );
    assert!(text.contains("step 4"), "{text}");
    assert!(text.contains("rewrite as a helper or in Python"), "{text}");
    // The same report every time.
    assert_eq!(kit_reference::check(&demo()).unwrap(), report);
    assert_eq!(kit_reference::check(&demo()).unwrap().text(), text);
}

#[test]
fn the_report_as_json() {
    let report = kit_reference::check(&demo()).unwrap();
    let json = report.json();
    assert_eq!(json["kit"], "demotools");
    assert_eq!(json["name"], "DemoTools");
    assert_eq!(json["version"], "1.2");
    assert_eq!(json["platform_ok"], true);
    let parts = json["parts"].as_array().unwrap();
    assert_eq!(parts[0]["kind"], "config");
    assert_eq!(parts[0]["status"], "works");
    let forms = parts.iter().find(|p| p["kind"] == "Attributes").unwrap();
    assert_eq!(forms["status"], "not yet");
    assert_eq!(forms["step"], 4);
    assert_eq!(forms["count"], 2);
    assert_eq!(
        json["commands"]["unknown_tools"][0]["name"],
        "demo.noSuchTool"
    );
    let unknown = &json["commands"]["unknown"][0];
    assert_eq!(unknown["name"], "demo.missing");
    assert_eq!(unknown["count"], 4);
    assert_eq!(unknown["first_seen"], "Configs/forms.cfg:7");
    // Through the command (what the MCP bridge's command_run answers).
    let mut args = serde_json::Map::new();
    args.insert("path".into(), demo().display().to_string().into());
    args.insert("format".into(), "json".into());
    let e = operandi_core::Editor::default();
    let answer = operandi_core::command_exec::answer(&e, "operandi.kit.check", &args)
        .unwrap()
        .unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(parsed, json);
    args.remove("format");
    let text = operandi_core::command_exec::answer(&e, "operandi.kit.check", &args)
        .unwrap()
        .unwrap();
    assert_eq!(text, report.text());
    // Typed, as the command line runs it.
    let mut e = operandi_core::Editor::default();
    let typed = operandi_core::command_line::run_line(
        &mut e,
        &format!("operandi.kit.check path:{{{}}}", demo().display()),
    )
    .unwrap()
    .unwrap();
    assert_eq!(typed.as_deref(), Some(report.text().as_str()));
}

#[test]
fn load_conditions_go_left_to_right() {
    let cases = [
        // (conditions, mac, windows, linux)
        ("", true, true, true),
        ("and=\"mac\"", true, false, false),
        ("and=\"osx\" or=\"nt\"", true, true, false),
        ("and=\"!win\"", true, false, true),
        ("and=\"unix\"", false, false, true),
        ("and=\"win\" or=\"mac\"", true, true, false),
        // No grouping: (true or mac) and win.
        ("or=\"mac\" and=\"win\"", false, true, false),
        (
            "and=\"app64\" and=\"!x86\" and=\"!app32\"",
            true,
            true,
            true,
        ),
        ("and=\"app32\"", false, false, false),
        ("and=\"rel=12\" and=\"major=3\"", true, true, true),
    ];
    for (attrs, mac, win, linux) in cases {
        let files = kit(&[("index.cfg", &index(attrs, ""))]);
        for (os, want) in [("macos", mac), ("windows", win), ("linux", linux)] {
            let report = read_on(&files, os).unwrap_or_else(|e| panic!("{attrs}: {e}"));
            assert_eq!(report.platform_ok, want, "{attrs} on {os}");
        }
    }
    let files = kit(&[("index.cfg", &index("and=\"rel=12\"", ""))]);
    let notes = read_on(&files, "macos").unwrap().notes;
    assert_eq!(
        notes,
        ["index.cfg: version test and=\"rel=12\" taken as true"]
    );
}

#[test]
fn imports_read_files_and_folders_once_and_stay_inside() {
    let files = kit(&[
        (
            "index.cfg",
            &index(
                "",
                "<import>a/one.cfg</import>\n<import>kit_tiny:b</import>\n<import>kit_Other:x.cfg</import>\n<import>/etc/x.cfg</import>\n<import>a/../../up.cfg</import>\n<import>missing.cfg</import>",
            ),
        ),
        (
            "a/one.cfg",
            "<configuration><import>two.cfg</import><import>../index.cfg</import><atom type=\"Mystery\"/></configuration>",
        ),
        (
            "a/two.cfg",
            "<configuration><import>one.cfg</import></configuration>",
        ),
        ("b/z.cfg", "<configuration/>"),
        ("b/deep/a.cfg", "<configuration/>"),
        ("b/notes.txt", "not a config"),
    ]);
    let report = read_on(&files, "macos").unwrap();
    assert_eq!(
        report.parts[0].files,
        [
            "a/one.cfg",
            "a/two.cfg",
            "b/deep/a.cfg",
            "b/z.cfg",
            "index.cfg"
        ]
    );
    assert_eq!(report.parts[0].label, "index.cfg, 4 imports");
    let refused: Vec<&str> = report.notes.iter().map(String::as_str).collect();
    assert_eq!(
        refused,
        [
            "index.cfg:5: import kit_Other:x.cfg is outside the kit folder (refused)",
            "index.cfg:6: import /etc/x.cfg is outside the kit folder (refused)",
            "index.cfg:7: import a/../../up.cfg is outside the kit folder (refused)",
            "index.cfg:8: import missing.cfg not found",
        ]
    );
}

#[test]
fn a_file_that_cant_be_read_is_a_note_and_the_rest_is_checked() {
    let body = "<import>c/comment.cfg</import><import>c/open.cfg</import>\
                <import>c/good.cfg</import><import>c/comment.cfg</import>";
    let files = kit(&[
        ("index.cfg", &index("", body)),
        // Strict XML refuses "--" inside a comment.
        (
            "c/comment.cfg",
            "<configuration>\n<!-- one -- two -->\n</configuration>\n",
        ),
        (
            "c/open.cfg",
            "<configuration>\n  <atom type=\"A\">\n  <atom type=\"B\"></atom>\n</configuration>\n",
        ),
        (
            "c/good.cfg",
            "<configuration><atom type=\"Good\"><x/></atom></configuration>",
        ),
    ]);
    let report = read_on(&files, "macos").unwrap();
    assert_eq!(report.notes.len(), 2, "{:?}", report.notes);
    assert!(
        report.notes[0].starts_with("c/comment.cfg:2: ") && report.notes[0].contains("--"),
        "{:?}",
        report.notes
    );
    assert!(
        report.notes[1].starts_with("c/open.cfg:4: "),
        "{:?}",
        report.notes
    );
    assert_eq!(report.parts[0].files, ["c/good.cfg", "index.cfg"]);
    assert!(report.parts.iter().any(|p| p.kind == "Good"));
}

#[test]
fn broken_xml_names_the_file_and_line() {
    let files = kit(&[(
        "index.cfg",
        "<configuration kit=\"Tiny\">\n<atom type=\"A\">\n",
    )]);
    let e = read_on(&files, "macos").unwrap_err();
    assert!(e.starts_with("index.cfg:"), "{e}");
    let files = kit(&[("index.cfg", "<configuration version=\"1\"/>")]);
    assert!(
        read_on(&files, "macos")
            .unwrap_err()
            .contains("needs a kit attribute")
    );
    let files = kit(&[("index.cfg", "<configuration kit=\"Poly\"/>")]);
    assert!(
        read_on(&files, "macos")
            .unwrap_err()
            .contains("own command namespaces")
    );
}

#[test]
fn a_reference_style_kit_installs_lists_and_turns_on() {
    let root = temp_dir("install");
    let kits = root.join("Kits");
    // Any folder name: its id comes from index.cfg.
    let id = kit_folder::install(&demo(), &kits, false).unwrap();
    assert_eq!(id, "demotools");
    assert!(kits.join("demotools/index.cfg").is_file());
    let found = kit_folder::discover(&kits);
    assert_eq!(found.len(), 1);
    let m = found[0].manifest.as_ref().unwrap();
    assert_eq!(m.kit.name, "DemoTools");
    assert_eq!(m.kit.licence, "not stated");
    let report = found[0].reference.as_ref().unwrap();
    assert_eq!(
        report.summary(),
        "reference-style kit: 1 parts work, 12 not yet, 2 never (run operandi.kit.check)"
    );
    // On: it adds nothing.
    let state = KitState {
        enabled: ["demotools".to_owned()].into(),
        ..Default::default()
    };
    assert!(
        operandi_core::kit_import::load(&found, &state)
            .importers
            .is_empty()
    );
    assert!(
        operandi_core::kit_commands::load(&found, &state)
            .commands
            .is_empty()
    );

    // A folder renamed by hand still loads; broken XML can't load.
    std::fs::rename(kits.join("demotools"), kits.join("Some Folder")).unwrap();
    std::fs::create_dir_all(kits.join("broken")).unwrap();
    std::fs::write(
        kits.join("broken/index.cfg"),
        "<configuration kit=\"Broken\">\n<atom>\n</configuration>\n",
    )
    .unwrap();
    let found = kit_folder::discover(&kits);
    let broken = found.iter().find(|k| k.id() == "broken").unwrap();
    let e = broken.manifest.as_ref().unwrap_err();
    assert!(e.starts_with("index.cfg:3: "), "{e}");
    assert!(found.iter().any(|k| k.id() == "demotools"));
}

#[test]
fn a_kit_with_both_files_takes_its_id_from_kit_toml() {
    let root = temp_dir("both");
    let dir = root.join("Kits/both_kit");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("kit.toml"),
        "[kit]\nid = \"both_kit\"\nname = \"Both Kit\"\nversion = \"2.0\"\napi_version = 2\nlicence = \"MIT\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("index.cfg"),
        "<configuration kit=\"BothThings\" and=\"app32\"><atom type=\"Attributes\"><hash key=\"a\"/></atom></configuration>",
    )
    .unwrap();
    let found = kit_folder::discover(&root.join("Kits"));
    assert_eq!(found[0].id(), "both_kit");
    let report = found[0].reference.as_ref().unwrap();
    assert_eq!(report.name, "Both Kit");
    assert_eq!(report.licence.as_deref(), Some("MIT"));
    assert!(!report.platform_ok, "app32 is false here");
    let text = report.text();
    assert!(
        text.starts_with("Both Kit (both_kit 2.0), reference-style kit\n  not for this platform"),
        "{text}"
    );
    // An Operandi kit without index.cfg isn't one to check.
    std::fs::remove_file(dir.join("index.cfg")).unwrap();
    let e = kit_reference::check(&dir).unwrap_err();
    assert!(e.contains("is an Operandi kit (both_kit)"), "{e}");
}
