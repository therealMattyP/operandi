//! A Mesh Stack step's on/off switch as a channel, `op<id>.enabled`:
//! linked, keyed, shown as a port, and never turned by hand while something
//! drives it.
use operandi_core::animation::{self, ChannelKey};
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_channels::{self, OpUnit};
use operandi_core::step_switch;
use operandi_core::*;

const CUBE: &str = "prim.cube.item";

fn run(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("headless")
}

fn ok(e: &mut Editor, text: &str) -> Option<String> {
    run(e, text).unwrap_or_else(|err| panic!("{text}: {err}"))
}

/// A mesh with one Cube step, a locator at 0, and the step's switch.
struct Setup {
    e: Editor,
    mesh: u64,
    op: u64,
    locator: u64,
    switch: String,
}

fn setup() -> Setup {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let mesh = e.scene.items[0].id;
    e.dispatch(Command::MeshOpCreate(CUBE.into())).unwrap();
    let op = e.scene.item(mesh).unwrap().mesh_stack.as_ref().unwrap().ops[0].id;
    let locator = e.scene.add_locator().unwrap();
    let switch = format!("op{op}.enabled");
    Setup {
        e,
        mesh,
        op,
        locator,
        switch,
    }
}

impl Setup {
    fn link(&mut self) {
        let (mesh, switch, locator) = (self.mesh, &self.switch, self.locator);
        let line = format!("operandi.rig.linkAdd driven:{mesh}:{switch} driver:{locator}:pos.X");
        ok(&mut self.e, &line);
    }
    fn locator_at(&mut self, x: f64) {
        let locator = self.e.scene.item_mut(self.locator).unwrap();
        locator.transform.translation.x = x;
    }
    /// How many polygons the stack makes now.
    fn faces(&self) -> usize {
        let result = self.e.stack_result(self.mesh).expect("a result");
        result.mesh.faces.len()
    }
    fn own(&self) -> bool {
        self.e
            .scene
            .item(self.mesh)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap()
            .ops[0]
            .enabled
    }
    fn eye(&mut self, on: bool) -> Result<()> {
        let op = OpRef {
            item: self.mesh,
            op: self.op,
        };
        self.e.dispatch(Command::MeshOpEnable { op, on })
    }
    fn version(&self) -> u64 {
        let saved: serde_json::Value =
            serde_json::from_slice(&persistence::encode(&self.e.scene).unwrap()).unwrap();
        saved["version"].as_u64().unwrap()
    }
}

#[test]
fn every_step_has_its_switch_as_a_channel() {
    let mut s = setup();
    let names = meshop_channels::names(&s.e.scene, s.mesh);
    assert_eq!(names.last(), Some(&s.switch));
    let unit = meshop_channels::unit(&s.e.scene, s.mesh, &s.switch);
    assert_eq!(unit, Some(OpUnit::Switch));
    let read = |s: &Setup| meshop_channels::read(&s.e.scene, s.mesh, &s.switch).flatten();
    assert_eq!(read(&s), Some(1.));
    s.eye(false).unwrap();
    assert_eq!(read(&s), Some(0.));
    // Neither a part nor another step has one.
    let part = format!("{}.X", s.switch);
    assert!(!step_switch::is_switch(&s.e.scene, s.mesh, &part));
    assert!(!step_switch::is_switch(&s.e.scene, s.mesh, "op99.enabled"));
}

#[test]
fn a_link_turns_the_step_on_and_off_and_leaves_its_own_switch() {
    let mut s = setup();
    s.link();
    s.locator_at(0.);
    assert_eq!(s.faces(), 0, "off");
    s.locator_at(1.);
    assert_eq!(s.faces(), 6, "on");
    // RNB-30, 31: on above 0, however small, and off below.
    for (x, faces) in [(0.000001, 6), (0.4, 6), (-0.4, 0), (-2., 0), (0., 0)] {
        s.locator_at(x);
        assert_eq!(s.faces(), faces, "driven by {x}");
    }
    assert!(s.own());
    let driven = step_switch::driven_steps(&s.e, s.mesh);
    assert_eq!(driven.into_iter().collect::<Vec<_>>(), [(s.op, false)]);
    let graph = operandi_core::stack_level::build(&s.e, s.mesh).unwrap();
    let key = format!("op:{}", s.op);
    assert!(!graph.nodes.iter().find(|n| n.key == key).unwrap().enabled);
}

#[test]
fn a_modifier_can_drive_it_too() {
    let mut s = setup();
    let (mesh, switch) = (s.mesh, s.switch.clone());
    let line = |expr| {
        format!("operandi.rig.modifierAdd kind:expression output:{mesh}:{switch} expr:{{{expr}}}")
    };
    ok(&mut s.e, &line("0"));
    assert_eq!(s.faces(), 0);
    s.e.dispatch(Command::Undo).unwrap();
    assert_eq!(s.faces(), 6);
    // RNB-31: through a node, a number below 0 turns it on too.
    for expr in ["2 - 1", "0.1", "0 - 0.4"] {
        ok(&mut s.e, &line(expr));
        assert_eq!(s.faces(), 6, "{expr}");
        s.e.dispatch(Command::Undo).unwrap();
    }
}

#[test]
fn the_eye_is_refused_while_driven_and_nothing_changes() {
    let mut s = setup();
    s.link();
    let before = s.e.scene.clone();
    assert_eq!(s.eye(false).unwrap_err(), step_switch::DRIVEN);
    let line = format!(
        "deformer.enable deformer:op:{}:{} enable:false",
        s.mesh, s.op
    );
    assert!(run(&mut s.e, &line).is_err());
    assert_eq!(s.e.scene, before);
    // Without its link it's the step's own again.
    s.e.dispatch(Command::Undo).unwrap();
    s.eye(false).unwrap();
    assert!(!s.own());
    s.e.dispatch(Command::Undo).unwrap();
    assert!(s.own());
}

#[test]
fn keys_switch_it_without_blending() {
    let mut s = setup();
    let channel = format!("{}:{}", s.mesh, s.switch);
    ok(
        &mut s.e,
        &format!("operandi.key.add channel:{channel} frame:0 value:0"),
    );
    ok(
        &mut s.e,
        &format!("operandi.key.add channel:{channel} frame:10 value:1"),
    );
    let key = ChannelKey::new(s.mesh, &s.switch);
    assert!(animation::is_stepped(&s.e.scene, &key));
    for (frame, faces) in [(0, 0), (9, 0), (10, 6)] {
        ok(&mut s.e, &format!("operandi.time.set frame:{frame}"));
        assert_eq!(s.faces(), faces, "frame {frame}");
    }
    // Turning the step off by hand there changes its key (Auto Key).
    s.eye(false).unwrap();
    ok(&mut s.e, "operandi.time.set frame:0");
    ok(&mut s.e, "operandi.time.set frame:10");
    assert_eq!(s.faces(), 0);
}

#[test]
fn its_port_carries_a_yes_or_no() {
    let mut s = setup();
    let (mesh, op) = (s.mesh, s.op);
    ok(
        &mut s.e,
        &format!("operandi.graph.map level:stack:{mesh} node:op:{op} channel:enabled as:input"),
    );
    let q = ok(
        &mut s.e,
        &format!("operandi.graph.query level:stack:{mesh}"),
    )
    .unwrap();
    let q: serde_json::Value = serde_json::from_str(&q).unwrap();
    let nodes = q["nodes"].as_array().unwrap();
    let node = nodes
        .iter()
        .find(|n| n["key"] == format!("op:{op}"))
        .unwrap();
    let inputs = node["inputs"].as_array().unwrap();
    let port = inputs
        .iter()
        .find(|p| p["name"] == "enabled")
        .expect("a port");
    assert_eq!(port["type"], "boolean");
}

#[test]
fn it_saves_reopens_and_goes_with_its_step() {
    let mut s = setup();
    let feature = u64::from(scene_features::version_of("step_switch_channel").unwrap());
    // The switch itself was always saved: nothing new until it's a channel.
    s.eye(false).unwrap();
    assert!(s.version() < feature);
    s.eye(true).unwrap();
    s.link();
    assert!(s.version() >= feature);
    let saved = persistence::encode(&s.e.scene).unwrap();
    s.e.scene = persistence::decode(&saved).unwrap();
    s.locator_at(0.);
    assert_eq!(s.faces(), 0);
    s.locator_at(1.);
    assert_eq!(s.faces(), 6);
    let op = OpRef {
        item: s.mesh,
        op: s.op,
    };
    s.e.dispatch(Command::MeshOpDelete(vec![op])).unwrap();
    assert!(s.e.scene.animation.rig.pieces.is_empty());
    assert!(s.version() < feature);
}

#[test]
fn a_python_steps_own_channel_of_that_name_stays_its_own() {
    let mut s = setup();
    let python = Command::MeshOpCreate("python.meshop.item".into());
    s.e.dispatch(python).unwrap();
    let ops =
        &s.e.scene
            .item(s.mesh)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap()
            .ops;
    let op = ops.last().unwrap().id;
    let own = serde_json::json!([{"name": "enabled", "type": "float", "value": 0.25}]);
    let mut values = serde_json::Map::new();
    values.insert("channels".into(), own);
    s.e.dispatch(Command::MeshOpSet {
        op: OpRef { item: s.mesh, op },
        values,
    })
    .unwrap();
    let name = format!("op{op}.enabled");
    let read = meshop_channels::read(&s.e.scene, s.mesh, &name).flatten();
    assert_eq!(read, Some(0.25));
    assert!(!step_switch::is_switch(&s.e.scene, s.mesh, &name));
    let names = meshop_channels::names(&s.e.scene, s.mesh);
    assert_eq!(names.iter().filter(|n| **n == name).count(), 1);
}
