//! Particle Surface in the app (physics stage 11, app side): the Particle
//! Surface tab of a surface item, and Add Particle Surface on the tabs of
//! the items it can wrap. The surface itself shows through the evaluated
//! scene like any mesh, so there is nothing extra to draw.
//!
//! Every edit goes through `Command::Physics(PhysicsCommand::Surface)`,
//! the same operations `operandi.physics.surface.*` run (UIC-225).
//! Labels and defaults are provisional (PHYS-Q22).
use crate::physics_force_ui::RowLights;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_surface::{
    BlobShape, POINT_SMOOTHING_RANGE, ParticleSurface, REACH_RANGE, SIZE_RANGE, SMOOTHING_LIMIT,
    STRETCH_RANGE, SurfaceEdit,
};
use operandi_core::physics_surface_commands::SurfaceCommand;

/// The Properties tab of a Particle Surface.
pub(crate) const SURFACE_TAB: &str = "Particle Surface";
/// Why Stretch is grey (UIC-92).
const ROUND_HAS_NO_STRETCH: &str = "Only Stretched blobs stretch";

impl Operandi {
    /// The Particle Surface tab (UIC-100..124 rows).
    pub(crate) fn particle_surface_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        let Some(old) = item.particle_surface().cloned() else {
            return;
        };
        // Particles and material bodies first: they are what it is for.
        let mut candidates: Vec<&operandi_core::Item> = (self.editor.scene.items.iter())
            .filter(|i| i.id != item.id && i.can_be_surface_source())
            .collect();
        candidates.sort_by_key(|i| !i.shows_simulated_points());
        let mut sources: Vec<(Option<u64>, String)> = candidates
            .into_iter()
            .map(|i| (Some(i.id), i.name.clone()))
            .collect();
        if old
            .source
            .is_none_or(|s| self.editor.scene.item(s).is_none())
        {
            sources.insert(0, (old.source, "(none)".into()));
        }
        let mut materials = self.editor.scene.material_names();
        if !materials.contains(&old.material) {
            materials.push(old.material.clone());
        }
        let choices = Choices { sources, materials };
        let mut next = old.clone();
        // UIC-112: each row that is a channel shows its key light
        // (physics/*_channels.rs).
        let light = |names: &[&str], changed: bool| self.physics_row_light(names, changed);
        crate::form::rows::section(ui, "Surface", false, |ui| {
            surface_rows(ui, item.id, &mut next, &choices, &light);
        });
        crate::form::rows::section(ui, "Shape", false, |ui| {
            shape_rows(ui, &mut next, &light);
        });
        crate::form::rows::section(ui, "Blobs", false, |ui| {
            blob_rows(ui, item.id, &mut next, &light);
        });
        self.only_where_rows(
            ui,
            item.id,
            &mut next.only,
            "a value's name; empty wraps all",
        );
        if crate::option_row::button(ui, "Freeze Surface")
            .on_hover_text(
                "Make the surface at this frame the mesh's own and stop following the particles",
            )
            .clicked()
        {
            self.run(Command::Physics(PhysicsCommand::Surface(
                SurfaceCommand::Freeze {
                    items: self.editor.scene.picked_items(),
                },
            )));
            return;
        }
        if let Some(edit) = surface_change(&old, &next) {
            self.run(Command::Physics(PhysicsCommand::Surface(
                SurfaceCommand::Edit {
                    items: self.editor.scene.picked_items(),
                    edit,
                },
            )));
        }
        if let Some(why) = self.editor.scene.particle_surface_problem(item.id) {
            ui.colored_label(ui.visuals().error_fg_color, why);
        }
    }

    /// The Add Particle Surface button on the tabs of what it can wrap
    /// (Particles, Material Body).
    pub(crate) fn add_particle_surface_button(&mut self, ui: &mut Ui) {
        if crate::option_row::button(ui, "Add Particle Surface")
            .on_hover_text(
                "Add a mesh that wraps these particles in a smooth, closed surface at every frame",
            )
            .clicked()
        {
            self.run(Command::Physics(PhysicsCommand::Surface(
                SurfaceCommand::Add {
                    sources: self.editor.scene.picked_items(),
                },
            )));
        }
    }
}

/// Add Particle Surface and Freeze Surface's answers (UIC-03): greyed,
/// with the reason, without the `physics` feature or when nothing they
/// act on is selected (`physics_ui::physics_answers` calls it).
pub(crate) fn surface_answers(r: &mut crate::command_handlers::Commands) {
    use operandi_core::command_runtime::CommandState;
    fn state(a: &Operandi, test: fn(&operandi_core::Item) -> bool, none: &str) -> CommandState {
        let scene = &a.editor.scene;
        let any = (scene.picked_items().iter())
            .filter_map(|&id| scene.item(id))
            .any(test);
        let why = if !cfg!(feature = "physics") {
            Some("This build of Operandi has no physics")
        } else {
            (!any).then_some(none)
        };
        CommandState {
            unavailable: why.map(str::to_owned),
            on: false,
            title: None,
        }
    }
    r.answer("operandi.physics.surface.add", |a, _| {
        state(
            a,
            |i| i.can_be_surface_source(),
            "Select Particles, a liquid, sand or a mesh",
        )
    })
    .unwrap_or_else(|e| panic!("{e}"));
    r.answer("operandi.physics.surface.freeze", |a, _| {
        state(a, |i| i.is_particle_surface(), "Select a Particle Surface")
    })
    .unwrap_or_else(|e| panic!("{e}"));
}

fn distance(ui: &mut Ui, label: &str, value: &mut f64, tip: &str) {
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(0.001)
                .range(SIZE_RANGE.0..=SIZE_RANGE.1)
                .distance(),
        )
        .on_hover_text(tip);
    });
}

/// What the Surface section picks from: the sources and the materials.
struct Choices {
    sources: Vec<(Option<u64>, String)>,
    materials: Vec<String>,
}

/// Enable, Source, Material.
fn surface_rows(
    ui: &mut Ui,
    id: u64,
    next: &mut ParticleSurface,
    choices: &Choices,
    light: RowLights,
) {
    let new = ParticleSurface::default();
    light(&["surfaceEnable"], next.enabled != new.enabled);
    crate::option_row::check(ui, "Enable", &mut next.enabled)
        .on_hover_text("Off shows the mesh's own polygons instead of the surface");
    let sources: Vec<(Option<u64>, &str)> = (choices.sources.iter())
        .map(|(i, n)| (*i, n.as_str()))
        .collect();
    crate::option_row::choice(
        ui,
        &format!("surface-source-{id}"),
        "Source",
        &mut next.source,
        &sources,
    )
    .response
    .on_hover_text("The Particles item, liquid, sand or mesh whose points the surface wraps");
    let materials: Vec<(String, &str)> = (choices.materials.iter())
        .map(|m| (m.clone(), m.as_str()))
        .collect();
    crate::option_row::choice(
        ui,
        &format!("surface-material-{id}"),
        "Material",
        &mut next.material,
        &materials,
    )
    .response
    .on_hover_text("The material the surface's polygons get");
}

/// Particle Radius, Use Particle Size, Voxel Size, Reach, Smoothing.
fn shape_rows(ui: &mut Ui, next: &mut ParticleSurface, light: RowLights) {
    let new = ParticleSurface::default();
    light(&["surfaceRadius"], next.radius != new.radius);
    distance(
        ui,
        "Particle Radius",
        &mut next.radius,
        "How big a lone particle's ball is",
    );
    light(&["surfaceUseSizes"], next.use_sizes != new.use_sizes);
    crate::option_row::check(ui, "Use Particle Size", &mut next.use_sizes)
        .on_hover_text("Each particle's own size scales its radius");
    light(&["surfaceVoxelSize"], next.voxel_size != new.voxel_size);
    distance(
        ui,
        "Voxel Size",
        &mut next.voxel_size,
        "The grid the surface is built on: smaller is finer and slower (half the size, about eight times the work)",
    );
    light(&["surfaceReach"], next.reach != new.reach);
    crate::option_row::field_row(ui, "Reach", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.reach)
                .speed(0.01)
                .range(REACH_RANGE.0..=REACH_RANGE.1)
                .max_decimals(2)
                .suffix("×"),
        )
        .on_hover_text("How far each particle pulls the surface, times its radius: more joins particles farther apart into one sheet");
    });
    light(&["surfaceSmoothing"], next.smoothing != new.smoothing);
    crate::option_row::field_row(ui, "Smoothing", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.smoothing)
                .speed(0.1)
                .range(0..=SMOOTHING_LIMIT),
        )
        .on_hover_text("Smoothing passes over the finished surface; they keep its volume");
    });
}

/// Point Smoothing, Blob Shape, Stretch (PHYS-Q52).
fn blob_rows(ui: &mut Ui, id: u64, next: &mut ParticleSurface, light: RowLights) {
    let new = ParticleSurface::default();
    light(
        &["surfacePointSmoothing"],
        next.point_smoothing != new.point_smoothing,
    );
    crate::option_row::field_row(ui, "Point Smoothing", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.point_smoothing)
                .speed(0.01)
                .range(POINT_SMOOTHING_RANGE.0..=POINT_SMOOTHING_RANGE.1)
                .max_decimals(2),
        )
        .on_hover_text("Moves each particle towards its neighbours before meshing: 0 keeps the grain of single particles, 1 smooths it away. A lone drop stays where it is");
    });
    light(&["surfaceBlobShape"], next.blob_shape != new.blob_shape);
    crate::option_row::choice(
        ui,
        &format!("surface-blob-shape-{id}"),
        "Blob Shape",
        &mut next.blob_shape,
        &[(BlobShape::Round, "Round"), (BlobShape::Stretched, "Stretched")],
    )
    .response
    .on_hover_text("Stretched shapes each particle's blob like its neighbours spread: thin sheets and threads stay smooth instead of beading");
    light(&["surfaceStretch"], next.stretch != new.stretch);
    let round = next.blob_shape == BlobShape::Round;
    ui.gated_ui(round.then_some(ROUND_HAS_NO_STRETCH), |ui| {
        crate::option_row::field_row(ui, "Stretch", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.stretch)
                    .speed(0.01)
                    .range(STRETCH_RANGE.0..=STRETCH_RANGE.1)
                    .max_decimals(2)
                    .suffix("×"),
            )
            .on_hover_text("How much longer than wide a stretched blob may get");
        });
    });
}

/// The one setting the tab changed this frame, as an edit.
fn surface_change(old: &ParticleSurface, new: &ParticleSurface) -> Option<SurfaceEdit> {
    let source = match new.source {
        Some(s) if old.source != new.source => Some(SurfaceEdit::Source(s)),
        _ => None,
    };
    let edits = [
        (old.enabled != new.enabled).then_some(SurfaceEdit::Enabled(new.enabled)),
        source,
        (old.radius != new.radius).then_some(SurfaceEdit::Radius(new.radius)),
        (old.use_sizes != new.use_sizes).then_some(SurfaceEdit::UseSizes(new.use_sizes)),
        (old.voxel_size != new.voxel_size).then_some(SurfaceEdit::VoxelSize(new.voxel_size)),
        (old.reach != new.reach).then_some(SurfaceEdit::Reach(new.reach)),
        (old.smoothing != new.smoothing).then_some(SurfaceEdit::Smoothing(new.smoothing)),
        (old.material != new.material).then(|| SurfaceEdit::Material(new.material.clone())),
        (old.point_smoothing != new.point_smoothing)
            .then_some(SurfaceEdit::PointSmoothing(new.point_smoothing)),
        (old.blob_shape != new.blob_shape).then_some(SurfaceEdit::BlobShape(new.blob_shape)),
        (old.stretch != new.stretch).then_some(SurfaceEdit::Stretch(new.stretch)),
        match (&old.only, &new.only) {
            (a, b) if a.as_ref().map(|f| &f.value) != b.as_ref().map(|f| &f.value) => {
                Some(SurfaceEdit::OnlyValue(b.as_ref().map(|f| f.value.clone())))
            }
            (Some(a), Some(b)) if a.from != b.from => Some(SurfaceEdit::OnlyFrom(b.from)),
            (Some(a), Some(b)) if a.to != b.to => Some(SurfaceEdit::OnlyTo(b.to)),
            _ => None,
        },
    ];
    edits.into_iter().flatten().next()
}
