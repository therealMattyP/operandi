//! The box a box-driven deform tool works in (DForm is the first,
//! `bend_box.rs`): it fits itself to what the tool edits, runs along one of
//! its own sides and can be made longer or shorter from either end. Nothing
//! here knows about bending, so another deform tool can use the same box.
use crate::{Result, Scene, Tool};
use glam::{DMat3, DQuat, DVec3};

/// Shorter box sides than this count as no length.
pub const MIN_BOX_SIDE: f64 = 1e-9;
/// How far outside a side (as a share of the box's longest side) a point
/// still counts as inside: the points the box was fitted to lie on its sides.
const EDGE_TOLERANCE: f64 = 1e-6;
/// The side a box gets when it is fitted to a single point.
const POINT_BOX_SIDE: f64 = 1.;
/// How much longer (as a share) a side must be than Y to be the fitted
/// Axis instead of it: a cube runs up Y, and so does a figure with its arms
/// out, which is a little wider than it is tall.
const LONGER: f64 = 0.25;
/// A shape this many times longer than it is wide gets a tilted box...
const THIN: f64 = 2.;
/// ... when that is at most this share as wide as the straight one.
const SNUGGER: f64 = 0.75;
/// Rounds of finding the way points spread most; each brings it nearer.
const SPREAD_ROUNDS: usize = 64;

/// A box in world space. Its sides are `rotation`'s X, Y and Z.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DeformBox {
    pub center: DVec3,
    pub rotation: DQuat,
    pub size: DVec3,
    /// The side the deform runs along: 0/1/2 for the box's X/Y/Z. The
    /// box's bottom is at the negative end of it, its top at the positive.
    pub axis: usize,
}
impl Default for DeformBox {
    fn default() -> Self {
        Self {
            center: DVec3::ZERO,
            rotation: DQuat::IDENTITY,
            size: DVec3::ONE,
            axis: 1,
        }
    }
}

impl DeformBox {
    pub fn validate(&self) -> Result<()> {
        if !(self.center.is_finite() && self.rotation.is_finite() && self.size.is_finite()) {
            return Err("The box's values must be finite".into());
        }
        if self.axis > 2 {
            return Err("The box's Axis must be X, Y or Z".into());
        }
        if self.size.min_element() < 0. {
            return Err("The box's size can't be less than 0".into());
        }
        if self.length() <= MIN_BOX_SIDE {
            return Err("The box needs a size along its Axis".into());
        }
        Ok(())
    }

    /// The box round everything the open tool would edit: the selection of
    /// every active mesh, or the whole meshes with nothing selected. Its
    /// sides follow `basis` (the action axes) and it runs along its longest
    /// side, or up Y when that is nearly as long. With `tilts` a long thin
    /// shape that lies at an angle (an arm, a slanted post) gets a box tilted
    /// along itself instead.
    pub fn fitted(scene: &Scene, basis: DMat3, tilts: bool) -> Result<Self> {
        let targets = match scene.component_transform_meshes() {
            Some(targets) => targets,
            None => vec![scene.active().ok_or("Select a mesh")?.id],
        };
        let mut points = Vec::new();
        for id in targets {
            let world = scene.world_matrix(id)?;
            let mesh = &scene.item(id).ok_or("Missing mesh")?.mesh;
            let edited = scene.mesh_transform_vertices(id)?;
            points.extend(
                edited
                    .into_iter()
                    .filter_map(|v| mesh.vertices.get(v as usize))
                    .map(|&p| world.transform_point3(p)),
            );
        }
        Self::fitted_to(&points, basis, tilts)
    }

    /// [`Self::fitted`] round `points`, in whatever space they are in.
    pub fn fitted_to(points: &[DVec3], basis: DMat3, tilts: bool) -> Result<Self> {
        let straight = Self::round(points, rotation_of(basis))
            .ok_or("There are no points to fit the box to")?;
        Ok(straight
            .tilted_round(points)
            .filter(|_| tilts)
            .unwrap_or(straight))
    }

    /// The box round `points` with its sides along `rotation`'s axes; `None`
    /// without points.
    fn round(points: &[DVec3], rotation: DQuat) -> Option<Self> {
        let back = rotation.inverse();
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = DVec3::splat(f64::NEG_INFINITY);
        for &p in points {
            let q = back * p;
            lo = lo.min(q);
            hi = hi.max(q);
        }
        if !(lo.is_finite() && hi.is_finite()) {
            return None;
        }
        let mut size = hi - lo;
        if size.max_element() <= MIN_BOX_SIDE {
            size = DVec3::splat(POINT_BOX_SIDE);
        }
        Some(Self {
            center: rotation * ((lo + hi) / 2.),
            rotation,
            size,
            axis: longest_axis(size),
        })
    }

    /// The box round `points` tilted along the way they spread most, when
    /// they are a long thin shape that it fits far better than this one.
    fn tilted_round(&self, points: &[DVec3]) -> Option<Self> {
        let along = spread_direction(points, self.center)?;
        let local = self.rotation.inverse() * along;
        // The side nearest that way tilts onto it, the shortest way round.
        let axis = local.abs().max_position();
        let local = local * local[axis].signum();
        let tilt = DQuat::from_rotation_arc(unit(axis), local);
        let mut tilted = Self::round(points, (self.rotation * tilt).normalize())?;
        tilted.axis = axis;
        let widest = tilted.size[(axis + 1) % 3].max(tilted.size[(axis + 2) % 3]);
        let across = |b: &Self| {
            let (one, two) = (b.size[(axis + 1) % 3], b.size[(axis + 2) % 3]);
            one.hypot(two)
        };
        (tilted.size[axis] >= widest * THIN && across(&tilted) <= across(self) * SNUGGER)
            .then_some(tilted)
    }

    /// The box's length along its Axis.
    pub fn length(&self) -> f64 {
        self.size[self.axis.min(2)]
    }
    /// The Axis' direction, from the bottom to the top.
    pub fn along(&self) -> DVec3 {
        self.rotation * unit(self.axis.min(2))
    }
    /// The direction at `degrees` round the Axis; 0 is the box's X side (its
    /// Y side when the Axis is X).
    pub fn direction(&self, degrees: f64) -> DVec3 {
        let zero = self.rotation * unit(if self.axis == 0 { 1 } else { 0 });
        let (sin, cos) = degrees.to_radians().sin_cos();
        zero * cos + self.along().cross(zero) * sin
    }
    /// The middle of the bottom (`top` false) or top side.
    pub fn end(&self, top: bool) -> DVec3 {
        self.center + self.along() * (self.length() / 2. * if top { 1. } else { -1. })
    }
    /// The box with one end moved along the Axis by `by` (positive is
    /// toward the top); the other end stays. An end stops short of the
    /// other one.
    pub fn with_end_moved(&self, top: bool, by: f64) -> Self {
        let least = (self.size.max_element() * EDGE_TOLERANCE).max(MIN_BOX_SIDE * 2.);
        let grown = if top { by } else { -by };
        let length = (self.length() + grown).max(least);
        let kept = self.end(!top);
        let mut moved = *self;
        moved.size[self.axis.min(2)] = length;
        moved.center = kept + self.along() * (length / 2. * if top { 1. } else { -1. });
        moved
    }
    /// Whether world point `p` is in the box.
    pub fn contains(&self, p: DVec3) -> bool {
        let q = (self.rotation.inverse() * (p - self.center)).abs();
        let slack = DVec3::splat(self.size.max_element() * EDGE_TOLERANCE);
        q.cmple(self.size / 2. + slack).all()
    }
    /// A world point on the box from its shares (-1..1) of the half sides
    /// along the Axis and the two other sides.
    pub fn at(&self, along: f64, side: f64, other: f64) -> DVec3 {
        let axis = self.axis.min(2);
        let mut q = DVec3::ZERO;
        q[axis] = along;
        q[(axis + 1) % 3] = side;
        q[(axis + 2) % 3] = other;
        self.center + self.rotation * (q * self.size / 2.)
    }
}

fn unit(axis: usize) -> DVec3 {
    DVec3::AXES[axis]
}

/// The turn that takes X, Y and Z to `basis`; none when it isn't a set of
/// square axes.
fn rotation_of(basis: DMat3) -> DQuat {
    let x = basis.x_axis.normalize_or_zero();
    let y = (basis.y_axis - x * basis.y_axis.dot(x)).normalize_or_zero();
    if x == DVec3::ZERO || y == DVec3::ZERO {
        return DQuat::IDENTITY;
    }
    DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y))).normalize()
}

/// The direction `points` spread most round `center`; `None` when they are
/// all there.
fn spread_direction(points: &[DVec3], center: DVec3) -> Option<DVec3> {
    let mean = points.iter().map(|&p| p - center).sum::<DVec3>() / points.len() as f64;
    let mut spread = DMat3::ZERO;
    for &p in points {
        let d = p - center - mean;
        spread += DMat3::from_cols(d * d.x, d * d.y, d * d.z);
    }
    // Start on the longest column: it can't be square to the answer.
    let columns = [spread.x_axis, spread.y_axis, spread.z_axis];
    let longest = |a: &DVec3, b: &DVec3| a.length_squared().total_cmp(&b.length_squared());
    let mut way = columns.into_iter().max_by(longest)?.try_normalize()?;
    for _ in 0..SPREAD_ROUNDS {
        way = (spread * way).try_normalize()?;
    }
    Some(way)
}

/// The longest side; Y when none is clearly longer than it.
fn longest_axis(size: DVec3) -> usize {
    let across = if size.z > size.x { 2 } else { 0 };
    if size[across] > size.y * (1. + LONGER) {
        across
    } else {
        1
    }
}

impl crate::Editor {
    /// The box for `tool` on `scene`: along the action axes, or the world's
    /// where the selection gives none. With Symmetry on it fits the side the
    /// user works on.
    pub(crate) fn fit_deform_box(&self, tool: Tool, scene: &Scene) -> Result<DeformBox> {
        let one_side = crate::symmetry_sides::primary_side_scene(scene, self.active_symmetry());
        let target = one_side.as_ref().unwrap_or(scene);
        let basis = Self::extrude_frame(self.action_context, tool, target)
            .map_or(DMat3::IDENTITY, |frame| frame.basis);
        // Axes the user picked stay as picked (World is Automatic's).
        let tilts = self.action_context.axis == crate::AxisOrientation::World;
        DeformBox::fitted(target, basis, tilts)
    }

    /// The open DForm's values with the bend starting at `p`, a point of
    /// the mesh as it shows. With Symmetry on, a point on either side does.
    pub fn bend_box_started_at(&self, p: DVec3) -> Result<crate::BendBoxOptions> {
        let live = self
            .session
            .live
            .as_ref()
            .filter(|l| l.tool == Tool::BendBox)
            .ok_or("Activate DForm first")?;
        let item = self.scene.active().ok_or("Select a mesh")?.id;
        let world = self.scene.world_matrix(item)?;
        let mirror = crate::symmetry_sides::WorldMirror::new(self.active_symmetry(), world);
        live.params
            .bend_box
            .started_at(p, mirror.map(|m| m.point(p)))
    }

    /// `Command::FitDeformBox`: the open tool's box goes back round what it
    /// edits, as it was when the tool started.
    pub(crate) fn refit_deform_box(&mut self) -> Result<()> {
        let live = self
            .session
            .live
            .as_ref()
            .filter(|l| l.tool == Tool::BendBox)
            .ok_or("Activate DForm first")?;
        let mut p = live.params.clone();
        p.bend_box.area = self.fit_deform_box(live.tool, &live.base)?;
        self.dispatch(crate::Command::Preview(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_end_moves_and_the_other_stays() {
        let b = DeformBox {
            size: DVec3::new(1., 4., 1.),
            ..Default::default()
        };
        let up = b.with_end_moved(true, 1.);
        assert_eq!((up.end(false), up.end(true)), (b.end(false), DVec3::Y * 3.));
        let bottom = b.with_end_moved(false, 1.);
        assert_eq!(
            (bottom.end(false), bottom.end(true)),
            (DVec3::Y * -1., b.end(true))
        );
        // Past the other end it stops instead of turning over.
        let shut = b.with_end_moved(true, -9.);
        assert!(shut.length() > 0. && shut.length() < 1e-3);
        shut.validate().unwrap();
    }

    #[test]
    fn a_turned_box_knows_its_directions() {
        let b = DeformBox {
            rotation: DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2),
            ..Default::default()
        };
        assert!((b.along() + DVec3::X).length() < 1e-12);
        assert!((b.direction(0.) - DVec3::Y).length() < 1e-12);
        assert!(b.direction(37.).dot(b.along()).abs() < 1e-12);
    }

    /// The corners of a box of `size` turned by `turn`, with some points
    /// along it.
    fn bar(size: DVec3, turn: DQuat) -> Vec<DVec3> {
        let mut points = Vec::new();
        for i in 0..=10 {
            for (x, z) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                points.push(turn * (DVec3::new(x, i as f64 / 10. - 0.5, z) * size));
            }
        }
        points
    }

    #[test]
    fn a_slanted_bar_gets_a_tilted_box_and_others_a_straight_one() {
        let straight = |points: &[DVec3]| DeformBox::round(points, DQuat::IDENTITY).unwrap();
        let size = DVec3::new(0.4, 2.4, 0.4);
        for degrees in [20_f64, 40., 60., -35.] {
            let turn = DQuat::from_rotation_z(degrees.to_radians());
            let points = bar(size, turn);
            let b = straight(&points).tilted_round(&points).expect("tilted");
            assert!((b.length() - 2.4).abs() < 1e-6, "{degrees}: {b:?}");
            assert!((b.along().dot(turn * DVec3::Y).abs() - 1.).abs() < 1e-9);
            assert!(points.iter().all(|&p| b.contains(p)));
        }
        // Upright, or too stout to have a long way: straight.
        let upright = bar(size, DQuat::IDENTITY);
        assert_eq!(straight(&upright).tilted_round(&upright), None);
        let stout = bar(DVec3::new(1., 1.3, 1.), DQuat::from_rotation_z(0.7));
        assert_eq!(straight(&stout).tilted_round(&stout), None);
    }

    #[test]
    fn a_cube_runs_up_y_and_a_plank_along_itself() {
        assert_eq!(longest_axis(DVec3::ONE), 1);
        assert_eq!(longest_axis(DVec3::new(3., 1., 2.)), 0);
        assert_eq!(longest_axis(DVec3::new(1., 0., 2.)), 2);
        assert_eq!(longest_axis(DVec3::new(1.9, 1.83, 0.3)), 1, "arms out");
    }
}
