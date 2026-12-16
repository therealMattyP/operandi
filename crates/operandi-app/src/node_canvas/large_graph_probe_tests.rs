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
use super::model::{CanvasModel, Display, PortDrag, Side};
use super::nav::SimpleNav;
use super::style::CanvasStyle;
use super::view::CanvasView;
use eframe::egui::{
    self, CentralPanel, Context, Event, Frame, Modifiers, PointerButton, Pos2, Rect, pos2, vec2,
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

/// `make`'s graph with every box compact (node graph 1.5): dots sit on
/// the edges that face their wires, laid out per frame.
fn compact(model: CanvasModel) -> CanvasModel {
    let mut m = model;
    for b in &mut m.boxes {
        b.display = Display::Compact;
    }
    m
}

fn compact_chain(n: usize) -> CanvasModel {
    compact(chain(n))
}

fn compact_fan_out(n: usize) -> CanvasModel {
    compact(fan_out(n))
}

fn compact_dense(n: usize) -> CanvasModel {
    compact(dense(n))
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

/// Every call's milliseconds, timed one by one so a spike shows instead
/// of vanishing into an average (independent review, 2026-12-16).
struct Samples {
    /// The first call, which may pay for warming caches.
    cold: f64,
    /// The rest, sorted.
    warm: Vec<f64>,
}

impl Samples {
    fn quantile(&self, q: f64) -> f64 {
        // Nearest rank: with few samples p95 is the slowest.
        let rank = ((self.warm.len() as f64 * q).ceil() as usize).clamp(1, self.warm.len());
        self.warm[rank - 1]
    }
}

impl std::fmt::Display for Samples {
    /// `median / p95 / worst (first call)`, in milliseconds.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let worst = self.warm.last().copied().unwrap_or(self.cold);
        write!(
            f,
            "{:.3} / {:.3} / {:.3} ({:.3})",
            self.quantile(0.5),
            self.quantile(0.95),
            worst,
            self.cold
        )
    }
}

/// Times `times` calls of `f` one by one (at least two: one cold, the
/// rest warm).
fn per_call(times: usize, mut f: impl FnMut(usize)) -> Samples {
    let mut ms: Vec<f64> = (0..times.max(2))
        .map(|k| {
            let started = Instant::now();
            f(k);
            started.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    let cold = ms.remove(0);
    ms.sort_by(f64::total_cmp);
    Samples { cold, warm: ms }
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
                outside_wire: None,
            };
            show(ui, state, view, &input);
        });
    });
}

/// Builds a synthetic graph with the given number of boxes.
type MakeGraph = fn(usize) -> CanvasModel;

/// The costs of one graph, in milliseconds.
struct Costs {
    geometry: Samples,
    hits: Samples,
    wire_at: Samples,
    drag_step: Samples,
    hover_frame: Samples,
    /// Wires the geometry resolved (checked against the model).
    resolved: usize,
}

fn measure(model: &CanvasModel) -> Costs {
    let style = CanvasStyle::default();
    let view = fitted(model, &style);
    let t = view.transform(panel(), style.anchor);
    let geometry = per_call(HITS, |_| {
        black_box(ScreenGeometry::new(model, &style, &t));
    });
    let geo = ScreenGeometry::new(model, &style, &t);
    // The timings mean something only if every wire was resolved.
    let resolved = geo.wire_curves().count();
    assert_eq!(resolved, model.wires.len(), "every wire resolves");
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
        fan: &super::gesture::NO_FAN,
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
    // Checked after the clock: the steps really were a held move.
    assert!(
        !state.is_idle(),
        "the timed steps were a box move in progress"
    );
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
        resolved,
    }
}

/// Every `GROUP_EVERY`th box is selected for the group-move timings.
const GROUP_EVERY: usize = 10;
/// Drag starts timed per graph (each can be slow on big graphs).
const STARTS: usize = 3;

/// The costs of moving several boxes at once, in milliseconds.
struct GroupCosts {
    selected: usize,
    /// The step that starts a drag on a selected box (gathers the group).
    group_start: Samples,
    /// Placing the moved group in one frame's geometry (the move preview).
    group_preview: Samples,
    /// The step that starts a Shift+drag on the first box (gathers the
    /// boxes it feeds).
    chain_start: Samples,
}

/// The step that starts a drag at the centre of box `k` with `mods`.
fn drag_start(model: &CanvasModel, style: &CanvasStyle, k: usize, mods: Modifiers) -> Samples {
    let view = fitted(model, style);
    let t = view.transform(panel(), style.anchor);
    let at = ScreenGeometry::new(model, style, &t)
        .rect(&model.boxes[k].id)
        .expect("a box")
        .center();
    let cx = StepInput {
        fan: &super::gesture::NO_FAN,
        model,
        style,
        nav: &SimpleNav,
        accepts: &accepts,
        tool: None,
        panel: panel(),
    };
    per_call(STARTS, |_| {
        let mut state = CanvasState::default();
        let mut v = view;
        let f = PointerFrame {
            pos: Some(at),
            hovered: true,
            press_origin: Some(at),
            dragging: true,
            drag_started: Some(PointerButton::Primary),
            mods,
            ..PointerFrame::default()
        };
        black_box(state.step(&mut v, &cx, &f));
    })
}

fn measure_groups(mut model: CanvasModel) -> GroupCosts {
    let style = CanvasStyle {
        group_moves: true,
        ..CanvasStyle::default()
    };
    for (k, b) in model.boxes.iter_mut().enumerate() {
        b.selected = k % GROUP_EVERY == 0;
    }
    let moved: Vec<_> = model
        .boxes
        .iter()
        .filter(|b| b.selected)
        .map(|b| (b.id.clone(), [b.rect[0] + 5., b.rect[1]]))
        .collect();
    let group_start = drag_start(&model, &style, 0, Modifiers::NONE);
    let chain_start = drag_start(&model, &style, 0, Modifiers::SHIFT);
    let t = fitted(&model, &style).transform(panel(), style.anchor);
    let group_preview = per_call(STARTS, |_| {
        let mut geo = ScreenGeometry::new(&model, &style, &t);
        for (id, to) in &moved {
            geo = geo.with_moved(id, *to);
        }
        black_box(geo);
    });
    GroupCosts {
        selected: moved.len(),
        group_start,
        group_preview,
        chain_start,
    }
}

/// Box counts measured; the dense graph stops at `DENSE_MAX`.
const SIZES: [usize; 5] = [100, 1_000, 5_000, 10_000, 20_000];
const DENSE_MAX: usize = 10_000;
/// Compact graphs stop here: their dot layout reads every wire per port,
/// so bigger ones take minutes per row.
const COMPACT_MAX: usize = 5_000;

#[test]
#[ignore = "timing probe; run by hand (see the module comment)"]
fn large_graph_probe() {
    println!(
        "build: {}; times in ms as median / p95 / worst (first call); {HITS} calls each, {FRAMES} frames",
        if cfg!(debug_assertions) {
            "debug (not comparable)"
        } else {
            "release"
        }
    );
    println!(
        "| graph | boxes | wires | resolved | geometry | hits | wire_at | drag step | egui frame |"
    );
    println!("|---|---|---|---|---|---|---|---|---|");
    let graphs: [(&str, MakeGraph); 6] = [
        ("chain", chain),
        ("fan-out", fan_out),
        ("dense", dense),
        ("compact chain", compact_chain),
        ("compact fan-out", compact_fan_out),
        ("compact dense", compact_dense),
    ];
    for (name, make) in graphs {
        for n in SIZES {
            if (name.ends_with("dense") && n > DENSE_MAX)
                || (name.starts_with("compact") && n > COMPACT_MAX)
            {
                continue;
            }
            let model = make(n);
            let c = measure(&model);
            println!(
                "| {name} | {n} | {} | {} | {} | {} | {} | {} | {} |",
                model.wires.len(),
                c.resolved,
                c.geometry,
                c.hits,
                c.wire_at,
                c.drag_step,
                c.hover_frame
            );
        }
    }
    println!();
    println!(
        "| chain boxes | selected | group drag start | group preview | Shift chain drag start |"
    );
    println!("|---|---|---|---|---|");
    for (label, make) in [("", chain as MakeGraph), (" compact", compact_chain)] {
        for n in SIZES {
            if !label.is_empty() && n > COMPACT_MAX {
                continue;
            }
            let g = measure_groups(make(n));
            println!(
                "| {n}{label} | {} | {} | {} | {} |",
                g.selected, g.group_start, g.group_preview, g.chain_start
            );
        }
    }
}

/// The probe's own checks run in every test pass on small graphs of each
/// kind: every wire resolves, and the timed drag steps are a held move.
#[test]
fn the_probe_measures_what_it_says() {
    const SMALL: usize = 40;
    let graphs: [MakeGraph; 6] = [
        chain,
        fan_out,
        dense,
        compact_chain,
        compact_fan_out,
        compact_dense,
    ];
    for make in graphs {
        let model = make(SMALL);
        let c = measure(&model);
        assert_eq!(c.resolved, model.wires.len());
        assert_eq!(c.hits.warm.len(), HITS - 1);
    }
    let g = measure_groups(chain(SMALL));
    assert!(g.selected > 0);
}
