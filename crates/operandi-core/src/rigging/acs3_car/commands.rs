//! The Car's path mesh commands and axle properties (UIC-224/225).
use crate::character_rig::{CharacterRig, Part, Side, add_locator, world_pos};
use crate::character_rig_commands::{id_arg, setup_step, text};
use crate::locator::LocatorKind;
use crate::rigging::acs3_modules::ModuleInstance;
use crate::rigging::acs3_preset_car::{self as preset, FRONT_AXLE};
use crate::{Command, Editor, Mode, Result, Scene};
use glam::DVec3;
use serde_json::{Map, Value};

use super::{PATH, PATH_CAR_WHEELS, dimensions, is_car, path::Path, path_mesh};

type Args = Map<String, Value>;

pub(crate) fn run(editor: &mut Editor, command: &str, args: &Args) -> Result<Option<Command>> {
    let rig = car_rig(&editor.scene, args)?.clone();
    match command {
        "operandi.acs.carSetPathFromMesh" => set_path(editor, &rig, args)?,
        "operandi.acs.carSelectPathMesh" => {
            let mesh = target_mesh(&editor.scene, &rig)?;
            editor.scene.selection.mode = Mode::Item;
            if !editor.scene.selected_items().contains(&mesh) {
                editor.scene.toggle_item(mesh);
            }
        }
        "operandi.acs.carRearAxles" => {
            let current = rig
                .modules_of_kind(PATH_CAR_WHEELS)
                .into_iter()
                .filter(|m| m.name != FRONT_AXLE)
                .count();
            let count = match text(args, "count") {
                Some("more") => current.saturating_add(1),
                Some("fewer") => current.saturating_sub(1),
                _ => usize::try_from(id_arg(args, "count")?.ok_or("Give the rear axle count")?)
                    .map_err(|_| "Rear axle count is too large")?,
            };
            edit_axles(editor, &rig, count, None)?;
        }
        "operandi.acs.carFrontAxle" => {
            let count = rig
                .modules_of_kind(PATH_CAR_WHEELS)
                .into_iter()
                .filter(|m| m.name != FRONT_AXLE)
                .count();
            let current = rig.module_instances().iter().any(|m| m.name == FRONT_AXLE);
            let enabled = match text(args, "enabled") {
                Some("toggle") => !current,
                _ => crate::character_rig_commands::flag(args, "enabled")?.ok_or("Give enabled")?,
            };
            edit_axles(editor, &rig, count, Some(enabled))?;
        }
        _ => return Err(format!("Unknown Car command {command}")),
    }
    Ok(None)
}

fn car_rig<'a>(scene: &'a Scene, args: &Args) -> Result<&'a CharacterRig> {
    let cars = || scene.character_rigs().iter().filter(|rig| is_car(rig));
    let rig = if let Some(root) = id_arg(args, "rig")? {
        cars().find(|rig| rig.root == root)
    } else {
        scene
            .selected_items()
            .into_iter()
            .find_map(|item| {
                cars().find(|rig| rig.owns(item) || target_mesh(scene, rig) == Ok(item))
            })
            .or_else(|| cars().next_back())
    };
    rig.ok_or_else(|| "Select a Car rig first".into())
}

fn target_mesh(scene: &Scene, rig: &CharacterRig) -> Result<u64> {
    rig.joint(PATH)
        .and_then(|joint| path_mesh(scene, joint))
        .ok_or_else(|| "Build Skeleton makes the Car's path mesh".into())
}

fn set_path(editor: &mut Editor, rig: &CharacterRig, args: &Args) -> Result<()> {
    let target = target_mesh(&editor.scene, rig)?;
    let source = id_arg(args, "mesh")?
        .or_else(|| {
            editor.scene.picked_items().into_iter().find(|&id| {
                id != target && editor.scene.item(id).is_some_and(|item| item.is_mesh())
            })
        })
        .ok_or("Select a mesh containing a curve")?;
    if target == source {
        return Err("Choose a source other than the Car's path mesh".into());
    }
    editor.anim_step("Set Path From Mesh", |editor| {
        let scene = &mut editor.scene;
        let item = scene
            .item(source)
            .filter(|item| item.is_mesh())
            .ok_or("Choose a mesh containing a curve")?;
        let mut mesh = (*item.mesh.open()).clone();
        let to_world = crate::rig_commands::evaluated_world(scene, source);
        if Path::of(&mesh, to_world).is_none() {
            return Err("The selected mesh needs a curve with a positive length".into());
        }
        let to_local = scene.world_to_local(target)? * to_world;
        for point in &mut mesh.vertices {
            *point = to_local.transform_point3(*point);
        }
        let target = scene
            .item_mut(target)
            .ok_or("The Car's path mesh is missing")?;
        let changed = *target.mesh.open() != mesh;
        if changed {
            target.mesh = mesh.into();
        }
        Ok(changed)
    })
}

fn edit_axles(
    editor: &mut Editor,
    rig: &CharacterRig,
    count: usize,
    front: Option<bool>,
) -> Result<()> {
    let before = rig.module_instances();
    let front = front.unwrap_or_else(|| before.iter().any(|m| m.name == FRONT_AXLE));
    let axles = before.iter().filter(|m| m.kind == PATH_CAR_WHEELS).count();
    let added = count
        .saturating_add(usize::from(front))
        .saturating_sub(axles);
    // Each axle needs a guide and, when built, two wheel binds.
    let items_per_axle = if rig.joints.is_empty() { 1 } else { 3 };
    let available = crate::MAX_SCENE_ITEMS.saturating_sub(editor.scene.items.len());
    if added > available / items_per_axle {
        return Err("The Car axles would exceed the scene item budget".into());
    }
    let mut modules: Vec<_> = before
        .iter()
        .filter(|m| m.kind != PATH_CAR_WHEELS)
        .cloned()
        .collect();
    let names = front
        .then(|| FRONT_AXLE.to_owned())
        .into_iter()
        .chain((1..=count).map(preset::rear_name));
    for name in names {
        modules.push(
            before
                .iter()
                .find(|m| m.name == name)
                .cloned()
                .unwrap_or_else(|| preset::axle(&name)),
        );
    }
    if before == modules {
        return Ok(());
    }
    setup_step(editor, rig.root, "Car Axles", |editor| {
        let scene = &mut editor.scene;
        update_guides(scene, rig, &modules)?;
        let current = scene.character_rig_mut(rig.root).expect("checked");
        current.modules = Some(modules);
        if !rig.joints.is_empty() {
            crate::character_rig::build_skeleton(scene, rig.root)?;
        }
        Ok(true)
    })
}

fn update_guides(scene: &mut Scene, rig: &CharacterRig, modules: &[ModuleInstance]) -> Result<()> {
    let world = scene.world_matrix(rig.root)?;
    let inverse = scene.world_to_local(rig.root)?;
    let [width, height, front, rear] = dimensions(scene, rig);
    let keep = |role: &str| {
        !role.ends_with(".R.wheel")
            || modules
                .iter()
                .any(|m| role == preset::wheel_role(&m.name, Side::Right))
    };
    let stale: Vec<_> = rig
        .guides
        .iter()
        .filter(|g| !keep(&g.role))
        .map(|g| g.item)
        .collect();
    if !stale.is_empty() {
        scene.delete_items(&stale, crate::item_delete::ChildrenOnDelete::MoveToRoot)?;
    }
    let mut guides: Vec<_> = rig
        .guides
        .iter()
        .filter(|g| keep(&g.role))
        .cloned()
        .collect();
    let mut previous_rear: Option<DVec3> = None;
    for axle in modules.iter().filter(|m| m.kind == PATH_CAR_WHEELS) {
        let role = preset::wheel_role(&axle.name, Side::Right);
        let is_front = axle.name == FRONT_AXLE;
        let id = match rig.guide(&role).filter(|&id| scene.item(id).is_some()) {
            Some(id) => id,
            None => {
                let mut position = preset::axle_position(width, height, front + rear, is_front);
                if !is_front && let Some(previous) = previous_rear {
                    position = previous - DVec3::Z * (preset::SPACING_RADII * previous.y.abs());
                }
                let id = add_locator(
                    scene,
                    LocatorKind::Guide,
                    &rig.guide_name(&role),
                    Some(rig.guides_group),
                    world.transform_point3(position),
                )?;
                guides.retain(|g| g.role != role);
                guides.push(Part { role, item: id });
                id
            }
        };
        if !is_front {
            previous_rear = Some(inverse.transform_point3(world_pos(scene, id)));
        }
    }
    scene.character_rig_mut(rig.root).expect("checked").guides = guides;
    Ok(())
}
