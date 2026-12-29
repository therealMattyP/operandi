//! `viewport_capture`'s `frame_item`, `full_copies` (#1966) and `clean`: a
//! close look at one part without a helper camera, Instancer copies drawn
//! in full instead of as boxes, and the shaded surfaces alone without
//! wireframes, markers or grids, for this one picture. All are put back
//! with the view once the picture is taken.
use crate::view_display::{
    Drawing, Overlay, ReplicatorDisplay, Settings, ShowVertices, WorkPlaneShow,
};
use glam::DVec3;
use serde_json::Value;

/// What a capture changed that goes back afterwards.
#[derive(Default)]
pub(crate) struct CaptureRestore {
    /// The view's display settings before `full_copies` or `clean`
    /// changed them.
    pub display: Option<Settings>,
}

/// Leaves only the shaded surfaces: no wireframe, points, selection
/// colours, glyphs, handles or grids.
fn clean(settings: &mut Settings) {
    settings.drawing = Drawing {
        grid: false,
        work_plane: WorkPlaneShow::Never,
        item_mode_wireframe: false,
        show_verts: false,
        show_vertices: ShowVertices::Never,
        uv_seams: false,
        edge_weights: false,
        onion_skins: false,
        symmetry_plane: false,
        cameras: false,
        lights: false,
        locators: false,
        texture_locators: false,
        controls: false,
        info: false,
        selections: false,
        ..settings.drawing
    };
    settings.active.overlay = Overlay::None;
    settings.inactive.overlay = Overlay::None;
}

/// An on/off argument; left out is off.
fn flag(args: &Value, key: &str) -> Result<bool, String> {
    match args.get(key).filter(|v| !v.is_null()) {
        None => Ok(false),
        Some(v) => v.as_bool().ok_or_else(|| format!("{key} is true or false")),
    }
}

/// The item ids `frame_item` names: one id or a list of them.
pub(crate) fn frame_items(args: &Value) -> Result<Option<Vec<u64>>, String> {
    let bad = || "frame_item is an item id or a list of item ids".to_string();
    match args.get("frame_item").filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(Value::Array(list)) if !list.is_empty() => list
            .iter()
            .map(|v| v.as_u64().ok_or_else(bad))
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        Some(v) => v.as_u64().map(|id| Some(vec![id])).ok_or_else(bad),
    }
}

/// The world box of `ids` with everything under them: their children, and
/// an Instancer's copies.
fn frame_box(editor: &operandi_core::Editor, ids: &[u64]) -> Result<(DVec3, DVec3), String> {
    for id in ids {
        if editor.scene.item(*id).is_none() {
            return Err(format!("frame_item: no item {id}"));
        }
    }
    let scene = &editor.scene;
    let under = |item: u64| {
        let rep = operandi_core::replicator::copy_replicator(item);
        rep.is_some_and(|r| ids.contains(&r))
            || ids.contains(&item)
            || scene.item_ancestors(item).iter().any(|a| ids.contains(a))
    };
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for (id, b) in operandi_mcp::item_bounds::world_bounds(editor) {
        if under(id) {
            lo = lo.min(b.min);
            hi = hi.max(b.max);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        return Err("frame_item: nothing to frame (no geometry under those items)".into());
    }
    Ok((lo, hi))
}

impl crate::Operandi {
    /// Fits the view to `frame_item` and turns on full copies, as the
    /// capture asks; returns what to put back.
    pub(crate) fn mcp_capture_setup(&mut self, args: &Value) -> Result<CaptureRestore, String> {
        if let Some(ids) = frame_items(args)? {
            let (lo, hi) = frame_box(&self.editor, &ids)?;
            self.fit_view_to(lo, hi);
        }
        let (copies, bare) = (flag(args, "full_copies")?, flag(args, "clean")?);
        let settings = &mut self.display.settings;
        let restore = CaptureRestore {
            display: (copies || bare).then_some(*settings),
        };
        if copies {
            settings.drawing.replicators = ReplicatorDisplay::All;
        }
        if bare {
            clean(settings);
        }
        Ok(restore)
    }

    /// Puts back what [`Self::mcp_capture_setup`] changed.
    pub(crate) fn mcp_capture_restore(&mut self, restore: &mut CaptureRestore) {
        if let Some(settings) = restore.display.take() {
            self.display.settings = settings;
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    /// `clean` hides everything but the shaded surfaces, and the view's
    /// own settings come back.
    #[test]
    fn clean_hides_the_overlays_for_one_picture() {
        use crate::view_display::Overlay;
        let mut a = crate::Operandi::empty();
        a.display.settings.active.overlay = Overlay::Colored;
        let before = a.display.settings;
        let mut restore = a.mcp_capture_setup(&json!({"clean": true})).unwrap();
        let shown = a.display.settings;
        assert_eq!(shown.active.overlay, Overlay::None);
        assert!(!shown.drawing.item_mode_wireframe && !shown.drawing.selections);
        assert!(!shown.drawing.grid && !shown.drawing.lights && !shown.drawing.cameras);
        assert_eq!(shown.active.style, before.active.style, "still shaded");
        a.mcp_capture_restore(&mut restore);
        assert_eq!(a.display.settings, before);
        assert!(a.mcp_capture_setup(&json!({"clean": "yes"})).is_err());
        assert_eq!(a.display.settings, before);
    }

    #[test]
    fn frame_item_takes_an_id_or_a_list() {
        let f = |v| super::frame_items(&json!({ "frame_item": v }));
        assert_eq!(f(json!(4)), Ok(Some(vec![4])));
        assert_eq!(f(json!([4, 7])), Ok(Some(vec![4, 7])));
        assert!(f(json!("chair")).is_err());
        assert!(f(json!([])).is_err());
        assert_eq!(super::frame_items(&json!({})), Ok(None));
    }
}
