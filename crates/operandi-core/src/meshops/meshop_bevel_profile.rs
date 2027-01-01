//! Polygon Bevel's Profile Curve: a curve of another mesh item gives the
//! step's rings (LMO-138 to 146). The curve is read live, so editing it
//! bevels again.
use super::meshop_polygon_bevel::BevelOp;
use super::meshop_types::{Field, FieldKind, OpContext, OpNote};
use crate::curve_tools::curve_convert::span_cubics;
use crate::profile::{CustomProfile, ProfileAxis, ProfileDimension};
use crate::{BevelOptions, Mesh, PolygonRepresentation, Profile, Result, Scene};
use glam::{DMat4, DVec2, DVec3};
use std::sync::Arc;

pub(crate) const POLYGON_BEVEL: &str = "poly.bevel.item";
/// The setting that names the curve's item.
pub(crate) const PROFILE_CURVE: &str = "profileCurve";
/// The settings that only do something with a curve.
const WITH_CURVE: [&str; 7] = [
    "aspect",
    "reversex",
    "reversey",
    "start",
    "end",
    "slide",
    "resmultiplier",
];
/// Rings in each span at Segments 1, for each step of Profile Detail
/// (LMO-138).
const RINGS_PER_DETAIL: usize = 2;
/// Profile Detail's start value.
pub(crate) const DETAIL: u32 = 2;
const MOST_DETAIL: u32 = 64;
/// A curve this much lower than it is wide has no height to size it by.
const FLAT: f64 = 1e-9;

/// Whether a scene has a Polygon Bevel step with a Profile Curve or one of
/// its settings.
pub(crate) fn has_profile_curves(scene: &Scene) -> bool {
    (scene.items.iter())
        .filter_map(|item| item.mesh_stack.as_ref())
        .flat_map(|stack| &stack.ops)
        .filter(|op| op.kind.type_id() == POLYGON_BEVEL)
        .any(|op| {
            let values = op.kind.values();
            let has = |key: &str| values.get(key).is_some();
            has(PROFILE_CURVE) || WITH_CURVE.iter().any(|key| has(key))
        })
}

/// The rows, in order.
pub(super) fn fields() -> Vec<Field> {
    let detail = FieldKind::Count {
        min: 1,
        max: MOST_DETAIL,
    };
    vec![
        Field::new(PROFILE_CURVE, "Profile Curve", FieldKind::Item),
        Field::new("aspect", "Keep Aspect", FieldKind::Check),
        Field::new("reversex", "Reverse Direction", FieldKind::Check),
        Field::new("reversey", "Reverse Inset", FieldKind::Check),
        Field::new("start", "Profile Start", FieldKind::Percent),
        Field::new("end", "Profile End", FieldKind::Percent),
        Field::new("slide", "Profile Slide", FieldKind::Percent),
        Field::new("resmultiplier", "Profile Detail", detail),
    ]
}

/// UIC-117: why one of these rows has no effect with these values.
pub(super) fn unavailable(key: &str, values: &serde_json::Value) -> Option<&'static str> {
    let on = |key: &str| values.get(key).and_then(|v| v.as_u64()).unwrap_or(0);
    let curve = on(PROFILE_CURVE) != 0;
    match key {
        _ if !curve => WITH_CURVE
            .contains(&key)
            .then_some("Choose a Profile Curve first"),
        "resmultiplier" if on("segments") > 1 => Some("Only at Segments 1"),
        "inset" if values.get("aspect").is_none_or(|a| a == true) => {
            Some("Keep Aspect sets the inset from Shift")
        }
        _ => None,
    }
}

/// How the step bevels.
pub(super) struct Laid {
    pub(super) inset: f64,
    pub(super) options: BevelOptions,
    pub(super) profile: Option<Profile>,
}

/// The step's inset and rings, by its Profile Curve when it has one. A
/// curve that can't be used leaves the plain bevel, with a note on the
/// step's row (LMO-146).
pub(super) fn laid(op: &BevelOp, mut options: BevelOptions, ctx: &OpContext) -> Result<Laid> {
    let plain = |options| Laid {
        inset: op.inset,
        options,
        profile: None,
    };
    if op.profile_curve == 0 {
        return Ok(plain(options));
    }
    let shape = match curve(op.profile_curve, ctx).and_then(Shape::new) {
        Ok(shape) => shape,
        Err(why) => {
            ctx.note(OpNote {
                item: op.profile_curve,
                text: format!("Profile Curve: {why}"),
                problem: true,
            });
            return Ok(plain(options));
        }
    };
    let points = shape.rings(op)?;
    let inset = if op.aspect {
        op.shift * shape.width() / shape.height()
    } else {
        op.inset
    };
    // The points are the rings, already sized.
    options.segments = 1;
    options.keep_aspect = false;
    options.reverse_inset = op.reverse_inset;
    Ok(Laid {
        inset,
        options,
        profile: Some(Profile::Custom(Arc::new(CustomProfile {
            name: String::new(),
            label: String::new(),
            caption: String::new(),
            dimension: ProfileDimension::TwoD,
            axis: ProfileAxis::Z,
            closed: false,
            points,
            size: DVec2::new(shape.width(), shape.height()),
            source: None,
        }))),
    })
}

/// The spans of item `item`'s first curve, turned and scaled as the item is
/// (LMO-143).
fn curve(item: u64, ctx: &OpContext) -> Result<Vec<[DVec3; 4]>> {
    let link = ctx.links.iter().find(|l| l.item == item);
    let source = link.ok_or("the item is gone")?.source.as_ref();
    let source = source.map_err(Clone::clone)?;
    spans(&source.mesh, source.world).ok_or_else(|| format!("{} has no curve", source.name))
}

fn spans(mesh: &Mesh, world: DMat4) -> Option<Vec<[DVec3; 4]>> {
    let curves = mesh.attributes.representations.iter().zip(&mesh.faces);
    let (points, closed, kind) = curves.into_iter().find_map(|(kind, face)| match kind {
        PolygonRepresentation::Polyline { closed, curve } => {
            let at = |v: &u32| mesh.vertices[*v as usize];
            let points: Vec<DVec3> = face.vertices.iter().map(at).collect();
            Some((points, *closed, *curve))
        }
        _ => None,
    })?;
    let mut spans = if kind.is_line() {
        let round = closed.then(|| points[0]);
        let ends = points.iter().skip(1).copied().chain(round);
        let straight = |(&a, b): (&DVec3, DVec3)| [a, a.lerp(b, 1. / 3.), a.lerp(b, 2. / 3.), b];
        points.iter().zip(ends).map(straight).collect()
    } else {
        span_cubics(&points, kind, closed)
    };
    for point in spans.iter_mut().flatten() {
        *point = world.transform_vector3(*point);
    }
    Some(spans)
}

/// A curve as a bevel profile: X is the inset, Y the height, and Z doesn't
/// count.
struct Shape {
    spans: Vec<[DVec2; 4]>,
    /// The box round the spans' handles, not round the drawn curve
    /// (LMO-140).
    low: DVec2,
    high: DVec2,
}

impl Shape {
    fn new(spans: Vec<[DVec3; 4]>) -> Result<Self> {
        let flat = |span: [DVec3; 4]| span.map(|p| p.truncate());
        let spans: Vec<[DVec2; 4]> = spans.into_iter().map(flat).collect();
        if spans.len() < 2 && !spans.iter().any(bent) {
            return Err("it needs more than two points".into());
        }
        let points = || spans.iter().flatten().copied();
        let low = points().fold(DVec2::INFINITY, DVec2::min);
        let high = points().fold(DVec2::NEG_INFINITY, DVec2::max);
        let size = high - low;
        if !size.is_finite() || size.y <= FLAT * size.x || size.y <= 0. {
            return Err("it has no height along Y".into());
        }
        Ok(Self { spans, low, high })
    }
    fn width(&self) -> f64 {
        self.high.x - self.low.x
    }
    fn height(&self) -> f64 {
        self.high.y - self.low.y
    }
    /// The curve at `u`, every span taking the same share of 0 to 1.
    fn at(&self, u: f64) -> DVec2 {
        let along = u * self.spans.len() as f64;
        let span = (along as usize).min(self.spans.len() - 1);
        let t = along - span as f64;
        let [a, b, c, d] = self.spans[span];
        let s = 1. - t;
        a * (s * s * s) + b * (3. * s * s * t) + c * (3. * s * t * t) + d * (t * t * t)
    }
    /// The rings from the old edge up, as a profile's points: x 1 is no
    /// inset, y 0 no height (LMO-138, 139, 141, 142).
    fn rings(&self, op: &BevelOp) -> Result<Vec<DVec2>> {
        let count = if op.segments > 1 {
            op.segments as usize
        } else {
            RINGS_PER_DETAIL * op.detail as usize * self.spans.len()
        };
        if count > crate::polygons::bevel::MAX_SEGMENTS as usize {
            return Err("The Profile Curve makes too many rings".into());
        }
        let place = |i: usize| {
            let u = op.start + (op.end - op.start) * i as f64 / (count - 1) as f64 + op.slide;
            // Past an end it goes on from the other.
            let u = if (0. ..=1.).contains(&u) {
                u
            } else {
                u.rem_euclid(1.)
            };
            let q = self.at(u) - self.low;
            let x = if self.width() > 0. {
                q.x / self.width()
            } else {
                1.
            };
            DVec2::new(x, q.y / self.height())
        };
        let mut rings: Vec<DVec2> = (0..count).map(place).collect();
        if op.reverse_direction {
            rings.reverse();
            for q in &mut rings {
                q.y = 1. - q.y;
            }
        }
        Ok(rings)
    }
}

/// Whether a span's handles leave the line between its ends.
fn bent([a, b, c, d]: &[DVec2; 4]) -> bool {
    let along = *d - *a;
    let off = |p: &DVec2| along.perp_dot(*p - *a).abs() > FLAT * along.length_squared();
    off(b) || off(c)
}
