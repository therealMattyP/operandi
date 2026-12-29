//! What a gesture does to a wire's elbows (NG-135c, NG-184b), the same on
//! every level (NG-130c): a double-click on a wire adds one and on an
//! elbow removes it, an elbow drags, a clicked one goes with Delete. The
//! level keeps the elbows and the picked one, and saves the change.
use super::events::CanvasEvent;
use eframe::egui::Pos2;

/// A wire as its level keeps it: the name its elbows are saved under, and
/// the elbows.
pub(crate) type SavedWire = (String, Vec<[f32; 2]>);

/// A picked elbow: its wire's name and its place on it.
pub(crate) type PickedElbow = Option<(String, usize)>;

/// What a gesture did.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ElbowEdit {
    /// Not an elbow's gesture: the level handles it.
    None,
    /// The picked elbow changed, or there was nothing to do.
    Handled,
    /// The named wire's elbows are now these.
    Set(String, Vec<[f32; 2]>),
}

/// Reads `event`, with the pointer at page point `at`. `wire` looks a wire
/// up by its canvas id, `named` by the name its elbows are saved under.
pub(crate) fn elbow_edit(
    event: &CanvasEvent,
    picked: &mut PickedElbow,
    at: Option<Pos2>,
    wire: impl Fn(&str) -> Option<SavedWire>,
    named: impl Fn(&str) -> Option<Vec<[f32; 2]>>,
) -> ElbowEdit {
    match event {
        CanvasEvent::ElbowMoved {
            wire: id,
            index,
            to,
        } => {
            let Some((key, mut points)) = wire(id) else {
                return ElbowEdit::Handled;
            };
            match points.get_mut(*index) {
                Some(p) => *p = *to,
                None => return ElbowEdit::Handled,
            }
            ElbowEdit::Set(key, points)
        }
        CanvasEvent::Clicked(hits) => {
            let hit = hits.wire.as_deref().and_then(wire).zip(hits.elbow);
            *picked = hit.map(|((key, _), i)| (key, i));
            if picked.is_some() {
                ElbowEdit::Handled
            } else {
                ElbowEdit::None
            }
        }
        CanvasEvent::DoubleClicked(hits) if hits.node.is_none() && hits.port.is_none() => {
            let Some((key, mut points)) = hits.wire.as_deref().and_then(wire) else {
                return ElbowEdit::None;
            };
            if let Some(i) = hits.elbow.filter(|i| *i < points.len()) {
                points.remove(i);
                *picked = None;
            } else if let (Some(i), Some(p)) = (hits.segment, at) {
                points.insert(i.min(points.len()), [p.x, p.y]);
            } else {
                return ElbowEdit::None;
            }
            ElbowEdit::Set(key, points)
        }
        CanvasEvent::DeleteKey { .. } => {
            let Some((key, i)) = picked.take() else {
                return ElbowEdit::None;
            };
            let Some(mut points) = named(&key).filter(|p| i < p.len()) else {
                return ElbowEdit::None;
            };
            points.remove(i);
            ElbowEdit::Set(key, points)
        }
        _ => ElbowEdit::None,
    }
}
