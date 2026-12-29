use super::*;
use crate::form::Kind;

fn field<'a>(form: &'a Form, key: &str) -> &'a tf::Field<Parameters> {
    form.items
        .iter()
        .find_map(|item| match item {
            tf::Item::Field(field) if field.row.key == key => Some(field.as_ref()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn uv_project_form_shows_and_edits_uvt_330_defaults() {
    let mut app = Operandi::empty();
    app.run(Command::NewMesh);
    let mut params = Parameters::default();
    let mut form = Form::new();
    project_form(&app, &params, &mut form);

    let map = field(&form, "uvmap");
    match (&map.row.kind, &map.bind) {
        (Kind::Choice(names), tf::Bind::Choice { get, .. }) => {
            assert_eq!(names[get(&params)], "Texture");
        }
        _ => panic!("Expected a UV Map dropdown"),
    }

    for (key, label) in [("newmap", "Create New Map"), ("world", "World Space")] {
        let row = field(&form, key);
        assert_eq!(row.row.label, label);
        let tf::Bind::Check { get, set } = &row.bind else {
            panic!("Expected a checkbox for {label}");
        };
        assert!(get(&params));
        set(&mut params, false);
        assert!(!get(&params));
    }
    assert!(!params.uv_project.create_new_map);
    assert!(!params.uv_project.world_space);

    let gap = field(&form, "gaps");
    assert_eq!(gap.suffix, " %");
    let tf::Bind::Number { get, set } = &gap.bind else {
        panic!("Expected a number field for Relative Gap Size");
    };
    assert_eq!(get(&params), 20.);
    set(&mut params, 12.5).unwrap();
    assert_eq!(params.uv_project.atlas.relative_gap, 0.125);
}

#[test]
fn projection_uses_custom_texture_map() {
    let mut app = Operandi::empty();
    app.defaults_preferences.texture_map = "! Texture !".into();
    app.apply_user_defaults();
    app.run(Command::NewMesh);
    let params = Parameters::default();
    let mut form = Form::new();
    project_form(&app, &params, &mut form);
    let map = field(&form, "uvmap");
    let (Kind::Choice(names), tf::Bind::Choice { get, .. }) = (&map.row.kind, &map.bind) else {
        panic!("Expected a UV Map dropdown");
    };
    assert_eq!(names[get(&params)], "! Texture !");
    let mesh = &mut app.editor.scene.active_mut().unwrap().mesh;
    assert_eq!(operandi_core::uv_maps::ensure_map(mesh), "! Texture !");
    assert_eq!(params.uv_project.uv_map.as_deref(), Some("! Texture !"));
}
