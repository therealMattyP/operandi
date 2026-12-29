//! An OBJ file's `.mtl` materials as Shader Tree material groups (spec
//! obj-mtl-materials-2026-12-06, MTL-01..28).
//!
//! Every `newmtl` definition with at least one statement becomes a group
//! masked to that material tag, named "<name> (Material)", holding a
//! Material ("Material", "Material (2)"...) and an image layer per
//! recognised map line. Groups come in definition order, the first on
//! top, directly below the Base Shader.
//!
//! Departures (Jason, 2026-12-06): the scene keeps its Base Material
//! (MTL-Q02), and `_NNN` sequences in names are not decoded (MTL-09,
//! MTL-Q03). A `usemtl` name that polygons use but no definition has
//! (MTL-08 gives it no group) gets a plain group below the others, in
//! first-use order, with or without a library (MTL-D3). Operandi's Material fields take 0 to 1, so out-of-range
//! colours and roughness are clamped (MTL-13, MTL-15, MTL-Q04).
use super::obj_read::MaterialStatements;
use crate::shader_tree::{
    Drop, GroupMask, Layer, MaterialChannels, NewLayer, Node, NodeId, NodeKind, ShaderTree,
    TagMask, TagType, TextureEffect, TextureLayer, TextureSource,
};
use crate::{Result, Scene};
use std::path::{Path, PathBuf};

/// The most bytes a .mtl library may have: a material library is a few
/// lines per material, so 64 MB is far more than any real one.
const MAX_MTL_BYTES: u64 = 64 << 20;

/// The Diffuse and Specular Amount a `Kd` / `Ks` colour sets (MTL-13,
/// MTL-14).
const COLOUR_AMOUNT: f64 = 1.;

/// The Luminous Intensity a `Ka` colour sets (MTL-16).
const KA_LUMINOUS_INTENSITY: f64 = 1.;

/// The roughness `Ns` ≤ 0 gives (MTL-15).
const ROUGHNESS_AT_NO_EXPONENT: f64 = 1.;

/// MTL-15: roughness = `ROUGHNESS_AT_ONE` − `ROUGHNESS_PER_DOUBLING` ×
/// log2(Ns), matching every measured point to six decimals.
const ROUGHNESS_AT_ONE: f64 = 1.2;
const ROUGHNESS_PER_DOUBLING: f64 = 0.1;

/// The layer name of a map whose picture isn't there (MTL-26).
const MISSING_PICTURE_LAYER: &str = "(none) (Image)";

/// A map line that makes an image layer (MTL-21).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct MtlMap {
    pub effect: TextureEffect,
    /// `map_d` reads opacity, so its layer is inverted.
    pub invert: bool,
    /// The picture's path as written, options taken off (MTL-24, MTL-25).
    pub path: String,
}

/// One `newmtl` definition of a .mtl library.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct MtlDefinition {
    pub name: String,
    /// Any statement line after `newmtl` (MTL-04: none, no group).
    pub has_statements: bool,
    pub kd: Option<[f64; 3]>,
    pub ks: Option<[f64; 3]>,
    pub ka: Option<[f64; 3]>,
    pub ns: Option<f64>,
    pub d: Option<f64>,
    /// `illum 1` turns smoothing off (MTL-19).
    pub flat: bool,
    /// In line order (MTL-22).
    pub maps: Vec<MtlMap>,
}

/// Roughness for a .mtl specular exponent (MTL-15), before clamping.
pub(super) fn roughness_for_exponent(ns: f64) -> f64 {
    if ns > 0. {
        ROUGHNESS_AT_ONE - ROUGHNESS_PER_DOUBLING * ns.log2()
    } else {
        ROUGHNESS_AT_NO_EXPONENT
    }
}

/// A library's definitions, in file order (a name defined twice is two
/// definitions, MTL-04). Keywords are case-insensitive, `#` starts a
/// comment (MTL-11); lines before the first `newmtl` are skipped.
pub(super) fn parse(text: &str) -> Vec<MtlDefinition> {
    let mut out: Vec<MtlDefinition> = Vec::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        let Some(keyword) = line.split_whitespace().next() else {
            continue;
        };
        let rest = line[keyword.len()..].trim();
        let keyword = keyword.to_ascii_lowercase();
        if keyword == "newmtl" {
            out.push(MtlDefinition {
                name: rest.to_owned(),
                ..Default::default()
            });
            continue;
        }
        if let Some(definition) = out.last_mut() {
            definition.has_statements = true;
            read_statement(definition, &keyword, rest);
        }
    }
    // A `newmtl` with no name can't mask anything.
    out.retain(|d| !d.name.is_empty());
    out
}

/// One statement of a definition: lower-case `keyword` and the text after
/// it. Statements MTL-20 lists, and unknown ones, change nothing.
fn read_statement(definition: &mut MtlDefinition, keyword: &str, rest: &str) {
    let number = || rest.split_whitespace().next()?.parse::<f64>().ok();
    let map = |effect, invert| {
        picture_path(rest).map(|path| MtlMap {
            effect,
            invert,
            path,
        })
    };
    let found = match keyword {
        "kd" => {
            definition.kd = colour(rest).or(definition.kd);
            None
        }
        "ks" => {
            definition.ks = colour(rest).or(definition.ks);
            None
        }
        "ka" => {
            definition.ka = colour(rest).or(definition.ka);
            None
        }
        "ns" => {
            definition.ns = number().or(definition.ns);
            None
        }
        "d" => {
            definition.d = number().or(definition.d);
            None
        }
        "illum" => {
            definition.flat = number() == Some(1.);
            None
        }
        "map_kd" => map(TextureEffect::DiffuseColor, false),
        "map_ks" => map(TextureEffect::SpecularColor, false),
        "map_d" => map(TextureEffect::TransparentAmount, true),
        "map_bump" => map(TextureEffect::Bump, false),
        "map_ka" => map(TextureEffect::LuminousColor, false),
        _ => None,
    };
    definition.maps.extend(found);
}

/// An `r g b` colour; fewer than three numbers is no colour (MTL-13).
fn colour(rest: &str) -> Option<[f64; 3]> {
    let mut numbers = rest.split_whitespace().map(str::parse::<f64>);
    let mut next = || numbers.next()?.ok().filter(|v| v.is_finite());
    Some([next()?, next()?, next()?])
}

/// How many values a map option takes at most (MTL-24; `-o`, `-s` and
/// `-t` take one to three numbers).
fn option_values(option: &str) -> Option<usize> {
    match option.to_ascii_lowercase().as_str() {
        "-blendu" | "-blendv" | "-bm" | "-boost" | "-cc" | "-clamp" | "-imfchan" | "-texres"
        | "-type" => Some(1),
        "-mm" => Some(2),
        "-o" | "-s" | "-t" => Some(3),
        _ => None,
    }
}

/// A map line's picture path: the text after its options, trimmed,
/// spaces kept (MTL-25). Quotes stay.
fn picture_path(rest: &str) -> Option<String> {
    let mut rest = rest.trim_start();
    while let Some(word) = rest.split_whitespace().next() {
        let Some(most) = option_values(word) else {
            break;
        };
        rest = rest[word.len()..].trim_start();
        for taken in 0..most {
            let Some(value) = rest.split_whitespace().next() else {
                break;
            };
            // `-o 0.5 tex.png`: the optional second and third numbers.
            if taken > 0 && value.parse::<f64>().is_err() {
                break;
            }
            rest = rest[value.len()..].trim_start();
        }
    }
    let path = rest.trim();
    (!path.is_empty()).then(|| path.to_owned())
}

/// The .mtl an `mtllib` line names: its file name only, beside the OBJ
/// (MTL-01, MTL-02).
fn library_path(line: &str, folder: &Path) -> Option<PathBuf> {
    let clean = line.replace('\\', "/");
    let name = Path::new(&clean).file_name()?;
    Some(folder.join(name))
}

/// A map's picture: relative paths from the OBJ's folder, `\` as a
/// folder separator, no searching (MTL-25). `None` when it isn't there.
fn picture_file(path: &str, folder: &Path) -> Option<PathBuf> {
    let clean = PathBuf::from(path.replace('\\', "/"));
    let file = if clean.is_absolute() {
        clean
    } else {
        folder.join(clean)
    };
    file.is_file().then_some(file)
}

/// Every definition of the libraries `statements` names, beside the OBJ
/// in `folder`, first library first. A library that isn't there is
/// skipped without a note (MTL-03); one that can't be read is noted.
fn read_libraries(
    statements: &MaterialStatements,
    folder: &Path,
    notes: &mut Vec<String>,
) -> Vec<MtlDefinition> {
    let mut out = Vec::new();
    for line in &statements.libraries {
        let Some(path) = library_path(line, folder).filter(|p| p.is_file()) else {
            continue;
        };
        match operandi_files::read_whole_with(&path, MAX_MTL_BYTES, &mut |_, _| true) {
            Ok(bytes) => out.extend(parse(&String::from_utf8_lossy(&bytes))),
            Err(e) => notes.push(format!("Material library not read: {e}")),
        }
    }
    out
}

/// The Material's settings for `definition` (MTL-12..20), clamped into
/// the ranges Operandi's fields take. `ignore_ambient` skips `Ka`.
/// A new Material layer's values: what a first Shader Tree edit gives a
/// tag's group (no bump or displacement, unlike the Base Material).
pub(super) fn new_material() -> MaterialChannels {
    match NewLayer::Material.kind() {
        NodeKind::Material(m) => *m,
        _ => unreachable!("a new Material layer is a Material"),
    }
}

pub(super) fn channels(definition: &MtlDefinition, ignore_ambient: bool) -> MaterialChannels {
    let mut m = MaterialChannels::default();
    let unit = |c: [f64; 3]| c.map(|v| v.clamp(0., 1.));
    if let Some(kd) = definition.kd {
        m.diffuse_color = unit(kd);
        m.diffuse_amount = COLOUR_AMOUNT;
    }
    if let Some(ks) = definition.ks {
        m.specular_color = unit(ks);
        m.specular_amount = COLOUR_AMOUNT;
    }
    if let Some(ns) = definition.ns.filter(|n| n.is_finite()) {
        m.roughness = roughness_for_exponent(ns).clamp(0., 1.);
    }
    if let Some(ka) = definition.ka.filter(|_| !ignore_ambient) {
        m.luminous_color = unit(ka);
        m.luminous_intensity = KA_LUMINOUS_INTENSITY;
    }
    if let Some(d) = definition.d.filter(|d| d.is_finite()) {
        m.transparent_amount = (1. - d).clamp(0., 1.);
    }
    if definition.flat {
        m.smoothing = 0.;
    }
    m
}

/// Insert a layer into `tree` at `drop`; its id.
fn insert(tree: &mut ShaderTree, drop: Drop, name: String, kind: NodeKind, layer: Layer) -> NodeId {
    let id = tree.next_id;
    let at = tree.slot(drop);
    tree.nodes.insert(
        at,
        Node {
            id,
            parent: drop.parent,
            name,
            layer,
            kind,
            extras: Default::default(),
        },
    );
    tree.next_id += 1;
    id
}

/// The image layer for `map` (MTL-23, MTL-26, MTL-27): named after the
/// picture, or "(none) (Image)" with no image when it isn't there.
fn map_layer(scene: &mut Scene, map: &MtlMap, folder: &Path) -> Result<(String, NodeKind, Layer)> {
    let picture = picture_file(&map.path, folder).and_then(|file| {
        let size = crate::node_graph::picture_size(&file).ok()?;
        Some((file, size))
    });
    let (image, base) = match picture {
        Some((file, (w, h))) => {
            let image = scene.image_for_path(&file.to_string_lossy(), w, h)?;
            let stem = file
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            (Some(image), format!("{stem} (Image)"))
        }
        None => (None, MISSING_PICTURE_LAYER.to_owned()),
    };
    let mut kind = NewLayer::ImageMap.kind();
    if let NodeKind::Texture(TextureLayer { source, effect, .. }) = &mut kind {
        if let TextureSource::ImageMap { image: slot, .. } = source {
            *slot = image;
        }
        *effect = map.effect;
    }
    let layer = Layer {
        invert: map.invert,
        ..Layer::default()
    };
    Ok((scene.shader_tree.unique_name(&base), kind, layer))
}

/// Add `definition`'s group at sibling place `at` under Render: the
/// group, its Material at the bottom, then its maps, the last line on top
/// (MTL-22).
/// The "<name> (Material)" group masked to `definition`'s tag, at `at`.
fn insert_group(tree: &mut ShaderTree, definition: &MtlDefinition, at: Drop) -> NodeId {
    let name = tree.unique_name(&format!("{} (Material)", definition.name));
    let mask = GroupMask {
        tag_type: TagType::Material,
        tag: TagMask::Name(definition.name.clone()),
        ..Default::default()
    };
    insert(tree, at, name, NodeKind::Group(mask), Layer::default())
}

fn add_group(
    scene: &mut Scene,
    definition: &MtlDefinition,
    at: Drop,
    folder: &Path,
    ignore_ambient: bool,
) -> Result<()> {
    let tree = &mut scene.shader_tree;
    let group = insert_group(tree, definition, at);
    let inside = Drop {
        parent: Some(group),
        index: 0,
    };
    let material = Box::new(channels(definition, ignore_ambient));
    let name = tree.unique_name("Material");
    insert(
        tree,
        inside,
        name,
        NodeKind::Material(material),
        Layer::default(),
    );
    for map in &definition.maps {
        let (name, kind, layer) = map_layer(scene, map, folder)?;
        insert(&mut scene.shader_tree, inside, name, kind, layer);
    }
    Ok(())
}

/// Give `scene` (an OBJ file's new scene) a material group per `.mtl`
/// definition the file's `mtllib` lines lead to (MTL-01..07). Nothing
/// happens without a library. Image layers get their Texture Locators.
/// A group for a `usemtl` name no library defines (departure MTL-D3): the
/// same "<name> (Material)" group with a plain Material that the first
/// Shader Tree edit would otherwise make later, so every name used shows
/// in the tree right after import.
fn add_plain_group(scene: &mut Scene, tag: &str, at: Drop) {
    let mut material = new_material();
    material.copy_from(&scene.material_or_default(tag));
    let definition = MtlDefinition {
        name: tag.to_owned(),
        ..Default::default()
    };
    let tree = &mut scene.shader_tree;
    let group = insert_group(tree, &definition, at);
    let name = tree.unique_name("Material");
    let inside = Drop {
        parent: Some(group),
        index: 0,
    };
    insert(
        tree,
        inside,
        name,
        NodeKind::Material(Box::new(material)),
        Layer::default(),
    );
}

pub(super) fn add_materials(
    scene: &mut Scene,
    obj: &Path,
    statements: &MaterialStatements,
    ignore_ambient: bool,
    notes: &mut Vec<String>,
) -> Result<()> {
    let folder = obj.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut definitions: Vec<MtlDefinition> = read_libraries(statements, &folder, notes)
        .into_iter()
        .filter(|d| d.has_statements)
        .collect();
    let defined: std::collections::HashSet<String> =
        definitions.iter().map(|d| d.name.clone()).collect();
    let plain = statements
        .materials
        .iter()
        .filter(|name| !defined.contains(*name))
        .map(|name| MtlDefinition {
            name: name.clone(),
            ..Default::default()
        });
    let first_plain = definitions.len();
    definitions.extend(plain);
    if definitions.is_empty() {
        return Ok(());
    }
    let first = scene.shader_tree.add_target(NewLayer::Group, None);
    for (k, definition) in definitions.iter().enumerate() {
        let at = Drop {
            parent: first.parent,
            index: first.index + k,
        };
        if k < first_plain {
            add_group(scene, definition, at, &folder, ignore_ambient)?;
        } else {
            add_plain_group(scene, &definition.name, at);
        }
    }
    let mut next = scene.next_id;
    scene.give_layers_locators(&mut next, true)?;
    scene.next_id = scene.next_id.max(next);
    scene.shader_tree.validate()
}
