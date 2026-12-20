//! Bend in a UV view: the 3D view's Bend handles (bend_view.rs, Bend spec
//! v2 BN-10..31), flattened into U and V (Jason, 2026-12-17: "same as 3D,
//! flattened"). In UV space Bend's centre, spine and Angle are UV values
//! and its turn axis is the view's: the blue Angle ring sits round the
//! centre at a constant screen size, the pale-violet spine runs from the
//! centre to its end marker. Dragging the ring sets Angle, dragging the
//! marker moves the spine's end, and any other press moves the centre
//! (BN-30, through `ToolClick` on the UV plane, which refits the spine).
//! This replaces the old drag-anywhere Angle haul (UVT-310 provisional).
use super::*;

/// The ring's radius on screen: the UV Rotate ring's.
const BEND_RING: f32 = RING;
/// How near (points) a press must land to grab the ring's line.
const RING_GRAB: f32 = GRAB;
/// Half the spine-end marker's arm, in points (BN-22, as in 3D).
const MARK_PIXELS: f32 = 5.;
/// How near (points) a press must land to grab the spine's end.
const MARK_GRAB: f32 = GRAB + 2.;
/// The spine's pale violet and the marker's light cyan (BN-20, BN-22), as
/// the 3D view draws them.
const SPINE_COLOUR: Color32 = Color32::from_rgb(196, 176, 240);
const MARK_COLOUR: Color32 = Color32::from_rgb(150, 230, 240);
/// The Angle ring's blue, as the UV Rotate ring's.
const RING_COLOUR: Color32 = Color32::from_rgb(90, 140, 230);

/// The part of Bend's handles a press is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UvBendPart {
    Ring,
    SpineEnd,
    /// Off the handles: the drag moves the centre (BN-30).
    Centre,
}

impl Operandi {
    /// Bend's values while it is live in UV space.
    fn uv_bend_params(&self) -> Option<operandi_core::Parameters> {
        self.editor
            .session
            .live
            .as_ref()
            .filter(|l| l.tool == Tool::Bend && l.params.uv.is_some() && !self.editor.is_armed())
            .map(|l| l.params.clone())
    }

    /// Which handle is under `p` (screen): the spine's end first (it is
    /// small and may sit on the ring), then the ring's line.
    pub(super) fn uv_bend_hit(&self, r: Rect, uv: &UvView, p: Pos2) -> Option<UvBendPart> {
        let params = self.uv_bend_params()?;
        let c = uv.to_screen(r, params.bend.base.truncate());
        let end = uv.to_screen(r, (params.bend.base + params.bend.spine).truncate());
        if end.distance(p) <= MARK_GRAB {
            return Some(UvBendPart::SpineEnd);
        }
        ((p.distance(c) - BEND_RING).abs() <= RING_GRAB).then_some(UvBendPart::Ring)
    }

    /// A press with Bend live in a UV view: grabs the ring or the spine's
    /// end, else moves the centre to the press.
    pub(super) fn uv_begin_bend(&mut self, r: Rect, uv: &UvView, at: Pos2) -> Drag {
        let Some(params) = self.uv_bend_params() else {
            return Drag::Nothing;
        };
        self.clear_fields();
        self.twist_bevel_turn = None;
        let part = self.uv_bend_hit(r, uv, at).unwrap_or(UvBendPart::Centre);
        if part == UvBendPart::Centre && !self.uv_bend_centre(r, uv, at) {
            return Drag::Nothing;
        }
        self.status = match part {
            UvBendPart::Ring => "Bend: drag round the ring to bend; Ctrl steps the angle",
            UvBendPart::SpineEnd => "Bend: drag the spine's end; Ctrl keeps it on U or V",
            UvBendPart::Centre => "Bend: centre moved and spine fitted; drag the ring to bend",
        }
        .into();
        self.hold_pointer();
        Drag::Bend {
            part,
            base: Box::new(self.uv_bend_params().unwrap_or(params)),
            start: at,
        }
    }

    /// BN-30: put Bend's centre at `at` on the UV plane.
    fn uv_bend_centre(&mut self, r: Rect, uv: &UvView, at: Pos2) -> bool {
        self.run_ok(Command::ToolClick {
            point: uv.to_uv(r, at).extend(0.),
            plane: operandi_core::uv_pipe::UV_WORK_PLANE,
        })
    }

    /// One frame of a Bend drag in a UV view.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn uv_bend_drag(
        &mut self,
        r: Rect,
        uv: &UvView,
        part: UvBendPart,
        base: &operandi_core::Parameters,
        start: Pos2,
        p: Pos2,
        ctrl: bool,
    ) {
        let mut params = base.clone();
        match part {
            UvBendPart::Centre => {
                self.uv_bend_centre(r, uv, p);
                return;
            }
            UvBendPart::Ring => {
                params.bend.angle += self.uv_bend_ring_turn(r, uv, base, start, p);
                if ctrl {
                    // BN-14: steps of Rotation Snap Angle, as in 3D.
                    params.bend.angle = self
                        .handle_preferences
                        .round_to_snap_angle(params.bend.angle);
                }
            }
            UvBendPart::SpineEnd => {
                let mut moved = uv.to_uv(r, p) - uv.to_uv(r, start);
                if ctrl {
                    // BN-23: one axis, the one the drag heads along most.
                    if moved.x.abs() >= moved.y.abs() {
                        moved.y = 0.;
                    } else {
                        moved.x = 0.;
                    }
                }
                let spine = base.bend.spine + moved.extend(0.);
                if spine.length() < 1e-6 {
                    return;
                }
                params.bend.spine = spine;
            }
        }
        if self.run_ok(Command::Preview(params.clone())) {
            self.clear_fields();
            self.status = format!(
                "Bend: Angle {:.1}°, spine {}",
                params.bend.angle,
                workspace::number_text(params.bend.spine.length(), "")
            );
        }
    }

    /// The pointer's turn round the ring's centre since the press, in
    /// degrees of Angle (BN-13), unwrapped past half a circle. A positive
    /// Angle turns the spine toward spine × axis (bend.rs), which for the
    /// view axis facing the viewer (+W) is clockwise on screen.
    fn uv_bend_ring_turn(
        &mut self,
        r: Rect,
        uv: &UvView,
        base: &operandi_core::Parameters,
        start: Pos2,
        p: Pos2,
    ) -> f64 {
        let c = uv.to_screen(r, base.bend.base.truncate());
        let (a, b) = (start - c, p - c);
        if a.length() < 2. || b.length() < 2. {
            return self.twist_bevel_turn.unwrap_or(0.);
        }
        // Screen y runs down, so this is the clockwise turn on screen.
        let clockwise = ((b.y.atan2(b.x) - a.y.atan2(a.x)) as f64).to_degrees();
        let axis = base
            .bend
            .turn_axis(self.editor.bend_axes(&self.editor.scene));
        let raw = if axis.z >= 0. { clockwise } else { -clockwise };
        let previous = self.twist_bevel_turn.unwrap_or(0.);
        let unwrapped = raw + 360. * ((previous - raw) / 360.).round();
        self.twist_bevel_turn = Some(unwrapped);
        unwrapped
    }

    /// The ring, the straight spine and its end marker; the part under the
    /// pointer, or being dragged, is lit (BN-15).
    pub(super) fn paint_uv_bend(&self, painter: &egui::Painter, r: Rect, uv: &UvView) {
        let Some(params) = self.uv_bend_params() else {
            return;
        };
        let lit = match &uv.drag {
            Some(Drag::Bend { part, .. }) => Some(*part),
            _ => painter
                .ctx()
                .pointer_hover_pos()
                .filter(|p| r.contains(*p))
                .and_then(|p| self.uv_bend_hit(r, uv, p)),
        };
        let colour = |part: UvBendPart, normal: Color32| {
            if lit == Some(part) {
                theme::viewport::selection()
            } else {
                normal
            }
        };
        let c = uv.to_screen(r, params.bend.base.truncate());
        let end = uv.to_screen(r, (params.bend.base + params.bend.spine).truncate());
        painter.line_segment([c, end], Stroke::new(1_f32, SPINE_COLOUR));
        let mark = Stroke::new(1.5_f32, colour(UvBendPart::SpineEnd, MARK_COLOUR));
        painter.line_segment(
            [end - vec2(MARK_PIXELS, 0.), end + vec2(MARK_PIXELS, 0.)],
            mark,
        );
        painter.line_segment(
            [end - vec2(0., MARK_PIXELS), end + vec2(0., MARK_PIXELS)],
            mark,
        );
        painter.circle_stroke(
            c,
            BEND_RING,
            Stroke::new(2.0_f32, colour(UvBendPart::Ring, RING_COLOUR)),
        );
    }
}
