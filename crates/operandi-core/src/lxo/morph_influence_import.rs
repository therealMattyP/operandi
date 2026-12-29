//! LXO import of Morph Influences (SPEC-MORPH-INFLUENCE MIF-30/31): each
//! `morphDeform` item linked (`deformers`) to an imported mesh becomes a
//! Morph Influence at the end of that mesh's Mesh Stack, in file order,
//! with its name, Morph Map, Enable, Strength and Use Local Transforms.
//! Keys on `strength` and `enable` come in through anim_import, which asks
//! [`channel`] where they go. Its own transform is ignored (MIF-02).
use super::Report;
use super::phase1::{RawItem, number, text};
use crate::Scene;
use crate::animation::ChannelKey;
use crate::meshop_morph_influence::{MorphInfluenceOp, add_morph_influence};
use std::collections::BTreeMap;

/// The Modo item's reference ID → (mesh item, Mesh Stack op id).
pub type MorphOps = BTreeMap<u32, (u64, u64)>;

/// The LXO item type of a Morph Influence.
pub const KIND: &str = "morphDeform";

/// The omission rig_import writes for every `morphDeform`.
const OLD_NOTE: &str = "morph influences (animated morph amounts) not imported";

fn oid(id: u32) -> u64 {
    u64::from(id) + 1
}

/// Makes the Morph Influences; those whose mesh isn't imported are
/// listed in the report.
pub(super) fn create(
    scene: &mut Scene,
    items: &BTreeMap<u32, RawItem>,
    report: &mut Report,
) -> MorphOps {
    // rig_import::pieces still lists every morphDeform as left out (that
    // allowlisted function is split before it is edited); they're
    // handled here, so that line goes.
    report.omissions.remove(OLD_NOTE);
    let mut made = MorphOps::new();
    let mut found: Vec<&RawItem> = items.values().filter(|i| i.kind == KIND).collect();
    found.sort_by_key(|i| i.order);
    let mut missing = 0usize;
    for i in found {
        let mesh = i
            .link("deformers")
            .map(oid)
            .filter(|&m| scene.item(m).is_some());
        let Some(mesh) = mesh else {
            missing += 1;
            continue;
        };
        let flag = |key: &str, or: bool| number(i, key).map_or(or, |v| v != 0.);
        let d = MorphInfluenceOp::default();
        let settings = MorphInfluenceOp {
            enable: flag("enable", d.enable),
            map_name: text(i, "mapName").map_or(d.map_name, str::to_owned),
            strength: number(i, "strength").unwrap_or(d.strength),
            use_local: flag("useLocal", d.use_local),
        };
        match add_morph_influence(scene, mesh, &settings, Some(i.label()), &[], &[]) {
            Ok(op) => {
                made.insert(i.id, (mesh, op));
            }
            Err(_) => missing += 1,
        }
    }
    if missing > 0 {
        (report.omissions).insert("morph influences whose mesh isn't imported".into(), missing);
    }
    if !made.is_empty() {
        report.notes.push(format!(
            "{} Morph Influences imported into Mesh Stacks",
            made.len()
        ));
    }
    made
}

/// Where a key on Modo item `modo`'s channel `name` goes, when that item
/// is an imported Morph Influence: its op's Strength or Enable channel.
pub(super) fn channel(made: &MorphOps, modo: u32, name: &str) -> Option<ChannelKey> {
    let (mesh, op) = made.get(&modo)?;
    matches!(name, "strength" | "enable").then(|| ChannelKey::new(*mesh, &format!("op{op}.{name}")))
}
