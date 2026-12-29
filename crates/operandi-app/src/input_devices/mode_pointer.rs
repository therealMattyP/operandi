//! The selection mode pointers (Jason, 2026-12-28; spec MPT-01..07): in
//! Vertices, Edges, Polygons and Materials the pointer over a view is an
//! open crosshair with a small mark for the mode, so you can see which mode
//! you are in without looking away. Items, Center and Pivot keep the plain
//! arrow. Original artwork, drawn in code like the navigation pointers
//! (`nav_pointer.rs`) and shown by the computer, so it keeps up with the
//! mouse. The tool pointer (MPT-08) lives here too: with a tool on, four
//! wedges replace the crosshair.
use super::pointer_art::{self, Art, Part};
use eframe::egui::{Context, CursorIcon};
use operandi_core::Mode;

/// Side of a pointer image, in points.
const SIZE: f32 = 26.;
/// The crosshair's middle and hot spot, in points from the top left: the
/// middle of a pixel, so the thin arms stay sharp.
const HOT_SPOT: f32 = 10.5;
/// Each arm starts this far from the middle, so the spot being picked stays
/// in the clear, and ends this far from it, in points.
const ARM: [f32; 2] = [3.5, 7.];
/// How thick the arms are, in points.
const ARM_WIDTH: f32 = 1.;
/// The middle of the mode's mark, down and right of the crosshair.
const MARK: f32 = 19.;
/// The marks reach this far from their middle, in points.
const MARK_REACH: f32 = 3.;
/// A tool wedge's wide end and its tip, this far from the middle, in points.
const WEDGE: [f32; 2] = [4.5, 10.];
/// Half the width of a wedge's wide end, in points.
const WEDGE_HALF_WIDTH: f32 = 2.2;
/// The system pointer shown where a pointer image can't be made.
const FALLBACK: CursorIcon = CursorIcon::Crosshair;

/// A pointer a view shows at rest: a mode's, or a tool's, in the order the images are handed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModePointer {
    Vertex = 0,
    Edge = 1,
    Polygon = 2,
    Material = 3,
    /// A tool is on (MPT-08): the same in every mode that shows it.
    Tool = 4,
}

/// How many mode pointers there are.
pub(super) const COUNT: usize = 5;

const ALL: [ModePointer; COUNT] = [
    ModePointer::Vertex,
    ModePointer::Edge,
    ModePointer::Polygon,
    ModePointer::Material,
    ModePointer::Tool,
];

/// `mode`'s pointer, `materials` when Polygons picks by tag (the Materials
/// button); none for the modes that pick items, which keep the arrow.
pub(crate) fn pointer(mode: Mode, materials: bool) -> Option<ModePointer> {
    match mode {
        Mode::Vertex => Some(ModePointer::Vertex),
        Mode::Edge => Some(ModePointer::Edge),
        Mode::Polygon if materials => Some(ModePointer::Material),
        Mode::Polygon => Some(ModePointer::Polygon),
        Mode::Item | Mode::Center | Mode::Pivot => None,
    }
}

/// Shows `pointer` this frame, unless something in the view already asked
/// for a pointer or asks for one later in the frame: a button's hand, a
/// resize arrow and the help question mark all win.
pub(crate) fn show(ctx: &Context, pointer: ModePointer) {
    if ctx.output(|o| o.cursor_icon) != CursorIcon::Default {
        return;
    }
    ctx.set_cursor_icon(FALLBACK);
    let place = pointer_art::MODES + pointer as usize;
    pointer_art::request(ctx, place, Some(FALLBACK));
}

/// The mode pointers, in `ModePointer` order.
pub(super) fn art() -> [Art; COUNT] {
    ALL.map(|p| Art {
        parts: parts(p),
        size: SIZE,
        hot_spot: HOT_SPOT,
    })
}

/// The crosshair and `pointer`'s mark, or the tool pointer's wedges.
fn parts(pointer: ModePointer) -> Vec<Part> {
    if pointer == ModePointer::Tool {
        return wedges();
    }
    let c = HOT_SPOT;
    let [near, far] = ARM;
    let mut parts: Vec<Part> = [[0., -1.], [0., 1.], [-1., 0.], [1., 0.]]
        .into_iter()
        .map(|[x, y]: [f32; 2]| {
            Part::Line(
                [c + x * near, c + y * near],
                [c + x * far, c + y * far],
                ARM_WIDTH,
            )
        })
        .collect();
    let (m, r) = (MARK, MARK_REACH);
    match pointer {
        // A dot.
        ModePointer::Vertex => parts.push(Part::Dot([m, m], r)),
        // A slanted line.
        ModePointer::Edge => parts.push(Part::Line([m - r, m + r], [m + r, m - r], 2.)),
        // A filled square.
        ModePointer::Polygon => parts.extend(square([m - r, m - r], 2. * r)),
        // A checkered patch: two of its four squares filled.
        ModePointer::Material => {
            parts.extend(square([m - r, m - r], r));
            parts.extend(square([m, m], r));
        }
        ModePointer::Tool => {}
    }
    parts
}

/// The tool pointer: four slim wedges pointing out to the corners around an
/// open middle. On the diagonals, so it isn't taken for the pan pointer's
/// four arrowheads or the crosshair.
fn wedges() -> Vec<Part> {
    let diagonal = std::f32::consts::FRAC_1_SQRT_2;
    let [near, far] = WEDGE;
    [[-1., -1.], [1., -1.], [-1., 1.], [1., 1.]]
        .into_iter()
        .map(|[x, y]: [f32; 2]| {
            let (x, y) = (x * diagonal, y * diagonal);
            let at = |out: f32, across: f32| {
                [
                    HOT_SPOT + x * out - y * across,
                    HOT_SPOT + y * out + x * across,
                ]
            };
            Part::Triangle([
                at(near, WEDGE_HALF_WIDTH),
                at(near, -WEDGE_HALF_WIDTH),
                at(far, 0.),
            ])
        })
        .collect()
}

/// A filled square from its top left `corner`, `side` points wide.
fn square([x, y]: [f32; 2], side: f32) -> [Part; 2] {
    let (right, bottom) = (x + side, y + side);
    [
        Part::Triangle([[x, y], [right, y], [right, bottom]]),
        Part::Triangle([[x, y], [right, bottom], [x, bottom]]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pointers differ, share the crosshair, leave the spot being
    /// picked clear and aren't cut off, at every screen scale.
    #[test]
    fn each_mode_has_its_own_mark_beside_the_same_crosshair() {
        for scale in pointer_art::SCALES {
            let images = art().map(|a| a.image(scale));
            let (tool, modes) = images.split_last().unwrap();
            let hot = usize::from(tool.hotspot_x);
            let middle = (hot * usize::from(tool.width) + hot) * 4;
            assert_eq!(
                tool.rgba[middle + 3],
                0,
                "the tool pointer's middle is clear"
            );
            let side = usize::from(images[0].width);
            assert_eq!(side, (SIZE * scale).round() as usize);
            let hot = usize::from(images[0].hotspot_x);
            let at = |points: f32| (points * scale) as usize;
            let alpha = |im: &[u8], x: usize, y: usize| im[(y * side + x) * 4 + 3];
            for im in modes.iter().map(|i| &i.rgba) {
                assert_eq!(alpha(im, hot, hot), 0, "the middle is clear");
                let arm = at((ARM[0] + ARM[1]) / 2.);
                for [x, y] in [
                    [hot - arm, hot],
                    [hot + arm, hot],
                    [hot, hot - arm],
                    [hot, hot + arm],
                ] {
                    assert!(alpha(im, x, y) > 200, "an arm at {x},{y}");
                }
                assert!(alpha(im, at(MARK), at(MARK)) > 200, "a mark");
                for i in 0..side {
                    for [x, y] in [[i, 0], [0, i], [i, side - 1], [side - 1, i]] {
                        assert_eq!(alpha(im, x, y), 0, "clear at {x},{y}");
                    }
                }
            }
            for (i, a) in images.iter().enumerate() {
                for b in &images[i + 1..] {
                    assert_ne!(a.rgba, b.rgba);
                }
            }
        }
    }

    /// MPT-01, MPT-02: which modes have a pointer of their own.
    #[test]
    fn component_modes_and_materials_have_a_pointer_item_modes_none() {
        for (mode, materials, shown) in [
            (Mode::Vertex, false, Some(ModePointer::Vertex)),
            (Mode::Edge, false, Some(ModePointer::Edge)),
            (Mode::Polygon, false, Some(ModePointer::Polygon)),
            (Mode::Polygon, true, Some(ModePointer::Material)),
            (Mode::Item, false, None),
            (Mode::Center, false, None),
            (Mode::Pivot, false, None),
        ] {
            assert_eq!(pointer(mode, materials), shown, "{mode:?}");
        }
    }
}
