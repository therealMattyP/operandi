//! Smooth Brush painted in a view, against the measured strokes
//! (SBR-09..13). Original test data.
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);
/// Polygons along each side of the bumpy plane.
const SIDE: usize = 40;
/// The plane is this wide, in metres.
const WIDTH: f64 = 2.;
const BUMP: f64 = 0.02;
const LINE: &str = "operandi.topology.tool \"Smooth Brush\"";

/// A plane facing up at height `y`, with bumps `bump` high and two points
/// wide, which 80 iterations flatten completely.
fn plane(y: f64, bump: f64) -> operandi_core::Mesh {
    let wave = |k: usize| if k % 4 < 2 { 1. } else { -1. };
    let along = |k: usize| (k as f64 / SIDE as f64 - 0.5) * WIDTH;
    let n = SIDE + 1;
    let vertices = (0..n * n)
        .map(|v| {
            let (x, z) = (v % n, v / n);
            DVec3::new(along(x), y + bump * wave(x) * wave(z), along(z))
        })
        .collect();
    let faces: Vec<_> = (0..SIDE * SIDE)
        .map(|f| {
            let a = (f / SIDE * n + f % SIDE) as u32;
            let n = n as u32;
            operandi_core::Face {
                vertices: vec![a, a + n, a + n + 1, a + 1],
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            }
        })
        .collect();
    operandi_core::Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

struct View {
    app: Operandi,
    ctx: Context,
}

impl View {
    /// The bumpy plane from above with Smooth Brush on, over a flat
    /// background plane when `background` gives its height.
    fn new(background: Option<f64>) -> Self {
        let mut app = Operandi::empty();
        if let Some(y) = background {
            app.run(Command::NewMesh);
            app.editor.scene.active_mut().unwrap().mesh = plane(y, 0.).into();
        }
        app.run(Command::NewMesh);
        app.editor.scene.active_mut().unwrap().mesh = plane(0., BUMP).into();
        app.camera.view = crate::camera::View::Top;
        app.run(Command::Mode(Mode::Polygon));
        app.execute(LINE);
        let mut view = Self {
            app,
            ctx: Context::default(),
        };
        view.frame(vec![]);
        view
    }

    fn frame(&mut self, events: Vec<Event>) {
        let _ = draw(&mut self.app, &self.ctx, SIZE, events);
    }

    /// Press at the middle, move `by` pixels in three steps, let go.
    fn stroke(&mut self, by: f32) {
        let from = self.app.viewport_rect.center();
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            modifiers: Modifiers::NONE,
            button: PointerButton::Primary,
        };
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        if by > 0. {
            for step in 1..=3 {
                let to = from + vec2(by * step as f32 / 3., 0.);
                self.frame(vec![Event::PointerMoved(to)]);
            }
        }
        self.frame(vec![button(from + vec2(by, 0.), false)]);
        self.frame(vec![]);
    }

    fn points(&self) -> Vec<DVec3> {
        let mesh = &self.app.editor.scene.active().unwrap().mesh;
        mesh.vertices.to_vec()
    }

    /// Each point's distance from the brush's centre, over its radius.
    fn distances(&self) -> Vec<f64> {
        let r = self.app.viewport_rect;
        let project = |p: DVec3| self.app.camera.project(p, r).unwrap().0;
        self.points()
            .into_iter()
            .map(|p| project(p).distance(r.center()) as f64 / 100.)
            .collect()
    }

    fn brush_is_on(&self) -> bool {
        self.app.editor.smooth_brush_open()
    }
}

/// The share of each bump's height that is gone at its top, by distance.
fn removed(before: &[DVec3], after: &[DVec3], distances: &[f64]) -> Vec<(f64, f64)> {
    before
        .iter()
        .zip(after)
        .zip(distances)
        .filter(|((b, _), _)| b.y.abs() > BUMP * 0.9)
        .map(|((b, a), &d)| (d, 1. - a.y / b.y))
        .collect()
}

/// SBR-10, SBR-11: one click takes 10 % of the bumps away in the middle,
/// fading in a straight line to nothing at the radius. Next to the rim the
/// still points outside it hold a little back (SMF-02).
#[test]
fn one_click_takes_a_tenth_fading_in_a_straight_line() {
    let mut view = View::new(None);
    let (before, distances) = (view.points(), view.distances());
    view.stroke(0.);
    let shares = removed(&before, &view.points(), &distances);
    assert!(shares.iter().filter(|(d, _)| *d < 1.).count() > 30);
    for (d, share) in shares {
        let expected = 0.1 * (1. - d).max(0.);
        let slack = if d < 0.7 { 0.004 } else { 0.02 };
        assert!(
            (share - expected).abs() < slack,
            "at {d}: {share}, not {expected}"
        );
    }
}

/// SBR-09, SBR-10: a second stroke takes the same share of what the first
/// left, and Undo takes back one stroke with the tool still on.
#[test]
fn each_stroke_takes_its_share_of_the_rest_and_undoes_alone() {
    let mut view = View::new(None);
    let (before, distances) = (view.points(), view.distances());
    view.stroke(7.);
    let once = view.points();
    view.stroke(7.);
    let twice = view.points();
    let first = removed(&before, &once, &distances);
    let both = removed(&before, &twice, &distances);
    assert!(first.iter().any(|(_, share)| *share > 0.2), "{first:?}");
    for ((d, one), (_, two)) in first.iter().zip(&both) {
        let expected = 1. - (1. - one).powi(2);
        assert!(
            (two - expected).abs() < 0.01,
            "at {d}: {two}, not {expected}"
        );
    }
    view.app.run(Command::Undo);
    assert!(view.brush_is_on(), "{}", view.app.status);
    assert_eq!(view.points(), once);
    view.app.run(Command::Undo);
    assert!(view.brush_is_on(), "{}", view.app.status);
    assert_eq!(view.points(), before);
}

/// SBR-13: over a background mesh every point under the brush lands fully
/// on it, at the rim as in the middle; the others stay.
#[test]
fn the_background_takes_every_point_under_the_brush_whole() {
    const BELOW: f64 = -0.1;
    let mut view = View::new(Some(BELOW));
    let (before, distances) = (view.points(), view.distances());
    view.stroke(0.);
    for ((b, a), d) in before.iter().zip(view.points()).zip(distances) {
        if d < 0.999 {
            assert!((a.y - BELOW).abs() < 1e-9, "at {d}: {a:?}");
        } else if d > 1.001 {
            assert_eq!(*b, a, "at {d}");
        }
    }
}
