//! New nodes on a Node Material's graph (S3, #2726; NG-311e): the Add
//! browser on empty space (NG-457), on a wire let go there (NG-173) and
//! into a wire (NG-458). It offers core's list (`graph_kinds`), only the
//! kinds that fit when there is a wire. The node, its wires and the room
//! made for it are one undo step.
use super::material_canvas::placed;
use super::material_wires::{Wires, node};
use crate::Operandi;
use crate::add_browser::{Catalog, Entry};
use crate::node_canvas::model::{CanvasModel, PortRef, Side};
use crate::nodes::material_level::{AddTo, Adding, Offer, address, closed_sizes, port_name};
use crate::nodes::material_places::ROOM;
use eframe::egui::{self, Pos2, Rect};
use operandi_core::materialx::source::NodeAt;
use operandi_core::nodes::graph_add_list::{graph_kinds, input_taking, output_giving};
use operandi_core::nodes::graph_layer_check::End;
use operandi_core::nodes::graph_layer_edit::GraphEdit;
use operandi_core::nodes::material_graph::{FREE, OUTPUT_KEY};
use operandi_core::nodes::mtlx_graph::{self, GraphLevel, to_mtlx_place};

/// The Add browser's key for a material graph, and its one root folder.
const KEY: &str = "material-graph-add";
const ROOT: &str = "Nodes";

/// Nodes and the places they move to.
type Moved = Vec<(String, [f32; 2])>;

/// The output and the input of wire `id`.
fn wire_ends(level: &GraphLevel, id: &str) -> Option<(PortRef, PortRef)> {
    let w = level.graph.wires.iter().find(|w| w.to.to_string() == id)?;
    let port = |p: &operandi_core::nodes::graph_model::PortRef, side| {
        PortRef::new(p.node.to_string(), port_name(p), side)
    };
    Some((port(&w.from, Side::Output), port(&w.to, Side::Input)))
}

/// The output that feeds a node added to `to`, and the input it feeds.
fn around(level: &GraphLevel, to: &AddTo) -> (Option<PortRef>, Option<PortRef>) {
    match to {
        AddTo::At(_) => (None, None),
        AddTo::From(p, _) if p.side == Side::Output => (Some(p.clone()), None),
        AddTo::From(p, _) => (None, Some(p.clone())),
        AddTo::Into(id) => wire_ends(level, id).unzip(),
    }
}

/// The kinds that can go where `to` says.
fn offers(w: &Wires, to: &AddTo) -> Result<Vec<Offer>, String> {
    let check = w.check().ok_or("This graph can't be read")?;
    let (from, into) = around(w.level, to);
    let gives = from.map(|p| check.output_type(&w.end(&p)?)).transpose()?;
    let takes = into.map(|p| check.input_type(&w.end(&p)?)).transpose()?;
    let fitting = graph_kinds().filter_map(|kind| {
        let input = gives.as_deref().map(|ty| input_taking(kind, ty));
        let output = takes.as_deref().map(|ty| output_giving(kind, ty));
        let fits = input != Some(None) && output != Some(None);
        fits.then(|| Offer {
            kind,
            input: input.flatten(),
            output: output.flatten(),
        })
    });
    Ok(fitting.collect())
}

/// Where a node `width` wide goes between the boxes of a wire's two ends,
/// and the boxes that move right to make room for it. A wire running
/// backwards gets it with nothing moved (NG-458).
fn between(model: &CanvasModel, (from, to): (&str, &str), width: f32) -> Option<([f32; 2], Moved)> {
    let rect = |key: &str| {
        let found = model.boxes.iter().find(|b| b.id.0 == key);
        found.map(|b| b.page_rect())
    };
    let (a, b) = (rect(from)?, rect(to)?);
    let y = (a.top() + b.top()) / 2.;
    let space = b.left() - a.right();
    if space < 0. {
        let x = (a.center().x + b.center().x - width) / 2.;
        return Some(([x, y], Vec::new()));
    }
    let need = width + 2. * ROOM - space;
    if need <= 0. {
        return Some(([a.right() + (space - width) / 2., y], Vec::new()));
    }
    let past = model.boxes.iter().filter(|x| x.movable && x.id.0 != from);
    let moved = past.filter(|x| x.rect[0] >= b.left() - 0.5);
    let moved = moved.map(|x| (x.id.0.clone(), [x.rect[0] + need, x.rect[1]]));
    Some(([a.right() + ROOM, y], moved.collect()))
}

/// The new node of an offer, before it has a place.
struct NewNode {
    node: NodeAt,
    key: String,
    add: GraphEdit,
    wires: Vec<GraphEdit>,
}

fn connect(from: End, to: End) -> GraphEdit {
    GraphEdit::Connect {
        from: from.0,
        output: from.1,
        to: to.0,
        input: to.1,
    }
}

fn new_node(w: &Wires, offer: &Offer, to: &AddTo) -> Result<NewNode, String> {
    // The level's own end names the group it is in, if any.
    let end = PortRef::new(OUTPUT_KEY, "", Side::Input);
    let nodegraph = w.end(&end)?.0.nodegraph;
    let check = w.check().ok_or("This graph can't be read")?;
    let name = check.new_name(nodegraph.as_deref(), offer.kind);
    let node = NodeAt {
        nodegraph: nodegraph.clone(),
        name: name.clone(),
    };
    let (from, into) = around(w.level, to);
    let mut wires = Vec::new();
    if let (Some(from), Some(input)) = (from, offer.input) {
        wires.push(connect(w.end(&from)?, (node.clone(), input.into())));
    }
    if let (Some(into), Some(output)) = (into, offer.output) {
        wires.push(connect((node.clone(), output.into()), w.end(&into)?));
    }
    Ok(NewNode {
        key: format!("{FREE}:{name}"),
        add: GraphEdit::Add {
            nodegraph,
            category: offer.kind.category.into(),
            ty: offer.kind.ty.into(),
            name: Some(name),
            at: to_mtlx_place([0., 0.]),
        },
        node,
        wires,
    })
}

impl Operandi {
    /// Tab over the graph: into the selected wire, else at the pointer.
    pub(super) fn material_add_key(&mut self) {
        let shell = &self.graph_window.level.shell;
        let mut wires = shell.selected_wires.iter();
        let to = match (wires.next(), wires.next()) {
            (Some(id), None) => AddTo::Into(id.clone()),
            _ => AddTo::At(shell.pointer_page),
        };
        let screen = shell.pointer;
        self.material_add_open(to, screen);
    }

    /// Opens the Add browser at `screen`, with the kinds that fit `to`.
    pub(super) fn material_add_open(&mut self, to: AddTo, screen: Pos2) {
        if !self.material_editable() {
            return;
        }
        let offers = match self.material_wires(|w| offers(w, &to)).and_then(|o| o) {
            Ok(offers) if offers.is_empty() => {
                self.status = "No kind of node fits this wire".into();
                return;
            }
            Ok(offers) => offers,
            Err(why) => {
                self.status = why;
                return;
            }
        };
        let (state, anchor) = self
            .add_browsers
            .entry(KEY)
            .or_insert_with(|| (Default::default(), Rect::NOTHING));
        state.open = true;
        state.opened();
        *anchor = Rect::from_min_size(screen, egui::Vec2::ZERO);
        self.graph_window.level.adding = Some(Adding { to, offers });
    }

    /// Shows the open Add browser and adds what is picked.
    pub(super) fn material_add_browser(&mut self, ctx: &egui::Context) {
        let Some(adding) = self.graph_window.level.adding.clone() else {
            return;
        };
        let id = |o: &Offer| format!("{}:{}", o.kind.category, o.kind.ty);
        let entries = adding.offers.iter().map(|o| Entry {
            id: id(o),
            label: o.kind.label.into(),
            folder: vec![ROOT.into(), o.kind.menu.into()],
            icon: None,
        });
        let catalog = Catalog {
            roots: vec![ROOT.into()],
            entries: entries.collect(),
            plain: false,
        };
        let picked = self.show_add_browser(ctx, KEY, "Add Node", catalog);
        let open = self.add_browsers.get(KEY).is_some_and(|(s, _)| s.open);
        if picked.is_some() || !open {
            self.graph_window.level.adding = None;
            if let Some((state, _)) = self.add_browsers.get_mut(KEY) {
                state.close();
            }
        }
        let offer = picked.and_then(|p| adding.offers.iter().find(|o| id(o) == p));
        if let Some(offer) = offer
            && let Err(why) = self.material_add(offer, &adding.to)
        {
            self.status = why;
        }
    }

    /// Adds the node of `offer` where `to` says, with its wires.
    pub(super) fn material_add(&mut self, offer: &Offer, to: &AddTo) -> Result<(), String> {
        let new = self.material_wires(|w| new_node(w, offer, to))??;
        // How wide it will be drawn decides the room it needs.
        let width = self.material_new_width(&new)?;
        let level = self.material_level()?;
        let (at, moved) = match to {
            AddTo::At(p) => ([p.x, p.y], Vec::new()),
            AddTo::From(port, p) if port.side == Side::Output => ([p.x, p.y], Vec::new()),
            AddTo::From(_, p) => ([p.x - width, p.y], Vec::new()),
            AddTo::Into(id) => {
                let gone = "That wire isn't there any more";
                let (from, into) = wire_ends(&level, id).ok_or(gone)?;
                let model = self.graph_window.level.model(&level);
                between(&model, (&from.node.0, &into.node.0), width).ok_or(gone)?
            }
        };
        let label = match &new.add {
            GraphEdit::Add { name: Some(n), .. } => format!("Add Node {n}"),
            _ => "Add Node".into(),
        };
        let mut edits: Vec<GraphEdit> = self.material_places(&moved)?.into_iter().collect();
        edits.push(new.add);
        edits.extend(new.wires);
        edits.push(GraphEdit::Arrange(vec![placed(new.node, at, width)]));
        let mark = self.editor.history_mark();
        self.material_edit(GraphEdit::Steps { label, edits });
        if self.editor.steps_since(mark) > 0 {
            let shell = &mut self.graph_window.level.shell;
            shell.select_only(Some(new.key), None);
        }
        Ok(())
    }

    /// The width `new` is drawn at once wired, tried on a copy.
    fn material_new_width(&self, new: &NewNode) -> Result<f32, String> {
        let w = &self.graph_window;
        let graph = w.graph.ok_or("No graph is shown")?;
        let mut tree = self.editor.scene.shader_tree.clone();
        let edits = std::iter::once(&new.add).chain(&new.wires).cloned();
        let trial = GraphEdit::Steps {
            label: String::new(),
            edits: edits.collect(),
        };
        tree.edit_graph(graph, &trial)?;
        let level = mtlx_graph::build(&tree, &address(graph, &w.inside))?;
        let n = node(&level, &new.key).ok_or("The new node doesn't show")?;
        let mut sizes = level.graph.nodes.iter().zip(closed_sizes(&level, None));
        let size = sizes.find(|(m, _)| m.key == n.key).map(|(_, s)| s.x);
        size.ok_or_else(|| "The new node doesn't show".into())
    }
}

#[cfg(test)]
#[path = "material_add_tests.rs"]
mod tests;
