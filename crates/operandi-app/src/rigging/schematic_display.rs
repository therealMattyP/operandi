//! How the rig Schematic draws its nodes (node graph plan 1.5, #1387;
//! spec NG-44, NG-75..79, NG-92, NG-110): compact or expanded nodes,
//! double-click to expand one node at a time, the flow's orientation,
//! port types' dot colours and shapes, and node families' header strips.
//!
//! Each rig page keeps its own flow and display, saved with it
//! (`operandi.rig.schematicFlow`, `operandi.rig.schematicDisplay`,
//! NG-44, NG-156, NG-157); a new page starts with the rig's default flow
//! and display (Preferences › Node Graph). Which node is expanded lasts
//! for the session.
use super::stack_frame_flow::FrameFlow;
use crate::node_canvas::dots::Orientation;
use crate::node_canvas::model::DotShape;
use crate::*;
use operandi_core::nodes::graph_model::{Direction, PortType};
use operandi_core::rig_schematic::Node;
use operandi_core::rigging::rig_port_types::{item_channel_type, piece_port_type};
use operandi_core::rigging::schematic_flow::{self, Display, Flow};
use operandi_core::rigging::schematic_pages::{self, PageId};
use operandi_core::schematic_layout::{ADD, Metrics};

pub(super) use operandi_core::schematic_layout::COMPACT_H;

/// Family colours for the header strip (NG-92; Q8: a short fixed list).
/// Placeholders until the theme has tokens (NG-138), never the accent.
const ITEM_FAMILY: Color32 = Color32::from_rgb(110, 150, 200);
const CONSTRAINT_FAMILY: Color32 = Color32::from_rgb(200, 120, 90);
const LINK_FAMILY: Color32 = Color32::from_rgb(120, 180, 120);
const MATH_FAMILY: Color32 = Color32::from_rgb(170, 140, 210);

/// What the model needs to know about how nodes are drawn this frame.
pub(super) struct NodeLook<'a> {
    pub scene: &'a Scene,
    /// The page shows nodes compact (NG-75).
    pub compact: bool,
    /// The node expanded on a compact page (NG-76a).
    pub expanded: Option<&'a str>,
    pub metrics: &'a Metrics,
    /// The flow runs down the page: compact nodes grow sideways with
    /// their ports, not down.
    pub vertical: bool,
}

/// Where and how one node is drawn.
pub(super) struct NodePlace {
    /// `[x, y, w, h]` in page units.
    pub rect: [f32; 4],
    pub compact: bool,
    /// Expanded on a compact page: drawn on top with a shadow (NG-76a).
    pub raised: bool,
}

impl NodeLook<'_> {
    /// A compact node's size: its ports set the side across the flow.
    fn compact_size(&self, n: &Node) -> [f32; 2] {
        super::stack_frames::rig_compact_size(self.scene, n, self.vertical)
    }

    /// The node `n` saved (or shown) with its top-left at `at`: compact on
    /// a compact page; expanded around the compact box's centre when it's
    /// the expanded node, so it grows in every direction (NG-76a).
    pub fn place(&self, n: &Node, at: [f32; 2]) -> NodePlace {
        let full = super::stack_frames::rig_expanded_size(self.scene, n, self.metrics);
        if !self.compact {
            return NodePlace {
                rect: [at[0], at[1], full[0], full[1]],
                compact: false,
                raised: false,
            };
        }
        let small = self.compact_size(n);
        if self.expanded != Some(n.key.as_str()) {
            return NodePlace {
                rect: [at[0], at[1], small[0], small[1]],
                compact: true,
                raised: false,
            };
        }
        let x = at[0] + (small[0] - full[0]) / 2.;
        let y = at[1] + (small[1] - full[1]) / 2.;
        NodePlace {
            rect: [x, y, full[0], full[1]],
            compact: false,
            raised: true,
        }
    }

    /// A port's type (NG-21): an item node's channel, or a piece's port.
    pub fn port_type(&self, n: &Node, port: &str, output: bool) -> PortType {
        if port == ADD {
            return PortType::Number;
        }
        if !n.piece {
            return item_channel_type(self.scene, n.id, port);
        }
        let direction = if output {
            Direction::Output
        } else {
            Direction::Input
        };
        match self.scene.animation.rig.piece(n.id) {
            Some(piece) => piece_port_type(piece, port, direction),
            None => PortType::Number,
        }
    }

    /// A port's colour and icon (the card look, NG-110).
    pub fn port_dot(&self, n: &Node, port: &str, output: bool) -> (Color32, DotShape) {
        crate::node_canvas::port_icons::card_look(&self.port_type(n, port, output))
    }

    /// The node's family strip (NG-92): items, constraints, links and
    /// modifiers, Math.
    pub fn family(&self, n: &Node) -> Color32 {
        if !n.piece {
            return ITEM_FAMILY;
        }
        match self.scene.animation.rig.piece(n.id) {
            Some(p) if p.kind == "mod.math" => MATH_FAMILY,
            Some(p) if operandi_core::rig_eval::channel_piece(p) => LINK_FAMILY,
            _ => CONSTRAINT_FAMILY,
        }
    }
}

impl Operandi {
    /// The flow's orientation on the rig page shown (NG-44: each page has
    /// its own, a new one starting with the rig's default).
    pub(super) fn schematic_orientation(&self) -> Orientation {
        if self.schematic_vertical() {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        }
    }

    /// The rig's default flow (Preferences › Node Graph › Default flow,
    /// NG-44): the flow a new page starts with.
    pub(crate) fn rig_default_flow(&self) -> Flow {
        if self.ui_preferences.rig_vertical {
            Flow::Vertical
        } else {
            Flow::Horizontal
        }
    }

    /// The display a new page starts with (Preferences › Node Graph ›
    /// Default Nodes).
    pub(crate) fn rig_default_display(&self) -> Display {
        if self.ui_preferences.graph_compact {
            Display::Compact
        } else {
            Display::Expanded
        }
    }

    /// The arguments a new rig page is made with (`workspaceAdd`): the
    /// rig's default flow and display (NG-44).
    pub(crate) fn new_page_looks(&self) -> String {
        format!(
            " flow:{} display:{}",
            self.rig_default_flow().name(),
            self.rig_default_display().name()
        )
    }

    /// The rig page the panel shows: the one picked, else the first.
    fn schematic_shown_page(&self) -> Option<PageId> {
        let pages = schematic_pages::pages(&self.editor.scene);
        self.schematic
            .page
            .filter(|p| pages.iter().any(|(q, _)| q == p))
            .or(pages.first().map(|p| p.0))
    }

    /// The flow of `page` (its own, else the rig's default).
    pub(crate) fn page_flow(&self, page: Option<PageId>) -> Flow {
        let default = self.rig_default_flow();
        page.map_or(default, |p| {
            schematic_flow::page_flow(&self.editor.scene, p, default)
        })
    }

    /// The display of `page` (its own, else the default for new pages).
    pub(crate) fn page_display(&self, page: Option<PageId>) -> Display {
        let default = self.rig_default_display();
        page.map_or(default, |p| {
            schematic_flow::page_display(&self.editor.scene, p, default)
        })
    }

    /// The rig page shown runs top to bottom (NG-44).
    pub(crate) fn schematic_vertical(&self) -> bool {
        self.page_flow(self.schematic.page) == Flow::Vertical
    }

    /// The rig page shown draws its nodes compact (NG-75).
    pub(crate) fn schematic_compact(&self) -> bool {
        self.page_display(self.schematic.page) == Display::Compact
    }

    /// The safe zone argument for lines that arrange, when it isn't the
    /// default (NG-212f).
    pub(super) fn safe_zone_arg(&self) -> String {
        let safe = self.ui_preferences.arrange_safe_zone;
        if safe == super::schematic_pin_ui::DEFAULT_SAFE_ZONE {
            String::new()
        } else {
            format!(" safeZone:{safe}")
        }
    }

    /// `operandi.graph.display display:compact|expanded|toggle
    /// [node:<key>]` (NG-75, NG-76a, NG-157): without `node`, the page
    /// shows nodes compact or expanded (saved with it, one undo step,
    /// arranged again when the new sizes crowd its nodes); with it, that
    /// node is expanded or shrunk on a compact page, one at a time, and
    /// nothing is arranged.
    pub(crate) fn graph_display_command(&mut self, rest: &str) {
        let mut display = None;
        let mut node = None;
        for word in rest.split_whitespace() {
            if let Some(v) = word.strip_prefix("display:") {
                display = Some(v);
            } else if let Some(v) = word.strip_prefix("node:") {
                node = Some(v);
            }
        }
        let Some(display) = display.filter(|d| ["compact", "expanded", "toggle"].contains(d))
        else {
            return self.graph_refuse(
                "operandi.graph.display: display is compact, expanded or toggle".into(),
            );
        };
        if let Some(key) = node {
            return self.schematic_expand(key, display);
        }
        let page = self.schematic_shown_page();
        let before = self.page_display(page);
        let compact = match display {
            "compact" => true,
            "expanded" => false,
            _ => before != Display::Compact,
        };
        let new = if compact {
            Display::Compact
        } else {
            Display::Expanded
        };
        self.schematic.expanded = None;
        if let Some(page) = page.filter(|_| before != new) {
            let vertical = self.page_flow(Some(page)) == Flow::Vertical;
            // The unfolded stacks drawn the new way (NG-465, NG-212h).
            let (inner, sizes) = self.frames_for_arrange(FrameFlow { vertical, compact });
            let line = format!(
                "operandi.rig.schematicDisplay workspace:{{ws}} display:{}{}{}{sizes}",
                new.name(),
                if vertical { " vertical:true" } else { "" },
                self.safe_zone_arg()
            );
            // A page not saved yet is saved with the display it shows,
            // then changed, in one step.
            self.schematic_page_change(page, "Node Display", inner, line);
        }
        self.status = format!("Schematic nodes: {}", new.name());
    }

    /// Runs `line` on `page` (`{ws}`), saving the page first when it isn't
    /// yet, all in one undo step.
    fn schematic_page_change(
        &mut self,
        page: PageId,
        label: &str,
        mut lines: Vec<String>,
        line: String,
    ) {
        let view = self.schematic_page(page);
        self.schematic_on_page(page, &view, line, &mut lines);
        let lines = super::schematic_select::folded(label, lines);
        self.schematic_run(lines);
    }

    /// Expands or shrinks the node `key` (NG-76a): one node is expanded
    /// at a time, and the status bar says when another shrinks back.
    fn schematic_expand(&mut self, key: &str, display: &str) {
        if !self.schematic_compact() {
            self.status = "Every node is already expanded on this page".into();
            return;
        }
        let open = self.schematic.expanded.as_deref() == Some(key);
        let expand = match display {
            "expanded" => true,
            "compact" => false,
            _ => !open,
        };
        let label = |a: &Operandi, k: &str| a.schematic_node_label(k);
        if !expand {
            if open {
                self.schematic.expanded = None;
            }
            self.status = format!("{} shrinks back", label(self, key));
            return;
        }
        let before = self.schematic.expanded.replace(key.to_owned());
        self.status = match before.filter(|b| b != key) {
            Some(b) => format!(
                "{} expanded; {} shrinks back",
                label(self, key),
                label(self, &b)
            ),
            None => format!("{} expanded", label(self, key)),
        };
    }

    /// A node's label on the shown page, else its key.
    fn schematic_node_label(&self, key: &str) -> String {
        self.schematic
            .shown_page_view()
            .and_then(|v| v.schematic.nodes.iter().find(|n| n.key == key))
            .map_or_else(|| key.to_owned(), |n| n.label.clone())
    }

    /// `operandi.graph.orientation value:horizontal|vertical|toggle
    /// [scope:level|rig]` (NG-44, NG-156): with `scope:level` (the
    /// default), the rig page shown takes the flow and is arranged along
    /// it, one undo step; with `scope:rig`, the rig's default flow for
    /// new pages (Preferences › Node Graph), a user preference.
    pub(crate) fn graph_orientation_command(&mut self, rest: &str) {
        let mut value = None;
        let mut scope = "level";
        for word in rest.split_whitespace() {
            if let Some(v) = word.strip_prefix("scope:") {
                scope = v;
            } else {
                value = Some(word.trim_start_matches("value:"));
            }
        }
        let value = value.unwrap_or("");
        let current = match scope {
            "level" => self.page_flow(self.schematic_shown_page()),
            "rig" => self.rig_default_flow(),
            "mesh" | "stack" | "material" | "tool" => {
                return self.graph_refuse(format!(
                    "operandi.graph.orientation: only the rig has a default flow yet; {scope} graphs flow left to right"
                ));
            }
            other => {
                return self.graph_refuse(format!(
                    "operandi.graph.orientation: scope is level or rig, not \"{other}\""
                ));
            }
        };
        let flow = match value {
            "toggle" if current == Flow::Vertical => Flow::Horizontal,
            "toggle" => Flow::Vertical,
            v => match Flow::parse(v) {
                Some(f) => f,
                None => {
                    return self.graph_refuse(format!(
                        "operandi.graph.orientation: value is horizontal, vertical or toggle, not \"{v}\""
                    ));
                }
            },
        };
        if scope == "rig" {
            self.ui_preferences.rig_vertical = flow == Flow::Vertical;
            self.save_ui_preferences();
            self.status = format!(
                "New rig pages flow {}; pages already made keep their own",
                flow_words(flow)
            );
            return;
        }
        self.schematic_set_flow(flow);
    }

    /// The Flow buttons (NG-156): the page shown takes `flow` and is
    /// arranged along it, selection kept.
    fn schematic_set_flow(&mut self, flow: Flow) {
        if self.schematics.current_mut().domain != crate::nodes::schematic_instances::Domain::Rig {
            return self.graph_refuse(
                "A Mesh Stack graph flows left to right for now: Flow works on rig pages".into(),
            );
        }
        let Some(page) = self.schematic_shown_page() else {
            return self.graph_refuse("Open a rig page first".into());
        };
        if self.page_flow(Some(page)) == flow {
            self.status = format!("This page already flows {}", flow_words(flow));
            return;
        }
        let compact = self.page_display(Some(page)) == Display::Compact;
        // The unfolded stacks laid along the new flow (NG-465, NG-212h).
        let vertical = flow == Flow::Vertical;
        let (inner, sizes) = self.frames_for_arrange(FrameFlow { vertical, compact });
        let line = format!(
            "operandi.rig.schematicFlow workspace:{{ws}} flow:{}{}{}{sizes}",
            flow.name(),
            if compact { " compact:true" } else { "" },
            self.safe_zone_arg()
        );
        self.schematic_page_change(page, "Flow", inner, line);
        // A drag started in the old axes can't commit in the new ones.
        self.schematic.canvas = Default::default();
        self.status = format!(
            "This page flows {} and was arranged along it",
            flow_words(flow)
        );
    }

    /// `operandi.graph.portLinks value:on|off|toggle` (NG-127d): a view
    /// setting, saved with the user's preferences.
    pub(crate) fn graph_port_links_command(&mut self, rest: &str) {
        let value = rest.trim().trim_start_matches("value:").trim();
        let on = match value {
            "on" => true,
            "off" => false,
            "toggle" => !self.ui_preferences.graph_port_links,
            other => {
                return self.graph_refuse(format!(
                    "operandi.graph.portLinks: value is on, off or toggle, not \"{other}\""
                ));
            }
        };
        self.ui_preferences.graph_port_links = on;
        self.save_ui_preferences();
        self.status = format!("Port links {}", if on { "shown" } else { "hidden" });
    }

    fn graph_refuse(&mut self, why: String) {
        self.status = why;
        self.last_failure = Some(self.status.clone());
    }

    /// The toolbar's Nodes switch (NG-75, NG-157); it runs its command
    /// (every button is a command, NG-350).
    pub(super) fn schematic_nodes_buttons(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        use crate::nodes::schematic_bar_widgets::{BarGlyph, bar_label, bar_segments};
        bar_label(ui, "Mode");
        let compact = self.schematic_compact();
        let tip = |value: &str| {
            format!(
                "{value}: draw this page's nodes {value}, saved with it (one undo step; arranged again if nodes end up closer than the safe zone). Double-click a compact node to expand it\noperandi.graph.display display:{value}"
            )
        };
        let (c, e) = (tip("compact"), tip("expanded"));
        let items = [
            (BarGlyph::Compact, compact, c.as_str()),
            (BarGlyph::Expanded, !compact, e.as_str()),
        ];
        if let Some(i) = bar_segments(ui, &items, None) {
            let value = ["compact", "expanded"][i];
            lines.push(format!("operandi.graph.display display:{value}"));
        }
    }

    /// The toolbar's Flow switch (NG-44, NG-156).
    pub(super) fn schematic_flow_buttons(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        use crate::nodes::schematic_bar_widgets::{BarGlyph, bar_label, bar_segments};
        bar_label(ui, "Flow");
        let vertical = self.schematic_vertical();
        let flows = [Flow::Horizontal, Flow::Vertical];
        let tip = |flow: Flow| {
            format!(
                "This page's data flows {}: picking it arranges the whole page along the new flow (saved with the page, one undo step). New pages start with Preferences › Node Graph › Default Flow\noperandi.graph.orientation value:{}",
                flow_words(flow),
                flow.name()
            )
        };
        let (h, v) = (tip(flows[0]), tip(flows[1]));
        let items = [
            (BarGlyph::FlowRight, !vertical, h.as_str()),
            (BarGlyph::FlowDown, vertical, v.as_str()),
        ];
        if let Some(i) = bar_segments(ui, &items, None) {
            let value = flows[i].name();
            lines.push(format!("operandi.graph.orientation value:{value}"));
        }
    }
}

/// How a flow reads in the status bar.
fn flow_words(flow: Flow) -> &'static str {
    match flow {
        Flow::Horizontal => "left to right",
        Flow::Vertical => "top to bottom",
    }
}
