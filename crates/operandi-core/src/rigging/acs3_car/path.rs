//! The Car's arc-length path frame, steering, rolling and body posing.
use std::hash::{Hash, Hasher};

use glam::{DMat3, DMat4, DQuat, DVec3};

use crate::animation::ChannelKey;
use crate::rig::{Piece, UserType};
use crate::rigging::acs3_links::{self as links, Channel};
use crate::time_tick::Tick;
use crate::{Mesh, Scene};

/// The path prefix makes the rig cache track the target mesh's shape.
pub(crate) const KIND: &str = "pathCar";
pub(crate) const BODY_PIVOT: &str = "carBodyPivot";

const OFFSET: &str = "Offset";
const STEERING: &str = "FrontWheelsPathOffset";
const BANK_ENABLE: &str = "EnableAutoBanking";
const BANK_STRENGTH: &str = "AutoBankingStrength";
const BANK_MAXIMUM: &str = "MaximumAutoBankingAngle";
/// The preset's bank graph compares Offset samples 1/24 s apart.
const BANK_SAMPLE_SECONDS: f64 = 1. / 24.;
const BANK_ANGLE_DIVISOR: f64 = 2.5;

pub(super) fn ensure_channels(scene: &mut Scene, panel: u64) {
    for channel in [
        links::percent(OFFSET, "Offset", 0.),
        Channel {
            name: STEERING,
            display: "Front Wheels Path Offset",
            ty: UserType::Distance,
            default: 0.,
            min: None,
            max: None,
        },
        links::percent(BANK_ENABLE, "Enable Auto Banking", 0.),
        Channel {
            name: BANK_STRENGTH,
            display: "Auto Banking Strength",
            ty: UserType::Float,
            default: 10.,
            min: Some(0.),
            max: None,
        },
        Channel {
            default: 10_f64.to_radians(),
            min: Some(0.),
            ..links::angle(BANK_MAXIMUM, "Maximum Auto Banking Angle")
        },
    ] {
        links::ensure_channel(scene, panel, channel);
    }
}

pub(super) fn install(scene: &mut Scene, tag: &str, mut piece: Piece) {
    piece.names.insert("acs3".into(), tag.into());
    scene.animation.rig.pieces.push(piece);
}

/// The panel contributes channel values only. Its world follows the path,
/// so declaring a transform dependency on it would create a false cycle.
pub(crate) fn transform_refs(piece: &Piece) -> impl Iterator<Item = u64> + '_ {
    piece
        .refs
        .iter()
        .filter_map(|(key, &id)| (!(piece.kind == KIND && key == "panel")).then_some(id))
}

#[derive(Default)]
pub(crate) struct Inputs {
    offset: f64,
    next_offset: f64,
    steering: f64,
    bank: f64,
    strength: f64,
    max_bank: f64,
}

impl Inputs {
    fn read(scene: &Scene, piece: &Piece) -> Self {
        let Some(&panel) = piece.refs.get("panel") else {
            return Self::default();
        };
        let read = |name| links::value(scene, panel, name).unwrap_or(0.);
        let offset = read(OFFSET).clamp(0., 1.);
        let bank = read(BANK_ENABLE);
        let next_offset = if piece.flag("bank") && !scene.animation.setup && bank != 0. {
            let next = scene.time.current + Tick::from_seconds(BANK_SAMPLE_SECONDS);
            scene
                .animation
                .channels
                .get(&ChannelKey {
                    item: panel,
                    channel: OFFSET.into(),
                })
                .filter(|channel| !channel.curve.is_empty())
                .map_or(offset, |channel| channel.curve.value_at(next).clamp(0., 1.))
        } else {
            offset
        };
        Self {
            offset,
            next_offset,
            steering: read(STEERING),
            bank,
            strength: read(BANK_STRENGTH),
            max_bank: read(BANK_MAXIMUM).max(0.),
        }
    }
}

/// The car pieces also read channels that do not affect the panel's matrix.
pub(crate) fn inputs(scene: &Scene, piece: &Piece, hash: &mut impl Hasher) {
    if piece.kind == KIND {
        scene.animation.setup.hash(hash);
        let c = Inputs::read(scene, piece);
        for value in [
            c.offset,
            c.next_offset,
            c.steering,
            c.bank,
            c.strength,
            c.max_bank,
        ] {
            value.to_bits().hash(hash);
        }
    }
}

pub(super) struct Path {
    points: Vec<DVec3>,
    spans: Vec<f64>,
    up: DVec3,
}

impl Path {
    pub(super) fn of(mesh: &Mesh, world: DMat4) -> Option<Self> {
        let samples = crate::rig_eval::path_samples(mesh, world)?;
        let mut points = vec![*samples.first()?];
        let mut spans = Vec::new();
        let mut length = 0.;
        for &point in &samples[1..] {
            let next = length + points.last()?.distance(point);
            if next > length {
                points.push(point);
                spans.push(next);
                length = next;
            }
        }
        (length.is_finite() && length > 0.).then_some(Self {
            points,
            spans,
            up: world.transform_vector3(DVec3::Y),
        })
    }

    fn length(&self) -> f64 {
        self.spans.last().copied().unwrap_or(0.)
    }

    /// Clamp open and closed curves to one lap. At an exact corner the
    /// incoming span supplies the tangent, as in the generic path constraint.
    fn sample(&self, distance: f64) -> (DVec3, DQuat) {
        let distance = distance.clamp(0., self.length());
        let i = self.spans.partition_point(|end| *end < distance);
        let before = i.checked_sub(1).map_or(0., |j| self.spans[j]);
        let (a, b) = (self.points[i], self.points[i + 1]);
        let z = (b - a).normalize();
        let x = self
            .up
            .cross(z)
            .try_normalize()
            .unwrap_or_else(|| z.any_orthonormal_vector());
        let rotation = DQuat::from_mat3(&DMat3::from_cols(x, z.cross(x), z));
        (
            a.lerp(b, (distance - before) / (self.spans[i] - before)),
            rotation,
        )
    }

    fn bank(&self, input: &Inputs, distance: f64, length: f64) -> DMat4 {
        let travel = (input.next_offset - input.offset) * self.length();
        if input.bank == 0. || travel == 0. {
            return DMat4::IDENTITY;
        }
        let (position, rotation) = self.sample(distance);
        let (ahead, _) = self.sample(distance + length / 2.);
        let ray = rotation.inverse() * (ahead - position);
        let angle = ray.x.atan2(ray.z);
        let roll = (-angle / BANK_ANGLE_DIVISOR * travel * input.strength * input.bank)
            .clamp(-input.max_bank, input.max_bank);
        let frame = DMat4::from_rotation_translation(rotation, position);
        frame * DMat4::from_rotation_z(roll) * frame.inverse()
    }
}

pub(crate) fn constrain(
    scene: &Scene,
    piece: &Piece,
    world: DMat4,
    look: &dyn Fn(u64) -> DMat4,
) -> DMat4 {
    if piece.kind == BODY_PIVOT {
        let [main, pivot] = piece.targets.as_slice() else {
            return world;
        };
        return body_pivots(piece, look(*main), look(*pivot));
    }
    let path = piece
        .targets
        .first()
        .filter(|_| !scene.animation.setup)
        .and_then(|&mesh| Path::of(scene.item(mesh)?.mesh.open(), look(mesh)));
    let input = Inputs::read(scene, piece);
    let Some(path) = path else {
        return if let Some(&base) = piece.refs.get("base") {
            look(base) * DMat4::from_translation(piece.vec3("rest."))
        } else {
            world
        };
    };
    let distance = input.offset * path.length();
    if piece.flag("bank") {
        return path.bank(&input, distance, piece.num("bodyLength")) * world;
    }
    let (position, orientation) = path.sample(distance);
    if !piece.flag("wheel") {
        return DMat4::from_rotation_translation(orientation, position);
    }
    let steering = if piece.flag("steer") {
        let ahead = (distance + piece.num("station")).min(path.length()) + input.steering;
        path.sample(ahead).1
    } else {
        orientation
    };
    // Distance / (2πr) turns, i.e. distance / r radians, independent
    // of playback direction or frame rate.
    let roll = distance / piece.num("radius");
    let roll = if roll.is_finite() { roll } else { 0. };
    DMat4::from_rotation_translation(
        steering * DQuat::from_rotation_x(roll),
        world.w_axis.truncate(),
    )
}

fn body_pivots(piece: &Piece, main: DMat4, pivot: DMat4) -> DMat4 {
    let (_, rotation, _) = (main.inverse() * pivot).to_scale_rotation_translation();
    let (pitch, _, rock) = rotation.to_euler(glam::EulerRot::XYZ);
    let width = piece.num("width");
    let around = |offset: DVec3, turn: DMat4| {
        DMat4::from_translation(offset) * turn * DMat4::from_translation(-offset)
    };
    main * around(
        DVec3::Z * piece.num("front"),
        DMat4::from_rotation_x(pitch.max(0.)),
    ) * around(
        -DVec3::Z * piece.num("rear"),
        DMat4::from_rotation_x(pitch.min(0.)),
    ) * around(-DVec3::X * width / 2., DMat4::from_rotation_z(rock.max(0.)))
        * around(DVec3::X * width / 2., DMat4::from_rotation_z(rock.min(0.)))
}
