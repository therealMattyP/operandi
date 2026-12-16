//! Painting speed pass (2026-11-27): strokes give exactly the pixels they
//! gave before the speed work (tiled images, placing by patch, dabs on
//! every core). Each case's whole image is hashed; the hashes were taken
//! on main at cec83b6e with this same file.
use glam::{DVec2, DVec3};
use operandi_core::paint::*;
use operandi_core::paint_stroke::*;
use operandi_core::*;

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
    settings.opacity = c.opacity;
    settings.density = c.density;
    settings.fg = PaintColor {
        color: [1., 0.5, 0.25],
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

#[test]
fn strokes_paint_the_same_pixels_as_before_the_speed_pass() {
    use operandi_paint::Format;
    let cases = [
        case("paintbrush", PaintTool::Paintbrush),
        Case {
            opacity: 0.6,
            density: 0.3,
            ..case("airbrush soft", PaintTool::Airbrush)
        },
        Case {
            format: Format::Rgba,
            ..case("eraser rgba", PaintTool::Eraser)
        },
        case("smudge", PaintTool::Smudge),
        case("blur", PaintTool::Blur),
        case("sharpen", PaintTool::Sharpen),
        case("clone", PaintTool::Clone),
        case("eraser rgb", PaintTool::Eraser),
        Case {
            subd: true,
            eye: DVec3::new(1.5, 1., 3.),
            ..case("airbrush subd angled", PaintTool::Airbrush)
        },
        Case {
            float: true,
            format: Format::Rgba,
            size: 25.,
            ..case("paintbrush float", PaintTool::Paintbrush)
        },
        Case {
            resolution: 1024,
            size: 40.,
            ..case("airbrush 1024", PaintTool::Airbrush)
        },
    ];
    let want: [(&str, u64); 11] = [
        ("paintbrush", 0x76773f119cb9ca1a),
        ("airbrush soft", 0x5f302912375e1af0),
        ("eraser rgba", 0x4c57ef09837d2fa1),
        ("smudge", 0x61e26c7e48bec1c9),
        ("blur", 0x7e6f293662dc0b90),
        ("sharpen", 0x3766798527fde541),
        ("clone", 0x55c1e8c4300aed6f),
        ("eraser rgb", 0x3a535428f74c9e3f),
        // Changed on purpose 2026-12-15: the Sub-D surface now smooths its
        // UVs (SUV-01), so the stroke lands on other pixels.
        ("airbrush subd angled", 0x0af830c4c096cf5b),
        ("paintbrush float", 0x5b4d423c8b00c9f4),
        ("airbrush 1024", 0xab3e1e000de82edd),
    ];
    let got: Vec<(&str, u64)> = cases.iter().map(|c| (c.name, run(c))).collect();
    for (name, h) in &got {
        println!("        (\"{name}\", {h:#018x}),");
    }
    assert_eq!(got, want);
}
