//! Gesture expectations established against the original UV input handler.
use super::*;
use crate::tests::{PLATFORM_CMD, pointer};

struct UvInput {
    app: Operandi,
    ctx: Context,
    uv: UvView,
}

impl UvInput {
    fn new() -> Self {
        let mut app = Operandi::empty();
        app.run(Command::NewMesh);
        let mut mesh = speed_tests::big_uv_grid(2);
        for (face, row) in mesh
            .faces
            .iter()
            .zip(mesh.uv_maps.get_mut("Texture").unwrap())
        {
            for (&vertex, corner) in face.vertices.iter().zip(row) {
                *corner = Some(DVec2::new((vertex % 3) as f64, (vertex / 3) as f64) / 4.);
            }
        }
        app.editor.scene.active_mut().unwrap().mesh = mesh.into();
        app.run(Command::Mode(Mode::Polygon));
        app.input_preferences.options.smooth_navigation = false;
        app.snapping.enabled = false;
        let mut input = Self {
            app,
            ctx: Context::default(),
            uv: UvView::default(),
        };
        input.frame(Modifiers::NONE, vec![]);
        input
    }

    fn frame(&mut self, modifiers: Modifiers, events: Vec<Event>) {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 480.))),
            events,
            modifiers,
            ..Default::default()
        };
        let _ = self.ctx.run(raw, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
                self.uv.rect = rect;
                self.app.uv_view_input(ui, &response, rect, &mut self.uv);
            });
        });
    }

    fn screen(&self, u: f64, v: f64) -> Pos2 {
        self.uv.to_screen(self.uv.rect, DVec2::new(u, v))
    }

    fn faces(&self) -> &[u32] {
        &self.app.editor.scene.selection.faces
    }

    fn corner(&self, face: usize, corner: usize) -> DVec2 {
        self.app.editor.scene.active().unwrap().mesh.uv_maps["Texture"][face][corner].unwrap()
    }

    fn press(&mut self, at: Pos2, button: PointerButton, modifiers: Modifiers) {
        self.frame(modifiers, vec![Event::PointerMoved(at)]);
        self.frame(modifiers, vec![button_event(at, button, true, modifiers)]);
    }

    fn release(&mut self, at: Pos2, button: PointerButton, modifiers: Modifiers) {
        self.frame(modifiers, vec![button_event(at, button, false, modifiers)]);
    }
}

fn button_event(pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers,
    }
}

fn assert_uv(actual: DVec2, expected: DVec2) {
    assert!(
        (actual - expected).length() < 1e-9,
        "{actual} != {expected}"
    );
}

#[test]
fn uv_input_selects_on_click_and_rectangle_release() {
    let mut input = UvInput::new();
    let at = input.screen(0.375, 0.125);
    input.press(at, PointerButton::Primary, Modifiers::NONE);
    assert!(input.faces().is_empty());
    input.release(at, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(input.faces(), &[1]);

    input.app.lasso_style = lasso::Style::Rectangle;
    let from = input.screen(-0.05, -0.05);
    let to = input.screen(0.27, 0.27);
    input.press(from, PointerButton::Secondary, Modifiers::NONE);
    input.frame(Modifiers::NONE, vec![Event::PointerMoved(to)]);
    assert!(matches!(&input.uv.drag, Some(Drag::Lasso { path }) if path == &[from, to]));
    assert_eq!(input.faces(), &[1]);
    input.release(to, PointerButton::Secondary, Modifiers::NONE);
    assert_eq!(input.faces(), &[0]);
    assert!(input.uv.drag.is_none());
}

#[test]
fn uv_input_pans_and_zooms_about_the_wheel_pointer() {
    let mut input = UvInput::new();
    let start = input.screen(0.5, 0.5);
    let middle = start + vec2(30., 15.);
    let end = start + vec2(60., 30.);
    input.press(start, PointerButton::Primary, Modifiers::ALT);
    input.frame(Modifiers::ALT, vec![Event::PointerMoved(middle)]);
    assert!(matches!(input.uv.drag, Some(Drag::Pan { last }) if last == middle));
    assert_uv(input.uv.center, DVec2::new(0.4, 0.55));
    input.frame(
        Modifiers::ALT,
        vec![
            Event::PointerMoved(end),
            pointer(end, false, Modifiers::ALT),
        ],
    );
    assert_uv(input.uv.center, DVec2::new(0.3, 0.6));
    assert!(input.uv.drag.is_none());
    assert_eq!(input.uv.zoom, 300.);

    let at = input.screen(0.2, 0.4);
    let anchor = input.uv.to_uv(input.uv.rect, at);
    input.frame(
        Modifiers::NONE,
        vec![
            Event::PointerMoved(at),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., 40.),
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert_eq!(input.uv.zoom, 300. * 0.2_f64.exp());
    assert_uv(input.uv.to_uv(input.uv.rect, at), anchor);
    assert!(input.faces().is_empty());
}

#[test]
fn maya_uv_zoom_and_tumble_leave_selection_alone() {
    let mut input = UvInput::new();
    input.app.input_preferences.navigation = NavigationPreset::Maya;
    let start = input.screen(0.125, 0.125);
    let end = start + vec2(60., 20.);
    let anchor = input.uv.to_uv(input.uv.rect, start);
    let center = input.uv.center;
    let zoom = input.uv.zoom;
    input.press(start, PointerButton::Primary, Modifiers::ALT);
    input.frame(Modifiers::ALT, vec![Event::PointerMoved(end)]);
    assert!(matches!(input.uv.drag, Some(Drag::Nothing)));
    input.release(end, PointerButton::Primary, Modifiers::ALT);
    assert_eq!(input.uv.center, center);
    assert_eq!(input.uv.zoom, zoom);

    input.press(start, PointerButton::Secondary, Modifiers::ALT);
    input.frame(Modifiers::ALT, vec![Event::PointerMoved(end)]);
    assert!(matches!(input.uv.drag, Some(Drag::Zoom { .. })));
    input.release(end, PointerButton::Secondary, Modifiers::ALT);
    assert!(input.uv.zoom > zoom);
    assert_uv(input.uv.to_uv(input.uv.rect, start), anchor);
    assert!(input.faces().is_empty());
    assert!(!egui::Popup::is_any_open(&input.ctx));
}

#[test]
fn custom_uv_pan_uses_the_edited_chord() {
    use crate::settings::mouse_map::{ACTIONS, Button, MouseChord, MouseMap};

    let mut input = UvInput::new();
    let mut map = MouseMap::default();
    let pan = ACTIONS
        .iter()
        .position(|(kind, _)| *kind == NavigationKind::Pan)
        .unwrap();
    map.0[pan] = Some(MouseChord {
        button: Button::Left,
        shift: true,
        ctrl: false,
        alt: false,
    });
    input.app.input_preferences.navigation = NavigationPreset::Custom(map);
    let start = input.screen(0.125, 0.125);
    let end = start + vec2(60., 30.);
    input.press(start, PointerButton::Primary, Modifiers::SHIFT);
    input.release(start, PointerButton::Primary, Modifiers::SHIFT);
    assert!(input.faces().is_empty());

    input.press(start, PointerButton::Primary, Modifiers::SHIFT);
    input.frame(Modifiers::SHIFT, vec![Event::PointerMoved(end)]);
    assert!(matches!(input.uv.drag, Some(Drag::Pan { .. })));
    input.release(end, PointerButton::Primary, Modifiers::SHIFT);
    assert_uv(input.uv.center, DVec2::new(0.3, 0.6));
    assert!(input.faces().is_empty());

    let start = input.screen(0.125, 0.125);
    input.press(start, PointerButton::Primary, Modifiers::NONE);
    input.release(start, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(input.faces(), &[0]);
}

#[test]
fn uv_input_commits_move_and_box_transform_drags() {
    for tool in [Tool::Move, Tool::UvBoxTransform] {
        let mut input = UvInput::new();
        input.app.editor.scene.selection.faces = vec![0].into();
        input.app.run(Command::Activate(tool));
        let start = input.screen(0.075, 0.075);
        let middle = start + vec2(30., 15.);
        let end = start + vec2(60., 30.);
        let far_corner = input.corner(3, 2);
        input.press(start, PointerButton::Primary, PLATFORM_CMD);
        input.frame(PLATFORM_CMD, vec![Event::PointerMoved(middle)]);
        match tool {
            Tool::Move => assert!(matches!(input.uv.drag, Some(Drag::Tool { .. }))),
            _ => assert!(matches!(input.uv.drag, Some(Drag::Boxed { .. }))),
        }
        assert_uv(input.corner(0, 0), DVec2::new(0.1, 0.));
        assert!(input.app.pointer_held);
        input.frame(
            PLATFORM_CMD,
            vec![Event::PointerMoved(end), pointer(end, false, PLATFORM_CMD)],
        );
        assert!(input.uv.drag.is_none());
        assert!(!input.app.pointer_held);
        assert!(!input.app.editor.session.tweak_held);
        assert_uv(input.corner(0, 0), DVec2::new(0.2, 0.));
        assert_uv(input.corner(3, 2), far_corner);
        assert_eq!(input.faces(), &[0]);
        let live = input.app.editor.session.live.as_ref().unwrap();
        assert_eq!(live.base, input.app.editor.scene);
    }
}

#[test]
fn uv_input_drags_a_clicked_element_move_handle() {
    let mut input = UvInput::new();
    input.app.run(Command::Mode(Mode::Vertex));
    input.app.run(Command::Activate(Tool::Tweak));
    let start = input.screen(0., 0.);
    let end = start + vec2(30., -15.);
    input.press(start, PointerButton::Primary, Modifiers::NONE);
    input.release(start, PointerButton::Primary, Modifiers::NONE);
    let grab = input.uv.tweak_clicked.expect("clicked UV point");
    assert!(matches!(
        grab.element,
        operandi_core::TweakElement::Vertex(_)
    ));

    input.press(start, PointerButton::Primary, Modifiers::NONE);
    input.frame(Modifiers::NONE, vec![Event::PointerMoved(end)]);
    assert!(matches!(&input.uv.drag, Some(Drag::Tweak { grab: held, .. }) if *held == grab));
    assert!(input.app.pointer_held);
    assert_uv(input.corner(0, 0), DVec2::new(0.1, 0.05));
    input.release(end, PointerButton::Primary, Modifiers::NONE);
    assert!(input.uv.drag.is_none());
    assert!(!input.app.pointer_held);
    assert_eq!(input.uv.tweak_clicked, Some(grab));
    assert_uv(input.corner(0, 0), DVec2::new(0.1, 0.05));
}

/// UVS-1 §4 Navigation: Alt+drag pans and Ctrl/Cmd+Alt+drag zooms with a
/// tool on too; the tool leaves the UVs alone (Greg, 2026-12-17: the view
/// couldn't move while a tool was on).
#[test]
fn uv_alt_drag_navigates_with_a_tool_on() {
    for tool in [
        Tool::Move,
        Tool::Rotate,
        Tool::EdgeSlide,
        Tool::Bend,
        Tool::Smooth,
    ] {
        let mut input = UvInput::new();
        input.app.editor.scene.selection.faces = vec![0].into();
        input.app.run(Command::Activate(tool));
        // Smooth previews as it starts; compare against that.
        input.frame(Modifiers::NONE, vec![]);
        let uvs = input.app.editor.scene.active().unwrap().mesh.uv_maps["Texture"].clone();
        let start = input.screen(0.3, 0.3);
        let end = start + vec2(60., 30.);
        input.press(start, PointerButton::Primary, Modifiers::ALT);
        input.frame(Modifiers::ALT, vec![Event::PointerMoved(end)]);
        assert!(
            matches!(input.uv.drag, Some(Drag::Pan { .. })),
            "{tool:?}: {:?}",
            input.uv.drag.as_ref().map(std::mem::discriminant)
        );
        input.release(end, PointerButton::Primary, Modifiers::ALT);
        assert_uv(input.uv.center, DVec2::new(0.3, 0.6));

        let zoom = input.uv.zoom;
        let zoom_mods = Modifiers::ALT | PLATFORM_CMD;
        input.press(start, PointerButton::Primary, zoom_mods);
        input.frame(zoom_mods, vec![Event::PointerMoved(end)]);
        input.release(end, PointerButton::Primary, zoom_mods);
        assert!(input.uv.zoom > zoom, "{tool:?}");

        let mesh = &input.app.editor.scene.active().unwrap().mesh;
        assert_eq!(mesh.uv_maps["Texture"], uvs, "{tool:?}");
        assert_eq!(
            input.app.editor.session.live.as_ref().map(|l| l.tool),
            Some(tool)
        );
    }
}

/// UVT-132: a Linear falloff's Start and End drag in U and V in a UV view,
/// as one falloff undo step, and Auto Size fits the UV selection, not the
/// 3D mesh (Greg, 2026-12-17: falloffs couldn't be placed in UV).
#[test]
fn uv_linear_falloff_handles_drag_and_fit_in_uv() {
    let mut input = UvInput::new();
    input.app.editor.scene.selection.faces = vec![1].into();
    input.app.run(Command::Activate(Tool::Move));
    input.app.execute("Falloff Linear");
    input.frame(Modifiers::NONE, vec![]);
    let Some(Falloff::Linear(before)) = input.app.editor.spatial_falloff else {
        panic!("no Linear falloff: {}", input.app.status);
    };

    // Drag End from its spot by (+0.1, +0.05) in UV.
    let end = input.screen(before.end.x, before.end.y);
    let to = input.screen(before.end.x + 0.1, before.end.y + 0.05);
    let uvs = input.app.editor.scene.active().unwrap().mesh.uv_maps["Texture"].clone();
    input.press(end, PointerButton::Primary, Modifiers::NONE);
    input.frame(Modifiers::NONE, vec![Event::PointerMoved(to)]);
    assert!(matches!(input.uv.drag, Some(Drag::FalloffHandle { .. })));
    input.release(to, PointerButton::Primary, Modifiers::NONE);
    let Some(Falloff::Linear(after)) = input.app.editor.spatial_falloff else {
        panic!("falloff lost");
    };
    assert_eq!(after.start, before.start);
    assert!((after.end - before.end - glam::DVec3::new(0.1, 0.05, 0.)).length() < 1e-9);
    // The handle drag moved no UVs.
    let mesh = &input.app.editor.scene.active().unwrap().mesh;
    assert_eq!(mesh.uv_maps["Texture"], uvs);
    input.app.run(Command::Undo);
    assert_eq!(
        input.app.editor.spatial_falloff,
        Some(Falloff::Linear(before))
    );

    // Auto Size U: polygon 1's UVs span U 0.25..0.5, V 0..0.25.
    crate::deformers::falloff_panel::auto_size_layer(&mut input.app, 0, Some(0));
    let Some(Falloff::Linear(fit)) = input.app.editor.spatial_falloff else {
        panic!("falloff lost: {}", input.app.status);
    };
    assert!(
        (fit.start.truncate() - DVec2::new(0.25, 0.125)).length() < 1e-9,
        "{fit:?}"
    );
    assert!(
        (fit.end.truncate() - DVec2::new(0.5, 0.125)).length() < 1e-9,
        "{fit:?}"
    );
}

/// UVT-132: Radial's U Size handle widens it in U only.
#[test]
fn uv_radial_falloff_size_handle_drags_in_u() {
    let mut input = UvInput::new();
    input.app.run(Command::Activate(Tool::Move));
    input.app.run(Command::SpatialFalloff(Some(Falloff::Radial(
        operandi_core::RadialFalloff {
            center: glam::DVec3::new(0.25, 0.25, 0.),
            size: glam::DVec3::new(0.1, 0.1, 0.1),
            ..Default::default()
        },
    ))));
    input.frame(Modifiers::NONE, vec![]);
    let from = input.screen(0.35, 0.25);
    let to = input.screen(0.45, 0.3);
    input.press(from, PointerButton::Primary, Modifiers::NONE);
    input.frame(Modifiers::NONE, vec![Event::PointerMoved(to)]);
    input.release(to, PointerButton::Primary, Modifiers::NONE);
    let Some(Falloff::Radial(f)) = input.app.editor.spatial_falloff else {
        panic!("falloff lost");
    };
    assert!(
        (f.size - glam::DVec3::new(0.2, 0.1, 0.1)).length() < 1e-9,
        "{f:?}"
    );
    assert_eq!(f.center, glam::DVec3::new(0.25, 0.25, 0.));
}

/// Bend in a UV view has the 3D view's handles, flattened (uv_bend.rs):
/// the ring turns Angle, the marker moves the spine's end, and a press off
/// both moves the centre (BN-10..31; Jason, 2026-12-17).
#[test]
fn uv_bend_ring_spine_and_centre_drag_in_uv() {
    let bend = |input: &UvInput| input.app.editor.session.live.as_ref().unwrap().params.bend;
    let mut input = UvInput::new();
    input.app.editor.scene.selection.faces = vec![0, 1].into();
    input.app.run(Command::Activate(Tool::Bend));
    input.frame(Modifiers::NONE, vec![]);
    let start = bend(&input);
    let c = input.screen(start.base.x, start.base.y);
    let uvs = input.app.editor.scene.active().unwrap().mesh.uv_maps["Texture"].clone();

    // A clockwise quarter turn on screen (right to below) adds Angle.
    let from = c + vec2(RING, 0.);
    let to = c + vec2(0., RING);
    input.press(from, PointerButton::Primary, Modifiers::NONE);
    input.frame(
        Modifiers::NONE,
        vec![Event::PointerMoved(from + vec2(-5., 20.))],
    );
    assert!(matches!(input.uv.drag, Some(Drag::Bend { .. })));
    input.frame(Modifiers::NONE, vec![Event::PointerMoved(to)]);
    input.release(to, PointerButton::Primary, Modifiers::NONE);
    assert!(
        (bend(&input).angle - 90.).abs() < 1e-4,
        "{:?}",
        bend(&input)
    );
    assert_eq!(bend(&input).base, start.base);
    let mesh = &input.app.editor.scene.active().unwrap().mesh;
    assert_ne!(mesh.uv_maps["Texture"], uvs);

    // The spine's end moves by the drag in UV.
    let spine = bend(&input).spine;
    let end = bend(&input).base + spine;
    let from = input.screen(end.x, end.y);
    let to = input.screen(end.x, end.y + 0.1);
    input.press(from, PointerButton::Primary, Modifiers::NONE);
    input.frame(Modifiers::NONE, vec![Event::PointerMoved(to)]);
    input.release(to, PointerButton::Primary, Modifiers::NONE);
    assert!((bend(&input).spine - spine - glam::DVec3::new(0., 0.1, 0.)).length() < 1e-9);

    // A press off the handles moves the centre there.
    let at = input.screen(0.4, 0.4);
    input.press(at, PointerButton::Primary, Modifiers::NONE);
    input.frame(
        Modifiers::NONE,
        vec![Event::PointerMoved(at + vec2(20., 0.))],
    );
    input.frame(Modifiers::NONE, vec![Event::PointerMoved(at)]);
    input.release(at, PointerButton::Primary, Modifiers::NONE);
    assert!(
        (bend(&input).base.truncate() - DVec2::new(0.4, 0.4)).length() < 1e-9,
        "{:?} {}",
        bend(&input),
        input.app.status
    );
}

/// UIC-307: the UV toolbox's Delete Map and Rectangle run beside an open
/// tool, the Unwrap tool included (Greg, 2026-12-17: both "did nothing";
/// the refusal only showed in the status line).
#[test]
fn uv_seam_delete_and_rectangle_run_with_a_tool_on() {
    let seams = |input: &UvInput| {
        input
            .app
            .editor
            .scene
            .active()
            .unwrap()
            .mesh
            .attributes
            .edge_sets
            .len()
    };
    for tool in [Tool::UvUnwrap, Tool::Move] {
        let mut input = UvInput::new();
        input.app.run(Command::Mode(Mode::Edge));
        input.app.editor.scene.selection.edges = vec![(0, 1)].into();
        input.app.execute("operandi.uv.seam action:add");
        assert_eq!(seams(&input), 1, "{tool:?}");
        input.app.run(Command::Activate(tool));
        input.frame(Modifiers::NONE, vec![]);
        input.app.execute("operandi.uv.seam action:delete");
        assert_eq!(seams(&input), 0, "{tool:?}: {}", input.app.status);
        assert_eq!(
            input.app.editor.session.live.as_ref().map(|l| l.tool),
            Some(tool)
        );

        let mut input = UvInput::new();
        input.app.run(Command::Mode(Mode::Polygon));
        input.app.editor.scene.selection.faces = vec![0].into();
        {
            let mesh = &mut input.app.editor.scene.active_mut().unwrap().mesh;
            let rows = mesh.uv_maps.get_mut("Texture").unwrap();
            for p in rows.iter_mut().flatten().flatten() {
                p.x += p.y * 0.3;
            }
        }
        let before = input.app.editor.scene.active().unwrap().mesh.uv_maps["Texture"].clone();
        input.app.run(Command::Activate(tool));
        input.frame(Modifiers::NONE, vec![]);
        input.app.execute("operandi.uv.rectangle");
        let after = &input.app.editor.scene.active().unwrap().mesh.uv_maps["Texture"];
        assert_ne!(after, &before, "{tool:?}: {}", input.app.status);
    }
}

/// Presses `from` from the centre in the UV view and goes `twelfths` of a
/// turn round `center`, a twelfth at a time.
fn drag_round(input: &mut UvInput, center: Pos2, from: Vec2, twelfths: i32) {
    let at = |step: i32| {
        let turn = egui::emath::Rot2::from_angle(step as f32 * std::f32::consts::TAU / 12.);
        center + turn * from
    };
    input.press(at(0), PointerButton::Primary, Modifiers::NONE);
    for step in 1..=twelfths.abs() {
        let to = at(step * twelfths.signum());
        input.frame(Modifiers::NONE, vec![Event::PointerMoved(to)]);
    }
}

/// TRN-01 in a UV view: Rotate counts on past 360, either way round, and a
/// new drag starts from nothing.
#[test]
fn uv_rotate_counts_whole_turns() {
    for (twelfths, degrees) in [(27, -810.), (-27, 810.)] {
        let mut input = UvInput::new();
        input.app.editor.scene.selection.faces = vec![0].into();
        input.app.run(Command::Activate(Tool::Rotate));
        input.frame(Modifiers::NONE, vec![]);
        let pivot = input.app.uv_tool_pivot().unwrap();
        let center = input.screen(pivot.x, pivot.y);
        // To the left of the centre, where the angle used to jump at once.
        let from = vec2(-RING, 0.);
        let angle = |input: &UvInput| {
            let live = input.app.editor.session.live.as_ref();
            live.unwrap().params.delta.z
        };
        drag_round(&mut input, center, from, twelfths);
        assert!((angle(&input) - degrees).abs() < 0.1, "{}", angle(&input));
        let turn = egui::emath::Rot2::from_angle(twelfths as f32 * std::f32::consts::TAU / 12.);
        input.release(
            center + turn * from,
            PointerButton::Primary,
            Modifiers::NONE,
        );
        drag_round(&mut input, center, from, 1);
        assert!((angle(&input) + 30.).abs() < 0.1, "{}", angle(&input));
    }
}

/// The same for Box Transform's rotation handle in a UV view.
#[test]
fn uv_box_transform_counts_whole_turns() {
    let mut input = UvInput::new();
    input.app.editor.scene.selection.faces = vec![0].into();
    input.app.run(Command::Activate(Tool::UvBoxTransform));
    input.frame(Modifiers::NONE, vec![]);
    let (corners, pivot, _) = input.app.uv_box_now().unwrap();
    let on_screen = |p: DVec2| input.screen(p.x, p.y);
    let top = on_screen((corners[2] + corners[3]) * 0.5);
    let handle = top - vec2(0., 22.);
    let center = on_screen(pivot);
    drag_round(&mut input, center, handle - center, 27);
    let live = input.app.editor.session.live.as_ref().unwrap();
    let angle = live.params.uv_box.angle;
    assert!((angle + 810.).abs() < 0.1, "{angle}");
}

/// The system pointer the frame after `event` in UV view 1.
fn uv_icon(app: &mut Operandi, ctx: &Context, event: Event) -> eframe::egui::CursorIcon {
    let mut shown = eframe::egui::CursorIcon::Default;
    for events in [vec![event], vec![]] {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 480.))),
            events,
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| {
            CentralPanel::default().show(ctx, |ui| app.uv_view_ui(ui, 1, true));
        });
        shown = out.platform_output.cursor_icon;
    }
    shown
}

/// MPT-14: a UV view shows the selection mode's pointer, the arrow in Items.
#[test]
fn a_uv_view_shows_the_selection_modes_pointer() {
    use eframe::egui::CursorIcon;
    let mut app = UvInput::new().app;
    let ctx = Context::default();
    for (mode, expected) in [
        (Mode::Vertex, CursorIcon::Crosshair),
        (Mode::Edge, CursorIcon::Crosshair),
        (Mode::Polygon, CursorIcon::Crosshair),
        (Mode::Item, CursorIcon::Default),
    ] {
        app.run(Command::Mode(mode));
        let shown = uv_icon(&mut app, &ctx, Event::PointerMoved(pos2(320., 300.)));
        assert_eq!(shown, expected, "{mode:?}");
    }
}

/// MPT-08..10 in a UV view: the tool pointer with Move on, the arrow on its
/// handle, and nothing from the press to the release.
#[test]
fn a_uv_view_shows_the_tool_pointer_and_hides_it_while_pressed() {
    use eframe::egui::CursorIcon;
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon] {
        let mut input = UvInput::new();
        input.app.run(Command::Mode(mode));
        let selection = &mut input.app.editor.scene.selection;
        match mode {
            Mode::Vertex => selection.vertices = vec![0].into(),
            Mode::Polygon => selection.faces = vec![0].into(),
            _ => {}
        }
        let (mut app, ctx) = (input.app, Context::default());
        app.run(Command::Activate(Tool::Move));
        let empty = pos2(60., 420.);
        uv_icon(&mut app, &ctx, Event::PointerMoved(empty));
        assert!(app.uv_tool_live(), "{mode:?}");
        let shown = uv_icon(&mut app, &ctx, Event::PointerMoved(empty));
        assert_eq!(shown, CursorIcon::Crosshair, "{mode:?}");

        let uv = app.uv_views[&1].clone();
        let pivot = app.uv_tool_pivot().unwrap();
        let handle = uv.to_screen(uv.rect, pivot) + vec2(ARROW / 2., 0.);
        let shown = uv_icon(&mut app, &ctx, Event::PointerMoved(handle));
        assert_eq!(shown, CursorIcon::Default, "{mode:?}: on the U arrow");
        for (pressed, expected) in [(true, CursorIcon::None), (false, CursorIcon::Default)] {
            let shown = uv_icon(&mut app, &ctx, pointer(handle, pressed, Modifiers::NONE));
            assert_eq!(shown, expected, "{mode:?}: pressed {pressed}");
        }
    }
}
