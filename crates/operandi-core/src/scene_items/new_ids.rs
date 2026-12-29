//! Item ids that change when one scene's items join another (File >
//! Import, presets, Paste of items): where a link to an old id points now.
use std::collections::BTreeMap;

/// The ids the arriving items got, by the id they had.
#[derive(Clone, Copy)]
pub(crate) struct NewIds<'a> {
    pub map: &'a BTreeMap<u64, u64>,
    /// Everything the source scene held came along, so a link to anything
    /// else was already broken. It is emptied: the same number may be an
    /// unrelated item here. Items cut out of a scene (a preset, Copy)
    /// keep such a link, which still works when they return to that scene.
    pub whole_scene: bool,
}

impl NewIds<'_> {
    /// Where a link to `old` points now, `None` when it names nothing.
    pub fn get(&self, old: u64) -> Option<u64> {
        match self.map.get(&old) {
            Some(&new) => Some(new),
            None => (old != 0 && !self.whole_scene).then_some(old),
        }
    }
    /// [`NewIds::get`] for a link that says "none" with 0.
    pub fn link(&self, old: u64) -> u64 {
        self.get(old).unwrap_or(0)
    }
    /// Renumbers `ids`, leaving out those that name nothing.
    pub fn keep(&self, ids: &mut Vec<u64>) {
        *ids = ids.iter().filter_map(|&id| self.get(id)).collect();
    }
}
