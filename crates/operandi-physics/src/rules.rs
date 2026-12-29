//! Simulation rules: once a frame, after the particles, material
//! points and cloth have stepped, each rule sets one value (or a velocity
//! component) on every element of its target where its condition holds.
//! A rule's expressions ([`crate::expr`]) read the element's values and
//! state, the frame and time, a random number per element and frame, and
//! the distance to points that move along a track (`near(Item)`), the
//! largest value among an element's neighbours (`around`), and what a
//! smoke domain or a body's surface gives where the element is
//! (rule_fields.rs).
//!
//! Rules run in their order; a later rule sees what an earlier one set.
//! Particles with rules step on the processor. The design is Operandi's
//! own and *provisional* (PHYS-Q30).

use serde::{Deserialize, Serialize};

use std::collections::HashMap;

use crate::clock::Clock;
use crate::cloth::{ClothFrame, ClothId};
use crate::error::{PhysicsError, Result};
use crate::expr::{self, FieldRead, Global, OWN, Parsed, Scope, WRITABLE_OWN};
use crate::flip::{FlipFrame, FlipId};
use crate::mpm::{MpmFrame, MpmId};
use crate::particles::{ParticleFrame, ParticleSystemId};
use crate::rule_fields::{Fields, RuleField};
use crate::setup::BodyId;
use crate::setup::Vec3;
use crate::values::{Values, valid_name};
use crate::whitewater::{WhitewaterFrame, WhitewaterId};

/// What a rule changes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum RuleTarget {
    Particles(ParticleSystemId),
    Material(MpmId),
    /// The points of a cloth.
    Cloth(ClothId),
    /// The particles of a liquid (flip_values.rs).
    Liquid(FlipId),
    /// The spray, foam and bubbles of a whitewater (whitewater.rs).
    Whitewater(WhitewaterId),
    /// Every dynamic body of the setup (body_rules.rs).
    Bodies,
    /// One dynamic body.
    Body(crate::setup::BodyId),
    /// Every constraint but bonds (constraint_drive.rs).
    Constraints,
    /// One constraint.
    Constraint(crate::constraint::ConstraintId),
}

impl RuleTarget {
    /// Whether this is a constraint, or all of them.
    pub(crate) fn is_constraint(self) -> bool {
        matches!(self, RuleTarget::Constraints | RuleTarget::Constraint(_))
    }
}

/// A point `near()` measures to: where it is at `first_frame` and every
/// frame after (the last one holds), from the item's own animation. When
/// this simulation moves the item, `follows` says how, and `near()`
/// measures to where the simulation has it (#2515).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RulePoint {
    pub name: String,
    pub first_frame: i32,
    pub positions: Vec<Vec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<PointSource>,
}

/// What moves a rule point in the simulation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PointSource {
    /// A dynamic body: the point is the body's position.
    Body(BodyId),
    /// A cloth or soft body: the point moves as the centre of its points
    /// does, from `start`, that centre at the start frame (world).
    Cloth { id: ClothId, start: Vec3 },
}

/// One rule as core gives it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleDesc {
    /// For messages ("rule 2", or the user's name for it).
    pub name: String,
    pub target: RuleTarget,
    /// Where it applies; empty for every element.
    pub when: String,
    /// The value it writes, or `vx`, `vy`, `vz`.
    pub set: String,
    /// The new value.
    pub to: String,
    /// The points its expressions' `near()` names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<RulePoint>,
    /// The smoke domains and bodies its field functions (`density()`,
    /// `dist()`, ...) name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<RuleField>,
    /// Runs after every substep instead of once a frame (particles only,
    /// PHYS-Q43).
    #[serde(default, skip_serializing_if = "is_false")]
    pub every_substep: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// When a rule pass runs: its time and step for `time` and `dt`, and the
/// substep (for `rand()`), `None` for the once-a-frame pass.
#[derive(Clone, Copy, Debug)]
struct Moment {
    time: f32,
    dt: f32,
    substep: Option<u32>,
}

/// What a rule writes.
#[derive(Clone, Debug, PartialEq)]
enum Write {
    Value(String),
    Velocity(usize),
}

/// A rule ready to run.
#[derive(Clone, Debug)]
struct Rule {
    target: RuleTarget,
    when: Option<Parsed>,
    to: Parsed,
    write: Write,
    /// Indices into `points` for `when`'s and `to`'s `near()` names.
    when_points: Vec<usize>,
    to_points: Vec<usize>,
    points: Vec<RulePoint>,
    /// Indices into `fields` for `when`'s and `to`'s field functions.
    when_fields: Vec<usize>,
    to_fields: Vec<usize>,
    fields: Vec<RuleField>,
    salt: u64,
    every_substep: bool,
}

/// The rules of a setup.
#[derive(Clone, Debug, Default)]
pub struct Rules {
    rules: Vec<Rule>,
    /// Simulated time, for `time` and `dt` (slow motion, clock.rs).
    clock: Clock,
}

fn refuse<T>(rule: &RuleDesc, what: String) -> Result<T> {
    Err(PhysicsError::InvalidSetup(format!(
        "rule {}: {what}",
        rule.name
    )))
}

/// An expression parsed for a rule, with where its points and fields are
/// in the rule's lists.
struct Ready {
    parsed: Parsed,
    points: Vec<usize>,
    fields: Vec<usize>,
}

fn parsed(rule: &RuleDesc, text: &str, which: &str) -> Result<Ready> {
    let p = match expr::parse(text) {
        Ok(p) => p,
        Err(e) => return refuse(rule, format!("{which}: {e}")),
    };
    let mut at = Vec::new();
    for name in &p.points {
        match rule.points.iter().position(|q| q.name == *name) {
            Some(k) if !rule.points[k].positions.is_empty() => at.push(k),
            _ => return refuse(rule, format!("{which}: near({name}) has no track")),
        }
    }
    let fields = field_places(rule, &p, which)?;
    Ok(Ready {
        parsed: p,
        points: at,
        fields,
    })
}

/// Where each item `p`'s field functions name is in the rule's fields;
/// refuses an item it has no field for, and a function that reads the
/// wrong kind of item (`dist()` of a smoke domain, `density()` of a body).
fn field_places(rule: &RuleDesc, p: &Parsed, which: &str) -> Result<Vec<usize>> {
    let mut at = Vec::new();
    for name in &p.fields {
        match rule.fields.iter().position(|f| f.name == *name) {
            Some(k) => at.push(k),
            None => return refuse(rule, format!("{which}: {name} has no field to read")),
        }
    }
    for (k, read) in p.field_reads() {
        if !read.reads(rule.fields[at[k]].source) {
            let name = &p.fields[k];
            return refuse(
                rule,
                format!("{which}: {}({name}) reads {}", read.name(), read.wants()),
            );
        }
    }
    Ok(at)
}

/// Checks a rule and readies it.
fn compile(rule: &RuleDesc, index: usize) -> Result<Rule> {
    let write = match WRITABLE_OWN.iter().position(|w| *w == rule.set) {
        Some(k) => Write::Velocity(k),
        None if valid_name(&rule.set) && !OWN.contains(&rule.set.as_str()) => {
            Write::Value(rule.set.clone())
        }
        None => {
            return refuse(
                rule,
                format!(
                    "it can set a value (not stuck, stuckX/Y/Z, x, y, z, speed, age or id) or vx, vy, vz, not {:?}",
                    rule.set
                ),
            );
        }
    };
    let when = match rule.when.trim() {
        "" => None,
        text => Some(parsed(rule, text, "when")?),
    };
    let to = parsed(rule, &rule.to, "to")?;
    let bad_point =
        (rule.points.iter()).find(|p| p.positions.iter().flatten().any(|v| !v.is_finite()));
    if let Some(p) = bad_point {
        return refuse(
            rule,
            format!("point {} has a position that isn't finite", p.name),
        );
    }
    let (when, when_points, when_fields) = match when {
        Some(r) => (Some(r.parsed), r.points, r.fields),
        None => (None, Vec::new(), Vec::new()),
    };
    Ok(Rule {
        target: rule.target,
        when,
        to: to.parsed,
        write,
        when_points,
        to_points: to.points,
        points: rule.points.clone(),
        when_fields,
        to_fields: to.fields,
        fields: rule.fields.clone(),
        salt: (index as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15),
        every_substep: rule.every_substep,
    })
}

/// Refuses rules whose target isn't in the setup, or whose text doesn't
/// parse.
pub(crate) fn validate(rules: &[RuleDesc], has: impl Fn(RuleTarget) -> bool) -> Result<()> {
    for (n, rule) in rules.iter().enumerate() {
        if !has(rule.target) {
            return refuse(rule, "its target isn't simulated".into());
        }
        if rule.every_substep && !matches!(rule.target, RuleTarget::Particles(_)) {
            return refuse(rule, "only rules on particles run every substep".into());
        }
        compile(rule, n)?;
    }
    Ok(())
}

/// One element as a rule's expressions see it.
struct Element<'a> {
    position: Vec3,
    velocity: Vec3,
    age: f32,
    id: u64,
    values: &'a Values,
    index: usize,
    names: &'a [String],
    frame: i32,
    moment: Moment,
    near: &'a [Vec3],
    /// Per `around()` of the expression, its result for every element.
    arounds: &'a [Vec<f32>],
    /// Per field item of the expression, its place in `sources`.
    field_at: &'a [usize],
    sources: &'a [RuleField],
    fields: &'a Fields<'a>,
    salt: u64,
}

impl Scope for Element<'_> {
    fn own(&self, k: usize) -> f32 {
        let [x, y, z] = self.position;
        let [vx, vy, vz] = self.velocity;
        match OWN[k] {
            "x" => x,
            "y" => y,
            "z" => z,
            "vx" => vx,
            "vy" => vy,
            "vz" => vz,
            "speed" => (vx * vx + vy * vy + vz * vz).sqrt(),
            "age" => self.age,
            _ => self.id as f32,
        }
    }

    fn value(&self, k: usize) -> f32 {
        self.values.value(&self.names[k], self.index)
    }

    fn global(&self, g: Global) -> f32 {
        match g {
            Global::Frame => self.frame as f32,
            Global::Time => self.moment.time,
            Global::Dt => self.moment.dt,
            Global::Pi => std::f32::consts::PI,
        }
    }

    fn near(&self, k: usize) -> f32 {
        let p = self.near[k];
        let d = [0, 1, 2].map(|a| self.position[a] - p[a]);
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    }

    fn pos(&self, k: usize, axis: usize) -> f32 {
        self.near[k][axis]
    }

    fn around(&self, k: usize) -> f32 {
        self.arounds[k][self.index]
    }

    fn field(&self, k: usize, read: FieldRead) -> f32 {
        let source = self.sources[self.field_at[k]].source;
        self.fields.sample(source, read, self.position)
    }

    fn rand(&self) -> f32 {
        let step = self.moment.substep.map_or(0, |k| u64::from(k) + 1);
        let mut h = self.id
            ^ self.salt
            ^ (self.frame as u64).wrapping_mul(0xD1B5_4A32_D192_ED03)
            ^ step.wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= h >> 33;
        h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
        h ^= h >> 33;
        h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
        h ^= h >> 33;
        (h >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// The track's point at `frame`, or where the simulation has it now when
/// it moves the item and `fields` sees it there.
fn point_at(p: &RulePoint, frame: i32, fields: &Fields) -> Vec3 {
    let k = (frame - p.first_frame).clamp(0, p.positions.len() as i32 - 1);
    let tracked = p.positions[k as usize];
    match p.follows {
        Some(PointSource::Body(id)) => fields.body_position(id).unwrap_or(tracked),
        Some(PointSource::Cloth { id, start }) => match fields.cloth_centre(id) {
            Some(now) => [0, 1, 2].map(|a| tracked[a] + now[a] - start[a]),
            None => tracked,
        },
        None => tracked,
    }
}

impl Rules {
    /// The centre of each cloth a rule point follows, in `frames`: what
    /// [`Fields::with_centres`] takes. Empty when no rule follows one.
    pub(crate) fn cloth_centres(&self, frames: &[ClothFrame]) -> Vec<(ClothId, Vec3)> {
        let followed = (self.rules.iter())
            .flat_map(|r| r.points.iter())
            .filter_map(|p| match p.follows {
                Some(PointSource::Cloth { id, .. }) => Some(id),
                _ => None,
            });
        let mut out: Vec<(ClothId, Vec3)> = Vec::new();
        for id in followed {
            if out.iter().any(|(c, _)| *c == id) {
                continue;
            }
            let Some(f) = frames.iter().find(|f| f.cloth == id) else {
                continue;
            };
            out.push((id, centre(&f.positions)));
        }
        out
    }
}

/// The mean of `points`; the origin for none.
pub fn centre(points: &[Vec3]) -> Vec3 {
    let mut sum = [0.0f64; 3];
    for p in points {
        for a in 0..3 {
            sum[a] += f64::from(p[a]);
        }
    }
    let n = points.len().max(1) as f64;
    sum.map(|v| (v / n) as f32)
}

/// The parts of one list of elements a rule reads and writes.
struct List<'a> {
    positions: &'a [Vec3],
    velocities: &'a mut [Vec3],
    ages: Option<&'a [f32]>,
    ids: Vec<u64>,
    values: &'a mut Values,
}

impl Rules {
    pub(crate) fn new(rules: &[RuleDesc], clock: &Clock) -> Result<Rules> {
        let compiled = (rules.iter().enumerate())
            .map(|(n, r)| compile(r, n))
            .collect::<Result<_>>()?;
        Ok(Rules {
            rules: compiled,
            clock: clock.clone(),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Whether a rule on `target` reads one of the names hits.rs writes.
    pub fn reads_hits(&self, target: RuleTarget) -> bool {
        (self.rules.iter().filter(|r| r.target == target)).any(|r| {
            let read = |p: &Parsed| p.values.iter().any(|n| crate::values::is_hit(n));
            read(&r.to) || r.when.as_ref().is_some_and(read)
        })
    }

    /// Whether a rule on `target` reads the value `name`.
    pub fn reads_value(&self, target: RuleTarget, name: &str) -> bool {
        (self.rules.iter().filter(|r| r.target == target)).any(|r| {
            let read = |p: &Parsed| p.values.iter().any(|n| n == name);
            read(&r.to) || r.when.as_ref().is_some_and(read)
        })
    }

    /// Whether a rule changes particle system `id`.
    pub fn touch_particles(&self, id: ParticleSystemId) -> bool {
        (self.rules.iter()).any(|r| r.target == RuleTarget::Particles(id))
    }

    /// Whether a rule runs every substep on particle system `id`.
    pub fn every_substep(&self, id: ParticleSystemId) -> bool {
        (self.rules.iter()).any(|r| r.every_substep && r.target == RuleTarget::Particles(id))
    }

    /// Runs the every-substep rules on one system's particles after
    /// substep `k` (of `h` seconds, ending `t` through the step into
    /// `frame`).
    pub fn apply_particles_substep(
        &self,
        p: &mut ParticleFrame,
        (frame, fields): (i32, &Fields),
        (k, t, h): (u32, f32, f32),
    ) {
        let target = RuleTarget::Particles(p.system);
        let ids = p.ids.clone();
        let mut list = List {
            positions: &p.positions,
            velocities: &mut p.velocities,
            ages: Some(&p.ages),
            ids,
            values: &mut p.values,
        };
        let moment = Moment {
            time: self.clock.time(frame) - (1.0 - t) * self.clock.step_seconds(frame) as f32,
            dt: h,
            substep: Some(k),
        };
        self.apply_at(target, &mut list, (frame, fields), moment);
    }

    /// Runs the rules on the particles, at the end of stepping into `frame`.
    pub fn apply_particles(&self, frames: &mut [ParticleFrame], frame: i32, fields: &Fields) {
        for p in frames {
            let target = RuleTarget::Particles(p.system);
            let ids = p.ids.clone();
            let mut list = List {
                positions: &p.positions,
                velocities: &mut p.velocities,
                ages: Some(&p.ages),
                ids,
                values: &mut p.values,
            };
            self.apply(target, &mut list, frame, fields);
        }
    }

    /// Runs the rules on the cloth points, at the end of stepping into
    /// `frame`.
    pub fn apply_cloths(&self, frames: &mut [ClothFrame], frame: i32, fields: &Fields) {
        for c in frames {
            let target = RuleTarget::Cloth(c.cloth);
            let ids = (0..c.positions.len() as u64).collect();
            let mut list = List {
                positions: &c.positions,
                velocities: &mut c.velocities,
                ages: None,
                ids,
                values: &mut c.values,
            };
            self.apply(target, &mut list, frame, fields);
        }
    }

    /// Runs the rules on the material points, at the end of stepping into
    /// `frame`.
    pub fn apply_material(&self, frames: &mut [MpmFrame], frame: i32, fields: &Fields) {
        for m in frames {
            let target = RuleTarget::Material(m.mpm);
            let ids = m.ids.iter().map(|&i| u64::from(i)).collect();
            let mut list = List {
                positions: &m.positions,
                velocities: &mut m.velocities,
                ages: None,
                ids,
                values: &mut m.values,
            };
            self.apply(target, &mut list, frame, fields);
        }
    }

    /// Runs the rules on the liquids' particles, at the start frame and
    /// after each frame's step.
    pub fn apply_liquids(&self, frames: &mut [FlipFrame], frame: i32, fields: &Fields) {
        for f in frames {
            let target = RuleTarget::Liquid(f.flip);
            let mut list = List {
                positions: &f.positions,
                velocities: &mut f.velocities,
                ages: None,
                ids: f.ids.clone(),
                values: &mut f.values,
            };
            self.apply(target, &mut list, frame, fields);
        }
    }

    /// Runs the rules on the whitewaters' particles, after each frame's
    /// step (whitewater_world.rs).
    pub fn apply_whitewaters(&self, frames: &mut [WhitewaterFrame], frame: i32, fields: &Fields) {
        for w in frames {
            let target = RuleTarget::Whitewater(w.whitewater);
            let mut list = List {
                positions: &w.positions,
                velocities: &mut w.velocities,
                ages: Some(&w.ages),
                ids: w.ids.clone(),
                values: &mut w.values,
            };
            self.apply(target, &mut list, frame, fields);
        }
    }

    /// Whether a rule changes whitewater `id`.
    pub fn touch_whitewater(&self, id: WhitewaterId) -> bool {
        (self.rules.iter()).any(|r| r.target == RuleTarget::Whitewater(id))
    }

    /// Runs the rules on the dynamic bodies (`ids` their body ids, in
    /// order), at the start frame and after each frame's step: a rule on
    /// one body runs on that one only.
    pub fn apply_bodies(
        &self,
        positions: &[Vec3],
        velocities: &mut [Vec3],
        ids: Vec<u64>,
        values: &mut Values,
        (frame, fields): (i32, &Fields),
    ) {
        let mut list = List {
            positions,
            velocities,
            ages: None,
            ids,
            values,
        };
        self.apply(RuleTarget::Bodies, &mut list, frame, fields);
    }

    /// Runs the rules on the constraints (`ids` their ids, in order, at
    /// `positions`), at the start frame and after each frame's step.
    pub fn apply_constraints(
        &self,
        positions: &[Vec3],
        ids: Vec<u64>,
        values: &mut Values,
        (frame, fields): (i32, &Fields),
    ) {
        let mut velocities = vec![[0.0; 3]; positions.len()];
        let mut list = List {
            positions,
            velocities: &mut velocities,
            ages: None,
            ids,
            values,
        };
        self.apply(RuleTarget::Constraints, &mut list, frame, fields);
    }

    /// Whether a rule runs on the constraints.
    pub fn touch_constraints(&self) -> bool {
        (self.rules.iter()).any(|r| r.target.is_constraint())
    }

    /// Whether a rule runs on the bodies.
    pub fn touch_bodies(&self) -> bool {
        (self.rules.iter()).any(|r| matches!(r.target, RuleTarget::Bodies | RuleTarget::Body(_)))
    }

    fn apply(&self, target: RuleTarget, list: &mut List, frame: i32, fields: &Fields) {
        let moment = Moment {
            time: self.clock.time(frame),
            dt: self.clock.step_seconds(frame) as f32,
            substep: None,
        };
        self.apply_at(target, list, (frame, fields), moment);
    }

    fn apply_at(
        &self,
        target: RuleTarget,
        list: &mut List,
        (frame, fields): (i32, &Fields),
        moment: Moment,
    ) {
        let len = list.positions.len();
        let runs = |r: &&Rule| {
            r.every_substep == moment.substep.is_some()
                && (r.target == target
                    || (target == RuleTarget::Bodies && matches!(r.target, RuleTarget::Body(_)))
                    || (target == RuleTarget::Constraints
                        && matches!(r.target, RuleTarget::Constraint(_))))
        };
        for rule in self.rules.iter().filter(runs) {
            let only = match rule.target {
                RuleTarget::Body(b) => Some(b.0),
                RuleTarget::Constraint(c) => Some(c.0),
                _ => None,
            };
            let near = |at: &[usize]| -> Vec<Vec3> {
                at.iter()
                    .map(|&k| point_at(&rule.points[k], frame, fields))
                    .collect()
            };
            let (when_near, to_near) = (near(&rule.when_points), near(&rule.to_points));
            let arounds = |p: Option<&Parsed>| -> Vec<Vec<f32>> {
                let wanted = p.map_or(&[][..], |p| &p.arounds[..]);
                (wanted.iter())
                    .map(|(name, radius)| around(list.positions, list.values, name, *radius))
                    .collect()
            };
            let (when_around, to_around) = (arounds(rule.when.as_ref()), arounds(Some(&rule.to)));
            let mut out: Vec<Option<f32>> = Vec::with_capacity(len);
            for i in 0..len {
                if only.is_some_and(|b| list.ids[i] != b) {
                    out.push(None);
                    continue;
                }
                let scope = |names, near, arounds, field_at| Element {
                    position: list.positions[i],
                    velocity: list.velocities[i],
                    age: list.ages.map_or(0.0, |a| a[i]),
                    id: list.ids[i],
                    values: list.values,
                    index: i,
                    names,
                    frame,
                    moment,
                    near,
                    arounds,
                    field_at,
                    sources: &rule.fields,
                    fields,
                    salt: rule.salt,
                };
                let holds = rule.when.as_ref().is_none_or(|w| {
                    let s = scope(&w.values, &when_near, &when_around, &rule.when_fields);
                    expr::eval(&w.expr, &s) != 0.0
                });
                out.push(holds.then(|| {
                    let s = scope(&rule.to.values, &to_near, &to_around, &rule.to_fields);
                    expr::eval(&rule.to.expr, &s)
                }));
            }
            write(&rule.write, list, &out);
        }
    }
}

/// For every element, the largest `name` among the other elements within
/// `radius` (0 when none is): neighbours are found through a grid of
/// `radius` cells, so each element looks at the 27 cells around it.
fn around(positions: &[Vec3], values: &Values, name: &str, radius: f32) -> Vec<f32> {
    let Some(data) = values.get(name) else {
        return vec![0.0; positions.len()];
    };
    let cell = |p: Vec3| p.map(|v| (v / radius).floor() as i64);
    let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (i, p) in positions.iter().enumerate() {
        grid.entry(cell(*p)).or_default().push(i);
    }
    let r2 = radius * radius;
    (positions.iter().enumerate())
        .map(|(i, p)| {
            let [cx, cy, cz] = cell(*p);
            let mut best: f32 = 0.0;
            let mut found = false;
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(list) = grid.get(&[cx + dx, cy + dy, cz + dz]) else {
                            continue;
                        };
                        for &j in list {
                            let q = positions[j];
                            let d2 = (0..3).map(|a| (q[a] - p[a]).powi(2)).sum::<f32>();
                            if j != i && d2 <= r2 && (!found || data[j] > best) {
                                best = data[j];
                                found = true;
                            }
                        }
                    }
                }
            }
            best
        })
        .collect()
}

/// Writes a rule's results: `None` leaves the element as it is.
/// A value it writes gets its channel even where nothing holds yet, so
/// the elements step the same way (on the processor) from the start.
fn write(to: &Write, list: &mut List, out: &[Option<f32>]) {
    match to {
        Write::Velocity(k) => {
            for (v, o) in list.velocities.iter_mut().zip(out) {
                if let Some(o) = o {
                    v[*k] = *o;
                }
            }
        }
        Write::Value(name) => {
            let data = list.values.channel_mut(name, out.len());
            for (d, o) in data.iter_mut().zip(out) {
                if let Some(o) = o {
                    *d = *o;
                }
            }
        }
    }
}
