//! API 4 kits in the app: turning them on and off, their tools and widgets.
//! Their processes are `operandi-kit-host`'s.

mod approval;
#[cfg(test)]
mod jobs_tests;
mod live_tools;
mod surfaces;
mod tool;

use crate::viewport::kit_event_tool::EventPointer;
use crate::{Operandi, Result, command};
use eframe::egui;
use operandi_core::kit_falloff_weights::WeightsInBackground;
use operandi_core::kit_tool_background::Background;
use operandi_core::kits::kit_folder::KitState;
use operandi_core::kits::kit_manifest::check_id;
use operandi_core::kits::kit_worker_package::{WorkerPackage, is_worker_folder};
use operandi_kit_worker::api::identity::Document;
use std::collections::BTreeMap;
pub(super) use surfaces::widget_surfaces;

/// What running kits have in the window.
#[derive(Default)]
pub(crate) struct Adapters {
    /// The kit and files the Kit Manager's review is turning on.
    reviewed: Option<(String, String)>,
    surfaces: BTreeMap<String, surfaces::Attached>,
    tool: Option<tool::LiveTool>,
    document: Option<Document>,
    /// The previews the kits' `[[tool]]` tools still work on.
    previews: Background,
    /// The weights the kits' falloffs still work out.
    weights: WeightsInBackground,
    /// The pointer, for the event tool that is on.
    pub(crate) event_pointer: EventPointer,
}

impl Adapters {
    pub(crate) fn has_widget(&self, id: &str) -> bool {
        self.surfaces.get(id).is_some_and(|surface| surface.widget)
    }
}

impl Operandi {
    /// A contribution becomes live only after the installed worker has passed its probe.
    pub(crate) fn kit_worker_frame(&mut self, ctx: &egui::Context) {
        let polled = self.kit_pythons.workers.poll();
        if let Some(wait) = polled.again {
            ctx.request_repaint_after(wait);
        }
        if polled.kits_changed {
            let problems = self.reload_kits();
            if !problems.is_empty() {
                self.status = problems.join("; ");
            }
        }
        if polled.mesh_ops_changed {
            self.editor.mesh_stack.forget_results();
            self.kit_manager.stale();
            ctx.request_repaint();
        }
        let mut attached = std::mem::take(&mut self.kit_pythons.adapters.surfaces);
        let active: Vec<_> = self
            .kit_pythons
            .workers
            .running()
            .map(|kit| {
                (
                    kit.id.to_owned(),
                    kit.generation,
                    kit.interaction.clone(),
                    kit.writes_channels,
                    kit.callbacks,
                )
            })
            .collect();
        let mut changed = false;
        if !active.is_empty()
            && self.editor.kit_callback_basis().document == Document(0)
            && let Err(problem) = self.editor.synchronize_identities()
        {
            self.status = problem;
        }
        let basis = self.editor.kit_callback_basis();
        let document = basis.document;
        let host = self.kit_pythons.workers.driver_host(basis);
        self.editor.eval.set_driver_host(document, host);
        let document_changed = self
            .kit_pythons
            .adapters
            .document
            .replace(document)
            .is_some_and(|previous| previous != document);
        if document_changed {
            self.cancel_kit_view_tool();
        }
        let retired: Vec<_> = attached
            .iter()
            .filter(|(id, registered)| {
                document_changed
                    || !active.iter().any(|(active_id, generation, ..)| {
                        active_id == *id && *generation == registered.generation
                    })
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in retired {
            if let Some(previous) = attached.remove(&id) {
                changed |= previous.widget;
                previous.detach(self, &id);
            }
        }
        for (id, generation, interaction, writes_channels, port) in active {
            if !attached.contains_key(&id) {
                match surfaces::Attached::new(
                    self,
                    &id,
                    &interaction,
                    generation,
                    port,
                    writes_channels,
                ) {
                    Ok(next) => {
                        changed |= next.widget;
                        attached.insert(id.clone(), next);
                    }
                    Err(error) => self.status = error,
                }
            }
        }
        if document_changed && !attached.is_empty() {
            self.editor.kit_scene_loaded();
        }
        for registered in attached.values_mut() {
            if let Err(error) = registered.tick(&mut self.editor) {
                self.status = error;
            }
        }
        self.kit_pythons.adapters.surfaces = attached;
        if changed {
            self.sync_kit_palettes();
            self.kit_manager.stale();
        }
        self.kit_item_draw_frame(ctx);
        self.kit_tool_frame(ctx);
    }

    pub(super) fn enable_reviewed_worker(&mut self, id: String, digest: String) {
        let line = format!("operandi.kit.enable id:{id}");
        self.kit_pythons.adapters.reviewed = Some((id, digest));
        self.execute(&line);
        self.kit_pythons.adapters.reviewed = None;
    }

    /// API 4 grants are tied to the reviewed bytes and kept in `kits.toml`.
    /// The old command implementation retains API 1–3 behaviours.
    pub(super) fn worker_kit_command(&mut self, name: &str, rest: &str) -> Option<Result<String>> {
        if name == "operandi.kit.tool" {
            return Some(self.start_kit_view_tool(rest));
        }
        if name == "operandi.kit.itemDraw" {
            return Some(self.kit_item_draw_query(rest));
        }
        if name == "operandi.kit.itemRedraw" {
            return Some(self.kit_item_redraw(rest));
        }
        if name == "operandi.kit.surfaces" {
            return Some(self.kit_surfaces_command(rest));
        }
        if name == "operandi.kit.reload" {
            self.restart_worker_kits();
            return None;
        }
        if !matches!(
            name,
            "operandi.kit.enable" | "operandi.kit.disable" | "operandi.kit.remove"
        ) {
            return None;
        }
        let tokens = command::tokens(rest).ok()?;
        let args = operandi_core::command_args::bind(name, &tokens, &["id"]).ok()?;
        let id = args[0]?;
        check_id(id).ok()?;
        let paths = self.environment.paths();
        let folder = paths.kits().join(id);
        let known = self.kit_pythons.workers.is_known(id);
        if !known && !is_worker_folder(&folder) {
            return None;
        }
        if name == "operandi.kit.remove" {
            self.kit_pythons.workers.stop(id);
            return None;
        }
        if name == "operandi.kit.disable" {
            self.kit_pythons.workers.stop(id);
            let path = paths.kit_state();
            let mut state = KitState::read(&path);
            if state.approved.remove(id).is_some()
                && let Err(error) = state.write(&path)
            {
                return Some(Err(error));
            }
            self.reload_kits();
            return Some(Ok(format!("Kit {id} worker is off")));
        }
        let grant = self.kit_pythons.adapters.reviewed.take();
        let result = WorkerPackage::read_installed(&folder).and_then(|package| {
            if package.manifest.kit.id != id {
                return Err(format!(
                    "Kit folder must be named {}",
                    package.manifest.kit.id
                ));
            }
            if !grant.is_some_and(|(kit, digest)| kit == id && digest == package.digest) {
                return Err(format!(
                    "Review Kit {id} in Kit Manager and confirm its installed digest"
                ));
            }
            // Remove a legacy grant for the same ID. Legacy code is never started by this grant.
            let path = self.environment.paths().kit_state();
            let mut state = KitState::read(&path);
            state.enabled.remove(id);
            state.known.insert(id.into());
            state.approved.insert(id.into(), package.digest.clone());
            let message = self.kit_pythons.workers.activate(package)?;
            if let Err(error) = state.write(&path) {
                self.kit_pythons.workers.stop(id);
                return Err(error);
            }
            let problems = self.reload_kits();
            Ok(super::kit_commands::with_problems(message, &problems))
        });
        Some(result)
    }

    fn start_kit_view_tool(&mut self, rest: &str) -> Result<String> {
        let tokens = command::tokens(rest)?;
        let args = operandi_core::command_args::bind("operandi.kit.tool", &tokens, &["id"])?;
        let id = args[0].ok_or("Select a kit tool")?;
        let mut running = self.kit_pythons.workers.running();
        let kit = running.find(|kit| kit.id == id).ok_or("Kit is off")?;
        let tool = kit.interaction.tool.as_ref();
        let label = tool.ok_or("Kit has no viewport tool")?.clone();
        let grant = surfaces::grant(kit.generation, kit.writes_channels);
        let port = kit.callbacks;
        drop(running);
        if self
            .kit_pythons
            .adapters
            .tool
            .as_ref()
            .is_some_and(|tool| tool.belongs_to(id))
        {
            self.cancel_kit_view_tool();
            return Ok(format!("{label} dropped"));
        }
        if self.editor.session.has_active_task() {
            return Err("Drop the active tool before opening a kit tool".into());
        }
        self.cancel_kit_view_tool();
        self.editor.synchronize_identities()?;
        self.kit_pythons.adapters.tool =
            Some(tool::LiveTool::new(self, id.to_owned(), port, grant)?);
        Ok(format!("{label}: click or drag on an editable mesh"))
    }

    /// Reload: start every worker again with the files the kit has now, if
    /// they are allowed.
    fn restart_worker_kits(&mut self) {
        let kits = self.environment.paths().kits();
        let state = KitState::read(&self.environment.paths().kit_state());
        self.kit_pythons.workers.restart(&kits, &state);
    }
}
