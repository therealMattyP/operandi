//! State-aware monkey strategies (prototype; design in the QA notes,
//! provisional): each strategy picks commands that apply to the scene as
//! it is, with arguments read from the scene, and checks invariants of its
//! own after every step. Seeded and replayable like `monkey_tests.rs`; a
//! failure is cut to its fewest steps and named `<what broke> @ <command>`.
//!
//! Opt-in:
//! `OPERANDI_MONKEY_STRATEGY=<topology|roundtrip|graph> OPERANDI_MONKEY_SEEDS=<n> cargo test --locked -p operandi-app monkey_strategy -- --ignored --nocapture`
//! `OPERANDI_MONKEY_COVERAGE=<file.json>` also writes which commands were
//! tried and how often they changed the scene.
use super::monkey_tests::lines;
use crate::command_contract_tests::{Setup, close_result_windows, differences};
use crate::*;
use operandi_core::persistence;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Steps per session.
const STEPS: usize = 30;
/// Seeds per run when `OPERANDI_MONKEY_SEEDS` isn't set.
const DEFAULT_SEEDS: u64 = 100;
/// Strategy seeds start here, apart from the other monkey runs.
const FIRST_SEED: u64 = 200_000;
/// Past this many polygons the topology strategy undoes instead.
const MAX_POLYGONS: usize = 3_000;
/// Mesh items the graph strategy starts with.
const GRAPH_ITEMS: usize = 4;

/// SplitMix64, as in monkey_tests.rs: the same sequence on every machine.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn pick<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.below(list.len())]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Strategy {
    /// Modeling commands on a selection that suits them; topology checks.
    Topology,
    /// Any command; undo and redo of every step give back exact bytes.
    RoundTrip,
    /// Rig graph commands with ids read from the scene; graph checks.
    Graph,
}

impl Strategy {
    fn named(name: &str) -> Strategy {
        match name {
            "topology" => Strategy::Topology,
            "roundtrip" => Strategy::RoundTrip,
            "graph" => Strategy::Graph,
            other => panic!("strategy is topology, roundtrip or graph, not {other}"),
        }
    }

    /// The scene a session starts from.
    pub(super) fn start(self) -> Operandi {
        match self {
            Strategy::Topology | Strategy::RoundTrip => Setup::Polygons.app(),
            Strategy::Graph => {
                let mut a = Setup::Nothing.app();
                for _ in 1..GRAPH_ITEMS {
                    a.execute("item.create mesh");
                }
                a
            }
        }
    }
}

// ---------------------------------------------------------------- picking

/// The lines a workflow file may use: the modeling lines.
pub(super) fn workflow_pool() -> Vec<String> {
    modeling_lines()
}

/// Modeling lines: polygon, edge and point commands, and plain-word ones.
/// Set Material is left out: it adds a material on purpose, which the
/// material check would flag.
fn modeling_lines() -> Vec<String> {
    let prefixes = ["poly.", "edge.", "vert.", "mesh."];
    lines()
        .into_iter()
        .filter(|l| {
            let w = l.split(' ').next().unwrap_or("");
            (prefixes.iter().any(|p| w.starts_with(p)) || !w.contains('.'))
                && !w.starts_with("poly.setMaterial")
        })
        .collect()
}

/// The selection mode a modeling line works in, from its name.
fn mode_for(line: &str) -> Mode {
    match line.split('.').next().unwrap_or("") {
        "edge" => Mode::Edge,
        "vert" => Mode::Vertex,
        _ => Mode::Polygon,
    }
}

/// Picks 1-3 elements of the active mesh in `mode` and returns the step
/// text (monkey_replay_tests.rs reads the same form), or `None` with no
/// mesh to pick on.
fn select_for(a: &Operandi, mode: Mode, rng: &mut Rng) -> Option<String> {
    let mesh = &a.editor.scene.active()?.mesh;
    let real: Vec<usize> = (0..mesh.faces.len())
        .filter(|&f| mesh.faces[f].vertices.len() >= 3)
        .collect();
    if real.is_empty() {
        return None;
    }
    let faces: BTreeSet<usize> = (0..1 + rng.below(3)).map(|_| *rng.pick(&real)).collect();
    Some(match mode {
        Mode::Edge => {
            let edges: BTreeSet<(u32, u32)> = faces
                .iter()
                .map(|&f| {
                    let v = &mesh.faces[f].vertices;
                    let i = rng.below(v.len());
                    let (p, q) = (v[i], v[(i + 1) % v.len()]);
                    (p.min(q), p.max(q))
                })
                .collect();
            format!(
                "select edges Edges({:?})",
                edges.into_iter().collect::<Vec<_>>()
            )
        }
        Mode::Vertex => {
            let points: BTreeSet<u32> = faces
                .iter()
                .map(|&f| *rng.pick(&mesh.faces[f].vertices))
                .collect();
            format!(
                "select points Points({:?})",
                points.into_iter().collect::<Vec<_>>()
            )
        }
        _ => format!(
            "select polygons Faces({:?})",
            faces.into_iter().map(|f| f as u32).collect::<Vec<_>>()
        ),
    })
}

/// Graph lines with ids taken from the scene as it is now.
fn graph_line(a: &Operandi, rng: &mut Rng) -> String {
    let scene = &a.editor.scene;
    let items: Vec<u64> = scene.items.iter().map(|i| i.id).collect();
    let pieces: Vec<u64> = scene.animation.rig.pieces.iter().map(|p| p.id).collect();
    let pages: Vec<u64> = scene
        .animation
        .rig
        .workspaces
        .iter()
        .map(|w| w.id)
        .collect();
    // With every item deleted there is nothing to link: make one. (Picking
    // from the empty list panicked the harness, not the app.)
    if items.is_empty() {
        return "item.create mesh".to_owned();
    }
    let (i, j) = (*rng.pick(&items), *rng.pick(&items));
    let mut choices = vec![
        format!("operandi.rig.constrain kind:position items:{i} targets:{j}"),
        format!("operandi.rig.parent items:{i} parent:{j}"),
        format!("operandi.rig.unparent items:{i}"),
        format!("operandi.rig.linkAdd driven:{i}:scl.Z driver:{j}:pos.X"),
        format!("operandi.rig.linkRemove driven:{i}:scl.Z"),
        format!(
            "operandi.rig.modifierAdd kind:expression output:{i}:rot.Z inputs:d={j}:pos.X expr:{{d * 2}}"
        ),
        "operandi.rig.workspaceAdd name:Page".to_owned(),
        "item.create mesh".to_owned(),
        format!("item.delete item:{i}"),
        "Undo".to_owned(),
        "Redo".to_owned(),
    ];
    if let Some(&p) = pieces.get(rng.below(pieces.len().max(1))) {
        choices.push(format!("operandi.rig.remove piece:{p}"));
        if let Some(&w) = pages.first() {
            choices.push(format!(
                "operandi.rig.schematicPlace workspace:{w} nodes:item:{i},piece:{p}"
            ));
        }
    }
    if let Some(&w) = pages.get(rng.below(pages.len().max(1))) {
        choices.push(format!(
            "operandi.rig.schematicPlace workspace:{w} nodes:item:{i}"
        ));
        choices.push(format!(
            "operandi.rig.schematicRemove workspace:{w} nodes:item:{i}"
        ));
        choices.push(format!("operandi.rig.workspaceRemove workspace:{w}"));
        choices.push(format!("operandi.rig.schematicArrange workspace:{w}"));
    }
    rng.pick(&choices).clone()
}

/// The next steps of a session: a selection when the command needs one,
/// then the command.
fn next_steps(s: Strategy, a: &Operandi, rng: &mut Rng, pool: &[String]) -> Vec<String> {
    let can_undo = !a.editor.history.undo.is_empty();
    match s {
        Strategy::Graph => vec![graph_line(a, rng)],
        Strategy::Topology if can_undo && polygons(a) > MAX_POLYGONS => vec!["Undo".into()],
        Strategy::Topology | Strategy::RoundTrip => {
            let line = rng.pick(pool).clone();
            let mut out = vec![];
            if s == Strategy::Topology
                && let Some(sel) = select_for(a, mode_for(&line), rng)
            {
                out.push(sel);
            }
            out.push(line);
            out
        }
    }
}

fn polygons(a: &Operandi) -> usize {
    a.editor
        .scene
        .items
        .iter()
        .map(|i| i.mesh.faces.len())
        .sum()
}

// ---------------------------------------------------------------- replaying

/// Applies a `select ...` step (the format above); false for other lines.
fn apply_selection(a: &mut Operandi, step: &str) -> bool {
    let Some(rest) = step.strip_prefix("select ") else {
        return false;
    };
    let n: Vec<u32> = rest
        .split(|c: char| !c.is_ascii_digit())
        .filter(|t| !t.is_empty())
        .map(|t| t.parse().unwrap())
        .collect();
    let mode = match rest.split(' ').next() {
        Some("points") => Mode::Vertex,
        Some("edges") => Mode::Edge,
        _ => Mode::Polygon,
    };
    a.run(Command::Mode(mode));
    let sel = &mut a.editor.scene.selection;
    sel.faces.clear();
    sel.edges.clear();
    sel.vertices.clear();
    match mode {
        Mode::Vertex => sel.vertices = n.into(),
        Mode::Edge => {
            sel.edges = n
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| (p[0], p[1]))
                .collect::<Vec<_>>()
                .into()
        }
        _ => sel.faces = n.into(),
    }
    true
}

/// Runs one command step; `Err` on a panic.
fn run(a: Operandi, step: &str) -> std::result::Result<Operandi, ()> {
    catch_unwind(AssertUnwindSafe(move || {
        let mut a = a;
        a.execute(step);
        close_result_windows(&mut a);
        a
    }))
    .map_err(|_| ())
}

// ---------------------------------------------------------------- invariants

fn saved(a: &Operandi) -> std::result::Result<Vec<u8>, String> {
    persistence::encode(&a.editor.scene).map_err(|e| format!("can't save: {e}"))
}

/// Every strategy: valid meshes, saves, reopens to the same bytes.
fn common(a: &Operandi) -> std::result::Result<Vec<u8>, String> {
    for item in &a.editor.scene.items {
        item.mesh
            .validate()
            .map_err(|e| format!("invalid mesh: {e}"))?;
    }
    let bytes = saved(a)?;
    let again = persistence::decode(&bytes)
        .and_then(|s| persistence::encode(&s))
        .map_err(|e| format!("doesn't reopen: {e}"))?;
    if again != bytes {
        return Err("saves and reopens differently".into());
    }
    Ok(bytes)
}

/// Topology: finite points, no polygon repeating a point, and no material
/// the scene didn't have before the step.
fn topology(a: &Operandi, materials_before: &BTreeSet<String>) -> std::result::Result<(), String> {
    for item in &a.editor.scene.items {
        let m = &item.mesh;
        if m.vertices.iter().any(|v| !v.is_finite()) {
            return Err("a point is not finite".into());
        }
        for f in m.faces.iter() {
            let set: BTreeSet<u32> = f.vertices.iter().copied().collect();
            if set.len() != f.vertices.len() {
                return Err("a polygon repeats a point (keyhole)".into());
            }
            if !materials_before.contains(f.material.as_str()) {
                return Err("a polygon got a material the scene didn't have".into());
            }
        }
    }
    Ok(())
}

/// Materials the scene's polygons use, plus the default one: a new primitive
/// gets the default material even when an earlier step left no polygons
/// (a boolean subtract of an item from its own instance empties it).
fn materials(a: &Operandi) -> BTreeSet<String> {
    let default = std::iter::once(operandi_core::Tag::default().as_str().to_owned());
    a.editor
        .scene
        .items
        .iter()
        .flat_map(|i| {
            i.mesh
                .faces
                .iter()
                .map(|f| f.material.as_str().to_owned())
                .collect::<Vec<_>>()
        })
        .chain(default)
        .collect()
}

/// Graph: every piece's item and targets exist, and every page node names
/// an item or piece that exists.
fn graph(a: &Operandi) -> std::result::Result<(), String> {
    let scene = &a.editor.scene;
    let items: BTreeSet<u64> = scene.items.iter().map(|i| i.id).collect();
    let rig = &scene.animation.rig;
    let pieces: BTreeSet<u64> = rig.pieces.iter().map(|p| p.id).collect();
    for p in &rig.pieces {
        if !items.contains(&p.item) || p.targets.iter().any(|t| !items.contains(t)) {
            return Err("a rig piece names a missing item".into());
        }
    }
    for w in &rig.workspaces {
        for n in &w.nodes {
            let ok = match n.key.split_once(':') {
                Some(("item", id)) => id.parse().is_ok_and(|id: u64| items.contains(&id)),
                Some(("piece", id)) => id.parse().is_ok_and(|id: u64| pieces.contains(&id)),
                _ => false,
            };
            if !ok {
                return Err("a workspace node names something missing".into());
            }
        }
    }
    Ok(())
}

/// Round trip: undo gives back the bytes before the step, redo the bytes
/// after it. Only for steps that recorded an undo step. A step can record
/// more than one: a command run while a tool is open drops the tool first
/// (its own undo step), so all `recorded` steps are undone and redone.
fn round_trip(
    mut a: Operandi,
    before: &[u8],
    after: &[u8],
    recorded: usize,
) -> std::result::Result<Operandi, String> {
    let scene_after = a.editor.scene.clone();
    for _ in 0..recorded {
        a = run(a, "Undo").map_err(|_| "Undo panics".to_string())?;
    }
    if saved(&a)? != before {
        let what = differences(&persistence::decode(before).unwrap(), &a.editor.scene);
        return Err(format!("undo doesn't give back the scene before ({what})"));
    }
    for _ in 0..recorded {
        a = run(a, "Redo").map_err(|_| "Redo panics".to_string())?;
    }
    if saved(&a)? != after {
        let what = differences(&scene_after, &a.editor.scene);
        return Err(format!("redo doesn't give back the scene after ({what})"));
    }
    Ok(a)
}

// ---------------------------------------------------------------- sessions

/// Coverage: per command word, how often tried and how often it changed
/// the scene.
type Coverage = BTreeMap<String, (u32, u32)>;

/// What a replay saw: the coverage map, and a fingerprint of the state
/// after every step (saved bytes, selection, undo and redo depth), so two
/// replays can be compared step by step, not only by their failure.
#[derive(Default, Debug)]
pub(super) struct Trace {
    coverage: Coverage,
    states: Vec<u64>,
    /// Nanoseconds each command took, for steps whose checks all passed
    /// (a step that broke something is a functional failure first and
    /// never a speed sample). Timed around the command alone: the checks,
    /// saves and undo/redo round trips are outside the clock. Not part of
    /// the comparison between replays, since times vary.
    timings: Vec<(String, u64)>,
}

impl Trace {
    /// Whether a command word ran and changed the scene at least once.
    pub(super) fn changed(&self, word: &str) -> bool {
        self.coverage.get(word).is_some_and(|c| c.1 > 0)
    }

    /// The command words that changed the scene at least once, sorted.
    pub(super) fn changed_words(&self) -> Vec<&str> {
        self.coverage
            .iter()
            .filter(|(_, c)| c.1 > 0)
            .map(|(w, _)| w.as_str())
            .collect()
    }
}

impl PartialEq for Trace {
    fn eq(&self, other: &Self) -> bool {
        self.coverage == other.coverage && self.states == other.states
    }
}

/// A fingerprint of everything a replay should reproduce after a step.
fn fingerprint(a: &Operandi, bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    // `DefaultHasher::new` has fixed keys: the same input hashes the same
    // in every process, which the cross-process comparison relies on.
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    format!("{:?}", a.editor.scene.selection).hash(&mut h);
    a.editor.history.undo.len().hash(&mut h);
    a.editor.history.redo.len().hash(&mut h);
    h.finish()
}

/// Replays `steps` under `s`; the first failure (step index, what broke).
pub(super) fn replay(s: Strategy, steps: &[String], trace: &mut Trace) -> Option<(usize, String)> {
    replay_from(s.start(), s, steps, trace)
}

/// `replay`, from the app `a` instead of the strategy's start.
fn replay_from(
    mut a: Operandi,
    s: Strategy,
    steps: &[String],
    trace: &mut Trace,
) -> Option<(usize, String)> {
    for (n, step) in steps.iter().enumerate() {
        if apply_selection(&mut a, step) {
            // A selection must leave a scene that saves, even as the last
            // step (independent review, 2026-12-16). The harness sets the
            // selection itself, so one naming elements that don't exist is
            // a bad workflow line (a generated file), never an app bug.
            match saved(&a) {
                Ok(bytes) => trace.states.push(fingerprint(&a, &bytes)),
                Err(e) if e.contains("Invalid component selection") => {
                    return Some((n, BAD_SELECTION.to_owned()));
                }
                Err(e) => return Some((n, e)),
            }
            continue;
        }
        // A scene that can't save before the step is itself a failure;
        // ending the replay here as a pass hid it (harness issue 1).
        let before = match saved(&a) {
            Ok(b) => b,
            Err(e) => return Some((n, e)),
        };
        let mats = materials(&a);
        let depth = a.editor.history.undo.len();
        let clock = std::time::Instant::now();
        a = match run(a, step) {
            Ok(a) => a,
            Err(()) => return Some((n, "panics".into())),
        };
        let nanos = u64::try_from(clock.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let after = match common(&a) {
            Ok(b) => b,
            Err(e) => return Some((n, e)),
        };
        trace.states.push(fingerprint(&a, &after));
        let word = step.split(' ').next().unwrap_or("").to_owned();
        let c = trace.coverage.entry(word.clone()).or_default();
        c.0 += 1;
        if after != before {
            c.1 += 1;
        }
        let checked = match s {
            Strategy::Topology => topology(&a, &mats),
            Strategy::Graph => graph(&a),
            Strategy::RoundTrip => Ok(()),
        };
        if let Err(e) = checked {
            return Some((n, e));
        }
        let recorded = a.editor.history.undo.len().saturating_sub(depth);
        if s == Strategy::RoundTrip && recorded > 0 && step != "Redo" {
            a = match round_trip(a, &before, &after, recorded) {
                Ok(a) => a,
                Err(e) => return Some((n, e)),
            };
        }
        trace.timings.push((word, nanos));
    }
    None
}

/// One seeded session's steps (picked as it goes, so each pick sees the
/// scene the earlier steps made).
fn session_steps(s: Strategy, seed: u64, pool: &[String]) -> Vec<String> {
    let mut rng = Rng(seed);
    let mut a = s.start();
    let mut steps = vec![];
    while steps.len() < STEPS {
        for step in next_steps(s, &a, &mut rng, pool) {
            if !apply_selection(&mut a, &step) {
                a = match run(a, &step) {
                    Ok(a) => a,
                    Err(()) => {
                        steps.push(step);
                        return steps;
                    }
                };
            }
            steps.push(step);
        }
    }
    steps
}

/// Removes steps while the replay still fails with `kind`.
pub(super) fn minimize(s: Strategy, steps: Vec<String>, kind: &str) -> Vec<String> {
    minimize_with(steps, kind, |fewer| replay(s, fewer, &mut Trace::default()))
}

/// Removes single steps while `run` still fails the same way as the full
/// run, which failed with `kind`. "The same way" is the whole message,
/// detail in brackets included, at the same command: matching only the
/// words before the brackets let a different defect take the original's
/// place (harness issue 4). The result is single-deletion minimal: no one
/// step can be removed, though removing two at once might still fail.
fn minimize_with(
    mut steps: Vec<String>,
    kind: &str,
    run: impl Fn(&[String]) -> Option<(usize, String)>,
) -> Vec<String> {
    let Some(last) = steps.last().cloned() else {
        return steps;
    };
    let same = |s: &[String], (at, k): &(usize, String)| k == kind && s[*at] == last;
    loop {
        let before = steps.len();
        let mut i = 0;
        while i < steps.len() {
            let mut fewer = steps.clone();
            fewer.remove(i);
            match run(&fewer) {
                Some(found) if same(&fewer, &found) => {
                    fewer.truncate(found.0 + 1);
                    steps = fewer;
                }
                _ => i += 1,
            }
        }
        if steps.len() == before {
            return steps;
        }
    }
}

/// A whole number from the environment, or `default` when unset. A value
/// that isn't a number stops the run instead of quietly using the default
/// (independent review, 2026-12-16).
fn env_u64(name: &str, default: u64) -> u64 {
    whole_number(name, std::env::var(name).ok(), default)
}

/// `value` as a whole number, or `default` when there's none.
fn whole_number(name: &str, value: Option<String>, default: u64) -> u64 {
    match value {
        None => default,
        Some(v) => v
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("{name} must be a whole number, not {v:?}")),
    }
}

#[test]
fn every_strategy_starts_from_a_sound_scene() {
    for s in [Strategy::Topology, Strategy::RoundTrip, Strategy::Graph] {
        let a = s.start();
        assert!(common(&a).is_ok(), "{s:?}");
        assert!(graph(&a).is_ok(), "{s:?}");
    }
    assert!(modeling_lines().len() >= 20, "{}", modeling_lines().len());
}

#[test]
fn a_session_replays_to_the_same_result() {
    // Debug builds need a deep stack for some commands' saves.
    std::thread::Builder::new()
        .stack_size(REPLAY_STACK)
        .spawn(replays_match)
        .unwrap()
        .join()
        .unwrap();
}

/// Stack for replays on their own thread, as `wiring_sweep_tests` does.
/// The failure a selection step gives when it names elements that don't
/// exist: a fault in the steps, not in the app.
pub(super) const BAD_SELECTION: &str = "the steps select elements that don't exist";

pub(super) const REPLAY_STACK: usize = 64 << 20;

/// Every strategy, a few seeds: the same steps, the same failure, the
/// same state after every step and the same coverage. Comparing the
/// failures alone let two different passing sessions look equal.
fn replays_match() {
    for s in [Strategy::Topology, Strategy::RoundTrip, Strategy::Graph] {
        let pool = if s == Strategy::Topology {
            modeling_lines()
        } else {
            lines()
        };
        for seed in FIRST_SEED..FIRST_SEED + 3 {
            let steps = session_steps(s, seed, &pool);
            assert_eq!(steps, session_steps(s, seed, &pool), "{s:?} seed {seed}");
            let (mut t1, mut t2) = (Trace::default(), Trace::default());
            let r1 = replay(s, &steps, &mut t1);
            let r2 = replay(s, &steps, &mut t2);
            assert_eq!(r1, r2, "{s:?} seed {seed}");
            let first_diff = t1.states.iter().zip(&t2.states).position(|(x, y)| x != y);
            assert_eq!(first_diff, None, "{s:?} seed {seed}: first different step");
            assert_eq!(t1, t2, "{s:?} seed {seed}");
            assert!(!t1.states.is_empty(), "{s:?} seed {seed}: no step ran");
        }
    }
}

#[test]
#[ignore = "strategy run: OPERANDI_MONKEY_STRATEGY=topology OPERANDI_MONKEY_SEEDS=100 cargo test --locked -p operandi-app monkey_strategy -- --ignored --nocapture"]
fn monkey_strategy_long_run() {
    // On its own deep stack, so a scheduled run needs no RUST_MIN_STACK
    // (without it, a debug-build session overflows the default stack).
    std::thread::Builder::new()
        .stack_size(REPLAY_STACK)
        .spawn(strategy_long_run)
        .unwrap()
        .join()
        .unwrap();
}

fn strategy_long_run() {
    let s = Strategy::named(
        &std::env::var("OPERANDI_MONKEY_STRATEGY").unwrap_or_else(|_| "topology".into()),
    );
    let pool = if s == Strategy::Topology {
        modeling_lines()
    } else {
        lines()
    };
    let first = env_u64("OPERANDI_MONKEY_FIRST", FIRST_SEED);
    let count = env_u64("OPERANDI_MONKEY_SEEDS", DEFAULT_SEEDS);
    assert!(count > 0, "OPERANDI_MONKEY_SEEDS must be at least 1");
    println!(
        "MONKEY_STRATEGY_CONFIG {{\"strategy\":\"{s:?}\",\"first\":{first},\"seeds\":{count},\"pool\":{}}}",
        pool.len()
    );
    let mut trace = Trace::default();
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for seed in first..first + count {
        let steps = session_steps(s, seed, &pool);
        if let Some((at, kind)) = replay(s, &steps, &mut trace) {
            let small = minimize(s, steps[..=at].to_vec(), &kind);
            let command = small
                .iter()
                .rev()
                .find(|l| !l.starts_with("select "))
                .and_then(|l| l.split(' ').next())
                .unwrap_or("?");
            let category = format!("{} @ {command}", kind.split(" (").next().unwrap_or(&kind));
            found.entry(category).or_default().push(format!(
                "seed {seed}: {kind}\n      {}",
                small.join("\n      ")
            ));
        }
    }
    print_speed_candidates(&trace.timings);
    if let Ok(path) = std::env::var("OPERANDI_MONKEY_TIMINGS") {
        let rows: Vec<String> = trace
            .timings
            .iter()
            .map(|(c, ns)| format!("{{\"command\":{c:?},\"ns\":{ns}}}"))
            .collect();
        std::fs::write(path, rows.join("\n") + "\n").unwrap();
    }
    let cov = &trace.coverage;
    assert!(!cov.is_empty(), "no command ran in {count} sessions");
    let tried = cov.len();
    let changed = cov.values().filter(|c| c.1 > 0).count();
    println!(
        "MONKEY_STRATEGY {s:?}: {count} sessions, {} failure categories, {tried} commands tried, {changed} changed the scene",
        found.len()
    );
    if let Ok(path) = std::env::var("OPERANDI_MONKEY_COVERAGE") {
        let json: BTreeMap<_, _> = cov
            .iter()
            .map(|(k, (t, c))| (k.clone(), serde_json::json!({"tried": t, "changed": c})))
            .collect();
        std::fs::write(path, serde_json::to_string_pretty(&json).unwrap()).unwrap();
    }
    let report: Vec<String> = found
        .iter()
        .map(|(cat, seeds)| format!("{cat} ({} sessions)\n  {}", seeds.len(), seeds.join("\n  ")))
        .collect();
    assert!(found.is_empty(), "\n{}\n", report.join("\n\n"));
}

/// Commands run at least this often before their times are summarised.
const SPEED_MIN_RUNS: usize = 5;
/// How many of the slowest commands (by p95) to list.
const SPEED_LIST: usize = 10;

/// Per-command times as candidates only: median, p95 and worst of the
/// command's own runs, slowest p95 first. Nothing here passes or fails:
/// a candidate needs a paired release-build confirmation before it is a
/// finding (Codex's monkey performance proposal, 2026-12-16).
fn print_speed_candidates(timings: &[(String, u64)]) {
    let mut by: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    for (c, ns) in timings {
        by.entry(c.as_str()).or_default().push(*ns);
    }
    let mut rows: Vec<(u64, String)> = by
        .into_iter()
        .filter(|(_, v)| v.len() >= SPEED_MIN_RUNS)
        .map(|(c, mut v)| {
            v.sort_unstable();
            let at = |q: f64| v[((v.len() as f64 * q).ceil() as usize).clamp(1, v.len()) - 1];
            let ms = |ns: u64| ns as f64 / 1e6;
            let line = format!(
                "{c}: {} runs, median {:.2} / p95 {:.2} / worst {:.2} ms",
                v.len(),
                ms(at(0.5)),
                ms(at(0.95)),
                ms(at(1.0))
            );
            (at(0.95), line)
        })
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.0));
    println!("SPEED_CANDIDATES (debug build: compare only within one build)");
    for (_, line) in rows.iter().take(SPEED_LIST) {
        println!("  {line}");
    }
}

/// Correctness of the harness itself (independent review, 2026-12-16):
/// each test failed before its fix.
mod harness_checks {
    use super::*;

    /// Issue 1: a scene that can't be saved before a step was reported as
    /// a clean replay, because the pre-step save's error ended the replay
    /// as if nothing had failed.
    #[test]
    fn a_failed_save_before_a_step_is_a_failure_not_a_pass() {
        let mut a = Strategy::RoundTrip.start();
        let item = a
            .editor
            .scene
            .items
            .first_mut()
            .expect("the start has an item");
        // A lock on a point the mesh doesn't have: the scene can't save.
        item.elements.locked.vertices = [u32::MAX].into_iter().collect();
        assert!(saved(&a).is_err(), "the test scene must fail to save");
        let found = replay_from(
            a,
            Strategy::RoundTrip,
            &["Undo".to_owned()],
            &mut Trace::default(),
        );
        let (at, what) = found.expect("an unsaveable scene is a failure");
        assert_eq!(at, 0);
        assert!(what.starts_with("can't save"), "{what}");
    }

    /// Issue 1, second half: a selection step that leaves a scene that
    /// can't save is reported too, even as the only step.
    #[test]
    fn a_failed_save_after_a_selection_is_a_failure() {
        let mut a = Strategy::RoundTrip.start();
        let item = a
            .editor
            .scene
            .items
            .first_mut()
            .expect("the start has an item");
        item.elements.locked.vertices = [u32::MAX].into_iter().collect();
        let steps = ["select points Points([0])".to_owned()];
        let found = replay_from(a, Strategy::RoundTrip, &steps, &mut Trace::default());
        let (at, what) = found.expect("an unsaveable scene after a selection is a failure");
        assert_eq!(at, 0);
        assert!(what.starts_with("can't save"), "{what}");
    }

    /// The graph picker makes an item when the scene has none, instead of
    /// panicking on an empty list (found by the 60-session graph run).
    #[test]
    fn the_graph_picker_copes_with_an_empty_scene() {
        let mut a = Strategy::Graph.start();
        a.editor.scene.items.clear();
        assert_eq!(graph_line(&a, &mut Rng(1)), "item.create mesh");
    }

    /// A command run while a tool is open drops the tool first: two undo
    /// steps (the drop, then the command). Undoing only the last one left
    /// the dropped shape behind, which the round trip reported as an undo
    /// bug (the three "Ellipsoid Reset" candidates of 2026-12-16). Every
    /// step the command recorded is undone and redone together.
    #[test]
    fn a_command_that_drops_an_open_tool_round_trips_both_steps() {
        std::thread::Builder::new()
            .stack_size(REPLAY_STACK)
            .spawn(|| {
                let steps = ["Ellipsoid Reset".to_owned(), "Cube New Unit".to_owned()];
                let mut t = Trace::default();
                assert_eq!(replay(Strategy::RoundTrip, &steps, &mut t), None);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// A selection of elements that don't exist (a generated workflow's
    /// mistake: the box has no edge from point 0 to point 2) is reported
    /// as the steps' fault, and an odd number of edge ends doesn't panic.
    #[test]
    fn a_selection_of_missing_elements_is_the_steps_fault() {
        let mut t = Trace::default();
        let bad = ["select edges Edges([0, 2])".to_owned()];
        assert_eq!(
            replay(Strategy::RoundTrip, &bad, &mut t),
            Some((0, BAD_SELECTION.to_owned()))
        );
        let odd = ["select edges Edges([0, 1, 3])".to_owned()];
        assert_eq!(
            replay(Strategy::RoundTrip, &odd, &mut Trace::default()),
            None
        );
    }

    /// Only steps that passed every check are timed.
    #[test]
    fn a_failing_step_is_not_a_speed_sample() {
        std::thread::Builder::new()
            .stack_size(REPLAY_STACK)
            .spawn(failing_steps_are_not_timed)
            .unwrap()
            .join()
            .unwrap();
    }

    fn failing_steps_are_not_timed() {
        let mut a = Strategy::RoundTrip.start();
        let item = a
            .editor
            .scene
            .items
            .first_mut()
            .expect("the start has an item");
        item.elements.locked.vertices = [u32::MAX].into_iter().collect();
        let mut t = Trace::default();
        assert!(replay_from(a, Strategy::RoundTrip, &["Undo".to_owned()], &mut t).is_some());
        assert!(t.timings.is_empty());
        let mut ok = Trace::default();
        let steps = [
            "select polygons Polygons([0])".to_owned(),
            "poly.flip".to_owned(),
        ];
        assert_eq!(replay(Strategy::RoundTrip, &steps, &mut ok), None);
        assert_eq!(ok.timings.len(), 1, "{:?}", ok.timings);
    }

    /// A count or seed that isn't a number stops the run.
    #[test]
    #[should_panic(expected = "must be a whole number")]
    fn a_malformed_number_in_the_environment_stops_the_run() {
        assert_eq!(whole_number("SEEDS", None, 7), 7);
        assert_eq!(whole_number("SEEDS", Some(" 12 ".into()), 7), 12);
        whole_number("SEEDS", Some("ten".into()), 7);
    }

    /// Issue 4: the reducer accepted a shorter run that failed with the
    /// same words before the brackets but a different defect: a different
    /// detail, or at a different command.
    #[test]
    fn minimizing_keeps_the_same_defect() {
        let steps: Vec<String> = ["select a", "poly.bevel", "poly.extrude", "Undo"]
            .map(str::to_owned)
            .to_vec();
        let kind = "undo doesn't give back the scene before (points)";
        // The full run fails at Undo after the bevel. Without the bevel,
        // Undo fails with the same opening words but a different detail.
        let run = |s: &[String]| -> Option<(usize, String)> {
            let at = s.len().checked_sub(1)?;
            if s[at] != "Undo" {
                return None;
            }
            if s.iter().any(|x| x == "poly.bevel") {
                Some((at, kind.to_owned()))
            } else {
                Some((
                    at,
                    "undo doesn't give back the scene before (materials)".to_owned(),
                ))
            }
        };
        let cut = minimize_with(steps, kind, run);
        assert!(cut.contains(&"poly.bevel".to_owned()), "{cut:?}");
        assert_eq!(cut, ["poly.bevel", "Undo"].map(str::to_owned).to_vec());
    }
}
