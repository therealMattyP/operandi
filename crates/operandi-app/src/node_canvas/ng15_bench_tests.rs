//! Opt-in timing benchmark for the shared node canvas: node graph 1.5
//! against the code before it, on identical synthetic graphs. It prints
//! numbers and asserts nothing about speed.
//!
//! The same file builds on both versions: lines ending in `// ng15` use
//! node graph 1.5's API (compact boxes, vertical flow, port fans) and are
//! removed for the older build, which then measures expanded boxes in
//! horizontal flow only.
//!
//! `cargo test --locked --release -p operandi-app ng15_bench -- --ignored --nocapture`
//! `OPERANDI_NG_BENCH_SIZES=100,500` narrows the sizes.
use super::canvas::{CanvasInput, show};
use super::dots::Orientation; // ng15
use super::geometry::ScreenGeometry;
use super::geometry_tests::{node, port, wire};
use super::gesture::CanvasState;
use super::gesture_tests::accepts;
use super::model::Display; // ng15
use super::model::{CanvasModel, Side};
use super::nav::SimpleNav;
use super::paint::{Overlay, paint};
use super::style::CanvasStyle;
use super::view::CanvasView;
use eframe::egui::{
    self, CentralPanel, Context, Event, Frame, LayerId, Painter, Pos2, Rect, pos2, vec2,
};
use std::hint::black_box;
use std::time::Instant;

/// Boxes per row.
const COLUMNS: usize = 50;
/// Samples per measurement (fewer when one sample is slow).
const SAMPLES: usize = 21;
/// Past this many milliseconds a sample, only `FEW` samples are taken.
const SLOW_MS: f64 = 300.;
const FEW: usize = 5;
/// Pointer positions per hit-test sample.
const POINTS: usize = 20;
const SIZES: [usize; 5] = [100, 500, 1_000, 2_500, 5_000];

fn panel() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(1600., 900.))
}

fn boxes(n: usize, inputs: usize) -> CanvasModel {
    let mut m = CanvasModel::default();
    for k in 0..n {
        let (col, row) = ((k % COLUMNS) as f32, (k / COLUMNS) as f32);
        let mut ports: Vec<_> = (0..inputs)
            .map(|i| port(&format!("in{i}"), Side::Input, 20. + 12. * i as f32))
            .collect();
        ports.push(port("out", Side::Output, 20.));
        let mut b = node(&format!("n{k}"), [col * 160., row * 90., 120., 60.], ports);
        b.movable = true;
        m.boxes.push(b);
    }
    m
}

/// Sparse: each box wired to the next (n - 1 wires).
fn sparse(n: usize) -> CanvasModel {
    let mut m = boxes(n, 1);
    for k in 1..n {
        let (from, to) = (format!("n{}", k - 1), format!("n{k}"));
        m.wires
            .push(wire(&format!("w{k}"), (&from, "out"), (&to, "in0")));
    }
    m
}

/// Dense: four wires into every box from seeded earlier boxes (about 4n).
fn dense(n: usize) -> CanvasModel {
    let mut m = boxes(n, 4);
    let mut seed: u32 = 0x00c0_ffee;
    let mut next = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % below
    };
    for k in 1..n {
        for i in 0..4 {
            let from = format!("n{}", next(k));
            m.wires.push(wire(
                &format!("w{k}.{i}"),
                (&from, "out"),
                (&format!("n{k}"), &format!("in{i}")),
            ));
        }
    }
    m
}

/// Median, p95 and worst of `samples` milliseconds.
fn stats(mut v: Vec<f64>) -> [f64; 3] {
    v.sort_by(f64::total_cmp);
    let at = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
    [at(0.5), at(0.95), *v.last().unwrap()]
}

/// Times `f` per sample: `SAMPLES` samples, or `FEW` when the first is slow.
fn sample(mut f: impl FnMut(usize)) -> [f64; 3] {
    let time = |f: &mut dyn FnMut(usize), k| {
        let t = Instant::now();
        f(k);
        t.elapsed().as_secs_f64() * 1e3
    };
    let first = time(&mut f, 0);
    let count = if first > SLOW_MS { FEW } else { SAMPLES };
    let mut v = vec![first];
    for k in 1..count {
        v.push(time(&mut f, k));
    }
    stats(v)
}

fn spread(k: usize) -> Pos2 {
    pos2((k * 157 % 1600) as f32, (k * 89 % 900) as f32)
}

fn fitted(model: &CanvasModel, style: &CanvasStyle) -> CanvasView {
    let mut view = CanvasView::default();
    view.fit(
        panel(),
        style.anchor,
        model.page_bounds(|_| true),
        style.fit,
    );
    view
}

struct Row {
    layout: [f64; 3],
    connections: [f64; 3],
    hits: [f64; 3],
    moved: [f64; 3],
    paint: [f64; 3],
    frame: [f64; 3],
}

fn measure(model: &CanvasModel, style: &CanvasStyle) -> Row {
    let view = fitted(model, style);
    let t = view.transform(panel(), style.anchor);
    let layout = sample(|_| {
        black_box(ScreenGeometry::new(model, style, &t));
    });
    let geo = ScreenGeometry::new(model, style, &t);
    let connections = sample(|_| {
        black_box(geo.wire_curves().count());
    });
    let hits = sample(|k| {
        for i in 0..POINTS {
            black_box(geo.hits(spread(k * POINTS + i)));
        }
    });
    let mid = model.boxes[model.boxes.len() / 2].id.clone();
    let moved = sample(|k| {
        let g = ScreenGeometry::new(model, style, &t);
        black_box(g.with_moved(&mid, [k as f32, 0.]));
    });
    let ctx = Context::default();
    let mut paint_times = vec![];
    let _ = ctx.run(raw(vec![]), |ctx| {
        let painter = Painter::new(ctx.clone(), LayerId::background(), panel());
        paint_times = sample_vec(|_| {
            black_box(paint(&painter, &geo, style, &Overlay::None, &mut |_, _| {}));
        });
    });
    let paint = stats(paint_times);
    let mut state = CanvasState::default();
    let mut v = view;
    run_frame(&ctx, model, style, &mut state, &mut v, vec![]);
    let frame = sample(|k| {
        let events = vec![Event::PointerMoved(spread(k))];
        run_frame(&ctx, model, style, &mut state, &mut v, events);
    });
    Row {
        layout,
        connections,
        hits,
        moved,
        paint,
        frame,
    }
}

/// `sample`'s raw times, for measuring inside an egui frame.
fn sample_vec(mut f: impl FnMut(usize)) -> Vec<f64> {
    let mut v = vec![];
    for k in 0..SAMPLES {
        let t = Instant::now();
        f(k);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        v.push(ms);
        if k == 0 && ms > SLOW_MS {
            for j in 1..FEW {
                let t = Instant::now();
                f(j);
                v.push(t.elapsed().as_secs_f64() * 1e3);
            }
            break;
        }
    }
    v
}

fn raw(events: Vec<Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(panel()),
        events,
        ..Default::default()
    }
}

fn run_frame(
    ctx: &Context,
    model: &CanvasModel,
    style: &CanvasStyle,
    state: &mut CanvasState,
    view: &mut CanvasView,
    events: Vec<Event>,
) {
    let _ = ctx.run(raw(events), |ctx| {
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let input = CanvasInput {
                model,
                style,
                nav: &SimpleNav,
                accepts: &accepts,
                tool: None,
                outside_wire: None, // ng15
            };
            show(ui, state, view, &input);
        });
    });
}

fn sizes() -> Vec<usize> {
    match std::env::var("OPERANDI_NG_BENCH_SIZES") {
        Ok(s) => s.split(',').filter_map(|v| v.trim().parse().ok()).collect(),
        Err(_) => SIZES.to_vec(),
    }
}

fn cell(s: [f64; 3]) -> String {
    format!("{:.2} / {:.2} / {:.2}", s[0], s[1], s[2])
}

#[test]
#[ignore = "benchmark; run by hand (see the module comment)"]
fn ng15_bench() {
    #[allow(unused_mut)]
    let mut displays = vec!["expanded"];
    displays.push("compact"); // ng15
    #[allow(unused_mut)]
    let mut flows = vec!["horizontal"];
    flows.push("vertical"); // ng15
    println!("ms as median / p95 / worst");
    println!(
        "| graph | display | flow | boxes | wires | layout | connections | hits x{POINTS} | move preview | paint | egui frame |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|");
    for (gname, make) in [
        ("sparse", sparse as fn(usize) -> CanvasModel),
        ("dense", dense),
    ] {
        for display in &displays {
            for flow in &flows {
                for n in sizes() {
                    #[allow(unused_mut)]
                    let mut model = make(n);
                    #[allow(unused_mut)]
                    let mut style = CanvasStyle::default();
                    let _ = (&mut model, &mut style, display, flow);
                    if *display == "compact" {
                        for b in &mut model.boxes {
                            b.display = Display::Compact;
                        }
                    } // ng15
                    if *flow == "vertical" {
                        style.orientation = Orientation::Vertical;
                    } // ng15
                    let r = measure(&model, &style);
                    println!(
                        "| {gname} | {display} | {flow} | {n} | {} | {} | {} | {} | {} | {} | {} |",
                        model.wires.len(),
                        cell(r.layout),
                        cell(r.connections),
                        cell(r.hits),
                        cell(r.moved),
                        cell(r.paint),
                        cell(r.frame)
                    );
                    println!(
                        "BENCH {gname},{display},{flow},{n},{},{:?},{:?},{:?},{:?},{:?},{:?}",
                        model.wires.len(),
                        r.layout,
                        r.connections,
                        r.hits,
                        r.moved,
                        r.paint,
                        r.frame
                    );
                }
            }
        }
    }
}
