//! Kits without typing (docs/KITS.md, "Kit Manager"): installing a kit
//! package (`.opkit`) from Finder, a window drop or System > Install Kit…,
//! and the Kit Manager window (System > Kits…).
//!
//! - Every route to a package opens one install dialog (UIC-80..99, the
//!   shared form dialog): what the kit is, what it adds, and
//!   whether it replaces an installed version. "Install and Turn On"
//!   (Return) is the trust step: the kit is installed and turned on.
//!   "Install Only" leaves it off. Cancel changes nothing. A package that
//!   can't be read says why in the same frame (a notice).
//! - The Kit Manager is a palette drawn with the shared form panel
//!   (UIC-100..125): one section per kit with its on switch, what it adds,
//!   its problems and its buttons. Turning a kit on there shows the same
//!   trust summary first; Remove asks before it deletes the kit's folder.
//! - Every button runs an `operandi.kit.*` line, so the Command History
//!   shows it and a script can do the same (UIC-160).
use crate::*;
use operandi_core::kit_folder::{self, FoundKit, KitState, Package};
use operandi_core::kit_manifest::KitManifest;
use operandi_core::kits::kit_settings;
use operandi_core::kits::kit_worker_package::{WorkerPackage, is_worker_folder};
use operandi_kit_worker::api::MANIFEST_API;

/// The Kit Manager palette's hash (`layout.window hash:kitManager`).
pub(crate) const WINDOW_HASH: &str = "kitManager";

/// The open kit dialogs and the Kit Manager's list.
#[derive(Default)]
pub(crate) struct KitManager {
    /// The kits found when the window last looked; `None` reads again.
    listing: Option<Vec<FoundKit>>,
    install: Option<InstallAsk>,
    ask: Option<Ask>,
    pub(crate) updates: Box<super::kit_updates::Updates>,
    /// Get Arnold Kit… downloads (kit_get_ui.rs).
    pub(crate) get: crate::kits::kit_get_ui::KitGet,
}

/// The install dialog for one package.
struct InstallAsk {
    path: std::path::PathBuf,
    id: String,
    /// The id is installed already: installing replaces it.
    replaces: bool,
    worker: bool,
    dialog: form::Dialog,
}

/// The Kit Manager's other questions.
/// The Remove dialog's checkbox row.
const KEEP_SETTINGS: &str = "keep-settings";

enum Ask {
    /// Turn kit `0` on: its trust summary (UIC-97).
    TurnOn(String, form::Dialog),
    TurnOnWorker(String, String, form::Dialog),
    /// "I am developing this kit" for kit `0`.
    Develop(String, form::Dialog),
    /// Remove kit `0`: deletes its folder.
    Remove(String, form::Dialog),
    /// A package that can't be installed, and why.
    Notice(form::Dialog),
}

impl KitManager {
    /// Tests: the open Remove Kit dialog.
    #[cfg(test)]
    pub(crate) fn remove_dialog(&mut self) -> Option<&mut form::Dialog> {
        match &mut self.ask {
            Some(Ask::Remove(_, d)) => Some(d),
            _ => None,
        }
    }
    /// Whether a kit dialog is open (the app's modal list).
    pub(crate) fn dialog_open(&self) -> bool {
        self.install.is_some() || self.ask.is_some()
    }
    /// The Kits folder changed: read it again when next shown.
    pub(crate) fn stale(&mut self) {
        self.listing = None;
    }
    /// The install dialog's message, while one is open (tests).
    #[cfg(test)]
    pub(crate) fn install_message(&self) -> Option<&str> {
        self.install
            .as_ref()
            .map(|a| a.dialog.rows[0].label.as_str())
    }
    /// The open notice or question's message (tests).
    #[cfg(test)]
    pub(crate) fn ask_message(&self) -> Option<&str> {
        match &self.ask {
            Some(
                Ask::TurnOn(_, d)
                | Ask::TurnOnWorker(_, _, d)
                | Ask::Develop(_, d)
                | Ask::Remove(_, d)
                | Ask::Notice(d),
            ) => Some(d.rows[0].label.as_str()),
            None => None,
        }
    }
}

/// What kit `m` adds, one phrase each ("imports .step .stp").
pub(crate) fn kit_adds(m: &KitManifest) -> Vec<String> {
    let mut adds = Vec::new();
    let types: Vec<String> = m
        .importers
        .iter()
        .flat_map(|i| i.extensions.iter().map(|e| format!(".{e}")))
        .collect();
    if !types.is_empty() {
        adds.push(format!("File > Import reads {}", types.join(" ")));
    }
    if !m.commands.is_empty() {
        let names: Vec<String> = m.commands.iter().map(|c| c.name.clone()).collect();
        adds.push(format!("commands {}", names.join(", ")));
    }
    if !m.renderers.is_empty() {
        let labels: Vec<&str> = m.renderers.iter().map(|r| r.label.as_str()).collect();
        adds.push(format!(
            "renderers {} (Render item > Renderer)",
            labels.join(", ")
        ));
    }
    if let Some(py) = &m.python
        && !py.commands.is_empty()
    {
        let id = &m.kit.id;
        let names: Vec<String> = py
            .commands
            .iter()
            .map(|c| format!("{id}.{}", c.name))
            .collect();
        adds.push(format!("Python commands {}", names.join(", ")));
    }
    if !m.meshops.is_empty() {
        let labels: Vec<&str> = m.meshops.iter().map(|o| o.label.as_str()).collect();
        adds.push(format!("mesh operations {}", labels.join(", ")));
    }
    if !m.menus.is_empty() {
        let paths: Vec<String> = m
            .menus
            .iter()
            .map(|e| {
                let mut parts = vec![operandi_core::kit_manifest::KITS_MENU];
                parts.extend(e.segments());
                parts.join(" > ")
            })
            .collect();
        adds.push(format!("menu entries {}", paths.join(", ")));
    }
    if !m.panels.is_empty() {
        let labels: Vec<&str> = m.panels.iter().map(|p| p.label.as_str()).collect();
        adds.push(format!("panels {}", labels.join(", ")));
    }
    if !m.forms.is_empty() {
        let names: Vec<String> = m
            .forms
            .iter()
            .map(|f| match &f.tab {
                Some(tab) => format!("a {tab} toolbox tab"),
                None => f.file.clone(),
            })
            .collect();
        adds.push(format!(
            "to Operandi's panels and menus {}",
            names.join(", ")
        ));
    }
    if !m.properties.is_empty() {
        let labels: Vec<&str> = m.properties.iter().map(|s| s.label.as_str()).collect();
        adds.push(format!("Properties sections {}", labels.join(", ")));
    }
    if !m.keymaps.is_empty() {
        let keys: Vec<String> = m
            .keymaps
            .iter()
            .map(|k| format!("{} for {}", k.chord, k.line))
            .collect();
        adds.push(format!("keys {}", keys.join(", ")));
    }
    if !m.settings.is_empty() {
        adds.push(format!("preferences (Preferences > Kits > {})", m.kit.name));
    }
    if m.python.is_some() {
        adds.push("a Python part (needs Python scripting)".into());
    }
    adds
}

/// What kit `m` adds, counted ("24 Python commands"), for the Kit
/// Manager's row, where [`kit_adds`]' full lists run to many lines.
pub(crate) fn kit_adds_counted(m: &KitManifest) -> Vec<String> {
    let count = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    let types: usize = m.importers.iter().map(|i| i.extensions.len()).sum();
    let python = m.python.as_ref().map_or(0, |p| p.commands.len());
    let mut adds: Vec<String> = [
        count(types, "import file type", "import file types"),
        count(m.commands.len(), "command", "commands"),
        count(m.renderers.len(), "renderer", "renderers"),
        count(python, "Python command", "Python commands"),
        count(m.meshops.len(), "mesh operation", "mesh operations"),
        count(m.menus.len(), "menu entry", "menu entries"),
        count(m.panels.len(), "panel", "panels"),
        count(m.forms.len(), "form", "forms"),
        count(
            m.properties.len(),
            "Properties section",
            "Properties sections",
        ),
        count(m.keymaps.len(), "key", "keys"),
        count(m.settings.len(), "preference", "preferences"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if m.python.is_some() {
        adds.push("a Python part (needs Python scripting)".into());
    }
    adds
}

/// The lines every kit summary starts with: name, version, authors,
/// licence, description and what it adds.
fn summary_lines(m: &KitManifest) -> Vec<String> {
    let k = &m.kit;
    let mut lines = vec![format!("{} {}", k.name, k.version)];
    if let Some(min) = &k.min_operandi {
        lines.push(format!("Works with Operandi {} or newer", min.trim()));
    }
    if !k.authors.is_empty() {
        lines.push(format!("By {}", k.authors.join(", ")));
    }
    lines.push(format!("Licence {}", k.licence));
    if !k.description.trim().is_empty() {
        lines.push(k.description.trim().to_owned());
    }
    // The kit's known issue, before the trust step decides (UIC-97).
    if let Some(notice) = k.notice.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        lines.push(format!("Note: {notice}"));
    }
    let adds = kit_adds(m);
    if !adds.is_empty() {
        lines.push(format!("Adds {}", adds.join("; ")));
    } else if k.api_version < MANIFEST_API {
        // What a worker's own tables add is listed with its review.
        lines.push("Adds nothing yet".into());
    }
    if !m.permissions.is_empty() {
        lines.push(format!("Reaches: it {}", m.permissions.describe()));
    }
    lines
}

/// The words of the trust step: a kit can run programs.
const TRUST: &str =
    "A kit can run programs on this computer. Turn it on only if you trust where it came from.";

/// The install dialog's message for package `m`; `installed` is the
/// version in the Kits folder it would replace.
pub(crate) fn install_message(m: &KitManifest, installed: Option<&KitManifest>) -> String {
    let mut lines = summary_lines(m);
    match installed {
        Some(old) if old.kit.version == m.kit.version => lines.push(format!(
            "Replaces the installed {} (same version)",
            old.kit.name
        )),
        Some(old) => lines.push(format!(
            "Replaces the installed version {}",
            old.kit.version
        )),
        None => {}
    }
    lines.push(TRUST.into());
    lines.join("\n")
}

/// Turning kit `m` on from the Kit Manager: its summary and the trust
/// words (UIC-97).
pub(crate) fn turn_on_message(m: &KitManifest) -> String {
    let mut lines = summary_lines(m);
    lines.push(TRUST.into());
    lines.join("\n")
}

/// The ids of good kits in the Kits folder that Operandi has never seen
/// (copied in by hand): shown as New, never turned on by themselves.
pub(crate) fn new_kits(found: &[FoundKit], state: &KitState) -> Vec<String> {
    found
        .iter()
        .filter_map(|k| k.manifest.as_ref().ok())
        .map(|m| m.kit.id.clone())
        .filter(|id| state.is_new(id))
        .collect()
}

/// A path as a command-line value.
fn quoted(path: &std::path::Path) -> String {
    format!("{{{}}}", path.display())
}

impl Operandi {
    /// Install Kit…: ask for a package (starting in Downloads), then show
    /// the install dialog.
    pub(crate) fn choose_kit_package(&mut self) -> Result<String> {
        let folder = dirs_downloads().unwrap_or_else(|| self.environment.paths().kits());
        if self.choose(
            crate::file_chooser::Choose::KitPackage { folder },
            crate::file_chooser::Purpose::InstallKit,
        ) {
            Ok("Choose a kit package to install".into())
        } else {
            Err("No file panel is available; use operandi.kit.install path:<package>".into())
        }
    }

    /// Opening a `.opkit` (Finder, a drop, Install Kit…): read it and show
    /// what it is before anything is installed.
    pub(crate) fn ask_install_kit(&mut self, path: &std::path::Path) {
        if self.kit_manager.dialog_open() {
            return;
        }
        let title = "Install Kit";
        match Package::read(path) {
            Ok(package) => {
                let kits_dir = self.environment.paths().kits();
                let installed = kit_folder::installed(&kits_dir, package.id());
                let replaces = kits_dir.join(package.id()).exists();
                let message = install_message(&package.manifest, installed.as_ref());
                let worker = package.manifest.kit.api_version == MANIFEST_API;
                let dialog = if worker {
                    form::Dialog::confirm(title, &message).ok_label("Install")
                } else {
                    form::Dialog::confirm(title, &message)
                        .ok_label("Install and Turn On")
                        .extras(&["Install Only"])
                };
                self.status = format!("Install kit {}?", package.manifest.kit.name);
                self.kit_manager.install = Some(InstallAsk {
                    path: path.to_owned(),
                    id: package.id().to_owned(),
                    replaces,
                    worker,
                    dialog,
                });
            }
            Err(e) => {
                let message = format!("{} can't be installed.\n{e}", path.display());
                self.status = e.clone();
                self.last_failure = Some(e);
                self.kit_manager.ask = Some(Ask::Notice(form::Dialog::notice(title, &message)));
            }
        }
    }

    /// The install dialog's answer: install, and turn on with `on`.
    pub(crate) fn answer_install_kit(&mut self, on: bool) {
        let Some(ask) = self.kit_manager.install.take() else {
            return;
        };
        let replace = if ask.replaces { " replace:true" } else { "" };
        self.last_failure = None;
        self.execute(&format!(
            "operandi.kit.install path:{}{replace}",
            quoted(&ask.path)
        ));
        if self.last_failure.is_some() {
            // The install said why on the status line; don't turn on
            // whatever an earlier version left there.
            return;
        }
        if on && !ask.worker {
            self.execute(&format!("operandi.kit.enable id:{}", ask.id));
        }
    }

    /// One frame of the open kit dialog, if any.
    pub(crate) fn kit_manager_dialogs(&mut self, ctx: &Context) {
        self.poll_kit_get();
        self.poll_kit_updates(ctx);
        if let Some(mut ask) = self.kit_manager.install.take() {
            let outcome = self.show_form(ctx, &mut ask.dialog);
            self.kit_manager.install = Some(ask);
            match outcome {
                form::Outcome::Ok => self.answer_install_kit(true),
                form::Outcome::Extra(0) => self.answer_install_kit(false),
                form::Outcome::Open => {}
                _ => {
                    self.kit_manager.install = None;
                    self.status = "Kit not installed".into();
                }
            }
            return;
        }
        let Some(ask) = self.kit_manager.ask.take() else {
            return;
        };
        match ask {
            Ask::TurnOn(id, mut d) => match self.show_form(ctx, &mut d) {
                form::Outcome::Ok => self.execute(&format!("operandi.kit.enable id:{id}")),
                form::Outcome::Open => self.kit_manager.ask = Some(Ask::TurnOn(id, d)),
                _ => self.status = format!("Kit {id} stays off"),
            },
            Ask::TurnOnWorker(id, digest, mut d) => match self.show_form(ctx, &mut d) {
                form::Outcome::Ok => self.enable_reviewed_worker(id, digest),
                form::Outcome::Open => {
                    self.kit_manager.ask = Some(Ask::TurnOnWorker(id, digest, d))
                }
                _ => self.status = format!("Kit {id} stays off"),
            },
            Ask::Develop(id, mut d) => match self.show_form(ctx, &mut d) {
                form::Outcome::Ok => self.set_kit_developing(&id, true),
                form::Outcome::Open => self.kit_manager.ask = Some(Ask::Develop(id, d)),
                _ => self.status = format!("Kit {id} asks again when its files change"),
            },
            Ask::Remove(id, mut d) => match self.show_form(ctx, &mut d) {
                form::Outcome::Ok => {
                    let keep = if d.values.bool(KEEP_SETTINGS) {
                        " keepSettings:true"
                    } else {
                        ""
                    };
                    self.execute(&format!("operandi.kit.remove id:{id}{keep}"));
                }
                form::Outcome::Open => self.kit_manager.ask = Some(Ask::Remove(id, d)),
                _ => self.status = format!("Kit {id} kept"),
            },
            Ask::Notice(mut d) => {
                if self.show_form(ctx, &mut d) == form::Outcome::Open {
                    self.kit_manager.ask = Some(Ask::Notice(d));
                }
            }
        }
    }

    /// Ask before turning kit `id` on from the Kit Manager.
    pub(crate) fn ask_turn_on_kit(&mut self, id: &str) {
        let kits_dir = self.environment.paths().kits();
        let folder = kits_dir.join(id);
        if is_worker_folder(&folder) {
            self.ask_turn_on_worker(id, &folder);
            return;
        }
        match kit_folder::installed(&kits_dir, id) {
            Some(m) => {
                let d =
                    form::Dialog::confirm("Turn On Kit", &turn_on_message(&m)).ok_label("Turn On");
                self.kit_manager.ask = Some(Ask::TurnOn(id.to_owned(), d));
            }
            None => self.execute(&format!("operandi.kit.enable id:{id}")),
        }
    }

    /// UIC-97/98: review the exact installed bytes and their declared access.
    fn ask_turn_on_worker(&mut self, id: &str, folder: &std::path::Path) {
        let title = "Turn On Kit";
        self.kit_manager.ask = Some(match WorkerPackage::read_installed(folder) {
            Ok(package) => {
                let mut message = turn_on_message(&package.manifest);
                match operandi_kit_host::interaction_review(&package) {
                    Ok(details) => {
                        for detail in details {
                            message.push('\n');
                            message.push_str(&detail);
                        }
                    }
                    Err(error) => {
                        self.kit_manager.ask =
                            Some(Ask::Notice(form::Dialog::notice(title, &error)));
                        return;
                    }
                }
                let files = package.payload_paths().collect::<Vec<_>>();
                if !files.is_empty() {
                    message.push_str(&format!("\nRuntime files: {}", files.join(", ")));
                }
                message.push_str(
                    "\nThe worker runs with your account's file, program and network access.",
                );
                message.push_str("\nIt starts with Operandi from now on, until its files change.");
                message.push_str(&format!("\nInstalled SHA-256: {}", package.digest));
                let dialog = form::Dialog::confirm(title, &message).ok_label("Turn On");
                Ask::TurnOnWorker(id.into(), package.digest, dialog)
            }
            Err(error) => Ask::Notice(form::Dialog::notice(title, &error)),
        });
    }

    /// Ask before kit `id` may change its own code without a review.
    pub(crate) fn ask_develop_kit(&mut self, id: &str) {
        let message = format!(
            "Developing kit {id}?\nIt stays approved when its files change, so whatever is in its folder runs with your account's access. Use this only for a kit you write yourself.",
        );
        let d = form::Dialog::confirm("Develop Kit", &message).ok_label("Develop");
        self.kit_manager.ask = Some(Ask::Develop(id.to_owned(), d));
    }

    /// Ask before removing kit `id` (its folder is deleted).
    pub(crate) fn ask_remove_kit(&mut self, id: &str) {
        let folder = self.environment.paths().kits().join(id);
        let message = format!(
            "Remove kit {id}? Its folder is deleted:\n{}\nScenes that use it still open; its parts show as missing.",
            folder.display()
        );
        let mut rows = vec![form::Row::message(&message)];
        if kit_settings::has_any(&self.environment.paths().kit_settings(), id) {
            rows.push(
                form::Row::check(KEEP_SETTINGS, "Keep Its Settings", false)
                    .tip("The kit finds them again if you install it later"),
            );
        }
        let d = form::Dialog::with_defaults("Remove Kit", rows).ok_label("Remove");
        self.kit_manager.ask = Some(Ask::Remove(id.to_owned(), d));
    }

    /// The kits the Kit Manager shows, read once until something changes.
    fn kit_listing(&mut self) -> Vec<FoundKit> {
        if self.kit_manager.listing.is_none() {
            let found = kit_folder::discover(&self.environment.paths().kits());
            self.kit_manager.listing = Some(found);
        }
        self.kit_manager.listing.clone().unwrap_or_default()
    }

    /// The Kit Manager's tabs: the buttons for every kit, then a section
    /// per kit (UIC-100..125).
    fn kit_manager_tabs(&mut self) -> (Vec<form::panel::Tab>, form::Values) {
        use form::Row;
        use form::panel::{Section, Tab};
        let found = self.kit_listing();
        let state = KitState::read(&self.environment.paths().kit_state());
        let mut sections = vec![Section::plain(vec![
            Row::button("install", "Install Kit…").tip("Install a kit package (.opkit or .zip)"),
            Row::button("reload", "Reload").tip("Read the Kits folder again"),
            Row::button("folder", "Show Kits Folder").tip("Show the Kits folder in Finder"),
        ])];
        if found.is_empty() {
            sections[0].rows.push(Row::message(
                "No kits installed. Install a kit package, or drop one on the window.",
            ));
        }
        for kit in &found {
            let id = kit.id();
            let mut rows = Vec::new();
            let name = match &kit.manifest {
                Err(e) => {
                    rows.push(Row::message(&format!("Can't load: {e}")));
                    format!("{id} (can't load)")
                }
                Ok(m) => {
                    let worker = m.kit.api_version == MANIFEST_API;
                    let (on, worker_status) = if worker {
                        self.kit_pythons.workers.status(&id)
                    } else {
                        (state.enabled.contains(&id), "")
                    };
                    if state.is_new(&id) {
                        rows.push(Row::message(
                            "New: copied into the Kits folder, not turned on yet.",
                        ));
                        rows.push(
                            Row::button(&format!("{id}.turnOn"), "Turn On…")
                                .tip("Shows what the kit adds, then turns it on"),
                        );
                    } else {
                        rows.push(
                            Row::check(&format!("{id}.on"), "On", on)
                                .tip("Turning a kit on lets it run its programs"),
                        );
                    }
                    rows.push(Row::message(&format!(
                        "Version {} · Licence {}",
                        m.kit.version, m.kit.licence
                    )));
                    if worker {
                        rows.push(Row::message(worker_status));
                        if let Some(label) = self.kit_pythons.workers.tool_label(&id) {
                            rows.push(Row::button(&format!("{id}.tool"), label));
                        }
                        rows.push(
                            Row::check(
                                &format!("{id}.develop"),
                                "I Am Developing This Kit",
                                state.developing.contains(&id),
                            )
                            .tip("Stays approved when its files change. For a kit you write"),
                        );
                    }
                    let adds = kit_adds(m);
                    if !adds.is_empty() {
                        // Counts in the panel; every name in the tip.
                        rows.push(
                            Row::message(&format!("Adds {}", kit_adds_counted(m).join(", ")))
                                .tip(format!("Adds {}", adds.join("; "))),
                        );
                    }
                    if on && super::kit_forms::adds_to_interface(m) {
                        rows.push(interface_row(&id, &state));
                    }
                    if !m.permissions.is_empty() {
                        rows.push(Row::message(&format!(
                            "Reaches: it {}",
                            m.permissions.describe()
                        )));
                    }
                    if let Some(r) = &kit.reference {
                        rows.push(Row::message(&r.summary()));
                    }
                    let found = kit.problems.iter().filter(|_| !on);
                    let loaded = self.kits.problems.iter().filter(|(k, _)| *k == id);
                    for problem in found.chain(loaded.map(|(_, problem)| problem)) {
                        rows.push(Row::message(&format!("Problem: {problem}")));
                    }
                    // TODO: "Reset Import Options" per kit comes with the
                    // import options (branch kit-import-progress), which
                    // aren't on main yet.
                    let mark = if state.is_new(&id) {
                        " · New"
                    } else if state.developing.contains(&id) {
                        " · Developing"
                    } else {
                        ""
                    };
                    format!("{} {}{mark}", m.kit.name, m.kit.version)
                }
            };
            rows.push(Row::message(&format!("Folder {}", kit.dir.display())));
            rows.push(Row::button(&format!("{id}.show"), "Show Folder"));
            rows.push(
                Row::button(&format!("{id}.remove"), "Remove…")
                    .tip("Deletes the kit's folder, after asking"),
            );
            sections.push(Section::new(&name, rows));
        }
        let tabs = vec![Tab::new("Kits", sections)];
        let rows: Vec<form::Row> = tabs[0]
            .sections
            .iter()
            .flat_map(|s| s.rows.iter().cloned())
            .collect();
        let values = form::Values::defaults(&rows);
        (tabs, values)
    }

    /// The Kit Manager window's contents.
    pub(crate) fn kit_manager_ui(&mut self, ui: &mut egui::Ui) {
        const PANEL: &str = "Kit Manager";
        let (tabs, mut values) = self.kit_manager_tabs();
        let mut state = self.dialog_memory.panel(PANEL);
        let changes = form::panel::show(
            ui,
            PANEL,
            &tabs,
            &mut state,
            &mut values,
            &Default::default(),
        );
        if changes.state {
            self.dialog_memory.set_panel(PANEL, state);
            let _ = self
                .dialog_memory
                .save(&self.environment.paths().dialog_values());
        }
        for key in changes.keys {
            self.kit_manager_pressed(&key, &values);
        }
    }

    /// A Kit Manager row was clicked or switched.
    pub(crate) fn kit_manager_pressed(&mut self, key: &str, values: &form::Values) {
        match key {
            "install" => self.execute("operandi.kit.install"),
            "reload" => self.execute("operandi.kit.reload"),
            "folder" => self.execute("operandi.kit.openFolder"),
            _ => {
                let Some((id, what)) = key.rsplit_once('.') else {
                    return;
                };
                match what {
                    "on" if values.bool(key) => self.ask_turn_on_kit(id),
                    "on" => self.execute(&format!("operandi.kit.disable id:{id}")),
                    "turnOn" => self.ask_turn_on_kit(id),
                    "develop" if values.bool(key) => self.ask_develop_kit(id),
                    "develop" => self.set_kit_developing(id, false),
                    "tool" => self.execute(&format!("operandi.kit.tool id:{id}")),
                    INTERFACE => self.execute(&format!(
                        "{} id:{id} show:{}",
                        super::kit_forms::SHOW,
                        values.bool(key)
                    )),
                    "remove" => self.ask_remove_kit(id),
                    "show" => {
                        let dir = self.environment.paths().kits().join(id);
                        if let Err(e) = crate::bug_report::reveal(&dir) {
                            self.status = format!("Can't show {}: {e}", dir.display());
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

/// The key of the "Show in Operandi's panels and menus" switch.
const INTERFACE: &str = "interface";

/// Kit `id`'s switch for what it adds to Operandi's own panels and menus.
fn interface_row(id: &str, state: &KitState) -> form::Row {
    form::Row::check(
        &format!("{id}.{INTERFACE}"),
        "Show in Operandi's panels and menus",
        !state.hidden_interface.contains(id),
    )
    .tip("Off: the kit stays on and its commands work, without its buttons, tabs and keys")
}

/// The Downloads folder, where packages usually are.
fn dirs_downloads() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME")
        .map(|h| std::path::PathBuf::from(h).join("Downloads"))
        .filter(|p| p.is_dir())
}
