//! Built-in Hazy Gray and Pewter schemes. Jason supplied each view scheme
//! as a Preferences > Colors screenshot (2026-12-16) and OK'd using its
//! values. Hazy Gray also recolours the interface to the reference's
//! version-16 look (research spec hazy-gray-ui-2026-12-16).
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
//! viewports should be the same"). Interface colours come from `ui_v16!`;
//! a scheme without it keeps the default (Steel) panels, and view colours
//! the screenshots don't name keep their defaults.
use crate::theme::ColorId;
use eframe::egui::Color32;

/// One scheme: screenshot row values (0-1, as shown) for each view colour
/// id, and optional interface colours as screen hex.
pub(super) struct ViewportScheme(&'static [(ColorId, [f32; 3])], &'static [(ColorId, u32)]);

impl ViewportScheme {
    pub(super) fn color(&self, id: ColorId) -> Option<Color32> {
        let view = self.0.iter().find(|(entry, _)| *entry == id);
        let ui = self.1.iter().find(|(entry, _)| *entry == id);
        view.map(|(_, rgb)| shown(*rgb))
            .or_else(|| ui.map(|(_, hex)| screen(*hex)))
    }
}

/// An interface colour measured as a screen pixel: used as it is, with no
/// gamma step (spec hazy-gray-ui-2026-12-16, "How these numbers were
/// measured").
const fn screen(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Hover and pressed were not measured (HG-Q1), so they follow the same
/// steps the other built-in schemes use: +0x0A and +0x16 on the button.
const BUTTON: u32 = 0x606060;
const BUTTON_HOVER: u32 = BUTTON + 0x0A0A0A;
const BUTTON_PRESSED: u32 = BUTTON + 0x161616;
const ACCENT: u32 = 0xF49C1C;
const VIEW_V16: u32 = 0x434343;

/// The reference's version-16 interface (spec hazy-gray-ui-2026-12-16,
/// sections 1-4), with a scheme's own extra screen colours in front. Text
/// boxes take the list colour with black text, as in the reference; that
/// needs the Field Text colour, which our other schemes leave following
/// Text.
macro_rules! ui_v16 {
    ($($extra:tt)*) => {
        &[
            $($extra)*
            // Panels and chrome (section 1).
            (Panel, 0x484848),
            (Window, 0x484848),
            (ToolboxBackground, 0x484848),
            (ToolboxHeader, 0x3E3E3E),
            (Control, BUTTON),
            (ToolboxControl, BUTTON),
            (Hover, BUTTON_HOVER),
            (ToolboxHover, BUTTON_HOVER),
            (Pressed, BUTTON_PRESSED),
            (ToolboxPressed, BUTTON_PRESSED),
            (Border, 0x303030),
            (ToolboxBorder, 0x303030),
            (Accent, ACCENT),
            (ToolboxActive, ACCENT),
            (OnAccent, 0x000000),
            (ToolboxActiveText, 0x000000),
            (Field, 0x9098A0),
            (FieldText, 0x000000),
            (Text, 0xCCCCCC),
            (ToolboxText, 0xCCCCCC),
            (WeakText, 0x888888),
            (DisabledText, 0x888888),
            (ToolboxDisabledText, 0x888888),
            // Tabs (section 2): strip, inactive tab text, active tab.
            (TabStrip, 0x282828),
            (TabText, 0x888888),
            (ItemsTab, 0x484848),
            // Lists and trees (section 3). A single selection is the primary row,
            // which the reference draws #485058; other picked rows #505860 (HG-Q2).
            (ItemsList, 0x9098A0),
            (ItemsListStripe, 0x949CA4),
            (ItemsText, 0x000000),
            (ItemsInactive, 0x646C74),
            (ItemsHeader, 0x64707C),
            (ItemsHeaderText, 0xB4C0CC),
            (ItemsSeparator, 0x707880),
            (ItemsSelected, 0x505860),
            (ItemsPrimary, 0x485058),
            (ItemsSelectedText, 0xFFA828),
            // A dark green that reads on the light list (the default
            // light green doesn't); selected rows keep the light one.
            (ItemsRenderCamera, 0x0E5208),
            (ItemsTreeLines, 0x545C64),
            (ItemsArrows, 0x404850),
            (ItemsGlyphs, 0x404850),
            // View header buttons (section 4).
            (ViewportHeaderButton, 0x515151),
            (ViewportHeaderText, 0xC0C0C0),
        ]
    };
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
            // Selection: the screenshots' own colour is left out, since
            // selected geometry is one orange in every scheme (UIC-337).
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
pub(super) const HAZY_GRAY: ViewportScheme = ViewportScheme(
    shared_rows![
        (WorkPlane, [0.77, 0.8, 0.83]),
        (OrthoWorkPlane, [0.77, 0.8, 0.83]),
        (Wireframe, [0.87, 0.87, 0.87]),
        (OrthoWireframe, [0.87, 0.87, 0.87]),
        (UvWireframe, [0.87, 0.87, 0.87]),
        (FalloffCool, [0.49, 0.0, 0.83]),
        (FalloffWarm, [1.0, 0.93, 0.0]),
    ],
    ui_v16![
        // The version-16 view background, measured on screen: a neutral
        // #434343 (spec hazy-gray-ui-2026-12-16 section 4, and Jason's
        // reference, 2026-12-17). The screenshot's tinted Preferences row
        // came out blue-green, so every view takes the screen value.
        (ViewportBackground, VIEW_V16),
        (OrthoBackground, VIEW_V16),
        (UvBackground, VIEW_V16),
    ],
);

pub(super) const PEWTER: ViewportScheme = ViewportScheme(
    shared_rows![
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
    ],
    // The reference scheme sets view colours only (spec
    // pewter-ui-2026-12-16); Jason picked the classic v16 interface for
    // it (PW-Q1, 2026-12-16).
    ui_v16![],
);

/// How many colours each scheme sets (tests).
#[cfg(test)]
pub(super) fn len(scheme: &ViewportScheme) -> usize {
    scheme.0.len() + scheme.1.len()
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
            let ids: Vec<ColorId> = (scheme.0.iter().map(|(id, _)| *id))
                .chain(scheme.1.iter().map(|(id, _)| *id))
                .collect();
            for (i, id) in ids.iter().enumerate() {
                assert!(!ids[i + 1..].contains(id), "{id:?} listed twice");
            }
        }
    }
}
