//! The scene item commands (new, edit, delete, duplicate, parent, show and
//! hide), in groups; each group hands a command it doesn't know to the
//! next. Were the last arm of `dispatch_after_mesh_stack`
//! (split-the-giants, 2026-12-01).
use super::*;

impl Editor {
    /// Scene item commands: each changes the scene as one undo step, named
    /// by the label its group returns. Refused while a tool is open.
    pub(super) fn run_item_command(&mut self, cmd: Command) -> Result<()> {
        self.require_idle()?;
        let before = self.scene.clone();
        let edits_pivots = self.edits_pivots(&cmd);
        let label = self.item_command_meshes_and_backdrops(cmd)?;
        // Deleted items leave every group.
        self.scene.prune_groups();
        if let Err(e) = self.identities.validate_scene(&self.scene) {
            self.scene = before;
            return Err(e);
        }
        if before != self.scene {
            if edits_pivots {
                self.record_pivot_edit(label.into(), before);
            } else {
                self.record(label.into(), before);
            }
        }
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    /// New meshes, backdrops and images.
    /// Returns the undo step's label.
    fn item_command_meshes_and_backdrops(&mut self, cmd: Command) -> Result<&'static str> {
        Ok(match cmd {
            Command::NewMesh | Command::NewMeshBeside | Command::NewNamedMesh(_) => {
                let name = match &cmd {
                    Command::NewNamedMesh(name) => Some(name.trim().to_owned()),
                    _ => None,
                };
                let next = self.scene.next_id.max(self.next_item_id);
                if next >= u64::MAX - 1 || self.scene.items.len() >= crate::MAX_SCENE_ITEMS {
                    return Err("Scene item/identity budget exhausted".into());
                }
                // Item list New: the parent of the item picked first (NM08,
                // NI-11), just above it in the list (the tester, 2026-11-27).
                let beside = match cmd {
                    Command::NewMeshBeside => self.scene.picked_items().first().copied(),
                    _ => None,
                };
                let parent = beside
                    .and_then(|id| self.scene.item(id))
                    .and_then(|i| i.parent);
                self.scene.next_id = next;
                self.scene.new_mesh_named(name)?;
                if let Some(item) = self.scene.items.last_mut() {
                    item.parent = parent;
                }
                if let Some(at) = beside.and_then(|id| self.scene.item_index(id))
                    && let Some(item) = self.scene.items.pop()
                {
                    self.scene.items.insert(at, item);
                }
                self.next_item_id = self.scene.next_id;
                "New Mesh"
            }
            Command::NewBackdrop => {
                let next = self.scene.next_id.max(self.next_item_id);
                self.scene.next_id = next;
                self.scene
                    .new_backdrop(crate::backdrop::Backdrop::new_default())?;
                self.next_item_id = self.scene.next_id;
                "New Backdrop"
            }
            Command::BackdropLoadImage {
                item,
                path,
                width,
                height,
            } => {
                backdrop_mut(&mut self.scene, item)?;
                let image = self.scene.image_for_path(&path, width, height)?;
                backdrop_mut(&mut self.scene, item)?.image = Some(image);
                "Backdrop Image"
            }
            Command::EditBackdrop { item, edit } => {
                if let crate::backdrop::BackdropEdit::Image(Some(image)) = &edit
                    && self.scene.image(*image).is_none()
                {
                    return Err("Choose a loaded image".into());
                }
                backdrop_mut(&mut self.scene, item)?.apply(edit)?;
                "Backdrop Setting"
            }
            Command::BackdropAutoFit(item) => {
                self.scene.refuse_locked(&[item])?;
                // BD-61: the active meshes' combined box.
                let meshes = self.scene.auto_fit_meshes();
                let bounds = self
                    .scene
                    .mesh_bounds(&meshes)
                    .ok_or(crate::backdrop::AUTO_FIT_NO_MESH)?;
                self.scene.auto_fit_backdrop(item, bounds)?;
                "Auto Fit"
            }
            Command::AddBackdrop {
                name,
                image,
                projection,
            } => {
                if name.as_deref().is_some_and(|n| n.trim().is_empty()) {
                    return Err("A Backdrop name can't be empty".into());
                }
                let next = self.scene.next_id.max(self.next_item_id);
                self.scene.next_id = next;
                let image = match image {
                    Some((path, width, height)) => {
                        Some(self.scene.image_for_path(&path, width, height)?)
                    }
                    None => None,
                };
                let settings = crate::backdrop::Backdrop {
                    image,
                    projection,
                    ..crate::backdrop::Backdrop::new_default()
                };
                self.scene.new_backdrop(settings)?;
                if let (Some(name), Some(item)) = (name, self.scene.items.last_mut()) {
                    item.name = name;
                }
                self.next_item_id = self.scene.next_id;
                "Add Backdrop"
            }
            Command::LoadImage {
                path,
                width,
                height,
            } => {
                self.scene.image_for_path(&path, width, height)?;
                "Load Image"
            }
            Command::BackdropSize {
                item,
                width,
                height,
            } => {
                self.scene.refuse_locked(&[item])?;
                self.scene.size_backdrop(item, width, height)?;
                "Backdrop Size"
            }
            cmd => self.item_command_add(cmd)?,
        })
    }

    /// IL-03 Add Item: one new item of `kind`, placed beside `anchor` as
    /// its sibling (`Scene::place_new_item`; at the end of the root list
    /// without one), alone selected. Returns the undo step's label.
    pub(super) fn add_item_beside(
        &mut self,
        kind: crate::item_list::AddItemKind,
        anchor: Option<u64>,
    ) -> Result<&'static str> {
        use crate::item_list::AddItemKind;
        let next = self.scene.next_id.max(self.next_item_id);
        if next >= u64::MAX - 1 || self.scene.items.len() >= crate::MAX_SCENE_ITEMS {
            return Err("Scene item/identity budget exhausted".into());
        }
        self.scene.next_id = next;
        let render_camera = self.scene.render_camera();
        match kind {
            AddItemKind::Mesh => self.scene.new_mesh()?,
            AddItemKind::Backdrop => {
                self.scene.new_backdrop(Default::default())?;
            }
            AddItemKind::Camera => {
                self.scene
                    .add_camera(Default::default(), Default::default())?;
            }
            AddItemKind::Light(light) => {
                self.scene.add_light(
                    crate::camera_light::LightSettings::new(light),
                    Default::default(),
                )?;
            }
            AddItemKind::GroupLocator => {
                self.scene.add_group_locator()?;
            }
            AddItemKind::Locator => {
                self.scene.add_locator()?;
            }
            AddItemKind::Environment => {
                self.scene.add_environment()?;
            }
            AddItemKind::Volume => {
                self.scene.add_volume(Default::default())?;
            }
            AddItemKind::SectionCut => {
                self.scene.add_section_cut()?;
            }
            AddItemKind::Splats => {
                self.scene.add_splats(Default::default())?;
            }
            AddItemKind::Muscle => {
                crate::muscle_commands::add_from_picked(&mut self.scene)?;
            }
            AddItemKind::Replicator => {
                self.scene.add_replicator()?;
            }
            AddItemKind::SurfaceGenerator => {
                self.scene
                    .add_generator(crate::duplication::generator::GeneratorKind::Surface)?;
            }
            AddItemKind::CurveGenerator => {
                self.scene
                    .add_generator(crate::duplication::generator::GeneratorKind::Curve)?;
            }
            AddItemKind::PushApart => {
                self.scene.add_push_apart()?;
            }
            AddItemKind::ArrayGenerator => {
                self.scene
                    .add_generator(crate::duplication::generator::GeneratorKind::Array)?;
            }
            AddItemKind::PointTransform => {
                use crate::duplication::point_op::{OpKind, TransformOp};
                self.scene
                    .add_point_op(OpKind::Transform(TransformOp::default()))?;
            }
            AddItemKind::PointShade => {
                use crate::duplication::point_op::{OpKind, ShadeOp};
                self.scene.add_point_op(OpKind::Shade(ShadeOp::default()))?;
            }
            AddItemKind::StitchGenerator => {
                self.scene.add_stitches()?;
            }
        }
        let id = self.scene.items.last().map(|i| i.id);
        // A muscle stays at the end, after the locators it
        // may have made.
        if kind != AddItemKind::Environment && kind != AddItemKind::Muscle {
            self.scene.place_new_item(anchor, render_camera);
        }
        self.scene.select_item(id);
        self.next_item_id = self.scene.next_id;
        // The same step names as the older New commands.
        Ok(match kind {
            AddItemKind::Mesh => "New Mesh",
            AddItemKind::Backdrop => "New Backdrop",
            AddItemKind::Camera => "New Camera",
            AddItemKind::Light(_) => "New Light",
            AddItemKind::GroupLocator => "New Group Locator",
            AddItemKind::Locator => "New Locator",
            AddItemKind::Environment => "New Environment",
            AddItemKind::Volume => "New VDB Volume",
            AddItemKind::SectionCut => "New Section Cut",
            AddItemKind::Splats => "New Gaussian Splats",
            AddItemKind::Muscle => "Add Muscle",
            AddItemKind::Replicator => "New Instancer",
            AddItemKind::SurfaceGenerator => "New Surface Generator",
            AddItemKind::CurveGenerator => "New Curve Generator",
            AddItemKind::PushApart => "New Push Apart",
            AddItemKind::ArrayGenerator => "New Array Generator",
            AddItemKind::PointTransform => "New Point Transform",
            AddItemKind::PointShade => "New Point Shade",
            AddItemKind::StitchGenerator => "New Stitch Generator",
        })
    }

    /// Add Item and the item patterns.
    /// Returns the undo step's label.
    fn item_command_add(&mut self, cmd: Command) -> Result<&'static str> {
        Ok(match cmd {
            // NI-16: of several selected items, the one picked first counts.
            Command::AddItem(kind) => {
                let first = self.scene.picked_items().first().copied();
                self.add_item_beside(kind, first)?
            }
            Command::ItemPattern { query, action } => {
                use crate::item_list::PatternAction;
                let matches = self.scene.pattern_matches(&query);
                if matches.is_empty() {
                    return Err("No items match the pattern".into());
                }
                match action {
                    PatternAction::Select => {
                        self.scene.select_item(Some(matches[0]));
                        self.scene.selection.also = matches[1..].to_vec().into();
                    }
                    PatternAction::Unselect => {
                        let before = self.scene.selected_items();
                        let rest: Vec<u64> = before
                            .iter()
                            .copied()
                            .filter(|id| !matches.contains(id))
                            .collect();
                        if rest.len() == before.len() {
                            return Err("No selected items match the pattern".into());
                        }
                        if rest.first() != self.scene.selection.item.as_ref() {
                            // The active item went: the next one left
                            // becomes active, components cleared.
                            self.scene.select_item(rest.first().copied());
                        }
                        self.scene.selection.also = rest.iter().skip(1).copied().collect();
                    }
                    PatternAction::Hide => {
                        let mut changed = false;
                        for item in &mut self.scene.items {
                            if item.visible && matches.contains(&item.id) {
                                item.visible = false;
                                changed = true;
                            }
                        }
                        if !changed {
                            return Err("The matching items are hidden already".into());
                        }
                    }
                }
                match action {
                    PatternAction::Select => "Select Items",
                    PatternAction::Unselect => "Unselect Items",
                    PatternAction::Hide => "Hide Items",
                }
            }
            cmd => self.item_command_environment(cmd)?,
        })
    }

    /// Environments, splats, volumes, and new cameras and lights.
    /// Returns the undo step's label.
    fn item_command_environment(&mut self, cmd: Command) -> Result<&'static str> {
        Ok(match cmd {
            Command::EditEnvironmentLayers { item, edit } => {
                let label = edit.label();
                let mut next = self.scene.next_id.max(self.next_item_id);
                self.scene.next_id = next;
                self.scene.edit_environment_layers(item, edit)?;
                next = self.scene.next_id;
                self.next_item_id = next;
                label
            }
            Command::EditSectionCut { item, cut } => {
                self.scene.refuse_locked(&[item])?;
                self.scene.set_section_cut(item, *cut)?;
                "Section Cut"
            }
            Command::EditSplats { item, splats } => {
                self.scene.refuse_locked(&[item])?;
                let mut splats = *splats;
                // A new file or read settings: read where the splats
                // are, so the item frames before the viewport has
                // read them. A file that can't be read keeps its
                // old box; the viewport says why.
                let old = self.scene.item(item).and_then(|i| i.splats.as_deref());
                if old.is_some_and(|o| o.source_key() != splats.source_key()) {
                    splats.bounds = crate::splat_item::read(&splats)
                        .ok()
                        .and_then(|c| crate::splat_item::cloud_bounds(&c));
                }
                self.scene.set_splats(item, splats)?;
                "Gaussian Splats"
            }
            Command::MakeSplatProxy { item, points } => {
                self.scene.refuse_locked(&[item])?;
                let next = self.scene.next_id.max(self.next_item_id);
                self.scene.next_id = next;
                self.scene.add_splat_proxy(item, points)?;
                self.next_item_id = self.scene.next_id;
                if self.scene.item(item).is_some_and(|i| i.is_volume()) {
                    "Make Volume Proxy"
                } else {
                    "Make Splat Proxy"
                }
            }
            Command::EditLocatorShape { item, shape } => {
                self.scene.refuse_locked(&[item])?;
                self.scene.set_locator_shape(item, *shape)?;
                "Locator Shape"
            }
            Command::EditEffector { item, edit } => {
                self.scene.refuse_locked(&[item])?;
                self.scene.edit_effector(item, &edit)?
            }
            Command::EditVolume { item, volume } => {
                self.scene.refuse_locked(&[item])?;
                let mut volume = *volume;
                // A new file or grid: read where the volume is
                // (its header only), so it frames and shows its
                // box before the viewport has read the voxels.
                let old = self.scene.item(item).and_then(|i| i.volume.as_deref());
                if old.is_some_and(|o| o.source_key() != volume.source_key()) {
                    volume.bounds =
                        crate::volume::file_space_bounds(&volume).map(|b| volume.placed_bounds(b));
                } else if let Some(o) = old
                    && o.bounds.is_some()
                    && (o.unit_scale != volume.unit_scale
                        || o.center != volume.center
                        || o.axis_order != volume.axis_order)
                {
                    volume.bounds =
                        crate::volume::file_space_bounds(&volume).map(|b| volume.placed_bounds(b));
                }
                self.scene.set_volume(item, volume)?;
                "VDB Volume"
            }
            Command::EditEnvironment { item, edit } => {
                if let crate::environment::EnvironmentEdit::SunLight(Some(sun)) = &edit {
                    let directional = self.scene.items.iter().any(|i| {
                        i.id == *sun
                            && i.light.as_ref().is_some_and(|l| {
                                l.kind == crate::camera_light::LightKind::Directional
                            })
                    });
                    if !directional {
                        return Err("Sun Light must be a directional light".into());
                    }
                }
                let env = self
                    .scene
                    .item_mut(item)
                    .and_then(|i| i.environment.as_mut())
                    .ok_or("Select an environment")?;
                edit.apply(env)?;
                edit.label()
            }
            Command::NewCamera | Command::NewLight(_) => {
                let next = self.scene.next_id.max(self.next_item_id);
                self.scene.next_id = next;
                let id = match cmd {
                    Command::NewLight(kind) => self.scene.add_light(
                        crate::camera_light::LightSettings::new(kind),
                        Default::default(),
                    )?,
                    _ => self
                        .scene
                        .add_camera(Default::default(), Default::default())?,
                };
                self.next_item_id = self.scene.next_id;
                self.scene.select_item(Some(id));
                if matches!(cmd, Command::NewCamera) {
                    "New Camera"
                } else {
                    "New Light"
                }
            }
            cmd => self.item_command_cameras_and_lights(cmd)?,
        })
    }

    /// Camera and light edits.
    /// Returns the undo step's label.
    fn item_command_cameras_and_lights(&mut self, cmd: Command) -> Result<&'static str> {
        Ok(match cmd {
            Command::EditCamera { item, edit } => {
                let label = edit.label();
                if !self
                    .scene
                    .items
                    .iter()
                    .any(|i| i.id == item && i.camera.is_some())
                {
                    return Err("Select a camera".into());
                }
                if let crate::camera_light::CameraEdit::BackgroundImage(Some(image)) = &edit
                    && self.scene.image(*image).is_none()
                {
                    return Err("Choose a loaded image".into());
                }
                // CP-X3: the other selected cameras follow; all or
                // nothing.
                let mut targets = vec![item];
                let selected = self.scene.selected_items();
                if selected.contains(&item) {
                    targets.extend(selected);
                }
                let mut next = Vec::new();
                for (index, target) in self.scene.items.iter().enumerate() {
                    if let Some(camera) = target
                        .camera
                        .as_ref()
                        .filter(|_| targets.contains(&target.id))
                    {
                        let mut camera = camera.clone();
                        camera.apply(edit.clone())?;
                        next.push((index, camera));
                    }
                }
                for (index, camera) in next {
                    self.scene.items[index].camera = Some(camera);
                }
                label
            }
            Command::CameraAutofocus(item) => {
                let d = self.scene.autofocus_distance(item)?;
                self.scene
                    .item_mut(item)
                    .and_then(|i| i.camera.as_mut())
                    .ok_or("Select a camera")?
                    .apply(crate::camera_light::CameraEdit::FocusDistance(d))?;
                "Autofocus"
            }
            Command::CameraBackgroundLoad {
                item,
                path,
                width,
                height,
            } => {
                if !self
                    .scene
                    .items
                    .iter()
                    .any(|i| i.id == item && i.camera.is_some())
                {
                    return Err("Select a camera".into());
                }
                let image = self.scene.image_for_path(&path, width, height)?;
                let camera = self
                    .scene
                    .item_mut(item)
                    .and_then(|i| i.camera.as_mut())
                    .ok_or("Select a camera")?;
                camera.background.image = Some(image);
                camera.background.enable = true;
                "Background Image"
            }
            Command::SyncCameraToView {
                item,
                transform,
                target_distance,
            } => {
                self.scene.refuse_locked(&[item])?;
                let target = self
                    .scene
                    .items
                    .iter_mut()
                    .find(|i| i.id == item && i.camera.is_some())
                    .ok_or("Select a camera")?;
                target.transform = transform;
                target.camera.as_mut().ok_or("Select a camera")?.apply(
                    crate::camera_light::CameraEdit::TargetDistance(target_distance),
                )?;
                "Sync to View"
            }
            Command::EditLight { item, edit } => {
                let label = edit.label();
                if !self
                    .scene
                    .items
                    .iter()
                    .any(|i| i.id == item && i.light.is_some())
                {
                    return Err("Select a light".into());
                }
                // LP-31: an Item Group is one of the scene's groups.
                if let crate::camera_light::LightEdit::LinkGroup(Some(g)) = &edit
                    && self.scene.group(*g).is_none()
                {
                    return Err("Choose one of the scene's groups".into());
                }
                // LP-MS-01: a prototype is a mesh item.
                if let crate::camera_light::LightEdit::Prototype(Some(p)) = &edit
                    && !self.scene.items.iter().any(|i| i.id == *p && i.is_mesh())
                {
                    return Err("Choose a mesh item as the prototype".into());
                }
                // LP-51: the other selected lights follow; all or
                // nothing.
                let mut targets = vec![item];
                let selected = self.scene.selected_items();
                if selected.contains(&item) {
                    targets.extend(selected);
                }
                let mut next = Vec::new();
                for (index, target) in self.scene.items.iter().enumerate() {
                    if let Some(light) = target
                        .light
                        .as_ref()
                        .filter(|_| targets.contains(&target.id))
                    {
                        let mut light = light.clone();
                        light.apply(edit.clone())?;
                        next.push((index, light));
                    }
                }
                for (index, light) in next {
                    self.scene.items[index].light = Some(light);
                }
                label
            }
            cmd => self.item_command_groups(cmd)?,
        })
    }

    /// Groups, photometry, shared item settings and camera views.
    /// Returns the undo step's label.
    fn item_command_groups(&mut self, cmd: Command) -> Result<&'static str> {
        Ok(match cmd {
            Command::NewGroup { name, members } => {
                let next = self.scene.next_id.max(self.next_item_id);
                self.scene.next_id = next;
                self.scene.new_group(name.as_deref(), &members)?;
                self.next_item_id = self.scene.next_id;
                "New Group"
            }
            Command::RenameGroup { group, name } => {
                self.scene.rename_group(group, &name)?;
                "Rename Group"
            }
            Command::DeleteGroup(group) => {
                self.scene.delete_group(group)?;
                "Delete Group"
            }
            Command::AddToGroup { group, items } => {
                self.scene.add_to_group(group, &items)?;
                "Add to Group"
            }
            Command::RemoveFromGroup { group, items } => {
                self.scene.remove_from_group(group, &items)?;
                "Remove from Group"
            }
            Command::LoadPhotometry { item, path } => {
                let file = crate::photometry::Photometry::load(std::path::Path::new(&path))?;
                crate::photometry::note_load(&path);
                let target = self
                    .scene
                    .item_mut(item)
                    .and_then(|i| i.light.as_mut())
                    .filter(|l| l.kind == crate::camera_light::LightKind::Photometric)
                    .ok_or("Select a photometric light")?;
                target.apply(crate::camera_light::LightEdit::Photometry {
                    path,
                    intensity: file.radiant_intensity(),
                    width: file.width,
                    height: file.length,
                })?;
                "Photometry File"
            }
            Command::EditItemCommon { items, edit } => {
                self.scene.apply_item_common(&items, &edit)?;
                edit.label()
            }
            Command::SetRenderCamera(item) => {
                self.scene.set_render_camera(item)?;
                "Render Camera"
            }
            Command::CameraView {
                item,
                transform,
                target_distance,
                focus_distance,
            } => {
                let target = self
                    .scene
                    .items
                    .iter_mut()
                    .find(|i| i.id == item && (i.camera.is_some() || i.light.is_some()))
                    .ok_or("Select a camera or light")?;
                if target.is_locked() {
                    return Err(format!("{} is locked (Assembly > Lock)", target.name));
                }
                // Check the Target Distance before moving anything, so
                // an error leaves the item where it was.
                let camera = match target.camera.clone() {
                    Some(mut c) => {
                        c.apply(crate::camera_light::CameraEdit::TargetDistance(
                            target_distance,
                        ))?;
                        if let Some(focus) = focus_distance {
                            c.apply(crate::camera_light::CameraEdit::FocusDistance(focus))?;
                        }
                        Some(c)
                    }
                    None => None,
                };
                target.transform = transform;
                match camera {
                    Some(c) => {
                        target.camera = Some(c);
                        "Camera View"
                    }
                    None => "Light View",
                }
            }
            cmd => self.item_command_delete_or_duplicate(cmd)?,
        })
    }

    /// Delete, instance and duplicate.
    /// Returns the undo step's label.
    fn item_command_delete_or_duplicate(&mut self, cmd: Command) -> Result<&'static str> {
        Ok(match cmd {
            Command::DeleteItem => {
                let id = self
                    .scene
                    .selection
                    .item
                    .ok_or("Select an item to delete")?;
                let locators = self.scene.environment_locators(&[id]);
                if self.scene.any_has_children(&[id]) {
                    // Scripts' default (provisional, GL-Q6).
                    self.scene.delete_items(&[id], Default::default())?;
                } else {
                    self.scene.items.retain(|i| i.id != id);
                    // MSF-23: ops and falloff groups drop links to it.
                    self.scene.drop_falloff_links();
                    self.scene.select_item(None);
                }
                self.scene.drop_environment_locators(&locators);
                "Delete Mesh"
            }
            Command::DeleteItems(children) => {
                let ids = self.scene.selected_items();
                let locators = self.scene.environment_locators(&ids);
                let unplaced = self.scene.delete_items(&ids, children)?;
                self.command_note = crate::item_delete::unplaced_note(&unplaced);
                self.scene.drop_environment_locators(&locators);
                "Delete Item"
            }
            Command::InstanceItems | Command::InstanceItemsAlone => {
                let children = matches!(cmd, Command::InstanceItems);
                crate::duplicate_items::instance_selected(
                    &mut self.scene,
                    self.next_item_id,
                    children,
                )?;
                self.next_item_id = self.scene.next_id;
                "Instance"
            }
            Command::DuplicateHierarchy => {
                self.duplicate_hierarchy()?;
                "Duplicate Hierarchy"
            }
            Command::DuplicateForDrag(mode) => {
                let made = crate::transform_duplicate::duplicate_for_drag(
                    &mut self.scene,
                    self.next_item_id,
                    mode,
                )?;
                self.next_item_id = self.scene.next_id;
                if made.len() == 1 {
                    "Duplicate Item"
                } else {
                    "Duplicate Items"
                }
            }
            // #447: every selected item, as Duplicate Hierarchy and
            // Instance do.
            Command::DuplicateItem => self.duplicate_selected_items()?,
            cmd => self.item_command_hierarchy(cmd)?,
        })
    }

    /// Inserted items, branches and item transforms.
    /// Returns the undo step's label.
    fn item_command_hierarchy(&mut self, cmd: Command) -> Result<&'static str> {
        Ok(match cmd {
            Command::InsertItems {
                mut items,
                parent,
                images,
            } => {
                let next = self.scene.next_id.max(self.next_item_id);
                if items.is_empty() {
                    return Err("Nothing to insert".into());
                }
                if next >= u64::MAX - items.len() as u64
                    || self.scene.items.len() + items.len() > crate::MAX_SCENE_ITEMS
                {
                    return Err("Scene item/identity budget exhausted".into());
                }
                if parent.is_some_and(|p| self.scene.items.iter().all(|i| i.id != p)) {
                    return Err("Choose an existing parent item".into());
                }
                // Backdrops keep their pictures: the same file is the
                // same entry here.
                let mut scene = self.scene.clone();
                for item in &mut items {
                    let Some(b) = item.backdrop.as_mut() else {
                        continue;
                    };
                    b.image = match b.image.and_then(|i| images.iter().find(|s| s.id == i)) {
                        Some(source) => Some(scene.adopt_image(source)?),
                        None => None,
                    };
                }
                self.scene.images = scene.images;
                let ids: std::collections::BTreeMap<u64, u64> = items
                    .iter()
                    .enumerate()
                    .map(|(k, item)| (item.id, next + k as u64))
                    .collect();
                let root = ids[&items[0].id];
                for item in items {
                    let mut copy = item.clone();
                    copy.id = ids[&item.id];
                    copy.parent = item.parent.and_then(|p| ids.get(&p).copied());
                    copy.instance_of = item.instance_of.and_then(|p| ids.get(&p).copied());
                    let base = item.name.clone();
                    if self.scene.items.iter().any(|i| i.name == base) {
                        copy.name = (2..)
                            .map(|n| format!("{base} ({n})"))
                            .find(|name| self.scene.items.iter().all(|i| &i.name != name))
                            .unwrap_or(base);
                    }
                    copy.source_id = None;
                    copy.source_display_name = None;
                    self.scene.items.push(copy);
                }
                // A moved item stays its USD prim; a copy next to an
                // item already standing for that prim doesn't.
                self.scene.drop_repeated_usd_origins();
                self.scene.next_id = next + ids.len() as u64;
                self.next_item_id = self.scene.next_id;
                if parent.is_some() {
                    // Keep the world position; under a parent
                    // with no inverse the transform is kept instead.
                    if self.scene.set_parent(root, parent, true).is_err() {
                        self.scene.set_parent(root, parent, false)?;
                    }
                }
                self.scene.select_item(Some(root));
                "Insert Items"
            }
            Command::RemoveBranch(id) => {
                let branch = self.scene.branch(id)?;
                let gone: std::collections::BTreeSet<u64> = branch.iter().map(|i| i.id).collect();
                self.scene.items.retain(|i| !gone.contains(&i.id));
                if self.scene.selection.item.is_some_and(|i| gone.contains(&i)) {
                    self.scene.select_item(None);
                }
                "Move Items Out"
            }
            Command::ItemTransform { item, transform } => {
                self.scene.refuse_locked(&[item])?;
                let target = self.scene.item_mut(item).ok_or("Select an item")?;
                // IT-PHY-01: a new rotation order keeps the Euler
                // values, so the item's orientation changes.
                target.transform = transform;
                // Planar spec: a Texture Locator's Size stops at 1 mm.
                if target.texture_locator().is_some() {
                    target.transform.scale =
                        crate::texture_locator::clamp_size(target.transform.scale);
                }
                "Item Transform"
            }
            cmd => self.item_command_tree(cmd)?,
        })
    }

    /// Rename, parenting, moves, drops, elements and visibility.
    /// Returns the undo step's label.
    fn item_command_tree(&mut self, cmd: Command) -> Result<&'static str> {
        Ok(match cmd {
            Command::Rename(name) => {
                if name.trim().is_empty() || name.len() > 1024 {
                    return Err("Name must contain 1–1024 bytes".into());
                }
                let item = self.scene.active_mut().ok_or("Select an item")?;
                let (id, old) = (item.id, item.name.clone());
                item.name = name.trim().to_owned();
                // SK-23: a joint's weight maps follow its name.
                crate::skin_weights::follow_rename(&mut self.scene, id, &old);
                "Rename Mesh"
            }
            Command::SetParent {
                item,
                parent,
                keep_position,
            } => {
                // LCK-05: a locked item keeps its links.
                self.scene.refuse_locked(&[item])?;
                self.scene.set_parent(item, parent, keep_position)?;
                if parent.is_some() {
                    "Parent"
                } else {
                    "Unparent"
                }
            }
            Command::SetParents {
                items,
                parent,
                keep_position,
            } => {
                self.scene.set_parents(&items, parent, keep_position)?;
                if parent.is_some() {
                    "Parent"
                } else {
                    "Unparent"
                }
            }
            Command::RenameItems { items, name } => {
                self.scene.rename_items(&items, &name)?;
                "Rename Items"
            }
            Command::ParentToGroupLocator => {
                // LCK-05: a locked item keeps its links.
                self.scene.refuse_locked(&self.scene.selected_items())?;
                let next = self.scene.next_id.max(self.next_item_id);
                self.scene.next_id = next;
                self.scene.parent_to_group_locator()?;
                self.next_item_id = self.scene.next_id;
                crate::locator::PARENT_TO_GROUP_LOCATOR
            }
            Command::MoveItems {
                items,
                parent,
                before,
            } => {
                if self.scene.move_items(&items, parent, before)? {
                    if parent.is_some() {
                        "Parent"
                    } else {
                        "Unparent"
                    }
                } else {
                    "Reorder"
                }
            }
            Command::EditCenterPivot(edit) => {
                edit.apply(&mut self.scene)?;
                edit.label()
            }
            Command::DropAction {
                action,
                sources,
                destination,
                ray,
            } => {
                crate::scene_items::center_pivot_edit::drop_action(
                    &mut self.scene,
                    action,
                    &sources,
                    destination,
                    ray,
                )?;
                action.label()
            }
            Command::EditElements { kind, op } => {
                self.scene.edit_elements(kind, op)?;
                kind.label(op)
            }
            Command::Visibility(id) => {
                // LCK-05: a locked item's eye is refused.
                self.scene.refuse_locked(&[id])?;
                let i = self.scene.item_mut(id).ok_or("Missing item")?;
                i.visible = !i.visible;
                // A plain toggle hides only the item (GV-03).
                i.hides_children = false;
                "Mesh Visibility"
            }
            Command::SetItemsVisible {
                items,
                visible,
                hides_children,
            } => {
                let free: Vec<u64> = items
                    .iter()
                    .copied()
                    .filter(|id| self.scene.refuse_locked(&[*id]).is_ok())
                    .collect();
                if free.is_empty() {
                    self.scene.refuse_locked(&items)?;
                    return Err("No items to show or hide".into());
                }
                for item in &mut self.scene.items {
                    if free.contains(&item.id) {
                        item.visible = visible;
                        item.hides_children = !visible && hides_children;
                    }
                }
                "Mesh Visibility"
            }
            Command::VisibilityWithChildren(id) => {
                self.scene.refuse_locked(&[id])?;
                let i = self.scene.item_mut(id).ok_or("Missing item")?;
                i.visible = !i.visible;
                let visible = i.visible;
                let mut family = vec![id];
                let mut at = 0;
                while let Some(&parent) = family.get(at) {
                    at += 1;
                    for child in self.scene.items.iter().filter(|i| i.parent == Some(parent)) {
                        family.push(child.id);
                    }
                }
                for item in &mut self.scene.items {
                    if family.contains(&item.id) {
                        item.visible = visible;
                        item.hides_children = false;
                    }
                }
                "Mesh Visibility"
            }
            cmd => self.item_command_script(cmd)?,
        })
    }
}
