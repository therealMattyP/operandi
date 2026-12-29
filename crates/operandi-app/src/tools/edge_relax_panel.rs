//! Edge Relax's Tool Properties (ME-T06, AL2-04, ER-10, ER-11). Field keys
//! are the reference's attribute names, so `tool.attr edge.relax tension
//! 0.5` reaches them.
use crate::tool_form::{self as tf, ToolForm};
use crate::tools::live_fields::{check, dist, pick, whole};
use crate::*;
use operandi_core::edge_relax::{PropagateShape, PropagateSide, SelectionShape, selection_shape};

/// Most parallel rows Propagate reaches on each side.
const MAX_PROPAGATE: f64 = 1000.;
/// Convergence's and Arc Approximation's field keys.
const RUN_ONLY: [&str; 2] = ["convergence", "arcApprox"];
/// Why they're greyed (UIC-117): on closed loops (ESR-03), on a bevel's
/// rows (ESR-10), and on runs where Arc Approximation isn't measured
/// (ER-Q03).
const NO_OPEN_RUN: &str = "Only on an open run of edges, not on a closed loop";
const SHORT_ROWS: &str = "Needs rows of three or more edges";
const BEVEL_ROWS: &str =
    "Does nothing on a bevel's long rows; select a run of edges across the bevel instead";
const NO_ARC: &str = "Not on a twisted run, or one whose end edges point back";
/// The fields Convergence overrides, and why they're greyed (ESR-02).
const OVERRIDDEN: [&str; 4] = ["shift", "tension", "depth", "arcApprox"];
const CONVERGED: &str = "Convergence welds the run into one point, so this has no effect";

/// Edge Relax's fields.
pub(crate) fn edge_relax_form(p: &Parameters, f: &mut ToolForm<Parameters>) {
    f.field(dist("shift", "Offset", |p| p.shift, |p, v| p.shift = v))
        .field(
            tf::percent(
                "tension",
                "Tension",
                " %",
                |p: &Parameters| p.edge_relax.tension,
                |p, v| {
                    p.edge_relax.tension = v / 100.;
                    Ok(())
                },
            )
            .tip("How round the relaxed curve bulges; 0 % lays the points on a straight line"),
        )
        .field(
            tf::percent(
                "depth",
                "Depth",
                " %",
                |p: &Parameters| p.edge_relax.depth,
                |p, v| {
                    p.edge_relax.depth = v / 100.;
                    Ok(())
                },
            )
            .tip("Scales the bulge together with Tension"),
        );
    propagate_fields(p.edge_relax.propagate > 0, f);
    f.field(
        check(
            "convergence",
            "Convergence",
            |p| p.edge_relax.convergence,
            |p, on| p.edge_relax.convergence = on,
        )
        .tip("Weld the run into the point where its two end edges would meet"),
    )
    .field(
        check(
            "arcApprox",
            "Arc Approximation",
            |p| p.edge_relax.arc_approximation,
            |p, on| p.edge_relax.arc_approximation = on,
        )
        .tip("Put the points on a true circle arc; needs a run whose two ends turn equally"),
    );
    f.note(
        "Select a bevel's edges and one edge on either side, or a chain of three or more edges.",
    );
}

/// Grey the field `key` out, saying `why` on hover.
fn grey<P>(f: &mut ToolForm<P>, key: &str, why: &str) {
    if let Some(field) = f.field_mut(key) {
        field.row.when = form::When::Never;
        field.disabled_tip = Some(why.into());
    }
}

/// Grey out what does nothing on the tool's selection (`base` is the scene
/// from before its preview): Convergence and Arc Approximation where they
/// have no effect, and whatever Convergence overrides while it's on.
pub(crate) fn grey_for_selection<P>(base: &Scene, p: &Parameters, f: &mut ToolForm<P>) {
    let Some(item) = base.active() else {
        return;
    };
    let welds = p.edge_relax.convergence;
    let (keys, why): (&[&str], &str) = match selection_shape(&item.mesh, &base.selection.edges) {
        SelectionShape::OpenRuns { .. } | SelectionShape::BevelRows { runs: true } if welds => {
            (&OVERRIDDEN, CONVERGED)
        }
        SelectionShape::OpenRuns { arc: true } => return,
        SelectionShape::OpenRuns { arc: false } => (&["arcApprox"], NO_ARC),
        SelectionShape::BevelRows { runs: true } => (&["arcApprox"], BEVEL_ROWS),
        SelectionShape::BevelRows { runs: false } => (&RUN_ONLY, SHORT_ROWS),
        SelectionShape::Other => (&RUN_ONLY, NO_OPEN_RUN),
    };
    for key in keys {
        grey(f, key, why);
    }
}

/// Propagate and the three options that shape it (ER-11). UIC-92: they're
/// greyed in place while Propagate is 0.
fn propagate_fields(on: bool, f: &mut ToolForm<Parameters>) {
    let off = "Set Propagate above 0 first";
    f.field(
        whole(
            "propagate",
            "Propagate",
            (0., MAX_PROPAGATE),
            "Propagate is a whole number of rows, 0 or more",
            |p| p.edge_relax.propagate as f64,
            |p, n| p.edge_relax.propagate = n,
        )
        .tip("Also relax this many parallel rows beside the chain, each as its own chain"),
    );
    f.field(
        pick(
            "propside",
            "Propagate Side",
            &[
                (PropagateSide::Both, "Both"),
                (PropagateSide::Positive, "Positive"),
                (PropagateSide::Negative, "Negative"),
            ],
            |p| p.edge_relax.side,
            |p, s| p.edge_relax.side = s,
        )
        .enabled_if(on, off),
    )
    .field(
        tf::percent(
            "propscale",
            "Propagate Scale",
            " %",
            |p: &Parameters| p.edge_relax.propagate_scale,
            |p, v| {
                p.edge_relax.propagate_scale = v / 100.;
                Ok(())
            },
        )
        .tip("Strength of the last propagated row; the first is always full")
        .enabled_if(on, off),
    )
    .field(
        pick(
            "shape",
            "Shape",
            &[
                (PropagateShape::Smooth, "Smooth"),
                (PropagateShape::Linear, "Linear"),
            ],
            |p| p.edge_relax.shape,
            |p, s| p.edge_relax.shape = s,
        )
        .enabled_if(on, off),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live_fields::LiveFields;
    use crate::tool_form::ToolFields;

    /// Edge Relax on a flat 5 × 3 grid's edges `(points)`, 6 points a row.
    fn relaxing(edges: Vec<(u32, u32)>) -> Operandi {
        relaxing_on(6, edges)
    }

    /// The same on a grid three polygons deep and `n` points wide.
    fn relaxing_on(n: u32, edges: Vec<(u32, u32)>) -> Operandi {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        let vertices = (0..4 * n)
            .map(|i| DVec3::new(f64::from(i % n), f64::from(i / n), 0.))
            .collect();
        let faces: Vec<_> = (0..3 * n)
            .filter(|v| v % n != n - 1)
            .map(|v: u32| operandi_core::Face {
                vertices: vec![v, v + 1, v + n + 1, v + n],
                uv: None,
                material: Default::default(),
                material_label: None,
                smooth: false,
                part: None,
            })
            .collect();
        a.editor.scene.active_mut().unwrap().mesh = operandi_core::Mesh {
            vertices,
            faces: faces.into(),
            ..Default::default()
        }
        .into();
        a.run(Command::Mode(Mode::Edge));
        a.editor.scene.selection.edges = edges.into();
        a.execute("tool.set edge.relax on");
        a
    }

    fn greyed(a: &Operandi, key: &str) -> Option<String> {
        let p = LiveFields::params(a).unwrap();
        let mut form = LiveFields::form(a, &p);
        form.field_mut(key).unwrap().disabled_tip.clone()
    }

    #[test]
    fn convergence_and_arc_are_live_on_open_runs_only() {
        let run = relaxing((6..11).map(|v| (v, v + 1)).collect());
        let ring = [(7, 8), (8, 9), (9, 15), (14, 15), (13, 14), (7, 13)];
        let ring = relaxing(ring.into());
        // The two inner rows of a grid two polygons wide.
        let rows = relaxing_on(3, vec![(3, 4), (4, 5), (6, 7), (7, 8)]);
        for key in RUN_ONLY {
            assert_eq!(greyed(&run, key), None);
            assert_eq!(greyed(&ring, key).as_deref(), Some(NO_OPEN_RUN));
            assert_eq!(greyed(&rows, key).as_deref(), Some(SHORT_ROWS));
        }
    }

    #[test]
    fn a_bevels_long_rows_take_convergence_but_no_arc() {
        let row = |y: u32| (y * 6..y * 6 + 5).map(|v| (v, v + 1));
        let mut a = relaxing(row(1).chain(row(2)).collect());
        assert_eq!(greyed(&a, "convergence"), None);
        assert_eq!(greyed(&a, "arcApprox").as_deref(), Some(BEVEL_ROWS));
        a.execute("tool.attr edge.relax convergence true");
        assert_eq!(greyed(&a, "shift").as_deref(), Some(CONVERGED));
    }

    #[test]
    fn convergence_welds_and_greys_what_it_overrides() {
        let mut a = relaxing((6..11).map(|v| (v, v + 1)).collect());
        a.execute("tool.attr edge.relax convergence true");
        // Four of the run's six points became one.
        let points = |a: &Operandi| a.editor.scene.active().unwrap().mesh.vertices.len();
        assert_eq!(points(&a), 21);
        for key in OVERRIDDEN {
            assert_eq!(greyed(&a, key).as_deref(), Some(CONVERGED));
        }
        assert_eq!(greyed(&a, "propagate"), None);
        // Off again gives the run back, selection included.
        a.execute("tool.attr edge.relax convergence false");
        assert_eq!(points(&a), 24);
        assert_eq!(a.editor.scene.selection.edges.len(), 5);
        assert_eq!(greyed(&a, "tension"), None);
    }
}
