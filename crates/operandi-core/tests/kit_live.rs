//! Live sessions (helper protocol 2, live mode; Hydra H4) with stand-in
//! helpers: what goes to the helper, frames coming back (only the newest
//! kept), and a helper that crashes. The real Hydra helper's live test is
//! in operandi-cycles (`live_hydra_tests`).
use operandi_core::kit_live::{LiveSession, LiveState, LiveView};
use operandi_core::kit_render::KitRenderer;
use operandi_core::live_delta::Edit;
use operandi_core::render_snapshot::{F32s, Mesh, Snapshot, U32s};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-kit-live-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn renderer(dir: &Path, helper: PathBuf) -> KitRenderer {
    KitRenderer {
        id: "standin.live".into(),
        name: "live".into(),
        settings: Vec::new(),
        unavailable: None,
        kit_id: "standin".into(),
        kit_name: "Stand-in".into(),
        kit_dir: dir.to_path_buf(),
        label: "Stand-in".into(),
        outputs: vec!["combined".into()],
        command: None,
        live_command: None,
        ignores: Vec::new(),
        uses: Vec::new(),
        reads_snapshot: true,
        helper: Some(helper),
        timeout: Duration::from_secs(60),
        cancel_grace: Duration::from_secs(2),
        cache_dir: dir.join("cache"),
        env: Vec::new(),
        live: false,
        renderer_displacement: false,
        buttons: Vec::new(),
    }
}

fn script(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

fn view(width: u32) -> LiveView {
    LiveView {
        width,
        height: 2,
        eye: [0., 0., 4.],
        right: [1., 0., 0.],
        up: [0., 1., 0.],
        forward: [0., 0., -1.],
        orthographic: false,
        half: [0.5, 0.4],
        shift: [0., 0.],
        near: 0.1,
        far: 0.,
    }
}

fn snapshot(x: f32) -> Snapshot {
    Snapshot {
        meshes: vec![Mesh {
            id: 1,
            name: "Tri".into(),
            positions: F32s(vec![[x, 0., 0.], [1., 0., 0.], [0., 1., 0.]]),
            triangles: U32s(vec![[0, 1, 2]]),
            smooth: U32s(vec![[1]]),
            transform: operandi_core::render_snapshot::IDENTITY,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A Python stand-in that logs every command, and for each view draws two
/// pictures back to back (the first one stale before Operandi looks).
const PICTURES: &str = r#"
import json, os, struct, sys
folder = sys.argv[-1]
log = open(os.path.join(folder, "commands.log"), "a")
path = os.path.join(folder, "frames-1.bin")
cap = 64 * 8
with open(path, "wb") as f:
    head = bytearray(4096 + cap * 2)
    head[0:8] = b"OPHYLIV1"
    struct.pack_into("<IIQ", head, 8, 1, 2, cap)
    for k in range(2):
        struct.pack_into("<Q", head, 32 + 64 * k + 32, 4096 + cap * k)
    f.write(head)
print("frames: " + path, flush=True)
seq = 0
slot = 1
for line in sys.stdin:
    c = json.loads(line)
    log.write(line)
    log.flush()
    if c["cmd"] == "quit":
        break
    if c["cmd"] in ("scene", "update"):
        print("applied: %d" % c["seq"], flush=True)
        continue
    if c["cmd"] != "view":
        continue
    w, h = c["width"], c["height"]
    for shade in (10, 200):
        slot = 1 - slot
        seq += 2
        with open(path, "r+b") as f:
            at = 32 + 64 * slot
            f.seek(4096 + cap * slot)
            f.write(bytes([shade, shade, shade, 255]) * (w * h))
            f.write(struct.pack("<f", 3.5) * (w * h))
            f.seek(at)
            f.write(struct.pack("<QIIQQ", seq, w, h, c["seq"], 0))
            f.seek(at + 40)
            f.write(struct.pack("<I", 1))
        print("frame: %d %d" % (slot, seq), flush=True)
"#;

fn python() -> Option<PathBuf> {
    let found = std::process::Command::new("python3")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if found {
        Some(PathBuf::from("python3"))
    } else {
        eprintln!("skipped: no python3 for the stand-in helper");
        None
    }
}

#[test]
fn a_session_sends_the_scene_once_then_only_changes_and_keeps_the_newest_picture() {
    let Some(python) = python() else { return };
    let dir = folder("pictures");
    let helper = script(&dir, "live.py", PICTURES);
    let r = renderer(&dir, python.clone());
    let mut s = LiveSession::start_program(&python, &r, &[helper.to_str().unwrap()]).unwrap();
    assert_eq!(s.state(), LiveState::Starting);
    assert_eq!(s.send_scene(snapshot(0.)).unwrap(), Edit::Scene);
    assert!(s.send_view(&view(4)));
    // Both pictures arrive before anyone looks: only the second is kept.
    until("the second picture", || s.state() == LiveState::Running);
    let frame = loop {
        if let Some(f) = s.take_frame()
            && f.colour(0, 0)[0] == 200
        {
            break f;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!((frame.width, frame.height, frame.view_seq), (4, 2, 1));
    assert_eq!(frame.distance(3, 1), 3.5);
    assert!(s.take_frame().is_none(), "a picture is handed out once");
    // An edited mesh goes as an update; the same scene again sends nothing.
    let edit = s.send_scene(snapshot(0.5)).unwrap();
    assert!(
        matches!(&edit, Edit::Update(u) if u.meshes == [0]),
        "{edit:?}"
    );
    assert_eq!(s.send_scene(snapshot(0.5)).unwrap(), Edit::None);
    s.send_view(&view(8));
    until("the wider picture", || {
        s.take_frame().is_some_and(|f| f.width == 8)
    });
    let log_path = s.folder().join("commands.log");
    let log = std::fs::read_to_string(&log_path).unwrap();
    let cmds: Vec<String> = log
        .lines()
        .map(|l| {
            serde_json::from_str::<serde_json::Value>(l).unwrap()["cmd"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(cmds, ["scene", "view", "update", "view"]);
    // The first edit's folder is gone once the helper read it.
    until("the read folders to go", || {
        s.send_scene(snapshot(0.5)).unwrap();
        !s.folder().join("edit-1").exists()
    });
    let session_folder = s.folder().to_path_buf();
    drop(s);
    assert!(
        !session_folder.exists(),
        "the session cleans up after itself"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// Unix only: the stand-in crashes by sending itself SIGSEGV, which Windows
// has no equivalent of (the helper's crash wording comes from the signal).
#[cfg(unix)]
#[test]
fn a_crashing_helper_is_reported_and_never_takes_operandi_down() {
    let dir = folder("crash");
    let helper = script(
        &dir,
        "crash.sh",
        "#!/bin/sh\necho 'status: Starting'\nread line\necho 'Storm: the graphics card went away' >&2\nkill -SEGV $$\n",
    );
    let r = renderer(&dir, helper);
    let mut s = LiveSession::start(&r).unwrap();
    s.send_scene(snapshot(0.)).unwrap();
    until("the crash", || matches!(s.state(), LiveState::Exited(_)));
    let LiveState::Exited(why) = s.state() else {
        unreachable!()
    };
    assert!(why.contains("crashed"), "{why}");
    assert!(why.contains("the graphics card went away"), "{why}");
    // Sending to a helper that's gone does nothing.
    assert!(s.send_view(&view(4)));
    assert!(s.send_scene(snapshot(1.)).is_ok());
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_helper_that_cant_start_is_an_error_not_a_panic() {
    let dir = folder("missing");
    let r = renderer(&dir, dir.join("no-such-helper"));
    let err = LiveSession::start(&r).err().expect("no helper");
    assert!(err.contains("can't start its helper program"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
