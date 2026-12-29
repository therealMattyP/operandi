use super::*;
use crate::{Camera, DVec3, Operandi, Rect, Scene, View, egui, picking::Surface};
use operandi_core::{
    Mode,
    kit_tool::{Start, WorldRay, raycast, source_is_current},
};
use operandi_kit_api::{
    fixture::{Exchange, Recording},
    identity::{Revision, SurfaceId},
    interaction::{Depth, Primitive},
};

fn loom() -> Exchange {
    let recording: Recording = serde_json::from_str(include_str!(
        "../../../../../fixtures/kit-api/v1/exchanges.json"
    ))
    .unwrap();
    recording
        .exchanges
        .into_iter()
        .find(|entry| matches!(entry.request.target, Target::Tool { .. }))
        .unwrap()
}

fn clock(entry: &Exchange) -> InputClock {
    let Target::Tool { view, .. } = entry.request.target else {
        unreachable!()
    };
    InputClock {
        scope: ToolScope {
            generation: entry.request.stamp.generation,
            basis: entry.request.basis,
        },
        sequence: entry.request.stamp.sequence,
        view,
        now: Instant::now(),
        frame: 0,
    }
}

fn tool(entry: &Exchange) -> KitTool {
    let Target::Tool { session, view, .. } = entry.request.target else {
        unreachable!()
    };
    KitTool::open(
        clock(entry).scope,
        session,
        view,
        ToolDescription {
            start: Start::OnClick,
            modes: vec![Mode::Item],
            needs_selection: false,
            handles: vec![HandleId(9)],
        },
        &Selection {
            mode: Mode::Item,
            ..Selection::default()
        },
    )
    .unwrap()
}

fn block(scene: &mut Scene, translation: DVec3) -> u64 {
    scene.new_mesh().unwrap();
    let item = scene.active_mut().unwrap();
    item.mesh = operandi_core::primitive::cube_geometry(DVec3::ZERO, DVec3::splat(0.5))
        .unwrap()
        .into();
    item.transform.translation = translation;
    item.id
}

fn view() -> (Camera, Rect) {
    let camera = Camera {
        view: View::Top,
        target: DVec3::X,
        ..Camera::default()
    };
    // A nonzero viewport origin exercises the fixture's local coordinates.
    let rect = Rect::from_min_size(egui::pos2(12., 24.), egui::vec2(200., 400.));
    (camera, rect)
}

#[test]
fn loom_recorded_press_picks_anchor_and_draws_named_handle() {
    let entry = loom();
    let mut clock = clock(&entry);
    let mut tool = tool(&entry);
    let mut app = Operandi::empty();
    // A block whose top face passes through the anchor in A's recording.
    let anchor = block(&mut app.editor.scene, DVec3::new(1., -0.25, 0.));
    block(&mut app.editor.scene, DVec3::new(2., -0.25, 0.));
    let (camera, rect) = view();
    let surface = app.kit_pick_surface().unwrap();
    let sample = ViewSample {
        basis: clock.scope.basis,
        view: clock.view,
        camera: &camera,
        rect,
        document: &app.editor.scene,
        surface_id: SurfaceId(3),
        surface: Some(&surface),
    };
    let before = app.editor.scene.clone();
    let cache_builds = app.surface_cache.builds();
    tool.press(
        clock,
        &sample,
        rect.center(),
        Button::Primary,
        entry.request.modifiers,
    )
    .unwrap();
    let dispatched = tool.next().unwrap();
    assert_eq!(dispatched.request, entry.request);
    let Pick::Hit {
        item,
        position,
        normal,
        source: Some(source),
        ..
    } = dispatched.pick.clone().unwrap()
    else {
        panic!("expected a mapped block face");
    };
    assert_eq!(item.0, anchor);
    assert_eq!(source.basis.item, item);
    assert!(DVec3::from(position).abs_diff_eq(DVec3::X, 1e-8));
    assert_eq!(normal, DVec3::Y.to_array());

    let edit = tool
        .receive(clock.scope, clock.now, clock.frame, entry.reply)
        .unwrap()
        .unwrap();
    assert_eq!(edit.edit.channel.key, "loom.profile.gain");
    assert_eq!(edit.request, entry.request);
    assert!(matches!(edit.pick, Some(Pick::Hit { item, .. }) if item.0 == anchor));
    let overlay = tool.overlay(clock.scope, clock.now, clock.frame).unwrap();
    let mut gpu_edges = Vec::new();
    overlay.append_tested(&camera, rect, &mut gpu_edges);
    assert!(!gpu_edges.is_empty());
    let motion = Input::Release {
        point: sample.local(rect.center()),
        button: Button::Primary,
    };
    clock.sequence.0 += 1;
    tool.input(clock, motion, Modifiers::default()).unwrap();
    clock.sequence.0 += 1;
    tool.press(
        clock,
        &sample,
        rect.center(),
        Button::Primary,
        Modifiers::default(),
    )
    .unwrap();
    assert_eq!(
        tool.queue.back().unwrap().request.target,
        Target::Tool {
            session: tool.session,
            view: tool.view,
            handle: Some(HandleId(9)),
        }
    );
    tool.input(clock, Input::CaptureLost, Modifiers::default())
        .unwrap();
    assert!(tool.capture.is_none());
    assert!(tool.next().is_none());
    assert!(tool.overlay(clock.scope, clock.now, clock.frame).is_err());
    assert_eq!(app.editor.scene, before);
    assert!(std::sync::Arc::ptr_eq(
        &surface,
        &app.kit_pick_surface().unwrap()
    ));
    assert_eq!(app.surface_cache.builds(), cache_builds);
}

#[test]
fn loom_view_and_headless_rays_agree_on_transformed_instance_and_ignore_hidden() {
    let mut scene = Scene::default();
    let source = block(&mut scene, DVec3::new(4., 0., 0.));
    let instance = block(&mut scene, DVec3::new(1., 0., 0.));
    scene.item_mut(instance).unwrap().instance_of = Some(source);
    scene.sync_instances(None);
    let hidden = block(&mut scene, DVec3::new(1., 1., 0.));
    scene.item_mut(hidden).unwrap().visible = false;
    // Selected it would show (#2764).
    scene.selection.item = Some(source);
    let surface = Surface::new(&scene);
    let (camera, rect) = view();
    let clock = clock(&loom());
    let sample = ViewSample {
        basis: clock.scope.basis,
        view: clock.view,
        camera: &camera,
        rect,
        document: &scene,
        surface_id: SurfaceId(4),
        surface: Some(&surface),
    };
    let filter = FaceFilter::default();
    let (origin, dir) = camera.ray(rect.center(), rect);
    let ray = WorldRay::new(origin, dir, 0., camera.ortho_depth().1).unwrap();
    let hidden_faces = |item: &operandi_core::Item| {
        operandi_core::Protection::of(&item.mesh, &item.elements)
            .map_or_else(Vec::new, |protection| protection.face_hidden)
    };
    let traced = raycast(&scene, ray, filter, hidden_faces).unwrap();
    assert_eq!(traced.item, instance);
    let pick = sample.pick(rect.center(), filter);
    assert_eq!(
        pick,
        traced.to_pick(
            ray,
            sample.surface_id,
            scene.item(instance).unwrap().mesh.stamp(),
            scene.item(source).map(|item| (item.id, item.mesh.stamp())),
        )
    );
    let Pick::Hit {
        source: Some(element),
        ..
    } = pick
    else {
        panic!("expected mapped source")
    };
    assert_eq!(element.basis.item.0, source);
    assert!(source_is_current(&scene, sample.surface_id, element));
    assert_eq!(sample.pick(rect.left_top(), filter), Pick::Miss);
    assert_eq!(
        ViewSample {
            surface: None,
            ..sample
        }
        .pick(rect.center(), filter),
        Pick::Pending
    );
    scene
        .item_mut(instance)
        .unwrap()
        .elements
        .hidden
        .faces
        .insert(traced.face);
    assert!(raycast(&scene, ray, filter, hidden_faces).is_none());
    scene
        .item_mut(source)
        .unwrap()
        .mesh
        .vertices
        .push(DVec3::ZERO);
    assert!(!source_is_current(&scene, SurfaceId(4), element));
}

#[test]
fn loom_rejects_revision_changes_and_invalid_lists() {
    let entry = loom();
    let clock = clock(&entry);
    for bad_list in [false, true] {
        let mut tool = tool(&entry);
        tool.enqueue(
            clock,
            entry.request.input.clone(),
            entry.request.modifiers,
            None,
            None,
        )
        .unwrap();
        tool.next().unwrap();
        let mut response = entry.reply.clone();
        let mut current = clock.scope;
        if bad_list {
            let Reply::Tool { draw, .. } = &mut response.body else {
                unreachable!()
            };
            let mut bad_label = draw[0].clone();
            bad_label.depth = Depth::Overlay;
            bad_label.handle = None;
            bad_label.primitive = Primitive::Label {
                position: [0.; 3],
                text: "x".repeat(257),
            };
            draw.push(bad_label);
            assert_eq!(
                tool.receive(current, clock.now, clock.frame, response),
                Err(ToolError::InvalidReply)
            );
        } else {
            current.basis.revision = Revision(current.basis.revision.0 + 1);
            assert_eq!(
                tool.receive(current, clock.now, clock.frame, response),
                Err(ToolError::Stale)
            );
        }
        assert!(tool.next().is_none());
        assert!(tool.overlay(clock.scope, clock.now, clock.frame).is_err());
    }
}

#[test]
fn loom_coalesces_motion_preserves_release_and_times_out() {
    let entry = loom();
    let mut clock = clock(&entry);
    let mut tool = tool(&entry);
    tool.enqueue(clock, entry.request.input, Modifiers::default(), None, None)
        .unwrap();
    tool.capture = Some((Button::Primary, None));
    tool.next().unwrap();
    for position in [11., 12., 13.] {
        clock.sequence.0 += 1;
        tool.input(
            clock,
            Input::Motion {
                point: [position, 0.],
            },
            Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        )
        .unwrap();
    }
    clock.sequence.0 += 1;
    tool.input(
        clock,
        Input::Release {
            point: [14., 0.],
            button: Button::Primary,
        },
        Modifiers::default(),
    )
    .unwrap();
    assert!(tool.capture.is_none());
    assert!(tool.next().is_none());
    assert_eq!(tool.queue.len(), 2);
    assert_eq!(
        tool.queue[0].request.input,
        Input::Motion { point: [13., 0.] }
    );
    assert!(tool.queue[0].request.modifiers.shift);
    assert!(matches!(tool.queue[1].request.input, Input::Release { .. }));
    assert!(matches!(
        tool.overlay(clock.scope, clock.now + RELEASE_DEADLINE, clock.frame),
        Err(ToolError::Expired)
    ));
    assert!(tool.next().is_none());
}

#[test]
fn loom_overlay_paints_in_view_and_rejects_nonfinite_coordinates() {
    use operandi_kit_api::interaction::{DrawPrimitive, Space, ThemeRole};

    let (mut camera, rect) = view();
    camera.view = View::Perspective;
    let entries = vec![
        DrawPrimitive {
            space: Space::LogicalPoints,
            depth: Depth::Overlay,
            role: ThemeRole::Guide,
            handle: Some(HandleId(1)),
            color: None,
            primitive: Primitive::Line {
                start: [0., 50., 0.],
                end: [220., 50., 0.],
            },
        },
        DrawPrimitive {
            space: Space::LogicalPoints,
            depth: Depth::Overlay,
            role: ThemeRole::Handle,
            handle: Some(HandleId(2)),
            color: None,
            primitive: Primitive::Point {
                position: [55., 50., 0.],
            },
        },
        DrawPrimitive {
            space: Space::WorldMetres,
            depth: Depth::Overlay,
            role: ThemeRole::Text,
            handle: None,
            color: None,
            primitive: Primitive::Label {
                position: [1., 0., 0.],
                text: "Loom".into(),
            },
        },
    ];
    let handles = &[HandleId(1), HandleId(2)];
    let overlay = KitDraw::validate(entries.clone(), handles).unwrap();
    assert_eq!(
        overlay.handle_at(&camera, rect, rect.min + egui::vec2(55., 50.), |_, _| true),
        Some(HandleId(1))
    );
    let ctx = egui::Context::default();
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        overlay.paint(
            &camera,
            rect,
            &ctx.layer_painter(egui::LayerId::background()),
        );
    });
    assert!(
        out.shapes
            .iter()
            .filter(|shape| shape.clip_rect == rect)
            .count()
            >= 2
    );
    let mut malformed = entries;
    malformed[0].primitive = Primitive::Point {
        position: [f64::NAN, 0., 0.],
    };
    assert!(KitDraw::validate(malformed, handles).is_err());
}

#[test]
fn loom_tool_description_checks_empty_and_unsuitable_selection() {
    let description = ToolDescription {
        start: Start::Live,
        modes: vec![Mode::Polygon],
        needs_selection: true,
        handles: Vec::new(),
    };
    let mut scene = Scene::default();
    block(&mut scene, DVec3::ZERO);
    scene.selection.mode = Mode::Item;
    assert!(!description.accepts(&scene.selection));
    scene.selection.mode = Mode::Polygon;
    assert!(!description.accepts(&scene.selection));
    scene.selection.faces.push(0);
    assert!(description.accepts(&scene.selection));
}

#[test]
fn loom_generated_face_has_no_source_address() {
    let mut authored = Scene::default();
    let id = block(&mut authored, DVec3::X);
    let mut shown = authored.clone();
    shown.item_mut(id).unwrap().mesh =
        operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::splat(2.), 0)
            .unwrap()
            .into();
    let surface = Surface::new(&shown);
    let (camera, rect) = view();
    let clock = clock(&loom());
    let sample = ViewSample {
        basis: clock.scope.basis,
        view: clock.view,
        camera: &camera,
        rect,
        document: &authored,
        surface_id: SurfaceId(3),
        surface: Some(&surface),
    };
    let Pick::Hit {
        item,
        element: Some(element),
        source: None,
        ..
    } = sample.pick(rect.center(), FaceFilter::default())
    else {
        panic!("expected a generated face with no editable address");
    };
    assert_eq!(item.0, id);
    assert_eq!(
        element.basis.topology.0,
        shown.item(id).unwrap().mesh.stamp()
    );
    assert!(!source_is_current(&authored, sample.surface_id, element));
}
