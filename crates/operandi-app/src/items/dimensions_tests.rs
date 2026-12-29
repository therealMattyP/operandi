//! Dimensions stays on beside the other tools (#2117, DMN-01).
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(1440., 1000.);

/// A 1 × 1 × 1 m cube, selected as polygons, with Dimensions on and the
/// pointer over the view.
fn app(ctx: &Context) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let mesh = operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    a.editor.scene.active_mut().unwrap().mesh = mesh.into();
    a.editor.synchronize_identities().unwrap();
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = (0..6).collect::<Vec<u32>>().into();
    a.execute("dimensions");
    assert!(a.dimensions.on, "{}", a.status);
    draw(&mut a, ctx, SIZE, vec![]);
    let over = a.viewport_rect.center();
    draw(&mut a, ctx, SIZE, vec![Event::PointerMoved(over)]);
    a
}

fn press(a: &mut Operandi, ctx: &Context, key: Key) {
    let event = |pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    draw(a, ctx, SIZE, vec![event(true)]);
    draw(a, ctx, SIZE, vec![event(false)]);
}

/// The three sizes written in the view.
fn sizes(a: &mut Operandi, ctx: &Context) -> Vec<String> {
    fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Vec(list) => list.iter().for_each(|s| walk(s, out)),
            egui::Shape::Text(t) => {
                let text = t.galley.text();
                if ["X ", "Y ", "Z "].iter().any(|axis| text.starts_with(axis)) {
                    out.push(text.to_owned());
                }
            }
            _ => {}
        }
    }
    let view = a.viewport_rect;
    let frame = draw(a, ctx, SIZE, vec![]);
    let mut out = Vec::new();
    for s in frame
        .shapes
        .iter()
        .filter(|s| view.contains_rect(s.clip_rect))
    {
        walk(&s.shape, &mut out);
    }
    out
}

fn live(a: &Operandi) -> Option<Tool> {
    a.editor.session.live.as_ref().map(|l| l.tool)
}

#[test]
fn it_stays_on_while_other_tools_start_and_stop() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    assert_eq!(sizes(&mut a, &ctx).len(), 3);
    for tool in [
        Tool::Move,
        Tool::Rotate,
        Tool::Scale,
        Tool::Bevel,
        Tool::Box,
    ] {
        a.activate(tool);
        assert_eq!(sizes(&mut a, &ctx).len(), 3, "{tool:?} on");
        assert_eq!(live(&a), Some(tool));
        assert_eq!(a.tool_properties_title(), tool.label());
        a.run(Command::Drop);
        assert_eq!(sizes(&mut a, &ctx).len(), 3, "{tool:?} off");
        assert_eq!(a.tool_properties_title(), "Dimensions");
    }
    // Starting it leaves the tool that is on alone.
    a.execute("dimensions");
    assert!(sizes(&mut a, &ctx).is_empty());
    a.activate(Tool::Scale);
    a.execute("dimensions");
    assert_eq!(live(&a), Some(Tool::Scale));
    assert_eq!(sizes(&mut a, &ctx).len(), 3);
}

#[test]
fn the_sizes_follow_a_scale_before_it_is_dropped() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let before = sizes(&mut a, &ctx);
    a.activate(Tool::Scale);
    let mut p = a.slice_params().unwrap();
    p.delta = DVec3::splat(2.);
    a.run(Command::Preview(p));
    let during = sizes(&mut a, &ctx);
    assert_ne!(before, during);
    let (size, ..) = a.dimension_box().unwrap();
    assert!(size.distance(DVec3::splat(2.)) < 1e-9, "{size}");
    a.run(Command::Cancel);
    assert_eq!(sizes(&mut a, &ctx), before);
}

#[test]
fn dimensions_measure_multiple_meshes_in_world_space() {
    let mut a = Operandi::empty();
    let ids = [0., 4.].map(|x| {
        a.run(Command::NewMesh);
        let item = a.editor.scene.active_mut().unwrap();
        item.mesh = operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0)
            .unwrap()
            .into();
        item.transform.translation = DVec3::X * x;
        item.id
    });
    a.editor.synchronize_identities().unwrap();
    a.run(Command::Mode(Mode::Item));
    a.run(Command::SelectItems(ids.to_vec()));
    a.execute("dimensions");
    let bounds = |a: &Operandi| {
        let (size, centre, _) = a.dimension_box().unwrap();
        (size, centre)
    };
    let whole = (DVec3::new(5., 1., 1.), DVec3::X * 2.);
    assert_eq!(bounds(&a), whole);

    a.run(Command::Mode(Mode::Vertex));
    assert_eq!(bounds(&a), whole);

    let pick = |a: &mut Operandi, item, vertex, replace| {
        a.run(Command::Select {
            item,
            hit: operandi_core::Component::Vertex(vertex),
            replace,
            remove: false,
        });
    };
    pick(&mut a, ids[1], 0, true);
    assert_eq!(bounds(&a), (DVec3::ZERO, DVec3::new(3.5, -0.5, -0.5)));
    pick(&mut a, ids[0], 1, false);
    assert_eq!(bounds(&a), (DVec3::X * 3., DVec3::new(2., -0.5, -0.5)));
}

#[test]
fn q_drops_only_the_other_tool_and_escape_drops_dimensions_last() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.activate(Tool::Move);
    press(&mut a, &ctx, Key::Q);
    assert_eq!(live(&a), None);
    assert!(a.dimensions.on);
    press(&mut a, &ctx, Key::Q);
    assert!(a.dimensions.on, "Q with no other tool on");

    a.activate(Tool::Move);
    press(&mut a, &ctx, Key::Escape);
    assert_eq!(live(&a), None, "the first Escape drops the tool");
    assert!(a.dimensions.on);
    let picked = a.editor.scene.selection.faces.len();
    press(&mut a, &ctx, Key::Escape);
    assert!(!a.dimensions.on, "the second turns Dimensions off");
    assert_eq!(a.editor.scene.selection.faces.len(), picked);
}

#[test]
fn the_ruler_and_protractor_replace_it_and_it_stays_off_after_them() {
    let ctx = Context::default();
    for other in ["ruler", "protractor"] {
        let mut a = app(&ctx);
        a.execute(other);
        assert!(!a.dimensions.on, "{other}");
        a.drop_utility();
        assert!(sizes(&mut a, &ctx).is_empty(), "{other}");
        // And the other way round.
        a.execute(other);
        a.execute("dimensions");
        assert!(a.utility.is_none() && a.dimensions.on, "{other}");
    }
}

#[test]
fn the_selection_can_change_and_orient_is_remembered() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.run(Command::Mode(Mode::Vertex));
    a.editor.scene.selection.vertices = vec![0].into();
    assert!(a.dimensions.on);
    assert!(sizes(&mut a, &ctx).is_empty(), "one point has no size");
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    let flat = sizes(&mut a, &ctx);
    assert_eq!(flat.len(), 2, "a flat polygon has two sizes: {flat:?}");
    use crate::create_utility::{Utility, UtilityFields};
    use crate::tool_form::ToolFields;
    UtilityFields::publish(&mut a, Utility::Dimensions { orient: true }).unwrap();
    a.execute("dimensions");
    a.execute("dimensions");
    let shown = UtilityFields::params(&a);
    assert_eq!(shown, Some(Utility::Dimensions { orient: true }));
}
