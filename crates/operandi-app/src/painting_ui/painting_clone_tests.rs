//! The Clone brush starts every stroke at its source (CLN-01..06), in the
//! 3D view and the UV view. The test picture has a different colour
//! everywhere, so a copied pixel says where it came from.
use crate::painting_ui::painting_clone::{CloneSource, uv_screen};
use crate::tests::{draw, pointer};
use crate::*;
use glam::DVec2;
use operandi_core::paint::pixels::PaintImage;
use operandi_core::paint_stroke::{PaintTool, UvScreen};
use std::sync::Arc;

const SIZE: egui::Vec2 = egui::vec2(1400., 900.);
/// Two colours this close are the same spot, in image widths.
const SAME: f32 = 0.02;
const CTRL: Modifiers = Modifiers {
    ctrl: true,
    command: true,
    ..Modifiers::NONE
};

/// A sphere seen from the front, its texture red by u and green by v, with
/// Clone on.
fn app() -> Operandi {
    crate::layouts::ship_paint_layout_in_tests();
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::InsertUnit {
        tool: Tool::Sphere,
        destination: operandi_core::UnitDestination::ExistingMesh,
    });
    a.execute("operandi.paint.addTexture kind:color resolution:512 color:0,0,0");
    let image = a.current_image().unwrap();
    let mut px = PaintImage::clone(&a.editor.scene.paint.buffers[&image]);
    let (w, h) = (px.width as usize, px.height as usize);
    for i in 0..px.pixel_count() {
        let (u, v) = ((i % w) as f32 / w as f32, 1. - (i / w) as f32 / h as f32);
        px.set(i, [u, v, 0., 1.]);
    }
    a.editor.scene.paint.buffers.insert(image, Arc::new(px));
    a.camera.view = crate::camera::View::Perspective;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 3.;
    a.camera.yaw = 0.;
    a.camera.pitch = 0.;
    a.execute("operandi.paint.clone");
    a.execute("operandi.paint.set size:12");
    a
}

fn rect() -> Rect {
    Rect::from_min_size(pos2(0., 0.), vec2(800., 600.))
}

fn picture(a: &Operandi) -> Arc<PaintImage> {
    a.editor.scene.paint.buffers[&a.current_image().unwrap()].clone()
}

fn steps(a: &Operandi) -> usize {
    a.editor.history.undo.len()
}

/// The image's colour where the 3D view shows `p`.
fn shown_at(a: &mut Operandi, p: Pos2) -> [f32; 2] {
    let (mut stroke, ..) = a
        .begin_paint(PaintTool::Clone, p, rect())
        .expect("on the mesh");
    let q = DVec2::new(f64::from(p.x), f64::from(p.y));
    let px = stroke.pixel_at(q).expect("a texel") as usize;
    let c = picture(a).get(px);
    [c[0], c[1]]
}

fn same(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < SAME && (a[1] - b[1]).abs() < SAME
}

/// A short stroke from `p`.
fn stroke(a: &mut Operandi, p: Pos2) {
    assert!(
        matches!(
            a.paint_press(p, rect(), Modifiers::NONE),
            input::GestureKind::Paint
        ),
        "{}",
        a.status
    );
    a.paint_drag(p + vec2(0., 8.), rect());
    a.finish_paint_stroke();
}

/// A press that must paint nothing and say `why`.
fn refused(a: &mut Operandi, p: Pos2, why: &str) {
    let (before, count) = (picture(a), steps(a));
    assert!(matches!(
        a.paint_press(p, rect(), Modifiers::NONE),
        input::GestureKind::Blocked
    ));
    assert!(a.status.contains(why), "{}", a.status);
    assert!(a.painting.brush.notice.is_some(), "said in the view");
    assert!(Arc::ptr_eq(&picture(a), &before));
    assert_eq!(steps(a), count);
}

#[test]
fn every_stroke_starts_with_what_is_at_the_source() {
    let mut a = app();
    let c = rect().center();
    let source = c - vec2(70., 20.);
    let wanted = shown_at(&mut a, source);
    a.paint_press(source, rect(), CTRL);
    for p in [c + vec2(60., -60.), c + vec2(40., 70.), c] {
        assert!(!same(shown_at(&mut a, p), wanted));
        let count = steps(&a);
        stroke(&mut a, p);
        assert!(same(shown_at(&mut a, p), wanted), "at {p:?}");
        assert_eq!(steps(&a), count + 1);
    }
}

#[test]
fn the_source_moves_with_the_brush_during_a_stroke() {
    let mut a = app();
    let c = rect().center();
    let (source, p, by) = (c - vec2(70., 20.), c + vec2(50., 0.), vec2(0., 50.));
    let beside = shown_at(&mut a, source + by);
    a.paint_press(source, rect(), CTRL);
    a.paint_press(p, rect(), Modifiers::NONE);
    a.paint_drag(p + by, rect());
    a.finish_paint_stroke();
    assert!(same(shown_at(&mut a, p + by), beside));
}

#[test]
fn the_source_stays_on_the_model_when_the_view_moves() {
    let mut a = app();
    let c = rect().center();
    let source = c - vec2(40., 20.);
    let wanted = shown_at(&mut a, source);
    a.paint_press(source, rect(), CTRL);
    stroke(&mut a, c + vec2(60., 0.));
    a.camera.yaw += 0.3;
    a.camera.distance = 2.5;
    a.camera.target = DVec3::new(0.1, 0.05, 0.);
    let now = a.clone_source_at(rect()).expect("still in sight");
    assert!(now.distance(source) > 20., "the view moved: {now:?}");
    assert!(same(shown_at(&mut a, now), wanted));
    for p in [c + vec2(0., 70.), c + vec2(10., -50.)] {
        stroke(&mut a, p);
        assert!(same(shown_at(&mut a, p), wanted), "at {p:?}");
    }
}

#[test]
fn a_hidden_source_paints_nothing_and_says_so() {
    let mut a = app();
    let c = rect().center();
    let source = c - vec2(40., 20.);
    a.paint_press(source, rect(), CTRL);
    let (yaw, target) = (a.camera.yaw, a.camera.target);
    // Behind the sphere.
    a.camera.yaw = yaw + std::f64::consts::PI;
    refused(&mut a, c, "hidden or outside the view");
    a.camera.yaw = yaw;
    // Off the view's left edge, with the mesh still under the brush.
    a.camera.distance = 0.9;
    a.camera.target = DVec3::new(0.45, 0., 0.);
    if a.clone_source_at(rect()).is_ok() {
        a.camera.target = DVec3::new(-0.45, 0., 0.);
    }
    refused(&mut a, c, "hidden or outside the view");
    // Back in sight, the same source works again.
    a.camera.distance = 3.;
    a.camera.target = target;
    stroke(&mut a, c + vec2(50., 0.));
}

#[test]
fn the_source_follows_its_mesh_and_hides_behind_another() {
    let mut a = app();
    let c = rect().center();
    let source = c - vec2(40., 20.);
    a.paint_press(source, rect(), CTRL);
    let mesh = a.editor.scene.active().unwrap().id;
    let (_, right, ..) = a.camera.basis();
    let item = a.editor.scene.item_mut(mesh).unwrap();
    item.transform.translation += right * 0.2;
    let moved = a.clone_source_at(rect()).expect("moved with the mesh");
    assert!(moved.x > source.x + 20., "{moved:?}");
    // A box between the eye and the sphere.
    a.run(Command::NewMesh);
    a.run(Command::InsertUnit {
        tool: Tool::Box,
        destination: operandi_core::UnitDestination::ExistingMesh,
    });
    let cover = a.editor.scene.active().unwrap().id;
    assert_ne!(cover, mesh);
    let (eye, ..) = a.camera.basis();
    let item = a.editor.scene.item_mut(cover).unwrap();
    item.transform.translation = eye * 0.55;
    let why = a.clone_source_at(rect()).expect_err("covered");
    assert!(why.contains("hidden"), "{why}");
}

#[test]
fn a_ctrl_click_beside_the_mesh_keeps_the_source() {
    let mut a = app();
    refused(&mut a, rect().center(), "Ctrl+click to set");
    let corner = rect().min + vec2(5., 5.);
    a.editor.scene.selection.item = a.editor.scene.active().map(|i| i.id);
    a.paint_press(corner, rect(), CTRL);
    assert!(a.painting.brush.clone_source.is_none());
    a.paint_press(rect().center(), rect(), CTRL);
    let set = a.painting.brush.clone_source;
    assert!(matches!(set, Some(CloneSource::Model { .. })));
    a.paint_press(corner, rect(), CTRL);
    assert_eq!(a.painting.brush.clone_source, set);
    assert!(a.status.contains("on the mesh"), "{}", a.status);
}

/// A UV view of `r`, as the app would describe it.
fn uv_view(center: DVec2, zoom: f64) -> UvScreen {
    UvScreen {
        screen_center: DVec2::new(400., 300.),
        uv_center: center,
        zoom,
        size: DVec2::new(800., 600.),
    }
}

/// The image's colour at UV `uv`.
fn colour_at(a: &Operandi, uv: DVec2) -> [f32; 2] {
    let px = picture(a);
    let (x, y) = (
        (uv.x * f64::from(px.width)) as usize,
        ((1. - uv.y) * f64::from(px.height)) as usize,
    );
    let c = px.get(y * px.width as usize + x);
    [c[0], c[1]]
}

#[test]
fn uv_strokes_start_at_the_source_with_the_view_moved_between() {
    let mut a = app();
    let source = DVec2::new(0.3, 0.6);
    let wanted = colour_at(&a, source);
    a.set_uv_clone_source(source);
    for (center, zoom, at) in [
        (DVec2::splat(0.5), 500., DVec2::new(0.7, 0.3)),
        (DVec2::new(0.45, 0.5), 900., DVec2::new(0.6, 0.7)),
        (DVec2::new(0.6, 0.4), 400., DVec2::new(0.8, 0.5)),
    ] {
        let view = uv_view(center, zoom);
        let p = pos2(
            (400. + (at.x - center.x) * zoom) as f32,
            (300. - (at.y - center.y) * zoom) as f32,
        );
        assert!(a.uv_paint_press(p, view) && a.painting.brush.live.is_some());
        a.uv_paint_drag(p + vec2(0., 8.));
        a.finish_paint_stroke();
        assert!(same(colour_at(&a, at), wanted), "at {at:?}");
    }
    // Zoomed in elsewhere, the source is out of the view.
    let count = steps(&a);
    a.uv_paint_press(pos2(400., 300.), uv_view(DVec2::splat(0.9), 5000.));
    assert!(a.painting.brush.live.is_none());
    assert!(a.status.contains("outside the view"), "{}", a.status);
    assert_eq!(steps(&a), count);
    // Off the image there is nothing to copy: the source stays.
    a.set_uv_clone_source(DVec2::new(1.2, 0.5));
    assert_eq!(
        a.painting.brush.clone_source,
        Some(CloneSource::Image { uv: source })
    );
}

/// The middles of the crosshairs drawn in a frame, or of everything that
/// looks like one: a level and an upright line of its size, crossing.
fn crosshairs(out: &egui::FullOutput) -> Vec<Pos2> {
    let lines: Vec<[Pos2; 2]> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { points, .. } => Some(*points),
            _ => None,
        })
        .collect();
    let middle = |l: &[Pos2; 2]| l[0] + (l[1] - l[0]) / 2.;
    let is = |l: &[Pos2; 2], d: Vec2| (l[1] - l[0] - d).length() < 1e-2;
    lines
        .iter()
        .filter(|l| is(l, vec2(12., 0.)))
        .map(middle)
        .filter(|m| {
            lines
                .iter()
                .any(|l| is(l, vec2(0., 12.)) && middle(l).distance(*m) < 1e-2)
        })
        .collect()
}

fn has(out: &egui::FullOutput, at: Pos2) -> bool {
    crosshairs(out).iter().any(|c| c.distance(at) < 0.5)
}

/// Ctrl+click `source`, then a stroke from `p`, through real frames in
/// either kind of view: the crosshair waits on the source and moves with
/// the brush (CLN-05).
fn crosshair_follows(a: &mut Operandi, ctx: &Context, source: Pos2, p: Pos2) {
    for e in [
        vec![Event::PointerMoved(source)],
        vec![pointer(source, true, CTRL)],
        vec![pointer(source, false, CTRL)],
        vec![Event::PointerMoved(p)],
    ] {
        let held = e.iter().any(|e| matches!(e, Event::PointerButton { .. }));
        let mods = if held { CTRL } else { Modifiers::NONE };
        let _ = crate::tests::draw_held(a, ctx, SIZE, e, mods);
    }
    assert!(a.painting.brush.clone_source.is_some(), "{}", a.status);
    let out = draw(a, ctx, SIZE, vec![]);
    assert!(has(&out, source), "waits at the source, not the brush");
    let _ = draw(a, ctx, SIZE, vec![pointer(p, true, Modifiers::NONE)]);
    assert!(a.painting.brush.live.is_some(), "{}", a.status);
    let by = vec2(10., 20.);
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(p + by)]);
    let out = draw(a, ctx, SIZE, vec![]);
    assert!(has(&out, source + by), "{:?}", crosshairs(&out));
    let _ = draw(a, ctx, SIZE, vec![pointer(p + by, false, Modifiers::NONE)]);
    let out = draw(a, ctx, SIZE, vec![]);
    assert!(has(&out, source), "back on the source");
}

#[test]
fn the_crosshair_shows_the_source_in_the_3d_view() {
    let mut a = app();
    let ctx = Context::default();
    for _ in 0..3 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    let c = a.viewport_rect.center();
    crosshair_follows(&mut a, &ctx, c - vec2(50., 20.), c + vec2(40., 0.));
}

#[test]
fn the_crosshair_shows_the_source_in_the_uv_view() {
    let mut a = app();
    let ctx = Context::default();
    let _ = draw(&mut a, &ctx, SIZE, vec![]);
    a.execute(&crate::Operandi::restore_line("UV"));
    for _ in 0..3 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    let r = a
        .uv_views
        .values()
        .map(|v| v.rect)
        .find(|r| r.is_positive())
        .expect("a UV view is on screen");
    let c = r.center();
    crosshair_follows(&mut a, &ctx, c - vec2(50., 20.), c + vec2(40., 0.));
    assert!(matches!(
        a.painting.brush.clone_source,
        Some(CloneSource::Image { .. })
    ));
    let view = a.uv_views.values().find(|v| v.rect == r).unwrap();
    let at = a.uv_clone_source_at(&uv_screen(r, view)).unwrap();
    assert!(at.distance(c - vec2(50., 20.)) < 0.5);
    // A source picked in the UV view is no spot on the model (CLN-Q2).
    refused(&mut a, rect().center(), "another kind of view");
}
