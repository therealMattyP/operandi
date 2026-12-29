//! Hidden meshes that show while they are selected (#2764; what isn't measured
//! is in docs/questions/hidden-selected-meshes.md). A mesh hidden by its eye, its
//! Display settings or a parent is drawn, picked and edited while it is
//! selected in Vertices, Edges, Polygons and Materials mode. Its eye and
//! settings don't change. In Items mode it stays hidden, but edits still
//! change it.
//!
//! `Item::visible`, `Scene::shows` and `Scene::display_hidden` keep meaning
//! what the user set, which is what renders and exports read. The 3D views
//! and the mesh tools ask here.
use crate::{Item, Mode, PolygonRepresentation, Scene, polygon_tags::PolygonTagKind};
use std::collections::BTreeSet;

/// The hidden meshes the last mode other than Centers and Pivots drew:
/// those two modes keep showing them. Like `LastMesh` it isn't
/// document state, so it always compares equal and is never saved.
#[derive(Clone, Debug, Default)]
pub struct KeptShown(BTreeSet<u64>);
impl PartialEq for KeptShown {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Which items a reader treats as shown, worked out once for a loop over
/// many (`Scene::shown_in_view`, `Scene::shown_to_pick`).
#[derive(Clone, Debug, Default)]
pub struct ShownItems {
    hidden: BTreeSet<u64>,
    held: BTreeSet<u64>,
}
impl ShownItems {
    pub fn has(&self, item: &Item) -> bool {
        (item.visible && !self.hidden.contains(&item.id)) || self.held.contains(&item.id)
    }
}

impl Scene {
    /// Vertices, Edges, Polygons and Materials mode: the ones that show a
    /// hidden mesh while it is selected. The other tag modes aren't
    /// measured (HSM-Q01).
    fn mode_shows_hidden(&self) -> bool {
        let materials = |t: &crate::TagSelection| t.kind == PolygonTagKind::Material;
        matches!(
            self.selection.mode,
            Mode::Vertex | Mode::Edge | Mode::Polygon
        ) && self.selection.tag.as_ref().is_none_or(materials)
    }
    /// Whether anything hides `item` in 3D views, isolate included, and it
    /// is the kind of mesh the rule was measured on: one with polygons, not
    /// an instance (HSM-Q02, Q03).
    fn hidden_polygon_mesh(&self, item: &Item) -> bool {
        (!item.visible || self.is_display_hidden(item.id))
            && item.is_mesh()
            && item.instance_of.is_none()
            && has_polygons(item)
    }
    fn hidden_selected(&self) -> BTreeSet<u64> {
        (self.selection.item.iter().chain(&self.selection.also))
            .filter_map(|&id| self.item(id))
            .filter(|i| self.hidden_polygon_mesh(i))
            .map(|i| i.id)
            .collect()
    }
    /// The hidden meshes the 3D views draw because they are selected.
    pub fn held_in_view(&self) -> BTreeSet<u64> {
        match self.selection.mode {
            Mode::Center | Mode::Pivot if self.kept_shown.0.is_empty() => BTreeSet::new(),
            Mode::Center | Mode::Pivot => (self.hidden_selected())
                .intersection(&self.kept_shown.0)
                .copied()
                .collect(),
            _ if self.mode_shows_hidden() => self.hidden_selected(),
            _ => BTreeSet::new(),
        }
    }
    /// The hidden meshes clicks, paint selection and lassos reach because
    /// they are selected. One the isolate leaves out is drawn but not
    /// reached.
    pub fn held_to_pick(&self) -> BTreeSet<u64> {
        if !self.mode_shows_hidden() {
            return BTreeSet::new();
        }
        let mut held = self.hidden_selected();
        held.retain(|&id| self.item(id).is_some_and(|i| !self.isolated_out(i)));
        held
    }
    /// Whether `item` is hidden but active all the same, because it is
    /// selected in a mode that shows it.
    pub fn is_held_active(&self, item: &Item) -> bool {
        self.mode_shows_hidden()
            && self.selection.has_item(item.id)
            && self.hidden_polygon_mesh(item)
    }
    /// Whether an edit may change the geometry `item` has: a selected hidden
    /// mesh's too, also in Items mode, where it isn't drawn. Tools that add
    /// new shapes ask `shows_to_add` or `shows` (HSM-Q04).
    pub fn shows_to_edit(&self, item: &Item) -> bool {
        self.shows(item)
            || self.is_held_active(item)
            || (self.selection.mode == Mode::Item
                && self.selection.has_item(item.id)
                && self.hidden_polygon_mesh(item))
    }
    /// Whether the Cube, a unit cube and Pen may add to `item`: a mesh its
    /// own eye hides takes them while it is the only one selected, in Items
    /// and Polygons mode. Only that was measured, so the other shapes, the
    /// other modes and a mesh hidden through its parent ask `shows`
    /// (HSM-Q04).
    pub fn shows_to_add(&self, item: &Item) -> bool {
        let measured_mode = match self.selection.mode {
            Mode::Item => true,
            Mode::Polygon => self.selection.tag.is_none(),
            _ => false,
        };
        self.shows(item)
            || (measured_mode
                && !self.hidden_by_parent_eye(item)
                && self.selection.item == Some(item.id)
                && self.selection.also.is_empty()
                && self.hidden_polygon_mesh(item))
    }
    /// The meshes an edit in Items mode changes: the active ones and the
    /// hidden selected ones, primary first.
    pub(crate) fn item_mode_edit_meshes(&self) -> Vec<u64> {
        let active = self.active_meshes();
        let mut ids = self.selected_meshes();
        ids.retain(|id| {
            active.contains(id) || self.item(*id).is_some_and(|i| self.hidden_polygon_mesh(i))
        });
        ids
    }
    /// The items the 3D views draw.
    pub fn shown_in_view(&self) -> ShownItems {
        ShownItems {
            hidden: self.display_hidden(),
            held: self.held_in_view(),
        }
    }
    /// The items a click in a 3D view can reach.
    pub fn shown_to_pick(&self) -> ShownItems {
        ShownItems {
            hidden: self.display_hidden(),
            held: self.held_to_pick(),
        }
    }
    /// Remember what Centers and Pivots mode should keep showing.
    pub(crate) fn note_kept_shown(&mut self) {
        if !matches!(self.selection.mode, Mode::Center | Mode::Pivot) {
            self.kept_shown = KeptShown(self.held_in_view());
        } else if !self.kept_shown.0.is_empty() {
            // One deselected here is hidden again for good.
            self.kept_shown = KeptShown(self.held_in_view());
        }
    }
}

fn has_polygons(item: &Item) -> bool {
    let mesh = item.mesh.read();
    let kinds = &mesh.as_read().attributes().representations;
    (0..item.mesh.polygon_count())
        .any(|f| !matches!(kinds.get(f), Some(PolygonRepresentation::Polyline { .. })))
}
