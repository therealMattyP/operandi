//! Schematic workspaces (BEHAVIOR-SCHEMATIC SC-01..17, SC-60, SC-73..75,
//! SC-91): named pages that show only the nodes placed on them, at the
//! places they were put, saved with the scene (`Rig::workspaces`, native
//! v67). Removing a node from a page never touches the item or piece.
//!
//! Pages the user hasn't made yet are shown without being saved:
//! - a scene with rig pieces and no workspace shows one page,
//!   "Workspace", holding every rig node, arranged (SC-74);
//! - when workspaces exist, rig pieces on none of them show on a page
//!   called "Unplaced", arranged (SC-73);
//! - a piece on no page that touches an item on a saved page shows on
//!   that page beside the item (SC-16, provisional: the reference's rule
//!   is still to be measured), until it is moved or the page arranged.
//!
//! Moving a node on an unsaved page saves the page first (the app sends
//! one `operandi.rig.workspaceAdd` with every node's place), so a page
//! is never re-arranged under the user once they touch it.
use crate::eval_state::{driver_records::Catalog, drivers::BatchId};
use crate::rig_schematic::{self, Node, Schematic, driver_projection};
use crate::rigging::composed_ports;
use crate::rigging::graph_group_arrange;
use crate::schematic_layout::{self, Metrics};
use crate::{Command, Editor, Scene};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// A named page of nodes (SC-01).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub id: u64,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<Placement>,
    /// Show values: compact nodes label every connected port with its
    /// live value (NG-137, `operandi.graph.showValues`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_values: bool,
    /// Notes: free text on the page, layout only (NG-135b,
    /// schematic_notes.rs; native v148).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<crate::rigging::schematic_notes::Note>,
    /// Wire elbows: points wires pass through, layout only (NG-135c,
    /// schematic_elbows.rs; native v149).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elbows: Vec<crate::rigging::schematic_elbows::WireElbows>,
    /// The page's own flow (NG-44, NG-156, schematic_flow.rs; native
    /// v160): a new page starts with the domain's default, then keeps
    /// its own. `None` on pages saved before: the app shows them with
    /// the rig's default flow until the Flow buttons set one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<crate::rigging::schematic_flow::Flow>,
    /// How the page draws its nodes, compact or expanded (NG-75, NG-157;
    /// native v160). `None` as for `flow`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<crate::rigging::schematic_flow::Display>,
}

/// A node on a page (SC-91): which item or piece, and where.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    /// `item:<id>` or `piece:<id>`, as the Schematic's node keys.
    pub key: String,
    pub x: f32,
    pub y: f32,
    /// Moved by hand since the last Arrange: Arrange leaves it alone
    /// unless asked for it by name (SC-60).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// Pinned by the user (P, `operandi.graph.pin`, NG-212e): Arrange
    /// never moves it, even when it's named. A layout flag (NG-40).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pin: bool,
    /// An item's Mesh Stack unfolded on the page, in a frame under its
    /// node (NG-465, `operandi.graph.unfold`, schematic_unfold.rs). A
    /// layout flag (native v160).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unfolded: bool,
    /// Composed ports the user opened (true) or closed (false) on the node
    /// (NG-28, `operandi.graph.split`, composed_ports.rs).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub split: BTreeMap<String, bool>,
    /// Read from older files only: channels dragged onto the page (#54).
    /// They become the item node's mapped outputs when the file is read
    /// (`rig_node_maps::adopt_page_channels`); nothing writes new ones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channels: Vec<String>,
}

/// Which page a view shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PageId {
    Saved(u64),
    /// No workspace yet: every rig node (SC-74).
    All,
    /// Pieces on no workspace (SC-73).
    Unplaced,
}

/// A wire whose other end isn't on the page (SC-14): drawn as a marked
/// port, not a wire across the view.
#[derive(Clone, Debug, PartialEq)]
pub struct Stub {
    pub node: String,
    pub port: String,
    pub output: bool,
    /// The node at the other end.
    pub other: String,
}

/// What one page shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageView {
    /// The page's nodes and the wires between them.
    pub schematic: Schematic,
    /// Every node's top-left corner.
    pub positions: BTreeMap<String, [f32; 2]>,
    /// Nodes saved on the page (the rest are shown, not saved).
    pub saved: BTreeSet<String>,
    pub stubs: Vec<Stub>,
}

/// The pages to offer, in order, with their names (SC-02, SC-75).
pub fn pages(scene: &Scene) -> Vec<(PageId, String)> {
    let saved = &scene.animation.rig.workspaces;
    let mut out: Vec<(PageId, String)> = saved
        .iter()
        .map(|w| (PageId::Saved(w.id), w.name.clone()))
        .collect();
    let rig = !scene.animation.rig.pieces.is_empty()
        || scene
            .items
            .iter()
            .any(|item| !item.common.kit_drivers.is_empty());
    if saved.is_empty() {
        if rig {
            out.push((PageId::All, "Workspace".into()));
        }
    } else if !unplaced_pieces(scene).is_empty() {
        out.push((PageId::Unplaced, "Unplaced".into()));
    }
    out
}

/// Piece keys on no saved workspace. Plain links don't count: they're
/// drawn as wires, with no node to place (rig_schematic.rs).
fn unplaced_pieces(scene: &Scene) -> Vec<String> {
    let placed: BTreeSet<&str> = scene
        .animation
        .rig
        .workspaces
        .iter()
        .flat_map(|w| w.nodes.iter().map(|p| p.key.as_str()))
        .collect();
    let pieces = &scene.animation.rig.pieces;
    // Loops are looked for only when some link could be a plain wire.
    let broken = if pieces
        .iter()
        .any(|p| rig_schematic::drawn_as_wire(p, &BTreeSet::new()))
    {
        crate::rig_eval::broken_pieces(scene)
    } else {
        BTreeSet::new()
    };
    pieces
        .iter()
        .filter(|p| !rig_schematic::drawn_as_wire(p, &broken))
        .map(|p| format!("piece:{}", p.id))
        .chain(scene.items.iter().flat_map(|item| {
            (0..item.common.kit_drivers.records().len()).map(|slot| {
                driver_projection::key(BatchId {
                    item: item.id,
                    slot,
                })
            })
        }))
        .filter(|k| !placed.contains(k.as_str()))
        .collect()
}

/// A node for an item no rig piece touches (placed by hand, SC-10).
pub fn item_node(scene: &Scene, id: u64) -> Option<Node> {
    let item = scene.item(id)?;
    Some(Node {
        key: format!("item:{id}"),
        label: item.name.clone(),
        id,
        piece: false,
        kind: None,
        detail: None,
        inputs: Vec::new(),
        outputs: Vec::new(),
        broken: false,
        column: 0,
        value_w: 0.,
        composed: Vec::new(),
    })
}

/// Whether `key` names an item or piece in the scene.
fn exists(scene: &Scene, key: &str) -> bool {
    if let Some(id) = driver_projection::parse(key) {
        return scene
            .item(id.item)
            .is_some_and(|item| id.slot < item.common.kit_drivers.records().len());
    }
    match key.split_once(':') {
        Some(("item", id)) => id.parse().ok().and_then(|i| scene.item(i)).is_some(),
        Some(("piece", id)) => id
            .parse()
            .ok()
            .and_then(|i| scene.animation.rig.piece(i))
            .is_some(),
        _ => false,
    }
}

/// The nodes `keys` from the whole rig, the wires between them, and the
/// stubs of wires leaving them.
fn subset(full: &Schematic, scene: &Scene, keys: &BTreeSet<String>) -> (Schematic, Vec<Stub>) {
    let mut s = Schematic::default();
    for k in keys {
        if let Some(n) = full.nodes.iter().find(|n| &n.key == k) {
            s.nodes.push(n.clone());
        } else if let Some(id) = k.strip_prefix("item:").and_then(|i| i.parse().ok())
            && let Some(n) = item_node(scene, id)
        {
            s.nodes.push(n);
        }
    }
    let shown: BTreeSet<&str> = s.nodes.iter().map(|n| n.key.as_str()).collect();
    let mut stubs = Vec::new();
    for w in &full.wires {
        match (
            shown.contains(w.from.as_str()),
            shown.contains(w.to.as_str()),
        ) {
            (true, true) => s.wires.push(w.clone()),
            (true, false) => stubs.push(Stub {
                node: w.from.clone(),
                port: w.from_port.clone(),
                output: true,
                other: w.to.clone(),
            }),
            (false, true) => stubs.push(Stub {
                node: w.to.clone(),
                port: w.to_port.clone(),
                output: false,
                other: w.from.clone(),
            }),
            (false, false) => {}
        }
    }
    (s, stubs)
}

/// Pieces and the items they touch, for these piece keys.
fn with_their_items(full: &Schematic, pieces: &[String]) -> BTreeSet<String> {
    let mut keys: BTreeSet<String> = pieces.iter().cloned().collect();
    for w in &full.wires {
        if keys.contains(&w.from) {
            keys.insert(w.to.clone());
        } else if keys.contains(&w.to) {
            keys.insert(w.from.clone());
        }
    }
    keys
}

/// What page `id` shows (SC-01, SC-14, SC-16, SC-73, SC-74).
pub fn page(scene: &Scene, id: PageId, m: &Metrics) -> PageView {
    page_with_drivers(scene, id, m, &Catalog::new())
}

pub fn page_with_drivers(scene: &Scene, id: PageId, m: &Metrics, catalog: &Catalog) -> PageView {
    let full = rig_schematic::build_with_drivers(scene, catalog);
    let mut view = PageView::default();
    match id {
        PageId::All | PageId::Unplaced => {
            let keys = if id == PageId::All {
                full.nodes.iter().map(|n| n.key.clone()).collect()
            } else {
                with_their_items(&full, &unplaced_pieces(scene))
            };
            let (mut s, stubs) = subset(&full, scene, &keys);
            composed_ports::show(scene, None, &full, &mut s);
            view.positions = schematic_layout::layout(&s, m).positions;
            view.schematic = s;
            view.stubs = stubs;
        }
        PageId::Saved(ws) => {
            let Some(w) = scene.animation.rig.workspaces.iter().find(|w| w.id == ws) else {
                return view;
            };
            let mut keys: BTreeSet<String> = BTreeSet::new();
            for p in w.nodes.iter().filter(|p| exists(scene, &p.key)) {
                keys.insert(p.key.clone());
                view.positions.insert(p.key.clone(), [p.x, p.y]);
                view.saved.insert(p.key.clone());
            }
            // SC-16: a piece on no page beside an item of this one.
            let unplaced = unplaced_pieces(scene);
            let mut suggested: Vec<(String, String, bool)> = Vec::new();
            for piece in &unplaced {
                for wire in &full.wires {
                    let (item, left) = if &wire.from == piece {
                        (&wire.to, true)
                    } else if &wire.to == piece {
                        (&wire.from, false)
                    } else {
                        continue;
                    };
                    if view.saved.contains(item) {
                        suggested.push((piece.clone(), item.clone(), left));
                        break;
                    }
                }
            }
            for (piece, _, _) in &suggested {
                keys.insert(piece.clone());
            }
            let (mut s, stubs) = subset(&full, scene, &keys);
            composed_ports::show(scene, Some(ws), &full, &mut s);
            let height = |k: &str| {
                s.nodes
                    .iter()
                    .find(|n| n.key == k)
                    .map_or(m.row_h, |n| m.height(n))
            };
            for (piece, item, left) in suggested {
                let at = view.positions[&item];
                let x = if left {
                    at[0] - m.node_w - m.gap_x * 0.5
                } else {
                    at[0] + m.node_w + m.gap_x * 0.5
                };
                let h = height(&piece);
                let mut y = at[1];
                // Step down past anything already there.
                while view.positions.iter().any(|(k, p)| {
                    (p[0] - x).abs() < m.node_w && y < p[1] + height(k) && p[1] < y + h
                }) {
                    y += m.row_h;
                }
                view.positions.insert(piece, [x, y]);
            }
            view.schematic = s;
            view.stubs = stubs;
        }
    }
    view
}

/// Places for `keys` laid out together as a block (SC-60): below the
/// nodes in `keep`, lined up with their left edge, or at the origin.
/// Groups go as blocks (NG-212c); chosen members of a group that isn't
/// wholly chosen are laid out inside it, centred where they were
/// (`before`, NG-212d). `page` is every node on the page.
fn block(
    scene: &Scene,
    (keys, page, shape): (
        &BTreeSet<String>,
        &BTreeSet<String>,
        graph_group_arrange::Shape,
    ),
    keep: &BTreeMap<String, [f32; 2]>,
    m: &Metrics,
    (before, centre): (&Places, Option<&Places>),
) -> Vec<(String, [f32; 2])> {
    let shown = (keys, page, shape);
    block_sized(scene, shown, keep, m, (before, centre, &Sizes::new()))
}

/// [`block`] with some nodes' sizes given (an unfolded stack's frame).
fn block_sized(
    scene: &Scene,
    (keys, page, shape): (
        &BTreeSet<String>,
        &BTreeSet<String>,
        graph_group_arrange::Shape,
    ),
    keep: &BTreeMap<String, [f32; 2]>,
    m: &Metrics,
    (before, centre, sizes): (&Places, Option<&Places>, &Sizes),
) -> Vec<(String, [f32; 2])> {
    let full = rig_schematic::build(scene);
    let (s, _) = subset(&full, scene, page);
    let height = |k: &str| {
        s.nodes
            .iter()
            .find(|n| n.key == k)
            .map_or(m.head_h + m.row_h + 6., |n| m.height(n))
    };
    let (left, top) = if keep.is_empty() {
        (0., 0.)
    } else {
        let left = keep.values().map(|p| p[0]).fold(f32::MAX, f32::min);
        let bottom = keep
            .iter()
            .map(|(k, p)| p[1] + height(k))
            .fold(f32::MIN, f32::max);
        (left, bottom + m.group_gap)
    };
    let mut out = Vec::new();
    for lot in graph_group_arrange::lots_sized((scene, &s), (page, keys), m, shape, sizes) {
        let mut placed: Vec<(String, [f32; 2])> = lot.places.into_iter().collect();
        if lot.group.is_some() {
            recentre(&mut placed, before);
        } else if let Some(at) = centre {
            recentre(&mut placed, at);
        } else {
            for (_, p) in placed.iter_mut() {
                *p = [p[0] + left, p[1] + top];
            }
        }
        out.extend(placed);
    }
    out
}

/// The middle of `places`' top-left corners.
fn middle<'a>(places: impl Iterator<Item = &'a [f32; 2]>) -> Option<[f32; 2]> {
    let mut lo = [f32::MAX; 2];
    let mut hi = [f32::MIN; 2];
    let mut any = false;
    for p in places {
        any = true;
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    any.then(|| [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.])
}

/// `block`; when the line names its nodes (`nodes:`), the top lot is
/// shifted so its middle sits where those nodes' middle was (`before`).
fn laid_out(
    scene: &Scene,
    (keys, shape): (&BTreeSet<String>, graph_group_arrange::Shape),
    keep: &BTreeMap<String, [f32; 2]>,
    m: &Metrics,
    a: &Args,
    (before, sizes): (&BTreeMap<String, [f32; 2]>, &Sizes),
) -> Vec<(String, [f32; 2])> {
    let page: BTreeSet<String> = before.keys().cloned().collect();
    let centre = a.contains_key("nodes").then_some(before);
    block_sized(
        scene,
        (keys, &page, shape),
        keep,
        m,
        (before, centre, sizes),
    )
}

/// How Arrange lays out workspace `w` (NG-212a, NG-212f): down the page
/// when the flow runs down (NG-71), at the nodes' drawn size, with the
/// safe zone and room for the + buttons every rig node shows. `vertical`
/// and `compact` come from the line, else from the page's own flow and
/// display (NG-44, NG-75), else left to right and expanded.
pub(crate) fn arrange_shape(w: &Workspace, a: &Args) -> graph_group_arrange::Shape {
    use crate::rigging::schematic_flow::{Display, Flow};
    let flag = |name: &str| match a.get(name) {
        Some(Value::Bool(b)) => Some(*b),
        Some(Value::String(v)) => Some(v == "true"),
        _ => None,
    };
    graph_group_arrange::Shape {
        vertical: flag("vertical").unwrap_or(w.flow == Some(Flow::Vertical)),
        compact: flag("compact").unwrap_or(w.display == Some(Display::Compact)),
        safe: a
            .get("safeZone")
            .and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()))
            .map(|v| (v as f32).max(0.)),
        buttons: true,
    }
}

/// Shifts `arranged` so its middle sits where those nodes' middle was.
fn recentre(arranged: &mut [(String, [f32; 2])], before: &BTreeMap<String, [f32; 2]>) {
    let old = middle(arranged.iter().filter_map(|(k, _)| before.get(k)));
    let new = middle(arranged.iter().map(|(_, p)| p));
    if let (Some(old), Some(new)) = (old, new) {
        let d = [old[0] - new[0], old[1] - new[1]];
        for (_, p) in arranged.iter_mut() {
            *p = [p[0] + d[0], p[1] + d[1]];
        }
    }
}

/// `keys` laid out together by data flow, the block's top-left at the
/// origin: places for nodes arriving where the user is looking (SC-13).
pub fn arranged(scene: &Scene, keys: &[String], m: &Metrics) -> Vec<(String, [f32; 2])> {
    let keys: BTreeSet<String> = keys.iter().cloned().collect();
    let shape = graph_group_arrange::Shape {
        buttons: true,
        ..Default::default()
    };
    block(
        scene,
        (&keys, &keys, shape),
        &BTreeMap::new(),
        m,
        (&BTreeMap::new(), None),
    )
}

type Args = Map<String, Value>;
use crate::rigging::graph_group_arrange::Sizes;

/// `sizes:item:3@420/260,...`: nodes drawn bigger than Arrange would
/// size them, `[width, height]` in page units: an unfolded Mesh Stack's
/// frame, which the app sizes round the stack it holds (NG-212h), or a
/// closed group, drawn like a node (Node graph 1.11).
pub(crate) fn arrange_sizes(a: &Args) -> Result<Sizes, String> {
    let Some(list) = text(a, "sizes")? else {
        return Ok(Sizes::new());
    };
    let mut out = Sizes::new();
    for part in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let bad = || format!("Sizes are key@width/height, such as item:3@420/260, not {part}");
        let (key, size) = part.split_once('@').ok_or_else(bad)?;
        let (w, h) = size.split_once('/').ok_or_else(bad)?;
        let w: f32 = w.trim().parse().map_err(|_| bad())?;
        let h: f32 = h.trim().parse().map_err(|_| bad())?;
        if !(w.is_finite() && h.is_finite() && w > 0. && h > 0.) {
            return Err(bad());
        }
        out.insert(key.trim().to_owned(), [w, h]);
    }
    Ok(out)
}
/// Nodes' top-left corners, by key.
type Places = BTreeMap<String, [f32; 2]>;

fn text<'a>(a: &'a Args, name: &str) -> Result<Option<&'a str>, String> {
    match a.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim())),
        Some(_) => Err(format!("{name} is text")),
    }
}

pub(crate) fn workspace_arg(e: &Editor, a: &Args) -> Result<u64, String> {
    let id = match a.get("workspace") {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }
    .ok_or("Give workspace (its id; operandi.rig.workspaces lists them)")?;
    if e.scene.animation.rig.workspaces.iter().any(|w| w.id == id) {
        Ok(id)
    } else {
        Err(format!("No workspace {id}"))
    }
}

/// `nodes:item:3,piece:7`: node keys that exist.
pub(crate) fn node_keys(e: &Editor, a: &Args) -> Result<Option<Vec<String>>, String> {
    let Some(list) = text(a, "nodes")? else {
        return Ok(None);
    };
    let mut out = Vec::new();
    for k in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if !exists(&e.scene, k) {
            return Err(format!(
                "{k} isn't an item or rig piece (item:<id> or piece:<id>)"
            ));
        }
        out.push(k.to_owned());
    }
    Ok(Some(out))
}

/// `place:item:3@10/20,piece:7@-40/5`: nodes with their places.
fn places(e: &Editor, a: &Args) -> Result<Vec<(String, [f32; 2])>, String> {
    let Some(list) = text(a, "place")? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for part in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let bad = || format!("Places are key@x/y, such as item:3@10/20, not {part}");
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
        if !exists(&e.scene, key) {
            return Err(format!("{key} isn't an item or rig piece"));
        }
        out.push((key.to_owned(), [x, y]));
    }
    Ok(out)
}

/// Puts `places` on workspace `ws`, moving nodes already there.
fn put(w: &mut Workspace, places: &[(String, [f32; 2])], pinned: bool) -> bool {
    let mut changed = false;
    for (key, [x, y]) in places {
        let mut p = Placement {
            key: key.clone(),
            x: *x,
            y: *y,
            pinned,
            pin: false,
            unfolded: false,
            split: BTreeMap::new(),
            channels: Vec::new(),
        };
        let old = w.nodes.iter_mut().find(|n| &n.key == key);
        // Moving a node keeps the channels shown on it (#54), its pin
        // (NG-212e), its unfolded stack (NG-465) and its opened ports
        // (NG-28).
        if let Some(old) = &old {
            p.channels = old.channels.clone();
            p.pin = old.pin;
            p.unfolded = old.unfolded;
            p.split = old.split.clone();
        }
        match old {
            Some(old) if *old == p => {}
            Some(old) => {
                *old = p;
                changed = true;
            }
            None => {
                w.nodes.push(p);
                changed = true;
            }
        }
    }
    changed
}

pub(crate) fn workspace_mut(scene: &mut Scene, id: u64) -> &mut Workspace {
    scene
        .animation
        .rig
        .workspaces
        .iter_mut()
        .find(|w| w.id == id)
        .expect("checked")
}

/// `operandi.rig.schematicChannels` (#54, NG-177): the channels' items come
/// onto the page (at at:, else arranged below) and the channels are mapped
/// on their nodes.
fn schematic_channels(e: &mut Editor, a: &Args, m: &Metrics) -> Result<(), String> {
    let ws = workspace_arg(e, a)?;
    let list = text(a, "channels")?.ok_or("Give channels:item:name,...")?;
    let mut by_item: Vec<(u64, Vec<String>)> = Vec::new();
    for k in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let key = crate::animation::ChannelKey::parse(k)?;
        if crate::animation::read(&e.scene, &key).is_none() {
            return Err(format!("{k} isn't a channel of an item in the scene"));
        }
        match by_item.iter_mut().find(|(i, _)| *i == key.item) {
            Some((_, names)) if names.contains(&key.channel) => {}
            Some((_, names)) => names.push(key.channel),
            None => by_item.push((key.item, vec![key.channel])),
        }
    }
    if by_item.is_empty() {
        return Err("Give channels:item:name,...".into());
    }
    let at = match text(a, "at")? {
        None => None,
        Some(t) => {
            let bad = || format!("at is x/y, such as 40/60, not {t}");
            let (x, y) = t.split_once('/').ok_or_else(bad)?;
            let (x, y): (f32, f32) = (
                x.trim().parse().map_err(|_| bad())?,
                y.trim().parse().map_err(|_| bad())?,
            );
            if !x.is_finite() || !y.is_finite() {
                return Err(bad());
            }
            Some([x, y])
        }
    };
    // Items not on the page yet: at the drop (one below another),
    // or arranged below what is there.
    let w = e
        .scene
        .animation
        .rig
        .workspaces
        .iter()
        .find(|w| w.id == ws)
        .expect("checked");
    let new: Vec<String> = by_item
        .iter()
        .map(|(i, _)| format!("item:{i}"))
        .filter(|k| !w.nodes.iter().any(|n| &n.key == k))
        .collect();
    let placed: Vec<(String, [f32; 2])> = match at {
        Some([x, y]) => new
            .iter()
            .enumerate()
            .map(|(k, key)| (key.clone(), [x, y + k as f32 * m.row_h * 4.]))
            .collect(),
        None => {
            let keep: BTreeMap<String, [f32; 2]> = w
                .nodes
                .iter()
                .map(|n| (n.key.clone(), [n.x, n.y]))
                .collect();
            let set: BTreeSet<String> = new.iter().cloned().collect();
            block(
                &e.scene,
                (&set, &set, Default::default()),
                &keep,
                m,
                (&BTreeMap::new(), None),
            )
        }
    };
    // NG-177: a dropped channel is mapped on its item's node, as an output
    // unless as:input says otherwise.
    use crate::rigging::rig_node_maps::{MapAs, map_quietly};
    let to = match text(a, "as")? {
        None => MapAs::Output,
        Some(t) => match MapAs::parse(t)? {
            to @ (MapAs::Input | MapAs::Output) => to,
            _ => return Err("as is input or output here, not none".into()),
        },
    };
    let model = crate::rig_schematic::build_with_drivers(&e.scene, &e.eval.driver_catalog());
    e.anim_step("Add Channels to Workspace", |e| {
        let w = workspace_mut(&mut e.scene, ws);
        let mut changed = put(w, &placed, at.is_some());
        for (item, names) in &by_item {
            changed |= map_quietly(&mut e.scene, &model, *item, names, to);
        }
        Ok(changed)
    })?;
    Ok(())
}

/// The handler for the workspace and placement commands.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>, String> {
    let m = Metrics::default();
    match name {
        "operandi.rig.workspaceAdd" => {
            let label = text(a, "name")?
                .filter(|s| !s.is_empty())
                .unwrap_or("Workspace");
            if label.len() > 1024 {
                return Err("Name must be at most 1024 bytes".into());
            }
            let label = label.to_owned();
            let places = places(e, a)?;
            // A new page starts with the flow and display it is given
            // (the app gives the domain's default, NG-44).
            let (flow, display) = crate::rigging::schematic_flow::looks(a)?;
            e.anim_step("New Workspace", |e| {
                if e.scene.next_id >= u64::MAX - 1 {
                    return Err("Scene item/identity budget exhausted".into());
                }
                let id = e.scene.next_id;
                e.scene.next_id += 1;
                let mut w = Workspace {
                    id,
                    name: label,
                    flow,
                    display,
                    ..Default::default()
                };
                put(&mut w, &places, false);
                e.scene.animation.rig.workspaces.push(w);
                Ok(true)
            })?;
        }
        "operandi.rig.workspaceRename" => {
            let ws = workspace_arg(e, a)?;
            let label = text(a, "name")?
                .filter(|s| !s.is_empty())
                .ok_or("Give name")?
                .to_owned();
            if label.len() > 1024 {
                return Err("Name must be at most 1024 bytes".into());
            }
            e.anim_step("Rename Workspace", |e| {
                let w = workspace_mut(&mut e.scene, ws);
                let changed = w.name != label;
                w.name = label;
                Ok(changed)
            })?;
        }
        "operandi.rig.workspaceRemove" => {
            let ws = workspace_arg(e, a)?;
            e.anim_step("Delete Workspace", |e| {
                e.scene.animation.rig.workspaces.retain(|w| w.id != ws);
                Ok(true)
            })?;
        }
        "operandi.rig.workspaceClear" => {
            let ws = workspace_arg(e, a)?;
            e.anim_step("Clear Workspace", |e| {
                let w = workspace_mut(&mut e.scene, ws);
                let changed = !w.nodes.is_empty();
                w.nodes.clear();
                Ok(changed)
            })?;
        }
        "operandi.rig.schematicPlace" => {
            let ws = workspace_arg(e, a)?;
            let mut placed = places(e, a)?;
            let pinned = match a.get("pinned") {
                None | Some(Value::Null) => true,
                Some(Value::Bool(b)) => *b,
                Some(Value::String(s)) => crate::command_args::boolean("pinned", s)?,
                Some(_) => return Err("pinned is true or false".into()),
            };
            // Nodes without a place arrive arranged, below the page (SC-60).
            if let Some(keys) = node_keys(e, a)? {
                let w = e
                    .scene
                    .animation
                    .rig
                    .workspaces
                    .iter()
                    .find(|w| w.id == ws)
                    .expect("checked");
                let new: BTreeSet<String> = keys
                    .into_iter()
                    .filter(|k| !w.nodes.iter().any(|n| &n.key == k))
                    .filter(|k| !placed.iter().any(|p| &p.0 == k))
                    .collect();
                let keep: BTreeMap<String, [f32; 2]> = w
                    .nodes
                    .iter()
                    .map(|n| (n.key.clone(), [n.x, n.y]))
                    .chain(placed.iter().cloned())
                    .collect();
                let arranged = block(
                    &e.scene,
                    (&new, &new, Default::default()),
                    &keep,
                    &m,
                    (&BTreeMap::new(), None),
                );
                e.anim_step("Add to Workspace", |e| {
                    let w = workspace_mut(&mut e.scene, ws);
                    let a = put(w, &placed, pinned);
                    let b = put(w, &arranged, false);
                    Ok(a || b)
                })?;
                return Ok(None);
            }
            if placed.is_empty() {
                return Err("Give place (key@x/y,...) or nodes (key,...)".into());
            }
            placed.dedup_by(|a, b| a.0 == b.0);
            e.anim_step("Move Nodes", |e| {
                Ok(put(workspace_mut(&mut e.scene, ws), &placed, pinned))
            })?;
        }
        "operandi.rig.schematicChannels" => schematic_channels(e, a, &m)?,
        "operandi.rig.schematicRemove" => {
            let ws = workspace_arg(e, a)?;
            let keys: Vec<String> = text(a, "nodes")?
                .ok_or("Give nodes")?
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
            e.anim_step("Remove from Workspace", |e| {
                let w = workspace_mut(&mut e.scene, ws);
                let before = w.nodes.len();
                w.nodes.retain(|n| !keys.contains(&n.key));
                Ok(w.nodes.len() != before)
            })?;
        }
        "operandi.rig.schematicArrange" => schematic_arrange(e, a, &m)?,
        _ => return Err(format!("Unknown command {name}")),
    }
    Ok(None)
}

/// `operandi.rig.schematicArrange` (SC-60): the named nodes, or every node
/// not moved by hand, laid out again.
fn schematic_arrange(e: &mut Editor, a: &Args, m: &Metrics) -> Result<(), String> {
    let ws = workspace_arg(e, a)?;
    let plan = arrange_plan(e, ws, a, m)?;
    e.anim_step("Arrange", |e| {
        Ok(apply_plan(workspace_mut(&mut e.scene, ws), plan))
    })?;
    Ok(())
}

/// What an Arrange of workspace `ws` would do (NG-212): each node's new
/// place and each wire's new elbows. Worked out without changing the
/// scene, so a command that also changes the page (the flow, NG-156; the
/// display, NG-157) can make both one undo step.
pub(crate) struct ArrangePlan {
    places: Vec<(String, [f32; 2])>,
    routes: Vec<(String, Vec<[f32; 2]>)>,
}

/// Writes `plan` on the page; whether anything changed.
pub(crate) fn apply_plan(w: &mut Workspace, plan: ArrangePlan) -> bool {
    let mut changed = put(w, &plan.places, false);
    for (wire, points) in plan.routes {
        changed |= crate::rigging::schematic_elbows::set(w, &wire, points);
    }
    changed
}

/// [`ArrangePlan`] for workspace `ws` and the Arrange line's arguments
/// `a` (nodes, vertical, compact, safeZone).
pub(crate) fn arrange_plan(
    e: &Editor,
    ws: u64,
    a: &Args,
    m: &Metrics,
) -> Result<ArrangePlan, String> {
    let view = page(&e.scene, PageId::Saved(ws), m);
    let w = e
        .scene
        .animation
        .rig
        .workspaces
        .iter()
        .find(|w| w.id == ws)
        .ok_or_else(|| format!("No workspace {ws}"))?;
    // Named nodes, or every node not moved by hand (SC-60).
    let chosen: BTreeSet<String> = match node_keys(e, a)? {
        Some(keys) => keys
            .into_iter()
            .filter(|k| view.positions.contains_key(k))
            .collect(),
        None => view
            .positions
            .keys()
            .filter(|k| !w.nodes.iter().any(|n| &n.key == *k && n.pinned))
            .cloned()
            .collect(),
    };
    let keep: BTreeMap<String, [f32; 2]> = view
        .positions
        .iter()
        .filter(|(k, _)| !chosen.contains(*k) && view.saved.contains(*k))
        .map(|(k, p)| (k.clone(), *p))
        .collect();
    let shape = arrange_shape(w, a);
    let sizes = arrange_sizes(a)?;
    // Named nodes (the selection, or the whole page from the toolbar) stay
    // centred where they were (NG-212d).
    let before = (&view.positions, &sizes);
    let mut arranged = laid_out(&e.scene, (&chosen, shape), &keep, m, a, before);
    // Pinned nodes stay where they are (NG-212e).
    let pins: Places = chosen
        .iter()
        .filter(|k| w.nodes.iter().any(|n| &n.key == *k && n.pin))
        .filter_map(|k| Some((k.clone(), *view.positions.get(k)?)))
        .collect();
    let size = |k: &str| node_size(&view, m, (shape, &sizes), k);
    if !pins.is_empty() {
        let hold = crate::rigging::schematic_pin::Hold {
            scene: &e.scene,
            pins: &pins,
            size: &size,
            vertical: shape.vertical,
            gap: shape.across_gap(),
        };
        crate::rigging::schematic_pin::hold(&hold, &mut arranged);
    }
    let routes = arrange_routes(&view, &arranged, &chosen, &size, shape.vertical);
    Ok(ArrangePlan {
        places: arranged,
        routes,
    })
}

/// Node `k`'s `[width, height]` on `view` drawn as `shape` says.
pub(crate) fn node_size(
    view: &PageView,
    m: &Metrics,
    (shape, sizes): (graph_group_arrange::Shape, &Sizes),
    k: &str,
) -> [f32; 2] {
    if let Some(s) = sizes.get(k) {
        return *s;
    }
    match view.schematic.nodes.iter().find(|n| n.key == k) {
        Some(n) if shape.compact => schematic_layout::compact_size(n, shape.vertical),
        Some(n) => schematic_layout::expanded_size(n, m),
        None => [m.node_w, m.head_h + m.row_h],
    }
}

/// Arrange's wire elbows (NG-135c): every wire touching a node laid out
/// again loses its elbows, and gets two on a free lane when its straight
/// way passes over another node.
fn arrange_routes(
    view: &PageView,
    arranged: &[(String, [f32; 2])],
    chosen: &BTreeSet<String>,
    size: &dyn Fn(&str) -> [f32; 2],
    vertical: bool,
) -> Vec<(String, Vec<[f32; 2]>)> {
    use crate::rigging::schematic_elbows::{Placed, route, wire_key};
    let mut at = view.positions.clone();
    at.extend(arranged.iter().cloned());
    let nodes: Vec<Placed> = at
        .iter()
        .map(|(k, p)| {
            let [w, h] = size(k);
            Placed {
                key: k,
                rect: [p[0], p[1], w, h],
            }
        })
        .collect();
    let find = |k: &str| nodes.iter().find(|n| n.key == k);
    view.schematic
        .wires
        .iter()
        .filter(|w| chosen.contains(&w.from) || chosen.contains(&w.to))
        .map(|w| {
            let key = wire_key(&w.from, &w.from_port, &w.to, &w.to_port);
            let points = match (find(&w.from), find(&w.to)) {
                (Some(a), Some(b)) => route(a, b, &nodes, vertical),
                _ => vec![],
            };
            (key, points)
        })
        .collect()
}

/// `operandi.rig.workspaces`: the saved workspaces and their nodes as
/// JSON (UIC-163).
pub fn answer(e: &Editor, name: &str, _: &Args) -> Option<Result<String, String>> {
    (name == "operandi.rig.workspaces").then(|| {
        serde_json::to_string(&e.scene.animation.rig.workspaces).map_err(|e| e.to_string())
    })
}

/// Where an `operandi.rig.schematicArrange` line with `args` would put
/// its nodes, without changing the scene. Unfolding a Mesh Stack lays the
/// nodes wired to it out round its frame this way and writes the places
/// in its own one-step line (NG-212h).
pub fn arrange_preview(e: &Editor, args: &Args) -> Result<Vec<(String, [f32; 2])>, String> {
    let ws = workspace_arg(e, args)?;
    Ok(arrange_plan(e, ws, args, &Metrics::default())?.places)
}
