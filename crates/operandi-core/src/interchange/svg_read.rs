//! SVG import (issue #267): every path and shape in an SVG drawing comes in
//! as a curve element on one mesh item, so it can be extruded, swept or
//! frozen like a drawn curve. usvg (Apache-2.0 OR MIT, already in the tree through
//! resvg) does the hard parts: CSS, `<use>`, units, transforms and turning
//! rectangles, circles, ellipses, lines and polygons into paths.
//!
//! Choices (provisional, recorded in the pull request):
//! - The drawing lies in the front (XY) plane, the same view SVG export
//!   draws: X right, Y up. The bottom-left corner of the drawing's page is
//!   at the origin, so files with the same page size line up.
//! - Real size: SVG's own units are CSS pixels, 96 to the inch, so
//!   1 px = 0.2646 mm and a drawing measured in mm comes in at that size.
//! - Each subpath is one curve element. One made only of straight lines is
//!   a straight (Line) polyline; any curved segment makes it a Bezier
//!   (quadratic segments are raised to cubic, which is exact).
//! - Each element's part is the SVG element's `id`, when it has one.
//! - Fill, stroke, colours, text, images, clip paths and masks are left
//!   out and listed in the import report. Editable text waits for text
//!   items in Operandi.
use crate::{CurveKind, Face, Item, Mesh, PolygonRepresentation, Result, Scene};
use glam::{DMat3, DVec2, DVec3};
use usvg::tiny_skia_path::PathSegment;

/// Metres per CSS pixel (1/96 inch).
pub(super) const METRES_PER_PX: f64 = 0.0254 / 96.0;
/// A polygon holds at most this many points (`Mesh::validate`).
const MAX_POINTS: usize = 4096;
/// Points closer than this (in px) are the same point: a subpath that
/// ends where it started is closed there, not with an extra point.
const SAME_POINT_PX: f64 = 1e-4;

/// One subpath on its way to becoming a curve element: its anchors, and
/// for each span the two Bezier handles (span `i` runs from anchor `i` to
/// anchor `i + 1`, or back to anchor 0 for a closed curve's last span).
#[derive(Default)]
struct Subpath {
    anchors: Vec<DVec2>,
    handles: Vec<[DVec2; 2]>,
    straight: bool,
    closed: bool,
}

impl Subpath {
    fn start(at: DVec2) -> Self {
        Self {
            anchors: vec![at],
            straight: true,
            ..Default::default()
        }
    }
    fn last(&self) -> DVec2 {
        *self
            .anchors
            .last()
            .expect("a subpath starts with an anchor")
    }
    fn line_to(&mut self, p: DVec2) {
        let a = self.last();
        self.handles
            .push([a + (p - a) / 3., a + (p - a) * (2. / 3.)]);
        self.anchors.push(p);
    }
    fn cubic_to(&mut self, c1: DVec2, c2: DVec2, p: DVec2) {
        self.handles.push([c1, c2]);
        self.anchors.push(p);
        self.straight = false;
    }
    fn quad_to(&mut self, c: DVec2, p: DVec2) {
        // Degree elevation: the same curve as a cubic.
        let a = self.last();
        self.cubic_to(a + (c - a) * (2. / 3.), p + (c - p) * (2. / 3.), p);
    }
    /// Close the subpath: a last anchor on the first one is that anchor;
    /// otherwise a straight span runs back to it.
    fn close(&mut self) {
        let first = self.anchors[0];
        if self.anchors.len() > 1 && self.last().distance(first) <= SAME_POINT_PX {
            self.anchors.pop();
        } else {
            let a = self.last();
            self.handles
                .push([a + (first - a) / 3., a + (first - a) * (2. / 3.)]);
        }
        self.closed = true;
    }
    /// The points to store and the curve kind, in Operandi's layout
    /// (curves.rs): straight polylines keep just their anchors; Beziers
    /// are a0, out0, in1, a1, ... with a closed curve's last span's
    /// handles at the end. `None` when there is too little to draw.
    fn points(&self) -> Option<(Vec<DVec2>, CurveKind)> {
        let n = self.anchors.len();
        if self.straight {
            let enough = if self.closed { n >= 3 } else { n >= 2 };
            return enough.then(|| (self.anchors.clone(), CurveKind::Line));
        }
        if n < 2 {
            return None;
        }
        let mut out = Vec::with_capacity(3 * n);
        for (i, a) in self.anchors.iter().enumerate() {
            out.push(*a);
            if let Some([h_out, h_in]) = self.handles.get(i)
                && (self.closed || i + 1 < n)
            {
                out.push(*h_out);
                out.push(*h_in);
            }
        }
        Some((out, CurveKind::Bezier))
    }
}

/// The subpaths of one usvg path, in drawing space (pixels, y down).
fn subpaths(path: &usvg::Path) -> Vec<Subpath> {
    let transform = path.abs_transform();
    let at = |mut p: usvg::tiny_skia_path::Point| {
        transform.map_point(&mut p);
        DVec2::new(f64::from(p.x), f64::from(p.y))
    };
    let mut done = Vec::new();
    let mut current: Option<Subpath> = None;
    // Where the last subpath started: a segment after a Close without a
    // MoveTo starts there.
    let mut restart = DVec2::ZERO;
    for segment in path.data().segments() {
        match segment {
            PathSegment::MoveTo(p) => {
                done.extend(current.take());
                restart = at(p);
                current = Some(Subpath::start(restart));
            }
            PathSegment::LineTo(p) => open(&mut current, restart).line_to(at(p)),
            PathSegment::QuadTo(c, p) => open(&mut current, restart).quad_to(at(c), at(p)),
            PathSegment::CubicTo(c1, c2, p) => {
                open(&mut current, restart).cubic_to(at(c1), at(c2), at(p))
            }
            PathSegment::Close => {
                if let Some(mut sub) = current.take() {
                    sub.close();
                    done.push(sub);
                }
            }
        }
    }
    done.extend(current);
    done
}

/// The subpath being drawn, or a new one at `restart`.
fn open(current: &mut Option<Subpath>, restart: DVec2) -> &mut Subpath {
    current.get_or_insert_with(|| Subpath::start(restart))
}

/// What was found in the drawing besides paths, for the report.
#[derive(Default)]
struct LeftOut {
    images: usize,
    clipped: usize,
    masked: usize,
}

/// Every visible path in `group` and below, with the id that names it.
fn collect<'a>(group: &'a usvg::Group, paths: &mut Vec<&'a usvg::Path>, left: &mut LeftOut) {
    if group.clip_path().is_some() {
        left.clipped += 1;
    }
    if group.mask().is_some() {
        left.masked += 1;
    }
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => collect(g, paths, left),
            usvg::Node::Path(p) if p.is_visible() => paths.push(p),
            usvg::Node::Path(_) => {}
            usvg::Node::Image(_) => left.images += 1,
            // usvg is built without text shaping, so text never gets here;
            // `text_elements` counts it from the file instead.
            usvg::Node::Text(_) => {}
        }
    }
}

/// How many `<text>` elements the file has (they don't come in yet).
fn text_elements(bytes: &[u8]) -> usize {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return 0;
    };
    let options = usvg::roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    usvg::roxmltree::Document::parse_with_options(text, options)
        .map(|doc| doc.descendants().filter(|n| n.has_tag_name("text")).count())
        .unwrap_or(0)
}

/// Read an SVG file into a new scene: one mesh item, named after the file,
/// holding every path as a curve element. `turn` takes the file's Y-up
/// front view into the scene's axes (Preferences > Up Axis).
pub(super) fn import(
    bytes: &[u8],
    stem: &str,
    turn: DMat3,
    notes: &mut Vec<String>,
) -> Result<Scene> {
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default())
        .map_err(|e| format!("This isn't an SVG file Operandi can read ({e})"))?;
    let height = f64::from(tree.size().height());
    let place = |p: DVec2| turn * (DVec3::new(p.x, height - p.y, 0.) * METRES_PER_PX);

    let mut paths = Vec::new();
    let mut left = LeftOut::default();
    collect(tree.root(), &mut paths, &mut left);

    let mut mesh = Mesh::default();
    let mut split = 0;
    for path in paths {
        let part = (!path.id().is_empty()).then(|| path.id().to_owned());
        for sub in subpaths(path) {
            let Some((points, kind)) = sub.points() else {
                continue;
            };
            let points: Vec<DVec3> = points.into_iter().map(place).collect();
            let pieces = pieces(&points, kind, sub.closed);
            if pieces.len() > 1 {
                split += 1;
            }
            for (piece, closed) in pieces {
                push_curve(&mut mesh, piece, kind, closed, part.clone());
            }
        }
        if let Some(e) = crate::mesh_too_big(mesh.vertices.len(), mesh.faces.len()) {
            return Err(format!("{stem}: {e}"));
        }
    }
    if mesh.faces.is_empty() {
        return Err("The file has no paths or shapes to import; current document preserved".into());
    }
    mesh.validate()?;

    let mut scene = Scene::default();
    let name = if stem.trim().is_empty() { "SVG" } else { stem };
    scene.new_mesh_named(Some(name.to_owned()))?;
    let item: &mut Item = scene.items.last_mut().expect("new_mesh added an item");
    let curves = mesh.faces.len();
    item.mesh = mesh.into();
    let id = item.id;
    scene.select_item(Some(id));
    scene.validate()?;

    notes.push(format!("Read {curves} curve(s)"));
    if split > 0 {
        notes.push(format!(
            "{split} long path(s) split into pieces of at most {MAX_POINTS} points"
        ));
    }
    let text = text_elements(bytes);
    if text > 0 {
        notes.push(format!("{text} text element(s) left out"));
    }
    if left.images > 0 {
        notes.push(format!("{} image(s) left out", left.images));
    }
    if left.clipped + left.masked > 0 {
        notes.push("Clip paths and masks were ignored: clipped shapes come in whole".into());
    }
    notes.push("Fill, stroke and colours aren't imported".into());
    Ok(scene)
}

/// Add one curve element. Written here rather than through the mesh ops'
/// helper so interchange keeps to its side of docs/AREA_DEPENDENCIES.md;
/// a fresh mesh has no maps that would need a row for it.
fn push_curve(
    mesh: &mut Mesh,
    points: Vec<DVec3>,
    curve: CurveKind,
    closed: bool,
    part: Option<String>,
) {
    let first = mesh.vertices.len() as u32;
    mesh.vertices.extend(points);
    mesh.faces.push(Face {
        vertices: (first..mesh.vertices.len() as u32).collect(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: part.map(Into::into),
        material_label: None,
    });
    let reps = &mut mesh.attributes.representations;
    reps.resize(mesh.faces.len() - 1, PolygonRepresentation::Face);
    reps.push(PolygonRepresentation::Polyline { closed, curve });
}

/// `points` as elements of at most [`MAX_POINTS`] points. A curve that
/// fits is itself; a longer one is cut at anchors into open pieces that
/// share their end anchors (a closed one is opened at its first anchor).
fn pieces(points: &[DVec3], kind: CurveKind, closed: bool) -> Vec<(Vec<DVec3>, bool)> {
    if points.len() <= MAX_POINTS {
        return vec![(points.to_vec(), closed)];
    }
    let mut all = points.to_vec();
    // Opening a closed curve: repeat the first anchor at the end so the
    // last span still reaches it.
    if closed {
        all.push(points[0]);
    }
    // Anchors fall every 3 points on a Bezier, every point on a line.
    let stride = if kind == CurveKind::Bezier { 3 } else { 1 };
    let span_points = (MAX_POINTS - 1) / stride * stride;
    let mut out = Vec::new();
    let mut start = 0;
    while start + 1 < all.len() {
        let end = (start + span_points).min(all.len() - 1);
        out.push((all[start..=end].to_vec(), false));
        start = end;
    }
    out
}
