//! Pull-based, read-only delivery after the editor publishes a document change.
use crate::{Command, Editor, Result, Scene};
use operandi_kit_api::event::{Cause, Event, EventBatch};
use operandi_kit_api::identity::{
    Document, ItemId, KitGeneration, Revision, Sequence, Subscription,
};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Per-document observer limits. Oversized comparisons also produce Resync.
const MAX_SUBSCRIPTIONS: usize = 32;
const MAX_BATCHES: usize = 16;
const MAX_ITEM_IDS: usize = 256;
const MAX_ITEM_SCAN: usize = 16_384;
static NEXT_SUBSCRIPTION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Selection,
    SceneLoaded,
    Time,
    Items,
}

#[derive(Clone, PartialEq)]
struct Observer {
    generation: KitGeneration,
    kinds: Vec<EventKind>,
    pending: VecDeque<Queued>,
}

#[derive(Clone, PartialEq)]
struct Queued {
    batch: EventBatch,
    scene: Arc<Scene>,
}

#[derive(Clone, Default, PartialEq)]
pub struct Observers {
    sequence: u64,
    observers: BTreeMap<Subscription, Observer>,
}

pub(crate) struct BeforeDispatch {
    scene: Scene,
    cause: Cause,
    in_gesture: bool,
    mark: u64,
}

/// A delivery lends only read access. The host expires it when the callback
/// returns. Resync lends the current scene, and ordinary batches share the
/// immutable publication snapshot.
pub struct Delivery {
    pub batch: EventBatch,
    scene: Arc<Scene>,
}

impl Delivery {
    pub fn scene(&self) -> &Scene {
        &self.scene
    }
}

impl Editor {
    pub fn subscribe_kit_events(
        &mut self,
        generation: KitGeneration,
        kinds: &[EventKind],
    ) -> Result<Subscription> {
        if kinds.is_empty() || kinds.len() > 4 {
            return Err("Select kit event kinds to observe".into());
        }
        self.synchronize_identities()?;
        let observers = self.kit_observers.get_or_insert_with(Box::default);
        if observers.observers.len() >= MAX_SUBSCRIPTIONS {
            return Err("Too many kit subscriptions on this document".into());
        }
        let id = Subscription(
            NEXT_SUBSCRIPTION
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .map_err(|_| "Kit subscription budget exhausted")?,
        );
        observers.observers.insert(
            id,
            Observer {
                generation,
                kinds: kinds.to_vec(),
                pending: VecDeque::new(),
            },
        );
        Ok(id)
    }

    pub fn unsubscribe_kit_events(&mut self, generation: KitGeneration, sub: Subscription) -> bool {
        let Some(observers) = self.kit_observers.as_mut() else {
            return false;
        };
        if observers
            .observers
            .get(&sub)
            .is_none_or(|observer| observer.generation != generation)
        {
            return false;
        }
        observers.observers.remove(&sub);
        true
    }

    pub fn revoke_kit_events(&mut self, generation: KitGeneration) {
        if let Some(observers) = self.kit_observers.as_mut() {
            observers
                .observers
                .retain(|_, observer| observer.generation != generation);
        }
    }

    /// The load owner calls this once after publishing the replacement.
    pub fn kit_scene_loaded(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        if let Some(observers) = self.kit_observers.as_mut() {
            for observer in observers.observers.values_mut() {
                observer.pending.clear();
            }
        }
        self.publish_kit_events(Cause::Load, vec![Event::SceneLoaded]);
    }

    pub fn take_kit_events(
        &mut self,
        generation: KitGeneration,
        sub: Subscription,
    ) -> Option<Delivery> {
        if self.session.dispatch_depth != 0 {
            return None;
        }
        let observer = self.kit_observers.as_mut()?.observers.get_mut(&sub)?;
        if observer.generation != generation {
            return None;
        }
        let Queued { batch, scene } = observer.pending.pop_front()?;
        Some(Delivery { batch, scene })
    }

    pub(crate) fn kit_gesture_open(&self) -> bool {
        self.selection_start.is_some() || self.session.has_active_task()
    }

    pub(crate) fn kit_event_before(&self, command: &Command) -> Option<BeforeDispatch> {
        if self.session.dispatch_depth != 0
            || self
                .kit_observers
                .as_ref()
                .is_none_or(|observers| observers.observers.is_empty())
        {
            return None;
        }
        Some(BeforeDispatch {
            scene: self.scene.clone(),
            cause: match command {
                Command::Undo => Cause::Undo,
                Command::Redo => Cause::Redo,
                _ => Cause::Edit,
            },
            in_gesture: self.kit_gesture_open(),
            mark: self.history.history_mark,
        })
    }

    pub(crate) fn kit_event_after(&mut self, before: BeforeDispatch) {
        let (events, scene) = if before.in_gesture || self.kit_gesture_open() {
            let Some(step) = self
                .history
                .undo
                .last()
                .filter(|step| step.mark > before.mark)
            else {
                return;
            };
            (differences(&step.before, &step.after), step.after.clone())
        } else {
            (differences(&before.scene, &self.scene), self.scene.clone())
        };
        let cause = if events == [Event::TimeChanged] && before.cause == Cause::Edit {
            Cause::Time
        } else {
            before.cause
        };
        self.queue_kit_events(cause, events, scene);
    }

    pub(crate) fn publish_kit_events(&mut self, cause: Cause, events: Vec<Event>) {
        let published = self
            .session
            .live
            .as_ref()
            .map_or(&self.scene, |live| &live.base);
        self.queue_kit_events(cause, events, published.clone());
    }

    fn queue_kit_events(&mut self, cause: Cause, events: Vec<Event>, snapshot: Scene) {
        if events.is_empty() {
            return;
        }
        let Some(observers) = self.kit_observers.as_mut() else {
            return;
        };
        observers.sequence = observers.sequence.saturating_add(1);
        let batch = EventBatch {
            document: Document(self.identities.epoch),
            sequence: Sequence(observers.sequence),
            revision: Revision(self.revision),
            cause,
            events,
        };
        let mut scene = None;
        for observer in observers.observers.values_mut() {
            observer.push(&batch, || {
                scene
                    .get_or_insert_with(|| Arc::new(snapshot.clone()))
                    .clone()
            });
        }
    }
}

impl Observer {
    fn push(&mut self, batch: &EventBatch, scene: impl FnOnce() -> Arc<Scene>) {
        let events: Vec<_> = batch
            .events
            .iter()
            .filter(|event| match event {
                Event::SelectionChanged => self.kinds.contains(&EventKind::Selection),
                Event::SceneLoaded => self.kinds.contains(&EventKind::SceneLoaded),
                Event::TimeChanged => self.kinds.contains(&EventKind::Time),
                Event::ItemAdded { .. } | Event::ItemRemoved { .. } => {
                    self.kinds.contains(&EventKind::Items)
                }
                Event::Resync => self.kinds.contains(&EventKind::Items),
            })
            .cloned()
            .collect();
        if events.is_empty() {
            return;
        }
        let mut next = EventBatch {
            events,
            ..batch.clone()
        };
        let tail = self.pending.back();
        if next.events.contains(&Event::Resync)
            || self.pending.len() == MAX_BATCHES
            || tail.is_some_and(|last| last.batch.events == [Event::Resync])
        {
            self.pending.clear();
            next.events = vec![Event::Resync];
        } else if matches!(
            next.events.as_slice(),
            [Event::SelectionChanged | Event::TimeChanged]
        ) && tail.is_some_and(|last| last.batch.events == next.events)
        {
            self.pending.pop_back();
        }
        self.pending.push_back(Queued {
            scene: scene(),
            batch: next,
        });
    }
}

fn differences(before: &Scene, after: &Scene) -> Vec<Event> {
    let mut events = Vec::new();
    if before.selection != after.selection {
        events.push(Event::SelectionChanged);
    }
    if before.time.current != after.time.current {
        events.push(Event::TimeChanged);
    }
    let touched = after.items.changed_since(&before.items);
    if touched == Some(&[]) {
        return events;
    }
    if touched.is_none() && before.items.len().max(after.items.len()) > MAX_ITEM_SCAN {
        events.push(Event::Resync);
        return events;
    }
    let removed = missing_items(before, after, touched);
    let added = missing_items(after, before, touched);
    if removed.len() + added.len() > MAX_ITEM_IDS {
        events.push(Event::Resync);
        return events;
    }
    if !removed.is_empty() {
        events.push(Event::ItemRemoved { items: removed });
    }
    if !added.is_empty() {
        events.push(Event::ItemAdded { items: added });
    }
    events
}

fn missing_items(source: &Scene, other: &Scene, touched: Option<&[u32]>) -> Vec<ItemId> {
    let (indexes, range) =
        touched.map_or((&[][..], 0..source.items.len()), |touched| (touched, 0..0));
    indexes
        .iter()
        .map(|&i| i as usize)
        .chain(range)
        .filter_map(|i| source.items.get(i))
        .filter(|item| other.item(item.id).is_none())
        .take(MAX_ITEM_IDS + 1)
        .map(|item| ItemId(item.id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time_tick::Tick;

    const GENERATION: KitGeneration = KitGeneration(4);

    #[test]
    fn kit_edit_events_report_publication_and_undo_tombstones_in_order() {
        let mut editor = Editor::default();
        let sub = editor
            .subscribe_kit_events(
                GENERATION,
                &[EventKind::Items, EventKind::SceneLoaded, EventKind::Time],
            )
            .unwrap();
        editor.kit_scene_loaded();
        editor.dispatch(Command::NewMesh).unwrap();
        let id = ItemId(editor.scene.active().unwrap().id);
        editor.dispatch(Command::Undo).unwrap();
        editor.dispatch(Command::Redo).unwrap();
        editor
            .set_current_time(Tick::from_seconds(1.0), false)
            .unwrap();
        let expected = [
            (Cause::Load, Event::SceneLoaded, false),
            (Cause::Edit, Event::ItemAdded { items: vec![id] }, true),
            (Cause::Undo, Event::ItemRemoved { items: vec![id] }, false),
            (Cause::Redo, Event::ItemAdded { items: vec![id] }, true),
            (Cause::Time, Event::TimeChanged, true),
        ];
        for (batch_index, (cause, event, has_item)) in expected.into_iter().enumerate() {
            let delivery = editor.take_kit_events(GENERATION, sub).unwrap();
            assert_eq!(delivery.batch.cause, cause);
            assert_eq!(delivery.batch.events, [event]);
            assert_eq!(delivery.batch.sequence, Sequence(batch_index as u64 + 1));
            assert_eq!(delivery.scene().item(id.0).is_some(), has_item);
        }
        assert!(editor.take_kit_events(GENERATION, sub).is_none());
    }

    #[test]
    fn kit_edit_events_resync_a_stalled_subscriber_and_revoke_its_generation() {
        let mut editor = Editor::default();
        let sub = editor
            .subscribe_kit_events(GENERATION, &[EventKind::Items])
            .unwrap();
        for _ in 0..=MAX_BATCHES {
            editor.dispatch(Command::NewMesh).unwrap();
        }
        let delivery = editor.take_kit_events(GENERATION, sub).unwrap();
        assert_eq!(delivery.batch.events, [Event::Resync]);
        assert_eq!(delivery.scene().items.len(), MAX_BATCHES + 1);
        editor.dispatch(Command::NewMesh).unwrap();
        assert!(editor.take_kit_events(KitGeneration(5), sub).is_none());
        editor.revoke_kit_events(GENERATION);
        assert!(editor.take_kit_events(GENERATION, sub).is_none());
    }
}
