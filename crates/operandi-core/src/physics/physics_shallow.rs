//! The Shallow Water kind of World item (physics_world_kinds.rs): its
//! settings and the box a new item starts with. The solver itself is
//! `operandi-physics` shallow_solver.rs; the item's box is its domain.
use glam::DVec3;
use serde_json::Value;

use crate::physics::physics_world_kinds::WorldField;

/// How wide and deep a new Shallow Water item's box is (metres); its
/// height leaves room for waves over the fill.
const START_SIZE: [f64; 3] = [2.0, 0.5, 2.0];

/// A new item's settings: the solver's own defaults.
pub(crate) fn defaults() -> Value {
    serde_json::to_value(operandi_physics::ShallowSettings::default())
        .expect("plain settings serialize")
}

/// A new item's mesh: a box standing on the ground plane, so the domain
/// can be moved and scaled like any mesh.
pub(crate) fn start_mesh() -> crate::Mesh {
    let [x, y, z] = START_SIZE;
    let (centre, size) = (DVec3::new(0.0, y / 2.0, 0.0), DVec3::new(x, y, z));
    crate::primitives::primitive::cube_geometry(centre, size).expect("a box of positive size")
}

const DOMAIN: &str = "Water";
const FLOW: &str = "Inflow And Outflow";
const BODIES: &str = "Bodies";
const LOOK: &str = "Foam";
const NUMBER_MAX: f64 = 1.0e6;

/// The Shallow Water panel's rows (physics_world_kinds.rs `fields`).
pub(crate) static FIELDS: &[WorldField] = &[
    WorldField::number(
        "cellSize",
        "Cell Size",
        "The side of one water cell: smaller shows finer waves and costs more",
        (DOMAIN, " m"),
        (0.005, [0.001, 10.0]),
    ),
    WorldField::number(
        "fillHeight",
        "Fill Height",
        "How high the water starts above the bottom of the box, where the ground is lower; 0 starts dry",
        (DOMAIN, " m"),
        (0.01, [0.0, NUMBER_MAX]),
    ),
    WorldField::other(
        "ground",
        "Ground",
        "The colliders the water runs over; none listed: every collider",
        DOMAIN,
        &[],
    ),
    WorldField::number(
        "roughness",
        "Roughness",
        "Manning's roughness of the ground: about 0.01 for glass, 0.03 for earth, 0.05 for grass",
        (DOMAIN, ""),
        (0.001, [0.0, 1.0]),
    ),
    WorldField::other(
        "links",
        "Sources",
        "Items the water pours from (or drains into, with a negative rate), following them as they move",
        FLOW,
        &[],
    ),
    WorldField::number(
        "sourceRate",
        "Source Rate",
        "Litres a second each source pours in; negative drains",
        (FLOW, " L/s"),
        (0.1, [-NUMBER_MAX, NUMBER_MAX]),
    ),
    WorldField::number(
        "sourceRadius",
        "Source Radius",
        "The radius of the disc each source pours over",
        (FLOW, " m"),
        (0.01, [0.0, NUMBER_MAX]),
    ),
    WorldField::number(
        "rain",
        "Rain",
        "Rain over the whole box",
        (FLOW, " mm/h"),
        (1.0, [0.0, NUMBER_MAX]),
    ),
    WorldField::number(
        "soak",
        "Soak Away",
        "How fast water soaks into wet ground",
        (FLOW, " mm/h"),
        (1.0, [0.0, NUMBER_MAX]),
    ),
    WorldField::other(
        "openSides",
        "Open Sides",
        "Sides of the box the water flows out of; closed sides are walls",
        FLOW,
        &[
            ("minX", "Open -X Side"),
            ("maxX", "Open +X Side"),
            ("minZ", "Open -Z Side"),
            ("maxZ", "Open +Z Side"),
        ],
    ),
    WorldField::other(
        "displace",
        "Bodies Push Water",
        "Bodies in the water push it aside and make waves as they move",
        BODIES,
        &[],
    ),
    WorldField::other(
        "pushBodies",
        "Water Moves Bodies",
        "The water lifts dynamic bodies and carries them with its flow",
        BODIES,
        &[],
    ),
    WorldField::number(
        "density",
        "Water Density",
        "How heavy the water is: what floats and what sinks",
        (BODIES, " kg/m³"),
        (10.0, [1.0, NUMBER_MAX]),
    ),
    WorldField::number(
        "drag",
        "Drag",
        "How fast water and a body in it take on each other's speed, per second",
        (BODIES, " /s"),
        (0.1, [0.0, NUMBER_MAX]),
    ),
    WorldField::number(
        "foamHalfLife",
        "Foam Half Life",
        "Seconds foam takes to fade to half",
        (LOOK, " s"),
        (0.1, [0.0, NUMBER_MAX]),
    ),
];
