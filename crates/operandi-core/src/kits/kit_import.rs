//! Importers added by kits, and the helper-program route that runs them
//! (kits plan K1, K8; KIT-1; docs/KITS.md "Helper protocol 1").
//!
//! A kit importer is a separate program. For `File > Import` of a file
//! type a kit adds, Operandi runs
//!
//! ```text
//! <helper> import <input file> <output file>
//! ```
//!
//! in the kit's folder, with `OPERANDI_KIT_PROTOCOL=1` and
//! `OPERANDI_KIT_DIR` set. The helper writes the scene to the output file
//! in the format its manifest names (glTF, PLY, FBX or USD), prints any
//! notes for the user as `note: ...` lines, and exits 0. Operandi then
//! reads that file with its own reader. A helper that crashes, exits
//! non-zero, writes nothing or runs past its time limit fails the import
//! with its last error lines; Operandi itself is untouched.
//!
//! While it works a helper may print `progress: <0..1> <stage>` lines;
//! [`run_watched`] passes them on and stops the helper on Cancel
//! (kit_progress.rs).
//!
//! A Kits folder's importers are replaced as a whole whenever its kits are
//! loaded, turned on or off ([`load`], [`replace_kit_importers`]). The
//! table is one per process, keyed by Kits folder: several apps in one
//! process (tests) each have their own folder and don't take each
//! other's importers out.

use super::helper_start::StartHelper;
use crate::Result;
use crate::interchange::Imported;
use crate::kit_folder::{FoundKit, KitState};
use crate::kit_manifest::{MeshOpField, this_platform};
use crate::kit_progress::{self, ImportWatch};
use crate::kit_structure::{INCLUDE_OPTION, KitStructure};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::RwLock;
use std::time::{Duration, Instant};

/// The helper protocol this build speaks (docs/KITS.md).
pub const HELPER_PROTOCOL: u32 = 1;

/// A file type a turned-on kit imports.
#[derive(Clone, Debug, PartialEq)]
pub struct KitImporter {
    pub kit_id: String,
    pub kit_name: String,
    pub kit_dir: PathBuf,
    /// The Import dialog's name for it.
    pub label: String,
    pub extensions: Vec<String>,
    /// The extension of the file the helper writes.
    pub output: String,
    /// The helper program, inside `kit_dir`.
    pub helper: PathBuf,
    pub timeout: Duration,
    /// Its `[[importer.option]]` values, in dialog order.
    pub options: Vec<MeshOpField>,
    /// Its helper answers `structure` (kit_structure.rs): the person picks
    /// parts, and the import gets the option `include`.
    pub structure: bool,
    /// The option that decides whether the parts are picked first
    /// ([`KitImporter::picks_parts`]); `None`: always, when `structure`.
    pub structure_option: Option<String>,
}

/// An import's option values by key (`{"subd": true}`).
pub type OptionValues = serde_json::Map<String, serde_json::Value>;

impl KitImporter {
    /// Whether File > Import shows the Import Structure panel for these
    /// option values: `structure`, and the `structure_option` (if any) on
    /// (a check) or past its first choice.
    pub fn picks_parts(&self, options: &OptionValues) -> bool {
        if !self.structure {
            return false;
        }
        let Some(key) = &self.structure_option else {
            return true;
        };
        let Some(field) = self.options.iter().find(|field| &field.key == key) else {
            return false;
        };
        let value = options
            .get(key)
            .cloned()
            .or_else(|| crate::kit_fields::default_value(field).ok());
        value.is_some_and(|value| match field.kind.as_str() {
            "check" => value.as_bool() == Some(true),
            "choice" => value
                .as_u64()
                .is_some_and(|i| i > 0 && i < field.choices.len() as u64),
            _ => false,
        })
    }

    /// Every option at its default.
    pub fn default_options(&self) -> OptionValues {
        self.options
            .iter()
            .filter_map(|f| Some((f.key.clone(), crate::kit_fields::default_value(f).ok()?)))
            .collect()
    }

    /// `given` checked against the options: an unknown key or a value that
    /// doesn't fit its kind is an error; a key left out takes its default.
    pub fn complete_options(&self, given: &OptionValues) -> Result<OptionValues> {
        let include = given.get(INCLUDE_OPTION).filter(|_| self.structure);
        if let Some(list) = include
            && !list
                .as_array()
                .is_some_and(|a| a.iter().all(serde_json::Value::is_string))
        {
            return Err(format!(
                "{}: {INCLUDE_OPTION} must be a list of part ids",
                self.label
            ));
        }
        if let Some(key) = given.keys().find(|k| {
            !self.options.iter().any(|f| &f.key == *k) && !(self.structure && *k == INCLUDE_OPTION)
        }) {
            let known: Vec<&str> = self.options.iter().map(|f| f.key.as_str()).collect();
            return Err(if known.is_empty() {
                format!("{} takes no options (got {key})", self.label)
            } else {
                format!(
                    "{} has no option {key} (it has {})",
                    self.label,
                    known.join(", ")
                )
            });
        }
        let mut values = self.default_options();
        for field in &self.options {
            if let Some(v) = given.get(&field.key) {
                // Whole numbers typed for a float option are fine.
                let v = match (field.kind.as_str(), v.as_i64()) {
                    ("distance" | "angle" | "percent" | "number", Some(i)) => {
                        serde_json::json!(i as f64)
                    }
                    _ => v.clone(),
                };
                crate::kit_fields::check_value(field, &v)?;
                values.insert(field.key.clone(), v);
            }
        }
        if let Some(list) = include {
            values.insert(INCLUDE_OPTION.into(), list.clone());
        }
        Ok(values)
    }
}

static IMPORTERS: RwLock<Vec<KitImporter>> = RwLock::new(Vec::new());

/// Replace the table of kit importers.
pub fn set_kit_importers(importers: Vec<KitImporter>) {
    set_added_importers();
    *IMPORTERS.write().unwrap_or_else(|e| e.into_inner()) = importers;
}

/// Interchange asks the table through these hooks (it doesn't use kits).
fn set_added_importers() {
    crate::interchange::set_added_importers(crate::interchange::AddedImporters {
        extensions: added_extensions,
        import: import_added,
    });
}

/// Replace the importers from Kits folder `kits` with `importers` (those
/// of its kits that are on), keeping other folders'.
pub fn replace_kit_importers(kits: &Path, importers: Vec<KitImporter>) {
    set_added_importers();
    let mut table = IMPORTERS.write().unwrap_or_else(|e| e.into_inner());
    table.retain(|i| !i.kit_dir.starts_with(kits));
    table.extend(importers);
}

/// The importers in the table from Kits folder `kits`.
pub fn kit_importers_in(kits: &Path) -> Vec<KitImporter> {
    let mut list = kit_importers();
    list.retain(|i| i.kit_dir.starts_with(kits));
    list
}

/// Every extension in the table, each with its importer's label.
fn added_extensions() -> Vec<(String, String)> {
    let mut list = Vec::new();
    for importer in kit_importers() {
        for ext in &importer.extensions {
            list.push((ext.clone(), importer.label.clone()));
        }
    }
    list
}

/// Import `path` with the kit importer for `ext`, if there is one.
fn import_added(ext: &str, path: &Path) -> Option<Result<Imported>> {
    kit_importer_for(ext).map(|importer| run(&importer, path))
}

/// The kit importers now in the table.
pub fn kit_importers() -> Vec<KitImporter> {
    IMPORTERS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The kit importer for a lower-case extension, if a kit that's on reads it.
pub fn kit_importer_for(ext: &str) -> Option<KitImporter> {
    IMPORTERS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|i| i.extensions.iter().any(|e| e == ext))
        .cloned()
}

/// What loading the Kits folder found.
#[derive(Debug, Default)]
pub struct LoadReport {
    pub importers: Vec<KitImporter>,
    /// One line per kit that's on but couldn't load, or part left out.
    pub problems: Vec<String>,
}

/// The importers of every kit in `kits` that `state` has on. Kits that are
/// off add nothing and run nothing. Doesn't touch the table: pass the
/// result to [`set_kit_importers`].
pub fn load(kits: &[FoundKit], state: &KitState) -> LoadReport {
    let platform = this_platform();
    let mut report = LoadReport::default();
    for found in kits {
        let id = found.id();
        // Off, or a reference-style kit not for this platform: not loaded.
        if !state.is_on(found) || found.reference.as_ref().is_some_and(|r| !r.platform_ok) {
            continue;
        }
        let manifest = match &found.manifest {
            Ok(m) => m,
            Err(e) => {
                report.problems.push(format!("Kit {id}: {e}"));
                continue;
            }
        };
        for decl in &manifest.importers {
            let Some(rel) = decl.helper_for(&platform) else {
                report.problems.push(format!(
                    "Kit {id}: \"{}\" has no helper for {platform}",
                    decl.label
                ));
                continue;
            };
            let helper = found.dir.join(rel);
            if !helper.is_file() {
                report
                    .problems
                    .push(format!("Kit {id}: helper {rel} is missing"));
                continue;
            }
            // Two kits can't both own a file type: the first (by folder
            // name) keeps it.
            let taken: Vec<&String> = decl
                .extensions
                .iter()
                .filter(|e| report.importers.iter().any(|i| i.extensions.contains(e)))
                .collect();
            if !taken.is_empty() {
                report.problems.push(format!(
                    "Kit {id}: .{} is already imported by another kit",
                    taken[0]
                ));
                continue;
            }
            report.importers.push(KitImporter {
                kit_id: id.clone(),
                kit_name: manifest.kit.name.clone(),
                kit_dir: found.dir.clone(),
                label: decl.label.clone(),
                extensions: decl.extensions.clone(),
                output: decl.output.clone(),
                helper,
                timeout: Duration::from_secs(decl.timeout_seconds),
                options: decl.options.clone(),
                structure: decl.structure,
                structure_option: decl.structure_option.clone(),
            });
        }
    }
    report
}

/// Most error lines of a failed helper shown to the user.
const ERROR_LINES: usize = 6;

/// Import `input` with a kit's helper (helper protocol 1), its options at
/// their defaults. Nothing is published on error; the helper's scratch
/// folder is always removed.
pub fn run(importer: &KitImporter, input: &Path) -> Result<Imported> {
    run_watched(
        importer,
        input,
        &importer.default_options(),
        &ImportWatch::new(),
    )
}

/// [`run`] with these option values ([`KitImporter::complete_options`]
/// checks and completes them), reporting the helper's `progress:` lines to
/// `watch` while it works and stopping it when `watch` is canceled
/// (kit_progress.rs). Run it off the main thread when a window shows
/// `watch`.
pub fn run_watched(
    importer: &KitImporter,
    input: &Path,
    options: &OptionValues,
    watch: &ImportWatch,
) -> Result<Imported> {
    let options = importer.complete_options(options)?;
    let scratch = scratch_dir()?;
    let result = run_in(importer, input, &options, &scratch, watch);
    let _ = std::fs::remove_dir_all(&scratch);
    result?.with_material_groups()
}

/// The tree of `input` from an importer with `structure = true`
/// (kit_structure.rs): `<helper> structure <input> <scratch>/structure.json`,
/// with its option values at their defaults, watched and stoppable like an
/// import.
pub fn read_structure(
    importer: &KitImporter,
    input: &Path,
    watch: &ImportWatch,
) -> Result<KitStructure> {
    read_structure_with_options(importer, input, &OptionValues::new(), watch)
}

/// Read the tree using the same validated options as the subsequent import.
pub fn read_structure_with_options(
    importer: &KitImporter,
    input: &Path,
    options: &OptionValues,
    watch: &ImportWatch,
) -> Result<KitStructure> {
    if !importer.structure {
        return Err(format!("{} lists no parts to choose", importer.label));
    }
    let options = importer.complete_options(options)?;
    let scratch = scratch_dir()?;
    let output = scratch.join("structure.json");
    let result = run_helper(
        importer,
        "structure",
        input,
        &output,
        &options,
        &scratch,
        watch,
    )
    .and_then(|_| {
        let text = std::fs::read_to_string(&output).map_err(|e| e.to_string())?;
        KitStructure::parse(&text).map_err(|e| format!("{}: {e}", importer.kit_name))
    });
    let _ = std::fs::remove_dir_all(&scratch);
    result
}

/// The file the helper reads its option values from, in its scratch
/// folder; `OPERANDI_KIT_OPTIONS` names it.
pub const OPTIONS_FILE: &str = "options.json";

fn run_in(
    importer: &KitImporter,
    input: &Path,
    options: &OptionValues,
    scratch: &Path,
    watch: &ImportWatch,
) -> Result<Imported> {
    // Named after the input, so imported items get the file's name.
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Import".into());
    let output = scratch.join(format!("{stem}.{}", importer.output));
    let stdout = run_helper(importer, "import", input, &output, options, scratch, watch)?;
    let mut imported = crate::interchange::import(&output)?;
    let mut notes: Vec<String> = stdout
        .lines()
        .filter_map(|l| l.strip_prefix("note:"))
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .collect();
    notes.append(&mut imported.notes);
    imported.notes = notes;
    Ok(imported)
}

/// Runs `<helper> <verb> <input> <output>` in `scratch` and waits for it
/// (watched, stoppable, timed out); returns its stdout. An error when it
/// fails or writes no `output`.
fn run_helper(
    importer: &KitImporter,
    verb: &str,
    input: &Path,
    output: &Path,
    options: &OptionValues,
    scratch: &Path,
    watch: &ImportWatch,
) -> Result<String> {
    let who = &importer.kit_name;
    let out_log = scratch.join("helper-stdout.txt");
    let err_log = scratch.join("helper-stderr.txt");
    let file = |p: &Path| std::fs::File::create(p).map_err(|e| e.to_string());
    let input = std::path::absolute(input).map_err(|e| e.to_string())?;
    // Always written, so a helper can rely on it: an importer without
    // options gets {}.
    let options_file = scratch.join(OPTIONS_FILE);
    let json = serde_json::to_vec_pretty(options).map_err(|e| e.to_string())?;
    std::fs::write(&options_file, json)
        .map_err(|e| format!("Can't write {}: {e}", options_file.display()))?;
    let mut command = Command::new(&importer.helper);
    // No console window flashing up for the helper (no_console.rs).
    super::no_console::no_console_window(&mut command);
    // Its own process group, so Cancel stops the helper's workers too.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .arg(verb)
        .arg(&input)
        .arg(output)
        .current_dir(&importer.kit_dir)
        .env("OPERANDI_KIT_PROTOCOL", HELPER_PROTOCOL.to_string())
        .env("OPERANDI_KIT_DIR", &importer.kit_dir)
        .env("OPERANDI_KIT_OPTIONS", &options_file)
        .stdin(Stdio::null())
        .stdout(file(&out_log)?)
        .stderr(file(&err_log)?)
        .start_helper()
        .map_err(|e| format!("{who}: can't start its helper program: {e}"))?;
    let started = Instant::now();
    let mut tail = kit_progress::OutputTail::default();
    let status = loop {
        kit_progress::report(watch, &tail.new_lines(&out_log));
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if watch.is_canceled() => {
                kit_progress::stop(&mut child);
                return Err(format!("{who}: the import was canceled; nothing changed"));
            }
            None if started.elapsed() >= importer.timeout => {
                kit_progress::stop(&mut child);
                return Err(format!(
                    "{who}: the import took longer than {} s and was stopped",
                    importer.timeout.as_secs()
                ));
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let stdout = std::fs::read_to_string(&out_log).unwrap_or_default();
    if !status.success() {
        let stderr = std::fs::read_to_string(&err_log).unwrap_or_default();
        let lines: Vec<&str> = stderr.lines().filter(|l| !l.trim().is_empty()).collect();
        let tail = lines[lines.len().saturating_sub(ERROR_LINES)..].join("\n");
        let code = status
            .code()
            .map_or_else(|| "it crashed".to_owned(), |c| format!("exit code {c}"));
        return Err(if tail.is_empty() {
            format!("{who}: the helper failed ({code})")
        } else {
            format!("{who}: the helper failed ({code}):\n{tail}")
        });
    }
    if !output.is_file() {
        return Err(format!("{who}: the helper finished but wrote no file"));
    }
    Ok(stdout)
}

/// A new, empty folder for one helper run.
fn scratch_dir() -> Result<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "operandi-kit-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Can't make {}: {e}", dir.display()))?;
    Ok(dir)
}
