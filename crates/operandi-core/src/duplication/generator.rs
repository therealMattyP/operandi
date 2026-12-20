//! Generator items (Replicators 2.0, RP-Q3, provisional): items that make
//! points for an Instancer's Point Source, as in Modo. A **Surface
//! Generator** spreads points over a mesh's polygons
//! (`surface_generator.rs`); a **Curve Generator** spaces them along a
//! mesh's curves (`curve_generator.rs`). The Instancer only reads their
//! points (a `PointSet`), so one generator can feed several Instancers,
//! and point operators (Push Apart) and particles chain in between.
//!
//! The points sit on the Source mesh's base mesh (not its Mesh Stack) and
//! move with that mesh; the generator item's own transform doesn't move
//! them.
use super::point_set::PointSet;
use crate::{Mesh, Result, Scene, Transform};
use serde::{Deserialize, Serialize};

/// Spacing when a generator starts (metres).
pub const DEFAULT_SPACING: f64 = 0.1;
/// The smallest Spacing (metres); a 1 m² polygon then takes a million
/// points.
pub const MIN_SPACING: f64 = 0.001;
/// Max Points when a generator starts (#1168): enough for most scattering,
/// and a small Spacing on a big mesh can't flood the scene with copies.
pub const DEFAULT_MAX_POINTS: u64 = 1_000;
/// How many times the capped spacing is nudged wider before giving up and
/// simply cutting the list at Max Points (each step widens by
/// `CAP_SPACING_STEP`).
const CAP_SPACING_TRIES: usize = 64;
/// How much wider each nudge makes the capped spacing (1 %).
const CAP_SPACING_STEP: f64 = 1.01;

/// What a generator spreads its points over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GeneratorKind {
    /// Over the source mesh's polygons (surface_generator.rs).
    #[default]
    Surface,
    /// Along the source mesh's curves (curve_generator.rs).
    Curve,
}

impl GeneratorKind {
    /// The item type's name, which is also a new item's name.
    pub fn name(self) -> &'static str {
        match self {
            GeneratorKind::Surface => "Surface Generator",
            GeneratorKind::Curve => "Curve Generator",
        }
    }

    /// The Align check's label in Properties.
    pub fn align_label(self) -> &'static str {
        match self {
            GeneratorKind::Surface => "Align to Normal",
            GeneratorKind::Curve => "Align to Curve",
        }
    }
}

/// A generator's settings, shown in Properties.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Generator {
    pub kind: GeneratorKind,
    /// The mesh item the points sit on (0: none yet).
    pub source: u64,
    /// The distance between points, metres (on average over a surface;
    /// exactly, along a curve).
    pub spacing: f64,
    /// Drives where each point lands on a surface (curves don't use it).
    pub seed: u32,
    /// Surface: each point's Y axis follows its polygon's normal (X along
    /// the polygon's first edge). Curve: X follows the curve, Y as near
    /// the mesh's +Y as it can. Off, points take the mesh's own axes.
    #[serde(alias = "align_to_normal")]
    pub align: bool,
    /// The most points the generator makes (#1168); 0 means no limit.
    /// Past it the points spread wider, so they still cover the whole
    /// source instead of stopping part way. Missing in older files and
    /// scripts, it reads as 0 so their scenes don't change.
    #[serde(default = "no_point_limit", skip_serializing_if = "is_zero")]
    pub max_points: u64,
}

/// Max Points for settings saved before it existed: no limit.
fn no_point_limit() -> u64 {
    0
}

/// No limit isn't written, so such a scene keeps its older version.
fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl Default for Generator {
    fn default() -> Self {
        Self {
            kind: GeneratorKind::Surface,
            source: 0,
            spacing: DEFAULT_SPACING,
            seed: 401,
            align: true,
            max_points: DEFAULT_MAX_POINTS,
        }
    }
}

impl Generator {
    /// A new generator of `kind` with the other settings at their defaults.
    pub fn of(kind: GeneratorKind) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }

    pub fn validate(&self) -> Result<()> {
        if !(self.spacing.is_finite() && self.spacing >= MIN_SPACING) {
            return Err(format!("Spacing is at least {MIN_SPACING} m"));
        }
        Ok(())
    }
}

/// The source mesh item of generator `id`, when it has a usable one.
fn source_of(scene: &Scene, id: u64) -> Option<(&Generator, &crate::Item)> {
    let generator = scene.item(id)?.generator.as_deref()?;
    let source = scene
        .item(generator.source)
        .filter(|s| s.id != id && s.is_mesh())?;
    Some((generator, source))
}

/// How many points `g` makes on `mesh` at `spacing`, ignoring Max Points.
fn count_at(g: &Generator, mesh: &crate::MeshSlot, spacing: f64) -> u64 {
    match g.kind {
        GeneratorKind::Surface => super::surface_generator::surface_count(mesh, spacing, g.seed),
        GeneratorKind::Curve => super::curve_generator::curve_count(mesh, spacing),
    }
}

/// The spacing `g` actually uses on `mesh`: its Spacing, or wider when
/// that would make more than Max Points (#1168), so the points still
/// cover the whole source. A surface's count falls with spacing², a
/// curve's with spacing; the estimate is then nudged until it fits.
fn capped_spacing(g: &Generator, mesh: &crate::MeshSlot) -> f64 {
    let wanted = count_at(g, mesh, g.spacing);
    if g.max_points == 0 || wanted <= g.max_points {
        return g.spacing;
    }
    let ratio = wanted as f64 / g.max_points as f64;
    let mut spacing = match g.kind {
        GeneratorKind::Surface => g.spacing * ratio.sqrt(),
        GeneratorKind::Curve => g.spacing * ratio,
    };
    for _ in 0..CAP_SPACING_TRIES {
        if count_at(g, mesh, spacing) <= g.max_points {
            break;
        }
        spacing *= CAP_SPACING_STEP;
    }
    spacing
}

/// Up to `limit` points of generator item `id` (and never more than its
/// Max Points); `None` when `id` isn't a generator or it has no source
/// mesh.
pub fn generated(scene: &Scene, id: u64, limit: usize) -> Option<PointSet> {
    let (g, source) = source_of(scene, id)?;
    let spacing = capped_spacing(g, &source.mesh);
    let limit = match g.max_points {
        0 => limit,
        max => limit.min(usize::try_from(max).unwrap_or(usize::MAX)),
    };
    let mut set = match g.kind {
        GeneratorKind::Surface => {
            super::surface_generator::surface_points(&source.mesh, spacing, g.seed, g.align, limit)
        }
        GeneratorKind::Curve => {
            super::curve_generator::curve_points(&source.mesh, spacing, g.align, limit)
        }
    };
    set.world = scene.world_matrix(source.id).ok()?;
    Some(set)
}

/// How many points generator item `id` makes, Max Points included (0 when
/// it makes none).
pub fn generated_count(scene: &Scene, id: u64) -> u64 {
    source_of(scene, id).map_or(0, |(g, source)| {
        let count = count_at(g, &source.mesh, capped_spacing(g, &source.mesh));
        match g.max_points {
            0 => count,
            max => count.min(max),
        }
    })
}

/// How many points generator item `id` would make at its Spacing with no
/// Max Points (shown when the limit holds it back).
pub fn uncapped_count(scene: &Scene, id: u64) -> u64 {
    source_of(scene, id).map_or(0, |(g, source)| count_at(g, &source.mesh, g.spacing))
}

/// An empty, visible item at the root with no component yet: what a
/// generator or point operator item starts from.
pub(crate) fn blank_item(id: u64, name: String) -> crate::ItemData {
    crate::ItemData {
        id,
        name,
        visible: true,
        transform: Transform::default(),
        transform_stack: None,
        mesh: Mesh::default().into(),
        parent: None,
        source_id: None,
        source_display_name: None,
        subdivision: None,
        backdrop: None,
        camera: None,
        light: None,
        texture: None,
        locator: None,
        falloff: None,
        environment: None,
        common: Default::default(),
        elements: Default::default(),
        hides_children: false,
        mesh_stack: None,
        kit: None,
        volume: None,
        splats: None,
        instance_of: None,
        replicator: None,
        multires: None,
        usd_origin: None,
        reference: None,
        generator: None,
        push_apart: None,
    }
}

// ---------------------------------------------------------- scene

impl Scene {
    /// Add Item > Particles > Surface / Curve Generator: a new generator at
    /// the end of the item list with no source yet (picked in Properties).
    /// The selection is left alone. Returns its id.
    pub fn add_generator(&mut self, kind: GeneratorKind) -> Result<u64> {
        if self.next_id >= u64::MAX - 1 || self.items.len() >= crate::MAX_SCENE_ITEMS {
            return Err("Scene item/identity budget exhausted".into());
        }
        let name = self.free_name(kind.name());
        let id = self.next_id;
        self.next_id += 1;
        let mut item = blank_item(id, name);
        item.generator = Some(Box::new(Generator::of(kind)));
        self.items.push(crate::Item::from(item));
        Ok(id)
    }
}

impl crate::Editor {
    /// A generator's settings (Properties), one undo step. The kind can't
    /// change: a Surface Generator stays one.
    pub(crate) fn set_generator(&mut self, item: u64, settings: Generator) -> Result<()> {
        self.require_idle()?;
        settings.validate()?;
        if settings.source == item {
            return Err("A generator can't use itself as its source".into());
        }
        if settings.source != 0
            && !self
                .scene
                .item(settings.source)
                .is_some_and(|s| s.is_mesh())
        {
            return Err("A generator's source is a mesh item".into());
        }
        let before = self.scene.clone();
        let mut scene = self.scene.clone();
        let target = scene
            .item_mut(item)
            .filter(|i| i.generator.is_some())
            .ok_or("That item isn't a generator")?;
        let current = target.generator.as_deref().cloned().unwrap_or_default();
        if current.kind != settings.kind {
            return Err(format!("A {} stays one", current.kind.name()));
        }
        if current == settings {
            return Ok(());
        }
        let label = format!("{} Settings", settings.kind.name());
        target.generator = Some(Box::new(settings));
        self.commit_replicator_edit(scene, before, &label)
    }
}
