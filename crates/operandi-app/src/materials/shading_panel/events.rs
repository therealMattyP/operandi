//! Shading tab: the header, layer row cells, tree events, drops and solo.
use super::*;

impl Operandi {
    /// Forget selected or collapsed rows that undo or delete took away.
    pub(super) fn shading_prune(&mut self) {
        let tree = &self.editor.scene.shader_tree;
        self.shading.selected.retain(|&id| tree.get(id).is_some());
        self.shading.collapsed.retain(|&id| tree.get(id).is_some());
        if self.shading.anchor.is_some_and(|id| tree.get(id).is_none()) {
            self.shading.anchor = None;
        }
        let scene = &self.editor.scene;
        let gone = |id: u64| {
            !scene
                .items
                .iter()
                .any(|i| i.id == id && i.environment.is_some())
        };
        if self.shading.environment.is_some_and(|r| gone(r.item())) {
            self.shading.environment = None;
        }
        self.shading
            .tree
            .retain(|k| !matches!(k, ShaderKey::Layer(id) | ShaderKey::Locator(id) if tree.get(id).is_none()));
    }

    /// The two tool rows (UIC-152): View ▾ and Assign Material; Filter ▾,
    /// Add Layer ▾ and the funnel.
    pub(super) fn shading_header(&mut self, ui: &mut Ui) {
        let mut state = std::mem::take(&mut self.shading.tree);
        let mut assign = false;
        tree_list::tool_row(ui, &mut state, false, |ui, side| {
            if side == tree_list::Side::Left {
                tree_list::tool_dropdown(
                    ui,
                    "shading-view",
                    "View",
                    &mut self.shading.view,
                    &[
                        (ShadingView::ShaderTree, "Shader Tree"),
                        (ShadingView::Materials, "Materials"),
                    ],
                    96.,
                )
                .on_hover_text("Materials is provisional: it shows the whole tree for now");
                // Assign Material opens the Set Material dialog: it names a
                // material for the selected polygons and adds that tag's
                // group to the tree. UIC-03.
                assign = ui
                    .button("Assign Material…")
                    .on_hover_text("Set Material on the selected polygons")
                    .clicked();
            }
        });
        tree_list::tool_row(ui, &mut state, true, |ui, side| {
            if side == tree_list::Side::Left {
                let filters: Vec<(ShadingFilter, &str)> =
                    ShadingFilter::ALL.iter().map(|&f| (f, f.label())).collect();
                tree_list::tool_dropdown(
                    ui,
                    "shading-filter",
                    "Filter",
                    &mut self.shading.filter,
                    &filters,
                    96.,
                );
                ui.menu_button("Add Layer ⏷", |ui| {
                    self.menu_owned_input = true;
                    self.add_layer_menu(ui);
                });
            }
        });
        self.shading.tree = state;
        if assign {
            self.open_set_material();
        }
    }

    /// Every row, top to bottom.
    pub(crate) fn shading_tree_rows(&self) -> Vec<TreeRow<ShaderKey>> {
        let s = &self.shading;
        let tree = &self.editor.scene.shader_tree;
        let mut rows = Vec::new();
        let section = |name: &'static str, open: Option<bool>| {
            let mut row = TreeRow::new(ShaderKey::Section(name), 0, name, COLUMNS);
            row.disclosure = open;
            row.fixed = true;
            row
        };
        // Render: the trunk, the root row (bold).
        let mut render = section("Render", Some(!s.render_collapsed));
        // A kit renderer's own name while it is picked ("Octane Renderer").
        render.name =
            operandi_core::kit_render::render_item_name(&self.editor.scene.render.renderer);
        render.style.bold = true;
        render.accepts_children = true;
        if self.render_item_selected() {
            render.selected = Selected::Primary;
        }
        rows.push(render);
        if !s.render_collapsed {
            let filter = s.filter;
            let list: Vec<_> = tree
                .rows(&|id| s.collapsed.contains(&id))
                .into_iter()
                .filter(|(n, _)| filter.shows(n) && !tree.in_library(n.id))
                .collect();
            // Worked out once for the whole list, not per row: big trees have
            // thousands of rows and this runs every frame.
            let paint_target = self.paint_target();
            let with_nodes: Vec<(NodeId, usize)> = list
                .iter()
                .filter(|(g, _)| {
                    matches!(g.kind, NodeKind::Group(_))
                        && tree.free_node_count(g.id) > 0
                        && !s.collapsed.contains(&g.id)
                })
                .map(|(g, d)| (g.id, *d))
                .collect();
            for (i, (node, depth)) in list.iter().enumerate() {
                rows.extend(self.shading_layer_row(node, *depth, paint_target));
                // NE-11: after a Material Group's last row, a "Nodes (N)"
                // row for its free nodes, outside the layer order.
                let next = list.get(i + 1).map(|(n, _)| n.id);
                let mut closing: Vec<_> = with_nodes
                    .iter()
                    .filter(|(g, _)| {
                        tree.is_within(node.id, *g) && next.is_none_or(|n| !tree.is_within(n, *g))
                    })
                    .collect();
                closing.sort_by_key(|(_, d)| std::cmp::Reverse(*d));
                rows.extend(closing.into_iter().map(|&(g, d)| self.free_nodes_row(g, d)));
            }
        }
        // The Library (layer menu §4): its items and their contents.
        let has_library = tree.library().next().is_some();
        let library_open = s.open_sections.contains("Library");
        let mut library = section("Library", has_library.then_some(library_open));
        library.accepts_children = true;
        library.tip = Some(
            "Material definitions: drag a Material Group here to keep it; drag an item \
             into the tree to drop a reference to it"
                .into(),
        );
        rows.push(library);
        if has_library && library_open {
            let paint_target = self.paint_target();
            for (node, depth) in tree
                .rows(&|id| s.collapsed.contains(&id))
                .into_iter()
                .filter(|(n, _)| tree.in_library(n.id))
            {
                rows.extend(self.shading_layer_row(node, depth, paint_target));
            }
        }
        // Nodes (NM-04): the scene's node graphs, shared by Node Materials.
        let graphs = &tree.node_graphs.graphs;
        let nodes_open = s.open_sections.contains("Nodes");
        let mut nodes = section("Nodes", (!graphs.is_empty()).then_some(nodes_open));
        nodes.tip =
            Some("Node graphs that Node Material layers use; double-click one to view it".into());
        rows.push(nodes);
        if nodes_open {
            for g in graphs {
                let mut row = TreeRow::new(ShaderKey::Graph(g.id), 1, &g.material.name, COLUMNS);
                row.icon = RowIcon::Icon(crate::icons::Icon::TreeNodeMaterial);
                row.fixed = true;
                if s.graph == Some(g.id) && s.selected.is_empty() {
                    row.selected = Selected::Primary;
                }
                if !g.unsupported().is_empty() {
                    row.tip = Some("Uses nodes this build can't render".into());
                }
                rows.push(row);
            }
        }
        self.shading_other_sections(&mut rows);
        rows
    }

    /// Material Group `group`'s "Nodes (N)" row (NE-11).
    fn free_nodes_row(&self, group: NodeId, depth: usize) -> TreeRow<ShaderKey> {
        let count = self.editor.scene.shader_tree.free_node_count(group);
        let mut row = TreeRow::new(
            ShaderKey::Nodes(group),
            depth + 2,
            format!("Nodes ({count})"),
            COLUMNS,
        );
        row.icon = RowIcon::Icon(crate::icons::Icon::TreeNodeMaterial);
        row.fixed = true;
        row.style.italic = true;
        row.tip = Some("This material's free nodes; double-click to open its node view".into());
        row
    }

    /// One layer's rows: the layer, and its Texture Locator attribute row
    /// when that is shown.
    fn shading_layer_row(
        &self,
        node: &Node,
        depth: usize,
        paint_target: Option<NodeId>,
    ) -> Vec<TreeRow<ShaderKey>> {
        let s = &self.shading;
        let tree = &self.editor.scene.shader_tree;
        let mut rows = Vec::new();
        {
            let mut row = TreeRow::new(ShaderKey::Layer(node.id), depth + 1, &node.name, COLUMNS);
            row.disclosure = tree
                .has_children(node.id)
                .then(|| !s.collapsed.contains(&node.id));
            row.icon = RowIcon::Icon(type_icon(node));
            // A kit's layer says whose it is: its name alone ("Noise")
            // reads like one of Operandi's own.
            row.suffix = tree.kit_name_of(node.id).map(|kit| format!("({kit})"));
            let has_locator = matches!(&node.kind, NodeKind::Texture(t) if t.locator.is_some());
            // UIC-36: a texture's Texture Locator is an attribute row.
            row.attributes = has_locator.then(|| s.locator_open.contains(&node.id));
            row.style.dimmed = !node.layer.enable;
            // UIC-141: an instance's name is italic.
            row.style.italic = node.extras.instance.is_some();
            // UIC-142: the layer's editor colour.
            row.tint = node.layer.editor_color.map(theme::editor_color);
            row.selected = match s.selected.iter().position(|&x| x == node.id) {
                Some(0) => Selected::Primary,
                Some(_) => Selected::Yes,
                None => Selected::No,
            };
            row.cells[0] = Cell::Toggle {
                dimmed: false,
                on: node.layer.enable,
                tip: if node.layer.enable {
                    "Disable layer · drag down to change several · Alt+click: only this one"
                } else {
                    "Enable layer · drag down to change several · Alt+click: only this one"
                }
                .into(),
            };
            // A reference has no settings of its own (layer menu §4).
            if node.extras.reference.is_none() {
                row.cells[2] = Cell::Custom;
                row.cells[3] = Cell::Custom;
                row.cells[4] = Cell::Custom;
            }
            // UIC-143: a texture dropped on a texture or a Material becomes
            // its nested mask.
            row.accepts_children =
                node.is_container() || (node.takes_mask() && !tree.is_nested_mask(node.id));
            row.draggable = true;
            row.renamable = true;
            if matches!(
                &node.kind,
                NodeKind::Texture(t)
                    if matches!(t.source, operandi_core::shader_tree::TextureSource::Procedural(_))
            ) {
                row.tip = Some(
                    "The viewport shows this pattern at the mesh's points (coarse on \
                         low-poly meshes); renders show it fully."
                        .into(),
                );
            }
            if tree.is_nested_mask(node.id)
                && let Some(masked) = node.parent.and_then(|p| tree.get(p))
            {
                row.tip = Some(format!("Layer mask of {}", masked.name));
            }
            if let Some(target) = node.extras.reference {
                let name = tree.get(target).map_or("(missing)", |n| n.name.as_str());
                row.tip = Some(format!("Reference to the Library item {name}"));
            }
            // A Library item keeps its mask; the tooltip says which
            // (provisional, SLM-Q10). A locked one shows the lock.
            // EP v0.2: a material group an environment preset brought.
            if let Some(name) = &node.extras.from_preset {
                row.tip = Some(format!("From preset: {name}"));
            }
            if node.extras.library {
                row.tip = Some(format!("Library item · mask {}", tree.effect_label(node)));
                if node.extras.locked {
                    row.badges.push(tree_list::Badge::Locked);
                }
            }
            if paint_target == Some(node.id) {
                row.badges.push(tree_list::Badge::PaintTarget);
                row.tip
                    .get_or_insert_with(|| "Paint target: painting goes into this image".into());
            }
            rows.push(row);
            if s.locator_open.contains(&node.id)
                && let NodeKind::Texture(t) = &node.kind
                && let Some(locator) = t.locator
            {
                let name = self
                    .editor
                    .scene
                    .item(locator)
                    .map_or_else(|| "(missing locator)".to_owned(), |i| i.name.clone());
                let mut row = TreeRow::new(ShaderKey::Locator(node.id), depth + 2, name, COLUMNS);
                row.icon = RowIcon::Letter("L");
                row.style.empty = true;
                row.fixed = true;
                row.tip = Some("Texture Locator: click to edit its settings".into());
                rows.push(row);
            }
        }
        rows
    }

    /// Lights, Environments, Bake Items and FX.
    fn shading_other_sections(&self, rows: &mut Vec<TreeRow<ShaderKey>>) {
        let s = &self.shading;
        let section = |name: &'static str, open: Option<bool>| {
            let mut row = TreeRow::new(ShaderKey::Section(name), 0, name, COLUMNS);
            row.disclosure = open;
            row.fixed = true;
            row
        };
        let scene = &self.editor.scene;
        let lights: Vec<&operandi_core::Item> =
            scene.items.iter().filter(|i| i.light.is_some()).collect();
        let open = s.open_sections.contains("Lights");
        rows.push(section("Lights", (!lights.is_empty()).then_some(open)));
        if open {
            // #279: a light row shows its light's item selection (UIC-33,
            // UIC-34), as an Environment row does.
            let selected = scene.selected_items();
            for light in lights {
                let mut row = TreeRow::new(ShaderKey::Light(light.id), 1, &light.name, COLUMNS);
                row.fixed = true;
                row.selected = match selected.iter().position(|&i| i == light.id) {
                    Some(0) => Selected::Primary,
                    Some(_) => Selected::Yes,
                    None => Selected::No,
                };
                rows.push(row);
            }
        }
        self.environment_section_rows(rows, section);
        for name in ["Bake Items", "FX"] {
            rows.push(section(name, None));
        }
    }

    /// #279: a click on a light under Lights selects that light item, with
    /// Shift (range) and Ctrl/Cmd (toggle) among the lights (UIC-30..32),
    /// as `click_environment_row` does for environments.
    pub(crate) fn click_light_row(&mut self, id: u64, how: tree_list::ClickHow) {
        let scene = &self.editor.scene;
        let order: Vec<u64> = scene
            .items
            .iter()
            .filter(|i| i.light.is_some())
            .map(|i| i.id)
            .collect();
        let mut selected: Vec<u64> = scene
            .selected_items()
            .into_iter()
            .filter(|i| order.contains(i))
            .collect();
        let mut anchor = self.shading.light_anchor;
        tree_list::click_select(&mut selected, &mut anchor, &order, id, how);
        self.shading.light_anchor = anchor;
        let s = &mut self.shading;
        s.selected.clear();
        s.anchor = None;
        s.environment = None;
        s.graph = None;
        if selected.is_empty() {
            self.run(Command::SelectItem(None));
        } else if self.editor.scene.selected_items() != selected {
            self.run(Command::SelectItems(selected));
        }
    }

    /// #279: nothing of the tree's own is picked (no layer, environment,
    /// graph or Render) and the primary item is a light, as after a click
    /// on a Lights row: Properties shows that light's tabs, as the Items
    /// list does.
    pub(crate) fn shading_light_selected(&self) -> bool {
        let s = &self.shading;
        !s.render_selected
            && s.selected.is_empty()
            && s.environment.is_none()
            && s.graph.is_none()
            && self
                .editor
                .scene
                .active()
                .is_some_and(|i| i.light.is_some())
    }

    /// A layer renamed in place: only its label changes. A Material
    /// Group keeps masking its tag; **Rename Material…** in its menu renames
    /// the material itself (#299).
    pub(crate) fn rename_layer(&mut self, id: NodeId, name: String) {
        if let Some(node) = self.editor.scene.shader_tree.get(id) {
            let mut edited = node.clone();
            edited.name = name;
            self.replace_layer(edited, false);
        }
    }

    /// A click on a Shader Tree row: selects what the row stands for.
    fn shading_click(
        &mut self,
        ui: &Ui,
        key: ShaderKey,
        how: tree_list::ClickHow,
        order: &[NodeId],
    ) {
        match key {
            ShaderKey::Section("Render") => {
                self.select_render_item();
                self.focus_scene_list(ui, crate::panel_registry::PanelKind::ShaderTree);
            }
            ShaderKey::Layer(id) => {
                let s = &mut self.shading;
                s.environment = None;
                s.graph = None;
                tree_list::click_select(&mut s.selected, &mut s.anchor, order, id, how);
                self.focus_scene_list(ui, crate::panel_registry::PanelKind::ShaderTree);
            }
            ShaderKey::Locator(layer) => {
                // Selects the layer and shows its Texture Locator sub-tab.
                self.shading.selected = vec![layer];
                self.shading.anchor = Some(layer);
                self.properties_tab = super::LOCATOR_TAB.into();
            }
            ShaderKey::Environment(id) => {
                self.click_environment_row(id, how);
                self.focus_scene_list(ui, crate::panel_registry::PanelKind::ShaderTree);
            }
            ShaderKey::Light(id) => {
                self.click_light_row(id, how);
                self.focus_scene_list(ui, crate::panel_registry::PanelKind::ShaderTree);
            }
            ShaderKey::EnvironmentMaterial(id) => {
                self.select_environment_row(crate::environment_ui::EnvironmentRow::Material(id))
            }
            ShaderKey::EnvironmentLayer(item, layer) => self
                .select_environment_row(crate::environment_ui::EnvironmentRow::Layer(item, layer)),
            ShaderKey::Graph(id) => self.shading.pick_graph(id),
            _ => {}
        }
    }

    pub(super) fn shading_event(&mut self, ui: &Ui, event: TreeEvent<ShaderKey>, order: &[NodeId]) {
        // Clicking any other row leaves the Render item (RI-02).
        if matches!(event, TreeEvent::Click { key, .. } if key != ShaderKey::Section("Render")) {
            self.shading.render_selected = false;
        }
        match event {
            TreeEvent::Click { key, how } => self.shading_click(ui, key, how, order),
            // NM-15: double-click opens the graph view.
            TreeEvent::DoubleClick(ShaderKey::Graph(id)) => self.open_graph_window(id, None),
            // NE-11: a group's Nodes row opens its node view.
            TreeEvent::DoubleClick(ShaderKey::Nodes(group)) => self.open_group_nodes(group),
            TreeEvent::DoubleClick(ShaderKey::Layer(id))
                if matches!(
                    self.editor.scene.shader_tree.get(id).map(|n| &n.kind),
                    Some(NodeKind::NodeMaterial(m)) if m.graph.is_some()
                ) =>
            {
                if let Some(NodeKind::NodeMaterial(m)) =
                    self.editor.scene.shader_tree.get(id).map(|n| &n.kind)
                    && let Some(g) = m.graph
                {
                    self.open_graph_window(g, Some(id));
                }
            }
            // Material editing item 6: a layer with an image shows it in
            // the Image Preview (IP-01), not the Render window. Image layers are leaf rows, so this never
            // meets UIC-38; it isn't a rename either (UIC-39).
            TreeEvent::DoubleClick(ShaderKey::Layer(id))
                if !self.editor.scene.shader_tree.has_children(id)
                    && self.layer_image_path(id).is_some() =>
            {
                if let Some(path) = self.layer_image_path(id) {
                    let clip = self.editor.scene.shader_tree.layer_image(id);
                    self.show_image_preview(&path, clip);
                }
            }
            // UIC-38: a parent's double-click selects its children too.
            TreeEvent::DoubleClick(ShaderKey::Layer(id)) => {
                let tree = &self.editor.scene.shader_tree;
                if tree.has_children(id) {
                    let mut ids = vec![id];
                    ids.extend(
                        order
                            .iter()
                            .copied()
                            .filter(|&n| n != id && tree.is_within(n, id)),
                    );
                    self.shading.selected = ids;
                    self.shading.anchor = Some(id);
                }
            }
            TreeEvent::DoubleClick(_) => {}
            TreeEvent::Disclosure { key, subtree } => self.shading_disclosure(key, subtree),
            TreeEvent::Attributes(ShaderKey::Layer(id)) => {
                if !self.shading.locator_open.remove(&id) {
                    self.shading.locator_open.insert(id);
                }
            }
            TreeEvent::Attributes(_) => {}
            TreeEvent::Rename { key, name } => self.rename_shading_row(key, name),
            TreeEvent::Toggle {
                key: ShaderKey::Layer(id),
                solo,
                ..
            } => {
                if solo {
                    self.shading_solo(id);
                } else if let Some(node) = self.editor.scene.shader_tree.get(id) {
                    let enable = !node.layer.enable;
                    self.run(Command::ShaderTree(ShaderTreeEdit::SetEnable {
                        ids: vec![id],
                        enable,
                    }));
                }
            }
            TreeEvent::Toggle {
                key: ShaderKey::EnvironmentMaterial(id),
                ..
            } => {
                if let Some(env) = self.environment(id) {
                    let enable = !env.material.layer.enable;
                    self.run(Command::EditEnvironment {
                        item: id,
                        edit: operandi_core::environment::EnvironmentEdit::Enable(enable),
                    });
                }
            }
            TreeEvent::Toggle {
                key: ShaderKey::EnvironmentLayer(item, layer),
                ..
            } => self.toggle_environment_layer(item, layer),
            // ENVIRONMENT-PLACEMENT §3.2: the Environment row's eye is the
            // item's visibility (item.visible).
            TreeEvent::Toggle {
                key: ShaderKey::Environment(id),
                ..
            } => self.run(Command::Visibility(id)),
            TreeEvent::Toggle { .. } | TreeEvent::Delete(_) => {}
            TreeEvent::Sweep { keys, on, .. } => {
                let ids: Vec<NodeId> = keys
                    .into_iter()
                    .filter_map(|k| match k {
                        ShaderKey::Layer(id) => Some(id),
                        _ => None,
                    })
                    .collect();
                if !ids.is_empty() {
                    self.run(Command::ShaderTree(ShaderTreeEdit::SetEnable {
                        ids,
                        enable: on,
                    }));
                }
            }
            TreeEvent::Drop { keys, at, .. } => self.drop_shading_rows(keys, at),
        }
    }

    fn rename_shading_row(&mut self, key: ShaderKey, name: String) {
        match key {
            ShaderKey::Layer(id) => self.rename_layer(id, name),
            ShaderKey::Environment(id) => {
                // ENV §6: renamed like any item.
                if self.run_ok(Command::SelectItem(Some(id))) {
                    self.run(Command::Rename(name));
                }
            }
            ShaderKey::EnvironmentMaterial(id) => self.run(Command::EditEnvironment {
                item: id,
                edit: operandi_core::environment::EnvironmentEdit::MaterialName(name),
            }),
            ShaderKey::EnvironmentLayer(item, layer) => {
                self.rename_environment_layer(item, layer, name)
            }
            _ => {}
        }
    }

    fn shading_disclosure(&mut self, key: ShaderKey, subtree: bool) {
        match key {
            ShaderKey::Section("Render") => {
                self.shading.render_collapsed = !self.shading.render_collapsed;
            }
            ShaderKey::Section(name) => {
                if !self.shading.open_sections.remove(name) {
                    self.shading.open_sections.insert(name);
                }
            }
            ShaderKey::Environment(id) => {
                if !self.shading.environments_closed.remove(&id) {
                    self.shading.environments_closed.insert(id);
                }
            }
            ShaderKey::Layer(id) => {
                let open = !self.shading.collapsed.contains(&id);
                let tree = &self.editor.scene.shader_tree;
                // Shift: the whole branch follows (UIC-37).
                let ids: Vec<NodeId> = if subtree {
                    tree.nodes
                        .iter()
                        .filter(|n| tree.is_within(n.id, id) && tree.has_children(n.id))
                        .map(|n| n.id)
                        .collect()
                } else {
                    vec![id]
                };
                for id in ids {
                    if open {
                        self.shading.collapsed.insert(id);
                    } else {
                        self.shading.collapsed.remove(&id);
                    }
                }
            }
            ShaderKey::Locator(_)
            | ShaderKey::Light(_)
            | ShaderKey::Graph(_)
            | ShaderKey::Nodes(_)
            | ShaderKey::EnvironmentMaterial(_)
            | ShaderKey::EnvironmentLayer(..) => {}
        }
    }

    fn drop_shading_rows(&mut self, keys: Vec<ShaderKey>, at: DropAt<ShaderKey>) {
        let ids: Vec<NodeId> = keys
            .into_iter()
            .filter_map(|k| match k {
                ShaderKey::Layer(id) => Some(id),
                _ => None,
            })
            .collect();
        let tree = &self.editor.scene.shader_tree;
        // Onto the Library heading: the groups become Library items.
        if matches!(at, DropAt::On(ShaderKey::Section("Library"))) {
            if !ids.is_empty() {
                self.run(Command::ShaderTree(ShaderTreeEdit::ToLibrary(ids)));
            }
            return;
        }
        // A Library item dragged into the tree drops a reference.
        if let Some(&library) = ids
            .iter()
            .find(|&&id| tree.get(id).is_some_and(|n| n.extras.library))
        {
            if let Some(drop) = self.shading_drop(at) {
                let id = self.editor.scene.shader_tree.next_id;
                if self.run_ok(Command::ShaderTree(ShaderTreeEdit::AddReference {
                    library,
                    drop,
                })) {
                    self.shading.selected = vec![id];
                    self.shading.anchor = Some(id);
                }
            }
            return;
        }
        // Anything but one texture layer can't be a mask: it goes above.
        let at = match at {
            DropAt::On(ShaderKey::Layer(id))
                if self.takes_mask(id)
                    && !matches!(ids[..], [one] if self.is_texture_layer(one)) =>
            {
                DropAt::Before(ShaderKey::Layer(id))
            }
            at => at,
        };
        if let Some(drop) = self.shading_drop(at)
            && !ids.is_empty()
        {
            let tree = &self.editor.scene.shader_tree;
            let nested = drop.parent.filter(|&p| self.takes_mask(p));
            // NMK-37: a layer that has a mask keeps it.
            if let Some(held) = nested.and_then(|p| tree.nested_mask(p))
                && !ids.contains(&held.id)
            {
                self.status = format!(
                    "That layer already has a mask, {}. Drag it out or delete it first",
                    held.name
                );
                return;
            }
            if self.run_ok(Command::ShaderTree(ShaderTreeEdit::Move { ids, drop }))
                && let Some(masked) = nested
            {
                self.shading.collapsed.remove(&masked);
            }
        }
    }

    /// Whether a layer mask can be nested in layer `id`.
    pub(super) fn takes_mask(&self, id: NodeId) -> bool {
        let node = self.editor.scene.shader_tree.get(id);
        node.is_some_and(Node::takes_mask)
    }

    pub(super) fn is_texture_layer(&self, id: NodeId) -> bool {
        let node = self.editor.scene.shader_tree.get(id);
        node.is_some_and(|n| matches!(n.kind, NodeKind::Texture(_)))
    }

    /// Where a drop lands in the tree (UIC-143): onto a Group/Folder or
    /// Render as its first child; between layers at that layer's level;
    /// below the last row at the end of Render.
    pub(super) fn shading_drop(&self, at: DropAt<ShaderKey>) -> Option<TreeDrop> {
        let tree = &self.editor.scene.shader_tree;
        let place = |id: NodeId, after: bool| {
            // Beside a nested mask is directly below the layer it masks,
            // which has room for one; dropping on that layer nests.
            let masked = tree.get(id)?.parent.filter(|_| tree.is_nested_mask(id));
            let (id, after) = masked.map_or((id, after), |m| (m, true));
            let node = tree.get(id)?;
            let index = tree.children(node.parent).position(|n| n.id == id)?;
            Some(TreeDrop {
                parent: node.parent,
                index: index + usize::from(after),
            })
        };
        match at {
            DropAt::On(ShaderKey::Layer(id)) => Some(TreeDrop {
                parent: Some(id),
                index: 0,
            }),
            DropAt::On(ShaderKey::Section("Render")) => Some(TreeDrop {
                parent: None,
                index: 0,
            }),
            // Before or after a Library row: inside the Library item.
            DropAt::Before(ShaderKey::Section("Library")) => Some(TreeDrop {
                parent: None,
                index: tree
                    .children(None)
                    .take_while(|n| !n.extras.library)
                    .count(),
            }),
            DropAt::Before(ShaderKey::Layer(id)) => place(id, false),
            DropAt::After(ShaderKey::Layer(id)) => place(id, true),
            DropAt::End => Some(TreeDrop {
                parent: None,
                index: tree.children(None).count(),
            }),
            _ => None,
        }
    }

    /// UIC-138 Alt+click: enable only this layer; Alt+click it again turns
    /// the others back on. One undo step each way.
    fn shading_solo(&mut self, id: NodeId) {
        let tree = &self.editor.scene.shader_tree;
        if let Some((solo, others)) = self.shading.solo.take()
            && solo == id
        {
            let ids: Vec<NodeId> = others
                .into_iter()
                .filter(|&n| tree.get(n).is_some())
                .collect();
            if !ids.is_empty() {
                self.run(Command::ShaderTree(ShaderTreeEdit::SetEnable {
                    ids,
                    enable: true,
                }));
            }
            return;
        }
        // Its own ancestors stay on, or it would show nothing.
        let others: Vec<NodeId> = tree
            .nodes
            .iter()
            .filter(|n| n.id != id && n.layer.enable && !tree.is_within(id, n.id))
            .map(|n| n.id)
            .collect();
        if tree.get(id).is_some_and(|n| !n.layer.enable) {
            self.run(Command::ShaderTree(ShaderTreeEdit::SetEnable {
                ids: vec![id],
                enable: true,
            }));
        }
        if !others.is_empty() {
            self.run(Command::ShaderTree(ShaderTreeEdit::SetEnable {
                ids: others.clone(),
                enable: false,
            }));
        }
        self.shading.solo = Some((id, others));
    }
}
