//! Dialogs of Taz' kits that edit the mesh: Heat Weight... (weight map by
//! heat-method distance, heat_weight.rs) and Auto Part by Distance...
//! (Part tags by cluster, auto_part.rs), Straight Skeleton...
//! (skeleton_tool.rs) and CDT Triangulation... (cdt_triangulate.rs).
//! Built with the shared dialog
//! (UIC-80..99); OK runs one command, one undo step (UIC-96); values are
//! remembered (UIC-95). With `name:value` arguments the command runs at
//! once without the dialog.
use super::cdt_dialog::*;
use crate::*;
use operandi_core::FalloffShape;
use operandi_core::auto_part::{AutoPartOptions, AutoPartSpace};
use operandi_core::heat_weight::HeatWeightOptions;
use operandi_core::{SkeletonMode, SkeletonOptions};
use select_tools_ui::parse_form_args;

/// Which kit dialog is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KitDialogKind {
    HeatWeight,
    AutoPart,
    Skeleton,
    Triangulate,
}

const SHAPES: [&str; 5] = ["Linear", "Ease-In", "Ease-Out", "Smooth", "Constant"];

impl KitDialogKind {
    fn title(self) -> &'static str {
        match self {
            Self::HeatWeight => "Heat Weight",
            Self::AutoPart => "Auto Part by Distance",
            Self::Skeleton => "Straight Skeleton",
            Self::Triangulate => "CDT Triangulation",
        }
    }
    fn rows(self) -> Vec<form::Row> {
        use form::{Row, Unit};
        match self {
            Self::HeatWeight => {
                let d = HeatWeightOptions::default();
                vec![
                    Row::text("map", "Weight Map", &d.map)
                        .tip("Written, or made when the mesh has no map of this name"),
                    Row::number("distance", "Maximum Distance", Unit::Distance, d.distance)
                        .range(0., 1e9)
                        .tip("Points farther than this across the surface get 0; 0 reaches the farthest point"),
                    Row::choice("shape", "Falloff Shape", &SHAPES, 0),
                    Row::number("value", "Value", Unit::Percent, d.value * 100.)
                        .range(-1e6, 1e6)
                        .tip("Constant: the weight inside Maximum Distance"),
                    Row::check("invert", "Invert", d.invert).tip("Weights turned round: 1 − w"),
                ]
            }
            Self::AutoPart => {
                let d = AutoPartOptions::default();
                let spaces: Vec<&str> = AutoPartSpace::ALL.iter().map(|s| s.label()).collect();
                vec![
                    Row::number("distance", "Search Distance", Unit::Distance, d.distance)
                        .range(0., 1e9)
                        .tip("Pieces whose bounding boxes are this close join one cluster; 0 keeps every piece apart"),
                    Row::choice("space", "Space", &spaces, 0)
                        .tip("Measure the distance in a plane (XZ, XY, YZ) or in 3D (XYZ)"),
                    Row::text("prefix", "Prefix", &d.prefix).tip("Put before each cluster's name"),
                    Row::check("random", "Random Part Name", d.random_names)
                        .tip("12 random letters and digits per cluster instead of its number"),
                    Row::number("seed", "Seed", Unit::Count, d.seed as f64).range(0., 4.29e9),
                ]
            }
            Self::Skeleton => {
                let d = SkeletonOptions::default();
                let modes: Vec<&str> = SkeletonMode::ALL.iter().map(|m| m.label()).collect();
                vec![
                    Row::choice("mode", "Mode", &modes, 0).tip(
                        "Skeleton: the skeleton's polygons, flat. Roof: raised as a hip roof. Inset: the outline moved in by Offset. Offset Copy: new polygons at the offset, the old ones kept",
                    ),
                    Row::number("height", "Maximum Height", Unit::Distance, d.max_height)
                        .range(0., 1e9)
                        .tip("Roof: cut off flat at this height; 0 makes the full roof"),
                    Row::number("scale", "Scale", Unit::Percent, d.scale * 100.)
                        .range(-1e6, 1e6)
                        .tip("Roof: height per distance from the outline; 100% gives 45° slopes"),
                    Row::number("offset", "Offset", Unit::Distance, d.offset)
                        .range(0., 1e9)
                        .tip("Inset and Offset Copy: how far inward"),
                    Row::number("shift", "Shift", Unit::Distance, d.shift)
                        .range(-1e9, 1e9)
                        .tip("Inset and Offset Copy: how far the result moves along the normal"),
                    Row::number("steps", "Steps", Unit::Count, d.steps as f64)
                        .range(1., 100.)
                        .tip("Offset Copy: how many copies, evenly up to Offset"),
                ]
            }
            Self::Triangulate => triangulate_rows(),
        }
    }
}

/// The open kit dialog.
pub(crate) struct KitDialog {
    kind: KitDialogKind,
    form: form::Dialog,
}

impl KitDialog {
    pub(crate) fn is_cdt(&self) -> bool {
        self.kind == KitDialogKind::Triangulate
    }
}

fn heat_weight_options(v: &form::Values) -> HeatWeightOptions {
    let shape = v.choice("shape");
    HeatWeightOptions {
        map: v.text("map").trim().to_owned(),
        distance: v.number("distance"),
        shape: match shape {
            1 => FalloffShape::EaseIn,
            2 => FalloffShape::EaseOut,
            3 => FalloffShape::Smooth,
            _ => FalloffShape::Linear,
        },
        constant: shape == 4,
        value: v.number("value") / 100.,
        invert: v.bool("invert"),
    }
}

fn auto_part_options(v: &form::Values) -> AutoPartOptions {
    AutoPartOptions {
        distance: v.number("distance"),
        space: AutoPartSpace::ALL
            .get(v.choice("space"))
            .copied()
            .unwrap_or_default(),
        prefix: v.text("prefix").trim().to_owned(),
        random_names: v.bool("random"),
        seed: v.number("seed").round().clamp(0., u32::MAX as f64) as u32,
    }
}

fn skeleton_options(v: &form::Values) -> SkeletonOptions {
    SkeletonOptions {
        mode: SkeletonMode::ALL
            .get(v.choice("mode"))
            .copied()
            .unwrap_or_default(),
        max_height: v.number("height"),
        scale: v.number("scale") / 100.,
        offset: v.number("offset"),
        shift: v.number("shift"),
        steps: v.number("steps").round().clamp(1., 100.) as u32,
    }
}

impl Operandi {
    /// The menu entry or command line: with arguments it runs at once,
    /// bare it opens the dialog with the last values.
    pub(crate) fn kit_dialog_line(&mut self, kind: KitDialogKind, rest: &str) {
        if kind == KitDialogKind::Triangulate {
            let why = if self.has_modal() {
                Some("Finish the open dialog before CDT Triangulation".into())
            } else {
                self.editor.cdt_target().err()
            };
            if let Some(why) = why {
                self.last_failure = Some(why.clone());
                self.status = why;
                return;
            }
            if !rest.trim().is_empty() {
                match cdt_script_values(&kind.rows(), rest) {
                    Ok(values) => {
                        self.run_cdt(&values);
                    }
                    Err(why) => {
                        self.last_failure = Some(why.clone());
                        self.status = why;
                    }
                }
                return;
            }
        }
        if self.kit_dialog.is_some() {
            return;
        }
        if self.has_modal() {
            self.status = format!("Close the open dialog before {}", kind.title());
            return;
        }
        let mut form = self.form_dialog(kind.title(), kind.rows());
        if !rest.trim().is_empty() {
            match parse_form_args(kind.title(), &form.rows, &mut form.values, rest) {
                Ok(()) => {
                    self.run_kit(kind, &form.values);
                }
                Err(e) => self.status = e,
            }
            return;
        }
        self.kit_dialog = Some(KitDialog { kind, form });
    }

    fn run_kit(&mut self, kind: KitDialogKind, values: &form::Values) -> bool {
        match kind {
            KitDialogKind::HeatWeight => {
                let o = heat_weight_options(values);
                let map = o.map.clone();
                let ok = self.run_ok(Command::HeatWeight(o));
                if ok {
                    let count = self
                        .editor
                        .scene
                        .active()
                        .and_then(|i| i.mesh.attributes.point_weights.get(&map).map(|w| w.len()))
                        .unwrap_or(0);
                    self.status = format!("Heat Weight: {count} points weighted in {map}");
                }
                ok
            }
            KitDialogKind::AutoPart => {
                let o = auto_part_options(values);
                let ok = self.run_ok(Command::AutoPart(o));
                if ok {
                    let parts: std::collections::BTreeSet<String> = self
                        .editor
                        .scene
                        .active()
                        .map(|i| {
                            i.mesh
                                .faces
                                .iter()
                                .filter_map(|f| f.part.map(String::from))
                                .collect()
                        })
                        .unwrap_or_default();
                    self.status = format!("Auto Part: {} part names on the mesh", parts.len());
                }
                ok
            }
            KitDialogKind::Skeleton => {
                let o = skeleton_options(values);
                let ok = self.run_ok(Command::Skeleton(o));
                if ok {
                    let made = self.editor.scene.selection.faces.len();
                    self.status = format!(
                        "Straight Skeleton ({}): {made} polygons made",
                        o.mode.label()
                    );
                }
                ok
            }
            KitDialogKind::Triangulate => self.run_cdt(values),
        }
    }

    /// The open dialog, once per frame.
    pub(crate) fn kit_dialogs(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.kit_dialog.take() else {
            return;
        };
        let title = dialog.kind.title();
        match self.show_form(ctx, &mut dialog.form) {
            form::Outcome::Cancel => {
                if dialog.kind == KitDialogKind::Triangulate {
                    self.history.dialog_source = None;
                }
                self.status = format!("{title} canceled; nothing changed");
            }
            form::Outcome::Ok => {
                if dialog.kind != KitDialogKind::Triangulate {
                    self.remember_form(&dialog.form);
                }
                let values = dialog.form.values.clone();
                let ok = if dialog.kind == KitDialogKind::Triangulate {
                    self.execute_dialog_line(&triangulate_line(&values)).is_ok()
                } else {
                    self.run_kit(dialog.kind, &values)
                };
                if ok && dialog.kind == KitDialogKind::Triangulate {
                    self.remember_form(&dialog.form);
                }
                if !ok {
                    dialog.form.error = Some(self.status.clone());
                    self.kit_dialog = Some(dialog);
                }
            }
            _ => self.kit_dialog = Some(dialog),
        }
    }
}

#[cfg(test)]
mod cdt_tests {
    use super::*;
    use crate::tests::{box_app, draw, key};
    use operandi_core::Source;

    #[test]
    fn cdt_script_binds_quoted_named_and_positional_arguments() {
        let rows = triangulate_rows();
        let values = cdt_script_values(&rows, r#"type:"Constrained Delaunay" split2to4"#).unwrap();
        assert_eq!(values.choice("quad"), 1);
        for bad in ["type:", "quad:shortest quad:longest", "other:1"] {
            assert!(cdt_script_values(&rows, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn cdt_dialog_cancel_and_recorded_ok_replay_the_displayed_values() {
        let mut a = box_app();
        a.editor.scene.selection.mode = Mode::Polygon;
        a.editor.scene.selection.faces = vec![0].into();
        let ctx = Context::default();
        let size = vec2(1400., 900.);
        let before = a.editor.scene.clone();
        a.execute_from(Source::Menu, "CDT Triangulation...");
        draw(&mut a, &ctx, size, vec![]);
        draw(&mut a, &ctx, size, vec![key(Key::Escape)]);
        assert!(a.kit_dialog.is_none());
        assert_eq!(a.editor.scene, before);
        a.execute_from(Source::Menu, "CDT Triangulation...");
        a.kit_dialog
            .as_mut()
            .unwrap()
            .form
            .values
            .set("quad", form::Value::Choice(1));
        draw(&mut a, &ctx, size, vec![]);
        draw(&mut a, &ctx, size, vec![key(Key::Enter)]);
        assert!(a.kit_dialog.is_none(), "{}", a.status);
        let after = a.editor.scene.clone();
        let records = &a.editor.history.undo.last().unwrap().records.0;
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].source, Source::Menu);
        let line = records[0].line.clone();
        assert!(line.contains("quad:split2to4"), "{line}");
        a.execute("app.undo");
        a.execute(&line);
        assert_eq!(a.editor.scene, after);
        a.execute("app.undo");
        a.execute("poly.cdt type:constraint");
        assert_ne!(
            a.editor.scene.active().unwrap().mesh,
            after.active().unwrap().mesh
        );
        let mark = a.editor.history_mark();
        a.execute("poly.cdt type:constraint");
        assert!(a.status.contains("0 polygons made"), "{}", a.status);
        assert!(!a.editor.recorded_since(mark));
        assert!(
            a.execute_reporting(Source::Script, "poly.cdt type:sideways")
                .is_err()
        );
    }
}
