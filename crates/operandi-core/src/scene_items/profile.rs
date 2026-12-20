//! The shared profile library (BEHAVIOR-PROFILES PR-01..PR-14, PR-40..PR-43;
//! the Profile layer of loop-slice-2026-11-15, BEHAVIOR-DRAG-LAYER.md
//! section 3, LS-40..LS-44).
//!
//! A 1D profile is a small flat graph: a polyline whose first coordinate
//! runs "along" the operation and whose second is "how far out/in" there
//! (PR-02). Every tool that takes a profile reads this one library (PR-10):
//! Loop Slice lays it across a ring, Polygon Bevel up its wall, Edge Bevel
//! across its strip. Bevel and Loop Slice each had their own list before;
//! both lists live here now with their exact numbers (PR-43).
//!
//! Two families of built-in shapes (the starter set Jason OK'd on
//! 2026-11-29, PR-41/PR-Q04; the 2D shapes wait for the tools that read
//! them, Slice 2):
//! - **Basic**: corner shapes from (0, 0) to (1, 1).
//! - **Grooves**: cross-sections across a unit width, starting and ending
//!   on the surface (depth 0), depth positive into it.
//!
//! The shapes are Operandi's own (PR-40, LS-44): drawn here from plain
//! numbers, never taken from another application's content. User profiles
//! (Save Profile Preset, PR-50..PR-54) are [`CustomProfile`]s, read from
//! `.opprofile` files by `profile_preset`.
use glam::DVec2;
use std::sync::Arc;

/// Where a built-in shape is listed (PR-41).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProfileGroup {
    /// Corner shapes from (0, 0) to (1, 1).
    Basic,
    /// Cross-sections that start and end on the surface.
    Grooves,
}

impl ProfileGroup {
    pub fn label(self) -> &'static str {
        match self {
            Self::Basic => "Basic",
            Self::Grooves => "Grooves",
        }
    }
}

/// One of Operandi's built-in profile shapes. The order is the list order;
/// don't sort it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ProfileShape {
    /// A straight line (Bevel's former "Original Linear", PR-43).
    Linear,
    /// A convex quarter circle.
    Round,
    /// An S-curve (Bevel's former "Original Smooth", PR-43).
    Smooth,
    /// A concave quarter circle.
    Cove,
    /// A chamfer up to a ledge, then the last step.
    ChamferStep,
    /// One square step.
    Step,
    /// A chamfer with a half-round bead in the middle.
    Bead,
    /// A cove running into a round: an S made of two arcs.
    Ogee,
    /// A flattened round with a small step at the top.
    Thumbnail,
    /// Two quarter rounds, one above the other.
    DoubleRound,
    /// A chamfer with a small V notch in it.
    SharpNotch,
    /// A half-round groove across the middle third and a bit.
    RoundGroove,
    /// A V with straight sides.
    VGroove,
    /// A flat-bottomed slot with straight walls.
    SquareSlot,
    /// A narrow neck opening into a wider undercut.
    TSlot,
    /// A one-sided notch: a slope down, then a straight wall back up. Not
    /// symmetric, so Reverse Direction visibly flips it.
    SawNotch,
}

/// `n` + 1 points round the arc about `(cx, cy)` of radius `r`, from
/// `a0` to `a1` degrees.
fn arc(cx: f64, cy: f64, r: f64, a0: f64, a1: f64, n: u32) -> Vec<DVec2> {
    (0..=n)
        .map(|k| {
            let a = (a0 + (a1 - a0) * k as f64 / n as f64).to_radians();
            DVec2::new(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// `points` without a point that repeats the one before it.
fn dedup(points: Vec<DVec2>) -> Vec<DVec2> {
    let mut out: Vec<DVec2> = Vec::with_capacity(points.len());
    for p in points {
        if out
            .last()
            .is_none_or(|q| (*q - p).abs().element_sum() > 1e-9)
        {
            out.push(p);
        }
    }
    out
}

/// The Smooth shape's three cubic spans (the numbers Bevel's "Original
/// Smooth" always used): anchors, then each span's two controls.
pub(crate) const SMOOTH_ANCHORS: [DVec2; 4] = [
    DVec2::ZERO,
    DVec2::new(0.2, 0.1),
    DVec2::new(0.7, 0.9),
    DVec2::ONE,
];
pub(crate) const SMOOTH_CONTROLS: [[DVec2; 2]; 3] = [
    [
        DVec2::new(0.0973781, -0.000442005),
        DVec2::new(0.114173, 0.0219583),
    ],
    [
        DVec2::new(0.285827, 0.178042),
        DVec2::new(0.583263, 0.808089),
    ],
    [DVec2::new(0.816737, 0.991911), DVec2::new(0.86279, 1.01393)],
];

/// Point `t` of the Smooth shape's span `span`.
pub(crate) fn smooth_at(span: usize, t: f64) -> DVec2 {
    let q = 1. - t;
    SMOOTH_ANCHORS[span] * (q * q * q)
        + SMOOTH_CONTROLS[span][0] * (3. * q * q * t)
        + SMOOTH_CONTROLS[span][1] * (3. * q * t * t)
        + SMOOTH_ANCHORS[span + 1] * (t * t * t)
}

impl ProfileShape {
    /// Every shape, in list order.
    pub const ALL: [ProfileShape; 16] = [
        Self::Linear,
        Self::Round,
        Self::Smooth,
        Self::Cove,
        Self::ChamferStep,
        Self::Step,
        Self::Bead,
        Self::Ogee,
        Self::Thumbnail,
        Self::DoubleRound,
        Self::SharpNotch,
        Self::RoundGroove,
        Self::VGroove,
        Self::SquareSlot,
        Self::TSlot,
        Self::SawNotch,
    ];

    /// The name shown in lists.
    pub fn label(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::Round => "Round",
            Self::Smooth => "Smooth",
            Self::Cove => "Cove",
            Self::ChamferStep => "Chamfer Step",
            Self::Step => "Step",
            Self::Bead => "Bead",
            Self::Ogee => "Ogee",
            Self::Thumbnail => "Thumbnail",
            Self::DoubleRound => "Double Round",
            Self::SharpNotch => "Sharp Notch",
            Self::RoundGroove => "Round Groove",
            Self::VGroove => "V Groove",
            Self::SquareSlot => "Square Slot",
            Self::TSlot => "T Slot",
            Self::SawNotch => "Saw Notch",
        }
    }

    /// A stable lowercase name for scripts and saved settings.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Round => "round",
            Self::Smooth => "smooth",
            Self::Cove => "cove",
            Self::ChamferStep => "chamfer-step",
            Self::Step => "step",
            Self::Bead => "bead",
            Self::Ogee => "ogee",
            Self::Thumbnail => "thumbnail",
            Self::DoubleRound => "double-round",
            Self::SharpNotch => "sharp-notch",
            Self::RoundGroove => "round-groove",
            Self::VGroove => "v-groove",
            Self::SquareSlot => "square-slot",
            Self::TSlot => "t-slot",
            Self::SawNotch => "saw-notch",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.slug() == slug)
    }

    pub fn group(self) -> ProfileGroup {
        match self {
            Self::RoundGroove | Self::VGroove | Self::SquareSlot | Self::TSlot | Self::SawNotch => {
                ProfileGroup::Grooves
            }
            _ => ProfileGroup::Basic,
        }
    }

    /// Bevel's two original shapes keep their measured sampling (PR-43,
    /// BV-Q02).
    pub fn is_original_bevel_shape(self) -> bool {
        matches!(self, Self::Linear | Self::Smooth)
    }

    /// The shape's points in order: (along, out). Basic shapes run from
    /// (0, 0) to (1, 1); grooves run across x in 0..1 with their depth,
    /// starting and ending at depth 0.
    pub fn points(self) -> Vec<DVec2> {
        let p = DVec2::new;
        match self {
            Self::Linear => vec![p(0., 0.), p(1., 1.)],
            Self::Round => arc(1., 0., 1., 180., 90., 8),
            Self::Smooth => {
                let mut out = vec![SMOOTH_ANCHORS[0]];
                for span in 0..3 {
                    out.extend((1..=6).map(|k| smooth_at(span, k as f64 / 6.)));
                }
                out
            }
            Self::Cove => arc(0., 1., 1., -90., 0., 8),
            Self::ChamferStep => vec![p(0., 0.), p(0.5, 0.5), p(0.5, 0.75), p(1., 0.75), p(1., 1.)],
            Self::Step => vec![p(0., 0.), p(0.5, 0.), p(0.5, 1.), p(1., 1.)],
            Self::Bead => {
                let mut out = vec![p(0., 0.)];
                out.extend(arc(0.5, 0.5, 0.08_f64.sqrt(), 225., 45., 8));
                out.push(p(1., 1.));
                dedup(out)
            }
            Self::Ogee => {
                let mut out = arc(0., 0.5, 0.5, -90., 0., 6);
                out.extend(arc(1., 0.5, 0.5, 180., 90., 6));
                dedup(out)
            }
            Self::Thumbnail => {
                let mut out = arc(0.75, 0., 1., 180., 90., 6);
                // An ellipse: 0.75 along, 0.7 out.
                for q in &mut out {
                    q.x = 0.75 + (q.x - 0.75) * 0.75;
                    q.y *= 0.7;
                }
                out.extend([p(0.75, 1.), p(1., 1.)]);
                dedup(out)
            }
            Self::DoubleRound => {
                let mut out = arc(0.5, 0., 0.5, 180., 90., 6);
                out.extend(arc(1., 0.5, 0.5, 180., 90., 6));
                dedup(out)
            }
            Self::SharpNotch => vec![p(0., 0.), p(0.4, 0.4), p(0.5, 0.3), p(0.6, 0.6), p(1., 1.)],
            Self::RoundGroove => {
                // Seven points round a half circle of radius 0.3.
                (0..=6)
                    .map(|k| {
                        let a = std::f64::consts::PI * k as f64 / 6.;
                        p(0.5 - 0.3 * a.cos(), 0.3 * a.sin())
                    })
                    .collect()
            }
            Self::VGroove => vec![p(0.3, 0.), p(0.5, 0.25), p(0.7, 0.)],
            Self::SquareSlot => vec![p(0.35, 0.), p(0.35, 0.3), p(0.65, 0.3), p(0.65, 0.)],
            Self::TSlot => vec![
                p(0.4, 0.),
                p(0.4, 0.15),
                p(0.2, 0.15),
                p(0.2, 0.4),
                p(0.8, 0.4),
                p(0.8, 0.15),
                p(0.6, 0.15),
                p(0.6, 0.),
            ],
            Self::SawNotch => vec![p(0.3, 0.), p(0.7, 0.3), p(0.7, 0.)],
        }
    }

    /// The deepest point's depth (units of the width).
    pub fn depth(self) -> f64 {
        deepest(&self.points())
    }
}

fn deepest(points: &[DVec2]) -> f64 {
    points.iter().fold(0., |m, q| m.max(q.y.abs()))
}

/// The plane a profile was drawn on (PR-04, PR-52): the axis it faces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProfileAxis {
    X,
    Y,
    #[default]
    Z,
}

impl ProfileAxis {
    pub const ALL: [ProfileAxis; 3] = [Self::X, Self::Y, Self::Z];

    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
        }
    }

    /// The axis index (0, 1, 2).
    pub fn index(self) -> usize {
        self as usize
    }
}

/// 1D (read as a graph) or 2D (read as a shape), PR-02. Only 1D is used by
/// tools so far; 2D profiles can be saved and wait for Slice 2's tools.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ProfileDimension {
    #[default]
    #[serde(rename = "1d")]
    OneD,
    #[serde(rename = "2d")]
    TwoD,
}

impl ProfileDimension {
    pub fn label(self) -> &'static str {
        match self {
            Self::OneD => "1D",
            Self::TwoD => "2D",
        }
    }
}

/// A user profile (PR-04, PR-54): saved from a drawn curve, read back from
/// its `.opprofile` file.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomProfile {
    /// The file name without its extension: how tools and scripts name it.
    pub name: String,
    /// The name shown in lists (the file name when empty).
    #[serde(default)]
    pub label: String,
    /// A short help line (shown as the entry's tooltip).
    #[serde(default)]
    pub caption: String,
    pub dimension: ProfileDimension,
    pub axis: ProfileAxis,
    pub closed: bool,
    /// Normalised points (PR-05): a 1D profile runs 0..1 along its first
    /// coordinate, its second in the same units; a 2D profile fits a unit
    /// box about its centre.
    pub points: Vec<DVec2>,
    /// The drawn size before normalising, in metres (PR-Q03: kept so a
    /// later Size 0 can mean "real size").
    pub size: DVec2,
    /// The curve it was saved from, as drawn (PR-54: kept so it can open
    /// again as an editable curve).
    #[serde(default)]
    pub source: Option<ProfileSource>,
}

/// A saved profile's original curve (PR-54).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileSource {
    pub curve: crate::CurveKind,
    pub closed: bool,
    pub points: Vec<glam::DVec3>,
}

impl CustomProfile {
    pub fn shown_name(&self) -> &str {
        if self.label.trim().is_empty() {
            &self.name
        } else {
            &self.label
        }
    }
}

/// A profile a tool can use: a built-in shape or a user profile (PR-10).
/// Tools keep a copy of a user profile's points (PR-14), so a scene still
/// rebuilds if its file is gone.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(from = "SavedProfile", into = "SavedProfile")]
pub enum Profile {
    Shape(ProfileShape),
    Custom(Arc<CustomProfile>),
}

impl From<ProfileShape> for Profile {
    fn from(shape: ProfileShape) -> Self {
        Self::Shape(shape)
    }
}

impl Profile {
    /// The name shown in lists.
    pub fn label(&self) -> &str {
        match self {
            Self::Shape(s) => s.label(),
            Self::Custom(c) => c.shown_name(),
        }
    }

    /// How scripts name it: a built-in's slug, or `user:<file name>`.
    pub fn key(&self) -> String {
        match self {
            Self::Shape(s) => s.slug().to_owned(),
            Self::Custom(c) => format!("user:{}", c.name),
        }
    }

    pub fn shape(&self) -> Option<ProfileShape> {
        match self {
            Self::Shape(s) => Some(*s),
            Self::Custom(_) => None,
        }
    }

    pub fn points(&self) -> Vec<DVec2> {
        match self {
            Self::Shape(s) => s.points(),
            Self::Custom(c) => c.points.clone(),
        }
    }

    /// The deepest point's depth (units of the width).
    pub fn depth(&self) -> f64 {
        match self {
            Self::Shape(s) => s.depth(),
            Self::Custom(c) => deepest(&c.points),
        }
    }
}

/// `points` resampled to `count` points (at least 2) evenly spaced along
/// the polyline, the first and last kept (Segments other than 1 with a
/// profile; provisional, PR-Q06).
pub fn resample(points: &[DVec2], count: usize) -> Vec<DVec2> {
    let count = count.max(2);
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    let lengths: Vec<f64> = points.windows(2).map(|w| w[0].distance(w[1])).collect();
    let total: f64 = lengths.iter().sum();
    if total <= 0. {
        return (0..count)
            .map(|k| first.lerp(last, k as f64 / (count - 1) as f64))
            .collect();
    }
    let mut out = Vec::with_capacity(count);
    let (mut span, mut before) = (0, 0.);
    for k in 0..count {
        let at = total * k as f64 / (count - 1) as f64;
        while span + 1 < lengths.len() && before + lengths[span] < at {
            before += lengths[span];
            span += 1;
        }
        let t = if lengths[span] > 0. {
            ((at - before) / lengths[span]).clamp(0., 1.)
        } else {
            0.
        };
        out.push(points[span].lerp(points[span + 1], t));
    }
    *out.last_mut().unwrap() = last;
    out
}

/// A [`Profile`] as saved tool memory writes it (the user profile's
/// points, not the shared handle).
#[derive(serde::Serialize, serde::Deserialize)]
enum SavedProfile {
    Shape(ProfileShape),
    Custom(CustomProfile),
}
impl From<SavedProfile> for Profile {
    fn from(saved: SavedProfile) -> Self {
        match saved {
            SavedProfile::Shape(shape) => Profile::Shape(shape),
            SavedProfile::Custom(custom) => Profile::Custom(Arc::new(custom)),
        }
    }
}
impl From<Profile> for SavedProfile {
    fn from(profile: Profile) -> Self {
        match profile {
            Profile::Shape(shape) => SavedProfile::Shape(shape),
            Profile::Custom(custom) => SavedProfile::Custom((*custom).clone()),
        }
    }
}

/// The profile part of a tool's options: the picked shape and the switches
/// that only mean something with one (PR-12; LS-42, LS-43).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ProfilePick {
    /// `None` = no profile (the tool's plain behaviour).
    pub shape: Option<Profile>,
    /// Read the shape from the other end (x becomes 1 - x).
    pub reverse_direction: bool,
    /// Flip in and out: a groove becomes a ridge.
    pub reverse_inset: bool,
    /// The depth follows the shape's own width-to-depth ratio, scaled to
    /// the width it is laid across; off, the tool's Inset sets the depth.
    pub keep_aspect: bool,
}

impl Default for ProfilePick {
    fn default() -> Self {
        Self {
            shape: None,
            reverse_direction: false,
            reverse_inset: false,
            // Keep Aspect starts on (LS-42, STARTING-VALUES 1A).
            keep_aspect: true,
        }
    }
}

/// One profile point laid across a width: `x` across (0..1) and the push
/// into the surface in metres (negative = out).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProfilePoint {
    pub x: f64,
    pub depth: f64,
}

impl ProfilePick {
    /// Whether a shape is picked (the Reverse and Keep Aspect switches are
    /// greyed without one; Inset is greyed while Keep Aspect sets it).
    pub fn active(&self) -> bool {
        self.shape.is_some()
    }

    /// Whether the tool's own Inset sets the depth: with no profile, or
    /// with one and Keep Aspect off.
    pub fn uses_inset(&self) -> bool {
        !(self.active() && self.keep_aspect)
    }

    /// The picked shape laid across `width` metres, in order along x from
    /// the start side (reversed with Reverse Direction). `inset` is the
    /// tool's Inset, the deepest point's depth when Keep Aspect is off.
    /// `None` with no shape picked.
    pub fn lay(&self, width: f64, inset: f64) -> Option<Vec<ProfilePoint>> {
        let shape = self.shape.as_ref()?;
        let mut points = shape.points();
        if self.reverse_direction {
            points.reverse();
            for q in &mut points {
                q.x = 1. - q.x;
            }
        }
        let scale = if self.keep_aspect {
            width
        } else {
            let deepest = shape.depth();
            if deepest > 0. { inset / deepest } else { 0. }
        };
        let sign = if self.reverse_inset { -1. } else { 1. };
        Some(
            points
                .into_iter()
                .map(|q| ProfilePoint {
                    x: q.x,
                    depth: q.y * scale * sign,
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grooves_start_and_end_on_the_surface_inside_the_width() {
        for s in ProfileShape::ALL {
            assert_eq!(ProfileShape::from_slug(s.slug()), Some(s));
            if s.group() != ProfileGroup::Grooves {
                continue;
            }
            let pts = s.points();
            assert!(pts.len() >= 3, "{s:?}");
            assert!(pts[0].y.abs() < 1e-12 && pts.last().unwrap().y.abs() < 1e-12);
            assert!(pts.iter().all(|q| q.x > 0. && q.x < 1. && q.y >= -1e-12));
        }
    }

    #[test]
    fn basic_shapes_run_corner_to_corner_without_repeats() {
        for s in ProfileShape::ALL {
            if s.group() != ProfileGroup::Basic {
                continue;
            }
            let pts = s.points();
            assert!(pts.len() >= 2, "{s:?}");
            assert!(pts[0].length() < 1e-9, "{s:?} starts at {}", pts[0]);
            assert!(
                (*pts.last().unwrap() - DVec2::ONE).length() < 1e-9,
                "{s:?} ends at {}",
                pts.last().unwrap()
            );
            assert!(pts.windows(2).all(|w| w[0].distance(w[1]) > 1e-9), "{s:?}");
            // Inside the unit box, give or take Smooth's overshoot.
            assert!(
                pts.iter()
                    .all(|q| q.x > -0.02 && q.x < 1.02 && q.y > -0.02 && q.y < 1.02),
                "{s:?}"
            );
        }
    }

    #[test]
    fn the_library_holds_both_old_lists() {
        // PR-43: Bevel's two and Loop Slice's five, plus the new ones.
        let slugs: Vec<_> = ProfileShape::ALL.iter().map(|s| s.slug()).collect();
        for old in [
            "linear",
            "smooth",
            "round-groove",
            "v-groove",
            "square-slot",
            "t-slot",
            "saw-notch",
        ] {
            assert!(slugs.contains(&old), "{old}");
        }
        assert_eq!(ProfileShape::ALL.len(), 16);
    }

    #[test]
    fn resample_keeps_the_ends_and_spaces_points_evenly() {
        let step = ProfileShape::Step.points();
        let r = resample(&step, 5);
        assert_eq!(r.len(), 5);
        assert_eq!(r[0], DVec2::ZERO);
        assert_eq!(r[4], DVec2::ONE);
        // Total length 2: one point every 0.5, so the corners are hit.
        assert!((r[1] - DVec2::new(0.5, 0.)).length() < 1e-12);
        assert!((r[3] - DVec2::new(0.5, 1.)).length() < 1e-12);
    }

    #[test]
    fn lay_scales_reverses_and_flips() {
        let mut p = ProfilePick {
            shape: Some(ProfileShape::SawNotch.into()),
            ..Default::default()
        };
        let laid = p.lay(2., 0.).unwrap();
        assert_eq!(laid.len(), 3);
        assert!((laid[1].x - 0.7).abs() < 1e-12 && (laid[1].depth - 0.6).abs() < 1e-12);
        p.reverse_direction = true;
        let laid = p.lay(2., 0.).unwrap();
        assert!((laid[0].x - 0.3).abs() < 1e-12 && (laid[1].x - 0.3).abs() < 1e-12);
        p.reverse_inset = true;
        assert!(p.lay(2., 0.).unwrap()[1].depth < 0.);
        // Keep Aspect off: Inset is the deepest point's depth.
        p.keep_aspect = false;
        p.reverse_inset = false;
        assert!((p.lay(2., 0.1).unwrap()[1].depth - 0.1).abs() < 1e-12);
        assert!(ProfilePick::default().lay(1., 0.).is_none());
    }
}
