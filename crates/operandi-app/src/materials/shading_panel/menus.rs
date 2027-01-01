//! Shading tab: the layer and Add Layer menus, and the blend, opacity and effect cells.
use super::*;

impl Operandi {
    /// A layer's right-click menu (shader layer menu §1). Entries that
    /// don't apply to the clicked layer are left out, not greyed (UIC-07).
    pub(super) fn layer_menu(&mut self, ui: &mut Ui, id: NodeId, rename: &mut dyn FnMut()) {
        let Some(node) = self.editor.scene.shader_tree.get(id).cloned() else {
            return;
        };
        self.menu_owned_input = true;
        if !self.shading.selected.contains(&id) {
            self.shading.selected = vec![id];
            self.shading.anchor = Some(id);
        }
        if ui.button("Rename…").clicked() {
            rename();
            ui.close();
        }
        // Note 10 (layer menu §7): the selected layers' Editor Color, one undo step.
        if let Some(color) = crate::editor_color_ui::submenu(ui, node.layer.editor_color) {
            self.run(Command::ShaderTree(ShaderTreeEdit::SetEditorColor {
                ids: self.shading.selected.clone(),
                color,
            }));
        }
        if ui.button("Properties").clicked() {
            self.shading.selected = vec![id];
            self.shading.anchor = Some(id);
            self.show_properties_panel();
            ui.close();
        }
        // NM-15: the layer's graph, read-only, in the Node View panel.
        if let NodeKind::NodeMaterial(m) = &node.kind
            && let Some(graph) = m.graph
            && ui.button("Show Graph").clicked()
        {
            self.open_graph_window(graph, Some(id));
            ui.close();
        }
        if self.editor.scene.shader_tree.polygon_group(id).is_some()
            && ui
                .button("Select Polygons")
                .on_hover_text("Select the polygons this Material Group's mask matches")
                .clicked()
        {
            self.run(Command::ShaderTree(ShaderTreeEdit::SelectPolygons(id)));
            ui.close();
        }
        ui.separator();
        if ui.button("Duplicate").clicked() {
            self.shading_duplicate();
            ui.close();
        }
        if operandi_core::shader_instances::can_instance(&node)
            && ui
                .button("Create Instance")
                .on_hover_text("A linked copy: it follows this layer except where you change it")
                .clicked()
        {
            let ids = self.shading.selected.clone();
            let first = self.editor.scene.shader_tree.next_id;
            if self.run_ok(Command::ShaderTree(ShaderTreeEdit::CreateInstance(ids))) {
                self.select_new_layers(first);
            }
            ui.close();
        }
        if node.extras.reference.is_some() {
            ui.menu_button("References", |ui| {
                if ui
                    .button("De-Reference")
                    .on_hover_text("Turn the reference into a real copy of the Library layers")
                    .clicked()
                {
                    let ids: Vec<NodeId> = self
                        .shading
                        .selected
                        .iter()
                        .copied()
                        .filter(|&s| self.editor.scene.shader_tree.reference_target(s).is_some())
                        .collect();
                    let first = self.editor.scene.shader_tree.next_id;
                    if self.run_ok(Command::ShaderTree(ShaderTreeEdit::DeReference(ids))) {
                        self.select_new_layers(first);
                    }
                    ui.close();
                }
            });
        }
        if node.extras.library {
            let locked = node.extras.locked;
            let label = if locked {
                "Unlock Preset"
            } else {
                "Lock Preset"
            };
            if ui
                .button(label)
                .on_hover_text(if locked {
                    "Allow edits to this Library item again"
                } else {
                    "Keep this Library item's settings from being edited"
                })
                .clicked()
            {
                self.run(Command::ShaderTree(ShaderTreeEdit::SetLocked {
                    node: id,
                    locked: !locked,
                }));
                ui.close();
            }
        }
        let instances = self.editor.scene.shader_tree.instances_of(id);
        if !instances.is_empty() && ui.button("Select Instances").clicked() {
            self.shading.anchor = instances.first().copied();
            self.shading.selected = instances;
            ui.close();
        }
        if let Some(source) = self.editor.scene.shader_tree.instance_source(id)
            && ui.button("Select Source of Instance").clicked()
        {
            self.shading.selected = vec![source];
            self.shading.anchor = Some(source);
            ui.close();
        }
        ui.separator();
        if ui.button("Copy").clicked() {
            self.shading_copy();
            ui.close();
        }
        if self.shading.clipboard.is_some() {
            if ui.button("Paste").clicked() {
                self.shading_paste();
                ui.close();
            }
            if ui
                .button("Paste Values")
                .on_hover_text(
                    "Copy the copied layer's settings onto the selected layers of its type",
                )
                .clicked()
            {
                self.shading_paste_values();
                ui.close();
            }
        }
        if ui.button("Delete").clicked() {
            self.shading_delete_selected();
            ui.close();
        }
        // PB-41 / PB-51: materials and material groups save as presets; a
        // material group takes one in. UIC-03: both open a file panel.
        // UIC-07: other rows get no empty submenu.
        let group = matches!(node.kind, NodeKind::Group(_));
        if group || matches!(node.kind, NodeKind::Material(_)) {
            ui.separator();
            ui.menu_button("Presets", |ui| {
                if ui.button("Save…").clicked() {
                    self.request_save_preset(operandi_core::preset::PresetSource::Material(id));
                    ui.close();
                }
                if group && ui.button("Load…").clicked() {
                    self.request_load_preset(Some(id));
                    ui.close();
                }
            });
        }
        // Node editor slice 1: the group's MaterialX graph, read-only, in
        // the Node View panel (UIC-244: the graph renders use; UIC-157).
        if group
            && ui
                .button("Show as Nodes")
                .on_hover_text("Show this material's nodes in the Node View panel")
                .clicked()
        {
            self.execute(&format!("operandi.nodeMaterial.showGraph layer:{id}"));
            ui.close();
        }
        // Change Type ▸ (§6): texture layers only, Add Layer's texture
        // types grouped as there; the layer's own type is left out.
        if let NodeKind::Texture(t) = &node.kind
            && node.extras.instance.is_none()
        {
            if !(group || matches!(node.kind, NodeKind::Material(_))) {
                ui.separator();
            }
            let current = t.source.label();
            let mut chosen = None;
            let mut pick = |ui: &mut Ui, layer: NewLayer| {
                if layer.label() != current && ui.button(layer.label()).clicked() {
                    chosen = Some(layer);
                    ui.close();
                }
            };
            ui.menu_button("Change Type", |ui| {
                pick(ui, NewLayer::Constant);
                pick(ui, NewLayer::ImageMap);
                ui.menu_button("Processing", |ui| {
                    pick(ui, NewLayer::Gradient);
                    pick(ui, NewLayer::VertexMap);
                    pick(ui, NewLayer::Variation);
                    pick(ui, NewLayer::Process);
                    pick(ui, NewLayer::Occlusion);
                });
                ui.menu_button("Textures", |ui| {
                    use operandi_core::procedural::ProceduralKind;
                    for kind in ProceduralKind::ALL {
                        pick(ui, NewLayer::Procedural(*kind));
                    }
                });
            });
            if let Some(to) = chosen {
                self.run(Command::ShaderTree(ShaderTreeEdit::ChangeType {
                    node: id,
                    to,
                }));
            }
        }
        // Image Map layers (§7).
        if let NodeKind::Texture(t) = &node.kind
            && let operandi_core::shader_tree::TextureSource::ImageMap { image, .. } = &t.source
        {
            let path = image.and_then(|i| {
                self.editor
                    .scene
                    .images
                    .iter()
                    .find(|x| x.id == i)
                    .map(|x| x.path.clone())
            });
            if let Some(path) = &path
                && ui
                    .button("Reload Image")
                    .on_hover_text("Read the picture file again")
                    .clicked()
            {
                // Through the command (UIC-160), so scripts do the same.
                self.execute(&format!("clip.reload \"{path}\""));
                ui.close();
            }
            if ui
                .button("Replace Image…")
                .on_hover_text("Pick another picture; the layer keeps its settings")
                .clicked()
            {
                let folder = path
                    .as_deref()
                    .and_then(|p| std::path::Path::new(p).parent().map(|p| p.to_path_buf()))
                    .unwrap_or_default();
                if !self.choose(
                    crate::file_chooser::Choose::Image { folder },
                    crate::file_chooser::Purpose::ShaderImage(id),
                ) {
                    self.status = "No file panel is available to choose a picture".into();
                }
                ui.close();
            }
            if let Some(path) = &path
                && ui
                    .button("Open Image Folder")
                    .on_hover_text(crate::image_viewer_ui::reveal_label())
                    .clicked()
            {
                if let Err(e) = crate::bug_report::reveal(std::path::Path::new(path)) {
                    self.status = format!("Couldn't show the picture: {e}");
                }
                ui.close();
            }
        }
    }

    /// Bring the Properties panel to the front (adding it to the lower
    /// group when no group shows it).
    pub(crate) fn show_properties_panel(&mut self) {
        use panel_registry::PanelKind;
        if let Some(pane) = self.registry_dock_pane(PanelKind::Properties) {
            self.views.reveal_docked_tab(pane);
            return;
        }
        for (group, pane) in [
            (&mut self.lower_frame, operandi_layout::Pane::Properties),
            (&mut self.upper_frame, operandi_layout::Pane::Items),
        ] {
            if let Some(i) = group.tabs.iter().position(|&k| k == PanelKind::Properties) {
                group.show_page(i);
                self.views.reveal_docked_tab(pane);
                return;
            }
        }
        if self.layouts.mixed_dock && self.lower_frame.tabs.is_empty() {
            self.upper_frame.add(PanelKind::Properties);
            self.views.reveal_docked_tab(operandi_layout::Pane::Items);
        } else {
            self.lower_frame.add(PanelKind::Properties);
            self.views
                .reveal_docked_tab(operandi_layout::Pane::Properties);
        }
    }

    /// Select the layers an edit just added (ids from `first` on that sit
    /// directly in a parent that isn't new).
    pub(crate) fn select_new_layers(&mut self, first: NodeId) {
        let tree = &self.editor.scene.shader_tree;
        let new: Vec<NodeId> = tree.top_level_since(first).into_iter().collect();
        if !new.is_empty() {
            self.shading.anchor = new.first().copied();
            self.shading.selected = new;
        }
    }

    pub(crate) fn shading_duplicate(&mut self) {
        let ids = self.shading.selected.clone();
        if ids.is_empty() {
            return;
        }
        let first = self.editor.scene.shader_tree.next_id;
        if self.run_ok(Command::ShaderTree(ShaderTreeEdit::Duplicate(ids))) {
            self.select_new_layers(first);
        }
    }

    pub(crate) fn shading_copy(&mut self) {
        let ids = self.shading.selected.clone();
        if ids.is_empty() {
            return;
        }
        let clip = self.editor.scene.copy_shader_layers(&ids);
        let roots = clip.roots().count();
        self.status = format!(
            "Copied {roots} shader layer{}",
            if roots == 1 { "" } else { "s" }
        );
        self.shading.clipboard = Some(Box::new(clip));
    }

    pub(crate) fn shading_paste(&mut self) {
        let Some(clip) = self.shading.clipboard.clone() else {
            return;
        };
        let first = self.editor.scene.shader_tree.next_id;
        let selected = self.shading.selected.first().copied();
        if self.run_ok(Command::ShaderTree(ShaderTreeEdit::Paste {
            clip,
            selected,
        })) {
            self.select_new_layers(first);
        }
    }

    /// Paste Values: the copied layer of the selection's type (the first
    /// copied layer when none matches, which the edit refuses).
    pub(crate) fn shading_paste_values(&mut self) {
        let Some(clip) = &self.shading.clipboard else {
            return;
        };
        let targets = self.shading.selected.clone();
        let tree = &self.editor.scene.shader_tree;
        let wanted = targets
            .first()
            .and_then(|&id| tree.get(id))
            .map(|n| n.type_label());
        let from = clip
            .roots()
            .find(|n| Some(n.type_label()) == wanted)
            .or_else(|| clip.roots().next())
            .cloned();
        if let Some(from) = from {
            self.run(Command::ShaderTree(ShaderTreeEdit::PasteValues {
                from: Box::new(from),
                targets,
            }));
        }
    }

    pub(super) fn add_layer_menu(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        // The Material Values sub-menu's pick (its buttons carry tips).
        let mut chosen_value = None;
        let mut pick = |ui: &mut Ui, layer: NewLayer| {
            if ui.button(layer.label()).clicked() {
                chosen = Some(layer);
                ui.close();
            }
        };
        ui.menu_button("Special", |ui| {
            pick(ui, NewLayer::Folder);
            pick(ui, NewLayer::Group);
            pick(ui, NewLayer::Shader);
            ui.menu_button("Render Output", |ui| {
                for &e in OutputEffect::ALL {
                    if e.material_value().is_none() {
                        pick(ui, NewLayer::RenderOutput(e));
                    }
                }
                // Material-value outputs in their own sub-menu (UIC-10),
                // one plain line each on what they write (UIC-04).
                ui.separator();
                ui.menu_button("Material Values", |ui| {
                    for &e in OutputEffect::MATERIAL_VALUES {
                        let layer = NewLayer::RenderOutput(e);
                        let button = ui.button(layer.label());
                        let button = match e.material_value_tip() {
                            Some(tip) => button.on_hover_text(tip),
                            None => button,
                        };
                        if button.clicked() {
                            chosen_value = Some(layer);
                            ui.close();
                        }
                    }
                });
            });
        });
        pick(ui, NewLayer::Material);
        // NM-10: a finished surface from a node graph.
        pick(ui, NewLayer::NodeMaterial);
        let import = ui
            .button("Import Node Material…")
            .on_hover_text("Node graphs from a node graph file (.json), each as a Node Material")
            .clicked();
        if import {
            ui.close();
        }
        pick(ui, NewLayer::ImageMap);
        ui.menu_button("Processing", |ui| {
            pick(ui, NewLayer::Constant);
            pick(ui, NewLayer::Gradient);
            pick(ui, NewLayer::VertexMap);
            pick(ui, NewLayer::Variation);
            pick(ui, NewLayer::Process);
            pick(ui, NewLayer::Occlusion);
        });
        ui.menu_button("Textures", |ui| {
            use operandi_core::procedural::ProceduralKind;
            for kind in ProceduralKind::ALL {
                pick(ui, NewLayer::Procedural(*kind));
            }
        });
        // The turned-on kits' materials and nodes, a sub-menu per kit.
        let kit_layer = Self::kit_layer_submenus(ui);
        // ENV §8: a whole new environment item.
        let environment = ui.button("Environment").clicked();
        if environment {
            ui.close();
        }
        if let Some(layer) = chosen.or(chosen_value) {
            // ENV §8: with an environment row selected, texture entries go
            // into that environment.
            if self.shading.environment.is_some() {
                self.add_environment_layer(layer);
            } else {
                self.shading_add(layer);
            }
        }
        if let Some(kind) = kit_layer {
            self.add_kit_layer(&kind);
        }
        if environment {
            self.create_environment();
        }
        if import {
            self.request_import_node_material();
        }
    }

    pub(crate) fn shading_add(&mut self, layer: NewLayer) {
        let id = self.editor.scene.shader_tree.next_id;
        let selected = self.shading.selected.last().copied();
        if self.run_ok(Command::ShaderTree(ShaderTreeEdit::Add { layer, selected })) {
            self.shading.selected = vec![id];
            self.shading.anchor = Some(id);
            // Show the new layer inside a collapsed parent.
            let mut at = self.editor.scene.shader_tree.get(id).and_then(|n| n.parent);
            while let Some(p) = at {
                self.shading.collapsed.remove(&p);
                at = self.editor.scene.shader_tree.get(p).and_then(|n| n.parent);
            }
            // #56 (Jason, 2026-11-27): a new Image Map asks for its picture
            // at once; cancelling keeps the empty layer.
            if layer == NewLayer::ImageMap {
                self.choose_shader_image(id);
            }
        }
    }

    /// Delete the selected layers (Delete key with the list focused, or the
    /// row menu). False when nothing is selected.
    pub(crate) fn shading_delete_selected(&mut self) -> bool {
        // ENV §6: deleting an environment row deletes the item and its
        // layers. Its Environment Material can't be deleted alone [chosen].
        match self.shading.environment {
            Some(crate::environment_ui::EnvironmentRow::Item(id)) => {
                self.delete_environment(id);
                return true;
            }
            Some(crate::environment_ui::EnvironmentRow::Layer(item, layer)) => {
                self.run(Command::EditEnvironmentLayers {
                    item,
                    edit: operandi_core::environment::EnvironmentLayerEdit::Remove(vec![layer]),
                });
                self.shading.environment = Some(crate::environment_ui::EnvironmentRow::Item(item));
                return true;
            }
            _ => {}
        }
        if self.shading.selected.is_empty() {
            return false;
        }
        let ids = std::mem::take(&mut self.shading.selected);
        // Deleting a source deletes its instances too, a Library item its
        // references: ask first (§3, §4).
        let tree = &self.editor.scene.shader_tree;
        if tree.instances_deleted_with(&ids) > 0 || !tree.references_deleted_with(&ids).is_empty() {
            self.shading.selected = ids.clone();
            self.shading.confirm_delete = Some(ids);
            return true;
        }
        self.run(Command::ShaderTree(ShaderTreeEdit::Remove(ids)));
        true
    }

    /// The delete confirmation (UIC-97): "Also deletes n instance(s)".
    pub(crate) fn shading_delete_confirmation(&mut self, ctx: &Context) {
        let Some(ids) = self.shading.confirm_delete.clone() else {
            return;
        };
        let tree = &self.editor.scene.shader_tree;
        let refs = tree.references_deleted_with(&ids).len();
        if refs > 0 {
            // Yes: De-Reference them first (they become copies); No: delete
            // them too; Cancel: nothing (provisional, SLM-Q11).
            let message = format!(
                "{refs} reference{} use{} this Library item. De-Reference {} first, so {} \
                 real cop{}? No deletes {} too.",
                if refs == 1 { "" } else { "s" },
                if refs == 1 { "s" } else { "" },
                if refs == 1 { "it" } else { "them" },
                if refs == 1 {
                    "it stays as a"
                } else {
                    "they stay as"
                },
                if refs == 1 { "y" } else { "ies" },
                if refs == 1 { "it" } else { "them" },
            );
            match self.show_question(ctx, "Delete", &message) {
                form::Outcome::Ok => {
                    self.shading.confirm_delete = None;
                    self.shading.selected.clear();
                    self.run(Command::ShaderTree(ShaderTreeEdit::DeReferenceAndRemove(
                        ids,
                    )));
                }
                form::Outcome::No => {
                    self.shading.confirm_delete = None;
                    self.shading.selected.clear();
                    self.run(Command::ShaderTree(ShaderTreeEdit::Remove(ids)));
                }
                form::Outcome::Open => {}
                _ => self.shading.confirm_delete = None,
            }
            return;
        }
        let n = tree.instances_deleted_with(&ids);
        let layers = ids.len();
        let message = format!(
            "Delete {layers} shader layer{}? Also deletes {n} instance{}.",
            if layers == 1 { "" } else { "s" },
            if n == 1 { "" } else { "s" },
        );
        match self.show_confirm(ctx, "Delete", &message, &[]) {
            form::Outcome::Ok => {
                self.shading.confirm_delete = None;
                self.shading.selected.clear();
                self.run(Command::ShaderTree(ShaderTreeEdit::Remove(ids)));
            }
            form::Outcome::Open => {}
            _ => self.shading.confirm_delete = None,
        }
    }

    pub(super) fn blend_cell(&mut self, ui: &mut Ui, cell: Rect, node: &Node) {
        let response = ui.interact(cell, Id::new(("shader-blend", node.id)), Sense::click());
        ui.painter().text(
            cell.left_center() + vec2(3., 0.),
            Align2::LEFT_CENTER,
            short_blend(node.layer.blend),
            FontId::proportional(10.),
            theme::text(),
        );
        let hover = match node.layer.blend {
            BlendMode::Normal => "Blend Mode: Normal".to_owned(),
            mode => format!("Blend Mode: {}", mode.label()),
        };
        let response = response.on_hover_text(hover);
        let node_material = matches!(node.kind, NodeKind::NodeMaterial(_));
        Popup::menu(&response).show(|ui| {
            self.menu_owned_input = true;
            for &mode in BlendMode::ALL {
                // NM-12: Normal only for Node Materials in this version.
                let why = crate::unavailable::unless(
                    !node_material || mode == BlendMode::Normal,
                    "Node Materials blend Normal only for now",
                );
                if ui
                    .gated(
                        why,
                        egui::Button::selectable(node.layer.blend == mode, mode.label()),
                    )
                    .clicked()
                {
                    let mut edited = node.clone();
                    edited.layer.blend = mode;
                    self.replace_layer(edited, false);
                    ui.close();
                }
            }
        });
    }

    /// % column: drag left/right to change opacity; one undo step per drag.
    pub(super) fn opacity_cell(&mut self, ui: &mut Ui, cell: Rect, node: &Node) {
        let response = ui.interact(cell, Id::new(("shader-opacity", node.id)), Sense::drag());
        ui.painter().text(
            cell.right_center() - vec2(4., 0.),
            Align2::RIGHT_CENTER,
            // N14: the column's header says "%", so rows show the number.
            format!("{:.0}", node.layer.opacity * 100.),
            FontId::proportional(11.),
            theme::text(),
        );
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if response.dragged() {
            let dx = response.drag_delta().x as f64;
            if dx != 0. {
                let mut edited = node.clone();
                // PF-12: Ctrl snaps to 5 %; the exact travel is kept.
                let travel = response.id.with("percent-travel");
                let exact = ui
                    .data(|d| d.get_temp(travel))
                    .unwrap_or(node.layer.opacity);
                let exact = (exact + dx * 0.005_f64).clamp(0., 1.);
                ui.data_mut(|d| d.insert_temp(travel, exact));
                edited.layer.opacity = if ui.input(|i| i.modifiers.ctrl) {
                    crate::controls::percent_snap::snap_ctrl(exact, 0.01)
                } else {
                    exact
                };
                if edited.layer.opacity != node.layer.opacity {
                    let continuing = self.shading.opacity_drag == Some(node.id);
                    self.shading.opacity_drag = Some(node.id);
                    self.replace_layer(edited, continuing);
                }
            }
        }
        if response.drag_stopped() {
            self.shading.opacity_drag = None;
            ui.data_mut(|d| d.remove::<f64>(response.id.with("percent-travel")));
        }
        response.on_hover_text("Opacity · drag to change · Ctrl: steps of 5");
    }

    pub(super) fn effect_cell(&mut self, ui: &mut Ui, cell: Rect, node: &Node) {
        let (label, menu) = effect_cell_text(&self.editor.scene.shader_tree, node);
        ui.painter().text(
            cell.left_center() + vec2(3., 0.),
            Align2::LEFT_CENTER,
            if menu { format!("{label} ▾") } else { label },
            FontId::proportional(10.),
            theme::text(),
        );
        if !menu {
            if matches!(node.kind, NodeKind::Material(_) | NodeKind::Group(_)) {
                ui.interact(cell, Id::new(("shader-effect", node.id)), Sense::hover())
                    .on_hover_text(FIXED_ALL_TIP);
            }
            return;
        }
        let response = ui.interact(cell, Id::new(("shader-effect", node.id)), Sense::click());
        // Left or right click opens the menu (§4.2).
        let popup = if response.secondary_clicked() {
            Popup::context_menu(&response)
        } else {
            Popup::menu(&response)
        };
        popup.show(|ui| {
            self.menu_owned_input = true;
            let inputs = self.editor.scene.shader_tree.node_inputs_for(node.id);
            if let Some(edited) = effect_menu(ui, node, &inputs) {
                self.replace_layer(edited, false);
                ui.close();
            }
        });
    }

    /// The Edit Gradient window (GR-Q03 v2) for its layer, while that layer
    /// is a Gradient; each change is a layer edit (one undo step, one per
    /// drag), as in the panel.
    pub(crate) fn gradient_editor_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.shading.gradient_window else {
            return;
        };
        let Some(node) = self.editor.scene.shader_tree.get(id).cloned() else {
            self.shading.gradient_window = None;
            return;
        };
        let mut edited = node.clone();
        let NodeKind::Texture(t) = &mut edited.kind else {
            self.shading.gradient_window = None;
            return;
        };
        let color = t.effect == TextureEffect::Rgba
            || operandi_core::shader_eval::Ch::of_effect(t.effect).is_some_and(|c| c.is_color());
        let operandi_core::shader_tree::TextureSource::Gradient(g) = &mut t.source else {
            self.shading.gradient_window = None;
            return;
        };
        let (open, dragging) = crate::gradient_ui::window(
            ctx,
            &node.name,
            g,
            color,
            &mut self.shading.gradient_recent,
        );
        if !open {
            crate::gradient_ui::remember(&mut self.shading.gradient_recent, g);
            self.shading.gradient_window = None;
        }
        if edited != node {
            self.replace_layer(edited, dragging);
        }
    }

    pub(crate) fn replace_layer(&mut self, node: Node, continuing: bool) {
        // A one-setting edit runs its command (UIC-164/165): item.name or
        // item.channel layer:<id>. Core builds the Replace from the line;
        // it's used only when it is exactly this node, so behaviour can't
        // drift, and a drag keeps folding (`continuing`).
        if let Some(line) = self.layer_edit_line(&node)
            && let Some(Ok(Some(Command::ShaderTree(ShaderTreeEdit::Replace {
                node: built, ..
            })))) = operandi_core::command_line::command_for_line(&mut self.editor, &line)
            && built == node
        {
            #[cfg(test)]
            crate::ui_inventory::note_command(&line);
            self.run(Command::ShaderTree(ShaderTreeEdit::Replace {
                node: built,
                continuing,
            }));
            return;
        }
        self.run(Command::ShaderTree(ShaderTreeEdit::Replace {
            node,
            continuing,
        }));
    }

    /// The command line for `node`'s edit when it changes one setting.
    pub(crate) fn layer_edit_line(&self, node: &Node) -> Option<String> {
        use operandi_core::channels::json_leaves;
        let old = self.editor.scene.shader_tree.get(node.id)?;
        let id = node.id;
        let brace = |t: String| {
            if t.contains(' ') || t.is_empty() {
                format!("{{{t}}}")
            } else {
                t
            }
        };
        let same_but = |a: &Node, b: &Node| {
            (
                a.parent == b.parent && a.extras == b.extras,
                a.kind == b.kind,
                a.layer == b.layer,
            )
        };
        let (rest_same, kind_same, layer_same) = same_but(old, node);
        if !rest_same {
            return None;
        }
        if kind_same && layer_same && old.name != node.name {
            return Some(format!("item.name {} layer:{id}", brace(node.name.clone())));
        }
        if old.name != node.name {
            return None;
        }
        if kind_same && !layer_same {
            let (a, b) = (&old.layer, &node.layer);
            let changed: Vec<(&str, String)> = [
                (a.enable != b.enable).then(|| ("enable", b.enable.to_string())),
                (a.invert != b.invert).then(|| ("invert", b.invert.to_string())),
                (a.blend != b.blend).then(|| ("blend", brace(b.blend.label().to_owned()))),
                (a.opacity != b.opacity).then(|| ("opacity", b.opacity.to_string())),
            ]
            .into_iter()
            .flatten()
            .collect();
            return match changed.as_slice() {
                [(name, value)] => Some(format!("item.channel {name} {value} layer:{id}")),
                _ => None,
            };
        }
        if !layer_same {
            return None;
        }
        if let Some(line) = map_layer_line(old, node) {
            return Some(line);
        }
        let payload = |n: &Node| operandi_core::channels::kind_payload(&n.kind);
        let ((va, pa), (vb, pb)) = (payload(old)?, payload(node)?);
        if va != vb {
            return None;
        }
        let (mut was, mut now) = (Vec::new(), Vec::new());
        json_leaves("", &pa, &mut was);
        json_leaves("", &pb, &mut now);
        // A kind that is one value (a Render Output's effect).
        for (path, _) in was.iter_mut().chain(now.iter_mut()) {
            if path.is_empty() {
                *path = "effect".into();
            }
        }
        if was.len() != now.len() {
            return None;
        }
        let changed: Vec<_> = was.iter().zip(&now).filter(|(a, b)| a != b).collect();
        let [(_, (path, leaf))] = changed.as_slice() else {
            return None;
        };
        let text = match leaf {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Array(parts) => parts
                .iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join(","),
            other => other.to_string(),
        };
        Some(format!("item.channel {path} {} layer:{id}", brace(text)))
    }

    /// What a layer's Properties start with, above its rows: its type, how
    /// many layers are selected and, for an instance (layer menu §3), its
    /// source with Revert All to Source. True when that button ran.
    fn layer_title_rows(
        &mut self,
        ui: &mut Ui,
        node: &Node,
        selected: usize,
        overridden: bool,
    ) -> bool {
        if selected > 1 {
            // Gang-editing several layers of one type comes later.
            ui.weak(format!(
                "{selected} layers selected · showing {}",
                node.name
            ));
        }
        ui.strong(node.type_label());
        let tree = &self.editor.scene.shader_tree;
        let Some(source) = tree.instance_source(node.id) else {
            return false;
        };
        let name = tree
            .get(source)
            .map_or("(missing)".to_owned(), |n| n.name.clone());
        ui.weak(format!("Instance of {name}"));
        let revert = overridden
            && ui
                .button("Revert All to Source")
                .on_hover_text("Drop every override: follow the source again")
                .clicked();
        if revert {
            self.run(Command::ShaderTree(ShaderTreeEdit::RevertToSource {
                node: node.id,
                paths: None,
            }));
        }
        revert
    }

    /// Properties for the selected shader tree layer(s).
    pub(crate) fn shading_properties(&mut self, ui: &mut Ui) {
        match self.shading.environment {
            Some(crate::environment_ui::EnvironmentRow::Item(id)) => {
                // RS-T10: the Environment ends with User Channels and Tags.
                if self.properties_tab == crate::material_layout::USER_CHANNELS_TAB {
                    return self.owner_user_channels_tab(ui, id);
                }
                if self.properties_tab == crate::material_layout::TAGS_TAB
                    && self.editor.scene.selection.item == Some(id)
                {
                    return self.tags_tab(ui);
                }
                return self.environment_item_rows(ui, id);
            }
            Some(crate::environment_ui::EnvironmentRow::Material(id)) => {
                return self.environment_material_rows(ui, id);
            }
            Some(crate::environment_ui::EnvironmentRow::Layer(item, layer)) => {
                return self.environment_layer_rows(ui, item, layer);
            }
            None => {}
        }
        if self.render_item_selected() {
            // UIC-101: a tab Render doesn't have shows the first.
            let tab = self
                .render_item_tabs()
                .into_iter()
                .find(|t| *t == self.properties_tab)
                .unwrap_or(crate::render_item_ui::FRAME_TAB);
            if tab == crate::render_item_ui::USER_CHANNELS_TAB {
                let owner = operandi_core::layer_channels::RENDER_ITEM_KEY;
                return self.owner_user_channels_tab(ui, owner);
            }
            return self.render_item_rows(ui, tab);
        }
        let tree = &self.editor.scene.shader_tree;
        let nodes: Vec<Node> = self
            .shading
            .selected
            .iter()
            .filter_map(|&id| tree.get(id).cloned())
            .collect();
        let Some(node) = nodes.last().cloned() else {
            if let Some(graph) = self.shading.graph {
                return self.node_graph_properties(ui, graph);
            }
            ui.weak("Select a layer in the shader tree");
            return;
        };
        // Every layer has a User Channels tab (render settings follow-up).
        if self.properties_tab == crate::material_layout::USER_CHANNELS_TAB {
            return self.layer_user_channels_tab(ui, node.id);
        }
        if self.properties_tab == crate::material_layout::TAGS_TAB {
            return self.layer_tags_tab(ui, node.id);
        }
        let overridden = operandi_core::shader_instances::overridden_labels(&node);
        // Once, on the first of several tabs on show (PT-10).
        if !self.property_pages.shared_rows_elsewhere
            && self.layer_title_rows(ui, &node, nodes.len(), !overridden.is_empty())
        {
            return;
        }
        // A reference has no settings of its own (layer menu §4).
        if let Some(target) = node.extras.reference {
            if self.property_pages.shared_rows_elsewhere {
                return;
            }
            let tree = &self.editor.scene.shader_tree;
            let name = tree
                .get(target)
                .map_or("(missing)".to_owned(), |n| n.name.clone());
            ui.weak(format!("Reference to the Library item {name}"));
            ui.weak("Edit the Library item to change what it shades.");
            if ui
                .button("De-Reference")
                .on_hover_text("Turn the reference into a real copy of the Library layers")
                .clicked()
            {
                let first = tree.next_id;
                if self.run_ok(Command::ShaderTree(ShaderTreeEdit::DeReference(vec![
                    node.id,
                ]))) {
                    self.select_new_layers(first);
                }
            }
            return;
        }
        // A locked Library item's fields are read-only (layer menu §4).
        let locked = self.editor.scene.shader_tree.is_locked(node.id);
        if locked && !self.property_pages.shared_rows_elsewhere {
            ui.weak("Locked Library item: Unlock Preset to edit it");
        }
        crate::form::rows::mark_overridden(
            overridden
                .iter()
                .filter(|(l, _)| !l.is_empty())
                .map(|(l, _)| (*l).to_owned()),
        );
        ui.gated_ui(
            crate::unavailable::unless(!locked, "Locked Library item: Unlock Preset to edit it"),
            |ui| {
                // A kit's material shows the kit's values (kits/kit_material_ui.rs),
                // its Shading Model the Material's rows with them.
                let stand_in = node.extras.kit.as_deref().is_some_and(|k| {
                    !matches!(node.kind, NodeKind::Material(_))
                        || operandi_core::kits::kit_materials::kind(&k.kind)
                            .is_some_and(|k| k.renderer.is_none())
                });
                if stand_in {
                    self.kit_material_rows(ui, &node);
                } else {
                    self.shading_layer_rows(ui, &node, &nodes);
                }
            },
        );
        crate::form::rows::clear_overridden();
        if let Some(label) = crate::form::rows::take_revert()
            && let Some((_, paths)) = overridden.iter().find(|(l, _)| *l == label)
        {
            self.run(Command::ShaderTree(ShaderTreeEdit::RevertToSource {
                node: node.id,
                paths: Some(paths.clone()),
            }));
        }
    }
}

/// Hover text on a Material or Group row's fixed Effect cell (EC-09).
const FIXED_ALL_TIP: &str = "Materials and groups apply to every effect";

/// The Effect cell's text and whether it opens the effect menu (§4.2).
/// Material and Group rows show a fixed "(all)" (#1123, EC-09): what a
/// narrower effect would do on them in the render isn't known yet, so
/// they get no menu and store nothing (the mask is still set in
/// Properties).
pub(crate) fn effect_cell_text(
    tree: &operandi_core::shader_tree::ShaderTree,
    node: &Node,
) -> (String, bool) {
    match node.kind {
        NodeKind::Material(_) | NodeKind::Group(_) => ("(all)".into(), false),
        // A nested mask masks whatever its effect (NMK-32).
        NodeKind::Texture(_) if tree.is_nested_mask(node.id) => (tree.effect_label(node), false),
        NodeKind::Texture(_) | NodeKind::Shader(_) | NodeKind::RenderOutput(_) => {
            (tree.effect_label(node), true)
        }
        _ => (tree.effect_label(node), false),
    }
}
