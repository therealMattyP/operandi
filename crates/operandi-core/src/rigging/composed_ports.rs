//! Composed ports on the rig Schematic (NG-27..29b, NG-120..123): `pos` and
//! its `pos.X`, `pos.Y`, `pos.Z`; a colour and its `.R`, `.G`, `.B`.
//!
//! - **Whole wires.** The rig links numbers, so linking `pos` to `pos` makes
//!   three links. When each part of one port drives the same part of
//!   another, the three show, cut and delete as one wire between the whole
//!   ports ([`gather`]; Sylvain, 2026-12-26). Nothing new is saved.
//! - **Rows.** A composed port shows closed (one row) or open (a row per
//!   part under it), a layout choice kept with the page
//!   (`operandi.graph.split`, NG-28). Until one is made, a port is open
//!   when one of its parts has a wire (NG-29c).
//! - **Blocking.** While a side has a whole wire, its parts take no wire
//!   there ([`blocked`], NG-29a).
//!
//! A world matrix has no rows of its own yet: its parts aren't channels a
//! link can drive.
use super::rig_port_types::item_channel_type;
use super::rig_schematic::{Node, Schematic, Wire, value_w};
use super::schematic_layout::Metrics;
use super::schematic_pages::{self, PageId, Placement};
use crate::nodes::graph_model::PortType;
use crate::{Editor, Scene};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

const XYZ: [&str; 3] = ["X", "Y", "Z"];
const RGB: [&str; 3] = ["R", "G", "B"];

/// The parts a port of this type opens into; none for a plain port.
fn parts(ty: &PortType) -> &'static [&'static str] {
    match ty {
        PortType::Vector3 => &XYZ,
        PortType::Color3 => &RGB,
        _ => &[],
    }
}

/// `pos.X` as its composed port and its part, by its name alone.
pub fn split(port: &str) -> Option<(&str, &str)> {
    let (whole, part) = port.rsplit_once('.')?;
    (XYZ.contains(&part) || RGB.contains(&part)).then_some((whole, part))
}

/// The composed port in `list` that `port` is a part of.
pub fn head<'a>(list: &'a [String], port: &str) -> Option<&'a str> {
    let (whole, _) = split(port)?;
    list.iter().find(|p| *p == whole).map(String::as_str)
}

/// Whether a node lists `port`, itself or inside a composed port.
pub fn lists(list: &[String], port: &str) -> bool {
    list.iter().any(|p| p == port) || head(list, port).is_some()
}

/// An item node's composed ports.
pub fn composed(scene: &Scene, n: &Node) -> Vec<String> {
    if n.piece || !n.key.starts_with("item:") {
        return Vec::new();
    }
    let ports: BTreeSet<&String> = n.inputs.iter().chain(&n.outputs).collect();
    ports
        .into_iter()
        .filter(|p| !parts(&item_channel_type(scene, n.id, p)).is_empty())
        .cloned()
        .collect()
}

/// The ports groups and nodegraph ports name, `node|channel`: a wire they
/// hold by one part stays one part's wire, so they keep their own.
fn held(scene: &Scene) -> BTreeSet<String> {
    let rig = &scene.animation.rig;
    let mut out = BTreeSet::new();
    for p in rig.graph_groups.iter().flat_map(|g| &g.ports) {
        out.extend(p.source.iter().chain(&p.feeds).chain(&p.targets).cloned());
    }
    for p in &rig.graph_ports {
        out.insert(format!("{}|{}", p.node, p.channel));
        out.extend(p.instances.iter().flat_map(|i| &i.feeds).cloned());
    }
    out
}

/// Replaces three links between the same parts of two composed ports by
/// one wire between the ports, named after the first link's piece
/// (`rig_commands::unwire` takes all three off).
pub(super) fn gather(scene: &Scene, model: &mut Schematic) {
    type Ends = (String, String, String, String);
    let mut found: BTreeMap<Ends, Vec<(String, usize)>> = BTreeMap::new();
    for (i, w) in model.wires.iter().enumerate() {
        let items = w.from.starts_with("item:") && w.to.starts_with("item:");
        let (Some((a, p)), Some((b, q))) = (split(&w.from_port), split(&w.to_port)) else {
            continue;
        };
        if items && p == q && !w.locked {
            let ends = (w.from.clone(), a.into(), w.to.clone(), b.into());
            found.entry(ends).or_default().push((p.to_owned(), i));
        }
    }
    found.retain(|_, links| links.len() == XYZ.len());
    if found.is_empty() {
        return;
    }
    let held = held(scene);
    let type_of = |node: &str, port: &str| {
        let id = node.strip_prefix("item:").and_then(|i| i.parse().ok());
        id.map(|id| item_channel_type(scene, id, port))
    };
    let mut gone = BTreeSet::new();
    let mut whole: Vec<(usize, Wire)> = Vec::new();
    for ((from, a, to, b), links) in found {
        let same = |node: &str, port: &str| {
            let names = type_of(node, port).map_or(&[][..], |ty| parts(&ty));
            names.len() == links.len() && links.iter().all(|(p, _)| names.contains(&p.as_str()))
        };
        let kept = links.iter().any(|(p, _)| {
            held.contains(&format!("{from}|{a}.{p}")) || held.contains(&format!("{to}|{b}.{p}"))
        });
        if kept || !same(&from, &a) || !same(&to, &b) {
            continue;
        }
        let first = links[0].1;
        let wire = Wire {
            from_port: a,
            to_port: b,
            ..model.wires[first].clone()
        };
        gone.extend(links.iter().map(|(_, i)| *i));
        whole.push((first, wire));
    }
    let old = std::mem::take(&mut model.wires);
    for (i, w) in old.into_iter().enumerate() {
        if let Some((_, wire)) = whole.iter().find(|(first, _)| *first == i) {
            model.wires.push(wire.clone());
        } else if !gone.contains(&i) {
            model.wires.push(w);
        }
    }
    for (_, w) in &whole {
        land(model, (&w.from, &w.from_port), true);
        land(model, (&w.to, &w.to_port), false);
    }
}

/// Gives a node the composed port a whole wire is on, in place of the
/// parts no other wire uses.
fn land(model: &mut Schematic, (node, port): (&str, &str), output: bool) {
    let wires = &model.wires;
    let wired = |p: &str| {
        wires.iter().any(|w| {
            if output {
                w.from == node && w.from_port == p
            } else {
                w.to == node && w.to_port == p
            }
        })
    };
    let Some(n) = model.nodes.iter_mut().find(|n| n.key == node) else {
        return;
    };
    let list = if output {
        &mut n.outputs
    } else {
        &mut n.inputs
    };
    let part = |p: &str| split(p).is_some_and(|(whole, _)| whole == port);
    if !list.iter().any(|p| p == port) {
        let at = list.iter().position(|p| part(p)).unwrap_or(list.len());
        list.insert(at, port.to_owned());
    }
    list.retain(|p| !part(p) || wired(p));
}

/// Why `port` takes no wire on that side of `node`: its composed port has
/// a whole wire there (NG-29a).
pub fn blocked(model: &Schematic, node: &str, port: &str, output: bool) -> Option<String> {
    let (whole, _) = split(port)?;
    let taken = model.wires.iter().any(|w| {
        if output {
            w.from == node && w.from_port == whole
        } else {
            w.to == node && w.to_port == whole
        }
    });
    taken.then(|| blocked_by(port, whole))
}

/// The refusal's words.
pub fn blocked_by(port: &str, whole: &str) -> String {
    format!(
        "{port} is part of {whole}, which has a whole wire on that side: cut it to wire its parts"
    )
}

/// The wires a new wire into `port` of `node` replaces: the one there, or
/// those into its parts (NG-29a, NG-31). Locked wires don't count.
pub fn replaced<'a>(model: &'a Schematic, node: &str, port: &str) -> Vec<&'a Wire> {
    let hit = |w: &&Wire| {
        let part = split(&w.to_port).is_some_and(|(whole, _)| whole == port);
        w.to == node && !w.locked && (w.to_port == port || part)
    };
    model.wires.iter().filter(hit).collect()
}

/// `n` with every composed port closed: parts whose composed port is on
/// the same side have no row or dot of their own.
pub fn closed(n: &Node) -> Node {
    let mut n = n.clone();
    for list in [&mut n.inputs, &mut n.outputs] {
        let all = list.clone();
        list.retain(|p| head(&all, p).is_none());
    }
    n
}

/// Whether composed port `port` shows its parts on `n`.
pub fn is_open(n: &Node, port: &str) -> bool {
    let mut listed = n.inputs.iter().chain(&n.outputs);
    n.composed.iter().any(|p| p == port)
        && [&n.inputs, &n.outputs]
            .iter()
            .any(|l| l.iter().any(|p| p == port))
        && listed.any(|p| {
            let side = if n.inputs.contains(p) {
                &n.inputs
            } else {
                &n.outputs
            };
            head(side, p) == Some(port)
        })
}

/// Lists the parts of a page's open composed ports under them, and takes
/// the closed ones' off. `ws`: the saved page, whose choices count.
pub(super) fn show(scene: &Scene, ws: Option<u64>, full: &Schematic, s: &mut Schematic) {
    let pages = &scene.animation.rig.workspaces;
    let page = ws.and_then(|ws| pages.iter().find(|w| w.id == ws));
    for n in s.nodes.iter_mut().filter(|n| !n.composed.is_empty()) {
        let place = page.and_then(|w| w.nodes.iter().find(|p| p.key == n.key));
        let wired = |whole: &str| {
            let on = |port: &str| split(port).is_some_and(|(w, _)| w == whole);
            full.wires
                .iter()
                .any(|w| (w.from == n.key && on(&w.from_port)) || (w.to == n.key && on(&w.to_port)))
        };
        let open: BTreeSet<String> = n
            .composed
            .iter()
            .filter(|p| {
                let chosen = place.and_then(|place| place.split.get(*p).copied());
                chosen.unwrap_or_else(|| wired(p))
            })
            .cloned()
            .collect();
        let shut = closed(n);
        for (list, now) in [(&mut n.inputs, shut.inputs), (&mut n.outputs, shut.outputs)] {
            list.clear();
            for p in now {
                let ty = item_channel_type(scene, n.id, &p);
                let names = parts(&ty).iter().filter(|_| open.contains(&p));
                let rows: Vec<String> = names.map(|part| format!("{p}.{part}")).collect();
                list.push(p);
                list.extend(rows);
            }
        }
        n.value_w = value_w(scene, n);
    }
}

/// Whether any page keeps a composed port open or closed.
pub(crate) fn has_split_ports(scene: &Scene) -> bool {
    let mut pages = scene.animation.rig.workspaces.iter();
    pages.any(|w| w.nodes.iter().any(|n| !n.split.is_empty()))
}

/// `operandi.graph.split`: opens or closes composed ports of nodes on a
/// page, one undo step: `port` alone, or every one.
pub fn run(
    e: &mut Editor,
    _: &str,
    a: &Map<String, Value>,
) -> Result<Option<crate::Command>, String> {
    let ws = schematic_pages::workspace_arg(e, a)?;
    let keys = schematic_pages::node_keys(e, a)?
        .filter(|k| !k.is_empty())
        .ok_or("Give nodes (item node keys, comma-separated: item:3,item:7)")?;
    let port = a
        .get("port")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty());
    let view = schematic_pages::page(&e.scene, PageId::Saved(ws), &Metrics::default());
    let mut found: Vec<(&String, String, bool)> = Vec::new();
    for k in &keys {
        let n = view.schematic.nodes.iter().find(|n| &n.key == k);
        let n = n.ok_or_else(|| format!("{k} isn't on workspace {ws}"))?;
        let ports = n.composed.iter().filter(|p| port.is_none_or(|q| *p == q));
        found.extend(ports.map(|p| (k, p.clone(), is_open(n, p))));
    }
    if found.is_empty() {
        return Err(match port {
            Some(p) => format!("{p} isn't a composed port there"),
            None => "No composed port there".into(),
        });
    }
    let on = match a.get("on").and_then(Value::as_str).unwrap_or("toggle") {
        "true" => true,
        "false" => false,
        "toggle" => !found.iter().all(|(_, _, open)| *open),
        other => return Err(format!("on is true, false or toggle, not \"{other}\"")),
    };
    let label = if on { "Open Port" } else { "Close Port" };
    e.anim_step(label, |e| {
        let w = schematic_pages::workspace_mut(&mut e.scene, ws);
        let mut changed = false;
        for (k, p, _) in found.iter().filter(|(_, _, open)| *open != on) {
            let at = match w.nodes.iter().position(|n| &n.key == *k) {
                Some(at) => at,
                // A node laid out but never saved gets its place now.
                None => {
                    let [x, y] = view.positions[*k];
                    w.nodes.push(Placement {
                        key: (*k).clone(),
                        x,
                        y,
                        ..Default::default()
                    });
                    w.nodes.len() - 1
                }
            };
            w.nodes[at].split.insert(p.clone(), on);
            changed = true;
        }
        Ok(changed)
    })?;
    Ok(None)
}

#[cfg(test)]
#[path = "composed_ports_tests.rs"]
mod tests;
