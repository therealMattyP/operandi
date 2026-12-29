//! A kit's event tool as the live tool (`kits/kit_tool_events.rs`).
//!
//! Events wait in `Live::kit_events` until the kit has answered the ones
//! before them. In the app `kit_tool_background.rs` asks the kit, so the
//! window never waits; Apply, Drop, Undo and everything without a window
//! wait here ([`Editor::settle_kit_events`]).
//!
//! An answer becomes the tool's new values ([`crate::Parameters`]) in an
//! ordinary `Preview`. What one press, drag and release changed is one step
//! of the tool's own undo, as with the Pen (DPM-13).
use super::preview_kit::put;
use super::*;
use crate::anim::kit_channels;
use crate::command_record::{CommandClass, CommandRecord, Source};
use crate::kit_tool_events::{EventCall, Heard, NewItem, Plan, Session, Step};
use crate::kit_tools::KitTool;
use crate::kits::kit_tool_decl::ToolLayer;
use crate::kits::mesh_packet::Picked;
use glam::DMat4;
use operandi_kit_api::identity::ItemId;
use operandi_kit_api::tool_event::{EventKind, ItemRef, ToolEvent};
use operandi_kit_api::value::{ChannelAddress, Value as ChannelValue};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// The items a plan made, by their keys.
type Made<'a> = HashMap<&'a str, u64>;

impl Editor {
    /// The live tool, when it is a kit's event tool.
    pub fn live_event_tool(&self) -> Option<KitTool> {
        match self.session.live.as_ref()?.tool {
            Tool::Kit(tool) if tool.hears_events() => Some(tool),
            _ => None,
        }
    }

    pub(super) fn activate_event_tool(&mut self, tool: KitTool) -> Result<()> {
        let decl = &tool.info().decl;
        let t = Tool::Kit(tool);
        let modes = t.card().modes;
        if !modes.contains(self.scene.selection.mode) {
            return Err(format!("{} works in {}", decl.label, modes.describe()));
        }
        tool.binding()?;
        if decl.mesh {
            self.check_event_mesh()?;
        }
        // The items it makes get the same ids in every preview.
        self.scene.next_id = self.scene.next_id.max(self.next_item_id);
        let (params, _) = self.start_parameters(t)?;
        let action_frame = decl
            .uses(ToolLayer::ActionCenter)
            .then(|| self.pivot_frame(&self.scene, t))
            .transpose()?;
        self.session.live = Some(Live {
            identity_base: Some(self.identities.current.clone()),
            identity_preview: None,
            tool: t,
            base: self.scene.clone(),
            params,
            applied: false,
            preview_error: None,
            kit_waiting: Vec::new(),
            kit_events: Default::default(),
            point_copy_drag: false,
            pivots: Default::default(),
            morph_on_base: false,
            placed_centre: None,
            main_axis: None,
            action_frame,
        });
        self.kit_event(ToolEvent::new(EventKind::Start))
    }

    /// The active mesh can be changed by a tool. It may be empty.
    fn check_event_mesh(&self) -> Result<()> {
        let item = self.scene.active().ok_or("Select a mesh")?;
        if !item.is_mesh() {
            return Err(LOCATOR_NO_GEOMETRY.into());
        }
        if !self.scene.shows_to_edit(item) {
            return Err("Show Mesh with its eye before component editing".into());
        }
        self.scene.world_to_local(item.id).map(|_| ())
    }

    /// Tells the kit's event tool that is on about `event`. With a window
    /// the answer comes later.
    pub fn kit_event(&mut self, event: ToolEvent) -> Result<()> {
        let tool = self.live_event_tool().ok_or("No kit tool takes events")?;
        let live = self.session.live.as_mut().ok_or("No active tool")?;
        live.kit_events.push(event);
        if tool.binding().is_ok_and(|kit| kit.in_background) {
            return Ok(());
        }
        self.settle_kit_events()
    }

    /// The next event for the kit, with its number.
    pub(crate) fn next_kit_event(&self) -> Result<Option<(u64, EventCall)>> {
        let (Some(tool), Some(live)) = (self.live_event_tool(), &self.session.live) else {
            return Ok(None);
        };
        let Some((id, event)) = live.kit_events.next() else {
            return Ok(None);
        };
        let decl = &tool.info().decl;
        tool.binding()?.next_turn();
        let (input, world) = if decl.mesh {
            let (input, world) = self.kit_input(tool, &live.base)?;
            (Some(input), world)
        } else {
            (None, DMat4::IDENTITY)
        };
        let mut context = self.kit_context(tool, live, world);
        context.insert("world".into(), json!(world.to_cols_array()));
        context.insert("item".into(), json!(live.base.selection.item));
        let call = EventCall {
            callback: decl.events.clone().unwrap_or_default(),
            event: event.clone(),
            input,
            values: Value::Object(tool.checked(&live.params.kit)?),
            context: Value::Object(context),
            time: decl.time.then(|| self.scene.time.current.seconds()),
            last: live.params.kit_event.clone().unwrap_or_default(),
        };
        Ok(Some((*id, call)))
    }

    /// [`Self::next_kit_event`] for the kit to work on while the window goes
    /// on. An event it can't be asked about is dropped with the rest.
    pub(crate) fn send_kit_event(&mut self) -> Option<(u64, EventCall)> {
        let next = self.next_kit_event();
        let queue = &mut self.session.live.as_mut()?.kit_events;
        match next {
            Ok(next) => {
                let (id, call) = next?;
                queue.sent(id);
                Some((id, call))
            }
            Err(_) => {
                queue.clear();
                None
            }
        }
    }

    /// Waits for the kit to answer every event. The first problem comes
    /// back, after the rest was answered.
    pub(crate) fn settle_kit_events(&mut self) -> Result<()> {
        let mut problem = Ok(());
        loop {
            let next = self.next_kit_event().and_then(|next| {
                let tool = self.live_event_tool().ok_or("No active tool")?;
                Ok((next, tool.binding()?))
            });
            let (next, binding) = match next {
                Ok(next) => next,
                // The kit is gone, or the scene changed under the tool.
                Err(e) => {
                    if let Some(live) = self.session.live.as_mut() {
                        live.kit_events.clear();
                    }
                    return problem.and(Err(e));
                }
            };
            let Some((id, call)) = next else {
                return problem;
            };
            let heard = binding.hear(&call);
            problem = problem.and(self.kit_event_answered(id, heard).map(|_| ()));
        }
    }

    /// Takes the kit's answer to event `id`. `false` when nobody waits for
    /// it any more.
    pub(crate) fn kit_event_answered(&mut self, id: u64, heard: Result<Heard>) -> Result<bool> {
        let Some(tool) = self.live_event_tool() else {
            return Ok(false);
        };
        let live = self.session.live.as_mut().ok_or("No active tool")?;
        let Some(event) = live.kit_events.take(id) else {
            return Ok(false);
        };
        let shown = heard.and_then(|heard| self.show_kit_answer(tool, &event, heard));
        if let Err(e) = shown {
            if let Some(live) = self.session.live.as_mut() {
                live.kit_events.failed(&event);
            }
            return Err(format!("{}: {e}", tool.info().decl.label));
        }
        Ok(true)
    }

    fn show_kit_answer(&mut self, tool: KitTool, event: &ToolEvent, heard: Heard) -> Result<()> {
        let live = self.session.live.as_mut().ok_or("No active tool")?;
        let mut params = live.params.clone();
        let mut given = params.kit.clone();
        given.extend(heard.values);
        // Complete, so that a value left at its default isn't a change.
        let before = tool.checked(&params.kit)?;
        let after = tool.checked(&given)?;
        let last = params.kit_event.take().unwrap_or_default();
        let kept = before == after && last.state == heard.next.state;
        if kept && last.plan == heard.next.plan {
            // Only the drawing, which is no edit.
            live.params.kit_event = Some(heard.next);
        } else {
            params.kit = after.into_iter().collect();
            params.kit_event = Some(heard.next);
            self.preview_kit_answer(event, params)?;
        }
        let live = self.session.live.as_mut().ok_or("No active tool")?;
        let queue = &mut live.kit_events;
        match event.kind {
            EventKind::Press | EventKind::Drag => queue.said(event, kept, heard.whole),
            EventKind::Release | EventKind::Key => {
                queue.said(event, kept, heard.whole);
                let changed = queue.stepped;
                let events = queue.end_press();
                if changed && !queue.replaying {
                    self.record_kit_events(tool, &events);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Shows an answer that changed something. A press and its drag are one
    /// undo step; a tool that starts and a changed value make none of
    /// their own.
    fn preview_kit_answer(&mut self, event: &ToolEvent, params: Parameters) -> Result<()> {
        let live = self.session.live.as_mut().ok_or("No active tool")?;
        let queue = &mut live.kit_events;
        queue.answering = true;
        let joins = match event.kind {
            EventKind::Start | EventKind::Values => true,
            _ => queue.stepped,
        };
        let shown = if joins {
            self.without_preview_tweak(|editor| editor.dispatch(Command::Preview(params)))
        } else {
            self.end_tweak();
            self.dispatch(Command::Preview(params))
        };
        if let Some(live) = self.session.live.as_mut() {
            live.kit_events.answering = false;
            live.kit_events.stepped |= shown.is_ok() && !joins;
        }
        shown
    }

    /// UIC-161, UIC-224: the line that makes the finished press again.
    fn record_kit_events(&mut self, tool: KitTool, events: &[ToolEvent]) {
        let line = crate::commands::kit_event_command::line(&tool.info().name, events);
        let record = CommandRecord::new(line, CommandClass::Undoable, Source::Button, 0.);
        self.history.pending_records.0.push(record.clone());
        self.session.kit_event_lines.push(record);
    }

    /// The lines event tools wrote since the last call, for the app's log.
    pub fn take_kit_event_lines(&mut self) -> Vec<CommandRecord> {
        std::mem::take(&mut self.session.kit_event_lines)
    }

    /// `tool.event`: the events one after the other, waiting for each.
    pub(super) fn run_kit_events(
        &mut self,
        name: &str,
        events: &[ToolEvent],
        record: bool,
    ) -> Result<()> {
        let tool = self
            .live_event_tool()
            .filter(|tool| tool.info().name.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| match crate::kit_tools::named(name) {
                Some(tool) if !tool.hears_events() => {
                    format!("{name} takes no events; set its values instead")
                }
                Some(_) => format!("Start {name} first"),
                None => format!("No kit that is on has a tool {name}"),
            })?;
        let keys = &tool.info().decl.keys;
        for event in events {
            if let Some(key) = &event.key
                && !keys.contains(key)
            {
                return Err(format!("{name} doesn't take the key {key}"));
            }
        }
        self.settle_kit_events()?;
        let mut result = Ok(());
        for event in events {
            let live = self.session.live.as_mut().ok_or("No active tool")?;
            live.kit_events.replaying = !record;
            live.kit_events.push(with_position(event));
            result = self.settle_kit_events();
            if result.is_err() {
                break;
            }
        }
        if let Some(live) = self.session.live.as_mut() {
            live.kit_events.replaying = false;
        }
        result
    }

    /// Shows the plan in `p` and, when someone changed a value, asks the
    /// kit about it.
    pub(super) fn preview_event_tool(&mut self, tool: KitTool, mut p: Parameters) -> Result<()> {
        let live = self.session.live.as_ref().ok_or("No active tool")?;
        let answering = live.kit_events.answering;
        if !answering {
            // Values from a preset or a reset know nothing of the plan.
            p.kit_event = live.params.kit_event.clone();
        }
        let after = tool.checked(&p.kit)?;
        let edited = !answering && tool.checked(&live.params.kit)? != after;
        let session = p.kit_event.clone().unwrap_or_default();
        self.show_kit_plan(tool, &session, p)?;
        if edited {
            self.kit_event(ToolEvent::new(EventKind::Values))?;
        }
        Ok(())
    }

    /// The scene the tool started on, with the plan.
    fn show_kit_plan(&mut self, tool: KitTool, session: &Session, p: Parameters) -> Result<()> {
        let live = self.session.live.as_ref().ok_or("No active tool")?;
        let base = live.base.clone();
        let next_item = std::mem::replace(&mut self.next_item_id, base.next_id);
        let shown = std::mem::replace(&mut self.scene, base);
        let edits_channels = tool.binding().is_ok_and(|kit| kit.edits_channels());
        let made = self.make_plan(&session.plan, edits_channels);
        let scene = std::mem::replace(&mut self.scene, shown);
        self.next_item_id = self.next_item_id.max(next_item);
        let notes = made?;
        let note = (!notes.is_empty()).then(|| notes.join("; "));
        self.finish_preview(scene, p, note)?;
        if let Some(live) = self.session.live.as_mut() {
            live.applied = !session.plan.is_empty();
        }
        Ok(())
    }

    /// Does what the plan says to `self.scene`. Gives what the person
    /// should know about the meshes.
    fn make_plan(&mut self, plan: &Plan, edits_channels: bool) -> Result<Vec<String>> {
        let mut made = Made::new();
        let mut notes = Vec::new();
        // A new item becomes the selected one. What is about the active
        // mesh is about the one the tool started on.
        let start = self.scene.selection.clone();
        let back = |scene: &mut Scene| {
            if scene.selection.item != start.item {
                scene.selection = start.clone();
            }
        };
        for (key, step) in plan.steps() {
            let done = match step {
                Step::Item(item) => self.make_plan_item(item, &made).map(|id| {
                    made.insert(key, id);
                }),
                Step::Channel {
                    item,
                    channel,
                    value,
                } => self.set_plan_channel((item, channel, value), &made, edits_channels),
                Step::Mesh { item, made: mesh } => {
                    notes.extend(mesh.notes.iter().cloned());
                    match item {
                        Some(name) => self.set_plan_mesh(made.get(name.as_str()), mesh),
                        None => {
                            back(&mut self.scene);
                            put(&mut self.scene, mesh.clone());
                            Ok(())
                        }
                    }
                }
                Step::Select(picked) => {
                    back(&mut self.scene);
                    select_elements(&mut self.scene, picked)
                }
                Step::SelectItems(items) => self.select_plan_items(items, &made),
            };
            done.map_err(|e| format!("\"{key}\": {e}"))?;
        }
        Ok(notes)
    }

    fn make_plan_item(&mut self, item: &NewItem, made: &Made<'_>) -> Result<u64> {
        let parent = item.parent.as_ref().map(|p| item_id(p, made)).transpose()?;
        self.add_item_under(&item.of, parent)?;
        let id = self
            .scene
            .selection
            .item
            .ok_or("The new item isn't selected")?;
        if let Some(name) = &item.name {
            let name = name.trim();
            if name.is_empty() || name.len() > MAX_ITEM_NAME_BYTES {
                return Err(format!("A name has 1 to {MAX_ITEM_NAME_BYTES} bytes"));
            }
            let new = self.scene.item_mut(id).ok_or("Missing new item")?;
            new.name = name.to_owned();
        }
        let groups = [
            ("pos", item.position),
            ("rot", item.rotation),
            ("scl", item.scale),
        ];
        for (group, numbers) in groups {
            for (axis, number) in ["X", "Y", "Z"].iter().zip(numbers.into_iter().flatten()) {
                let address = ChannelAddress {
                    item: ItemId(id),
                    key: format!("{group}.{axis}"),
                };
                kit_channels::set(
                    &mut self.scene,
                    &address,
                    None,
                    &ChannelValue::Number(number),
                )?;
            }
        }
        Ok(id)
    }

    fn set_plan_channel(
        &mut self,
        (item, channel, value): (&ItemRef, &str, &Value),
        made: &Made<'_>,
        edits_channels: bool,
    ) -> Result<()> {
        let own = matches!(item, ItemRef::New(_));
        // The rights an API 4 viewport tool has (`EditGrant`), and all of
        // them on what the tool made itself.
        if !own && (!edits_channels || kit_channels::package_field(channel).is_some()) {
            return Err(
                "the kit may only change items it made (it can ask for the capability \
                 scene.channels.edit@1)"
                    .into(),
            );
        }
        let id = item_id(item, made)?;
        let there = self.scene.item(id).ok_or("Missing item")?;
        if there.is_locked() {
            return Err(format!("{} is locked (Assembly > Lock)", there.name));
        }
        let address = ChannelAddress {
            item: ItemId(id),
            key: channel.to_owned(),
        };
        let now = kit_channels::describe(&self.scene, address.clone())?.value;
        let value = channel_value(&now, value, made)
            .ok_or_else(|| format!("{channel} can't be {value}"))?;
        kit_channels::set(&mut self.scene, &address, None, &value)
    }

    fn select_plan_items(&mut self, items: &[ItemRef], made: &Made<'_>) -> Result<()> {
        let mut ids: Vec<u64> = Vec::with_capacity(items.len());
        for item in items {
            let id = item_id(item, made)?;
            if self.scene.item(id).is_none() {
                return Err(format!("there is no item {id} to select"));
            }
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let mut ids = ids.into_iter();
        self.scene.select_item(ids.next());
        self.scene.selection.also = ids.collect();
        self.scene.selection.mode = Mode::Item;
        self.scene.selection.tag = None;
        Ok(())
    }

    fn set_plan_mesh(&mut self, item: Option<&u64>, made: &crate::kit_tools::Made) -> Result<()> {
        let item = item.and_then(|id| self.scene.item_mut(*id));
        let item = item.filter(|item| item.is_mesh());
        item.ok_or("Only an item of the type mesh has a mesh")?.mesh = made.mesh.clone().into();
        Ok(())
    }

    /// Apply: what the tool made is an undo step now, and it starts again
    /// on the result.
    pub(super) fn apply_event_tool(&mut self, _: KitTool) -> Result<()> {
        self.settle_kit_events()?;
        self.keep_live_stage();
        self.scene.next_id = self.scene.next_id.max(self.next_item_id);
        let live = self.session.live.as_mut().ok_or("No active tool")?;
        live.base = self.scene.clone();
        live.params.kit_event = None;
        live.kit_events.clear();
        self.kit_event(ToolEvent::new(EventKind::Start))
    }
}

/// Selects `picked` on the active mesh, in its own selection mode. As with
/// a click, what is hidden or locked can't be selected.
fn select_elements(scene: &mut Scene, picked: &Picked) -> Result<()> {
    let item = scene.active().ok_or("Select a mesh")?;
    let mesh = &item.mesh;
    let guard = crate::Protection::of(mesh, &item.elements);
    let free = |blocked: &dyn Fn(&crate::Protection) -> bool| !guard.as_ref().is_some_and(blocked);
    let there = |number: u32, count: usize, what: &str| {
        if (number as usize) < count {
            return Ok(());
        }
        Err(format!(
            "it selects {what} {number}, but the mesh has {count}"
        ))
    };
    let selection = match picked {
        Picked::Points(points) => {
            let count = mesh.vertices.len();
            points.iter().try_for_each(|&v| there(v, count, "point"))?;
            let points = points.iter().copied();
            Picked::Points(points.filter(|&v| free(&|g| g.vertex_blocked(v))).collect())
        }
        Picked::Edges(edges) => {
            let all: HashSet<(u32, u32)> = mesh.edges().into_iter().collect();
            if let Some((a, b)) = edges.iter().find(|edge| !all.contains(edge)) {
                return Err(format!(
                    "it selects the edge between points {a} and {b}, which the mesh doesn't have"
                ));
            }
            let edges = edges.iter().copied();
            Picked::Edges(
                edges
                    .filter(|&(a, b)| free(&|g| g.edge_blocked(a, b)))
                    .collect(),
            )
        }
        Picked::Polygons(faces) => {
            let count = mesh.faces.len();
            faces.iter().try_for_each(|&f| there(f, count, "polygon"))?;
            let faces = faces.iter().copied();
            Picked::Polygons(faces.filter(|&f| free(&|g| g.face_blocked(f))).collect())
        }
    };
    let now = &mut scene.selection;
    now.tag = None;
    match selection {
        Picked::Points(points) => (now.mode, now.vertices) = (Mode::Vertex, points.into()),
        Picked::Edges(edges) => (now.mode, now.edges) = (Mode::Edge, edges.into()),
        Picked::Polygons(faces) => (now.mode, now.faces) = (Mode::Polygon, faces.into()),
    }
    Ok(())
}

/// As the Items list allows.
const MAX_ITEM_NAME_BYTES: usize = 1024;

fn item_id(item: &ItemRef, made: &Made<'_>) -> Result<u64> {
    match item {
        ItemRef::Scene(id) => Ok(*id),
        // Checked when the plan was read.
        ItemRef::New(key) => made
            .get(key.as_str())
            .copied()
            .ok_or_else(|| format!("No new item {key}")),
    }
}

/// `value` as the kind the channel holds now.
fn channel_value(now: &ChannelValue, value: &Value, made: &Made<'_>) -> Option<ChannelValue> {
    Some(match now {
        ChannelValue::Bool(_) => ChannelValue::Bool(value.as_bool()?),
        ChannelValue::Integer(_) => ChannelValue::Integer(value.as_i64()?),
        ChannelValue::Number(_) => ChannelValue::Number(value.as_f64()?),
        ChannelValue::Text(_) => ChannelValue::Text(value.as_str()?.to_owned()),
        ChannelValue::Item(_) => {
            let id = value.as_u64();
            let id = id.or_else(|| made.get(value.as_str()?).copied());
            ChannelValue::Item(ItemId(id?))
        }
    })
}

/// An event written by hand may leave out `position`, or give nothing else.
fn with_position(event: &ToolEvent) -> ToolEvent {
    let hit = event.hit.map(|hit| hit.position);
    ToolEvent {
        position: event.position.or(event.snapped).or(hit).or(event.plane),
        ..event.clone()
    }
}
