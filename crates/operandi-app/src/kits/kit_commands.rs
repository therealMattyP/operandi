//! The `operandi.kit.*` commands and loading kits at start-up (kits plan
//! K1; docs/KITS.md). The kit contract itself (manifest, Kits folder,
//! helper programs) lives in core: `kit_manifest`, `kit_folder`,
//! `kit_import`.
//!
//! Kit commands (kit API 2) are registered when kits are read:
//! kit_command_run.rs.
//!
//! The Kit Manager window and the install dialog (kit_manager.rs) run
//! these same commands, so a script can do everything they do. Turning a
//! kit on is the user's explicit "I trust this kit" step, since a kit can
//! run programs.
use crate::*;
use operandi_core::kit_folder::{self, FoundKit, KitState};
use operandi_core::kit_import;
use operandi_core::kit_render;
use operandi_core::kits::kit_settings;

/// Where kits keep their caches between renders (`OPERANDI_KIT_CACHE`):
/// beside the Kits folder, so installing or removing a kit leaves it.
pub(crate) fn kit_cache_root(kits: &std::path::Path) -> std::path::PathBuf {
    kits.parent().unwrap_or(kits).join("Kit Caches")
}

use operandi_core::kit_manifest::PythonCommandDecl;
use operandi_kit_host::Shown;
use operandi_python::kit_jobs;

/// Kits whose Python part is started (kit API 2): their names and
/// commands, by id.
#[derive(Default)]
pub(crate) struct KitPythons {
    pub(crate) running: BTreeMap<String, RunningKit>,
    pub(crate) workers: operandi_kit_host::Workers,
    /// What those kits have in the window.
    pub(crate) adapters: super::kit_worker::Adapters,
    /// What the kits that listen have yet to hear (`operandi.on`).
    pub(crate) changes: super::kit_changes::KitChanges,
    /// Kit items' own drawings (API 4 `draw`).
    pub(crate) item_draws: super::kit_item_draw::ItemDraws,
}

pub(crate) struct RunningKit {
    pub(crate) name: String,
    pub(crate) commands: Vec<PythonCommandDecl>,
    /// It adds mesh operations.
    pub(crate) meshops: bool,
    /// How it shows its commands' buttons.
    pub(super) shown: Shown,
}

/// A line naming a kit's Python command, read and checked.
struct KitPythonLine {
    kit: String,
    command: String,
    /// The undo step's name.
    label: String,
    answers: bool,
    query: bool,
    args: serde_json::Map<String, serde_json::Value>,
}

/// The `name:value` words after `head`, checked against what the command
/// declares. Values stay text, as they always reach the kit.
fn kit_line_args(
    head: &str,
    decl: &PythonCommandDecl,
    rest: &str,
) -> Result<serde_json::Map<String, serde_json::Value>> {
    let mut args = serde_json::Map::new();
    for w in command::tokens(rest)? {
        let Some((k, v)) = w.split_once(':') else {
            return Err(format!("{head}: give arguments as name:value ({w})"));
        };
        if !decl.args.iter().any(|a| a == k) {
            return Err(if decl.args.is_empty() {
                format!("{head} takes no arguments")
            } else {
                format!("{head} takes {}, not {k}", decl.args.join(", "))
            });
        }
        args.insert(k.to_owned(), serde_json::Value::String(v.to_owned()));
    }
    Ok(args)
}

/// `operandi.kit.remove`'s arguments without keepSettings:, and what it
/// says (false when it isn't given).
fn keep_settings(rest: &str) -> Result<(String, bool)> {
    const KEEP: &str = "keepsettings:";
    let given = |w: &&str| w.to_ascii_lowercase().starts_with(KEEP);
    let others: Vec<&str> = rest.split_whitespace().filter(|w| !given(w)).collect();
    let keep = match rest.split_whitespace().find(given) {
        None => false,
        Some(w) => match &w[KEEP.len()..] {
            "true" => true,
            "false" => false,
            other => return Err(format!("keepSettings is true or false, not {other}")),
        },
    };
    Ok((others.join(" "), keep))
}

impl Operandi {
    /// Read the Kits folder and put the importers of the kits that are on
    /// in the import table and their commands in the registry. Says so on the status line when one that's on
    /// can't load.
    pub(crate) fn load_kits(&mut self) {
        self.check_approved_workers();
        let problems = self.reload_kits();
        let paths = self.environment.paths();
        let found = kit_folder::discover(&paths.kits());
        let new = crate::kit_manager::new_kits(&found, &KitState::read(&paths.kit_state()));
        let mut parts = problems;
        if !new.is_empty() {
            // Copied in by hand: shown, never turned on by themselves.
            parts.push(match new.len() {
                1 => "1 new kit found — System > Kits…".to_owned(),
                n => format!("{n} new kits found — System > Kits…"),
            });
        }
        if !parts.is_empty() {
            self.status = parts.join("; ");
        }
    }

    /// Read the Kits folder again; returns the problems found.
    pub(crate) fn reload_kits(&mut self) -> Vec<String> {
        self.reload_kits_restarting(&[])
    }

    /// Read the Kits folder again, starting the Python parts of kits that
    /// are on and stopping those of kits that went off; the kits in
    /// `restart` start again (a new version, `operandi.kit.reload`).
    fn reload_kits_restarting(&mut self, restart: &[String]) -> Vec<String> {
        #[cfg(test)]
        crate::render_kit_tests::check_turn();
        let paths = self.environment.paths();
        operandi_core::kits::kit_hydra::set_library_folders(
            crate::kits::kit_library_preferences::load_folders(paths),
        );
        let found = kit_folder::discover_all(&paths.kits(), paths.bundled_kits().as_deref());
        let mut state = KitState::read(&paths.kit_state());
        state.checked = self.kit_pythons.workers.checked();
        self.kit_manager.updates.reload(paths, &found, &state);
        let report = kit_import::load(&found, &state);
        kit_import::replace_kit_importers(&paths.kits(), report.importers);
        let mut problems = report.problems;
        // Renderer kits (kit API 3): the Renderer choice's kit entries,
        // and the snapshot builder `operandi.render.snapshot` uses.
        operandi_cycles::kit_renderer::install();
        let renderers = kit_render::load(&found, &state, &kit_cache_root(&paths.kits()));
        kit_render::set_kit_renderers(renderers.renderers);
        // Item kinds (`[[item]]`): item.create and the Kit Item tab.
        operandi_core::kits::kit_items::set_kit_item_kinds(operandi_core::kits::kit_items::load(
            &found, &state,
        ));
        // Material kinds (`[[material]]`): operandi.shader.create and their rows.
        operandi_core::kits::kit_materials::set_kit_material_kinds(
            operandi_core::kits::kit_materials::load(&found, &state),
        );
        problems.extend(renderers.problems);
        problems.extend(self.load_kit_commands(&found, &state));
        self.sync_kit_ui(&found, &state);
        let mut added = self.sync_kit_forms(&found, &state);
        added.extend(self.sync_kit_sections(&found, &state));
        added.extend(self.sync_kit_keys(&found, &state));
        added.extend(self.sync_kit_tool_pictures(&found, &state));
        if self.show_bindings {
            self.note_input_map_kits();
        }
        problems.extend(added.iter().map(|(id, why)| format!("Kit {id}: {why}")));
        self.kits.problems.extend(added);
        problems.extend(self.sync_kit_pythons(&found, &state, restart));
        problems
    }

    /// Starts and stops kits' Python parts to match what is on.
    fn sync_kit_pythons(
        &mut self,
        found: &[FoundKit],
        state: &KitState,
        restart: &[String],
    ) -> Vec<String> {
        let mut problems = Vec::new();
        let wanted: BTreeMap<String, (&FoundKit, &operandi_core::kit_manifest::KitManifest)> =
            found
                .iter()
                .filter_map(|k| {
                    let m = k.manifest.as_ref().ok()?;
                    (state.enabled.contains(&m.kit.id) && m.python.is_some())
                        .then(|| (m.kit.id.clone(), (k, m)))
                })
                .collect();
        let stale: Vec<String> = self
            .kit_pythons
            .running
            .keys()
            .filter(|id| !wanted.contains_key(*id) || restart.contains(id))
            .cloned()
            .collect();
        let mut changed_ops = false;
        for id in stale {
            if let Some(kit) = self.kit_pythons.running.remove(&id) {
                kit_jobs::forget(&id);
                self.kit_pythons.changes.forget(&id);
                kit_jobs::push(kit_jobs::stop_job(&id, &kit.name));
                operandi_core::kit_write_folders::clear(&id);
                operandi_core::volume_memory::forget_owner(&id);
                operandi_core::kit_meshop::set_kit_on(&id, false);
                changed_ops |= kit.meshops;
            }
        }
        for (id, (kit, m)) in wanted {
            if self.kit_pythons.running.contains_key(&id) {
                continue;
            }
            let py = m.python.as_ref().map_or("python", |p| p.path.as_str());
            let dir = kit.dir.to_string_lossy().into_owned();
            let py_dir = kit.dir.join(py).to_string_lossy().into_owned();
            operandi_core::kit_write_folders::set(&id, &m.permissions.folders);
            kit_jobs::push(kit_jobs::start_job(&id, &m.kit.name, &dir, &py_dir));
            if !m.meshops.is_empty() {
                kit_jobs::install_meshop_runner();
            }
            // Also without any: an updated kit may have dropped its last one.
            problems.extend(operandi_core::kit_meshop::register_kit_ops(
                &id,
                &m.kit.name,
                &m.meshops,
            ));
            self.kit_pythons.running.insert(
                id,
                RunningKit {
                    name: m.kit.name.clone(),
                    commands: m
                        .python
                        .as_ref()
                        .map(|p| p.commands.clone())
                        .unwrap_or_default(),
                    meshops: !m.meshops.is_empty(),
                    shown: Shown::default(),
                },
            );
        }
        if changed_ops {
            self.editor.mesh_stack.forget_results();
        }
        problems
    }

    /// A kit's start job ended: its mesh operations may run now, and
    /// every stack runs again (results from before it ran said "isn't
    /// running").
    pub(crate) fn kit_started(&mut self, kit: &str) {
        if self.kit_pythons.running.get(kit).is_some_and(|k| k.meshops) {
            operandi_core::kit_meshop::set_kit_on(kit, true);
            self.editor.mesh_stack.forget_results();
        }
    }

    /// `<kit>.<command> name:value...` of a kit whose Python part runs:
    /// queued as the kit's job (one undo step, named after the command).
    /// `false` when the line isn't a kit command.
    pub(crate) fn kit_python_command(&mut self, text: &str) -> bool {
        let Some(read) = self.read_kit_python_line(text) else {
            return false;
        };
        match read.and_then(|line| self.allow_kit_python(line)) {
            Ok(line) => {
                let job = match (line.query, line.answers) {
                    (true, _) => kit_jobs::query_job,
                    (false, true) => kit_jobs::answering_job,
                    (false, false) => kit_jobs::command_job,
                };
                kit_jobs::push(job(&line.kit, &line.command, &line.label, &line.args));
                self.status = format!("{}…", line.label);
            }
            Err(m) => {
                self.status = m.clone();
                self.last_failure = Some(m);
            }
        }
        true
    }

    /// The kit command a script's `line` names when it is one that answers
    /// (`answers = true`): the script calls it in place and gets the value.
    /// `None` for every other line.
    pub(crate) fn kit_call(&self, line: &str) -> Option<Result<operandi_python::KitCall>> {
        let (kit, name) = line.split_whitespace().next()?.split_once('.')?;
        self.kit_pythons
            .running
            .get(kit)?
            .commands
            .iter()
            .find(|c| c.name == name && c.answers())?;
        let read = self
            .read_kit_python_line(line)?
            .and_then(|line| self.allow_kit_python(line));
        Some(read.map(|l| operandi_python::KitCall {
            kit: l.kit,
            command: l.command,
            args: l.args,
            query: l.query,
        }))
    }

    /// Refuses a command whose button is grey, with the same reason.
    fn allow_kit_python(&self, line: KitPythonLine) -> Result<KitPythonLine> {
        let name = format!("{}.{}", line.kit, line.command);
        match self.kit_python_state(&name).and_then(|s| s.unavailable) {
            Some(why) => Err(format!("{name}: {why}")),
            None => Ok(line),
        }
    }

    /// Queues `kit`'s renderer command on the render job in `folder`; the
    /// refusal says why it can't run now.
    pub(crate) fn run_kit_render(
        &self,
        kit: &str,
        command: &str,
        folder: &str,
        job: fn(&str, &str, &str, &str) -> kit_jobs::KitJob,
    ) -> Result<()> {
        let line = format!("{kit}.{command}");
        let read = self
            .read_kit_python_line(&line)
            .ok_or_else(|| format!("kit {kit}'s Python part isn't running"))?;
        let line = self.allow_kit_python(read?)?;
        kit_jobs::push(job(kit, command, &line.label, folder));
        Ok(())
    }

    /// Whether `line` names a command of a kit whose Python part runs.
    pub(crate) fn names_kit_python(&self, line: &str) -> bool {
        let head = line.split_whitespace().next().unwrap_or_default();
        head.split_once('.').is_some_and(|(kit, name)| {
            let running = self.kit_pythons.running.get(kit);
            running.is_some_and(|kit| kit.commands.iter().any(|c| c.name == name))
        })
    }

    /// Reads a line naming a running kit's Python command; `None` when it
    /// names no such kit.
    fn read_kit_python_line(&self, text: &str) -> Option<Result<KitPythonLine>> {
        let line = text.trim();
        let (head, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let (kit, name) = head.split_once('.')?;
        let running = self.kit_pythons.running.get(kit)?;
        let Some(decl) = running.commands.iter().find(|c| c.name == name) else {
            return Some(Err(format!("Kit {kit} has no command {name}")));
        };
        Some(kit_line_args(head, decl, rest).map(|args| KitPythonLine {
            kit: kit.to_owned(),
            command: name.to_owned(),
            label: format!("{} {}", running.name, decl.label),
            answers: decl.answers(),
            query: decl.is_query(),
            args,
        }))
    }

    /// `operandi.kit.list|install|enable|disable|reload|openFolder`.
    pub(crate) fn kit_command(&mut self, name: &str, rest: &str) {
        let removing = name == "operandi.kit.remove";
        let (rest, keep) = match keep_settings(rest) {
            Ok(split) if removing => split,
            Err(m) if removing => {
                self.refuse(&m);
                return;
            }
            _ => (rest.to_owned(), false),
        };
        let rest = rest.as_str();
        let developing = (name == "operandi.kit.install").then(|| self.developed_digests());
        let worker_result = self.worker_kit_command(name, rest);
        let result = worker_result.unwrap_or_else(|| self.kit_command_result(name, rest));
        match result {
            Ok(m) => {
                if let Some(before) = developing {
                    self.end_replaced_development(&before);
                    self.reconcile_worker_kits();
                }
                self.status = m;
                if removing {
                    self.forget_removed_kit(name, rest, keep);
                }
            }
            Err(m) => {
                self.status = m.clone();
                self.last_failure = Some(m);
            }
        }
    }

    /// `operandi.kit.remove id:<kit>` worked: what its panels kept goes
    /// too, and its settings unless keepSettings:true.
    fn forget_removed_kit(&mut self, name: &str, rest: &str, keep_settings: bool) {
        let Ok(tokens) = command::tokens(rest) else {
            return;
        };
        if let Ok(b) = operandi_core::command_args::bind(name, &tokens, &["id"])
            && let Some(id) = b[0]
        {
            self.forget_kit_panel_values(id);
            if keep_settings {
                return;
            }
            let folder = self.environment.paths().kit_settings();
            if let Err(error) = kit_settings::forget(&folder, id) {
                self.status = error;
            }
        }
    }

    fn kit_command_result(&mut self, name: &str, rest: &str) -> Result<String> {
        let tokens = command::tokens(rest)?;
        let bind = |names: &[&str]| operandi_core::command_args::bind(name, &tokens, names);
        let kits_dir = self.environment.paths().kits();
        let bundled_dir = self.environment.paths().bundled_kits();
        let discover = || kit_folder::discover_all(&kits_dir, bundled_dir.as_deref());
        let state_path = self.environment.paths().kit_state();
        match name {
            "operandi.kit.list" => {
                let found = discover();
                if found.is_empty() {
                    return Ok(format!(
                        "No kits installed (Kits folder: {})",
                        kits_dir.display()
                    ));
                }
                let state = KitState::read(&state_path);
                let lines: Vec<String> = found
                    .iter()
                    .map(|k| describe(k, &state, &self.kits.problems))
                    .collect();
                Ok(format!("{} kits: {}", found.len(), lines.join("; ")))
            }
            "operandi.kit.install" => {
                let b = bind(&["path", "replace"])?;
                let Some(path) = b[0] else {
                    // Install Kit…: ask for a package, then show it.
                    return self.choose_kit_package();
                };
                let replace = b[1].is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
                let id = kit_folder::install(std::path::Path::new(path), &kits_dir, replace)?;
                let mut state = KitState::read(&state_path);
                if state.known.insert(id.clone()) {
                    state.write(&state_path)?;
                }
                self.kit_manager.stale();
                let installed = discover().into_iter().find(|k| k.id() == id && !k.bundled);
                if installed.as_ref().is_some_and(|k| state.is_on(k)) {
                    // Replacing a kit that's on: pick up its new parts.
                    let problems = self.reload_kits_restarting(std::slice::from_ref(&id));
                    return Ok(with_problems(format!("Kit {id} updated"), &problems));
                }
                Ok(format!(
                    "Installed kit {id}, off. Turn it on with operandi.kit.enable id:{id} if you trust it: kits can run programs."
                ))
            }
            "operandi.kit.enable" | "operandi.kit.disable" => {
                let b = bind(&["id"])?;
                let id = b[0].ok_or(format!("{name} needs id:<kit id>"))?.to_owned();
                let on = name == "operandi.kit.enable";
                let found = discover();
                let kit = found.iter().find(|k| k.id() == id);
                let mut state = KitState::read(&state_path);
                let mut trust = String::new();
                if on {
                    let kit = kit.ok_or(format!("No kit {id} in the Kits folder"))?;
                    if let Err(e) = &kit.manifest {
                        return Err(format!("Kit {id} can't load: {e}"));
                    }
                    if kit.reference.as_ref().is_some_and(|r| !r.platform_ok) {
                        return Err(format!("Kit {id} is not for this platform"));
                    }
                    state.set_on(kit, true);
                    state.known.insert(id.clone());
                    if let Ok(m) = &kit.manifest
                        && !m.permissions.is_empty()
                    {
                        trust = format!(". It {}", m.permissions.describe());
                    }
                } else if !kit.is_some_and(|k| state.set_on(k, false)) {
                    // A kit that's gone may still be listed as on.
                    if !state.enabled.remove(&id) {
                        if kit.is_some() && state.known.insert(id.clone()) {
                            // Leaving a new kit off is a choice too: no longer new.
                            state.write(&state_path)?;
                            self.kit_manager.stale();
                        }
                        return Ok(format!("Kit {id} is already off"));
                    }
                    state.known.insert(id.clone());
                } else {
                    state.known.insert(id.clone());
                }
                state.write(&state_path)?;
                let problems = self.reload_kits();
                let message = if on {
                    let types: Vec<String> = kit_import::kit_importers_in(&kits_dir)
                        .iter()
                        .filter(|i| i.kit_id == id)
                        .flat_map(|i| i.extensions.iter().map(|e| format!(".{e}")))
                        .collect();
                    let commands: Vec<String> =
                        self.kits
                            .commands
                            .iter()
                            .filter(|c| c.kit_id == id)
                            .map(|c| c.decl.name.clone())
                            .chain(self.kit_pythons.running.get(&id).into_iter().flat_map(|k| {
                                k.commands.iter().map(|c| format!("{id}.{}", c.name))
                            }))
                            .collect();
                    let mut adds = Vec::new();
                    if !types.is_empty() {
                        adds.push(format!("File > Import reads {}", types.join(", ")));
                    }
                    if !commands.is_empty() {
                        adds.push(format!("commands {}", commands.join(", ")));
                    }
                    let renderers: Vec<String> = kit_render::kit_renderers()
                        .iter()
                        .filter(|r| r.kit_id == id)
                        .map(|r| r.choice_label())
                        .collect();
                    if !renderers.is_empty() {
                        adds.push(format!(
                            "the Render item's Renderer offers {}",
                            renderers.join(", ")
                        ));
                    }
                    // A reference-style kit adds nothing yet (step 2).
                    if let Some(r) = kit.and_then(|k| k.reference.as_ref()) {
                        adds.push(format!("{}; it adds nothing yet", r.summary()));
                    }
                    let mut m = if adds.is_empty() {
                        format!("Kit {id} is on")
                    } else {
                        format!("Kit {id} is on: {}", adds.join("; "))
                    };
                    m.push_str(&trust);
                    m
                } else {
                    format!("Kit {id} is off")
                };
                Ok(with_problems(message, &problems))
            }
            "operandi.kit.reload" => {
                let restart: Vec<String> = self.kit_pythons.running.keys().cloned().collect();
                let problems = self.reload_kits_restarting(&restart);
                let n = kit_import::kit_importers_in(&kits_dir).len();
                let mut message = format!("Kits read again: {n} file types from kits");
                if !self.kits.commands.is_empty() {
                    message.push_str(&format!(", {} commands", self.kits.commands.len()));
                }
                Ok(with_problems(message, &problems))
            }
            "operandi.kit.remove" => {
                let b = bind(&["id"])?;
                let id = b[0].ok_or(format!("{name} needs id:<kit id>"))?.to_owned();
                if !kits_dir.join(&id).is_dir() {
                    return Err(format!("No kit {id} in the Kits folder"));
                }
                // Off first, so its commands, menus and panels leave.
                let mut state = KitState::read(&state_path);
                let was_on = state.enabled.contains(&id);
                state.forget(&id);
                state.write(&state_path)?;
                if was_on {
                    self.reload_kits();
                }
                kit_folder::remove(&kits_dir, &id)?;
                let problems = self.reload_kits();
                Ok(with_problems(format!("Removed kit {id}"), &problems))
            }
            "operandi.kit.manager" => {
                self.toggle_palette(crate::kit_manager::WINDOW_HASH);
                Ok(self.status.clone())
            }
            "operandi.kit.panelSet" => {
                let b = bind(&["panel", "key", "value"])?;
                let panel = b[0].ok_or(format!("{name} needs panel:<kit>.<panel>"))?;
                let key = b[1].ok_or(format!("{name} needs key:<value key>"))?;
                self.kit_panel_set(panel, key, b[2].unwrap_or(""))
            }
            "operandi.kit.openFolder" => {
                std::fs::create_dir_all(&kits_dir).map_err(|e| e.to_string())?;
                crate::bug_report::reveal(&kits_dir).map_err(|e| e.to_string())?;
                Ok(format!("Kits folder: {}", kits_dir.display()))
            }
            _ => Err(format!("Unknown kit command {name}")),
        }
    }
}

/// One kit for `operandi.kit.list`: its commands, and the ones another
/// kit has (`problems`: kit id, problem).
fn describe(kit: &FoundKit, state: &KitState, problems: &[(String, String)]) -> String {
    let id = kit.id();
    match &kit.manifest {
        Err(e) => format!("{id} (can't load: {e})"),
        Ok(m) if m.kit.api_version == operandi_kit_worker::api::MANIFEST_API => {
            format!("{id} {} (API 4 worker, see Kit Manager)", m.kit.version)
        }
        Ok(m) if kit.reference.as_ref().is_some_and(|r| !r.platform_ok) => {
            format!("{id} {} (not for this platform)", m.kit.version)
        }
        Ok(m) => {
            let on = match (state.is_on(kit), kit.bundled) {
                (true, true) => "on, bundled",
                (false, true) => "off, bundled",
                (true, false) => "on",
                (false, false) => "off",
            };
            let types: Vec<String> = m
                .importers
                .iter()
                .flat_map(|i| i.extensions.iter().map(|e| format!(".{e}")))
                .collect();
            let mut adds = if types.is_empty() {
                String::new()
            } else {
                format!(", imports {}", types.join(" "))
            };
            if !m.commands.is_empty() {
                let names: Vec<&str> = m.commands.iter().map(|c| c.name.as_str()).collect();
                adds.push_str(&format!(", commands {}", names.join(" ")));
            }
            if !m.renderers.is_empty() {
                let names: Vec<String> = m
                    .renderers
                    .iter()
                    .map(|r| format!("{id}.{}", r.name))
                    .collect();
                adds.push_str(&format!(", renderers {}", names.join(" ")));
            }
            if let Some(py) = &m.python {
                adds.push_str(", Python");
                if !py.commands.is_empty() {
                    let names: Vec<String> = py
                        .commands
                        .iter()
                        .map(|c| format!("{id}.{}", c.name))
                        .collect();
                    adds.push_str(&format!(", commands {}", names.join(" ")));
                }
            }
            if !m.meshops.is_empty() {
                let labels: Vec<&str> = m.meshops.iter().map(|o| o.label.as_str()).collect();
                adds.push_str(&format!(", mesh operations {}", labels.join(", ")));
            }
            if !m.permissions.is_empty() {
                adds.push_str(&format!(", {}", m.permissions.describe()));
            }
            let left_out: Vec<&str> = problems
                .iter()
                .filter(|(kit_id, _)| *kit_id == id)
                .map(|(_, p)| p.as_str())
                .collect();
            if !left_out.is_empty() {
                adds.push_str(&format!(", {}", left_out.join(", ")));
            }
            if let Some(r) = &kit.reference {
                adds.push_str(&format!(", {}", r.summary()));
                if r.licence.is_none() {
                    adds.push_str(", licence not stated");
                }
            }
            format!("{id} {} ({on}{adds})", m.kit.version)
        }
    }
}

pub(super) fn with_problems(message: String, problems: &[String]) -> String {
    if problems.is_empty() {
        message
    } else {
        format!("{message}. {}", problems.join("; "))
    }
}
