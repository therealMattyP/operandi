//! Stitch Mesh Setup (`operandi.stitch.setup`, spec STM-17): asks for the
//! stitch and where its curves come from (UIC-80..99). The mesh the
//! stitches rest on is the selected one. OK runs a `stitchPtGen.addNew`
//! line with the dialog's values, so the record replays them (UIC-224).
//!
//! Start values and lists are as seen in the reference (STM-17, STM-19).
//! Unconfirmed, in [`rows`] so they are easy to change: Curve Type and
//! Existing Curve Mesh are greyed for the two edge sources too, where
//! neither does anything (UIC-92).
use crate::*;
use create_tools::curve_hands_on::CurveDialog;
use draw_tools::DrawKind;
use operandi_core::duplication::stitch_item::only_curves;
use operandi_core::duplication::stitch_shapes::StitchShape;

pub(crate) const VERB: &str = "operandi.stitch.setup";
const TITLE: &str = "Stitch Mesh Setup";

/// Curve Source's choices in the spec's order, with `addNew`'s word.
const SOURCES: [(&str, &str); 4] = [
    ("Selected Edges (Procedural)", "edges"),
    ("Selected Edges (Unlinked)", "unlinked"),
    ("New Mesh", NEW),
    ("Existing Mesh", EXISTING),
];
const NEW: &str = "new";
const EXISTING: &str = "curves";
/// Curve Source until one is remembered: New Mesh.
const FIRST_SOURCE: usize = 2;

/// Curve Type's choices: the tool that starts on the new curve mesh.
const TYPES: [DrawKind; 2] = [DrawKind::Curve, DrawKind::Bezier];
/// Curve Type until one is remembered: Bezier.
const FIRST_TYPE: usize = 1;

/// The Stitch Mesh last picked is remembered by its name, as the list's
/// places change with the scene.
const LAST_STITCH: &str = "stitch_name";
fn last_stitch() -> form::Row {
    form::Row::text(LAST_STITCH, "Stitch Mesh", "")
}

/// The open dialog and the meshes its lists name, in order.
pub(crate) struct StitchSetup {
    pub form: form::Dialog,
    meshes: Vec<(u64, String)>,
}

/// The scene's meshes by id and name, and which rows start on which.
struct Offered {
    meshes: Vec<(u64, String)>,
    /// The second selected mesh that isn't curves: the stitch.
    stitch: Option<u64>,
    /// The selected mesh of curves.
    curves: Option<u64>,
}

impl Offered {
    fn of(scene: &operandi_core::Scene) -> Self {
        let meshes: Vec<(u64, String)> = (scene.items.iter())
            .filter(|i| i.is_mesh() && i.environment.is_none())
            .map(|i| (i.id, i.name.clone()))
            .collect();
        let picked: Vec<u64> = (scene.picked_items().into_iter())
            .filter(|id| meshes.iter().any(|(m, _)| m == id))
            .collect();
        let (curves, others): (Vec<u64>, Vec<u64>) =
            picked.into_iter().partition(|&id| only_curves(scene, id));
        Self {
            meshes,
            stitch: others.get(1).copied(),
            curves: curves.first().copied(),
        }
    }

    /// The place of mesh `id` in a list with `before` entries above the
    /// meshes; the first entry when there is none.
    fn place(&self, id: Option<u64>, before: usize) -> usize {
        let at = self.meshes.iter().position(|(m, _)| Some(*m) == id);
        at.map_or(0, |at| before + at)
    }
}

/// Holds while Curve Source is the choice run as `word`.
fn when_source(word: &str) -> form::When {
    let at = SOURCES.iter().position(|(_, w)| *w == word);
    form::When::ChoiceIn("source", at.into_iter().collect())
}

/// STM-17's rows, without the two preset fields. `last` is the name of the
/// Stitch Mesh picked last.
fn rows(offered: &Offered, last: &str) -> Vec<form::Row> {
    use form::Row;
    let names = || offered.meshes.iter().map(|(_, name)| name.as_str());
    let shapes = StitchShape::ALL.map(StitchShape::label);
    let stitches: Vec<&str> = shapes.into_iter().chain(names()).collect();
    let curves: Vec<&str> = ["(none)"].into_iter().chain(names()).collect();
    let stitch = match offered.stitch {
        Some(_) => offered.place(offered.stitch, shapes.len()),
        None => stitches.iter().position(|s| *s == last).unwrap_or(0),
    };
    vec![
        Row::choice(
            "stitch",
            "Stitch Mesh",
            &stitches,
            stitch,
        )
        .fresh()
        .tip("One stitch to lay along the curves: a built-in shape, or a mesh of your own"),
        Row::choice(
            "source",
            "Curve Source",
            &SOURCES.map(|(label, _)| label),
            FIRST_SOURCE,
        )
        .tip(
            "Procedural: follows the selected edges as the mesh changes. Unlinked: one smooth curve made from them. New Mesh: an empty mesh to draw curves in",
        ),
        Row::choice("type", "Curve Type", &TYPES.map(|t| t.label()), FIRST_TYPE)
            .when(when_source(NEW))
            .tip("The tool to draw the new curves with. Used by New Mesh"),
        Row::choice(
            "existing",
            "Existing Curve Mesh",
            &curves,
            offered.place(offered.curves, 1),
        )
        .fresh()
        .when(when_source(EXISTING))
        .tip("The mesh with the curves. Set Curve Source to Existing Mesh to pick one"),
    ]
}

/// The line the dialog's values run.
fn line(values: &form::Values, meshes: &[(u64, String)]) -> String {
    let (_, along) = SOURCES[values.choice("source").min(SOURCES.len() - 1)];
    let mut line = format!("stitchPtGen.addNew along:{along}");
    let picked = values.choice("stitch");
    if let Some(shape) = StitchShape::ALL.get(picked) {
        line += &format!(" shape:{}", shape.key());
    } else if let Some((id, _)) = meshes.get(picked - StitchShape::ALL.len()) {
        line += &format!(" stitch:{id}");
    }
    let source = values.choice("existing").checked_sub(1);
    if along == EXISTING
        && let Some((id, _)) = source.and_then(|at| meshes.get(at))
    {
        line += &format!(" source:{id}");
    }
    line
}

impl Operandi {
    /// `operandi.stitch.setup`: opens the dialog on the selected mesh.
    pub(crate) fn stitch_setup(&mut self) {
        if self.curve_dialog.is_some() || self.has_modal() {
            self.status = format!("Close the open dialog before {TITLE}");
            return;
        }
        let scene = &self.editor.scene;
        let a_mesh = |id: u64| scene.item(id).is_some_and(|i| i.is_mesh());
        if !scene.picked_items().into_iter().any(a_mesh) {
            let why = "Select the mesh to stitch on first".to_owned();
            self.last_failure = Some(why.clone());
            self.status = why;
            return;
        }
        let offered = Offered::of(scene);
        let last = self.dialog_memory.values(TITLE, &[last_stitch()]);
        let rows = rows(&offered, last.text(LAST_STITCH));
        self.curve_dialog = Some(CurveDialog::StitchSetup(StitchSetup {
            form: self.form_dialog(TITLE, rows),
            meshes: offered.meshes,
        }));
    }

    /// One frame of the open dialog. A refused OK keeps it open with the
    /// reason.
    pub(crate) fn stitch_setup_frame(&mut self, ctx: &Context, mut setup: StitchSetup) {
        match self.show_form(ctx, &mut setup.form) {
            form::Outcome::Cancel => {
                self.history.dialog_source = None;
                self.status = format!("{TITLE} canceled; nothing changed");
            }
            form::Outcome::Ok => {
                let line = line(&setup.form.values, &setup.meshes);
                if self.execute_dialog_line(&line).is_err() {
                    setup.form.error = Some(self.status.clone());
                    self.curve_dialog = Some(CurveDialog::StitchSetup(setup));
                    return;
                }
                self.remember_setup(&setup);
                let values = &setup.form.values;
                if SOURCES[values.choice("source")].1 == NEW {
                    self.draw_stitch_curve(TYPES[values.choice("type")]);
                }
            }
            _ => self.curve_dialog = Some(CurveDialog::StitchSetup(setup)),
        }
    }

    /// Keeps the dialog's values for the next time (UIC-95).
    fn remember_setup(&mut self, setup: &StitchSetup) {
        let picked = setup.form.values.choice("stitch");
        let shapes = StitchShape::ALL.iter().map(|s| s.label());
        let names = setup.meshes.iter().map(|(_, name)| name.as_str());
        if let Some(name) = shapes.chain(names).nth(picked) {
            let mut stitch = form::Values::default();
            stitch.set(LAST_STITCH, form::Value::Text(name.to_owned()));
            (self.dialog_memory).remember(TITLE, &[last_stitch()], &stitch);
        }
        self.remember_form(&setup.form);
    }

    /// Starts curve tool `kind` on the new, selected curve mesh, held to
    /// the meshes behind it (STM-19).
    fn draw_stitch_curve(&mut self, kind: DrawKind) {
        if self.editor.background_constraint.is_none() {
            self.const_bg_set("on");
        }
        self.activate_draw(kind);
        if let Some(curves) = self.editor.scene.active() {
            self.status = format!("Draw a curve in {}; the stitches follow it", curves.name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{draw, key};

    /// A selected box, and the dialog opened on it from the menu.
    fn open() -> Operandi {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        let mesh = operandi_core::Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 0).unwrap();
        let item = a.editor.scene.active_mut().unwrap();
        item.mesh = mesh.into();
        item.name = "Sofa".into();
        a.execute_from(operandi_core::Source::Button, VERB);
        assert!(a.curve_dialog.is_some(), "{}", a.status);
        a
    }

    fn choose(a: &mut Operandi, row: &str, to: usize) {
        let Some(CurveDialog::StitchSetup(setup)) = a.curve_dialog.as_mut() else {
            panic!("no dialog: {}", a.status);
        };
        setup.form.values.set(row, form::Value::Choice(to));
    }

    fn press(a: &mut Operandi, which: Key) {
        let ctx = Context::default();
        let size = vec2(1400., 900.);
        draw(a, &ctx, size, vec![]);
        draw(a, &ctx, size, vec![key(which)]);
    }

    fn named(a: &Operandi, name: &str) -> bool {
        a.editor.scene.items.iter().any(|i| i.name == name)
    }

    #[test]
    fn ok_adds_stitches_and_selects_the_new_curve_mesh() {
        let mut a = open();
        let before = a.editor.scene.clone();
        press(&mut a, Key::Escape);
        assert!(a.curve_dialog.is_none());
        assert_eq!(a.editor.scene, before, "Cancel changes nothing");
        a.execute(VERB);
        let steps = a.editor.history.undo.len();
        press(&mut a, Key::Enter);
        assert!(a.curve_dialog.is_none(), "{}", a.status);
        assert_eq!(a.editor.history.undo.len(), steps + 1);
        assert!(named(&a, "Sofa_StitchItem"));
        let active = a.editor.scene.active().unwrap();
        assert_eq!(active.name, "Sofa_CurveSource");
        assert!(a.status.contains("Draw a curve"), "{}", a.status);
        // STM-19: Bezier's tool, held to the sofa.
        let kind = a.draw.as_ref().map(|d| d.kind);
        assert_eq!(kind, Some(DrawKind::Bezier));
        assert!(a.editor.background_constraint.is_some());
        let last = a.dialog_memory.values(TITLE, &[last_stitch()]);
        assert_eq!(last.text(LAST_STITCH), StitchShape::ALL[0].label());
        let records = &a.editor.history.undo.last().unwrap().records.0;
        let ran = "stitchPtGen.addNew along:new shape:thread";
        assert!(records[0].line.contains(ran), "{}", records[0].line);
        a.run(Command::Undo);
        assert!(!named(&a, "Sofa_StitchItem") && !named(&a, "Sofa_CurveSource"));
    }

    #[test]
    fn a_refusal_stays_open_with_the_reason() {
        let mut a = open();
        let before = a.editor.scene.clone();
        choose(&mut a, "source", 0);
        press(&mut a, Key::Enter);
        let Some(CurveDialog::StitchSetup(setup)) = a.curve_dialog.as_ref() else {
            panic!("closed: {}", a.status);
        };
        let error = setup.form.error.as_deref().unwrap_or_default();
        assert!(error.contains("Select the edges"), "{error}");
        assert_eq!(a.editor.scene, before);
        // No mesh selected: it says so instead of opening.
        let mut a = Operandi::empty();
        a.execute(VERB);
        assert!(a.curve_dialog.is_none());
        assert!(a.status.contains("Select the mesh"), "{}", a.status);
    }

    #[test]
    fn the_lists_name_the_meshes_they_run_with() {
        let a = open();
        let offered = Offered::of(&a.editor.scene);
        let rows = rows(&offered, "Sofa");
        form::check_rows(&rows).unwrap();
        let mut values = form::Values::defaults(&rows);
        assert_eq!(
            (values.choice("source"), values.choice("type")),
            (FIRST_SOURCE, FIRST_TYPE)
        );
        // The last pick comes back by name.
        assert_eq!(values.choice("stitch"), StitchShape::ALL.len());
        assert!(values.enabled(&rows[2]) && !values.enabled(&rows[3]));
        values.set("stitch", form::Value::Choice(StitchShape::ALL.len() + 1));
        values.set("source", form::Value::Choice(3));
        values.set("existing", form::Value::Choice(1));
        assert!(!values.enabled(&rows[2]) && values.enabled(&rows[3]));
        assert_eq!(
            line(&values, &[(7, "Seam".into()), (9, "Knot".into())]),
            "stitchPtGen.addNew along:curves stitch:9 source:7"
        );
    }
}
