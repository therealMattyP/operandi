//! Hidden-open probe (huge-scene plan, workstream E, step E3a).
//!
//! Before editable meshes can rest packed (the idle packer, E3e), code
//! that only reads a mesh must stop opening it: reading a packed slot
//! through `Deref` (`item.mesh.faces`) builds the whole open form, which
//! on a 20M-polygon mesh costs seconds and gigabytes. This probe finds
//! that code. It runs every undoable registry command (as the command
//! contract does) on a box beside a packed bystander mesh the command has
//! no business with, then saves, undoes and redoes, and records where each
//! read of the bystander through `Deref` came from (`mesh_slot::record_open_sites`).
//!
//! It is a report, not a check: today every editable mesh is open, so
//! these opens cost nothing yet. Run it with
//! `cargo test --locked --workspace -- hidden_opens_probe --ignored --nocapture`
//! (`OPERANDI_OPENS_REPORT=<file>` also writes the report there as
//! Markdown). E3b moves the readers it lists to `MeshSlot::read()`.
use crate::command_contract_tests::{SLOW, Setup, close_result_windows, commands};
use crate::*;
use operandi_core::mesh_slot::{record_open_sites, take_open_sites};
use operandi_core::persistence;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Sides and segments of the bystander sphere: 64 × 32 is 2,048
/// polygons, past `PACK_MIN_POLYGONS`, so it packs.
const BYSTANDER_SIDES: u32 = 64;
const BYSTANDER_SEGMENTS: u32 = 32;
/// Commands named per site in the report; the rest are counted.
const NAMED_PER_SITE: usize = 6;

/// The parts of one command's round, each recorded on its own.
const PHASES: [&str; 5] = ["run", "frame end", "save", "undo", "redo"];

/// A packed sphere item beside the setup's box. Added straight to the
/// scene (no command, no undo step) with the selection kept as it was,
/// so the box stays the active item. Returns the sphere's id.
fn add_bystander(a: &mut Operandi) -> u64 {
    let selection = a.editor.scene.selection.clone();
    a.editor.scene.new_mesh().expect("room for an item");
    let sphere = operandi_core::radial::globe_geometry(
        glam::DVec3::new(5., 0., 0.),
        operandi_core::radial::RadialParameters {
            radius: glam::DVec3::ONE,
            sides: BYSTANDER_SIDES,
            segments: BYSTANDER_SEGMENTS,
        },
    )
    .expect("a sphere");
    let item = a.editor.scene.items.last_mut().expect("the new mesh item");
    item.mesh = sphere.into();
    let id = item.id;
    assert!(item.mesh.pack(), "the bystander packs");
    a.editor.scene.selection = selection;
    id
}

/// One command's round: where the bystander was read in each phase.
fn round(line: &str, setup: Setup) -> BTreeMap<&'static str, BTreeMap<String, u64>> {
    let mut a = setup.app();
    add_bystander(&mut a);
    let mut found = BTreeMap::new();
    take_open_sites();
    let ran = catch_unwind(AssertUnwindSafe(|| {
        a.execute(line);
        close_result_windows(&mut a);
        found.insert(PHASES[0], take_open_sites());
        // What the app does at the end of every frame (main.rs).
        a.editor.shed_open_copies();
        a.editor.scene.pack_static();
        found.insert(PHASES[1], take_open_sites());
        let _ = persistence::encode(&a.editor.scene);
        found.insert(PHASES[2], take_open_sites());
        a.execute("Undo");
        found.insert(PHASES[3], take_open_sites());
        a.execute("Redo");
        found.insert(PHASES[4], take_open_sites());
    }));
    if ran.is_err() {
        take_open_sites();
    }
    found
}

/// For each phase and site: how many reads, and which commands made them.
type Report = BTreeMap<&'static str, BTreeMap<String, (u64, BTreeSet<String>)>>;

fn report_text(report: &Report, commands_run: usize) -> String {
    let mut out = format!(
        "# Hidden opens of a packed bystander mesh\n\n{commands_run} commands, \
         each in {} setups. A site is the first workspace function that read \
         the packed slot through `Deref`: each read opens it once it rests \
         packed.\n",
        Setup::ALL.len()
    );
    for phase in PHASES {
        let Some(sites) = report.get(phase) else {
            continue;
        };
        let mut sites: Vec<_> = sites.iter().collect();
        sites.sort_by_key(|(site, (_, names))| (std::cmp::Reverse(names.len()), *site));
        out += &format!("\n## {phase}: {} sites\n\n", sites.len());
        for (site, (count, names)) in sites {
            let named: Vec<_> = names.iter().take(NAMED_PER_SITE).cloned().collect();
            let more = names.len().saturating_sub(NAMED_PER_SITE);
            let more = if more > 0 {
                format!(" +{more} more")
            } else {
                String::new()
            };
            out += &format!(
                "- `{site}`: {count} reads, {} commands ({}{more})\n",
                names.len(),
                named.join(", ")
            );
        }
    }
    out
}

#[test]
#[ignore = "report for E3a; run by hand, see the file comment"]
fn hidden_opens_probe() {
    record_open_sites(true);
    let mut report = Report::new();
    let list = commands();
    for (name, line) in &list {
        for setup in Setup::ALL {
            if SLOW.contains(name) && !matches!(setup, Setup::Polygons) {
                continue;
            }
            for (phase, sites) in round(line, setup) {
                for (site, count) in sites {
                    let entry = report.entry(phase).or_default().entry(site).or_default();
                    entry.0 += count;
                    entry.1.insert((*name).to_owned());
                }
            }
        }
    }
    record_open_sites(false);
    let text = report_text(&report, list.len());
    println!("{text}");
    if let Some(path) = std::env::var_os("OPERANDI_OPENS_REPORT") {
        std::fs::write(path, &text).expect("report written");
    }
}

/// The probe's own plumbing: a packed bystander is found again when
/// something reads it through `Deref`, and not when nothing does.
#[test]
fn the_probe_sees_a_hidden_open_of_the_bystander() {
    let mut a = Setup::Polygons.app();
    let id = add_bystander(&mut a);
    record_open_sites(true);
    let _ = a.editor.scene.item(id).unwrap().mesh.read();
    assert!(take_open_sites().is_empty(), "read() opens nothing");
    let faces = a.editor.scene.item(id).unwrap().mesh.faces.len();
    assert_eq!(faces, (BYSTANDER_SIDES * BYSTANDER_SEGMENTS) as usize);
    let sites = take_open_sites();
    record_open_sites(false);
    let (site, count) = sites.iter().next().expect("one site");
    assert_eq!(*count, 1);
    // Windows test builds name the wrong function here (no debug info,
    // and the linker folds identical functions together: CI named
    // `cut_dialogs::dicer_rows`), so the site's name is checked elsewhere.
    // The probe itself is run on the Mac or Linux.
    if !cfg!(windows) {
        assert!(site.contains("hidden_opens_probe_tests"), "{site}");
    }
}

/// Commands that read another item's mesh on purpose (a cutter, a
/// transfer source, every mesh's statistics): reading the bystander is
/// their job, so they may open it.
const READS_OTHER_MESHES: &[&str] = &[
    "Transfer Normals",
    "operandi.statistics.rename",
    "operandi.vertMap.transfer",
    "poly.boolean",
    "poly.drill",
    "poly.solidDrill",
];

/// Every eighth command, in the Polygons setup: past the commands that
/// read other meshes on purpose, nothing reads the packed bystander
/// through `Deref`, while the command runs, at the frame's end, saving,
/// undoing or redoing (huge-scene E3b). The probe above covers them all.
#[test]
fn commands_leave_a_packed_bystander_unread() {
    record_open_sites(true);
    let mut found = Vec::new();
    for (name, line) in commands().into_iter().step_by(8) {
        if READS_OTHER_MESHES.contains(&name) || SLOW.contains(&name) {
            continue;
        }
        for (phase, sites) in round(&line, Setup::Polygons) {
            for site in sites.keys() {
                found.push(format!("{name} ({phase}): {site}"));
            }
        }
    }
    record_open_sites(false);
    assert!(
        found.is_empty(),
        "read the bystander:\n{}",
        found.join("\n")
    );
}
