//! Kit items that draw themselves (Kit API 4, `[[item]]` with `draw`).
//!
//! An item whose kind names a `draw` callback asks its kit's worker for a
//! draw list (lines, rings, points, polylines, labels) and shows it in
//! place of its dashed box. This file keeps the last good list per item
//! and decides when to ask again; `kit_item_draw/view.rs` paints, strokes
//! and picks the lists.
//!
//! The host asks only when an item's **key** changes: its kit's
//! generation, its saved kind version, its values, the items it names as
//! `draw_inputs` (their values, placement relative to it and mesh
//! revisions), a redraw the kit asked for (`operandi.kit.itemRedraw`)
//! and, for kinds with `draw_time`, the scene time. Moving, rotating or parenting the item
//! never asks (item-space marks follow its world matrix on every paint),
//! and neither does selecting it (the host recolours). Requests are
//! queued on the worker without waiting; replies are collected on a later
//! frame, so painting never waits for a kit. While a newer answer is due
//! the item shows the last one that came, even one the scene has moved on
//! from: a drag that changes a value every frame is followed a few frames
//! behind. Until the first answer, and
//! whenever the kit is off, its worker failed or the answer was refused,
//! the item keeps its box, so nothing ever disappears.
//!
//! Drawings are viewport-only: not in ORS, `operandi.scene.snapshot`,
//! renders or exports, the same rule as tool guides.
//!
//! A drawing may hold ray marched surfaces (`sdf` entries, drawn by
//! `graphics/kit_raymarch_gpu.rs`). Their numbers come as the reply's bulk
//! data and count towards the kit's budget, not the item's; a surface may
//! leave its shader text out under an id this file still holds. After a
//! graphics driver reset, the kits whose surfaces were showing are kept
//! from drawing surfaces (`kit-surfaces-off.json`) until the user turns
//! them on again (`operandi.kit.surfaces`).
mod inputs;
mod surfaces;
pub(crate) mod view;

use eframe::egui;
use glam::DVec3;
use operandi_core::Item;
use operandi_core::fxhash::FxHashMap;
use operandi_core::kits::kit_draw_check::{self, DrawError, Profile};
use operandi_core::kits::kit_items::{self, KitItemKind};
use operandi_kit_api::fixture::{EvaluationKind, Reply};
use operandi_kit_api::identity::{KitGeneration, RequestStamp, SnapshotBasis};
use operandi_kit_api::interaction::{DrawPrimitive, Primitive};
use operandi_kit_host::EvaluationPort;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The most bytes one item's list may hold (`kit_draw_check::byte_size`:
/// 64 bytes a primitive plus its polyline points and label text). Sized
/// from the drawing speed probe in `kit_item_draw/tests.rs`: 200
/// primitives are about 13 KB; this leaves room for long polylines
/// (about 40,000 points) without letting one item take the whole kit's
/// share.
pub(crate) const ITEM_BUDGET_BYTES: usize = 1 << 20;
/// The most bytes all of one kit's shown drawings may hold together:
/// 10,000 items of 200 primitives each (the speed probe's scene) fit.
pub(crate) const KIT_BUDGET_BYTES: usize = 192 << 20;
/// Requests one kit may have queued at once. The worker's callback queue
/// holds 32, shared with tools, panels and events.
const MAX_IN_FLIGHT: usize = 8;
/// Answers kept per item: the shown one and the one before, so undoing a
/// value change shows the old drawing again without asking.
const KEPT_ANSWERS: usize = 2;

/// What a drawing is asked again for when it changes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct DrawKey {
    generation: KitGeneration,
    version: u32,
    values: String,
    time: Option<i64>,
    /// The `draw_inputs` items and the items above, as the arguments
    /// give them.
    inputs: String,
    /// Counts the kit's redraw requests for the item.
    redraw: u64,
}

/// One ray marched surface of a drawing, with its shader and numbers
/// taken out of the draw list.
#[derive(Debug)]
pub(crate) struct Surface {
    pub(crate) shader_id: String,
    pub(crate) shader: Arc<str>,
    /// The pipeline cache's key for `shader`.
    pub(crate) key: u64,
    pub(crate) params: Arc<Vec<f32>>,
    /// `[min, max]` in the item's space.
    pub(crate) bounds: [DVec3; 2],
}

/// One item's validated drawing.
#[derive(Debug)]
pub(crate) struct Drawing {
    pub(crate) list: Vec<DrawPrimitive>,
    pub(crate) bytes: usize,
    /// App-wide and never reused: GPU stroke lists key on it.
    pub(crate) id: u64,
    /// Its ray marched surfaces (the list keeps their place, without the
    /// shader text and numbers).
    pub(crate) surfaces: Vec<Surface>,
    /// When it came, and whether it replaced an earlier answer for the
    /// item (a change, which the view may draw coarser for a moment).
    pub(crate) came: std::time::Instant,
    pub(crate) changed: bool,
}

impl Drawing {
    /// Whether the list has a preview mesh (drawn as a mesh, A2).
    pub(crate) fn has_mesh(&self) -> bool {
        self.list
            .iter()
            .any(|draw| matches!(draw.primitive, Primitive::Mesh { .. }))
    }
}

/// The worker side of item drawings, so tests can stand in for a worker.
pub(crate) trait DrawPort {
    fn generation(&self) -> KitGeneration;
    fn submit(
        &self,
        callback: &str,
        basis: SnapshotBasis,
        arguments: Value,
    ) -> Result<RequestStamp, String>;
    fn reply(&self, stamp: RequestStamp) -> Result<Option<Reply>, String>;
    /// The answer with its bulk data (a surface's numbers).
    fn reply_bulk(&self, stamp: RequestStamp) -> Result<Option<(Reply, Vec<u8>)>, String> {
        Ok(self.reply(stamp)?.map(|reply| (reply, Vec::new())))
    }
    fn cancel(&self, stamp: RequestStamp);
}

impl DrawPort for EvaluationPort {
    fn generation(&self) -> KitGeneration {
        EvaluationPort::generation(self)
    }

    fn submit(
        &self,
        callback: &str,
        basis: SnapshotBasis,
        arguments: Value,
    ) -> Result<RequestStamp, String> {
        EvaluationPort::submit(
            self,
            EvaluationKind::ItemDraw,
            callback,
            Some(basis),
            arguments,
            Vec::new(),
        )
    }

    fn reply(&self, stamp: RequestStamp) -> Result<Option<Reply>, String> {
        EvaluationPort::reply(self, stamp)
    }

    fn reply_bulk(&self, stamp: RequestStamp) -> Result<Option<(Reply, Vec<u8>)>, String> {
        EvaluationPort::reply_bulk(self, stamp)
    }

    fn cancel(&self, stamp: RequestStamp) {
        EvaluationPort::cancel(self, stamp);
    }
}

/// The running kits' ports by kit id, this frame.
pub(crate) type Ports<'a> = BTreeMap<String, Box<dyn DrawPort + 'a>>;

/// What one frame's look at the items reads.
pub(crate) struct Frame<'a> {
    pub scene: &'a operandi_core::Scene,
    pub ports: &'a Ports<'a>,
    /// Whether an item is drawn in some open view (hidden items aren't asked).
    pub shown: &'a dyn Fn(&Item) -> bool,
    /// Changes whenever anything a key or `shown` reads may have changed
    /// (the history serial, the time, the views' drawing switches).
    pub revision: u64,
    pub basis: SnapshotBasis,
}

#[derive(Default)]
struct Entry {
    kit: String,
    name: String,
    /// Newest or last wanted first, at most `KEPT_ANSWERS`, always with
    /// the one shown.
    answers: Vec<(DrawKey, Arc<Drawing>)>,
    /// The key the scene wants now.
    wanted: Option<DrawKey>,
    /// The key whose answer is shown: the wanted one's, or the last that
    /// came while that is due. `None` draws the box.
    shown: Option<DrawKey>,
    refused: Option<(DrawKey, String)>,
    pending: Option<(RequestStamp, DrawKey)>,
    /// The last diagnostic given for this item, so it is given once.
    reported: Option<String>,
    /// Redraws the kit asked for (part of the key).
    redraw: u64,
}

/// Every kit item's drawing (`Operandi::kit_pythons.item_draws`).
#[derive(Default)]
pub(crate) struct ItemDraws {
    entries: FxHashMap<u64, Entry>,
    /// The generation of each kit whose worker is running.
    live: BTreeMap<String, KitGeneration>,
    /// What the last full look at the items saw; `None` looks again.
    swept: Option<(u64, Vec<(String, KitGeneration)>)>,
    /// New diagnostics for the status line, taken by the app.
    reports: Vec<String>,
    pub(crate) strokes: view::StrokeCache,
    pub(crate) meshes: view::MeshCache,
    /// Kits kept from drawing surfaces after a driver reset; `None` until
    /// read from its file.
    surfaces_off: Option<std::collections::BTreeSet<String>>,
    /// Shader texts the kits may leave out, by id.
    shaders: surfaces::Shaders,
    /// A test's stand-in worker answers instead of the running ones: keep
    /// its drawings through whole window frames.
    #[cfg(test)]
    stand_in: bool,
}

impl ItemDraws {
    /// Collect answers, then look at the items when something changed and
    /// ask for each drawing whose key changed. True while answers are due.
    pub(crate) fn tick(&mut self, frame: &Frame<'_>) -> bool {
        self.live = frame
            .ports
            .iter()
            .map(|(kit, port)| (kit.clone(), port.generation()))
            .collect();
        let collected = self.collect(frame.ports);
        let sweep = (frame.revision, self.live.clone().into_iter().collect());
        if collected || self.swept.as_ref() != Some(&sweep) {
            self.swept = Some(sweep);
            if !self.sweep(frame) {
                // Over the in-flight limit: look again next frame.
                self.swept = None;
            }
        }
        self.entries.values().any(|entry| entry.pending.is_some())
    }

    /// The drawing `item` shows now, if any: only an answer from its kit's
    /// running generation, so a kit turned off shows the box at once.
    pub(crate) fn drawing(&self, item: u64) -> Option<&Arc<Drawing>> {
        let entry = self.entries.get(&item)?;
        let key = entry.shown.as_ref()?;
        if self.live.get(&entry.kit) != Some(&key.generation) {
            return None;
        }
        entry
            .answers
            .iter()
            .find(|(answer, _)| answer == key)
            .map(|(_, drawing)| drawing)
    }

    /// Items with a drawing now (the GPU keeps only their stroke lists).
    pub(crate) fn drawn(&self) -> impl Iterator<Item = u64> + '_ {
        self.entries
            .keys()
            .copied()
            .filter(|id| self.drawing(*id).is_some())
    }

    /// The drawn items whose drawing has a preview mesh.
    pub(crate) fn meshed(&self) -> impl Iterator<Item = u64> + '_ {
        self.drawn()
            .filter(|id| self.drawing(*id).is_some_and(|d| d.has_mesh()))
    }

    /// Ask `item`'s kit for its drawing again, for a change Operandi can't
    /// see (a distance grid the kit finished). False for an item that
    /// doesn't draw itself.
    pub(crate) fn redraw(&mut self, item: u64) -> bool {
        let Some(entry) = self.entries.get_mut(&item) else {
            return false;
        };
        entry.redraw += 1;
        self.swept = None;
        true
    }

    /// The kits with a ray marched surface showing now.
    pub(crate) fn surfacing_kits(&self) -> std::collections::BTreeSet<String> {
        self.drawn()
            .filter(|id| self.drawing(*id).is_some_and(|d| !d.surfaces.is_empty()))
            .map(|id| self.entries[&id].kit.clone())
            .collect()
    }

    /// Whether the kits kept off after a driver reset are known yet.
    pub(crate) fn surfaces_off_known(&self) -> bool {
        self.surfaces_off.is_some()
    }

    /// Set the kits kept from drawing surfaces, and ask again for the items
    /// a change lets draw.
    pub(crate) fn set_surfaces_off(&mut self, off: std::collections::BTreeSet<String>) {
        if self.surfaces_off.as_ref() == Some(&off) {
            return;
        }
        for entry in self.entries.values_mut() {
            entry.refused = None;
            entry.reported = None;
            if off.contains(&entry.kit) {
                entry
                    .answers
                    .retain(|(_, drawing)| drawing.surfaces.is_empty());
            }
        }
        self.surfaces_off = Some(off);
        self.swept = None;
    }

    /// Diagnostics given since the last call, for the status line.
    pub(crate) fn take_reports(&mut self) -> Vec<String> {
        std::mem::take(&mut self.reports)
    }

    /// Take the answers that came; true when any did.
    fn collect(&mut self, ports: &Ports<'_>) -> bool {
        let mut any = false;
        let ids: Vec<u64> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.pending.is_some())
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            let entry = self.entries.get_mut(&id).expect("listed entry");
            let Some((stamp, key)) = entry.pending.clone() else {
                continue;
            };
            let Some(port) = ports
                .get(&entry.kit)
                .filter(|port| port.generation() == key.generation)
            else {
                entry.pending = None;
                any = true;
                continue;
            };
            let answer = match port.reply_bulk(stamp) {
                Ok(None) => continue,
                Ok(Some((Reply::Drawn { draw, .. }, bulk))) => Ok((draw, bulk)),
                Ok(Some(_)) => Err("the worker gave another kind of reply".to_owned()),
                Err(error) => Err(error),
            };
            entry.pending = None;
            any = true;
            self.accept(id, key, answer);
        }
        any
    }

    /// Validate and keep one answer, or refuse it with one diagnostic.
    fn accept(
        &mut self,
        id: u64,
        key: DrawKey,
        answer: Result<(Vec<DrawPrimitive>, Vec<u8>), String>,
    ) {
        let kit = self.entries[&id].kit.clone();
        let changed = self.entries[&id].shown.is_some();
        let checked = answer.and_then(|(list, bulk)| self.check(&kit, id, list, &bulk, changed));
        let entry = self.entries.get_mut(&id).expect("pending entry");
        let current = entry.wanted.as_ref() == Some(&key);
        match checked {
            Ok(drawing) => {
                entry.answers.retain(|(answer, _)| *answer != key);
                entry.answers.insert(0, (key.clone(), drawing));
                entry.answers.truncate(KEPT_ANSWERS);
                // A late answer is nearer to the scene than the one shown,
                // unless that is the wanted one already (after an undo).
                if current || entry.shown != entry.wanted {
                    entry.shown = Some(key);
                }
                if current {
                    entry.refused = None;
                    entry.reported = None;
                }
            }
            Err(reason) => {
                if current {
                    entry.shown = None;
                }
                entry.refused = Some((key, reason.clone()));
                if entry.reported.as_ref() != Some(&reason) {
                    let line = format!(
                        "Kit {kit}: {} (item {id}) draws its box: {reason}",
                        entry.name
                    );
                    entry.reported = Some(reason);
                    self.reports.push(line);
                }
            }
        }
    }

    /// Resolve and check one answer's list, and make it a drawing.
    fn check(
        &mut self,
        kit: &str,
        id: u64,
        mut list: Vec<DrawPrimitive>,
        bulk: &[u8],
        changed: bool,
    ) -> Result<Arc<Drawing>, String> {
        surfaces::resolve(&mut list, bulk, self.shaders.get(kit))?;
        if self
            .surfaces_off
            .as_ref()
            .is_some_and(|off| off.contains(kit))
            && surfaces::has_surface(&list)
        {
            return Err(surfaces::off_reason(kit));
        }
        kit_draw_check::check(&list, &Profile::item(ITEM_BUDGET_BYTES))
            .map_err(|error| DrawError::reason(error).to_owned())?;
        let bytes = kit_draw_check::byte_size(&list) + kit_draw_check::surface_bytes(&list);
        if self.kit_bytes(kit, id) + bytes > KIT_BUDGET_BYTES {
            return Err("the kit's drawings together are over their size limit".into());
        }
        let surfaces = surfaces::take(&mut list, self.shaders.entry(kit.to_owned()).or_default())?;
        Ok(Arc::new(Drawing {
            list,
            bytes,
            id: crate::gpu_scene::fresh_generation(),
            surfaces,
            came: std::time::Instant::now(),
            changed,
        }))
    }

    /// The bytes `kit`'s shown drawings hold, but `except`'s.
    fn kit_bytes(&self, kit: &str, except: u64) -> usize {
        self.entries
            .iter()
            .filter(|(id, entry)| **id != except && entry.kit == kit)
            .filter_map(|(id, _)| self.drawing(*id))
            .map(|drawing| drawing.bytes)
            .sum()
    }

    /// Work out each drawn item's key and ask for those not answered yet.
    /// False when the in-flight limit stopped it before the end.
    fn sweep(&mut self, frame: &Frame<'_>) -> bool {
        let mut complete = true;
        let mut in_flight: BTreeMap<String, usize> = BTreeMap::new();
        for entry in self.entries.values() {
            if entry.pending.is_some() {
                *in_flight.entry(entry.kit.clone()).or_default() += 1;
            }
        }
        let mut seen = operandi_core::fxhash::FxHashSet::default();
        for item in &frame.scene.items {
            let Some(data) = item.kit.as_deref() else {
                continue;
            };
            let Some(kind) = kit_items::kind(&data.kind).filter(|kind| kind.draw.is_some()) else {
                continue;
            };
            seen.insert(item.id);
            let Some(port) = frame.ports.get(&kind.kit) else {
                // Kit off: forget its answers (they can't be shown again).
                if let Some(entry) = self.entries.get_mut(&item.id) {
                    *entry = Entry::default();
                    entry.kit = kind.kit.clone();
                }
                continue;
            };
            let entry = self.entries.entry(item.id).or_default();
            let key = DrawKey {
                generation: port.generation(),
                version: data.version,
                values: kit_items::values_with_defaults(data).to_string(),
                time: kind.draw_time.then_some(frame.scene.time.current.0),
                inputs: inputs::key_text(frame.scene, item, &kind),
                redraw: entry.redraw,
            };
            entry.kit.clone_from(&kind.kit);
            entry.name.clone_from(&item.name);
            entry.wanted = Some(key.clone());
            if let Some(at) = entry.answers.iter().position(|(answer, _)| *answer == key) {
                // First, so an answer still on its way can't push it out.
                entry.answers[..=at].rotate_right(1);
                entry.shown = Some(key);
                entry.refused = None;
                continue;
            }
            if entry
                .refused
                .as_ref()
                .is_some_and(|(refused, _)| *refused == key)
            {
                entry.shown = None;
                continue;
            }
            if entry.pending.is_some() || !(frame.shown)(item) {
                continue;
            }
            let flying = in_flight.entry(kind.kit.clone()).or_default();
            if *flying >= MAX_IN_FLIGHT {
                complete = false;
                continue;
            }
            let arguments = arguments(frame.scene, item, &kind, &key, self.shaders.get(&kind.kit));
            let callback = kind.draw.as_deref().expect("drawing kind");
            match port.submit(callback, frame.basis, arguments) {
                Ok(stamp) => {
                    *flying += 1;
                    entry.pending = Some((stamp, key));
                }
                // The queue is full: try again on a later frame.
                Err(_) => complete = false,
            }
        }
        self.entries.retain(|id, entry| {
            let keep = seen.contains(id);
            if !keep
                && let Some((stamp, _)) = entry.pending
                && let Some(port) = frame.ports.get(&entry.kit)
            {
                port.cancel(stamp);
            }
            keep
        });
        surfaces::prune(
            &mut self.shaders,
            self.entries.values().flat_map(|entry| {
                entry
                    .answers
                    .iter()
                    .map(|(_, drawing)| (entry.kit.as_str(), &**drawing))
            }),
        );
        self.strokes.retain(|id| seen.contains(&id));
        self.meshes.retain(|id| seen.contains(&id));
        complete
    }

    /// Ask `item`'s worker now and wait for the answer: `operandi.kit.itemDraw`,
    /// for tests and agents. The same request as the viewport's, checked
    /// the same way; the cache is left alone.
    pub(crate) fn query(
        scene: &operandi_core::Scene,
        item: &Item,
        port: &EvaluationPort,
        basis: SnapshotBasis,
    ) -> Result<Value, String> {
        let data = item.kit.as_deref().ok_or("Select a kit item")?;
        let kind = kit_items::kind(&data.kind).ok_or_else(|| data.needs_text())?;
        let callback = kind
            .draw
            .as_deref()
            .ok_or_else(|| format!("{} doesn't draw itself", kind.label))?;
        let key = DrawKey {
            generation: port.generation(),
            version: data.version,
            values: String::new(),
            time: kind.draw_time.then_some(scene.time.current.0),
            inputs: String::new(),
            redraw: 0,
        };
        // No held shaders: the answer must carry its texts to be shown.
        let arguments = arguments(scene, item, &kind, &key, None);
        let reply = port.run_reply(
            EvaluationKind::ItemDraw,
            callback,
            Some(basis),
            arguments,
            Vec::new(),
        );
        let checked = match reply {
            Ok((Reply::Drawn { mut draw, .. }, page)) => {
                let bulk = page.as_ref().map_or(&[][..], |page| page.as_ref());
                surfaces::resolve(&mut draw, bulk, None).and_then(|()| {
                    kit_draw_check::check(&draw, &Profile::item(ITEM_BUDGET_BYTES))
                        .map(|()| draw)
                        .map_err(|error| error.reason().to_owned())
                })
            }
            Ok(_) => Err("the worker gave another kind of reply".to_owned()),
            Err(error) => Err(error),
        };
        Ok(match checked {
            Ok(draw) => json!({
                "item": item.id,
                "kind": kind.id,
                "valid": true,
                "bytes": kit_draw_check::byte_size(&draw),
                "surface_bytes": kit_draw_check::surface_bytes(&draw),
                "draw": draw,
            }),
            Err(reason) => json!({
                "item": item.id,
                "kind": kind.id,
                "valid": false,
                "reason": reason,
            }),
        })
    }
}

impl crate::Operandi {
    /// Collect item drawings and ask for changed ones (each frame, after
    /// the workers are polled).
    pub(crate) fn kit_item_draw_frame(&mut self, ctx: &egui::Context) {
        #[cfg(test)]
        if self.kit_pythons.item_draws.stand_in {
            return;
        }
        if !self.kit_pythons.item_draws.surfaces_off_known() {
            let off = surfaces::read_off(&self.environment.paths().kit_surfaces_off());
            self.kit_pythons.item_draws.set_surfaces_off(off);
        }
        let ports = self
            .kit_pythons
            .workers
            .running()
            .map(|kit| {
                (
                    kit.id.to_owned(),
                    Box::new(kit.evaluation) as Box<dyn DrawPort>,
                )
            })
            .collect();
        let locators: Vec<bool> = std::iter::once(&self.display)
            .chain(self.displays.values())
            .map(|display| display.settings.drawing.locators)
            .collect();
        let scene = &self.editor.scene;
        let shown = |item: &Item| {
            locators
                .iter()
                .any(|on| scene.drawn_in_viewport(item.id, *on))
        };
        let basis = self.editor.kit_callback_basis();
        let revision = draw_revision(&self.editor, &locators);
        let waiting = self.kit_pythons.item_draws.tick(&Frame {
            scene,
            ports: &ports,
            shown: &shown,
            revision,
            basis,
        });
        if let Some(line) = self.kit_pythons.item_draws.take_reports().pop() {
            self.status = line;
        }
        if let Some(gpu) = &mut self.viewport_gpu {
            let draws = &self.kit_pythons.item_draws;
            gpu.retain_kit_drawings(&draws.drawn().collect(), &draws.meshed().collect());
        }
        if waiting {
            ctx.request_repaint();
        }
    }

    /// Paint `item`'s own drawing (its overlay marks and labels; all of it
    /// in a view without the graphics-card path) when it has one and is
    /// drawn here. False leaves the item to its box.
    pub(crate) fn draw_kit_item_drawing(
        &self,
        painter: &egui::Painter,
        r: egui::Rect,
        item: &Item,
    ) -> bool {
        let scene = &self.editor.scene;
        let Some(drawing) = item
            .kit
            .as_ref()
            .and_then(|_| self.kit_pythons.item_draws.drawing(item.id))
        else {
            return false;
        };
        if scene.drawn_in_viewport(item.id, self.display.settings.drawing.locators)
            && let Ok(world) = scene.world_matrix(item.id)
        {
            let gpu = self.viewport_gpu.is_some() || self.force_resident;
            view::paint(
                drawing,
                world,
                scene.selection.has_item(item.id),
                &self.camera,
                r,
                painter,
                !gpu,
            );
        }
        true
    }

    /// How far `p` is from `item`'s own drawing on screen, when it has one
    /// shown in this view.
    pub(crate) fn kit_item_drawing_distance(
        &self,
        item: &Item,
        r: egui::Rect,
        p: egui::Pos2,
    ) -> Option<f32> {
        let scene = &self.editor.scene;
        item.kit.as_ref()?;
        let drawing = self.kit_pythons.item_draws.drawing(item.id)?;
        if !scene.drawn_in_viewport(item.id, self.display.settings.drawing.locators) {
            return None;
        }
        let world = scene.world_matrix(item.id).ok()?;
        view::distance(drawing, world, &self.camera, r, p)
    }

    /// `operandi.kit.itemDraw item:<id>`: the item's drawing as its kit
    /// answers now, validated, as JSON (or why it is refused).
    pub(crate) fn kit_item_draw_query(&mut self, rest: &str) -> crate::Result<String> {
        let tokens = crate::command::tokens(rest)?;
        let args = operandi_core::command_args::bind("operandi.kit.itemDraw", &tokens, &["item"])?;
        let id: u64 = args[0]
            .ok_or("Name a kit item: item:<id>")?
            .parse()
            .map_err(|_| "item: takes an item id")?;
        let scene = &self.editor.scene;
        let item = scene.item(id).ok_or_else(|| format!("No item {id}"))?;
        let kind = item
            .kit
            .as_deref()
            .and_then(|data| kit_items::kind(&data.kind))
            .ok_or("Select an item of a turned-on kit's kind")?;
        let port = self
            .kit_pythons
            .workers
            .evaluation(&kind.kit)
            .ok_or_else(|| format!("Kit {} is off", kind.kit))?;
        let basis = self.editor.kit_callback_basis();
        ItemDraws::query(scene, item, &port, basis).map(|answer| answer.to_string())
    }
}

/// A number that changes whenever an item drawing's key or whether it is
/// shown may have: any recorded step, undo or redo, a new document, the
/// time, or the views' Show Locators switches.
impl crate::Operandi {
    /// `operandi.kit.itemRedraw item:<id>`: ask the item's kit for its
    /// drawing again. Not undoable; the scene doesn't change.
    pub(crate) fn kit_item_redraw(&mut self, rest: &str) -> crate::Result<String> {
        let tokens = crate::command::tokens(rest)?;
        let args =
            operandi_core::command_args::bind("operandi.kit.itemRedraw", &tokens, &["item"])?;
        let id: u64 = args[0]
            .ok_or("Name a kit item: item:<id>")?
            .parse()
            .map_err(|_| "item: takes an item id")?;
        if self.kit_pythons.item_draws.redraw(id) {
            Ok(format!("Asked for item {id}'s drawing again"))
        } else {
            Err(format!("Item {id} is not a kit item that draws itself"))
        }
    }

    /// `operandi.kit.surfaces id:<kit> on:<bool>`: let a kit draw ray
    /// marched surfaces again after a driver reset kept them off, or keep
    /// them off. Saved; not undoable.
    pub(crate) fn kit_surfaces_command(&mut self, rest: &str) -> crate::Result<String> {
        let tokens = crate::command::tokens(rest)?;
        let args =
            operandi_core::command_args::bind("operandi.kit.surfaces", &tokens, &["id", "on"])?;
        let kit = args[0].ok_or("Name a kit: id:<kit id>")?.to_owned();
        let on = match args[1].unwrap_or("true") {
            "true" | "1" | "on" => true,
            "false" | "0" | "off" => false,
            _ => return Err("on: takes true or false".into()),
        };
        let path = self.environment.paths().kit_surfaces_off();
        let mut off = surfaces::read_off(&path);
        let message = if on {
            off.remove(&kit);
            format!("Kit {kit} draws its ray marched surfaces")
        } else {
            off.insert(kit.clone());
            format!("Kit {kit}'s ray marched surfaces are off; its items show their boxes")
        };
        surfaces::write_off(&path, &off).map_err(|e| e.to_string())?;
        self.kit_pythons.item_draws.set_surfaces_off(off);
        Ok(message)
    }

    /// Before restarting after a driver reset: keep the kits whose surfaces
    /// were showing off in the new copy (one may have caused the reset).
    pub(crate) fn keep_kit_surfaces_off(&self) {
        let showing = self.kit_pythons.item_draws.surfacing_kits();
        if showing.is_empty() {
            return;
        }
        let path = self.environment.paths().kit_surfaces_off();
        let mut off = surfaces::read_off(&path);
        off.extend(showing);
        if let Err(e) = surfaces::write_off(&path, &off) {
            crate::log_ring::log_line!("Couldn't keep kit surfaces off after the reset: {e}");
        }
    }
}

pub(crate) fn draw_revision(editor: &operandi_core::Editor, locators: &[bool]) -> u64 {
    use std::hash::{Hash, Hasher};
    let basis = editor.kit_callback_basis();
    let history = &editor.history;
    let mut hash = operandi_core::fxhash::FxHasher::default();
    (
        (history.history_serial, history.history_mark),
        (history.undo.len(), history.redo.len()),
        (basis.document.0, basis.snapshot.0, basis.revision.0),
        editor.scene.time.current,
        editor.scene.items.len(),
        locators,
    )
        .hash(&mut hash);
    hash.finish()
}

/// What the drawing callback receives.
fn arguments(
    scene: &operandi_core::Scene,
    item: &Item,
    kind: &KitItemKind,
    key: &DrawKey,
    shaders: Option<&BTreeMap<String, Arc<str>>>,
) -> Value {
    let data = item.kit.as_deref().expect("a kit item");
    let mut arguments = json!({
        "item": item.id,
        "name": item.name,
        "kind": kind.id,
        "version": data.version,
        "values": kit_items::values_with_defaults(data),
        "size": kind.size,
        "selected": scene.selection.has_item(item.id),
        "active": scene.selection.item == Some(item.id),
        "generation": key.generation.0,
    });
    if !kind.draw_inputs.is_empty() {
        arguments["ancestors"] = inputs::ancestors(scene, item);
        let (list, cut) = inputs::inputs(scene, item, kind);
        arguments["inputs"] = list;
        arguments["inputs_cut"] = json!(cut);
    }
    arguments["shaders"] = json!(shaders.map_or_else(Vec::new, |held| held.keys().collect()));
    if let Some(ticks) = key.time {
        arguments["time_ticks"] = json!(ticks);
        arguments["seconds"] = json!(scene.time.current.seconds());
    }
    arguments
}

#[cfg(test)]
mod tests;
