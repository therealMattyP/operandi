//! The other side: this program running as one kit's own process.
use crate::Result;
use crate::catalog::catalog;
use operandi_core::kits::kit_manifest::MeshOpField;
use operandi_core::kits::kit_meshop_bulk::{Effect, WorkerMeshOp};
use operandi_core::kits::kit_tool_decl::ToolDecl;
use operandi_core::kits::kit_worker_package::{EntryPoint, WorkerPackage};
use operandi_kit_worker::api::fixture::{EvaluationKind, Reply, Request, Target};
use operandi_kit_worker::native::{Field, NativeKit, ValueKind};
use operandi_kit_worker::{Loaded, Outbox, WORKER_ARG, echo, serve_kit};
use std::io;
use std::path::{Path, PathBuf};

/// Serves a kit and ends the program, when `args` ask for that. Every program
/// that polls [`crate::Workers`] calls this first thing: it is its kits' program.
pub fn run_child_if_requested(args: &[String]) {
    if args.first().map(String::as_str) != Some(WORKER_ARG) {
        return;
    }
    let result = serve_kit(io::stdin().lock(), io::stdout(), |outbox| {
        let folder = std::env::args_os()
            .nth(2)
            .ok_or("Worker needs its staged kit folder")?;
        initialize(&PathBuf::from(folder), outbox)
    });
    std::process::exit(i32::from(result.is_err()));
}

fn tool_function(tool: &ToolDecl) -> (EvaluationKind, &str) {
    match &tool.events {
        Some(events) => (EvaluationKind::ToolEvent, events),
        None => (EvaluationKind::Mesh, &tool.evaluate),
    }
}

fn initialize(stage: &Path, outbox: &Outbox) -> Result<Loaded> {
    let root = stage.join("kit");
    let package = WorkerPackage::read(&root)?;
    let catalog = catalog(&package)?;
    let evaluations: Vec<_> = package
        .contract()
        .meshops
        .iter()
        .map(|op| (evaluation_of(op), op.callback()))
        .chain(package.contract().tools.iter().map(tool_function))
        .chain(
            package
                .contract()
                .falloffs
                .iter()
                .map(|falloff| (EvaluationKind::Falloff, falloff.weights.as_str())),
        )
        .chain(
            package
                .contract()
                .selection_ops
                .iter()
                .map(|op| (EvaluationKind::Selection, op.callback.as_str())),
        )
        .chain(
            package
                .drivers()
                .iter()
                .map(|driver| (EvaluationKind::ChannelDriver, driver.callback.as_str())),
        )
        .chain(
            package
                .items()
                .iter()
                .filter_map(|item| Some((EvaluationKind::ItemDraw, item.draw.as_deref()?))),
        )
        .collect();
    let commands: Vec<_> = package
        .manifest
        .commands
        .iter()
        .filter_map(|command| command.callback.as_deref())
        .collect();
    match &package.entry {
        EntryPoint::None => Err("This kit has no worker".into()),
        EntryPoint::Echo => Ok(callbacks_only(|request, packet| {
            echo(request).map(|reply| (reply, packet))
        })),
        EntryPoint::Python { path, tag } => {
            let source = package.bytes(path).ok_or("Missing Python entry")?;
            let binding = operandi_python::kit_worker::Binding {
                id: &package.manifest.kit.id,
                name: &package.manifest.kit.name,
                root: &root,
                dependencies: &stage.join("deps"),
                path,
                tag,
                source,
                catalog: &catalog,
                evaluations: &evaluations,
                commands: &commands,
                wheels: &package.dependencies().collect::<Vec<_>>(),
            };
            operandi_python::kit_worker::load(binding, outbox)
        }
        EntryPoint::Native { path } => {
            // SAFETY: this child loads the reviewed local kit with the published API 4 ABI.
            let mut library = unsafe { NativeKit::open(&root.join(path), catalog) }?;
            let named = |kind| {
                let of_kind = evaluations.iter().filter(move |(k, _)| *k == kind);
                of_kind.map(|(_, name)| *name)
            };
            library.position_callbacks(named(EvaluationKind::MeshPositions))?;
            library.mesh_callbacks(mesh_evaluators(&package))?;
            Ok(callbacks_only(move |request, packet| {
                match &request.target {
                    Target::Evaluate {
                        kind: EvaluationKind::MeshPositions,
                        ..
                    } => library.mesh_positions(request, packet),
                    Target::Evaluate {
                        kind: EvaluationKind::Mesh,
                        ..
                    } => library.mesh_evaluate(request, packet),
                    Target::Evaluate { .. } => Err("A compiled kit has no such callback".into()),
                    _ => echo(request).map(|reply| (reply, packet)),
                }
            }))
        }
    }
}

/// The functions of a compiled kit that take and give whole meshes, each
/// with the values its table declares: steps with `effect = "mesh"` and
/// tools. A tool that is also a step is one function.
fn mesh_evaluators(package: &WorkerPackage) -> Vec<(String, Vec<Field>)> {
    let contract = package.contract();
    let fields = |fields: &mut dyn Iterator<Item = &MeshOpField>| {
        fields
            .map(|field| Field {
                key: field.key.clone(),
                kind: value_kind(&field.kind),
            })
            .collect()
    };
    let steps = contract
        .meshops
        .iter()
        .filter(|op| op.effect() == Effect::Mesh)
        .map(|op| (op.callback().to_owned(), fields(&mut op.fields().iter())));
    let tools = contract.tools.iter().map(|tool| {
        let own = &mut tool.fields.iter().map(|field| &field.field);
        (tool.evaluate.clone(), fields(own))
    });
    let mut evaluators: Vec<_> = tools.chain(steps).collect();
    evaluators.sort_by(|a, b| a.0.cmp(&b.0));
    evaluators.dedup_by(|a, b| a.0 == b.0);
    evaluators
}

/// How a field of this kind crosses to C (operandi_kit_v4.h, OpNamedValue).
fn value_kind(kind: &str) -> ValueKind {
    match kind {
        "count" | "choice" => ValueKind::Integer,
        "check" => ValueKind::Bool,
        "text" => ValueKind::Text,
        "item" => ValueKind::Item,
        "items" => ValueKind::Items,
        _ => ValueKind::Number,
    }
}

fn evaluation_of(op: &WorkerMeshOp) -> EvaluationKind {
    match op.effect() {
        Effect::Positions => EvaluationKind::MeshPositions,
        Effect::Mesh => EvaluationKind::Mesh,
    }
}

/// A kit whose program only answers callbacks.
fn callbacks_only(
    callback: impl FnMut(Request, Vec<u8>) -> Result<(Reply, Vec<u8>)> + 'static,
) -> Loaded {
    Loaded {
        callback: Box::new(callback),
        jobs: None,
        start: false,
        stop: false,
    }
}
