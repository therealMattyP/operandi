//! Quads on Text and Rich Text (#3108, Operandi's own extra).
//!
//! Acceptance criteria:
//! 1. Every letter you can type gets four-sided polygons only, covering
//!    what the ordinary fill covers, with the outline closed.
//! 2. A letter's quads share their points, so it bevels as one piece.
//! 3. Rich Text's Solid puts walls on the same points: a closed solid.
//! 4. Off is today's text and saves as before; on needs the new version
//!    and survives save and reopen, undo and redo.
//! 5. Bezier, Curves and Points take no notice of it.
use crate::mesh_stack_tools::{add, ok, with_base};
use operandi_core::mesh_stack::Runtime;
use operandi_core::*;
use serde_json::{Value, json};
use std::collections::HashMap;

const TEXT: &str = "prim.text.item";
const RICH: &str = "typeop.richtext.item";
const KEYBOARD: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz\
                        0123456789!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";

fn letters(text: &str, font: &str, quads: bool) -> Mesh {
    text::text_geometry(&TextParameters {
        text: text.into(),
        font: font.into(),
        quads,
        ..Default::default()
    })
    .unwrap()
}

fn step(id: &str, values: Value) -> Mesh {
    let (mut e, item) = with_base(Mesh::default());
    add(&mut e, item, id, values);
    ok(&e, item)
}

fn only_quads(m: &Mesh) -> bool {
    m.faces.iter().all(|f| f.vertices.len() == 4)
}

fn edge_uses(m: &Mesh) -> HashMap<(u32, u32), u32> {
    let mut uses = HashMap::new();
    for f in m.faces.iter() {
        for (i, &a) in f.vertices.iter().enumerate() {
            let b = f.vertices[(i + 1) % f.vertices.len()];
            *uses.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    uses
}

fn area(m: &Mesh) -> f64 {
    let twice = |f: &Face| {
        let at = |i: usize| m.vertices[f.vertices[i % f.vertices.len()] as usize].truncate();
        (0..f.vertices.len())
            .map(|i| at(i).perp_dot(at(i + 1)))
            .sum::<f64>()
    };
    m.faces.iter().map(twice).sum::<f64>() / 2.
}

#[test]
fn every_letter_you_can_type_is_all_quads() {
    for letter in KEYBOARD.chars() {
        let text = letter.to_string();
        let quads = letters(&text, text::DEFAULT_FONT, true);
        let plain = letters(&text, text::DEFAULT_FONT, false);
        assert!(!quads.faces.is_empty() && only_quads(&quads), "{letter}");
        let (a, b) = (area(&quads), area(&plain));
        assert!((a - b).abs() < 1e-6 * b, "{letter}: {a} isn't {b}");
        for f in 0..quads.faces.len() {
            quads
                .surface_triangles(f)
                .unwrap_or_else(|e| panic!("{letter}, polygon {f}: {e}"));
        }
        assert!(edge_uses(&quads).values().all(|&n| n <= 2), "{letter}");
    }
}

#[test]
fn simple_letters_take_few_quads() {
    let count = |text| letters(text, "Hack", true).faces.len();
    assert!(count("L") <= 3, "L takes {}", count("L"));
    assert!(count("E") <= 8, "E takes {}", count("E"));
}

#[test]
fn a_letters_quads_share_their_points() {
    // H is one shape without holes: points − edges + polygons is 1 for one
    // piece. The ordinary fill gives each polygon its own points.
    let h = letters("H", text::DEFAULT_FONT, true);
    let edges = edge_uses(&h).len() as i64;
    let pieces = h.vertices.len() as i64 - edges + h.faces.len() as i64;
    assert_eq!(pieces, 1);
    // Every polygon bevelled as one group keeps its outline whole.
    let (mut e, item) = with_base(Mesh::default());
    add(&mut e, item, TEXT, json!({ "text": "H", "quads": true }));
    assert_eq!(ok(&e, item), h);
    let open = edge_uses(&h).values().filter(|&&n| n == 1).count();
    add(
        &mut e,
        item,
        "poly.bevel.item",
        json!({ "shift": 0.05, "group": true }),
    );
    let bevelled = ok(&e, item);
    assert!(only_quads(&bevelled));
    assert_eq!(bevelled.faces.len(), h.faces.len() + open);
}

#[test]
fn flip_and_uvs_follow_the_quads() {
    let p = TextParameters {
        text: "B".into(),
        quads: true,
        flip: true,
        make_uvs: true,
        ..Default::default()
    };
    let m = text::text_geometry(&p).unwrap();
    assert!((0..m.faces.len()).all(|f| m.normal(f).z < -0.99));
    let uvs = m.uv_maps.values().next().unwrap();
    assert_eq!(uvs.len(), m.faces.len());
}

#[test]
fn rich_text_solid_is_a_closed_solid_of_quads() {
    for text in ["Rag&8", "ÇęÅ"] {
        let solid = json!({ "text": text, "outputMode": 1, "quads": true });
        let m = step(RICH, solid);
        assert!(only_quads(&m), "{text}");
        assert!(edge_uses(&m).values().all(|&n| n == 2), "{text}");
    }
    let faces = step(RICH, json!({ "text": "Rag&8", "quads": true }));
    assert!(only_quads(&faces));
}

#[test]
fn curves_and_points_take_no_notice() {
    for (id, key, value) in [
        (TEXT, "type", 1),
        (RICH, "outputMode", 2),
        (RICH, "outputMode", 3),
    ] {
        let with = |quads: bool| step(id, json!({ "text": "Ea", key: value, "quads": quads }));
        assert_eq!(with(true), with(false), "{id} {value}");
    }
}

#[test]
fn off_saves_as_before_and_on_survives_save_reopen_and_undo() {
    let version = scene_features::version_of("text_quads").unwrap();
    for id in [TEXT, RICH] {
        let (mut e, item) = with_base(Mesh::default());
        let op = add(&mut e, item, id, json!({ "text": "Ea" }));
        let plain = ok(&e, item);
        let written = |e: &Editor| -> Value {
            serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap()
        };
        assert!(written(&e)["version"].as_u64().unwrap() < u64::from(version));
        assert!(!written(&e).to_string().contains("\"quads\""));

        let values = json!({ "quads": true }).as_object().unwrap().clone();
        e.dispatch(Command::MeshOpSet { op, values }).unwrap();
        let quads = ok(&e, item);
        assert!(only_quads(&quads) && !only_quads(&plain));
        assert_eq!(written(&e)["version"], version);
        let saved = persistence::encode(&e.scene).unwrap();
        let back = persistence::decode(&saved).unwrap();
        assert_eq!(back, e.scene);
        let fresh = Runtime::default();
        let shown = fresh.current(&back, back.item(item).unwrap()).unwrap();
        assert_eq!(*shown.mesh, quads);

        e.dispatch(Command::Undo).unwrap();
        assert_eq!(ok(&e, item), plain);
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(ok(&e, item), quads);
    }
}
