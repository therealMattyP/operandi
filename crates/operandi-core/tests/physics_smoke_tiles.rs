//! A fine, wide smoke domain (physics plan section 12): past 256³ when
//! only the smoke in it costs, its frames kept in tiles, written as sparse
//! `.vdb` files that the domain's volume shows and Export writes. Names
//! and limits are Operandi's own provisional ones (PHYS-Q47).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_burner(e: &mut Editor, at: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Burner".into();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.1))
        .unwrap()
        .into();
    item.transform.translation = at;
    item.id
}

/// A 6 × 1 × 6 m domain at the origin with 1 cm voxels (600 × 100 × 600,
/// past 256³) and a small burner near two opposite corners, simulated to
/// frame 3. Gives the editor and the domain.
fn two_burners() -> (Editor, u64) {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.smoke.add position:[0,0,0]");
    let d = e.scene.smoke_domains().next().unwrap().id;
    for set in [
        "grow value:off",
        "size value:[6,1,6]",
        "voxelSize value:0.01",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.smoke.set item:{d} attr:{set}"),
        );
    }
    for at in [dvec3(-2.6, 0.2, -2.6), dvec3(2.6, 0.7, 2.6)] {
        let b = add_burner(&mut e, at);
        ok(&mut e, &format!("operandi.physics.smoke.source item:{b}"));
    }
    ok(&mut e, "operandi.physics.simulate frame:3");
    let t = e.scene.time.rate.tick_of(3);
    e.set_current_time(t, false).unwrap();
    (e, d)
}

/// The fine domain simulates; its frame, too wide for one dense box, is
/// written as a sparse file round both burners and shown from that file.
#[test]
fn a_fine_wide_domain_simulates_and_shows_its_smoke() {
    let (mut e, d) = two_burners();
    let file = e
        .scene
        .smoke_files
        .get(d)
        .expect("frame 3 is written")
        .clone();
    let [lo, hi] = volume_bricks::file_bounds(&file, "").unwrap();
    assert!(lo.x < -2.4 && lo.z < -2.4, "round the first burner: {lo}");
    assert!(hi.x > 2.4 && hi.z > 2.4, "round the second burner: {hi}");
    assert!(
        volume_memory::voxels(&file).is_none(),
        "too wide to hand over dense: the file is read"
    );
    let bricks = volume_bricks::load(&file, &volume_bricks::LoadOptions::default()).unwrap();
    assert!(bricks.bricks > 0);
    assert!(
        bricks.bricks < 2000,
        "only the bricks round the burners: {}",
        bricks.bricks
    );
    let shown = e.evaluated(Purpose::Final);
    let volume = shown.item(d).unwrap().volume.as_deref().unwrap();
    assert_eq!(std::path::Path::new(&volume.file), file.as_path());
    drop(shown);

    let dir = std::env::temp_dir().join(format!("operandi-smoke-tiles-{}", std::process::id()));
    ok(
        &mut e,
        &format!(
            "operandi.physics.smoke.export item:{d} folder:{}",
            dir.display()
        ),
    );
    let last = dir.join("Smoke Domain").join("Smoke Domain.0003.vdb");
    assert_eq!(volume_bricks::file_bounds(&last, "").unwrap(), [lo, hi]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A match-sized domain: 5 × 10 × 5 cm at a fifth of a millimetre
/// (250 × 500 × 250, past 256³) is taken, and the Voxel Size goes no finer
/// than a tenth of a millimetre.
#[test]
fn a_match_sized_domain_takes_a_fifth_of_a_millimetre() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.physics.smoke.add position:[0,0,0]");
    let d = e.scene.smoke_domains().next().unwrap().id;
    for set in ["size value:[0.05,0.1,0.05]", "voxelSize value:0.0002"] {
        ok(
            &mut e,
            &format!("operandi.physics.smoke.set item:{d} attr:{set}"),
        );
    }
    let domain = e.scene.item(d).unwrap().smoke_domain().unwrap();
    assert_eq!(domain.dims(), [250, 500, 250]);
    let finer = command_line::run_line(
        &mut e,
        &format!("operandi.physics.smoke.set item:{d} attr:voxelSize value:0.00005"),
    )
    .expect("headless");
    assert!(finer.is_err(), "finer than a tenth of a millimetre");
}
