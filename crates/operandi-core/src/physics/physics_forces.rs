//! Forces (physics stage 3, core side): the Dynamics Force item, a locator
//! whose place and turn are the force's frame. Axis-based forces
//! (directional, wind, vortex, turbulence drift) point along the item's Y
//! axis; its falloff region scales with the item. A force reaches every
//! dynamic body of every solver, or only the bodies it lists.
//!
//! Scene data only, like `physics_items.rs`: it saves, loads and undoes
//! whether or not the build links the solver. Every name, default and
//! range here is Operandi's own and *provisional* until the Dynamics
//! behaviour spec lands (PHYS-Q12 in docs/SPECIFICATION_QUESTIONS.md).
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::locator::LocatorKind;
use crate::physics_items::PhysicsData;
use crate::scene::{Item, Scene, Transform};

/// A new force's name base.
pub const FORCE_NAME: &str = "Force";
/// N (or m/s²): past this every strength is refused.
pub const STRENGTH_LIMIT: f64 = 1.0e9;
/// m/s, wind and turbulence drift.
pub const SPEED_LIMIT: f64 = 1.0e4;
/// Metres, falloff sizes and Newton softening.
pub const SIZE_LIMIT: f64 = 1.0e6;
/// Waves per metre.
pub const FREQUENCY_RANGE: std::ops::RangeInclusive<f64> = 1.0e-4..=1.0e3;
/// Turbulence layers.
pub const MAX_OCTAVES: u32 = 8;

/// What a force does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ForceType {
    /// A constant push along the item's Y axis.
    #[default]
    Directional,
    /// Air moving along Y at Speed; pulls bodies to its speed.
    Wind,
    /// Away from the item (a negative strength pulls in).
    Radial,
    /// Towards the item, weaker with the square of the distance.
    Newton,
    /// Against every body's motion and spin.
    Drag,
    /// Around the item's Y axis.
    Vortex,
    /// A smooth random push that drifts along Y.
    Turbulence,
    /// Towards the nearest point of a mesh's surface.
    Surface,
    /// Air moving as a Smoke Domain's air moves; pulls everything in the
    /// domain to the smoke's speed (`scene-features/flow_force.feature`,
    /// PHYS-Q50).
    Flow,
    /// Water at the item's height (or the sea of an Ocean item) holds up
    /// and slows the bodies in it (`scene-features/water_force.feature`).
    Water,
}

impl ForceType {
    pub const ALL: [ForceType; 10] = [
        ForceType::Directional,
        ForceType::Wind,
        ForceType::Radial,
        ForceType::Newton,
        ForceType::Drag,
        ForceType::Vortex,
        ForceType::Turbulence,
        ForceType::Surface,
        ForceType::Flow,
        ForceType::Water,
    ];
    pub fn word(self) -> &'static str {
        match self {
            ForceType::Directional => "directional",
            ForceType::Wind => "wind",
            ForceType::Radial => "radial",
            ForceType::Newton => "newton",
            ForceType::Drag => "drag",
            ForceType::Vortex => "vortex",
            ForceType::Turbulence => "turbulence",
            ForceType::Surface => "surface",
            ForceType::Flow => "flow",
            ForceType::Water => "water",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ForceType::Directional => "Directional",
            ForceType::Wind => "Wind",
            ForceType::Radial => "Radial",
            ForceType::Newton => "Newton (Attract)",
            ForceType::Drag => "Drag",
            ForceType::Vortex => "Vortex",
            ForceType::Turbulence => "Turbulence",
            ForceType::Surface => "Surface",
            ForceType::Flow => "Flow",
            ForceType::Water => "Water (Float)",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        let word = word.trim();
        Self::ALL.into_iter().find(|t| {
            t.word().eq_ignore_ascii_case(word)
                || t.label().eq_ignore_ascii_case(word)
                || (*t == ForceType::Directional && word.eq_ignore_ascii_case("linear"))
                || (*t == ForceType::Newton && word.eq_ignore_ascii_case("attract"))
                || (*t == ForceType::Flow && word.eq_ignore_ascii_case("smoke flow"))
                || (*t == ForceType::Water && word.eq_ignore_ascii_case("float"))
        })
    }
    /// What its strength means, for the panel.
    pub fn strength_unit(self, per_mass: bool) -> &'static str {
        match (self, per_mass) {
            (ForceType::Wind | ForceType::Flow, _) => "1/s",
            (ForceType::Water, _) => "× lift",
            (ForceType::Drag, true) => "1/s",
            (ForceType::Drag, false) => "N·s/m",
            (_, true) => "m/s²",
            (_, false) => "N",
        }
    }
}

/// Where a force reaches (in the item's space, scaled with it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FalloffKind {
    /// Everywhere, at full strength.
    #[default]
    None,
    /// A sphere of Size X radius.
    Sphere,
    /// A box of Size (half sizes).
    Box,
    /// A cylinder along Y: Size X radius, Size Y half height.
    Cylinder,
    /// Full at the item, nothing Size Y along +Y.
    Linear,
}

impl FalloffKind {
    pub const ALL: [FalloffKind; 5] = [
        FalloffKind::None,
        FalloffKind::Sphere,
        FalloffKind::Box,
        FalloffKind::Cylinder,
        FalloffKind::Linear,
    ];
    pub fn word(self) -> &'static str {
        match self {
            FalloffKind::None => "none",
            FalloffKind::Sphere => "sphere",
            FalloffKind::Box => "box",
            FalloffKind::Cylinder => "cylinder",
            FalloffKind::Linear => "linear",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            FalloffKind::None => "None",
            FalloffKind::Sphere => "Sphere",
            FalloffKind::Box => "Box",
            FalloffKind::Cylinder => "Cylinder",
            FalloffKind::Linear => "Linear",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        let word = word.trim();
        Self::ALL
            .into_iter()
            .find(|t| t.word().eq_ignore_ascii_case(word) || t.label().eq_ignore_ascii_case(word))
    }
}

/// How the weight drops to the falloff's edge (Operandi's tool falloff
/// curves, without Custom).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FalloffCurve {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    Smooth,
}

impl FalloffCurve {
    pub const ALL: [FalloffCurve; 4] = [
        FalloffCurve::Linear,
        FalloffCurve::EaseIn,
        FalloffCurve::EaseOut,
        FalloffCurve::Smooth,
    ];
    pub fn word(self) -> &'static str {
        match self {
            FalloffCurve::Linear => "linear",
            FalloffCurve::EaseIn => "easeIn",
            FalloffCurve::EaseOut => "easeOut",
            FalloffCurve::Smooth => "smooth",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            FalloffCurve::Linear => "Linear",
            FalloffCurve::EaseIn => "Ease-In",
            FalloffCurve::EaseOut => "Ease-Out",
            FalloffCurve::Smooth => "Smooth",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        let word = word.trim();
        Self::ALL
            .into_iter()
            .find(|t| t.word().eq_ignore_ascii_case(word) || t.label().eq_ignore_ascii_case(word))
    }
}

/// The block of a Dynamics Force item (`PhysicsData::Force` in
/// `ItemCommon::physics`). SI units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PhysicsForce {
    pub kind: ForceType,
    /// N, or m/s² when `per_mass` (see [`ForceType::strength_unit`]).
    pub strength: f64,
    /// The same push for light and heavy bodies.
    pub per_mass: bool,
    /// Wind speed, or how fast turbulence drifts, m/s.
    pub speed: f64,
    /// Newton: keeps the pull finite at the centre, m.
    pub softening: f64,
    /// Drag: how fast it slows spin, 1/s.
    pub spin_drag: f64,
    /// Vortex: the part (0 to 1) that pulls towards the axis.
    pub inward: f64,
    /// Turbulence: waves per metre, layers and its seed.
    pub frequency: f64,
    pub octaves: u32,
    pub seed: u32,
    pub falloff: FalloffKind,
    /// The falloff's size in the item's space: radius in X, half height
    /// or length in Y, box half sizes in X, Y, Z.
    pub falloff_size: [f64; 3],
    pub curve: FalloffCurve,
    pub invert: bool,
    /// Only these bodies; every dynamic body when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<u64>,
    /// Switched off without deleting it.
    pub enabled: bool,
    /// Surface: the mesh item it pulls to (native version 165).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surface: Option<u64>,
    /// Scale by Value: the simulation value that scales the push on each
    /// particle, cloth point or material point, held to 0 to 1 (native
    /// version 190, PHYS-Q42). `None` pushes everything fully.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by_value: Option<String>,
    /// Smoke Flow: the Smoke Domain item whose air it moves with
    /// (`scene-features/flow_force.feature`, PHYS-Q50).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain: Option<u64>,
    /// Water: the item whose Ocean op makes the sea it reads; without one
    /// the water is flat at the force item's height, flowing at Speed
    /// along the item's Z axis.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub water: Option<u64>,
    /// Water: kg/m³ of the water.
    #[serde(skip_serializing_if = "is_fresh_water")]
    pub water_density: f64,
    /// Water: how fast it takes a body to its own speed, 1/s.
    #[serde(skip_serializing_if = "is_unit_drag")]
    pub water_drag: f64,
    /// Water: the waves the floating bodies make, over a square around
    /// the force item; `None` makes none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake: Option<ForceWake>,
}

/// A Water force's wake: where it is worked out and how waves die away.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ForceWake {
    /// The square's side around the force item, m.
    pub size: f64,
    /// A cell's edge, m.
    pub cell: f64,
    /// How quickly waves die away, per second.
    pub damping: f64,
}

impl Default for ForceWake {
    fn default() -> Self {
        Self {
            size: 40.0,
            cell: 0.25,
            damping: 0.3,
        }
    }
}

impl Default for PhysicsForce {
    fn default() -> Self {
        Self {
            kind: ForceType::Directional,
            strength: 5.0,
            per_mass: true,
            speed: 5.0,
            softening: 0.5,
            spin_drag: 0.0,
            inward: 0.0,
            frequency: 0.5,
            octaves: 2,
            seed: 0,
            falloff: FalloffKind::None,
            falloff_size: [1.0, 1.0, 1.0],
            curve: FalloffCurve::Linear,
            invert: false,
            bodies: Vec::new(),
            enabled: true,
            surface: None,
            by_value: None,
            domain: None,
            water: None,
            water_density: FRESH_WATER,
            water_drag: UNIT_DRAG,
            wake: None,
        }
    }
}

/// kg/m³, a Water force's density unless set.
pub const FRESH_WATER: f64 = 1000.0;
/// 1/s, a Water force's drag unless set.
pub const UNIT_DRAG: f64 = 1.0;

fn is_fresh_water(v: &f64) -> bool {
    *v == FRESH_WATER
}

fn is_unit_drag(v: &f64) -> bool {
    *v == UNIT_DRAG
}

impl PhysicsForce {
    /// A new force of `kind` with settings that do something visible on
    /// metre-sized bodies under Earth gravity.
    pub fn new(kind: ForceType) -> Self {
        let mut f = PhysicsForce {
            kind,
            ..PhysicsForce::default()
        };
        match kind {
            ForceType::Directional => f.strength = 5.0,
            ForceType::Wind => {
                f.strength = 2.0;
                f.speed = 5.0;
            }
            ForceType::Radial => f.strength = 10.0,
            ForceType::Newton => f.strength = 50.0,
            ForceType::Drag => {
                f.strength = 0.5;
                f.spin_drag = 0.5;
            }
            ForceType::Vortex => f.strength = 10.0,
            ForceType::Turbulence => {
                f.strength = 10.0;
                f.speed = 1.0;
            }
            ForceType::Surface => {
                f.strength = 10.0;
                f.softening = 0.05;
            }
            // Close behind the air: sparks and ash ride a plume.
            ForceType::Flow => f.strength = 10.0,
            // Archimedes as he is; no current.
            ForceType::Water => {
                f.strength = 1.0;
                f.speed = 0.0;
            }
        }
        f
    }
}

impl PhysicsForce {
    /// Switch to another type. Settings still at the old type's starting
    /// value take the new type's, so a Wind switched to Vortex pushes as
    /// hard as a new Vortex instead of keeping Wind's weak 2; values the
    /// person changed stay.
    fn change_kind(&mut self, kind: ForceType) {
        let (old, new) = (PhysicsForce::new(self.kind), PhysicsForce::new(kind));
        for (value, was, now) in [
            (&mut self.strength, old.strength, new.strength),
            (&mut self.speed, old.speed, new.speed),
            (&mut self.softening, old.softening, new.softening),
            (&mut self.spin_drag, old.spin_drag, new.spin_drag),
        ] {
            if *value == was {
                *value = now;
            }
        }
        self.kind = kind;
    }
}

/// One change to a force block.
#[derive(Clone, Debug, PartialEq)]
pub enum ForceEdit {
    Kind(ForceType),
    Strength(f64),
    PerMass(bool),
    Speed(f64),
    Softening(f64),
    SpinDrag(f64),
    Inward(f64),
    Frequency(f64),
    Octaves(u32),
    Seed(u32),
    Falloff(FalloffKind),
    FalloffSize([f64; 3]),
    Curve(FalloffCurve),
    Invert(bool),
    Bodies(Vec<u64>),
    Enabled(bool),
    /// Surface: the mesh item it pulls to.
    Surface(Option<u64>),
    /// Scale by Value: a value name, or `None` for a full push.
    ByValue(Option<String>),
    /// Smoke Flow: the Smoke Domain item it reads.
    Domain(Option<u64>),
    /// Water: the Ocean item it reads, or `None` for flat water.
    Water(Option<u64>),
    WaterDensity(f64),
    WaterDrag(f64),
    /// Water: on makes a wake (with its last or default settings).
    Wake(bool),
    WakeSize(f64),
    WakeCell(f64),
    WakeDamping(f64),
}

impl ForceEdit {
    pub fn label(&self) -> &'static str {
        match self {
            ForceEdit::Kind(_) => "Force Type",
            ForceEdit::Strength(_) => "Force Strength",
            ForceEdit::PerMass(_) => "Ignore Mass",
            ForceEdit::Speed(_) => "Force Speed",
            ForceEdit::Softening(_) => "Softening",
            ForceEdit::SpinDrag(_) => "Spin Drag",
            ForceEdit::Inward(_) => "Inward Pull",
            ForceEdit::Frequency(_) => "Frequency",
            ForceEdit::Octaves(_) => "Octaves",
            ForceEdit::Seed(_) => "Force Seed",
            ForceEdit::Falloff(_) => "Force Falloff",
            ForceEdit::FalloffSize(_) => "Falloff Size",
            ForceEdit::Curve(_) => "Falloff Curve",
            ForceEdit::Invert(_) => "Invert Falloff",
            ForceEdit::Bodies(_) => "Force Bodies",
            ForceEdit::Enabled(_) => "Force Enabled",
            ForceEdit::Surface(_) => "Force Surface",
            ForceEdit::ByValue(_) => "Scale by Value",
            ForceEdit::Domain(_) => "Flow Source",
            ForceEdit::Water(_) => "Water Surface",
            ForceEdit::WaterDensity(_) => "Water Density",
            ForceEdit::WaterDrag(_) => "Water Drag",
            ForceEdit::Wake(_) => "Wake",
            ForceEdit::WakeSize(_) => "Wake Size",
            ForceEdit::WakeCell(_) => "Wake Cell",
            ForceEdit::WakeDamping(_) => "Wake Damping",
        }
    }

    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        let between = |name: &str, v: f64, lo: f64, hi: f64| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be between {lo} and {hi}"))
            }
        };
        match self {
            ForceEdit::Strength(v) => between("Strength", *v, -STRENGTH_LIMIT, STRENGTH_LIMIT),
            ForceEdit::Speed(v) => between("Speed", *v, -SPEED_LIMIT, SPEED_LIMIT),
            ForceEdit::Softening(v) => between("Softening", *v, 0.0, SIZE_LIMIT),
            ForceEdit::SpinDrag(v) => between("Spin Drag", *v, 0.0, STRENGTH_LIMIT),
            ForceEdit::Inward(v) => between("Inward Pull", *v, 0.0, 1.0),
            ForceEdit::WaterDensity(v) => between("Water Density", *v, 0.0, 100_000.0),
            ForceEdit::WaterDrag(v) => between("Water Drag", *v, 0.0, STRENGTH_LIMIT),
            ForceEdit::WakeSize(v) => between("Wake Size", *v, 0.1, SIZE_LIMIT),
            ForceEdit::WakeCell(v) => between("Wake Cell", *v, 0.001, SIZE_LIMIT),
            ForceEdit::WakeDamping(v) => between("Wake Damping", *v, 0.0, STRENGTH_LIMIT),
            ForceEdit::Frequency(v) => between(
                "Frequency",
                *v,
                *FREQUENCY_RANGE.start(),
                *FREQUENCY_RANGE.end(),
            ),
            ForceEdit::Octaves(v) if !(1..=MAX_OCTAVES).contains(v) => {
                Err(format!("Octaves must be between 1 and {MAX_OCTAVES}"))
            }
            ForceEdit::FalloffSize(v) => v
                .iter()
                .try_for_each(|s| between("A falloff size", *s, 1.0e-6, SIZE_LIMIT)),
            ForceEdit::ByValue(Some(name))
                if name.is_empty()
                    || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
            {
                Err(format!(
                    "Scale by Value is a value's name, letters, digits and _: {name:?}"
                ))
            }
            _ => Ok(()),
        }
    }

    pub fn apply(&self, f: &mut PhysicsForce) {
        match self {
            ForceEdit::Kind(v) => f.change_kind(*v),
            ForceEdit::Strength(v) => f.strength = *v,
            ForceEdit::PerMass(v) => f.per_mass = *v,
            ForceEdit::Speed(v) => f.speed = *v,
            ForceEdit::Softening(v) => f.softening = *v,
            ForceEdit::SpinDrag(v) => f.spin_drag = *v,
            ForceEdit::Inward(v) => f.inward = *v,
            ForceEdit::Frequency(v) => f.frequency = *v,
            ForceEdit::Octaves(v) => f.octaves = *v,
            ForceEdit::Seed(v) => f.seed = *v,
            ForceEdit::Falloff(v) => f.falloff = *v,
            ForceEdit::FalloffSize(v) => f.falloff_size = *v,
            ForceEdit::Curve(v) => f.curve = *v,
            ForceEdit::Invert(v) => f.invert = *v,
            ForceEdit::Bodies(v) => {
                let mut v = v.clone();
                v.sort_unstable();
                v.dedup();
                f.bodies = v;
            }
            ForceEdit::Enabled(v) => f.enabled = *v,
            ForceEdit::Surface(v) => f.surface = *v,
            ForceEdit::ByValue(v) => f.by_value = v.clone(),
            ForceEdit::Domain(v) => f.domain = *v,
            ForceEdit::Water(v) => f.water = *v,
            ForceEdit::WaterDensity(v) => f.water_density = *v,
            ForceEdit::WaterDrag(v) => f.water_drag = *v,
            ForceEdit::Wake(on) => {
                f.wake = on.then(|| f.wake.clone().unwrap_or_default());
            }
            ForceEdit::WakeSize(v) => f.wake.get_or_insert_with(Default::default).size = *v,
            ForceEdit::WakeCell(v) => f.wake.get_or_insert_with(Default::default).cell = *v,
            ForceEdit::WakeDamping(v) => {
                f.wake.get_or_insert_with(Default::default).damping = *v;
            }
        }
    }
}

impl Item {
    /// A Dynamics Force item.
    pub fn is_physics_force(&self) -> bool {
        self.locator == Some(LocatorKind::DynamicsForce)
    }
    /// Its settings, when it is a Dynamics Force.
    pub fn physics_force(&self) -> Option<&PhysicsForce> {
        if !self.is_physics_force() {
            return None;
        }
        match self.common.physics.as_deref() {
            Some(PhysicsData::Force(f)) => Some(f),
            _ => None,
        }
    }
    /// A Dynamics Force's settings to change.
    pub fn physics_force_mut(&mut self) -> Option<&mut PhysicsForce> {
        if !self.is_physics_force() {
            return None;
        }
        match self.common.physics.as_deref_mut() {
            Some(PhysicsData::Force(f)) => Some(f),
            _ => None,
        }
    }
}

impl Scene {
    /// The Dynamics Force items, in item order.
    pub fn physics_forces(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.physics_force().is_some())
    }

    /// Adds a force of `kind` at `transform`, named after `base`. The
    /// selection is left alone.
    pub fn add_physics_force(
        &mut self,
        kind: ForceType,
        transform: Transform,
        base: &str,
    ) -> Result<u64> {
        let id = self.add_locator_kind(LocatorKind::DynamicsForce, base)?;
        let item = self.item_mut(id).expect("just added");
        item.transform = transform;
        item.common.physics = Some(Box::new(PhysicsData::Force(PhysicsForce::new(kind))));
        Ok(id)
    }
}

/// Whether a scene has a Smoke Flow force, or a force naming a Smoke
/// Domain: an older Operandi doesn't know either
/// (`scene-features/flow_force.feature`).
pub(crate) fn has_flow_forces(scene: &Scene) -> bool {
    scene
        .physics_forces()
        .filter_map(Item::physics_force)
        .any(|f| f.kind == ForceType::Flow || f.domain.is_some())
}

/// Whether a scene has a Water force: an older Operandi doesn't know it
/// (`scene-features/water_force.feature`).
pub(crate) fn has_water_forces(scene: &Scene) -> bool {
    scene
        .physics_forces()
        .filter_map(Item::physics_force)
        .any(|f| f.kind == ForceType::Water)
}

/// What happened, for `Editor::physics_events` (stage 3 events).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EventKind {
    /// Two items started touching this hard (N·s).
    Impact { bodies: [u64; 2], impulse: f64 },
    /// A Dynamics Constraint item broke.
    Broke { constraint: u64 },
}

/// One event of one solver's cache.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsEvent {
    pub solver: u64,
    pub frame: i64,
    pub kind: EventKind,
    /// Where it happened, world space (an impact's contact point).
    pub at: [f64; 3],
}

impl Item {
    /// Whether a force's target list may name this item: a physics body
    /// (or an Instancer of them), a Particles item, a cloth, a Material
    /// Body or liquid, a Smoke Domain, or a Whitewater.
    pub fn is_force_target(&self) -> bool {
        self.physics_body().is_some()
            || self.is_particles()
            || self.cloth().is_some()
            || self.continuum().is_some()
            || self.smoke_domain().is_some()
            || self.is_whitewater()
    }
}
