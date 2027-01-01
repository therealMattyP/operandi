//! Painting speed pass (2026-11-27): strokes give exactly the pixels they
//! gave before the speed work (tiled images, placing by patch, dabs on
//! every core). Each case's whole image is hashed; the hashes were taken
//! on main at cec83b6e with this same file.
use glam::{DVec2, DVec3};
use operandi_core::paint::*;
use operandi_core::paint_stroke::*;
use operandi_core::*;
use operandi_paint::Format;

const VIEW: DVec2 = DVec2::new(400., 400.);

/// An editor with a sphere (Sub-D when `subd`) and a `resolution` colour
/// texture on it.
fn sphere(
    resolution: u32,
    subd: bool,
    format: operandi_paint::Format,
    float: bool,
) -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.dispatch(Command::InsertUnit {
        tool: Tool::Sphere,
        destination: UnitDestination::ExistingMesh,
    })
    .unwrap();
    if subd {
        e.dispatch(Command::ToggleSubdivision(
            operandi_core::subdivision::Toggle::Subdivision,
        ))
        .unwrap();
    }
    e.dispatch(Command::Paint(PaintEdit::AddTexture {
        kind: TextureKind::Color,
        image: NewImage {
            resolution,
            format,
            float,
            color: Some([0.2, 0.4, 0.6]),
            ..NewImage::default()
        },
        selected: None,
        item: None,
    }))
    .unwrap();
    let image = e.paint.last_image.unwrap();
    // A pattern, so Smudge, Blur, Sharpen and Clone have something to move.
    let px = std::sync::Arc::make_mut(e.scene.paint.buffers.get_mut(&image).unwrap());
    for i in 0..px.pixel_count() {
        let (x, y) = (i % resolution as usize, i / resolution as usize);
        let v = ((x / 7 + y / 5) % 4) as f32 / 3.;
        px.set(i, [v, 1. - v, (x % 11) as f32 / 10., 1.]);
    }
    (e, image)
}

/// FNV-1a over every pixel's normalised RGBA bits.
fn hash(px: &operandi_paint::PaintImage) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for i in 0..px.pixel_count() {
        for v in px.get(i) {
            for b in v.to_bits().to_le_bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    h
}

struct Case {
    name: &'static str,
    resolution: u32,
    subd: bool,
    format: operandi_paint::Format,
    float: bool,
    tool: PaintTool,
    size: f64,
    opacity: f64,
    density: f64,
    eye: DVec3,
}

fn case(name: &'static str, tool: PaintTool) -> Case {
    Case {
        name,
        resolution: 512,
        subd: false,
        format: operandi_paint::Format::Rgb,
        float: false,
        tool,
        size: 60.,
        opacity: 1.,
        density: 1.,
        eye: DVec3::new(0., 0., 4.),
    }
}

/// Two crossing drags (the second over the first) with `c`'s settings.
fn run(c: &Case) -> u64 {
    let (e, image) = sphere(c.resolution, c.subd, c.format, c.float);
    let mut settings = PaintSettings::default();
    settings.tip.size = c.size;
    // The starting tip before PBF-05, so the tools that change left alone
    // still give their old pixels.
    settings.tip.shape = operandi_core::brush_engine::TipShape::Smooth;
    settings.opacity = c.opacity;
    settings.density = c.density;
    // These numbers as the image stores them: an 8-bit one encodes FG.
    let fg = [1., 0.5, 0.25];
    settings.fg = PaintColor {
        color: if c.float {
            fg
        } else {
            fg.map(operandi_core::colour_math::srgb_to_linear)
        },
        ..settings.fg
    };
    let mut s = PaintStroke::begin(StrokeSetup {
        scene: &e.scene,
        item: e.scene.selection.item.unwrap(),
        image,
        pixels: e.scene.paint.buffers[&image].clone(),
        uv_map: None,
        view: PaintView::looking(c.eye, DVec3::ZERO, VIEW),
        tool: c.tool,
        settings,
        symmetry: Symmetry::default(),
        falloff: None,
        lasso: None,
    })
    .unwrap();
    if c.tool == PaintTool::Clone {
        s.clone_offset = Some(DVec2::new(-50., 20.));
    }
    let r = c.size;
    for k in 0..12 {
        s.dab(DVec2::new(110. + f64::from(k) * 6., 180.), r, None, 1.);
    }
    for k in 0..12 {
        s.dab(DVec2::new(150., 130. + f64::from(k) * 6.), r, None, 1.);
    }
    hash(s.pixels())
}

/// One test per case, so they run side by side (together they took a minute
/// on one core, 2026-12-27).
macro_rules! paints_the_same_pixels_as_before_the_speed_pass {
    ($($test:ident: $case:expr => $want:expr;)*) => {
        $(#[test]
        fn $test() {
            let case = $case;
            let got = run(&case);
            assert_eq!(got, $want, "{}: {got:#018x}", case.name);
        })*
    };
}

// Airbrush, Paintbrush and Eraser changed on purpose 2027-01-01: they build
// up, and mix light on an sRGB image (PBF-01..03). Smudge, Blur, Sharpen and
// Clone still give the pixels they always gave (PBF-08).
paints_the_same_pixels_as_before_the_speed_pass! {
    paintbrush: case("paintbrush", PaintTool::Paintbrush) => 0xe85f512ceccdc383;
    airbrush_soft: Case {
        opacity: 0.6,
        density: 0.3,
        ..case("airbrush soft", PaintTool::Airbrush)
    } => 0xa0555b997776dd3e;
    eraser_rgba: Case {
        format: Format::Rgba,
        ..case("eraser rgba", PaintTool::Eraser)
    } => 0xb1cf183d37823085;
    smudge: case("smudge", PaintTool::Smudge) => 0x61e26c7e48bec1c9;
    blur: case("blur", PaintTool::Blur) => 0x7e6f293662dc0b90;
    sharpen: case("sharpen", PaintTool::Sharpen) => 0x3766798527fde541;
    clone: case("clone", PaintTool::Clone) => 0x55c1e8c4300aed6f;
    eraser_rgb: case("eraser rgb", PaintTool::Eraser) => 0x02c3de7bf7e0b824;
    // Changed on purpose 2026-12-15: the Sub-D surface now smooths its UVs
    // (SUV-01), so the stroke lands on other pixels.
    airbrush_subd_angled: Case {
        subd: true,
        eye: DVec3::new(1.5, 1., 3.),
        ..case("airbrush subd angled", PaintTool::Airbrush)
    } => 0x2af959ce700516c6;
    paintbrush_float: Case {
        float: true,
        format: Format::Rgba,
        size: 25.,
        ..case("paintbrush float", PaintTool::Paintbrush)
    } => 0x7af4667aa5d905ec;
    airbrush_1024: Case {
        resolution: 1024,
        size: 40.,
        ..case("airbrush 1024", PaintTool::Airbrush)
    } => 0x7ed8f9f40e4b281d;
}
