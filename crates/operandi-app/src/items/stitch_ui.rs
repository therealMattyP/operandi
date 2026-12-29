//! The Stitch Generator tab in Properties (Stitch Mesh, STM-01): what the
//! stitches are made from, their spacing, variation and variants, and
//! Freeze Stitches. Each change is one undo step (`operandi.generator.set`);
//! a field drag ends as one step too. Rows use the option-row layout of the
//! other item tabs (UIC-87, UIC-100); a setting that does nothing with the
//! others as they are is greyed with the reason (UIC-101). Stitch Holes
//! (STM-14) shows the settings of the holes' layer in the Shader Tree, and
//! changes that layer.
use crate::numeric_tab::DragValue;
use crate::option_row as row;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::duplication::generator::{self, Generator};
use operandi_core::duplication::stitch::{self, Double, Pattern, Placement, Stitch};
use operandi_core::duplication::stitch_holes;
use operandi_core::duplication::stitch_shapes::StitchShape;
use operandi_core::evaluate::Purpose;
use operandi_core::shader_tree::{NodeKind, TextureSource};

/// The largest number the fields take; a script may store more.
const MOST: f64 = 1e6;

/// What a tab's rows ask for besides a changed setting.
#[derive(Default)]
struct Asked {
    shape: Option<StitchShape>,
    freeze: bool,
    /// Stitch Holes on or off.
    holes: Option<bool>,
}

impl Operandi {
    /// The rows of Stitch Generator `item`.
    pub(crate) fn stitch_rows(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let Some(current) = item.generator.as_deref() else {
            return;
        };
        let mut next = current.clone();
        let mut asked = Asked::default();
        let (missing, count) = self.stitch_state(ui, item.id);
        let names = MeshNames::of(&self.editor.scene, current);
        let holes = stitch_holes::layer_of(&self.editor.scene, item.id).cloned();
        let mut edited = holes.clone();
        let title = current.kind.name();
        let section = ui.scope(|ui| {
            crate::form::rows::section(ui, title, false, |ui| {
                source_rows(ui, &mut next, &names, &mut asked);
                placement_rows(ui, &mut next);
                if let Some(missing) = &missing {
                    crate::form::rows::note(ui, missing);
                } else {
                    let count = operandi_core::polygon_subdivide::group_thousands(count);
                    crate::form::rows::note(ui, &format!("{count} stitches."));
                }
                ui.gated_ui(missing.as_deref(), |ui| {
                    asked.freeze = row::button(ui, "Freeze Stitches")
                        .on_hover_text("Makes one mesh of the stitches and hides the live ones")
                        .clicked();
                });
            });
            if let Some(stitch) = next.stitch.as_deref_mut() {
                crate::form::rows::section(ui, "Pattern", false, |ui| pattern_rows(ui, stitch));
            }
            crate::form::rows::section(ui, "Variation", false, |ui| variation_rows(ui, &mut next));
            crate::form::rows::section(ui, "Stitch Holes", false, |ui| {
                holes_rows(ui, edited.as_mut(), &mut asked);
            });
        });
        // UIC-301: the Properties rows open their command's guide page.
        self.help_region(
            section.response.rect.intersect(ui.clip_rect()),
            "stitchPtGen.addNew",
        );
        self.commit_generator(ui, item.id, current, &next);
        if edited != holes
            && let Some(node) = edited
        {
            self.commit_holes(ui, node);
        }
        if let Some(shape) = asked.shape {
            let key = shape.key();
            self.run_command_line(&format!(
                "operandi.stitch.shape item:{} shape:{key}",
                item.id
            ));
        }
        if asked.freeze {
            self.run_command_line(&format!("stitchPtGen.freeze item:{}", item.id));
        }
        if let Some(on) = asked.holes {
            let word = if on { "addEyes" } else { "remEyes" };
            self.run_command_line(&format!("stitchPtGen.{word} item:{}", item.id));
        }
    }

    /// Changes the holes' layer; a field drag is one undo step, as in
    /// [`Self::commit_generator`].
    fn commit_holes(&mut self, ui: &Ui, node: operandi_core::shader_tree::Node) {
        let held = ui.input(|i| i.pointer.primary_down());
        let slot = Id::new("stitch-holes-drag");
        let continuing = held && ui.data(|d| d.get_temp(slot)) == Some(self.fold_serial);
        self.replace_layer(node, continuing);
        ui.data_mut(|d| d.insert_temp(slot, self.fold_serial));
    }

    /// What stitch item `id` still needs, and how many stitches it makes,
    /// worked out again only when the scene changed.
    fn stitch_state(&self, ui: &Ui, id: u64) -> (Option<String>, u64) {
        type Known = (
            (u64, u64, operandi_core::time_tick::Tick),
            (Option<String>, u64),
        );
        let scene = &self.editor.scene;
        let at = (id, scene.items.stamp(), scene.time.current);
        let slot = Id::new("stitch-state");
        if let Some((was, state)) = ui.data(|d| d.get_temp::<Known>(slot))
            && was == at
        {
            return state;
        }
        let shown = (self.editor).before_replicators(Purpose::Display { base_edit: None });
        let made = shown.item(id).and_then(|i| i.generator.as_deref());
        let state = (
            made.and_then(|g| stitch::missing(&shown, g)),
            generator::generated_count(&shown, id),
        );
        ui.data_mut(|d| d.insert_temp::<Known>(slot, (at, state.clone())));
        state
    }
}

/// The names the pickers list.
struct MeshNames {
    /// Every mesh, "(none)" (id 0) first.
    meshes: Vec<(u64, String)>,
    /// The Curve Source's edge selection sets.
    edges: Vec<String>,
}

impl MeshNames {
    fn of(scene: &operandi_core::Scene, g: &Generator) -> Self {
        let meshes = (scene.items.iter())
            .filter(|i| i.is_mesh() && i.environment.is_none())
            .map(|i| (i.id, i.name.clone()));
        let edges = scene.item(g.source).map_or_else(Vec::new, |i| {
            operandi_core::selection_sets::set_names(&i.mesh, operandi_core::SetKind::Edge)
        });
        Self {
            meshes: std::iter::once((0, "(none)".to_string()))
                .chain(meshes)
                .collect(),
            edges,
        }
    }
}

/// A number row; whether it was changed.
fn number(ui: &mut Ui, label: &str, field: DragValue<'_>, hover: &str) -> bool {
    ui.horizontal(|ui| {
        row::label(ui, label);
        row::fill(ui, |ui| ui.add(field).on_hover_text(hover)).changed()
    })
    .inner
}

fn percent(value: &mut f64) -> DragValue<'_> {
    DragValue::new(value)
        .range(0.0..=MOST)
        .speed(0.5)
        .suffix(" %")
}

fn metres(value: &mut f64) -> DragValue<'_> {
    DragValue::new(value).speed(0.0005).suffix(" m")
}

fn degrees(value: &mut f64) -> DragValue<'_> {
    DragValue::new(value).speed(0.5).suffix("°")
}

fn mesh_row(ui: &mut Ui, label: &str, value: &mut u64, names: &MeshNames, hover: &str) {
    let options: Vec<(u64, &str)> = (names.meshes.iter())
        .map(|(id, name)| (*id, name.as_str()))
        .collect();
    row::choice(ui, label, label, value, &options)
        .response
        .on_hover_text(hover);
}

fn source_rows(ui: &mut Ui, next: &mut Generator, names: &MeshNames, asked: &mut Asked) {
    let was = next.source;
    mesh_row(
        ui,
        "Curve Source",
        &mut next.source,
        names,
        "The mesh with the curves, or the edges, to stitch along",
    );
    let changed = next.source != was;
    let Some(stitch) = next.stitch.as_deref_mut() else {
        return;
    };
    if changed {
        // The sets listed below were the old mesh's.
        stitch.edges = None;
    }
    let mut sets: Vec<(Option<String>, &str)> = vec![(None, "Its curves")];
    sets.extend((names.edges.iter()).map(|n| (Some(n.clone()), n.as_str())));
    if let Some(gone) = stitch.edges.clone().filter(|n| !names.edges.contains(n)) {
        sets.push((Some(gone), "(missing set)"));
    }
    row::choice(ui, "stitch-along", "Along", &mut stitch.edges, &sets)
        .response
        .on_hover_text("The curves in the mesh, or the edges of one of its edge selection sets");
    mesh_row(
        ui,
        "Alignment Mesh",
        &mut stitch.surface,
        names,
        "The mesh the stitches rest on, as it looks when smoothed",
    );
    mesh_row(
        ui,
        "Stitch Mesh",
        &mut stitch.mesh,
        names,
        "One stitch: along Y, Z up. Its longest side is the stitch's length",
    );
    asked.shape = row::dropdown(ui, "stitch-shape", "Stitch Shape", "Add…", |ui| {
        (StitchShape::ALL.into_iter())
            .filter(|shape| ui.selectable_label(false, shape.label()).clicked())
            .last()
    })
    .inner;
}

fn placement_rows(ui: &mut Ui, next: &mut Generator) {
    let spacing = &mut next.spacing;
    let Some(stitch) = next.stitch.as_deref_mut() else {
        return;
    };
    let modes = Placement::ALL.map(|m| (m, m.label()));
    row::choice(
        ui,
        "stitch-placement",
        "Placement Mode",
        &mut stitch.placement,
        &modes,
    )
    .response
    .on_hover_text(
        "Stitch Size: end to end. Stitch Count: evenly along each curve. Spacing Distance: \
         a fixed distance apart. Stitches Per Inch: Stitch Count of them in each inch",
    );
    let mode = stitch.placement;
    let counted = matches!(mode, Placement::StitchCount | Placement::StitchesPerInch);
    let why = (!counted).then_some("Used by Stitch Count and Stitches Per Inch");
    ui.gated_ui(why, |ui| {
        let most = operandi_core::replicator::MAX_COPIES as u32;
        number(
            ui,
            "Stitch Count",
            DragValue::new(&mut stitch.count).range(1..=most).speed(0.2),
            "Stitches along each curve, or in each inch of it",
        );
    });
    let why = (mode != Placement::SpacingDistance).then_some("Used by Spacing Distance");
    ui.gated_ui(why, |ui| {
        let field = DragValue::new(spacing).range(0.0..=MOST).speed(0.001);
        number(
            ui,
            "Stitch Spacing",
            field.suffix(" m"),
            "Distance from one stitch to the next, from the curve's start",
        );
    });
    let why = if mode != Placement::StitchSize {
        Some("Used by Stitch Size")
    } else {
        matches!(stitch.pattern, Pattern::Cross | Pattern::V)
            .then_some("Cross and V stitches always meet end to end")
    };
    ui.gated_ui(why, |ui| {
        number(
            ui,
            "Stitch Gap Scale",
            percent(&mut stitch.gap_scale),
            "The step from one stitch to the next, as a share of its length",
        );
    });
    number(
        ui,
        "Surface Offset",
        metres(&mut stitch.offset),
        "Pushes the stitches into the surface; negative lifts them off it",
    );
}

fn pattern_rows(ui: &mut Ui, stitch: &mut Stitch) {
    let double = stitch.double.is_some();
    // Baseball has its own two lines (STM-04), so it isn't offered.
    let patterns: Vec<(Pattern, &str)> = (Pattern::ALL.into_iter())
        .filter(|p| !(double && *p == Pattern::Baseball))
        .map(|p| (p, p.label()))
        .collect();
    row::choice(
        ui,
        "stitch-pattern",
        "Stitches",
        &mut stitch.pattern,
        &patterns,
    )
    .response
    .on_hover_text(if double {
        "How the stitches are turned. Baseball stitches can't be Double"
    } else {
        "How the stitches are turned"
    });
    let straight = stitch.pattern == Pattern::Straight;
    ui.gated_ui(
        straight.then_some("Straight stitches aren't turned"),
        |ui| {
            number(
                ui,
                "Rotation",
                degrees(&mut stitch.turn),
                "How far the stitches are turned from the curve, each set its own way",
            );
        },
    );
    if stitch.pattern == Pattern::Cross {
        for (label, inset) in ["Stitch 1 Inset", "Stitch 2 Inset"]
            .into_iter()
            .zip(&mut stitch.insets)
        {
            number(
                ui,
                label,
                metres(inset),
                "Pushes this set further into the surface, so the two don't share a height",
            );
        }
    }
    let baseball = stitch.pattern == Pattern::Baseball;
    ui.gated_ui(baseball.then_some(stitch::BASEBALL_DOUBLE), |ui| {
        let mut on = double;
        row::check(ui, "Double", &mut on)
            .on_hover_text("A line of stitches on each side of the curve");
        if on != double {
            stitch.double = on.then(Double::default);
        }
        if let Some(d) = &mut stitch.double {
            number(
                ui,
                "Stitch Radius",
                metres(&mut d.radius),
                "Distance from the curve to the line on each side",
            );
            row::check(ui, "Remove Central Curve", &mut d.remove_center)
                .on_hover_text("Leaves out the line on the curve itself");
            row::check(ui, "Positive Side", &mut d.positive)
                .on_hover_text("The line on the left, seen from above along the curve");
            row::check(ui, "Negative Side", &mut d.negative).on_hover_text("The line on the right");
        }
    });
}

fn variation_rows(ui: &mut Ui, next: &mut Generator) {
    number(
        ui,
        "Random Seed",
        DragValue::new(&mut next.seed).speed(1.),
        "The same seed repeats the same variation",
    );
    let Some(stitch) = next.stitch.as_deref_mut() else {
        return;
    };
    number(
        ui,
        "Placement",
        percent(&mut stitch.vary_placement),
        "How far stitches slide along the curve, as a share of one step",
    );
    number(
        ui,
        "Rotation",
        degrees(&mut stitch.vary_rotation).range(0.0..=MOST),
        "How far stitches turn either way on the surface",
    );
    number(
        ui,
        "Scale",
        percent(&mut stitch.vary_scale),
        "How much stitches grow or shrink",
    );
}

/// STM-14's settings, of the holes' layer `node` once there is one.
fn holes_rows(ui: &mut Ui, node: Option<&mut operandi_core::shader_tree::Node>, asked: &mut Asked) {
    let had = node.is_some();
    let mut on = had;
    row::check(ui, "Stitch Holes", &mut on).on_hover_text(
        "A small soft dot at both ends of every stitch, pressed into any surface it touches",
    );
    asked.holes = (on != had).then_some(on);
    let Some(node) = node else {
        return;
    };
    let mut opacity = node.layer.opacity * 100.;
    let NodeKind::Texture(texture) = &mut node.kind else {
        return;
    };
    if let TextureSource::StitchHoles(holes) = &mut texture.source {
        number(
            ui,
            "Hole Size",
            metres(&mut holes.size).range(0.0..=MOST),
            "How wide each hole is",
        );
    }
    let field = percent(&mut opacity).range(0.0..=100.0);
    if number(ui, "Opacity", field, "How deep or dark the holes are") {
        node.layer.opacity = opacity / 100.;
    }
    let effects = stitch_holes::EFFECTS.map(|e| (e, e.label()));
    row::choice(
        ui,
        "stitch-holes-effect",
        "Effect",
        &mut texture.effect,
        &effects,
    )
    .response
    .on_hover_text(
        "Bump: looks dented. Diffuse Amount: darker, not on Principled. Displacement: the surface moves in",
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::Role;
    use operandi_core::item_list::AddItemKind;

    /// Properties for an empty Stitch Generator says what to pick, greys
    /// what does nothing yet, and a pick is one undo step.
    #[test]
    fn the_tab_shows_its_rows_and_what_is_missing() {
        let mut a = Operandi::empty();
        a.run(Command::AddItem(AddItemKind::StitchGenerator));
        let item = a.editor.scene.active().unwrap().clone();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut labels = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(360., 1600.))),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| a.stitch_rows(ui, &item));
            });
            let nodes = out.platform_output.accesskit_update.unwrap().nodes;
            labels = (nodes.iter())
                .filter(|(_, n)| n.role() == Role::Button || n.role() == Role::Label)
                .filter_map(|(_, n)| n.label().or(n.value()).map(str::to_owned))
                .collect();
        }
        for want in [
            "Freeze Stitches",
            "Alignment Mesh",
            "Stitch Gap Scale",
            "Random Seed",
        ] {
            assert!(labels.iter().any(|l| l == want), "{want}: {labels:?}");
        }
        assert!(
            labels.iter().any(|l| l.contains("Curve Source: a mesh")),
            "{labels:?}"
        );
        // Drawing the rows changes nothing.
        assert_eq!(a.editor.scene.active().unwrap(), &item);
    }

    /// Stitch Holes: the switch adds the layer, its settings are the
    /// layer's, and one drag of a setting is one undo step.
    #[test]
    fn the_holes_settings_are_their_layers() {
        let mut a = Operandi::empty();
        a.run(Command::AddItem(AddItemKind::StitchGenerator));
        let id = a.editor.scene.selection.item.unwrap();
        a.run_command_line(&format!("stitchPtGen.addEyes item:{id}"));
        let layer = |a: &Operandi| stitch_holes::layer_of(&a.editor.scene, id).cloned();
        let steps = a.editor.history.undo.len();
        let ctx = egui::Context::default();
        a.fold_serial = 7;
        for (frame, opacity) in [0.1, 0.2, 0.3].into_iter().enumerate() {
            let mut input = egui::RawInput::default();
            if frame == 0 {
                input.events.push(egui::Event::PointerButton {
                    pos: pos2(5., 5.),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                });
            }
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut node = layer(&a).unwrap();
                    node.layer.opacity = opacity;
                    a.commit_holes(ui, node);
                });
            });
        }
        assert_eq!(layer(&a).unwrap().layer.opacity, 0.3);
        assert_eq!(a.editor.history.undo.len(), steps + 1);
        a.run(Command::Undo);
        assert_eq!(
            layer(&a).unwrap().layer.opacity,
            stitch_holes::DEFAULT_OPACITY
        );
    }

    /// Item > Stitch Mesh and the tab's buttons go through the commands.
    #[test]
    fn a_shape_and_a_changed_row_are_one_step_each() {
        let mut a = Operandi::empty();
        a.run(Command::AddItem(AddItemKind::StitchGenerator));
        let id = a.editor.scene.selection.item.unwrap();
        let steps = a.editor.history.undo.len();
        a.run_command_line(&format!("operandi.stitch.shape item:{id} shape:flat"));
        assert_eq!(a.editor.history.undo.len(), steps + 1);
        let current = a.editor.scene.item(id).unwrap().generator.clone().unwrap();
        let mut next = current.clone();
        next.stitch.as_mut().unwrap().pattern = Pattern::V;
        a.execute_instancer_settings("operandi.generator.set", id, &*next);
        assert_eq!(a.editor.history.undo.len(), steps + 2);
        assert_eq!(a.editor.scene.item(id).unwrap().generator, Some(next));
    }
}
