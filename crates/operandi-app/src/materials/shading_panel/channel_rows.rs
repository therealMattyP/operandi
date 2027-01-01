//! Shading tab: a layer's channel rows (status lights, presets, wires,
//! Reset to Default), by Material tab and section or in one list.
use super::*;

/// What the channel rows hand back to the layer's Properties.
#[derive(Default)]
pub(super) struct ChannelRowsOut {
    /// A drag continues (folds undo steps).
    pub continuing: bool,
    /// UIC-55: a preset list was edited; write it to disk.
    pub preset_saved: bool,
    /// Colour swatch drags to carry to the other selected layers (A5).
    pub gangs: Vec<(&'static str, crate::colour_field::GangDrag)>,
}

/// One frame's channel rows of a layer: what every row needs to draw,
/// and what the rows asked for.
struct ChannelRows<'a> {
    node: &'a Node,
    tree: &'a operandi_core::shader_tree::ShaderTree,
    lights: &'a [(&'static str, crate::anim_ui::RowLight)],
    defaults: Vec<(&'static str, ChannelValue)>,
    /// UIC-92/93: the Material's values, for rows the row above turns off.
    material: Option<operandi_core::shader_tree::MaterialChannels>,
    /// Rows a texture layer drives (or whose controlling row one drives).
    driven: Vec<&'static str>,
    value_presets: &'a mut crate::value_presets::ValuePresets,
    out: ChannelRowsOut,
    /// UIC-55: a value picked from a row's presets.
    preset_pick: Option<(&'static str, f64)>,
    /// CH-Q1: Reset to Default picked on a row.
    resets: Vec<(&'static str, ChannelValue)>,
    /// NE-04: the wire marker the user clicked (opens the node view on it).
    open_driver: Option<(NodeId, String)>,
}

impl ChannelRows<'_> {
    /// The node-view setting key of channel `name`: a material channel, or
    /// a texture layer's colour or value setting (NE-03/04).
    fn setting_key(&self, name: &str) -> Option<&'static str> {
        match &self.node.kind {
            NodeKind::Material(_) => operandi_core::node_view::CHANNELS
                .iter()
                .find(|(_, _, label)| *label == name)
                .map(|(_, k, _)| *k),
            NodeKind::Texture(t) => operandi_core::node_view_settings::settings(t)
                .into_iter()
                .find(|(_, label, _, _)| *label == name)
                .map(|(k, _, _, _)| k),
            _ => None,
        }
    }

    /// One channel's row: its light, its gate, its field and presets
    /// arrow, and its wire marker.
    fn row(&mut self, ui: &mut Ui, name: &'static str, channel: Channel<'_>) {
        let default = channel_light(&self.defaults, name, &channel);
        let wire = self.setting_key(name).and_then(|k| {
            self.tree
                .setting_driver(self.node.id, k)
                .map(|(g, w)| (g, w.from.clone()))
        });
        if wire.is_some() {
            crate::form::rows::set_status(crate::form::status::ChannelStatus::Driven);
        } else if let Some((_, light)) = self.lights.iter().find(|(n, _)| *n == name) {
            light.apply(
                default
                    .as_ref()
                    .is_some_and(|d| channel_value(&channel) != *d),
            );
        }
        let why = if wire.is_some() {
            Some("Driven by nodes: remove the wire in the node view to edit it")
        } else {
            self.material.as_ref().and_then(|m| {
                operandi_core::openpbr::inert_reason_driven(m, name, &|row| {
                    self.driven.contains(&row)
                })
            })
        };
        // MLE-04: "(mixed)" where the selected layers disagree.
        super::gang::channel(name);
        ui.gated_ui(why, |ui| {
            if let Channel::Bool(b) = channel {
                crate::option_row::check(ui, name, b);
            } else {
                crate::option_row::field_row(ui, name, |ui| {
                    self.presets_arrow(ui, name, &channel);
                    self.out.continuing |= channel_widget_named(ui, name, channel);
                });
                if let Some(drag) = crate::colour_field::take_gang() {
                    self.out.gangs.push((name, drag));
                }
            }
        });
        if let Some(driver) = wire
            && ui
                .small_button(format!("driven by nodes ({})", driver.1))
                .on_hover_text("Open the node view on the driving node")
                .clicked()
        {
            self.open_driver = Some(driver);
        }
        if crate::form::rows::take_reset()
            && let Some(d) = default
        {
            self.resets.push((name, d));
        }
    }

    /// UIC-55: the presets arrow at the field's far right (the row lays
    /// out right to left), for channels that have presets.
    fn presets_arrow(&mut self, ui: &mut Ui, name: &'static str, channel: &Channel<'_>) {
        let Some(key) = crate::value_presets::material_key(name) else {
            return;
        };
        let Some(v) = channel_number(channel) else {
            return;
        };
        // MAT-ED-Q01: Dispersion presets are physical B−G figures, shown
        // and saved as the material's figure.
        let physical = key == crate::value_presets::DISPERSION;
        let v = match (&self.material, physical) {
            (Some(m), true) => operandi_core::dispersion::figure_of_material(m),
            _ => v,
        };
        let format: Box<dyn Fn(f64) -> String> = if physical {
            Box::new(trim_number)
        } else {
            Box::new(preset_format(channel))
        };
        let out = crate::value_presets::arrow(ui, key, self.value_presets, v, &format);
        if let Some(pick) = out.picked {
            self.preset_pick = Some((name, pick));
        }
        self.out.preset_saved |= out.changed;
        let rest = ui.available_width();
        ui.spacing_mut().interact_size.x = rest;
    }
}

impl Operandi {
    /// A layer's channel rows: a Material's by tab and section, any other
    /// layer's in one list (a Shader's are drawn by section elsewhere).
    pub(super) fn layer_channel_rows(
        &mut self,
        ui: &mut Ui,
        node: &Node,
        edited: &mut Node,
    ) -> ChannelRowsOut {
        // A Shader's channels are drawn by section in `shader_properties`.
        let sectioned = matches!(edited.kind, NodeKind::Shader(_));
        // CH-Q1: each channel's status light and Reset to Default.
        let base = self.editor.scene.shader_tree.material_for_tag("Default") == Some(node.id);
        let defaults = node
            .kind
            .defaults(base)
            .map(|kind| {
                let mut fresh = node.clone();
                fresh.kind = kind;
                channel_defaults(fresh.channels())
            })
            .unwrap_or_default();
        // UIC-92/93: Material rows grey out in place while the row
        // above them turns them off; a row a texture layer drives
        // (or whose controlling row one drives) stays live.
        let material = match &edited.kind {
            NodeKind::Material(m) => Some((**m).clone()),
            _ => None,
        };
        // Material rows sit in tabs and sections (material_layout).
        let material_tab = material
            .as_ref()
            .map(|_| crate::material_layout::tab_for(&self.properties_tab));
        let mut shading_model = material.as_ref().map(|m| m.shading_model);
        let mut kit =
            super::kit_shading::KitShading::take(edited, &self.editor.scene.render.renderer);
        let mut reflection_type = material.as_ref().map(|m| m.more.reflection_type);
        let lights = self.layer_lights(node);
        let tree = self.editor.scene.shader_tree.clone();
        let mut rows = ChannelRows {
            node,
            tree: &tree,
            lights: &lights,
            defaults,
            material,
            driven: operandi_core::openpbr::driven_rows(&tree, node.id),
            value_presets: &mut self.value_presets,
            out: ChannelRowsOut::default(),
            preset_pick: None,
            resets: Vec::new(),
            open_driver: None,
        };
        let mut channels: Vec<Option<(&'static str, Channel<'_>)>> = edited
            .channels()
            .into_iter()
            .filter(|_| !sectioned)
            .map(Some)
            .collect();
        if let Some(tab) = material_tab {
            material_sections(
                ui,
                tab,
                &mut rows,
                &mut channels,
                &mut shading_model,
                &mut kit,
                &mut reflection_type,
            );
        } else {
            for (name, channel) in channels.into_iter().flatten() {
                rows.row(ui, name, channel);
            }
        }
        let ChannelRows {
            out,
            preset_pick,
            resets,
            open_driver,
            ..
        } = rows;
        kit.put_back(edited);
        if let NodeKind::Material(m) = &mut edited.kind {
            if let Some(model) = shading_model {
                m.shading_model = model;
            }
            if let Some(kind) = reflection_type {
                m.more.reflection_type = kind;
            }
        }
        if let Some((group, driver)) = open_driver {
            self.open_group_nodes(group);
            self.graph_window.board.as_rendered = false;
            self.graph_window.board.selected = Some(driver);
        }
        self.apply_channel_picks(edited, preset_pick, &resets);
        out
    }

    /// Writes the presets picked and the Reset to Default choices into
    /// `edited`.
    fn apply_channel_picks(
        &mut self,
        edited: &mut Node,
        mut preset_pick: Option<(&'static str, f64)>,
        resets: &[(&'static str, ChannelValue)],
    ) {
        // MAT-ED-Q01 (Jason, 2026-11-12): a Dispersion preset is a
        // physical figure: Dispersion goes to 100 % and Abbe Number
        // follows from the current Refractive Index.
        if let Some(("Dispersion", figure)) = preset_pick
            && let NodeKind::Material(m) = &mut edited.kind
        {
            preset_pick = None;
            if let Err(e) = operandi_core::dispersion::apply_figure(m, figure) {
                self.status = e.to_string();
            }
        }
        for (name, channel) in edited.channels() {
            if let Some((_, d)) = resets.iter().find(|(n, _)| *n == name) {
                set_channel(channel, d);
            } else if let Some((_, v)) = preset_pick.filter(|(n, _)| *n == name) {
                set_channel(channel, &ChannelValue::Number(v));
            }
        }
    }
}

/// A Material tab's sections: Shading Model and Reflection Type as
/// dropdowns, every other row as its channel.
fn material_sections<'c>(
    ui: &mut Ui,
    tab: &str,
    rows: &mut ChannelRows<'_>,
    channels: &mut [Option<(&'static str, Channel<'c>)>],
    shading_model: &mut Option<operandi_core::shader_tree::ShadingModel>,
    kit: &mut super::kit_shading::KitShading,
    reflection_type: &mut Option<operandi_core::shader_tree::ReflectionType>,
) {
    use crate::material_layout::{REFLECTION_TYPE, SHADING_MODEL, sections};
    if sections(tab).is_empty() {
        crate::form::rows::note(ui, "None yet");
    }
    for section in sections(tab) {
        crate::form::rows::section(ui, section.name, false, |ui| {
            for &row in section.rows {
                if kit.leaves_out(row) {
                    continue;
                }
                match row {
                    SHADING_MODEL => {
                        super::gang::field::<Node, _>(|n| match &mut n.kind {
                            NodeKind::Material(m) => Some(&mut m.shading_model),
                            _ => None,
                        });
                        if let Some(model) = shading_model {
                            crate::option_row::field_row(ui, row, |ui| {
                                kit.combo(ui, model);
                            });
                            kit.notes(ui);
                        }
                    }
                    REFLECTION_TYPE => {
                        super::gang::field::<Node, _>(|n| match &mut n.kind {
                            NodeKind::Material(m) => Some(&mut m.more.reflection_type),
                            _ => None,
                        });
                        if let Some(kind) = reflection_type {
                            crate::option_row::field_row(ui, row, |ui| {
                                enum_combo(
                                    ui,
                                    "material-reflection-type",
                                    operandi_core::shader_tree::ReflectionType::ALL,
                                    kind,
                                    |r| r.label(),
                                );
                            });
                        }
                    }
                    // Principled has no Diffuse Amount: the row hides, a
                    // departure from UIC-92 (Jason, 2026-12-23).
                    crate::material_layout::DIFFUSE_AMOUNT
                        if *shading_model
                            == Some(operandi_core::shader_tree::ShadingModel::Principled) => {}
                    _ => {
                        let found = channels
                            .iter_mut()
                            .find(|c| c.as_ref().is_some_and(|(n, _)| *n == row))
                            .and_then(Option::take);
                        if let Some((name, channel)) = found {
                            rows.row(ui, name, channel);
                        }
                    }
                }
                rows.out.continuing |= kit.rows_after(ui, row);
            }
        });
    }
}
