//! Edge Slide's own rows in the tool panel (slide fixes spec SL-04/SL-05):
//! Mode with Linear's Direction and Use Handle Vector, and Duplicate with
//! its Segments; and from the slide/slice parity spec (batch 5): the
//! profile options (SL-01), Relax and Projection (SL-02) and the handle
//! options (SL-03). The rows Edge Slide shares with Vertex Slide are in
//! `live_fields::slide_extras`.
use crate::form::Unit;
use crate::tool_form::{self as tf, ToolForm};
use crate::tools::live_fields::{check, pick, whole};
use crate::*;

type Form = ToolForm<Parameters>;

/// Mode, Direction X/Y/Z and Use Handle Vector.
pub(crate) fn edge_slide_mode_rows(p: &Parameters, f: &mut Form) {
    let linear = p.slide_extras.linear;
    f.field(
        pick(
            "slide_mode",
            "Mode",
            &[(false, "Radial"), (true, "Linear")],
            |p| p.slide_extras.linear,
            |p, on| p.slide_extras.linear = on,
        )
        .tip("Radial slides toward the side nearer the mesh's centre; Linear uses Direction to pick the side"),
    );
    let direction = tf::vector(
        "slide_direction",
        "Direction",
        Unit::Distance,
        |p: &Parameters| p.slide_extras.direction,
        |p, axis, v| {
            p.slide_extras.direction[axis] = v;
            Ok(())
        },
    );
    f.fields_from(
        direction
            .into_iter()
            .map(|x| x.enabled_if(linear, "Set Mode to Linear first"))
            .collect(),
    );
    f.field(
        check(
            "slide_use_handle_vector",
            "Use Handle Vector",
            |p| p.slide_extras.use_handle_vector,
            |p, on| p.slide_extras.use_handle_vector = on,
        )
        .enabled_if(linear, "Set Mode to Linear first")
        .tip("Kept with the tool's settings; it doesn't change the slide yet"),
    );
    if linear && p.slide_extras.direction == glam::DVec3::ZERO {
        f.note("Type a Direction: Linear slides nothing until it has one.");
    }
}

/// Edge Slide's Duplicate, Segments and the profile rows after them.
pub(crate) fn edge_slide_duplicate_rows(p: &Parameters, f: &mut Form) {
    duplicate_rows(
        p,
        f,
        "Leave the edges where they are and slide a new copy, joined by new polygons",
        "Extra rows of polygons between the edges and the copy",
    );
    edge_slide_profile_rows(f);
}

/// Vertex Slide's Duplicate and Segments (SSF-05, VS-Q12).
pub(crate) fn vertex_slide_duplicate_rows(p: &Parameters, f: &mut Form) {
    duplicate_rows(
        p,
        f,
        "Leave the points where they are and slide new ones instead",
        "Extra points evenly spaced between each point and its copy",
    );
}

/// Duplicate and Segments, which both Slides have.
fn duplicate_rows(p: &Parameters, f: &mut Form, tip: &str, segments_tip: &str) {
    f.field(
        check(
            "slide_duplicate",
            "Duplicate",
            |p| p.slide_extras.duplicate,
            |p, on| p.slide_extras.duplicate = on,
        )
        .tip(tip),
    )
    .field(
        whole(
            "slide_segments",
            "Segments",
            (0., f64::from(operandi_core::edge_slide::MAX_SEGMENTS)),
            "Segments must be a whole number from 0 to 256",
            |p| f64::from(p.slide_extras.segments),
            |p, n| p.slide_extras.segments = n,
        )
        .enabled_if(p.slide_extras.duplicate, "Turn on Duplicate first")
        .tip(segments_tip),
    );
}

/// Why Inset greys out (SL-01, the reference's own wording).
pub(crate) const INSET_NEEDS_PROFILE: &str =
    "This option only applies when a profile preset is selected and Keep Aspect is turned off.";
/// Why Reverse Direction, Reverse Inset and Keep Aspect grey out (SL-01).
pub(crate) const NEEDS_PROFILE: &str =
    "This option only applies when a profile preset is selected.";
/// Why Relax and Projection grey out in 3D (SL-02).
pub(crate) const NEEDS_UV_SLIDE: &str = "Only when sliding in a UV map";

/// Inset, Reverse Direction, Reverse Inset and Keep Aspect (SL-01): they
/// shape a profile preset for the duplicated strip. Edge Slide has no
/// profile chosen (it has no profiles yet), and in that state the
/// reference refuses them, so they keep their rows at the defaults,
/// greyed with its reasons (UIC-117: greyed by another setting).
fn edge_slide_profile_rows(f: &mut Form) {
    let fixed = |key: &str, label: &str, on: bool| {
        check(key, label, move |_| on, |_, _| {}).enabled_if(false, NEEDS_PROFILE)
    };
    f.field(
        tf::number(
            "slide_profile_inset",
            "Inset",
            Unit::Distance,
            |_: &Parameters| 0.,
            |_, _| Err(INSET_NEEDS_PROFILE.into()),
        )
        .enabled_if(false, INSET_NEEDS_PROFILE),
    )
    .field(fixed("slide_profile_reverse", "Reverse Direction", true))
    .field(fixed("slide_profile_reverse_inset", "Reverse Inset", false))
    .field(fixed("slide_profile_keep_aspect", "Keep Aspect", true));
}

/// Relax and Projection (SL-02): they belong to sliding in a UV map, so
/// they grey out (UIC-117) while the UV Map field says (none). Both are
/// stored; their effect on the slid UVs is a hands-on check (SSP-Q02).
pub(crate) fn edge_slide_uv_rows(p: &Parameters, f: &mut Form) {
    let in_uv = p.uv.is_some();
    f.field(
        tf::percent(
            "slide_uv_relax",
            "Relax",
            "%",
            |p: &Parameters| p.slide_extras.uv_relax,
            |p, v| {
                if !(0. ..=100.).contains(&v) {
                    return Err("Relax must be between 0% and 100%".into());
                }
                p.slide_extras.uv_relax = v / 100.;
                Ok(())
            },
        )
        .enabled_if(in_uv, NEEDS_UV_SLIDE)
        .tip("Kept with the tool's settings; evening out the slid UVs isn't built yet"),
    )
    .field(
        check(
            "slide_uv_projection",
            "Projection",
            |p| p.slide_extras.uv_projection,
            |p, on| p.slide_extras.uv_projection = on,
        )
        .enabled_if(in_uv, NEEDS_UV_SLIDE)
        .tip("Kept with the tool's settings; projecting the slid UVs isn't built yet"),
    );
}

/// Snapping, Face Handle and Handle Line Size (SL-03): stored with these
/// defaults; none of them changes a typed slide.
pub(crate) fn edge_slide_handle_rows(f: &mut Form) {
    f.field(
        check(
            "slide_snapping",
            "Snapping",
            |p| p.slide_extras.snapping,
            |p, on| p.slide_extras.snapping = on,
        )
        .tip("Kept with the tool's settings; a typed amount isn't snapped, and snapping the drag isn't built yet"),
    )
    .field(
        check(
            "vertex_slide_face_handle",
            "Face Handle",
            |p| p.vertex_slide_face_handle,
            |p, on| p.vertex_slide_face_handle = on,
        )
        .tip("Kept with the tool's settings; it doesn't change the slide"),
    )
    .field(
        tf::number(
            "slide_handle_line_size",
            "Handle Line Size",
            Unit::Scalar,
            |p: &Parameters| p.slide_extras.handle_line_size,
            |p, v| {
                if !v.is_finite() || v <= 0. {
                    return Err("Handle Line Size must be more than 0".into());
                }
                p.slide_extras.handle_line_size = v;
                Ok(())
            },
        )
        .suffix("")
        .tip("How thick the handle's line is drawn, in pixels; kept with the tool's settings"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live_fields::LiveFields;
    use crate::tool_form::ToolFields;

    /// A box with one edge selected and Edge Slide on.
    fn sliding() -> Operandi {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        a.editor.scene.active_mut().unwrap().mesh =
            operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0)
                .unwrap()
                .into();
        a.run(Command::Mode(Mode::Edge));
        let e = a.editor.scene.active().unwrap().mesh.edges()[0];
        a.editor.scene.selection.edges = vec![e].into();
        a.execute("tool.set edge.slide on");
        a
    }

    /// Each named row's grey-out reason (None = live), in order.
    fn greyed(a: &Operandi, labels: &[&str]) -> Vec<Option<String>> {
        let p = LiveFields::params(a).unwrap();
        let form = LiveFields::form(a, &p);
        labels
            .iter()
            .map(|label| {
                form.fields()
                    .iter()
                    .find(|f| f.row.label == *label)
                    .unwrap_or_else(|| panic!("no {label} row"))
                    .disabled_tip
                    .clone()
            })
            .collect()
    }

    /// SL-01: the profile options keep their rows, greyed with the
    /// reference's reasons; SL-02: Relax and Projection grey out in 3D;
    /// SL-03: Snapping, Face Handle and Handle Line Size are live.
    #[test]
    fn batch5_rows_grey_as_specified() {
        let a = sliding();
        let profile = Some(NEEDS_PROFILE.to_owned());
        assert_eq!(
            greyed(
                &a,
                &["Inset", "Reverse Direction", "Reverse Inset", "Keep Aspect"]
            ),
            vec![
                Some(INSET_NEEDS_PROFILE.to_owned()),
                profile.clone(),
                profile.clone(),
                profile
            ]
        );
        let uv = Some(NEEDS_UV_SLIDE.to_owned());
        assert_eq!(greyed(&a, &["Relax", "Projection"]), vec![uv.clone(), uv]);
        assert_eq!(
            greyed(&a, &["Snapping", "Face Handle", "Handle Line Size"]),
            vec![None, None, None]
        );
    }

    /// Vertex Slide has Duplicate and Segments too, along the edges and
    /// along the normal (SSF-05, VS-Q12).
    #[test]
    fn vertex_slide_duplicates_along_edges_and_the_normal() {
        let mut a = sliding();
        a.execute("tool.set edge.slide off");
        a.run(Command::Mode(Mode::Vertex));
        a.editor.scene.selection.vertices = vec![0].into();
        a.run(Command::Activate(Tool::VertexSlide));
        let rows = ["Duplicate", "Segments"];
        let mut p = LiveFields::params(&a).unwrap().params;
        p.slide_extras.duplicate = true;
        a.run(Command::Preview(p.clone()));
        assert_eq!(greyed(&a, &rows), vec![None, None]);
        p.vertex_slide_along_normal = true;
        a.run(Command::Preview(p));
        assert_eq!(greyed(&a, &rows), vec![None, None]);
    }

    /// SL-03 defaults, and the stored options change nothing in a typed
    /// slide.
    #[test]
    fn stored_options_keep_defaults_and_leave_the_slide_alone() {
        let x = operandi_core::SlideExtras::default();
        assert_eq!(
            (x.snapping, x.handle_line_size, x.uv_relax, x.uv_projection),
            (false, 2.5, 0., false)
        );
        let mut a = sliding();
        a.execute("tool.attr edge.slide percent 0.37");
        let before = a.editor.scene.active().unwrap().mesh.vertices.clone();
        let mut p = LiveFields::params(&a).unwrap().params;
        p.slide_extras.snapping = true;
        p.slide_extras.handle_line_size = 6.;
        p.vertex_slide_face_handle = false;
        a.run(Command::Preview(p));
        assert_eq!(a.editor.scene.active().unwrap().mesh.vertices, before);
    }
}
