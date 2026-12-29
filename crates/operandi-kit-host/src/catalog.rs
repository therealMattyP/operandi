//! What this build offers a kit's program, and what the kit asks of it.
use crate::Result;
use operandi_core::kits::kit_driver_package::CAPABILITY as DRIVER_CAPABILITY;
use operandi_core::kits::kit_meshop_bulk::{Effect, WorkerMeshOp};
use operandi_core::kits::kit_worker_package::{
    ECHO_CAPABILITY, EntryPoint, ITEM_DRAW_CAPABILITY, Interaction, MESH_CAPABILITY, WorkerPackage,
};
use operandi_kit_worker::api::capability::{Capability, Catalog};

pub(crate) fn catalog(package: &WorkerPackage) -> Result<Catalog> {
    let mut offered = Catalog::new();
    let mut offer = |name: &str| {
        offered.insert(
            name.parse().expect("built-in capability"),
            Capability::default(),
        );
    };
    offer(ECHO_CAPABILITY);
    if !matches!(package.entry, EntryPoint::None | EntryPoint::Echo) {
        offer("mesh.positions@1");
        offer(MESH_CAPABILITY);
    }
    if matches!(package.entry, EntryPoint::Python { .. }) {
        for name in [
            "tool.input@1",
            "ui.widget@1",
            "scene.events@1",
            "scene.channels.edit@1",
            DRIVER_CAPABILITY,
            ITEM_DRAW_CAPABILITY,
        ] {
            offer(name);
        }
    }
    let catalog = package.negotiate(&offered)?;
    let effects = || package.contract().meshops.iter().map(WorkerMeshOp::effect);
    if effects().any(|e| e == Effect::Positions) && !has(&catalog, "mesh.positions") {
        return Err("Mesh Stack contributions need mesh.positions@1".into());
    }
    // The table says it all; only a kit with no program of its own is refused.
    let no_program = matches!(package.entry, EntryPoint::None | EntryPoint::Echo);
    if effects().any(|e| e == Effect::Mesh) && no_program {
        return Err("Mesh operations with effect = \"mesh\" need a Python entry".into());
    }
    if !package.drivers().is_empty() && !has(&catalog, "scene.channels.driver") {
        return Err(format!(
            "Channel driver declarations need {DRIVER_CAPABILITY}"
        ));
    }
    if package.items().iter().any(|item| item.draw.is_some()) && !has(&catalog, "item.draw") {
        return Err(format!("Item drawings need {ITEM_DRAW_CAPABILITY}"));
    }
    Ok(catalog)
}

pub(crate) fn has(catalog: &Catalog, name: &str) -> bool {
    operandi_kit_worker::api::capability::query(catalog, name, 1).is_some()
}

/// What a kit's program may do, for the review before it is turned on.
pub fn interaction_review(package: &WorkerPackage) -> Result<Vec<String>> {
    let catalog = catalog(package)?;
    let declared = &package.interaction;
    check_interaction(declared, &catalog)?;
    let mut details = Vec::new();
    if let Some(tool) = &declared.tool {
        details.push(format!("Viewport tool: {tool}"));
    }
    if let Some(widget) = &declared.widget {
        details.push(format!("Panel and layout view: {widget}"));
    }
    if declared.events {
        details.push("Receives document events while enabled.".into());
    }
    if has(&catalog, "scene.channels.edit") {
        details.push("Can propose built-in item channel edits through its callbacks.".into());
    }
    for driver in package.drivers() {
        details.push(format!("Channel driver: {}", driver.label));
    }
    for op in &package.contract().meshops {
        let returns = match op.effect() {
            Effect::Positions => "position",
            Effect::Mesh => "whole mesh",
        };
        details.push(format!("Mesh Stack {returns} callback: {}", op.callback()));
    }
    for tool in &package.contract().tools {
        details.push(format!("Modeling tool: {}", tool.label));
    }
    for op in &package.contract().selection_ops {
        details.push(format!("Mesh Stack selection step: {}", op.label));
    }
    for item in package.items() {
        details.push(match &item.draw {
            Some(callback) => format!("Item kind: {} (draws itself: {callback})", item.label),
            None => format!("Item kind: {}", item.label),
        });
    }
    Ok(details)
}

pub(crate) fn check_interaction(interaction: &Interaction, catalog: &Catalog) -> Result<()> {
    for (declared, name) in [
        (interaction.tool.is_some(), "tool.input"),
        (interaction.widget.is_some(), "ui.widget"),
        (interaction.events, "scene.events"),
    ] {
        if declared && !has(catalog, name) {
            return Err(format!("Kit interaction needs the {name}@1 capability"));
        }
    }
    Ok(())
}
