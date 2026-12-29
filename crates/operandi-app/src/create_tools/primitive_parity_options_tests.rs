//! Parity batch 4 primitive rows in the app (spec transform-parity-2026-12-03
//! PR-01..PR-06): the Cube, Sphere and Cylinder panels' Distortion
//! Compensation, Gaps, Flip Plane, Patch and Bulge rows, and the Torus and
//! Capsule Min/Max rows. Typing a value reaches the live preview.
use crate::shape_panel::ShapeFields;
use crate::tool_form::{Bind, Item, ToolFields};
use crate::*;

fn live(tool: Tool) -> Operandi {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.activate(tool);
    let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
    if tool != Tool::Box {
        p.radial = Some(operandi_core::RadialParameters {
            radius: DVec3::new(0.5, 0.75, 0.5),
            sides: 16,
            segments: 1,
        });
    }
    a.run(Command::Preview(p));
    a.sync_form::<crate::primitive_panel::PrimitiveFields>(true);
    a
}
fn enter(a: &mut Operandi, key: &str, text: &str) {
    a.fields.insert(key.into(), text.into());
    assert!(a.confirm_fields(), "{key} = {text}: {}", a.status);
}
/// Ticks or unticks a checkbox through its panel binding.
fn toggle(a: &mut Operandi, key: &str) {
    use crate::primitive_panel::PrimitiveFields;
    let mut p = PrimitiveFields::params(a).unwrap();
    let form = PrimitiveFields::form(a, &p);
    let field = form
        .fields()
        .into_iter()
        .find(|f| f.row.key == key)
        .unwrap();
    let Bind::Check { get, set } = &field.bind else {
        panic!("{key} is a checkbox");
    };
    let on = get(&p);
    set(&mut p, !on);
    PrimitiveFields::publish(a, p).unwrap();
}
fn params(a: &Operandi) -> Parameters {
    a.editor.session.live.as_ref().unwrap().params.clone()
}
/// Each named row's greyed reason (None = usable).
fn greyed(a: &Operandi, labels: &[&str]) -> Vec<Option<String>> {
    let p = crate::primitive_panel::PrimitiveFields::params(a).unwrap();
    let form = crate::primitive_panel::PrimitiveFields::form(a, &p);
    labels
        .iter()
        .map(|label| {
            form.items
                .iter()
                .find_map(|item| match item {
                    Item::Field(f) if f.row.label == *label => Some(f.disabled_tip.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no {label} row"))
        })
        .collect()
}

#[test]
fn cube_rows_set_gaps_compensation_patch_and_flip_plane() {
    let mut a = live(Tool::Box);
    enter(&mut a, "uv_gaps", "10");
    assert_eq!(params(&a).primitive_common.uv_gaps, 10.);
    for key in ["uv_compensation", "cube_patch", "flip_plane"] {
        toggle(&mut a, key);
    }
    let p = params(&a);
    assert!(p.primitive_common.uv_compensation && p.cube_patch && p.primitive_common.flip_plane);
    // A refused Gaps keeps the old value.
    a.fields.insert("uv_gaps".into(), "70".into());
    assert!(!a.confirm_fields());
    assert_eq!(params(&a).primitive_common.uv_gaps, 10.);
}

#[test]
fn uv_rows_grey_while_make_uvs_is_off() {
    let mut a = live(Tool::Sphere);
    let rows = ["Distortion Compensation", "Gaps"];
    assert_eq!(greyed(&a, &rows), vec![None, None]);
    let mut p = params(&a);
    p.make_uvs = false;
    a.run(Command::Preview(p));
    let reasons = greyed(&a, &rows);
    assert!(
        reasons
            .iter()
            .all(|r| r.as_deref() == Some("Turn Make UVs on first"))
    );
    assert_eq!(greyed(&a, &["Flip Plane"]), vec![None]);
}

#[test]
fn cylinder_bulge_row_reshapes_the_preview() {
    let mut a = live(Tool::Cylinder);
    let before = a.editor.scene.active().unwrap().mesh.vertices.clone();
    enter(&mut a, "cylinder_bulge", "1");
    assert_eq!(params(&a).cylinder_bulge, 1.);
    let after = &a.editor.scene.active().unwrap().mesh.vertices;
    assert_ne!(&before, after);
    a.fields.insert("cylinder_bulge".into(), "-3".into());
    assert!(!a.confirm_fields(), "Bulge below the floor is refused");
}

#[test]
fn torus_and_capsule_min_max_rows_move_position_and_size() {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.execute("Torus");
    a.sync_form::<ShapeFields>(true);
    enter(&mut a, "tor_min0", "-1 m");
    enter(&mut a, "tor_max0", "2 m");
    let Some(ShapeParameters::Torus(t)) =
        a.editor.session.shape.as_ref().map(|s| s.requested.clone())
    else {
        panic!("Torus is live");
    };
    assert!((t.position.x - 0.5).abs() < 1e-9 && (t.radius().x - 1.5).abs() < 1e-9);
    enter(&mut a, "tor_uv_gaps", "5");

    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.execute("Capsule");
    a.sync_form::<ShapeFields>(true);
    enter(&mut a, "cap_min1", "-2 m");
    enter(&mut a, "cap_max1", "1 m");
    let Some(ShapeParameters::Capsule(c)) =
        a.editor.session.shape.as_ref().map(|s| s.requested.clone())
    else {
        panic!("Capsule is live");
    };
    assert!((c.position.y + 0.5).abs() < 1e-9 && (c.radius.y - 1.5).abs() < 1e-9);
    a.fields.insert("cap_max1".into(), "-5 m".into());
    assert!(!a.confirm_fields(), "Max below Min is refused");
}

/// CH-03: with Radius 0 there's no rounding to shape, so Radius Segments,
/// Sharp and Bulge are greyed; a Radius wakes them. A script may still set
/// Radius Segments and Sharp first.
#[test]
fn cube_rounding_rows_wait_for_a_radius() {
    const ROWS: [&str; 3] = ["Radius Segments", "Sharp", "Bulge"];
    let mut a = live(Tool::Box);
    assert!(greyed(&a, &ROWS).iter().all(Option::is_some));
    a.execute("tool.attr prim.cube radius_segments 5");
    assert_eq!(params(&a).cube_rounding.segments, 5, "{}", a.status);
    enter(&mut a, "cube_radius", "0.1");
    assert!(greyed(&a, &ROWS).iter().all(Option::is_none));
    assert_eq!(params(&a).cube_rounding.segments, 5);
}
