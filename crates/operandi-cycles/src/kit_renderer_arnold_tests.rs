//! Arnold through the Hydra kit (Hydra H6): with the Arnold kit installed
//! and on, the Hydra kit offers Arnold, and a snapshot of a red, lit cube
//! renders with it. Arnold is closed source and each user installs it;
//! the Arnold kit (its own repository, operandi-kit-arnold) carries only
//! the Hydra plug-in, and Operandi hands the Hydra helper the plug-in
//! folder and Arnold's library (`kit_hydra`). These need the Hydra kit
//! built (`scripts/build-hydra-helper.sh`), the Arnold kit built (its
//! `scripts/build.sh`; found in `OPERANDI_ARNOLD_KIT`, else in
//! `operandi-kit-arnold/kit/arnold` next to this checkout) and Arnold
//! installed (found where the kit looks, or in `ARNOLD_SDK`); without
//! them they say so and pass. Without an Arnold licence Arnold draws a
//! watermark, which these allow.
use super::*;
use operandi_core::camera_light::{LightKind, LightSettings};
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_render::{self, KitRenderer};
use operandi_core::kits::kit_hydra;
use operandi_core::shader_tree::NodeKind;
use operandi_core::{Command, Editor, Mesh, Transform};
use std::path::PathBuf;

/// The Arnold kit's folder, when it is built.
fn arnold_kit() -> Option<PathBuf> {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let kit = std::env::var_os("OPERANDI_ARNOLD_KIT")
        .map(PathBuf::from)
        .or_else(|| {
            // Next to this checkout (~/Developer/operandi-kit-arnold).
            let parent = std::fs::canonicalize(&repo).ok()?.parent()?.to_path_buf();
            Some(parent.join("operandi-kit-arnold/kit/arnold"))
        })?;
    kit.join("usd-plugins/hdArnold/resources/plugInfo.json")
        .is_file()
        .then_some(kit)
}

/// A Kits folder with the built Hydra kit and the Arnold kit, when both
/// are built.
pub(super) fn kit_with_arnold() -> Option<PathBuf> {
    let hydra = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../development/hydra/kit/hydra");
    let helper = hydra.join(format!(
        "bin/{}/operandi-hydra{}",
        operandi_core::kit_manifest::this_platform(),
        std::env::consts::EXE_SUFFIX
    ));
    let (Some(arnold), true) = (arnold_kit(), helper.is_file()) else {
        eprintln!(
            "skipped: needs the Hydra kit (scripts/build-hydra-helper.sh) and the \
             Arnold kit (operandi-kit-arnold's scripts/build.sh, or OPERANDI_ARNOLD_KIT)"
        );
        return None;
    };
    let kits = std::env::temp_dir().join(format!("oc-arnold-kits-{}", std::process::id()));
    if !kits.is_dir() {
        std::fs::create_dir_all(&kits).unwrap();
        link(&std::fs::canonicalize(hydra).unwrap(), &kits.join("hydra"));
        link(
            &std::fs::canonicalize(arnold).unwrap(),
            &kits.join("arnold"),
        );
    }
    if let Some(sdk) = std::env::var_os("ARNOLD_SDK") {
        kit_hydra::set_library_folders([("arnold_folder".to_owned(), PathBuf::from(sdk))].into());
    }
    Some(kits)
}

#[cfg(unix)]
fn link(from: &std::path::Path, to: &std::path::Path) {
    let _ = std::os::unix::fs::symlink(from, to);
}
#[cfg(windows)]
fn link(from: &std::path::Path, to: &std::path::Path) {
    let _ = std::os::windows::fs::symlink_dir(from, to);
}

pub(super) fn arnold(kits: &std::path::Path, caches: &std::path::Path) -> KitRenderer {
    let mut state = KitState::default();
    state.enabled.insert("hydra".into());
    state.enabled.insert("arnold".into());
    let report = kit_render::load(&kit_folder::discover(kits), &state, caches);
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    report
        .renderers
        .into_iter()
        .find(|r| r.id == "hydra.arnold")
        .expect("the Hydra kit offers Arnold once the Arnold kit is on")
}

/// Turning the Arnold kit off takes Arnold out of the Hydra kit's list.
#[test]
fn turning_the_arnold_kit_off_removes_arnold() {
    let Some(kits) = kit_with_arnold() else {
        return;
    };
    let caches = temp("off");
    let mut state = KitState::default();
    state.enabled.insert("hydra".into());
    let report = kit_render::load(&kit_folder::discover(&kits), &state, &caches);
    let ids: Vec<&str> = report.renderers.iter().map(|r| r.id.as_str()).collect();
    assert!(ids.contains(&"hydra.storm"), "{ids:?}");
    assert!(!ids.contains(&"hydra.arnold"), "{ids:?}");
    let _ = std::fs::remove_dir_all(&caches);
}

pub(super) fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oc-arnold-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A red 1 m cube on the origin, lit by one directional light.
fn red_lit_cube() -> Editor {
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
    for n in &mut e.scene.shader_tree.nodes {
        if let NodeKind::Material(m) = &mut n.kind {
            m.diffuse_color = [0.9, 0.1, 0.1];
        }
    }
    e
}

#[test]
fn the_hydra_kit_offers_arnold_with_its_settings() {
    let Some(kits) = kit_with_arnold() else {
        return;
    };
    let caches = temp("list");
    let renderer = arnold(&kits, &caches);
    assert_eq!(renderer.label, "Arnold (Hydra)");
    let keys: Vec<&str> = renderer.settings.iter().map(|s| s.key.as_str()).collect();
    for wanted in ["AA_samples", "GI_diffuse_depth"] {
        assert!(keys.contains(&wanted), "no {wanted} in {keys:?}");
    }
    assert!(
        renderer.outputs.iter().any(|o| o == "depth"),
        "{:?}",
        renderer.outputs
    );
    let _ = std::fs::remove_dir_all(&caches);
}

#[test]
fn the_hydra_kit_renders_a_red_lit_cube_with_arnold() {
    let Some(kits) = kit_with_arnold() else {
        return;
    };
    let out = temp("render");
    let renderer = arnold(&kits, &out.join("caches"));
    let e = red_lit_cube();
    let meshes = scene_meshes(&e.scene).unwrap();
    let view = View::perspective(DVec3::new(0., 0., 4.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4);
    let settings = final_settings(&e.scene, 64, 48, view, &[]);
    let names = vec!["combined".to_owned()];
    let prepared = snapshot::prepare(&e.scene, &meshes, &settings, &names);
    let control = RenderControl::default();
    let image =
        kit_renderer::render(&renderer, prepared, &meshes, &settings, None, &control).unwrap();
    assert_eq!((image.width, image.height), (64, 48));
    // Not blank: the cube covers the centre and is lit.
    let centre = &image.rgba[(24 * 64 + 32) * 4..(24 * 64 + 32) * 4 + 4];
    assert!(centre[3] > 0.99, "the cube covers the centre: {centre:?}");
    // The material's base colour comes through: red, not grey.
    assert!(
        centre[0] > 0.05 && centre[0] > 3. * centre[1] && centre[0] > 3. * centre[2],
        "the cube is red: {centre:?}"
    );
    let _ = std::fs::remove_dir_all(&out);
}

/// A live session draws with Arnold too, red, and follows the camera.
/// Ignored: the first picture comes (red, with depth), but after a camera
/// move Arnold renders the new view (its log says so) while the colour
/// buffer the helper reads stays empty, so the view would go blank. Until
/// that's found, the 3D view's live mode stays Storm only (Hydra H6,
/// SPEC question HYD-H6-Q1). Run with
/// `cargo test --workspace -- a_live_arnold --ignored`.
#[test]
#[ignore]
fn a_live_arnold_session_draws_the_red_cube_and_follows_the_camera() {
    use operandi_core::kit_live::{LiveFrame, LiveSession, LiveState, LiveView};
    use std::time::{Duration, Instant};
    let Some(kits) = kit_with_arnold() else {
        return;
    };
    let caches = temp("live");
    let renderer = arnold(&kits, &caches);
    let e = red_lit_cube();
    let view_from = |x: f64| LiveView {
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
    };
    // Arnold checks for a licence before its first picture (about 10 s
    // without one), then draws progressively. A frame other than
    // `unlike`, for `view_seq` or later, with the cube covering the centre.
    let frame_for = |s: &mut LiveSession, view_seq: u64, unlike: &Vec<u8>| -> LiveFrame {
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            if let LiveState::Exited(why) = s.state() {
                panic!("the helper stopped: {why}");
            }
            if let Some(f) = s.take_frame()
                && f.view_seq >= view_seq
                && f.colour(32, 24)[3] > 250
                && f.rgba != *unlike
            {
                return f;
            }
            assert!(Instant::now() < until, "no picture ({:?})", s.last_error());
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let view = View::perspective(DVec3::new(0., 0., 4.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4);
    let mut s = LiveSession::start(&renderer).unwrap();
    s.send_scene(snapshot::live(&e.scene, view, 64, 48).unwrap().0)
        .unwrap();
    s.send_view(&view_from(0.));
    let first = frame_for(&mut s, 1, &Vec::new());
    let centre = first.colour(32, 24);
    assert!(
        centre[0] > 20 && u32::from(centre[0]) > 2 * u32::from(centre[1]),
        "the cube is red: {centre:?}"
    );
    s.send_view(&view_from(0.8));
    // Arnold restarts after the move: a new picture comes.
    let moved = frame_for(&mut s, 2, &first.rgba);
    let d = moved.distance(32, 24);
    assert!(d > 3. && d < 5., "Arnold's depth reaches the view: {d}");
    drop(s);
    let _ = std::fs::remove_dir_all(&caches);
}
