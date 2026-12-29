//! What real, already published kits do in this build, written as plain
//! text so two builds can be compared line by line (`scripts/kit-compat.sh`).
//!
//! Each kit in `OPERANDI_KIT_COMPAT` is installed, turned on and used in an
//! app of its own: every part it registers is listed, then every Python
//! command, menu entry and panel button runs against the same small scene,
//! with what each one said and did. Nothing is judged here: a kit whose
//! outside program is missing says so in both builds, and that is the same
//! behaviour.
use crate::commands::python_ui::Line;
use crate::*;
use operandi_core::kits::{kit_items, kit_materials, kit_setting_rows};
use operandi_core::{kit_import, kit_panel, kit_render};
use operandi_python::kit_jobs;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The folder holding one folder per kit.
const KITS_VAR: &str = "OPERANDI_KIT_COMPAT";
/// Where the report goes.
const REPORT_VAR: &str = "OPERANDI_KIT_COMPAT_REPORT";
/// A kit waiting for a program that isn't there gives up well before this.
const PYTHON_WAIT: Duration = Duration::from_secs(120);

/// Runs the kit jobs that wait, as the app's frames do; false when they
/// didn't end in time.
fn run_python(a: &mut Operandi) -> bool {
    let ctx = Context::default();
    let end = Instant::now() + PYTHON_WAIT;
    while a.python.running() || kit_jobs::waiting() {
        if Instant::now() > end {
            return false;
        }
        a.python_frame(&ctx);
        std::thread::sleep(Duration::from_millis(1));
    }
    true
}

/// The manifest's folder in `kit`: at its top or in one folder below
/// (`kit/arnold/kit.toml`).
fn manifests(kit: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if kit.join("kit.toml").is_file() {
        out.push(kit.to_owned());
    } else if depth > 0
        && let Ok(entries) = std::fs::read_dir(kit)
    {
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs {
            manifests(&dir, depth - 1, out);
        }
    }
}

/// Everything kit `id` registered, one line each.
fn registered(a: &Operandi, id: &str, out: &mut String) {
    let own = |full: &str| full.split_once('.').is_some_and(|(kit, _)| kit == id);
    for i in kit_import::kit_importers()
        .iter()
        .filter(|i| i.kit_id == id)
    {
        let options = i.default_options();
        writeln!(out, "importer {:?} options {options:?}", i.extensions).unwrap();
    }
    for c in a.kits.commands.iter().filter(|c| c.kit_id == id) {
        writeln!(out, "command {}", c.entry.describe()).unwrap();
    }
    if let Some(running) = a.kit_pythons.running.get(id) {
        for c in &running.commands {
            writeln!(out, "python command {} {:?} {:?}", c.name, c.label, c.args).unwrap();
        }
    }
    for m in a.kit_ui.menus.iter().filter(|m| m.kit == id) {
        writeln!(out, "menu {} -> {}", m.decl.path, m.decl.command).unwrap();
    }
    for f in a.forms.kit_forms().filter(|f| f.kit == id) {
        let slot = f.form.slot.as_ref().map(|s| s.form.as_str());
        writeln!(out, "form {} slot {slot:?}", f.form.id).unwrap();
    }
    for s in a.kit_ui.sections.iter().filter(|s| s.kit == id) {
        writeln!(out, "properties {}", s.describe()).unwrap();
    }
    for t in &a.kit_ui.tabs {
        writeln!(out, "tab {:?} {} -> {}", t.label, t.set.label(), t.form).unwrap();
    }
    for (key, state) in a.kit_keys() {
        let binding = &key.binding;
        writeln!(
            out,
            "key {} -> {}: {state:?}",
            binding.chord, binding.command
        )
        .unwrap();
    }
    for p in kit_panel::panels().iter().filter(|p| p.kit == id) {
        writeln!(
            out,
            "panel {} {:?} status {:?}",
            p.id(),
            p.decl.label,
            p.status
        )
        .unwrap();
        for f in &p.decl.fields {
            let value = p.values.get(&f.key);
            writeln!(
                out,
                "  value {} {} {:?} = {value:?}",
                f.key, f.kind, f.label
            )
            .unwrap();
        }
        for b in &p.decl.buttons {
            writeln!(out, "  button {:?} -> {}", b.label, b.command).unwrap();
        }
        let listed = a.palettes.find(&crate::kits::kit_ui::palette_hash(&p.id()));
        writeln!(out, "  listed as a panel: {}", listed.is_some()).unwrap();
    }
    for v in kit_panel::kit_views().iter().filter(|v| own(&v.id())) {
        let (buttons, choices) = (v.decl.buttons.len(), v.decl.choices.len());
        writeln!(
            out,
            "view {} {:?} {buttons} buttons {choices} choices",
            v.id(),
            v.decl.label
        )
        .unwrap();
    }
    for r in kit_setting_rows::kit(id).iter().flat_map(|s| &s.rows) {
        let default = r.default_value();
        writeln!(
            out,
            "setting {} {} {:?} = {default}",
            r.key, r.kind, r.label
        )
        .unwrap();
    }
    for k in kit_items::kit_item_kinds().iter().filter(|k| k.kit == id) {
        writeln!(out, "item kind {:?} defaults {}", k.label, k.defaults()).unwrap();
    }
    for k in kit_materials::kit_material_kinds()
        .iter()
        .filter(|k| k.kit == id)
    {
        writeln!(out, "material {:?} defaults {}", k.label, k.defaults()).unwrap();
    }
    for r in kit_render::kit_renderers()
        .iter()
        .filter(|r| r.kit_id == id)
    {
        writeln!(out, "renderer {} {:?} live {}", r.id, r.outputs, r.live).unwrap();
    }
}

/// The scene every line starts from: a named, selected cube.
fn scene(a: &mut Operandi) {
    a.execute("mesh.new name:Block");
    let cube = operandi_core::Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 1).unwrap();
    a.editor.scene.active_mut().unwrap().mesh = cube.into();
    a.editor.synchronize_identities().unwrap();
}

/// Runs `act` and writes what came of it: the app's answer to the line
/// itself, how the kit's own function failed, and what changed.
///
/// Not the status line afterwards: a kit's timers write to it whenever the
/// clock says so, which would make two runs of one build differ.
fn used(a: &mut Operandi, what: &str, out: &mut String, act: impl FnOnce(&mut Operandi)) {
    let undo = a.editor.history.undo.len();
    a.python.log.clear();
    a.last_failure = None;
    a.status.clear();
    act(a);
    let (said, refused) = (a.status.clone(), a.last_failure.is_some());
    let finished = run_python(a);
    let steps: Vec<String> = a
        .editor
        .history
        .undo
        .iter()
        .skip(undo)
        .map(|s| s.label.clone())
        .collect();
    writeln!(out, "{what}\n  said {said:?} refused {refused}").unwrap();
    for error in kit_errors(&a.python.log) {
        writeln!(out, "  error {error}").unwrap();
    }
    writeln!(
        out,
        "  finished {finished} undo steps {steps:?} items {}",
        a.editor.scene.items.len()
    )
    .unwrap();
}

/// The last line of each traceback in `log`, after the kit function's label.
fn kit_errors(log: &[Line]) -> Vec<String> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in log {
        let Line::Error(text) = line else { continue };
        if text.starts_with("Kit ") && text.ends_with("):") {
            out.push((text.clone(), String::new()));
        } else if let Some((_, last)) = out.last_mut() {
            last.clone_from(text);
        }
    }
    out.into_iter()
        .map(|(kit, last)| format!("{kit} {last}"))
        .collect()
}

/// What the kit left on the person's Desktop: each file and its size.
fn written(home: &Path, out: &mut String) {
    let Ok(files) = std::fs::read_dir(home.join("Desktop")) else {
        return;
    };
    let mut lines: Vec<String> = files
        .filter_map(|f| f.ok())
        .filter_map(|f| {
            let bytes = f.metadata().ok()?.len();
            Some(format!("wrote {} {bytes} bytes", f.file_name().display()))
        })
        .collect();
    lines.sort();
    for line in lines {
        writeln!(out, "{line}").unwrap();
    }
    let _ = std::fs::remove_dir_all(home.join("Desktop"));
    std::fs::create_dir_all(home.join("Desktop")).unwrap();
}

fn report(source: &Path, root: &Path) -> String {
    kit_jobs::own_queue_on_this_thread();
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let mut a = Operandi::empty_at(data);
    a.load_palettes();
    let mut out = String::new();
    a.execute(&format!(
        "operandi.kit.install path:{{{}}}",
        source.display()
    ));
    writeln!(out, "install: {}", a.status).unwrap();
    a.execute("operandi.kit.list");
    writeln!(out, "list: {}", a.status).unwrap();
    let Ok(found) = operandi_core::kit_manifest::KitManifest::read(source) else {
        return out;
    };
    let id = found.kit.id;
    scene(&mut a);
    used(&mut a, "turn on", &mut out, |a| {
        a.execute(&format!("operandi.kit.enable id:{id}"));
    });
    writeln!(out, "problems: {:?}", a.kits.problems).unwrap();
    registered(&a, &id, &mut out);
    let python: Vec<String> = a.kit_pythons.running.get(&id).map_or(Vec::new(), |k| {
        k.commands
            .iter()
            .map(|c| format!("{id}.{}", c.name))
            .collect()
    });
    let menus: Vec<String> = a
        .kit_ui
        .menus
        .iter()
        .map(|m| m.decl.command.clone())
        .collect();
    for line in python.iter().chain(&menus) {
        used(&mut a, &format!("run {line}"), &mut out, |a| {
            a.execute(line)
        });
    }
    for p in kit_panel::panels().iter().filter(|p| p.kit == id) {
        for (n, b) in p.decl.buttons.iter().enumerate() {
            let what = format!("press {} {:?}", p.id(), b.label);
            used(&mut a, &what, &mut out, |a| {
                a.press_kit_panel_button(&p.id(), n)
            });
        }
    }
    writeln!(out, "after use:").unwrap();
    registered(&a, &id, &mut out);
    used(&mut a, "turn off", &mut out, |a| {
        a.execute(&format!("operandi.kit.disable id:{id}"));
    });
    registered(&a, &id, &mut out);
    // The next start of the app: the kit is where the person left it.
    a.execute(&format!("operandi.kit.enable id:{id}"));
    run_python(&mut a);
    let mut again = Operandi::empty_at(root.join("data"));
    again.load_palettes();
    again.load_kits();
    run_python(&mut again);
    again.execute("operandi.kit.list");
    writeln!(out, "after a restart: {}", again.status).unwrap();
    again.execute(&format!("operandi.kit.remove id:{id}"));
    run_python(&mut again);
    writeln!(out, "remove: {}", again.status).unwrap();
    out
}

#[test]
#[ignore = "needs published kits on disk: scripts/kit-compat.sh runs it"]
fn published_kits_report() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let kits = PathBuf::from(std::env::var_os(KITS_VAR).expect(KITS_VAR));
    let mut sources = Vec::new();
    manifests(&kits, 3, &mut sources);
    assert!(!sources.is_empty(), "no kit.toml under {}", kits.display());
    let home = std::env::var("HOME").expect("scripts/kit-compat.sh sets HOME");
    let mut text = String::new();
    for source in &sources {
        let name = source.strip_prefix(&kits).unwrap_or(source);
        let root = std::env::temp_dir().join(format!("operandi-kitcompat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        println!("{}", name.display());
        let body = report(source, &root)
            .replace(&root.display().to_string(), "<data>")
            .replace(&kits.display().to_string(), "<kits>")
            .replace(&home, "<home>");
        writeln!(text, "== {}\n{body}", name.display()).unwrap();
        written(Path::new(&home), &mut text);
        let _ = std::fs::remove_dir_all(&root);
    }
    std::fs::write(std::env::var_os(REPORT_VAR).expect(REPORT_VAR), text).unwrap();
}
