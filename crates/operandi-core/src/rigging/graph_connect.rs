//! The rig level's connect rules (node graph 1.9, NG-22, NG-34, NG-403):
//! the command line that joins an output port to an input port, or the
//! reason it can't. The Schematic's wire drop and the
//! `operandi.graph.canConnect` query both read it, so they refuse with
//! the same words.

use crate::rig_schematic::{self, Schematic, WORLD, driver_projection};
use crate::rigging::composed_ports;
use crate::schematic_layout::ADD;

/// `model` with a node for each item end in `ends` it lacks. An item no
/// rig piece touches yet still has a node on a page (SC-10), so a script
/// can wire it as a drop on the canvas can.
pub fn with_item_ends(mut model: Schematic, scene: &crate::Scene, ends: &[&str]) -> Schematic {
    for end in ends {
        let id = end.strip_prefix("item:").and_then(|i| i.parse().ok());
        if let Some(id) = id
            && !model.nodes.iter().any(|n| n.key == *end)
            && let Some(node) = crate::schematic_pages::item_node(scene, id)
        {
            model.nodes.push(node);
        }
    }
    model
}

/// The line that joins an output port to an input port, or why not.
pub fn connect_line(
    s: &Schematic,
    from: &str,
    from_port: &str,
    to: &str,
    to_port: &str,
) -> Result<String, String> {
    let node = |k: &str| s.nodes.iter().find(|n| n.key == k);
    let (Some(a), Some(b)) = (node(from), node(to)) else {
        return Err("That node is gone".into());
    };
    if driver_projection::parse(from).is_some() || driver_projection::parse(to).is_some() {
        return kit_driver_line(a, from_port, b, to_port);
    }
    let refused = composed_ports::blocked(s, from, from_port, true)
        .or_else(|| composed_ports::blocked(s, to, to_port, false));
    if let Some(why) = refused {
        return Err(why);
    }
    match (a.piece, b.piece) {
        // A channel into a modifier input (or a link's driver).
        (false, true) => {
            if from_port == WORLD || from_port == ADD {
                return Err("Pick one of the item's channels to wire".into());
            }
            if b.kind.as_deref().is_some_and(|k| k.starts_with("mod.")) {
                Ok(format!(
                    "operandi.rig.modifierSet piece:{} inputs:{to_port}={}:{from_port}",
                    b.id, a.id
                ))
            } else {
                Err("Wire constraints from the Rig menu (Animate > Constrain)".into())
            }
        }
        // A modifier's output into an item channel.
        (true, false) => {
            if !a.kind.as_deref().is_some_and(|k| k.starts_with("mod.")) {
                return Err("That piece's output is its item's world".into());
            }
            if to_port == WORLD {
                return Err("Pick a channel to drive".into());
            }
            Ok(format!(
                "operandi.rig.modifierSet piece:{} output:{}:{to_port}",
                a.id, b.id
            ))
        }
        // Channel to channel: a direct link (RG-50).
        (false, false) => {
            if [from_port, to_port].contains(&WORLD) {
                return Err("Link channels, not worlds".into());
            }
            Ok(format!(
                "operandi.rig.linkAdd driven:{}:{to_port} driver:{}:{from_port}",
                b.id, a.id
            ))
        }
        (true, true) => Err("Wire pieces through an item's channels".into()),
    }
}

// UIC-160: releasing a wire records the same command as scripts.
fn kit_driver_line(
    from: &rig_schematic::Node,
    from_port: &str,
    to: &rig_schematic::Node,
    to_port: &str,
) -> Result<String, String> {
    let source = driver_projection::parse(&from.key).ok_or("Start at a kit driver output")?;
    let target = driver_projection::parse(&to.key).ok_or("Drop on a kit driver input")?;
    let output = from
        .outputs
        .iter()
        .position(|port| port == from_port)
        .ok_or("Driver output is gone")?;
    let input = to
        .inputs
        .iter()
        .position(|port| port == to_port)
        .ok_or("Driver input is gone")?;
    Ok(format!(
        "operandi.kit.driverWire source:{} sourceSlot:{} output:{output} target:{} targetSlot:{} input:{input}",
        source.item, source.slot, target.item, target.slot,
    ))
}
