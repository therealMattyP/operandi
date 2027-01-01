//! Hover tooltips for every tool handle (MN-09, UIC-05). Each names the
//! handle in a few words beside the pointer; what dragging it changes, and
//! any modifier it reads, goes in the center bar (center_bar.rs). They
//! show only while the handle is hovered, never during a drag (MN-09.2).
//!
//! Already had their own before MN-09: transform handles, primitive
//! handles, plane circles (`plane_handles.rs`), Bend (`bend_view.rs`) and
//! precision handles. This module adds the live tools' other handle kinds
//! (Twist Bevel, Edge Extend, Bevel-type pairs ...), falloff handles,
//! Tweak's element, an armed Click to Start tool, and camera and light
//! handles. [`ALL_KINDS`] lists every kind for the coverage test.
use crate::camera_light_handles::Grab;
use crate::handle_ids::FalloffHandle;
use operandi_core::tool_card::HandleKind;
use operandi_core::{Falloff, Tool};

/// Every handle kind with a tooltip, for MN-09.3's test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))] // live handles call `live_tool_tip`
pub(crate) enum TipKind {
    /// Twist Bevel's spine handles, by id.
    Spine(usize),
    /// A falloff handle: kind 0 Linear, 1 Radial, 2 Cylinder.
    Falloff(u8, FalloffHandle),
    Tweak,
    ClickToStart,
    Camera(Grab),
}

/// Every handle kind: each live layout's axes, Twist Bevel's spine, the
/// falloffs' points and axis handles, Tweak, Click to Start, and every
/// camera and light grab.
#[cfg(test)]
pub(crate) fn all_kinds() -> Vec<TipKind> {
    let mut out = Vec::new();
    use crate::handle_ids as tb;
    for id in [
        tb::TB_SHIFT,
        tb::TB_INSET,
        tb::TB_TWIST,
        tb::TB_BEND,
        tb::TB_BEND_DIRECTION,
    ] {
        out.push(TipKind::Spine(id));
    }
    for kind in 0..3u8 {
        let points = if kind == 0 { 2 } else { 4 };
        for i in 0..points {
            out.push(TipKind::Falloff(kind, FalloffHandle::Point(i)));
        }
        let axis_points: &[usize] = if kind == 0 { &[0, 1] } else { &[0] };
        for &i in axis_points {
            for axis in 0..3 {
                out.push(TipKind::Falloff(kind, FalloffHandle::Axis(i, axis)));
            }
        }
    }
    out.push(TipKind::Tweak);
    out.push(TipKind::ClickToStart);
    for g in [
        Grab::AreaWidth,
        Grab::AreaHeight,
        Grab::SpotCone,
        Grab::SpotEdge,
        Grab::CameraFocus,
        Grab::PointRadius,
    ] {
        out.push(TipKind::Camera(g));
    }
    out
}

const AXES: [&str; 3] = ["X", "Y", "Z"];
/// What Ctrl does where a drag turns something.
pub(crate) const CTRL_TURNS: &str = "Ctrl-drag: turn in steps of Rotation Snap Angle";

/// What a hovered handle says (UIC-05): `name` beside the pointer, a few
/// words; `how` in the center bar at the window's bottom, each mouse action
/// with what it does, split by dots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HandleTip {
    pub(crate) name: String,
    pub(crate) how: String,
}

impl HandleTip {
    pub(crate) fn new(name: impl Into<String>, how: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            how: how.into(),
        }
    }

    /// With one more action in the center bar.
    pub(crate) fn and(mut self, action: &str) -> Self {
        if !action.is_empty() {
            self.how = format!("{} · {action}", self.how);
        }
        self
    }
}

/// The tip for `kind`.
pub(crate) fn tip(kind: TipKind) -> HandleTip {
    match kind {
        TipKind::Spine(id) => spine(id),
        TipKind::Falloff(f, h) => falloff(f, h),
        TipKind::Tweak => HandleTip::new(
            "Tweak",
            "Drag: move it, with the Range around it · Right-drag: change Range",
        ),
        TipKind::ClickToStart => HandleTip::new(
            "Click to Start",
            "Click: start the tool here · Drag: start and shape it at once",
        ),
        TipKind::Camera(g) => camera(g),
    }
}

fn spine(id: usize) -> HandleTip {
    use crate::handle_ids as tb;
    let (name, how) = match id {
        tb::TB_SHIFT => ("Shift", "Drag: lengthen or shorten the tube"),
        tb::TB_INSET => ("Inset", "Drag: taper the tube"),
        tb::TB_TWIST => ("Twist", "Drag around it: twist the tube"),
        tb::TB_BEND => ("Bend", "Drag: bend the tube"),
        tb::TB_BEND_DIRECTION => (
            "Bend Direction",
            "Drag around it: turn the way the tube bends",
        ),
        _ => ("Twist Bevel", "Drag: shape the tube"),
    };
    HandleTip::new(name, how)
}

fn falloff(kind: u8, h: FalloffHandle) -> HandleTip {
    let part = |i: usize| match (kind, i) {
        (0, 0) => "Start",
        (0, _) => "End",
        _ => "Center",
    };
    match h {
        FalloffHandle::Point(0) if kind == 0 => {
            HandleTip::new("Falloff Start", "Full effect here · Drag: move it")
        }
        FalloffHandle::Point(_) if kind == 0 => {
            HandleTip::new("Falloff End", "No effect past here · Drag: move it")
        }
        FalloffHandle::Point(0) => HandleTip::new("Falloff Center", "Drag: move the falloff"),
        FalloffHandle::Point(_) => {
            HandleTip::new("Falloff Size", "Drag: make the falloff bigger or smaller")
        }
        FalloffHandle::Axis(i, axis) => HandleTip::new(
            format!("Falloff {} {}", part(i), AXES[axis]),
            format!("Drag: move it along {} only", AXES[axis]),
        ),
    }
}

fn camera(g: Grab) -> HandleTip {
    let (name, how) = match g {
        Grab::AreaWidth => ("Width", "Drag: make the light wider or narrower"),
        Grab::AreaHeight => ("Height", "Drag: make the light taller or shorter"),
        Grab::SpotCone => ("Cone Angle", "Drag: widen or narrow the cone"),
        Grab::SpotEdge => ("Edge Angle", "Drag: soften or harden the cone's edge"),
        Grab::CameraFocus => ("Focus Distance", "Drag along the view: set the distance"),
        Grab::PointRadius => (
            "Radius",
            "Drag: change the size; bigger gives softer shadows",
        ),
    };
    HandleTip::new(name, how)
}

/// The falloff kind index `tip` uses, for the active falloff.
pub(crate) fn falloff_kind(f: &Falloff) -> Option<u8> {
    match f {
        Falloff::Linear(_) => Some(0),
        Falloff::Radial(_) => Some(1),
        Falloff::Cylinder(_) => Some(2),
        _ => None,
    }
}

/// A live tool's handle `id`, from the `label` it is drawn with
/// (`viewport/handles.rs`), which already names the setting it changes.
pub(crate) fn live_tool_tip(tool: Option<Tool>, id: usize, label: &str) -> HandleTip {
    if tool.is_some_and(|t| t.card().handles.kind == HandleKind::Spine) {
        return spine(id);
    }
    // A shape's sides: "+X", "−Y radius", "+Z bound".
    if let Some(axis) = label
        .strip_prefix(['+', '−'])
        .and_then(|side| side.chars().next())
    {
        let name = if label.ends_with("radius") {
            "Radius"
        } else {
            "Size"
        };
        return HandleTip::new(
            format!("{name} {axis}"),
            format!("Drag: resize the shape along {axis}"),
        );
    }
    if let Some((part, axis)) = label.split_once(' ')
        && AXES.contains(&axis)
    {
        return along(part, axis);
    }
    if AXES.contains(&label) {
        let part = match tool {
            Some(t) if !t.is_primitive() => t.label(),
            _ => "Move",
        };
        return along(part, label);
    }
    match label {
        "Free move" => HandleTip::new("Move", "Drag: move freely"),
        "Free rotate" => HandleTip::new("Rotate", "Drag: turn freely"),
        "Uniform" => HandleTip::new("Scale", "Drag: scale all axes equally"),
        "Center" => HandleTip::new("Center", "Drag: move the center"),
        _ => HandleTip::new(label, format!("Drag: change {label}")),
    }
}

/// The handle that works on `part` along `axis`.
fn along(part: &str, axis: &str) -> HandleTip {
    let how = match part {
        "Move" | "Offset" => format!("Drag: move along {axis}"),
        "Rotate" => format!("Drag around it: turn about {axis}"),
        "Scale" => format!("Drag: scale along {axis}"),
        "Center" => format!("Drag: move the center along {axis}"),
        _ => format!("Drag: change the amount along {axis}"),
    };
    HandleTip::new(format!("{part} {axis}"), how)
}

impl crate::Operandi {
    /// The tooltip for whatever non-live-tool handle is under `pos`: a
    /// falloff handle, a camera or light handle, Tweak's element, or the
    /// view while a Click to Start tool is armed.
    pub(crate) fn other_handle_tip(
        &self,
        pos: eframe::egui::Pos2,
        r: eframe::egui::Rect,
    ) -> Option<HandleTip> {
        if let Some(i) = self.falloff_hit(pos, r)
            && let Some((_, field, h)) = self.falloff_handle_layer(i, r)
            && let Some(f) = falloff_kind(&field)
        {
            return Some(tip(TipKind::Falloff(f, h)));
        }
        if let Some(g) = self.item_handle_hit(pos, r) {
            return Some(tip(TipKind::Camera(g)));
        }
        let tool = self.editor.session.live.as_ref().map(|l| l.tool);
        if self.editor.is_armed() {
            return Some(tip(TipKind::ClickToStart));
        }
        if tool == Some(Tool::Tweak) && self.tweak_pick(pos, r).is_some() {
            return Some(tip(TipKind::Tweak));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The name has to stay short enough to read at a glance.
    const LONGEST_NAME: usize = 20;

    fn assert_brief(what: &str, tip: &HandleTip) {
        let length = tip.name.chars().count();
        assert!((1..=LONGEST_NAME).contains(&length), "{what}: {tip:?}");
        let name = tip.name.to_lowercase();
        assert!(!name.contains("drag") && !name.contains("ctrl"), "{tip:?}");
        assert!(
            tip.how.contains("Drag") || tip.how.contains("Click"),
            "{what}: {tip:?}"
        );
    }

    /// MN-09.3: every handle kind has a short name, and a line that says
    /// what a drag does.
    #[test]
    fn every_handle_kind_has_a_short_name_and_a_how_to() {
        for kind in all_kinds() {
            assert_brief(&format!("{kind:?}"), &tip(kind));
        }
    }

    #[test]
    fn a_live_tools_handle_is_named_by_its_label() {
        for (tool, id, label, name) in [
            (Tool::Move, 0, "X", "Move X"),
            (Tool::Scale, 3, "Uniform", "Scale"),
            (Tool::Transform, 4, "Rotate Y", "Rotate Y"),
            (Tool::Box, 1, "Y", "Move Y"),
            (Tool::Sphere, 4, "+X radius", "Radius X"),
            (Tool::Bevel, 1, "Inset", "Inset"),
            (Tool::EdgeExtrude, 0, "Extrude", "Extrude"),
            (Tool::TwistBevel, crate::handle_ids::TB_BEND, "Bend", "Bend"),
        ] {
            let tip = live_tool_tip(Some(tool), id, label);
            assert_eq!(tip.name, name, "{tool:?}");
            assert_brief(label, &tip);
        }
    }
}
