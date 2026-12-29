//! Stitch Generator (Stitch Mesh spec STM-01..STM-05): points along curves
//! that rest on a second mesh, for an Instancer that copies a small stitch
//! mesh onto each one (decorative stitching, as on a sofa).
//!
//! It is one more generator (generator.rs): `Generator::source` is the
//! curve mesh, `spacing` the Stitch Spacing and `seed` the Random Seed;
//! the rest is in [`Stitch`]. The Instancer draws, renders and exports the
//! stitches as it does any other copies.
//!
//! - Each curve is walked by length on its own (STM-02).
//! - A stitch sits on the alignment mesh's nearest point to the curve, +Z
//!   along that polygon's normal made square to the curve, +Y backwards
//!   along the curve (STM-03).
//! - The curves can also be the source mesh's own edges: those of one Edge
//!   Selection Set ([`Stitch::edges`]), as straight runs that follow the
//!   mesh live.
//!
//! Where the reference's behaviour looks like a fault, the spec recommends
//! a clean rule and this file follows it: see [`Stitch::slide`] and
//! stitch_item.rs.
use super::curve_generator::Path;
use super::generator::Generator;
use super::point_set::PointSet;
use crate::background_constraint::{Background, Hit};
use crate::curves::{self, CurveKind};
use crate::{Result, Scene};
use glam::{DMat3, DMat4, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

/// STM-01's defaults.
pub const DEFAULT_COUNT: u32 = 20;
pub const DEFAULT_SPACING: f64 = 0.5;
pub const DEFAULT_SEED: u32 = 1234;
pub const DEFAULT_RADIUS: f64 = 0.001;
pub const DEFAULT_TURN: f64 = 45.;
/// Metres in an inch (Stitches Per Inch).
const INCH: f64 = 0.0254;
/// Absorbs rounding when a length is a whole number of steps.
const STEP_ROUNDING: f64 = 1e-9;
/// Pieces each straight piece of a curve is cut in before a Double's side
/// curve is taken from it, so the side follows a curved surface between
/// the points (as finely as a drawn curve's spans).
const SIDE_STEPS: usize = curves::FREEZE_STEPS;
/// The furthest a side curve's mitred corner reaches, in side distances
/// (ours: the spec has one right-angle corner, which reaches 1.41).
const MITER_LIMIT: f64 = 4.;
/// Degrees between the points that round a smooth curve's sharp corner on
/// its outer side.
const CORNER_STEP: f64 = 5.;

/// How stitches are spaced along a curve (STM-02).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    /// End to end: one stitch length (times Stitch Gap Scale) apart.
    #[default]
    StitchSize,
    /// Stitch Count stitches, evenly from end to end.
    StitchCount,
    /// Stitch Spacing metres apart, from the start.
    SpacingDistance,
    /// Stitch Count stitches in each inch, spread end to end.
    StitchesPerInch,
}

impl Placement {
    pub const ALL: [Placement; 4] = [
        Placement::StitchSize,
        Placement::StitchCount,
        Placement::SpacingDistance,
        Placement::StitchesPerInch,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Placement::StitchSize => "Stitch Size",
            Placement::StitchCount => "Stitch Count",
            Placement::SpacingDistance => "Spacing Distance",
            Placement::StitchesPerInch => "Stitches Per Inch",
        }
    }
}

/// How the stitches of one line are turned (STM-04). Only one at a time:
/// the reference refuses to combine them too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pattern {
    #[default]
    Straight,
    /// Two sets on the same points, turned either way.
    Cross,
    /// Two sets turned either way, the second half a step on.
    V,
    /// A set on each side, leaning towards each other.
    Baseball,
}

impl Pattern {
    pub const ALL: [Pattern; 4] = [
        Pattern::Straight,
        Pattern::Cross,
        Pattern::V,
        Pattern::Baseball,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Pattern::Straight => "Straight",
            Pattern::Cross => "Cross",
            Pattern::V => "V",
            Pattern::Baseball => "Baseball",
        }
    }
}

/// Double: a line of stitches on each side of the curve (STM-04).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Double {
    /// Metres from the curve to each side line.
    pub radius: f64,
    /// Leaves out the line on the curve itself.
    pub remove_center: bool,
    /// The line on the left, seen from above along the curve.
    pub positive: bool,
    /// The line on the right.
    pub negative: bool,
}

impl Default for Double {
    fn default() -> Self {
        Self {
            radius: DEFAULT_RADIUS,
            remove_center: true,
            positive: true,
            negative: true,
        }
    }
}

/// A Stitch Generator's own settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Stitch {
    /// The alignment mesh the stitches rest on (0: none yet).
    pub surface: u64,
    /// The stitch mesh; its longest side is the stitch's length (0: none
    /// yet). Its own move, turn and scale don't count (STM-07).
    pub mesh: u64,
    /// The Edge Selection Set of the source mesh to stitch along, instead
    /// of the curves in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edges: Option<String>,
    pub placement: Placement,
    /// Stitch Count, or the stitches in each inch.
    pub count: u32,
    /// Metres into the surface (negative: above it).
    pub offset: f64,
    /// Percent of the stitch's length from one to the next.
    pub gap_scale: f64,
    /// Variation: percent of one step, degrees, percent of the size.
    pub vary_placement: f64,
    pub vary_rotation: f64,
    pub vary_scale: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub double: Option<Double>,
    pub pattern: Pattern,
    /// The turn of a Cross, V or Baseball stitch, degrees.
    pub turn: f64,
    /// Cross: metres each set sits further into the surface (STM-09).
    pub insets: [f64; 2],
}

impl Default for Stitch {
    fn default() -> Self {
        Self {
            surface: 0,
            mesh: 0,
            edges: None,
            placement: Placement::default(),
            count: DEFAULT_COUNT,
            offset: 0.,
            gap_scale: 100.,
            vary_placement: 0.,
            vary_rotation: 0.,
            vary_scale: 0.,
            double: None,
            pattern: Pattern::Straight,
            turn: DEFAULT_TURN,
            insets: [0.; 2],
        }
    }
}

/// Said when Baseball and Double are both asked for (STM-04).
pub const BASEBALL_DOUBLE: &str = "Baseball stitches can't be Double";

impl Stitch {
    pub fn validate(&self) -> Result<()> {
        let numbers = [
            self.offset,
            self.gap_scale,
            self.vary_placement,
            self.vary_rotation,
            self.vary_scale,
            self.turn,
            self.insets[0],
            self.insets[1],
            self.double.as_ref().map_or(0., |d| d.radius),
        ];
        if !numbers.iter().all(|v| v.is_finite()) {
            return Err("Stitch settings must be finite".into());
        }
        if self.pattern == Pattern::Baseball && self.double.is_some() {
            return Err(BASEBALL_DOUBLE.into());
        }
        Ok(())
    }

    /// How far stitch `r` (its random number, -1 to 1) slides along the
    /// curve. Clean rule for a reference quirk: Variation Placement is a
    /// share of one step in every Placement Mode. The reference takes a
    /// share of the whole curve's length in Stitch Size and Spacing
    /// Distance; to copy it, use the length here for those two.
    fn slide(&self, r: f64, step: f64) -> f64 {
        r * self.vary_placement / 100. * step
    }
}

// ---------------------------------------------------------- curves

/// One curve to stitch along, in the world.
struct Track {
    path: Path,
    /// Each span of a smooth curve as a cubic, for its exact direction;
    /// empty for straight pieces.
    spans: Vec<[DVec3; 4]>,
}

impl Track {
    /// Position and direction at length `s`. At a corner a smooth curve
    /// takes the direction coming in and straight pieces the one going out
    /// (STM-03).
    fn at(&self, s: f64) -> (DVec3, DVec3) {
        let (points, cumulative) = (&self.path.points, &self.path.cumulative);
        // A place that is a corner but for rounding counts as on it.
        let slack = self.path.length() * STEP_ROUNDING;
        let next = if self.spans.is_empty() {
            cumulative.partition_point(|c| *c <= s + slack)
        } else {
            cumulative.partition_point(|c| *c < s - slack)
        };
        let i = next.clamp(1, points.len() - 1);
        let size = cumulative[i] - cumulative[i - 1];
        let t = if size > 0. {
            ((s - cumulative[i - 1]) / size).clamp(0., 1.)
        } else {
            0.
        };
        let chord = (points[i] - points[i - 1]).normalize_or_zero();
        let steps = curves::FREEZE_STEPS;
        let direction = self
            .spans
            .get((i - 1) / steps)
            .and_then(|c| {
                let u = (((i - 1) % steps) as f64 + t) / steps as f64;
                cubic_direction(c, u)
            })
            .unwrap_or(chord);
        (points[i - 1].lerp(points[i], t), direction)
    }
}

/// The direction of cubic `c` at `u`; `None` where it stands still (the
/// end next to a doubled point).
fn cubic_direction([a, b, c, d]: &[DVec3; 4], u: f64) -> Option<DVec3> {
    let v = 1. - u;
    let along = (*b - *a) * (v * v) + (*c - *b) * (2. * u * v) + (*d - *c) * (u * u);
    let size = a.distance(*b) + b.distance(*c) + c.distance(*d);
    (along.length() > size * STEP_ROUNDING).then(|| along.normalize())
}

/// The curves of `mesh` (or its edges in set `edges`), placed by `world`.
fn tracks(mesh: &crate::Mesh, edges: Option<&str>, world: DMat4) -> Vec<Track> {
    let place = |p: DVec3| world.transform_point3(p);
    if let Some(set) = edges {
        let Some(set) = mesh.attributes.edge_sets.get(set) else {
            return Vec::new();
        };
        let edges: Vec<(u32, u32)> = set.iter().copied().collect();
        let at = |v: u32| mesh.vertices[v as usize];
        return crate::curve_tools::edges_to_curves::edge_chains(&edges, at)
            .into_iter()
            .enumerate()
            .filter_map(|(n, (chain, closed))| {
                let points = chain.into_iter().map(|v| place(at(v))).collect();
                straight_track(n as u32, points, closed)
            })
            .collect();
    }
    (0..mesh.faces.len())
        .filter_map(|f| {
            let (kind, closed) = crate::curve_convert::curve_of(mesh, f)?;
            let knots: Vec<DVec3> = mesh.faces[f]
                .vertices
                .iter()
                .map(|&v| mesh.vertices[v as usize])
                .collect();
            if kind == CurveKind::Line {
                return straight_track(f as u32, knots.into_iter().map(place).collect(), closed);
            }
            let mut points: Vec<DVec3> = curves::sample(&knots, kind, closed, curves::FREEZE_STEPS);
            if closed && let Some(&first) = points.first() {
                points.push(first);
            }
            // A curve that runs back into its own start (Edges To Curves
            // makes such loops) has a seam like a closed one's.
            let loops = closed || (points.len() > 2 && points.first() == points.last());
            let spans = crate::curve_convert::span_cubics(&knots, kind, closed)
                .into_iter()
                .map(|c| c.map(place))
                .collect();
            let path = Path::through(f as u32, points.into_iter().map(place).collect(), loops)?;
            Some(Track { path, spans })
        })
        .collect()
}

fn straight_track(face: u32, mut points: Vec<DVec3>, closed: bool) -> Option<Track> {
    if closed && let Some(&first) = points.first() {
        points.push(first);
    }
    Some(Track {
        path: Path::through(face, points, closed)?,
        spans: Vec::new(),
    })
}

/// The curve `side` metres to the left of `track` (negative: right), seen
/// from above the surface (STM-11). It isn't laid back onto the surface;
/// its stitches are. At a sharp corner straight pieces are mitred; a
/// smooth curve swings round, which rounds the outer side and loops the
/// inner one over itself.
fn beside(track: &Track, side: f64, surface: &Background) -> Option<Track> {
    let points = side_samples(track);
    let straight = track.spans.is_empty();
    let n = points.len();
    if n < 2 {
        return None;
    }
    let closed = track.path.closed;
    let direction = |a: usize, b: usize| (points[b] - points[a]).normalize_or_zero();
    let mut moved = Vec::with_capacity(n);
    for (i, &point) in points.iter().enumerate() {
        let before = match i {
            0 if closed => direction(n - 2, n - 1),
            0 => direction(0, 1),
            _ => direction(i - 1, i),
        };
        let after = match i {
            _ if i + 1 < n => direction(i, i + 1),
            _ if closed => direction(0, 1),
            _ => before,
        };
        let normal = surface.nearest_face(point)?.normal;
        let left = |along: DVec3| up_for(normal, along).cross(along);
        let half = (before + after).try_normalize().unwrap_or(after);
        let bend = before.angle_between(after).to_degrees();
        if straight {
            let reach = (1. / half.dot(after).max(1. / MITER_LIMIT)).min(MITER_LIMIT);
            moved.push(point + left(half) * side * reach);
        } else if bend > CORNER_STEP {
            let steps = (bend / CORNER_STEP).ceil();
            moved.extend((0..=steps as u32).map(|k| {
                let along = before.lerp(after, f64::from(k) / steps);
                point + left(along.try_normalize().unwrap_or(after)) * side
            }));
        } else {
            moved.push(point + left(half) * side);
        }
    }
    Some(Track {
        path: Path::through(track.path.face, moved, closed)?,
        spans: Vec::new(),
    })
}

/// The points of `track` a side curve is taken from: its own, with
/// straight pieces cut finely enough to follow the surface.
fn side_samples(track: &Track) -> Vec<DVec3> {
    let ends = &track.path.points;
    let pieces = if track.spans.is_empty() {
        SIDE_STEPS
    } else {
        1
    };
    let mut points = Vec::with_capacity(ends.len() * pieces);
    for w in ends.windows(2) {
        points.extend((0..pieces).map(|k| w[0].lerp(w[1], k as f64 / pieces as f64)));
    }
    points.extend(ends.last());
    points.dedup();
    points
}

/// `normal` made square to `along` (any square direction when they line
/// up).
fn up_for(normal: DVec3, along: DVec3) -> DVec3 {
    (normal - along * normal.dot(along))
        .try_normalize()
        .unwrap_or_else(|| along.any_orthonormal_vector())
}

// ---------------------------------------------------------- spacing

/// The places along one curve: a step, and how many.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Steps {
    step: f64,
    count: u64,
}

const NO_STITCHES: Steps = Steps { step: 0., count: 0 };

/// `n` stitches from end to end; round a closed curve, with none doubled
/// at the seam.
fn evenly(n: u64, length: f64, closed: bool) -> Steps {
    let gaps = if closed { n } else { n.saturating_sub(1) };
    Steps {
        step: if gaps == 0 {
            length
        } else {
            length / gaps as f64
        },
        count: n,
    }
}

/// A stitch every `d` metres from the start; the rest stays empty.
fn every(d: f64, length: f64, closed: bool) -> Steps {
    if d.is_nan() || d <= 0. {
        return NO_STITCHES;
    }
    let steps = whole(length / d);
    Steps {
        step: d,
        count: if closed {
            steps
        } else {
            steps.saturating_add(1)
        },
    }
}

/// `x` rounded down, with a hair of slack for rounding.
fn whole(x: f64) -> u64 {
    // `as` saturates, and past u64 is far past any copy limit.
    (x * (1. + STEP_ROUNDING)).floor().max(0.) as u64
}

/// The settings of one Stitch Generator with what they are read against.
struct Layout<'a> {
    generator: &'a Generator,
    stitch: &'a Stitch,
    /// The stitch mesh's box.
    size: DVec3,
}

impl Layout<'_> {
    fn longest(&self) -> f64 {
        self.size.max_element()
    }

    /// STM-02, STM-04: the places along a curve of `length`.
    fn steps(&self, length: f64, closed: bool) -> Steps {
        let s = self.stitch;
        match s.placement {
            Placement::StitchCount => evenly(s.count.into(), length, closed),
            Placement::StitchesPerInch => {
                evenly(whole(length / INCH * f64::from(s.count)), length, closed)
            }
            Placement::SpacingDistance => every(self.generator.spacing, length, closed),
            Placement::StitchSize => {
                // Stitch Gap Scale does nothing to a Cross or V (STM-10).
                let lean = s.turn.to_radians().cos();
                let share = match s.pattern {
                    Pattern::Straight | Pattern::Baseball => s.gap_scale / 100.,
                    Pattern::Cross => lean,
                    Pattern::V => 2. * lean,
                };
                every(self.longest() * share, length, closed)
            }
        }
    }

    /// The sets of stitches along each line: the share of Rotation each
    /// takes, and how many steps on it starts. Clean rule for a reference
    /// quirk: both sets follow the Placement Mode (there the second always
    /// stays on Stitch Size, so the two fall out of step).
    fn sets(&self) -> &'static [(f64, f64)] {
        match self.stitch.pattern {
            Pattern::Straight | Pattern::Baseball => &[(0., 0.)],
            Pattern::Cross => &[(1., 0.), (-1., 0.)],
            Pattern::V => &[(1., 0.), (-1., 0.5)],
        }
    }

    /// The lines beside each curve: how far to the left, and the turn all
    /// their stitches take, as a share of Rotation.
    fn lines(&self) -> Vec<(f64, f64)> {
        let s = self.stitch;
        if s.pattern == Pattern::Baseball {
            let side = self.size.y / 2. * s.turn.to_radians().sin();
            return vec![(side, -1.), (-side, 1.)];
        }
        let Some(d) = &s.double else {
            return vec![(0., 0.)];
        };
        [
            (!d.remove_center, 0.),
            (d.positive, d.radius),
            (d.negative, -d.radius),
        ]
        .into_iter()
        .filter_map(|(on, side)| on.then_some((side, 0.)))
        .collect()
    }
}

// ---------------------------------------------------------- points

/// The alignment surface in the world, remembered with its mesh: moving a
/// curve or changing a setting leaves it as it was.
#[derive(Default)]
struct Surfaces(Mutex<Option<Surface>>);

type Surface = (
    DMat4,
    Option<crate::subdivision::SubdivisionSettings>,
    Arc<Background>,
);

fn surface(scene: &Scene, id: u64) -> Option<Arc<Background>> {
    let item = scene.item(id).filter(|i| i.is_mesh())?;
    let world = scene.world_matrix(id).ok()?;
    let memo = item.mesh.shared().derived(|_| Surfaces::default());
    let mut kept = memo.0.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, settings, made)) = kept.as_ref()
        && *at == world
        && *settings == item.subdivision
    {
        return Some(made.clone());
    }
    let made = Arc::new(Background::of_item(item, world).ok()?);
    *kept = Some((world, item.subdivision.clone(), made.clone()));
    Some(made)
}

/// The box of the stitch mesh as it is drawn, smoothed (STM-02: the mesh
/// alone, without its item's scale). Clean rule for a reference quirk:
/// there one of its two smooth kinds measures the cage instead.
fn stitch_size(scene: &Scene, id: u64) -> Option<DVec3> {
    let (lo, hi) = stitch_box(scene, id)?;
    Some(hi - lo)
}

/// The two corners of that box, remembered with the mesh.
fn stitch_box(scene: &Scene, id: u64) -> Option<(DVec3, DVec3)> {
    #[derive(Default)]
    struct Boxes(Mutex<Option<(crate::subdivision::SubdivisionSettings, (DVec3, DVec3))>>);
    let item = scene.item(id).filter(|i| i.is_mesh())?;
    if !crate::subdivision::has_smooth(&item.mesh) {
        return item.mesh.bounds();
    }
    let settings = item.subdivision.clone().unwrap_or_default();
    let memo = item.mesh.shared().derived(|_| Boxes::default());
    let mut kept = memo.0.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, corners)) = kept.as_ref()
        && *at == settings
    {
        return Some(*corners);
    }
    let (shown, _) = crate::subdivision::display_surface(&item.mesh, &settings).ok()?;
    let corners = crate::MeshSlot::from(shown).bounds()?;
    *kept = Some((settings, corners));
    Some(corners)
}

/// The lines generator `g` stitches along: each with its share of the turn
/// and which line of its curve it is.
struct Prepared<'a> {
    layout: Layout<'a>,
    lines: Vec<(Track, f64, u64)>,
    surface: Arc<Background>,
}

fn prepare<'a>(scene: &Scene, g: &'a Generator) -> Option<Prepared<'a>> {
    let stitch = g.stitch.as_deref()?;
    let source = scene.item(g.source).filter(|i| i.is_mesh())?;
    let layout = Layout {
        generator: g,
        stitch,
        size: stitch_size(scene, stitch.mesh)?,
    };
    let surface = surface(scene, stitch.surface).filter(|s| !s.is_empty())?;
    let world = scene.world_matrix(g.source).ok()?;
    let mut lines = Vec::new();
    for track in tracks(&source.mesh, stitch.edges.as_deref(), world) {
        for (n, (side, turn)) in layout.lines().into_iter().enumerate() {
            let line = if side == 0. {
                Track {
                    path: Path::through(
                        track.path.face,
                        track.path.points.clone(),
                        track.path.closed,
                    )?,
                    spans: track.spans.clone(),
                }
            } else {
                match beside(&track, side, &surface) {
                    Some(line) => line,
                    None => continue,
                }
            };
            lines.push((line, turn, n as u64));
        }
    }
    Some(Prepared {
        layout,
        lines,
        surface,
    })
}

/// Up to `limit` stitches of generator `g`, in the world; `None` while it
/// has no curves, alignment mesh or stitch mesh.
pub(super) fn points(scene: &Scene, g: &Generator, limit: usize) -> Option<PointSet> {
    let Prepared {
        layout,
        lines,
        surface,
    } = prepare(scene, g)?;
    let stitch = layout.stitch;
    let mut set = PointSet {
        world: DMat4::IDENTITY,
        ..Default::default()
    };
    'lines: for (track, line_turn, line) in &lines {
        let (length, closed) = (track.path.length(), track.path.closed);
        let steps = layout.steps(length, closed);
        for (n, (set_turn, start)) in layout.sets().iter().enumerate() {
            let turn = (line_turn + set_turn) * stitch.turn;
            for k in 0..steps.count {
                if set.len() >= limit {
                    break 'lines;
                }
                let even = (k as f64 + start) * steps.step;
                // A V's second set ends before the curve does.
                if !closed && even > length * (1. + STEP_ROUNDING) {
                    break;
                }
                let id = stitch_id(track.path.face, k, line * 2 + n as u64);
                let random = |channel| signed(g.seed, id, channel);
                let at = even + stitch.slide(random(0), steps.step);
                let at = if closed {
                    at.rem_euclid(length)
                } else {
                    at.clamp(0., length)
                };
                let (point, along) = track.at(at);
                let Some(hit) = surface.nearest_face(point) else {
                    break 'lines;
                };
                let turn = turn + random(1) * stitch.vary_rotation;
                let scale = 1. + random(2) * stitch.vary_scale / 100.;
                let inset = match stitch.pattern {
                    Pattern::Cross => stitch.insets[n],
                    _ => 0.,
                };
                let (place, frame) = seat(hit, along, stitch.offset + inset, turn);
                set.push(id, place, frame, DVec3::splat(scale));
                set.normals.push(hit.normal);
                set.tangents.push(along);
            }
        }
    }
    Some(set)
}

/// Where a stitch sits on the surface at `hit` with the curve running
/// `along`, turned by `turn` degrees about its up, clockwise seen from
/// above (STM-03, STM-09).
fn seat(hit: Hit, along: DVec3, offset: f64, turn: f64) -> (DVec3, DQuat) {
    let up = up_for(hit.normal, along);
    let back = -along;
    let frame = DQuat::from_mat3(&DMat3::from_cols(back.cross(up), back, up));
    let turned = frame * DQuat::from_rotation_z(-turn.to_radians());
    // A positive offset pushes into the surface.
    (hit.point - hit.normal * offset, turned.normalize())
}

/// What the ends of a generator's stitches depend on, to tell when they
/// have moved; its curve mesh aside, which they are remembered with.
pub(crate) struct EndsKey {
    generator: Generator,
    source: DMat4,
    surface: Arc<Background>,
    stitch: (DVec3, DVec3),
}

impl PartialEq for EndsKey {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
            && self.stitch == other.stitch
            && Arc::ptr_eq(&self.surface, &other.surface)
            && self.generator == other.generator
    }
}

pub(crate) fn ends_key(scene: &Scene, g: &Generator) -> Option<EndsKey> {
    let stitch = g.stitch.as_deref()?;
    Some(EndsKey {
        generator: g.clone(),
        source: scene.world_matrix(g.source).ok()?,
        surface: surface(scene, stitch.surface)?,
        stitch: stitch_box(scene, stitch.mesh)?,
    })
}

/// Both ends of every stitch of `g`, in the world: where the stitch
/// mesh's longest side starts and stops, on the line through its middle
/// point (STM-14).
pub(crate) fn ends(scene: &Scene, g: &Generator) -> Vec<DVec3> {
    let corners = (g.stitch.as_deref()).and_then(|s| stitch_box(scene, s.mesh));
    let (Some((lo, hi)), Some(set)) = (corners, points(scene, g, super::replicator::MAX_COPIES))
    else {
        return Vec::new();
    };
    let size = hi - lo;
    // Y, the stitch's own length, when another side ties with it.
    let axis = [DVec3::Y, DVec3::X, DVec3::Z]
        .into_iter()
        .reduce(|best, a| {
            if size.dot(a) > size.dot(best) {
                a
            } else {
                best
            }
        })
        .unwrap_or(DVec3::Y);
    (0..set.len())
        .flat_map(|i| {
            let place = set.world * set.local(i);
            [lo, hi].map(|end| place.transform_point3(axis * end.dot(axis)))
        })
        .collect()
}

/// How many stitches `g` makes.
pub(super) fn count(scene: &Scene, g: &Generator) -> u64 {
    let Some(p) = prepare(scene, g) else {
        return 0;
    };
    let mut total = 0u64;
    for (track, ..) in &p.lines {
        let (length, closed) = (track.path.length(), track.path.closed);
        let steps = p.layout.steps(length, closed);
        for (_, start) in p.layout.sets() {
            // A shifted set on an open curve loses its last stitch when
            // that would be past the end.
            let last = (steps.count.saturating_sub(1) as f64 + start) * steps.step;
            let lost = !closed && last > length * (1. + STEP_ROUNDING);
            total = total.saturating_add(steps.count.saturating_sub(lost.into()));
        }
    }
    total
}

/// Stitch `k` of set `set` along curve `face`: the same whatever the
/// spacing or count, so its variation stays (STM-05).
fn stitch_id(face: u32, k: u64, set: u64) -> u64 {
    super::surface_generator::mix(0, face, k, 0x5717C4 + set) >> 11
}

/// A repeatable value from -1 to 1 for stitch `id`.
fn signed(seed: u32, id: u64, channel: u64) -> f64 {
    let bits = super::surface_generator::mix(seed, 0, id, channel) >> 11;
    bits as f64 / (1u64 << 53) as f64 * 2. - 1.
}

/// What generator `g` still needs before it can make a stitch, for its
/// panel and commands (STM-08: the reference says nothing).
pub fn missing(scene: &Scene, g: &Generator) -> Option<String> {
    missing_source(scene, g).or_else(|| missing_mesh(scene, g))
}

/// What [`missing`] says about the curves or edges to stitch along.
fn missing_source(scene: &Scene, g: &Generator) -> Option<String> {
    let stitch = g.stitch.as_deref()?;
    let Some(source) = scene.item(g.source).filter(|i| i.is_mesh()) else {
        return Some(
            "Pick a Curve Source: a mesh with curves in it, or one with edges to follow".into(),
        );
    };
    match &stitch.edges {
        Some(set) => {
            let edges = source.mesh.attributes.edge_sets.get(set);
            if edges.is_none_or(|e| e.is_empty()) {
                return Some(format!(
                    "{} has no edges in the selection set \"{set}\"",
                    source.name
                ));
            }
        }
        None => {
            let curved = (0..source.mesh.faces.len())
                .any(|f| crate::curve_convert::curve_of(&source.mesh, f).is_some());
            if !curved {
                return Some(format!(
                    "{} has no curves in it; pick a mesh with curves, or one of its edge selection sets",
                    source.name
                ));
            }
        }
    }
    None
}

/// What [`missing`] says about the mesh to rest on and the stitch itself.
pub(super) fn missing_mesh(scene: &Scene, g: &Generator) -> Option<String> {
    let stitch = g.stitch.as_deref()?;
    let mesh = |id: u64| scene.item(id).filter(|i| i.is_mesh());
    let Some(surface) = mesh(stitch.surface) else {
        return Some("Pick an Alignment Mesh for the stitches to rest on".into());
    };
    if !(0..surface.mesh.faces.len()).any(|f| surface.mesh.surface_triangles(f).is_ok()) {
        return Some(format!(
            "{} has no polygons for the stitches to rest on",
            surface.name
        ));
    }
    let Some(shape) = mesh(stitch.mesh) else {
        return Some("Pick a Stitch Mesh, or add one of the stitch shapes".into());
    };
    if shape.mesh.faces.is_empty() {
        return Some(format!("{} is empty", shape.name));
    }
    None
}
