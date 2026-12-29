//! What feeds a step, chosen from a Mesh Stack's own tab (NG-467;
//! Sylvain, 2026-12-28): a right-click on the left port column, or a
//! step's input let go on it, lists the scene's items, then the picked
//! item's channels; a mesh field takes the item itself. From the column's
//! empty space no step is known yet, so a last list asks which step value
//! (or mesh field) takes it. The pick makes the same link as wiring it on
//! the rig, one undo step; Esc or a click outside changes nothing.

use super::schematic_channel_pick::PickRow;
use super::schematic_menu_list::{MENU_MARGIN, RowLook, menu_frame, menu_row, scrolled_rows};
use crate::*;
use operandi_core::nodes::graph_model::PortType;
use operandi_core::rigging::rig_port_types::item_channel_type;
use operandi_core::stack_level::{self, CURVE, MESH, StackGraph};
use operandi_core::stack_values;
use std::collections::BTreeSet;

/// The list's width, in points: room for a step's name and its value's.
const FEED_W: f32 = 190.;

/// The open list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FeedPick {
    /// The step and its port that is fed; `None` until the last list.
    pub(super) to: Option<(String, String)>,
    /// The item picked in the first list.
    pub(super) item: Option<u64>,
    /// The channel picked in the second one (`mesh`: the item's mesh).
    pub(super) channel: Option<String>,
    pub(super) search: String,
    at: Pos2,
}

/// One line of a list, and what picking it names.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FeedRow {
    pub(super) key: String,
    pub(super) row: PickRow,
}

impl FeedRow {
    fn new(key: String, name: String, refused: Option<String>) -> Self {
        let row = PickRow { name, refused };
        Self { key, row }
    }
}

/// Whether a type is read from an item as a whole, not from a channel.
fn whole(ty: &PortType) -> bool {
    matches!(ty, PortType::Mesh | PortType::Curve)
}

/// Whether an item holds a mesh another stack can read.
fn holds_mesh(i: &operandi_core::Item) -> bool {
    i.camera.is_none()
        && i.light.is_none()
        && i.backdrop.is_none()
        && i.texture.is_none()
        && i.locator.is_none()
        && i.environment.is_none()
}

/// Whether item `from`'s stack reads `mesh`, directly or through others:
/// feeding it back would make the stack depend on itself.
fn reads(e: &operandi_core::Editor, from: u64, mesh: u64) -> bool {
    let (mut seen, mut next) = (BTreeSet::new(), vec![from]);
    while let Some(id) = next.pop() {
        if id == mesh {
            return true;
        }
        let stacked = e.scene.item(id).is_some_and(|i| i.mesh_stack.is_some());
        if !seen.insert(id) || !stacked {
            continue;
        }
        let Ok(g) = stack_level::build(e, id) else {
            continue;
        };
        let linked = g
            .wires
            .iter()
            .filter(|w| matches!(w.from_port.as_str(), MESH | CURVE));
        next.extend(linked.filter_map(|w| w.from.strip_prefix("item:")?.parse::<u64>().ok()));
    }
    false
}

impl FeedPick {
    pub(super) fn new(to: Option<(String, String)>, at: Pos2) -> Self {
        Self {
            to,
            item: None,
            channel: None,
            search: String::new(),
            at,
        }
    }

    /// The type of the port that is fed, once it's known.
    fn takes(&self, g: &StackGraph) -> Option<PortType> {
        let (step, port) = self.to.as_ref()?;
        Some(g.node(step)?.input(port)?.ty.clone())
    }

    /// The list's heading.
    pub(super) fn title(&self, scene: &Scene, g: &StackGraph) -> String {
        let into = self.to.as_ref().map(|(step, port)| {
            let label = g.node(step).map_or("", |n| n.label.as_str());
            format!("{label} {port}")
        });
        let item = self.item.and_then(|i| scene.item(i));
        let name = item.map(|i| i.name.as_str());
        match (name, &self.channel, into) {
            (None, _, Some(into)) => format!("What feeds {into}"),
            (None, _, None) => "Feed a step from".into(),
            (Some(n), None, Some(into)) => format!("{n} → {into}"),
            (Some(n), None, None) => n.to_owned(),
            (Some(n), Some(c), _) => format!("{n} {c} → step"),
        }
    }

    /// The open list's lines, before the search.
    pub(super) fn rows(&self, e: &operandi_core::Editor, g: &StackGraph) -> Vec<FeedRow> {
        match (self.item, &self.channel) {
            (None, _) => self.item_rows(e, g),
            (Some(item), None) => self.channel_rows(&e.scene, g, item),
            (Some(item), Some(channel)) => step_rows(&e.scene, g, item, channel),
        }
    }

    fn item_rows(&self, e: &operandi_core::Editor, g: &StackGraph) -> Vec<FeedRow> {
        let for_mesh = self.takes(g).is_some_and(|ty| whole(&ty));
        e.scene
            .items
            .iter()
            .filter(|i| i.id != g.item && (!for_mesh || holds_mesh(i)))
            .map(|i| {
                let back = for_mesh && reads(e, i.id, g.item);
                let why = back.then(|| "It already reads this mesh".to_owned());
                FeedRow::new(i.id.to_string(), i.name.clone(), why)
            })
            .collect()
    }

    fn channel_rows(&self, scene: &Scene, g: &StackGraph, item: u64) -> Vec<FeedRow> {
        let takes = self.takes(g);
        let mut rows = Vec::new();
        // The item's mesh, when a step can still be chosen for it.
        let fields = !super::stack_frames::mesh_fields(g).is_empty();
        if takes.is_none() && fields && scene.item(item).is_some_and(holds_mesh) {
            rows.push(FeedRow::new(MESH.into(), MESH.into(), None));
        }
        for c in operandi_core::animation::keyable_channels(scene, item) {
            let refused = takes.as_ref().and_then(|to| {
                let ty = item_channel_type(scene, item, &c);
                (!stack_values::fits(&ty, to))
                    .then(|| format!("A {} doesn't fit a {} value", ty.name(), to.name()))
            });
            rows.push(FeedRow::new(c.clone(), c, refused));
        }
        rows
    }

    /// What picking line `key` does: the next list, or the command line
    /// that makes the link.
    pub(super) fn choose(&mut self, g: &StackGraph, level: &str, key: &str) -> Option<String> {
        self.search.clear();
        let takes = self.takes(g);
        if self.item.is_none() {
            self.item = key.parse().ok();
            if !takes.as_ref().is_some_and(whole) {
                return None;
            }
        } else if self.channel.is_none() {
            self.channel = Some(key.to_owned());
            self.to.as_ref()?;
        } else {
            let (step, port) = key.split_once('.')?;
            self.to = Some((step.to_owned(), port.to_owned()));
        }
        let (step, port) = self.to.as_ref()?;
        // A curve field reads the item's curves (NG-281).
        let from = match self.takes(g) {
            Some(PortType::Curve) => CURVE,
            Some(PortType::Mesh) => MESH,
            _ => self.channel.as_deref()?,
        };
        Some(format!(
            "operandi.graph.connect level:{level} from:{}.{from} to:{step}.{port}",
            stack_level::item_key(self.item?)
        ))
    }
}

/// The last list: every step value (or mesh field) that takes `channel`
/// of `item`.
fn step_rows(scene: &Scene, g: &StackGraph, item: u64, channel: &str) -> Vec<FeedRow> {
    let label = |step: &str| g.node(step).map_or("", |n| n.label.as_str());
    let row = |step: &str, port: &str| {
        let name = format!("{} {port}", label(step));
        FeedRow::new(format!("{step}.{port}"), name, None)
    };
    if channel == MESH {
        let fields = super::stack_frames::mesh_fields(g);
        return fields.iter().map(|(s, f)| row(s, f)).collect();
    }
    let gives = item_channel_type(scene, item, channel);
    operandi_core::animation::keyable_channels(scene, g.item)
        .iter()
        .filter(|c| stack_values::fits(&gives, &stack_values::value_type(scene, g.item, c)))
        .filter_map(|c| {
            let (op, key) = stack_values::split(c)?;
            let step = stack_level::op_key(op);
            g.node(&step)?;
            Some(row(&step, key))
        })
        .collect()
}

impl Operandi {
    /// Shows the open list; returns the picked link's line.
    pub(super) fn stack_feed_menu(&mut self, ui: &Ui, g: &StackGraph, level: &str) -> Vec<String> {
        let Some(mut pick) = self.schematic.stack.feed.take() else {
            return Vec::new();
        };
        let all = pick.rows(&self.editor, g);
        let title = pick.title(&self.editor.scene, g);
        let screen = ui.ctx().content_rect();
        let fits = pick.at.x + FEED_W + 2. * MENU_MARGIN <= screen.right();
        let pivot = if fits {
            Align2::LEFT_CENTER
        } else {
            Align2::RIGHT_CENTER
        };
        let mut chosen: Option<String> = None;
        let shown = egui::Area::new(egui::Id::new("stack-feed"))
            .pivot(pivot)
            .fixed_pos(pick.at)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                menu_frame(ui).show(ui, |ui| {
                    ui.set_width(FEED_W);
                    ui.weak(title);
                    chosen = feed_list(ui, &mut pick, &all);
                });
            });
        if let Some(key) = chosen {
            if let Some(line) = pick.choose(g, level, &key) {
                return vec![line];
            }
            self.schematic.stack.feed = Some(pick);
            return Vec::new();
        }
        let menu = shown.response.rect;
        let close = ui.input(|i| {
            let outside = |p: Pos2| !menu.contains(p);
            i.key_pressed(egui::Key::Escape)
                || i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(outside)
        });
        if !close {
            self.schematic.stack.feed = Some(pick);
        }
        Vec::new()
    }
}

/// The search field and the lines that match it; returns the picked one.
fn feed_list(ui: &mut Ui, pick: &mut FeedPick, all: &[FeedRow]) -> Option<String> {
    let field = ui.add(
        crate::controls::field_edit::singleline(&mut pick.search)
            .hint_text("Search")
            .frame(false)
            .desired_width(f32::INFINITY),
    );
    crate::controls::numeric_tab::register(ui, &field, Some(&pick.search));
    field.request_focus();
    ui.separator();
    let search = pick.search.trim().to_lowercase();
    let rows: Vec<&FeedRow> = all
        .iter()
        .filter(|r| r.row.name.to_lowercase().contains(&search))
        .collect();
    let mut chosen = None;
    // Enter takes the first line that fits.
    if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        let first = rows.iter().find(|r| r.row.refused.is_none());
        chosen = first.map(|r| r.key.clone());
    }
    let look = RowLook {
        input: true,
        held: false,
        pointer: None,
        dot: None,
    };
    scrolled_rows(ui, all.len(), |ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        if rows.is_empty() {
            ui.weak("Nothing to choose from");
        }
        for r in rows {
            if menu_row(ui, &r.row, &look).clicked {
                chosen = Some(r.key.clone());
            }
        }
    });
    chosen
}
