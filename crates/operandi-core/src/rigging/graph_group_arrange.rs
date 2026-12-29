//! Arrange with groups (NG-212c, NG-212d): each group is laid out inside
//! first, its inputs upstream and outputs downstream, then placed as one
//! block the size of its frame. Nested groups do the same, innermost
//! first. Members never leave their group.
//!
//! A frame's room round its members is worked out here, with the sizes
//! the Schematic draws it with, so a block is exactly as big as the
//! frame that will be drawn round it.

use crate::Scene;
use crate::rig_schematic::{Node, Schematic, Wire};
use crate::rigging::graph_groups::{self, PortView};
use crate::schematic_layout::{self, Metrics};
use std::collections::{BTreeMap, BTreeSet};

/// The room a frame's title chip takes outside it, in page units: above
/// it, or on its left when the flow runs down.
pub const HEADER_H: f32 = 22.;
/// The room round the members on the sides without ports, in page units.
pub const MARGIN: f32 = 14.;
/// The room between a bank and the members (Sylvain, 2026-12-16): twice
/// a wire's least reach out of a port (the Schematic's wire spread, 40),
/// so a wire from a bank to a member beside it bends once instead of
/// folding into a Z.
pub const BANK_ROOM: f32 = 80.;
/// A port bank's room (NG-127e): beside the name, on each side, for its
/// dot; an average character's width; in a downward flow the bank's
/// height and the gap between two names. In page units.
pub const BANK_PAD: f32 = 14.;
pub const CHAR_W: f32 = 6.5;
pub const BANK_ROW: f32 = 34.;
pub const BANK_GAP: f32 = 12.;
/// The step between two ports along a side bank, in page units.
pub const PORT_STEP: f32 = 20.;
/// A bank's least depth, so a frame with no ports on a side still has
/// one to drop a wire on (Sylvain, 2026-12-16), in page units.
pub const BANK_MIN: f32 = 20.;

/// The room an open frame takes round its members' box, in page units,
/// laid along the flow: `left` and `right` upstream and downstream,
/// `top` and `bottom` across it (on the page when the flow runs down,
/// `left` is the room above the members).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Room {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// The frame's least size across the flow, for the busier bank's
    /// ports.
    pub min_h: f32,
}

fn widest(set: &[PortView]) -> f32 {
    set.iter()
        .map(|q| q.label.chars().count() as f32 * CHAR_W)
        .fold(0., f32::max)
}

/// A bank's depth (NG-127e): the longest name with a dot on each side.
pub fn bank_depth(set: &[PortView], vertical: bool) -> f32 {
    match (set.is_empty(), vertical) {
        (true, _) => BANK_MIN,
        (false, false) => widest(set) + 2. * BANK_PAD,
        (false, true) => BANK_ROW,
    }
}

/// The step between two ports along a bank.
pub fn bank_step(p: &graph_groups::Ports, vertical: bool) -> f32 {
    if vertical {
        widest(&p.inputs).max(widest(&p.outputs)) + BANK_GAP
    } else {
        PORT_STEP
    }
}

/// The room between a bank and the members: a wire's bend when it has
/// ports, else the plain margin.
pub fn bank_room(set: &[PortView]) -> f32 {
    if set.is_empty() { MARGIN } else { BANK_ROOM }
}

/// About how long an open frame's title chip named `title` is along the
/// flow (NG-127f), in page units: its fold mark, name and go-in mark with
/// their gaps and padding, as the Schematic draws it.
pub fn chip_length(title: &str) -> f32 {
    const MARKS: f32 = 50.;
    const CHAR: f32 = 12. * 0.58;
    MARKS + CHAR * title.chars().count() as f32
}

/// Group `id`'s open frame room along the flow (NG-127e): left to right,
/// or top to bottom when `vertical`. Its title chip lies along the flow
/// too, across from the frame's first side.
pub fn room(scene: &Scene, model: &Schematic, id: u64, vertical: bool) -> Room {
    let p = graph_groups::ports(scene, model, id);
    let need = p.inputs.len().max(p.outputs.len()) as f32 * bank_step(&p, vertical);
    let (din, dout) = (
        bank_depth(&p.inputs, vertical) + bank_room(&p.inputs),
        bank_depth(&p.outputs, vertical) + bank_room(&p.outputs),
    );
    if vertical {
        Room {
            left: din,
            top: HEADER_H + MARGIN,
            right: dout,
            bottom: MARGIN,
            min_h: HEADER_H + need,
        }
    } else {
        Room {
            left: din,
            top: HEADER_H + MARGIN,
            right: dout,
            bottom: MARGIN,
            min_h: HEADER_H + need + 2. * MARGIN,
        }
    }
}

/// What Arrange works from.
struct Ctx<'a> {
    scene: &'a Scene,
    model: &'a Schematic,
    m: &'a Metrics,
    /// Every node on the page being arranged.
    keys: &'a BTreeSet<String>,
    /// How the page draws its nodes.
    shape: Shape,
    /// Sizes the caller knows better, `[width, height]` in page units: an
    /// unfolded Mesh Stack's frame, arranged as one block (NG-212h).
    sizes: &'a Sizes,
}

/// Node sizes by key, `[width, height]` in page units.
pub type Sizes = BTreeMap<String, [f32; 2]>;

/// How the page being arranged draws its nodes (NG-212a: Arrange follows
/// their real sizes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    /// The flow runs down the page: laid out along it, then turned.
    pub vertical: bool,
    /// Nodes are drawn compact (NG-75).
    pub compact: bool,
    /// The smallest gap between two nodes (NG-212f), in page units;
    /// `None` is [`SAFE_ZONE`].
    pub safe: Option<f32>,
    /// The nodes show + IN / + OUT buttons beside them (a rig page, not a
    /// Mesh Stack's nodes): the gap across the flow keeps room for them
    /// (NG-212f, Sylvain 2026-12-20).
    pub buttons: bool,
}

impl Shape {
    /// The smallest gap between two nodes along the flow.
    pub fn safe_zone(&self) -> f32 {
        self.safe.unwrap_or(SAFE_ZONE)
    }

    /// The smallest gap between two nodes across the flow: the safe zone,
    /// plus the room the + buttons take beside a node when there are some
    /// (NG-212f).
    pub fn across_gap(&self) -> f32 {
        self.safe_zone()
            + if self.buttons {
                plus_room(self.vertical)
            } else {
                0.
            }
    }
}

/// The room a node's + IN / + OUT buttons take beside it, in page units
/// (NG-115, NG-212f; the mockup's `plusRoom`): under the node in a
/// horizontal flow, the pill's 5-point gap, its 7-point circle twice and
/// 3 points of pill each side; on its right in a vertical flow, the gap,
/// the circle, 3 points of pill, the word "OUT" with its 4-point space
/// (26) and 8 points of pill at the end.
pub fn plus_room(vertical: bool) -> f32 {
    const GAP: f32 = 5.;
    const CIRCLE: f32 = 14.;
    const PAD: f32 = 3.;
    const WORD: f32 = 26.;
    const PAD_END: f32 = 8.;
    if vertical {
        GAP + CIRCLE + PAD + WORD + PAD_END
    } else {
        GAP + CIRCLE + 2. * PAD
    }
}

/// The safe zone's default, in page units (NG-212f, Sylvain 2026-12-13).
pub const SAFE_ZONE: f32 = 24.;
/// The extra room between columns, past twice the safe zone, for the
/// wires' curves, in page units (NG-212f).
const CURVE_ROOM: f32 = 8.;

impl Ctx<'_> {
    /// Node `key`'s size along the flow and across it.
    fn node_size(&self, key: &str) -> [f32; 2] {
        let node = self.model.nodes.iter().find(|n| n.key == key);
        let size = match node {
            _ if let Some(s) = self.sizes.get(key) => *s,
            Some(n) if self.shape.compact => schematic_layout::compact_size(n, self.shape.vertical),
            Some(n) => schematic_layout::expanded_size(n, self.m),
            None => [self.m.node_w, self.m.head_h + self.m.row_h + 6.],
        };
        if self.shape.vertical {
            [size[1], size[0]]
        } else {
            size
        }
    }
}

/// A laid-out inside: each node's place from the box's top-left, and the
/// box's size.
struct Inside {
    places: BTreeMap<String, [f32; 2]>,
    size: [f32; 2],
}

/// The page's nodes inside group `id`, at any depth.
fn members_of<'a>(c: &'a Ctx<'a>, id: u64) -> impl Iterator<Item = &'a String> + 'a {
    c.keys
        .iter()
        .filter(move |k| graph_groups::inside(c.scene, k, id))
}

/// Whether every node of group `id` on the page is in `chosen`, and it
/// has at least one.
fn whole(c: &Ctx, id: u64, chosen: &BTreeSet<String>) -> bool {
    let mut any = false;
    for k in members_of(c, id) {
        if !chosen.contains(k) {
            return false;
        }
        any = true;
    }
    any
}

/// Where `key` is arranged: its outermost group that is wholly chosen
/// (`group:<id>`, placed as one block), or itself; and the group that
/// thing sits in.
fn unit_of(c: &Ctx, key: &str, chosen: &BTreeSet<String>) -> (String, Option<u64>) {
    let chain = graph_groups::ancestors(c.scene, key);
    match chain.iter().rev().find(|g| whole(c, **g, chosen)) {
        Some(g) => (
            graph_groups::group_key(*g),
            graph_groups::group(c.scene, *g).and_then(|x| x.parent),
        ),
        None => (key.to_owned(), chain.first().copied()),
    }
}

/// The thing `node` belongs to among `units` (itself, or a group round
/// it), if any.
fn unit_for<'u>(c: &Ctx, node: &str, units: &'u BTreeSet<String>) -> Option<&'u String> {
    if let Some(u) = units.get(node) {
        return Some(u);
    }
    graph_groups::ancestors(c.scene, node)
        .into_iter()
        .find_map(|g| units.get(&graph_groups::group_key(g)))
}

/// A stand-in node: a group's block, or the inside's way in or out.
fn stand_in(key: String) -> Node {
    Node {
        key,
        label: String::new(),
        id: 0,
        piece: false,
        kind: None,
        detail: None,
        inputs: vec![],
        outputs: vec![],
        broken: false,
        column: 1,
        value_w: 0.,
        composed: Vec::new(),
    }
}

/// The inside's way in and out (NG-212c): stand-ins wired to the members
/// fed from outside and to those feeding outside, so inputs land
/// upstream and outputs downstream. Dropped once laid out.
const WAY_IN: &str = "#in";
const WAY_OUT: &str = "#out";

/// `units` (nodes and group blocks, all in one group or at the top) laid
/// out by data flow; with `edges`, the inside of group `edges` connects
/// through its way in and out.
fn lay_out(c: &Ctx, units: &BTreeSet<String>, edges: bool) -> Inside {
    let mut s = Schematic::default();
    let mut sizes: BTreeMap<String, [f32; 2]> = BTreeMap::new();
    let mut insides: BTreeMap<String, (Inside, Room)> = BTreeMap::new();
    for u in units {
        match graph_groups::parse_key(u) {
            Some(id) => {
                let inner: BTreeSet<String> = direct_units(c, id);
                let inside = lay_out(c, &inner, true);
                let r = match c.sizes.get(u) {
                    // A closed group (Node graph 1.11): a node-sized block,
                    // its members gathered at its corner, where the app
                    // draws the closed box.
                    Some(size) => {
                        sizes.insert(u.clone(), *size);
                        Room::default()
                    }
                    None => {
                        let r = room(c.scene, c.model, id, c.shape.vertical);
                        let h = (inside.size[1] + r.top + r.bottom).max(r.min_h);
                        // A name longer than its frame keeps its room.
                        let name = graph_groups::group(c.scene, id).map_or("", |g| &g.name);
                        let w = (inside.size[0] + r.left + r.right).max(chip_length(name));
                        sizes.insert(u.clone(), [w, h]);
                        r
                    }
                };
                s.nodes.push(stand_in(u.clone()));
                insides.insert(u.clone(), (inside, r));
            }
            None => {
                match c.model.nodes.iter().find(|n| &n.key == u) {
                    Some(n) => s.nodes.push(n.clone()),
                    None => s.nodes.push(stand_in(u.clone())),
                }
                // Its real size, turned along the flow; its wires leave
                // its middle.
                if c.shape.vertical || c.shape.compact || c.sizes.contains_key(u) {
                    sizes.insert(u.clone(), c.node_size(u));
                }
            }
        }
    }
    for w in &c.model.wires {
        let (a, b) = (unit_for(c, &w.from, units), unit_for(c, &w.to, units));
        let (from, to) = match (a, b) {
            (Some(a), Some(b)) if a != b => (a.clone(), b.clone()),
            (Some(a), None) if edges => (a.clone(), WAY_OUT.to_owned()),
            (None, Some(b)) if edges => (WAY_IN.to_owned(), b.clone()),
            _ => continue,
        };
        s.wires.push(Wire {
            from,
            to,
            ..w.clone()
        });
    }
    // The way in and out only when wired: a lone stand-in would take a
    // place in the row of unwired nodes (NG-212g).
    for key in [WAY_IN, WAY_OUT] {
        if s.wires.iter().any(|w| w.from == key || w.to == key) {
            s.nodes.push(stand_in(key.to_owned()));
            sizes.insert(key.to_owned(), [1., 1.]);
        }
    }
    let l = schematic_layout::layout_sized(&s, c.m, &sizes);
    let mut places = BTreeMap::new();
    for (k, p) in l.positions {
        if k == WAY_IN || k == WAY_OUT {
            continue;
        }
        match insides.remove(&k) {
            Some((inside, r)) => {
                for (m, q) in inside.places {
                    places.insert(m, [p[0] + r.left + q[0], p[1] + r.top + q[1]]);
                }
                places.insert(k, p);
            }
            None => {
                places.insert(k, p);
            }
        }
    }
    let size = normalise(c, &mut places, &sizes);
    places.retain(|k, _| graph_groups::parse_key(k).is_none());
    Inside { places, size }
}

/// Moves `places` so their box starts at the origin; returns its size.
fn normalise(
    c: &Ctx,
    places: &mut BTreeMap<String, [f32; 2]>,
    sizes: &BTreeMap<String, [f32; 2]>,
) -> [f32; 2] {
    let size_of = |k: &str| sizes.get(k).copied().unwrap_or_else(|| c.node_size(k));
    let mut lo = [f32::MAX; 2];
    let mut hi = [f32::MIN; 2];
    for (k, p) in places.iter() {
        let s = size_of(k);
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i] + s[i]);
        }
    }
    if lo[0] == f32::MAX {
        return [0., 0.];
    }
    for p in places.values_mut() {
        *p = [p[0] - lo[0], p[1] - lo[1]];
    }
    [hi[0] - lo[0], hi[1] - lo[1]]
}

/// What sits directly in group `id` on the page: its own nodes and the
/// groups inside it that have nodes there.
fn direct_units(c: &Ctx, id: u64) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for k in members_of(c, id) {
        let chain = graph_groups::ancestors(c.scene, k);
        let at = chain.iter().position(|g| *g == id).unwrap_or(0);
        match at.checked_sub(1).map(|i| chain[i]) {
            Some(child) => out.insert(graph_groups::group_key(child)),
            None => out.insert(k.clone()),
        };
    }
    out
}

/// One lot laid out together: the group it sits in (none: the top of the
/// level) and what it holds.
pub struct Lot {
    pub group: Option<u64>,
    /// Each node's place, the lot's box starting at the origin.
    pub places: BTreeMap<String, [f32; 2]>,
}

/// `chosen` laid out with their groups as blocks (NG-212c). Groups whose
/// nodes on the page are all chosen go as blocks; chosen members of a
/// group that isn't are laid out inside it, as their own lot (NG-212d).
/// `page` is every node on the page, drawn as `shape` says.
pub fn lots(
    (scene, model): (&Scene, &Schematic),
    page: &BTreeSet<String>,
    chosen: &BTreeSet<String>,
    m: &Metrics,
    shape: Shape,
) -> Vec<Lot> {
    lots_sized((scene, model), (page, chosen), m, shape, &Sizes::new())
}

/// [`lots`], with the sizes of some nodes given (`sizes`, page units):
/// an unfolded Mesh Stack's frame goes as one block of its size
/// (NG-212h).
pub fn lots_sized(
    (scene, model): (&Scene, &Schematic),
    (page, chosen): (&BTreeSet<String>, &BTreeSet<String>),
    m: &Metrics,
    shape: Shape,
    sizes: &Sizes,
) -> Vec<Lot> {
    // Packed as close as the safe zone allows (NG-212f): columns two
    // safe zones and a little curve room apart; across the flow nodes one
    // safe zone apart, plus the + buttons' room on a rig page, and no gap
    // wider than that plus one safe zone. Separate wired groups keep the
    // same gap across.
    let safe = shape.safe_zone();
    let across = shape.across_gap();
    let m = &Metrics {
        gap_x: 2. * safe + CURVE_ROOM,
        gap_y: across,
        group_gap: across,
        max_gap: Some(across + safe),
        ..*m
    };
    let c = Ctx {
        scene,
        model,
        m,
        keys: page,
        shape,
        sizes,
    };
    let mut by_group: BTreeMap<Option<u64>, BTreeSet<String>> = BTreeMap::new();
    for k in chosen {
        let (unit, group) = unit_of(&c, k, chosen);
        by_group.entry(group).or_default().insert(unit);
    }
    by_group
        .into_iter()
        .map(|(group, units)| {
            let mut places = lay_out(&c, &units, group.is_some()).places;
            if shape.vertical {
                for p in places.values_mut() {
                    *p = [p[1], p[0]];
                }
            }
            Lot { group, places }
        })
        .collect()
}

/// Nodes `keys` wired by `edges` (from, to), laid out by data flow the way
/// Arrange lays out a page (NG-212, NG-212f), packed at the safe zone:
/// the inside of an unfolded Mesh Stack (NG-212h, NG-465). `sizes` are
/// the drawn `[width, height]`; places come back as `[along, across]` the
/// flow, the block starting at the origin, so the caller turns them for a
/// flow running down.
pub fn flow_layout(
    keys: &[String],
    edges: &[(String, String)],
    sizes: &Sizes,
    shape: Shape,
    m: &Metrics,
) -> BTreeMap<String, [f32; 2]> {
    let safe = shape.safe_zone();
    let across = shape.across_gap();
    let m = Metrics {
        gap_x: 2. * safe + CURVE_ROOM,
        gap_y: across,
        group_gap: across,
        max_gap: Some(across + safe),
        ..*m
    };
    let mut s = Schematic::default();
    let mut along = Sizes::new();
    for k in keys {
        s.nodes.push(stand_in(k.clone()));
        let [w, h] = sizes.get(k).copied().unwrap_or([m.node_w, m.head_h]);
        along.insert(k.clone(), if shape.vertical { [h, w] } else { [w, h] });
    }
    for (from, to) in edges {
        if from == to || !keys.contains(from) || !keys.contains(to) {
            continue;
        }
        s.wires.push(Wire {
            from: from.clone(),
            from_port: "out".into(),
            to: to.clone(),
            to_port: "in".into(),
            piece: 0,
            locked: false,
        });
    }
    let mut places: BTreeMap<String, [f32; 2]> = schematic_layout::layout_sized(&s, &m, &along)
        .positions
        .into_iter()
        .collect();
    let lo = places
        .values()
        .fold([f32::MAX; 2], |lo, p| [lo[0].min(p[0]), lo[1].min(p[1])]);
    if lo[0] != f32::MAX {
        for p in places.values_mut() {
            *p = [p[0] - lo[0], p[1] - lo[1]];
        }
    }
    places
}
