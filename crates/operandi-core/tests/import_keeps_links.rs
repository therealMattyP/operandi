//! File > Import (`Command::ImportScene`): what arrives works as it did in
//! its own scene. Character rigs, IK, and every item a Mesh Stack step
//! links follow the arriving items' new ids, whatever the ids in the scene
//! they join, through undo, redo and save and reopen.
use crate::mesh_stack_tools::{add, cube, with_base};
use glam::DVec3;
use operandi_core::character_rig::CharacterRig;
use operandi_core::meshblend::MeshBlendCommand;
use operandi_core::*;
use serde_json::json;

fn run(e: &mut Editor, line: &str) {
    command_line::run_line(e, line)
        .expect("headless command")
        .unwrap_or_else(|err| panic!("{line}: {err}"));
}

fn import(e: &mut Editor, scene: &Scene) {
    e.dispatch(Command::ImportScene {
        scene: Box::new(scene.clone()),
    })
    .unwrap();
}

/// A scene of `count` cubes, so small ids are taken by unrelated meshes.
fn cubes(count: usize) -> Editor {
    let mut e = Editor::default();
    for _ in 0..count {
        e.scene.new_mesh().unwrap();
        e.scene.items.last_mut().unwrap().mesh = cube().into();
    }
    e
}

fn reopened(e: &Editor) -> Editor {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("joined.opscene");
    persistence::save(&path, &e.scene).unwrap();
    Editor {
        scene: persistence::load(&path).unwrap(),
        ..Default::default()
    }
}

/// Every item of `source`, in order, sits and is shaped in `e` as it is in
/// `source`. They are `e`'s last items.
fn same_as_source(e: &Editor, source: &Editor, when: &str) {
    let want = source.evaluated(evaluate::Purpose::Final);
    let got = e.evaluated(evaluate::Purpose::Final);
    let count = source.scene.items.len();
    let first = e.scene.items.len() - count;
    for (w, g) in source
        .scene
        .items
        .iter()
        .zip(e.scene.items.iter().skip(first))
    {
        let (a, b) = (
            want.world_matrix(w.id).unwrap(),
            got.world_matrix(g.id).unwrap(),
        );
        assert!(a.abs_diff_eq(b, 1e-6), "{when}: {} moved", w.name);
        let shape = |s: &Scene, id| s.item(id).unwrap().mesh.open().clone();
        let (a, b) = (shape(&want, w.id), shape(&got, g.id));
        assert_eq!(a.vertices.len(), b.vertices.len(), "{when}: {}", w.name);
        for (p, q) in a.vertices.iter().zip(&b.vertices) {
            assert!(p.distance(*q) < 1e-6, "{when}: {} changed shape", w.name);
        }
    }
}

/// Imports `source` into scenes whose ids clash with its own in different
/// ways and checks it there, after undo and redo, and reopened.
fn works_after_import(source: &Editor) {
    for taken in [1, 7, 70] {
        let mut e = cubes(taken);
        let before = e.scene.clone();
        import(&mut e, &source.scene);
        same_as_source(&e, source, "imported");
        let after = e.scene.clone();
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene.items, before.items);
        assert_eq!(e.scene.animation.rig, before.animation.rig);
        assert_eq!(e.scene.selection_items, before.selection_items);
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(e.scene, after);
        same_as_source(&e, source, "redone");
        same_as_source(&reopened(&e), source, "reopened");
    }
}

fn character(preset: &str) -> Editor {
    let mut e = Editor::default();
    run(&mut e, &format!("operandi.acs.rigAdd preset:{preset}"));
    run(&mut e, "operandi.acs.build");
    run(&mut e, "operandi.acs.context context:animate");
    e
}

/// Which of the arriving items (they are the scene's last `count`) plays
/// each part of `rig`. Not their names: import makes those unique.
fn parts(scene: &Scene, rig: &CharacterRig, count: usize) -> Vec<(String, usize)> {
    let first = scene.items.len() - count;
    let place = |id| scene.items.iter().position(|i| i.id == id).unwrap() - first;
    [&rig.guides, &rig.joints, &rig.controllers, &rig.spine_rig]
        .into_iter()
        .flatten()
        .map(|p| (p.role.clone(), place(p.item)))
        .collect()
}

#[test]
fn an_imported_character_is_still_a_character() {
    for preset in ["quadruped", "biped", "simpleBiped"] {
        let source = character(preset);
        works_after_import(&source);
        let mut e = cubes(1);
        import(&mut e, &source.scene);
        for e in [&e, &reopened(&e)] {
            let [rig] = e.scene.character_rigs() else {
                panic!("{preset}: {} characters", e.scene.character_rigs().len());
            };
            let from = &source.scene.character_rigs()[0];
            let count = source.scene.items.len();
            assert_eq!(
                parts(&e.scene, rig, count),
                parts(&source.scene, from, count)
            );
            assert_eq!(rig.context, from.context);
            assert_eq!(rig.preset, from.preset);
            assert_eq!(
                e.scene.animation.rig.pieces.len(),
                source.scene.animation.rig.pieces.len()
            );
            assert_eq!(
                e.scene.animation.locked.len(),
                source.scene.animation.locked.len()
            );
        }
    }
}

/// Turning a control, rebuilding and undoing work on the character that
/// arrived and leave the one that was there alone.
#[test]
fn an_imported_character_works_beside_the_one_that_was_there() {
    let source = character("biped");
    let mut e = character("quadruped");
    let first = e.scene.character_rigs()[0].clone();
    let pieces = e.scene.animation.rig.pieces.clone();
    import(&mut e, &source.scene);
    assert_eq!(e.scene.character_rigs().len(), 2);
    assert_eq!(e.scene.character_rigs()[0], first);
    assert_eq!(e.scene.animation.rig.pieces[..pieces.len()], pieces);
    same_as_source(&e, &source, "beside another character");
    let second = e.scene.character_rigs()[1].clone();
    assert!(!first.owns(second.root) && !second.owns(first.root));

    // A posed control moves the same joints as in the source scene.
    let mut posed = source;
    let from = posed.scene.character_rigs()[0].clone();
    for (editor, rig) in [(&mut posed, &from), (&mut e, &second)] {
        let control = rig.controllers.last().unwrap().item;
        let mut t = editor.scene.item(control).unwrap().transform.clone();
        t.rotation.x += 0.4;
        editor
            .dispatch(Command::ItemTransform {
                item: control,
                transform: t,
            })
            .unwrap();
    }
    same_as_source(&e, &posed, "posed");

    // Building the arrived one again replaces its own pieces only.
    let count = e.scene.animation.rig.pieces.len();
    run(&mut e, &format!("operandi.acs.build rig:{}", second.root));
    assert_eq!(e.scene.animation.rig.pieces.len(), count);
    assert_eq!(e.scene.character_rigs()[0], first);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.character_rigs()[1], second);
}

/// The IK tasks and joint settings come too: the pins and the goal pull.
#[test]
fn full_body_ik_still_solves_after_import() {
    let (mut source, _, goal, _) = crate::ik_body::rigged();
    source.scene.item_mut(goal).unwrap().transform.translation += DVec3::new(-0.3, 0.4, 0.2);
    works_after_import(&source);
    let mut e = cubes(3);
    import(&mut e, &source.scene);
    let (rig, from) = (&e.scene.animation.rig, &source.scene.animation.rig);
    assert_eq!(rig.ik_tasks.len(), from.ik_tasks.len());
    assert_eq!(rig.joint_ik.len(), from.joint_ik.len());
}

fn curve_through(e: &mut Editor, points: &[DVec3]) -> u64 {
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    let line = Mesh {
        vertices: points.to_vec(),
        ..Default::default()
    };
    let order: Vec<u32> = (0..points.len() as u32).collect();
    let made = curve_commands::make_curve(&line, &order, false).unwrap().0;
    e.scene.item_mut(id).unwrap().mesh = made.into();
    id
}

const BENT: [DVec3; 3] = [DVec3::ZERO, DVec3::new(1., 0.5, 0.), DVec3::new(2., 2., 1.)];

#[test]
fn a_spline_deformer_follows_its_own_curve_after_import() {
    let (mut source, id) = with_base(cube());
    let curve = curve_through(&mut source, &BENT);
    add(
        &mut source,
        id,
        "deform.spline.item",
        json!({ "curveItem": curve }),
    );
    let shown = source.evaluated(evaluate::Purpose::Final);
    assert_ne!(
        shown.item(id).unwrap().mesh.open().vertices,
        cube().vertices
    );
    works_after_import(&source);
}

/// A link that was already broken doesn't take up with whatever has that
/// number in the scene it joins.
#[test]
fn a_broken_link_stays_broken() {
    let (mut source, id) = with_base(cube());
    let curve = curve_through(&mut source, &BENT);
    let op = add(
        &mut source,
        id,
        "deform.spline.item",
        json!({ "curveItem": curve }),
    );
    source.scene.items.retain(|i| i.id != curve);
    let mut e = cubes(20);
    assert!(e.scene.item(curve).is_some(), "the number is taken");
    import(&mut e, &source.scene);
    let item = e.scene.items.last().unwrap();
    let ops = &item.mesh_stack.as_ref().unwrap().ops;
    assert_eq!(ops[0].id, op.op);
    assert_eq!(ops[0].kind.values()["curveItem"], 0);
}

#[test]
fn a_lattice_keeps_its_effector_and_points_after_import() {
    let (mut source, id) = with_base(cube());
    let op = add(&mut source, id, "deform.lattice.item", json!({}));
    let ops = &source
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops;
    let values = ops.iter().find(|o| o.id == op.op).unwrap().kind.values();
    let corner = *meshop_effector_controls::controls_of(&values)
        .last()
        .unwrap();
    source.scene.item_mut(corner).unwrap().transform.translation += DVec3::splat(0.4);
    works_after_import(&source);
}

/// The Selection rows and falloffs a step works through.
#[test]
fn a_steps_selection_and_falloff_come_along() {
    let mut source = Editor::default();
    source.scene.new_mesh().unwrap();
    let id = source.scene.items[0].id;
    for step in ["prim.cube.item", "poly.bevel.item"] {
        source.dispatch(Command::MeshOpCreate(step.into())).unwrap();
    }
    let stack = source.scene.item(id).unwrap().mesh_stack.as_ref().unwrap();
    let bevel = format!("op:{id}:{}", stack.ops[1].id);
    run(
        &mut source,
        &format!("selop.create type:selbyrange.selop.item item:{bevel}"),
    );
    run(
        &mut source,
        &format!("meshop.falloffAdd type:linear op:{bevel}"),
    );
    works_after_import(&source);

    // The scene it joins has a selection item with the same number.
    let mut e = source.clone();
    import(&mut e, &source.scene);
    let steps: Vec<_> = e
        .scene
        .items
        .iter()
        .filter_map(|i| i.mesh_stack.as_ref())
        .map(|s| s.ops[1].clone())
        .collect();
    assert_eq!(steps.len(), 2);
    assert_ne!(steps[0].selection[0].item, steps[1].selection[0].item);
    assert_ne!(steps[0].falloffs[0].falloff, steps[1].falloffs[0].falloff);
    assert!(e.scene.item(steps[1].falloffs[0].falloff).is_some());
    let kept = &e.scene.selection_items;
    assert!(kept.get(steps[1].selection[0].item).is_some());
}

#[test]
fn a_meshblend_keeps_its_sources_and_strip_settings_after_import() {
    let mut source = cubes(2);
    let (a, b) = (source.scene.items[0].id, source.scene.items[1].id);
    source.scene.item_mut(b).unwrap().transform.translation = DVec3::splat(0.5);
    source.scene.select_item(Some(a));
    source.scene.toggle_item(b);
    source
        .dispatch(Command::MeshBlend(MeshBlendCommand::New))
        .unwrap();
    let blend = source.scene.selection.item.unwrap();
    let (_, mut recipe) = meshblend::recipe_of(&source.scene, blend).unwrap();
    let mut strip = meshblend::recipe::StripOverride::new(&format!("{a}-{b}-0"));
    strip.width = Some(0.01);
    recipe.strips.push(strip);
    let stack = source.scene.item_mut(blend).unwrap().mesh_stack.as_mut();
    let mesh_stack::OpKind::Op { values, .. } = &mut stack.unwrap().ops[0].kind else {
        panic!("a known step");
    };
    *values = serde_json::to_value(recipe).unwrap();
    works_after_import(&source);
}

#[test]
fn a_muscle_stays_on_its_joints_after_import() {
    let mut source = Editor::default();
    let mut joints = Vec::new();
    for at in ["-0.3,0,0", "0.3,0.1,0"] {
        run(
            &mut source,
            &format!("operandi.skel.add position:{at} preserveAlignment:true"),
        );
        joints.push(source.scene.items.last().unwrap().id);
    }
    source.scene.select_item(Some(joints[1]));
    source.scene.selection.also = vec![joints[0]].into();
    run(&mut source, "operandi.muscle.add");
    works_after_import(&source);
}

/// Every id the physics settings of `item` name, by key.
fn physics_links(item: &Item) -> Vec<(String, u64)> {
    const KEYS: [&str; 18] = [
        "solver",
        "goal",
        "link",
        "links",
        "target",
        "bodyA",
        "bodyB",
        "follow",
        "bodies",
        "surface",
        "domain",
        "water",
        "system",
        "eventsFrom",
        "rideOn",
        "body",
        "takeFrom",
        "emitFrom",
    ];
    fn walk(key: &str, v: &serde_json::Value, out: &mut Vec<(String, u64)>) {
        match v {
            serde_json::Value::Object(map) => map.iter().for_each(|(k, v)| walk(k, v, out)),
            serde_json::Value::Array(list) => list.iter().for_each(|v| walk(key, v, out)),
            v if KEYS.contains(&key) || key == "source" => {
                out.extend(v.as_u64().map(|id| (key.to_owned(), id)));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    let data = serde_json::to_value(item.common.physics.as_ref().unwrap()).unwrap();
    walk("", &data, &mut out);
    out
}

#[test]
fn physics_settings_keep_their_links_after_import() {
    use physics_items::PhysicsData as P;
    let mut source = cubes(14);
    let ids: Vec<u64> = source.scene.items.iter().map(|i| i.id).collect();
    // Item k links items further on, a different one for each setting.
    let to = |k: usize| Some(ids[k % ids.len()]);
    let mut rules = physics_items::DynamicsSolver::default();
    rules.rules.push(physics_rules::SimRule {
        target: to(6),
        ..Default::default()
    });
    let all = [
        P::Body(physics_items::PhysicsBody {
            solver: to(1),
            goal: to(2),
            link: to(3),
            ..Default::default()
        }),
        P::Solver(rules),
        P::Constraint(physics_constraints::PhysicsConstraint {
            body_a: to(4),
            body_b: to(5),
            follow: to(7),
            ..Default::default()
        }),
        P::Force(physics_forces::PhysicsForce {
            bodies: vec![ids[3], ids[8]],
            surface: to(9),
            domain: to(10),
            water: to(11),
            ..Default::default()
        }),
        P::Particles(physics_particles::ParticleSystem {
            solver: to(1),
            ..Default::default()
        }),
        P::Emitter(physics_particles::ParticleEmitter {
            system: to(4),
            surface: to(5),
            events_from: to(6),
            ..Default::default()
        }),
        P::Cloth(physics_cloth::ClothSettings {
            solver: to(1),
            ride_on: to(12),
            attachments: vec![physics_cloth::ClothAttach {
                body: ids[2],
                map: "Held".into(),
            }],
            ..Default::default()
        }),
        P::Continuum(physics_continua::ContinuumSettings {
            solver: to(1),
            take_from: to(13),
            ..Default::default()
        }),
        P::SmokeDomain(physics_smoke::SmokeDomain {
            solver: to(1),
            ..Default::default()
        }),
        P::SmokeSource(physics_smoke::SmokeSource {
            domain: to(8),
            emit_from: to(9),
            ..Default::default()
        }),
        P::ParticleSurface(physics_surface::ParticleSurface {
            source: to(4),
            ..Default::default()
        }),
        P::Whitewater(physics_whitewater::Whitewater {
            source: to(7),
            ..Default::default()
        }),
        P::World(physics_world::WorldItem {
            solver: to(1),
            links: vec![ids[2], ids[6]],
            ..Default::default()
        }),
    ];
    for (id, data) in ids.iter().zip(all) {
        source.scene.item_mut(*id).unwrap().common.physics = Some(Box::new(data));
    }
    let mut e = cubes(5);
    import(&mut e, &source.scene);
    let arrived = &e.scene.items[5..];
    let new_id = |old: u64| arrived[ids.iter().position(|i| *i == old).unwrap()].id;
    let mut seen = 0;
    for (was, now) in source.scene.items.iter().zip(arrived).take(13) {
        let want: Vec<_> = (physics_links(was).into_iter())
            .map(|(key, id)| (key, new_id(id)))
            .collect();
        assert_eq!(physics_links(now), want);
        seen += want.len();
    }
    assert_eq!(seen, 29, "every link was looked at");
}
