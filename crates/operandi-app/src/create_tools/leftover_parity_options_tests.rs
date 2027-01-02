//! Parity batch 6 rows in the app (leftovers-parity-2026-12-03): Text
//! Split and Output Type (LO-04), Cone and Ellipsoid Flip Plane (LO-02) and
//! Ellipsoid Hole Size (LO-03). Each row reaches the tool's values, and
//! Bezier output drops outline curves into the mesh.
use crate::cone_panel::ConeFields;
use crate::ellipsoid_panel::EllipsoidFields;
use crate::shape_panel::ShapeFields;
use crate::tool_form::{Bind, ToolFields};
use crate::*;

fn app(tool: &str) -> Operandi {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.execute(tool);
    a
}
/// Sets a row through its panel binding: a checkbox flips, a choice takes
/// `index`.
fn set_row<F: ToolFields>(a: &mut Operandi, key: &str, index: usize) {
    let mut p = F::params(a).unwrap();
    let form = F::form(a, &p);
    let field = form
        .fields()
        .into_iter()
        .find(|f| f.row.key == key)
        .unwrap_or_else(|| panic!("no row {key}"));
    match &field.bind {
        Bind::Check { get, set } => {
            let on = get(&p);
            set(&mut p, !on);
        }
        Bind::Choice { set, .. } => set(&mut p, index),
        _ => panic!("{key} is neither a checkbox nor a choice"),
    }
    F::publish(a, p).unwrap();
}
fn text_params(a: &Operandi) -> TextParameters {
    match &a.editor.session.shape.as_ref().unwrap().requested {
        ShapeParameters::Text(t) => t.clone(),
        other => panic!("not Text: {other:?}"),
    }
}

#[test]
fn text_font_picker_filters_fonts() {
    use crate::tests::{draw, key, pointer};

    fn text_positions(out: &egui::FullOutput, name: &str) -> Vec<Pos2> {
        fn collect(shape: &egui::Shape, name: &str, positions: &mut Vec<Pos2>) {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == name => {
                    positions.push(t.pos + t.galley.rect.center().to_vec2());
                }
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        collect(shape, name, positions);
                    }
                }
                _ => {}
            }
        }
        let mut positions = Vec::new();
        for shape in &out.shapes {
            collect(&shape.shape, name, &mut positions);
        }
        positions
    }

    let mut a = app("Text");
    let ctx = Context::default();
    theme::install(&ctx);
    let size = vec2(1440., 900.);
    let frame = |a: &mut Operandi, events| draw(a, &ctx, size, events);
    let click = |a: &mut Operandi, at| {
        frame(a, vec![Event::PointerMoved(at)]);
        frame(a, vec![pointer(at, true, Modifiers::NONE)]);
        frame(a, vec![pointer(at, false, Modifiers::NONE)]);
        frame(a, vec![])
    };
    frame(&mut a, vec![]);
    let out = frame(&mut a, vec![]);
    let font = text_positions(&out, "Ubuntu Light")[0];
    let other_filters = text_positions(&out, "Filter").len();
    let out = click(&mut a, font);
    let filters = text_positions(&out, "Filter");
    assert_eq!(filters.len(), other_filters + 1, "no font filter");
    assert!(!text_positions(&out, "Hack").is_empty());
    assert_eq!(text_positions(&out, "Ubuntu Light").len(), 2);

    // Clicking the search box must leave the list open for editing.
    click(&mut a, *filters.last().unwrap());
    let out = frame(&mut a, vec![Event::Text("hAcK".into())]);
    assert!(!text_positions(&out, "Hack").is_empty());
    assert_eq!(text_positions(&out, "Ubuntu Light").len(), 1);
    assert_eq!(text_params(&a).font, "Ubuntu Light");
    frame(&mut a, vec![key(Key::Enter)]);
    let out = frame(&mut a, vec![]);
    assert_eq!(text_params(&a).font, "Hack");

    // Reopening clears the prior search. An empty result cannot pick a font.
    let font = text_positions(&out, "Hack")[0];
    let out = click(&mut a, font);
    assert!(!text_positions(&out, "Ubuntu Light").is_empty());
    let out = frame(&mut a, vec![Event::Text("no-such-font-2174".into())]);
    assert!(!text_positions(&out, "No matches").is_empty());
    frame(&mut a, vec![key(Key::Enter)]);
    assert_eq!(text_params(&a).font, "Hack");
    frame(&mut a, vec![key(Key::Escape)]);
    frame(&mut a, vec![]);

    // Up moves from the selected built-in Hack font to Ubuntu Light.
    click(&mut a, font);
    frame(&mut a, vec![key(Key::ArrowUp)]);
    frame(&mut a, vec![key(Key::Enter)]);
    assert_eq!(text_params(&a).font, "Ubuntu Light");
}

#[test]
fn text_split_and_output_type_rows() {
    let mut a = app("Text");
    let p = text_params(&a);
    assert_eq!((p.split, p.output), (TextSplit::Line, TextOutput::Polygon));
    set_row::<ShapeFields>(&mut a, "txt-split", 2);
    assert_eq!(text_params(&a).split, TextSplit::Character);
    set_row::<ShapeFields>(&mut a, "txt-output", 1);
    assert_eq!(text_params(&a).output, TextOutput::Bezier);
    // Bezier output: "ab c" drops as five closed Bezier outlines.
    a.fields.insert("txt_text".into(), "ab c".into());
    assert!(a.confirm_fields(), "{}", a.status);
    a.run(Command::Drop);
    let m = &a.editor.scene.active().unwrap().mesh;
    assert_eq!(m.faces.len(), 5);
    assert!(m.attributes.representations.iter().all(|r| matches!(
        r,
        PolygonRepresentation::Polyline {
            closed: true,
            curve: CurveKind::Bezier
        }
    )));
}

#[test]
fn cone_flip_plane_row() {
    let mut a = app("Cone");
    assert!(!ConeFields::params(&a).unwrap().flip_plane);
    set_row::<ConeFields>(&mut a, "cone-flip-plane", 0);
    assert!(ConeFields::params(&a).unwrap().flip_plane);
}

#[test]
fn ellipsoid_flip_plane_and_hole_size_rows() {
    let mut a = app("Ellipsoid");
    a.sync_form::<EllipsoidFields>(true);
    assert_eq!(EllipsoidFields::params(&a).unwrap().hole_size, 2.);
    set_row::<EllipsoidFields>(&mut a, "ell-flip-plane", 0);
    a.fields.insert("ell_hole_size".into(), "4".into());
    assert!(a.confirm_fields(), "{}", a.status);
    let p = EllipsoidFields::params(&a).unwrap();
    assert!(p.flip_plane);
    assert_eq!(p.hole_size, 4.);
}

#[test]
fn cone_bulge_row_reshapes_the_preview_and_refuses_below_the_floor() {
    let mut a = app("Cone");
    a.sync_form::<ConeFields>(true);
    a.fields.insert("cone_bulge".into(), "0.5".into());
    assert!(a.confirm_fields(), "{}", a.status);
    assert_eq!(ConeFields::params(&a).unwrap().bulge, 0.5);
    a.fields.insert("cone_bulge".into(), "-3".into());
    assert!(!a.confirm_fields());
    assert!(a.field_errors.contains_key("cone_bulge"));
    assert_eq!(ConeFields::params(&a).unwrap().bulge, 0.5);
}

#[test]
fn text_quads_row_fills_the_letters_with_quads() {
    let mut a = app("Text");
    assert!(!text_params(&a).quads, "off to begin with");
    set_row::<ShapeFields>(&mut a, "txt-quads", 1);
    assert!(text_params(&a).quads);
    a.fields.insert("txt_text".into(), "Ro".into());
    assert!(a.confirm_fields(), "{}", a.status);
    a.run(Command::Drop);
    let m = &a.editor.scene.active().unwrap().mesh;
    assert!(!m.faces.is_empty());
    assert!(m.faces.iter().all(|f| f.vertices.len() == 4));
}
