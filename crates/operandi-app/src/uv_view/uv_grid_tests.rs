//! The UV view's grid, read off the shapes it paints.
use super::*;

const VIEW: Rect = Rect {
    min: Pos2::ZERO,
    max: pos2(1400., 1400.),
};

fn view() -> UvView {
    UvView::default()
}

/// Each line (its ends in UV) with its stroke, and each text with the UV
/// point it was hung on.
struct Painted {
    lines: Vec<(DVec2, DVec2, Stroke)>,
    texts: Vec<(String, Pos2)>,
}

fn painted(uv: &UvView) -> Painted {
    let app = Operandi::empty();
    let ctx = egui::Context::default();
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        let _scheme = palette::use_scheme(palette::ViewScheme::Uv);
        let painter = ctx.layer_painter(egui::LayerId::background());
        app.paint_uv_grid(&painter.with_clip_rect(VIEW), VIEW, uv);
    });
    let mut all = Painted {
        lines: Vec::new(),
        texts: Vec::new(),
    };
    for shape in out.shapes {
        match shape.shape {
            egui::Shape::LineSegment { points, stroke } => {
                let [a, b] = points.map(|p| uv.to_uv(VIEW, p));
                all.lines.push((a, b, stroke));
            }
            egui::Shape::Text(t) => all.texts.push((t.galley.text().to_owned(), t.pos)),
            _ => {}
        }
    }
    all
}

impl Painted {
    /// The grid's upright lines at U = `u` (the axes are thicker).
    fn upright(&self, u: f64) -> Vec<&(DVec2, DVec2, Stroke)> {
        let at = |x: f64| (x - u).abs() < 1e-4;
        self.lines
            .iter()
            .filter(|(a, b, s)| at(a.x) && at(b.x) && s.width == 1.)
            .collect()
    }
    fn reach(&self) -> (DVec2, DVec2) {
        let ends = self.lines.iter().flat_map(|(a, b, _)| [*a, *b]);
        ends.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        })
    }
    fn says(&self, text: &str) -> usize {
        self.texts.iter().filter(|(t, _)| t == text).count()
    }
}

fn near(a: DVec2, b: DVec2) -> bool {
    (a - b).abs().max_element() < 1e-4
}

/// UVG-02, 03, 22: lines and axes run from -1 to 2 and stop there.
#[test]
fn the_grid_runs_from_minus_one_to_two() {
    let p = painted(&view());
    let (lo, hi) = p.reach();
    assert!(near(lo, DVec2::splat(-1.)), "{lo}");
    assert!(near(hi, DVec2::splat(2.)), "{hi}");
    for u in [-1., -0.3, 0.5, 1.9, 2.] {
        assert_eq!(p.upright(u).len(), 1, "one line at {u}");
    }
}

/// UVG-10..12: each line once, whole numbers darkest, then every 0.1, then
/// the subgrid, the same outside the square as in it.
#[test]
fn lines_come_in_three_weights_alike_in_every_tile() {
    let p = painted(&view());
    let strength = |u: f64| match p.upright(u).as_slice() {
        [(_, _, s)] => s.color.a(),
        other => panic!("{} lines at {u}", other.len()),
    };
    assert!(strength(1.) > strength(0.1) && strength(0.1) > strength(0.02));
    for (inside, outside) in [(0.1, -0.9), (0.02, 1.02), (1., 2.)] {
        assert_eq!(strength(inside), strength(outside));
    }
}

/// UVG-30: a number every 0.2 on both axes, negative ones too; the axes
/// share one 0.
#[test]
fn numbers_run_along_the_whole_grid() {
    let p = painted(&view());
    for text in ["-1", "-0.8", "0.2", "1", "1.8", "2"] {
        assert_eq!(p.says(text), 2, "{text}");
    }
    assert_eq!(p.says("0"), 1);
    assert_eq!(p.says("0.5") + p.says("2.2"), 0);
}

/// UVG-32, 33: small, at the tile's lower left; none left of or below 0.
#[test]
fn tile_numbers_sit_in_the_lower_left_corner() {
    let uv = view();
    let p = painted(&uv);
    let corner = uv.to_screen(VIEW, DVec2::new(1., 0.));
    let (_, at) = p.texts.iter().find(|(t, _)| t == "1002").unwrap();
    assert!((at.x - corner.x - 15.).abs() < 1.5, "{at:?} {corner:?}");
    assert!(at.y < corner.y - 15. && at.y > corner.y - 35.);
    assert_eq!([p.says("1001"), p.says("1011"), p.says("1000")], [1, 1, 0]);
}

/// UVG-33: the row ends at U tile 9 (1010); 1011 is the next row's first.
#[test]
fn tile_numbers_end_with_the_tenth_tile() {
    let uv = UvView {
        center: DVec2::new(10., 0.5),
        ..view()
    };
    let p = painted(&uv);
    assert_eq!([p.says("1010"), p.says("1011")], [1, 0]);
}

/// UVG-04, 05: Fill Grid covers the view to every edge, wherever it is, and
/// turning it off brings -1 to 2 back.
#[test]
fn fill_grid_follows_the_view_to_its_edges() {
    let mut uv = UvView {
        center: DVec2::new(-7.3, 12.4),
        fill_grid: true,
        ..view()
    };
    let (lo, hi) = painted(&uv).reach();
    let (left, right) = (
        uv.to_uv(VIEW, VIEW.left_bottom()),
        uv.to_uv(VIEW, VIEW.right_top()),
    );
    assert!(near(lo, left) && near(hi, right), "{lo} {hi}");
    uv.fill_grid = false;
    assert!(painted(&uv).lines.is_empty(), "the grid is out of view");
}

/// Zoomed far out the view stays quick to draw and its numbers readable.
#[test]
fn a_far_zoom_draws_a_bounded_grid() {
    let uv = UvView {
        zoom: 0.01,
        fill_grid: true,
        ..view()
    };
    let p = painted(&uv);
    assert!(p.lines.len() < 2000, "{} lines", p.lines.len());
    assert!(p.texts.len() < 200, "{} numbers", p.texts.len());
    assert_eq!(number_stride(300.), 1);
    assert_eq!(number_stride(50.), 5, "whole numbers only");
}
