//! Editing a Material Group's node view (node editing NE-01..NE-17,
//! docs/NODE_EDITING_PLAN.md). The window draws `ShaderTree::board`, made
//! from the layers and the group's free nodes each frame, so the Shader
//! Tree, undo and redo show here at once (NE-17, UIC-244). Every gesture
//! ends as a named command (UIC-160): `operandi.nodes.*` for the node
//! view's own changes, and the Properties edit for a layer's values (NE-01).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::node_view::{self, NodeEdit};
use operandi_core::node_view_board::{Board, NodeBox, Role, Value};
use operandi_core::node_view_commands::target_text;
use operandi_core::shader_tree::{BlendMode, NodeId, NodeKind, ShaderTreeEdit};

/// The node view's own state (not part of the document).
pub(crate) use crate::nodes::node_board_canvas::board_canvas;

/// The node view's own state (not part of the document).
#[derive(Default)]
pub(crate) struct BoardState {
    /// The selected box, by view name.
    pub selected: Option<String>,
    /// The selected wire, by its two ends (NG-160): a click on a wire
    /// alone selects it, and Delete cuts it.
    pub(crate) selected_wire: Option<operandi_core::node_view_board::Link>,
    /// The next left-drag draws the cut line (X, NG-184a): the Schematic's
    /// own flag, lent to the board for the frame.
    pub(crate) cut_armed: bool,
    /// "As rendered": the read-only expanded form instead (slice 1).
    pub as_rendered: bool,
    /// The box being moved has had a step made already (later frames
    /// fold into it, NE-16).
    pub(crate) moved: bool,
    /// What the open right-click menu is for, and where it opened.
    pub(crate) menu: Option<(Option<String>, Pos2)>,
    /// Rows sliding after a port was split or joined (NG-124).
    pub(crate) slide: Option<crate::nodes::node_board_canvas::Slide>,
}

/// What a frame's gestures ask for; run after the window is drawn.
pub(crate) enum BoardAction {
    Edit(NodeEdit),
    /// A Properties edit of a layer (NE-01, NE-05).
    Layer(Box<operandi_core::shader_tree::Node>, bool),
    Refused(String),
    /// Go into the level this layer opens (NG-153, One Schematic 5A).
    Open(NodeId),
}

/// The board's right-click menu: Delete, Remove from Page and Hide on a
/// box; Add, Add to Page and Show All on empty space (NE-06, NE-07, NE-12,
/// NG-201).
/// Split Output / Join Output on a free node whose output splits into
/// parts (NG-28, plan 3.3): its parts show as rows at the box's bottom.
fn split_output_item(
    ui: &mut Ui,
    board: &Board,
    group: NodeId,
    name: &str,
    out: &mut Vec<BoardAction>,
) {
    use operandi_core::node_view_board::{shown_split, splits};
    let Some(b) = board.get(name).filter(|b| splits(b, "out")) else {
        return;
    };
    let split = !shown_split(b, "out");
    let edit = NodeEdit::SetSplit {
        port: format!("{name}.out"),
        split,
    };
    let tip = format!(
        "Show the output's parts (r g b, x y z...) as their own rows, to wire one part\n{}",
        edit_line(group, &edit).unwrap_or_default()
    );
    let label = if split { "Split Output" } else { "Join Output" };
    if ui.button(label).on_hover_text(tip).clicked() {
        out.push(BoardAction::Edit(edit));
        ui.close();
    }
}

pub(crate) fn board_menu(
    response: &egui::Response,
    board: &Board,
    tree: &operandi_core::shader_tree::ShaderTree,
    group: NodeId,
    state: &BoardState,
    out: &mut Vec<BoardAction>,
) {
    let menu = state.menu.clone();
    response.context_menu(|ui| {
        let Some((on, at)) = &menu else {
            return;
        };
        match on {
            Some(name) => {
                let locked = board.get(name).is_some_and(|b| b.locked);
                let output = name == node_view::OUTPUT;
                let why = if locked {
                    Some("Mixing nodes are locked: delete the layer in the Shader Tree")
                } else if output {
                    Some("The Material Output can't be deleted")
                } else {
                    None
                };
                if ui.gated(why, egui::Button::new("Delete Node")).clicked() {
                    out.push(BoardAction::Edit(NodeEdit::Delete(vec![name.clone()])));
                    ui.close();
                }
                remove_from_page_item(ui, name, locked || output, out);
                if ui.button("Hide Node").clicked() {
                    out.push(BoardAction::Edit(NodeEdit::Hide(vec![name.clone()])));
                    ui.close();
                }
                split_output_item(ui, board, group, name, out);
                // NG-153: Open goes into the level the box holds.
                if let Some(layer) = crate::nodes::node_board_canvas::opens_level(tree, name)
                    && ui
                        .button("Open")
                        .on_hover_text("Go into this level (or double-click the box's go-in mark)\noperandi.graph.openLevel")
                        .clicked()
                {
                    out.push(BoardAction::Open(layer));
                    ui.close();
                }
            }
            None => {
                ui.menu_button("Add", |ui| {
                    let mut groups: Vec<&str> = Vec::new();
                    for k in node_view::CATALOG {
                        if !groups.contains(&k.menu) {
                            groups.push(k.menu);
                        }
                    }
                    for g in groups {
                        ui.menu_button(g, |ui| {
                            for k in node_view::CATALOG.iter().filter(|k| k.menu == g) {
                                if ui.button(k.label).clicked() {
                                    out.push(BoardAction::Edit(NodeEdit::Add {
                                        category: k.category.into(),
                                        ty: k.ty.into(),
                                        at: [f64::from(at.x), f64::from(at.y)],
                                    }));
                                    ui.close();
                                }
                            }
                        });
                    }
                });
                add_to_page_menu(ui, &tree.removed_boxes(group), out);
                let any_hidden = board.boxes.iter().any(|b| b.hidden);
                if ui
                    .gated(
                        (!any_hidden).then_some("No hidden nodes"),
                        egui::Button::new("Show All"),
                    )
                    .clicked()
                {
                    out.push(BoardAction::Edit(NodeEdit::ShowAll));
                    ui.close();
                }
            }
        }
    });
}

/// Remove from Page on a box's menu (NG-201): the mixing nodes and the
/// Output belong to the material and stay.
fn remove_from_page_item(ui: &mut Ui, name: &str, belongs: bool, out: &mut Vec<BoardAction>) {
    let why = belongs.then_some("It belongs to the material and stays on the page");
    if ui
        .gated(why, egui::Button::new("Remove from Page"))
        .on_hover_text("Take the box off this page; the layer or node stays in the material and its wires show as stubs (NG-201)\noperandi.nodes.removeFromPage")
        .clicked()
    {
        out.push(BoardAction::Edit(NodeEdit::RemoveFromPage(vec![name.to_owned()])));
        ui.close();
    }
}

/// Add to Page on the background menu (NG-201): the boxes taken off the
/// page, by title.
fn add_to_page_menu(ui: &mut Ui, removed: &[(String, String)], out: &mut Vec<BoardAction>) {
    if removed.is_empty() {
        ui.gated(
            Some("No nodes were taken off this page"),
            egui::Button::new("Add to Page"),
        );
        return;
    }
    ui.menu_button("Add to Page", |ui| {
        for (name, title) in removed {
            if ui.button(title).clicked() {
                out.push(BoardAction::Edit(NodeEdit::AddToPage(vec![name.clone()])));
                ui.close();
            }
        }
    });
}

/// One editable value on a box (NE-01, NE-05): numbers as drag fields,
/// a colour as its swatch, a blend mode as a menu. The edit it makes.
pub(crate) fn box_value(
    ui: &mut Ui,
    cell: Rect,
    b: &NodeBox,
    s: &operandi_core::node_view_board::Socket,
    tree: &operandi_core::shader_tree::ShaderTree,
) -> Option<BoardAction> {
    let id = ui.id().with(("node-value", &b.name, &s.name));
    ui.scope_builder(egui::UiBuilder::new().max_rect(cell).id_salt(id), |ui| {
        ui.spacing_mut().interact_size.y = cell.height();
        ui.spacing_mut().item_spacing.x = 2.;
        let layer = match b.role {
            Role::Layer(l) | Role::Mix(l) => Some(l),
            _ => None,
        };
        match &s.value {
            Value::Choice(options, current) => {
                let mut pick = *current;
                ComboBox::from_id_salt(id)
                    .width(cell.width())
                    .selected_text(options.get(pick).copied().unwrap_or_default())
                    .show_ui(ui, |ui| {
                        for (i, o) in options.iter().enumerate() {
                            ui.selectable_value(&mut pick, i, *o);
                        }
                    });
                let mut node = tree.get(layer?)?.clone();
                let blend = *BlendMode::ALL.get(pick)?;
                (pick != *current).then(|| {
                    node.layer.blend = blend;
                    BoardAction::Layer(Box::new(node), false)
                })
            }
            Value::Numbers(v) => {
                let mut vals = v.clone();
                let (changed, continuing) = if s.ty == "color3" && vals.len() == 3 {
                    let mut c = [vals[0] as f32, vals[1] as f32, vals[2] as f32];
                    let r = ui.color_edit_button_rgb(&mut c);
                    vals = c.iter().map(|x| f64::from(*x)).collect();
                    (r.changed(), r.dragged())
                } else {
                    let w = (cell.width() / vals.len().max(1) as f32 - 2.).max(16.);
                    let mut changed = false;
                    let mut continuing = false;
                    for x in &mut vals {
                        let r = ui.add_sized(
                            [w, cell.height()],
                            crate::numeric_tab::DragValue::new(x).speed(0.005),
                        );
                        changed |= r.changed();
                        continuing |= r.dragged() && !r.drag_started();
                    }
                    (changed, continuing)
                };
                if !changed {
                    return None;
                }
                match b.role {
                    Role::Free => Some(BoardAction::Edit(NodeEdit::SetValue {
                        node: b.name.clone(),
                        input: s.name.clone(),
                        value: vals
                            .iter()
                            .map(|x| x.to_string())
                            .collect::<Vec<_>>()
                            .join(","),
                        continuing,
                    })),
                    // The Properties edit of the layer (NE-01), opacity for
                    // a mixing node (NE-05).
                    _ => tree
                        .edited_layer(layer?, &s.name, &vals)
                        .map(|n| BoardAction::Layer(Box::new(n), continuing)),
                }
            }
            Value::None => None,
        }
    })
    .inner
}

/// The selected box's values (NE-01): a layer's are its Properties
/// values, a mixing node's its layer's opacity and blend (NE-05), a free
/// node's its inputs. Driven values are greyed in place (UIC-92/117).
pub(crate) fn board_values(
    ui: &mut Ui,
    board: &Board,
    group: NodeId,
    tree: &operandi_core::shader_tree::ShaderTree,
    w: &mut crate::node_material_ui::GraphWindow,
    out: &mut Vec<BoardAction>,
) {
    let Some(b) = w.board.selected.as_deref().and_then(|n| board.get(n)) else {
        ui.weak("Click a node to see its values. Right-click the canvas to add one.");
        return;
    };
    ui.strong(&b.title);
    if b.dimmed && b.role == Role::Free {
        ui.weak("Feeds nothing yet: wire its output to an input.");
    }
    match b.role {
        Role::Layer(id) | Role::Mix(id) => {
            let Some(node) = tree.get(id) else { return };
            if let Role::Mix(_) = b.role {
                let mut edited = node.clone();
                ui.horizontal(|ui| {
                    ui.label("Opacity");
                    let r = ui.add(
                        crate::numeric_tab::DragValue::new(&mut edited.layer.opacity)
                            .range(0.0..=1.0)
                            .speed(0.005),
                    );
                    if r.changed() {
                        out.push(BoardAction::Layer(
                            Box::new(edited.clone()),
                            r.dragged() && !r.drag_started(),
                        ));
                    }
                });
                let mut blend = edited.layer.blend;
                ComboBox::from_label("Blend")
                    .selected_text(blend.label())
                    .show_ui(ui, |ui| {
                        for m in BlendMode::ALL {
                            ui.selectable_value(&mut blend, *m, m.label());
                        }
                    });
                if blend != edited.layer.blend {
                    edited.layer.blend = blend;
                    out.push(BoardAction::Layer(Box::new(edited), false));
                }
                ui.weak("Locked: reorder in the Shader Tree.");
                return;
            }
            let NodeKind::Material(m) = &node.kind else {
                ui.weak("Edit this layer in the Shader Tree's Properties.");
                return;
            };
            for s in &b.inputs {
                let Some(ch) = node_view::channel(&s.name) else {
                    continue;
                };
                let Value::Numbers(v) = &s.value else {
                    continue;
                };
                ui.horizontal(|ui| {
                    ui.label(&s.label);
                    ui.gated_ui(
                        s.driven
                            .then_some("Driven by nodes: remove the wire to edit it"),
                        |ui| {
                            let mut edited = node.clone();
                            let NodeKind::Material(em) = &mut edited.kind else {
                                return;
                            };
                            let (changed, continuing) = if v.len() >= 3 {
                                let mut c = [v[0] as f32, v[1] as f32, v[2] as f32];
                                let r = ui.color_edit_button_rgb(&mut c);
                                let rgb = c.map(f64::from);
                                node_view_set(em, ch, rgb);
                                (r.changed(), r.dragged())
                            } else {
                                let mut x = v[0];
                                let r =
                                    ui.add(crate::numeric_tab::DragValue::new(&mut x).speed(0.005));
                                node_view_set(em, ch, [x; 3]);
                                (r.changed(), r.dragged() && !r.drag_started())
                            };
                            if changed && **em != **m {
                                out.push(BoardAction::Layer(Box::new(edited.clone()), continuing));
                            }
                        },
                    );
                    if s.driven {
                        // NE-04 in the node view itself.
                        ui.weak("driven by nodes");
                    }
                });
            }
        }
        Role::Free => {
            if let Some(op) = tree.free_math_op(group, &b.name) {
                math_operation_menu(ui, group, &b.name, op, out);
            }
            // A part row (plan 3.3) edits through its port's own value.
            for s in b.inputs.iter().filter(|s| !s.name.contains('.')) {
                let Value::Numbers(v) = &s.value else {
                    ui.horizontal(|ui| {
                        ui.label(&s.label);
                        ui.weak(if s.driven { "wired" } else { "default" });
                    });
                    continue;
                };
                ui.horizontal(|ui| {
                    ui.label(&s.label);
                    ui.gated_ui(
                        s.driven
                            .then_some("Driven by nodes: remove the wire to edit it"),
                        |ui| {
                            let mut vals = v.clone();
                            let mut changed = false;
                            let mut continuing = false;
                            for x in &mut vals {
                                let r = ui.add(crate::numeric_tab::DragValue::new(x).speed(0.01));
                                changed |= r.changed();
                                continuing |= r.dragged() && !r.drag_started();
                            }
                            if changed {
                                out.push(BoardAction::Edit(NodeEdit::SetValue {
                                    node: b.name.clone(),
                                    input: s.name.clone(),
                                    value: vals
                                        .iter()
                                        .map(|x| x.to_string())
                                        .collect::<Vec<_>>()
                                        .join(","),
                                    continuing,
                                }));
                            }
                        },
                    );
                    if s.driven {
                        ui.weak("wired");
                    }
                });
            }
        }
        Role::Output => {
            ui.weak("Takes the stack and the Shader; nothing to set here.");
        }
    }
}

/// NG-271: a Math node's Operation, as on the rig; picking one saves the
/// node as that operation's MaterialX node (one undo step).
fn math_operation_menu(
    ui: &mut Ui,
    group: NodeId,
    node: &str,
    current: &operandi_core::nodes::value_nodes::MathOp,
    out: &mut Vec<BoardAction>,
) {
    ui.horizontal(|ui| {
        ui.label("Operation");
        ComboBox::from_id_salt(("node-view-math-op", node))
            .selected_text(current.label)
            .show_ui(ui, |ui| {
                for op in operandi_core::nodes::value_nodes::MATH_OPS {
                    let edit = NodeEdit::SetOperation {
                        node: node.to_string(),
                        op: op.name.to_string(),
                    };
                    // UIC-04: every entry has a tooltip with its command line.
                    let tip = format!(
                        "Out = {}\n{}",
                        op.formula,
                        edit_line(group, &edit).unwrap_or_default()
                    );
                    if ui
                        .selectable_label(op.name == current.name, op.label)
                        .on_hover_text(tip)
                        .clicked()
                        && op.name != current.name
                    {
                        out.push(BoardAction::Edit(edit));
                    }
                }
            });
    });
}

fn node_view_set(
    m: &mut operandi_core::shader_tree::MaterialChannels,
    ch: operandi_core::shader_eval::Ch,
    v: [f64; 3],
) {
    operandi_core::node_view_board::set_channel(m, ch, v);
}

/// A node-view change as its command line (UIC-160).
pub(crate) fn edit_line(group: NodeId, edit: &NodeEdit) -> Option<String> {
    let g = format!("group:{group}");
    let list = |v: &[String]| v.join(",");
    Some(match edit {
        NodeEdit::Add { category, ty, at } => format!(
            "operandi.nodes.add {g} node:{category} type:{ty} x:{} y:{}",
            at[0].round(),
            at[1].round()
        ),
        NodeEdit::Delete(n) => format!("operandi.nodes.delete {g} node:{}", list(n)),
        NodeEdit::Connect { from, output, to } => {
            // A part of the output (plan 3.3) is named; `out` is the default.
            let output = if output == "out" {
                String::new()
            } else {
                format!(" output:{output}")
            };
            format!(
                "operandi.nodes.connect {g} from:{from}{output} to:{}",
                target_text(to)
            )
        }
        NodeEdit::Disconnect(to) => format!("operandi.nodes.disconnect {g} to:{}", target_text(to)),
        NodeEdit::Cut(targets) => {
            let to: Vec<String> = targets.iter().map(target_text).collect();
            format!("operandi.nodes.disconnect {g} to:{}", to.join(","))
        }
        NodeEdit::Hide(n) => format!("operandi.nodes.hide {g} node:{}", list(n)),
        NodeEdit::Show(n) => format!("operandi.nodes.show {g} node:{}", list(n)),
        NodeEdit::ShowAll => format!("operandi.nodes.showAll {g}"),
        NodeEdit::RemoveFromPage(n) => {
            format!("operandi.nodes.removeFromPage {g} node:{}", list(n))
        }
        NodeEdit::AddToPage(n) => format!("operandi.nodes.addToPage {g} node:{}", list(n)),
        NodeEdit::Move { places, .. } => {
            let (name, at) = places.first()?;
            format!(
                "operandi.nodes.move {g} node:{name} x:{} y:{}",
                at[0].round(),
                at[1].round()
            )
        }
        NodeEdit::SetValue {
            node, input, value, ..
        } => format!("operandi.nodes.setValue {g} node:{node} input:{input} value:{value}"),
        NodeEdit::SetOperation { node, op } => {
            format!("operandi.nodes.setOperation {g} node:{node} op:{op}")
        }
        NodeEdit::SetSplit { port, split } => {
            format!("operandi.nodes.setSplit {g} port:{port} split:{split}")
        }
    })
}

impl Operandi {
    /// Runs the node view's gestures (after the window is drawn).
    pub(crate) fn apply_board_actions(&mut self, group: NodeId, actions: Vec<BoardAction>) {
        for a in actions {
            match a {
                BoardAction::Refused(why) => self.status = why,
                BoardAction::Open(layer) => self.schematic_go_into_layer(layer),
                BoardAction::Layer(node, continuing) => self.replace_layer(*node, continuing),
                // A drag's frames fold into one step (NE-16, UIC-226).
                // A drag's frames fold into one step (NE-16, UIC-226):
                // the same command as `edit_line` writes, with its fold flag.
                BoardAction::Edit(edit @ (NodeEdit::Move { .. } | NodeEdit::SetValue { .. })) => {
                    self.run(Command::ShaderTree(ShaderTreeEdit::Nodes { group, edit }));
                }
                BoardAction::Edit(edit) => {
                    if let NodeEdit::Delete(names) = &edit
                        && names.iter().any(|n| node_view::layer_of(n).is_some())
                    {
                        self.graph_window.board.selected = None;
                    }
                    if let Some(line) = edit_line(group, &edit) {
                        self.execute(&line);
                    }
                }
            }
        }
    }
}
