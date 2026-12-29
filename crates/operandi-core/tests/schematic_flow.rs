//! Each rig page's own flow and node display (node graph spec NG-44,
//! NG-156, NG-157), and where Arrange puts things (NG-212f: room for the
//! + buttons, NG-212g: sources, far ends, unwired nodes).
use operandi_core::rig_schematic::{Node, Schematic, Wire};
use operandi_core::rigging::graph_group_arrange::{SAFE_ZONE, plus_room};
use operandi_core::rigging::schematic_flow::{Display, Flow};
use operandi_core::schematic_layout::{Metrics, expanded_size, layout_sized};
use operandi_core::*;
use std::collections::BTreeMap;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn item(e: &mut Editor) -> String {
    e.scene.new_mesh().unwrap();
    format!("item:{}", e.scene.items.last().unwrap().id)
}

/// A link: `driver`'s channel drives `driven`'s; its piece key.
fn link(e: &mut Editor, driver: &str, from: &str, driven: &str, to: &str) -> String {
    let id = |k: &str| k.trim_start_matches("item:").to_owned();
    ok(
        e,
        &format!(
            "operandi.rig.linkAdd driven:{}:{to} driver:{}:{from} mode:relationship",
            id(driven),
            id(driver)
        ),
    );
    format!("piece:{}", e.scene.animation.rig.pieces.last().unwrap().id)
}

/// `keys` on one workspace, all piled at the origin; its id.
fn page(e: &mut Editor, keys: &[&String]) -> u64 {
    let place: Vec<String> = keys.iter().map(|k| format!("{k}@0/0")).collect();
    ok(
        e,
        &format!(
            "operandi.rig.workspaceAdd name:Main place:{{{}}}",
            place.join(",")
        ),
    );
    e.scene.animation.rig.workspaces.last().unwrap().id
}

fn workspace(e: &Editor, ws: u64) -> &schematic_pages::Workspace {
    let rig = &e.scene.animation.rig;
    rig.workspaces.iter().find(|w| w.id == ws).unwrap()
}

/// Every node's expanded box on workspace `ws`: x0, y0, x1, y1.
fn rects(e: &Editor, ws: u64) -> BTreeMap<String, [f32; 4]> {
    let m = Metrics::default();
    let page = schematic_pages::page(&e.scene, schematic_pages::PageId::Saved(ws), &m);
    let model = page.schematic;
    workspace(e, ws)
        .nodes
        .iter()
        .map(|n| {
            let x = model.nodes.iter().find(|x| x.key == n.key);
            let x = x.unwrap_or_else(|| panic!("{} not drawn on the page", n.key));
            let [w, h] = expanded_size(x, &m);
            (n.key.clone(), [n.x, n.y, n.x + w, n.y + h])
        })
        .collect()
}

/// a drives b through l1 and c through l2: l1 and l2 share a column.
fn fan(e: &mut Editor) -> [String; 5] {
    let [a, b, c] = [item(e), item(e), item(e)];
    let l1 = link(e, &a, "pos.X", &b, "pos.Y");
    let l2 = link(e, &a, "pos.Z", &c, "pos.Y");
    [a, b, c, l1, l2]
}

fn arrange_all(e: &mut Editor, ws: u64, keys: &[&String], extra: &str) {
    let list: Vec<&str> = keys.iter().map(|k| k.as_str()).collect();
    ok(
        e,
        &format!(
            "operandi.rig.schematicArrange workspace:{ws} nodes:{{{}}}{extra}",
            list.join(",")
        ),
    );
}

#[test]
fn ng156_switching_the_flow_arranges_the_page_in_one_undo_step() {
    let mut e = Editor::default();
    let [a, b, c, l1, l2] = fan(&mut e);
    let ws = page(&mut e, &[&a, &b, &c, &l1, &l2]);
    arrange_all(&mut e, ws, &[&a, &b, &c, &l1, &l2], "");
    let before = workspace(&e, ws).clone();
    let r = rects(&e, ws);
    assert!(r[&l1][0] > r[&a][2], "left to right first");
    ok(
        &mut e,
        &format!("operandi.rig.schematicFlow workspace:{ws} flow:vertical"),
    );
    assert_eq!(workspace(&e, ws).flow, Some(Flow::Vertical));
    let r = rects(&e, ws);
    assert!(r[&l1][1] >= r[&a][3], "arranged down the page: {r:?}");
    assert!(r[&b][1] >= r[&l1][3]);
    // Picking the flow it has does nothing.
    let steps = e.history.undo.len();
    ok(
        &mut e,
        &format!("operandi.rig.schematicFlow workspace:{ws} flow:vertical"),
    );
    assert_eq!(e.history.undo.len(), steps);
    // One undo step gives back the old flow and every old place.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(workspace(&e, ws), &before);
    let err = command_line::run_line(
        &mut e,
        &format!("operandi.rig.schematicFlow workspace:{ws} flow:sideways"),
    )
    .expect("headless")
    .unwrap_err();
    assert!(err.contains("horizontal or vertical"), "{err}");
}

#[test]
fn ng44_a_page_s_flow_and_display_are_saved_as_160() {
    let mut e = Editor::default();
    let [a, b, c, l1, l2] = fan(&mut e);
    let ws = page(&mut e, &[&a, &b, &c, &l1, &l2]);
    let version = |e: &Editor| {
        let doc: serde_json::Value =
            serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
        doc["version"].as_u64().unwrap()
    };
    assert!(version(&e) < 160, "a page without its own flow");
    ok(
        &mut e,
        &format!("operandi.rig.schematicFlow workspace:{ws} flow:vertical"),
    );
    assert_eq!(version(&e), 160);
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.animation.rig, e.scene.animation.rig);
    // A new page starts with the flow and display it is given.
    ok(
        &mut e,
        "operandi.rig.workspaceAdd name:Arms flow:vertical display:compact",
    );
    let arms = e.scene.animation.rig.workspaces.last().unwrap();
    assert_eq!(
        (arms.flow, arms.display),
        (Some(Flow::Vertical), Some(Display::Compact))
    );
}

#[test]
fn ng157_a_display_switch_arranges_only_when_nodes_end_up_too_close() {
    let mut e = Editor::default();
    let [a, b, c, l1, l2] = fan(&mut e);
    let ws = page(&mut e, &[&a, &b, &c, &l1, &l2]);
    // Arranged for compact nodes: expanded ones are bigger and crowd.
    arrange_all(&mut e, ws, &[&a, &b, &c, &l1, &l2], " compact:true");
    ok(
        &mut e,
        &format!("operandi.rig.schematicDisplay workspace:{ws} display:compact"),
    );
    let compact = workspace(&e, ws).nodes.clone();
    let steps = e.history.undo.len();
    ok(
        &mut e,
        &format!("operandi.rig.schematicDisplay workspace:{ws} display:expanded"),
    );
    assert_eq!(e.history.undo.len(), steps + 1, "one undo step");
    assert_eq!(workspace(&e, ws).display, Some(Display::Expanded));
    assert_ne!(workspace(&e, ws).nodes, compact, "arranged again");
    // Expanded to compact: smaller nodes crowd nothing, nobody moves.
    let expanded = workspace(&e, ws).nodes.clone();
    ok(
        &mut e,
        &format!("operandi.rig.schematicDisplay workspace:{ws} display:compact"),
    );
    assert_eq!(workspace(&e, ws).nodes, expanded);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(workspace(&e, ws).display, Some(Display::Expanded));
}

#[test]
fn ng157_crowded_sees_nodes_closer_than_the_safe_zone() {
    use operandi_core::rigging::schematic_flow::crowded;
    use operandi_core::rigging::schematic_pages::PageView;
    let mut view = PageView::default();
    view.positions.insert("item:1".into(), [0., 0.]);
    view.positions
        .insert("item:2".into(), [0., 100. + SAFE_ZONE]);
    let size = |_: &str| [100., 100.];
    assert!(
        !crowded(&view, &size, SAFE_ZONE),
        "exactly one safe zone apart"
    );
    view.positions
        .insert("item:2".into(), [0., 100. + SAFE_ZONE - 5.]);
    assert!(crowded(&view, &size, SAFE_ZONE));
}

/// The gap across the flow between l1 and l2, which share a column.
fn across_gap(vertical: bool) -> f32 {
    let mut e = Editor::default();
    let [a, b, c, l1, l2] = fan(&mut e);
    let ws = page(&mut e, &[&a, &b, &c, &l1, &l2]);
    let extra = if vertical { " vertical:true" } else { "" };
    arrange_all(&mut e, ws, &[&a, &b, &c, &l1, &l2], extra);
    let r = rects(&e, ws);
    let (p, q) = (r[&l1], r[&l2]);
    if vertical {
        let (left, right) = if p[0] < q[0] { (p, q) } else { (q, p) };
        right[0] - left[2]
    } else {
        let (top, bottom) = if p[1] < q[1] { (p, q) } else { (q, p) };
        bottom[1] - top[3]
    }
}

#[test]
fn ng212f_arrange_keeps_room_for_the_plus_buttons_across_the_flow() {
    // 25 points under a node in a horizontal flow, 56 on its right in a
    // vertical one (the mockup's plusRoom).
    assert_eq!(plus_room(false), 25.);
    assert_eq!(plus_room(true), 56.);
    assert_eq!(across_gap(false), SAFE_ZONE + 25.);
    assert_eq!(across_gap(true), SAFE_ZONE + 56.);
}

#[test]
fn ng212f_a_pin_never_pushes_the_next_column_aside() {
    let mut e = Editor::default();
    let [a, b, c, l1, l2] = fan(&mut e);
    let ws = page(&mut e, &[&a, &b, &c, &l1, &l2]);
    let all = [&a, &b, &c, &l1, &l2];
    arrange_all(&mut e, ws, &all, "");
    let before = rects(&e, ws);
    // Pin the source where it is; arranging again moves nobody, though
    // the wider gap across reaches past its column.
    ok(
        &mut e,
        &format!("operandi.graph.pin workspace:{ws} nodes:{a}"),
    );
    arrange_all(&mut e, ws, &all, "");
    assert_eq!(rects(&e, ws), before);
}

#[test]
fn ng212g_unwired_nodes_go_after_the_rest_two_gaps_away() {
    for vertical in [false, true] {
        let mut e = Editor::default();
        let [a, b, c, l1, l2] = fan(&mut e);
        let (lone, alone) = (item(&mut e), item(&mut e));
        let all = [&a, &b, &c, &l1, &l2, &lone, &alone];
        let ws = page(&mut e, &all);
        let extra = if vertical { " vertical:true" } else { "" };
        arrange_all(&mut e, ws, &all, extra);
        let r = rects(&e, ws);
        let wired = [&a, &b, &c, &l1, &l2];
        let gap = 2. * (SAFE_ZONE + plus_room(vertical));
        if vertical {
            // In a column beside everything (down the page).
            let right = wired.iter().map(|k| r[*k][2]).fold(f32::MIN, f32::max);
            assert_eq!(r[&lone][0], right + gap, "{r:?}");
            assert_eq!(r[&alone][0], r[&lone][0]);
            assert!(r[&alone][1] > r[&lone][3]);
        } else {
            // In a row under everything.
            let bottom = wired.iter().map(|k| r[*k][3]).fold(f32::MIN, f32::max);
            assert_eq!(r[&lone][1], bottom + gap, "{r:?}");
            assert_eq!(r[&alone][1], r[&lone][1]);
            assert!(r[&alone][0] > r[&lone][2]);
        }
    }
}

fn node(key: &str, inputs: &[&str], outputs: &[&str]) -> Node {
    Node {
        key: key.into(),
        label: key.into(),
        id: 0,
        piece: false,
        kind: None,
        detail: None,
        inputs: inputs.iter().map(|s| s.to_string()).collect(),
        outputs: outputs.iter().map(|s| s.to_string()).collect(),
        broken: false,
        column: 0,
        value_w: 0.,
        composed: Vec::new(),
    }
}

fn wire(from: &str, to: &str, to_port: &str) -> Wire {
    Wire {
        from: from.into(),
        from_port: "out".into(),
        to: to.into(),
        to_port: to_port.into(),
        piece: 0,
        locked: false,
    }
}

#[test]
fn ng212g_a_short_node_feeding_the_next_column_sits_at_its_far_end() {
    // wide and short both feed join; join and reader share a column, and
    // reader only reads.
    let s = Schematic {
        nodes: vec![
            node("wide", &[], &["out"]),
            node("short", &[], &["out"]),
            node("join", &["a", "b"], &["out"]),
            node("reader", &["a"], &[]),
            node("end", &["a"], &[]),
        ],
        wires: vec![
            wire("wide", "join", "a"),
            wire("short", "join", "b"),
            wire("join", "end", "a"),
            wire("wide", "reader", "a"),
        ],
    };
    let sizes: BTreeMap<String, [f32; 2]> = [
        ("wide", [200., 40.]),
        ("short", [80., 40.]),
        ("join", [160., 40.]),
        ("reader", [60., 40.]),
        ("end", [100., 40.]),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    let l = layout_sized(&s, &Metrics::default(), &sizes);
    let x = |k: &str| l.positions[k][0];
    // The column is as wide as its widest node; short ends where wide does.
    assert_eq!(x("short") + 80., x("wide") + 200.);
    // reader only reads: the near end of join's column.
    assert_eq!(x("reader"), x("join"));
}

#[test]
fn ng212g_wires_into_one_node_s_ports_dont_cross() {
    // first feeds port a (top), second feeds port b: first sits above.
    let s = Schematic {
        nodes: vec![
            node("second", &[], &["out"]),
            node("first", &[], &["out"]),
            node("join", &["a", "b"], &[]),
        ],
        wires: vec![wire("second", "join", "b"), wire("first", "join", "a")],
    };
    let l = layout_sized(&s, &Metrics::default(), &BTreeMap::new());
    assert!(l.positions["first"][1] < l.positions["second"][1], "{l:?}");
}

#[test]
fn ng212g_a_source_sits_just_before_the_first_node_that_reads_it() {
    // a → b → c → end, and d → end: d feeds only the last column.
    let s = Schematic {
        nodes: vec![
            node("a", &[], &["out"]),
            node("b", &["a"], &["out"]),
            node("c", &["a"], &["out"]),
            node("d", &[], &["out"]),
            node("end", &["a", "b"], &[]),
        ],
        wires: vec![
            wire("a", "b", "a"),
            wire("b", "c", "a"),
            wire("c", "end", "a"),
            wire("d", "end", "b"),
        ],
    };
    let l = layout_sized(&s, &Metrics::default(), &BTreeMap::new());
    let x = |k: &str| l.positions[k][0];
    assert!(x("a") < x("b") && x("b") < x("c") && x("c") < x("end"));
    assert_eq!(x("d"), x("c"), "d just before what reads it, not first");
}

/// NG-212h: a node drawn bigger (an unfolded Mesh Stack's frame, sized by
/// the app) is arranged as one block of that size: what it drives starts
/// past it, not past a plain node.
#[test]
fn ng212h_arrange_takes_given_sizes_as_blocks() {
    let mut e = Editor::default();
    let [a, b, c, l1, l2] = fan(&mut e);
    let ws = page(&mut e, &[&a, &b, &c, &l1, &l2]);
    arrange_all(
        &mut e,
        ws,
        &[&a, &b, &c, &l1, &l2],
        &format!(" sizes:{{{a}@900/400}}"),
    );
    let at = |k: &str| {
        let n = workspace(&e, ws).nodes.iter().find(|n| n.key == k).unwrap();
        [n.x, n.y]
    };
    for k in [&l1, &l2] {
        assert!(
            at(k)[0] >= at(&a)[0] + 900.,
            "{k} at {:?} starts past a's 900-wide block at {:?}",
            at(k),
            at(&a)
        );
    }
    // A bad size is refused with its reason.
    let line =
        format!("operandi.rig.schematicArrange workspace:{ws} nodes:{{{a}}} sizes:{{{a}@-3/4}}");
    let err = command_line::run_line(&mut e, &line).unwrap().unwrap_err();
    assert!(err.contains("key@width/height"), "{err}");
}

/// The inside of an unfolded stack: a chain laid out along the flow, its
/// places `[along, across]`, a fed node at its column's far end.
#[test]
fn ng212h_flow_layout_lays_a_chain_along_the_flow() {
    use operandi_core::rigging::graph_group_arrange::{Shape, flow_layout};
    let keys: Vec<String> = ["base", "op:1", "result"].map(String::from).to_vec();
    let edges = vec![
        ("base".to_owned(), "op:1".to_owned()),
        ("op:1".to_owned(), "result".to_owned()),
    ];
    let sizes = keys.iter().map(|k| (k.clone(), [150., 40.])).collect();
    for vertical in [false, true] {
        let shape = Shape {
            vertical,
            compact: false,
            safe: Some(SAFE_ZONE),
            buttons: false,
        };
        let p = flow_layout(&keys, &edges, &sizes, shape, &Metrics::default());
        assert!(
            p["base"][0] < p["op:1"][0] && p["op:1"][0] < p["result"][0],
            "{p:?}"
        );
        let along = if vertical { 40. } else { 150. };
        assert!(
            p["op:1"][0] - p["base"][0] >= along,
            "no overlap along the flow: {p:?}"
        );
        assert_eq!(p["base"], [0., 0.], "the block starts at the origin");
    }
}

/// Node graph 1.11: a closed group is drawn like a node, so Arrange takes
/// the size the app gives it (`group:<id>@w/h`) as one node-sized block,
/// its members gathered at the block's corner (where the closed box is
/// drawn), with no room kept for the open frame's banks.
#[test]
fn ng1_11_a_closed_group_goes_as_a_node_sized_block() {
    let left = |sizes: &str| {
        let mut e = Editor::default();
        let [a, b, c, l1, l2] = fan(&mut e);
        let ws = page(&mut e, &[&a, &b, &c, &l1, &l2]);
        ok(
            &mut e,
            &format!("operandi.graph.group nodes:{b},{c} name:Arm"),
        );
        let g = e.scene.animation.rig.graph_groups[0].id;
        let sizes = sizes.replace("{g}", &g.to_string());
        arrange_all(&mut e, ws, &[&a, &b, &c, &l1, &l2], &sizes);
        let x = |k: &str| {
            let n = workspace(&e, ws).nodes.iter().find(|n| n.key == k).unwrap();
            n.x
        };
        (x(&b).min(x(&c)), x(&l1).max(x(&l2)))
    };
    let (open, links) = left("");
    let (closed, links_closed) = left(" sizes:{group:{g}@120/28}");
    let (gap_open, gap_closed) = (open - links, closed - links_closed);
    assert!(
        gap_closed < gap_open,
        "a closed group's members start at its block's corner ({gap_closed} past the links), not past an open frame's bank ({gap_open})"
    );
}
