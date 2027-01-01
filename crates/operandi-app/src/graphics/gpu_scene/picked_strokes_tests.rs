//! The wire's own strokes as the selected polygons' outlines are the
//! outlines the list used to hold, and stay so through every edit.
use super::super::looked_up_weights::tests::{Setup, app, frame, picture, same};
use super::super::{Source, one_record_per_stroke, set_per_stroke_from};
use super::{BLOCK, JOIN, LISTED, PickedStrokes};
use crate::gpu_scene::{EdgeVertex, ItemGeometry, Resident};
use crate::graphics::drawing_equivalence_tests::wavy;
use crate::perf_drags_tests::{Bench, one, report};
use crate::*;
use glam::DMat4;
use operandi_core::{Item, shading::SmoothingSettings, subdivision::Toggle};
use std::collections::BTreeSet;

type Picks = Option<(bool, BTreeSet<u32>, BTreeSet<u32>)>;

fn picks(faces: impl IntoIterator<Item = u32>) -> Picks {
    Some((false, faces.into_iter().collect(), BTreeSet::new()))
}

/// Each outline's two ends, either way round, and how many polygons it
/// counts for.
fn outlines(strokes: impl IntoIterator<Item = (EdgeVertex, u32)>) -> Vec<([[u32; 3]; 2], u32)> {
    let mut all: Vec<_> = strokes
        .into_iter()
        .map(|(e, uses)| {
            let mut ends = [e.a, e.b].map(|p| p.map(f32::to_bits));
            ends.sort_unstable();
            (ends, uses)
        })
        .collect();
    all.sort_unstable();
    // (Two polygons whose wires differ each stroke their edge; a list drew it
    // once for both. The two blend alike, `twice` in the shader.)
    all.dedup_by(|b, a| {
        let same = a.0 == b.0;
        a.1 += if same { b.1 } else { 0 };
        same
    });
    all
}

/// `g`'s outlines are those `Source::highlight` lists for `item`.
fn check(g: &ItemGeometry, item: &Item, place: DMat4, picks: &Picks, what: &str) {
    let cache = crate::subdivision_view::SubdivisionCache::default();
    let smooth = cache.get(item);
    let settings = SmoothingSettings::default();
    let looks = Default::default();
    let picks = (picks.clone()).map(|(whole, faces, mirror)| (whole, faces.into(), mirror.into()));
    let source = Source::patched(
        item,
        place,
        &picks,
        smooth.as_deref(),
        None,
        &settings,
        &looks,
        false,
        None,
    );
    let listed = one_record_per_stroke(&source.highlight().0);
    let listed = outlines(listed.into_iter().map(|e| (e, e.uses as u32)));
    let picked = g.strokes.iter().filter(|e| e.picked > 0);
    let picked = outlines(picked.map(|e| (*e, if e.picked == 2 { 2 } else { 1 })));
    assert!(
        picked == listed,
        "{what}: {} {}",
        picked.len(),
        listed.len()
    );
    assert!(g.highlight.is_empty() && g.highlight_strokes.is_empty());
    assert!(g.picked == Some(PickedStrokes::of(&g.strokes)), "{what}");
}

#[test]
fn the_wire_draws_the_outlines_a_list_held() {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = wavy(40).into();
    a.run(Command::Mode(Mode::Polygon));
    let plain = a.editor.scene.active().unwrap().clone();
    let mut locked = plain.clone();
    locked.elements.locked.faces = (0..1500).step_by(7).collect();
    locked.elements.hidden.faces = (100..300).collect();
    a.run(Command::ToggleSubdivision(Toggle::Subdivision));
    let smooth = a.editor.scene.active().unwrap().clone();

    set_per_stroke_from(Some(100));
    for (name, item) in [("plain", plain), ("locked", locked), ("smooth", smooth)] {
        let faces = item.mesh.faces.len() as u32;
        let cache = crate::subdivision_view::SubdivisionCache::default();
        let place = DMat4::from_rotation_y(0.3);
        let settings = SmoothingSettings::default();
        let mut resident = Resident::default();
        let mut show = |item: &Item, picks: &Picks| {
            let smooth = cache.get(item);
            let (g, _, patch) =
                resident.item(item, place, picks.clone(), smooth.as_deref(), &settings);
            (g, patch)
        };
        show(&item, &picks([]));
        let half = || (0..faces).filter(|f| f % 9 != 4);
        let changes = [
            ("one", picks([200])),
            ("its neighbour", picks([200, 201])),
            ("the neighbour only", picks([201])),
            ("most", picks(half())),
            (
                "one more, and one that isn't there",
                picks(half().chain([4, faces + 5])),
            ),
            ("all", picks(0..faces)),
            ("none", None),
        ];
        for (step, picks) in changes {
            let what = format!("{name}, {step}");
            let (g, patch) = show(&item, &picks);
            let patch = patch.unwrap_or_else(|| panic!("{what}: a patch"));
            assert!(patch.highlight || name != "plain", "{what}");
            check(&g, &item, place, &picks, &what);
        }
        // A drag moves them with the wire.
        let picks = picks(half());
        show(&item, &picks);
        let mut moved = item.clone();
        moved.mesh.vertices[60].y += 0.2;
        let (g, patch) = show(&moved, &picks);
        assert!(!patch.expect("a patch").highlight);
        check(&g, &moved, place, &picks, &format!("{name}, moved"));
    }
    set_per_stroke_from(None);
}

/// The pictures, too, are the ones the list drew.
#[test]
fn the_wire_draws_the_same_pictures() {
    let scenes: [(&str, Setup); 7] = [
        ("plain", |_| {}),
        ("no wireframe", |a| {
            (a.display).set_style(crate::view_display::Style::Shaded, false);
        }),
        ("Advanced", |a| {
            (a.display).set_style(crate::view_display::Style::Advanced, false);
        }),
        ("Wireframe", |a| {
            (a.display).set_style(crate::view_display::Style::Wireframe, false);
        }),
        ("no x-ray", |a| a.selection_preferences.selection_xray = 0),
        ("locked", |a| {
            let item = a.editor.scene.active_mut().unwrap();
            item.elements.locked.faces = (90..140).collect();
        }),
        ("Subdivision", |a| {
            a.run(Command::ToggleSubdivision(Toggle::Subdivision));
        }),
    ];
    let selections = [
        vec![100, 101, 117, 5],
        (0..200).collect(),
        (0..201).filter(|f| f % 5 != 2).collect(),
    ];
    set_per_stroke_from(Some(100));
    let mut differ = Vec::new();
    for (name, setup) in scenes {
        let [now, before] = [false, true].map(|listed| {
            let state = crate::performance_tests::headless_gpu()?;
            LISTED.set(listed);
            let ctx = Context::default();
            let mut a = app(state, &ctx, 16);
            a.display.settings.drawing.weights = false;
            setup(&mut a);
            frame(&mut a, &ctx);
            let bare = picture(&a);
            let mut pictures = Vec::new();
            for (k, faces) in selections.iter().enumerate() {
                a.editor.scene.selection.faces = faces.clone().into();
                for _ in 0..3 {
                    frame(&mut a, &ctx);
                }
                pictures.push(picture(&a));
                // And as a drag leaves them.
                a.editor.scene.active_mut().unwrap().mesh.vertices[60].y += 0.1 + k as f64 * 0.1;
                for _ in 0..3 {
                    frame(&mut a, &ctx);
                }
                let still = pictures[2 * k].clone();
                pictures.push(picture(&a));
                assert!(pictures[2 * k + 1] != still, "{name}: nothing moved");
            }
            LISTED.set(false);
            assert!(!pictures.contains(&bare), "{name}: nothing selected");
            let id = a.editor.scene.active().unwrap().id;
            let geometry = &a.resident_cache.items[&id].geometry;
            // (A subdivision surface may be patches, whose outlines are a list.)
            if geometry.patches.is_none() {
                assert_ne!(geometry.picked.is_some(), listed, "{name}");
            }
            Some(pictures)
        });
        let (Some(now), Some(before)) = (now, before) else {
            println!("no graphics device");
            set_per_stroke_from(None);
            return;
        };
        for (k, (now, before)) in now.iter().zip(&before).enumerate() {
            if !same(now, before, &format!("{name} {k}")) {
                differ.push((name, k));
            }
        }
    }
    set_per_stroke_from(None);
    assert!(differ.is_empty(), "the pictures differ: {differ:?}");
}

/// The card is sent only the stretches of the wire with outlines in them.
#[test]
fn only_the_stretches_with_outlines_are_drawn() {
    let mut counts = vec![0; 40];
    counts[3] = 7;
    counts[4 + JOIN] = 1;
    counts[30] = 2;
    let picked = PickedStrokes(counts);
    let at = |b: usize| (b * BLOCK) as u32;
    assert_eq!(picked.count(), 10);
    assert_eq!(picked.runs(), [at(3)..at(5 + JOIN), at(30)..at(31)]);
    assert!(PickedStrokes::of(&[]).runs().is_empty());
}

/// Whole-frame times with a big mesh's polygons selected, with the outlines
/// listed (`before`) and drawn from the wire (`after`): the view turning,
/// polygons added one at a time as a paint select does, and 40 selected
/// points dragged. `cargo test --release -p operandi-app
/// big_selection_frames -- --ignored --nocapture`; OPERANDI_WEIGHT_SIDES
/// picks the grids (quads a side).
#[test]
#[ignore = "opt-in whole-frame timings; run in release with --nocapture"]
fn big_selection_frames() {
    let sides = std::env::var("OPERANDI_WEIGHT_SIDES").unwrap_or("140,315,1000".into());
    for side in sides.split(',').map(|s| s.parse::<u32>().unwrap()) {
        for (way, listed) in [("before", true), ("after", false)] {
            LISTED.set(listed);
            time_selections(side, way);
            LISTED.set(false);
        }
    }
}

fn time_selections(side: u32, way: &str) {
    const TIMES: u32 = 10;
    let state = crate::performance_tests::headless_gpu().expect("graphics device");
    let ctx = Context::default();
    let device = state.device.clone();
    let mut a = app(state, &ctx, side);
    a.display.settings.drawing.weights = false;
    ctx.data_mut(|d| d.insert_temp(Id::new("simulation-scale"), 2f32));
    let size = vec2(1440., 900.);
    let b = Bench { ctx, device, size };
    let faces = a.editor.scene.active().unwrap().mesh.faces.len() as u32;
    let select = |a: &mut Operandi, count: u32| {
        a.editor.scene.selection.faces = (0..count).collect::<Vec<_>>().into();
        b.frame(a, vec![])
    };
    let drag = |a: &mut Operandi| {
        let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
        for v in &mut mesh.vertices[10..50] {
            v.y += 0.001;
        }
        b.frame(a, vec![])
    };
    let turn = |a: &mut Operandi| {
        a.camera.yaw += 0.01;
        b.frame(a, vec![])
    };
    for _ in 0..5 {
        select(&mut a, 1);
    }
    for (held, count) in [("one", 1), ("half", faces / 2)] {
        let name = format!("{faces}/{way}/{held}");
        one(&format!("{name}/first"), select(&mut a, count));
        let mut orbit: Vec<f64> = (0..TIMES).map(|_| turn(&mut a)).collect();
        report(&format!("{name}/orbit"), &mut orbit);
        let mut paint: Vec<f64> = (1..=TIMES).map(|k| select(&mut a, count + k)).collect();
        report(&format!("{name}/paint"), &mut paint);
        let mut dragged: Vec<f64> = (0..TIMES).map(|_| drag(&mut a)).collect();
        report(&format!("{name}/drag"), &mut dragged);
    }
    one(&format!("{faces}/{way}/all"), select(&mut a, faces));
}
