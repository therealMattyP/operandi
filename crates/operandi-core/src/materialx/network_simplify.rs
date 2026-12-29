//! A network with the steps that change nothing taken out, for renderers.
//! The shader tree's form spells everything out: a picture placed at 0
//! degrees and size 1 still turns and scales its UVs, and its alpha is a
//! second picture. OpenUSD's Storm pays for each node every time a wire
//! leads to it (`_GatherUpstreamNodes`, hdMtlx.cpp), and a graphics card
//! only takes so many pictures. USD export keeps the full form, which
//! reads back as layers.
//!
//! It works on top-level nodes with one output; the picture stays the same.
use super::network::{NetInput, NetNode, NetValue, Network};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

/// `net` with constant sums worked out, steps that do nothing skipped,
/// equal nodes written once, and nodes nothing reads left out.
pub fn simplify(net: &mut Network) {
    // Each round can open the way for another; it settles in a few.
    while round(net) | share(net) | one_picture_for_colour_and_alpha(net) {}
    prune(net);
}

/// Reads of the alpha of a picture that `solid` says has none, or a full
/// one, become 1. MaterialX doesn't say what a missing alpha is, and 3Delight
/// and Arnold take it as 0, so the layer it blends in is gone. A picture that ends at its edge
/// ("constant") keeps the read: its alpha is what ends it.
pub fn no_alpha_is_solid(net: &mut Network, solid: &dyn Fn(&NetValue) -> bool) {
    let covers = |n: &NetNode| {
        let ends =
            |k: &str| input(n, k).is_some_and(|i| i.value == NetValue::Text("constant".into()));
        n.graph.is_none()
            && n.id == "ND_image_color4"
            && !ends("uaddressmode")
            && !ends("vaddressmode")
            && input(n, "file").is_some_and(|f| solid(&f.value))
    };
    let pictures: BTreeSet<&str> = net
        .nodes
        .iter()
        .filter(|n| covers(n))
        .map(|n| n.name.as_str())
        .collect();
    let of_solid = |n: &NetNode| {
        n.graph.is_none()
            && n.id == "ND_extract_color4"
            && input(n, "index").is_some_and(|k| is_all(k, 3.))
            && input(n, "in").is_some_and(
                |i| matches!(&i.value, NetValue::Node(p) if pictures.contains(p.as_str())),
            )
    };
    let instead = net
        .nodes
        .iter()
        .filter(|n| of_solid(n))
        .map(|n| (n.name.clone(), NetValue::Text("1".into())))
        .collect();
    read_instead(net, &instead);
    // Its alpha reads are gone, so it's read for its colour alone.
    prune(net);
}

/// Whether the picture file at `path` covers what is under it everywhere: it
/// has no alpha, or one that is full in every pixel, which Arnold drops when
/// it converts the picture. `false` for one that can't be read. A file with
/// an alpha is read whole, once for each time it's saved.
pub fn covers_everything(path: &Path) -> bool {
    type Saved = (PathBuf, Option<SystemTime>);
    static KNOWN: Mutex<BTreeMap<Saved, bool>> = Mutex::new(BTreeMap::new());
    match super::network_pictures::kind(path) {
        None => return false,
        Some(kind) if !kind.has_alpha() => return true,
        Some(_) => {}
    }
    let saved = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let key = (path.to_owned(), saved);
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(full) = known().get(&key) {
        return *full;
    }
    let full = image::ImageReader::open(path)
        .ok()
        .and_then(|r| r.with_guessed_format().ok()?.decode().ok())
        .is_some_and(|picture| full_alpha(&picture));
    known().insert(key, full);
    full
}

fn full_alpha(picture: &image::DynamicImage) -> bool {
    use image::DynamicImage as D;
    match picture {
        D::ImageLumaA8(i) => i.pixels().all(|p| p[1] == u8::MAX),
        D::ImageRgba8(i) => i.pixels().all(|p| p[3] == u8::MAX),
        D::ImageLumaA16(i) => i.pixels().all(|p| p[1] == u16::MAX),
        D::ImageRgba16(i) => i.pixels().all(|p| p[3] == u16::MAX),
        D::ImageRgba32F(i) => i.pixels().all(|p| p[3] >= 1.0),
        _ => false,
    }
}

/// A value's numbers, when it is written out and in no colour space.
fn numbers(i: &NetInput) -> Option<Vec<f64>> {
    let NetValue::Text(t) = &i.value else {
        return None;
    };
    if i.colorspace.is_some() {
        return None;
    }
    t.split(',').map(|v| v.trim().parse().ok()).collect()
}

fn text(v: &[f64]) -> Option<NetValue> {
    v.iter().all(|x| x.is_finite()).then(|| {
        let v: Vec<String> = v.iter().map(f64::to_string).collect();
        NetValue::Text(v.join(", "))
    })
}

fn is_all(i: &NetInput, v: f64) -> bool {
    numbers(i).is_some_and(|n| n.iter().all(|x| *x == v))
}

fn input<'a>(n: &'a NetNode, name: &str) -> Option<&'a NetInput> {
    n.inputs.iter().find(|i| i.name == name)
}

/// The node's MaterialX category: "multiply" for `ND_multiply_color3FA`.
fn category(n: &NetNode) -> &str {
    let id = n.id.strip_prefix("ND_").unwrap_or(&n.id);
    id.split('_').next().unwrap_or(id)
}

/// The nodes by name.
type Nodes<'a> = HashMap<&'a str, &'a NetNode>;

/// The node wire `v` comes from.
fn source<'a>(nodes: &Nodes<'a>, v: &NetValue) -> Option<&'a NetNode> {
    match v {
        NetValue::Node(n) => nodes.get(n.as_str()).copied(),
        _ => None,
    }
}

/// Every wire from a node that can be read past now reads past it.
fn round(net: &mut Network) -> bool {
    let nodes: Nodes = net
        .nodes
        .iter()
        .filter(|n| n.graph.is_none())
        .map(|n| (n.name.as_str(), n))
        .collect();
    let mut instead = HashMap::new();
    let mut rewritten = HashMap::new();
    for n in nodes.values().filter(|n| n.outputs.is_empty()) {
        if let Some(v) = shortcut(&nodes, n) {
            instead.insert(n.name.clone(), v);
        } else if let Some(new) = as_number(&nodes, n) {
            rewritten.insert(n.name.clone(), new);
        }
    }
    let changed = !rewritten.is_empty();
    for n in &mut net.nodes {
        if let Some(new) = rewritten.remove(&n.name).filter(|_| n.graph.is_none()) {
            *n = new;
        }
    }
    read_instead(net, &instead) | changed
}

/// Points every top-level wire from a key of `instead` at its value.
fn read_instead(net: &mut Network, instead: &HashMap<String, NetValue>) -> bool {
    let mut changed = false;
    let inputs = net
        .nodes
        .iter_mut()
        .filter(|n| n.graph.is_none())
        .flat_map(|n| n.inputs.iter_mut())
        .chain(net.graphs.iter_mut().flat_map(|g| g.inputs.iter_mut()));
    for i in inputs {
        while let NetValue::Node(n) = &i.value
            && let Some(v) = instead.get(n)
        {
            i.value = v.clone();
            changed = true;
        }
    }
    changed
}

/// What reading `n` gives without it: a value, or a node it passes on.
fn shortcut(nodes: &Nodes, n: &NetNode) -> Option<NetValue> {
    let same = |i: &NetInput| (i.ty == n.ty && i.colorspace.is_none()).then(|| i.value.clone());
    match category(n) {
        cat @ ("add" | "subtract" | "multiply" | "divide" | "min" | "max") => {
            let (a, b) = (input(n, "in1")?, input(n, "in2")?);
            if let (Some(x), Some(y)) = (numbers(a), numbers(b)) {
                let sum: Vec<f64> = (0..x.len().max(y.len()))
                    .map(|k| {
                        let (x, y) = (x[k.min(x.len() - 1)], y[k.min(y.len() - 1)]);
                        match cat {
                            "add" => x + y,
                            "subtract" => x - y,
                            "multiply" => x * y,
                            "divide" => x / y,
                            "min" => x.min(y),
                            _ => x.max(y),
                        }
                    })
                    .collect();
                return text(&sum);
            }
            match cat {
                "add" if is_all(a, 0.) => same(b),
                "add" | "subtract" if is_all(b, 0.) => same(a),
                "multiply" if is_all(a, 1.) => same(b),
                "multiply" | "divide" if is_all(b, 1.) => same(a),
                "multiply" if is_all(a, 0.) => same(a),
                "multiply" if is_all(b, 0.) => same(b),
                _ => None,
            }
        }
        cat @ ("sin" | "cos") => {
            let v = numbers(input(n, "in")?)?;
            let f = if cat == "sin" { f64::sin } else { f64::cos };
            text(&v.into_iter().map(f).collect::<Vec<_>>())
        }
        "clamp" if n.ty == "float" => {
            let v = |k: &str| numbers(input(n, k)?)?.first().copied();
            let (x, low, high) = (v("in")?, v("low")?, v("high")?);
            text(&[x.max(low).min(high)])
        }
        "mix" => {
            let t = input(n, "mix")?;
            if is_all(t, 0.) {
                same(input(n, "bg")?)
            } else if is_all(t, 1.) {
                same(input(n, "fg")?)
            } else {
                None
            }
        }
        "convert" if n.id == "ND_convert_float_color3" => {
            let v = numbers(input(n, "in")?)?;
            text(&[v[0]; 3])
        }
        "extract" => {
            let k = numbers(input(n, "index")?)?.first().copied()? as usize;
            component(nodes, input(n, "in")?, k)
        }
        // A pair taken apart and put back together.
        "combine2" => {
            let whole = |name: &str, k: f64| {
                let e = source(nodes, &input(n, name)?.value)?;
                let of = input(e, "in")?;
                (category(e) == "extract" && is_all(input(e, "index")?, k)).then_some(of)
            };
            let (a, b) = (whole("in1", 0.)?, whole("in2", 1.)?);
            (a.value == b.value).then(|| same(a))?
        }
        _ => None,
    }
}

/// Component `k` of `of`, where that is a value or a node already there.
fn component(nodes: &Nodes, of: &NetInput, k: usize) -> Option<NetValue> {
    if let Some(v) = numbers(of) {
        return text(&[*v.get(k)?]);
    }
    let from = source(nodes, &of.value)?;
    match category(from) {
        "combine2" | "combine3" => Some(input(from, &format!("in{}", k + 1))?.value.clone()),
        "convert" if from.id == "ND_convert_float_color3" => Some(input(from, "in")?.value.clone()),
        _ => None,
    }
}

/// One component of a colour sum as the sum of that component, where both
/// sides have theirs at hand.
fn as_number(nodes: &Nodes, n: &NetNode) -> Option<NetNode> {
    if n.id != "ND_extract_color3" {
        return None;
    }
    let k = numbers(input(n, "index")?)?.first().copied()? as usize;
    let sum = source(nodes, &input(n, "in")?.value)?;
    let id = match sum.id.as_str() {
        "ND_add_color3" => "ND_add_float",
        "ND_subtract_color3" => "ND_subtract_float",
        "ND_multiply_color3" => "ND_multiply_float",
        _ => return None,
    };
    let side = |name: &str| {
        Some(NetInput {
            name: name.into(),
            ty: "float".into(),
            value: component(nodes, input(sum, name)?, k)?,
            colorspace: None,
        })
    };
    Some(NetNode {
        id: id.into(),
        inputs: vec![side("in1")?, side("in2")?],
        ..n.clone()
    })
}

/// Nodes that do the same to the same inputs become one.
fn share(net: &mut Network) -> bool {
    let mut first: HashMap<String, String> = HashMap::new();
    let mut instead = HashMap::new();
    for n in net.nodes.iter().filter(|n| n.graph.is_none()) {
        if !n.outputs.is_empty() || n.name == net.terminal {
            continue;
        }
        let key = format!("{} {:?}", n.id, n.inputs);
        match first.get(&key) {
            Some(same) => {
                instead.insert(n.name.clone(), NetValue::Node(same.clone()));
            }
            None => {
                first.insert(key, n.name.clone());
            }
        }
    }
    read_instead(net, &instead)
}

/// A picture read once for its colour and once for its alpha is read once,
/// with both.
fn one_picture_for_colour_and_alpha(net: &mut Network) -> bool {
    let alpha_only = |name: &str| {
        net.nodes.iter().all(|r| {
            r.inputs.iter().all(|i| {
                i.value != NetValue::Node(name.into())
                    || (r.id == "ND_extract_color4"
                        && input(r, "index").is_some_and(|k| is_all(k, 3.)))
            })
        })
    };
    // The same but for the file's colour space, which alpha doesn't have.
    // A colour for outside the picture is another type in each.
    let alike = |a: &NetNode, b: &NetNode| {
        a.inputs.len() == b.inputs.len()
            && a.inputs.iter().all(|i| {
                i.name != "default" && input(b, &i.name).is_some_and(|j| i.value == j.value)
            })
    };
    let pictures = |id: &'static str| {
        let at_top = net.nodes.iter().enumerate();
        at_top.filter(move |(_, n)| n.graph.is_none() && n.id == id)
    };
    let mut taken = BTreeSet::new();
    let mut pairs = Vec::new();
    for (c, colour) in pictures("ND_image_color3") {
        let found = pictures("ND_image_color4")
            .find(|(a, n)| !taken.contains(a) && alike(colour, n) && alpha_only(&n.name));
        if let Some((a, _)) = found {
            taken.insert(a);
            pairs.push((c, a));
        }
    }
    for (c, a) in &pairs {
        net.nodes[*a].inputs = std::mem::take(&mut net.nodes[*c].inputs);
        net.nodes[*c].id = "ND_convert_color4_color3".into();
        net.nodes[*c].inputs = vec![NetInput {
            name: "in".into(),
            ty: "color4".into(),
            value: NetValue::Node(net.nodes[*a].name.clone()),
            colorspace: None,
        }];
    }
    !pairs.is_empty()
}

/// Leaves out the top-level nodes neither the surface nor a graph reads.
pub(super) fn prune(net: &mut Network) {
    let mut used = BTreeSet::from([net.terminal.clone()]);
    let mut todo = vec![net.terminal.clone()];
    let wire = |i: &NetInput| match &i.value {
        NetValue::Node(n) | NetValue::NodeOutput(n, _) => Some(n.clone()),
        _ => None,
    };
    for g in &net.graphs {
        for n in g.inputs.iter().filter_map(wire) {
            if used.insert(n.clone()) {
                todo.push(n);
            }
        }
    }
    while let Some(name) = todo.pop() {
        let node = net
            .nodes
            .iter()
            .find(|n| n.graph.is_none() && n.name == name);
        for n in node.iter().flat_map(|n| n.inputs.iter()).filter_map(wire) {
            if used.insert(n.clone()) {
                todo.push(n);
            }
        }
    }
    net.nodes
        .retain(|n| n.graph.is_some() || used.contains(&n.name));
}
