//! The nodes that can be added to a Node Material's graph: everything the
//! material board offers (`node_view::CATALOG`), plus pictures, a normal
//! map and a surface. The board has no use for those: its pictures are
//! Image Map layers and its surface is the Material.
//!
//! A node belongs here only if Cycles and the 3D view both draw it and it
//! is a standard MaterialX node, so Hydra renderers can receive it;
//! `graph_add_list_tests.rs` checks every entry. A `mix` of two surfaces is
//! left out: Hydra gets one surface with the inputs mixed, not a mix.
use crate::materialx::doc::{Element, Port};
use crate::materialx::stdlib;
use crate::node_view::{CATALOG, Kind};

macro_rules! kind {
    ($label:expr, $menu:expr, $cat:expr, $ty:expr, $def:expr) => {
        Kind {
            label: $label,
            menu: $menu,
            category: $cat,
            ty: $ty,
            nodedef: $def,
        }
    };
}

/// What a graph offers and the board doesn't, in menu order (never sorted:
/// it is what the user sees).
const GRAPH_ONLY: &[Kind] = &[
    kind!(
        "OpenPBR Surface",
        "Surface",
        "open_pbr_surface",
        "surfaceshader",
        "ND_open_pbr_surface_surfaceshader"
    ),
    kind!("Image", "Texture", "image", "color3", "ND_image_color3"),
    kind!(
        "Image (Float)",
        "Texture",
        "image",
        "float",
        "ND_image_float"
    ),
    kind!(
        "Image (Vector)",
        "Texture",
        "image",
        "vector3",
        "ND_image_vector3"
    ),
    kind!(
        "Tiled Image",
        "Texture",
        "tiledimage",
        "color3",
        "ND_tiledimage_color3"
    ),
    kind!(
        "Tiled Image (Float)",
        "Texture",
        "tiledimage",
        "float",
        "ND_tiledimage_float"
    ),
    kind!(
        "Tiled Image (Vector)",
        "Texture",
        "tiledimage",
        "vector3",
        "ND_tiledimage_vector3"
    ),
    kind!(
        "Normal Map",
        "Texture",
        "normalmap",
        "vector3",
        "ND_normalmap_float"
    ),
];

/// The Add menu of a Node Material's graph, in menu order.
pub fn graph_kinds() -> impl Iterator<Item = &'static Kind> {
    GRAPH_ONLY.iter().chain(CATALOG)
}

/// The entry with MaterialX category `category` and output type `ty`.
pub fn graph_kind(category: &str, ty: &str) -> Option<&'static Kind> {
    graph_kinds().find(|k| k.category == category && k.ty == ty)
}

/// The MaterialX definition of a listed node.
pub(crate) fn definition(kind: &Kind) -> Option<&'static Element> {
    stdlib::standard_def(kind.nodedef).or_else(|| stdlib::nodedef_named(kind.nodedef))
}

/// The first input of a new `kind` node that takes a wire of type `ty`. A
/// picture's `default`, shown only while its file is missing, isn't one.
pub fn input_taking(kind: &Kind, ty: &str) -> Option<&'static str> {
    let inputs = definition(kind)?.inputs.iter();
    let mut fits = inputs.filter(|p| p.ty == ty && p.name != "default");
    fits.next().map(|p| p.name.as_str())
}

/// The first output of a new `kind` node that gives type `ty`.
pub fn output_giving(kind: &Kind, ty: &str) -> Option<&'static str> {
    let mut outputs = definition(kind)?.outputs.iter();
    outputs.find(|p| p.ty == ty).map(|p| p.name.as_str())
}

/// The inputs a new node of kind `kind` is written with. Only a picture
/// needs any: its `file` starts empty, which draws the node's default value
/// until a picture is picked, and says how a colour picture is stored
/// (sRGB, as an Image Map layer reads one). Number and vector pictures are
/// data, so they name no colour space.
pub fn starting_inputs(kind: &Kind) -> Vec<Port> {
    if !matches!(kind.category, "image" | "tiledimage") {
        return Vec::new();
    }
    vec![Port {
        name: "file".into(),
        ty: "filename".into(),
        value: Some(String::new()),
        colorspace: (kind.ty == "color3").then(|| "srgb_texture".into()),
        ..Port::default()
    }]
}

#[cfg(test)]
#[path = "graph_add_list_tests.rs"]
mod tests;
