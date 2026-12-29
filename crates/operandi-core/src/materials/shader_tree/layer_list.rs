//! The Shader Tree's layer list (`ShaderTree::nodes`): a list of `Node`s
//! whose copies share the layers.
//!
//! Every command and undo step copies the scene, and an edit then changes
//! one layer. With plain layers that edit copied and compared all of them:
//! tens of milliseconds at 4,000 layers, on every move of a slider. Here a
//! copy of the list shares each layer until one side changes it, and two
//! lists compare the layers they share by address.
//!
//! The list also finds layers by id and by parent without a scan. That
//! index is built once a list has been asked a few times, is shared with
//! its copies, and goes when a layer may have a new id, parent or place.
//!
//! Ask for `&mut` only to change something: `iter_mut` gives this list a
//! layer of its own for each one it hands out. `change_where` picks first.
use super::{Node, NodeId};
use crate::fxhash::FxHashMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::ops::RangeBounds;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

/// Look-ups a changed list answers by scanning before it builds an index.
/// Code that adds layers one by one looks a few up between changes, and
/// would otherwise build an index for each.
const SCANS_BEFORE_INDEX: u32 = 16;

/// Where each layer is, by id and by parent.
#[derive(Default)]
struct Index {
    /// The first place of each id (`validate` refuses a second).
    places: FxHashMap<NodeId, u32>,
    /// Each parent's children, in list order.
    children: FxHashMap<Option<NodeId>, Vec<u32>>,
}

/// The layers in panel order among siblings; saved files see a plain list.
pub struct LayerList {
    layers: Vec<Arc<Node>>,
    index: OnceLock<Arc<Index>>,
    scans: AtomicU32,
}

type Shared<'a> = std::slice::Iter<'a, Arc<Node>>;
/// `LayerList::iter`.
pub type LayerIter<'a> = std::iter::Map<Shared<'a>, fn(&'a Arc<Node>) -> &'a Node>;
/// `LayerList::iter_mut`.
pub type LayerIterMut<'a> =
    std::iter::Map<std::slice::IterMut<'a, Arc<Node>>, fn(&'a mut Arc<Node>) -> &'a mut Node>;

impl LayerList {
    pub fn len(&self) -> usize {
        self.layers.len()
    }
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }
    pub fn iter(&self) -> LayerIter<'_> {
        self.layers.iter().map(|n| &**n)
    }
    pub fn iter_mut(&mut self) -> LayerIterMut<'_> {
        self.any_may_change();
        self.layers.iter_mut().map(Arc::make_mut)
    }
    /// Changes the layers `which` picks and leaves the others shared.
    pub fn change_where(&mut self, which: impl Fn(&Node) -> bool, change: impl FnMut(&mut Node)) {
        self.any_may_change();
        self.layers
            .iter_mut()
            .filter(|n| which(n))
            .map(Arc::make_mut)
            .for_each(change);
    }
    pub fn last(&self) -> Option<&Node> {
        self.layers.last().map(|n| &**n)
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn push(&mut self, node: Node) {
        self.any_may_change();
        self.layers.push(Arc::new(node));
    }
    pub fn insert(&mut self, at: usize, node: Node) {
        self.any_may_change();
        self.layers.insert(at, Arc::new(node));
    }
    pub fn remove(&mut self, at: usize) -> Node {
        self.any_may_change();
        Arc::unwrap_or_clone(self.layers.remove(at))
    }
    pub fn retain(&mut self, mut keep: impl FnMut(&Node) -> bool) {
        self.any_may_change();
        self.layers.retain(|n| keep(n));
    }
    /// `Vec::splice`, dropping what it takes out.
    pub fn splice(&mut self, range: impl RangeBounds<usize>, with: impl IntoIterator<Item = Node>) {
        self.any_may_change();
        self.layers.splice(range, with.into_iter().map(Arc::new));
    }
    /// Puts `node` in place of layer `at`, whose id and parent it has, so
    /// what the list knows about places still holds.
    pub(crate) fn replace_in_place(&mut self, at: usize, node: Node) {
        let old = &self.layers[at];
        if (old.id, old.parent) != (node.id, node.parent) {
            self.any_may_change();
        }
        self.layers[at] = Arc::new(node);
    }

    /// Where the layer with this id is.
    pub(crate) fn place(&self, id: NodeId) -> Option<usize> {
        match self.index() {
            Some(index) => index.places.get(&id).map(|&i| i as usize),
            None => self.layers.iter().position(|n| n.id == id),
        }
    }
    /// The children of `parent` (`None`: Render), in list order.
    pub(crate) fn children(&self, parent: Option<NodeId>) -> impl Iterator<Item = &Node> {
        let index = self.index();
        // One of the two is empty: the index's answer, or a scan.
        let known = index.and_then(|i| i.children.get(&parent));
        let scanned = if index.is_some() {
            &[][..]
        } else {
            &self.layers
        };
        known
            .into_iter()
            .flatten()
            .map(|&i| &*self.layers[i as usize])
            .chain(
                scanned
                    .iter()
                    .map(|n| &**n)
                    .filter(move |n| n.parent == parent),
            )
    }

    /// The layers this list doesn't share with `other`.
    pub(crate) fn not_in<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a Node> {
        // Neighbouring undo steps mostly hold a layer at the same place;
        // one that moved is looked for.
        self.layers.iter().enumerate().filter_map(|(i, n)| {
            let same = |o: &Arc<Node>| Arc::ptr_eq(o, n);
            let shared = other.layers.get(i).is_some_and(same)
                || other.place(n.id).is_some_and(|k| same(&other.layers[k]));
            (!shared).then_some(&**n)
        })
    }
    /// The list's own bytes, without the layers.
    pub(crate) fn table_bytes(&self) -> usize {
        self.layers.capacity() * size_of::<Arc<Node>>()
    }

    /// The index, once enough has been asked to be worth one.
    fn index(&self) -> Option<&Index> {
        if let Some(index) = self.index.get() {
            return Some(index);
        }
        if self.scans.fetch_add(1, Ordering::Relaxed) < SCANS_BEFORE_INDEX {
            return None;
        }
        Some(self.index.get_or_init(|| {
            let mut index = Index::default();
            for (i, n) in self.layers.iter().enumerate() {
                let i = i as u32;
                index.places.entry(n.id).or_insert(i);
                index.children.entry(n.parent).or_default().push(i);
            }
            Arc::new(index)
        }))
    }
    /// Forgets the index: ids, parents or places may be about to change.
    fn any_may_change(&mut self) {
        self.index = OnceLock::new();
        *self.scans.get_mut() = 0;
    }
}

impl From<Vec<Node>> for LayerList {
    fn from(nodes: Vec<Node>) -> Self {
        nodes.into_iter().collect()
    }
}
impl FromIterator<Node> for LayerList {
    fn from_iter<I: IntoIterator<Item = Node>>(nodes: I) -> Self {
        Self {
            layers: nodes.into_iter().map(Arc::new).collect(),
            index: OnceLock::new(),
            scans: AtomicU32::new(0),
        }
    }
}
impl Default for LayerList {
    fn default() -> Self {
        Vec::new().into()
    }
}
impl Clone for LayerList {
    fn clone(&self) -> Self {
        Self {
            layers: self.layers.clone(),
            index: self.index.clone(),
            scans: AtomicU32::new(self.scans.load(Ordering::Relaxed)),
        }
    }
}
impl PartialEq for LayerList {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len()
            && self
                .layers
                .iter()
                .zip(&other.layers)
                .all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
    }
}
impl std::fmt::Debug for LayerList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}
impl Serialize for LayerList {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter())
    }
}
impl<'de> Deserialize<'de> for LayerList {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::deserialize(deserializer).map(Self::from)
    }
}
impl std::ops::Index<usize> for LayerList {
    type Output = Node;
    fn index(&self, at: usize) -> &Node {
        &self.layers[at]
    }
}
impl std::ops::IndexMut<usize> for LayerList {
    fn index_mut(&mut self, at: usize) -> &mut Node {
        self.any_may_change();
        Arc::make_mut(&mut self.layers[at])
    }
}
impl IntoIterator for LayerList {
    type Item = Node;
    type IntoIter = std::iter::Map<std::vec::IntoIter<Arc<Node>>, fn(Arc<Node>) -> Node>;
    fn into_iter(self) -> Self::IntoIter {
        self.layers.into_iter().map(Arc::unwrap_or_clone)
    }
}
impl<'a> IntoIterator for &'a LayerList {
    type Item = &'a Node;
    type IntoIter = LayerIter<'a>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl<'a> IntoIterator for &'a mut LayerList {
    type Item = &'a mut Node;
    type IntoIter = LayerIterMut<'a>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}
impl Extend<Node> for LayerList {
    fn extend<I: IntoIterator<Item = Node>>(&mut self, nodes: I) {
        self.any_may_change();
        self.layers.extend(nodes.into_iter().map(Arc::new));
    }
}

#[cfg(test)]
#[path = "layer_list_tests.rs"]
mod tests;
