use super::*;
use crate::kits::kit_folder;
use std::fs;

const CONTRACT: &str = include_str!("../../../../../fixtures/kit-api/v1/contract.toml");
const WHEEL_PATH: &str = "example-1.0-py3-none-any.whl";

#[test]
fn kit_worker_fixture_installs_from_a_package_and_stays_off() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("fixture");
    fs::create_dir(&source).unwrap();
    fs::write(source.join(MANIFEST_FILE), CONTRACT).unwrap();
    let archive = root.path().join("loom.opkit");
    kit_folder::write_package(&source, &archive).unwrap();
    let kits = root.path().join("Kits");
    assert_eq!(kit_folder::install(&archive, &kits, false).unwrap(), "loom");
    let installed = kit_folder::discover(&kits).pop().unwrap();
    assert_eq!(
        installed.manifest.as_ref().unwrap().kit.api_version,
        MANIFEST_API
    );
    assert!(!kit_folder::KitState::default().is_on(&installed));
    assert!(kit_folder::install(&archive, &kits, false).is_err());
    let broken = CONTRACT.replace("api_version = 4", "api_version = 9");
    fs::write(source.join(MANIFEST_FILE), broken).unwrap();
    assert!(kit_folder::install(&source, &kits, true).is_err());
    assert_eq!(
        fs::read_to_string(kits.join("loom/kit.toml")).unwrap(),
        CONTRACT
    );
    kit_folder::remove(&kits, "loom").unwrap();
    assert!(kit_folder::discover(&kits).is_empty());
}

fn wheel(version_value: &str, extra: Option<(&str, &[u8], Option<u32>)>) -> Vec<u8> {
    let path = format!("example-{version_value}.dist-info");
    let wheel = format!("{path}/WHEEL");
    let metadata = format!("{path}/METADATA");
    let metadata_text = format!("Name: example\nVersion: {version_value}\n");
    let mut entries = vec![
        (wheel.as_str(), b"Tag: py3-none-any\n".as_slice(), None),
        (metadata.as_str(), metadata_text.as_bytes(), None),
        ("example.py", b"value = 1".as_slice(), None),
    ];
    entries.extend(extra);
    crate::interchange::zip::write_with_modes(&entries).unwrap()
}

fn package(data: Vec<u8>, target: &str, checksum: &str) -> Vec<Entry> {
    let manifest = format!("{CONTRACT}\n[runtime]\npython = \"entry.py\"\n");
    let entry = b"def callback(request): return {'kind': 'echo', 'value': request}";
    let entry_checksum = sha256_hex(entry);
    let lock = format!(
        r#"target = "{target}"
python_tag = "cpython-314"
[[file]]
path = "entry.py"
sha256 = "{entry_checksum}"
version = "1.0"
licence = "GPL-3.0-or-later"
[[file]]
path = "{WHEEL_PATH}"
sha256 = "{checksum}"
version = "1.0"
licence = "GPL-3.0-or-later"
"#
    );
    vec![
        (MANIFEST_FILE.into(), manifest.into_bytes(), None),
        (LOCK_FILE.into(), lock.into_bytes(), None),
        ("entry.py".into(), entry.to_vec(), None),
        (WHEEL_PATH.into(), data, None),
    ]
}

#[test]
fn kit_worker_lock_checks_target_and_hashes_before_staging_private_dependencies() {
    let bytes = wheel("1.0", None);
    let sum = sha256_hex(&bytes);
    let package_for =
        |target, checksum| WorkerPackage::from_files(package(bytes.clone(), target, checksum));
    let target = this_platform();
    let package = package_for(&target, &sum).unwrap();
    let a = package.stage().unwrap();
    let b = package.stage().unwrap();
    assert_ne!(a.directory(), b.directory());
    assert_eq!(
        fs::read(a.directory().join("deps/example.py")).unwrap(),
        b"value = 1"
    );
    assert_eq!(
        package.dependencies().collect::<Vec<_>>(),
        [("example", None)]
    );
    assert!(
        package_for("wrong-target", &sum)
            .err()
            .unwrap()
            .contains("needs target")
    );
    assert!(
        package_for(&target, "incorrect")
            .err()
            .unwrap()
            .contains("checksum")
    );
}

#[test]
fn kit_worker_wheel_rejects_links_and_python_path_hooks() {
    for entry in [
        ("linked", b"a".as_slice(), Some(0o120777)),
        ("../outside.py", b"a".as_slice(), None),
        ("auto.pth", b"a".as_slice(), None),
    ] {
        let data = wheel("1.0", Some(entry));
        let sum = sha256_hex(&data);
        assert!(WorkerPackage::from_files(package(data, &this_platform(), &sum)).is_err());
    }
}

#[cfg(unix)]
#[test]
fn kit_worker_refuses_folder_symlinks_even_to_regular_files() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join(MANIFEST_FILE), CONTRACT).unwrap();
    std::os::unix::fs::symlink(MANIFEST_FILE, root.path().join("link")).unwrap();
    assert!(
        WorkerPackage::read(root.path())
            .err()
            .unwrap()
            .contains("not a regular file")
    );
}

/// A Python worker package whose manifest ends with `items`.
fn item_package(items: &str) -> Vec<Entry> {
    let manifest = format!("{CONTRACT}\n[runtime]\npython = \"entry.py\"\n\n{items}");
    let entry = b"def draw_shape(arguments): return []";
    let lock = format!(
        r#"target = "{}"
python_tag = "cpython-314"
[[file]]
path = "entry.py"
sha256 = "{}"
version = "1.0"
licence = "GPL-3.0-or-later"
"#,
        this_platform(),
        sha256_hex(entry)
    );
    vec![
        (MANIFEST_FILE.into(), manifest.into_bytes(), None),
        (LOCK_FILE.into(), lock.into_bytes(), None),
        ("entry.py".into(), entry.to_vec(), None),
    ]
}

const DRAWN_ITEM: &str = r#"[[item]]
name = "shape"
label = "Shape"
size = [1, 1, 1]
draw = "draw_shape"
draw_time = true

  [[item.field]]
  key = "radius"
  label = "Radius"
  kind = "distance"
  default = 0.5
"#;

#[test]
fn api4_items_may_name_a_drawing_callback() {
    let package = WorkerPackage::from_files(item_package(DRAWN_ITEM)).unwrap();
    let [item] = package.items() else {
        panic!("one item kind");
    };
    assert_eq!(item.draw.as_deref(), Some("draw_shape"));
    assert!(item.draw_time);
    assert_eq!(item.fields.len(), 1);
    // The old loaders see none of it: the summary manifest stays empty.
    assert!(package.manifest.items.is_empty());
}

#[test]
fn api4_item_drawings_are_checked_before_anything_runs() {
    let refused = |items: &str| {
        WorkerPackage::from_files(item_package(items))
            .err()
            .expect("refused")
    };
    assert!(refused(&DRAWN_ITEM.replace("draw_shape\"", "draw shape\"")).contains("callback"));
    assert!(
        refused(&DRAWN_ITEM.replace("draw = \"draw_shape\"\n", "")).contains("draw_time needs")
    );
    let inputs = DRAWN_ITEM
        .replace("draw = \"draw_shape\"\n", "")
        .replace("draw_time = true", "draw_inputs = [\"children\"]");
    assert!(
        refused(&inputs).contains("draw_inputs need"),
        "{}",
        refused(&inputs)
    );
    // The API 3 checks apply too.
    assert!(
        refused(&DRAWN_ITEM.replace("name = \"shape\"", "name = \"Shape\"")).contains("Item kind")
    );
    // No worker, no drawing: the echo fixture has no runtime.
    let echo = vec![(
        MANIFEST_FILE.into(),
        format!("{CONTRACT}\n{DRAWN_ITEM}").into_bytes(),
        None,
    )];
    assert!(
        WorkerPackage::from_files(echo)
            .err()
            .unwrap()
            .contains("Python worker")
    );
}

/// An API 4 manifest with every table it shares with API 1-3.
const ONE_FILE: &str = r#"
[kit]
id = "one_file"
name = "One File"
version = "1.0.0"
api_version = 4
licence = "MIT"

[permissions]
folders = ["{cache}/one_file"]

[[command]]
name = "one_file.pair"
help = "Adds two meshes."
run = ["mesh.new name:A", "mesh.new name:B"]

[[menu]]
path = "One File/Add Pair"
command = "one_file.pair"

[[panel]]
id = "main"
label = "One File"
[[panel.button]]
label = "Add Pair"
command = "one_file.pair"

[[view]]
id = "frame"
label = "One File Frame"
image = "{cache}/one_file/frame.png"

[[material]]
name = "paint"
label = "Paint"

[[setting]]
key = "quality"
label = "Quality"
kind = "count"

[[importer]]
label = "One files"
extensions = ["onefile"]
output = "glb"
[importer.helper]
any = "bin/helper"

[[renderer]]
name = "sketch"
label = "Sketch"
[renderer.helper]
any = "bin/helper"
"#;

fn one_file(manifest: &str) -> Vec<Entry> {
    vec![
        (MANIFEST_FILE.into(), manifest.as_bytes().to_vec(), None),
        ("bin/helper".into(), b"#!/bin/sh\n".to_vec(), None),
    ]
}

fn refused(manifest: &str) -> String {
    WorkerPackage::from_files(one_file(manifest)).err().unwrap()
}

#[test]
fn one_kit_file_holds_every_part_and_needs_no_worker_for_them() {
    let package = WorkerPackage::from_files(one_file(ONE_FILE)).unwrap();
    assert_eq!(package.entry, EntryPoint::None);
    let m = &package.manifest;
    assert_eq!((m.kit.id.as_str(), m.kit.api_version), ("one_file", 4));
    let counts = [
        m.commands.len(),
        m.menus.len(),
        m.panels.len(),
        m.views.len(),
        m.materials.len(),
        m.settings.len(),
        m.importers.len(),
        m.renderers.len(),
        m.permissions.folders.len(),
    ];
    assert_eq!(counts, [1; 9]);
}

#[test]
fn api_4_parts_are_checked_as_api_3_checks_them() {
    // The same mistake gives the same words in both.
    for (from, to) in [
        ("path = \"One File/Add Pair\"", "path = \"File/Add Pair\""),
        ("command = \"one_file.pair\"", "command = \"one_file.pear\""),
        ("extensions = [\"onefile\"]", "extensions = [\"obj\"]"),
        ("label = \"Paint\"", "label = \"Paint\"\ncolour = 1"),
        ("run = [", "runs = ["),
    ] {
        let wrong = ONE_FILE.replacen(from, to, 1);
        let api3 = wrong.replace("api_version = 4", "api_version = 3");
        assert_eq!(refused(&wrong), KitManifest::parse(&api3).unwrap_err());
    }
}

#[test]
fn api_4_refuses_a_python_part_and_the_widgets_own_panel_id() {
    let python = format!("{ONE_FILE}\n[python]\n");
    assert!(refused(&python).contains("[runtime]"));
    let widget = ONE_FILE.replace("id = \"main\"", "id = \"profile\"")
        + "\n[interaction]\nwidget = \"Loom\"\n";
    let mut files = one_file(&widget);
    files.truncate(1);
    let error = WorkerPackage::from_files(files).err().unwrap();
    assert!(error.contains("widget's own panel"), "{error}");
}

#[test]
fn a_part_that_needs_a_worker_still_asks_for_a_runtime() {
    let tool = format!("{ONE_FILE}\n[interaction]\ntool = \"Pull\"\n");
    assert!(refused(&tool).contains("must contain only kit.toml"));
}

#[test]
fn an_api_4_kit_is_on_only_while_its_files_are_approved() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source");
    write_files(&source, &one_file(ONE_FILE)).unwrap();
    let kits = root.path().join("Kits");
    kit_folder::install(&source, &kits, false).unwrap();
    let found = kit_folder::discover(&kits);
    // A line in kits.toml, which older kits are turned on by, isn't approval.
    let mut state = kit_folder::KitState::default();
    state.enabled.insert("one_file".into());
    assert!(!state.is_on(&found[0]));
    assert!(crate::kit_import::load(&found, &state).importers.is_empty());
    // Nor is an approval, until the installed files were compared with it.
    state.approved.insert("one_file".into(), "digest".into());
    assert!(!state.is_on(&found[0]));
    state.checked.insert("one_file".into());
    assert_eq!(crate::kit_import::load(&found, &state).importers.len(), 1);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let helper = kits.join("one_file/bin/helper");
        assert!(fs::metadata(helper).unwrap().permissions().mode() & 0o100 != 0);
    }
}

#[test]
fn an_approval_is_for_the_files_it_was_given_for() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("kits.toml");
    let mut state = kit_folder::KitState::default();
    state.developing.insert("loom".into());
    assert!(!state.allows("loom", "a"), "developing isn't approval");
    state.developing.clear();
    state.approved.insert("loom".into(), "a".into());
    state.write(&path).unwrap();
    let mut state = kit_folder::KitState::read(&path);
    assert!(state.allows("loom", "a") && !state.allows("loom", "b"));
    state.developing.insert("loom".into());
    assert!(state.allows("loom", "b"));
    state.forget("loom");
    assert_eq!(state, kit_folder::KitState::default());
}

const CALLBACK: &str = r#"
[kit]
id = "cb_kit"
name = "Callbacks"
version = "1.0.0"
api_version = 4
licence = "MIT"

[runtime]
python = "entry.py"

[[command]]
name = "cb_kit.go"
help = "Goes."
callback = "go"
"#;

fn with_program(manifest: &str) -> Result<WorkerPackage> {
    let entry = b"def go(): pass";
    let lock = format!(
        "target = {:?}\npython_tag = \"cpython-314\"\n[[file]]\npath = \"entry.py\"\nsha256 = {:?}\nversion = \"1\"\nlicence = \"MIT\"\n",
        this_platform(),
        sha256_hex(entry)
    );
    WorkerPackage::from_files(vec![
        (MANIFEST_FILE.into(), manifest.as_bytes().to_vec(), None),
        (LOCK_FILE.into(), lock.into_bytes(), None),
        ("entry.py".into(), entry.to_vec(), None),
    ])
}

#[test]
fn a_callback_command_is_checked_before_anything_runs() {
    let package = with_program(CALLBACK).unwrap();
    let command = &package.manifest.commands[0];
    assert_eq!(command.effect(), crate::kit_commands::Effect::Edit);
    assert_eq!(command.label(), "cb_kit.go");

    let more = |line: &str| format!("{CALLBACK}{line}\n");
    let two_lines =
        "[[command]]\nname = \"cb_kit.two\"\nhelp = \"Two.\"\nrun = [\"cb_kit.go\", \"mesh.new\"]";
    for (manifest, says) in [
        (more("run = [\"mesh.new\"]"), "run or callback, not both"),
        (more("undo = false"), "with effect, not undo"),
        (more("label = \" \""), "one line of text"),
        (more("effect = \"magic\""), "magic"),
        (more(two_lines), "can only be the one line"),
        (
            CALLBACK.replace("\"go\"", "\"a.b\""),
            "must name a function",
        ),
    ] {
        let e = with_program(&manifest).err().unwrap();
        assert!(e.contains(says), "{says}: {e}");
    }
    // Without a Python program there is no function to run.
    let bare = CALLBACK.replace("[runtime]\npython = \"entry.py\"\n", "");
    let files = vec![(MANIFEST_FILE.into(), bare.into_bytes(), None)];
    let e = WorkerPackage::from_files(files).err().unwrap();
    assert!(e.contains("needs a Python [runtime]"), "{e}");
}
