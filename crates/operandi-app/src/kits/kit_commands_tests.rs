//! `operandi.kit.*` from the command line: install, turn on, import, turn
//! off (docs/KITS.md).
use crate::*;
use std::path::{Path, PathBuf};

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-kitcmd-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_kit(dir: &Path) {
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::write(
        dir.join("kit.toml"),
        "[kit]\nid = \"cmd_test\"\nname = \"Command Test\"\nversion = \"0.2.0\"\napi_version = 1\nlicence = \"GPL-3.0-or-later\"\n\n[[importer]]\nlabel = \"Command test files\"\nextensions = [\"cmdt\"]\noutput = \"ply\"\n\n[importer.helper]\nany = \"bin/helper\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("bin/helper"),
        "#!/bin/sh\ncat > \"$3\" <<'END'\nply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\nEND\n",
    )
    .unwrap();
}

#[test]
fn a_kit_installs_off_turns_on_imports_and_turns_off() {
    // Reading kits replaces the process-wide kit tables (renderers,
    // item and material kinds) other tests set and read: take turns.
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = temp("flow");
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    write_kit(&root.join("cmd_test"));
    let mut a = Operandi::empty_at(data.clone());
    let input = root.join("part.cmdt");
    std::fs::write(&input, "x").unwrap();

    a.execute("operandi.kit.list");
    assert!(a.status.contains("No kits installed"), "{}", a.status);

    a.execute(&format!(
        "operandi.kit.install path:\"{}\"",
        root.join("cmd_test").display()
    ));
    assert!(
        a.status.contains("Installed kit cmd_test, off"),
        "{}",
        a.status
    );
    assert!(data.join("Kits/cmd_test/kit.toml").is_file());
    assert!(
        !operandi_core::interchange::is_importable(&input),
        "off until turned on"
    );

    a.execute("operandi.kit.list");
    assert!(
        a.status.contains("cmd_test 0.2.0 (off, imports .cmdt)"),
        "{}",
        a.status
    );

    a.execute("operandi.kit.enable id:nope");
    assert!(a.status.contains("No kit nope"), "{}", a.status);
    a.execute("operandi.kit.enable id:cmd_test");
    assert!(
        a.status.contains("File > Import reads .cmdt"),
        "{}",
        a.status
    );
    assert!(operandi_core::interchange::is_importable(&input));
    #[cfg(unix)]
    {
        let imported = operandi_core::interchange::import(&input).unwrap();
        assert_eq!(imported.scene.items.len(), 1);
    }

    // The choice is kept: a new start reads it back.
    let mut b = Operandi::empty_at(data.clone());
    b.load_kits();
    assert!(operandi_core::interchange::is_importable(&input));

    b.execute("operandi.kit.disable id:cmd_test");
    assert!(b.status.contains("Kit cmd_test is off"), "{}", b.status);
    assert!(!operandi_core::interchange::is_importable(&input));
    b.execute("operandi.kit.disable id:cmd_test");
    assert!(b.status.contains("already off"), "{}", b.status);
}

#[test]
fn a_python_kit_starts_when_on_and_its_commands_queue_jobs() {
    // Reading kits replaces the process-wide kit tables (renderers,
    // item and material kinds) other tests set and read: take turns.
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    use operandi_python::kit_jobs;
    let root = temp("python");
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let kit = root.join("py_toy");
    std::fs::create_dir_all(kit.join("python/py_toy")).unwrap();
    std::fs::write(
        kit.join("python/py_toy/__init__.py"),
        "def go(speed='1'):\n    pass\n",
    )
    .unwrap();
    std::fs::write(
        kit.join("kit.toml"),
        "[kit]\nid = \"py_toy\"\nname = \"Py Toy\"\nversion = \"0.1.0\"\napi_version = 2\nlicence = \"MIT\"\n\n[python]\n\n[permissions]\nnetwork = [\"localhost:8980\"]\n\n[[python.command]]\nname = \"go\"\nlabel = \"Go\"\nargs = [\"speed\"]\n",
    )
    .unwrap();
    let mut a = Operandi::empty_at(data.clone());
    a.execute(&format!("operandi.kit.install path:\"{}\"", kit.display()));
    a.execute("operandi.kit.list");
    assert!(
        a.status
            .contains("py_toy 0.1.0 (off, Python, commands py_toy.go, connects to localhost:8980)"),
        "{}",
        a.status
    );
    // Off: not a command yet.
    a.execute("py_toy.go");
    assert!(a.status.starts_with("Unknown command"), "{}", a.status);

    // A queue of this test's own: other tests drawing frames take jobs
    // from the shared one (python_next_kit_job).
    kit_jobs::own_queue_on_this_thread();
    a.execute("operandi.kit.enable id:py_toy");
    assert!(
        a.status
            .contains("commands py_toy.go. It connects to localhost:8980"),
        "{}",
        a.status
    );
    let mut queued = Vec::new();
    let take = |queued: &mut Vec<kit_jobs::KitJob>| {
        while let Some(j) = kit_jobs::next() {
            if j.kit == "py_toy" {
                queued.push(j);
            }
        }
    };
    take(&mut queued);
    assert!(
        queued.iter().any(|j| j.label == "Start Py Toy"),
        "{queued:?}"
    );

    a.execute("py_toy.go speed:3");
    assert_eq!(a.status, "Py Toy Go…");
    a.execute("py_toy.go fast:3");
    assert!(a.status.contains("takes speed, not fast"), "{}", a.status);
    a.execute("py_toy.jump");
    assert!(a.status.contains("has no command jump"), "{}", a.status);
    queued.clear();
    take(&mut queued);
    assert_eq!(queued.len(), 1, "{queued:?}");
    assert!(
        queued[0]
            .code
            .contains(r#"_kit_command("py_toy", "go", "{\"speed\":\"3\"}")"#),
        "{}",
        queued[0].code
    );

    // What the kit served (operandi.serve_volume) goes when it is off.
    let served = root.join("served.vdb");
    let tiny = operandi_core::volume_memory::DenseVolume {
        dims: [1, 1, 1],
        origin: glam::DVec3::ZERO,
        voxel_size: 1.0,
        grids: vec![("density".into(), vec![1.0])],
        cutoff: 0.0,
    };
    operandi_core::volume_memory::serve_dense("py_toy", served.clone(), tiny);
    a.execute("operandi.kit.disable id:py_toy");
    assert!(operandi_core::volume_memory::served_by("py_toy").is_empty());
    assert!(!operandi_core::volume_memory::state(&served).0);
    queued.clear();
    take(&mut queued);
    assert!(
        queued.iter().any(|j| j.label == "Stop Py Toy"),
        "{queued:?}"
    );
    a.execute("py_toy.go");
    assert!(a.status.starts_with("Unknown command"), "{}", a.status);
}

/// `answers = true` is something a kit asks for: only then does a script
/// call the command in place, and the same kit's other commands still wait
/// for the script to end.
#[test]
fn only_a_command_that_says_it_answers_is_called_in_place() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    use operandi_python::kit_jobs;
    let root = temp("answers");
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let kit = root.join("ask_toy");
    std::fs::create_dir_all(kit.join("python/ask_toy")).unwrap();
    std::fs::write(kit.join("python/ask_toy/__init__.py"), "").unwrap();
    std::fs::write(
        kit.join("kit.toml"),
        "[kit]\nid = \"ask_toy\"\nname = \"Ask Toy\"\nversion = \"0.1.0\"\napi_version = 2\nlicence = \"MIT\"\n\n[python]\n\n[[python.command]]\nname = \"count\"\nlabel = \"Count\"\nargs = [\"kind\"]\nanswers = true\n\n[[python.command]]\nname = \"go\"\nlabel = \"Go\"\n",
    )
    .unwrap();
    let mut a = Operandi::empty_at(data);
    kit_jobs::own_queue_on_this_thread();
    a.execute(&format!("operandi.kit.install path:\"{}\"", kit.display()));
    assert!(a.kit_call("ask_toy.count").is_none(), "off");
    a.execute("operandi.kit.enable id:ask_toy");
    let call = a.kit_call("ask_toy.count kind:mesh").unwrap().unwrap();
    assert_eq!(
        (call.kit.as_str(), call.command.as_str()),
        ("ask_toy", "count")
    );
    assert_eq!(call.args["kind"], "mesh");
    let refused = a.kit_call("ask_toy.count size:1").unwrap().unwrap_err();
    assert!(refused.contains("takes kind, not size"), "{refused}");
    assert!(a.kit_call("ask_toy.go").is_none());
    assert!(a.kit_call("operandi.selection.query").is_none());

    // Typed, both queue a job; only the one that answers keeps its value.
    while kit_jobs::next().is_some() {}
    a.execute("ask_toy.count");
    a.execute("ask_toy.go");
    let codes: Vec<String> = std::iter::from_fn(kit_jobs::next).map(|j| j.code).collect();
    assert!(codes[0].contains("_kit_command_answer("), "{codes:?}");
    assert!(codes[1].contains("_kit_command("), "{codes:?}");
    a.execute("operandi.kit.disable id:ask_toy");
}

#[test]
fn installing_a_new_version_replaces_the_kits_mesh_operations() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    use operandi_core::meshop_types::op_def;
    use operandi_python::kit_jobs;
    let root = temp("meshop-update");
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let kit = root.join("lift_toy");
    std::fs::create_dir_all(kit.join("python/lift_toy")).unwrap();
    std::fs::write(kit.join("python/lift_toy/__init__.py"), "").unwrap();
    let write = |version: &str, fields: &[&str]| {
        let mut text = format!(
            "[kit]\nid = \"lift_toy\"\nname = \"Lift Toy\"\nversion = \"{version}\"\napi_version = 2\nlicence = \"MIT\"\n\n[python]\n\n[[meshop]]\nname = \"lift\"\nlabel = \"Lift\"\n"
        );
        for key in fields {
            text += &format!(
                "\n[[meshop.field]]\nkey = \"{key}\"\nlabel = \"{key}\"\nkind = \"number\"\n"
            );
        }
        std::fs::write(kit.join("kit.toml"), text).unwrap();
    };
    let keys = || -> Vec<String> {
        let def = op_def("lift_toy.lift.item").unwrap();
        def.fields().iter().map(|f| f.key.to_string()).collect()
    };
    let mut a = Operandi::empty_at(data);
    kit_jobs::own_queue_on_this_thread();
    write("0.1.0", &["height"]);
    a.execute(&format!("operandi.kit.install path:\"{}\"", kit.display()));
    a.execute("operandi.kit.enable id:lift_toy");
    assert_eq!(keys(), ["height"]);

    write("0.2.0", &["height", "strength"]);
    a.execute(&format!(
        "operandi.kit.install path:\"{}\" replace:true",
        kit.display()
    ));
    assert_eq!(a.status, "Kit lift_toy updated");
    assert_eq!(keys(), ["height", "strength"]);
    a.execute("operandi.kit.disable id:lift_toy");
}
