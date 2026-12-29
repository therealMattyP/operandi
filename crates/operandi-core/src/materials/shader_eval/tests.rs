//! Tests for the shader tree evaluator.
use super::*;
use crate::shader_tree::{Layer, NewLayer, Node};

fn ctx<'a>(material: &'a str) -> Context<'a> {
    Context {
        item: 1,
        ancestors: &[],
        material,
        part: None,
        sets: &[],
        locators: &[],
    }
}
#[test]
fn eval_matches_folding_and_reads_images() {
    let folded = Expr::mix(
        Mix::Overlay,
        Expr::scalar(0.7),
        Expr::Const([0.2, 0.5, 0.9]),
        Expr::Const([0.6, 0.1, 0.4]),
    );
    let lazy = Expr::Mix {
        mode: Mix::Overlay,
        fac: Box::new(Expr::scalar(0.7)),
        a: Box::new(Expr::Const([0.2, 0.5, 0.9])),
        b: Box::new(Expr::Const([0.6, 0.1, 0.4])),
    };
    let none = |_: u64, _: Filtering| [0.; 4];
    assert!(near(lazy.eval(&none), folded.constant().unwrap()));
    let img = |id: u64, _: Filtering| {
        assert_eq!(id, 7);
        [1., 0.5, 0., 0.25]
    };
    let lookup = || Box::new(ImageLookup::uv(7, Filtering::Bilinear));
    let tinted = Expr::times(Expr::ImageColor(lookup()), Expr::scalar(0.5));
    assert!(near(tinted.eval(&img), [0.5, 0.25, 0.]));
    assert!(near(Expr::ImageAlpha(lookup()).eval(&img), [0.25; 3]));
    let luma = Expr::luma(Expr::ImageColor(lookup()));
    assert!(near(luma.eval(&img), [0.2126 + 0.7152 * 0.5; 3]));
}
fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}
fn value(s: &Surface, ch: Ch) -> [f64; 3] {
    s.get(ch).constant().expect("constant")
}
fn set_layer(tree: &mut ShaderTree, id: NodeId, f: impl FnOnce(&mut Node)) {
    let mut node = tree.get(id).unwrap().clone();
    f(&mut node);
    tree.replace(node).unwrap();
}
fn constant(
    tree: &mut ShaderTree,
    parent: NodeId,
    effect: TextureEffect,
    color: [f64; 3],
    value: f64,
    layer: Layer,
) -> NodeId {
    let id = tree.add(NewLayer::Constant, Some(parent)).unwrap();
    set_layer(tree, id, |n| {
        n.layer = layer;
        if let NodeKind::Texture(t) = &mut n.kind {
            t.effect = effect;
            t.source = TextureSource::Constant { color, value };
        }
    });
    id
}
fn layer(blend: BlendMode, opacity: f64) -> Layer {
    Layer {
        blend,
        opacity,
        ..Layer::default()
    }
}
/// A tree whose Base Material has luminous colour (0.8, 0.4, 0.2) at
/// intensity 1, and an empty group above it with `blend`/`opacity`.
fn measured_setup(blend: BlendMode, opacity: f64) -> (ShaderTree, NodeId) {
    let mut tree = ShaderTree::default();
    set_layer(&mut tree, 4, |n| {
        if let NodeKind::Material(m) = &mut n.kind {
            m.luminous_color = [0.8, 0.4, 0.2];
            m.luminous_intensity = 1.;
        }
    });
    let group = tree.add(NewLayer::Group, Some(4)).unwrap();
    set_layer(&mut tree, group, |n| n.layer = layer(blend, opacity));
    (tree, group)
}

#[test]
fn default_tree_gives_the_default_material() {
    let s = ShaderTree::default().evaluate(&ctx("Default"));
    let m = MaterialChannels::default();
    assert!(near(value(&s, Ch::DiffuseColor), m.diffuse_color));
    assert_eq!(s.shader, ShaderChannels::default());
    let p = s.principled();
    assert!(p.inputs.iter().all(|(_, e)| e.constant().is_some()));
}

#[test]
fn group_folds_first_then_blends_as_one_layer() {
    // §8 item 7: Normal 50 % over { red Normal, Multiply 0.5 }.
    let (mut tree, group) = measured_setup(BlendMode::Normal, 0.5);
    let e = TextureEffect::LuminousColor;
    // Each new layer lands at the top of the group.
    let red = constant(
        &mut tree,
        group,
        e,
        [1., 0., 0.],
        0.,
        layer(BlendMode::Normal, 1.),
    );
    constant(
        &mut tree,
        group,
        e,
        [0.5; 3],
        0.,
        layer(BlendMode::Multiply, 1.),
    );
    let kids: Vec<_> = tree.children(Some(group)).map(|n| n.id).collect();
    assert_eq!(*kids.last().unwrap(), red, "{kids:?}");
    let s = tree.evaluate(&ctx("Default"));
    assert!(near(value(&s, Ch::LuminousColor), [0.65, 0.2, 0.1]));
}

#[test]
fn group_add_blends_every_channel() {
    // §8 item 7: Add 100 % over { Normal 0.1 } doubles the untouched
    // luminous intensity too.
    let (mut tree, group) = measured_setup(BlendMode::Add, 1.);
    constant(
        &mut tree,
        group,
        TextureEffect::LuminousColor,
        [0.1; 3],
        0.,
        layer(BlendMode::Normal, 1.),
    );
    let s = tree.evaluate(&ctx("Default"));
    let c = value(&s, Ch::LuminousColor);
    let i = value(&s, Ch::LuminousIntensity)[0];
    assert!(near(c.map(|v| v * i), [1.8, 1.0, 0.6]), "{c:?} × {i}");
}

#[test]
fn group_multiply_and_zero_opacity() {
    let (mut tree, group) = measured_setup(BlendMode::Multiply, 1.);
    constant(
        &mut tree,
        group,
        TextureEffect::LuminousColor,
        [0.5; 3],
        0.,
        layer(BlendMode::Normal, 1.),
    );
    let s = tree.evaluate(&ctx("Default"));
    assert!(near(value(&s, Ch::LuminousColor), [0.4, 0.2, 0.1]));
    set_layer(&mut tree, group, |n| n.layer.opacity = 0.5);
    let s = tree.evaluate(&ctx("Default"));
    assert!(near(value(&s, Ch::LuminousColor), [0.6, 0.3, 0.15]));
    set_layer(&mut tree, group, |n| n.layer.opacity = 0.);
    let s = tree.evaluate(&ctx("Default"));
    assert!(near(value(&s, Ch::LuminousColor), [0.8, 0.4, 0.2]));
}

#[test]
fn texture_only_group_starts_from_below() {
    // §8 item 5: Multiply 0.5 alone in a masked group halves the base.
    let (mut tree, group) = measured_setup(BlendMode::Normal, 1.);
    set_layer(&mut tree, group, |n| {
        if let NodeKind::Group(g) = &mut n.kind {
            g.tag = TagMask::Name("Red".into());
        }
    });
    constant(
        &mut tree,
        group,
        TextureEffect::LuminousColor,
        [0.5; 3],
        0.,
        layer(BlendMode::Multiply, 1.),
    );
    let s = tree.evaluate(&ctx("Red"));
    assert!(near(value(&s, Ch::LuminousColor), [0.4, 0.2, 0.1]));
    // Other polygons don't see the masked group.
    let s = tree.evaluate(&ctx("Blue"));
    assert!(near(value(&s, Ch::LuminousColor), [0.8, 0.4, 0.2]));
}

#[test]
fn layer_mask_hides_only_the_layer_directly_above() {
    // §8 item 4: black mask under red: red gone; with blue on top of
    // red, the mask under blue leaves red showing. New layers land at
    // the top of the folder.
    let e = TextureEffect::DiffuseColor;
    let n = layer(BlendMode::Normal, 1.);
    let mut tree = ShaderTree::default();
    let folder = tree.add(NewLayer::Folder, Some(4)).unwrap();
    constant(
        &mut tree,
        folder,
        TextureEffect::LayerMask,
        [0.; 3],
        0.,
        n.clone(),
    );
    constant(&mut tree, folder, e, [1., 0., 0.], 0., n.clone());
    let s = tree.evaluate(&ctx("Default"));
    assert!(near(
        value(&s, Ch::DiffuseColor),
        MaterialChannels::default().diffuse_color
    ));

    let mut tree = ShaderTree::default();
    let folder = tree.add(NewLayer::Folder, Some(4)).unwrap();
    constant(&mut tree, folder, e, [1., 0., 0.], 0., n.clone());
    constant(
        &mut tree,
        folder,
        TextureEffect::LayerMask,
        [0.; 3],
        0.,
        n.clone(),
    );
    constant(&mut tree, folder, e, [0., 0., 1.], 0., n);
    let s = tree.evaluate(&ctx("Default"));
    assert!(near(value(&s, Ch::DiffuseColor), [1., 0., 0.]));
}

#[test]
fn group_masks_combine_by_their_own_blend() {
    // §8 item 6: two 0.5 masks: 0.5 when the upper is Normal, 0.25
    // when Multiply. Seen through a red Normal layer in the group.
    for (upper, expected) in [(BlendMode::Normal, 0.5), (BlendMode::Multiply, 0.25)] {
        let mut tree = ShaderTree::default();
        set_layer(&mut tree, 4, |n| {
            if let NodeKind::Material(m) = &mut n.kind {
                m.diffuse_color = [0.; 3];
            }
        });
        let group = tree.add(NewLayer::Group, Some(4)).unwrap();
        let n = layer(BlendMode::Normal, 1.);
        constant(
            &mut tree,
            group,
            TextureEffect::DiffuseColor,
            [1., 0., 0.],
            0.,
            n.clone(),
        );
        constant(&mut tree, group, TextureEffect::GroupMask, [0.; 3], 0.5, n);
        constant(
            &mut tree,
            group,
            TextureEffect::GroupMask,
            [0.; 3],
            0.5,
            layer(upper, 1.),
        );
        let s = tree.evaluate(&ctx("Default"));
        assert!(
            near(value(&s, Ch::DiffuseColor), [expected, 0., 0.]),
            "{upper:?}"
        );
    }
}

#[test]
fn topmost_applicable_shader_wins() {
    // §8 item 8: an item-masked shader below the Base Shader does
    // nothing; above it, it hides the item from the camera.
    let mut tree = ShaderTree::default();
    let group = tree.add(NewLayer::Group, Some(4)).unwrap();
    set_layer(&mut tree, group, |n| {
        if let NodeKind::Group(g) = &mut n.kind {
            g.item = ItemMask::Item(1);
        }
    });
    let shader = tree.add(NewLayer::Shader, Some(group)).unwrap();
    set_layer(&mut tree, shader, |n| {
        if let NodeKind::Shader(s) = &mut n.kind {
            s.visible_to_camera = false;
        }
    });
    // The group sits right above the Base Material, below the Base Shader.
    assert!(tree.evaluate(&ctx("Default")).shader.visible_to_camera);
    // Move the group to the top of Render.
    tree.move_to(
        &[group],
        crate::shader_tree::Drop {
            parent: None,
            index: 0,
        },
    )
    .unwrap();
    assert!(!tree.evaluate(&ctx("Default")).shader.visible_to_camera);
    // Another item isn't affected.
    let other = Context {
        item: 2,
        ..ctx("Default")
    };
    assert!(tree.evaluate(&other).shader.visible_to_camera);
}

#[test]
fn image_maps_keep_an_expression() {
    let mut tree = ShaderTree::default();
    let id = tree.add(NewLayer::ImageMap, Some(4)).unwrap();
    set_layer(&mut tree, id, |n| {
        n.layer.opacity = 0.5;
        if let NodeKind::Texture(t) = &mut n.kind
            && let TextureSource::ImageMap { image, .. } = &mut t.source
        {
            *image = Some(9);
        }
    });
    let s = tree.evaluate(&ctx("Default"));
    let mut images = Vec::new();
    s.get(Ch::DiffuseColor).images(&mut images);
    assert_eq!(images, vec![9]);
    assert!(s.get(Ch::Roughness).constant().is_some());
}

/// The default tree with its Base Material changed by `f`, translated.
fn translated(f: impl FnOnce(&mut MaterialChannels)) -> Principled {
    let mut tree = ShaderTree::default();
    base_material(&mut tree, f);
    tree.evaluate(&ctx("Default")).principled()
}

#[test]
fn base_color_is_diffuse_color_except_physically_based() {
    let p = translated(|m| {
        m.diffuse_color = [0.6; 3];
        m.diffuse_amount = 0.8;
    });
    assert!((input(&p, Input::BaseColor).unwrap() - 0.6).abs() < 1e-9);
    let p = translated(|m| {
        m.diffuse_color = [0.6; 3];
        m.diffuse_amount = 0.8;
        m.shading_model = ShadingModel::PhysicallyBased;
    });
    assert!((input(&p, Input::BaseColor).unwrap() - 0.48).abs() < 1e-9);
    // Traditional and Energy Conserving color as Principled (ST-Q28).
    for model in [ShadingModel::Traditional, ShadingModel::EnergyConserving] {
        let p = translated(|m| {
            m.diffuse_color = [0.6; 3];
            m.diffuse_amount = 0.8;
            m.shading_model = model;
        });
        assert!((input(&p, Input::BaseColor).unwrap() - 0.6).abs() < 1e-9);
    }
}

#[test]
fn specular_amount_is_a_straight_line_at_ior_1_5() {
    for (amount, reflectance) in [(0.25, 0.02), (0.5, 0.04), (1.0, 0.08)] {
        let p = translated(|m| m.specular_amount = amount);
        assert_eq!(input(&p, Input::Ior), Some(1.5));
        let level = input(&p, Input::SpecularIorLevel).unwrap();
        assert!((level - amount).abs() < 1e-9);
        // Cycles: F0 = ((n − 1) / (n + 1))² × 2 × level.
        let f0 = (0.5f64 / 2.5).powi(2) * 2. * level;
        assert!((f0 - reflectance).abs() < 1e-9, "{amount}: {f0}");
    }
    // Transparent surfaces reflect the same way.
    let p = translated(|m| {
        m.transparent_amount = 1.;
        m.refractive_index = 1.33;
    });
    assert_eq!(input(&p, Input::Ior), Some(1.5));
    assert_eq!(input(&p, Input::SpecularIorLevel), Some(0.5));
}

/// What Cycles reflects straight on: ((n − 1) / (n + 1))² × 2 × level.
fn rendered_f0(p: &Principled) -> f64 {
    let n = input(p, Input::Ior).unwrap();
    ((n - 1.) / (n + 1.)).powi(2) * 2. * input(p, Input::SpecularIorLevel).unwrap()
}

/// SPA-01: the three older models reflect Specular Amount itself, up to
/// the 99 % Cycles can.
#[test]
fn other_models_reflect_the_specular_amount_itself() {
    for model in [
        ShadingModel::Traditional,
        ShadingModel::EnergyConserving,
        ShadingModel::PhysicallyBased,
    ] {
        for (amount, f0) in [(0., 0.), (0.04, 0.04), (0.25, 0.25), (0.5, 0.5), (1., 0.99)] {
            let p = translated(|m| {
                m.shading_model = model;
                m.specular_amount = amount;
            });
            assert!((rendered_f0(&p) - f0).abs() < 1e-9, "{model:?} {amount}");
        }
        // Use Refractive Index still sets the reflection alone.
        let p = translated(|m| {
            m.shading_model = model;
            m.specular_amount = 1.;
            m.refractive_index = 1.5;
            m.more.use_refractive_index = true;
        });
        assert!((rendered_f0(&p) - 0.04).abs() < 1e-9);
    }
}

/// A textured Specular Amount reflects the same as a typed one.
#[test]
fn a_textured_specular_amount_reflects_the_same() {
    let mut surface = ShaderTree::default().evaluate(&Context {
        item: 0,
        ancestors: &[],
        material: crate::material::DEFAULT_MATERIAL,
        part: None,
        sets: &[],
        locators: &[],
    });
    surface.shading_model = ShadingModel::PhysicallyBased;
    surface.channels[Ch::SpecularAmount as usize] = Expr::Locator(Box::new([0.; 12]));
    let p = surface.principled();
    let level = &p
        .inputs
        .iter()
        .find(|(i, _)| *i == Input::SpecularIorLevel)
        .unwrap()
        .1;
    let n = input(&p, Input::Ior).unwrap();
    let f0 = ((n - 1.) / (n + 1.)).powi(2);
    assert_eq!(
        *level,
        Expr::times(
            surface.get(Ch::SpecularAmount).clone(),
            Expr::scalar(0.5 / 0.99)
        )
    );
    assert!((f0 - 0.99).abs() < 1e-9);
}

#[test]
fn match_specular_turns_reflection_off() {
    let p = translated(|m| {
        m.reflection_amount = 1.;
        m.reflection_fresnel = 0.5;
    });
    assert_eq!(input(&p, Input::Metallic), Some(0.));
    assert_eq!(input(&p, Input::CoatWeight), Some(0.));
    let p = translated(|m| {
        m.reflection_amount = 1.;
        m.metallic = 0.3;
    });
    assert_eq!(input(&p, Input::Metallic), Some(0.3));
    // Off: the earlier mapping (provisional, ST-Q27).
    let p = translated(|m| {
        m.reflection_amount = 1.;
        m.match_specular = false;
    });
    assert_eq!(input(&p, Input::Metallic), Some(1.));
}

#[test]
fn transparency_mixes_in_a_see_through_bsdf() {
    let p = translated(|_| {});
    assert_eq!(p.see_through, None);
    let p = translated(|m| {
        m.diffuse_color = [0.8, 0.1, 0.1];
        m.transparent_amount = 0.5;
        m.transparent_color = [0.9, 0.8, 0.7];
        m.refractive_index = 1.;
    });
    assert_eq!(input(&p, Input::TransmissionWeight), None);
    let s = p.see_through.as_ref().unwrap();
    assert_eq!(s.kind, SeeThroughKind::Transparent);
    assert_eq!(s.amount, Expr::scalar(0.5));
    // Render fix F4: at Absorption Distance 0 a solid passes the square
    // root at each of its two crossings.
    assert_eq!(s.color, Expr::Const([0.9f64, 0.8, 0.7].map(f64::sqrt)));
    let p = translated(|m| {
        m.transparent_amount = 1.;
        m.refractive_index = 1.5;
        m.refraction_roughness = 0.2;
    });
    assert_eq!(input(&p, Input::TransmissionWeight), None);
    let s = p.see_through.as_ref().unwrap();
    assert_eq!(s.kind, SeeThroughKind::Glass);
    assert_eq!(s.ior, Expr::scalar(1.5));
    assert_eq!(s.roughness, Expr::scalar(0.2));
    // A Refractive Index that varies (e.g. two materials blended by an
    // image) takes the Glass.
    let mut tree = ShaderTree::default();
    base_material(&mut tree, |m| m.transparent_amount = 1.);
    let mut s = tree.evaluate(&ctx("Default"));
    s.channels[Ch::RefractiveIndex as usize] =
        Expr::ImageColor(Box::new(ImageLookup::uv(9, Filtering::Bilinear)));
    assert_eq!(
        s.principled().see_through.unwrap().kind,
        SeeThroughKind::Glass
    );
}

#[test]
fn blend_modes_fold_like_the_renderer() {
    let a = Expr::Const([0.25, 0.5, 0.75]);
    let b = Expr::Const([0.5; 3]);
    let one = Expr::scalar(1.);
    let r = |m| {
        blend(m, a.clone(), b.clone(), one.clone())
            .constant()
            .unwrap()
    };
    assert!(near(r(BlendMode::Add), [0.75, 1.0, 1.25]));
    assert!(near(r(BlendMode::Multiply), [0.125, 0.25, 0.375]));
    assert!(near(r(BlendMode::Subtract), [0., 0., 0.25]));
    assert!(near(r(BlendMode::Darken), [0.25, 0.5, 0.5]));
    assert!(near(r(BlendMode::Lighten), [0.5, 0.5, 0.75]));
    assert!(near(r(BlendMode::Screen), [0.625, 0.75, 0.875]));
    // Hard Light with a 0.5 layer leaves the base alone.
    assert!(near(r(BlendMode::HardLight), [0.25, 0.5, 0.75]));
}

fn input(p: &Principled, which: Input) -> Option<f64> {
    p.inputs
        .iter()
        .find(|(i, _)| *i == which)
        .map(|(_, e)| e.constant().expect("constant")[0])
}

fn sets_ctx<'a>(sets: &'a [&'a str]) -> Context<'a> {
    Context {
        sets,
        ..ctx("Default")
    }
}

/// A Selection Set group named `set` holding a Constant on `effect`.
fn set_group(tree: &mut ShaderTree, set: &str, effect: TextureEffect, v: [f64; 3]) -> NodeId {
    let group = tree.add(NewLayer::Group, Some(4)).unwrap();
    set_layer(tree, group, |n| {
        if let NodeKind::Group(g) = &mut n.kind {
            g.tag_type = TagType::SelectionSet;
            g.tag = TagMask::Name(set.into());
        }
    });
    constant(tree, group, effect, v, 0., layer(BlendMode::Normal, 1.));
    group
}

#[test]
fn selection_set_groups_match_polygons_in_the_set() {
    // G-01: the group applies to polygons in the set, AND the item mask.
    let mut tree = ShaderTree::default();
    let group = set_group(&mut tree, "Top", TextureEffect::DiffuseColor, [1., 0., 0.]);
    let base = MaterialChannels::default().diffuse_color;
    assert!(near(
        value(&tree.evaluate(&sets_ctx(&["Top"])), Ch::DiffuseColor),
        [1., 0., 0.]
    ));
    assert!(near(
        value(
            &tree.evaluate(&sets_ctx(&["Side", "Top"])),
            Ch::DiffuseColor
        ),
        [1., 0., 0.]
    ));
    assert!(near(
        value(&tree.evaluate(&sets_ctx(&["Side"])), Ch::DiffuseColor),
        base
    ));
    assert!(near(
        value(&tree.evaluate(&sets_ctx(&[])), Ch::DiffuseColor),
        base
    ));
    set_layer(&mut tree, group, |n| {
        if let NodeKind::Group(g) = &mut n.kind {
            g.item = ItemMask::Item(2);
        }
    });
    assert!(near(
        value(&tree.evaluate(&sets_ctx(&["Top"])), Ch::DiffuseColor),
        base
    ));
    // A material name doesn't match a set group of the same name.
    assert!(near(
        value(&tree.evaluate(&ctx("Top")), Ch::DiffuseColor),
        base
    ));
}

#[test]
fn overlapping_set_groups_both_apply_in_tree_order() {
    // Each group tests on its own: a polygon in both sets gets both,
    // the upper group last (on top).
    let mut tree = ShaderTree::default();
    set_group(&mut tree, "A", TextureEffect::DiffuseColor, [1., 0., 0.]);
    // Added second, so it lands above A.
    set_group(&mut tree, "B", TextureEffect::DiffuseColor, [0., 0., 1.]);
    let both = tree.evaluate(&sets_ctx(&["A", "B"]));
    assert!(near(value(&both, Ch::DiffuseColor), [0., 0., 1.]));
    let a = tree.evaluate(&sets_ctx(&["A"]));
    assert!(near(value(&a, Ch::DiffuseColor), [1., 0., 0.]));
    // Two groups on different channels both reach the polygon.
    let mut tree = ShaderTree::default();
    set_group(&mut tree, "A", TextureEffect::DiffuseColor, [1., 0., 0.]);
    // The helper's Constant has value 0: Roughness 0 in set B.
    set_group(&mut tree, "B", TextureEffect::Roughness, [0.; 3]);
    let both = tree.evaluate(&sets_ctx(&["A", "B"]));
    assert!(near(value(&both, Ch::DiffuseColor), [1., 0., 0.]));
    assert_eq!(value(&both, Ch::Roughness)[0], 0.);
    let b = tree.evaluate(&sets_ctx(&["B"]));
    assert_eq!(value(&b, Ch::Roughness)[0], 0.);
    assert!(near(
        value(&b, Ch::DiffuseColor),
        MaterialChannels::default().diffuse_color
    ));
}

#[test]
fn reflection_fresnel_is_a_channel_and_splits_reflection() {
    // G-02: the effect drives its own channel (default 0 %).
    assert_eq!(
        Ch::of_effect(TextureEffect::ReflectionFresnel),
        Some(Ch::ReflectionFresnel)
    );
    let mut tree = ShaderTree::default();
    assert_eq!(
        value(&tree.evaluate(&ctx("Default")), Ch::ReflectionFresnel)[0],
        0.
    );
    // The split applies with Match Specular off (provisional, ST-Q27).
    set_layer(&mut tree, 4, |n| {
        if let NodeKind::Material(m) = &mut n.kind {
            m.reflection_amount = 0.8;
            m.match_specular = false;
        }
    });
    let p = tree.evaluate(&ctx("Default")).principled();
    assert!((input(&p, Input::Metallic).unwrap() - 0.8).abs() < 1e-9);
    assert_eq!(input(&p, Input::CoatWeight), Some(0.));
    // A texture at 25 % Reflection Fresnel moves a quarter to the coat.
    constant(
        &mut tree,
        4,
        TextureEffect::ReflectionFresnel,
        [0.; 3],
        0.25,
        layer(BlendMode::Normal, 1.),
    );
    let s = tree.evaluate(&ctx("Default"));
    assert_eq!(value(&s, Ch::ReflectionFresnel)[0], 0.25);
    let p = s.principled();
    assert!((input(&p, Input::Metallic).unwrap() - 0.6).abs() < 1e-9);
    assert!((input(&p, Input::CoatWeight).unwrap() - 0.2).abs() < 1e-9);
}

#[test]
fn half_specular_is_a_plain_dielectric_and_ior_one_keeps_reflections() {
    // 50 % → F0 0.04 (IOR 1.5, level 0.5) whatever the Refractive
    // Index, so 1.0 never turns reflections off.
    let p = translated(|_| {});
    assert_eq!(input(&p, Input::Ior), Some(1.5));
    assert_eq!(input(&p, Input::SpecularIorLevel), Some(0.5));
    // Refractive Index 1.33 refracts as water in the Glass; the
    // surface still reflects 0.04.
    let p = translated(|m| {
        m.transparent_amount = 1.;
        m.refractive_index = 1.33;
    });
    assert_eq!(input(&p, Input::Ior), Some(1.5));
    assert_eq!(input(&p, Input::SpecularIorLevel), Some(0.5));
    assert_eq!(p.see_through.unwrap().ior, Expr::scalar(1.33));
}

#[test]
fn old_defaults_and_new_defaults_both_render_as_clay() {
    let clay = Principled::clay_surfaces();
    assert_eq!(clay.len(), 2);
    assert!(
        clay.contains(
            &ShaderTree::default()
                .evaluate(&ctx("Default"))
                .principled()
                .normalized()
        )
    );
    let mut old = ShaderTree::default();
    set_layer(&mut old, 4, |n| {
        n.kind = NodeKind::Material(Box::new(MaterialChannels::before_tier1()))
    });
    assert!(clay.contains(&old.evaluate(&ctx("Default")).principled().normalized()));
    // A real change is not clay.
    set_layer(&mut old, 4, |n| {
        if let NodeKind::Material(m) = &mut n.kind {
            m.roughness = 0.1;
        }
    });
    assert!(!clay.contains(&old.evaluate(&ctx("Default")).principled().normalized()));
}

/// An Image Map on `effect` with `f` applied to its settings, image 9.
fn image_tree(effect: TextureEffect, f: impl FnOnce(&mut ImageSettings)) -> ShaderTree {
    let mut tree = ShaderTree::default();
    let id = tree.add(NewLayer::ImageMap, Some(4)).unwrap();
    set_layer(&mut tree, id, |n| {
        if let NodeKind::Texture(t) = &mut n.kind {
            t.effect = effect;
            if let TextureSource::ImageMap { image, settings } = &mut t.source {
                *image = Some(9);
                f(settings);
            }
        }
    });
    tree
}
/// The channel's value where image 9 reads `rgba`.
fn image_eval(tree: &ShaderTree, ch: Ch, rgba: [f64; 4]) -> [f64; 3] {
    tree.evaluate(&ctx("Default")).get(ch).eval(&|i, _| {
        assert_eq!(i, 9);
        rgba
    })
}

#[test]
fn image_map_defaults_pass_the_image_through() {
    let tree = image_tree(TextureEffect::DiffuseColor, |_| {});
    let c = image_eval(&tree, Ch::DiffuseColor, [0.2, 0.4, 0.6, 1.]);
    assert!(near(c, [0.2, 0.4, 0.6]));
    // Alpha 0 shows the material below.
    let c = image_eval(&tree, Ch::DiffuseColor, [0.2, 0.4, 0.6, 0.]);
    assert!(near(c, MaterialChannels::default().diffuse_color));
}

#[test]
fn image_map_low_and_high_remap_scalar_effects() {
    let tree = image_tree(TextureEffect::Roughness, |s| {
        s.low_value = 0.2;
        s.high_value = 0.6;
    });
    let at = |grey: f64| image_eval(&tree, Ch::Roughness, [grey, grey, grey, 1.])[0];
    assert!((at(0.) - 0.2).abs() < 1e-9);
    assert!((at(1.) - 0.6).abs() < 1e-9);
    assert!((at(0.5) - 0.4).abs() < 1e-9);
    // Colours too (LTL-94), but not in scenes from before that was measured.
    for (measured, want) in [(true, 0.5), (false, 0.)] {
        let tree = image_tree(TextureEffect::DiffuseColor, |s| {
            s.low_value = 0.5;
            s.measured = measured;
        });
        assert!(near(
            image_eval(&tree, Ch::DiffuseColor, [0., 0., 0., 1.]),
            [want; 3]
        ));
    }
}

#[test]
fn image_map_invert_gamma_brightness_contrast_clamp() {
    let px = [0.25, 0.5, 0.8, 1.];
    let c = |f: fn(&mut ImageSettings)| {
        image_eval(
            &image_tree(TextureEffect::DiffuseColor, |s| {
                // Scenes from before the measurements (measured_tests.rs has
                // the others).
                s.measured = false;
                f(s);
            }),
            Ch::DiffuseColor,
            px,
        )
    };
    assert!(near(c(|s| s.invert_green = true), [0.25, 0.5, 0.8]));
    assert!(near(c(|s| s.invert_red = true), [0.75, 0.5, 0.8]));
    assert!(near(
        c(|s| {
            s.invert_red = true;
            s.invert_green = true;
            s.invert_blue = true
        }),
        [0.75, 0.5, 0.2]
    ));
    assert!(near(
        c(|s| s.gamma = 2.),
        [0.5, 0.5f64.sqrt(), 0.8f64.sqrt()]
    ));
    assert!(near(c(|s| s.brightness = 2.), [0.5, 1., 1.6]));
    assert!(near(c(|s| s.contrast = 2.), [0., 0.5, 1.1]));
    assert!(near(
        c(|s| {
            s.brightness = 2.;
            s.clamp = true
        }),
        [0.5, 1., 1.]
    ));
}

#[test]
fn image_map_swizzle_and_alpha_modes() {
    let px = [0.1, 0.2, 0.3, 0.5];
    let base = MaterialChannels::default().diffuse_color;
    let full = |f: fn(&mut ImageSettings)| {
        image_eval(
            &image_tree(TextureEffect::DiffuseColor, f),
            Ch::DiffuseColor,
            px,
        )
    };
    // Use: half coverage over the base.
    let half = |v: [f64; 3]| [0, 1, 2].map(|i| (base[i] + v[i]) / 2.);
    assert!(near(full(|_| {}), half([0.1, 0.2, 0.3])));
    assert!(near(full(|s| s.swizzle = Swizzle::Green), half([0.2; 3])));
    assert!(near(full(|s| s.swizzle = Swizzle::Alpha), half([0.5; 3])));
    // RGB swizzling and Ignore leave the alpha out: full coverage.
    assert!(near(full(|s| s.swizzle = Swizzle::Rgb), [0.1, 0.2, 0.3]));
    assert!(near(
        full(|s| s.alpha = ImageAlpha::Ignore),
        [0.1, 0.2, 0.3]
    ));
    // Alpha Only: the alpha is the value, fully covering.
    assert!(near(full(|s| s.alpha = ImageAlpha::AlphaOnly), [0.5; 3]));
}

#[test]
fn image_filtering_reaches_the_expression() {
    let tree = image_tree(TextureEffect::DiffuseColor, |s| {
        s.filtering = Filtering::Nearest
    });
    let seen = std::cell::Cell::new(None);
    tree.evaluate(&ctx("Default"))
        .get(Ch::DiffuseColor)
        .eval(&|_, f| {
            seen.set(Some(f));
            [0.; 4]
        });
    assert_eq!(seen.get(), Some(Filtering::Nearest));
}

#[test]
fn two_zone_bias_and_gain_curves() {
    use crate::shader_tree::TwoZone;
    let z = TwoZone::default();
    // 50 % bias and gain leave the pattern alone.
    for t in [0., 0.1, 0.5, 0.9, 1.] {
        assert!((TwoZone::bias(0.5, t) - t).abs() < 1e-12);
        assert!((TwoZone::gain(0.5, t) - t).abs() < 1e-12);
    }
    // Bias pushes toward a zone; gain sharpens around the middle.
    assert!(TwoZone::bias(0.8, 0.5) > 0.5);
    assert!((TwoZone::bias(0.8, 0.5) - 0.8).abs() < 1e-12);
    assert!(TwoZone::gain(0.8, 0.25) < 0.25 && TwoZone::gain(0.8, 0.75) > 0.75);
    assert_eq!(TwoZone::gain(0.8, 0.5), 0.5);
    // Zone 1 black / 0 at 0, zone 2 white / 1 at 1, alphas 100 %.
    assert_eq!(z.sample(0.), (0., [0.; 3], 1.));
    assert_eq!(z.sample(1.), (1., [1.; 3], 1.));
    let (v, c, a) = z.sample(0.25);
    assert!((v - 0.25).abs() < 1e-12 && near(c, [0.25; 3]) && a == 1.);
}

#[test]
fn blend_modes_match_the_measured_points() {
    // G-06: below (0.8, 0.4, 0.2), layer (0.25, 0.5, 0.75), 100 %.
    let b = Expr::Const([0.8, 0.4, 0.2]);
    let l = Expr::Const([0.25, 0.5, 0.75]);
    let r = |m, cov: f64| {
        blend(m, b.clone(), l.clone(), Expr::scalar(cov))
            .constant()
            .unwrap()
    };
    assert!(near(r(BlendMode::Normal, 1.), [0.25, 0.5, 0.75]));
    assert!(near(r(BlendMode::Add, 1.), [1.05, 0.9, 0.95]));
    assert!(near(r(BlendMode::Subtract, 1.), [0.55, 0., 0.]));
    assert!(near(r(BlendMode::Difference, 1.), [0.55, 0.1, 0.55]));
    assert!(near(r(BlendMode::Multiply, 1.), [0.2, 0.2, 0.15]));
    assert!(near(r(BlendMode::Screen, 1.), [0.85, 0.7, 0.8]));
    assert!(near(r(BlendMode::Overlay, 1.), [0.7, 0.4, 0.3]));
    assert!(near(r(BlendMode::HardLight, 1.), [0.4, 0.4, 0.6]));
    assert!(near(r(BlendMode::Darken, 1.), [0.25, 0.4, 0.2]));
    assert!(near(r(BlendMode::Lighten, 1.), [0.8, 0.5, 0.75]));
    assert!(near(r(BlendMode::ColorDodge, 1.), [1., 0.8, 0.8]));
    assert!(near(r(BlendMode::ColorBurn, 1.), [0.2, 0., 0.]));
    // Soft Light: up to 0.5, B - (1 - 2L) B (1 - B); above,
    // B + (2L - 1)(√B - B).
    let soft = r(BlendMode::SoftLight, 1.);
    let blue = 0.2 + 0.5 * (0.2f64.sqrt() - 0.2);
    assert!(near(soft, [0.72, 0.4, blue]), "{soft:?}");
    // The measured B 0.2, L 0.75 point: 0.320 (the formula gives 0.324).
    assert!((blue - 0.320).abs() < 5e-3);
    // Divide: (1 - B + 2L) / (3 (1 + B)); B 0.8, L 0.25 gives 0.130.
    let div = r(BlendMode::Divide, 1.);
    assert!((div[0] - 0.130).abs() < 1e-3, "{div:?}");
    // The other measured points (grey layers and the coloured one).
    for (l, expected) in [
        (0.25, [0.129, 0.262, 0.359]),
        (0.5, [0.219, 0.379, 0.5]),
        (1.0, [0.406, 0.617, 0.777]),
    ] {
        let got = blend(
            BlendMode::Divide,
            b.clone(),
            Expr::scalar(l),
            Expr::scalar(1.),
        )
        .constant()
        .unwrap();
        assert!(
            (0..3).all(|i| (got[i] - expected[i]).abs() < 5e-3),
            "{l}: {got:?}"
        );
    }
    let got = r(BlendMode::Divide, 1.);
    assert!(
        (0..3).all(|i| (got[i] - [0.129, 0.379, 0.637][i]).abs() < 5e-3),
        "{got:?}"
    );
    // Opacity lerps between below and the clamped result.
    assert!(near(r(BlendMode::Subtract, 0.5), [0.675, 0.2, 0.1]));
    assert!(near(r(BlendMode::ColorBurn, 0.5), [0.5, 0.2, 0.1]));
    assert!(near(r(BlendMode::ColorDodge, 0.5), [0.9, 0.6, 0.5]));
    // Through an image the same maths runs per pixel.
    let img = Expr::ImageColor(Box::new(ImageLookup::uv(1, Filtering::Bilinear)));
    let e = blend(BlendMode::Subtract, b.clone(), img, Expr::scalar(1.));
    assert!(near(e.eval(&|_, _| [0.25, 0.5, 0.75, 1.]), [0.55, 0., 0.]));
}

#[test]
fn layers_above_the_winning_shader_do_nothing() {
    // G-19: a red Constant at the very top, above the Base Shader.
    let base = MaterialChannels::default().diffuse_color;
    let mut tree = ShaderTree::default();
    let red = tree.add(NewLayer::Constant, None).unwrap();
    tree.move_to(
        &[red],
        crate::shader_tree::Drop {
            parent: None,
            index: 0,
        },
    )
    .unwrap();
    set_layer(&mut tree, red, |n| {
        if let NodeKind::Texture(t) = &mut n.kind {
            t.source = TextureSource::Constant {
                color: [1., 0., 0.],
                value: 0.,
            };
        }
    });
    assert!(near(
        value(&tree.evaluate(&ctx("Default")), Ch::DiffuseColor),
        base
    ));
    // Inside a group that sits above the Base Shader: still nothing.
    let group = tree.add(NewLayer::Group, None).unwrap();
    tree.move_to(
        &[group],
        crate::shader_tree::Drop {
            parent: None,
            index: 0,
        },
    )
    .unwrap();
    tree.move_to(
        &[red],
        crate::shader_tree::Drop {
            parent: Some(group),
            index: 0,
        },
    )
    .unwrap();
    assert!(near(
        value(&tree.evaluate(&ctx("Default")), Ch::DiffuseColor),
        base
    ));
    // Moved below the Base Shader it takes effect.
    let below = tree.children(None).position(|n| n.id == 3).unwrap() + 1;
    tree.move_to(
        &[group],
        crate::shader_tree::Drop {
            parent: None,
            index: below,
        },
    )
    .unwrap();
    assert!(near(
        value(&tree.evaluate(&ctx("Default")), Ch::DiffuseColor),
        [1., 0., 0.]
    ));
    // A shader at the top that wins for item 1 moves the line up: the
    // group, put just below that shader (above the Base Shader), counts
    // for item 1; for item 2 the Base Shader wins and it doesn't.
    let top = tree.add(NewLayer::Group, None).unwrap();
    tree.move_to(
        &[top],
        crate::shader_tree::Drop {
            parent: None,
            index: 0,
        },
    )
    .unwrap();
    set_layer(&mut tree, top, |n| {
        if let NodeKind::Group(g) = &mut n.kind {
            g.item = ItemMask::Item(1);
        }
    });
    tree.add(NewLayer::Shader, Some(top)).unwrap();
    tree.move_to(
        &[group],
        crate::shader_tree::Drop {
            parent: None,
            index: 1,
        },
    )
    .unwrap();
    // Order: [top group {shader}], [group {red}], outputs, Base Shader…
    assert!(near(
        value(&tree.evaluate(&ctx("Default")), Ch::DiffuseColor),
        [1., 0., 0.]
    ));
    let other = Context {
        item: 2,
        ..ctx("Default")
    };
    assert!(near(value(&tree.evaluate(&other), Ch::DiffuseColor), base));
}

// G-07: bump, normal maps and displacement.

fn base_material(tree: &mut ShaderTree, f: impl FnOnce(&mut MaterialChannels)) {
    set_layer(tree, 4, |n| {
        if let NodeKind::Material(m) = &mut n.kind {
            f(m);
        }
    });
}
fn image_layer(
    tree: &mut ShaderTree,
    effect: TextureEffect,
    f: impl FnOnce(&mut ImageSettings, &mut Layer),
) -> NodeId {
    let id = tree.add(NewLayer::ImageMap, Some(4)).unwrap();
    set_layer(tree, id, |n| {
        if let NodeKind::Texture(t) = &mut n.kind
            && let TextureSource::ImageMap { image, settings } = &mut t.source
        {
            t.effect = effect;
            *image = Some(9);
            f(settings, &mut n.layer);
        }
    });
    id
}
/// A surface value where every image reads grey `v`.
fn at(e: &Expr, v: f64) -> f64 {
    e.eval(&|_, _| [v, v, v, 1.])[0]
}
/// The bump height's change from a black to a white image: the tilt.
fn tilt(p: &Principled) -> f64 {
    let b = p.bump.as_ref().expect("bump");
    at(b, 1.) - at(b, 0.)
}
fn surface(tree: &ShaderTree) -> Principled {
    tree.evaluate(&ctx("Default")).principled()
}

#[test]
fn bump_layers_fold_into_one_height() {
    let e = TextureEffect::Bump;
    let mut tree = ShaderTree::default();
    constant(&mut tree, 4, e, [0.; 3], 0.3, layer(BlendMode::Normal, 1.));
    let top = constant(&mut tree, 4, e, [0.; 3], 0.2, layer(BlendMode::Add, 1.));
    // Add sums.
    assert!((value(&tree.evaluate(&ctx("Default")), Ch::Bump)[0] - 0.5).abs() < 1e-9);
    // Normal on top replaces; opacity scales toward the layer below.
    set_layer(&mut tree, top, |n| n.layer = layer(BlendMode::Normal, 0.5));
    assert!((value(&tree.evaluate(&ctx("Default")), Ch::Bump)[0] - 0.25).abs() < 1e-9);
    set_layer(&mut tree, top, |n| n.layer = layer(BlendMode::Normal, 1.));
    assert!((value(&tree.evaluate(&ctx("Default")), Ch::Bump)[0] - 0.2).abs() < 1e-9);
    // A Material layer above has no height of its own: the bump stays.
    tree.add(NewLayer::Material, Some(top)).unwrap();
    assert!((value(&tree.evaluate(&ctx("Default")), Ch::Bump)[0] - 0.2).abs() < 1e-9);
}

#[test]
fn bump_tilt_scales_with_amplitude_high_value_and_opacity() {
    let mut tree = ShaderTree::default();
    let img = image_layer(&mut tree, TextureEffect::Bump, |_, _| {});
    let base = tilt(&surface(&tree));
    // The Base Material's 5 mm amplitude is the tilt from black to white.
    assert!((base - 0.005).abs() < 1e-12, "{base}");
    base_material(&mut tree, |m| m.bump_amplitude = 0.01);
    assert!((tilt(&surface(&tree)) - 2. * base).abs() < 1e-12);
    base_material(&mut tree, |m| m.bump_amplitude = 0.005);
    set_layer(&mut tree, img, |n| {
        if let NodeKind::Texture(t) = &mut n.kind
            && let TextureSource::ImageMap { settings, .. } = &mut t.source
        {
            settings.high_value = 2.;
        }
    });
    assert!((tilt(&surface(&tree)) - 2. * base).abs() < 1e-12);
    // Opacity scales the tilt; Invert flips it.
    set_layer(&mut tree, img, |n| {
        n.layer.opacity = 0.5;
        n.layer.invert = true;
    });
    assert!((tilt(&surface(&tree)) + base).abs() < 1e-12);
    // Amplitude 0: no bump at all.
    base_material(&mut tree, |m| m.bump_amplitude = 0.);
    assert_eq!(surface(&tree).bump, None);
}

#[test]
fn flat_constant_bump_on_top_cancels_the_bump_below() {
    let mut tree = ShaderTree::default();
    image_layer(&mut tree, TextureEffect::Bump, |_, _| {});
    assert!(surface(&tree).bump.is_some());
    constant(
        &mut tree,
        4,
        TextureEffect::Bump,
        [0.; 3],
        0.4,
        layer(BlendMode::Normal, 1.),
    );
    assert_eq!(surface(&tree).bump, None);
}

#[test]
fn displacement_clamps_the_folded_value() {
    let e = TextureEffect::Displacement;
    let moved = |v: f64| {
        let mut tree = ShaderTree::default();
        constant(&mut tree, 4, e, [0.; 3], v, layer(BlendMode::Normal, 1.));
        surface(&tree)
            .displacement
            .map(|d| d.constant().unwrap()[0])
    };
    // Base Material: 20 mm.
    for (v, expected) in [
        (1., 0.02),
        (0.5, 0.01),
        (-1., -0.02),
        (2., 0.02),
        (-2., -0.02),
    ] {
        let got = moved(v).unwrap();
        assert!((got - expected).abs() < 1e-12, "{v}: {got}");
    }
    assert_eq!(moved(0.), None);
    // 0.7 Add over 0.7 is 1.4, clipped to 1 (not each layer clipped).
    let mut tree = ShaderTree::default();
    constant(&mut tree, 4, e, [0.; 3], 0.7, layer(BlendMode::Normal, 1.));
    let top = constant(&mut tree, 4, e, [0.; 3], 0.7, layer(BlendMode::Add, 1.));
    let d = surface(&tree).displacement.unwrap().constant().unwrap()[0];
    assert!((d - 0.02).abs() < 1e-12, "{d}");
    // Opacity lerps toward the value below.
    set_layer(&mut tree, top, |n| n.layer = layer(BlendMode::Normal, 0.5));
    let d = surface(&tree).displacement.unwrap().constant().unwrap()[0];
    assert!((d - 0.014).abs() < 1e-12, "{d}");
    // Distance 0 or no displacement layer: the mesh stays as it is.
    base_material(&mut tree, |m| m.displacement_distance = 0.);
    assert_eq!(surface(&tree).displacement, None);
    assert_eq!(surface(&ShaderTree::default()).displacement, None);
}

#[test]
fn image_displacement_uses_brightness_remapped_by_low_and_high() {
    let mut tree = ShaderTree::default();
    image_layer(&mut tree, TextureEffect::Displacement, |s, _| {
        s.low_value = -1.;
        s.high_value = 3.;
    });
    let d = surface(&tree).displacement.unwrap();
    // Black → -1 (full distance in); grey 0.25 → 0; white → 3, clipped to 1.
    assert!((at(&d, 0.) + 0.02).abs() < 1e-12);
    assert!(at(&d, 0.25).abs() < 1e-12);
    assert!((at(&d, 1.) - 0.02).abs() < 1e-12);
}

#[test]
fn normal_maps_need_uvs_and_combine_with_bump_in_any_order() {
    let mut tree = ShaderTree::default();
    let normal = constant(
        &mut tree,
        4,
        TextureEffect::Normal,
        [0.6, 0.5, 0.9],
        0.,
        layer(BlendMode::Normal, 1.),
    );
    let p = surface(&tree);
    assert_eq!(p.normal_map, Some(Expr::Const([0.6, 0.5, 0.9])));
    assert_eq!(p.bump, None);
    // Without UVs a normal map alone does nothing: the clay again.
    let bare = p.clone().without_uvs().normalized();
    assert!(Principled::clay_surfaces().contains(&bare));
    // With a bump layer on top or below, both apply and the surface is
    // the same either way.
    let bump = image_layer(&mut tree, TextureEffect::Bump, |_, _| {});
    let over = surface(&tree);
    assert!(over.bump.is_some() && over.normal_map.is_some());
    let parent = tree.get(bump).unwrap().parent;
    let order =
        |tree: &ShaderTree| -> Vec<NodeId> { tree.children(parent).map(|n| n.id).collect() };
    let pos = |tree: &ShaderTree, id| order(tree).iter().position(|&n| n == id).unwrap();
    assert!(pos(&tree, bump) < pos(&tree, normal), "bump starts on top");
    let index = pos(&tree, bump);
    tree.move_to(&[normal], crate::shader_tree::Drop { parent, index })
        .unwrap();
    assert!(pos(&tree, normal) < pos(&tree, bump), "{:?}", order(&tree));
    assert_eq!(surface(&tree), over);
    // Without UVs the bump still applies.
    assert!(over.without_uvs().bump.is_some());
}

#[test]
fn default_tree_has_no_relief() {
    let p = surface(&ShaderTree::default());
    assert_eq!((p.bump, p.normal_map, p.displacement), (None, None, None));
}
