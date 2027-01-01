//! Renderer kits, slice A (kit API 3; docs/guide/src/kits/renderers.md): the
//! `[[renderer]]` manifest table, the renderer table and Renderer choice,
//! a scene naming a missing renderer, and helper protocol 2 with stand-in
//! helpers.
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_manifest::{KIT_API_VERSION, KitManifest};
#[cfg(unix)]
use operandi_core::kit_render::KitRenderer;
use operandi_core::kit_render::{self, HelperLine};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
#[cfg(unix)]
use std::time::Duration;

/// The renderer table is one per process: tests that set it take turns.
pub(crate) static TABLE: Mutex<()> = Mutex::new(());

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "operandi-kit-renderers-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn manifest(api: u32, renderer: &str) -> String {
    format!(
        r#"
[kit]
id = "moon"
name = "Moon Renderer"
version = "0.1.0"
api_version = {api}
licence = "Apache-2.0"

[[renderer]]
{renderer}
"#
    )
}

const GOOD: &str = r#"name = "moonray"
label = "MoonRay"
outputs = ["depth", "normal"]
timeout_seconds = 3600
cancel_grace_seconds = 2

[renderer.helper]
macos-aarch64 = "bin/macos-aarch64/moon-helper"
linux-x86_64 = "bin/linux-x86_64/moon-helper"
"#;

#[test]
fn an_api_3_renderer_parses_with_its_defaults() {
    assert_eq!(KIT_API_VERSION, 3);
    let m = KitManifest::parse(&manifest(3, GOOD)).unwrap();
    let r = &m.renderers[0];
    assert_eq!(r.label, "MoonRay");
    assert_eq!(r.snapshot, "ors");
    assert_eq!(r.output_names(), ["combined", "depth", "normal"]);
    assert_eq!(r.cancel_grace_seconds, 2);
    let plain = KitManifest::parse(&manifest(
        3,
        "name = \"plain\"\nlabel = \"Plain\"\n\n[renderer.helper]\nany = \"run.sh\"\n",
    ))
    .unwrap();
    let p = &plain.renderers[0];
    assert_eq!(p.output_names(), ["combined"]);
    assert_eq!((p.timeout_seconds, p.cancel_grace_seconds), (86400, 5));
}

#[test]
fn bad_renderer_tables_are_refused_naming_the_field() {
    let cases = [
        (manifest(2, GOOD), "renderers need kit API 3"),
        (manifest(1, GOOD), "renderers need kit API 3"),
        (
            manifest(3, &GOOD.replace("label", "lable")),
            "unknown field",
        ),
        (
            manifest(3, &GOOD.replace("\"normal\"", "\"normals\"")),
            "unknown output \"normals\"",
        ),
        (
            manifest(
                3,
                &GOOD.replace(
                    "name = \"moonray\"",
                    "name = \"moonray\"\nsnapshot = \"usd\"",
                ),
            ),
            "snapshot = \"usd\" isn't available yet; use \"ors\"",
        ),
        (manifest(3, &GOOD.replace("MoonRay", " ")), "needs a label"),
        (
            manifest(3, &GOOD.replace("\"moonray\"", "\"Moon Ray\"")),
            "name must be",
        ),
        (
            manifest(
                3,
                &GOOD.replace("cancel_grace_seconds = 2", "cancel_grace_seconds = 99"),
            ),
            "cancel_grace_seconds must be 0 to 60",
        ),
        (
            manifest(
                3,
                &GOOD.replace("timeout_seconds = 3600", "timeout_seconds = 0"),
            ),
            "timeout_seconds must be",
        ),
        (
            manifest(
                3,
                &GOOD.replace("bin/linux-x86_64/moon-helper", "../moon-helper"),
            ),
            "inside the kit folder",
        ),
    ];
    for (text, want) in cases {
        let e = KitManifest::parse(&text).unwrap_err();
        assert!(e.contains(want), "wanted {want:?}, got {e:?}");
    }
    let twice = format!("{}\n[[renderer]]\n{GOOD}", manifest(3, GOOD));
    assert!(
        KitManifest::parse(&twice)
            .unwrap_err()
            .contains("Two renderers are named")
    );
}

#[test]
fn api_1_and_2_kits_still_load() {
    for api in [1, 2] {
        let text = format!(
            "[kit]\nid = \"old\"\nname = \"Old\"\nversion = \"1\"\napi_version = {api}\nlicence = \"MIT\"\n"
        );
        let m = KitManifest::parse(&text).unwrap();
        assert!(m.renderers.is_empty());
    }
}

/// A kit folder with `manifest`, its helper (when `helper` is given) at
/// this machine's path, turned on.
fn kit_with(
    root: &Path,
    manifest: &str,
    helper: Option<&str>,
) -> (Vec<kit_folder::FoundKit>, KitState) {
    let kits = root.join("Kits");
    let dir = kits.join("moon");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("kit.toml"), manifest).unwrap();
    if let Some(script) = helper {
        let path = dir.join("run.sh");
        std::fs::write(&path, script).unwrap();
        make_executable(&path);
    }
    let mut state = KitState::default();
    state.enabled.insert("moon".into());
    (kit_folder::discover(&kits), state)
}

fn make_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[test]
fn a_platform_without_a_helper_loads_as_not_available() {
    let root = temp_dir("noplatform");
    let text = manifest(
        3,
        "name = \"moonray\"\nlabel = \"MoonRay\"\n\n[renderer.helper]\nwindows-aarch64 = \"bin/x.exe\"\n",
    );
    if operandi_core::kit_manifest::this_platform() == "windows-aarch64" {
        return;
    }
    let (found, state) = kit_with(&root, &text, None);
    let report = kit_render::load(&found, &state, &root.join("caches"));
    let r = &report.renderers[0];
    assert_eq!(r.id, "moon.moonray");
    assert!(r.helper.is_none());
    assert_eq!(r.choice_label(), "MoonRay (not available on this computer)");
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    kit_render::set_kit_renderers(report.renderers);
    let e = kit_render::check("moon.moonray").unwrap_err();
    assert!(e.starts_with("MoonRay has no helper for "), "{e}");
    kit_render::set_kit_renderers(Vec::new());
}

#[test]
fn turning_the_kit_on_and_off_adds_and_removes_the_choice() {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let root = temp_dir("onoff");
    let text = manifest(
        3,
        "name = \"moonray\"\nlabel = \"MoonRay\"\n\n[renderer.helper]\nany = \"run.sh\"\n",
    );
    let (found, mut state) = kit_with(&root, &text, Some("#!/bin/sh\nexit 0\n"));
    let on = kit_render::load(&found, &state, &root.join("caches"));
    assert!(on.problems.is_empty(), "{:?}", on.problems);
    kit_render::set_kit_renderers(on.renderers);
    let ids: Vec<String> = kit_render::choices("cycles")
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(ids, ["cycles", "moon.moonray"]);
    assert!(kit_render::check("moon.moonray").is_ok());
    state.enabled.clear();
    kit_render::set_kit_renderers(kit_render::load(&found, &state, &root.join("caches")).renderers);
    let choices = kit_render::choices("moon.moonray");
    assert_eq!(choices.len(), 2);
    assert!(choices[1].missing && choices[1].id == "moon.moonray");
    let e = kit_render::check("moon.moonray").unwrap_err();
    assert_eq!(
        e,
        "This scene renders with moon.moonray, from a kit that isn't installed or is turned off. Turn the kit on, or pick another renderer."
    );
}

#[test]
fn a_scene_naming_a_missing_renderer_round_trips_unchanged() {
    use operandi_core::persistence::{decode as load_scene_bytes, encode as save_scene_bytes};
    let mut scene = operandi_core::Scene::default();
    scene.render.renderer = "gone_kit.fancy_renderer".into();
    let bytes = save_scene_bytes(&scene).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(
        text.contains("\"version\": 70"),
        "{}",
        &text[..200.min(text.len())]
    );
    assert!(text.contains("\"renderer\": \"gone_kit.fancy_renderer\""));
    let back = load_scene_bytes(&bytes).unwrap();
    assert_eq!(back.render.renderer, "gone_kit.fancy_renderer");
    assert_eq!(save_scene_bytes(&back).unwrap(), bytes);
    // Cycles leaves the row out, and the file keeps its older version.
    let plain = save_scene_bytes(&operandi_core::Scene::default()).unwrap();
    let plain = String::from_utf8(plain).unwrap();
    assert!(!plain.contains("\"renderer\""));
    assert!(!plain.contains("\"version\": 70"));
}

// ------------------------------------------------------------ protocol 2

/// A renderer whose helper is `script`, in a kit folder of its own.
#[cfg(unix)]
fn renderer(tag: &str, script: &str) -> (KitRenderer, PathBuf, PathBuf) {
    let root = temp_dir(tag);
    let kit = root.join("kit");
    std::fs::create_dir_all(&kit).unwrap();
    let helper = kit.join("run.sh");
    std::fs::write(&helper, script).unwrap();
    make_executable(&helper);
    let snapshot = root.join("snapshot");
    let output = root.join("output");
    std::fs::create_dir_all(&snapshot).unwrap();
    std::fs::create_dir_all(&output).unwrap();
    std::fs::write(snapshot.join("scene.json"), "{}").unwrap();
    let r = KitRenderer {
        id: format!("{tag}.r"),
        name: "r".into(),
        settings: Vec::new(),
        unavailable: None,
        kit_id: tag.into(),
        kit_name: "Test".into(),
        kit_dir: kit,
        label: "Test Renderer".into(),
        outputs: vec!["combined".into(), "depth".into(), "normal".into()],
        command: None,
        live_command: None,
        ignores: Vec::new(),
        uses: Vec::new(),
        reads_snapshot: true,
        helper: Some(helper),
        timeout: Duration::from_secs(20),
        cancel_grace: Duration::from_secs(5),
        cache_dir: root.join("cache"),
        env: Vec::new(),
        live: false,
        renderer_displacement: false,
        buttons: Vec::new(),
    };
    (r, snapshot, output)
}

/// Run a frame with `r` in the table (protocol runs check it).
#[cfg(unix)]
fn run(
    r: &KitRenderer,
    snapshot: &Path,
    output: &Path,
    outputs: &[&str],
    cancel: &dyn Fn() -> bool,
) -> (operandi_core::Result<kit_render::FrameRun>, Vec<HelperLine>) {
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    kit_render::set_kit_renderers(vec![r.clone()]);
    let outputs: Vec<String> = outputs.iter().map(|s| (*s).to_owned()).collect();
    let mut lines = Vec::new();
    let result = kit_render::run_frame(r, snapshot, output, 12, &outputs, cancel, &mut |l| {
        lines.push(l.clone())
    });
    kit_render::set_kit_renderers(Vec::new());
    (result, lines)
}

#[cfg(unix)]
mod unix {
    use super::*;

    #[test]
    fn a_frame_renders_and_its_lines_are_read() {
        let script = r#"#!/bin/sh
[ "$1" = render ] || exit 9
[ -f "$2/scene.json" ] || exit 8
[ "$OPERANDI_KIT_PROTOCOL" = 2 ] || exit 7
[ "$OPERANDI_RENDER_FRAME" = 12 ] || exit 6
[ -d "$OPERANDI_KIT_CACHE" ] || exit 5
echo "status: Building BVH"
echo "progress: 0.5"
echo "note: Using 8 threads"
echo "chatter that isn't a line Operandi reads"
printf 'exr' > "$3/combined.exr"
printf 'exr' > "$3/depth.exr"
echo "picture: depth"
echo "progress: 1"
"#;
        let (r, snapshot, output) = renderer("ok", script);
        let (result, lines) = run(
            &r,
            &snapshot,
            &output,
            &["combined", "depth", "normal"],
            &|| false,
        );
        let done = result.unwrap();
        assert!(done.combined.ends_with("combined.exr"));
        assert_eq!(done.outputs.len(), 1);
        assert_eq!(done.outputs[0].0, "depth");
        // Asked for and not written: reported, not an error.
        assert_eq!(done.missing, ["normal"]);
        assert_eq!(done.notes, ["Using 8 threads"]);
        assert!(!done.cancelled);
        assert_eq!(
            lines,
            [
                HelperLine::Status("Building BVH".into()),
                HelperLine::Progress(0.5),
                HelperLine::Note("Using 8 threads".into()),
                HelperLine::Picture("depth".into()),
                HelperLine::Progress(1.0),
            ]
        );
    }

    #[test]
    fn a_png_combined_is_accepted() {
        let (r, s, o) = renderer("png", "#!/bin/sh\nprintf 'png' > \"$3/combined.png\"\n");
        let done = run(&r, &s, &o, &["combined"], &|| false).0.unwrap();
        assert!(done.combined.ends_with("combined.png"));
    }

    #[test]
    fn a_failing_helper_reports_its_last_five_error_lines() {
        let script = "#!/bin/sh\nfor n in 1 2 3 4 5 6 7; do echo \"line $n\" >&2; done\nexit 3\n";
        let (r, s, o) = renderer("fail", script);
        let e = run(&r, &s, &o, &["combined"], &|| false).0.unwrap_err();
        assert!(e.contains("exit code 3"), "{e}");
        assert!(
            e.contains("line 3") && e.contains("line 7") && !e.contains("line 2"),
            "{e}"
        );
    }

    #[test]
    fn no_combined_picture_fails_the_frame() {
        let (r, s, o) = renderer("nil", "#!/bin/sh\nprintf x > \"$3/depth.exr\"\n");
        let e = run(&r, &s, &o, &["combined", "depth"], &|| false)
            .0
            .unwrap_err();
        assert!(e.contains("wrote no combined picture"), "{e}");
    }

    #[test]
    fn a_frame_past_its_time_is_stopped() {
        let (mut r, s, o) = renderer("slow", "#!/bin/sh\nexec sleep 30\n");
        r.timeout = Duration::from_millis(300);
        let started = std::time::Instant::now();
        let e = run(&r, &s, &o, &["combined"], &|| false).0.unwrap_err();
        assert!(e.contains("was stopped"), "{e}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn cancel_asks_then_keeps_what_was_written() {
        // Polls for .cancel, writes its partial picture and exits 0.
        let script = r#"#!/bin/sh
echo "progress: 0.1"
while [ ! -f "$3/.cancel" ]; do sleep 0.02; done
printf 'partial' > "$3/combined.exr"
exit 0
"#;
        let (r, s, o) = renderer("cancel", script);
        let started = std::time::Instant::now();
        let cancel = move || started.elapsed() > Duration::from_millis(200);
        let done = run(&r, &s, &o, &["combined"], &cancel).0.unwrap();
        assert!(done.cancelled);
        assert!(done.combined.is_file());
    }

    #[test]
    fn a_helper_ignoring_cancel_is_stopped_after_its_grace() {
        let (mut r, s, o) = renderer("stubborn", "#!/bin/sh\nexec sleep 30\n");
        r.cancel_grace = Duration::from_millis(200);
        let started = std::time::Instant::now();
        let e = run(&r, &s, &o, &["combined"], &|| true).0.unwrap_err();
        assert!(e.contains("cancelled before anything was rendered"), "{e}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}

#[test]
fn only_lines_with_known_keys_are_read() {
    use kit_render::parse_line;
    assert_eq!(parse_line("progress: 1.5"), Some(HelperLine::Progress(1.0)));
    assert_eq!(parse_line("progress: soon"), None);
    assert_eq!(parse_line("note:"), None);
    assert_eq!(
        parse_line("status: Pass 12/64"),
        Some(HelperLine::Status("Pass 12/64".into()))
    );
    assert_eq!(parse_line("Rendering tile 4"), None);
    // In-progress pictures and tiles (additive; older helpers never print them).
    assert_eq!(
        parse_line("partial: partial-1.exr"),
        Some(HelperLine::Partial("partial-1.exr".into()))
    );
    for bad in [
        "partial:",
        "partial: ../x.exr",
        "partial: /tmp/x.exr",
        "partial: .cancel",
        "partial: a\\b.exr",
    ] {
        assert_eq!(parse_line(bad), None, "{bad}");
    }
    assert_eq!(
        parse_line("tiles: 0,0,64,64; 64,0,64,32"),
        Some(HelperLine::Tiles(vec![[0, 0, 64, 64], [64, 0, 64, 32]]))
    );
    assert_eq!(parse_line("tiles:"), Some(HelperLine::Tiles(Vec::new())));
    assert_eq!(parse_line("tiles: 0,0,64"), None);
    assert_eq!(parse_line("tiles: 0,0,0,8"), None);
}

// ------------------------------------------------- listed renderers (H2)

/// A helper that lists two renderers (one not supported here) and, when
/// rendering, notes which one it was asked for. `$CALLS` counts lists.
#[cfg(unix)]
const LISTING_HELPER: &str = r#"#!/bin/sh
if [ "$1" = list ]; then
  [ "$OPERANDI_RENDER_PREVIEWS" = 1 ] || exit 8
  echo x >> "$OPERANDI_KIT_DIR/list-calls"
  cat <<'JSON'
{"protocol": 2, "renderers": [
 {"name": "fast", "label": "Fast (Test)", "supported": true, "renderer_displacement": true,
  "uses": ["transparent_background", "a_row_of_a_later_operandi"], "outputs": ["combined", "depth", "segment", "no_such_output"],
  "settings": [
   {"key": "culling", "label": "Enable tiny prim culling", "type": "bool", "default": false},
   {"key": "maxLights", "label": "Maximum number of lights", "type": "int", "default": 16},
   {"key": "step", "label": "Step size", "type": "float", "default": 1.0},
   {"key": "mode", "label": "Mode", "type": "string", "default": "auto"},
   {"key": "odd", "label": "Odd", "type": "colour", "default": [1, 0, 0]}]},
 {"name": "gpu_only", "label": "GPU Only (Test)", "supported": false,
  "reason": "no GPU here", "outputs": ["combined"], "settings": []}]}
JSON
  exit 0
fi
echo "note: asked for $OPERANDI_KIT_RENDERER"
printf 'P1\n1 1\n1\n' > "$3/combined.png"
exit 0
"#;

#[cfg(unix)]
fn listing_kit(tag: &str, helper: &str) -> (PathBuf, Vec<kit_folder::FoundKit>, KitState) {
    let root = temp_dir(tag);
    let text = manifest(
        3,
        "name = \"moonray\"\nlabel = \"MoonRay\"\ndiscover = true\n\n[renderer.helper]\nany = \"run.sh\"\n",
    );
    let (found, state) = kit_with(&root, &text, Some(helper));
    (root, found, state)
}

#[cfg(unix)]
#[test]
fn a_helper_that_lists_renderers_gives_one_choice_each() {
    let (root, found, state) = listing_kit("listed", LISTING_HELPER);
    let report = kit_render::load(&found, &state, &root.join("caches"));
    assert!(report.renderers[0].renderer_displacement);
    assert!(!report.renderers[1].renderer_displacement);
    let uses = |r: &KitRenderer| r.uses(kit_render::TRANSPARENT_BACKGROUND);
    assert!(uses(&report.renderers[0]) && !uses(&report.renderers[1]));
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    let ids: Vec<&str> = report.renderers.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["moon.fast", "moon.gpu_only"]);
    let fast = &report.renderers[0];
    assert_eq!(
        (fast.name.as_str(), fast.label.as_str()),
        ("fast", "Fast (Test)")
    );
    // Unknown output names are left out; combined comes first.
    assert_eq!(fast.outputs, ["combined", "depth", "segment"]);
    // A setting of a kind Operandi can't edit is left out.
    let keys: Vec<&str> = fast.settings.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["culling", "maxLights", "step", "mode"]);
    assert_eq!(fast.settings[1].default, kit_render::SettingValue::Int(16));
    let gpu = &report.renderers[1];
    assert_eq!(
        gpu.choice_label(),
        "GPU Only (Test) (not available on this computer)"
    );
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    kit_render::set_kit_renderers(report.renderers.clone());
    assert!(kit_render::check("moon.fast").is_ok());
    assert_eq!(
        kit_render::check("moon.gpu_only").unwrap_err(),
        "GPU Only (Test) can't run on this computer: no GPU here"
    );
    let choices = kit_render::choices("cycles");
    assert!(choices[1].available && !choices[2].available);
    // Each frame tells the helper which renderer it is for.
    let snapshot = root.join("snap");
    let output = root.join("out");
    std::fs::create_dir_all(&snapshot).unwrap();
    std::fs::create_dir_all(&output).unwrap();
    let run = kit_render::run_frame(
        fast,
        &snapshot,
        &output,
        1,
        &["combined".into()],
        &|| false,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(run.notes, ["asked for fast"]);
    kit_render::set_kit_renderers(Vec::new());
}

#[cfg(unix)]
#[test]
fn the_list_is_kept_until_the_helper_changes() {
    let (root, found, state) = listing_kit("listcache", LISTING_HELPER);
    let calls = || {
        std::fs::read_to_string(root.join("Kits/moon/list-calls")).map_or(0, |t| t.lines().count())
    };
    let caches = root.join("caches");
    kit_render::load(&found, &state, &caches);
    kit_render::load(&found, &state, &caches);
    assert_eq!(calls(), 1, "the second load reads the kept list");
    // A changed helper (a new build, new plug-ins) is asked again.
    let helper = root.join("Kits/moon/run.sh");
    std::fs::write(&helper, format!("{LISTING_HELPER}\n# rebuilt\n")).unwrap();
    make_executable(&helper);
    let again = kit_render::load(&found, &state, &caches);
    assert_eq!(calls(), 2);
    assert_eq!(again.renderers.len(), 2);
}

#[cfg(unix)]
#[test]
fn a_list_that_fails_falls_back_to_the_manifest_entry() {
    for (tag, helper, why) in [
        (
            "listfail",
            "#!/bin/sh\necho 'no GPU at all' >&2\nexit 3\n",
            "no GPU at all",
        ),
        ("listjunk", "#!/bin/sh\necho 'not json'\n", "isn't readable"),
        (
            "listbad",
            "#!/bin/sh\necho '{\"renderers\": [{\"name\": \"Bad Name\", \"label\": \"x\"}]}'\n",
            "bad renderer name",
        ),
    ] {
        let (root, found, state) = listing_kit(tag, helper);
        let report = kit_render::load(&found, &state, &root.join("caches"));
        assert_eq!(report.renderers.len(), 1, "{tag}");
        assert_eq!(report.renderers[0].id, "moon.moonray");
        assert!(
            report.problems.len() == 1 && report.problems[0].contains(why),
            "{tag}: {:?}",
            report.problems
        );
    }
}

#[test]
fn renderer_settings_keep_only_what_differs_from_the_default() {
    use kit_render::{RendererSetting, SettingKind, SettingValue};
    use operandi_core::render_settings::RenderSettings;
    let int = RendererSetting::new(
        "maxLights",
        "Maximum number of lights",
        SettingKind::Int,
        SettingValue::Int(16),
    );
    let flag = RendererSetting::new(
        "culling",
        "Culling",
        SettingKind::Bool,
        SettingValue::Bool(false),
    );
    let mut s = RenderSettings::new_scene();
    assert_eq!(
        kit_render::setting_value(&s, "moon.fast", &int),
        SettingValue::Int(16)
    );
    // Numbers are taken as the setting's kind: 7.6 lights is 8.
    kit_render::set_setting_value(&mut s, "moon.fast", &int, &SettingValue::Float(7.6)).unwrap();
    assert_eq!(
        kit_render::setting_value(&s, "moon.fast", &int),
        SettingValue::Int(8)
    );
    kit_render::set_setting_value(&mut s, "moon.fast", &flag, &SettingValue::Bool(true)).unwrap();
    assert_eq!(s.renderer_settings["moon.fast"].len(), 2);
    // Back to the default: the value goes, then the renderer's entry.
    kit_render::set_setting_value(&mut s, "moon.fast", &int, &SettingValue::Int(16)).unwrap();
    kit_render::set_setting_value(&mut s, "moon.fast", &flag, &SettingValue::Bool(false)).unwrap();
    assert!(s.renderer_settings.is_empty());
    // Text typed for a setting.
    assert_eq!(flag.parse("on"), Some(SettingValue::Bool(true)));
    assert_eq!(int.parse("12"), Some(SettingValue::Int(12)));
    assert_eq!(int.parse("twelve"), None);
    let e =
        kit_render::set_setting_value(&mut s, "moon.fast", &int, &SettingValue::Text("x".into()))
            .unwrap_err();
    assert_eq!(e, "Maximum number of lights takes a whole number");
}

#[test]
fn renderer_settings_save_reopen_and_need_version_77() {
    use operandi_core::persistence::{decode, encode};
    use operandi_core::render_settings::SettingValue;
    let mut scene = operandi_core::Scene::default();
    scene.render.renderer = "hydra.storm".into();
    scene
        .render
        .renderer_settings
        .entry("hydra.storm".into())
        .or_default()
        .insert("maxLights".into(), SettingValue::Int(4));
    // A renderer not chosen keeps its values too.
    scene
        .render
        .renderer_settings
        .entry("moon.fast".into())
        .or_default()
        .insert("mode".into(), SettingValue::Text("quick".into()));
    let bytes = encode(&scene).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(
        text.contains("\"version\": 77"),
        "{}",
        &text[..200.min(text.len())]
    );
    let back = decode(&bytes).unwrap();
    assert_eq!(back.render, scene.render);
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = 76.into();
    let old = serde_json::to_vec(&doc).unwrap();
    assert_eq!(
        decode(&old).unwrap_err(),
        "Renderer settings require native version 77"
    );
    // No settings: the file keeps its older version.
    scene.render.renderer_settings.clear();
    let plain = String::from_utf8(encode(&scene).unwrap()).unwrap();
    assert!(!plain.contains("renderer_settings") && !plain.contains("\"version\": 77"));
}

#[cfg(unix)]
#[test]
fn the_renderer_setting_command_sets_reads_and_undoes() {
    use operandi_core::{Command, Editor};
    let (root, found, state) = listing_kit("settingcmd", LISTING_HELPER);
    let report = kit_render::load(&found, &state, &root.join("caches"));
    let _turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    kit_render::set_kit_renderers(report.renderers);
    let mut e = Editor::default();
    let run = |e: &mut Editor, line: &str| {
        operandi_core::command_line::run_line(e, line)
            .expect("a headless command line")
            .map(Option::unwrap_or_default)
    };
    // Cycles has none of its own.
    assert!(
        run(&mut e, "operandi.render.rendererSetting")
            .unwrap_err()
            .contains("Cycles has no renderer settings")
    );
    run(&mut e, "operandi.render.renderer name:moon.fast").unwrap();
    run(
        &mut e,
        "operandi.render.rendererSetting key:maxLights value:4",
    )
    .unwrap();
    assert_eq!(
        e.scene.render.renderer_settings["moon.fast"]["maxLights"],
        kit_render::SettingValue::Int(4)
    );
    assert_eq!(
        run(&mut e, "operandi.render.rendererSetting key:maxLights").unwrap(),
        "4"
    );
    let list: serde_json::Value =
        serde_json::from_str(&run(&mut e, "operandi.render.rendererSetting").unwrap()).unwrap();
    assert_eq!(list[1]["key"], "maxLights");
    assert_eq!(list[1]["value"], 4);
    assert_eq!(list[0]["default"], false);
    assert!(
        run(
            &mut e,
            "operandi.render.rendererSetting key:maxLights value:lots"
        )
        .unwrap_err()
        .contains("takes a whole number")
    );
    assert!(
        run(&mut e, "operandi.render.rendererSetting key:nope value:1")
            .unwrap_err()
            .contains("has no setting nope")
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.render.renderer_settings.is_empty());
    kit_render::set_kit_renderers(Vec::new());
}

#[test]
fn a_bad_color_hint_keeps_the_underlying_number_setting() {
    use kit_render::{RendererSetting, SettingValue};
    for bad in [
        serde_json::json!(42),
        serde_json::json!({"green": "g"}),
        serde_json::Value::Null,
    ] {
        let setting: RendererSetting = serde_json::from_value(serde_json::json!({
            "key":"red", "label":"Red", "type":"float", "default":0.5, "color":bad
        }))
        .unwrap();
        assert!(setting.color.is_none());
        assert_eq!(setting.parse("0.25"), Some(SettingValue::Float(0.25)));
        assert!(
            serde_json::to_value(setting)
                .unwrap()
                .get("color")
                .is_none()
        );
    }
}
