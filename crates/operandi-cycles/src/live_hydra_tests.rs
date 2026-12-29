//! Hydra step H4: a live session with the real Hydra helper (Storm). The
//! view's camera, a moved item and an edited mesh each reach the next
//! picture. Needs the helper built (`scripts/build-hydra-helper.sh`), like
//! `kit_renderer_hydra_tests`; without it these say so and pass.
use super::*;
use operandi_core::camera_light::{LightKind, LightSettings};
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_live::{LiveFrame, LiveSession, LiveState, LiveView};
use operandi_core::kit_render::{self, KitRenderer};
use operandi_core::live_delta::Edit;
use operandi_core::{Command, Editor, Mesh, Transform};
use std::path::PathBuf;
use std::time::{Duration, Instant};
/// The helper in a built Hydra kit folder, for this platform
/// (`bin/<os>-<arch>/operandi-hydra`, `.exe` on Windows).
fn hydra_helper(kits: &std::path::Path) -> PathBuf {
    kits.join(format!(
        "hydra/bin/{}/operandi-hydra{}",
        operandi_core::kit_manifest::this_platform(),
        std::env::consts::EXE_SUFFIX
    ))
}

/// Where the Hydra helper builds (scripts/build-hydra-helper.sh): Apple
/// silicon Macs, x86_64 Linux and x64 Windows.
const HYDRA_PLATFORM: bool = cfg!(any(
    all(target_os = "macos", target_arch = "aarch64"),
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "windows", target_arch = "x86_64")
));

fn built_kit() -> Option<PathBuf> {
    let kits = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../development/hydra/kit");
    let helper = hydra_helper(&kits);
    if HYDRA_PLATFORM && helper.is_file() {
        Some(kits)
    } else {
        eprintln!("skipped: the Hydra helper isn't built (scripts/build-hydra-helper.sh)");
        None
    }
}

fn storm(kits: &std::path::Path) -> KitRenderer {
    let mut state = KitState::default();
    state.enabled.insert("hydra".into());
    let caches = std::env::temp_dir().join(format!("oc-live-caches-{}", std::process::id()));
    let report = kit_render::load(&kit_folder::discover(kits), &state, &caches);
    report
        .renderers
        .into_iter()
        .find(|r| r.id == "hydra.storm")
        .expect("the kit's Storm renderer")
}

/// A 1 m cube on the origin under a directional light, and a world.
fn lit_cube() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    e.scene
        .add_light(
            LightSettings::new(LightKind::Directional),
            Transform {
                rotation: DVec3::new(-50f64, 30., 0.).map(f64::to_radians),
                ..Default::default()
            },
        )
        .unwrap();
    e
}

/// Looking down −Z from `x`, 4 m back, at 64 × 48 pixels.
fn view_from(x: f64) -> LiveView {
    LiveView {
        width: 64,
        height: 48,
        eye: [x, 0., 4.],
        right: [1., 0., 0.],
        up: [0., 1., 0.],
        forward: [0., 0., -1.],
        orthographic: false,
        half: [0.4 * 64. / 48., 0.4],
        near: 0.1,
        far: 0.,
    }
}

fn snapshot_of(e: &Editor) -> operandi_core::render_snapshot::Snapshot {
    let view = View::perspective(DVec3::new(0., 0., 4.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4);
    snapshot::live(&e.scene, view, 64, 48).unwrap().0
}

/// The first picture that has drawn `view_seq` and `scene_seq`.
fn frame_for(s: &mut LiveSession, view_seq: u64, scene_seq: u64) -> LiveFrame {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        if let LiveState::Exited(why) = s.state() {
            panic!("the helper stopped: {why}");
        }
        if let Some(f) = s.take_frame()
            && f.view_seq >= view_seq
            && f.scene_seq >= scene_seq
        {
            return f;
        }
        assert!(
            Instant::now() < until,
            "no picture for view {view_seq} scene {scene_seq} ({:?})",
            s.last_error()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Pixels where geometry drew (the world fills the rest of the colour).
fn covered(f: &LiveFrame) -> usize {
    (0..f.height)
        .flat_map(|y| (0..f.width).map(move |x| (x, y)))
        .filter(|&(x, y)| f.distance(x, y) < 1e3)
        .count()
}

#[test]
fn a_live_storm_session_follows_the_camera_and_the_scene() {
    let Some(kits) = built_kit() else { return };
    let renderer = storm(&kits);
    let mut e = lit_cube();
    let mut s = LiveSession::start(&renderer).unwrap();
    assert_eq!(s.send_scene(snapshot_of(&e)).unwrap(), Edit::Scene);
    assert!(s.send_view(&view_from(0.)));
    // The same view again sends nothing.
    assert!(!s.send_view(&view_from(0.)));
    let started = Instant::now();
    let first = frame_for(&mut s, 1, 1);
    eprintln!("first picture after {:?}", started.elapsed());
    assert_eq!((first.width, first.height), (64, 48));
    assert_eq!(s.state(), LiveState::Running);
    // The cube covers the centre, lit, and its front face is 3.5 m away.
    let centre = first.colour(32, 24);
    assert!(centre[3] > 250, "covered: {centre:?}");
    assert!(
        u32::from(centre[0]) + u32::from(centre[1]) + u32::from(centre[2]) > 10,
        "lit: {centre:?}"
    );
    let d = first.distance(32, 24);
    assert!(
        (d - 3.5).abs() < 0.02,
        "the cube's face is 3.5 m away, not {d}"
    );
    assert_eq!(
        first.distance(1, 1),
        f32::MAX,
        "nothing drawn in the corner"
    );

    // The camera moves: a different picture, the cube off to the left.
    s.send_view(&view_from(0.8));
    let moved_view = frame_for(&mut s, 2, 1);
    assert_ne!(moved_view.rgba, first.rgba);
    let column = |f: &LiveFrame| {
        let xs: Vec<u32> = (0..64).filter(|&x| f.distance(x, 24) < 1e3).collect();
        xs.iter().sum::<u32>() as f64 / xs.len().max(1) as f64
    };
    assert!(
        column(&moved_view) < column(&first) - 3.,
        "the cube moved left in the picture: {} then {}",
        column(&first),
        column(&moved_view)
    );

    // The item moves: only its transform goes, and the cube follows.
    s.send_view(&view_from(0.));
    e.scene.active_mut().unwrap().transform.translation = DVec3::new(-1.2, 0., 0.);
    match s.send_scene(snapshot_of(&e)).unwrap() {
        Edit::Update(u) => {
            assert!(u.meshes.is_empty(), "{u:?}");
            assert_eq!(u.transforms.len(), 1);
        }
        other => panic!("expected an update, got {other:?}"),
    }
    let moved_item = frame_for(&mut s, 3, 2);
    assert!(moved_item.distance(32, 24) > 1e3, "the centre is empty now");
    assert!(column(&moved_item) < 26., "the cube is to the left");

    // The mesh is edited (twice as big): the mesh alone goes, whole.
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(2.), 0)
        .unwrap()
        .into();
    match s.send_scene(snapshot_of(&e)).unwrap() {
        Edit::Update(u) => assert_eq!(u.meshes, vec![0]),
        other => panic!("expected an update, got {other:?}"),
    }
    let bigger = frame_for(&mut s, 3, 3);
    assert!(covered(&bigger) > covered(&moved_item) * 2, "the cube grew");
    // Nothing changed: nothing is sent.
    assert_eq!(s.send_scene(snapshot_of(&e)).unwrap(), Edit::None);
    drop(s);
}

#[test]
fn a_paused_storm_session_draws_nothing_until_it_resumes() {
    let Some(kits) = built_kit() else { return };
    let renderer = storm(&kits);
    assert!(renderer.live, "the Hydra kit declares live = true");
    let e = lit_cube();
    let mut s = LiveSession::start(&renderer).unwrap();
    s.send_scene(snapshot_of(&e)).unwrap();
    s.send_view(&view_from(0.));
    frame_for(&mut s, 1, 1);
    // Paused (the Preview's Pause): a new camera draws nothing.
    s.set_paused(true);
    assert!(s.send_view(&view_from(0.5)));
    let quiet = Instant::now() + Duration::from_millis(800);
    while Instant::now() < quiet {
        assert!(
            s.take_frame().is_none_or(|f| f.view_seq < 2),
            "drew while paused"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(s.last_error().is_none(), "{:?}", s.last_error());
    // Resumed: the newest camera draws.
    s.set_paused(false);
    let f = frame_for(&mut s, 2, 1);
    assert_eq!(f.view_seq, 2);
    assert!(s.last_error().is_none(), "{:?}", s.last_error());
}
