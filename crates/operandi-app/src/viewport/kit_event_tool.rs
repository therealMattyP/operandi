//! A kit's event tool in the 3D views: the left button, the pointer and the
//! tool's keys become its events, and what it drew is drawn in every view.
//! What the kit answers is core's business (`editor/kit_event_tool.rs`).
use super::kit_tool::{ViewSample, draw::KitDraw, source_of};
use super::pointer_input::superseded_moves;
use super::*;
use crate::picking::Surface;
use operandi_core::Editor;
use operandi_core::kit_tool::FaceFilter;
use operandi_core::kits::kit_tool_decl::ToolLayer;
use operandi_kit_api::identity::{HandleId, SurfaceId, ViewInstance};
use operandi_kit_api::tool_event::{EventButton, EventHit, EventKind, EventRay, ToolEvent};
use std::sync::Arc;

/// What the views remember of the pointer for an event tool.
#[derive(Default)]
pub(crate) struct EventPointer {
    press: Option<Press>,
    /// Where the last `move` was, so that a still pointer sends none.
    hover: Option<Pos2>,
}

/// The press that is on.
struct Press {
    view: ViewInstance,
    /// The surface as it was then: the thing a drag makes or moves must not
    /// get in the way of its own pointer.
    surface: Arc<Surface>,
    handle: Option<HandleId>,
    /// The last event, which ends a press whose release went elsewhere.
    last: ToolEvent,
}

/// The view an event comes from.
struct Under<'a> {
    r: Rect,
    surface: Option<&'a Surface>,
}

/// The names a manifest has for its keys (`EVENT_KEYS`).
fn key_of(name: &str) -> Option<Key> {
    Some(match name {
        "enter" => Key::Enter,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "up" => Key::ArrowUp,
        "down" => Key::ArrowDown,
        "left" => Key::ArrowLeft,
        "right" => Key::ArrowRight,
        _ => return None,
    })
}

fn with_keys(event: ToolEvent, held: Modifiers) -> ToolEvent {
    ToolEvent {
        shift: held.shift,
        control: held.ctrl,
        alt: held.alt,
        command: held.mac_cmd,
        ..event
    }
}

/// What the event tool that is on drew.
fn drawing(editor: &Editor) -> Option<KitDraw> {
    editor.live_event_tool()?;
    let params = &editor.session.live.as_ref()?.params;
    let session = params.kit_event.as_ref()?;
    (!session.draw.is_empty()).then(|| KitDraw::of_event_tool(&session.draw))
}

/// The marks that what stands before them hides.
pub(super) fn add_tested(
    editor: &Editor,
    camera: &Camera,
    r: Rect,
    draw: &mut crate::gpu::WorldDraw,
) {
    if let Some(marks) = drawing(editor) {
        marks.append_tested(camera, r, &mut draw.overlay.edges);
    }
}

impl Operandi {
    /// The marks that are always in front.
    pub(super) fn draw_kit_event_tool(&self, painter: &Painter, r: Rect) {
        if let Some(marks) = drawing(&self.editor) {
            marks.paint(&self.camera, r, painter);
        }
    }

    fn event_view(&self) -> ViewInstance {
        ViewInstance(u64::from(self.drawing_view))
    }

    fn event_pointer(&mut self) -> &mut EventPointer {
        &mut self.kit_pythons.adapters.event_pointer
    }

    /// Takes the events that are the tool's out of `events`. Alt and the
    /// other buttons stay what they are with any tool.
    pub(super) fn kit_event_tool_input(&mut self, ui: &Ui, r: Rect, events: &mut Vec<Event>) {
        if self.editor.live_event_tool().is_none() {
            *self.event_pointer() = EventPointer::default();
            return;
        }
        if self.gpu_memory.frozen {
            return;
        }
        let superseded = superseded_moves(events);
        let mut index = 0;
        events.retain(|event| {
            let newest = !superseded[index];
            index += 1;
            !self.kit_event_of(event, newest, ui.input(|i| i.modifiers), r)
        });
        let mine = self
            .kit_pythons
            .adapters
            .event_pointer
            .press
            .as_ref()
            .is_some_and(|press| press.view == self.event_view());
        if mine && !ui.input(|i| i.pointer.any_down()) {
            self.end_kit_event_press();
        }
        self.kit_event_hover(ui, r);
    }

    /// Whether the event was the tool's. Only the `newest` move of a frame
    /// is worth asking the kit about.
    fn kit_event_of(&mut self, event: &Event, newest: bool, held: Modifiers, r: Rect) -> bool {
        match *event {
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers,
            } if r.contains(pos) && !modifiers.alt && self.navigation.is_none() => {
                self.kit_event_press(pos, modifiers, r);
                true
            }
            Event::PointerMoved(pos) => {
                let view = self.event_view();
                let press = self.event_pointer().press.take_if(|p| p.view == view);
                let Some(press) = press else { return false };
                if newest {
                    self.kit_event_drag(EventKind::Drag, press, (pos, held), r);
                } else {
                    self.event_pointer().press = Some(press);
                }
                true
            }
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers,
            } => {
                let view = self.event_view();
                let press = self.event_pointer().press.take_if(|p| p.view == view);
                let Some(press) = press else { return false };
                self.kit_event_drag(EventKind::Release, press, (pos, modifiers), r);
                self.event_pointer().press = None;
                self.release_kit_event_snap();
                true
            }
            _ => false,
        }
    }

    fn kit_event_press(&mut self, pos: Pos2, held: Modifiers, r: Rect) {
        let surface = self.pick_surface();
        let under = Under {
            r,
            surface: Some(&surface),
        };
        let handle = drawing(&self.editor).and_then(|marks| {
            let sample = self.kit_event_sample(&under);
            let visible = |at, depth| sample.visible(at, depth);
            marks.handle_at(&self.camera, r, pos, visible)
        });
        // The points a drag can snap to are looked up once per press.
        self.snap_session = Default::default();
        let event = self.kit_event_at(EventKind::Press, pos, &under);
        let event = with_keys(
            ToolEvent {
                button: Some(EventButton::Left),
                handle: handle.map(|id| id.0),
                ..event
            },
            held,
        );
        self.event_pointer().hover = None;
        self.event_pointer().press = Some(Press {
            view: self.event_view(),
            surface,
            handle,
            last: event.clone(),
        });
        self.send_kit_event(event);
    }

    /// A drag of `press`, or its release.
    fn kit_event_drag(
        &mut self,
        kind: EventKind,
        mut press: Press,
        (pos, held): (Pos2, Modifiers),
        r: Rect,
    ) {
        let under = Under {
            r,
            surface: Some(&*press.surface),
        };
        let event = self.kit_event_at(kind, pos, &under);
        let event = with_keys(
            ToolEvent {
                button: Some(EventButton::Left),
                handle: press.handle.map(|id| id.0),
                ..event
            },
            held,
        );
        // A hand that is still says nothing new.
        let still = kind == EventKind::Drag && event.screen == press.last.screen;
        press.last = event.clone();
        self.event_pointer().press = Some(press);
        if !still {
            self.send_kit_event(event);
        }
    }

    /// Lets go of a press whose release no view saw.
    pub(super) fn end_kit_event_press(&mut self) {
        if let Some(press) = self.event_pointer().press.take() {
            self.release_kit_event_snap();
            self.send_kit_event(ToolEvent {
                kind: EventKind::Release,
                ..press.last
            });
        }
    }

    fn release_kit_event_snap(&mut self) {
        self.snap_session = Default::default();
        self.snap_marker = None;
        self.snap_reticle = None;
    }

    /// A tool that asked for it hears the pointer move over a view with no
    /// button down.
    fn kit_event_hover(&mut self, ui: &Ui, r: Rect) {
        let hears = self
            .editor
            .live_event_tool()
            .is_some_and(|tool| tool.info().decl.hover);
        if !hears || self.navigation.is_some() || self.event_pointer().press.is_some() {
            return;
        }
        let (at, down, held) = ui.input(|i| {
            let pointer = &i.pointer;
            (pointer.hover_pos(), pointer.any_down(), i.modifiers)
        });
        let Some(at) = at.filter(|at| r.contains(*at) && !down) else {
            return;
        };
        if self.event_pointer().hover == Some(at) {
            return;
        }
        // Still being made for a big scene: the next frame asks again.
        let Some(surface) = self.kit_pick_surface() else {
            ui.ctx().request_repaint();
            return;
        };
        self.event_pointer().hover = Some(at);
        let under = Under {
            r,
            surface: Some(&*surface),
        };
        let event = self.kit_event_at(EventKind::Move, at, &under);
        self.send_kit_event(with_keys(event, held));
    }

    /// The keys the tool asked for, over a 3D view.
    pub(crate) fn kit_event_keys(&mut self, ctx: &Context) -> bool {
        let Some(tool) = self.editor.live_event_tool() else {
            return false;
        };
        let keys = &tool.info().decl.keys;
        // Over a list, Delete is about the list.
        let over_view = ctx
            .pointer_hover_pos()
            .is_some_and(|at| self.viewport_rect.contains(at));
        if keys.is_empty() || !over_view || self.event_pointer().press.is_some() {
            return false;
        }
        let mut heard = false;
        for name in keys {
            let Some(key) = key_of(name) else { continue };
            while ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                heard = true;
                self.send_kit_event(ToolEvent {
                    key: Some(name.clone()),
                    ..ToolEvent::new(EventKind::Key)
                });
            }
        }
        if heard {
            ctx.request_repaint();
        }
        heard
    }

    fn send_kit_event(&mut self, event: ToolEvent) {
        if let Err(problem) = self.editor.kit_event(event) {
            self.status = problem;
        }
    }

    fn kit_event_sample<'a>(&'a self, under: &Under<'a>) -> ViewSample<'a> {
        let basis = self.editor.kit_callback_basis();
        ViewSample {
            basis,
            view: self.event_view(),
            camera: &self.camera,
            rect: under.r,
            document: &self.editor.scene,
            surface_id: SurfaceId(basis.snapshot.0),
            surface: under.surface,
        }
    }

    /// Everything under the pointer at `pos`.
    fn kit_event_at(&mut self, kind: EventKind, pos: Pos2, under: &Under<'_>) -> ToolEvent {
        let (origin, direction) = self.camera.ray(pos, under.r);
        let hit = self.kit_event_hit(pos, under);
        let centre = self.workplane_center();
        let plane = self.work_point(pos, under.r, self.actual_plane(), centre);
        let raw = hit.map(|hit| DVec3::from(hit.position)).or(plane);
        let snaps = kind != EventKind::Move
            && self
                .editor
                .live_event_tool()
                .is_some_and(|tool| tool.info().decl.uses(ToolLayer::Snapping));
        let snapped = raw
            .filter(|_| snaps)
            .and_then(|raw| self.snap_draw_point(raw, &[], &[], None, under.r));
        let screen = pos - under.r.min;
        ToolEvent {
            position: snapped.or(raw).map(|p| p.to_array()),
            snapped: snapped.map(|p| p.to_array()),
            hit,
            plane: plane.map(|p| p.to_array()),
            ray: Some(EventRay {
                origin: origin.to_array(),
                direction: direction.to_array(),
            }),
            screen: Some([f64::from(screen.x), f64::from(screen.y)]),
            ..ToolEvent::new(kind)
        }
    }

    fn kit_event_hit(&self, pos: Pos2, under: &Under<'_>) -> Option<EventHit> {
        let ray = self.kit_event_sample(under).ray(pos)?;
        let filter = FaceFilter {
            selectable_only: true,
            ..FaceFilter::default()
        };
        let scene = &self.editor.scene;
        let (hit, stamp) = under.surface?.kit_face(scene, ray, filter)?;
        Some(EventHit {
            item: hit.item,
            polygon: source_of(scene, hit.item, stamp).map(|_| hit.face),
            position: (ray.origin() + ray.direction() * hit.distance).to_array(),
            normal: hit.normal.to_array(),
        })
    }
}
