//! Replays modeling workflows written as files (QA plan, provisional): each
//! file is a list of monkey steps, for example an artist-style workflow a
//! local model drafted (D:\Operandi\ollama\workflows\generate.py, outside
//! the repository). The model never runs here: a workflow is a plain file,
//! so its replay is the same every time.
//!
//! `OPERANDI_MONKEY_WORKFLOWS=<folder> cargo test --locked -p operandi-app monkey_workflows -- --ignored --nocapture`
//!
//! Each file is replayed under all three strategies, twice, and the two
//! traces must agree step by step. A failure is cut to its fewest steps
//! (single-deletion minimal) and grouped by signature: strategy, failure
//! and the command it happened at, so one defect found by ten workflows
//! is reported once. `OPERANDI_MONKEY_POOL_OUT=<file>` writes the command
//! lines a workflow may use, each with its one-line help, for the
//! generator's prompt.
//!
//! Coverage-guided workflows name the command they set up for in a
//! `# target: <line>` header. `OPERANDI_MONKEY_WORKFLOW_REPORT=<file>`
//! writes one JSON line per file: its target and whether the target
//! changed the scene in the round-trip replay. That is the acceptance
//! test for a generated workflow: it reached a command the seeded runs
//! never got to work.
use super::monkey_strategy_tests::{
    BAD_SELECTION, REPLAY_STACK, Strategy, Trace, minimize, replay, workflow_pool,
};
use std::collections::BTreeMap;

/// The steps of a workflow file: every line that isn't blank or a `#`
/// comment.
fn workflow_steps(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// The `# target: <line>` header of a workflow file, if any.
fn workflow_target(text: &str) -> Option<&str> {
    text.lines()
        .find_map(|l| l.trim().strip_prefix("# target:"))
        .map(str::trim)
}

/// The start scene's elements as text, for the generator's prompt, so a
/// generated selection names elements that exist.
fn start_scene_text() -> String {
    let a = Strategy::RoundTrip.start();
    let Some(item) = a.editor.scene.active() else {
        return "no active mesh".into();
    };
    let mesh = &item.mesh;
    let polygons: Vec<String> = mesh
        .faces
        .iter()
        .enumerate()
        .map(|(i, f)| format!("{i}={:?}", f.vertices))
        .collect();
    format!(
        "points 0-{}\nedges (point pairs) {:?}\npolygons (their points) {}",
        mesh.vertices.len().saturating_sub(1),
        mesh.edges(),
        polygons.join(" ")
    )
}

/// A pool line with its registry help, tab-separated.
fn with_help(line: &str) -> String {
    let help = operandi_core::command_registry::find_line(line)
        .map(|(e, _)| e.help)
        .unwrap_or("");
    format!("{line}\t{help}")
}

/// A failure's signature and its cut-down steps.
type Found = (String, Vec<String>);

/// What one workflow found under one strategy, if anything: its signature
/// and its cut-down steps.
fn check(
    s: Strategy,
    steps: &[String],
    target: Option<&str>,
    changed: &mut Vec<String>,
) -> Result<(Option<Found>, bool), String> {
    let (mut first, mut second) = (Trace::default(), Trace::default());
    let found = replay(s, steps, &mut first);
    if replay(s, steps, &mut second) != found || first != second {
        return Err(format!("{s:?}: two replays of the same steps differ"));
    }
    let rejected = found.as_ref().is_some_and(|(_, k)| k == BAD_SELECTION);
    // Coverage counts from the round-trip replay of a valid workflow only.
    if s == Strategy::RoundTrip && !rejected {
        changed.extend(first.changed_words().into_iter().map(str::to_owned));
    }
    let reached = target
        .and_then(|t| t.split(' ').next())
        .is_some_and(|w| first.changed(w));
    let Some((at, kind)) = found else {
        return Ok((None, reached));
    };
    if kind == BAD_SELECTION {
        return Err(format!("{s:?}: rejected, {kind} (step {})", at + 1));
    }
    let small = minimize(s, steps[..=at].to_vec(), &kind);
    let command = small
        .last()
        .and_then(|l| l.split(' ').next())
        .unwrap_or("?");
    Ok((Some((format!("{s:?}: {kind} @ {command}"), small)), reached))
}

#[test]
fn a_workflow_names_its_target_in_a_header() {
    assert_eq!(
        workflow_target("# model x\n# target: poly.bevel\nUndo\n"),
        Some("poly.bevel")
    );
    assert_eq!(workflow_target("Undo\n"), None);
}

#[test]
fn a_workflow_file_is_its_steps_without_comments() {
    let text = "# model x, seed 1\n\nselect polygons Polygons([0])\n  poly.flip \n# end\n";
    assert_eq!(
        workflow_steps(text),
        ["select polygons Polygons([0])", "poly.flip"]
    );
}

#[test]
#[ignore = "workflow replay: OPERANDI_MONKEY_WORKFLOWS=<folder> cargo test --locked -p operandi-app monkey_workflows -- --ignored --nocapture"]
fn monkey_workflows() {
    // Deep stack, as for the strategy run: no RUST_MIN_STACK needed.
    std::thread::Builder::new()
        .stack_size(REPLAY_STACK)
        .spawn(workflows_run)
        .unwrap()
        .join()
        .unwrap();
}

fn workflows_run() {
    if let Ok(out) = std::env::var("OPERANDI_MONKEY_POOL_OUT") {
        let lines: Vec<String> = workflow_pool().iter().map(|l| with_help(l)).collect();
        std::fs::write(&out, lines.join("\n") + "\n").unwrap();
        std::fs::write(format!("{out}.scene.txt"), start_scene_text() + "\n").unwrap();
    }
    let dir = std::env::var("OPERANDI_MONKEY_WORKFLOWS").expect("OPERANDI_MONKEY_WORKFLOWS");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no workflow files in {dir}");
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut problems = Vec::new();
    let mut rejected = Vec::new();
    let mut steps_run = 0;
    let mut report = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        let target = workflow_target(&text);
        let steps = workflow_steps(&text);
        steps_run += steps.len();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let mut reached = false;
        let mut changed = Vec::new();
        for s in [Strategy::Topology, Strategy::RoundTrip, Strategy::Graph] {
            match check(s, &steps, target, &mut changed) {
                Ok((None, r)) => reached |= r && s == Strategy::RoundTrip,
                Ok((Some((signature, small)), r)) => {
                    reached |= r && s == Strategy::RoundTrip;
                    found
                        .entry(signature)
                        .or_default()
                        .push(format!("{name}:\n      {}", small.join("\n      ")));
                }
                Err(e) if e.contains(BAD_SELECTION) => rejected.push(format!("{name}: {e}")),
                Err(e) => problems.push(format!("{name}: {e}")),
            }
        }
        changed.sort();
        changed.dedup();
        report.push(format!(
            "{{\"file\":{name:?},\"target\":{:?},\"reached\":{reached},\"changed\":{changed:?}}}",
            target.unwrap_or("")
        ));
    }
    if let Ok(path) = std::env::var("OPERANDI_MONKEY_WORKFLOW_REPORT") {
        std::fs::write(path, report.join("\n") + "\n").unwrap();
    }
    println!(
        "MONKEY_WORKFLOWS {} files, {steps_run} steps, {} distinct failures, {} replay problems, {} rejected steps",
        files.len(),
        found.len(),
        problems.len(),
        rejected.len()
    );
    for r in &rejected {
        println!("  rejected {r}");
    }
    let failures: Vec<String> = found
        .iter()
        .map(|(sig, hits)| format!("{sig} ({} workflows)\n  {}", hits.len(), hits.join("\n  ")))
        .chain(problems.iter().cloned())
        .collect();
    assert!(failures.is_empty(), "\n{}\n", failures.join("\n\n"));
}
