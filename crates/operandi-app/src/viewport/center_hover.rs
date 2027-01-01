//! What the pointer shows before a click places or picks the Action
//! Center with a transform tool live (GitHub #1844, spec
//! ac-snap-memory-1844).
//!
//! - AS-02: under Automatic with Snapping on, a vertex the click would
//!   snap the centre to is marked while the pointer hovers near it,
//!   before any click, on any item. Polygon targets show nothing (AS-02);
//!   edge and grid targets weren't measured (AS-Q1), so they show nothing
//!   either. The marker is the snapping marker (SN-08), drawn filled.
//! - AS-09, ELP-15..17: under Element, the point, edge or polygon a click
//!   would pick is highlighted on hover, and only that, whatever the
//!   selection mode, with Snapping on or off, on the active mesh only
//!   (`element_hover`).
//!
//! Neither shows over the tool's handle, where a press works the tool.
use super::*;
use crate::snap_kinds::Kind;
use operandi_core::{CenterMode, CenterPress, TweakElement};

/// What a click would pick under Element, for the frame that draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ElementHover {
    /// Item, polygon, distance: the view's polygon rollover.
    Polygon(u64, u32, f64),
    /// The item and its point or edge.
    Wire(u64, Component),
}

impl ElementHover {
    pub(super) fn polygon(self) -> Option<(u64, u32, f64)> {
        match self {
            Self::Polygon(item, face, depth) => Some((item, face, depth)),
            Self::Wire(..) => None,
        }
    }
    pub(super) fn wire(self) -> Option<(u64, Component)> {
        match self {
            Self::Wire(item, component) => Some((item, component)),
            Self::Polygon(..) => None,
        }
    }
}

/// The hover marker's own snap search, kept while the scene stays as it
/// was (`editor.revision`), so hovering doesn't rebuild it every frame.
#[derive(Default)]
pub(crate) struct CenterHover {
    session: Option<(u64, snapping::Session)>,
    /// The snapping marker is this hover's, so this clears it.
    marked: bool,
}

impl Operandi {
    /// Once a frame, after the view's input: AS-02's marker at `hover`.
    pub(super) fn update_center_hover(&mut self, hover: Option<Pos2>, r: Rect) {
        let target = hover.and_then(|at| self.center_hover_target(at, r));
        match target {
            Some(point) => {
                self.snap_marker = Some((point, true));
                self.center_hover.marked = true;
            }
            None if self.center_hover.marked => {
                self.center_hover.marked = false;
                // A gesture that started since owns the marker now.
                if self.navigation.is_none() {
                    self.snap_marker = None;
                }
            }
            None => {}
        }
    }

    /// The vertex a click at `at` would snap Automatic's centre to, when
    /// AS-02 marks it.
    fn center_hover_target(&mut self, at: Pos2, r: Rect) -> Option<DVec3> {
        let live = self.editor.session.live.as_ref()?;
        let shows = self.navigation.is_none()
            && live.tool.transforms_items()
            && self.snap_preset.is_none()
            && self.editor.action_context.center == CenterMode::Automatic
            && self.editor.action_context.press() == CenterPress::Place { snapped: true }
            && self.snap_targets().vertex
            && r.contains(at)
            && self.handle_hit(at, r).is_none();
        if !shows {
            return None;
        }
        let point = self.center_press_point(self.press_depth_from(at, r), at, r)?;
        let (target, kind) = self.hover_snap(point, at, r);
        target.filter(|_| kind == Some(Kind::Vertex))
    }

    /// The placement snap at `at` (`snap_dragged_center`) through the
    /// hover's own kept search, leaving the drag's search, the marker, the
    /// reticle and the snapping key's hold as they were.
    fn hover_snap(&mut self, point: DVec3, at: Pos2, r: Rect) -> (Option<DVec3>, Option<Kind>) {
        let revision = self.editor.revision;
        let kept = match self.center_hover.session.take() {
            Some((built, session)) if built == revision => session,
            _ => Default::default(),
        };
        let drag = std::mem::replace(&mut self.snap_session, kept);
        let (marker, reticle, hold) = (self.snap_marker, self.snap_reticle, self.snap_hold);
        let target = self.snap_dragged_center(point, at, r);
        let kind = self.snap_target_kind;
        self.snap_marker = marker;
        self.snap_reticle = reticle;
        self.snap_hold = hold;
        let kept = std::mem::replace(&mut self.snap_session, drag);
        self.center_hover.session = Some((revision, kept));
        (target, kind)
    }

    /// AS-09, ELP-15: whether the rollover follows Element's pick now: a
    /// transform tool live under Element, in any selection mode.
    pub(super) fn element_hover_shows(&self) -> bool {
        self.editor
            .session
            .live
            .as_ref()
            .is_some_and(|l| l.tool.transforms_items())
            && self.snap_preset.is_none()
            // An Element falloff takes the press for its own pick (FO-45).
            && self.element_falloff().is_none()
            && self.editor.action_context.press() == CenterPress::Pick
            && self.rollovers_on()
            && self.navigation.is_none()
    }

    /// AS-09, ELP-15: the point, edge or polygon a click at `hover` would
    /// pick under Element. Nothing over another item or empty space, or
    /// over the tool's handle.
    pub(super) fn element_hover(&self, hover: Option<Pos2>, r: Rect) -> Option<ElementHover> {
        let at = hover.filter(|&at| r.contains(at) && self.handle_hit(at, r).is_none())?;
        let pick = self.element_pick_active(at, r)?;
        let item = pick.grab.item;
        Some(match pick.grab.element {
            TweakElement::Polygon(face) => {
                let (origin, _) = self.camera.ray(at, r);
                ElementHover::Polygon(item, face, origin.distance(pick.at))
            }
            TweakElement::Edge(a, b) => ElementHover::Wire(item, Component::Edge(a, b)),
            TweakElement::Vertex(v) => ElementHover::Wire(item, Component::Vertex(v)),
        })
    }
}
