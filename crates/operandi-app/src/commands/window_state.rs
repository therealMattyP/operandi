//! What the person has picked or set in the window and no scene holds, as
//! JSON for scripts and kits (window_query.rs asks, docs/KITS.md "Kit
//! sight"): the Shader Tree's rows, the item group, the paint tool and the
//! render under way. The Schematic's nodes are read in
//! nodes/node_selection.rs. Reading changes nothing.
use crate::environment_ui::EnvironmentRow;
use crate::*;
use operandi_core::paint_inks::CurveConstraint;
use operandi_core::paint_stroke::{PaintColor, PaintSettings, PaintTool};
use serde_json::{Value, json};

impl Operandi {
    /// The selected Shader Tree rows. The panel forgets rows that are gone
    /// only when it draws, so they are left out here too.
    pub(crate) fn shader_selection_answer(&self) -> Value {
        let scene = &self.editor.scene;
        let s = &self.shading;
        let layers: Vec<_> = (s.selected.iter())
            .filter(|&&id| scene.shader_tree.get(id).is_some())
            .collect();
        let environment = s
            .environment
            .filter(|row| (scene.item(row.item())).is_some_and(|item| item.environment.is_some()));
        json!({
            "layers": layers,
            "render": self.render_item_selected(),
            "environment": environment.map(environment_row),
            "graph": s.graph,
        })
    }

    /// The scene's item groups and the one picked in the Groups tab.
    pub(crate) fn item_groups_answer(&self) -> Value {
        let scene = &self.editor.scene;
        let groups: Vec<Value> = (scene.groups.iter())
            .map(|g| json!({"id": g.id, "name": g.name, "members": scene.group_members(g.id)}))
            .collect();
        json!({"picked": self.picked_group(), "groups": groups})
    }

    /// The paint tool that is on, and its settings under the names
    /// `operandi.paint.set` takes. With no tool on they are the Airbrush's,
    /// which is what that command sets then.
    pub(crate) fn paint_answer(&self) -> Value {
        let brush = &self.painting.brush;
        let settings = brush.settings(brush.tool.unwrap_or(PaintTool::Airbrush));
        json!({
            "tool": brush.tool.map(PaintTool::label),
            "command": brush.tool.map(PaintTool::command),
            "tip": brush.tips.choice.word(),
            "settings": paint_settings(&settings),
        })
    }

    /// Whether a render runs, its progress and how the last one ended:
    /// `operandi.render_status()` and the MCP bridge's `render_status`.
    pub(crate) fn render_status_answer(&self) -> Value {
        let busy = self.render.busy();
        json!({
            "rendering": busy,
            "path": self.render.rendering_to.as_ref().filter(|_| busy),
            "progress": self.render_progress(),
            "last": self.render.last.is_some().then(|| {
                crate::mcp::render_outcome(&self.render).unwrap_or_else(|e| json!({"error": e}))
            }),
        })
    }
}

fn environment_row(row: EnvironmentRow) -> Value {
    let (kind, layer) = match row {
        EnvironmentRow::Item(_) => ("item", None),
        EnvironmentRow::Material(_) => ("material", None),
        EnvironmentRow::Layer(_, layer) => ("layer", Some(layer)),
    };
    json!({"item": row.item(), "row": kind, "layer": layer})
}

fn paint_settings(s: &PaintSettings) -> Value {
    let mut out = json!({
        "step": s.step,
        "blend": s.blend.label(),
        "opacity": s.opacity,
        "density": s.density,
        "attenuation": s.attenuation,
        "useFalloff": s.use_falloff,
        "size": s.tip.size,
        "autoScale": s.tip.auto_scale,
        "bias": s.tip.bias,
        "softBorder": s.tip.soft_border,
        "shape": s.tip.shape.label(),
        "inWeight": s.tip.custom.in_weight,
        "outWeight": s.tip.custom.out_weight,
        "inSlope": s.tip.custom.in_slope,
        "outSlope": s.tip.custom.out_slope,
        "fillTolerance": s.fill_tolerance,
        "lineShape": s.shape.label().to_lowercase(),
        "curveConstraint": match s.curve {
            CurveConstraint::None => "none",
            CurveConstraint::Background2D => "background2D",
            CurveConstraint::Background3D => "background3D",
        },
    });
    for (name, ink) in [("fg", s.fg), ("bg", s.bg)] {
        let PaintColor {
            color,
            alpha,
            value,
        } = ink;
        out[name] = json!(color);
        out[format!("{name}Alpha")] = json!(alpha);
        out[format!("{name}Value")] = json!(value);
    }
    out
}
