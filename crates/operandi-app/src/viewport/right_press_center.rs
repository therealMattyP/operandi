//! Right-button Action Center placement with a transform tool (UIC-320,
//! RB-01..RB-11, Jason 2026-12-01; see GitHub #191).
//!
//! With Move, Rotate, Scale or Transform live, a right press in the 3D view
//! places the Action Center the way a left press off the handle does
//! (`place_center`, `pick_element_center` and `begin_center_drag` in
//! `handle_drag.rs` / `center_drag.rs`; RB-02), but never starts the tool's
//! drag, and dragging on does not move the centre (RB-05). In the Action
//! Centers that a left press leaves alone, the right press does nothing
//! (RB-01). With a Linear or Radial falloff the right drag shapes the
//! falloff instead (RB-08, RB-09). Navigation bindings are checked before
//! any of this (RB-11), and Alt is always navigation (`input::navigation`).
use super::*;
use glam::DMat4;
use operandi_core::{CenterMode, CenterPress, Symmetry};

/// A right drag shaping the falloff (RB-08, RB-09); world positions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum RightFalloffDrag {
    /// RB-08: End is the press point; the drag sets Start. `height_from`
    /// is the centre the work-plane hit keeps its depth from (as for a
    /// placed centre); `mirror` sets the falloff on the + side of
    /// Symmetry (ACR-Q41).
    Linear {
        end: DVec3,
        height_from: DVec3,
        mirror: bool,
    },
    /// RB-09: the radii follow the drag's extent across the view, at
    /// `metres_per_pixel` at the falloff's centre.
    Radial { metres_per_pixel: f64 },
}

/// The shortest Linear falloff a right drag sets; a shorter one (a plain
/// right click) leaves the falloff as it was, since core refuses a Linear
/// falloff whose Start and End meet (provisional, RB-Q01).
const MIN_LINEAR_LENGTH: f64 = 1e-9;

impl Operandi {
    /// A right press (no navigation binding, no Alt) with a live tool,
    /// after the tool's own right-button claims: the falloff's right drag
    /// (RB-08/09, else MN-03.2), the Soft Selection Radius drag (FO-47),
    /// then the Action Center placement (RB-01..07). `None` when none of
    /// them applies, so the press falls through as before.
    pub(super) fn right_press_tool(
        &mut self,
        pos: Pos2,
        r: Rect,
        modifiers: egui::Modifiers,
    ) -> Option<input::GestureKind> {
        if let Some(kind) = self.right_press_falloff(pos, r, modifiers) {
            return Some(kind);
        }
        // FO-47 / FO-Q05 (provisional): with a Soft Selection falloff
        // under a live tool, a right-drag changes Radius, right for more,
        // left for less.
        if let Some((layer, f)) = falloff_panel::soft_selection_layer(&self.editor)
            && self
                .editor
                .session
                .live
                .as_ref()
                .is_some_and(|l| l.tool.card().layers.falloff)
            && let Some(kind) = self.begin_falloff_radius(layer, f.radius, pos, r)
        {
            return Some(kind);
        }
        self.right_press_center(pos, r, modifiers)
    }

    /// RB-01..07: the right press places the centre (Automatic, None,
    /// Screen) or picks the element (Element) and does nothing else; in
    /// the other Action Centers it does nothing at all. Shift keeps what
    /// it did before (RB-10): `None`.
    fn right_press_center(
        &mut self,
        pos: Pos2,
        r: Rect,
        modifiers: egui::Modifiers,
    ) -> Option<input::GestureKind> {
        let tool = self.editor.session.live.as_ref()?.tool;
        // #1778: Extend's combined handles also use the picked Element
        // frame (UIC-320), including while it is waiting for its first click.
        let extend_pick =
            tool == Tool::EdgeExtend && self.editor.action_context.press() == CenterPress::Pick;
        if modifiers.shift || !(tool.transforms_items() || extend_pick) {
            return None;
        }
        self.right_place_center(tool, pos, r);
        Some(input::GestureKind::Blocked)
    }

    /// RB-02: the left press's placement for the Action Center in force,
    /// without the drag that follows it. False when nothing moved.
    pub(crate) fn right_place_center(&mut self, tool: Tool, pos: Pos2, r: Rect) -> bool {
        match self.editor.action_context.press() {
            CenterPress::Pick if self.snap_preset.is_none() => {
                self.pick_element_center(tool, pos, r)
            }
            // Automatic's left press is the start of a centre drag (#145):
            // the same placement, then the drag ends at once (RB-05).
            CenterPress::Place { snapped: true }
                if self.editor.action_context.center == CenterMode::Automatic =>
            {
                let kind = self.begin_center_drag(tool, pos, r);
                self.end_center_drag();
                !matches!(kind, input::GestureKind::Blocked)
            }
            CenterPress::Place { snapped } => self.place_center(tool, pos, r, snapped),
            _ => false,
        }
    }

    /// The live tool when it is one of the transform tools (UIC-320).
    fn live_transform_tool(&self) -> Option<Tool> {
        let tool = self.editor.session.live.as_ref()?.tool;
        tool.transforms_items().then_some(tool)
    }

    /// RB-08/09: a Linear or Radial falloff with a transform tool takes the
    /// right press; Shift (RB-10), Cylinder and Screen keep MN-03.2's
    /// right drag.
    fn right_press_falloff(
        &mut self,
        pos: Pos2,
        r: Rect,
        modifiers: egui::Modifiers,
    ) -> Option<input::GestureKind> {
        let tool = self.live_transform_tool();
        if modifiers.shift || tool.is_none() {
            return self.right_drag_falloff_setup(pos, r);
        }
        let tool = tool?;
        match self.editor.spatial_falloff {
            Some(Falloff::Linear(_)) => Some(self.begin_right_linear(tool, pos, r)),
            Some(Falloff::Radial(_)) => Some(self.begin_right_radial(tool, pos, r)),
            _ => self.right_drag_falloff_setup(pos, r),
        }
    }

    /// RB-08: End at the press; in Automatic the centre goes there too.
    fn begin_right_linear(&mut self, tool: Tool, pos: Pos2, r: Rect) -> input::GestureKind {
        let height_from = self.press_depth_from(pos, r);
        let Some(end) = self.center_press_point(height_from, pos, r) else {
            return input::GestureKind::Blocked;
        };
        if self.editor.action_context.center == CenterMode::Automatic {
            self.right_place_center(tool, pos, r);
        }
        self.status = "Drag to set the falloff's Start; release to accept".into();
        input::GestureKind::RightFalloff(RightFalloffDrag::Linear {
            end,
            height_from,
            mirror: self.on_minus_side(end),
        })
    }

    /// RB-09: the centre is placed as for any right press, the falloff's
    /// centre goes to it, and its radii start at 0.
    fn begin_right_radial(&mut self, tool: Tool, pos: Pos2, r: Rect) -> input::GestureKind {
        self.right_place_center(tool, pos, r);
        let center = self.transform_handle_center();
        let Some(metres_per_pixel) = self.camera.metres_per_pixel(center, r) else {
            return input::GestureKind::Blocked;
        };
        let center = self.plus_side(center, self.on_minus_side(center));
        let space = self.falloff_space().inverse();
        if let Some(Falloff::Radial(f)) = self.editor.spatial_falloff {
            self.set_spatial_falloff(Falloff::Radial(RadialFalloff {
                center: space.transform_point3(center),
                size: DVec3::ZERO,
                ..f
            }));
        }
        self.status = "Drag to size the falloff; release to accept".into();
        input::GestureKind::RightFalloff(RightFalloffDrag::Radial { metres_per_pixel })
    }

    /// The pointer at `pos` during (or at the release of) a right drag that
    /// began at `from` (RB-08: live while dragging).
    pub(super) fn right_falloff_drag(
        &mut self,
        drag: RightFalloffDrag,
        from: Pos2,
        pos: Pos2,
        r: Rect,
    ) {
        let space = self.falloff_space().inverse();
        match (drag, self.editor.spatial_falloff) {
            (
                RightFalloffDrag::Linear {
                    end,
                    height_from,
                    mirror,
                },
                Some(Falloff::Linear(f)),
            ) => {
                let Some(start) = self.center_press_point(height_from, pos, r) else {
                    return;
                };
                let (start, end) = (self.plus_side(start, mirror), self.plus_side(end, mirror));
                if start.distance(end) > MIN_LINEAR_LENGTH {
                    self.set_spatial_falloff(Falloff::Linear(LinearFalloff {
                        start: space.transform_point3(start),
                        end: space.transform_point3(end),
                        ..f
                    }));
                }
            }
            (RightFalloffDrag::Radial { metres_per_pixel }, Some(Falloff::Radial(f))) => {
                let across = ((pos.x - from.x).abs() as f64) * metres_per_pixel;
                let upward = ((pos.y - from.y).abs() as f64) * metres_per_pixel;
                let (_, right, up, _) = self.camera.basis();
                // Each radius takes the drag along the view axis that
                // matches it; the view direction gets none.
                let size = space.transform_vector3(right).abs() * across
                    + space.transform_vector3(up).abs() * upward;
                self.set_spatial_falloff(Falloff::Radial(RadialFalloff { size, ..f }));
            }
            _ => {}
        }
    }

    fn set_spatial_falloff(&mut self, next: Falloff) {
        if Some(next) != self.editor.spatial_falloff && next.validate().is_ok() {
            self.run(Command::SpatialFalloff(Some(next)));
        }
    }

    /// The Symmetry in force, in world space through the active mesh.
    fn world_symmetry(&self) -> Option<(Symmetry, DMat4)> {
        let symmetry = self.editor.active_symmetry();
        symmetry.axis?;
        let item = self.editor.scene.active()?;
        let world = self.editor.scene.world_matrix(item.id).ok()?;
        (world.determinant().abs() > f64::EPSILON).then_some((symmetry, world))
    }

    /// Whether world point `p` lies on the − side of Symmetry (Off: never).
    fn on_minus_side(&self, p: DVec3) -> bool {
        self.world_symmetry().is_some_and(|(symmetry, world)| {
            let local = world.inverse().transform_point3(p);
            symmetry.side(local, 0.) == Some(operandi_core::Side::Negative)
        })
    }

    /// ACR-Q41 (Jason, 2026-12-01): a falloff under Symmetry is measured on
    /// the + side, so a shape drawn on the − side is mirrored over.
    fn plus_side(&self, p: DVec3, mirror: bool) -> DVec3 {
        match self.world_symmetry().filter(|_| mirror) {
            Some((symmetry, world)) => {
                world.transform_point3(symmetry.mirror(world.inverse().transform_point3(p)))
            }
            None => p,
        }
    }
}
