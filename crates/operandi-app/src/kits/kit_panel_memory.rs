//! Kit panels' values across restarts (UIC-73, UIC-95; docs/KITS.md "Kept
//! values").
//!
//! `kit-panels.json` in the data folder holds, by panel id, the values
//! `kit_panel::kept_values` gives: those off their default, without fields
//! that say `remember = false`. They come back when a kit is turned on, at
//! launch or later, before its Python starts, so the kit reads them like
//! any value. Removing a kit forgets its values.
use crate::prefs_file::PrefsFile;
use crate::*;
use operandi_core::kit_manifest::PanelDecl;
use operandi_core::kit_panel;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::time::{Duration, Instant};

/// The file in the data folder.
const FILE: &str = "kit-panels.json";
/// How long after a write the next one waits: a kit may set values many
/// times a second.
const WRITE_GAP: Duration = Duration::from_secs(1);

type Panels = BTreeMap<String, Map<String, Value>>;

/// The file: each panel's kept values.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Kept {
    #[serde(default)]
    panels: Panels,
}

impl PrefsFile for Kept {
    /// Text fields can hold long scripts or prompts.
    const MAX_BYTES: u64 = 64 << 20;
    const INVALID: &'static str = "Invalid kit panel values";
    fn valid(&self) -> bool {
        true
    }
}

/// What this app last wrote, so an unchanged table costs nothing.
#[derive(Default)]
pub(crate) struct KitPanelMemory {
    revision: u64,
    written: Panels,
    at: Option<Instant>,
}

/// Whether panel `id` is kit `kit`'s.
fn of_kit(id: &str, kit: &str) -> bool {
    id.split_once('.').is_some_and(|(owner, _)| owner == kit)
}

impl Operandi {
    fn kit_panels_path(&self) -> PathBuf {
        self.environment.paths().data_root().join(FILE)
    }

    /// Kit `kit`'s panels are shown: a panel that wasn't there gets the
    /// values it had last time.
    pub(crate) fn show_kit_panels(&mut self, kit: &str, kit_name: &str, decls: &[PanelDecl]) {
        let new: Vec<String> = decls
            .iter()
            .map(|d| kit_panel::panel_id(kit, &d.id))
            .filter(|id| kit_panel::label(id).is_none())
            .collect();
        kit_panel::set_kit_panels(kit, kit_name, decls);
        if new.is_empty() {
            return;
        }
        let kept = Kept::load(&self.kit_panels_path());
        for id in new {
            if let Some(values) = kept.panels.get(&id) {
                kit_panel::restore(&id, values);
                self.kit_ui.memory.written.insert(id, values.clone());
            }
        }
    }

    /// Each frame: values that changed are written once the pointer is let
    /// go, at most once every [`WRITE_GAP`].
    pub(crate) fn kit_panels_frame(&mut self, ctx: &Context) {
        if self.kit_ui.memory.revision == kit_panel::revision()
            || ctx.input(|i| i.pointer.any_down())
        {
            return;
        }
        if let Some(wait) = self
            .kit_ui
            .memory
            .at
            .and_then(|at| WRITE_GAP.checked_sub(at.elapsed()))
        {
            ctx.request_repaint_after(wait);
            return;
        }
        self.save_kit_panels();
    }

    /// Write the values that differ from what was last written. Another
    /// Operandi may have the file open too, so only this app's panels
    /// change in it.
    pub(crate) fn save_kit_panels(&mut self) {
        // Read before the table, so a change made meanwhile is seen next time.
        self.kit_ui.memory.revision = kit_panel::revision();
        let now: Panels = kit_panel::panels()
            .into_iter()
            .filter(|p| self.kit_ui.panel_kits.contains(&p.kit))
            .map(|p| (p.id(), kit_panel::kept_values(&p)))
            .collect();
        let changed: Vec<(String, Map<String, Value>)> = now
            .into_iter()
            .filter(|(id, values)| {
                let written = self.kit_ui.memory.written.get(id);
                written.map_or(!values.is_empty(), |w| w != values)
            })
            .collect();
        if changed.is_empty() {
            return;
        }
        let path = self.kit_panels_path();
        let mut kept = Kept::load(&path);
        for (id, values) in &changed {
            if values.is_empty() {
                kept.panels.remove(id);
            } else {
                kept.panels.insert(id.clone(), values.clone());
            }
        }
        self.kit_ui.memory.at = Some(Instant::now());
        match kept.save(&path) {
            Ok(()) => self.kit_ui.memory.written.extend(changed),
            Err(error) => self.status = format!("Could not keep the kit panel's values: {error}"),
        }
    }

    /// Kit `kit` was removed: its kept values and its panels' places go.
    pub(crate) fn forget_kit_panel_values(&mut self, kit: &str) {
        self.kit_ui.memory.written.retain(|id, _| !of_kit(id, kit));
        self.palettes.forget_kit(kit);
        let path = self.kit_panels_path();
        let mut kept = Kept::load(&path);
        let before = kept.panels.len();
        kept.panels.retain(|id, _| !of_kit(id, kit));
        if kept.panels.len() != before
            && let Err(error) = kept.save(&path)
        {
            self.status = format!("Could not forget the kit panel's values: {error}");
        }
    }
}
