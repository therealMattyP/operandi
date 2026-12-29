//! #2105: selected polygons fill over the Cycles picture, as part of the
//! surface: hidden by whatever is in front, and in step with the picture
//! when the camera moves.
use super::tests::{deliver, enable_test_view};
use crate::camera::View;
use crate::*;
use operandi_core::{Mesh, Mode};

const SIZE: Vec2 = vec2(800., 600.);
/// Kept clear of outlines, whose wires and points draw over the fill.
const EDGE: f32 = 6.;
/// Frames the view may take to ask for a new pose and show its picture.
const FRAMES_TO_SETTLE: usize = 5;

/// A level square, `half` metres to each side of `center`.
fn square(center: DVec3, half: f64) -> [DVec3; 4] {
    [(-1., -1.), (-1., 1.), (1., 1.), (1., -1.)].map(|(x, z)| center + DVec3::new(x, 0., z) * half)
}

fn mesh(squares: &[[DVec3; 4]]) -> Mesh {
    let mut mesh = Mesh::default();
    for corners in squares {
        let first = mesh.vertices.len() as u32;
        mesh.vertices.extend(corners);
        mesh.faces
            .push(crate::tests::face((first..first + 4).collect()));
    }
    mesh
}

/// How far inside the convex outline `p` is, in points; negative outside.
fn inside(p: Pos2, outline: &[Pos2; 4]) -> f32 {
    let middle = (outline.iter().fold(Vec2::ZERO, |sum, q| sum + q.to_vec2()) / 4.).to_pos2();
    (0..4)
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % 4]);
            let normal = (b - a).normalized().rot90();
            let side = (middle - a).dot(normal).signum();
            (p - a).dot(normal) * side
        })
        .fold(f32::MAX, f32::min)
}

/// The view's pixels, one per screen point.
fn shoot(app: &mut Operandi, ctx: &Context) -> Vec<[u8; 4]> {
    crate::tests::draw(app, ctx, SIZE, vec![]);
    let (_, _, rgba) = app.viewport_gpu.as_ref().unwrap().read_views().remove(0);
    rgba.as_chunks::<4>().0.to_vec()
}

/// Hands the view a picture of where the camera is now.
fn picture_of_this_pose(app: &mut Operandi, ctx: &Context) {
    for _ in 0..FRAMES_TO_SETTLE {
        deliver(app);
        shoot(app, ctx);
        if !app.storm_views.cycles.as_ref().unwrap().hide_overlays() {
            return;
        }
    }
    panic!("the picture never caught up with the camera");
}

/// Selects the floor, turns the view about, and checks every pixel clear of
/// an outline: tinted on the floor, untouched off it and where `blocker`
/// covers it.
fn fill_stays_on_the_surface(blocker_in_same_mesh: bool) {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let ctx = Context::default();
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    let floor = square(DVec3::ZERO, 1.);
    let blocker = square(DVec3::new(0.3, 0.8, 0.2), 0.4);
    app.run(Command::NewMesh);
    if blocker_in_same_mesh {
        app.editor.scene.active_mut().unwrap().mesh = mesh(&[floor, blocker]).into();
    } else {
        app.editor.scene.active_mut().unwrap().mesh = mesh(&[blocker]).into();
        app.run(Command::NewMesh);
        app.editor.scene.active_mut().unwrap().mesh = mesh(&[floor]).into();
    }
    app.display.settings.drawing.grid = false;
    app.display.settings.drawing.work_plane = crate::view::view_display::WorkPlaneShow::Never;
    app.camera.view = View::Perspective;
    app.camera.target = DVec3::ZERO;
    app.camera.distance = 5.;
    app.camera.pitch = 0.9;
    app.run(Command::Mode(Mode::Polygon));
    app.editor.scene.selection.faces.clear();
    enable_test_view(&mut app);

    for yaw in [0.4, 1.3] {
        app.camera.yaw = yaw;
        app.editor.scene.selection.faces.clear();
        shoot(&mut app, &ctx);
        picture_of_this_pose(&mut app, &ctx);
        let plain = shoot(&mut app, &ctx);
        app.editor.scene.selection.faces = vec![0].into();
        let filled = shoot(&mut app, &ctx);

        let view = app.view_rects[&app.active_view];
        let outline = |square: [DVec3; 4]| square.map(|p| app.camera.project(p, view).unwrap().0);
        let (floor, blocker) = (outline(floor), outline(blocker));
        let width = view.width() as usize;
        assert_eq!(plain.len(), width * view.height() as usize);
        let mut counts = [0; 3];
        for (i, (before, after)) in plain.iter().zip(&filled).enumerate() {
            let at = view.min + vec2((i % width) as f32 + 0.5, (i / width) as f32 + 0.5);
            let (on_floor, on_blocker) = (inside(at, &floor), inside(at, &blocker));
            if on_floor.abs() < EDGE || on_blocker.abs() < EDGE {
                continue;
            }
            let shown = on_floor > 0. && on_blocker < 0.;
            assert_eq!(before != after, shown, "yaw {yaw}, {at}");
            counts[if shown {
                0
            } else {
                1 + usize::from(on_blocker > 0.)
            }] += 1;
        }
        // Each kind of pixel was really there to check.
        assert!(counts.iter().all(|&n| n > 2_000), "yaw {yaw}: {counts:?}");
    }

    // Until Cycles has a picture of a new pose, the fill waits with it.
    app.camera.yaw = 2.;
    let waiting = shoot(&mut app, &ctx);
    app.editor.scene.selection.faces.clear();
    assert!(waiting == shoot(&mut app, &ctx), "the fill ran ahead");
}

#[test]
fn another_mesh_in_front_hides_the_fill() {
    fill_stays_on_the_surface(false);
}

#[test]
fn the_same_mesh_in_front_hides_the_fill() {
    fill_stays_on_the_surface(true);
}
