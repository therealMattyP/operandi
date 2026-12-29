//! Big LXO scenes, such as a CAD model with thousands of parts and a
//! renderer plug-in's materials (Greg's report, 2026-12-23): no fixed count
//! of chunks, records or text refuses a file. What the file needs in
//! memory is the only bound, so a hostile file still can't take more than
//! the import may use.
use crate::lxo_kept::{File, chan_link, float, import, link, string};
use operandi_core::lxo;

const NAMES: [&str; 2] = ["roughness", "script"];
const ROUGHNESS: u16 = 0;
const SCRIPT: u16 = 1;

/// Why the file is refused under this much working memory.
fn refusal(bytes: &[u8], working_bytes: usize) -> lxo::Error {
    let mut go = |_: &str| true;
    let mut control = lxo::Control::new(&mut go);
    control.limits.working_bytes = working_bytes;
    let refused = lxo::parse(bytes, &mut control).err();
    refused.expect("the file is refused")
}

/// `parts` one-quad meshes.
fn parts(parts: u32) -> File {
    let mut f = File::new(&["Steel"], &NAMES);
    for id in 1..=parts {
        f.layer("Part", id);
        f.quad();
    }
    for id in 1..=parts {
        let assembly = link("parent", 2_000_000 + id / 50, 0);
        f.item("mesh", "Part", id, &[assembly]);
    }
    f
}

#[test]
fn a_scene_of_thousands_of_parts_opens() {
    // Five chunks a part: over the 100,000 that used to be the most.
    let count = 21_000;
    let c = import(&parts(count).bytes());
    assert_eq!(c.report.meshes, count as usize);
    assert_eq!(c.report.polygons, count as usize);
}

#[test]
fn a_million_plug_in_records_open_and_are_kept() {
    // Over the million records and the 16 MiB of text that used to be the
    // most, in items of a renderer Operandi has no reader for.
    let mut f = parts(1);
    let script = "x".repeat(20_000);
    let items = 1_100;
    for id in 0..items {
        let mut records = vec![
            link("parent", 1, 0),
            string(SCRIPT, &script),
            chan_link("output", 1, "oc_materialnode"),
        ];
        records.resize(1_000, float(ROUGHNESS, 0.5));
        f.item("cmOctaneUniversalmat", "Mat", 100 + id, &records);
    }
    let c = import(&f.bytes());
    assert_eq!(c.report.polygons, 1);
    let kept = &c.scene.lxo_kept.items;
    let materials = kept.iter().filter(|k| k.kind == "cmOctaneUniversalmat");
    assert_eq!(materials.count(), items as usize);
}

#[test]
fn a_mesh_keeps_the_uv_maps_that_fit() {
    let mut f = File::new(&["Steel"], &NAMES);
    f.layer("Part", 1);
    f.quad();
    for map in 0..70 {
        let mut d = b"TXUV\0\x02".to_vec();
        d.extend_from_slice(format!("UV {map:03}\0\0").as_bytes());
        // Point 0 at (0, 0).
        d.extend_from_slice(&[0; 10]);
        f.chunk(b"VMAP", &d);
    }
    f.item("mesh", "Part", 1, &[]);
    let c = import(&f.bytes());
    let mesh = &c
        .scene
        .items
        .iter()
        .find(|i| i.name == "Part")
        .unwrap()
        .mesh;
    // "Texture", which every mesh has, and the file's first 63.
    assert_eq!(mesh.uv_maps.len(), 64);
    assert!(mesh.uv_maps.contains_key("UV 062"));
    let note = "Part: 7 UV map(s) left out (a mesh holds at most 64)";
    assert!(
        c.report.notes.iter().any(|n| n == note),
        "{:?}",
        c.report.notes
    );
}

#[test]
fn a_scene_past_the_memory_budget_is_refused_in_plain_words() {
    let e = refusal(&parts(2_000).bytes(), 4 << 20);
    assert_eq!(e.category, "resource_limit");
    let shown = e.to_string();
    assert!(
        shown.starts_with("This scene is too big to open with the memory that's free right now."),
        "{shown}"
    );
    assert!(
        !shown.contains("resource_limit") && !shown.contains("Bounded"),
        "{shown}"
    );
}

#[test]
fn a_small_file_cannot_repeat_a_long_name_past_the_budget() {
    // 300 kB of file would copy one 100 kB channel name 10,000 times.
    let long = "n".repeat(100_000);
    let mut f = File::new(&["Steel"], &[&long]);
    f.layer("Part", 1);
    f.quad();
    f.item("mesh", "Part", 1, &[]);
    for id in 0..10_000 {
        f.item("x", "", 100 + id, &[float(0, 1.)]);
    }
    let e = refusal(&f.bytes(), 256 << 20);
    assert_eq!(e.category, "resource_limit");
}

#[test]
fn a_damaged_file_is_refused_in_plain_words() {
    let mut f = parts(1);
    f.chunk(b"PNTS", &[0; 10]);
    let shown = refusal(&f.bytes(), 1 << 30).to_string();
    assert!(
        shown.starts_with("Operandi couldn't open this LXO file: PNTS size"),
        "{shown}"
    );
}

/// An action layer's record of one number: channel, type, no envelope.
fn action_float(channel: u16, value: f32) -> ([u8; 4], Vec<u8>) {
    let mut d = channel.to_be_bytes().to_vec();
    d.extend_from_slice(&2u16.to_be_bytes());
    d.extend_from_slice(&0u16.to_be_bytes());
    d.extend_from_slice(&value.to_be_bytes());
    (*b"CHAN", d)
}

/// Opt-in: how long a big CAD scene with plug-in materials takes, and the
/// memory charged for it.
/// `cargo test --release --workspace -- big_cad_scene_timing --ignored --nocapture`
#[test]
#[ignore = "a timing probe"]
fn big_cad_scene_timing() {
    for count in [25_000, 50_000, 100_000] {
        let mut f = parts(count);
        // Each part under one of its assembly's locators, with a position
        // and its values in an action, as a CAD conversion has them.
        let mut values = Vec::new();
        for id in 1..=count {
            let (group, position) = (2_000_000 + id / 50, 3_000_000 + id);
            if id % 50 == 0 || id == 1 {
                f.item("groupLocator", "Assembly", group, &[]);
            }
            f.item("translation", "", position, &[link("xfrmCore", id, 0)]);
            values.push((*b"ITEM", position.to_be_bytes().to_vec()));
            values.extend((0..5).map(|_| action_float(ROUGHNESS, 0.5)));
        }
        f.action("scene", "scene", 901, &values);
        for id in 0..count / 10 {
            let mut records = vec![link("parent", 1, 0), string(SCRIPT, "return 0.5;")];
            records.resize(500, float(ROUGHNESS, 0.5));
            f.item("cmOctaneUniversalmat", "Mat", 1_000_000 + id, &records);
        }
        let bytes = f.bytes();
        let start = std::time::Instant::now();
        let mut go = |_: &str| true;
        let mut control = lxo::Control::new(&mut go);
        control.limits.working_bytes = 16 << 30;
        lxo::parse(&bytes, &mut control).unwrap();
        eprintln!(
            "{count} parts, {} MiB file: {:.1?}, {} MiB charged",
            bytes.len() >> 20,
            start.elapsed(),
            control.used >> 20
        );
    }
}
