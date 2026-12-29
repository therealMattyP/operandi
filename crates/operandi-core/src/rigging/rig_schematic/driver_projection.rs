//! Show kit driver batches in the same Schematic that shows rig pieces.
use super::{Node, Schematic, Wire, item_key};
use crate::Scene;
use crate::eval_state::driver_records::{Catalog, port_at, resolve};
use crate::eval_state::drivers::BatchId;
use std::collections::{BTreeMap, BTreeSet};

pub fn key(id: BatchId) -> String {
    format!("driver:{}:{}", id.item, id.slot)
}

pub fn parse(key: &str) -> Option<BatchId> {
    let (item, slot) = key.strip_prefix("driver:")?.split_once(':')?;
    Some(BatchId {
        item: item.parse().ok()?,
        slot: slot.parse().ok()?,
    })
}

pub(super) fn extend(out: &mut Schematic, scene: &Scene, catalog: &Catalog) {
    let Ok(resolved) = resolve(scene, catalog) else {
        return;
    };
    let direct: BTreeSet<_> = resolved
        .schematic
        .wires()
        .map(|wire| (wire.to.node, wire.to.name))
        .collect();
    for (&id, driver) in resolved.schematic.nodes() {
        let registered = catalog.contains_key(&(driver.batch.kind.clone(), driver.batch.version));
        let problem = resolved
            .diagnostics
            .get(&id)
            .cloned()
            .or_else(|| (!registered).then(|| "Driver unavailable".into()));
        out.nodes.push(Node {
            key: key(id),
            label: driver.label.clone(),
            id: id.item,
            piece: true,
            kind: Some(driver.batch.kind.clone()),
            broken: problem.is_some(),
            detail: problem,
            column: 1,
            value_w: 0.,
            composed: Vec::new(),
            inputs: driver.inputs.clone(),
            outputs: driver.outputs.clone(),
        });
        for (input, name) in driver.batch.inputs.iter().zip(&driver.inputs) {
            if let Some(source) = &input.source
                && !direct.contains(&(id, name.as_str()))
            {
                item_port(out, scene, source.item, &source.channel, false);
                out.wires.push(Wire {
                    from: item_key(source.item),
                    from_port: source.channel.clone(),
                    to: key(id),
                    to_port: name.clone(),
                    piece: id.item,
                    locked: false,
                });
            }
        }
        for (output, name) in driver.batch.outputs.iter().zip(&driver.outputs) {
            item_port(out, scene, id.item, &output.target.channel, true);
            out.wires.push(Wire {
                from: key(id),
                from_port: name.clone(),
                to: item_key(id.item),
                to_port: output.target.channel.clone(),
                piece: id.item,
                locked: false,
            });
        }
    }
    out.wires
        .extend(resolved.schematic.wires().map(|wire| Wire {
            from: key(wire.from.node),
            from_port: wire.from.name.into(),
            to: key(wire.to.node),
            to_port: wire.to.name.into(),
            piece: wire.to.node.item,
            locked: false,
        }));
}

/// The declared kind of a kit driver's port (`port` as the Schematic
/// names it), for its port type (#1393). `None` when the driver or its
/// declaration isn't found.
pub fn port_kind(
    scene: &Scene,
    catalog: &Catalog,
    id: BatchId,
    port: &str,
    direction: crate::nodes::graph_model::Direction,
) -> Option<crate::eval_state::drivers::ValueKind> {
    use crate::nodes::graph_model::Direction;
    let resolved = resolve(scene, catalog).ok()?;
    let driver = resolved.schematic.nodes().get(&id)?;
    let declaration = catalog.get(&(driver.batch.kind.clone(), driver.batch.version))?;
    let (names, declared) = match direction {
        Direction::Input => (&driver.inputs, &declaration.inputs),
        Direction::Output => (&driver.outputs, &declaration.outputs),
    };
    let index = names.iter().position(|n| n == port)?;
    port_at(declared, index).map(|(p, _)| p.kind)
}

fn item_port(out: &mut Schematic, scene: &Scene, id: u64, channel: &str, input: bool) {
    let key = item_key(id);
    let index = out
        .nodes
        .iter()
        .position(|node| node.key == key)
        .unwrap_or_else(|| {
            let item = scene.item(id);
            let label =
                item.map_or_else(|| format!("item {id} (missing)"), |item| item.name.clone());
            out.nodes.push(Node {
                key,
                label,
                id,
                piece: false,
                kind: None,
                broken: item.is_none(),
                detail: None,
                column: if input { 2 } else { 0 },
                value_w: 0.,
                composed: Vec::new(),
                inputs: Vec::new(),
                outputs: Vec::new(),
            });
            out.nodes.len() - 1
        });
    let node = &mut out.nodes[index];
    let ports = if input {
        &mut node.inputs
    } else {
        &mut node.outputs
    };
    if !ports.iter().any(|name| name == channel) {
        ports.push(channel.into());
    }
}

pub fn mark_problems(model: &mut Schematic, problems: &BTreeMap<BatchId, String>) {
    for node in &mut model.nodes {
        if let Some(id) = parse(&node.key)
            && let Some(problem) = problems.get(&id)
        {
            node.broken = true;
            node.detail = Some(problem.clone());
        }
    }
}
