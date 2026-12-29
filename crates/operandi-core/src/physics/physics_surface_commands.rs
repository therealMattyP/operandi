//! The Particle Surface commands (physics stage 11, core side): adding a
//! surface around particles, editing it and freezing it into a plain mesh.
//! They run as `operandi.physics.surface.*` lines, like the other physics
//! commands.
//!
//! The names are Operandi's own placeholders (docs/COMMAND_NAMES.md);
//! placement and defaults are *provisional* (PHYS-Q22).
use serde_json::{Map, Value, json};

use crate::physics::physics_surface::{BlobShape, SurfaceEdit};
use crate::physics_commands::{PhysicsCommand, boolean, id_arg, number, text};
use crate::{Command, Editor, Result};

type Args = Map<String, Value>;

/// An undoable Particle Surface edit (`PhysicsCommand::Surface`).
#[derive(Clone, Debug, PartialEq)]
pub enum SurfaceCommand {
    /// Adds one surface per source item (Particles items, material bodies
    /// or any mesh with points) and selects them.
    Add {
        sources: Vec<u64>,
    },
    Edit {
        items: Vec<u64>,
        edit: SurfaceEdit,
    },
    /// Writes the surface shown at the current frame into the items' own
    /// meshes and ends their surface settings.
    Freeze {
        items: Vec<u64>,
    },
}

const NOT_SURFACE: &str = "Select Particle Surfaces";

impl Editor {
    pub(crate) fn physics_surface(&mut self, cmd: SurfaceCommand) -> Result<()> {
        match cmd {
            SurfaceCommand::Add { sources } => self.add_particle_surfaces(sources),
            SurfaceCommand::Edit { items, edit } => {
                edit.check()?;
                if let SurfaceEdit::Source(id) = edit
                    && !self
                        .scene
                        .item(id)
                        .is_some_and(|i| i.can_be_surface_source())
                {
                    return Err(
                        "The source must be a Particles item, a material body or a mesh".into(),
                    );
                }
                let items = self.surfaces_among(items)?;
                if let SurfaceEdit::Source(id) = edit
                    && items.contains(&id)
                {
                    return Err("A surface can't wrap itself".into());
                }
                let before = self.scene.clone();
                for id in items {
                    if let Some(s) = self
                        .scene
                        .item_mut(id)
                        .and_then(|i| i.particle_surface_mut())
                    {
                        edit.apply(s);
                    }
                }
                self.record(edit.label().into(), before);
                Ok(())
            }
            SurfaceCommand::Freeze { items } => self.freeze_particle_surfaces(items),
        }
    }

    fn add_particle_surfaces(&mut self, sources: Vec<u64>) -> Result<()> {
        let sources: Vec<u64> = sources
            .into_iter()
            .filter(|&id| {
                self.scene
                    .item(id)
                    .is_some_and(|i| i.can_be_surface_source())
            })
            .collect();
        if sources.is_empty() {
            return Err("Select the Particles, liquid, sand or mesh to wrap in a surface".into());
        }
        let before = self.scene.clone();
        let mut added = Vec::new();
        for id in sources {
            match self.scene.add_particle_surface(id) {
                Ok(new) => added.push(new),
                Err(e) => {
                    self.scene = before;
                    return Err(e);
                }
            }
        }
        self.scene.select_item(added.last().copied());
        self.record("Add Particle Surface".into(), before);
        Ok(())
    }

    fn surfaces_among(&self, items: Vec<u64>) -> Result<Vec<u64>> {
        let items: Vec<u64> = items
            .into_iter()
            .filter(|&id| self.scene.item(id).is_some_and(|i| i.is_particle_surface()))
            .collect();
        if items.is_empty() {
            return Err(NOT_SURFACE.into());
        }
        Ok(items)
    }

    /// Freeze: the surface at the current frame becomes the item's own
    /// mesh and the item stops being a surface. One undo step. Uses the
    /// simulation cache when it holds the frame, else simulates
    /// (physics_simulated_now.rs), so the result depends only on the scene.
    fn freeze_particle_surfaces(&mut self, items: Vec<u64>) -> Result<()> {
        let items = self.surfaces_among(items)?;
        let sources: Vec<u64> = (items.iter())
            .filter_map(|&id| self.scene.item(id)?.particle_surface()?.source)
            .filter(|&s| {
                self.scene
                    .item(s)
                    .is_some_and(|i| i.shows_simulated_points())
            })
            .collect();
        let shows = |s: &crate::Scene| {
            sources.iter().all(|&id| {
                (s.particle_points
                    .held(id)
                    .or_else(|| s.particle_points.get(id)))
                .is_some()
            })
        };
        let simulated = self.physics_simulated_now(shows)?;
        let mut frozen = Vec::new();
        for &id in &items {
            let mesh = match simulated.particle_surface_mesh(id) {
                Some(m) => m?,
                None => continue,
            };
            frozen.push((id, mesh));
        }
        drop(simulated);
        if frozen.iter().all(|(_, m)| m.faces.is_empty()) {
            return Err("Nothing to freeze: the surface is empty at this frame".into());
        }
        let before = self.scene.clone();
        for (id, mesh) in frozen {
            if let Some(item) = self.scene.item_mut(id) {
                item.mesh = mesh.into();
                item.common.physics = None;
            }
        }
        self.record("Freeze Particle Surface".into(), before);
        Ok(())
    }
}

fn items_arg(e: &Editor, a: &Args) -> Result<Vec<u64>> {
    match id_arg(a, "item")? {
        Some(id) if e.scene.item(id).is_some() => Ok(vec![id]),
        Some(id) => Err(format!("There is no item {id}")),
        None => Ok(e.scene.picked_items()),
    }
}

fn whole(a: &Args) -> Result<u32> {
    let v = number(a)?;
    if v.fract() != 0.0 || !(0.0..=f64::from(u32::MAX)).contains(&v) {
        return Err("value is a whole number".into());
    }
    Ok(v as u32)
}

/// `operandi.physics.surface.set attr:<name> value:<v>`'s edit.
fn surface_edit(a: &Args) -> Result<SurfaceEdit> {
    let attr = a
        .get("attr")
        .and_then(Value::as_str)
        .ok_or("attr names the setting")?;
    Ok(match attr {
        "source" => {
            let v = number(a)?;
            if v.fract() != 0.0 || v <= 0.0 {
                return Err("value is an item id".into());
            }
            SurfaceEdit::Source(v as u64)
        }
        "enable" => SurfaceEdit::Enabled(boolean(a)?),
        "radius" => SurfaceEdit::Radius(number(a)?),
        "voxelSize" => SurfaceEdit::VoxelSize(number(a)?),
        "reach" => SurfaceEdit::Reach(number(a)?),
        "smoothing" => SurfaceEdit::Smoothing(whole(a)?),
        "useSizes" => SurfaceEdit::UseSizes(boolean(a)?),
        "material" => SurfaceEdit::Material(text(a)?),
        "pointSmoothing" => SurfaceEdit::PointSmoothing(number(a)?),
        "blobShape" => {
            let word = text(a)?;
            let shape = BlobShape::from_word(&word)
                .ok_or_else(|| format!("Blob Shape is round or stretched, not {word}"))?;
            SurfaceEdit::BlobShape(shape)
        }
        "stretch" => SurfaceEdit::Stretch(number(a)?),
        "onlyValue" => {
            let name = text(a)?;
            SurfaceEdit::OnlyValue((name != "none").then_some(name))
        }
        "onlyFrom" => SurfaceEdit::OnlyFrom(number(a)?),
        "onlyTo" => SurfaceEdit::OnlyTo(number(a)?),
        other => return Err(format!("Unknown surface setting {other}")),
    })
}

/// The handler of `operandi.physics.surface.*`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let cmd = match name {
        "operandi.physics.surface.add" => SurfaceCommand::Add {
            sources: items_arg(e, a)?,
        },
        "operandi.physics.surface.set" => SurfaceCommand::Edit {
            items: items_arg(e, a)?,
            edit: surface_edit(a)?,
        },
        "operandi.physics.surface.freeze" => SurfaceCommand::Freeze {
            items: items_arg(e, a)?,
        },
        _ => return Err(format!("Unknown physics command {name}")),
    };
    Ok(Some(Command::Physics(PhysicsCommand::Surface(cmd))))
}

/// The Particle Surfaces for `operandi.physics.query`.
pub fn query(e: &Editor) -> Vec<Value> {
    e.scene
        .particle_surfaces()
        .map(|item| {
            let s = item.particle_surface().expect("filtered");
            json!({
                "item": item.id,
                "name": item.name,
                "enable": s.enabled,
                "source": s.source,
                "radius": s.radius,
                "voxelSize": s.voxel_size,
                "reach": s.reach,
                "smoothing": s.smoothing,
                "useSizes": s.use_sizes,
                "material": s.material,
                "pointSmoothing": s.point_smoothing,
                "blobShape": s.blob_shape.word(),
                "stretch": s.stretch,
                "onlyValue": s.only.as_ref().map(|o| o.value.clone()),
                "onlyFrom": s.only.as_ref().map(|o| o.from),
                "onlyTo": s.only.as_ref().map(|o| o.to),
            })
        })
        .collect()
}
