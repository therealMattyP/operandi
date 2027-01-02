//! The test gate scripts report failure when Cargo fails (Astra P1-001).
//!
//! `scripts/test-all.sh` used to pipe Cargo's build output straight into
//! the reader that lists test programs, so a program that failed to
//! compile or link was left out and the script still passed. These tests
//! run the real script with a fake Cargo (`CARGO_BIN`) and check its exit
//! code.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn write_executable(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A fake Cargo whose `--no-run` build lists one test program (a script
/// that exits `test_status`) and then exits `build_status`.
fn run_test_all(build_status: i32, test_status: i32) -> (i32, String) {
    run_test_all_on(build_status, &[("one", test_status)])
}

/// The same with a test program per (crate folder, exit status), all with
/// the same name.
fn run_test_all_on(build_status: i32, crates: &[(&str, i32)]) -> (i32, String) {
    static RUN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "operandi-scripts-gate-{}-{}",
        std::process::id(),
        RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    let mut messages = vec![
        r#"{"reason":"compiler-message","message":{"rendered":"error: linking failed\n"}}"#
            .to_string(),
    ];
    for (name, status) in crates {
        let folder = dir.join(name);
        fs::create_dir_all(&folder).unwrap();
        let exe = folder.join("fake-test");
        write_executable(
            &exe,
            &format!("#!/bin/sh\necho 'test result: ok. 1 passed; 0 failed'\nexit {status}\n"),
        );
        messages.push(format!(
            r#"{{"reason":"compiler-artifact","executable":"{}","profile":{{"test":true}},"target":{{"name":"fake","kind":["test"]}},"manifest_path":"{}"}}"#,
            exe.display(),
            folder.join("Cargo.toml").display()
        ));
    }
    let cargo = dir.join("fake-cargo");
    write_executable(
        &cargo,
        &format!(
            "#!/bin/sh\nprintf '%s\\n' '{}'\nexit {build_status}\n",
            messages.join("' '")
        ),
    );
    let out = Command::new("sh")
        .arg(repo_root().join("scripts/test-all.sh"))
        .env("CARGO_BIN", &cargo)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), text)
}

#[test]
fn test_all_fails_with_cargos_exit_code_when_the_build_fails() {
    // The build listed a program but still failed (one target didn't link).
    let (code, text) = run_test_all(17, 0);
    assert_eq!(code, 17, "{text}");
    assert!(text.contains("cargo exit 17"), "{text}");
    assert!(
        text.contains("linking failed"),
        "compiler messages shown: {text}"
    );
    assert!(!text.contains("tests passed"), "no tests run: {text}");
}

#[test]
fn test_all_fails_when_a_test_program_fails() {
    let (code, text) = run_test_all(0, 1);
    assert_ne!(code, 0, "{text}");
    assert!(text.contains("=== FAILED: fake-test"), "{text}");
}

#[test]
fn test_all_passes_when_everything_passes() {
    let (code, text) = run_test_all(0, 0);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("1 tests passed"), "{text}");
}

/// Two crates' test programs may have the same name (core's and the
/// bridge's are both "all"): each one's result counts.
#[test]
fn test_all_tells_programs_of_the_same_name_apart() {
    let (code, text) = run_test_all_on(0, &[("core", 0), ("bridge", 0)]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("2 tests passed"), "{text}");
    for (failing, statuses) in [("core", [1, 0]), ("bridge", [0, 1])] {
        let crates = [("core", statuses[0]), ("bridge", statuses[1])];
        let (code, text) = run_test_all_on(0, &crates);
        assert_ne!(code, 0, "{text}");
        assert!(
            text.contains(&format!("=== FAILED: fake-test ({failing})")),
            "{text}"
        );
        assert!(text.contains("1 tests passed"), "{text}");
    }
}

/// check-fast.sh's scope for a set of changed paths, from the Cargo lines
/// a fake Cargo was asked to run.
fn check_fast_scope(changed: &str) -> String {
    let dir = std::env::temp_dir().join(format!(
        "operandi-check-fast-{}-{}",
        std::process::id(),
        changed.len()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let cargo = dir.join("fake-cargo");
    write_executable(&cargo, "#!/bin/sh\necho \"cargo $*\"\n");
    let out = Command::new("sh")
        .arg(repo_root().join("scripts/check-fast.sh"))
        .env("CARGO_BIN", &cargo)
        .env("CHECK_FAST_CHANGED", changed)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Astra P10-001: a change to a root fixture tests the whole workspace,
/// since core and MCP tests read them too.
#[test]
fn check_fast_tests_the_workspace_for_fixture_changes() {
    let app = check_fast_scope("crates/operandi-app/src/main.rs");
    assert!(app.contains("clippy --locked -p operandi-app"), "{app}");
    let fixture = check_fast_scope("fixtures/node-materials/noise.json");
    assert!(fixture.contains("--workspace"), "{fixture}");
    let mixed = check_fast_scope("fixtures/a.obj\ncrates/operandi-app/src/main.rs");
    assert!(mixed.contains("--workspace"), "{mixed}");
    let docs = check_fast_scope("docs/PROGRESS.md");
    assert!(docs.contains("fmt was the only check"), "{docs}");
}

/// merge-check.sh's plan in its locked re-run (the run that does the work),
/// given what the first run exported. Uses this checkout and a fake specs
/// folder, and stops before building (OPERANDI_MERGE_CHECK_PLAN).
fn merge_check_locked_plan(vars: &[(&str, &str)]) -> String {
    let dir = std::env::temp_dir().join(format!(
        "operandi-merge-check-plan-{}-{}",
        std::process::id(),
        vars.iter().map(|(_, v)| v.len()).sum::<usize>()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("specifications")).unwrap();
    let mut cmd = Command::new("sh");
    cmd.arg(repo_root().join("scripts/merge-check.sh"))
        .env("OPERANDI_MERGE_CHECK_LOCKED", "1")
        .env("OPERANDI_MERGE_CHECK_DIR", "here")
        .env("OPERANDI_MERGE_CHECK_PLAN", "1")
        .env("OPERANDI_SPECS", &dir)
        .env_remove("OPERANDI_MERGE_CHECK_QUICK")
        .env_remove("OPERANDI_MERGE_CHECK_SCOPE")
        // A merge check runs this test with these set for its own train
        // (OPERANDI_MERGE_CHECK_COMMIT names a branch this checkout may not
        // have), so the inner run must not inherit them.
        .env_remove("OPERANDI_MERGE_CHECK_COMMIT")
        .env_remove("OPERANDI_MERGE_CHECK_TRAIN")
        .env_remove("OPERANDI_MERGE_CHECK_ALL")
        .env_remove("OPERANDI_MERGE_CHECK_FORCE")
        .env_remove("OPERANDI_MERGE_CHECK_MAX");
    for (key, value) in vars {
        cmd.env(key, value);
    }
    let out = cmd.output().unwrap();
    let _ = fs::remove_dir_all(&dir);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{text}");
    text
}

/// The locked re-run must use the quick flag and test scope the first run
/// worked out (they reach it only through the environment), and leave the
/// app's Cycles/USD features out when the app isn't being tested.
#[test]
fn merge_check_locked_run_keeps_the_first_runs_scope() {
    let scoped = merge_check_locked_plan(&[(
        "OPERANDI_MERGE_CHECK_SCOPE",
        "-p operandi-app -p operandi-usd",
    )]);
    assert!(
        scoped.contains("quick=0 scope=-p operandi-app -p operandi-usd "),
        "{scoped}"
    );
    let no_app =
        merge_check_locked_plan(&[("OPERANDI_MERGE_CHECK_SCOPE", "-p operandi-preset-convert")]);
    assert!(
        no_app.contains("scope=-p operandi-preset-convert features=none"),
        "{no_app}"
    );
    let quick = merge_check_locked_plan(&[
        ("OPERANDI_MERGE_CHECK_QUICK", "1"),
        ("OPERANDI_MERGE_CHECK_SCOPE", "-p operandi-app"),
    ]);
    assert!(quick.contains("quick=1 "), "{quick}");
    assert!(quick.contains("features=none"), "{quick}");
    let default = merge_check_locked_plan(&[]);
    assert!(default.contains("quick=0 scope=--workspace "), "{default}");
}

/// linux-check.sh runs a branch's own code on a machine of ours, so it turns
/// down pull request numbers and forks before it goes near the network.
#[test]
fn linux_check_takes_only_branches_of_our_own_repository() {
    for name in [
        "123",
        "#123",
        "pull/123/head",
        "refs/pull/123/head",
        "someone:branch",
    ] {
        let out = Command::new("sh")
            .arg(repo_root().join("scripts/linux-check.sh"))
            .arg(name)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(!out.status.success(), "{name}: {text}");
        assert!(
            text.contains("branch of our own repository"),
            "{name}: {text}"
        );
    }
}

/// The repository is public: a pull request's jobs must run on GitHub's
/// machines, never on a self-hosted one.
#[test]
fn no_pull_request_workflow_uses_our_own_machines() {
    let mut checked = 0;
    for entry in fs::read_dir(repo_root().join(".github/workflows")).unwrap() {
        let path = entry.unwrap().path();
        let code: String = fs::read_to_string(&path)
            .unwrap()
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .map(|line| format!("{line}\n"))
            .collect();
        if code.contains("pull_request") {
            checked += 1;
            assert!(!code.contains("self-hosted"), "{}", path.display());
        }
    }
    assert!(checked > 0, "no pull request workflow found");
}
