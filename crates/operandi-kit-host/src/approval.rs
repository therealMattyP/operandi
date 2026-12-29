//! Which API 4 kits may run: the person's approval of a kit's files, kept in
//! `kits.toml` (`KitState::approved`) and compared with the installed files
//! before anything starts.
use crate::Result;
use crate::workers::{Activation, State, Workers};
use operandi_core::kits::kit_folder::KitState;
use operandi_core::kits::kit_worker_package::{WorkerPackage, is_worker_folder};
use std::path::Path;
use std::sync::mpsc::sync_channel;

/// Why a kit stays off after its files changed.
pub const CHANGED: &str =
    "Changed since you approved it. Turn it on again to review the new files.";

/// The installed kit `id`, when `state` allows the files it has now.
pub fn read_allowed(kits: &Path, id: &str, state: &KitState) -> Result<WorkerPackage> {
    let package = WorkerPackage::read_installed(&kits.join(id))?;
    if package.manifest.kit.id != id {
        return Err(format!(
            "Kit folder must be named {}",
            package.manifest.kit.id
        ));
    }
    if !state.allows(id, &package.digest) {
        return Err(CHANGED.into());
    }
    Ok(package)
}

impl Workers {
    /// The program started: compare every approved kit's files with its
    /// approval, each on a thread of its own (a kit can hold big programs).
    /// [`Workers::poll`] starts the kits that match.
    pub fn check_approved(&mut self, kits: &Path, state: &KitState) {
        for id in state.approved.keys() {
            if self.kits.contains_key(id) || !is_worker_folder(&kits.join(id)) {
                continue;
            }
            let (send, receive) = sync_channel(1);
            let (folder, kit, approvals) = (kits.to_owned(), id.clone(), state.clone());
            let started = std::thread::Builder::new()
                .name(format!("Kit {id} check"))
                .spawn(move || {
                    let _ = send.send(read_allowed(&folder, &kit, &approvals));
                });
            let state = match started {
                Ok(_) => State::Checking(receive),
                Err(error) => State::Failed(error.to_string()),
            };
            self.kits.insert(id.clone(), Activation::idle(state));
        }
    }

    pub(crate) fn start_or_say_why(&mut self, id: &str, package: Result<WorkerPackage>) {
        self.retire(id);
        if let Err(error) = package.and_then(|package| self.activate(package)) {
            self.stop(id);
            self.kits
                .insert(id.into(), Activation::idle(State::Failed(error)));
        }
    }

    /// Start every kit again with the files it has now, if they are allowed.
    pub fn restart(&mut self, kits: &Path, state: &KitState) {
        let ids: Vec<String> = self.kits.keys().cloned().collect();
        for id in ids {
            self.start_or_say_why(&id, read_allowed(kits, &id, state));
        }
    }

    /// An install may have replaced a kit that is on: stop it when it isn't
    /// the approved one any more. Whether any stopped.
    pub fn stop_changed(&mut self, kits: &Path, state: &KitState) -> bool {
        let stopped: Vec<String> = self
            .kits
            .iter()
            .filter(|(id, activation)| {
                activation.checked
                    && !read_allowed(kits, id, state).is_ok_and(|p| {
                        p.digest == activation.digest || state.developing.contains(*id)
                    })
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in &stopped {
            if let Some(mut activation) = self.retire(id) {
                activation.checked = false;
                activation.state = State::Failed(CHANGED.into());
                self.kits.insert(id.clone(), activation);
            }
        }
        !stopped.is_empty()
    }
}
