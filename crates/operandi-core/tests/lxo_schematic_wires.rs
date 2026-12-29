//! LXO import: a modifier that is also shown in a schematic keeps the
//! wires into it. The file is written by this test from the format's
//! layout.
use operandi_core::{Editor, animation, evaluate, lxo};

type Record = ([u8; 4], Vec<u8>);

fn text(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.push(0);
    if !(s.len() + 1).is_multiple_of(2) {
        out.push(0);
    }
}
fn u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn f32(out: &mut Vec<u8>, v: f64) {
    out.extend_from_slice(&(v as f32).to_be_bytes());
}

fn chunk(out: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(id);
    u32(out, data.len() as u32);
    out.extend_from_slice(data);
    if !data.len().is_multiple_of(2) {
        out.push(0);
    }
}

fn record(id: &[u8; 4], fill: impl FnOnce(&mut Vec<u8>)) -> Record {
    let mut d = Vec::new();
    fill(&mut d);
    (*id, d)
}

fn link(graph: &str, target: u32) -> Record {
    record(b"LINK", |d| {
        text(d, graph);
        u32(d, target);
        u32(d, 0);
    })
}

/// A wire from this item's `channel`; `place` counts the inputs of a
/// channel that takes several.
fn wire_at(channel: &str, to: u32, input: &str, place: u32) -> Record {
    channel_link("chanLinks", channel, to, input, place)
}

fn channel_link(graph: &str, channel: &str, to: u32, input: &str, place: u32) -> Record {
    record(b"CLNK", |d| {
        text(d, graph);
        text(d, channel);
        u32(d, to);
        text(d, input);
        u32(d, 0);
        u32(d, place);
    })
}

fn wire(channel: &str, to: u32, input: &str) -> Record {
    wire_at(channel, to, input, 0)
}

fn word(channel: &str, value: &str) -> Record {
    record(b"CHNS", |d| {
        text(d, channel);
        text(d, value);
    })
}

fn xyz(base: &str, v: [f64; 3]) -> Record {
    record(b"CHNV", |d| {
        text(d, base);
        u16(d, 2);
        u16(d, 3);
        for (axis, x) in ["X", "Y", "Z"].iter().zip(v) {
            text(d, axis);
            f32(d, x);
        }
    })
}

struct File(Vec<u8>);

impl File {
    fn new() -> File {
        let mut f = File(Vec::new());
        f.add(b"VRSN", |d| {
            u32(d, 16);
            u32(d, 0);
            text(d, "Test writer");
        });
        f.add(b"ENCO", |d| u32(d, 2));
        f.add(b"IASS", |_| ());
        f.add(b"TAGS", |d| text(d, "Default"));
        f.add(b"CHNM", |d| {
            u32(d, 1);
            text(d, "enable");
        });
        f
    }
    fn add(&mut self, id: &[u8; 4], fill: impl FnOnce(&mut Vec<u8>)) {
        let mut d = Vec::new();
        fill(&mut d);
        chunk(&mut self.0, id, &d);
    }
    fn item(&mut self, kind: &str, id: u32, name: &str, records: &[Record]) {
        self.add(b"ITEM", |d| {
            text(d, kind);
            text(d, name);
            u32(d, id);
            for (rid, data) in records {
                d.extend_from_slice(rid);
                u16(d, data.len() as u16);
                d.extend_from_slice(data);
                if !data.len().is_multiple_of(2) {
                    d.push(0);
                }
            }
        });
    }
    /// A translation or rotation of item `of`.
    fn transform(&mut self, kind: &str, id: u32, of: u32, v: [f64; 3], more: &[Record]) {
        let base = if kind == "translation" { "pos" } else { "rot" };
        let mut all = vec![word("type", "core"), xyz(base, v), link("xfrmCore", of)];
        all.extend_from_slice(more);
        self.item(kind, id, "", &all);
    }
    fn import(mut self) -> lxo::Candidate {
        self.add(b"ACTN", |d| {
            text(d, "setup");
            text(d, "setup");
            u32(d, 2);
        });
        let mut out = b"FORM".to_vec();
        u32(&mut out, self.0.len() as u32 + 4);
        out.extend_from_slice(b"LXOB");
        out.extend_from_slice(&self.0);
        let mut go = |_: &str| true;
        lxo::parse(&out, &mut lxo::Control::new(&mut go)).expect("imports")
    }
}

#[test]
fn a_modifier_shown_in_a_schematic_keeps_its_wires() {
    let mut f = File::new();
    // The schematic's node for the Math comes first and points at its
    // channels.
    let shows = |channel| channel_link("schmChan", "(none)", 20, channel, 0);
    f.item("schmNode", 30, "", &[shows("input1"), shows("input2")]);
    f.item("locator", 1, "Lead", &[]);
    f.transform(
        "translation",
        11,
        1,
        [3., 2., 0.],
        &[wire("pos.X", 20, "input1"), wire("pos.Y", 20, "input2")],
    );
    f.item("locator", 2, "Out", &[]);
    f.transform("translation", 12, 2, [0.; 3], &[]);
    f.item(
        "cmMathBasic",
        20,
        "",
        &[word("operation", "mul"), wire("output", 12, "pos.X")],
    );
    let scene = f.import().scene;
    let id = scene.items.iter().find(|i| i.name == "Out").unwrap().id;
    let e = Editor {
        scene,
        ..Default::default()
    };
    let shown = e.evaluated(evaluate::Purpose::Final);
    let x = animation::read(&shown, &animation::ChannelKey::new(id, "pos.X"));
    assert_eq!(x, Some(6.));
}
