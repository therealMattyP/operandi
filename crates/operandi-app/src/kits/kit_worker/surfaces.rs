//! The live worker uses the same reply validators as the recorded UI fixtures.
use crate::kits::kit_widget;
use operandi_core::Editor;
use operandi_core::editor::kit_request::{EditGrant, EditRequest};
use operandi_kit_api::fixture::{ChannelEdit, Reply, Request, Response, Target};
use operandi_kit_api::identity::{KitGeneration, RequestStamp, Sequence, SnapshotBasis};
use operandi_kit_api::interaction::Input;
use operandi_kit_host::CallbackPort;

pub(crate) struct WidgetBackend {
    port: CallbackPort,
    grant: EditGrant,
    accepted_request: Option<Request>,
    pending: Vec<Request>,
    basis: Option<SnapshotBasis>,
}

impl WidgetBackend {
    pub(super) fn new(
        port: CallbackPort,
        generation: KitGeneration,
        writes_channels: bool,
    ) -> Self {
        Self {
            port,
            grant: grant(generation, writes_channels),
            accepted_request: None,
            pending: Vec::new(),
            basis: None,
        }
    }
}

pub(super) fn grant(generation: KitGeneration, writes_channels: bool) -> EditGrant {
    EditGrant {
        generation,
        packages: Default::default(),
        package_fields: Default::default(),
        builtin_channels: writes_channels,
    }
}

pub(super) fn apply(
    editor: &mut Editor,
    request: &Request,
    response: Response,
    grant: &EditGrant,
) -> Result<(), String> {
    let edit = EditRequest::from_callback(editor, request)?;
    if let Some(plan) = edit.resolve(response, grant)? {
        edit.commit(editor, grant, plan)?;
    }
    Ok(())
}

impl kit_widget::Backend for WidgetBackend {
    fn snapshot(&mut self, editor: &Editor) -> Option<SnapshotBasis> {
        let basis = editor.kit_callback_basis();
        self.basis = Some(basis);
        self.basis
    }

    fn sequence(&mut self) -> Result<Sequence, String> {
        self.port.sequence()
    }

    fn send(&mut self, request: Request) -> Result<(), String> {
        self.port.send(request.clone())?;
        self.pending.push(request);
        Ok(())
    }

    fn poll(&mut self, stamp: RequestStamp) -> Result<Option<Response>, String> {
        let Some(reply) = self.port.reply(stamp)? else {
            return Ok(None);
        };
        self.accepted_request = self
            .pending
            .iter()
            .position(|request| request.stamp == stamp)
            .map(|index| self.pending.swap_remove(index));
        Ok(Some(reply))
    }

    fn cancel(&mut self, target: Target, reason: Input) {
        self.port.cancel(&target);
        self.pending.retain(|request| request.target != target);
        self.accepted_request = None;
        if let (Some(basis), Ok(sequence)) = (self.basis, self.port.sequence()) {
            self.port.notify(Request {
                stamp: RequestStamp {
                    generation: self.grant.generation,
                    document: basis.document,
                    sequence,
                },
                basis,
                target,
                input: reason,
                modifiers: Modifiers::default(),
            });
        }
    }

    fn commit(
        &mut self,
        editor: &mut Editor,
        target: &Target,
        edit: ChannelEdit,
    ) -> Result<(), String> {
        let request = self
            .accepted_request
            .take()
            .ok_or("Missing widget request")?;
        if &request.target != target {
            return Err("Kit widget reply belongs to another surface".into());
        }
        let response = Response {
            stamp: request.stamp,
            body: Reply::Widget {
                form: Vec::new(),
                draw: Vec::new(),
                edit: Some(edit),
            },
        };
        apply(editor, &request, response, &self.grant)
    }
}

use crate::Operandi;
use operandi_core::editor::kit_events::EventKind;
use operandi_core::kit_manifest::{PanelDecl, ViewDecl};
use operandi_core::kit_panel;
use operandi_core::kits::kit_worker_package::{Interaction, WIDGET_ID};
use operandi_kit_api::identity::Subscription;
use operandi_kit_api::interaction::{Button, FormControl, Modifiers};

/// The panel and view of kit `kit`'s `[interaction]` widget, while shown.
pub(in crate::kits) fn widget_surfaces(kit: &str) -> (Option<PanelDecl>, Option<ViewDecl>) {
    let id = format!("{kit}.{WIDGET_ID}");
    (
        kit_panel::panel(&id).map(|p| p.decl),
        kit_panel::kit_view(&id).map(|v| v.decl),
    )
}

/// The kit's other panels and views: those its manifest lists.
fn manifest_surfaces(kit: &str) -> (Vec<PanelDecl>, Vec<ViewDecl>) {
    let panels = kit_panel::panels()
        .into_iter()
        .filter(|p| p.kit == kit && p.decl.id != WIDGET_ID)
        .map(|p| p.decl)
        .collect();
    let views = kit_panel::kit_views()
        .into_iter()
        .filter(|v| v.kit == kit && v.decl.id != WIDGET_ID)
        .map(|v| v.decl)
        .collect();
    (panels, views)
}

pub(super) struct Attached {
    pub generation: KitGeneration,
    pub widget: bool,
    observer: Option<Observer>,
}

struct Observer {
    subscription: Subscription,
    pending: Option<RequestStamp>,
    port: CallbackPort,
}

impl Attached {
    pub(super) fn new(
        app: &mut Operandi,
        kit: &str,
        interaction: &Interaction,
        generation: KitGeneration,
        port: CallbackPort,
        writes_channels: bool,
    ) -> Result<Self, String> {
        let observer = if interaction.events {
            let kinds = [
                EventKind::Selection,
                EventKind::SceneLoaded,
                EventKind::Time,
                EventKind::Items,
            ];
            let subscription = app.editor.subscribe_kit_events(generation, &kinds)?;
            Some(Observer {
                subscription,
                pending: None,
                port: port.clone(),
            })
        } else {
            None
        };
        if let Some(label) = &interaction.widget
            && let Err(error) = register_widget(app, kit, label, generation, port, writes_channels)
        {
            app.kit_ui.widgets.revoke(kit, generation);
            app.editor.revoke_kit_events(generation);
            return Err(error);
        }
        Ok(Self {
            generation,
            widget: interaction.widget.is_some(),
            observer,
        })
    }

    pub(super) fn detach(self, app: &mut Operandi, kit: &str) {
        app.editor.revoke_kit_events(self.generation);
        if let Some(observer) = self.observer {
            observer.port.cancel(&Target::Observe);
        }
        if self.widget {
            app.kit_ui.widgets.revoke(kit, self.generation);
            let (panels, views) = manifest_surfaces(kit);
            kit_panel::set_kit_panels(kit, kit, &panels);
            kit_panel::set_kit_views(kit, kit, &views);
        }
    }

    pub(super) fn tick(&mut self, editor: &mut Editor) -> Result<(), String> {
        if let Some(observer) = &mut self.observer {
            observer.tick(editor, self.generation)?;
        }
        Ok(())
    }
}

impl Observer {
    fn tick(&mut self, editor: &mut Editor, generation: KitGeneration) -> Result<(), String> {
        if let Some(stamp) = self.pending {
            if self.port.reply(stamp)?.is_none() {
                return Ok(());
            }
            self.pending = None;
        }
        if let Some(delivery) = editor.take_kit_events(generation, self.subscription) {
            let mut basis = editor.kit_callback_basis();
            basis.document = delivery.batch.document;
            basis.revision = delivery.batch.revision;
            let stamp = RequestStamp {
                generation,
                document: basis.document,
                sequence: self.port.sequence()?,
            };
            self.port.send(Request {
                stamp,
                basis,
                target: Target::Observe,
                modifiers: Modifiers::default(),
                input: Input::Events {
                    batch: delivery.batch,
                },
            })?;
            self.pending = Some(stamp);
        }
        Ok(())
    }
}

fn register_widget(
    app: &mut Operandi,
    kit: &str,
    label: &str,
    generation: KitGeneration,
    port: CallbackPort,
    writes_channels: bool,
) -> Result<(), String> {
    let id = format!("{kit}.{WIDGET_ID}");
    for panel in [true, false] {
        let gestures = kit_widget::Gestures {
            pointer: vec![Button::Primary],
            wheel: true,
            keys: vec![eframe::egui::Key::ArrowLeft, eframe::egui::Key::ArrowRight],
            text: false,
        };
        let initial = Reply::Widget {
            form: vec![FormControl::Label { text: label.into() }],
            draw: Vec::new(),
            edit: None,
        };
        let backend = WidgetBackend::new(port.clone(), generation, writes_channels);
        app.kit_ui.widgets.register(
            panel,
            id.clone(),
            generation,
            gestures,
            initial,
            Box::new(backend),
        )?;
    }
    let (mut panels, mut views) = manifest_surfaces(kit);
    panels.push(PanelDecl {
        id: WIDGET_ID.into(),
        label: label.into(),
        status: None,
        fields: Vec::new(),
        buttons: Vec::new(),
        images: Vec::new(),
        sections: Vec::new(),
    });
    views.push(ViewDecl {
        id: WIDGET_ID.into(),
        label: label.into(),
        image: String::new(),
        stack: None,
        info: None,
        info_keys: Vec::new(),
        region: None,
        buttons: Vec::new(),
        choices: Vec::new(),
        settings_below: false,
        navigate: false,
        shared: None,
        shared_on: None,
    });
    kit_panel::set_kit_panels(kit, label, &panels);
    kit_panel::set_kit_views(kit, label, &views);
    Ok(())
}
