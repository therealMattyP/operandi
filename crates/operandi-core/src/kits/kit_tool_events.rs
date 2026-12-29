//! Event tools: a kit's `[[tool]]` with `events` instead of `evaluate`. It
//! hears presses, drags, releases and keys and answers what it made so far.
//!
//! Every answer is the whole result since the tool started ([`Plan`]), and
//! Operandi shows it on the scene as it was then. So Undo, Cancel and Drop
//! never ask the kit to take anything back. The kit's own notes go through
//! [`Session::state`]: undoing a press gives the kit the state from before
//! it, and a kit that restarted goes on where it was.
//!
//! The editor's side is `editor/kit_event_tool.rs`.
use super::kit_draw_check::{self, Profile};
use super::kit_tools::{Input, Made};
use super::mesh_packet::{self, Picked};
use crate::topology::edge_key;
use crate::{Mesh, Result, Shared};
use operandi_kit_api::interaction::DrawPrimitive;
use operandi_kit_api::tool_event::{EventKind, ItemRef, PlanEntry, ToolEvent, ToolStep};
use serde_json::{Map, Value};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// What an event tool made so far, with everything the kit needs to go on.
/// It is part of the live tool's values, so the tool's own undo steps bring
/// it back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub state: Value,
    pub draw: Arc<Vec<DrawPrimitive>>,
    pub(crate) plan: Arc<Plan>,
}

/// One event for the kit's function.
#[derive(Clone, Debug)]
pub struct EventCall {
    /// The kit's function.
    pub callback: String,
    pub event: ToolEvent,
    /// The active mesh as the tool found it, for a tool with `mesh = true`.
    pub input: Option<Arc<Input>>,
    pub values: Value,
    pub context: Value,
    /// Seconds, for a tool with `time = true`.
    pub time: Option<f64>,
    /// What the kit answered last.
    pub last: Arc<Session>,
}

impl PartialEq for EventCall {
    fn eq(&self, other: &Self) -> bool {
        let basis = |call: &Self| call.input.as_ref().map(|input| input.basis);
        let same_last = Arc::ptr_eq(&self.last, &other.last) || self.last == other.last;
        same_last
            && basis(self) == basis(other)
            && self.callback == other.callback
            && self.event == other.event
            && self.values == other.values
            && self.context == other.context
            && self.time == other.time
    }
}

/// The kit's answer as it came: `bytes` has the meshes its plan names.
pub struct EventAnswer {
    pub step: ToolStep,
    pub bytes: Box<dyn AsRef<[u8]>>,
}

/// Runs an [`EventCall`] in the kit's worker and waits for the answer.
pub type EventRunner = dyn Fn(&EventCall) -> Result<EventAnswer> + Send + Sync;

/// An answer, checked and ready to show.
#[derive(Clone, Debug)]
pub(crate) struct Heard {
    pub values: Map<String, Value>,
    pub next: Arc<Session>,
    /// The answer said everything itself: it took nothing over from the
    /// plan before it.
    pub whole: bool,
}

impl EventCall {
    /// Checks the kit's answer and reads its meshes.
    pub(crate) fn heard(&self, answer: &EventAnswer) -> Result<Heard> {
        let step = &answer.step;
        if self.event.kind == EventKind::Move
            && (step.values.is_some() || step.plan.is_some() || step.state.is_some())
        {
            // It would be an undo step for every move of the mouse.
            return Err("a \"move\" event can only change what the tool draws".into());
        }
        let last = &self.last;
        let draw = match &step.draw {
            Some(draw) => {
                kit_draw_check::check(draw, &Profile::event_tool())
                    .map_err(|e| format!("its drawing was refused: {e:?}"))?;
                Arc::new(draw.clone())
            }
            None => last.draw.clone(),
        };
        let plan = match &step.plan {
            Some(entries) => {
                let bytes = (*answer.bytes).as_ref();
                Arc::new(Plan::read(
                    entries,
                    bytes,
                    &last.plan,
                    self.input.as_deref(),
                )?)
            }
            None => last.plan.clone(),
        };
        let keeps = |entry: &PlanEntry| matches!(entry, PlanEntry::Keep { .. });
        Ok(Heard {
            values: step.values.clone().unwrap_or_default(),
            whole: step.plan.as_ref().is_some_and(|p| !p.iter().any(keeps)),
            next: Arc::new(Session {
                state: step.state.clone().unwrap_or_else(|| last.state.clone()),
                draw,
                plan,
            }),
        })
    }
}

/// Everything a tool made since it started, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Plan {
    /// By the kit's own name for each.
    steps: Vec<(String, Arc<Step>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    Item(NewItem),
    Channel {
        item: ItemRef,
        channel: String,
        value: Value,
    },
    /// The active item's mesh, or that of the new item with this key.
    Mesh {
        item: Option<String>,
        made: Made,
    },
    /// Elements of the active mesh.
    Select(Picked),
    SelectItems(Vec<ItemRef>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NewItem {
    /// As `item.create` names it.
    pub of: String,
    pub name: Option<String>,
    pub parent: Option<ItemRef>,
    pub position: Option<[f64; 3]>,
    pub rotation: Option<[f64; 3]>,
    pub scale: Option<[f64; 3]>,
}

impl Plan {
    pub(crate) fn steps(&self) -> impl Iterator<Item = (&str, &Step)> {
        self.steps.iter().map(|(key, step)| (key.as_str(), &**step))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The plan an answer lists. `bytes` holds its meshes, `last` is the
    /// plan before it and `input` the mesh the kit got.
    fn read(
        entries: &[PlanEntry],
        bytes: &[u8],
        last: &Self,
        input: Option<&Input>,
    ) -> Result<Self> {
        let mut plan = Self::default();
        for entry in entries {
            let key = entry.key();
            if key.is_empty() || plan.find(key).is_some() {
                return Err(format!(
                    "every entry of a plan needs a key of its own, and \"{key}\" is empty or there twice"
                ));
            }
            let step = match entry {
                PlanEntry::Keep { .. } => last.find(key).cloned().ok_or_else(|| {
                    format!("the plan keeps \"{key}\", which the last plan didn't have")
                })?,
                PlanEntry::Item {
                    of,
                    name,
                    parent,
                    position,
                    rotation,
                    scale,
                    ..
                } => Arc::new(Step::Item(NewItem {
                    of: of.clone(),
                    name: name.clone(),
                    parent: parent.clone(),
                    position: *position,
                    rotation: *rotation,
                    scale: *scale,
                })),
                PlanEntry::Channel {
                    item,
                    channel,
                    value,
                    ..
                } => Arc::new(Step::Channel {
                    item: item.clone(),
                    channel: channel.clone(),
                    value: value.clone(),
                }),
                PlanEntry::Mesh { item, packet, .. } => {
                    let [start, length] = *packet;
                    let end = start.checked_add(length);
                    let packet = end.and_then(|end| bytes.get(start..end));
                    let packet = packet.ok_or("a mesh of the plan is missing its data")?;
                    Arc::new(read_mesh(item.as_ref(), packet, input)?)
                }
                PlanEntry::Select {
                    points,
                    edges,
                    polygons,
                    items,
                    ..
                } => {
                    let step = read_selection((points, edges, polygons, items), input);
                    Arc::new(step.map_err(|e| format!("\"{key}\" {e}"))?)
                }
            };
            plan.check_order(key, &step)?;
            plan.steps.push((key.to_owned(), step));
        }
        Ok(plan)
    }

    fn find(&self, key: &str) -> Option<&Arc<Step>> {
        self.steps.iter().find(|(k, _)| k == key).map(|(_, s)| s)
    }

    /// A step can only name an item that an earlier one makes.
    fn check_order(&self, key: &str, step: &Step) -> Result<()> {
        let new = |item: &'_ ItemRef| match item {
            ItemRef::New(name) => Some(name.clone()),
            ItemRef::Scene(_) => None,
        };
        let names: Vec<String> = match step {
            Step::Item(item) => item.parent.iter().filter_map(new).collect(),
            Step::Channel { item, .. } => new(item).into_iter().collect(),
            Step::Mesh { item, .. } => item.iter().cloned().collect(),
            Step::Select(_) => Vec::new(),
            Step::SelectItems(items) => items.iter().filter_map(new).collect(),
        };
        let made = |name: &String| matches!(self.find(name).map(|s| &**s), Some(Step::Item(_)));
        match names.iter().find(|name| !made(name)) {
            None => Ok(()),
            Some(name) => Err(format!(
                "\"{key}\" is about the new item \"{name}\", which no earlier entry of the plan makes"
            )),
        }
    }
}

/// A mesh of the plan. It goes onto the mesh the kit got, or starts a new
/// item's.
fn read_mesh(item: Option<&ItemRef>, packet: &[u8], input: Option<&Input>) -> Result<Step> {
    if let Some(ItemRef::New(name)) = item {
        let applied = mesh_packet::apply(packet, &Mesh::default(), 0)?;
        applied.mesh.validate_explained()?;
        return Ok(Step::Mesh {
            item: Some(name.clone()),
            made: Made {
                same_elements: false,
                mesh: Shared::new(applied.mesh),
                selected: None,
                notes: applied.notes,
            },
        });
    }
    let input =
        input.ok_or("only a tool with mesh = true can change the active mesh (context.mesh)")?;
    if let Some(ItemRef::Scene(id)) = item
        && *id != input.item()
    {
        return Err(format!(
            "a tool can only change the active mesh and the ones it makes, not item {id}"
        ));
    }
    Ok(Step::Mesh {
        item: None,
        made: input.made(packet)?,
    })
}

type Given<'a, T> = &'a Option<Vec<T>>;

/// A `select` entry: points, edges, polygons or items.
fn read_selection(
    given: (
        Given<'_, u32>,
        Given<'_, [u32; 2]>,
        Given<'_, u32>,
        Given<'_, ItemRef>,
    ),
    input: Option<&Input>,
) -> Result<Step> {
    let picked = match given {
        (Some(points), None, None, None) => Picked::Points(once(points.iter().copied())),
        (None, Some(edges), None, None) => {
            Picked::Edges(once(edges.iter().map(|&[a, b]| edge_key(a, b))))
        }
        (None, None, Some(polygons), None) => Picked::Polygons(once(polygons.iter().copied())),
        (None, None, None, Some(items)) => return Ok(Step::SelectItems(items.clone())),
        _ => return Err("selects one of points, edges, polygons or items".into()),
    };
    if input.is_none() {
        return Err("selects on the active mesh, so the tool needs mesh = true".into());
    }
    Ok(Step::Select(picked))
}

/// Each one once, in the kit's order: the last is the last one picked.
fn once<T: Copy + Eq + std::hash::Hash>(all: impl Iterator<Item = T>) -> Vec<T> {
    let mut seen = HashSet::new();
    all.filter(|one| seen.insert(*one)).collect()
}

/// The events a live tool still has to answer, oldest first, and what it
/// answered of the press that is on.
#[derive(Clone, Debug, Default)]
pub struct Queue {
    waiting: VecDeque<(u64, ToolEvent)>,
    /// The event the kit works on now.
    sent: Option<u64>,
    /// A press was heard and its release wasn't yet.
    holding: bool,
    /// The press that is on already made an undo step; the rest joins it.
    pub(crate) stepped: bool,
    /// The editor is showing an answer: its plan is the new one.
    pub(crate) answering: bool,
    /// Events come from a recorded line, so they aren't recorded again.
    pub(crate) replaying: bool,
    line: Vec<Said>,
}

/// An answered event of the press that is on.
#[derive(Clone, Debug)]
struct Said {
    event: ToolEvent,
    /// Nothing later depends on it, unless a plan keeps something of its.
    passing: bool,
}

/// It waits, it isn't part of what the tool made: two tools that only
/// differ here are at the same point of their history.
impl PartialEq for Queue {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

static EVENTS: AtomicU64 = AtomicU64::new(1);

impl Queue {
    /// Adds an event. A drag or a move takes the place of one that still
    /// waits; a press and a release are never left out.
    pub(crate) fn push(&mut self, event: ToolEvent) {
        match event.kind {
            EventKind::Press => self.holding = true,
            // The press didn't reach this tool, or it failed.
            EventKind::Drag | EventKind::Release if !self.holding => return,
            EventKind::Release => self.holding = false,
            // A press is one step from its start to its end.
            EventKind::Key if self.holding => return,
            _ => {}
        }
        if matches!(
            event.kind,
            EventKind::Drag | EventKind::Move | EventKind::Values
        ) && let Some((id, last)) = self.waiting.back()
            && last.kind == event.kind
            && self.sent != Some(*id)
        {
            self.waiting.pop_back();
        }
        let id = EVENTS.fetch_add(1, Ordering::Relaxed);
        self.waiting.push_back((id, event));
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// A button is down.
    pub(crate) fn holding(&self) -> bool {
        self.holding
    }

    pub(crate) fn next(&self) -> Option<&(u64, ToolEvent)> {
        self.waiting.front()
    }

    pub(crate) fn sent(&mut self, id: u64) {
        self.sent = Some(id);
    }

    /// Event `id` if it is still the one to answer; it waits no longer.
    pub(crate) fn take(&mut self, id: u64) -> Option<ToolEvent> {
        self.waiting.front().filter(|(front, _)| *front == id)?;
        self.sent = None;
        self.waiting.pop_front().map(|(_, event)| event)
    }

    /// The kit couldn't answer `event`. Without its press, a drag means
    /// nothing, so the rest of it goes too.
    pub(crate) fn failed(&mut self, event: &ToolEvent) {
        match event.kind {
            EventKind::Press => {
                while let Some((_, next)) = self.waiting.front()
                    && matches!(next.kind, EventKind::Drag | EventKind::Release)
                {
                    self.waiting.pop_front();
                }
                let pressed = |(_, e): &(u64, ToolEvent)| e.kind == EventKind::Press;
                self.holding &= self.waiting.iter().any(pressed);
                self.end_press();
            }
            EventKind::Release => {
                self.end_press();
            }
            _ => {}
        }
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Remembers an answered event for the line in the history. `kept`: it
    /// left the values and the kit's state as they were; `whole`: its
    /// answer took nothing over from the plan before.
    ///
    /// The tool's function has no other memory, so a drag that left no
    /// trace can be left out once the next answer says everything itself.
    pub(crate) fn said(&mut self, event: &ToolEvent, kept: bool, whole: bool) {
        if whole && self.line.last().is_some_and(|said| said.passing) {
            self.line.pop();
        }
        self.line.push(Said {
            event: event.clone(),
            passing: kept && event.kind == EventKind::Drag,
        });
    }

    /// The events that make the finished press again.
    pub(crate) fn end_press(&mut self) -> Vec<ToolEvent> {
        self.stepped = false;
        let line = std::mem::take(&mut self.line);
        line.into_iter().map(|said| said.event).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: EventKind, x: f64) -> ToolEvent {
        ToolEvent {
            position: Some([x, 0., 0.]),
            ..ToolEvent::new(kind)
        }
    }

    fn waiting(queue: &Queue) -> Vec<(EventKind, f64)> {
        let at = |e: &ToolEvent| e.position.unwrap()[0];
        queue.waiting.iter().map(|(_, e)| (e.kind, at(e))).collect()
    }

    #[test]
    fn a_waiting_drag_is_replaced_and_a_sent_one_is_not() {
        use EventKind::{Drag, Press, Release};
        let mut queue = Queue::default();
        for (kind, x) in [(Drag, 0.), (Press, 1.), (Drag, 2.), (Drag, 3.)] {
            queue.push(event(kind, x));
        }
        assert_eq!(waiting(&queue), [(Press, 1.), (Drag, 3.)]);
        let id = queue.next().unwrap().0;
        assert_eq!(queue.take(id).unwrap().kind, Press);
        let id = queue.next().unwrap().0;
        queue.sent(id);
        for (kind, x) in [(Drag, 4.), (Drag, 5.), (Release, 6.), (Press, 7.)] {
            queue.push(event(kind, x));
        }
        assert_eq!(
            waiting(&queue),
            [(Drag, 3.), (Drag, 5.), (Release, 6.), (Press, 7.)]
        );
    }

    #[test]
    fn a_failed_press_takes_its_drag_along() {
        use EventKind::{Drag, Press, Release};
        let mut queue = Queue::default();
        for (kind, x) in [(Press, 1.), (Drag, 2.), (Release, 3.), (Press, 4.)] {
            queue.push(event(kind, x));
        }
        let id = queue.next().unwrap().0;
        let press = queue.take(id).unwrap();
        queue.failed(&press);
        assert_eq!(waiting(&queue), [(Press, 4.)]);
        assert!(queue.holding(), "the second press is still down");
        let id = queue.next().unwrap().0;
        let press = queue.take(id).unwrap();
        queue.failed(&press);
        queue.push(event(Drag, 5.));
        assert!(queue.is_empty() && !queue.holding());
    }

    #[test]
    fn the_line_leaves_out_drags_nothing_depends_on() {
        use EventKind::{Drag, Press, Release};
        let mut queue = Queue::default();
        queue.said(&event(Press, 0.), false, true);
        queue.said(&event(Drag, 1.), true, true);
        queue.said(&event(Drag, 2.), true, true);
        // This one kept something of the drag before it.
        queue.said(&event(Drag, 3.), true, false);
        // The kit noted something here.
        queue.said(&event(Drag, 4.), false, true);
        queue.said(&event(Release, 5.), true, false);
        let at: Vec<f64> = queue
            .end_press()
            .iter()
            .map(|e| e.position.unwrap()[0])
            .collect();
        assert_eq!(at, [0., 2., 4., 5.]);
    }
}
