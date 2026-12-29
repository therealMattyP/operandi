use super::*;
use crate::materialx::doc::Document;
use crate::materialx::graph_eval::assert_standard;
use crate::materialx::{cycles, graph_surface};
use std::collections::BTreeSet;

const PICTURE: &str = "picture.png";

fn wire(input: &str, ty: &str, from: &str) -> Port {
    Port {
        name: input.into(),
        ty: ty.into(),
        nodename: Some(from.into()),
        ..Port::default()
    }
}

fn node(category: &str, name: &str, ty: &str, inputs: Vec<Port>) -> Element {
    Element {
        category: category.into(),
        name: name.into(),
        ty: ty.into(),
        inputs,
        ..Element::default()
    }
}

/// The surface input that shows what a node of type `ty` gives.
fn shown_by(kind: &Kind) -> (&'static str, &'static str) {
    match (kind.category, kind.ty) {
        ("normalmap" | "image" | "tiledimage", "vector3") => ("geometry_normal", "vector3"),
        (_, "float") => ("specular_roughness", "float"),
        _ => ("base_color", "color3"),
    }
}

/// A graph holding a new node of kind `kind`, wired so that it shows. A
/// picture node reads `picture`.
fn graph_with(kind: &Kind, picture: &str) -> Document {
    let mut inputs = starting_inputs(kind);
    for p in inputs.iter_mut().filter(|p| p.name == "file") {
        p.value = Some(picture.into());
    }
    let added = node(kind.category, "added", kind.ty, inputs);
    let mut elements = vec![added];
    let surface = if kind.ty == "surfaceshader" {
        "added"
    } else {
        // A coordinate shows through a pattern that reads it, and a vector
        // picture through a normal map, which is what it is for.
        let through = match (kind.category, kind.ty) {
            (_, "vector2") => Some(("checkerboard", "color3", "texcoord")),
            ("position", _) => Some(("noise3d", "color3", "position")),
            ("image" | "tiledimage", "vector3") => Some(("normalmap", "vector3", "in")),
            _ => None,
        };
        let from = match through {
            Some((category, gives, input)) => {
                let read = vec![wire(input, kind.ty, "added")];
                elements.push(node(category, "between", gives, read));
                "between"
            }
            None => "added",
        };
        let (input, ty) = shown_by(kind);
        let read = vec![wire(input, ty, from)];
        elements.push(node("open_pbr_surface", "surface", "surfaceshader", read));
        "surface"
    };
    let read = vec![wire("surfaceshader", "surfaceshader", surface)];
    elements.push(node("surfacematerial", "M", "material", read));
    Document {
        elements,
        version: "1.39".into(),
        ..Document::default()
    }
}

#[test]
fn the_list_adds_pictures_and_a_surface_to_the_boards() {
    for (category, ty) in [
        ("open_pbr_surface", "surfaceshader"),
        ("image", "color3"),
        ("image", "float"),
        ("tiledimage", "color3"),
        ("noise3d", "color3"),
    ] {
        assert!(graph_kind(category, ty).is_some(), "{category} {ty}");
    }
    // The material board's own list is as it was.
    assert!(crate::node_view::kind("image", "color3").is_none());
    let mut seen = BTreeSet::new();
    for k in graph_kinds() {
        assert!(seen.insert((k.category, k.ty)), "{} twice", k.label);
    }
    let labels: BTreeSet<_> = graph_kinds().map(|k| k.label).collect();
    assert_eq!(labels.len(), seen.len(), "two entries share a label");
}

/// Hydra renderers know MaterialX's own nodes, by definition name.
#[test]
fn every_entry_is_a_standard_node() {
    for k in graph_kinds() {
        let def =
            definition(k).unwrap_or_else(|| panic!("{} isn't a MaterialX definition", k.nodedef));
        assert_eq!(
            def.attrs.get("node").map(String::as_str),
            Some(k.category),
            "{}",
            k.nodedef
        );
        let gives = def.outputs.first().map_or(def.ty.as_str(), |o| &o.ty);
        assert_eq!(gives, k.ty, "{}", k.nodedef);
        for p in starting_inputs(k) {
            assert!(def.input(&p.name).is_some(), "{} {}", k.label, p.name);
        }
    }
}

#[test]
fn every_entry_draws_in_cycles_and_the_3d_view() {
    let mut wrong = Vec::new();
    for k in graph_kinds() {
        for picture in ["", PICTURE] {
            let doc = graph_with(k, picture);
            let folder = std::path::Path::new("/pictures");
            let flat = match cycles::translate(&doc, Some("M"), folder) {
                Ok(t) => t.graph,
                Err(r) => {
                    wrong.push(format!("{}: Cycles: {r}", k.label));
                    continue;
                }
            };
            let view =
                crate::graph_view::surface(&flat, &[], &Default::default(), &mut |_| Some(1));
            match view {
                None => wrong.push(format!("{}: no surface in the 3D view", k.label)),
                Some(v) if !v.missing.is_empty() => {
                    wrong.push(format!("{}: 3D view: {:?}", k.label, v.missing))
                }
                Some(_) => {}
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The picture itself reaches the renderer, read as colour or as data.
#[test]
fn a_picked_picture_is_read_in_its_own_color_space() {
    for k in graph_kinds().filter(|k| !starting_inputs(k).is_empty()) {
        let doc = graph_with(k, PICTURE);
        let folder = std::path::Path::new("/pictures");
        let flat = cycles::translate(&doc, Some("M"), folder).unwrap().graph;
        let i = flat
            .nodes
            .iter()
            .position(|n| n.cycles == "image_texture")
            .unwrap_or_else(|| panic!("{} reads no picture", k.label));
        let Some(crate::node_graph::FlatValue::Text(space)) = flat.value(i, "Colorspace") else {
            panic!("{} has no color space", k.label)
        };
        let want = if k.ty == "color3" {
            "__builtin_srgb"
        } else {
            "data"
        };
        assert_eq!(space, want, "{}", k.label);
    }
}

/// Hydra renderers get a graph as MaterialX's own nodes, with nothing left
/// out or approximated (`materialx::graph_surface`).
#[test]
fn every_entry_converts_for_hydra() {
    let mut wrong = Vec::new();
    for k in graph_kinds() {
        for picture in ["", PICTURE] {
            let doc = graph_with(k, picture);
            let folder = std::path::Path::new("/pictures");
            let out = graph_surface::surface(&doc, "M", folder, "g_");
            if !out.notes.is_empty() {
                wrong.push(format!("{}: {:?}", k.label, out.notes));
            }
            // Everything but the surface itself is a node that has to go.
            if k.ty != "surfaceshader" {
                let sent = out.elements.iter().any(|e| e.category == k.category);
                assert!(sent && !out.inputs.is_empty(), "{} is gone", k.label);
            }
            let mut elements = out.elements;
            elements.push(node(
                "open_pbr_surface",
                "surface",
                "surfaceshader",
                out.inputs,
            ));
            assert_standard(&Document {
                elements,
                version: "1.39".into(),
                ..Document::default()
            });
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
