//! A network's pictures written so that every renderer reads them alike.
//! MaterialX leaves two things open, and renderers fill them in
//! differently (seen in the Hydra renderers on a Mac, 2026-12-27):
//! - a picture that names no colour space: Arnold takes a height map's
//!   numbers for sRGB colours. Operandi leaves it out where Cycles reads
//!   plain numbers;
//! - the colour of a picture with one grey channel: 3Delight gives it as
//!   red alone, a fifth as bright.
//!
//! And a colour in a named space is converted to the space the renderer
//! works in: Arnold does it to a normal map's numbers too, which bends
//! every normal a little. A vector is never converted.
use super::network::{NetInput, NetNode, NetValue, Network};
use std::path::Path;

/// Plain numbers, by MaterialX's name.
const LINEAR: &str = "lin_rec709";

/// Every picture that names no colour space says it is plain numbers.
pub(super) fn name_plain_numbers(net: &mut Network) {
    for i in net.inputs_mut().filter(|i| i.ty == "filename") {
        i.colorspace.get_or_insert_with(|| LINEAR.into());
    }
}

/// A normal map read as a colour of plain numbers is read as a vector, which
/// no renderer converts. One mixed with others, or read with its alpha,
/// stays a colour.
pub fn normals_as_vectors(net: &mut Network) {
    let from = |n: &NetNode| match n.inputs.iter().find(|i| i.name == "in").map(|i| &i.value) {
        Some(NetValue::Node(name)) => Some((n.graph.clone(), name.clone())),
        _ => None,
    };
    let at = |net: &Network, (graph, name): (Option<String>, String)| {
        net.nodes
            .iter()
            .position(|n| n.graph == graph && n.name == name)
    };
    let mut read_as_vector = Vec::new();
    for map in net.nodes.iter().filter(|n| n.id == "ND_normalmap_float") {
        let Some(convert) = from(map).and_then(|n| at(net, n)) else {
            continue;
        };
        if net.nodes[convert].id != "ND_convert_color3_vector3" {
            continue;
        }
        let Some(picture) = from(&net.nodes[convert]).and_then(|n| at(net, n)) else {
            continue;
        };
        let p = &net.nodes[picture];
        let numbers = |i: &NetInput| i.colorspace.as_deref().is_none_or(|c| c == LINEAR);
        if p.id == "ND_image_color3" && p.inputs.iter().all(numbers) {
            read_as_vector.push((convert, picture));
        }
    }
    for (convert, picture) in read_as_vector {
        // Under the converting node's name, so what reads it still does.
        let mut inputs = net.nodes[picture].inputs.clone();
        for i in &mut inputs {
            i.colorspace = None;
            if i.name == "default" {
                i.ty = "vector3".into();
            }
        }
        let n = &mut net.nodes[convert];
        n.id = "ND_image_vector3".into();
        n.inputs = inputs;
    }
    super::network_simplify::prune(net);
}

/// The channels of the picture file at `path`, from the start of the file;
/// `None` for one that can't be read.
pub(super) fn kind(path: &Path) -> Option<image::ColorType> {
    let reader = image::ImageReader::open(path).ok()?;
    let decoder = reader.with_guessed_format().ok()?.into_decoder().ok()?;
    Some(image::ImageDecoder::color_type(&decoder))
}

/// Whether the picture file at `path` holds one grey channel (with or
/// without alpha); `false` for one that can't be read.
pub fn is_grey(path: &Path) -> bool {
    kind(path).is_some_and(|c| !c.has_color())
}

/// Colours read from pictures that `grey` says hold one grey channel take
/// it from red, for green and blue too. Alpha stays as it is.
pub fn spread_grey(net: &mut Network, grey: &dyn Fn(&NetValue) -> bool) {
    let shows_grey = |n: &NetNode| {
        let file = n.inputs.iter().find(|i| i.ty == "filename");
        file.is_some_and(|f| grey(&f.value))
    };
    // A colour is the picture itself, or part of one read with its alpha
    // (`network_simplify`).
    let whole: Vec<bool> = net
        .nodes
        .iter()
        .map(|n| n.id == "ND_image_color3" && shows_grey(n))
        .collect();
    let with_alpha: Vec<(Option<String>, String)> = net
        .nodes
        .iter()
        .filter(|n| n.id == "ND_image_color4" && shows_grey(n))
        .map(|n| (n.graph.clone(), n.name.clone()))
        .collect();
    let mut added = Vec::new();
    for (n, whole) in net.nodes.iter_mut().zip(whole) {
        let (red_of, ty) = if whole {
            // What reads the picture reads the last step instead, by its
            // name.
            let picture = NetNode {
                name: format!("{}_picture", n.name),
                pos: None,
                ..n.clone()
            };
            let name = picture.name.clone();
            added.push(picture);
            (name, "color3")
        } else if n.id == "ND_convert_color4_color3"
            && let Some(NetValue::Node(from)) = n.inputs.first().map(|i| &i.value)
            && with_alpha.contains(&(n.graph.clone(), from.clone()))
        {
            (from.clone(), "color4")
        } else {
            continue;
        };
        let red = NetNode {
            name: format!("{}_red", n.name),
            id: format!("ND_extract_{ty}"),
            ty: "float".into(),
            inputs: vec![
                input("in", ty, NetValue::Node(red_of)),
                input("index", "integer", NetValue::Text("0".into())),
            ],
            graph: n.graph.clone(),
            ..NetNode::default()
        };
        n.id = "ND_convert_float_color3".into();
        n.inputs = vec![input("in", "float", NetValue::Node(red.name.clone()))];
        added.push(red);
    }
    net.nodes.append(&mut added);
}

fn input(name: &str, ty: &str, value: NetValue) -> NetInput {
    NetInput {
        name: name.into(),
        ty: ty.into(),
        value,
        colorspace: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materialx::doc;
    use crate::materialx::network::flat_network;

    fn net(nodes: &str) -> Network {
        let text = format!(
            r#"<materialx version="1.39" colorspace="lin_rec709">{nodes}
  <open_pbr_surface name="s" type="surfaceshader">
    <input name="base_color" type="color3" nodename="c" />
    <input name="geometry_opacity" type="float" nodename="a" />
  </open_pbr_surface>
  <surfacematerial name="M" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="s" />
  </surfacematerial>
</materialx>"#
        );
        flat_network(&doc::parse(&text).unwrap(), "M", Path::new("")).unwrap()
    }

    fn node<'a>(net: &'a Network, name: &str) -> &'a NetNode {
        let mut found = net.nodes.iter().filter(|n| n.name == name);
        let first = found.next().unwrap_or_else(|| panic!("no {name}"));
        assert!(found.next().is_none(), "two {name}");
        first
    }

    fn reads(n: &NetNode) -> &str {
        match &n.inputs[0].value {
            NetValue::Node(n) => n,
            other => panic!("{other:?}"),
        }
    }

    const APART: &str = r#"
  <image name="c" type="color3"><input name="file" type="filename" value="g.png" /></image>
  <constant name="a" type="float"><input name="value" type="float" value="1" /></constant>"#;
    /// Colour and alpha from one picture, as `network_simplify` writes it.
    const TOGETHER: &str = r#"
  <image name="p" type="color4"><input name="file" type="filename" value="g.png" /></image>
  <convert name="c" type="color3"><input name="in" type="color4" nodename="p" /></convert>
  <extract name="a" type="float">
    <input name="in" type="color4" nodename="p" />
    <input name="index" type="integer" value="3" />
  </extract>"#;

    #[test]
    fn a_normal_map_is_read_as_a_vector() {
        let nodes = |space: &str, picture: &str| {
            format!(
                r#"
  <image name="c" type="color3"><input name="file" type="filename" value="g.png" {space} /></image>
  <constant name="a" type="float"><input name="value" type="float" value="1" /></constant>
  <mix name="m" type="color3">
    <input name="fg" type="color3" nodename="c" />
    <input name="bg" type="color3" value="0.5, 0.5, 1" />
    <input name="mix" type="float" value="0.5" />
  </mix>
  <convert name="v" type="vector3"><input name="in" type="color3" nodename="{picture}" /></convert>
  <normalmap name="n" type="vector3"><input name="in" type="vector3" nodename="v" /></normalmap>"#
            )
        };
        let read = |space: &str, picture: &str| {
            let text = nodes(space, picture);
            let mut n = net(&text);
            name_plain_numbers(&mut n);
            // The map as the surface's normal.
            let surface = n.terminal.clone();
            let surface = n.nodes.iter_mut().find(|n| n.name == surface).unwrap();
            surface.inputs[0] = input("geometry_normal", "vector3", NetValue::Node("n".into()));
            normals_as_vectors(&mut n);
            n
        };
        let n = read("", "c");
        let v = node(&n, "v");
        assert_eq!(v.id, "ND_image_vector3");
        assert_eq!(v.inputs[0].colorspace, None);
        assert!(n.nodes.iter().all(|n| n.name != "c"), "read once");
        // An sRGB one needs its conversion, and a mixed one is a colour.
        for (space, picture) in [(r#"colorspace="srgb_texture""#, "c"), ("", "m")] {
            let n = read(space, picture);
            assert_eq!(node(&n, "v").id, "ND_convert_color3_vector3");
        }
    }

    #[test]
    fn a_grey_picture_s_colour_is_its_red_three_times() {
        let mut n = net(APART);
        spread_grey(&mut n, &|_| true);
        let colour = node(&n, "c");
        assert_eq!(colour.id, "ND_convert_float_color3");
        let red = node(&n, reads(colour));
        assert_eq!(red.id, "ND_extract_color3");
        let picture = node(&n, reads(red));
        assert_eq!(picture.id, "ND_image_color3");
        assert_eq!(picture.inputs[0].ty, "filename");
    }

    #[test]
    fn a_grey_picture_s_alpha_is_left_alone() {
        let mut n = net(TOGETHER);
        let alpha = node(&n, "a").clone();
        spread_grey(&mut n, &|_| true);
        let red = node(&n, reads(node(&n, "c")));
        assert_eq!((red.id.as_str(), reads(red)), ("ND_extract_color4", "p"));
        assert_eq!(node(&n, "a"), &alpha);
        assert_eq!(node(&n, "p").id, "ND_image_color4");
    }

    #[test]
    fn a_colour_picture_stays_as_it_is() {
        for nodes in [APART, TOGETHER] {
            let mut n = net(nodes);
            let before = n.clone();
            spread_grey(&mut n, &|_| false);
            assert_eq!(n, before);
        }
    }

    #[test]
    fn a_picture_without_a_colour_space_is_plain_numbers() {
        let mut n = net(APART);
        name_plain_numbers(&mut n);
        let space = |n: &Network| node(n, "c").inputs[0].colorspace.clone();
        assert_eq!(space(&n).as_deref(), Some(LINEAR));
        n.nodes[0].inputs[0].colorspace = Some("srgb_texture".into());
        name_plain_numbers(&mut n);
        assert!(
            n.inputs()
                .any(|i| i.colorspace.as_deref() == Some("srgb_texture"))
        );
    }

    #[test]
    fn grey_files_are_told_from_colour_ones() {
        let dir = std::env::temp_dir().join(format!("operandi-grey-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let save = |name: &str, p: image::DynamicImage| {
            let path = dir.join(name);
            p.save(&path).unwrap();
            path
        };
        let grey = image::DynamicImage::new_luma16(2, 2);
        let grey_alpha = image::DynamicImage::new_luma_a8(2, 2);
        let colour = image::DynamicImage::new_rgb8(2, 2);
        assert!(is_grey(&save("grey.png", grey)));
        assert!(is_grey(&save("grey-alpha.png", grey_alpha)));
        assert!(!is_grey(&save("colour.png", colour)));
        assert!(!is_grey(&dir.join("missing.png")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
