//! How paint strokes build up, against the measured numbers (PBF-01..07):
//! white on black, 8-bit sRGB values in the middle of the stroke, with
//! Interpolation Step 5 % and the starting tip at Size 10.
use glam::DVec2;
use operandi_core::brush_engine::{Tip, TipKind};
use operandi_core::paint_stroke::*;
use operandi_core::paint_tips::{ImageTip, TipExtra};
use operandi_paint::{Depth, Format, Layout, PaintImage};
use std::sync::Arc;

const SIDE: u32 = 128;
const SIZE: f64 = 10.;
/// The pixel the stroke passes over, in the middle of the image.
const MIDDLE: u32 = SIDE / 2;

fn image(rgb: [f32; 3]) -> PaintImage {
    let layout = Layout {
        width: SIDE,
        height: SIDE,
        format: Format::Rgba,
        depth: Depth::U8,
    };
    PaintImage::filled(layout, Some(rgb)).unwrap()
}

/// A stroke on `pixels` in a UV view showing one image pixel per point.
fn stroke_on(pixels: PaintImage, tool: PaintTool, settings: PaintSettings) -> PaintStroke {
    stroke_storing(true, pixels, tool, settings)
}

/// The same, on an image of colours (`srgb`) or of plain numbers.
fn stroke_storing(
    srgb: bool,
    pixels: PaintImage,
    tool: PaintTool,
    settings: PaintSettings,
) -> PaintStroke {
    PaintStroke::begin_uv(UvStrokeSetup {
        image: 1,
        srgb,
        pixels: Arc::new(pixels),
        uv: UvScreen {
            screen_center: DVec2::splat(f64::from(SIDE) / 2.),
            uv_center: DVec2::splat(0.5),
            zoom: f64::from(SIDE),
            size: DVec2::splat(f64::from(SIDE)),
        },
        tool,
        settings,
    })
    .unwrap()
}

fn settings(density: f64, opacity: f64) -> PaintSettings {
    let mut s = PaintSettings {
        density,
        opacity,
        ..PaintSettings::default()
    };
    s.tip.size = SIZE;
    s
}

/// The screen point at pixel (x, y)'s centre.
fn at(x: u32, y: u32) -> DVec2 {
    DVec2::new(f64::from(x) + 0.5, f64::from(y) + 0.5)
}

fn red(s: &PaintStroke, x: u32, y: u32) -> i32 {
    (s.pixels().get((y * SIDE + x) as usize)[0] * 255.).round() as i32
}

fn click(tool: PaintTool, s: PaintSettings) -> i32 {
    let mut stroke = stroke_on(image([0.; 3]), tool, s);
    stroke.dab(at(MIDDLE, MIDDLE), SIZE, None, 1.);
    red(&stroke, MIDDLE, MIDDLE)
}

/// One straight pass across the middle, its dabs `dab_gap` apart.
fn pass(tool: PaintTool, s: PaintSettings) -> i32 {
    let mut stroke = stroke_on(image([0.; 3]), tool, s);
    let gap = s.dab_gap(tool, SIZE, 1.);
    let mut x = f64::from(MIDDLE) + 0.5 - 30.;
    while x < f64::from(MIDDLE) + 30. {
        stroke.dab(DVec2::new(x, f64::from(MIDDLE) + 0.5), SIZE, None, 1.);
        x += gap;
    }
    red(&stroke, MIDDLE, MIDDLE)
}

#[test]
fn clicks_and_passes_give_the_measured_numbers() {
    use PaintTool::{Airbrush, Paintbrush};
    for (tool, density, opacity, one_click, one_pass) in [
        (Airbrush, 1., 1., 127, 240),
        (Airbrush, 0.5, 1., 92, 213),
        (Airbrush, 0.25, 1., 66, 175),
        (Airbrush, 1., 0.5, 93, 180),
        (Paintbrush, 1., 1., 255, 255),
        (Paintbrush, 0.5, 1., 187, 255),
        (Paintbrush, 0.25, 1., 136, 248),
        (Paintbrush, 1., 0.5, 187, 188),
    ] {
        let s = settings(density, opacity);
        let (c, p) = (click(tool, s), pass(tool, s));
        let name = format!("{tool:?} Density {density} Opacity {opacity}");
        assert!((c - one_click).abs() <= 2, "{name}: click {c}");
        assert!((p - one_pass).abs() <= 6, "{name}: pass {p}");
    }
}

#[test]
fn opacity_caps_a_stroke_however_often_it_crosses_a_spot() {
    let mut s = stroke_on(image([0.; 3]), PaintTool::Paintbrush, settings(1., 0.5));
    for _ in 0..50 {
        s.dab(at(MIDDLE, MIDDLE), SIZE, None, 1.);
    }
    assert!((red(&s, MIDDLE, MIDDLE) - 188).abs() <= 1);
}

#[test]
fn an_image_of_plain_numbers_mixes_the_numbers() {
    // A mask at half Opacity stores half, not half of white's light.
    let black = image([0.; 3]);
    let mut s = stroke_storing(false, black, PaintTool::Paintbrush, settings(1., 0.5));
    s.dab(at(MIDDLE, MIDDLE), SIZE, None, 1.);
    assert!((red(&s, MIDDLE, MIDDLE) - 128).abs() <= 1);

    // And a half swatch is a half mask.
    let mut half = settings(1., 1.);
    half.fg.color = [0.5; 3];
    let mut s = stroke_storing(false, image([0.; 3]), PaintTool::Fill, half);
    s.fill(0);
    assert!((red(&s, 5, 5) - 128).abs() <= 1);
    assert!((s.swatch_color(0)[0] - 0.5).abs() < 0.01);
}

#[test]
fn painting_brushes_space_dabs_by_the_tips_width_and_the_others_as_before() {
    let s = PaintSettings {
        step: 1.,
        ..PaintSettings::default()
    };
    for tool in [
        PaintTool::Airbrush,
        PaintTool::Paintbrush,
        PaintTool::Eraser,
    ] {
        assert_eq!(s.dab_gap(tool, 10., 1.), 20.);
    }
    for tool in [
        PaintTool::Line,
        PaintTool::Clone,
        PaintTool::Smudge,
        PaintTool::Blur,
        PaintTool::Sharpen,
    ] {
        assert_eq!(s.dab_gap(tool, 10., 1.), 10.);
    }
}

#[test]
fn the_starting_tip_has_the_measured_profile() {
    let measured = [
        1.0, 0.991, 0.973, 0.939, 0.896, 0.831, 0.738, 0.638, 0.521, 0.397, 0.292, 0.202, 0.125,
        0.070, 0.036, 0.012, 0.,
    ];
    for (k, want) in measured.into_iter().enumerate() {
        let t = k as f64 * 0.06;
        let got = default_tip().paint_weight(t);
        assert!((got - want).abs() <= 0.02, "at {t}: {got}, measured {want}");
    }
}

#[test]
fn the_hard_tip_fades_straight_from_its_core_and_sculpting_keeps_its_own() {
    let tip = Tip {
        kind: TipKind::Hard,
        ..Tip::default()
    };
    for (t, want) in [
        (0., 1.),
        (0.6, 1.),
        (0.7, 0.75),
        (0.8, 0.5),
        (1., 0.),
        (1.1, 0.),
    ] {
        assert!((tip.paint_weight(t) - want).abs() < 1e-9, "at {t}");
    }
    assert_eq!(tip.weight(0.8), 1., "the sculpt brushes' Hard tip (PBF-Q4)");
    // No border: full to the rim. Half or more: a cone, never below 0.
    let soft = |soft_border| Tip { soft_border, ..tip };
    assert_eq!(soft(0.).paint_weight(1.), 1.);
    assert!((soft(0.5).paint_weight(0.5) - 0.5).abs() < 1e-9);
    assert_eq!(soft(1.).paint_weight(0.5), soft(0.5).paint_weight(0.5));
}

#[test]
fn fill_goes_round_corners_but_not_through_diagonals() {
    // A white ring of wall with black inside and out, and one black pixel
    // that touches the inside only at a corner.
    let mut px = image([0.; 3]);
    let mut set = |x: u32, y: u32, v: f32| px.set((y * SIDE + x) as usize, [v, v, v, 1.]);
    for k in 20..=60 {
        for (x, y) in [(k, 20), (k, 60), (20, k), (60, k)] {
            set(x, y, 1.);
        }
    }
    // A spur inside, so the fill has to turn round it.
    for y in 21..55 {
        set(40, y, 1.);
    }
    set(20, 20, 0.);
    let mut s = settings(1., 1.);
    s.fg.color = [1., 0., 0.];
    let mut fill = stroke_on(px, PaintTool::Fill, s);
    fill.fill(25 * SIDE + 25);
    assert_eq!(red(&fill, 25, 25), 255, "the clicked side");
    assert_eq!(red(&fill, 59, 21), 255, "round the spur");
    assert_eq!(red(&fill, 20, 20), 0, "touching only at a corner");
    assert_eq!(red(&fill, 5, 5), 0, "outside the wall");
    let filled = (0..fill.pixels().pixel_count())
        .filter(|&i| fill.pixels().get(i)[..3] == [1., 0., 0.])
        .count();
    assert_eq!(filled, 39 * 39 - 34);
}

/// A picture tip, red in its middle and blue at its edge.
fn target() -> TipExtra {
    let mut px = image([0., 0., 1.]);
    for y in 32..96 {
        for x in 32..96 {
            px.set((y * SIDE + x) as usize, [1., 0., 0., 1.]);
        }
    }
    TipExtra::Image {
        px: Arc::new(px),
        tip: ImageTip {
            use_as_mask: false,
            soft_border: 1.,
            ..ImageTip::default()
        },
    }
}

#[test]
fn a_coloured_tip_keeps_its_strongest_dabs_colour_as_it_builds_up() {
    for tool in [PaintTool::Airbrush, PaintTool::Paintbrush] {
        let mut s = stroke_on(image([0.; 3]), tool, settings(1., 1.));
        s.extra = target();
        for k in 0..41 {
            s.dab(at(MIDDLE - 20 + k, MIDDLE), SIZE, None, 1.);
        }
        let c = s.pixels().get((MIDDLE * SIDE + MIDDLE) as usize);
        assert!(
            c[0] > 0.9 && c[2] < 0.1,
            "{tool:?}: the middle's red, {c:?}"
        );
    }
}

#[test]
fn a_placed_picture_is_full_strength_with_the_airbrush() {
    let mut s = stroke_on(image([0.; 3]), PaintTool::Airbrush, settings(1., 1.));
    s.extra = target();
    s.place_picture(at(MIDDLE, MIDDLE), SIZE, 0.);
    assert!(red(&s, MIDDLE, MIDDLE) > 240);
}

/// A mid-tone swatch's colour, and the 8-bit sRGB values it shows.
const SWATCH: [f64; 3] = [0.5, 0.2, 0.05];
const SHOWN: [i32; 3] = [188, 124, 63];

fn rgb_at(s: &PaintStroke, x: u32, y: u32) -> [i32; 3] {
    let c = s.pixels().get((y * SIDE + x) as usize);
    std::array::from_fn(|k| (c[k] * 255.).round() as i32)
}

fn mid_tone() -> PaintSettings {
    let mut s = settings(1., 1.);
    s.fg.color = SWATCH;
    s
}

#[test]
fn every_colour_tool_lays_the_colour_its_swatch_shows() {
    for tool in [PaintTool::Airbrush, PaintTool::Paintbrush, PaintTool::Line] {
        let mut s = stroke_on(image([0.; 3]), tool, mid_tone());
        for _ in 0..60 {
            s.dab(at(MIDDLE, MIDDLE), SIZE, None, 1.);
        }
        let got = rgb_at(&s, MIDDLE, MIDDLE);
        let near = got.iter().zip(SHOWN).all(|(a, b)| (a - b).abs() <= 1);
        assert!(near, "{tool:?} {got:?}");
    }

    let mut s = stroke_on(image([0.; 3]), PaintTool::Fill, mid_tone());
    s.fill(0);
    assert_eq!(rgb_at(&s, 5, 5), SHOWN);

    // The gradient's two ends, FG then BG.
    let mut set = settings(1., 1.);
    set.bg.color = SWATCH;
    let mut s = stroke_on(image([0.; 3]), PaintTool::LinearGradient, set);
    s.gradient(DVec2::new(0.25, 0.5), DVec2::new(0.75, 0.5), false);
    assert_eq!(rgb_at(&s, 2, MIDDLE), [255; 3]);
    assert_eq!(rgb_at(&s, SIDE - 2, MIDDLE), SHOWN);
}

#[test]
fn value_brightens_the_swatchs_light() {
    let mut set = settings(1., 1.);
    (set.fg.color, set.fg.value) = ([0.25, 0.1, 0.025], 2.);
    let mut s = stroke_on(image([0.; 3]), PaintTool::Fill, set);
    s.fill(0);
    assert_eq!(rgb_at(&s, 5, 5), SHOWN);
}

#[test]
fn a_picked_colour_paints_back_every_stored_value() {
    for v in 0..=255u8 {
        let stored = f32::from(v) / 255.;
        let mut s = settings(1., 1.);
        s.fg.color = stroke_on(image([stored; 3]), PaintTool::Fill, s).swatch_color(0);
        let mut fill = stroke_on(image([0.; 3]), PaintTool::Fill, s);
        fill.fill(0);
        assert_eq!(red(&fill, 5, 5), i32::from(v));
    }
}
