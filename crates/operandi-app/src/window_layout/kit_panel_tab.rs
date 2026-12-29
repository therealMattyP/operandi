//! Kit panels as docked tabs (UIC-155..157; docs/KITS.md "Panels").
//!
//! A kit's `[[panel]]` is a panel kind like Operandi's own, so it is a tab
//! in a panel group, a docked or floated tab, or a viewport zone's content,
//! and layouts save it. Kits come and go while Operandi runs, so these kinds
//! aren't in [`panel_registry::REGISTRY`]: a kind holds its panel's id, and
//! the lists that offer panels add [`Operandi::kit_panel_kinds`].
//!
//! Layouts save the tab as `Kit Panel <kit>.<panel>` (`kit_panel::panel_kind`),
//! a name no other kit can have; people see the panel's label. With its kit
//! off the tab keeps its place and says so, as kit views do.
use crate::panel_registry::{self, Category, PanelKind, PanelType};
use crate::*;
use operandi_core::kit_panel;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeSet;
use std::sync::Mutex;

/// A kit panel's id (`<kit>.<panel>`), kept once for the whole run so a
/// [`PanelKind`] stays a small copyable value. Only as many are kept as
/// there are different panels in the kits and layouts opened.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KitPanelId(&'static str);

static IDS: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());

impl KitPanelId {
    pub(crate) fn new(id: &str) -> Self {
        let mut ids = IDS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(known) = ids.get(id) {
            return Self(known);
        }
        let kept: &'static str = Box::leak(id.to_owned().into_boxed_str());
        ids.insert(kept);
        Self(kept)
    }
    pub(crate) fn id(self) -> &'static str {
        self.0
    }
}

impl std::fmt::Debug for KitPanelId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl Serialize for KitPanelId {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for KitPanelId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        String::deserialize(d).map(|id| Self::new(&id))
    }
}

/// The kind a layout's tab name says, when it names a kit panel. The kit
/// may be off: the tab keeps its place.
pub(crate) fn kind_named(name: &str) -> Option<PanelKind> {
    kit_panel::panel_of_kind(name.trim()).map(|id| PanelKind::Kit(KitPanelId::new(id)))
}

/// The name people see for a panel kind: a kit panel's own label (its id
/// while its kit is off), else the registry's name.
pub(crate) fn label(kind: PanelKind) -> String {
    match kind {
        PanelKind::Kit(id) => kit_panel::label(id.id()).unwrap_or_else(|| id.id().to_owned()),
        kind => panel_registry::panel_type(kind).name.to_owned(),
    }
}

/// The name people see for a pane titled `title` (its saved kind).
pub(crate) fn title_label(title: &str) -> String {
    match kind_named(title) {
        Some(kind) => label(kind),
        None => title.to_owned(),
    }
}

/// The registry entries of kit panels: one per panel, made when first
/// asked for.
static TYPES: Mutex<BTreeMap<KitPanelId, &'static PanelType>> = Mutex::new(BTreeMap::new());

/// Kit panel `id`'s registry entry: its saved name, in Utilities (UIC-156
/// fixes the categories).
pub(crate) fn panel_type(id: KitPanelId) -> &'static PanelType {
    let mut types = TYPES.lock().unwrap_or_else(|e| e.into_inner());
    types.entry(id).or_insert_with(|| {
        Box::leak(Box::new(PanelType::kit(
            PanelKind::Kit(id),
            Box::leak(kit_panel::panel_kind(id.id()).into_boxed_str()),
            Category::Utilities,
        )))
    })
}

impl Operandi {
    /// The panels of the kits that are on, by label.
    pub(crate) fn kit_panel_kinds(&self) -> Vec<PanelKind> {
        // The palettes list holds this app's kit panels only: the core
        // table is one per process (kit_ui.rs `sync_kit_palettes`).
        self.palettes
            .list
            .iter()
            .filter_map(|p| match &p.content {
                crate::palettes::Content::KitPanel(id) => Some(PanelKind::Kit(KitPanelId::new(id))),
                _ => None,
            })
            .collect()
    }

    /// A kit panel as a docked tab: it scrolls, as in its popover.
    pub(crate) fn kit_panel_tab_ui(&mut self, ui: &mut Ui, id: KitPanelId) {
        egui::ScrollArea::vertical()
            .id_salt(("kit-panel-tab", id))
            .auto_shrink([false, false])
            .show(ui, |ui| self.kit_panel_ui(ui, id.id()));
    }
}
