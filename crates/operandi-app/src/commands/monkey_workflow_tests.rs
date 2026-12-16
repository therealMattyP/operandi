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
//! lines a workflow may use, for the generator's prompt.
use super::monkey_strategy_tests::{
    REPLAY_STACK, Strategy, Trace, minimize, replay, workflow_pool,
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

/// What one workflow found under one strategy, if anything: its signature
/// and its cut-down steps.
fn check(s: Strategy, steps: &[String]) -> Result<Option<(String, Vec<String>)>, String> {
    let (mut first, mut second) = (Trace::default(), Trace::default());
    let found = replay(s, steps, &mut first);
    if replay(s, steps, &mut second) != found || first != second {
        return Err(format!("{s:?}: two replays of the same steps differ"));
    }
    let Some((at, kind)) = found else {
        return Ok(None);
    };
    let small = minimize(s, steps[..=at].to_vec(), &kind);
    let command = small
        .last()
        .and_then(|l| l.split(' ').next())
        .unwrap_or("?");
    Ok(Some((format!("{s:?}: {kind} @ {command}"), small)))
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
        std::fs::write(&out, workflow_pool().join("\n") + "\n").unwrap();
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
    let mut steps_run = 0;
    for file in &files {
        let steps = workflow_steps(&std::fs::read_to_string(file).unwrap());
        steps_run += steps.len();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        for s in [Strategy::Topology, Strategy::RoundTrip, Strategy::Graph] {
            match check(s, &steps) {
                Ok(None) => {}
                Ok(Some((signature, small))) => found
                    .entry(signature)
                    .or_default()
                    .push(format!("{name}:\n      {}", small.join("\n      "))),
                Err(e) => problems.push(format!("{name}: {e}")),
            }
        }
    }
    println!(
        "MONKEY_WORKFLOWS {} files, {steps_run} steps, {} distinct failures, {} replay problems",
        files.len(),
        found.len(),
        problems.len()
    );
    let report: Vec<String> = found
        .iter()
        .map(|(sig, hits)| format!("{sig} ({} workflows)\n  {}", hits.len(), hits.join("\n  ")))
        .chain(problems.iter().cloned())
        .collect();
    assert!(report.is_empty(), "\n{}\n", report.join("\n\n"));
}
