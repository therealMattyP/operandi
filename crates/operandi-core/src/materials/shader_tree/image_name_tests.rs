//! Image layer names and name-to-Effect rules (spec MIT, issue #1743).
use super::*;
use crate::backdrop::ImageColorspace;
use crate::{Command, Editor};

fn edit(e: &mut Editor, edit: ShaderTreeEdit) {
    e.dispatch(Command::ShaderTree(edit)).unwrap();
}

/// A new Image Map layer (no image yet); its id.
fn add_map(e: &mut Editor) -> NodeId {
    edit(
        e,
        ShaderTreeEdit::Add {
            layer: NewLayer::ImageMap,
            selected: None,
        },
    );
    e.scene.shader_tree.next_id - 1
}

fn set_image(e: &mut Editor, node: NodeId, path: Option<&str>) {
    edit(
        e,
        ShaderTreeEdit::SetImage {
            node,
            image: path.map(|p| (p.to_owned(), 8, 8)),
        },
    );
}

fn rename(e: &mut Editor, node: NodeId, name: &str) {
    let mut n = e.scene.shader_tree.get(node).unwrap().clone();
    n.name = name.into();
    edit(
        e,
        ShaderTreeEdit::Replace {
            node: n,
            continuing: false,
        },
    );
}

fn name(e: &Editor, node: NodeId) -> String {
    e.scene.shader_tree.get(node).unwrap().name.clone()
}

fn effect(e: &Editor, node: NodeId) -> TextureEffect {
    match &e.scene.shader_tree.get(node).unwrap().kind {
        NodeKind::Texture(t) => t.effect,
        _ => panic!("not a texture"),
    }
}

fn locator_name(e: &Editor, node: NodeId) -> String {
    let NodeKind::Texture(t) = &e.scene.shader_tree.get(node).unwrap().kind else {
        panic!("not a texture");
    };
    e.scene.item(t.locator.unwrap()).unwrap().name.clone()
}

fn colorspace(e: &Editor, node: NodeId) -> ImageColorspace {
    let id = e.scene.shader_tree.layer_image(node).unwrap();
    e.scene
        .images
        .iter()
        .find(|i| i.id == id)
        .unwrap()
        .colorspace
}

/// MIT-23/24: the measured matches and misses, any case.
#[test]
fn map_words_match_after_the_first_separator() {
    use TextureEffect::*;
    for (n, want) in [
        ("brick_normal", Normal),
        ("brick-normal", Normal),
        ("brick normal", Normal),
        ("brick_normal_2k", Normal),
        ("brick_2k_Normal", Normal),
        ("brick_normalmap", Normal),
        ("brick_nrm", Normal),
        ("brick_NORMAL", Normal),
        ("brick_gloss", Roughness),
        ("brick_Opacity", Stencil),
        ("brick_metalness", Metallic),
        ("brick_disp", Displacement),
        ("brick_col", DiffuseColor),
        ("brick_DIFFUSE", DiffuseColor),
        ("brick_Albedo", DiffuseColor),
        ("mystuff_rgh", Roughness),
        // MIT-27: the one measured tie.
        ("brick_Normal_Roughness", Normal),
    ] {
        let got = effect_for_name(&image_layer_name(n)).map(|r| r.effect);
        assert_eq!(got, Some(want), "{n}");
    }
    for n in [
        "normal_brick",
        "nrm_brick",
        "brick.normal",
        "brickdiffuse",
        "brick_rough",
        "brick_spec",
        "foo_metallic",
        "brick_height",
        "plain",
    ] {
        assert_eq!(effect_for_name(&image_layer_name(n)), None, "{n}");
    }
    // MIT-26: data maps read as numbers; Opacity and gloss invert.
    let gloss = effect_for_name("x_gloss").unwrap();
    assert!(gloss.data && gloss.invert);
    let diffuse = effect_for_name("x_diffuse").unwrap();
    assert!(!diffuse.data && !diffuse.invert);
}

/// MIT-09/11/19/26: picking a picture for a new Image Map names the layer
/// and its locator after it and sets the Effect its name asks for, in the
/// same undo step.
#[test]
fn picking_an_image_names_the_layer_and_sets_its_effect() {
    let mut e = Editor::default();
    let map = add_map(&mut e);
    assert_eq!(effect(&e, map), TextureEffect::DiffuseColor);
    let before = e.scene.clone();
    set_image(&mut e, map, Some("/pics/brick_Normal.png"));
    assert_eq!(name(&e, map), "brick_Normal (Image)");
    assert_eq!(locator_name(&e, map), "brick_Normal (Image) (Texture)");
    assert_eq!(effect(&e, map), TextureEffect::Normal);
    assert_eq!(colorspace(&e, map), ImageColorspace::Raw);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before, "one undo step");

    // MIT-25: no map word: Diffuse Color, colour space left alone.
    let plain = add_map(&mut e);
    set_image(&mut e, plain, Some("/pics/plain.png"));
    assert_eq!(name(&e, plain), "plain (Image)");
    assert_eq!(effect(&e, plain), TextureEffect::DiffuseColor);
    assert_eq!(colorspace(&e, plain), ImageColorspace::Default);

    // MIT-10: a second layer on the same picture shares it, numbered.
    let again = add_map(&mut e);
    set_image(&mut e, again, Some("/pics/plain.png"));
    assert_eq!(name(&e, again), "plain (Image) (2)");
    assert_eq!(
        e.scene.shader_tree.layer_image(again),
        e.scene.shader_tree.layer_image(plain)
    );
}

/// MIT-12/42: the name follows the picture until the user renames the
/// layer; with no picture it reads "(none) (Image)".
#[test]
fn the_name_follows_the_image_until_renamed() {
    let mut e = Editor::default();
    let map = add_map(&mut e);
    set_image(&mut e, map, Some("/pics/first.png"));
    set_image(&mut e, map, Some("/pics/replacement.png"));
    assert_eq!(name(&e, map), "replacement (Image)");
    assert_eq!(locator_name(&e, map), "replacement (Image) (Texture)");
    set_image(&mut e, map, None);
    assert_eq!(name(&e, map), "(none) (Image)");
    set_image(&mut e, map, Some("/pics/back.png"));
    assert_eq!(name(&e, map), "back (Image)");

    rename(&mut e, map, "My Layer");
    set_image(&mut e, map, Some("/pics/other.png"));
    assert_eq!(name(&e, map), "My Layer", "a hand-made name stays");
}

/// MIT-21: renaming an image layer to a name with a map word switches
/// its Effect; gloss inverts (MIT-26).
#[test]
fn renaming_to_a_map_word_switches_the_effect() {
    let mut e = Editor::default();
    let map = add_map(&mut e);
    set_image(&mut e, map, Some("/pics/plain.png"));
    rename(&mut e, map, "renamed_rgh");
    assert_eq!(effect(&e, map), TextureEffect::Roughness);
    assert_eq!(colorspace(&e, map), ImageColorspace::Raw);
    rename(&mut e, map, "shiny_gloss");
    assert_eq!(effect(&e, map), TextureEffect::Roughness);
    assert!(e.scene.shader_tree.get(map).unwrap().layer.invert);
    // A name with no map word changes nothing else.
    rename(&mut e, map, "whatever");
    assert_eq!(effect(&e, map), TextureEffect::Roughness);
}

/// MIT-20: with Set Effect from Image Name off, names never set Effects.
#[test]
fn the_preference_off_keeps_diffuse_color() {
    let factory = crate::user_defaults::current();
    crate::user_defaults::set_current(crate::user_defaults::UserDefaults {
        image_name_effects: false,
        ..factory.clone()
    });
    let mut e = Editor::default();
    let map = add_map(&mut e);
    set_image(&mut e, map, Some("/pics/brick_normal.png"));
    assert_eq!(name(&e, map), "brick_normal (Image)");
    assert_eq!(effect(&e, map), TextureEffect::DiffuseColor);
    rename(&mut e, map, "x_rgh");
    assert_eq!(effect(&e, map), TextureEffect::DiffuseColor);
    assert_eq!(colorspace(&e, map), ImageColorspace::Default);
    crate::user_defaults::set_current(factory);
}

/// Jason 2026-12-19: files dropped in the Shader Tree or on a surface are
/// named after the picture too, and the name sets the Effect.
#[test]
fn dropped_files_are_named_after_the_picture() {
    let mut e = Editor::default();
    edit(
        &mut e,
        ShaderTreeEdit::AddImages {
            drop: Drop {
                parent: None,
                index: 0,
            },
            images: vec![
                ("/pics/wall_diffuse.png".into(), 8, 8),
                ("/pics/wall_rgh.png".into(), 8, 8),
            ],
        },
    );
    let find = |e: &Editor, n: &str| {
        e.scene
            .shader_tree
            .nodes
            .iter()
            .find(|x| x.name == n)
            .map(|x| x.id)
            .unwrap_or_else(|| panic!("no layer {n}"))
    };
    let diffuse = find(&e, "wall_diffuse (Image)");
    let rough = find(&e, "wall_rgh (Image)");
    assert_eq!(effect(&e, diffuse), TextureEffect::DiffuseColor);
    assert_eq!(effect(&e, rough), TextureEffect::Roughness);
    assert_eq!(colorspace(&e, rough), ImageColorspace::Raw);
    assert_eq!(locator_name(&e, rough), "wall_rgh (Image) (Texture)");

    // On a surface (MN-07.1).
    edit(
        &mut e,
        ShaderTreeEdit::AddImageForTag {
            tag: "Default".into(),
            image: ("/pics/tile_nrm.png".into(), 8, 8),
        },
    );
    let normal = find(&e, "tile_nrm (Image)");
    assert_eq!(effect(&e, normal), TextureEffect::Normal);
}

fn image_id(e: &Editor, name: &str) -> u64 {
    e.scene.images.iter().find(|i| i.name == name).unwrap().id
}

/// MIT-39: Rename changes only the image's name; an empty name is refused.
#[test]
fn renaming_an_image_keeps_its_file_and_layers() {
    let mut e = Editor::default();
    let map = add_map(&mut e);
    set_image(&mut e, map, Some("/pics/wood.png"));
    let wood = image_id(&e, "wood");
    edit(
        &mut e,
        ShaderTreeEdit::Clip(ClipEdit::Rename {
            image: wood,
            name: " Oak ".into(),
        }),
    );
    let entry = e.scene.images.iter().find(|i| i.id == wood).unwrap();
    assert_eq!(entry.name, "Oak");
    assert_eq!(entry.path, "/pics/wood.png");
    assert_eq!(e.scene.shader_tree.layer_image(map), Some(wood));
    assert!(
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Clip(
            ClipEdit::Rename {
                image: wood,
                name: "  ".into(),
            }
        )))
        .is_err()
    );
}

/// MIT-42: Delete takes the image out; its layers stay, settings kept,
/// with no image and "(none) (Image)" names. One undo step.
#[test]
fn deleting_an_image_empties_its_layers() {
    let mut e = Editor::default();
    let map = add_map(&mut e);
    set_image(&mut e, map, Some("/pics/brick_rgh.png"));
    let brick = image_id(&e, "brick_rgh");
    let before = e.scene.clone();
    edit(
        &mut e,
        ShaderTreeEdit::Clip(ClipEdit::Delete { image: brick }),
    );
    assert!(e.scene.images.is_empty());
    assert_eq!(e.scene.shader_tree.layer_image(map), None);
    assert_eq!(name(&e, map), "(none) (Image)");
    assert_eq!(locator_name(&e, map), "(none) (Image) (Texture)");
    assert_eq!(effect(&e, map), TextureEffect::Roughness, "settings kept");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
}

/// MIT-41: Replace puts another file under every user of the image: the
/// old entry goes, the new one comes last, layers keep their settings and
/// names made for the old image follow.
#[test]
fn replacing_an_image_moves_every_user_to_the_new_file() {
    let mut e = Editor::default();
    let first = add_map(&mut e);
    set_image(&mut e, first, Some("/pics/old.png"));
    let second = add_map(&mut e);
    set_image(&mut e, second, Some("/pics/old.png"));
    rename(&mut e, second, "Mine");
    let other = add_map(&mut e);
    set_image(&mut e, other, Some("/pics/zzz.png"));
    let old = image_id(&e, "old");
    edit(
        &mut e,
        ShaderTreeEdit::Clip(ClipEdit::Replace {
            image: old,
            path: "/pics/new_nrm.png".into(),
            width: 4,
            height: 4,
        }),
    );
    assert!(!e.scene.images.iter().any(|i| i.id == old));
    let new = e.scene.images.last().unwrap();
    assert_eq!(new.name, "new_nrm");
    assert_ne!(new.id, old);
    let new = new.id;
    assert_eq!(e.scene.shader_tree.layer_image(first), Some(new));
    assert_eq!(e.scene.shader_tree.layer_image(second), Some(new));
    assert_eq!(name(&e, first), "new_nrm (Image)");
    assert_eq!(name(&e, second), "Mine");
    // The follow rename sets the Effect its new name asks for (MIT-19).
    assert_eq!(effect(&e, first), TextureEffect::Normal);
    assert_eq!(
        e.scene.shader_tree.layer_image(other),
        Some(image_id(&e, "zzz"))
    );

    // Same base name from another folder: the new entry takes the name.
    let zzz = image_id(&e, "zzz");
    edit(
        &mut e,
        ShaderTreeEdit::Clip(ClipEdit::Replace {
            image: zzz,
            path: "/elsewhere/zzz.png".into(),
            width: 4,
            height: 4,
        }),
    );
    assert_eq!(e.scene.images.last().unwrap().name, "zzz");
    assert_eq!(name(&e, other), "zzz (Image)");
}
