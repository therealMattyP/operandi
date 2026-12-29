//! Monkey-user sessions (testing plan item 4, Jason 2026-11-18): a seeded
//! random "user" picks selections, registry commands, undo, redo and saves
//! on a box, and after every step checks what must always hold:
//!
//! - nothing panics;
//! - every mesh passes `Mesh::validate`;
//! - the scene saves and reopens to the same bytes;
//! - at the end, undoing everything gives back the starting geometry.
//!
//! It finds bugs nobody thought to write a test for: the ones that come
//! from sequences. A failure prints the seed and every step, so it can be
//! replayed (`OPERANDI_MONKEY_SEED=<seed>`) and turned into an ordinary
//! regression test.
//!
//! The normal test run tries a few seeds; the nightly run tries many
//! (`OPERANDI_MONKEY_SEEDS=2000 cargo test ... monkey -- --ignored`).
use crate::command_contract_tests::{SLOW, Setup, close_result_windows, commands, differences};
use crate::*;
use operandi_core::persistence;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Steps in one session.
const STEPS: usize = 40;
/// Past this many polygons a session undoes instead of growing the mesh
/// further, so repeated subdivides don't make sessions slow.
const MAX_POLYGONS: usize = 4_000;

/// Commands left out: slow in debug builds, or they need files, the
/// network or a window to mean anything.
const LEFT_OUT: &[&str] = &[
    "sculpt.remesh",
    "operandi.remesh",
    "mesh.retopo",
    "operandi.environment.loadImage",
    "operandi.materialx.import",
    "operandi.nodeMaterial.import",
    "scene.importReference",
    "clip.addStill",
    "backdrop.image",
];

/// SplitMix64: small, fast and the same on every machine, so a seed
/// replays exactly.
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
}

/// Picks a random selection on the active mesh: 1 to 4 points, edges or
/// polygons. Returns what it did, or `None` when there's no mesh to pick on.
fn random_selection(a: &mut Operandi, rng: &mut Rng) -> Option<String> {
    let mesh = &a.editor.scene.active()?.mesh;
    // Real polygons only: curves and one- or two-point polygons have no
    // edges to pick the way a person would.
    let real: Vec<usize> = (0..mesh.faces.len())
        .filter(|&f| mesh.faces[f].vertices.len() >= 3)
        .collect();
    if real.is_empty() {
        return None;
    }
    let count = 1 + rng.below(4);
    let faces: Vec<usize> = (0..count).map(|_| real[rng.below(real.len())]).collect();
    let (mode, label, picks) = match rng.below(3) {
        0 => (Mode::Polygon, "polygons", {
            let mut f: Vec<u32> = faces.iter().map(|&f| f as u32).collect();
            f.sort_unstable();
            f.dedup();
            Picks::Faces(f)
        }),
        1 => (Mode::Edge, "edges", {
            let mut e: Vec<(u32, u32)> = faces
                .iter()
                .map(|&f| {
                    let v = &mesh.faces[f].vertices;
                    let i = rng.below(v.len());
                    let (p, q) = (v[i], v[(i + 1) % v.len()]);
                    (p.min(q), p.max(q))
                })
                .collect();
            e.sort_unstable();
            e.dedup();
            Picks::Edges(e)
        }),
        _ => (Mode::Vertex, "points", {
            let mut p: Vec<u32> = faces
                .iter()
                .map(|&f| {
                    let v = &mesh.faces[f].vertices;
                    v[rng.below(v.len())]
                })
                .collect();
            p.sort_unstable();
            p.dedup();
            Picks::Points(p)
        }),
    };
    let text = format!("select {label} {picks:?}");
    a.run(Command::Mode(mode));
    let s = &mut a.editor.scene.selection;
    s.faces.clear();
    s.edges.clear();
    s.vertices.clear();
    match picks {
        Picks::Faces(f) => s.faces = f.into(),
        Picks::Edges(e) => s.edges = e.into(),
        Picks::Points(p) => s.vertices = p.into(),
    }
    Some(text)
}

#[derive(Debug)]
enum Picks {
    Faces(Vec<u32>),
    Edges(Vec<(u32, u32)>),
    Points(Vec<u32>),
}

fn polygons(a: &Operandi) -> usize {
    a.editor
        .scene
        .items
        .iter()
        .map(|i| i.mesh.faces.len())
        .sum()
}

/// One session from `seed`. `Err` holds the steps and what broke.
fn session(seed: u64, count: usize, lines: &[String]) -> std::result::Result<(), String> {
    session_in(None, seed, count, lines)
}

/// `session`, starting from `fixed` instead of a setup the seed picks
/// (the live patch sessions, patch_safety_tests.rs).
pub(crate) fn session_in(
    fixed: Option<Setup>,
    seed: u64,
    count: usize,
    lines: &[String],
) -> std::result::Result<(), String> {
    let mut rng = Rng(seed);
    let picked = Setup::ALL[rng.below(Setup::ALL.len())];
    let setup = fixed.unwrap_or(picked);
    let mut a = setup.app();
    let start = a.editor.scene.clone();
    // Making the box left undo steps of its own; undo back to here only.
    let depth = a.editor.history.undo.len();
    let mut steps = vec![format!("start: box, {setup:?}")];
    let fail = |steps: &[String], what: String| {
        Err(format!(
            "seed {seed}: {what}\n  steps:\n    {}",
            steps.join("\n    ")
        ))
    };
    for _ in 0..count {
        let roll = rng.below(100);
        // Never undo past the box: its own steps aren't the session's.
        let can_undo = a.editor.history.undo.len() > depth;
        let step = if can_undo && (polygons(&a) > MAX_POLYGONS || roll < 10) {
            "Undo".to_owned()
        } else if roll < 15 {
            "Redo".to_owned()
        } else if roll < 40 {
            let kept = a.editor.scene.selection.clone();
            match random_selection(&mut a, &mut rng) {
                Some(text) => {
                    if persistence::encode(&a.editor.scene).is_ok() {
                        steps.push(text);
                    } else {
                        // A pick the scene can't hold here (the mode
                        // switch was refused, say): a person couldn't make
                        // it either, so it's put back and skipped.
                        a.editor.scene.selection = kept;
                    }
                    continue;
                }
                None => lines[rng.below(lines.len())].clone(),
            }
        } else {
            lines[rng.below(lines.len())].clone()
        };
        steps.push(step.clone());
        let ran = catch_unwind(AssertUnwindSafe(|| {
            a.execute(&step);
            close_result_windows(&mut a);
            a
        }));
        a = match ran {
            Ok(a) => a,
            Err(_) => return fail(&steps, "panics".into()),
        };
        for item in &a.editor.scene.items {
            if let Err(e) = item.mesh.validate() {
                return fail(&steps, format!("invalid mesh on {:?}: {e}", item.name));
            }
        }
        let bytes = match persistence::encode(&a.editor.scene) {
            Ok(bytes) => bytes,
            Err(e) => return fail(&steps, format!("can't save: {e}")),
        };
        match persistence::decode(&bytes).and_then(|s| persistence::encode(&s)) {
            Ok(again) if again == bytes => {}
            Ok(_) => return fail(&steps, "saves and reopens differently".into()),
            Err(e) => return fail(&steps, format!("doesn't reopen: {e}")),
        }
    }
    // Undo everything: the geometry must be the box we started with.
    let mut guard = 0;
    while a.editor.history.undo.len() > depth && guard < STEPS * 2 {
        a.execute("Undo");
        guard += 1;
    }
    if a.editor.scene.items != start.items {
        let what = differences(&start, &a.editor.scene);
        return fail(
            &steps,
            format!("undoing everything doesn't give back the start ({what})"),
        );
    }
    Ok(())
}

/// The lines a monkey can type: every contract command's example.
pub(crate) fn lines() -> Vec<String> {
    commands()
        .into_iter()
        .filter(|(name, _)| !SLOW.contains(name) && !LEFT_OUT.contains(name))
        .map(|(_, line)| line)
        .collect()
}

/// A failing session cut down to its shortest failing length, so the
/// last step listed is the one that broke it. Selections don't count:
/// they only set up the next step.
fn shortest(seed: u64, lines: &[String]) -> Option<String> {
    shortest_with(STEPS, |n| session(seed, n, lines))
}

/// The shortest run of `run(n)` that fails the same way the full run of
/// `steps` does (Astra P10-002: the first failing prefix was taken even
/// when it failed differently, so the report could name another bug).
/// A failure's kind is its first line up to any detail in brackets.
fn shortest_with(
    steps: usize,
    run: impl Fn(usize) -> std::result::Result<(), String>,
) -> Option<String> {
    let full = run(steps).err()?;
    let kind = |e: &str| {
        let first = e.lines().next().unwrap_or("");
        first.split(" (").next().unwrap_or(first).to_owned()
    };
    let wanted = kind(&full);
    Some(
        (1..steps)
            .find_map(|n| run(n).err().filter(|e| kind(e) == wanted))
            .unwrap_or(full),
    )
}

#[test]
fn a_shorter_run_counts_only_when_it_fails_the_same_way() {
    // Fails at 3 steps with an Undo problem, at 6 with the full run's.
    let run = |n: usize| match n {
        0..=2 => Ok(()),
        3..=5 => Err("seed 1: undo doesn't give back the start (x)\n  steps".to_owned()),
        _ => Err(format!("seed 1: doesn't reopen: bad\n  {n} steps")),
    };
    let found = shortest_with(8, run).unwrap();
    assert!(
        found.contains("doesn't reopen") && found.contains("6 steps"),
        "{found}"
    );
    // A passing run reports nothing.
    assert!(shortest_with(8, |_| Ok(())).is_none());
}

/// A known failing seed: the failure it must show (the kind, the first
/// line after `seed N: ` up to any detail in brackets) and why. A known
/// seed that fails some other way, or passes, is reported, so the list
/// can't hide a new bug or outlive its fix.
struct KnownSeed {
    seed: u64,
    kind: &'static str,
    why: &'static str,
}

/// Seeds that fail for a known reason, skipped until it's fixed. Empty
/// since 2026-12-16: seed 4966 (edge.addPoint's two undo steps) passes on
/// main `549e6d53f`, now that new commands change what the seed picks.
const KNOWN_SEEDS: &[KnownSeed] = &[];

/// The kind of a failure report: its first line without `seed N: ` and
/// without any detail in brackets.
fn failure_kind(report: &str) -> &str {
    let first = report.lines().next().unwrap_or("");
    let what = first.split_once(": ").map_or(first, |(_, w)| w);
    what.split(" (").next().unwrap_or(what)
}

/// What the run reports for `seed`, given its shortest failure (if any)
/// and the known list: `None` when there's nothing to report.
fn judge(seed: u64, failure: Option<String>, known: &[KnownSeed]) -> Option<String> {
    let entry = known.iter().find(|k| k.seed == seed);
    match (failure, entry) {
        (None, None) => None,
        (Some(f), None) => Some(f),
        (None, Some(k)) => Some(format!(
            "seed {seed} passes now ({}): delete it from KNOWN_SEEDS",
            k.why
        )),
        (Some(f), Some(k)) if failure_kind(&f) == k.kind => None,
        (Some(f), Some(k)) => Some(format!(
            "seed {seed} fails differently from its known failure \"{}\" ({}):\n{f}",
            k.kind, k.why
        )),
    }
}

#[test]
fn a_known_seed_must_fail_the_known_way() {
    let known = [KnownSeed {
        seed: 7,
        kind: "saves and reopens differently",
        why: "a test entry",
    }];
    let report = |what: &str| Some(format!("seed 7: {what}\n  steps:\n    Undo"));
    // The known failure is skipped, detail in brackets or not.
    assert_eq!(
        judge(7, report("saves and reopens differently"), &known),
        None
    );
    assert_eq!(
        judge(7, report("saves and reopens differently (x)"), &known),
        None
    );
    // Another failure on a known seed is reported, with both.
    let other = judge(7, report("can't save: bad"), &known).expect("reported");
    assert!(
        other.contains("fails differently") && other.contains("can't save"),
        "{other}"
    );
    // A known seed that passes is reported, so the entry comes off.
    let passes = judge(7, None, &known).expect("reported");
    assert!(passes.contains("passes now"), "{passes}");
    // Unknown seeds: failures are reported, passes are not.
    assert!(judge(8, report("panics"), &known).is_some());
    assert_eq!(judge(8, None, &known), None);
    assert_eq!(
        failure_kind("seed 12: invalid mesh on \"Box\": x (y)\n  steps"),
        "invalid mesh on \"Box\": x"
    );
}

/// Runs `count` seeds from `first`; panics listing every failing seed.
fn run_seeds(first: u64, count: u64) {
    let lines = lines();
    let failures: Vec<String> = (first..first + count)
        .filter_map(|seed| judge(seed, shortest(seed, &lines), KNOWN_SEEDS))
        .collect();
    assert!(
        failures.is_empty(),
        "\n{} of {count} monkey sessions failed:\n\n{}\n",
        failures.len(),
        failures.join("\n\n")
    );
}

/// The short run in every test pass, or one seed to replay
/// (`OPERANDI_MONKEY_SEED=<seed>`).
#[test]
fn monkey_sessions_keep_the_scene_sound() {
    match std::env::var("OPERANDI_MONKEY_SEED") {
        Ok(seed) => run_seeds(seed.parse().expect("a number"), 1),
        Err(_) => run_seeds(1, 24),
    }
}

/// The long run, for the nightly script: `OPERANDI_MONKEY_SEEDS` seeds
/// (default 500) after the short run's.
#[test]
#[ignore = "long run: OPERANDI_MONKEY_SEEDS=2000 cargo test --locked -p operandi-app monkey -- --ignored"]
fn monkey_sessions_long_run() {
    let count = std::env::var("OPERANDI_MONKEY_SEEDS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(500);
    run_seeds(1_000, count);
}

/// Regression (monkey seeds 2141, 2869): Unmerge copied the locked
/// elements' old numbers onto every piece, so the scene saved but
/// wouldn't reopen.
#[test]
fn unmerge_renumbers_locked_elements_so_the_scene_reopens() {
    let mut a = Setup::Edges.app();
    for line in ["edges.toCurve", "lock.sel", "layer.unmerge"] {
        a.execute(line);
    }
    assert!(a.editor.scene.items.len() > 1, "{}", a.status);
    let bytes = persistence::encode(&a.editor.scene).unwrap();
    persistence::decode(&bytes).expect("the unmerged scene reopens");
    let locked: usize = a
        .editor
        .scene
        .items
        .iter()
        .map(|i| i.elements.locked.edges.len())
        .sum();
    assert_eq!(locked, 2, "both locked edges are kept, on their pieces");
}

/// Regression (monkey seed 24 of 2026-11-21): after Instance, hide and
/// Center, the instance's hidden points stayed put but its source took the
/// moved ones, so the two saved different points and a reopen re-shared
/// them. The restored points now reach the whole instance group.
#[test]
fn center_after_instance_and_hide_keeps_the_group_one_shape() {
    let mut a = Setup::Polygons.app();
    for line in ["edge.split caps:false", "poly.haul offset:0.2"] {
        a.execute(line);
    }
    a.run(Command::Mode(Mode::Edge));
    a.editor.scene.selection.edges = vec![(5, 12), (6, 13), (11, 13)].into();
    for line in [
        "Instance",
        "hide.sel",
        "Smooth Shift Reset",
        "select.loop",
        "vert.center all",
    ] {
        a.execute(line);
        let bytes = persistence::encode(&a.editor.scene).unwrap();
        let again = persistence::encode(&persistence::decode(&bytes).unwrap()).unwrap();
        assert!(again == bytes, "saves and reopens the same after {line}");
    }
    let items = &a.editor.scene.items;
    assert_eq!(items.len(), 2);
    assert_eq!(items[1].instance_of, Some(items[0].id));
    assert_eq!(
        items[0].mesh.vertices, items[1].mesh.vertices,
        "the source and its instance show one shape"
    );
}

/// Regression (nightly monkey seeds 1232, 2239, 2026-11-27/28): a baked
/// rig's flat zero curves posed as -0.0 on reopening, where the scene had
/// saved 0.0, so the reopened scene saved differently.
#[test]
fn a_baked_rig_reopens_and_saves_the_same() {
    for setup in [Setup::Polygons, Setup::Points] {
        let mut a = setup.app();
        for line in [
            "operandi.acs.rigAdd height:1.8",
            "operandi.rig.constrain kind:position items:3 targets:4",
            "operandi.rig.bake items:3 start:0 end:24",
            "operandi.acs.guideMirror from:left",
        ] {
            a.execute(line);
            let bytes = persistence::encode(&a.editor.scene).unwrap();
            let again = persistence::encode(&persistence::decode(&bytes).unwrap()).unwrap();
            assert!(
                again == bytes,
                "{setup:?}, after {line}: reopens differently"
            );
        }
    }
}
