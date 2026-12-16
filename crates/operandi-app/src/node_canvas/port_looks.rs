//! How each port type looks on the canvas: its dot's colour and shape
//! (node graph spec NG-110, NG-131, NG-139). Operandi's own colours
//! (Q9), placeholders until the theme gets type tokens (NG-138); none of
//! them is the accent, which means selection only (NG-101).
use super::model::DotShape;
use eframe::egui::Color32;
use operandi_core::nodes::graph_model::PortType;

/// A port type's dot colour and shape.
pub(crate) fn port_look(ty: &PortType) -> (Color32, DotShape) {
    use DotShape::*;
    match ty {
        PortType::Number => (Color32::from_rgb(160, 164, 170), Circle),
        PortType::Integer => (Color32::from_rgb(70, 180, 170), Circle),
        PortType::Boolean => (Color32::from_rgb(220, 100, 130), Circle),
        PortType::Vector2 | PortType::Vector3 | PortType::Vector4 => {
            (Color32::from_rgb(150, 120, 220), Square)
        }
        PortType::Color3 | PortType::Color4 => (Color32::from_rgb(225, 200, 70), Square),
        PortType::Matrix => (Color32::from_rgb(90, 140, 230), SquareCross),
        PortType::Text => (Color32::from_rgb(200, 200, 205), Circle),
        PortType::Shader => (Color32::from_rgb(90, 190, 110), Diamond),
        PortType::Mesh => (Color32::from_rgb(120, 190, 230), Hexagon),
        PortType::Selection => (Color32::from_rgb(170, 120, 80), Triangle),
        PortType::Falloff => (Color32::from_rgb(180, 160, 230), Triangle),
        PortType::Curve => (Color32::from_rgb(130, 220, 180), Circle),
        PortType::Tool => (Color32::from_rgb(210, 190, 140), Hexagon),
        // A kit's type brings its own token later (NG-21b).
        PortType::Kit(_) => (Color32::from_rgb(160, 164, 170), Circle),
    }
}

/// How strongly a wire shows its source type's colour next to the dot
/// (NG-131: "a softer strength").
const WIRE_STRENGTH: f32 = 0.75;

/// A wire's colour: its source port type's, softened (NG-131).
pub(crate) fn wire_colour(ty: &PortType) -> Color32 {
    port_look(ty).0.gamma_multiply(WIRE_STRENGTH)
}
