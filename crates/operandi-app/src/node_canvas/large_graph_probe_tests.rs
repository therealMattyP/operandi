//! Opt-in timing probes for the shared node canvas on large synthetic
//! graphs: what one frame costs in screen geometry, hit tests, the
//! gesture step and a whole egui frame, for chains, a fan-out hub and a
//! densely wired graph. They print numbers and assert nothing about
//! speed, so a slow machine never fails them. Run with
//! `cargo test --release -p operandi-app large_graph_probe -- --ignored --nocapture`.
use super::canvas::{CanvasInput, show};
use super::geometry::ScreenGeometry;
use super::geometry_tests::{node, port, wire};
use super::gesture::{CanvasState, PointerFrame, StepInput};
use super::gesture_tests::accepts;
use super::model::{CanvasModel, PortDrag, Side};
use super::nav::SimpleNav;
use super::style::CanvasStyle;
use super::view::CanvasView;
use eframe::egui::{
    self, CentralPanel, Context, Event, Frame, PointerButton, Pos2, Rect, pos2, vec2,
};
use std::hint::black_box;
use std::time::Instant;

/// Boxes per row in the synthetic layouts.
const COLUMNS: usize = 50;
/// Hit tests timed per graph.
const HITS: usize = 100;
/// egui frames timed per graph.
const FRAMES: usize = 10;

fn panel() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(1600., 900.))
}

/// `n` movable boxes in a grid, each with `inputs` inputs and one output.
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
        b.ports.last_mut().expect("out").drag = PortDrag::StartWire;
        m.boxes.push(b);
    }
    m
}

/// Each box wired to the next: `n - 1` wires.
fn chain(n: usize) -> CanvasModel {
    let mut m = boxes(n, 1);
    for k in 1..n {
        let (from, to) = (format!("n{}", k - 1), format!("n{k}"));
        m.wires
            .push(wire(&format!("w{k}"), (&from, "out"), (&to, "in0")));
    }
    m
}

/// One hub's output wired into every other box: `n - 1` long wires.
fn fan_out(n: usize) -> CanvasModel {
    let mut m = boxes(n, 1);
    for k in 1..n {
        m.wires.push(wire(
            &format!("w{k}"),
            ("n0", "out"),
            (&format!("n{k}"), "in0"),
        ));
    }
    m
}

/// Four wires into every box from seeded earlier boxes: about `4n` wires.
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

/// The view that frames the whole graph.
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

/// Milliseconds per call of `f`, over `times` calls.
fn per_call(times: usize, mut f: impl FnMut(usize)) -> f64 {
    let started = Instant::now();
    for k in 0..times {
        f(k);
    }
    started.elapsed().as_secs_f64() * 1e3 / times as f64
}

/// A point spread over the panel for call `k`.
fn spread(k: usize) -> Pos2 {
    pos2((k * 157 % 1600) as f32, (k * 89 % 900) as f32)
}

/// One egui frame of the canvas in the probe's window.
fn frame(
    ctx: &Context,
    model: &CanvasModel,
    style: &CanvasStyle,
    state: &mut CanvasState,
    view: &mut CanvasView,
    events: Vec<Event>,
) {
    let raw = egui::RawInput {
        screen_rect: Some(panel()),
        events,
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let input = CanvasInput {
                model,
                style,
                nav: &SimpleNav,
                accepts: &accepts,
                tool: None,
            };
            show(ui, state, view, &input);
        });
    });
}

/// Builds a synthetic graph with the given number of boxes.
type MakeGraph = fn(usize) -> CanvasModel;

/// The costs of one graph, in milliseconds.
struct Costs {
    geometry: f64,
    hits: f64,
    wire_at: f64,
    drag_step: f64,
    hover_frame: f64,
}

fn measure(model: &CanvasModel) -> Costs {
    let style = CanvasStyle::default();
    let view = fitted(model, &style);
    let t = view.transform(panel(), style.anchor);
    let geometry = per_call(HITS, |_| {
        black_box(ScreenGeometry::new(model, &style, &t));
    });
    let geo = ScreenGeometry::new(model, &style, &t);
    let hits = per_call(HITS, |k| {
        black_box(geo.hits(spread(k)));
    });
    let wire_at = per_call(HITS, |k| {
        black_box(geo.wire_at(spread(k)));
    });
    // A held box move: the gesture's step for each pointer frame.
    let grab = geo
        .rect(&model.boxes[model.boxes.len() / 2].id)
        .expect("a box")
        .center();
    let mut state = CanvasState::default();
    let mut drag_view = view;
    let cx = StepInput {
        model,
        style: &style,
        nav: &SimpleNav,
        accepts: &accepts,
        tool: None,
        panel: panel(),
    };
    let held = |at: Pos2| PointerFrame {
        pos: Some(at),
        hovered: true,
        press_origin: Some(grab),
        dragging: true,
        ..PointerFrame::default()
    };
    state.step(
        &mut drag_view,
        &cx,
        &PointerFrame {
            drag_started: Some(PointerButton::Primary),
            ..held(grab)
        },
    );
    let drag_step = per_call(HITS, |k| {
        black_box(state.step(&mut drag_view, &cx, &held(grab + vec2(k as f32, 0.))));
    });
    let ctx = Context::default();
    let mut frame_state = CanvasState::default();
    let mut frame_view = view;
    frame(
        &ctx,
        model,
        &style,
        &mut frame_state,
        &mut frame_view,
        vec![],
    );
    let hover_frame = per_call(FRAMES, |k| {
        let events = vec![Event::PointerMoved(spread(k))];
        frame(
            &ctx,
            model,
            &style,
            &mut frame_state,
            &mut frame_view,
            events,
        );
    });
    Costs {
        geometry,
        hits,
        wire_at,
        drag_step,
        hover_frame,
    }
}

#[test]
#[ignore = "timing probe; run by hand (see the module comment)"]
fn large_graph_probe() {
    println!("| graph | boxes | wires | geometry | hits | wire_at | drag step | egui frame |");
    println!("|---|---|---|---|---|---|---|---|");
    let graphs: [(&str, MakeGraph); 3] = [("chain", chain), ("fan-out", fan_out), ("dense", dense)];
    for (name, make) in graphs {
        for n in [1_000, 5_000, 20_000] {
            if name == "dense" && n > 5_000 {
                continue;
            }
            let model = make(n);
            let c = measure(&model);
            println!(
                "| {name} | {n} | {} | {:.3} | {:.3} | {:.3} | {:.3} | {:.2} |",
                model.wires.len(),
                c.geometry,
                c.hits,
                c.wire_at,
                c.drag_step,
                c.hover_frame
            );
        }
    }
}
