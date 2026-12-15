//! The box index (`CanvasModel::first_indices`, `ScreenGeometry::index_of`)
//! finds exactly what a scan of the box list finds, on any model and after
//! any change to it.
use super::geometry::ScreenGeometry;
use super::geometry_tests::{node, port, wire};
use super::model::{BoxId, CanvasModel, PortRef, Side};
use super::style::CanvasStyle;
use super::view::{CanvasView, Transform};
use eframe::egui::{Pos2, Rect, vec2};

/// Random models checked per test.
const MODELS: u32 = 200;
/// Distinct ids a random model draws from, fewer than its boxes, so ids
/// repeat.
const IDS: u32 = 12;

/// A small xorshift, so every run checks the same models.
struct Rng(u32);

impl Rng {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 % n
    }
}

/// Up to 20 boxes with ids from `IDS` (so some repeat), some hidden, and a
/// wire between random ids (some missing).
fn random_model(rng: &mut Rng) -> CanvasModel {
    let mut m = CanvasModel::default();
    for k in 0..rng.below(20) {
        let id = format!("b{}", rng.below(IDS));
        let at = (k * 40) as f32;
        let mut b = node(
            &id,
            [at, at * 0.5, 30., 20.],
            vec![port("in", Side::Input, 10.), port("out", Side::Output, 10.)],
        );
        b.hidden = rng.below(4) == 0;
        m.boxes.push(b);
    }
    for k in 0..rng.below(10) {
        let (from, to) = (
            format!("b{}", rng.below(IDS + 2)),
            format!("b{}", rng.below(IDS + 2)),
        );
        m.wires
            .push(wire(&format!("w{k}"), (&from, "out"), (&to, "in")));
    }
    m
}

fn transform() -> Transform {
    let panel = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
    CanvasView::default().transform(panel, CanvasStyle::default().anchor)
}

/// Every id a model might be asked about: its own and two it doesn't have.
fn asked(m: &CanvasModel) -> Vec<BoxId> {
    (0..IDS + 2)
        .map(|k| BoxId::new(format!("b{k}")))
        .chain(m.boxes.iter().map(|b| b.id.clone()))
        .collect()
}

/// The index and the geometry built on it agree with scanning `m`.
fn assert_matches_scan(m: &CanvasModel) {
    let style = CanvasStyle::default();
    let t = transform();
    let map = m.first_indices();
    let geo = ScreenGeometry::new(m, &style, &t);
    for id in asked(m) {
        let scan = m.index_of(&id);
        assert_eq!(map.get(&id).copied(), scan, "first_indices, {id:?}");
        assert_eq!(geo.index_of(&id), scan, "geometry index, {id:?}");
        let rect = scan.map(|i| t.rect_to_screen(m.boxes[i].page_rect()));
        assert_eq!(geo.rect(&id), rect, "rect of {id:?}");
        let out = PortRef::new(&id.0, "out", Side::Output);
        let x = rect.map(|r| (r.right(), r.top() + 10. * t.zoom));
        assert_eq!(geo.port_pos(&out).map(|p| (p.x, p.y)), x, "port of {id:?}");
    }
    assert_eq!(map.len(), {
        let mut ids: Vec<_> = m.boxes.iter().map(|b| &b.id).collect();
        ids.sort();
        ids.dedup();
        ids.len()
    });
}

#[test]
fn the_index_finds_what_a_scan_finds_on_random_models() {
    let mut rng = Rng(0x5eed_1234);
    for _ in 0..MODELS {
        assert_matches_scan(&random_model(&mut rng));
    }
}

#[test]
fn the_index_follows_boxes_moved_added_removed_and_reordered() {
    let mut rng = Rng(0x0bad_cafe);
    for _ in 0..MODELS {
        let mut m = random_model(&mut rng);
        // Each change is made to the model, then a new frame's geometry is
        // built from it, as the canvas does every frame.
        if let Some(b) = m.boxes.first_mut() {
            b.rect[0] += 250.;
        }
        assert_matches_scan(&m);
        let id = format!("b{}", rng.below(IDS + 2));
        let out = port("out", Side::Output, 10.);
        m.boxes.push(node(&id, [5., 5., 30., 20.], vec![out]));
        assert_matches_scan(&m);
        if !m.boxes.is_empty() {
            let gone = rng.below(m.boxes.len() as u32) as usize;
            m.boxes.remove(gone);
        }
        assert_matches_scan(&m);
        m.boxes.reverse();
        assert_matches_scan(&m);
        m.boxes.clear();
        assert_matches_scan(&m);
    }
}

#[test]
fn with_moved_moves_only_the_first_box_of_a_repeated_id() {
    let mut m = CanvasModel::default();
    m.boxes.push(node("a", [0., 0., 30., 20.], vec![]));
    m.boxes.push(node("b", [100., 0., 30., 20.], vec![]));
    m.boxes.push(node("a", [200., 0., 30., 20.], vec![]));
    let style = CanvasStyle::default();
    let t = transform();
    let geo = ScreenGeometry::new(&m, &style, &t).with_moved(&BoxId::new("a"), [50., 50.]);
    let moved = t.rect_to_screen(Rect::from_min_size(Pos2::new(50., 50.), vec2(30., 20.)));
    assert_eq!(geo.rect(&BoxId::new("a")), Some(moved));
    let painted: Vec<_> = geo.boxes().map(|(_, r)| r).collect();
    assert_eq!(painted[0], moved);
    assert_eq!(
        painted[2],
        t.rect_to_screen(m.boxes[2].page_rect()),
        "the second `a` stays put"
    );
}
