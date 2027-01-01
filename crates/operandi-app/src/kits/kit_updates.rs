//! Renderer kit updates belong to the host. A repository in a manifest
//! never authorises network access, unattended installs or kit execution.
use crate::app_environment::AppPaths;
use crate::form::rows;
use crate::online_library::Fetch;
use crate::prefs_file::PrefsFile;
use crate::unavailable::Gate;
use eframe::egui;
use operandi_core::kit_folder::{FoundKit, KitState, Package};
use operandi_core::kit_manifest::this_platform;
use operandi_core::kits::kit_get::{
    releases_url,
    updates::{Offer, Source},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DAY: u64 = 24 * 60 * 60;
const IDLE: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(150);

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    repo: String,
    daily: bool,
    checked: Option<u64>,
    offer: Option<Offer>,
}

#[derive(Default, Serialize, Deserialize)]
struct Preferences(BTreeMap<String, Saved>);

impl PrefsFile for Preferences {
    const INVALID: &'static str = "Invalid kit update preferences";
    fn valid(&self) -> bool {
        self.0
            .keys()
            .all(|id| operandi_core::kit_manifest::check_id(id).is_ok())
    }
}

enum Reply {
    Checked(Option<Offer>),
    Downloaded(PathBuf),
}

struct Job {
    source: Source,
    rx: Receiver<Result<Reply, String>>,
}

#[derive(Default)]
pub(crate) struct Updates {
    sources: BTreeMap<String, Source>,
    prefs: Preferences,
    path: PathBuf,
    notes: BTreeMap<String, String>,
    job: Option<Job>,
    next: Option<Instant>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Updates {
    pub(super) fn reload(&mut self, paths: &AppPaths, kits: &[FoundKit], state: &KitState) {
        self.path = paths.kit_update_preferences();
        self.prefs = Preferences::load(&self.path);
        self.sources.clear();
        self.notes.clear();
        self.next = None;
        for kit in kits.iter().filter(|k| !k.bundled && state.is_on(k)) {
            let Ok(manifest) = &kit.manifest else {
                continue;
            };
            let Some(source) = Source::from_manifest(manifest) else {
                continue;
            };
            let saved = self.prefs.0.entry(source.id.clone()).or_default();
            if saved.repo != source.repo {
                *saved = Saved {
                    repo: source.repo.clone(),
                    ..Default::default()
                };
            }
            if let Some(offer) = &saved.offer
                && source.package(offer, &this_platform()).is_err()
            {
                saved.offer = None;
            }
            self.sources.insert(source.id.clone(), source);
        }
    }

    pub(super) fn reset(&mut self) -> std::io::Result<()> {
        if !self.path.as_os_str().is_empty() && self.path.exists() {
            Preferences::default().save(&self.path)?;
        }
        for saved in self.prefs.0.values_mut() {
            *saved = Saved {
                repo: saved.repo.clone(),
                ..Default::default()
            };
        }
        self.notes.clear();
        self.job = None;
        Ok(())
    }

    pub(super) fn busy(&self) -> bool {
        self.job.is_some()
    }

    fn due(&self, at: u64) -> Option<String> {
        self.sources
            .keys()
            .find(|id| {
                let s = &self.prefs.0[*id];
                s.daily && s.checked.is_none_or(|t| t > at || at - t >= DAY)
            })
            .cloned()
    }

    fn set_daily(&mut self, id: &str, on: bool) -> Result<(), String> {
        let s = self.prefs.0.get_mut(id).ok_or("Unknown renderer kit")?;
        let old = std::mem::replace(&mut s.daily, on);
        if let Err(e) = self.prefs.save(&self.path) {
            self.prefs.0.get_mut(id).unwrap().daily = old;
            return Err(format!("Could not save kit update preference: {e}"));
        }
        self.next = None;
        Ok(())
    }

    fn start(
        &mut self,
        id: &str,
        download: bool,
        fetch: Fetch,
        folder: PathBuf,
    ) -> Result<String, String> {
        let source = self
            .sources
            .get(id)
            .ok_or("No enabled renderer kit with this update source")?
            .clone();
        let saved = self.prefs.0.get_mut(id).ok_or("Unknown renderer kit")?;
        let offer = if download {
            Some(saved.offer.clone().ok_or("Check for an update first")?)
        } else {
            // Throttle failed checks and restarts as well as successful checks.
            saved.checked = Some(now());
            saved.offer = None;
            self.prefs.save(&self.path).map_err(|e| e.to_string())?;
            None
        };
        let (tx, rx) = mpsc::channel();
        self.job = Some(Job {
            source: source.clone(),
            rx,
        });
        std::thread::spawn(move || {
            let _ = tx.send(request(&source, offer, &fetch, folder));
        });
        let note = if download {
            format!("Downloading {id}…")
        } else {
            format!("Checking {id}…")
        };
        self.notes.insert(id.to_owned(), note.clone());
        Ok(note)
    }

    fn finish(&mut self, status: &mut String) -> Option<PathBuf> {
        let job = self.job.as_ref()?;
        let reply = match job.rx.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("Kit update check stopped".into()),
        };
        let job = self.job.take()?;
        let id = &job.source.id;
        if self.sources.get(id) != Some(&job.source) {
            return None; // Disabled, replaced or removed while the request ran.
        }
        let note = match reply {
            Err(e) => e,
            Ok(Reply::Checked(offer)) => {
                self.prefs.0.get_mut(id)?.offer = offer;
                match self.prefs.save(&self.path) {
                    Err(e) => format!("Could not save update result: {e}"),
                    Ok(()) if self.prefs.0[id].offer.is_none() => "No newer package found.".into(),
                    Ok(()) => String::new(),
                }
            }
            Ok(Reply::Downloaded(path)) => {
                self.notes.remove(id);
                return Some(path);
            }
        };
        // Leave a newer status message alone, including during daily checks.
        if self.notes.get(id) == Some(status) {
            *status = if note.is_empty() {
                format!("Update available for {id} in Preferences > Rendering")
            } else {
                format!("{id}: {note}")
            };
        }
        self.notes.insert(id.clone(), note);
        None
    }
}

/// Checks fetch release metadata only. Download the exact offer the user
/// chose, even if a newer release appeared while Preferences was open.
fn request(
    source: &Source,
    offer: Option<Offer>,
    fetch: &Fetch,
    folder: PathBuf,
) -> Result<Reply, String> {
    let platform = this_platform();
    let Some(offer) = offer else {
        let bytes = fetch(&releases_url(&source.repo), None)?;
        return source.check(&bytes, &platform).map(Reply::Checked);
    };
    let pick = source.package(&offer, &platform)?;
    let path = super::kit_get_ui::download_pick(fetch, &pick, &folder, |_| {})?;
    let package = Package::read(&path)?;
    if package.id() != source.id || package.manifest.kit.version != offer.version {
        return Err("The downloaded kit ID or version does not match the update".into());
    }
    Ok(Reply::Downloaded(path))
}

impl crate::Operandi {
    pub(super) fn start_kit_update(&mut self, id: &str, download: bool) -> Result<String, String> {
        let folder =
            crate::kit_commands::kit_cache_root(&self.environment.paths().kits()).join("Downloads");
        self.kit_manager
            .updates
            .start(id, download, self.kit_manager.get.fetch.clone(), folder)
    }

    pub(super) fn poll_kit_updates(&mut self, ctx: &egui::Context) {
        if self.kit_manager.dialog_open() || self.kit_manager.get.busy() {
            return;
        }
        let updates = &mut self.kit_manager.updates;
        if updates.busy() {
            if let Some(path) = updates.finish(&mut self.status) {
                self.ask_install_kit(&path);
            } else {
                ctx.request_repaint_after(POLL);
            }
            return;
        }
        if updates.sources.is_empty() || updates.next.is_some_and(|next| Instant::now() < next) {
            return;
        }
        updates.next = Some(Instant::now() + IDLE);
        if let Some(id) = updates.due(now()) {
            if let Err(e) = self.start_kit_update(&id, false) {
                self.kit_manager.updates.notes.insert(id, e);
            }
            self.kit_manager.updates.next = None;
            ctx.request_repaint_after(POLL);
        }
    }

    /// UIC-116: key repeated controls by kit. Consent is a user preference,
    /// never a scriptable way for a kit to opt itself into background traffic.
    pub(super) fn kit_updates_ui(&mut self, ui: &mut egui::Ui) {
        let updates = &self.kit_manager.updates;
        if updates.sources.is_empty() {
            return;
        }
        let mut run = None;
        let mut choice = None;
        let busy = self.kit_manager.get.busy() || updates.busy();
        rows::section(ui, "Renderer Kit Updates", false, |ui| {
            for (id, source) in &updates.sources {
                let saved = &updates.prefs.0[id];
                rows::note(
                    ui,
                    &format!("{id} {} · github.com/{}", source.version, source.repo),
                );
                let mut daily = saved.daily;
                rows::check_with_key(ui,&format!("kit-daily:{id}"),"Check Daily",&mut daily)
                    .on_hover_text("Check this repository for updates while Operandi is open. Never install automatically.");
                if daily != saved.daily {
                    choice = Some((id.clone(), daily));
                }
                ui.gated_ui(
                    crate::unavailable::unless(!busy, "A kit check or download is running"),
                    |ui| {
                        if rows::button_with_key(
                            ui,
                            &format!("kit-check:{id}"),
                            "Check for Updates",
                        )
                        .on_hover_text("Ask GitHub about releases for this computer")
                        .clicked()
                        {
                            run = Some(format!("operandi.kit.get id:{id} check:true"));
                        }
                        if let Some(offer) = &saved.offer {
                            let label = format!("Download {}…", offer.version);
                            if rows::button_with_key(ui, &format!("kit-download:{id}"), &label)
                                .on_hover_text(
                                    "Download and check the kit, then review it before installing",
                                )
                                .clicked()
                            {
                                run = Some(format!("operandi.kit.get id:{id} update:true"));
                            }
                        }
                    },
                );
                if let Some(note) = updates.notes.get(id)
                    && !note.is_empty()
                {
                    rows::note(ui, note);
                }
            }
        });
        if let Some((id, on)) = choice
            && let Err(e) = self.kit_manager.updates.set_daily(&id, on)
        {
            self.kit_manager.updates.notes.insert(id, e);
        }
        if let Some(line) = run {
            self.execute(&line);
        }
    }
}

#[cfg(test)]
mod tests;
