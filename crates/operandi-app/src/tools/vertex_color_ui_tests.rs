//! Vertex Color's panel (CLR-20..29): its rows and what greys them.
use crate::live_fields::LiveFields;
use crate::tool_form::{Bind, ToolFields};
use crate::*;
use operandi_core::color_maps::ColorKind;

/// A cube with a picked colour map, the tool live in `mode`.
fn live(kind: ColorKind, mode: Mode) -> Operandi {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::CubeShape::default().mesh().unwrap().into();
    a.run(Command::NewColorMap {
        name: "C".into(),
        kind,
        value: None,
    });
    a.run(Command::Mode(mode));
    a.activate(Tool::VertexColor);
    assert!(a.editor.session.live.is_some(), "{}", a.status);
    a
}

/// Whether each row can be used, in panel order.
fn usable(a: &Operandi) -> Vec<(String, bool)> {
    let p = LiveFields::params(a).unwrap();
    (LiveFields::form(a, &p).fields().iter())
        .filter(|f| f.row.key.starts_with("vertex_color"))
        .map(|f| (f.row.label.clone(), f.disabled_tip.is_none()))
        .collect()
}

fn expect(a: &Operandi, alpha: bool, use_alpha: bool, discontinuous: bool) {
    let rows = [
        ("Color", true),
        ("Alpha", alpha),
        ("Use Alpha", use_alpha),
        ("Discontinuous", discontinuous),
    ];
    assert_eq!(usable(a), rows.map(|(l, on)| (l.to_owned(), on)));
}

#[test]
fn rows_grey_by_map_kind_and_mode() {
    expect(&live(ColorKind::Rgb, Mode::Vertex), false, false, false);
    expect(&live(ColorKind::Rgb, Mode::Polygon), false, false, true);
    let mut a = live(ColorKind::Rgba, Mode::Vertex);
    expect(&a, false, true, false);
    let mut p = LiveFields::params(&a).unwrap();
    p.params.vertex_color.use_alpha = true;
    LiveFields::publish(&mut a, p).unwrap();
    expect(&a, true, true, false);
}

#[test]
fn the_colour_row_sets_the_tools_colour() {
    let mut a = live(ColorKind::Rgb, Mode::Vertex);
    let mut p = LiveFields::params(&a).unwrap();
    let form = LiveFields::form(&a, &p);
    let fields = form.fields();
    let field = fields.iter().find(|f| f.row.key == "vertex_color").unwrap();
    let Bind::Colour { get, set } = &field.bind else {
        panic!("Color is a colour");
    };
    set(&mut p, [0.25, 0.5, 1.]);
    assert_eq!(get(&p), [0.25, 0.5, 1.]);
    LiveFields::publish(&mut a, p).unwrap();
    let live = a.editor.session.live.as_ref().unwrap();
    assert_eq!(live.params.vertex_color.color, DVec3::new(0.25, 0.5, 1.));
}
