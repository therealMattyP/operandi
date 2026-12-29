//! Screen positions and hit tests of the shared node canvas.
use super::dots::Edge;
use super::geometry::{Hits, Primary, ScreenGeometry, wire_distance};
use super::model::{BoxId, CanvasBox, CanvasModel, Port, PortRef, Side, Stub, Wire};
use super::style::{CanvasStyle, HitRadius, PanAnchor, StubStyle};
use super::view::{CanvasView, Transform};
use eframe::egui::{Pos2, Rect, pos2, vec2};

pub(super) fn port(name: &str, side: Side, y: f32) -> Port {
    Port {
        name: name.into(),
        side,
        y,
        ..Port::default()
    }
}

pub(super) fn node(id: &str, rect: [f32; 4], ports: Vec<Port>) -> CanvasBox {
    CanvasBox {
        id: BoxId::new(id),
        rect,
        ports,
        ..CanvasBox::default()
    }
}

pub(super) fn wire(id: &str, from: (&str, &str), to: (&str, &str)) -> Wire {
    Wire {
        id: id.into(),
        from: PortRef::new(from.0, from.1, Side::Output),
        to: PortRef::new(to.0, to.1, Side::Input),
        ..Wire::default()
    }
}

/// Two boxes side by side, `a`'s output wired to `b`'s input.
pub(super) fn pair() -> CanvasModel {
    CanvasModel {
        boxes: vec![
            node(
                "a",
                [0., 0., 100., 60.],
                vec![port("out", Side::Output, 30.)],
            ),
            node(
                "b",
                [300., 100., 100., 60.],
                vec![port("in", Side::Input, 30.)],
            ),
        ],
        wires: vec![wire("w", ("a", "out"), ("b", "in"))],
        ..CanvasModel::default()
    }
}

/// Page coordinates equal screen coordinates scaled by `zoom`.
pub(super) fn at(zoom: f32) -> Transform {
    CanvasView {
        pan: vec2(0., 0.),
        zoom,
        fitted: true,
    }
    .transform(Rect::ZERO, PanAnchor::Screen)
}

fn close(a: Pos2, b: Pos2) -> bool {
    a.distance(b) < 1e-3
}

#[test]
fn ports_sit_on_their_edge_at_their_row_times_the_zoom() {
    let model = pair();
    let style = CanvasStyle::default();
    for zoom in [1., 0.5, 2.] {
        let g = ScreenGeometry::new(&model, &style, &at(zoom));
        let out = g.port_pos(&PortRef::new("a", "out", Side::Output)).unwrap();
        let input = g.port_pos(&PortRef::new("b", "in", Side::Input)).unwrap();
        assert!(close(out, pos2(100. * zoom, 30. * zoom)));
        assert!(close(input, pos2(300. * zoom, 130. * zoom)));
        assert_eq!(g.rect(&BoxId::new("b")).unwrap().width(), 100. * zoom);
    }
}

#[test]
fn a_wire_with_a_missing_end_is_skipped_and_never_hit() {
    let mut model = pair();
    model.wires = vec![
        wire("no box", ("a", "out"), ("gone", "in")),
        wire("no port", ("a", "missing"), ("b", "in")),
        wire("wrong side", ("a", "out"), ("b", "out")),
    ];
    let style = CanvasStyle::default();
    let g = ScreenGeometry::new(&model, &style, &at(1.));
    for w in &model.wires {
        assert!(g.wire_curve(&w.id).is_none(), "{}", w.id);
    }
    assert!(
        g.port_pos(&PortRef::new("gone", "in", Side::Input))
            .is_none()
    );
    // Along where a whole wire would run, nothing is hit.
    for x in [120., 200., 280.] {
        assert_eq!(g.wire_at(pos2(x, 80.)), None);
    }
}

#[test]
fn a_point_on_a_wire_hits_it_and_one_off_it_does_not() {
    let model = pair();
    let style = CanvasStyle::default();
    let g = ScreenGeometry::new(&model, &style, &at(1.));
    let pts = g.wire_curve("w").unwrap()[0];
    let middle = pos2(200., 80.);
    assert!(wire_distance(pts, middle) < 1.);
    assert_eq!(g.wire_at(middle).as_deref(), Some("w"));
    assert_eq!(g.wire_at(middle + vec2(0., 8.)).as_deref(), Some("w"));
    assert_eq!(g.wire_at(middle + vec2(0., 20.)), None);
}

#[test]
fn the_nearer_of_two_wires_wins() {
    let mut model = pair();
    model.boxes[0].ports.push(port("out2", Side::Output, 34.));
    model.boxes[1].ports.push(port("in2", Side::Input, 34.));
    model.wires.push(wire("w2", ("a", "out2"), ("b", "in2")));
    let style = CanvasStyle::default();
    let g = ScreenGeometry::new(&model, &style, &at(1.));
    assert_eq!(g.wire_at(pos2(200., 82.5)).as_deref(), Some("w2"));
    assert_eq!(g.wire_at(pos2(200., 78.)).as_deref(), Some("w"));
}

#[test]
fn the_curve_spreads_by_half_the_gap_or_the_style_minimum() {
    let model = pair();
    let style = CanvasStyle {
        wire_spread: 40.,
        ..CanvasStyle::default()
    };
    for zoom in [1., 0.5] {
        let g = ScreenGeometry::new(&model, &style, &at(zoom));
        // Far apart: half the horizontal gap.
        let c = g.curve(pos2(0., 0.), pos2(300., 50.));
        assert!(close(c[1], pos2(150., 0.)) && close(c[2], pos2(150., 50.)));
        // Close together: the minimum, scaled by the zoom.
        let c = g.curve(pos2(0., 0.), pos2(20., 50.));
        assert!(close(c[1], pos2(40. * zoom, 0.)));
        assert!(close(c[2], pos2(20. - 40. * zoom, 50.)));
    }
}

#[test]
fn the_topmost_box_wins_where_boxes_overlap() {
    let model = CanvasModel {
        boxes: vec![
            node("under", [0., 0., 100., 100.], vec![]),
            node("over", [50., 50., 100., 100.], vec![]),
        ],
        ..Default::default()
    };
    let style = CanvasStyle::default();
    let g = ScreenGeometry::new(&model, &style, &at(1.));
    assert_eq!(g.box_at(pos2(75., 75.)), Some(BoxId::new("over")));
    assert_eq!(g.box_at(pos2(25., 25.)), Some(BoxId::new("under")));
    assert_eq!(g.box_at(pos2(500., 500.)), None);
}

#[test]
fn hidden_boxes_their_ports_and_their_wires_are_never_hit() {
    let mut model = pair();
    model.boxes[1].hidden = true;
    let style = CanvasStyle::default();
    let g = ScreenGeometry::new(&model, &style, &at(1.));
    assert_eq!(g.box_at(pos2(350., 130.)), None);
    assert_eq!(g.port_at(pos2(300., 130.)), None);
    assert_eq!(g.wire_curve("w"), None);
    assert_eq!(g.wire_at(pos2(200., 80.)), None);
}

#[test]
fn precedence_is_port_then_stub_then_box_then_wire() {
    let mut model = pair();
    // A wire running under box `c`, which has a port on its left edge.
    model.boxes.push(node(
        "c",
        [180., 60., 60., 40.],
        vec![port("in", Side::Input, 20.)],
    ));
    let style = CanvasStyle::default();
    let g = ScreenGeometry::new(&model, &style, &at(1.));

    let on_port = g.hits(pos2(180., 80.));
    assert_eq!(on_port.port, Some(PortRef::new("c", "in", Side::Input)));
    assert_eq!(on_port.node, Some(BoxId::new("c")));
    assert_eq!(
        on_port.primary(),
        Primary::Port(PortRef::new("c", "in", Side::Input))
    );

    let on_box_and_wire = g.hits(pos2(200., 80.));
    assert_eq!(on_box_and_wire.node, Some(BoxId::new("c")));
    assert_eq!(on_box_and_wire.wire.as_deref(), Some("w"));
    assert_eq!(on_box_and_wire.primary(), Primary::Box(BoxId::new("c")));

    let wire_only = Hits {
        wire: Some("w".into()),
        ..Default::default()
    };
    assert_eq!(wire_only.primary(), Primary::Wire("w".into()));
    let stub_and_box = Hits {
        stub: Some("s".into()),
        node: Some(BoxId::new("c")),
        ..Default::default()
    };
    assert_eq!(stub_and_box.primary(), Primary::Stub("s".into()));
    assert_eq!(Hits::default().primary(), Primary::Empty);
}

#[test]
fn the_nearest_port_wins() {
    let model = CanvasModel {
        boxes: vec![node(
            "a",
            [0., 0., 100., 40.],
            vec![port("top", Side::Input, 10.), port("low", Side::Input, 16.)],
        )],
        ..Default::default()
    };
    let style = CanvasStyle::default();
    let g = ScreenGeometry::new(&model, &style, &at(1.));
    assert_eq!(g.port_at(pos2(0., 11.)).unwrap().port, "top");
    assert_eq!(g.port_at(pos2(0., 15.)).unwrap().port, "low");
}

#[test]
fn screen_radius_stays_fixed_and_scaled_radius_grows_with_a_floor() {
    assert_eq!(HitRadius::Screen(7.).at(0.2), 7.);
    assert_eq!(HitRadius::Screen(7.).at(3.), 7.);
    let scaled = HitRadius::Scaled {
        base: 9.,
        min_zoom: 0.6,
    };
    assert!((scaled.at(2.) - 18.).abs() < 1e-6);
    assert!((scaled.at(0.1) - 5.4).abs() < 1e-6);

    let model = pair();
    let mut style = CanvasStyle {
        output_hit: scaled,
        ..CanvasStyle::default()
    };
    let g = ScreenGeometry::new(&model, &style, &at(2.));
    // The output sits at (200, 60); 15 points away is inside 9 * 2.
    assert!(g.port_at(pos2(215., 60.)).is_some());
    style.output_hit = HitRadius::Screen(7.);
    let g = ScreenGeometry::new(&model, &style, &at(2.));
    assert!(g.port_at(pos2(215., 60.)).is_none());
}

#[test]
fn ring_stubs_are_hit_at_their_port_and_tail_stubs_at_their_end() {
    let mut model = pair();
    model.stubs = vec![
        Stub {
            id: "elsewhere".into(),
            at: PortRef::new("b", "in", Side::Input),
        },
        Stub {
            id: "no box".into(),
            at: PortRef::new("gone", "in", Side::Input),
        },
    ];
    let mut style = CanvasStyle::default();
    let g = ScreenGeometry::new(&model, &style, &at(1.));
    assert_eq!(g.hits(pos2(300., 130.)).stub.as_deref(), Some("elsewhere"));

    style.stub = StubStyle::Tail { length: 24. };
    for zoom in [1., 2.] {
        let g = ScreenGeometry::new(&model, &style, &at(zoom));
        // An input's tail runs left from the port.
        let end = pos2(300. * zoom - 24. * zoom, 130. * zoom);
        assert!(close(g.stub_pos(&model.stubs[0].at).unwrap(), end));
        assert_eq!(g.hits(end).stub.as_deref(), Some("elsewhere"));
        assert_eq!(g.hits(pos2(300. * zoom, 130. * zoom)).stub, None);
    }
    // An output's tail runs right.
    let g = ScreenGeometry::new(&model, &style, &at(1.));
    let out = PortRef::new("a", "out", Side::Output);
    assert!(close(g.stub_pos(&out).unwrap(), pos2(124., 30.)));
}

#[test]
fn a_ring_stub_belongs_to_the_port_that_won_the_hit() {
    let mut model = pair();
    model.boxes[1].ports.push(port("nearby", Side::Input, 36.));
    let original = PortRef::new("b", "in", Side::Input);
    let nearby = PortRef::new("b", "nearby", Side::Input);
    model.stubs.push(Stub {
        id: "original destination".into(),
        at: original.clone(),
    });

    let style = CanvasStyle::default();
    let transform = at(1.);
    let geometry = ScreenGeometry::new(&model, &style, &transform);
    let hits = geometry.hits(pos2(300., 136.));
    assert_eq!(hits.port.as_ref(), Some(&nearby));
    assert_eq!(hits.stub, None);

    model.stubs.push(Stub {
        id: "nearby destination".into(),
        at: nearby.clone(),
    });
    let geometry = ScreenGeometry::new(&model, &style, &transform);
    let hits = geometry.hits(pos2(300., 136.));
    assert_eq!(hits.port.as_ref(), Some(&nearby));
    assert_eq!(hits.stub.as_deref(), Some("nearby destination"));
    let hits = geometry.hits(pos2(300., 130.));
    assert_eq!(hits.port.as_ref(), Some(&original));
    assert_eq!(hits.stub.as_deref(), Some("original destination"));
}

#[test]
fn page_bounds_cover_the_kept_boxes() {
    let mut model = pair();
    assert_eq!(
        model.page_bounds(|_| true),
        Rect::from_min_max(pos2(0., 0.), pos2(400., 160.))
    );
    model.boxes[0].hidden = true;
    assert_eq!(
        model.page_bounds(|b| !b.hidden),
        Rect::from_min_max(pos2(300., 100.), pos2(400., 160.))
    );
    assert_eq!(model.page_bounds(|_| false), Rect::NOTHING);
}

/// A long, nearly straight wire is hit between its samples, not only near
/// them: the sample points of a 1,600-point wire lie 100 points apart.
#[test]
fn a_wire_is_hit_between_its_samples() {
    let pts = [
        pos2(0., 0.),
        pos2(1600. / 3., 0.),
        pos2(3200. / 3., 0.),
        pos2(1600., 0.),
    ];
    // Halfway between the first two samples, 2 points off the wire.
    let between = pos2(50., 2.);
    assert!((wire_distance(pts, between) - 2.).abs() < 1e-3);
    // Off the end, the distance is to the end.
    assert!((wire_distance(pts, pos2(-3., 4.)) - 5.).abs() < 1e-3);
}

#[test]
fn ng130b_nodes_far_apart_sideways_get_short_handles_not_a_loop() {
    // Sylvain's case (2026-12-21): 12 apart along the flow, 1800 across.
    let model = pair();
    let style = CanvasStyle {
        wire_spread: 24.,
        ..CanvasStyle::default()
    };
    let g = ScreenGeometry::new(&model, &style, &at(1.));
    let c = g.curve_between(pos2(0., 0.), Edge::Bottom, pos2(1800., 12.), Edge::Top);
    assert!(close(c[1], pos2(0., 24.)), "{c:?}");
    assert!(close(c[2], pos2(1800., -12.)), "{c:?}");
    // 300 apart along the flow: half of it, whatever the distance across.
    let c = g.curve_between(pos2(0., 0.), Edge::Bottom, pos2(1800., 300.), Edge::Top);
    assert!(close(c[1], pos2(0., 150.)), "{c:?}");
}
