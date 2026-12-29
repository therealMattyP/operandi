//! The selection's lists are shared between scene copies (shared_list.rs):
//! a command that doesn't change the selection must not copy them, in the
//! scene or in its undo step. Plus an opt-in probe of what a command costs
//! with millions of polygons selected.
use glam::DVec3;
use operandi_core::*;

/// A `columns` x `rows` quad grid as the only, active mesh, every polygon
/// selected.
fn all_selected(columns: u32, rows: u32) -> Editor {
    let mut mesh = Mesh::default();
    for j in 0..=rows {
        for i in 0..=columns {
            mesh.vertices.push(DVec3::new(i as f64, j as f64, 0.));
        }
    }
    for j in 0..rows {
        for i in 0..columns {
            let a = j * (columns + 1) + i;
            mesh.faces.push(Face {
                vertices: vec![a, a + 1, a + columns + 2, a + columns + 1],
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = (0..columns * rows).collect::<Vec<u32>>().into();
    e
}

/// Where a list's entries live: equal addresses mean one shared list.
fn address<T>(list: &[T]) -> *const T {
    list.as_ptr()
}

#[test]
fn a_command_that_leaves_the_selection_alone_copies_none_of_it() {
    let mut e = all_selected(16, 16);
    let selected = address(&e.scene.selection.faces);
    let steps = e.history.undo.len();
    for (k, command) in [
        Command::Rename("Renamed".into()),
        Command::Rename("Renamed again".into()),
    ]
    .into_iter()
    .enumerate()
    {
        e.dispatch(command).unwrap();
        assert_eq!(
            e.history.undo.len(),
            steps + k + 1,
            "the command made an undo step"
        );
        let step = e.history.undo.last().unwrap();
        assert_eq!(address(&e.scene.selection.faces), selected, "scene");
        assert_eq!(address(&step.before.selection.faces), selected, "before");
        assert_eq!(address(&step.after.selection.faces), selected, "after");
    }
    // A command that changes only the selection leaves the item list
    // shared with the step before it.
    let items = address(&e.scene.items);
    e.dispatch(Command::Selection(SelectionOperation::Invert))
        .unwrap();
    let step = e.history.undo.last().unwrap();
    assert!(e.scene.selection.faces.is_empty());
    assert_eq!(address(&e.scene.items), items, "scene items");
    assert_eq!(address(&step.before.items), items, "items before");
    assert_eq!(address(&step.after.items), items, "items after");
    e.dispatch(Command::Undo).unwrap();
    // Undo and redo hand the same list back.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(address(&e.scene.selection.faces), selected, "undo");
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(address(&e.scene.selection.faces), selected, "redo");
    assert_eq!(e.scene.selection.faces.len(), 256);
}

/// `PROBE_POLYGONS` (default 13 million, the tester's motorbike) polygons
/// selected; what copying and comparing the scene and running a command
/// that doesn't touch the selection then cost. Run with
/// `cargo test --release --locked --workspace -- selection_lists_shared::probe --ignored --nocapture`.
/// Changing one item copies that item's data and no other (`Item`): the
/// undo step's two scenes share every item the command left alone.
#[test]
fn a_command_that_changes_one_item_copies_only_that_item() {
    let mut e = Editor::default();
    for _ in 0..4 {
        e.dispatch(Command::NewMesh).unwrap();
    }
    e.dispatch(Command::Rename("Renamed".into())).unwrap();
    let step = e.history.undo.last().unwrap();
    assert_eq!(step.before.items.len(), 4);
    let changed: Vec<usize> = (0..4)
        .filter(|&k| !Item::same(&step.before.items[k], &step.after.items[k]))
        .collect();
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert_eq!(step.after.items[changed[0]].name, "Renamed");
    // And the scene shares them all with the step's end.
    assert!((0..4).all(|k| Item::same(&e.scene.items[k], &step.after.items[k])));
}

#[test]
#[ignore = "opt-in timing probe"]
fn probe_command_cost_with_everything_selected() {
    let polygons: u32 = std::env::var("PROBE_POLYGONS")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(13_000_000);
    let columns = 4000;
    let mut e = all_selected(columns, polygons / columns);
    let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1000.;
    const ROUNDS: usize = 10;

    let t = std::time::Instant::now();
    for _ in 0..ROUNDS {
        std::hint::black_box(e.scene.clone());
    }
    println!("SCENE COPY ms {:.3}", ms(t) / ROUNDS as f64);

    let copy = e.scene.clone();
    let t = std::time::Instant::now();
    for _ in 0..ROUNDS {
        assert!(std::hint::black_box(&e.scene) == std::hint::black_box(&copy));
    }
    println!("SCENE COMPARE ms {:.3}", ms(t) / ROUNDS as f64);
    drop(copy);

    let before = e.undo_memory_bytes();
    // The first command after a selection change pays for checking the
    // selection once; the ones after it show the steady cost.
    let t = std::time::Instant::now();
    e.dispatch(Command::Rename("First".into())).unwrap();
    println!("FIRST RENAME COMMAND ms {:.3}", ms(t));
    let t = std::time::Instant::now();
    for k in 1..ROUNDS {
        e.dispatch(Command::Rename(format!("Name {k}"))).unwrap();
    }
    println!("RENAME COMMAND ms {:.3}", ms(t) / (ROUNDS - 1) as f64);
    println!(
        "UNDO BYTES COUNTED PER STEP {}",
        (e.undo_memory_bytes() - before) / ROUNDS
    );
    println!(
        "SELECTION BYTES {} (x2 per step when copied)",
        e.scene.selection.faces.len() * 4
    );
}

/// The most memory this process has held so far, in MB (Linux only; 0
/// elsewhere).
fn peak_memory_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            let line = s.lines().find(|l| l.starts_with("VmHWM:"))?;
            line.split_whitespace().nth(1)?.parse::<u64>().ok()
        })
        .map_or(0, |kb| kb / 1024)
}

/// Select All and Invert on `PROBE_POLYGONS` polygons (default 13
/// million), nothing selected to start with: time and how far the
/// memory peak rises. Run like the probe above, with
/// `selection_lists_shared::probe_select_all`.
#[test]
#[ignore = "opt-in timing probe"]
fn probe_select_all_and_invert() {
    let polygons: u32 = std::env::var("PROBE_POLYGONS")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(13_000_000);
    let columns = 4000;
    let mut e = all_selected(columns, polygons / columns);
    e.scene.selection.faces = Vec::new().into();
    let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1000.;
    for (name, operation) in [
        ("SELECT ALL", SelectionOperation::All),
        ("INVERT", SelectionOperation::Invert),
        ("SELECT ALL AGAIN", SelectionOperation::All),
    ] {
        let before = peak_memory_mb();
        let t = std::time::Instant::now();
        e.dispatch(Command::Selection(operation)).unwrap();
        println!(
            "{name} ms {:.1}, peak memory +{} MB (to {} MB), {} selected",
            ms(t),
            peak_memory_mb() - before,
            peak_memory_mb(),
            e.scene.selection.faces.len()
        );
    }
}

/// `PROBE_ITEMS` (default 100,000) small meshes in one scene: what
/// copying and comparing the scene and running a command cost when it is
/// the item count that is large.
#[test]
#[ignore = "opt-in timing probe"]
fn probe_command_cost_with_many_items() {
    let items: usize = std::env::var("PROBE_ITEMS")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(100_000);
    let mut e = all_selected(2, 2);
    let first = e.scene.items[0].clone();
    for k in 1..items {
        let mut item = first.clone();
        item.id = e.scene.next_id;
        item.name = format!("Mesh {k}");
        e.scene.next_id += 1;
        e.scene.items.push(item);
    }
    e.synchronize_identities().unwrap();
    let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1000.;
    const ROUNDS: usize = 5;
    println!(
        "ITEM BYTES {} x {items}",
        std::mem::size_of::<operandi_core::ItemData>()
    );
    let t = std::time::Instant::now();
    for _ in 0..ROUNDS {
        std::hint::black_box(e.scene.clone());
    }
    println!("SCENE COPY ms {:.2}", ms(t) / ROUNDS as f64);
    let copy = e.scene.clone();
    let t = std::time::Instant::now();
    for _ in 0..ROUNDS {
        assert!(std::hint::black_box(&e.scene) == std::hint::black_box(&copy));
    }
    println!("SCENE COMPARE ms {:.2}", ms(t) / ROUNDS as f64);
    drop(copy);
    let before = peak_memory_mb();
    let t = std::time::Instant::now();
    e.dispatch(Command::Rename("First".into())).unwrap();
    println!("FIRST RENAME COMMAND ms {:.2}", ms(t));
    // OPERANDI_PROBE_ROUNDS: more rounds, long enough to sample.
    let rounds = std::env::var("OPERANDI_PROBE_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(ROUNDS);
    let t = std::time::Instant::now();
    for k in 0..rounds {
        e.dispatch(Command::Rename(format!("Name {k}"))).unwrap();
    }
    println!("RENAME COMMAND ms {:.2}", ms(t) / rounds as f64);
    let step = e.history.undo.last().unwrap();
    println!(
        "LAST STEP NAMES ITS CHANGED ITEMS {:?} (undo steps {})",
        step.after.items.changed_since(&step.before.items),
        e.history.undo.len()
    );
    // A command that changes no item: a click's worth of work.
    let t = std::time::Instant::now();
    for k in 0..rounds {
        let mode = if k % 2 == 0 {
            Mode::Vertex
        } else {
            Mode::Polygon
        };
        e.dispatch(Command::Mode(mode)).unwrap();
    }
    println!("MODE COMMAND ms {:.2}", ms(t) / rounds as f64);
    println!(
        "PEAK MEMORY +{} MB over {ROUNDS} undo steps",
        peak_memory_mb() - before
    );
}
