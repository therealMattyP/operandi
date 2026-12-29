//! Live API 4 viewport input. Built-in navigation keeps its existing priority.
use super::surfaces;
use crate::viewport::kit_tool::{InputClock, KitTool, ToolError, ToolScope, ViewSample};
use crate::{Operandi, Rect};
use eframe::egui::{self, Event, Key, PointerButton, Ui};
use operandi_core::editor::kit_request::EditGrant;
use operandi_core::kit_tool::{Start, ToolDescription, source_is_current};
use operandi_kit_api::fixture::{Reply, Response, Target};
use operandi_kit_api::identity::{RequestStamp, SurfaceId, ToolSession, ViewInstance};
use operandi_kit_api::interaction::{Button, Input, Modifiers, Pick};
use operandi_kit_host::CallbackPort;
use std::time::Instant;

pub(super) struct LiveTool {
    kit: String,
    scope: ToolScope,
    view: ViewInstance,
    session: KitTool,
    port: CallbackPort,
    grant: EditGrant,
    pending: Option<(RequestStamp, Target)>,
    pick: Option<Pick>,
    captured: bool,
}

impl LiveTool {
    pub(super) fn new(
        app: &Operandi,
        kit: String,
        port: CallbackPort,
        grant: EditGrant,
    ) -> Result<Self, String> {
        let view = ViewInstance(u64::from(app.active_view));
        let scope = ToolScope {
            generation: grant.generation,
            basis: app.editor.kit_callback_basis(),
        };
        let session = KitTool::open(
            scope,
            ToolSession(port.sequence()?.0),
            view,
            ToolDescription {
                start: Start::OnClick,
                modes: Vec::new(),
                needs_selection: false,
                handles: Vec::new(),
            },
            &app.editor.scene.selection,
        )
        .map_err(problem)?;
        Ok(Self {
            kit,
            scope,
            view,
            session,
            port,
            grant,
            pending: None,
            pick: None,
            captured: false,
        })
    }

    pub(super) fn belongs_to(&self, kit: &str) -> bool {
        self.kit == kit
    }

    pub(super) fn cancel(&mut self) {
        if let Some((_, target)) = self.pending.take() {
            self.port.cancel(&target);
        }
        self.session.cancel();
    }

    fn clock(&self, ui: &Ui) -> Result<InputClock, String> {
        Ok(InputClock {
            scope: self.scope,
            sequence: self.port.sequence()?,
            view: self.view,
            now: Instant::now(),
            frame: ui.ctx().cumulative_frame_nr(),
        })
    }

    fn pointer(
        &mut self,
        app: &Operandi,
        ui: &Ui,
        rect: Rect,
        event: &Event,
    ) -> Result<bool, String> {
        match *event {
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers,
            } if rect.contains(pos) && !modifiers.any() => {
                let surface = app.kit_pick_surface();
                let sample = ViewSample {
                    basis: self.scope.basis,
                    view: self.view,
                    camera: &app.camera,
                    rect,
                    document: &app.editor.scene,
                    surface_id: SurfaceId(self.scope.basis.snapshot.0),
                    surface: surface.as_deref(),
                };
                self.session
                    .press(
                        self.clock(ui)?,
                        &sample,
                        pos,
                        Button::Primary,
                        Modifiers::default(),
                    )
                    .map_err(problem)?;
                self.captured = true;
                Ok(true)
            }
            Event::PointerMoved(pos) if self.captured => {
                let point = local(pos, rect);
                self.session
                    .input(
                        self.clock(ui)?,
                        Input::Motion { point },
                        Modifiers::default(),
                    )
                    .map_err(problem)?;
                Ok(true)
            }
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                ..
            } if self.captured => {
                let point = local(pos, rect);
                self.session
                    .input(
                        self.clock(ui)?,
                        Input::Release {
                            point,
                            button: Button::Primary,
                        },
                        Modifiers::default(),
                    )
                    .map_err(problem)?;
                self.captured = false;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn tick(&mut self, app: &mut Operandi, ui: &Ui, rect: Rect) -> Result<bool, String> {
        let now = Instant::now();
        let frame = ui.ctx().cumulative_frame_nr();
        if let Some((stamp, _)) = self.pending.as_ref()
            && let Some(reply) = self.port.reply(*stamp)?
        {
            self.pending = None;
            let edit = self
                .session
                .receive(self.scope, now, frame, reply)
                .map_err(problem)?;
            if let Some(edit) = edit
                && matches!(edit.request.input, Input::Release { .. })
            {
                let Some(Pick::Hit {
                    source: Some(element),
                    ..
                }) = self.pick
                else {
                    return Err("Pick an editable mesh before changing its channels".into());
                };
                if edit.edit.channel.item != element.basis.item
                    || !source_is_current(
                        &app.editor.scene,
                        SurfaceId(self.scope.basis.snapshot.0),
                        element,
                    )
                {
                    return Err("Kit tool target changed".into());
                }
                let response = Response {
                    stamp: edit.request.stamp,
                    body: Reply::Tool {
                        pick: Pick::Miss,
                        draw: Vec::new(),
                        edit: Some(edit.edit),
                    },
                };
                surfaces::apply(&mut app.editor, &edit.request, response, &self.grant)?;
                return Ok(false);
            }
        }
        if self.pending.is_none()
            && let Some(input) = self.session.next()
        {
            let mut request = input.request.clone();
            if let Some(pick) = &input.pick {
                self.pick = Some(pick.clone());
                if let Input::Press { point, button } = request.input {
                    request.input = Input::PickedPress {
                        point,
                        button,
                        pick: pick.clone(),
                    };
                }
            }
            self.port.send(request.clone())?;
            self.pending = Some((request.stamp, request.target));
        }
        self.session
            .overlay(self.scope, now, frame)
            .map_err(problem)?
            .paint(&app.camera, rect, ui.painter());
        if self.pending.is_some() || self.captured {
            ui.ctx().request_repaint();
        }
        Ok(true)
    }
}

fn local(pos: egui::Pos2, rect: Rect) -> [f64; 2] {
    let offset = pos - rect.min;
    [f64::from(offset.x), f64::from(offset.y)]
}

fn problem(error: ToolError) -> String {
    format!("Kit viewport tool ended: {error:?}")
}

impl Operandi {
    pub(crate) fn cancel_kit_view_tool(&mut self) {
        if let Some(mut tool) = self.kit_pythons.adapters.tool.take() {
            tool.cancel();
        }
    }

    pub(crate) fn cancel_kit_view_capture(&mut self) {
        if self
            .kit_pythons
            .adapters
            .tool
            .as_ref()
            .is_some_and(|tool| tool.captured)
        {
            self.cancel_kit_view_tool();
        }
    }

    pub(crate) fn kit_view_tool_input(&mut self, ui: &Ui, rect: Rect, events: &mut Vec<Event>) {
        let Some(mut tool) = self.kit_pythons.adapters.tool.take() else {
            return;
        };
        if !tool.port.is_active()
            || tool.scope.basis != self.editor.kit_callback_basis()
            || self.editor.session.has_active_task()
            || self.gpu_memory.frozen
        {
            tool.cancel();
            return;
        }
        if tool.view != ViewInstance(u64::from(self.drawing_view)) {
            self.kit_pythons.adapters.tool = Some(tool);
            return;
        }
        if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            tool.cancel();
            return;
        }
        if tool.captured && (self.navigation.is_some() || ui.input(|input| input.modifiers.alt)) {
            tool.cancel();
            return;
        }
        let mut error = None;
        events.retain(|event| match tool.pointer(self, ui, rect, event) {
            Ok(used) => !used,
            Err(problem) => {
                error = Some(problem);
                false
            }
        });
        let result = error.map_or_else(|| tool.tick(self, ui, rect), Err);
        match result {
            Ok(true) => self.kit_pythons.adapters.tool = Some(tool),
            Ok(false) => tool.cancel(),
            Err(error) => {
                tool.cancel();
                self.status = error;
            }
        }
    }
}
