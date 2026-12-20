//! Headless acceptance tests for the Car preset and its public commands.
use glam::{DMat4, DVec3};
use operandi_core::character_rig::CharacterRig;
use operandi_core::*;

fn run(e: &mut Editor, command: &str) -> Result<()> {
    command_line::run_line(e, command)
        .unwrap_or_else(|| panic!("{command} is unavailable headlessly"))
        .map(|_| ())
}

fn ok(e: &mut Editor, command: &str) {
    run(e, command).unwrap_or_else(|error| panic!("{command}: {error}"));
}

fn car(e: &Editor) -> &CharacterRig {
    e.scene.character_rigs().last().expect("Car rig")
}

fn built() -> Editor {
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd preset:car height:5 name:Car");
    ok(&mut e, "operandi.acs.build");
    e
}

fn close(actual: DVec3, expected: DVec3) {
    assert!(actual.distance(expected) < 1e-6, "{actual} vs {expected}");
}

fn joint(e: &Editor, role: &str) -> DMat4 {
    rig_commands::evaluated_world(&e.scene, car(e).joint(role).expect(role))
}

fn offset(e: &mut Editor, at: f64) {
    ok(
        e,
        &format!("operandi.acs.panelSet panel:body channel:Offset value:{at}"),
    );
}

fn curve(e: &mut Editor, vertices: &[DVec3]) -> u64 {
    e.scene.new_mesh_named(Some("Route".into())).unwrap();
    let item = e.scene.selection.item.unwrap();
    let mut mesh = Mesh {
        vertices: vertices.to_vec(),
        ..Default::default()
    };
    let ids: Vec<u32> = (0..vertices.len() as u32).collect();
    mesh = curve_commands::make_curve(&mesh, &ids, false).unwrap().0;
    mesh.attributes.representations[0] = PolygonRepresentation::Polyline {
        closed: false,
        curve: CurveKind::Line,
    };
    e.scene.item_mut(item).unwrap().mesh = mesh.into();
    item
}

#[test]
fn builds_stock_module_list_and_six_binds() {
    let mut e = built();
    let rig = car(&e);
    let modules = rig.module_instances();
    // X1 reads the Base socket as "Socket" and the axle socket as "Path".
    let plug = modules[1].plug.as_ref().unwrap();
    assert_eq!(
        (plug.module.as_str(), plug.socket.as_str()),
        ("base.C", "main")
    );
    for axle in &modules[2..] {
        assert_eq!(axle.owner.as_deref(), Some("body.C"));
        let plug = axle.plug.as_ref().unwrap();
        assert_eq!(
            (plug.module.as_str(), plug.socket.as_str()),
            ("body.C", "path")
        );
    }
    let modules: Vec<_> = modules
        .iter()
        .map(|m| (m.name.as_str(), m.kind.as_str()))
        .collect();
    assert_eq!(
        modules,
        [
            ("base", "base"),
            ("body", "std.pathCarBody"),
            ("frontAxle", "std.pathCarWheels"),
            ("rearAxle", "std.pathCarWheels"),
        ]
    );
    assert_eq!(rig.joints.len(), 6);
    for role in [
        "base.C.main",
        "body.C.main",
        "body.C.multiPivot",
        "body.C.panel",
    ] {
        assert!(rig.controller(role).is_some(), "{role}");
    }
    let right = joint(&e, "frontAxle.R.wheel").w_axis.truncate();
    close(right, DVec3::new(-0.9, 0.4575, 1.586));
    close(
        joint(&e, "rearAxle.R.wheel").w_axis.truncate(),
        DVec3::new(-0.9, 0.4575, -1.536),
    );
    close(joint(&e, "body.C.main").w_axis.truncate(), DVec3::Y * 0.14);
    close(
        joint(&e, "frontAxle.L.wheel").w_axis.truncate(),
        DVec3::new(-right.x, right.y, right.z),
    );
    let saved = rig.controllers.clone();
    ok(&mut e, "operandi.acs.build");
    assert_eq!(car(&e).controllers, saved);
    assert!(rig_eval::broken_pieces(&e.scene).is_empty());
}

#[test]
fn a_circumference_of_travel_rolls_each_wheel_once() {
    let mut e = built();
    let radius = joint(&e, "rearAxle.R.wheel").w_axis.y;
    let circumference = std::f64::consts::TAU * radius;
    let start = DVec3::new(3., 1., -2.);
    curve(&mut e, &[start, start + DVec3::Z * circumference]);
    ok(&mut e, "operandi.acs.carSetPathFromMesh");
    ok(&mut e, "operandi.acs.context context:animate");

    for (u, wheel_up) in [
        (0.25, DVec3::Z),
        (0.75, -DVec3::Z),
        (1., DVec3::Y),
        (0.25, DVec3::Z),
    ] {
        offset(&mut e, u);
        let path = joint(&e, "body.C.path");
        close(
            path.w_axis.truncate(),
            start + DVec3::Z * (u * circumference),
        );
        close(
            joint(&e, "body.C.main").w_axis.truncate(),
            path.w_axis.truncate() + 0.14 * DVec3::Y,
        );
        for axle in ["frontAxle", "rearAxle"] {
            for side in ["L", "R"] {
                close(
                    joint(&e, &format!("{axle}.{side}.wheel")).y_axis.truncate(),
                    wheel_up,
                );
            }
        }
    }
}

#[test]
fn front_steering_changes_heading_without_moving_the_wheel_station() {
    let mut e = built();
    curve(
        &mut e,
        &[DVec3::ZERO, 2. * DVec3::Z, 2. * DVec3::Z + 2. * DVec3::X],
    );
    ok(&mut e, "operandi.acs.carSetPathFromMesh");
    ok(&mut e, "operandi.acs.context context:animate");
    offset(&mut e, 0.15);
    let front = joint(&e, "frontAxle.R.wheel");
    close(front.x_axis.truncate(), -DVec3::Z);
    close(joint(&e, "rearAxle.R.wheel").x_axis.truncate(), DVec3::X);

    ok(
        &mut e,
        "operandi.acs.panelSet panel:body channel:FrontWheelsPathOffset value:-2",
    );
    let front_again = joint(&e, "frontAxle.R.wheel");
    close(front_again.x_axis.truncate(), DVec3::X);
    close(front_again.w_axis.truncate(), front.w_axis.truncate());
}

#[test]
fn path_copy_validates_selection_and_is_one_undo_step() {
    let mut e = built();
    let root = car(&e).root;
    let before = e.scene.clone();
    assert!(run(&mut e, "operandi.acs.carSetPathFromMesh").is_err());
    assert_eq!(e.scene, before);
    let bad = curve(&mut e, &[DVec3::ZERO, DVec3::ZERO]);
    assert!(run(&mut e, "operandi.acs.carSetPathFromMesh").is_err());
    assert_eq!(e.scene.selection.item, Some(bad));
    let source = curve(&mut e, &[DVec3::ZERO, DVec3::Z]);
    e.scene.item_mut(source).unwrap().transform.translation = 5. * DVec3::X;
    ok(&mut e, "operandi.acs.carSelectPathMesh");
    let target = e.scene.selection.item.unwrap();
    assert!(e.scene.selected_items().contains(&source));
    ok(&mut e, "operandi.acs.carSelectPathMesh");
    assert_eq!(e.scene.selection.item, Some(target));
    let original = e.scene.item(target).unwrap().mesh.clone();
    ok(
        &mut e,
        &format!("operandi.acs.carSetPathFromMesh rig:{root} mesh:{source}"),
    );
    let copied = e.scene.item(target).unwrap().mesh.clone();
    assert_ne!(original, copied);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.item(target).unwrap().mesh, original);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.item(target).unwrap().mesh, copied);
    assert_eq!(
        e.scene.item(source).unwrap().mesh.open().vertices[0],
        DVec3::ZERO
    );
    ok(&mut e, "operandi.acs.context context:animate");
    offset(&mut e, 0.5);
    let posed = joint(&e, "body.C.path");
    close(posed.w_axis.truncate(), DVec3::new(5., 0., 0.5));
    let bytes = persistence::encode(&e.scene).unwrap();
    e.scene = persistence::decode(&bytes).unwrap();
    assert_eq!(joint(&e, "body.C.path"), posed);
}

#[test]
fn additional_axles_extend_the_last_fitted_guide_and_survive_undo_and_save() {
    let mut e = built();
    let rear = car(&e).joint("rearAxle.R.wheel").unwrap();
    let root = car(&e).root;
    ok(
        &mut e,
        "operandi.acs.guideMove guide:rearAxle.R.wheel position:-1,0.8,-2",
    );
    ok(&mut e, "operandi.acs.carRearAxles count:3");
    assert_eq!(car(&e).joint("rearAxle.R.wheel"), Some(rear));
    assert_eq!(car(&e).joints.len(), 10);
    close(
        joint(&e, "rearAxle3.R.wheel").w_axis.truncate(),
        DVec3::new(-1., 0.8, -6.),
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(car(&e).joints.len(), 6);
    e.dispatch(Command::Redo).unwrap();
    ok(&mut e, "operandi.acs.carFrontAxle enabled:false");
    assert_eq!(car(&e).joints.len(), 8);
    let path = std::env::temp_dir().join(format!("operandi-car-{}.opscene", std::process::id()));
    persistence::save(&path, &e.scene).unwrap();
    e.scene = persistence::load(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(car(&e).root, root);
    assert_eq!(car(&e).joints.len(), 8);
    assert!(car(&e).guide("rearAxle3.R.wheel").is_some());
    ok(&mut e, "operandi.acs.guideReset");
    ok(&mut e, "operandi.acs.build");
    assert_eq!(car(&e).joints.len(), 8);
}

#[test]
fn body_pivots_do_not_move_the_axles() {
    let mut e = built();
    ok(&mut e, "operandi.acs.context context:animate");
    let front = joint(&e, "frontAxle.L.wheel");
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:body.C.multiPivot axis:1,0,0 angle:0.5235987755982988",
    );
    let body = joint(&e, "body.C.main");
    let front_pivot = 2.25 * DVec3::Z;
    close(
        body.transform_point3(front_pivot),
        front_pivot + 0.14 * DVec3::Y,
    );
    assert!(body.w_axis.y > 1.);
    assert_eq!(joint(&e, "frontAxle.L.wheel"), front);
}

#[test]
fn auto_banking_reads_future_offset_and_keeps_the_wheels_upright() {
    use anim_curve::Curve;
    use animation::{AnimChannel, ChannelKey};
    use time_tick::Tick;

    let mut e = built();
    curve(
        &mut e,
        &[DVec3::ZERO, 2. * DVec3::Z, 2. * DVec3::Z + 2. * DVec3::X],
    );
    ok(&mut e, "operandi.acs.carSetPathFromMesh");
    ok(&mut e, "operandi.acs.context context:animate");
    ok(
        &mut e,
        "operandi.acs.panelSet panel:body channel:EnableAutoBanking value:1",
    );
    let panel = car(&e).controller("body.C.panel").unwrap();
    let key = ChannelKey::new(panel, "Offset");
    let mut offset_curve = Curve::default();
    offset_curve.set(Tick::ZERO, 0.4);
    offset_curve.set(Tick::from_seconds(1. / 24.), 0.6);
    e.scene.animation.channels.insert(
        key.clone(),
        AnimChannel {
            curve: offset_curve,
            rest: 0.,
        },
    );
    animation::repose(&mut e.scene);
    let mut cache = rig_eval::RigCache::default();
    let main = car(&e).joint("body.C.main").unwrap();
    let wheel = car(&e).joint("rearAxle.R.wheel").unwrap();
    let before = rig_eval::evaluate_cached(&e.scene, &mut cache);
    let banked = before.world[&main];
    let bank = banked.x_axis.y.atan2(banked.x_axis.x);
    assert!((bank + 10_f64.to_radians()).abs() < 1e-6, "{bank}");
    close(before.world[&wheel].x_axis.truncate(), DVec3::X);

    e.scene
        .animation
        .channels
        .get_mut(&key)
        .unwrap()
        .curve
        .set(Tick::from_seconds(1. / 24.), 0.4);
    let after = rig_eval::evaluate_cached(&e.scene, &mut cache);
    close(after.world[&main].x_axis.truncate(), DVec3::X);
    assert_eq!(before.world[&wheel], after.world[&wheel]);
}
