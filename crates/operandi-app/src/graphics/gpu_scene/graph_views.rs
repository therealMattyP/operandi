//! What the graph layers of one set of looks draw as, worked out once per
//! graph and carried to the next looks: a material edit makes new looks on
//! every step of a drag, and only the graph it changed needs working out
//! again.
use super::*;
use operandi_core::graph_view::{self, GraphSpace, ViewGraph};
use operandi_core::node_graph::{ExposedValues, FlatGraph, FlatValue, NodeSection, StoredGraph};
use operandi_core::shader_eval::{Context, Expr, NodeUse, Surface};
use operandi_core::shader_tree::ShaderTree;

/// Whether two scenes' graphs differ only in the numbers and colours their
/// nodes hold: the same nodes, wires and pictures.
pub(super) fn only_values_differ(a: &NodeSection, b: &NodeSection) -> bool {
    a.graphs.len() == b.graphs.len()
        && a.graphs.iter().zip(&b.graphs).all(|(a, b)| {
            if a == b {
                return true;
            }
            let nodes = |g: &StoredGraph| g.flattened(&Default::default()).ok();
            a.id == b.id
                && nodes(a)
                    .zip(nodes(b))
                    .is_some_and(|(a, b)| same_but_values(&a, &b))
        })
}
fn same_but_values(a: &FlatGraph, b: &FlatGraph) -> bool {
    let same_value = |a: &FlatValue, b: &FlatValue| match (a, b) {
        (FlatValue::Float(_), FlatValue::Float(_)) | (FlatValue::Vec3(_), FlatValue::Vec3(_)) => {
            true
        }
        _ => a == b,
    };
    a.links == b.links
        && a.nodes.len() == b.nodes.len()
        && a.nodes.iter().zip(&b.nodes).all(|(a, b)| {
            a.cycles == b.cycles
                && a.name == b.name
                && a.values.len() == b.values.len()
                && (a.values.iter().zip(&b.values))
                    .all(|((a_socket, a), (b_socket, b))| a_socket == b_socket && same_value(a, b))
        })
}

/// A graph layer's nodes and what they draw as (`None`: its stand-in).
/// The view holds for these very nodes, drivers and coordinates only.
struct View {
    flat: Arc<FlatGraph>,
    drivers: Vec<Expr>,
    space: GraphSpace,
    drawn: Option<Arc<ViewGraph>>,
}
impl View {
    fn is_of(&self, flat: &Arc<FlatGraph>, drivers: &[Expr], space: &GraphSpace) -> bool {
        (Arc::ptr_eq(&self.flat, flat) || self.flat == *flat)
            && self.drivers == drivers
            && self.space == *space
    }
}

#[derive(Default)]
struct Kept {
    /// Flattened node graphs by graph id and exposed values.
    flats: HashMap<String, Option<Arc<FlatGraph>>>,
    /// By the same key: a graph layer has one view per mesh wearing it
    /// (Generated coordinates follow each mesh's bounds).
    views: HashMap<String, Vec<Arc<View>>>,
    /// The views of the looks before, for the ones that still hold. Only
    /// one step back, so views nothing draws any more are let go.
    before: HashMap<String, Vec<Arc<View>>>,
}

/// Derived data, like `ProgramTable`: equal looks compare equal whatever
/// this holds.
#[derive(Default)]
pub struct GraphViews(std::sync::Mutex<Kept>);
impl std::fmt::Debug for GraphViews {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GraphViews")
    }
}
impl PartialEq for GraphViews {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl GraphViews {
    fn lock(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    /// For the next looks, when they read the same pictures.
    pub(super) fn carried(&self) -> Self {
        Self(std::sync::Mutex::new(Kept {
            before: self.lock().views.clone(),
            ..Default::default()
        }))
    }
    fn flat(
        &self,
        key: &str,
        tree: &ShaderTree,
        n: &NodeUse,
        exposed: &ExposedValues,
    ) -> Option<Arc<FlatGraph>> {
        if let Some(found) = self.lock().flats.get(key) {
            return found.clone();
        }
        let made = tree
            .node_graphs
            .get(n.graph)
            .and_then(|g| g.flattened(exposed).ok());
        self.lock().flats.insert(key.to_owned(), made.clone());
        made
    }
    /// A view already worked out, by these looks or the ones before.
    fn found(
        &self,
        key: &str,
        flat: &Arc<FlatGraph>,
        drivers: &[Expr],
        space: &GraphSpace,
    ) -> Option<Arc<View>> {
        let mut kept = self.lock();
        let of = |views: &HashMap<String, Vec<Arc<View>>>| {
            let mut all = views.get(key)?.iter();
            all.find(|v| v.is_of(flat, drivers, space)).cloned()
        };
        if let Some(view) = of(&kept.views) {
            return Some(view);
        }
        let view = of(&kept.before)?;
        kept.views
            .entry(key.to_owned())
            .or_default()
            .push(view.clone());
        Some(view)
    }
}

impl MaterialLooks {
    /// A folded surface with its graphs drawn, and the layers above them.
    pub(super) fn with_graphs(
        &self,
        tree: &ShaderTree,
        ctx: &Context,
        surface: Surface,
    ) -> Surface {
        if !surface.graph_is_covered() {
            return self.with_graph(tree, surface, ctx.item);
        }
        // Layers above a graph, or graphs over graphs (GST-01 to GST-08).
        let mut draw = |n: &NodeUse| match self.graph_view(tree, n, ctx.item) {
            Some(view) => (*view).clone(),
            None => ViewGraph {
                channels: graph_stand_in(tree, n).to_vec(),
                missing: Vec::new(),
            },
        };
        tree.graphs_in_view(ctx, surface, &mut draw)
    }
    /// A surface with its Node Material drawn from the graph's nodes
    /// (MaterialX stage 5), or as NM-40's stand-in colour when the graph's
    /// surface can't be drawn.
    fn with_graph(&self, tree: &ShaderTree, surface: Surface, item: u64) -> Surface {
        let Some(n) = surface.node.clone() else {
            return surface;
        };
        match self.graph_view(tree, &n, item) {
            Some(v) => graph_view::apply(surface, &n.coverage, &v),
            None => node_stand_in(tree, surface),
        }
    }
    fn graph_view(&self, tree: &ShaderTree, n: &NodeUse, item: u64) -> Option<Arc<ViewGraph>> {
        let (exposed, drivers) = graph_view::exposed(n);
        let key = format!("{}|{:?}|{:?}", n.graph, exposed.values, exposed.drivers);
        let flat = self.graph_views.flat(&key, tree, n, &exposed)?;
        let space = self.graph_spaces.get(&item).cloned().unwrap_or_default();
        if let Some(view) = self.graph_views.found(&key, &flat, &drivers, &space) {
            return view.drawn.clone();
        }
        let drawn = graph_view::surface(&flat, &drivers, &space, &mut |path| {
            self.graph_images.get(path).copied()
        })
        .map(Arc::new);
        let view = Arc::new(View {
            flat,
            drivers,
            space,
            drawn: drawn.clone(),
        });
        let mut kept = self.graph_views.lock();
        kept.views.entry(key).or_default().push(view);
        drawn
    }
    /// Whether a polygon context (item, material tag, part) has the same
    /// layers in `old`'s looks, over the very same graph view: its surface
    /// is the same then. A big graph makes a big surface, so this is told
    /// without making one. No only means it isn't that easy to tell.
    pub(super) fn same_fold(
        &self,
        old: &Self,
        tree: impl Fn(&Self) -> Option<&ShaderTree>,
        (item, material, part): (u64, &str, Option<&str>),
    ) -> bool {
        let (Some(now), Some(was)) = (tree(self), tree(old)) else {
            return false;
        };
        let layers = self.layers_in(now, item, material, part, 0);
        if layers != old.layers_in(was, item, material, part, 0) {
            return false;
        }
        // Layers above a graph, or a graph under this one, draw too.
        if layers.as_ref().is_some_and(Surface::graph_is_covered) {
            return false;
        }
        let Some(n) = layers.and_then(|surface| surface.node) else {
            return true;
        };
        match (
            self.graph_view(now, &n, item),
            old.graph_view(was, &n, item),
        ) {
            (Some(now), Some(was)) => Arc::ptr_eq(&now, &was),
            _ => false,
        }
    }
    /// Takes over what `old`'s graphs drew as, where the pictures are the
    /// same ones (a view names them by id).
    pub(super) fn carry_graph_views(&mut self, old: &Self) {
        if self.graph_images == old.graph_images {
            self.graph_views = Arc::new(old.graph_views.carried());
        }
    }
}

#[cfg(test)]
#[path = "graph_views_tests.rs"]
mod tests;
