//! The card look on material levels (node graph plan 3.5, NG-90b): the
//! material board and the Node Material graph draw their nodes as the rig
//! Schematic does (`node_canvas/schematic_look.rs`), with the material
//! families' stripes (NG-92) and the ports' MaterialX types as icons
//! (NG-110). Only colours and types live here; the canvas draws.
//! *Provisional*: the family colours, until the family list is settled
//! (NG-92).
use crate::node_canvas::model::{BoxLook, DotShape};
use crate::node_canvas::port_icons;
use crate::node_canvas::schematic_look;
use eframe::egui::Color32;
use operandi_core::material_graph::port_type;
use operandi_core::node_view_board::Role;

/// A free MaterialX node: the *Texture* family.
const TEXTURE: Color32 = Color32::from_rgb(190, 160, 120);
/// A material layer.
const LAYER: Color32 = Color32::from_rgb(200, 130, 160);
/// A layer's mixing node: the *Math* family, as on the rig.
const MATH: Color32 = Color32::from_rgb(170, 140, 210);
/// The Material Output.
const OUTPUT: Color32 = Color32::from_rgb(220, 200, 120);
/// A Node Material node the graph can't render.
pub(crate) const UNSUPPORTED: Color32 = Color32::from_rgb(210, 80, 70);

/// A board box's family stripe.
pub(crate) fn family(role: &Role) -> Color32 {
    match role {
        Role::Free => TEXTURE,
        Role::Layer(_) => LAYER,
        Role::Mix(_) => MATH,
        Role::Output => OUTPUT,
    }
}

/// A Node Material node's stripe: the Texture family, red when the graph
/// can't render it.
pub(crate) fn graph_family(supported: bool) -> Color32 {
    if supported { TEXTURE } else { UNSUPPORTED }
}

/// A material node card in `text`, `fade` for a dimmed box (NE-14).
pub(crate) fn node_look(text: Color32, stripe: Color32, fade: f32) -> BoxLook {
    let card = schematic_look::node_look(text, Some(stripe));
    BoxLook {
        fill: card.fill.gamma_multiply(fade),
        ..card
    }
}

/// The colour and icon of a port of MaterialX type `mtlx` (`""` for the
/// stack's links, a shader).
pub(crate) fn port_look(mtlx: &str) -> (Color32, DotShape) {
    port_icons::card_look(&port_type(mtlx))
}

/// The colour of a wire from an output of MaterialX type `mtlx`.
pub(crate) fn wire_colour(mtlx: &str) -> Color32 {
    port_icons::card_colour(&port_type(mtlx))
}
