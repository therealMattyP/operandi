//! The UV view's grid (#3152), from the measured rules UVG-01..33: where it
//! starts and ends, its three weights of line, the lighter 0-1 square, the
//! axes, the numbers along them and the tile numbers. Lines and numbers
//! keep their steps at every zoom (UVG-13).
use super::*;
use theme::viewport as palette;

/// Where the grid starts and ends, in U and in V (UVG-02, 03).
const START: f64 = -1.;
const END: f64 = 2.;
/// Lines per UV unit: the main lines every 0.1 and the subgrid, five to a
/// main cell (UVG-10).
const MAIN_PER_UNIT: i64 = 10;
const SUB_PER_UNIT: i64 = 50;
/// How strongly each weight of line covers the background, from the greys
/// measured on a background of 67: subgrid 58, main 48, tile borders 19
/// (UVG-12).
const SUB_STRENGTH: f32 = 0.13;
const MAIN_STRENGTH: f32 = 0.28;
const BORDER_STRENGTH: f32 = 0.72;
/// Lines closer than this many points would only be a dark blanket, and
/// thousands of them a slow one (UVG-14).
const LEAST_LINE_GAP: f64 = 2.;
/// The white laid over the 0-1 square (UVG-20).
const SQUARE_TINT: f32 = 0.05;
/// The axes outside the 0-1 square, against the same inside it (UVG-21).
const AXIS_OUTSIDE: f32 = 0.5;
/// Numbers per UV unit: one every 0.2 (UVG-30).
const NUMBERS_PER_UNIT: i64 = 5;
/// The room a number needs; where they stand closer, only every fifth shows.
const NUMBER_ROOM: f64 = 26.;
const NUMBER_STRENGTH: f32 = 0.55;
/// A tile's number: this far in from its lower left corner (UVG-32), in
/// tiles at least this wide.
const TILE_NUMBER_INSET: f32 = 15.;
const TILE_NUMBER_ROOM: f64 = 46.;
const TILE_NUMBER_STRENGTH: f32 = 0.8;
/// U tiles with a number: 1001 to 1010, then the next row (UVG-33).
const TILES_ACROSS: i64 = 10;
const TEXT_SIZE: f32 = 11.;

/// The part of the grid that is in view: its corners in UV.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Extent {
    lo: DVec2,
    hi: DVec2,
}

impl Extent {
    /// UVG-04, 05: with Fill Grid on, all of the view; else the grid's own
    /// reach. `None` when none of it is in view.
    fn shown(uv: &UvView, r: Rect) -> Option<Self> {
        let (lo, hi) = (uv.to_uv(r, r.left_bottom()), uv.to_uv(r, r.right_top()));
        let (lo, hi) = if uv.fill_grid {
            (lo, hi)
        } else {
            (
                lo.max(DVec2::splat(START)).min(DVec2::splat(END)),
                hi.min(DVec2::splat(END)).max(DVec2::splat(START)),
            )
        };
        (lo.x < hi.x && lo.y < hi.y).then_some(Self { lo, hi })
    }

    /// The whole multiples of 1 / `per_unit` from `lo` to `hi`, both ends
    /// included.
    fn steps(lo: f64, hi: f64, per_unit: i64) -> std::ops::RangeInclusive<i64> {
        // An end worked out from screen positions can miss by a rounding step.
        const SLACK: f64 = 1e-6;
        let n = per_unit as f64;
        (lo * n - SLACK).ceil() as i64..=(hi * n + SLACK).floor() as i64
    }
}

/// How many steps of 0.2 apart the numbers stand at `zoom`: every one where
/// there is room, else every fifth, and so on.
fn number_stride(zoom: f64) -> i64 {
    let mut stride = 1;
    while stride as f64 * zoom / (NUMBERS_PER_UNIT as f64) < NUMBER_ROOM && stride < 1 << 40 {
        stride *= NUMBERS_PER_UNIT;
    }
    stride
}

/// `k` steps of 0.2 as text: whole numbers without a decimal.
fn number_text(k: i64) -> String {
    if k % NUMBERS_PER_UNIT == 0 {
        (k / NUMBERS_PER_UNIT).to_string()
    } else {
        format!("{:.1}", k as f64 / NUMBERS_PER_UNIT as f64)
    }
}

impl Operandi {
    /// The UV view's backdrop: background, Checker, the paint image, grid,
    /// axes, numbers and tile numbers.
    pub(super) fn paint_uv_grid(&self, painter: &egui::Painter, r: Rect, uv: &UvView) {
        painter.rect_filled(r, 0., palette::background());
        let square = Rect::from_two_pos(uv.to_screen(r, DVec2::ZERO), uv.to_screen(r, DVec2::ONE));
        if uv.show_checker {
            self.paint_uv_checker(painter, r, uv);
        }
        // PNT-215: the paint target's image, flat behind the UV map.
        let image = self.uv_shows_image(uv);
        if image {
            self.paint_uv_backdrop(painter, square);
        }
        let extent = Extent::shown(uv, r);
        if let Some(extent) = extent {
            paint_lines(painter, r, uv, extent);
        }
        // UVG-20; a picture in the square keeps its own colours.
        if !image && !uv.show_checker {
            painter.rect_filled(square, 0., Color32::WHITE.gamma_multiply(SQUARE_TINT));
        }
        if let Some(extent) = extent {
            paint_axes(painter, r, uv, extent);
            paint_numbers(painter, r, uv, extent);
        }
        paint_tile_numbers(painter, r, uv);
    }
}

/// The subgrid, the main lines and the tile borders, each line once.
fn paint_lines(painter: &egui::Painter, r: Rect, uv: &UvView, extent: Extent) {
    let Extent { lo, hi } = extent;
    let weights = [
        (SUB_PER_UNIT, MAIN_PER_UNIT, SUB_STRENGTH),
        (MAIN_PER_UNIT, 1, MAIN_STRENGTH),
        (1, 0, BORDER_STRENGTH),
    ];
    for (per_unit, heavier, strength) in weights {
        if uv.zoom / (per_unit as f64) < LEAST_LINE_GAP {
            continue;
        }
        let stroke = Stroke::new(1.0_f32, palette::grid().gamma_multiply(strength));
        // Left to the heavier lines that run there.
        let taken = |k: i64| heavier > 0 && k % (per_unit / heavier) == 0;
        let line = |a: DVec2, b: DVec2| {
            painter.line_segment([uv.to_screen(r, a), uv.to_screen(r, b)], stroke);
        };
        for k in Extent::steps(lo.x, hi.x, per_unit).filter(|&k| !taken(k)) {
            let u = k as f64 / per_unit as f64;
            line(DVec2::new(u, lo.y), DVec2::new(u, hi.y));
        }
        for k in Extent::steps(lo.y, hi.y, per_unit).filter(|&k| !taken(k)) {
            let v = k as f64 / per_unit as f64;
            line(DVec2::new(lo.x, v), DVec2::new(hi.x, v));
        }
    }
}

/// UVG-21, 22: the U and V axes, each in its own colour (UV scheme), full
/// along the 0-1 square and half as strong on the rest of the grid, with
/// their names past their high ends.
fn paint_axes(painter: &egui::Painter, r: Rect, uv: &UvView, extent: Extent) {
    let colours = palette::uv_axes();
    let Extent { lo, hi } = extent;
    let axes = [
        (DVec2::X, lo.x, hi.x, lo.y..=hi.y, colours[0]),
        (DVec2::Y, lo.y, hi.y, lo.x..=hi.x, colours[1]),
    ];
    for (along, lo, hi, across, colour) in axes {
        if !across.contains(&0.) {
            continue;
        }
        let parts = [(lo, 0., AXIS_OUTSIDE), (0., 1., 1.), (1., hi, AXIS_OUTSIDE)];
        for (from, to, strength) in parts {
            let (from, to) = (f64::max(from, lo), f64::min(to, hi));
            if from < to {
                painter.line_segment(
                    [uv.to_screen(r, along * from), uv.to_screen(r, along * to)],
                    Stroke::new(1.5_f32, colour.gamma_multiply(strength)),
                );
            }
        }
    }
    if uv.fill_grid {
        return;
    }
    // Clear of the numbers there, which stand above U and right of V.
    let names = [
        (DVec2::X, vec2(3., 3.), Align2::LEFT_TOP, "+U"),
        (DVec2::Y, vec2(-3., -3.), Align2::RIGHT_BOTTOM, "+V"),
    ];
    for ((along, off, align, name), colour) in names.into_iter().zip(colours) {
        let at = uv.to_screen(r, along * END) + off;
        painter.text(at, align, name, FontId::proportional(TEXT_SIZE), colour);
    }
}

/// UVG-30: a number every 0.2, just above the U axis and just right of the
/// V axis.
fn paint_numbers(painter: &egui::Painter, r: Rect, uv: &UvView, extent: Extent) {
    let Extent { lo, hi } = extent;
    let colour = palette::label().gamma_multiply(NUMBER_STRENGTH);
    let stride = number_stride(uv.zoom);
    let number = |at: DVec2, k: i64| {
        painter.text(
            uv.to_screen(r, at) + vec2(3., -3.),
            Align2::LEFT_BOTTOM,
            number_text(k),
            FontId::proportional(TEXT_SIZE),
            colour,
        );
    };
    let shown =
        |lo: f64, hi: f64| Extent::steps(lo, hi, NUMBERS_PER_UNIT).filter(move |k| k % stride == 0);
    let value = |k: i64| k as f64 / NUMBERS_PER_UNIT as f64;
    if (lo.y..=hi.y).contains(&0.) {
        shown(lo.x, hi.x).for_each(|k| number(DVec2::new(value(k), 0.), k));
    }
    if (lo.x..=hi.x).contains(&0.) {
        // The axes share their 0.
        shown(lo.y, hi.y)
            .filter(|&k| k != 0)
            .for_each(|k| number(DVec2::new(0., value(k)), k));
    }
}

/// UVG-32, 33: each tile's number, small in its lower left corner. Tiles in
/// view beyond the grid keep theirs, for work on UDIM tiles.
fn paint_tile_numbers(painter: &egui::Painter, r: Rect, uv: &UvView) {
    if uv.zoom < TILE_NUMBER_ROOM {
        return;
    }
    let (lo, hi) = (uv.to_uv(r, r.left_bottom()), uv.to_uv(r, r.right_top()));
    let colour = palette::label().gamma_multiply(TILE_NUMBER_STRENGTH);
    for tv in (lo.y.floor().max(0.) as i64)..(hi.y.ceil().max(0.) as i64) {
        for tu in (lo.x.floor().max(0.) as i64)..(hi.x.ceil() as i64).min(TILES_ACROSS) {
            painter.text(
                uv.to_screen(r, DVec2::new(tu as f64, tv as f64))
                    + vec2(TILE_NUMBER_INSET, -TILE_NUMBER_INSET),
                Align2::LEFT_BOTTOM,
                (1001 + tu + TILES_ACROSS * tv).to_string(),
                FontId::proportional(TEXT_SIZE),
                colour,
            );
        }
    }
}

#[cfg(test)]
#[path = "uv_grid_tests.rs"]
mod tests;
