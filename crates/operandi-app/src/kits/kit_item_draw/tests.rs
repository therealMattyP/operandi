//! Kit items that draw themselves (kit_item_draw.rs), with a stand-in
//! worker so every call can be counted. The real Python round trip is in
//! `tests/kit_worker.rs`.
//!
//! Acceptance criteria (KIT_HOOKS_P1, A1 proof):
//! 1. A kit's item shows the ring and label its kit draws, not its box;
//!    moving, rotating or parenting it never calls the kit again.
//! 2. Changing a value asks exactly once; undo shows the old drawing again.
//! 3. Kit off: the box. On again: the drawing.
//! 4. A bad list (NaN, oversized label, screen points, a handle) leaves
//!    that item its box with one diagnostic; the other items draw.
//! 5. With `draw_time`, scrubbing asks again; without it, it doesn't.
//! 6. A click on the ring picks the item; selected, its ring takes the
//!    selection colour.
//! 7. Save and reopen with and without the kit: same item, same values.
//! 9. Speed: the drawing speed probe (ignored; see its note).
use super::*;
use super::{Frame, view};
use crate::tests::box_app;
use crate::*;
use operandi_core::kits::kit_manifest::KitManifest;
use operandi_kit_api::identity::{Document, Sequence};
use operandi_kit_api::interaction::{Depth, Primitive, Space, ThemeRole};
use std::cell::RefCell;
use std::rc::Rc;

/// The API 3 table's parser checks the fields; the kinds are then
/// registered the way an enabled API 4 worker registers them.
fn kind_manifest(kit: &str, draw_time: bool) -> Vec<KitItemKind> {
    let text = format!(
        r#"
[kit]
id = "{kit}"
name = "Draw Test"
version = "0.1.0"
api_version = 3
licence = "GPL-3.0-or-later"

[[item]]
name = "shape"
label = "Shape"
size = [1, 1, 1]

  [[item.field]]
  key = "radius"
  label = "Radius"
  kind = "distance"
  default = 0.5
"#
    );
    let manifest = KitManifest::parse(&text).unwrap();
    manifest
        .items
        .iter()
        .map(|decl| {
            let mut kind = KitItemKind::new(kit, "Draw Test", decl);
            kind.draw = Some("draw_shape".into());
            kind.draw_time = draw_time;
            kind
        })
        .collect()
}

/// What the stand-in worker draws for one request's arguments.
type Answer = Box<dyn Fn(&Value) -> Vec<DrawPrimitive>>;

struct Fake {
    generation: KitGeneration,
    calls: Vec<Value>,
    answers: BTreeMap<u64, Vec<DrawPrimitive>>,
    draw: Answer,
    /// How many looks for a reply find it still being worked out.
    slow: usize,
    looks: BTreeMap<u64, usize>,
}

#[derive(Clone)]
struct FakePort(Rc<RefCell<Fake>>);

impl DrawPort for FakePort {
    fn generation(&self) -> KitGeneration {
        self.0.borrow().generation
    }

    fn submit(
        &self,
        _: &str,
        basis: SnapshotBasis,
        arguments: Value,
    ) -> std::result::Result<RequestStamp, String> {
        let mut fake = self.0.borrow_mut();
        let draw = (fake.draw)(&arguments);
        fake.calls.push(arguments);
        let sequence = fake.calls.len() as u64;
        fake.answers.insert(sequence, draw);
        Ok(RequestStamp {
            generation: fake.generation,
            document: basis.document,
            sequence: Sequence(sequence),
        })
    }

    fn reply(&self, stamp: RequestStamp) -> std::result::Result<Option<Reply>, String> {
        let mut fake = self.0.borrow_mut();
        let slow = fake.slow;
        let looks = fake.looks.entry(stamp.sequence.0).or_default();
        *looks += 1;
        if *looks <= slow {
            return Ok(None);
        }
        let draw = fake.answers.remove(&stamp.sequence.0);
        Ok(draw.map(|draw| Reply::Drawn {
            basis: SnapshotBasis {
                document: Document(0),
                snapshot: operandi_kit_api::identity::Snapshot(0),
                revision: operandi_kit_api::identity::Revision(0),
            },
            draw,
        }))
    }

    fn cancel(&self, stamp: RequestStamp) {
        self.0.borrow_mut().answers.remove(&stamp.sequence.0);
    }
}

fn mark(space: Space, depth: Depth, primitive: Primitive) -> DrawPrimitive {
    DrawPrimitive {
        space,
        depth,
        role: ThemeRole::Guide,
        handle: None,
        primitive,
        color: None,
    }
}

/// A ring of the item's radius value and a label, in item space.
fn ring_and_label(arguments: &Value) -> Vec<DrawPrimitive> {
    let radius = arguments["values"]["radius"].as_f64().unwrap();
    vec![
        mark(
            Space::ItemMetres,
            Depth::Tested,
            Primitive::Ring {
                center: [0.; 3],
                normal: [0., 1., 0.],
                radius,
            },
        ),
        mark(
            Space::ItemMetres,
            Depth::Overlay,
            Primitive::Label {
                position: [0.; 3],
                text: "Shape".into(),
            },
        ),
    ]
}

struct Rig {
    a: Operandi,
    kit: String,
    fake: FakePort,
    on: bool,
}

impl Rig {
    fn new(tag: &str, draw_time: bool, draw: Answer) -> Self {
        let kit = format!("draw_{tag}");
        kit_items::set_worker_item_kinds(&kit, kind_manifest(&kit, draw_time));
        let mut a = box_app();
        a.camera.distance = 10.;
        a.display.settings.drawing.locators = true;
        a.run(Command::Mode(Mode::Item));
        let fake = FakePort(Rc::new(RefCell::new(Fake {
            generation: KitGeneration(7),
            calls: Vec::new(),
            answers: BTreeMap::new(),
            draw,
            slow: 0,
            looks: BTreeMap::new(),
        })));
        Self {
            a,
            kit,
            fake,
            on: true,
        }
    }

    fn add(&mut self) -> u64 {
        self.a.execute(&format!("item.create {}.shape", self.kit));
        self.a.editor.scene.selection.item.expect("the new item")
    }

    /// One frame's look at the items, then the answers that came.
    fn frame(&mut self) {
        let mut ports = Ports::new();
        if self.on {
            ports.insert(
                self.kit.clone(),
                Box::new(self.fake.clone()) as Box<dyn DrawPort>,
            );
        }
        let a = &mut self.a;
        let scene = &a.editor.scene;
        let shown = |item: &Item| scene.drawn_in_viewport(item.id, true);
        let revision = super::draw_revision(&a.editor, &[true]);
        for _ in 0..2 {
            a.kit_pythons.item_draws.tick(&Frame {
                scene,
                ports: &ports,
                shown: &shown,
                revision,
                basis: a.editor.kit_callback_basis(),
            });
        }
    }

    fn calls(&self) -> usize {
        self.fake.0.borrow().calls.len()
    }

    fn drawn(&self, id: u64) -> bool {
        self.a.kit_pythons.item_draws.drawing(id).is_some()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        kit_items::set_worker_item_kinds(&self.kit, Vec::new());
    }
}

fn view_rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))
}

#[test]
fn a_kit_item_shows_its_drawing_and_moving_it_never_asks_again() {
    let mut rig = Rig::new("move", false, Box::new(ring_and_label));
    let id = rig.add();
    assert!(!rig.drawn(id), "the box until the kit answers");
    rig.frame();
    assert_eq!(rig.calls(), 1);
    assert!(rig.drawn(id));
    let drawing = rig.a.kit_pythons.item_draws.drawing(id).unwrap().clone();
    assert_eq!(drawing.list.len(), 2);
    // The locator pass paints the drawing in place of the box.
    let item = rig.a.editor.scene.item(id).unwrap().clone();
    let ctx = egui::Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        let painter = egui::Painter::new(ctx.clone(), egui::LayerId::background(), view_rect());
        assert!(rig.a.draw_kit_item_drawing(&painter, view_rect(), &item));
    });
    // Move, rotate and parent it: the host places the drawing, no call.
    rig.a
        .editor
        .scene
        .item_mut(id)
        .unwrap()
        .transform
        .translation = DVec3::new(3., 0., 0.);
    rig.frame();
    rig.a.editor.scene.item_mut(id).unwrap().transform.rotation = DVec3::new(0., 45., 0.);
    rig.frame();
    let mesh = rig.a.editor.scene.items[0].id;
    rig.a.editor.scene.item_mut(id).unwrap().parent = Some(mesh);
    rig.frame();
    rig.a.run(Command::ClearSelection);
    rig.frame();
    assert_eq!(rig.calls(), 1);
    assert!(rig.drawn(id));
}

#[test]
fn a_hidden_item_isnt_asked_until_it_shows() {
    let mut rig = Rig::new("hidden", false, Box::new(ring_and_label));
    let id = rig.add();
    rig.a
        .execute(&format!("item.visibility item:{id} visible:false"));
    assert!(
        !rig.a.editor.scene.item(id).unwrap().visible,
        "{}",
        rig.a.status
    );
    rig.frame();
    assert_eq!(rig.calls(), 0);
    rig.a.run(Command::Undo);
    rig.frame();
    assert_eq!(rig.calls(), 1);
    assert!(rig.drawn(id));
}

#[test]
fn a_value_change_asks_once_and_undo_shows_the_old_drawing() {
    let mut rig = Rig::new("value", false, Box::new(ring_and_label));
    let id = rig.add();
    rig.frame();
    let first = rig.a.kit_pythons.item_draws.drawing(id).unwrap().id;
    rig.a.execute(&format!("item.channel radius 2 item:{id}"));
    rig.frame();
    rig.frame();
    assert_eq!(rig.calls(), 2, "exactly one new call");
    let second = rig.a.kit_pythons.item_draws.drawing(id).unwrap().clone();
    assert!(matches!(
        second.list[0].primitive,
        Primitive::Ring { radius, .. } if radius == 2.
    ));
    rig.a.run(Command::Undo);
    rig.frame();
    assert_eq!(rig.calls(), 2, "the old answer is kept");
    assert_eq!(rig.a.kit_pythons.item_draws.drawing(id).unwrap().id, first);
}

/// The radius of the ring `id` shows; `None` while it shows its box.
fn shown_radius(rig: &Rig, id: u64) -> Option<f64> {
    let drawing = rig.a.kit_pythons.item_draws.drawing(id)?;
    drawing.list.iter().find_map(|mark| match mark.primitive {
        Primitive::Ring { radius, .. } => Some(radius),
        _ => None,
    })
}

/// A drag changes the value every frame while the worker needs a few frames
/// for each answer: no answer is ever for the newest value.
#[test]
fn a_drag_faster_than_the_kit_follows_behind_and_never_shows_the_box() {
    let mut rig = Rig::new("fast", false, Box::new(ring_and_label));
    let id = rig.add();
    rig.frame();
    assert!(rig.drawn(id));
    rig.fake.0.borrow_mut().slow = 3;
    let mut shown = Vec::new();
    for step in 1..=40 {
        let radius = 1. + f64::from(step) * 0.01;
        rig.a
            .execute(&format!("item.channel radius {radius} item:{id}"));
        rig.frame();
        shown.push(shown_radius(&rig, id).unwrap_or_else(|| panic!("the box at step {step}")));
    }
    assert!(
        shown.is_sorted(),
        "never back to an older answer: {shown:?}"
    );
    assert!(shown[39] > 1.3, "it follows the drag: {shown:?}");
    for _ in 0..12 {
        rig.frame();
    }
    assert_eq!(
        shown_radius(&rig, id),
        Some(1.4),
        "at rest it is the newest"
    );
}

#[test]
fn an_answer_that_comes_after_an_undo_does_not_replace_the_wanted_one() {
    let mut rig = Rig::new("late", false, Box::new(ring_and_label));
    let id = rig.add();
    rig.frame();
    for radius in [2, 3] {
        rig.a
            .execute(&format!("item.channel radius {radius} item:{id}"));
        rig.frame();
        rig.frame();
    }
    assert_eq!(shown_radius(&rig, id), Some(3.));
    rig.fake.0.borrow_mut().slow = 3;
    rig.a.execute(&format!("item.channel radius 4 item:{id}"));
    rig.frame();
    rig.a.run(Command::Undo);
    rig.a.run(Command::Undo);
    for _ in 0..8 {
        rig.frame();
        assert_eq!(shown_radius(&rig, id), Some(2.));
    }
    assert_eq!(rig.calls(), 4, "the answer for 2 was kept all along");
}

#[test]
fn kit_off_shows_the_box_and_on_again_the_drawing() {
    let mut rig = Rig::new("off", false, Box::new(ring_and_label));
    let id = rig.add();
    rig.frame();
    assert!(rig.drawn(id));
    rig.on = false;
    rig.frame();
    assert!(!rig.drawn(id));
    // A new generation of the worker: asked again, drawn again.
    rig.fake.0.borrow_mut().generation = KitGeneration(8);
    rig.on = true;
    rig.frame();
    assert_eq!(rig.calls(), 2);
    assert!(rig.drawn(id));
}

#[test]
fn a_bad_list_leaves_its_item_the_box_and_says_so_once() {
    // The items ask in the order they were added: the first draws well.
    let asked = std::cell::Cell::new(0);
    let bad = move |arguments: &Value| {
        let mut list = ring_and_label(arguments);
        asked.set(asked.get() + 1);
        match asked.get() {
            2 => list.push(mark(
                Space::ItemMetres,
                Depth::Tested,
                Primitive::Point {
                    position: [f64::NAN, 0., 0.],
                },
            )),
            3 => list.push(mark(
                Space::ItemMetres,
                Depth::Overlay,
                Primitive::Label {
                    position: [0.; 3],
                    text: "x".repeat(1_000),
                },
            )),
            4 => list.push(mark(
                Space::LogicalPoints,
                Depth::Overlay,
                Primitive::Point {
                    position: [1., 1., 0.],
                },
            )),
            5 => list[0].handle = Some(operandi_kit_api::identity::HandleId(1)),
            _ => {}
        }
        list
    };
    let mut rig = Rig::new("bad", false, Box::new(bad));
    let ids: Vec<u64> = (0..5).map(|_| rig.add()).collect();
    rig.frame();
    let reports = rig.a.kit_pythons.item_draws.take_reports();
    assert!(rig.drawn(ids[0]), "the good item draws");
    for id in &ids[1..] {
        assert!(!rig.drawn(*id), "item {id} keeps its box");
    }
    assert_eq!(reports.len(), 4, "{reports:?}");
    // Nothing changed: no new calls and no new diagnostics.
    rig.a.run(Command::ClearSelection);
    rig.frame();
    assert_eq!(rig.calls(), 5);
    assert!(rig.a.kit_pythons.item_draws.take_reports().is_empty());
}

#[test]
fn draw_time_asks_again_when_scrubbing_and_without_it_not() {
    for (timed, calls) in [(true, 3), (false, 1)] {
        let mut rig = Rig::new(&format!("time_{timed}"), timed, Box::new(ring_and_label));
        rig.add();
        rig.frame();
        for frame in [5, 9] {
            let seconds = f64::from(frame) / 24.;
            rig.a.editor.scene.time.current = operandi_core::time_tick::Tick::from_seconds(seconds);
            rig.frame();
        }
        assert_eq!(rig.calls(), calls, "draw_time {timed}");
        if timed {
            assert!(rig.fake.0.borrow().calls[2]["time_ticks"].is_i64());
        } else {
            assert!(rig.fake.0.borrow().calls[0].get("time_ticks").is_none());
        }
    }
}

#[test]
fn a_click_on_the_ring_picks_the_item_and_selected_it_takes_the_selection_colour() {
    let mut rig = Rig::new("pick", false, Box::new(ring_and_label));
    let id = rig.add();
    rig.a
        .editor
        .scene
        .item_mut(id)
        .unwrap()
        .transform
        .translation = DVec3::new(4., 0., 0.);
    rig.a.run(Command::ClearSelection);
    rig.frame();
    let r = view_rect();
    // The ring's edge, seen from the top: radius 0.5 around (4, 0, 0).
    let p = rig.a.camera.project(DVec3::new(4.5, 0., 0.), r).unwrap().0;
    assert_eq!(rig.a.pick_glyph(p, r), Some(id));
    let far = rig.a.camera.project(DVec3::new(-4., 0., 3.), r).unwrap().0;
    assert_eq!(rig.a.pick_glyph(far, r), None);
    let drawing = rig.a.kit_pythons.item_draws.drawing(id).unwrap().clone();
    let world = rig.a.editor.scene.world_matrix(id).unwrap();
    let strokes = &mut rig.a.kit_pythons.item_draws.strokes;
    let (plain, plain_generation, _) = strokes.strokes(id, &drawing, world, false, false);
    let (picked, picked_generation, _) = strokes.strokes(id, &drawing, world, true, false);
    assert_ne!(plain_generation, picked_generation);
    assert_eq!(picked[0].color, crate::theme::viewport::selection());
    assert_eq!(plain[0].color, view::role_color(ThemeRole::Guide, false));
    // Orbiting re-uses the strokes: same placement, same generation.
    let (_, again, _) = strokes.strokes(id, &drawing, world, true, false);
    assert_eq!(again, picked_generation);
}

#[test]
fn drawings_are_not_saved_and_the_item_reopens_with_or_without_the_kit() {
    let mut rig = Rig::new("save", false, Box::new(ring_and_label));
    let id = rig.add();
    rig.a
        .execute(&format!("item.channel radius 1.25 item:{id}"));
    let before = operandi_core::persistence::encode(&rig.a.editor.scene).unwrap();
    rig.frame();
    assert!(rig.drawn(id));
    let after = operandi_core::persistence::encode(&rig.a.editor.scene).unwrap();
    assert_eq!(before, after, "the drawing adds nothing to the file");
    let reopened = operandi_core::persistence::decode(&after).unwrap();
    assert_eq!(
        reopened.item(id).unwrap().kit,
        rig.a.editor.scene.item(id).unwrap().kit
    );
    // Without the kit: the same item and values, shown as needing it.
    kit_items::set_worker_item_kinds(&rig.kit, Vec::new());
    let without = operandi_core::persistence::decode(&after).unwrap();
    let kit = without.item(id).unwrap().kit.as_deref().unwrap();
    assert!(!kit.installed());
    assert_eq!(kit.values["radius"], serde_json::json!(1.25));
    assert_eq!(operandi_core::persistence::encode(&without).unwrap(), after);
}

#[test]
fn the_query_says_which_kit_is_off() {
    let mut rig = Rig::new("query", false, Box::new(ring_and_label));
    let id = rig.add();
    rig.a.execute(&format!("operandi.kit.itemDraw item:{id}"));
    assert!(rig.a.status.contains("is off"), "{}", rig.a.status);
    let mesh = rig.a.editor.scene.items[0].id;
    rig.a.execute(&format!("operandi.kit.itemDraw item:{mesh}"));
    assert!(rig.a.status.contains("kit"), "{}", rig.a.status);
}

/// Speed probe (A1 proof 9; run with `--ignored --nocapture`): 10,000
/// items of 200 primitives each (rings and lines, a label each). Prints
/// the stroke build for all of them (once per drawing or selection
/// change) and the per-frame cost a view pays while orbiting (re-using
/// every stroke list). The GPU side is the Mac huge-scene run's.
#[test]
#[ignore]
fn item_drawing_speed_probe() {
    const ITEMS: u64 = 10_000;
    const PRIMITIVES: usize = 200;
    let list: Vec<DrawPrimitive> = (0..PRIMITIVES)
        .map(|i| {
            let x = i as f64 * 0.01;
            match i % 3 {
                0 => mark(
                    Space::ItemMetres,
                    Depth::Tested,
                    Primitive::Ring {
                        center: [x, 0., 0.],
                        normal: [0., 1., 0.],
                        radius: 0.2,
                    },
                ),
                1 => mark(
                    Space::ItemMetres,
                    Depth::Tested,
                    Primitive::Line {
                        start: [x, 0., 0.],
                        end: [x, 1., 0.],
                    },
                ),
                _ => mark(
                    Space::ItemMetres,
                    Depth::Overlay,
                    Primitive::Label {
                        position: [x, 1., 0.],
                        text: format!("{i}"),
                    },
                ),
            }
        })
        .collect();
    let bytes = kit_draw_check::byte_size(&list);
    println!(
        "one list: {bytes} bytes; {ITEMS} items: {} MB",
        (bytes as u64 * ITEMS) >> 20
    );
    assert!(bytes <= ITEM_BUDGET_BYTES);
    assert!(bytes as u64 * ITEMS <= KIT_BUDGET_BYTES as u64);
    let drawing = Drawing {
        list,
        bytes,
        id: 1,
        surfaces: Vec::new(),
        came: std::time::Instant::now(),
        changed: false,
    };
    let mut cache = view::StrokeCache::default();
    let start = std::time::Instant::now();
    let mut vertices = 0;
    for id in 0..ITEMS {
        let world = DMat4::from_translation(DVec3::new(id as f64, 0., 0.));
        vertices += cache.strokes(id, &drawing, world, false, false).0.len();
    }
    println!("build: {:?} for {vertices} stroke corners", start.elapsed());
    let start = std::time::Instant::now();
    for id in 0..ITEMS {
        let world = DMat4::from_translation(DVec3::new(id as f64, 0., 0.));
        let _ = cache.strokes(id, &drawing, world, false, false);
    }
    println!("orbit frame (all re-used): {:?}", start.elapsed());
}

use glam::DMat4;

mod mesh_tests;
mod surface_tests;

/// A ring in the kit's own orange and a label in its role's colour.
fn orange_ring(arguments: &Value) -> Vec<DrawPrimitive> {
    let mut list = ring_and_label(arguments);
    list[0].color = Some([1., 0.5, 0.]);
    list
}

#[test]
fn a_kits_own_colour_draws_unless_the_item_is_selected() {
    let mut rig = Rig::new("colour", false, Box::new(orange_ring));
    let id = rig.add();
    rig.a.run(Command::ClearSelection);
    rig.frame();
    let drawing = rig.a.kit_pythons.item_draws.drawing(id).unwrap().clone();
    let world = rig.a.editor.scene.world_matrix(id).unwrap();
    let orange = egui::Color32::from_rgb(255, 128, 0);
    assert_eq!(view::draw_color(&drawing.list[0], false), orange);
    // The label gave none: its role's theme colour, as before (compared
    // loosely: other tests switch the theme while this one runs).
    assert_eq!(drawing.list[1].color, None);
    assert_ne!(view::draw_color(&drawing.list[1], false), orange);
    let strokes = &mut rig.a.kit_pythons.item_draws.strokes;
    let (plain, ..) = strokes.strokes(id, &drawing, world, false, false);
    assert!(plain.iter().all(|corner| corner.color == orange));
    // UIC-331: selected, the item draws in the selection colour anyway.
    let (picked, ..) = strokes.strokes(id, &drawing, world, true, false);
    assert!(
        picked
            .iter()
            .all(|corner| corner.color == crate::theme::viewport::selection())
    );
}
