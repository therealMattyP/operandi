//! A Surface emitter on a mesh made by its Mesh Stack (a primitive or
//! live text on an empty mesh) emits from the stack's result, as the
//! viewport shows it, without Freeze.
#![cfg(feature = "physics")]
use operandi_core::evaluate::Purpose;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

#[test]
fn a_surface_emitter_emits_from_a_mesh_stacks_result() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.dispatch(Command::MeshOpCreate("prim.cube.item".into()))
        .unwrap();
    let mesh = e.scene.active().unwrap().id;
    assert!(
        e.scene.item(mesh).unwrap().mesh.vertices.is_empty(),
        "only the stack makes it"
    );
    ok(&mut e, "operandi.physics.particles.add position:[0,3,0]");
    let system = e.scene.particle_systems().next().unwrap().id;
    let own = e.scene.particle_emitters().next().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.physics.emitter.set item:{own} attr:enable value:false"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.emitter.add system:{system}"),
    );
    let em = e.scene.active().unwrap().id;
    for attr in [
        "type value:surface",
        &format!("surface value:{mesh}"),
        "rate value:0",
        "burst value:50",
        "start value:2",
        "end value:2",
        "lifetime value:0",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.emitter.set item:{em} attr:{attr}"),
        );
    }
    ok(&mut e, "operandi.physics.simulate frame:3");
    let t = e.scene.time.rate.tick_of(3);
    e.set_current_time(t, false).unwrap();
    let shown = e.evaluated(Purpose::Final);
    let born = shown.item(system).unwrap().mesh.vertices.len();
    assert_eq!(born, 50, "emitted from the stack's cube");
}
