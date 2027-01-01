//! The falloff's weight on each point of the active mesh, as the 3D views
//! show it (FS-01), kept until something it depends on changes. Working the
//! weights out every frame was why meshes over 20,000 points once showed
//! none, without a word (Greg, 2026-12-29).
use super::*;
use operandi_core::kit_falloff_weights::sparing;
use operandi_core::{ActiveFalloff, ElementState, Mesh, Selection, Shared};
use std::sync::Arc;

/// The most points the graphics card's list of weights holds: 67 million.
/// Bigger meshes show no falloff shading, and the view says so
/// (`falloff_notes`).
pub(crate) const FALLOFF_TINT_POINTS: usize = crate::gpu::point_values::MOST;

/// Meshes with more points than this keep the shading they have while the
/// mouse button is down, and catch up on release, under a falloff that is
/// slow to work out (`walks_the_mesh`). Any other follows the drag on a mesh
/// of any size: the card looks the weights up, so nothing is built again.
pub(crate) const FALLOFF_LIVE_POINTS: usize = 20_000;

/// The most points whose dots and Show Edge lines are painted as shapes,
/// where there is no graphics card to draw them.
pub(crate) const FALLOFF_PAINTED_POINTS: usize = 20_000;

/// Points weighed on every core at once from this many.
const PARALLEL_POINTS: usize = 10_000;

/// The weights as they were last worked out.
#[derive(Debug)]
pub(crate) struct FalloffWeights {
    pub item: u64,
    /// 0 to 1, by point number.
    pub weights: Arc<[f32]>,
    /// The points on no polygon (curves, loose points), which no surface
    /// shading can show (FS-02).
    pub loose: Arc<[u32]>,
    /// The points the tool moves (PF-01); `None` in Item mode, where all of
    /// them count.
    acting: Option<Arc<[bool]>>,
}

/// What the weights were worked out from.
struct WeightsKey {
    stack: ActiveFalloff,
    /// A kit's weights come when the kit is done, with the stack unchanged.
    kit_layers: Vec<Option<Arc<Vec<f64>>>>,
    item: u64,
    mesh: Shared<Mesh>,
    world: Option<glam::DMat4>,
    selection: Selection,
    /// Hidden and locked points, which no tool moves.
    elements: ElementState,
}

impl WeightsKey {
    /// Whether the tool moves the same points under `other`: a falloff's drag
    /// changes none, and finding them takes longer than the weights.
    fn moves_same_points(&self, other: &Self) -> bool {
        self.item == other.item
            && Shared::same(&self.mesh, &other.mesh)
            && self.selection == other.selection
            && self.elements == other.elements
            && !self.stack.reaches()
            && !other.stack.reaches()
    }
}

impl PartialEq for WeightsKey {
    fn eq(&self, other: &Self) -> bool {
        // Painted and kit weights by their lists, not number by number.
        let same = |a: &Option<Arc<Vec<f64>>>, b: &Option<Arc<Vec<f64>>>| match (a, b) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        let stamps = |a: &ActiveFalloff, b: &ActiveFalloff| {
            a.stamps.len() == b.stamps.len()
                && a.stamps
                    .iter()
                    .zip(&b.stamps)
                    .all(|((i, a), (j, b))| i == j && Arc::ptr_eq(a, b))
        };
        let settings = |s: &ActiveFalloff| {
            (
                s.first,
                s.weight_map.clone(),
                s.element,
                s.symmetry,
                s.path.clone(),
            )
        };
        self.item == other.item
            && Shared::same(&self.mesh, &other.mesh)
            && self.world == other.world
            && self.stack.added == other.stack.added
            && settings(&self.stack) == settings(&other.stack)
            && stamps(&self.stack, &other.stack)
            && self.kit_layers.len() == other.kit_layers.len()
            && (self.kit_layers.iter().zip(&other.kit_layers)).all(|(a, b)| same(a, b))
            && self.selection == other.selection
            && self.elements == other.elements
    }
}

/// The last weights shown, with what they were worked out from.
#[derive(Default)]
pub(crate) struct FalloffWeightsMemo(std::cell::RefCell<Option<(WeightsKey, Arc<FalloffWeights>)>>);

impl Operandi {
    /// The falloff the viewport shows, if any. CS-01: nothing is drawn
    /// for an armed tool, or for one that ignores the falloff.
    pub(super) fn shown_falloff(&self) -> Option<Falloff> {
        let hidden = self.editor.is_armed() || self.editor.open_tool_ignores_falloff();
        if hidden || self.editor.active_falloff().is_none() {
            return None;
        }
        self.editor.spatial_falloff
    }

    /// The active mesh's size while a falloff's weights should show on it:
    /// a falloff is on and View > Show Falloffs (FO-06) is ticked.
    fn weighed_points(&self) -> Option<usize> {
        self.shown_falloff()?;
        let item = self.editor.scene.active().filter(|_| self.show_falloffs)?;
        Some(item.mesh.vertices.len())
    }

    /// Each point's weight on the active mesh under the shown falloff.
    /// `None` when no weight shows.
    pub(crate) fn falloff_weights(&self) -> Option<Arc<FalloffWeights>> {
        let points = self.weighed_points();
        let memo = &self.falloff_weights_memo.0;
        if points.is_none_or(|n| n > FALLOFF_TINT_POINTS) {
            // Lets go of the mesh it was worked out from.
            memo.take();
            self.falloff_marks_memo.release(self.viewport_gpu.as_ref());
            return None;
        }
        let stack = self.editor.active_falloff()?;
        let id = self.editor.scene.active()?.id;
        // Point weights come from the tool's starting mesh while it
        // edits, as the tool reads them: they then hold still through a
        // drag, and the shading costs no rebuild per frame.
        let base = self
            .editor
            .session
            .live
            .as_ref()
            .filter(|l| l.base.item(id).is_some())
            .map_or(&self.editor.scene, |l| &l.base);
        let start = base.item(id)?;
        // A kit's weights are shown when they come, not waited for.
        let kit = self.editor.uses_kit_falloff();
        let kit_prepared = match kit.then(|| sparing(true, || stack.prepare(base, id)).0) {
            // Its function failed: there is no weight to show.
            Some(Err(_)) => return None,
            Some(Ok(prepared)) => Some(prepared),
            None => None,
        };
        let key = WeightsKey {
            kit_layers: (kit_prepared.as_ref()).map_or_else(Vec::new, |p| p.layers.clone()),
            stack,
            item: id,
            mesh: start.mesh.shared().clone(),
            world: base.world_matrix(id).ok(),
            selection: base.selection.clone(),
            elements: start.elements.clone(),
        };
        if let Some((from, shown)) = &*memo.borrow()
            && (*from == key || self.falloff_shading_waits(shown, &key))
        {
            return Some(shown.clone());
        }
        let prepared =
            kit_prepared.unwrap_or_else(|| key.stack.prepare(base, id).unwrap_or_default());
        let last = memo.take();
        let last = last.as_ref();
        let loose = last
            .filter(|(from, _)| Shared::same(&from.mesh, &key.mesh))
            .map_or_else(|| loose_points(&key.mesh), |(_, shown)| shown.loose.clone());
        // PF-01: only the points the tool moves get weight.
        let acting = last
            .filter(|(from, _)| from.moves_same_points(&key))
            .map_or_else(
                || key.stack.acting_points(base, id).map(Into::into),
                |(_, shown)| shown.acting.clone(),
            );
        let shown = Arc::new(FalloffWeights {
            item: id,
            weights: weigh(&key, &prepared, acting.as_deref(), kit).into(),
            loose,
            acting,
        });
        *memo.borrow_mut() = Some((key, shown.clone()));
        Some(shown)
    }

    /// Whether a big mesh keeps the shading `shown` for now: a drag that
    /// changes the falloff or the selection is under way, and the weights
    /// are slow to work out.
    fn falloff_shading_waits(&self, shown: &FalloffWeights, now: &WeightsKey) -> bool {
        let points = now.mesh.vertices.len();
        let held = self.navigation.is_some()
            || self.editor.selection_start.is_some()
            || self.editor.falloff_edit_pending()
            || self.editor.session.tweak_held;
        held && points > FALLOFF_LIVE_POINTS
            && now.stack.walks_the_mesh()
            && shown.item == now.item
            && shown.weights.len() == points
    }

    /// What the view leaves out of the falloff's drawing on a huge mesh, in
    /// words, so it never just goes missing.
    pub(crate) fn falloff_notes(&self) -> Vec<String> {
        let (show_vertex, show_edge) = self.shown_falloff().map_or((false, false), shows);
        let left_out = self
            .weighed_points()
            .is_some_and(|n| n > FALLOFF_TINT_POINTS);
        if !left_out || !(show_vertex || show_edge) {
            return Vec::new();
        }
        let most = crate::bug_report_capture::thousands(FALLOFF_TINT_POINTS);
        vec![format!(
            "Falloff shading is off: this mesh has over {most} points. The falloff still works."
        )]
    }

    /// Whether the view draws the active mesh as wireframe: no fill to shade.
    pub(super) fn view_is_unfilled(&self) -> bool {
        self.display
            .group(true)
            .is_none_or(|g| g.style == crate::view_display::Style::Wireframe)
    }
}

/// FO-47/48: Show Vertex and Show Edge of the first layer.
pub(super) fn shows(first: Falloff) -> (bool, bool) {
    match first {
        Falloff::SoftSelection(f) => (f.show_vertex, f.show_edge),
        Falloff::Coplanar(f) => (f.show_vertex, f.show_edge),
        _ => (true, false),
    }
}

fn loose_points(mesh: &Mesh) -> Arc<[u32]> {
    let used = mesh.used_points();
    (0..used.len() as u32)
        .filter(|&v| !used[v as usize])
        .collect()
}

/// The whole stack's weight on each point, Vertex Map included, held to
/// 0 to 1.
fn weigh(
    key: &WeightsKey,
    prepared: &operandi_core::falloff::Prepared,
    acting: Option<&[bool]>,
    kit: bool,
) -> Vec<f32> {
    let inputs = prepared.inputs();
    let world = key.world;
    // BF-02: Use World Transforms off reads the item's own space at its
    // world position.
    let own = operandi_core::falloff::own_space(world.unwrap_or_default());
    let weight = |(i, &v): (usize, &DVec3)| {
        if acting.is_some_and(|on| !on.get(i).copied().unwrap_or(false)) {
            return 0.;
        }
        let at = world.map_or(DVec3::NAN, |m| m.transform_point3(v));
        let own = own.transform_point3(v);
        (key.stack.weight_at_local(at, own, i as u32, inputs) as f32).clamp(0., 1.)
    };
    let points = &key.mesh.vertices;
    // A kit's falloff is looked up in this thread's list of kits.
    if points.len() < PARALLEL_POINTS || kit {
        return points.iter().enumerate().map(weight).collect();
    }
    use rayon::prelude::*;
    points.par_iter().enumerate().map(weight).collect()
}

#[cfg(test)]
#[path = "falloff_weights_tests.rs"]
pub(crate) mod tests;
