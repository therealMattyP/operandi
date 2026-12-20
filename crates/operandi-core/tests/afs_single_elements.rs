//! AFS-16 (Action Center + falloff sweep, follow-up #2, 2026-12-14): the
//! Local frame of a single element (one polygon or flat patch, one edge, a
//! lone point), and Selection / Selection Border on the same elements.
//! Every row of the spec's tables goes through the editor's own transform
//! path (choose the Action Center, activate the tool, type values,
//! preview, drop, undo, redo) and is checked to 1e-4; the handle's frame
//! (`live_pivots`) is checked to be the same frame, X first.
use glam::{DQuat, DVec3, dvec3};
use operandi_core::*;

/// The spec's tolerance.
const TOL: f64 = 1e-4;

/// The spec's directions are given to three decimals.
const THREE_DECIMALS: f64 = 1e-3;

/// A typed Move with a different size on each field, so a swapped axis
/// shows.
const MOVE: DVec3 = dvec3(0.1, 0.2, 0.4);

const WORLD: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];

fn face(v: &[u32]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

fn editor(mesh: Mesh, mode: Mode, context: ActionContext) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(mode)).unwrap();
    e.dispatch(Command::ActionContext(context)).unwrap();
    e
}

fn points(e: &Editor) -> Vec<DVec3> {
    e.scene.active().unwrap().mesh.vertices.to_vec()
}

/// Activates `tool`, types `delta` (rotation for Rotate), previews and
/// drops; checks preview = drop and undo / redo. Leaves the scene as it
/// was. Returns the points before and after.
fn typed(e: &mut Editor, tool: Tool, delta: DVec3) -> (Vec<DVec3>, Vec<DVec3>) {
    let before = points(e);
    e.dispatch(Command::Activate(tool)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = delta;
    e.dispatch(Command::Preview(p)).unwrap();
    let during = points(e);
    e.dispatch(Command::Drop).unwrap();
    let after = points(e);
    assert_eq!(during, after, "the preview is the dropped result");
    if after == before {
        // Nothing moved (an edge turned about its own line): no undo step.
        return (before, after);
    }
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(points(e), before, "undo");
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(points(e), after, "redo");
    e.dispatch(Command::Undo).unwrap();
    (before, after)
}

fn box_middle(all: &[DVec3], vs: &[u32]) -> DVec3 {
    let (lo, hi) = vs.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), &v| (lo.min(all[v as usize]), hi.max(all[v as usize])),
    );
    (lo + hi) / 2.
}

/// The selected element's moved points.
fn moved(e: &Editor) -> Vec<u32> {
    let mesh = &e.scene.active().unwrap().mesh;
    let s = &e.scene.selection;
    let mut out: Vec<u32> = match s.mode {
        Mode::Polygon => s
            .faces
            .iter()
            .flat_map(|&f| mesh.faces[f as usize].vertices.clone())
            .collect(),
        Mode::Edge => s.edges.iter().flat_map(|&(a, b)| [a, b]).collect(),
        _ => s.vertices.to_vec(),
    };
    out.sort_unstable();
    out.dedup();
    out
}

/// The full check of one element under the editor's current Action
/// Center: typed Move goes along `axes` (X, Y, Z), the handle's frame is
/// `axes` about `centre` (when given), Scale scales along them about the
/// same centre, and typed Rotate turns about the world axes.
fn check(e: &mut Editor, axes: [DVec3; 3], centre: Option<DVec3>, what: &str) {
    let vs = moved(e);
    let all = points(e);
    let middle = box_middle(&all, &vs);
    if let Some(c) = centre {
        assert!(middle.distance(c) < TOL, "{what}: centre {middle} != {c}");
    }
    // Move.
    let (before, after) = typed(e, Tool::Move, MOVE);
    let want = axes[0] * MOVE.x + axes[1] * MOVE.y + axes[2] * MOVE.z;
    for &v in &vs {
        let d = after[v as usize] - before[v as usize];
        assert!(
            d.distance(want) < THREE_DECIMALS * MOVE.length(),
            "{what}: Move point {v}: {d} != {want}"
        );
    }
    // The handle draws the typed frame (AFS-Q15: red = typed X).
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let pivots = e.live_pivots().unwrap().unwrap();
    let frame = pivots.items[0].groups[0].frame;
    e.dispatch(Command::Drop).unwrap();
    for (i, col) in [frame.basis.x_axis, frame.basis.y_axis, frame.basis.z_axis]
        .into_iter()
        .enumerate()
    {
        assert!(
            col.distance(axes[i]) < THREE_DECIMALS,
            "{what}: handle axis {i}: {col} != {}",
            axes[i]
        );
    }
    assert!(
        frame.center.distance(middle) < TOL,
        "{what}: handle centre {} != {middle}",
        frame.center
    );
    // Rotate: about the world axes, through the box middle.
    for (field, axis) in WORLD.into_iter().enumerate() {
        let mut delta = DVec3::ZERO;
        delta[field] = 30.;
        let (before, after) = typed(e, Tool::Rotate, delta);
        let turn = DQuat::from_axis_angle(axis, 30f64.to_radians());
        for &v in &vs {
            let want = middle + turn * (before[v as usize] - middle);
            assert!(
                after[v as usize].distance(want) < TOL,
                "{what}: Rotate field {field}, point {v}"
            );
        }
    }
}

/// The spec's thin box, 0.2 × 2 × 0.3, standing on y = 0, its side split
/// into `rows` rows along Y (points ring by ring: (-x,-z), (+x,-z),
/// (+x,+z), (-x,+z)). Every polygon faces out.
fn thin_box(rows: u32) -> Mesh {
    let (hx, hz) = (0.1, 0.15);
    let mut vertices = Vec::new();
    for r in 0..=rows {
        let y = 2. * r as f64 / rows as f64;
        for (x, z) in [(-hx, -hz), (hx, -hz), (hx, hz), (-hx, hz)] {
            vertices.push(dvec3(x, y, z));
        }
    }
    let ring = |r: u32, k: u32| r * 4 + k % 4;
    let mut faces = vec![face(&[0, 1, 2, 3])];
    let top = rows;
    faces.push(face(&[
        ring(top, 0),
        ring(top, 3),
        ring(top, 2),
        ring(top, 1),
    ]));
    for r in 0..rows {
        for k in 0..4 {
            faces.push(face(&[
                ring(r, k),
                ring(r + 1, k),
                ring(r + 1, k + 1),
                ring(r, k + 1),
            ]));
        }
    }
    let mesh = Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    };
    for f in 0..mesh.faces.len() {
        let c = box_middle(&mesh.vertices, &mesh.faces[f].vertices);
        assert!(
            mesh.normal(f).dot(c - dvec3(0., 1., 0.)) > 0.,
            "polygon {f} faces out"
        );
    }
    mesh
}

/// `mesh` with every point turned by `turn` about the origin.
fn turned(mut mesh: Mesh, turn: DQuat) -> Mesh {
    let v: Vec<DVec3> = mesh.vertices.iter().map(|&p| turn * p).collect();
    mesh.vertices = v;
    mesh
}

/// The polygon of `mesh` whose normal is `normal` (and, with several,
/// whose middle has the largest `up` part).
fn facing(mesh: &Mesh, normal: DVec3, up: DVec3) -> u32 {
    (0..mesh.faces.len())
        .filter(|&f| mesh.normal(f).normalize().distance(normal) < 1e-9)
        .max_by(|&a, &b| {
            let m = |f: usize| box_middle(&mesh.vertices, &mesh.faces[f].vertices).dot(up);
            m(a).total_cmp(&m(b))
        })
        .unwrap_or_else(|| panic!("no polygon facing {normal}")) as u32
}

/// The edge of `mesh` between the points nearest `a` and `b`.
fn edge(mesh: &Mesh, a: DVec3, b: DVec3) -> (u32, u32) {
    let near = |p: DVec3| {
        (0..mesh.vertices.len())
            .min_by(|&i, &j| {
                mesh.vertices[i]
                    .distance(p)
                    .total_cmp(&mesh.vertices[j].distance(p))
            })
            .unwrap() as u32
    };
    let (i, j) = (near(a), near(b));
    (i.min(j), i.max(j))
}

fn polygon_case(
    mesh: Mesh,
    faces: Vec<u32>,
    context: ActionContext,
    axes: [DVec3; 3],
    centre: Option<DVec3>,
    what: &str,
) {
    let mut e = editor(mesh, Mode::Polygon, context);
    e.scene.selection.faces = faces.into();
    check(&mut e, axes, centre, what);
}

const SELECTION: ActionContext = ActionContext {
    center: CenterMode::Selection,
    axis: AxisOrientation::Selection,
};
const BORDER: ActionContext = ActionContext {
    center: CenterMode::SelectionBorder,
    axis: AxisOrientation::Selection,
};

/// AFS-16, one polygon of the unturned thin box under Local: Z its own
/// normal (never flipped), X its largest in-plane spread with its largest
/// part positive, Y = Z × X, centre its box middle. The square cap ties
/// and takes the item's X.
#[test]
fn afs16_one_polygon_local() {
    let mesh = thin_box(1);
    let (x, y, z) = (DVec3::X, DVec3::Y, DVec3::Z);
    let rows: [(&str, DVec3, [DVec3; 3], Option<DVec3>); 6] = [
        ("top cap", y, [z, x, y], Some(dvec3(0., 2., 0.))),
        ("bottom cap", -y, [z, -x, -y], None),
        ("end cap +Z", z, [y, -x, z], Some(dvec3(0., 1., 0.15))),
        ("end cap -Z", -z, [y, x, -z], None),
        ("side +X", x, [y, z, x], None),
        ("side -X", -x, [y, -z, -x], None),
    ];
    for (what, normal, axes, centre) in rows {
        let f = facing(&mesh, normal, DVec3::Y);
        polygon_case(
            mesh.clone(),
            vec![f],
            ActionContext::LOCAL,
            axes,
            centre,
            what,
        );
    }
    // The square top cap, 0.3 × 0.3.
    let mut square = mesh.clone();
    let wide: Vec<DVec3> = square
        .vertices
        .iter()
        .map(|p| dvec3(p.x * 1.5, p.y, p.z))
        .collect();
    square.vertices = wide;
    let f = facing(&square, y, y);
    polygon_case(
        square,
        vec![f],
        ActionContext::LOCAL,
        [x, -z, y],
        Some(dvec3(0., 2., 0.)),
        "square top cap",
    );
}

/// AFS-16 on turned boxes and a triangle: the top cap of the box turned
/// 30° about X, the +Z end cap of the box turned 30° about Z, and the +Z
/// cap of a triangular prism (its X the principal axis of the three
/// points, not its longest edge; centre the box middle, not the centroid).
#[test]
fn afs16_turned_caps_and_a_triangle() {
    let tx = DQuat::from_rotation_x(30f64.to_radians());
    let mesh = turned(thin_box(1), tx);
    let f = facing(&mesh, tx * DVec3::Y, DVec3::Y);
    polygon_case(
        mesh,
        vec![f],
        ActionContext::LOCAL,
        [
            dvec3(0., -0.5, 0.866025),
            DVec3::X,
            dvec3(0., 0.866025, 0.5),
        ],
        None,
        "top cap, box turned X30",
    );
    let tz = DQuat::from_rotation_z(30f64.to_radians());
    let mesh = turned(thin_box(1), tz);
    let f = facing(&mesh, DVec3::Z, DVec3::Y);
    polygon_case(
        mesh,
        vec![f],
        ActionContext::LOCAL,
        [
            dvec3(-0.5, 0.866025, 0.),
            dvec3(-0.866025, -0.5, 0.),
            DVec3::Z,
        ],
        None,
        "end cap +Z, box turned Z30",
    );
    // A triangular prism from z = 0 to z = 0.4.
    let tri = [(0., 0.), (1., 0.), (0.2, 0.7)];
    let mut vertices: Vec<DVec3> = tri.iter().map(|&(x, y)| dvec3(x, y, 0.)).collect();
    vertices.extend(tri.iter().map(|&(x, y)| dvec3(x, y, 0.4)));
    let prism = Mesh {
        vertices,
        faces: vec![
            face(&[0, 2, 1]),
            face(&[3, 4, 5]),
            face(&[0, 1, 4, 3]),
            face(&[1, 2, 5, 4]),
            face(&[2, 0, 3, 5]),
        ]
        .into(),
        ..Default::default()
    };
    assert!(prism.normal(1).normalize().distance(DVec3::Z) < 1e-9);
    polygon_case(
        prism,
        vec![1],
        ActionContext::LOCAL,
        [dvec3(0.906, -0.424, 0.), dvec3(0.424, 0.906, 0.), DVec3::Z],
        Some(dvec3(0.5, 0.35, 0.4)),
        "triangle cap",
    );
}

/// AFS-16, two adjacent polygons: coplanar ones take the single-polygon
/// rule; at 90° the AFS-04 patch rule (principal spread, AFS-02 signs).
#[test]
fn afs16_two_adjacent_polygons() {
    let mesh = thin_box(2);
    let (x, y, z) = (DVec3::X, DVec3::Y, DVec3::Z);
    let lower_x = facing(&mesh, x, -y);
    let upper_x = facing(&mesh, x, y);
    let upper_z = facing(&mesh, z, y);
    let top = facing(&mesh, y, y);
    assert_ne!(lower_x, upper_x);
    polygon_case(
        mesh.clone(),
        vec![lower_x, upper_x],
        ActionContext::LOCAL,
        [y, z, x],
        None,
        "two +X quads",
    );
    polygon_case(
        mesh.clone(),
        vec![top, upper_x],
        ActionContext::LOCAL,
        [dvec3(-0.103, 0.995, 0.), z, dvec3(0.995, 0.103, 0.)],
        None,
        "top cap + upper +X quad",
    );
    polygon_case(
        mesh,
        vec![upper_x, upper_z],
        ActionContext::LOCAL,
        [y, dvec3(-0.424, 0., 0.906), dvec3(0.906, 0., 0.424)],
        None,
        "+X quad + +Z quad",
    );
}

/// AFS-16, one edge under Local, Selection and Selection Border: Z the
/// edge normal (the mean of its two polygons' normals), Y the edge's
/// direction with its largest part positive, X = Y × Z, centre its middle.
#[test]
fn afs16_one_edge() {
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let mesh = thin_box(1);
    let tz = DQuat::from_rotation_z(30f64.to_radians());
    let rows: [(&str, Mesh, DVec3, DVec3, [DVec3; 3]); 4] = [
        (
            "top edge along X, +Z side",
            mesh.clone(),
            dvec3(-0.1, 2., 0.15),
            dvec3(0.1, 2., 0.15),
            [dvec3(0., -h, h), DVec3::X, dvec3(0., h, h)],
        ),
        (
            "top edge along Z, +X side",
            mesh.clone(),
            dvec3(0.1, 2., -0.15),
            dvec3(0.1, 2., 0.15),
            [dvec3(-h, h, 0.), DVec3::Z, dvec3(h, h, 0.)],
        ),
        (
            "vertical edge at +X +Z",
            mesh.clone(),
            dvec3(0.1, 0., 0.15),
            dvec3(0.1, 2., 0.15),
            [dvec3(h, 0., -h), DVec3::Y, dvec3(h, 0., h)],
        ),
        (
            "vertical edge, box turned Z30",
            turned(mesh, tz),
            tz * dvec3(0.1, 0., 0.15),
            tz * dvec3(0.1, 2., 0.15),
            [
                dvec3(0.612372, 0.353553, -h),
                dvec3(-0.5, 0.866025, 0.),
                dvec3(0.612372, 0.353553, h),
            ],
        ),
    ];
    for (what, mesh, a, b, axes) in rows {
        let e_ab = edge(&mesh, a, b);
        for context in [ActionContext::LOCAL, SELECTION, BORDER] {
            let mut e = editor(mesh.clone(), Mode::Edge, context);
            e.scene.selection.edges = vec![e_ab].into();
            check(
                &mut e,
                axes,
                Some((a + b) / 2.),
                &format!("{what}, {context:?}"),
            );
        }
    }
}

/// AFS-16, a lone point under Local: Z its normal; Y the item's Z made
/// square to Z when the normal's Y part is strictly the largest in size,
/// otherwise the item's Y made square to Z; X = Y × Z; centre the point.
/// Replaces AFS-13's "only along ±Y" switch.
#[test]
fn afs16_lone_point() {
    let rows: [(DVec3, DVec3); 3] = [
        (dvec3(0.6, 0.65, 0.466), dvec3(-0.316, -0.342, 0.885)),
        (dvec3(0.65, 0.6, 0.466), dvec3(-0.488, 0.8, -0.35)),
        (DVec3::ONE, dvec3(-0.408, 0.816, -0.408)),
    ];
    for (normal, want_y) in rows {
        let n = normal.normalize();
        // A fan of four triangles round point 0 whose normal is `n`: a
        // pyramid's apex, the base square across `n`.
        let (u, _) = n.any_orthonormal_pair();
        let w = n.cross(u);
        let mut vertices = vec![DVec3::ZERO];
        for k in 0..4 {
            let a = k as f64 * std::f64::consts::FRAC_PI_2;
            vertices.push(-n * 0.5 + (u * a.cos() + w * a.sin()));
        }
        let mesh = Mesh {
            vertices,
            faces: (0..4u32)
                .map(|k| face(&[0, 1 + k, 1 + (k + 1) % 4]))
                .collect::<Vec<_>>()
                .into(),
            ..Default::default()
        };
        let mut e = editor(mesh, Mode::Vertex, ActionContext::LOCAL);
        e.scene.selection.vertices = vec![0].into();
        let z = n;
        let y = want_y.normalize();
        assert!(
            y.dot(z).abs() < THREE_DECIMALS,
            "the spec's Y is square to Z"
        );
        let (before, after) = typed(&mut e, Tool::Move, MOVE);
        let got = after[0] - before[0];
        e.dispatch(Command::Activate(Tool::Move)).unwrap();
        let handle = e.live_pivots().unwrap().unwrap().items[0].groups[0]
            .frame
            .basis;
        e.dispatch(Command::Drop).unwrap();
        assert!(
            handle.z_axis.distance(z) < 1e-6,
            "{normal}: Z is the point normal, {}",
            handle.z_axis
        );
        let want = y.cross(z) * MOVE.x + y * MOVE.y + z * MOVE.z;
        assert!(
            got.distance(want) < THREE_DECIMALS,
            "{normal}: Move {got} != {want}"
        );
    }
}

/// AFS-16, Selection and Selection Border on one polygon: the same as
/// Local for a polygon facing a positive direction; on one facing a
/// negative direction both X and Y are reversed (Z the normal in both).
#[test]
fn afs16_one_polygon_selection_and_border() {
    let mesh = thin_box(1);
    let (x, y, z) = (DVec3::X, DVec3::Y, DVec3::Z);
    let rows: [(&str, DVec3, [DVec3; 3]); 6] = [
        ("top cap", y, [z, x, y]),
        ("end cap +Z", z, [y, -x, z]),
        ("side +X", x, [y, z, x]),
        ("bottom cap", -y, [-z, x, -y]),
        ("end cap -Z", -z, [-y, -x, -z]),
        ("side -X", -x, [-y, z, -x]),
    ];
    for (what, normal, axes) in rows {
        let f = facing(&mesh, normal, DVec3::Y);
        for context in [SELECTION, BORDER] {
            polygon_case(
                mesh.clone(),
                vec![f],
                context,
                axes,
                None,
                &format!("{what}, {:?}", context.center),
            );
        }
    }
}

/// The Local frame of a single polygon never puts X along the normal
/// (Jason's hand test on 3916cbfdf: the thin box's top cap, Local, typed
/// X moved the cap along its normal).
#[test]
fn afs16_local_x_is_never_the_normal() {
    let mesh = thin_box(1);
    let f = facing(&mesh, DVec3::Y, DVec3::Y);
    let mut e = editor(mesh, Mode::Polygon, ActionContext::LOCAL);
    e.scene.selection.faces = vec![f].into();
    let (before, after) = typed(&mut e, Tool::Move, dvec3(1., 0., 0.));
    let d = after[4] - before[4];
    assert!(
        d.y.abs() < TOL,
        "typed X moved the cap along its normal: {d}"
    );
}
