//! Shading tab: Properties of several selected layers (MLE-01..12,
//! UIC-118): the Name, the shared Layer block once, then one section per
//! layer type. A row shows "(mixed)" where the layers it edits disagree;
//! an edit writes every one of them, as one undo step (MLE-10).
use super::gang::{self, Step};
use super::*;

/// Whether layer `n` has the Enable row.
pub(super) fn has_enable(n: &Node) -> bool {
    !matches!(n.kind, NodeKind::Folder)
}
/// Whether layer `n` has the Invert, Blend Mode and Opacity rows.
pub(super) fn has_blend(n: &Node) -> bool {
    !matches!(n.kind, NodeKind::Folder | NodeKind::RenderOutput(_))
}

/// MLE-02: the shared block edits these values on every layer they
/// apply to.
fn shared_value(path: &[Step], target: &Node) -> bool {
    if gang::starts_with(path, &["layer", "enable"]) {
        return has_enable(target);
    }
    if gang::starts_with(path, &["layer", "editor_color"]) {
        return false;
    }
    if gang::starts_with(path, &["layer"]) {
        return has_blend(target);
    }
    gang::starts_with(path, &["kind", "Texture", "locator"])
        || gang::starts_with(path, &["kind", "Texture", "ignore_scale_group"])
}

/// MLE-03: a type's section edits only the layer's own settings.
fn section_value(path: &[Step], _target: &Node) -> bool {
    gang::starts_with(path, &["kind"])
}

/// The selected layers grouped by type (MLE-02), in the order each type
/// was first selected; each group in selection order.
fn kind_groups(nodes: &[Node]) -> Vec<(&'static str, Vec<Node>)> {
    let mut groups: Vec<(&'static str, Vec<Node>)> = Vec::new();
    for n in nodes {
        let label = n.type_label();
        match groups.iter_mut().find(|(l, _)| *l == label) {
            Some((_, list)) => list.push(n.clone()),
            None => groups.push((label, vec![n.clone()])),
        }
    }
    groups
}

/// A new layer of `node`'s type, for the rows' status lights (MLE-09).
fn defaults_of(node: &Node) -> Option<Node> {
    let mut fresh = node.clone();
    fresh.layer = operandi_core::shader_tree::Layer::default();
    if let Some(kind) = node.kind.defaults(false) {
        fresh.kind = kind;
    }
    Some(fresh)
}

impl Operandi {
    /// Properties of several layers; `primary` (the last selected) sets
    /// the tabs (MLE-Q4).
    pub(super) fn multi_layer_rows(&mut self, ui: &mut Ui, primary: &Node, nodes: &[Node]) {
        self.multi_name_row(ui, nodes);
        self.shared_layer_rows(ui, primary, nodes);
        // MLE-Q4: a Material's rows sit in its own tabs, so Materials
        // get their section only while the last selected layer is one,
        // and other types' sections only while it isn't.
        let material = |n: &Node| matches!(n.kind, NodeKind::Material(_));
        for (label, group) in kind_groups(nodes) {
            if material(&group[0]) != material(primary) {
                continue;
            }
            crate::form::rows::section(ui, label, false, |ui| {
                self.kind_section_rows(ui, &group);
            });
        }
        gang::set_shared_texture_rows(false);
    }

    /// MLE-11: the Name row, greyed; "(mixed)" when the names differ.
    fn multi_name_row(&mut self, ui: &mut Ui, nodes: &[Node]) {
        if self.property_pages.shared_rows_elsewhere {
            return;
        }
        let first = nodes.first().map_or("", |n| n.name.as_str());
        let mut shown = if nodes.iter().all(|n| n.name == first) {
            first.to_owned()
        } else {
            crate::value_display::MIXED.to_owned()
        };
        ui.gated_ui(Some("Select one layer to rename it"), |ui| {
            crate::option_row::field_row(ui, "Name", |ui| {
                let response = ui.add(
                    TextEdit::singleline(&mut shown)
                        .desired_width(ui.available_width())
                        .horizontal_align(Align::RIGHT)
                        .background_color(palette::list())
                        .text_color(palette::field_text()),
                );
                crate::numeric_tab::register(ui, &response, None);
            });
        });
    }

    /// MLE-02: the Layer block once for every selected layer, with
    /// Ignore Scale Group and Locator when all of them are textures.
    fn shared_layer_rows(&mut self, ui: &mut Ui, primary: &Node, nodes: &[Node]) {
        let others: Vec<Node> = nodes
            .iter()
            .filter(|n| n.id != primary.id)
            .cloned()
            .collect();
        let textures = nodes.iter().all(|n| matches!(n.kind, NodeKind::Texture(_)));
        let mut edited = primary.clone();
        gang::begin(primary.clone(), others.clone(), defaults_of(primary));
        let continuing = self.layer_block_rows(ui, primary, &mut edited);
        if let NodeKind::Texture(t) = &mut edited.kind {
            gang::field::<Node, bool>(|n| match &mut n.kind {
                NodeKind::Texture(t) => Some(&mut t.ignore_scale_group),
                _ => None,
            });
            crate::option_row::check(ui, "Ignore Scale Group", &mut t.ignore_scale_group);
            // MLE-04: the Locator shows the last selected layer's.
            self.texture_locator_row(ui, t);
        }
        let forced = gang::end::<Node>();
        let changed = gang::spread(primary, &edited, &others, &forced, false, shared_value);
        self.replace_layers(primary, edited, changed, continuing);
        gang::set_shared_texture_rows(textures);
    }

    /// One type's section (MLE-02/03): the last selected layer of the type
    /// is drawn, and edits go to every selected layer of the type.
    fn kind_section_rows(&mut self, ui: &mut Ui, group: &[Node]) {
        let Some(rep) = group.last().cloned() else {
            return;
        };
        let others: Vec<Node> = group[..group.len() - 1].to_vec();
        let mut edited = rep.clone();
        gang::begin(rep.clone(), others.clone(), defaults_of(&rep));
        let mut continuing = self.layer_kind_rows(ui, &rep, &mut edited);
        let channels = self.layer_channel_rows(ui, &rep, &mut edited);
        continuing |= channels.continuing;
        let forced = gang::end::<Node>();
        if channels.preset_saved {
            self.save_value_presets();
        }
        let changed = gang::spread(&rep, &edited, &others, &forced, false, section_value);
        self.replace_layers(&rep, edited, changed, continuing);
        // A5: a swatch drag's own rule (relative with Shift/Ctrl/Alt)
        // over the section's layers.
        self.gang_swatch_drags(&rep, group, channels.gangs);
    }

    /// Writes an edit of several layers as one undo step (MLE-10): the
    /// drawn layer as `edited`, the others as `changed`.
    fn replace_layers(
        &mut self,
        before: &Node,
        edited: Node,
        changed: Vec<(usize, Node)>,
        continuing: bool,
    ) {
        if edited == *before && changed.is_empty() {
            return;
        }
        self.one_step(|app| {
            if edited != *before {
                app.replace_layer(edited, continuing);
            }
            for (_, node) in changed {
                app.replace_layer(node, continuing);
            }
        });
    }

    /// Runs `f` with one undo step for every command it runs (MLE-10).
    pub(super) fn one_step(&mut self, f: impl FnOnce(&mut Self)) {
        let previous = self.editor.history.undo_fold;
        self.editor.history.undo_fold =
            previous.or_else(|| Some(crate::colour_field::next_gesture()));
        f(self);
        self.editor.history.undo_fold = previous;
    }
}
