//! A Mesh Stack's node graph layout and its unplugged steps (node graph
//! plan 4.6, #1734; spec page 05, NG-459, NG-462).
//!
//! - **Layout** (`operandi.meshStack.place`): where each node of the
//!   stack's graph level sits, by node key, saved with the stack. Layout
//!   only: evaluation never reads it. One undo step per move (NG-459).
//! - **Elbows** (`operandi.graph.wireElbows level:stack:<item>`): the
//!   points the level's wires pass through (NG-135c), saved with the stack
//!   the same way. Forgetting a node's place clears its wires' elbows.
//! - **Unplugged steps** (`operandi.meshStack.unplug`): a step taken off
//!   the chain keeps its settings but isn't evaluated ([`MeshOp::live`]),
//!   so it passes the mesh through. An unplugged step moves to the top of
//!   the stack's op list, so the steps on the chain keep their positions
//!   from 0 up; plugging one back is `item.parent ... position:` first,
//!   then unplug off, in one undo step.
//!
//! [`MeshOp::live`]: crate::mesh_stack::MeshOp::live

use crate::mesh_stack_editor::OpRef;
use crate::rigging::schematic_elbows;
use crate::{Editor, Result};
use serde_json::{Map, Value};

/// The keys a stack level's node can have (stack_level.rs).
const KEY_PREFIXES: [&str; 4] = ["op:", "sel:", "falloff:", "item:"];

/// Whether `key` names a node a stack level can draw.
fn node_key(key: &str) -> bool {
    key == "base"
        || key == "result"
        || KEY_PREFIXES.iter().any(|p| {
            key.strip_prefix(p)
                .is_some_and(|id| id.parse::<u64>().is_ok())
        })
}

/// `key@x/y,...` places (as `operandi.rig.schematicPlace` writes them).
pub fn parse_places(list: &str) -> Result<Vec<(String, [f32; 2])>> {
    let mut out = Vec::new();
    for part in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let bad = || format!("Places are key@x/y, such as op:3@10/20, not {part}");
        let (key, at) = part.split_once('@').ok_or_else(bad)?;
        let (x, y) = at.split_once('/').ok_or_else(bad)?;
        let (x, y): (f32, f32) = (
            x.trim().parse().map_err(|_| bad())?,
            y.trim().parse().map_err(|_| bad())?,
        );
        if !x.is_finite() || !y.is_finite() {
            return Err(bad());
        }
        let key = key.trim();
        if !node_key(key) {
            return Err(format!(
                "{key} isn't a Mesh Stack graph node (base, result, op:<id>, sel:<id>, falloff:<id>, item:<id>)"
            ));
        }
        out.push((key.to_owned(), [x, y]));
    }
    Ok(out)
}

/// The command for `operandi.meshStack.place item:<id> place:{...}
/// forget:{...}`.
pub(crate) fn place_command(e: &Editor, a: &Map<String, Value>) -> Result<crate::Command> {
    let item = crate::command_exec::opt_u64(a, "item")?.ok_or("Give item:<mesh item id>")?;
    e.stack_item(item)?;
    let text = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("");
    let place = parse_places(text("place"))?;
    let forget: Vec<String> = text("forget")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if place.is_empty() && forget.is_empty() {
        return Err("Give place:{key@x/y,...} or forget:{key,...}".into());
    }
    Ok(crate::Command::MeshStackPlace {
        item,
        place,
        forget,
    })
}

/// Whether any Mesh Stack's wires have elbows.
pub(crate) fn has_stack_elbows(scene: &crate::Scene) -> bool {
    let mut stacks = scene.items.iter().filter_map(|i| i.mesh_stack.as_ref());
    stacks.any(|s| !s.elbows.is_empty())
}

impl Editor {
    /// Moves nodes on `item`'s stack graph level and forgets the places
    /// of `forget` (NG-459). One undo step; nothing when nothing changes.
    pub(crate) fn mesh_stack_place(
        &mut self,
        item: u64,
        place: Vec<(String, [f32; 2])>,
        forget: Vec<String>,
    ) -> Result<()> {
        self.require_idle()?;
        // A mesh with no stack yet has no graph to place nodes on.
        let stack = (self.stack_item(item)?.mesh_stack.as_ref())
            .ok_or("That mesh has no Mesh Stack to lay out")?;
        let mut layout = stack.layout.clone();
        layout.retain(|k, _| !forget.contains(k));
        layout.extend(place);
        // A node laid out afresh takes its wires' elbows with it.
        let mut elbows = stack.elbows.clone();
        elbows.retain(|w| {
            schematic_elbows::parse_wire_key(&w.wire)
                .is_some_and(|(a, _, b, _)| !forget.iter().any(|k| k == a || k == b))
        });
        if layout == stack.layout && elbows == stack.elbows {
            return Ok(());
        }
        let before = self.scene.clone();
        let stack = self.scene.item_mut(item).expect("checked");
        let stack = stack.mesh_stack.as_mut().expect("checked");
        (stack.layout, stack.elbows) = (layout, elbows);
        self.record("Place Nodes".into(), before);
        Ok(())
    }

    /// Sets the elbows of wire `key` on `item`'s stack graph level (none
    /// clears them). Elbows of wires the level no longer has go too. One
    /// undo step; nothing when nothing changes.
    pub(crate) fn mesh_stack_elbows(
        &mut self,
        item: u64,
        key: &str,
        points: Vec<[f32; 2]>,
    ) -> Result<()> {
        self.require_idle()?;
        let g = crate::stack_level::build(self, item)?;
        let known = |k: &str| g.wires.iter().any(|w| w.elbow_key() == k);
        if !points.is_empty() && !known(key) {
            return Err(format!("That Mesh Stack has no wire {key}"));
        }
        let mut elbows = g.elbows.clone();
        let label = if points.is_empty() {
            "Clear Wire Elbows"
        } else {
            "Wire Elbows"
        };
        if !schematic_elbows::set_points(&mut elbows, key, points) {
            return Ok(());
        }
        elbows.retain(|w| known(&w.wire));
        let before = self.scene.clone();
        let stack = self.scene.item_mut(item).expect("built");
        stack.mesh_stack.as_mut().expect("built").elbows = elbows;
        self.record(label.into(), before);
        Ok(())
    }

    /// Takes step `r` off the chain, or puts it back (NG-462). An
    /// unplugged step moves to the top of the op list. One undo step.
    pub(crate) fn meshop_unplug(&mut self, r: OpRef, on: bool) -> Result<()> {
        self.require_idle()?;
        let i = self.op_index(r)?;
        let before = self.scene.clone();
        let stack = self
            .scene
            .item_mut(r.item)
            .expect("checked")
            .mesh_stack
            .as_mut()
            .expect("checked");
        if stack.ops[i].unplugged == on {
            return Ok(());
        }
        stack.ops[i].unplugged = on;
        if on {
            let op = stack.ops.remove(i);
            stack.ops.push(op);
        }
        self.refuse_loop(&before)?;
        self.record(
            if on {
                "Unplug Mesh Operation"
            } else {
                "Plug In Mesh Operation"
            }
            .into(),
            before,
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::{Command, Editor};

    /// A mesh with a two-step stack, its item and its last chain wire's
    /// elbow key.
    fn stacked() -> (Editor, u64, String) {
        let mut e = Editor::default();
        e.dispatch(Command::NewMesh).unwrap();
        for _ in 0..2 {
            e.dispatch(Command::MeshOpCreate("prim.cube.item".into()))
                .unwrap();
        }
        let item = e.scene.active().unwrap().id;
        let g = crate::stack_level::build(&e, item).unwrap();
        let wire = g.wires.iter().find(|w| w.to == "result").unwrap();
        let key = wire.elbow_key();
        (e, item, key)
    }

    fn elbows(e: &Editor, item: u64) -> usize {
        let stack = e.scene.item(item).unwrap().mesh_stack.as_ref();
        stack.unwrap().elbows.len()
    }

    fn run(e: &mut Editor, line: &str) -> Result<(), String> {
        crate::command_line::run_line(e, line)
            .expect("headless")
            .map(|_| ())
    }

    #[test]
    fn ng135c_a_stack_wires_elbows_save_undo_and_clear() {
        let (mut e, item, key) = stacked();
        let set = |points: &str| {
            format!(
                "operandi.graph.wireElbows level:stack:{item} wire:{{{key}}} points:{{{points}}}"
            )
        };
        run(&mut e, &set("10/20,30/40")).unwrap();
        assert_eq!(elbows(&e, item), 1);
        let bytes = crate::persistence::encode(&e.scene).unwrap();
        let back = crate::persistence::decode(&bytes).unwrap();
        assert_eq!(
            back.item(item).unwrap().mesh_stack,
            e.scene.item(item).unwrap().mesh_stack
        );
        run(&mut e, &set("")).unwrap();
        assert_eq!(elbows(&e, item), 0);
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(elbows(&e, item), 1);
        // Forgetting the place of a wire's end clears its elbows.
        let forget = format!("operandi.meshStack.place item:{item} forget:{{result}}");
        run(&mut e, &forget).unwrap();
        assert_eq!(elbows(&e, item), 0);
    }

    #[test]
    fn ng135c_a_wire_the_stack_lacks_takes_no_elbows() {
        let (mut e, item, _) = stacked();
        let line = format!(
            "operandi.graph.wireElbows level:stack:{item} wire:{{base|mesh>op:99|mesh}} points:{{1/2}}"
        );
        assert!(run(&mut e, &line).is_err());
        assert_eq!(elbows(&e, item), 0);
    }

    /// Monkey seed 24: placing nodes on a mesh with no Mesh Stack is an
    /// error, not a crash.
    #[test]
    fn placing_on_a_mesh_without_a_stack_is_an_error() {
        let mut e = Editor::default();
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active().unwrap().id;
        assert!(e.scene.active().unwrap().mesh_stack.is_none());
        let place = vec![("base".to_owned(), [20., 120.])];
        let r = e.dispatch(Command::MeshStackPlace {
            item,
            place,
            forget: vec![],
        });
        assert!(r.is_err());
    }
}
