//! Shading tab: shader, output, image and per-kind layer properties.
use super::gang;
use super::*;

impl Operandi {
    /// A Shader's settings by section (shader item v1, §1): each section's
    /// rows grey while its control switch is off (the section then comes
    /// from the shader below), and fog rows grey when the Fog Type doesn't
    /// use them. Returns whether a drag continues.
    /// Every settings row's keyable light for layer `node` (GitHub #41).
    pub(super) fn layer_lights(
        &self,
        node: &Node,
    ) -> Vec<(&'static str, crate::anim_ui::RowLight)> {
        let mut fresh = node.clone();
        fresh
            .channels()
            .iter()
            .filter_map(|(label, c)| {
                self.layer_row_light(node.id, label, matches!(c, Channel::Color(_)))
                    .map(|l| (*label, l))
            })
            .collect()
    }

    pub(super) fn shader_properties(
        &self,
        ui: &mut Ui,
        s: &mut ShaderChannels,
        lights: &[(&'static str, crate::anim_ui::RowLight)],
    ) -> bool {
        let groups: Vec<(u64, String)> = self
            .editor
            .scene
            .groups
            .iter()
            .map(|g| (g.id, g.name.clone()))
            .collect();
        let mut continuing = false;
        // CH-Q1: status lights against a new Shader's values.
        let defaults = channel_defaults(ShaderChannels::default().channels());
        let mut resets = Vec::new();
        for section in ["Shading", "Quality", "Visibility", "Light Linking", "Fog"] {
            ui.add_space(4.);
            ui.strong(section);
            let m = &s.more;
            let on = match section {
                "Shading" => m.compute_shading,
                "Quality" => m.control_quality,
                "Visibility" => m.control_visibility,
                "Light Linking" => m.control_light_linking,
                _ => m.control_fog,
            };
            let fog = m.fog_type;
            let switch = match section {
                "Shading" => "Compute Shading",
                "Quality" => "Control Quality",
                "Visibility" => "Control Visibility",
                "Light Linking" => "Control Light Linking",
                _ => "Control Fog",
            };
            let off = format!("Turn on {switch} first");
            // The menus of the section first.
            ui.gated_ui((!on).then_some(off.as_str()), |ui| {
                shader_section_menu(ui, section, s, &groups);
            });
            let alpha_type = s.alpha_type;
            let rows = s
                .sections()
                .into_iter()
                .find(|(name, _)| *name == section)
                .map(|(_, rows)| rows)
                .unwrap_or_default();
            for (name, channel) in rows {
                let why = shader_row_gate(name, on, &off, alpha_type, fog);
                let default = channel_light(&defaults, name, &channel);
                if let Some((_, light)) = lights.iter().find(|(n, _)| *n == name) {
                    light.apply(
                        default
                            .as_ref()
                            .is_some_and(|d| channel_value(&channel) != *d),
                    );
                }
                // MLE-04: "(mixed)" where the selected Shaders disagree.
                gang::channel(name);
                ui.gated_ui(why, |ui| {
                    if let Channel::Bool(b) = channel {
                        crate::option_row::check(ui, name, b);
                    } else {
                        crate::option_row::field_row(ui, name, |ui| {
                            continuing |= channel_widget(ui, channel);
                        });
                    }
                });
                if crate::form::rows::take_reset()
                    && let Some(d) = default
                {
                    resets.push((name, d));
                }
            }
        }
        for (name, channel) in s.channels() {
            if let Some((_, d)) = resets.iter().find(|(n, _)| *n == name) {
                set_channel(channel, d);
            }
        }
        continuing
    }

    /// Type-specific choices that aren't plain channels.
    /// An Image Map's Image: the scene's pictures, or Load Image… (ST-4).
    pub(super) fn shading_image_row(&mut self, ui: &mut Ui, node: &Node) {
        let NodeKind::Texture(t) = &node.kind else {
            return;
        };
        let operandi_core::shader_tree::TextureSource::ImageMap { image, .. } = t.source else {
            return;
        };
        let images: Vec<(u64, String, String)> = self
            .editor
            .scene
            .images
            .iter()
            .map(|i| (i.id, i.name.clone(), i.path.clone()))
            .collect();
        // MLE-04/06: over several Image Maps the picture shows "(mixed)"
        // where they differ, and a pick sets every one.
        let ids = gang::layer_ids();
        let tree = &self.editor.scene.shader_tree;
        let mixed = ids.iter().any(|&id| tree.layer_image(id) != image);
        let shown = image.map_or("(none)".to_owned(), |id| {
            images
                .iter()
                .find(|(i, ..)| *i == id)
                .map_or("(missing)".to_owned(), |(_, n, _)| n.clone())
        });
        let shown = if mixed {
            crate::value_display::MIXED.to_owned()
        } else {
            shown
        };
        // Small pictures beside the names: decoded once on the preset
        // browser's thumbnail threads and kept there (not per frame).
        let thumbs: Vec<Option<egui::TextureHandle>> = images
            .iter()
            .map(|(.., path)| self.image_thumbnail(path))
            .collect();
        let current = image.and_then(|id| images.iter().position(|(i, ..)| *i == id));
        let current_thumb = current.and_then(|k| thumbs[k].clone());
        let current_path = current.map(|k| images[k].2.clone());
        let mut chosen: Option<Option<u64>> = None;
        let mut load = false;
        let mut view = false;
        crate::option_row::field_row(ui, "Image", |ui| {
            let combo = ComboBox::from_id_salt("shader-image")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    if image_choice(ui, !mixed && image.is_none(), "(none)", None, false).clicked()
                    {
                        chosen = Some(None);
                    }
                    for ((id, name, _), thumb) in images.iter().zip(&thumbs) {
                        let on = !mixed && image == Some(*id);
                        if image_choice(ui, on, name, thumb.as_ref(), true).clicked() {
                            chosen = Some(Some(*id));
                        }
                    }
                    ui.separator();
                    if ui.button("Load Image…").clicked() {
                        load = true;
                    }
                });
            // Double-click: show the image in the Image Preview (IP-01).
            if combo.response.double_clicked() && current_path.is_some() {
                view = true;
                egui::Popup::close_all(ui.ctx());
            }
            combo
                .response
                .on_hover_text("Double-click to show the image in the Image Preview");
        });
        // #1743: the picture gets its own row under the field, big enough
        // to read; drawn over the closed field it was squashed and hid
        // the start of the name.
        if current.is_some()
            && !mixed
            && image_preview_row(ui, current_thumb.as_ref()).double_clicked()
        {
            view = true;
        }
        // UIC-116: the field's button on the row under it (#56: the only
        // way to a file panel was the last entry of the Image list).
        if crate::option_row::button(ui, "Browse…")
            .on_hover_text("Pick a picture file for this layer")
            .clicked()
        {
            // UIC-164: the button runs its command.
            self.run_command_line(&format!("operandi.texture.loadImage layer:{}", node.id));
        }
        if view && let Some(path) = current_path {
            self.show_image_preview(std::path::Path::new(&path), image);
        }
        if let Some(choice) = chosen
            && ids.len() > 1
        {
            self.set_layer_images(&ids, choice);
        } else if let Some(choice) = chosen
            && choice != image
        {
            let picked = choice.and_then(|id| {
                self.editor
                    .scene
                    .images
                    .iter()
                    .find(|i| i.id == id)
                    .map(|i| (i.pick_text(), i.width, i.height))
            });
            // Runs texture.setIMap (UIC-164/165) when the line builds this
            // exact edit.
            let edit = ShaderTreeEdit::SetImage {
                node: node.id,
                image: picked,
            };
            let name = choice.and_then(|id| {
                self.editor
                    .scene
                    .images
                    .iter()
                    .find(|i| i.id == id)
                    .map(|i| i.name.clone())
            });
            let line = format!(
                "texture.setIMap image:{{{}}} layer:{}",
                name.as_deref().unwrap_or("none"),
                node.id
            );
            match operandi_core::command_line::command_for_line(&mut self.editor, &line) {
                Some(Ok(Some(Command::ShaderTree(built)))) if built == edit => {
                    #[cfg(test)]
                    crate::ui_inventory::note_command(&line);
                    self.run(Command::ShaderTree(built));
                }
                _ => self.run(Command::ShaderTree(edit)),
            }
        }
        if load {
            self.choose_shader_image(node.id);
        }
        self.image_colorspace_row(ui, node.id, image);
        if !mixed {
            self.image_sequence_rows(ui, image);
        }
        self.psd_layer_row(ui, node.id);
    }

    /// Image Map layers `ids` all show scene image `choice` (MLE-06), as
    /// one undo step.
    fn set_layer_images(&mut self, ids: &[NodeId], choice: Option<u64>) {
        let picked = choice.and_then(|id| {
            self.editor
                .scene
                .images
                .iter()
                .find(|i| i.id == id)
                .map(|i| (i.pick_text(), i.width, i.height))
        });
        let tree = &self.editor.scene.shader_tree;
        let changing: Vec<NodeId> = ids
            .iter()
            .copied()
            .filter(|&id| tree.layer_image(id) != choice)
            .collect();
        self.one_step(|app| {
            for node in changing {
                app.run(Command::ShaderTree(ShaderTreeEdit::SetImage {
                    node,
                    image: picked.clone(),
                }));
            }
        });
    }

    /// Opens the picture file panel for Image Map layer `node`, in the
    /// folder of the scene's last image.
    pub(super) fn choose_shader_image(&mut self, node: NodeId) {
        let folder = self
            .editor
            .scene
            .images
            .last()
            .and_then(|i| {
                std::path::Path::new(&i.path)
                    .parent()
                    .map(|p| p.to_path_buf())
            })
            .unwrap_or_default();
        if !self.choose(
            crate::file_chooser::Choose::Image { folder },
            crate::file_chooser::Purpose::ShaderImage(node),
        ) {
            self.status = "No file panel is available to choose a picture".into();
        }
    }

    /// `operandi.texture.loadImage layer:ID [filename:PATH]` (#56): the
    /// Image Map's Browse… button runs it (UIC-164). `args` are the
    /// line's words.
    pub(crate) fn texture_load_image_canonical(&mut self, args: &[String]) -> bool {
        const NAME: &str = "operandi.texture.loadImage";
        if !args.first().is_some_and(|a| a.eq_ignore_ascii_case(NAME)) {
            return false;
        }
        let bound =
            match operandi_core::command_args::bind(NAME, &args[1..], &["layer", "filename"]) {
                Ok(b) => b,
                Err(e) => {
                    self.status = e;
                    return true;
                }
            };
        let layer = bound[0]
            .and_then(|v| v.trim().parse::<NodeId>().ok())
            .filter(|id| {
                matches!(
                    self.editor.scene.shader_tree.get(*id).map(|n| &n.kind),
                    Some(NodeKind::Texture(t)) if matches!(
                        t.source,
                        operandi_core::shader_tree::TextureSource::ImageMap { .. }
                    )
                )
            });
        let Some(layer) = layer else {
            self.status = format!("{NAME}: layer: takes an Image Map layer's id");
            return true;
        };
        match bound[1] {
            Some(path) => self.shader_image_chosen(layer, std::path::PathBuf::from(path)),
            None => self.choose_shader_image(layer),
        }
        true
    }

    /// A picture file chosen for Image Map layer `node`.
    pub(crate) fn shader_image_chosen(&mut self, node: NodeId, path: std::path::PathBuf) {
        match crate::backdrop_ui::decode(&path) {
            Ok((_, (width, height))) => {
                let path = path.to_string_lossy().into_owned();
                if self.run_ok(Command::ShaderTree(ShaderTreeEdit::SetImage {
                    node,
                    image: Some((path, width, height)),
                })) {
                    self.status = format!("Image Map picture {width} × {height} px");
                }
            }
            Err(error) => self.status = error,
        }
    }

    pub(super) fn kind_properties(&self, ui: &mut Ui, node: &mut Node) {
        let id = node.id;
        match &mut node.kind {
            NodeKind::RenderOutput(effect) => {
                crate::option_row::field_row(ui, "Effect", |ui| {
                    enum_combo(ui, "shader-output-effect", OutputEffect::ALL, effect, |e| {
                        e.label()
                    });
                });
            }
            // Drawn by `shader_properties`.
            NodeKind::Shader(_) => {}
            // Drawn in its section (material_layout).
            NodeKind::Material(_) => {}
            NodeKind::Group(g) => self.group_kind_rows(ui, g),
            // Drawn by `node_material_rows`.
            NodeKind::Folder | NodeKind::NodeMaterial(_) => {}
            NodeKind::Texture(t) => self.texture_kind_rows(ui, id, t),
        }
    }

    /// A Material Group's Item, Polygon Tag Type, Polygon Tag and Scope.
    fn group_kind_rows(&self, ui: &mut Ui, g: &mut operandi_core::shader_tree::GroupMask) {
        let items: Vec<(u64, String)> = self
            .editor
            .scene
            .items
            .iter()
            // A Section Cut's material goes on its cut faces.
            .filter(|i| i.is_mesh() || i.section_cut.is_some())
            .map(|i| (i.id, i.name.clone()))
            .collect();
        let materials = self.editor.scene.material_names();
        let parts = self
            .editor
            .scene
            .polygon_tag_names(operandi_core::polygon_tags::PolygonTagKind::Part);
        let sets = self
            .editor
            .scene
            .polygon_tag_names(operandi_core::polygon_tags::PolygonTagKind::SelectionSet);
        gang::field::<Node, _>(|n| match &mut n.kind {
            NodeKind::Group(g) => Some(&mut g.item),
            _ => None,
        });
        crate::option_row::field_row(ui, "Item", |ui| {
            let shown = match g.item {
                ItemMask::All => "(all)".to_owned(),
                ItemMask::Item(id) | ItemMask::ItemGroup(id) => items
                    .iter()
                    .find(|(i, _)| *i == id)
                    .map_or("(missing)".to_owned(), |(_, n)| n.clone()),
            };
            let choices = std::iter::once((ItemMask::All, "(all)")).chain(
                items
                    .iter()
                    .map(|(id, name)| (ItemMask::Item(*id), name.as_str())),
            );
            mixed_pick(ui, "shader-group-item", shown, &mut g.item, choices);
        });
        gang::field::<Node, _>(|n| match &mut n.kind {
            NodeKind::Group(g) => Some(&mut g.tag_type),
            _ => None,
        });
        crate::option_row::field_row(ui, "Polygon Tag Type", |ui| {
            let tag_type = g.tag_type;
            enum_combo(
                ui,
                "shader-group-tag-type",
                TagType::ALL,
                &mut g.tag_type,
                |t| t.label(),
            );
            // A new tag type starts at "(none)" (v0.1).
            if g.tag_type != tag_type {
                g.tag = TagMask::None;
            }
        });
        gang::field::<Node, _>(|n| match &mut n.kind {
            NodeKind::Group(g) => Some(&mut g.tag),
            _ => None,
        });
        crate::option_row::field_row(ui, "Polygon Tag", |ui| {
            // The scene's tags of this type (G-01: selection sets
            // from every mesh's polygons).
            let names = match g.tag_type {
                TagType::Material => &materials,
                TagType::Part => &parts,
                TagType::SelectionSet => &sets,
            };
            let shown = g.tag.label().to_owned();
            let choices = [(TagMask::All, "(all)"), (TagMask::None, "(none)")]
                .into_iter()
                .chain(
                    names
                        .iter()
                        .map(|name| (TagMask::Name(name.clone()), name.as_str())),
                );
            mixed_pick(ui, "shader-group-tag", shown, &mut g.tag, choices);
        });
        gang::field::<Node, _>(|n| match &mut n.kind {
            NodeKind::Group(g) => Some(&mut g.scope),
            _ => None,
        });
        crate::option_row::field_row(ui, "Scope", |ui| {
            enum_combo(
                ui,
                "shader-group-scope",
                operandi_core::shader_tree::Scope::ALL,
                &mut g.scope,
                |s| s.label(),
            );
        });
    }

    /// A texture layer's Effect, an Image Map's picture settings, a
    /// procedural's type rows and the Locator.
    fn texture_kind_rows(
        &self,
        ui: &mut Ui,
        id: NodeId,
        t: &mut operandi_core::shader_tree::TextureLayer,
    ) {
        // NM-13: the Node Inputs heading lists the exposed inputs
        // of the Node Materials below.
        let inputs = self.editor.scene.shader_tree.node_inputs_for(id);
        // The Effect is the effect and the Node Input together.
        gang::custom::<Node>(Box::new(|from, to| {
            let (NodeKind::Texture(a), NodeKind::Texture(b)) = (&from.kind, &mut to.kind) else {
                return false;
            };
            if (a.effect, &a.node_input) == (b.effect, &b.node_input) {
                return false;
            }
            b.effect = a.effect;
            b.node_input = a.node_input.clone();
            true
        }));
        crate::option_row::field_row(ui, "Effect", |ui| {
            let mixed = crate::value_display::take_mixed_layers().0;
            let shown = if mixed {
                crate::value_display::MIXED.to_owned()
            } else {
                t.node_input
                    .as_deref()
                    .cloned()
                    .unwrap_or_else(|| t.effect.label().to_owned())
            };
            let note = || {
                if mixed {
                    crate::value_display::note_mixed_commit();
                }
            };
            ComboBox::from_id_salt("shader-texture-effect")
                .selected_text(shown)
                .height(400.)
                .show_ui(ui, |ui| {
                    for (section, effects) in TextureEffect::MENU {
                        ui.weak(*section);
                        for &e in *effects {
                            let on = !mixed && t.node_input.is_none() && t.effect == e;
                            if ui.selectable_label(on, e.label()).clicked() {
                                note();
                                t.effect = e;
                                t.node_input = None;
                            }
                        }
                    }
                    if !inputs.is_empty() {
                        ui.weak("Node Inputs");
                        for e in &inputs {
                            let on = !mixed
                                && t.node_input.as_deref().map(String::as_str)
                                    == Some(e.name.as_str());
                            if ui.selectable_label(on, &e.name).clicked() {
                                note();
                                t.node_input = Some(Box::new(e.name.clone()));
                            }
                        }
                    }
                });
        });
        if let operandi_core::shader_tree::TextureSource::ImageMap { settings, .. } = &mut t.source
        {
            image_map_rows(ui, settings);
        }
        if let operandi_core::shader_tree::TextureSource::Procedural(p) = &mut t.source {
            procedural_type_rows(ui, p);
        }
        // MLE-02: with only textures selected it sits in the shared block.
        if !(gang::active::<Node>() && gang::shared_texture_rows()) {
            self.texture_locator_row(ui, t);
        }
    }

    /// Locator: the Texture Locator item placing a texture layer; several
    /// layers may share one.
    pub(super) fn texture_locator_row(
        &self,
        ui: &mut Ui,
        t: &mut operandi_core::shader_tree::TextureLayer,
    ) {
        let locators: Vec<(u64, String)> = self
            .editor
            .scene
            .items
            .iter()
            .filter(|i| i.texture_locator().is_some())
            .map(|i| (i.id, i.name.clone()))
            .collect();
        crate::option_row::field_row(ui, "Locator", |ui| {
            let shown = t.locator.map_or("(none)".to_owned(), |id| {
                locators
                    .iter()
                    .find(|(i, _)| *i == id)
                    .map_or("(missing)".to_owned(), |(_, n)| n.clone())
            });
            ComboBox::from_id_salt("shader-texture-locator")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (id, name) in &locators {
                        ui.selectable_value(&mut t.locator, Some(*id), name);
                    }
                });
        });
    }
}

/// An Image Map's Swizzling, Alpha and Filtering.
fn image_map_rows(ui: &mut Ui, settings: &mut operandi_core::shader_tree::ImageSettings) {
    use operandi_core::shader_tree::{Filtering, ImageAlpha, Swizzle};
    gang::field::<Node, _>(|n| match &mut n.kind {
        NodeKind::Texture(t) => match &mut t.source {
            operandi_core::shader_tree::TextureSource::ImageMap { settings, .. } => {
                Some(&mut settings.swizzle)
            }
            _ => None,
        },
        _ => None,
    });
    crate::option_row::field_row(ui, "Swizzling", |ui| {
        enum_combo(
            ui,
            "shader-swizzle",
            Swizzle::ALL,
            &mut settings.swizzle,
            |s| s.label(),
        );
    });
    gang::field::<Node, _>(|n| match &mut n.kind {
        NodeKind::Texture(t) => match &mut t.source {
            operandi_core::shader_tree::TextureSource::ImageMap { settings, .. } => {
                Some(&mut settings.alpha)
            }
            _ => None,
        },
        _ => None,
    });
    crate::option_row::field_row(ui, "Alpha", |ui| {
        enum_combo(
            ui,
            "shader-image-alpha",
            ImageAlpha::ALL,
            &mut settings.alpha,
            |a| a.label(),
        );
    });
    gang::field::<Node, _>(|n| match &mut n.kind {
        NodeKind::Texture(t) => match &mut t.source {
            operandi_core::shader_tree::TextureSource::ImageMap { settings, .. } => {
                Some(&mut settings.filtering)
            }
            _ => None,
        },
        _ => None,
    });
    crate::option_row::field_row(ui, "Filtering", |ui| {
        enum_combo(
            ui,
            "shader-filtering",
            Filtering::ALL,
            &mut settings.filtering,
            |f| f.label(),
        );
    });
}

/// The dropdowns at the top of Shader section `section`.
fn shader_section_menu(
    ui: &mut Ui,
    section: &str,
    s: &mut ShaderChannels,
    groups: &[(u64, String)],
) {
    use operandi_core::camera_light::LinkMode;
    use operandi_core::shader_tree::{AlphaType, FogType, IndirectIllumType};
    match section {
        "Shading" => {
            gang::field::<Node, _>(|n| match &mut n.kind {
                NodeKind::Shader(s) => Some(&mut s.effect),
                _ => None,
            });
            crate::option_row::field_row(ui, "Effect", |ui| {
                enum_combo(ui, "shader-effect", ShaderEffect::ALL, &mut s.effect, |e| {
                    e.label()
                });
            });
        }
        "Quality" => {
            gang::field::<Node, _>(|n| match &mut n.kind {
                NodeKind::Shader(s) => Some(&mut s.more.indirect_type),
                _ => None,
            });
            crate::option_row::field_row(ui, "Indirect Illum Type", |ui| {
                enum_combo(
                    ui,
                    "shader-indirect-type",
                    IndirectIllumType::ALL,
                    &mut s.more.indirect_type,
                    |t| t.label(),
                );
            });
        }
        "Visibility" => {
            gang::field::<Node, _>(|n| match &mut n.kind {
                NodeKind::Shader(s) => Some(&mut s.alpha_type),
                _ => None,
            });
            crate::option_row::field_row(ui, "Alpha Type", |ui| {
                enum_combo(
                    ui,
                    "shader-alpha-type",
                    AlphaType::ALL,
                    &mut s.alpha_type,
                    |a| a.label(),
                );
            });
        }
        "Light Linking" => {
            gang::field::<Node, _>(|n| match &mut n.kind {
                NodeKind::Shader(s) => Some(&mut s.more.light_group),
                _ => None,
            });
            crate::option_row::field_row(ui, "Light Group", |ui| {
                let mixed = crate::value_display::take_mixed_layers().0;
                let shown = s.more.light_group.map_or("(none)".to_owned(), |g| {
                    groups
                        .iter()
                        .find(|x| x.0 == g)
                        .map_or("(missing)".to_owned(), |x| x.1.clone())
                });
                ComboBox::from_id_salt("shader-light-group")
                    .selected_text(if mixed {
                        crate::value_display::MIXED.to_owned()
                    } else {
                        shown
                    })
                    .show_ui(ui, |ui| {
                        let choices = std::iter::once((None, "(none)"))
                            .chain(groups.iter().map(|(g, name)| (Some(*g), name.as_str())));
                        for (g, name) in choices {
                            let on = !mixed && s.more.light_group == g;
                            if ui.selectable_label(on, name).clicked() {
                                s.more.light_group = g;
                                if mixed {
                                    crate::value_display::note_mixed_commit();
                                }
                            }
                        }
                    });
            });
            gang::field::<Node, _>(|n| match &mut n.kind {
                NodeKind::Shader(s) => Some(&mut s.more.link_mode),
                _ => None,
            });
            crate::option_row::field_row(ui, "Mode", |ui| {
                enum_combo(
                    ui,
                    "shader-link-mode",
                    &LinkMode::ALL,
                    &mut s.more.link_mode,
                    |m| match m {
                        LinkMode::Include => "Include",
                        LinkMode::Exclude => "Exclude",
                    },
                );
            });
        }
        _ => {
            gang::field::<Node, _>(|n| match &mut n.kind {
                NodeKind::Shader(s) => Some(&mut s.more.fog_type),
                _ => None,
            });
            crate::option_row::field_row(ui, "Fog Type", |ui| {
                enum_combo(
                    ui,
                    "shader-fog-type",
                    FogType::ALL,
                    &mut s.more.fog_type,
                    |f| f.label(),
                );
            });
        }
    }
}

/// Why Shader row `name` is greyed: its section's switch is off, or the
/// Alpha or Fog Type doesn't use it.
fn shader_row_gate<'a>(
    name: &str,
    on: bool,
    off: &'a str,
    alpha_type: operandi_core::shader_tree::AlphaType,
    fog: operandi_core::shader_tree::FogType,
) -> Option<&'a str> {
    use crate::unavailable::unless;
    use operandi_core::shader_tree::{AlphaType, FogType};
    match name {
        // The switches themselves always work.
        "Compute Shading"
        | "Control Quality"
        | "Control Visibility"
        | "Control Light Linking"
        | "Control Fog"
        | "GL Display" => None,
        _ if !on => Some(off),
        "Alpha Value" => unless(
            alpha_type == AlphaType::Constant,
            "Set Alpha Type to Constant first",
        ),
        "Use Environment Color" => unless(
            fog == FogType::Underwater,
            "Set Fog Type to Underwater first",
        ),
        "Fog Start Distance" | "Fog End Distance" => {
            unless(fog == FogType::Linear, "Set Fog Type to Linear first")
        }
        "Fog Density" => unless(
            matches!(
                fog,
                FogType::Exponential | FogType::Layered | FogType::Underwater
            ),
            "Set Fog Type to Exponential, Layered or Underwater first",
        ),
        "Fog Color" => unless(fog != FogType::None, "Choose a Fog Type first"),
        _ => None,
    }
}

/// A dropdown of `choices` (value, name) showing `shown`, or "(mixed)"
/// over several layers that disagree (MLE-04); any pick while mixed sets
/// every layer (MLE-06).
pub(super) fn mixed_pick<'a, T: PartialEq>(
    ui: &mut Ui,
    id: &str,
    shown: String,
    value: &mut T,
    choices: impl Iterator<Item = (T, &'a str)>,
) {
    let (mixed, layers) = crate::value_display::take_mixed_layers();
    let shown = if mixed {
        crate::value_display::MIXED.to_owned()
    } else {
        shown
    };
    ComboBox::from_id_salt(id)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for (choice, name) in choices {
                let on = !mixed && *value == choice;
                if ui.selectable_label(on, name).clicked() {
                    *value = choice;
                    if mixed && layers {
                        crate::value_display::note_mixed_commit();
                    }
                }
            }
        });
}
