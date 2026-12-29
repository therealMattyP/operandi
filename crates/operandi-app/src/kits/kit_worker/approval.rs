//! The app's side of a kit's approval: when it is compared, and the
//! developing switch for a kit's author.
use crate::Operandi;
use operandi_core::kits::kit_folder::KitState;
use operandi_core::kits::kit_worker_package::WorkerPackage;
use std::collections::BTreeMap;

impl Operandi {
    fn kit_state(&self) -> KitState {
        KitState::read(&self.environment.paths().kit_state())
    }

    /// Operandi started: compare every approved kit's files with its approval.
    pub(in crate::kits) fn check_approved_workers(&mut self) {
        let (kits, state) = (self.environment.paths().kits(), self.kit_state());
        self.kit_pythons.workers.check_approved(&kits, &state);
    }

    /// An install may have replaced a kit that is on.
    pub(in crate::kits) fn reconcile_worker_kits(&mut self) {
        let (kits, state) = (self.environment.paths().kits(), self.kit_state());
        if self.kit_pythons.workers.stop_changed(&kits, &state) {
            self.reload_kits();
        }
    }

    /// Kit `id`'s "I am developing this kit" switch. Only the Kit Manager
    /// calls this; there is no command for it, so no script or scene can.
    pub(in crate::kits) fn set_kit_developing(&mut self, id: &str, on: bool) {
        let path = self.environment.paths().kit_state();
        let mut state = self.kit_state();
        if on {
            state.developing.insert(id.into());
        } else {
            state.developing.remove(id);
        }
        self.status = match state.write(&path) {
            Ok(()) if on => {
                format!("Developing kit {id}: it stays approved when its files change")
            }
            Ok(()) => format!("Kit {id} asks again when its files change"),
            Err(error) => error,
        };
        self.kit_manager.stale();
        // Files edited meanwhile were never reviewed.
        self.reconcile_worker_kits();
    }

    /// The files of the kits being developed, before an install.
    pub(in crate::kits) fn developed_digests(&self) -> BTreeMap<String, Option<String>> {
        let kits = self.environment.paths().kits();
        self.kit_state()
            .developing
            .into_iter()
            .map(|id| {
                let digest = WorkerPackage::read_installed(&kits.join(&id))
                    .ok()
                    .map(|p| p.digest);
                (id, digest)
            })
            .collect()
    }

    /// An install that replaced a kit being developed brought somebody's
    /// package, not the author's edits: the switch goes off, so the package
    /// has to be reviewed. Scripts can install kits.
    pub(in crate::kits) fn end_replaced_development(
        &mut self,
        before: &BTreeMap<String, Option<String>>,
    ) {
        let after = self.developed_digests();
        let replaced: Vec<_> = before
            .iter()
            .filter(|(id, d)| after.get(*id) != Some(d))
            .collect();
        if replaced.is_empty() {
            return;
        }
        let path = self.environment.paths().kit_state();
        let mut state = self.kit_state();
        for (id, _) in replaced {
            state.developing.remove(id);
        }
        if let Err(error) = state.write(&path) {
            self.status = error;
        }
    }
}
