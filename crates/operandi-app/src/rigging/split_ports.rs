//! Composed ports on the rig Schematic's nodes (NG-120..123): the ▸ / ▾
//! before a composed port's name, faded dots on parts a whole wire drives,
//! and wires of parts gathered on a closed port, with a badge naming them.
//! What opens, and what a whole wire is, is core's
//! (`rigging/composed_ports.rs`); a click runs `operandi.graph.split`.
use super::schematic_canvas::RigModel;
use crate::node_canvas::canvas::BoxFrame;
use crate::node_canvas::model::{BoxId, CanvasModel, Display, PortRef, Side};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Pos2, Rect, Sense, Ui, vec2,
};
use operandi_core::rigging::composed_ports;
use operandi_core::rigging::node_rows::ARROW_W;
use operandi_core::schematic_pages::PageView;
use std::collections::BTreeMap;

/// How strong a blocked part's dot stays (NG-123).
pub(super) const FADED: f32 = 0.35;
/// The arrow's text size, and how far it starts from the node's edge
/// (where port names start), in page units.
const ARROW_SIZE: f32 = 10.;
const ARROW_LEFT: f32 = 10.;
/// The badge's text size and its room round the text, in page units.
const BADGE_SIZE: f32 = 9.;
const BADGE_PAD: f32 = 3.;
/// How far the badge sits from the port's dot: out of the node, above the
/// wire.
const BADGE_OUT: f32 = 10.;
const BADGE_UP: f32 = 9.;
/// Below this zoom neither can be read or clicked.
const MIN_ZOOM: f32 = 0.6;

/// Why part `port` of node `key` takes no wire on that side of the page: a
/// whole wire is on its composed port, to a node here or on another page.
pub(super) fn blocked(view: &PageView, key: &str, port: &str, output: bool) -> Option<String> {
    let (whole, _) = composed_ports::split(port)?;
    let away = view
        .stubs
        .iter()
        .any(|s| s.node == key && s.port == whole && s.output == output);
    composed_ports::blocked(&view.schematic, key, port, output)
        .or_else(|| away.then(|| composed_ports::blocked_by(port, whole)))
}

/// Ends each wire of a hidden part on its closed composed port (NG-29b).
pub(super) fn land(built: &mut RigModel) {
    let at = |r: &PortRef| -> Option<PortRef> {
        let b = built.model.boxes.iter().find(|b| b.id == r.node)?;
        let (whole, _) = composed_ports::split(&r.port)?;
        let hidden = b.port(&r.port, r.side).is_none() && b.port(whole, r.side).is_some();
        hidden.then(|| PortRef::new(&r.node.0, whole, r.side))
    };
    let mut moves = Vec::new();
    for (i, w) in built.model.wires.iter().enumerate() {
        let (from, to) = (at(&w.from), at(&w.to));
        if from.is_some() || to.is_some() {
            moves.push((i, from, to));
        }
    }
    let stubs: Vec<_> = built.model.stubs.iter().map(|s| at(&s.at)).collect();
    for (i, from, to) in moves {
        let w = &mut built.model.wires[i];
        let key = super::schematic_elbows_ui::key_between(&w.from, &w.to);
        built.landed.insert(w.id.clone(), key);
        w.from = from.unwrap_or_else(|| w.from.clone());
        w.to = to.unwrap_or_else(|| w.to.clone());
    }
    for (s, at) in built.model.stubs.iter_mut().zip(stubs) {
        s.at = at.unwrap_or_else(|| s.at.clone());
    }
}

/// A click on an arrow.
pub(super) struct Split {
    node: String,
    /// One port; `None` with Alt: every one of the node's.
    port: Option<String>,
    on: bool,
}

impl Split {
    pub(super) fn line(&self, ws: u64) -> String {
        let port = self.port.as_ref().map(|p| format!(" port:{{{p}}}"));
        format!(
            "operandi.graph.split workspace:{ws} nodes:{}{} on:{}",
            self.node,
            port.unwrap_or_default(),
            self.on
        )
    }
}

/// A composed port's arrow, and the badge of the parts wired behind it.
struct Arrow {
    port: String,
    side: Side,
    y: f32,
    open: bool,
    /// Sides with wired parts while closed: the parts, and what each is
    /// wired to.
    badges: Vec<(Side, Vec<(String, String)>)>,
}

/// A page's arrows, by box.
pub(super) struct Arrows(BTreeMap<String, Vec<Arrow>>);

/// The arrows of every expanded node on the page.
pub(super) fn arrows(view: &PageView, model: &CanvasModel) -> Arrows {
    let mut out = BTreeMap::new();
    let composed = view
        .schematic
        .nodes
        .iter()
        .filter(|n| !n.composed.is_empty());
    for n in composed {
        let b = model.boxes.iter().find(|b| b.id == BoxId::new(&n.key));
        let Some(b) = b.filter(|b| !b.hidden && b.display == Display::Expanded) else {
            continue;
        };
        let mut list = Vec::new();
        for port in &n.composed {
            let row = |side| b.port(port, side);
            let Some(p) = row(Side::Input).or_else(|| row(Side::Output)) else {
                continue;
            };
            let open = composed_ports::is_open(n, port);
            let sides = [Side::Input, Side::Output].into_iter();
            let badges = sides
                .filter(|_| !open)
                .map(|side| (side, wired_parts(view, &n.key, port, side)))
                .filter(|(_, parts)| !parts.is_empty())
                .collect();
            list.push(Arrow {
                port: port.clone(),
                side: p.side,
                y: p.y,
                open,
                badges,
            });
        }
        out.insert(n.key.clone(), list);
    }
    Arrows(out)
}

/// The wired parts of `node`'s composed port `whole` on one side: each
/// letter, and the other end's name.
fn wired_parts(view: &PageView, node: &str, whole: &str, side: Side) -> Vec<(String, String)> {
    let part = |port: &str| {
        let (w, part) = composed_ports::split(port)?;
        (w == whole).then(|| part.to_owned())
    };
    let label = |key: &str| {
        let mut nodes = view.schematic.nodes.iter();
        let found = nodes.find(|n| n.key == key);
        found.map_or("a node on another page", |n| n.label.as_str())
    };
    let input = side == Side::Input;
    let mut out: Vec<(String, String)> = Vec::new();
    for w in &view.schematic.wires {
        let ends = if input {
            (&w.to, &w.to_port, &w.from, &w.from_port)
        } else {
            (&w.from, &w.from_port, &w.to, &w.to_port)
        };
        if ends.0 == node
            && let Some(p) = part(ends.1)
        {
            out.push((p, format!("{} {}", label(ends.2), ends.3)));
        }
    }
    for s in view.stubs.iter().filter(|s| s.node == node) {
        if s.output != input
            && let Some(p) = part(&s.port)
        {
            out.push((p, label(&s.other).to_owned()));
        }
    }
    out.sort();
    out
}

impl Arrows {
    /// Draws a box's arrows and badges; a clicked arrow comes back.
    /// `live`: the page is saved, so it can keep the choice.
    pub(super) fn show(&self, ui: &mut Ui, f: &BoxFrame, live: bool) -> Option<Split> {
        let zoom = f.transform.zoom;
        if zoom < MIN_ZOOM {
            return None;
        }
        let node = &f.canvas_box.id.0;
        let mut out = None;
        for a in self.0.get(node).into_iter().flatten() {
            let id = ui.id().with(("split-port", node, &a.port));
            let every = ui.input(|i| i.modifiers.alt);
            if arrow(ui, f, (a.side, a.y, a.open), live.then_some(id), &a.port) {
                out = Some(Split {
                    node: node.clone(),
                    port: (!every).then(|| a.port.clone()),
                    on: !a.open,
                });
            }
            for (side, parts) in &a.badges {
                badge(ui, f, (node, a), *side, parts);
            }
        }
        out
    }
}

/// Draws the arrow of composed port `port`, on the row at `y`, and answers
/// whether it was clicked. Without an `id` it can't be.
pub(super) fn arrow(
    ui: &Ui,
    f: &BoxFrame,
    (side, y, open): (Side, f32, bool),
    id: Option<Id>,
    port: &str,
) -> bool {
    let zoom = f.transform.zoom;
    if zoom < MIN_ZOOM {
        return false;
    }
    let y = f.rect.top() + y * zoom;
    let half = ARROW_W / 2.;
    let x = match side {
        Side::Input => f.rect.left() + (ARROW_LEFT + half) * zoom,
        Side::Output => f.rect.right() - (ARROW_LEFT + half) * zoom,
    };
    let rect = Rect::from_center_size(Pos2::new(x, y), vec2(ARROW_W, ARROW_W) * zoom);
    let mut colour = crate::node_canvas::schematic_look::MARK;
    let mut clicked = false;
    if let Some(id) = id.filter(|_| f.panel.contains_rect(rect)) {
        let hit = ui.interact(rect, id, Sense::click());
        if hit.hovered() {
            colour = Color32::WHITE;
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        clicked = hit.clicked();
        hit.on_hover_text(tip(port, open));
    }
    f.painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        if open { "▾" } else { "▸" },
        FontId::proportional(ARROW_SIZE * zoom),
        colour,
    );
    clicked
}

fn tip(port: &str, open: bool) -> String {
    let what = if open {
        "one row again"
    } else {
        "a row per part, each with its value"
    };
    let verb = if open { "Close" } else { "Open" };
    format!("{verb} {port}: {what} (Alt-click: every port of this node)")
}

/// The parts wired behind a closed port, beside its dot (NG-122).
fn badge(ui: &Ui, f: &BoxFrame, (node, a): (&str, &Arrow), side: Side, parts: &[(String, String)]) {
    let zoom = f.transform.zoom;
    let mut letters: Vec<String> = parts.iter().map(|(p, _)| p.to_lowercase()).collect();
    letters.dedup();
    let font = FontId::proportional(BADGE_SIZE * zoom);
    let text = f
        .painter
        .layout_no_wrap(letters.join(" "), font, Color32::BLACK);
    let size = text.size() + vec2(2. * BADGE_PAD, 0.) * zoom;
    let y = f.rect.top() + (a.y - BADGE_UP) * zoom;
    let x = match side {
        Side::Input => f.rect.left() - BADGE_OUT * zoom - size.x / 2.,
        Side::Output => f.rect.right() + BADGE_OUT * zoom + size.x / 2.,
    };
    let rect = Rect::from_center_size(Pos2::new(x, y), size);
    let round = CornerRadius::same((size.y / 2.) as u8);
    f.painter
        .rect_filled(rect, round, crate::node_canvas::schematic_look::MARK);
    f.painter
        .galley(rect.center() - text.size() / 2., text, Color32::BLACK);
    let id: Id = ui.id().with(("split-badge", node, &a.port, side));
    let list: Vec<String> = parts
        .iter()
        .map(|(p, other)| format!("{p}: {other}"))
        .collect();
    ui.interact(rect, id, egui::Sense::hover())
        .on_hover_text(format!(
            "{} is wired by its parts\n{}",
            a.port,
            list.join("\n")
        ));
}
