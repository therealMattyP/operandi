//! Auto Rig's ACS3 rig presets (templates): one entry per rig type
//! ported from Auto Character System 3 (Biped, Retarget Biped, and the
//! Quadruped, Rex and Car lanes to come). Everything the rest of Auto
//! Rig asks of "the rig's preset" goes through here, so a new rig type
//! is one new file plus one line in `TEMPLATES`.
//!
//! The rig types themselves come from Auto Character System 3 by Lukasz
//! Pazera (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), MIT
//! licence: LICENSES/MIT-AutoCharacterSystem.txt (also in NOTICE); this
//! table is ours.
use crate::acs3_controllers::Look;
use crate::character_rig::{BipedOptions, Embed};
use crate::rigging::acs3_modules::ModuleInstance;
use glam::DVec3;

/// One guide of a template: role, parent role, place as a fraction of
/// the reference size (feet at the root, facing +Z, left on +X).
pub type TemplateGuide = (String, Option<String>, DVec3);

/// One ACS3 rig preset.
pub struct Template {
    /// The id stored on a rig made from it (`CharacterRig::preset`).
    pub preset: &'static str,
    /// The names `operandi.acs.rigAdd preset:` takes for it (any case).
    pub names: &'static [&'static str],
    /// Its name in menus and on a new rig's root.
    pub label: &'static str,
    /// ACS3's id for the rig type (the rig root's `RSID`; the Biped's is
    /// empty), for importing ACS3 rigs.
    pub rig_kind: &'static str,
    /// Its guides for options `o`, parents first.
    pub guides: fn(&BipedOptions) -> Vec<TemplateGuide>,
    /// Its module list (acs3_modules.rs), in build order.
    pub modules: fn() -> Vec<ModuleInstance>,
    /// The look of the FK controller of a module name's piece.
    pub look: fn(&str, &str) -> Look,
    /// How Fit to Mesh embeds a guide role.
    pub embed: fn(&str) -> Embed,
    /// Its options (script name, lowest, highest), in the order shown.
    pub fields: &'static [(&'static str, u32, u32)],
    /// Its options on a new rig.
    pub options: fn() -> BipedOptions,
    /// Whether the `spine` option adds and drops serial vertebra guides
    /// (ACS3 `std.spine`, `modules/spine.py`).
    pub serial_vertebrae: bool,
}

/// Every ACS3 rig preset, in menu order. A new rig type adds one line.
pub const TEMPLATES: &[&Template] = &[
    &crate::acs3_biped::TEMPLATE,
    &crate::rigging::acs3_preset_biped_variants::GAME_TEMPLATE,
    &crate::rigging::acs3_preset_biped_variants::UNREAL_TEMPLATE,
    &crate::rigging::acs3_preset_biped_variants::TEMPLATE,
    &crate::rigging::acs3_preset_retarget_biped::TEMPLATE,
    &crate::rigging::acs3_preset_retarget_biped::GAME_TEMPLATE,
    &crate::rigging::acs3_preset_retarget_biped::UNREAL_TEMPLATE,
    &crate::rigging::acs3_preset_quadruped::TEMPLATE,
    &crate::rigging::acs3_preset_rex::TEMPLATE,
    &crate::rigging::acs3_preset_car::TEMPLATE,
];

/// The template a rig made from `preset` uses.
pub fn of(preset: &str) -> Option<&'static Template> {
    TEMPLATES.iter().copied().find(|t| t.preset == preset)
}

/// The template `operandi.acs.rigAdd` names `name` (any case).
pub fn named(name: &str) -> Option<&'static Template> {
    TEMPLATES
        .iter()
        .copied()
        .find(|t| t.names.iter().any(|n| n.eq_ignore_ascii_case(name)))
}

/// The names `operandi.acs.rigAdd` takes, for its refusal.
pub fn names() -> Vec<&'static str> {
    TEMPLATES.iter().map(|t| t.names[0]).collect()
}
