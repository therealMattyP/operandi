//! Built-in schemes that recolour only the 3D view (Hazy Gray, Pewter).
//! Jason supplied each one as a Preferences > Colors screenshot of a
//! viewport scheme (2026-12-16) and OK'd using its values.
//!
//! Every number below is copied as the screenshot shows it. That panel
//! shows colour numbers gamma-lifted: stored 0.36 shows as 0.63, and the
//! view draws the stored value with no gamma step (colours spec
//! colors-2026-11-16, section 1). So `shown` turns a lifted number back
//! into the stored one before it becomes a screen byte, and the view looks
//! the way it did in the screenshot's app, not the way its swatch did.
//!
//! Every kind of view (Perspective, Top/Front/Side and UV) takes the same
//! background, grid, work plane and wire (Jason, 2026-12-16: "all
//! viewports should be the same"). The panel, toolbox, list and text
//! colours are not in the screenshots, so they keep the default (Steel)
//! values, as do the view colours the screenshots don't name.
use crate::theme::ColorId;
use eframe::egui::Color32;

/// One scheme: screenshot row values (0-1, as shown) for each colour id.
pub(super) struct ViewportScheme(&'static [(ColorId, [f32; 3])]);

impl ViewportScheme {
    pub(super) fn color(&self, id: ColorId) -> Option<Color32> {
        self.0
            .iter()
            .find(|(entry, _)| *entry == id)
            .map(|(_, rgb)| shown(*rgb))
    }
}

/// The screen colour of a number as the screenshot's Preferences page
/// shows it: undo the sRGB lift (that page's quirk), then value x 255.
fn shown(rgb: [f32; 3]) -> Color32 {
    let stored = |v: f32| {
        let linear = if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        };
        (linear.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    Color32::from_rgb(stored(rgb[0]), stored(rgb[1]), stored(rgb[2]))
}

use ColorId::*;

/// Rows both screenshots share, with the same values.
macro_rules! shared_rows {
    ($($extra:tt)*) => {
        &[
            $($extra)*
            // Background and grids.
            (Grid, [0.0, 0.0, 0.0]),
            (OrthoGrid, [0.0, 0.0, 0.0]),
            (UvGrid, [0.0, 0.0, 0.0]),
            (GridAxisX, [1.0, 0.58, 0.49]),
            (GridAxisY, [0.58, 1.0, 0.67]),
            (GridAxisZ, [0.58, 0.67, 1.0]),
            // Geometry: "Background Item" is the inactive meshes' wire.
            (InactiveWireframe, [0.0, 0.0, 0.0]),
            (Solid, [0.8, 0.8, 0.8]),
            // Selection.
            (Selection, [1.0, 0.83, 0.44]),
            (SelectionFill, [1.0, 0.83, 0.44]),
            (Lasso, [0.67, 1.0, 1.0]),
            // Handles.
            (Handle, [0.67, 1.0, 1.0]),
            (HandleActive, [1.0, 0.96, 0.67]),
            (HandleX, [0.96, 0.49, 0.49]),
            (HandleY, [0.49, 0.91, 0.49]),
            (HandleZ, [0.49, 0.67, 1.0]),
            (SnapUnsnapped, [0.96, 0.85, 1.0]),
            // Text > Info.
            (ViewportLabel, [0.89, 0.91, 0.93]),
            // Selection rollovers.
            (Rollover, [0.77, 0.86, 0.9]),
            (RolloverFace, [0.77, 0.86, 0.9]),
            (RolloverSubdivision, [0.85, 0.85, 0.91]),
            (RolloverCatmullClark, [0.85, 0.91, 0.85]),
            // Topo.
            (TopoFace, [0.49, 0.49, 0.49]),
            (TopoVertices, [0.65, 0.81, 0.96]),
            (TopoEdge, [0.37, 0.54, 0.67]),
            (TopoBackEdge, [0.37, 0.54, 0.67]),
            // Locked Mesh Elements, SelOp Selection, UV Seam.
            (Locked, [0.61, 0.79, 0.65]),
            (SelectionOps, [0.0, 0.66, 0.35]),
            (UvSeam, [0.8, 0.8, 1.0]),
        ]
    };
}

/// The view's background is the screenshot's "Deformers Active" row, not
/// "Background": deformers are on by default, so that is the background
/// the view actually shows (colours spec colors-2026-11-16, section 3).
pub(super) const HAZY_GRAY: ViewportScheme = ViewportScheme(shared_rows![
    (ViewportBackground, [0.63, 0.67, 0.68]),
    (OrthoBackground, [0.63, 0.67, 0.68]),
    (UvBackground, [0.63, 0.67, 0.68]),
    (WorkPlane, [0.77, 0.8, 0.83]),
    (OrthoWorkPlane, [0.77, 0.8, 0.83]),
    (Wireframe, [0.87, 0.87, 0.87]),
    (OrthoWireframe, [0.87, 0.87, 0.87]),
    (UvWireframe, [0.87, 0.87, 0.87]),
    (FalloffCool, [0.49, 0.0, 0.83]),
    (FalloffWarm, [1.0, 0.93, 0.0]),
]);

pub(super) const PEWTER: ViewportScheme = ViewportScheme(shared_rows![
    (ViewportBackground, [0.58, 0.58, 0.58]),
    (OrthoBackground, [0.58, 0.58, 0.58]),
    (UvBackground, [0.58, 0.58, 0.58]),
    (WorkPlane, [0.8, 0.8, 0.8]),
    (OrthoWorkPlane, [0.8, 0.8, 0.8]),
    (Wireframe, [0.88, 0.88, 0.88]),
    (OrthoWireframe, [0.88, 0.88, 0.88]),
    (UvWireframe, [0.88, 0.88, 0.88]),
    (FalloffCool, [0.49, 0.49, 0.49]),
    (FalloffWarm, [1.0, 1.0, 1.0]),
]);

/// How many colours each scheme sets (tests).
#[cfg(test)]
pub(super) fn len(scheme: &ViewportScheme) -> usize {
    scheme.0.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifted_numbers_turn_back_into_screen_colours() {
        // The spec's worked example: stored 0.36 shows as 0.63.
        assert_eq!(shown([0.63, 0.0, 1.0]), Color32::from_rgb(90, 0, 255));
        // Locked Mesh Elements: spec default 0.329 0.580 0.380 (#549461)
        // shows as 0.61 0.79 0.65. Two decimals on screen leave the
        // round trip a byte or two out.
        let got = shown([0.61, 0.79, 0.65]);
        for (a, b) in [(got.r(), 0x54), (got.g(), 0x94), (got.b(), 0x61)] {
            assert!(a.abs_diff(b) <= 2, "{got:?}");
        }
    }

    #[test]
    fn each_colour_is_set_once() {
        for scheme in [&HAZY_GRAY, &PEWTER] {
            for (i, (id, _)) in scheme.0.iter().enumerate() {
                assert!(
                    scheme.0[i + 1..].iter().all(|(other, _)| other != id),
                    "{id:?} listed twice"
                );
            }
        }
    }
}
