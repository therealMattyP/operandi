//! File > Import of a file type a kit adds (docs/KITS.md, "Import options"
//! and "Progress and Cancel"): the importer's options dialog, then the
//! helper running off the main thread behind a progress window with
//! Cancel, then the result joining the scene as one undo step, exactly as
//! `import_into_current` adds it.
//!
//! Only imports the person starts from the menu or the file panel come
//! here. `scene.importReference` from scripts and the MCP bridge stays
//! synchronous (its items are there when the line returns) and takes the
//! options as an argument.
//!
//! The dialog is built from the kit's `[[importer.option]]` tables with
//! the shared form (UIC-80..99): the kit describes the values, Operandi
//! draws them (KIT-4). Values come back as last OK'd (UIC-95), kept per
//! kit and importer under [`memory_key`] in the dialog memory.
use crate::import_into::ImportKinds;
use crate::*;
use operandi_core::interchange::Imported;
use operandi_core::kit_import::{KitImporter, OptionValues};
use operandi_core::kit_manifest::MeshOpField;
use operandi_core::kit_progress::ImportWatch;
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

/// Where a kit import's result goes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Destination {
    /// File > Import: joins the current scene (`import_into_current`).
    Current {
        kinds: ImportKinds,
        rest_at: Option<glam::DVec3>,
    },
    /// File > Open or a drop on the window: replaces the document, as an
    /// unsaved scene (`import_interchange`).
    NewScene,
}

/// The options dialog of a kit import, open.
pub(crate) struct KitImportAsk {
    path: PathBuf,
    importer: KitImporter,
    to: Destination,
    form: form::Dialog,
}

/// A kit import running on its worker thread.
pub(crate) struct KitImportJob {
    path: PathBuf,
    to: Destination,
    pub(crate) watch: Arc<ImportWatch>,
    result: mpsc::Receiver<JobOutcome>,
    started: std::time::Instant,
    /// Reading the file's tree (`structure = true`): the importer and the
    /// options OK'd, for the Import Structure panel's Import.
    then: Option<(KitImporter, OptionValues)>,
}

/// What a worker thread sends back.
enum JobOutcome {
    Imported(Box<std::result::Result<Imported, String>>),
    Structure(std::result::Result<operandi_core::kit_structure::KitStructure, String>),
}

/// Where the dialog memory keeps an importer's last OK'd values: stable
/// across versions of the kit, documented in docs/KITS.md.
pub(crate) fn memory_key(importer: &KitImporter) -> String {
    format!("kit:{}:{}", importer.kit_id, importer.label)
}

/// The dialog-memory prefix every importer of kit `kit_id` keeps its
/// values under ([`memory_key`]).
pub(crate) fn memory_prefix(kit_id: &str) -> String {
    format!("kit:{kit_id}:")
}

/// The dialog's title (UIC-81): "Import" and the importer's label.
fn title(importer: &KitImporter) -> String {
    format!("Import {}", importer.label)
}

/// One form row per option, in the manifest's order. Values are shown in
/// the form's units: distances in the user's units (stored in metres),
/// angles in degrees (stored in radians), percentages as shown (stored as
/// fractions).
pub(crate) fn rows(options: &[MeshOpField]) -> Vec<form::Row> {
    use form::{Row, Unit};
    options
        .iter()
        .map(|f| {
            let default = operandi_core::kit_fields::default_value(f).unwrap_or(Json::Null);
            let num = default.as_f64().unwrap_or(0.);
            let row = match f.kind.as_str() {
                "distance" => Row::number(&f.key, &f.label, Unit::Distance, num),
                "angle" => Row::number(&f.key, &f.label, Unit::Angle, num.to_degrees()),
                "percent" => Row::number(&f.key, &f.label, Unit::Percent, num * 100.),
                "count" => Row::number(&f.key, &f.label, Unit::Count, num).range(
                    f64::from(f.min.unwrap_or(0)),
                    f64::from(f.max.unwrap_or(1000)),
                ),
                "choice" => {
                    let names: Vec<&str> = f.choices.iter().map(String::as_str).collect();
                    Row::choice(
                        &f.key,
                        &f.label,
                        &names,
                        default.as_u64().unwrap_or(0) as usize,
                    )
                }
                "check" => Row::check(&f.key, &f.label, default.as_bool().unwrap_or(false)),
                "text" => Row::text(&f.key, &f.label, default.as_str().unwrap_or("")),
                _ => Row::number(&f.key, &f.label, Unit::Scalar, num),
            };
            let tip = f.hint.clone().unwrap_or_default();
            if tip.is_empty() { row } else { row.tip(tip) }
        })
        .collect()
}

/// The form's values as the helper's option values (units back to the
/// stored ones, see [`rows`]).
pub(crate) fn option_values(options: &[MeshOpField], values: &form::Values) -> OptionValues {
    options
        .iter()
        .map(|f| {
            let v = match f.kind.as_str() {
                "distance" | "number" => json!(values.number(&f.key)),
                "angle" => json!(values.number(&f.key).to_radians()),
                "percent" => json!(values.number(&f.key) / 100.),
                "count" => json!(values.number(&f.key).round().max(0.) as u64),
                "choice" => json!(values.choice(&f.key)),
                "check" => json!(values.bool(&f.key)),
                _ => json!(values.text(&f.key)),
            };
            (f.key.clone(), v)
        })
        .collect()
}

/// The kit importer that reads `path`, if a kit that's on adds its type.
pub(crate) fn kit_importer_for_path(path: &Path) -> Option<KitImporter> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    operandi_core::kit_import::kit_importer_for(&ext)
}

/// The bar of the import and update progress windows. Work that reports no
/// fraction gets a moving bar; one that does still shows motion between
/// its reports (a step of a big import can take seconds).
pub(crate) fn progress_bar(fraction: Option<f32>) -> egui::ProgressBar {
    match fraction {
        Some(f) => egui::ProgressBar::new(f).show_percentage().animate(true),
        None => egui::ProgressBar::new(0.).animate(true),
    }
}

impl Operandi {
    /// File > Import (the menu or the file panel) of `path`: a file type a
    /// kit adds asks its options and imports in the background, as does a
    /// big model file (background_import.rs); anything else imports
    /// straight away (`import_into_current`). An OBJ asks its import
    /// options first (OI-01, obj_import_dialog.rs).
    pub(crate) fn import_from_menu(
        &mut self,
        path: &Path,
        kinds: ImportKinds,
        rest_at: Option<glam::DVec3>,
    ) {
        if crate::files::obj_import_dialog::is_obj(path) {
            self.ask_obj_import(path.to_path_buf(), Destination::Current { kinds, rest_at });
            return;
        }
        if kit_importer_for_path(path).is_none() {
            // A big model file reads behind the progress window.
            if crate::files::background_import::reads_in_background(path) {
                self.start_file_import(path, Destination::Current { kinds, rest_at });
            } else {
                self.import_into_current(path, kinds, rest_at);
            }
            return;
        }
        self.ask_kit_import(path, Destination::Current { kinds, rest_at });
    }

    /// File > Open of a file type a kit adds: its options, then the
    /// background import, then the result as a new unsaved scene. Callers
    /// have already passed unsaved-work protection.
    pub(crate) fn open_with_kit(&mut self, path: &Path) {
        self.ask_kit_import(path, Destination::NewScene);
    }

    fn ask_kit_import(&mut self, path: &Path, to: Destination) {
        let Some(importer) = kit_importer_for_path(path) else {
            return;
        };
        if self.kit_import_job.is_some() {
            self.status = "An import is still running; wait for it or cancel it".into();
            return;
        }
        if importer.options.is_empty() {
            self.after_kit_options(path, importer, OptionValues::new(), to);
            return;
        }
        let key = memory_key(&importer);
        let rows = rows(&importer.options);
        let values = self.dialog_memory.values(&key, &rows);
        let mut form = form::Dialog::new(&title(&importer), rows, values);
        // The memory key, not the title: two kits may name importers alike.
        form.title = key;
        self.kit_import_ask = Some(KitImportAsk {
            path: path.to_path_buf(),
            importer,
            to,
            form,
        });
    }

    /// Forget the import options remembered for every importer of kit
    /// `kit_id`, so its dialogs open at the kit's defaults again; saved at
    /// once. Returns how many importers had values. (For a Kits window's
    /// "Reset Import Options".)
    #[allow(dead_code)]
    pub(crate) fn forget_kit_import_options(&mut self, kit_id: &str) -> usize {
        let dropped = self.dialog_memory.forget_prefix(&memory_prefix(kit_id));
        if dropped > 0
            && let Err(error) = self
                .dialog_memory
                .save(&self.environment.paths().dialog_values())
        {
            self.status = format!("Kit {kit_id}: could not forget its import options: {error}");
        }
        dropped
    }

    /// The options are chosen: an importer with `structure = true` reads
    /// the file's tree first (then the Import Structure panel picks the
    /// parts, kit_structure_ui.rs), unless its `structure_option` is off;
    /// any other imports now.
    fn after_kit_options(
        &mut self,
        path: &Path,
        importer: KitImporter,
        options: OptionValues,
        to: Destination,
    ) {
        if importer.picks_parts(&options) {
            self.start_kit_job(
                path,
                to,
                Some((importer, options)),
                |imp, path, options, watch| {
                    JobOutcome::Structure(operandi_core::kit_import::read_structure_with_options(
                        imp, path, options, watch,
                    ))
                },
            );
        } else {
            self.start_kit_import(path, importer, options, to);
        }
    }

    /// Run the helper on a worker thread; the progress window shows it.
    pub(crate) fn start_kit_import(
        &mut self,
        path: &Path,
        importer: KitImporter,
        options: OptionValues,
        to: Destination,
    ) {
        let worker_path = path.to_path_buf();
        self.start_import_job(path, to, move |watch| {
            operandi_core::kit_import::run_watched(&importer, &worker_path, &options, watch)
        });
    }

    /// Runs `import` on a worker thread behind the progress window, which
    /// shows what it reports to its watch and offers Cancel; its result
    /// then goes `to` the new or current scene. Kit imports and big
    /// built-in ones (background_import.rs) both run this way.
    pub(crate) fn start_import_job(
        &mut self,
        path: &Path,
        to: Destination,
        import: impl FnOnce(&ImportWatch) -> std::result::Result<Imported, String> + Send + 'static,
    ) {
        let watch = Arc::new(ImportWatch::new());
        let (send, result) = mpsc::channel();
        let worker_watch = watch.clone();
        // Preferences > Defaults are per thread and a new thread starts from
        // the factory ones: what the readers make takes the user's.
        let defaults = operandi_core::user_defaults::current();
        std::thread::spawn(move || {
            operandi_core::user_defaults::set_current(defaults);
            let out =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| import(&worker_watch)))
                    .unwrap_or_else(|_| Err("the import stopped on an internal error".into()));
            let _ = send.send(JobOutcome::Imported(Box::new(out)));
        });
        self.kit_import_job = Some(KitImportJob {
            path: path.to_path_buf(),
            to,
            watch,
            result,
            started: std::time::Instant::now(),
            then: None,
        });
    }

    /// Runs `work` for `then`'s importer on a worker thread behind the
    /// progress window.
    fn start_kit_job(
        &mut self,
        path: &Path,
        to: Destination,
        then: Option<(KitImporter, OptionValues)>,
        work: fn(&KitImporter, &Path, &OptionValues, &ImportWatch) -> JobOutcome,
    ) {
        let Some((importer, options)) = then.clone() else {
            return;
        };
        let watch = Arc::new(ImportWatch::new());
        let (send, result) = mpsc::channel();
        let (worker_watch, worker_path) = (watch.clone(), path.to_path_buf());
        std::thread::spawn(move || {
            let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                work(&importer, &worker_path, &options, &worker_watch)
            }))
            .unwrap_or_else(|_| {
                JobOutcome::Structure(Err("reading the parts stopped on an internal error".into()))
            });
            let _ = send.send(out);
        });
        self.kit_import_job = Some(KitImportJob {
            path: path.to_path_buf(),
            to,
            watch,
            result,
            started: std::time::Instant::now(),
            then,
        });
    }

    /// The options dialog and the progress window, once per frame.
    pub(crate) fn kit_import_dialogs(&mut self, ctx: &Context) {
        self.poll_kit_import();
        if let Some(job) = &self.kit_import_job {
            let progress = job.watch.progress();
            let elapsed = job.started.elapsed().as_secs();
            let name = crate::preset_browser::folder_name(&job.path);
            let watch = job.watch.clone();
            let canceling = watch.is_canceled();
            self.modal_owned_input = true;
            self.editor_owned_input = true;
            let what = if job.then.is_some() {
                "Reading the parts of"
            } else {
                "Importing"
            };
            let stage = if canceling {
                "Canceling…"
            } else if progress.text.is_empty() {
                "Working…"
            } else {
                &progress.text
            };
            let window = crate::dialog_place::Progress {
                title: &format!("{what} {name}"),
                fraction: progress.fraction,
                stage,
                note: &format!("{elapsed} s · the scene is unchanged until it finishes"),
                button: "Cancel",
                escape: true,
                no_cancel: canceling.then_some("The import is already stopping"),
            };
            if crate::dialog_place::progress(ctx, Id::new("Kit import progress"), &window) {
                watch.cancel();
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        let Some(mut ask) = self.kit_import_ask.take() else {
            return;
        };
        let shown = title(&ask.importer);
        // The form shows its title; ours is the memory key.
        let key = std::mem::replace(&mut ask.form.title, shown);
        let outcome = self.show_form(ctx, &mut ask.form);
        let shown = std::mem::replace(&mut ask.form.title, key);
        match outcome {
            form::Outcome::Cancel => self.status = format!("{shown} canceled; nothing changed"),
            form::Outcome::Ok => {
                self.remember_form(&ask.form);
                let options = option_values(&ask.importer.options, &ask.form.values);
                self.after_kit_options(&ask.path, ask.importer, options, ask.to);
                ctx.request_repaint();
            }
            _ => self.kit_import_ask = Some(ask),
        }
    }

    /// Publishes a finished import as `import_into_current` would.
    fn poll_kit_import(&mut self) {
        let Some(job) = &self.kit_import_job else {
            return;
        };
        let outcome = match job.result.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => JobOutcome::Imported(Box::new(Err(
                "the import stopped on an internal error".into(),
            ))),
        };
        let job = self.kit_import_job.take().expect("checked above");
        let name = crate::preset_browser::folder_name(&job.path);
        if job.watch.is_canceled() {
            self.status = format!("Import {name} canceled; nothing changed");
            return;
        }
        let outcome = match outcome {
            JobOutcome::Imported(result) => *result,
            JobOutcome::Structure(result) => {
                match (result, job.then) {
                    (Ok(tree), Some((importer, options))) => {
                        self.show_import_structure(job.path, importer, options, job.to, tree);
                    }
                    (Err(e), _) => self.status = format!("Import {name}: {e}"),
                    (Ok(_), None) => {}
                }
                return;
            }
        };
        match (job.to, outcome) {
            (Destination::NewScene, result) => self.open_imported(job.path, result),
            (Destination::Current { kinds, rest_at }, Ok(imported)) => {
                if self.add_imported_scene(&name, imported.scene, imported.notes, kinds, rest_at) {
                    self.import_structure.pending = None;
                }
            }
            (Destination::Current { .. }, Err(e)) => {
                // In a window, as File > Open's failures are: the status
                // line alone is easy to miss after minutes of importing.
                self.status = format!("Import {name}: {e}");
                self.import_message = Some(self.status.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The options of an importer declared in a manifest.
    fn options(tables: &str) -> Vec<MeshOpField> {
        let text = format!(
            "[kit]\nid = \"opt\"\nname = \"Opt\"\nversion = \"1\"\napi_version = 2\n\
             licence = \"MIT\"\n[[importer]]\nlabel = \"Opt files\"\n\
             extensions = [\"opt\"]\noutput = \"usda\"\n\
             [importer.helper]\nany = \"h\"\n{tables}"
        );
        let m = operandi_core::kit_manifest::KitManifest::parse(&text).unwrap();
        m.importers[0].options.clone()
    }

    #[cfg(unix)]
    #[test]
    fn structure_and_direct_import_use_the_confirmed_options() {
        use std::os::unix::fs::PermissionsExt;
        use std::time::{Duration, Instant};

        let mut app = crate::tests::box_app();
        let dir = app.environment.paths().data_root().to_path_buf();
        let path = dir.join("part.opt");
        let geometry = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
        std::fs::write(&path, geometry).unwrap();
        let helper = dir.join("helper");
        std::fs::write(
            &helper,
            r#"#!/bin/sh
set -e
cp "$OPERANDI_KIT_OPTIONS" "$1-options.json"
case "$1" in
  structure) echo '{"version":1,"nodes":[{"id":"p","name":"Part","kind":"part"}]}' > "$3" ;;
  import) cp "$2" "$3" ;;
  *) exit 1 ;;
esac
"#,
        )
        .unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let importer = KitImporter {
            kit_dir: dir.clone(),
            kit_id: "pick".into(),
            kit_name: "Pick".into(),
            label: "Pick parts".into(),
            extensions: vec!["opt".into()],
            output: "ply".into(),
            helper,
            timeout: Duration::from_secs(5),
            structure: true,
            structure_option: Some("pick".into()),
            options: options(
                "[[importer.option]]\nkey = \"pick\"\nkind = \"check\"\nlabel = \"Pick parts\"\n",
            ),
        };
        let finish = |app: &mut Operandi| {
            let start = Instant::now();
            while app.kit_import_job.is_some() {
                assert!(start.elapsed() < Duration::from_secs(10), "{}", app.status);
                app.poll_kit_import();
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let to = Destination::Current {
            kinds: ImportKinds::default(),
            rest_at: None,
        };
        let read_options = |verb| -> Json {
            serde_json::from_slice(
                &std::fs::read(dir.join(format!("{verb}-options.json"))).unwrap(),
            )
            .unwrap()
        };
        let before = app.editor.scene.clone();
        let undo = app.editor.history.undo.len();
        let choose = OptionValues::from_iter([("pick".into(), json!(true))]);
        app.after_kit_options(&path, importer.clone(), choose, to);
        finish(&mut app);
        assert_eq!(read_options("structure"), json!({"pick": true}));
        assert!(app.import_structure.pending.is_some(), "{}", app.status);
        assert!(app.editor.scene == before);
        assert!(!dir.join("import-options.json").exists());

        // Canceling the next import leaves the previous file available.
        app.after_kit_options(&path, importer.clone(), importer.default_options(), to);
        app.kit_import_job.as_ref().unwrap().watch.cancel();
        finish(&mut app);
        assert!(app.import_structure.pending.is_some());
        assert!(app.editor.scene == before);
        assert_eq!(app.editor.history.undo.len(), undo);

        app.after_kit_options(&path, importer.clone(), importer.default_options(), to);
        finish(&mut app);
        assert!(
            app.import_structure.pending.is_none(),
            "previous parts are stale"
        );
        assert_eq!(read_options("import"), json!({"pick": false}));
        assert_eq!(app.editor.scene.selection, before.selection);
        assert_eq!(app.editor.scene.items.len(), before.items.len() + 1);
        assert_eq!(app.editor.history.undo.len(), undo + 1);
        let imported = app.editor.scene.clone();
        app.run(Command::Undo);
        assert_eq!(app.editor.scene.items, before.items);
        app.run(Command::Redo);
        assert!(app.editor.scene == imported);
        let saved = dir.join("imported.opscene");
        persistence::save(&saved, &imported).unwrap();
        assert!(persistence::load(&saved).unwrap() == imported);
    }

    /// The form shows degrees, percentages and the choice's index; the
    /// helper gets radians, fractions and the same index back.
    #[test]
    fn options_go_through_the_form_and_back_unchanged() {
        let mut tables = String::new();
        for (key, kind, default) in [
            ("tolerance", "distance", "0.00005"),
            ("angle", "angle", "0.2"),
            ("share", "percent", "0.25"),
            ("subd", "check", "true"),
            ("content", "choice", "1"),
            ("name", "text", "\"x\""),
        ] {
            tables.push_str(&format!(
                "[[importer.option]]\nkey = \"{key}\"\nlabel = \"{key}\"\nkind = \"{kind}\"\n\
                 default = {default}\nhint = \"Help\"\n"
            ));
            if kind == "choice" {
                tables.push_str("choices = [\"Geometry\", \"Structure Only\"]\n");
            }
        }
        let options = options(&tables);
        let rows = rows(&options);
        assert!(rows.iter().all(|r| r.tooltip == "Help"));
        let values = form::Values::defaults(&rows);
        assert!((values.number("angle") - 0.2f64.to_degrees()).abs() < 1e-9);
        assert!((values.number("share") - 25.).abs() < 1e-9);
        let back = option_values(&options, &values);
        assert!((back["tolerance"].as_f64().unwrap() - 0.00005).abs() < 1e-12);
        assert!((back["angle"].as_f64().unwrap() - 0.2).abs() < 1e-9);
        assert!((back["share"].as_f64().unwrap() - 0.25).abs() < 1e-9);
        assert_eq!(back["subd"], json!(true));
        assert_eq!(back["content"], json!(1));
        assert_eq!(back["name"], json!("x"));
    }

    #[test]
    fn memory_key_names_kit_and_importer() {
        let importer = KitImporter {
            kit_id: "step_import".into(),
            kit_name: "STEP Import".into(),
            kit_dir: PathBuf::new(),
            label: "STEP files".into(),
            extensions: vec!["step".into()],
            output: "usda".into(),
            helper: PathBuf::new(),
            timeout: std::time::Duration::from_secs(1),
            options: Vec::new(),
            structure: false,
            structure_option: None,
        };
        assert_eq!(memory_key(&importer), "kit:step_import:STEP files");
        assert_eq!(title(&importer), "Import STEP files");
        assert!(memory_key(&importer).starts_with(&memory_prefix("step_import")));
    }

    /// Forgetting a kit's options drops only that kit's entries.
    #[test]
    fn forgetting_a_kit_keeps_other_kits_and_commands() {
        let rows = vec![form::Row::check("subd", "SubD", false)];
        let mut values = form::Values::defaults(&rows);
        values.set("subd", form::Value::Bool(true));
        let mut memory = form::Memory::default();
        for key in [
            "kit:step_import:STEP files",
            "kit:step_import:IGES files",
            "kit:step_importer:X files",
            "Subdivide",
        ] {
            memory.remember(key, &rows, &values);
        }
        assert_eq!(memory.forget_prefix(&memory_prefix("step_import")), 2);
        assert!(
            !memory
                .values("kit:step_import:STEP files", &rows)
                .bool("subd")
        );
        assert!(
            memory
                .values("kit:step_importer:X files", &rows)
                .bool("subd")
        );
        assert!(memory.values("Subdivide", &rows).bool("subd"));
    }
}

/// The options dialog driven with pointer events, as a person clicks it
/// (#237: in a test build its fields seemed locked while OK worked).
#[cfg(test)]
mod click_tests {
    use super::*;
    use crate::tests::{draw, pointer};
    use egui::accesskit::{self, Role, Toggled};

    const SIZE: Vec2 = vec2(1440., 1000.);

    fn frame(a: &mut Operandi, ctx: &Context, events: Vec<Event>) -> Vec<accesskit::Node> {
        let out = draw(a, ctx, SIZE, events);
        out.platform_output
            .accesskit_update
            .expect("AccessKit enabled")
            .nodes
            .into_iter()
            .map(|(_, n)| n)
            .collect()
    }

    fn rect(n: &accesskit::Node) -> Rect {
        let b = n.bounds().expect("bounds");
        Rect::from_min_max(
            pos2(b.x0 as f32, b.y0 as f32),
            pos2(b.x1 as f32, b.y1 as f32),
        )
    }

    fn find(nodes: &[accesskit::Node], role: Role, label: &str) -> accesskit::Node {
        nodes
            .iter()
            .find(|n| n.role() == role && n.label().or(n.value()) == Some(label))
            .unwrap_or_else(|| panic!("no {role:?} {label}"))
            .clone()
    }

    /// Hover, press and release over three frames.
    fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
        frame(a, ctx, vec![Event::PointerMoved(at)]);
        frame(a, ctx, vec![pointer(at, true, Modifiers::NONE)]);
        frame(a, ctx, vec![pointer(at, false, Modifiers::NONE)]);
    }

    /// An importer shaped like the STEP kit's: a choice, a distance and a
    /// check.
    fn ask(a: &mut Operandi) {
        let text = "[kit]\nid = \"clk\"\nname = \"Clk\"\nversion = \"1\"\napi_version = 2\n\
                    licence = \"MIT\"\n[[importer]]\nlabel = \"Clk files\"\n\
                    extensions = [\"clk\"]\noutput = \"usda\"\n[importer.helper]\nany = \"h\"\n\
                    [[importer.option]]\nkey = \"polys\"\nlabel = \"Polygons\"\nkind = \"choice\"\n\
                    choices = [\"Triangles\", \"Quads\", \"N-Gons\"]\ndefault = 0\n\
                    [[importer.option]]\nkey = \"tolerance\"\nlabel = \"Tolerance\"\n\
                    kind = \"distance\"\ndefault = 0.00005\n\
                    [[importer.option]]\nkey = \"dedup\"\nlabel = \"Instances\"\n\
                    kind = \"check\"\ndefault = true\n";
        let m = operandi_core::kit_manifest::KitManifest::parse(text).unwrap();
        let importer = KitImporter {
            kit_id: "clk".into(),
            kit_name: "Clk".into(),
            kit_dir: PathBuf::new(),
            label: "Clk files".into(),
            extensions: vec!["clk".into()],
            output: "usda".into(),
            helper: PathBuf::new(),
            timeout: std::time::Duration::from_secs(1),
            options: m.importers[0].options.clone(),
            structure: false,
            structure_option: None,
        };
        let rows = rows(&importer.options);
        let mut form = form::Dialog::with_defaults(&title(&importer), rows);
        form.title = memory_key(&importer);
        a.kit_import_ask = Some(KitImportAsk {
            path: "/nowhere/a.clk".into(),
            importer,
            to: Destination::NewScene,
            form,
        });
    }

    #[test]
    fn kit_import_options_take_clicks() {
        let ctx = Context::default();
        crate::theme::install(&ctx);
        ctx.enable_accesskit();
        let mut a = Operandi::empty();
        ask(&mut a);
        frame(&mut a, &ctx, vec![]);
        let nodes = frame(&mut a, &ctx, vec![]);
        // A check box toggles.
        let check = find(&nodes, Role::CheckBox, "Instances");
        assert_eq!(check.toggled(), Some(Toggled::True));
        click(&mut a, &ctx, rect(&check).center());
        let nodes = frame(&mut a, &ctx, vec![]);
        assert_eq!(
            find(&nodes, Role::CheckBox, "Instances").toggled(),
            Some(Toggled::False)
        );
        // A choice opens its list, even when a slow frame gets the press
        // and the release together, and takes the pick.
        let at = rect(&find(&nodes, Role::ComboBox, "Triangles")).center();
        frame(
            &mut a,
            &ctx,
            vec![
                Event::PointerMoved(at),
                pointer(at, true, Modifiers::NONE),
                pointer(at, false, Modifiers::NONE),
            ],
        );
        let nodes = frame(&mut a, &ctx, vec![]);
        let quads = nodes
            .iter()
            .find(|n| n.role() != Role::ComboBox && n.label().or(n.value()) == Some("Quads"))
            .expect("the list opened")
            .clone();
        click(&mut a, &ctx, rect(&quads).center());
        let nodes = frame(&mut a, &ctx, vec![]);
        find(&nodes, Role::ComboBox, "Quads");
        let ask = a.kit_import_ask.as_ref().expect("still open");
        let values = option_values(&ask.importer.options, &ask.form.values);
        assert_eq!(values["polys"], json!(1));
        assert_eq!(values["dedup"], json!(false));
        // Cancel closes it.
        let cancel = find(&nodes, Role::Button, "Cancel");
        click(&mut a, &ctx, rect(&cancel).center());
        assert!(a.kit_import_ask.is_none(), "Cancel closes it");
    }
}
