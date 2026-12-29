//! Port type icons (NG-110, NG-111; Sylvain's sheet, 2026-12-21).
use super::*;
use eframe::egui::{Context, LayerId, Shape, pos2};

/// The shapes icon `g` draws at 100% (16 points), `faded` or not.
fn drawn(g: PortGlyph, faded: bool) -> Vec<Shape> {
    let ctx = Context::default();
    let mut shapes = Vec::new();
    let _ = ctx.run(Default::default(), |ctx| {
        let painter = Painter::new(ctx.clone(), LayerId::background(), Rect::EVERYTHING);
        paint_port_icon(&painter, pos2(8., 8.), 16., g, faded);
        shapes = ctx.graphics_mut(|l| {
            l.drain(Default::default(), &Default::default())
                .into_iter()
                .map(|c| c.shape)
                .collect()
        });
    });
    shapes
}

#[test]
fn ng110_every_type_has_its_icon() {
    let cases = [
        (PortType::Number, PortGlyph::Number),
        (PortType::Integer, PortGlyph::IntBool),
        (PortType::Boolean, PortGlyph::IntBool),
        (PortType::Vector2, PortGlyph::Vector(2)),
        (PortType::Vector3, PortGlyph::Vector(3)),
        (PortType::Vector4, PortGlyph::Vector(4)),
        (PortType::Color3, PortGlyph::Color { alpha: false }),
        (PortType::Color4, PortGlyph::Color { alpha: true }),
        (PortType::Matrix, PortGlyph::Matrix),
        (PortType::Text, PortGlyph::Text),
        (PortType::Shader, PortGlyph::Shader),
        (PortType::Mesh, PortGlyph::Mesh),
        (PortType::Selection, PortGlyph::Selection),
        (PortType::Falloff, PortGlyph::Falloff),
        (PortType::Curve, PortGlyph::Curve),
        (PortType::Tool, PortGlyph::Tool),
        (PortType::Kit("thing".into()), PortGlyph::Kit),
    ];
    for (ty, g) in cases {
        assert_eq!(glyph_for(&ty), g, "{ty:?}");
    }
}

#[test]
fn ng110_values_are_orange_and_meshes_blue() {
    assert_eq!(card_colour(&PortType::Number), ORANGE);
    assert_eq!(card_colour(&PortType::Matrix), ORANGE);
    assert_eq!(card_colour(&PortType::Falloff), ORANGE);
    assert_eq!(card_colour(&PortType::Mesh), BLUE);
    assert_eq!(card_colour(&PortType::Selection), BLUE);
}

#[test]
fn ng110_float_and_int_sit_on_a_disc_the_others_on_a_rounded_square() {
    let first = |g| drawn(g, false).into_iter().next().expect("a background");
    assert!(matches!(first(PortGlyph::Number), Shape::Circle(c) if c.fill == BACK));
    assert!(matches!(first(PortGlyph::IntBool), Shape::Circle(c) if c.fill == BACK));
    for g in [
        PortGlyph::Mesh,
        PortGlyph::Vector(3),
        PortGlyph::Matrix,
        PortGlyph::Kit,
    ] {
        assert!(
            matches!(first(g), Shape::Rect(r) if r.fill == BACK),
            "{g:?}"
        );
    }
}

#[test]
fn ng111_an_unwired_port_fades_its_drawing_but_not_its_background() {
    let full = drawn(PortGlyph::Number, false);
    let faded = drawn(PortGlyph::Number, true);
    let fill = |s: &Shape| match s {
        Shape::Circle(c) => c.fill,
        _ => Color32::TRANSPARENT,
    };
    assert_eq!(fill(&full[0]), BACK);
    assert_eq!(fill(&faded[0]), BACK, "the background stays opaque");
    assert_eq!(fill(&full[1]), ORANGE);
    assert_eq!(fill(&faded[1]), ORANGE.gamma_multiply(FADED));
}
