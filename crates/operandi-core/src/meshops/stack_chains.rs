//! A Mesh Stack level's selection and falloff chains (NG-283, NG-284;
//! node graph plan 4.3, #1405).
//!
//! A step's Selection rows (and its Falloffs rows) are evaluated bottom
//! first, each one working on the result of the rows below it: Add adds
//! to it, Symmetric mirrors it, Grow grows it. On the graph they're a
//! **chain**: every selection item node has a `selection` input (what's
//! below it) and a `selection` output, the bottom row's input is empty,
//! and the top row feeds the step. Falloffs chain the same way.
//!
//! Edits become the list's own lines, so undo works as in the list:
//! wiring an item into a step's input links it on top; wiring it into a
//! row's input links it right below that row; taking a wire away unlinks
//! the row it comes from, and the rows around it close up.

use super::stack_level::{
    FALLOFF, SELECTION, StackGraph, StackNode, StackWire, falloff_key, op_key, sel_key,
};

/// One step's chain: the items in its Selection or Falloffs rows,
/// bottom first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackChain {
    /// The step's node key (`op:<id>`).
    pub step: String,
    pub op: u64,
    /// `selection` or `falloff`.
    pub port: &'static str,
    pub ids: Vec<u64>,
}

type Edit = Result<(String, Vec<String>), String>;

/// A chain item's node key.
pub fn chain_key(port: &str, id: u64) -> String {
    if port == SELECTION {
        sel_key(id)
    } else {
        falloff_key(id)
    }
}

/// The id in a chain item's key, for chain `port`.
fn chain_id(port: &str, key: &str) -> Option<u64> {
    let prefix = if port == SELECTION {
        "sel:"
    } else {
        "falloff:"
    };
    key.strip_prefix(prefix)?.parse().ok()
}

/// Adds step `op`'s chain `ids` (bottom first) on `port` to `g`: a wire
/// from each row into the one above it, and from the top row into the
/// step.
pub(crate) fn add_chain(g: &mut StackGraph, op: u64, port: &'static str, ids: Vec<u64>) {
    let step = op_key(op);
    for (i, id) in ids.iter().enumerate() {
        let to = match ids.get(i + 1) {
            Some(above) => chain_key(port, *above),
            None => step.clone(),
        };
        g.wires.push(StackWire {
            from: chain_key(port, *id),
            from_port: port.into(),
            to,
            to_port: port.into(),
        });
    }
    g.chains.push(StackChain {
        step,
        op,
        port,
        ids,
    });
}

fn op_ref(g: &StackGraph, op: u64) -> String {
    format!("op:{}:{op}", g.item)
}

/// The line that links item `id` on top of chain `c`.
fn link_line(g: &StackGraph, c: &StackChain, id: u64) -> String {
    if c.port == SELECTION {
        format!("selop.create existing:{id} item:{}", op_ref(g, c.op))
    } else {
        format!("meshop.falloffLink falloff:{id} op:{}", op_ref(g, c.op))
    }
}

/// The line that moves item `id`, now the `from`th row, to place `to`.
fn move_line(g: &StackGraph, c: &StackChain, id: u64, from: usize, to: usize) -> String {
    if c.port == SELECTION {
        format!(
            "selop.edit item:{} index:{from} position:{to}",
            op_ref(g, c.op)
        )
    } else {
        format!(
            "meshop.falloffMove falloff:{id} position:{to} op:{}",
            op_ref(g, c.op)
        )
    }
}

/// The line that takes the `index`th row (item `id`) out of chain `c`.
fn remove_line(g: &StackGraph, c: &StackChain, id: u64, index: usize) -> String {
    if c.port == SELECTION {
        format!(
            "selop.edit item:{} index:{index} remove:true",
            op_ref(g, c.op)
        )
    } else {
        format!("meshop.falloffUnlink falloff:{id} op:{}", op_ref(g, c.op))
    }
}

fn labels(port: &str) -> (&'static str, &'static str) {
    if port == SELECTION {
        ("Link Selection", "Unlink Selection")
    } else {
        ("Link Falloff", "Unlink Falloff")
    }
}

/// The chain a wire into `target`'s `port` belongs to: the step's own,
/// or the first one holding the row `target` stands for.
fn chain_of<'a>(g: &'a StackGraph, target: &StackNode, port: &str) -> Option<&'a StackChain> {
    let row = chain_id(port, &target.key);
    g.chains.iter().find(|c| {
        c.port == port
            && match row {
                Some(id) => c.ids.contains(&id),
                None => c.step == target.key,
            }
    })
}

/// Wiring chain item `source` into `target`'s `port` (a step's input
/// or a row's): it's linked on top, or right below that row (NG-283).
pub(crate) fn connect(g: &StackGraph, source: &StackNode, target: &StackNode, port: &str) -> Edit {
    let id = chain_id(port, &source.key).ok_or(format!(
        "Only a {port} item feeds a {port} input: {} isn't one",
        source.label
    ))?;
    let c =
        chain_of(g, target, port).ok_or(format!("{} isn't in a step's {port}s", target.label))?;
    if c.ids.contains(&id) {
        return Err(format!("{} is already in this {port} chain", source.label));
    }
    let mut lines = vec![link_line(g, c, id)];
    // Into a row's input: right below that row, which moves up one.
    if let Some(row) = chain_id(port, &target.key) {
        let at = c.ids.iter().position(|&r| r == row).expect("in the chain");
        lines.push(move_line(g, c, id, c.ids.len(), at));
    }
    Ok((labels(port).0.into(), lines))
}

/// Taking the wire from `from_node` into `target`'s `port` away unlinks
/// the row it comes from; the rows around it close up.
pub(crate) fn disconnect(g: &StackGraph, from_node: &str, target: &StackNode, port: &str) -> Edit {
    let id = chain_id(port, from_node).ok_or(format!("{from_node} isn't a {port} item"))?;
    let c = chain_of(g, target, port).ok_or(format!("Nothing is wired into {}", target.label))?;
    let index = c
        .ids
        .iter()
        .position(|&r| r == id)
        .ok_or(format!("No wire from {from_node} into {}", target.label))?;
    Ok((labels(port).1.into(), vec![remove_line(g, c, id, index)]))
}

/// The lines that unlink the chain items in `refs` from every chain of
/// the steps not in `gone_steps` (deleting a reference node, NG-12).
pub(crate) fn unlink_all(g: &StackGraph, refs: &[&str], gone_steps: &[u64]) -> Vec<String> {
    let mut lines = Vec::new();
    for c in g.chains.iter().filter(|c| !gone_steps.contains(&c.op)) {
        // Top row first, so the lower rows' indices still hold.
        for (i, id) in c.ids.iter().enumerate().rev() {
            if refs.contains(&chain_key(c.port, *id).as_str()) {
                lines.push(remove_line(g, c, *id, i));
            }
        }
    }
    lines
}

/// Whether `port` is a chain port.
pub(crate) fn is_chain(port: &str) -> bool {
    port == SELECTION || port == FALLOFF
}
