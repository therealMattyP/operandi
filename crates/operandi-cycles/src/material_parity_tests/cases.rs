//! The test materials: every Shader Tree layer type, and every setting,
//! pattern, blend mode, projection and effect of them, from the tree's own
//! lists. A new pattern or setting is tested the day it is added.
//!
//! Case names read "subject, situation: setting". The situation is there
//! because many settings only count in some: a pattern's colours when it
//! drives a colour, its values when it drives a number.
//!
//! A new layer type stops this file compiling (`tested_by`): add
//! cases for it.
use super::*;
use glam::DVec2;
use operandi_core::backdrop::ImageColorspace;
use operandi_core::curves::CurveKind;
use operandi_core::gradient::{Curve, Gradient, GradientInput, Key, KeyShape};
use operandi_core::mesh::Mesh;
use operandi_core::procedural::{Pattern, ProceduralKind};
use operandi_core::process_occlusion::OcclusionType;
use operandi_core::shader_tree::{
    AlphaType, BlendMode, Channel, Filtering, FogType, ImageAlpha, ImageSettings, MaterialChannels,
    NewLayer, Node, NodeId, NodeKind, Projection, ShaderEffect, ShaderTreeEdit, ShadingModel,
    Swizzle, TextureEffect, TextureSource,
};
use operandi_core::texture_locator::{FalloffType, FrontCulling, TextureLocator, Tiling};
use operandi_core::vertex_map_texture::{VariationSource, VertexMapKind, VertexMapRef};
use operandi_core::{Command, Editor, Mode, command_line, curve_edit, materialx};
use std::path::PathBuf;

/// The default tree's Base Shader and Base Material rows.
const BASE_SHADER: &str = "Base Shader";
const BASE_MATERIAL: &str = "Base Material";

/// What a texture layer drives: some of its settings count only for one.
const COLOUR_AND_NUMBER: [(&str, TextureEffect); 2] = [
    ("as a colour", TextureEffect::DiffuseColor),
    ("as a number", TextureEffect::Roughness),
];

/// Called with a case's name and its two versions.
type Check<'a> = dyn FnMut(&str, Editor, Editor) + 'a;

pub(super) fn each(check: &mut Check) {
    let pictures = Pictures::new();
    material_settings(&pictures, check);
    shader_settings(check);
    picture_effects(&pictures, check);
    picture_settings(&pictures, check);
    placement(&pictures, check);
    layering(&pictures, check);
    patterns(check);
    gradients(&pictures, check);
    mesh_maps(check);
    adjustments(&pictures, check);
    node_materials(check);
    stitch_holes(check);
}

/// Two different small pictures with an alpha channel, as real files (the
/// moved points of a displaced surface need to read them).
struct Pictures {
    folder: PathBuf,
}
impl Pictures {
    fn new() -> Self {
        let folder =
            std::env::temp_dir().join(format!("oc-material-parity-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let out = Self { folder };
        for (path, step) in [(out.path(false), 60u32), (out.path(true), 35)] {
            image::RgbaImage::from_fn(4, 4, |x, y| {
                let v = |k: u32| ((x * step + y * 17 + k * 40) % 256) as u8;
                image::Rgba([v(0), v(1), v(2), 255 - v(3) / 2])
            })
            .save(path)
            .unwrap();
        }
        out
    }
    fn path(&self, other: bool) -> PathBuf {
        self.folder.join(if other { "b.png" } else { "a.png" })
    }
}
impl Drop for Pictures {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

// ---------------------------------------------------------- building scenes

/// A cube with UVs, a weight map and a colour map.
fn cube() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    // Each side has its own third by third of the UV square: a bake needs
    // UVs that don't overlap.
    for (k, f) in mesh.faces.iter_mut().enumerate() {
        let corner = DVec2::new((k % 3) as f64, (k / 3) as f64);
        let corners = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
        f.uv = Some(
            corners
                .map(|c| (corner + DVec2::from_array(c)) / 3.)
                .to_vec(),
        );
    }
    for p in 0..mesh.vertices.len() as u32 {
        let v = f64::from(p) / 8.;
        let maps = &mut mesh.attributes;
        for (map, w) in [("Paint", v), ("Other", 1. - v)] {
            let weights = maps.point_weights.entry(map.into()).or_default();
            weights.insert(p, w);
        }
    }
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e
}

/// [`cube`] with another item close to one side, for occlusion to find.
fn cube_by_a_box() -> Editor {
    let mut e = cube();
    e.dispatch(Command::NewMesh).unwrap();
    let near = Mesh::box_mesh(DVec3::new(0.7, 0., 0.), DVec3::splat(0.3), 0).unwrap();
    e.scene.active_mut().unwrap().mesh = near.into();
    e
}

fn row(e: &Editor, name: &str) -> NodeId {
    let nodes = &e.scene.shader_tree.nodes;
    nodes.iter().find(|n| n.name == name).unwrap().id
}

fn edit(e: &mut Editor, id: NodeId, f: impl FnOnce(&mut Node)) {
    let mut node = e.scene.shader_tree.get(id).unwrap().clone();
    f(&mut node);
    e.scene.shader_tree.replace(node).unwrap();
}

/// Moves layer `id` into group `parent`.
fn put_in(e: &mut Editor, id: NodeId, parent: NodeId) {
    let tree = &mut e.scene.shader_tree;
    let node = tree.nodes.iter_mut().find(|n| n.id == id).unwrap();
    node.parent = Some(parent);
    tree.validate().unwrap();
}

fn base_material(e: &mut Editor, f: impl FnOnce(&mut MaterialChannels)) {
    let id = row(e, BASE_MATERIAL);
    edit(e, id, |n| {
        let NodeKind::Material(m) = &mut n.kind else {
            panic!("the Base Material")
        };
        f(m);
    });
}

/// Adds a layer above `below`, the way Add Layer does.
fn add_over(e: &mut Editor, below: NodeId, layer: NewLayer, f: impl FnOnce(&mut Node)) -> NodeId {
    let id = e.scene.shader_tree.next_id;
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
        layer,
        selected: Some(below),
    }))
    .unwrap();
    edit(e, id, f);
    id
}

fn add(e: &mut Editor, layer: NewLayer, f: impl FnOnce(&mut Node)) -> NodeId {
    let below = row(e, BASE_MATERIAL);
    add_over(e, below, layer, f)
}

fn source(n: &mut Node) -> &mut TextureSource {
    let NodeKind::Texture(t) = &mut n.kind else {
        panic!("a texture layer")
    };
    &mut t.source
}

fn set_effect(n: &mut Node, effect: TextureEffect) {
    let NodeKind::Texture(t) = &mut n.kind else {
        panic!("a texture layer")
    };
    t.effect = effect;
}

fn show(e: &mut Editor, layer: NodeId, picture: PathBuf) {
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::SetImage {
        node: layer,
        image: Some((picture.to_string_lossy().into_owned(), 4, 4)),
    }))
    .unwrap();
}

/// An Image Map on `effect`, above `below`.
fn picture_over(
    e: &mut Editor,
    below: NodeId,
    picture: PathBuf,
    effect: TextureEffect,
    f: impl FnOnce(&mut Node),
) -> NodeId {
    let id = add_over(e, below, NewLayer::ImageMap, |_| {});
    show(e, id, picture);
    edit(e, id, |n| {
        set_effect(n, effect);
        f(n);
    });
    id
}

fn picture(
    e: &mut Editor,
    path: PathBuf,
    effect: TextureEffect,
    f: impl FnOnce(&mut Node),
) -> NodeId {
    let below = row(e, BASE_MATERIAL);
    picture_over(e, below, path, effect, f)
}

fn image_settings(n: &mut Node) -> &mut ImageSettings {
    match source(n) {
        TextureSource::ImageMap { settings, .. } => settings,
        _ => panic!("an image map"),
    }
}

/// Changes where texture layer `layer` lands: its locator and that item's
/// size.
fn place(e: &mut Editor, layer: NodeId, size: f64, f: impl FnOnce(&mut TextureLocator)) {
    let NodeKind::Texture(t) = &e.scene.shader_tree.get(layer).unwrap().kind else {
        panic!("a texture layer")
    };
    let locator = t.locator.expect("Add Layer makes one");
    let item = e.scene.item_mut(locator).unwrap();
    item.transform.scale = DVec3::splat(size);
    let Some(operandi_core::texture_locator::TextureItem::Locator(l)) = &mut item.texture else {
        panic!("a locator item")
    };
    f(l);
}

/// Moves a setting to another value it allows.
fn nudge(c: &mut Channel) {
    let within = |v: f64, lo: f64, hi: f64| {
        let step = ((hi - lo) / 3.).min(0.5);
        if v + step <= hi { v + step } else { v - step }
    };
    match c {
        Channel::Percent(v) => **v = within(**v, 0., 1.),
        Channel::PercentIn(v, lo, hi) | Channel::Number(v, lo, hi) => **v = within(**v, *lo, *hi),
        Channel::Color(c) => **c = c.map(|v| if v > 0.5 { v - 0.3 } else { v + 0.3 }),
        Channel::Distance(v) => **v = **v * 1.5 + 0.01,
        Channel::Angle(v) => **v = within(**v, 0., 180.),
        Channel::Bool(v) => **v = !**v,
    }
}

/// A case per setting of the layer `make` builds: as built, and with that
/// one setting moved.
fn every_setting(prefix: &str, make: &dyn Fn() -> (Editor, NodeId), check: &mut Check) {
    let (e, id) = make();
    let mut node = e.scene.shader_tree.get(id).unwrap().clone();
    let labels: Vec<&str> = node.channels().iter().map(|(l, _)| *l).collect();
    for (k, label) in labels.into_iter().enumerate() {
        let (before, _) = make();
        let (mut after, id) = make();
        edit(&mut after, id, |n| nudge(&mut n.channels()[k].1));
        check(&format!("{prefix}: {label}"), before, after);
    }
}

/// A case whose versions `make` builds from false and true.
fn pair(name: &str, check: &mut Check, make: impl Fn(bool) -> Editor) {
    check(name, make(false), make(true));
}

// ------------------------------------------------------ material and shader

/// A see-through surface with an inside that absorbs and scatters.
fn glass(m: &mut MaterialChannels) {
    m.transparent_amount = 0.6;
    m.absorption_distance = 0.1;
    m.openpbr.transmission_scatter = [0.2, 0.3, 0.4];
    m.more.dispersion = 0.3;
    m.more.use_refractive_index = true;
}

/// An opaque surface with a bit of everything, so that every amount and
/// colour shows.
fn mixed(m: &mut MaterialChannels) {
    m.diffuse_color = [0.6, 0.3, 0.2];
    m.metallic = 0.2;
    m.anisotropy = 0.3;
    m.sheen = 0.3;
    m.clearcoat_amount = 0.4;
    m.subsurface_amount = 0.3;
    m.luminous_intensity = 1.;
    m.openpbr.thin_film_weight = 1.;
}

/// Every setting of the Material, on different kinds of surface: a setting
/// often counts only on some.
fn material_settings(p: &Pictures, check: &mut Check) {
    let with = |f: &dyn Fn(&mut MaterialChannels)| {
        let mut e = cube();
        base_material(&mut e, f);
        let id = row(&e, BASE_MATERIAL);
        (e, id)
    };
    every_setting("Material", &|| with(&mixed), check);
    every_setting("Material, glass", &|| with(&glass), check);
    let clear = |m: &mut MaterialChannels| {
        m.transparent_amount = 0.6;
        m.absorption_distance = 0.;
    };
    every_setting("Material, clear glass", &|| with(&clear), check);
    let physical = |m: &mut MaterialChannels| {
        mixed(m);
        m.shading_model = ShadingModel::PhysicallyBased;
        m.match_specular = false;
        m.reflection_amount = 0.4;
        m.reflection_fresnel = 0.3;
    };
    every_setting("Material, physically based", &|| with(&physical), check);
    for model in ShadingModel::ALL {
        if *model != ShadingModel::Principled {
            check(
                &format!("Shading Model {}", model.label()),
                with(&mixed).0,
                with(&|m| {
                    mixed(m);
                    m.shading_model = *model;
                })
                .0,
            );
        }
    }
    for (name, effect, setting) in [
        (
            "Material, relief: Bump Amplitude",
            TextureEffect::Bump,
            "Bump Amplitude",
        ),
        (
            "Material, relief: Clearcoat Bump",
            TextureEffect::Bump,
            "Clearcoat Bump",
        ),
        (
            "Material, relief: Displacement Distance",
            TextureEffect::Displacement,
            "Displacement Distance",
        ),
    ] {
        pair(name, check, |other| {
            let mut e = relief(mixed);
            picture(&mut e, p.path(false), effect, |_| {});
            if other {
                let id = row(&e, BASE_MATERIAL);
                edit(&mut e, id, |n| {
                    let mut all = n.channels();
                    let (_, c) = all.iter_mut().find(|(l, _)| *l == setting).unwrap();
                    nudge(c);
                });
            }
            e
        });
    }
}

/// The cube with a bump and displacement strength set.
fn relief(f: impl FnOnce(&mut MaterialChannels)) -> Editor {
    let mut e = cube();
    base_material(&mut e, |m| {
        f(m);
        m.bump_amplitude = 0.01;
        m.displacement_distance = 0.01;
    });
    e
}

fn shader_settings(check: &mut Check) {
    let foggy = |fog: FogType| {
        let mut e = cube();
        base_material(&mut e, |m| m.diffuse_color = [0.6, 0.3, 0.2]);
        let id = row(&e, BASE_SHADER);
        edit(&mut e, id, |n| {
            let NodeKind::Shader(s) = &mut n.kind else {
                panic!("the Base Shader")
            };
            s.more.fog_type = fog;
        });
        (e, id)
    };
    every_setting("Shader", &|| foggy(FogType::Underwater), check);
    for fog in FogType::ALL.iter().filter(|f| **f != FogType::None) {
        check(
            &format!("Shader: {} fog", fog.label()),
            foggy(FogType::None).0,
            foggy(*fog).0,
        );
    }
    for effect in ShaderEffect::ALL {
        if *effect != ShaderEffect::FullShading {
            pair(&format!("Shader: {}", effect.label()), check, |other| {
                let (mut e, id) = foggy(FogType::None);
                base_material(&mut e, mixed);
                edit(&mut e, id, |n| {
                    if let (true, NodeKind::Shader(s)) = (other, &mut n.kind) {
                        s.effect = *effect;
                    }
                });
                e
            });
        }
    }
    for alpha in AlphaType::ALL.iter().filter(|a| **a != AlphaType::Opacity) {
        pair(
            &format!("Shader: Alpha Type {}", alpha.label()),
            check,
            |other| {
                let (mut e, id) = foggy(FogType::None);
                edit(&mut e, id, |n| {
                    if let (true, NodeKind::Shader(s)) = (other, &mut n.kind) {
                        s.alpha_type = *alpha;
                        s.alpha_value = 0.4;
                    }
                });
                e
            },
        );
    }
}

// ----------------------------------------------------------------- pictures

/// A picture on every effect: which picture it is must get through, whole
/// and at half opacity.
fn picture_effects(p: &Pictures, check: &mut Check) {
    for effect in TextureEffect::ALL {
        for (opacity, how) in [(1., ""), (0.5, ", at 50%")] {
            let name = format!("Picture on {}{how}", effect.label());
            pair(&name, check, |other| {
                let mut e = relief(|m| {
                    mixed(m);
                    m.shading_model = ShadingModel::PhysicallyBased;
                    m.match_specular = false;
                    m.reflection_amount = 0.4;
                    m.reflection_fresnel = 0.3;
                    m.transparent_amount = 0.3;
                    m.absorption_distance = 0.;
                });
                picture(&mut e, p.path(other), *effect, |n| {
                    n.layer.opacity = opacity
                });
                e
            });
        }
    }
    // Refractive Index 1 lets light straight through: a cut-out.
    pair("Cut-out picture", check, |other| {
        let mut e = cube();
        base_material(&mut e, |m| m.refractive_index = 1.);
        let effect = TextureEffect::TransparentAmount;
        picture(&mut e, p.path(other), effect, |_| {});
        e
    });
}

fn picture_settings(p: &Pictures, check: &mut Check) {
    let shown = |effect: TextureEffect, f: &dyn Fn(&mut ImageSettings)| {
        let mut e = cube();
        let id = picture(&mut e, p.path(false), effect, |n| f(image_settings(n)));
        (e, id)
    };
    for (how, effect) in COLOUR_AND_NUMBER {
        let name = format!("Picture, {how}");
        every_setting(&name, &|| shown(effect, &|_| {}), check);
        let before = || shown(effect, &|_| {}).0;
        for v in Swizzle::ALL.iter().filter(|v| **v != Swizzle::Rgba) {
            check(
                &format!("{name}: Swizzling {}", v.label()),
                before(),
                shown(effect, &|s| s.swizzle = *v).0,
            );
        }
        for v in ImageAlpha::ALL.iter().filter(|v| **v != ImageAlpha::Use) {
            check(
                &format!("{name}: Alpha {}", v.label()),
                before(),
                shown(effect, &|s| s.alpha = *v).0,
            );
        }
        for v in Filtering::ALL.iter().filter(|v| **v != Filtering::Bilinear) {
            check(
                &format!("{name}: Filtering {}", v.label()),
                before(),
                shown(effect, &|s| s.filtering = *v).0,
            );
        }
        for space in [
            ImageColorspace::Srgb,
            ImageColorspace::Linear,
            ImageColorspace::Raw,
        ] {
            let mut after = before();
            for i in &mut after.scene.images {
                i.colorspace = space;
            }
            check(&format!("{name}: Colorspace {space:?}"), before(), after);
        }
    }
}

/// Every projection, tiling, culling and falloff, by the picture's place.
fn placement(p: &Pictures, check: &mut Check) {
    let placed = |size: f64, f: &dyn Fn(&mut TextureLocator)| {
        let mut e = cube();
        let id = picture(&mut e, p.path(false), TextureEffect::DiffuseColor, |_| {});
        place(&mut e, id, size, f);
        e
    };
    for projection in Projection::ALL {
        check(
            &format!("Projection {}: Size", projection.label()),
            placed(1., &|l| l.projection = *projection),
            placed(1.7, &|l| {
                l.projection = *projection;
                l.repeat = [2., 3.];
            }),
        );
    }
    let uv = |l: &mut TextureLocator| l.projection = Projection::UvMap;
    check(
        "Projection UV Map: UV Rotation",
        placed(1., &uv),
        placed(1., &|l| {
            uv(l);
            l.uv_rotation = 30.;
        }),
    );
    for tiling in Tiling::ALL.iter().filter(|t| **t != Tiling::Repeat) {
        check(
            &format!("Tiling {}", tiling.label()),
            placed(1., &|l| {
                uv(l);
                l.repeat = [2., 2.];
                l.tiling = [Tiling::Repeat; 2];
            }),
            placed(1., &|l| {
                uv(l);
                l.repeat = [2., 2.];
                l.tiling = [*tiling; 2];
            }),
        );
    }
    let planar = |l: &mut TextureLocator| l.projection = Projection::Planar;
    for cull in FrontCulling::ALL {
        if *cull != FrontCulling::ProjectThrough {
            check(
                &format!("Front Culling {}", cull.label()),
                placed(1., &planar),
                placed(1., &|l| {
                    planar(l);
                    l.front_culling = *cull;
                }),
            );
        }
    }
    for falloff in FalloffType::ALL {
        check(
            &format!("Falloff {}", falloff.label()),
            placed(1., &planar),
            placed(1., &|l| {
                planar(l);
                l.falloff_type = *falloff;
                l.falloff = [0.5; 3];
            }),
        );
    }
}

// ----------------------------------------------------------------- layering

/// Blend modes, opacity, groups and masks: the top picture must get through
/// the blend, and so must the one under it.
fn layering(p: &Pictures, check: &mut Check) {
    for mode in BlendMode::ALL {
        for (which, name) in [(0, "top"), (1, "bottom")] {
            pair(
                &format!("Blend {}: {name} picture", mode.label()),
                check,
                |other| {
                    let mut e = cube();
                    let effect = TextureEffect::DiffuseColor;
                    let below = picture(&mut e, p.path(other && which == 1), effect, |n| {
                        image_settings(n).gamma = 1.3;
                    });
                    picture_over(&mut e, below, p.path(other && which == 0), effect, |n| {
                        n.layer.blend = *mode;
                        n.layer.opacity = 0.5;
                    });
                    e
                },
            );
        }
    }
    pair("Layer opacity", check, |other| {
        let mut e = cube();
        picture(&mut e, p.path(false), TextureEffect::DiffuseColor, |n| {
            n.layer.opacity = if other { 0.7 } else { 0.4 };
        });
        e
    });
    pair("Layer invert", check, |other| {
        let mut e = cube();
        picture(&mut e, p.path(false), TextureEffect::DiffuseColor, |n| {
            n.layer.invert = other;
        });
        e
    });
    pair("Constant layer", check, |other| {
        let mut e = cube();
        add(&mut e, NewLayer::Constant, |n| {
            if let TextureSource::Constant { color, .. } = source(n) {
                *color = if other {
                    [0.1, 0.2, 0.7]
                } else {
                    [0.9, 0.2, 0.1]
                };
            }
        });
        e
    });
    // A second Material half over the first, in a group.
    pair("Material Group, at 50%", check, |other| {
        let mut e = cube();
        let group = add(&mut e, NewLayer::Group, |n| n.layer.opacity = 0.5);
        let id = add_over(&mut e, group, NewLayer::Material, |n| {
            if let NodeKind::Material(m) = &mut n.kind {
                m.diffuse_color = if other {
                    [0.1, 0.2, 0.7]
                } else {
                    [0.9, 0.2, 0.1]
                };
            }
        });
        put_in(&mut e, id, group);
        e
    });
    pair("Group Mask picture", check, |other| {
        let mut e = cube();
        let group = add(&mut e, NewLayer::Group, |_| {});
        let id = add_over(&mut e, group, NewLayer::Material, |n| {
            if let NodeKind::Material(m) = &mut n.kind {
                m.diffuse_color = [0.1, 0.2, 0.7];
            }
        });
        put_in(&mut e, id, group);
        let mask = picture_over(&mut e, id, p.path(other), TextureEffect::GroupMask, |_| {});
        put_in(&mut e, mask, group);
        e
    });
    pair("Layer Mask picture", check, |other| {
        let mut e = cube();
        // It masks the layer directly above it.
        let mask = picture(&mut e, p.path(other), TextureEffect::LayerMask, |_| {});
        add_over(&mut e, mask, NewLayer::Constant, |_| {});
        e
    });
}

// ----------------------------------------------------- patterns and curves

/// Every pattern, by its size and by each of its own settings.
fn patterns(check: &mut Check) {
    for kind in ProceduralKind::ALL {
        for (how, effect) in COLOUR_AND_NUMBER {
            let make = |size: f64| {
                let mut e = cube();
                let id = add(&mut e, NewLayer::Procedural(*kind), |n| {
                    set_effect(n, effect);
                    use_every_setting(n);
                });
                place(&mut e, id, size, |_| {});
                (e, id)
            };
            let name = format!("{}, {how}", kind.label());
            check(&format!("{name}: Size"), make(0.3).0, make(0.5).0);
            every_setting(&name, &|| make(0.3), check);
        }
    }
}

/// Gives a pattern several octaves and flow: what sets the step between
/// octaves, and the flow's phase, does nothing without them.
fn use_every_setting(n: &mut Node) {
    let TextureSource::Procedural(p) = source(n) else {
        panic!("a pattern")
    };
    match &mut p.pattern {
        Pattern::Noise(n) => n.flow = true,
        Pattern::Cellular { frequencies, .. } | Pattern::Poisson { frequencies, .. } => {
            *frequencies = 3;
        }
        _ => {}
    }
}

/// From dark to one of two colours.
fn curve(other: bool) -> Curve<[f64; 4]> {
    let key = |at, out| Key {
        at,
        out,
        shape: KeyShape::Linear,
    };
    let to = if other {
        [0.2, 0.9, 0.4, 1.]
    } else {
        [0.9, 0.2, 0.4, 1.]
    };
    Curve {
        keys: vec![key(0., [0.1, 0.1, 0.1, 1.]), key(1., to)],
    }
}

/// A gradient over every input, by its colours.
fn gradients(p: &Pictures, check: &mut Check) {
    use GradientInput as G;
    use TextureEffect as T;
    for input in GradientInput::ALL {
        pair(&format!("Gradient by {}", input.label()), check, |other| {
            let mut e = relief(|_| {});
            // What an input that reads another layer reads.
            let feed = match input {
                G::DriverA => Some(T::DriverA),
                G::DriverB => Some(T::DriverB),
                G::DriverC => Some(T::DriverC),
                G::DriverD => Some(T::DriverD),
                G::Stencil => Some(T::Stencil),
                G::Dissolve => Some(T::Dissolve),
                G::BumpHeight => Some(T::Bump),
                G::DisplacementHeight => Some(T::Displacement),
                G::TextureValue => Some(T::DiffuseColor),
                G::DiffuseAmount => Some(T::DiffuseAmount),
                G::DiffuseRoughness => Some(T::DiffuseRoughness),
                G::SpecularAmount => Some(T::SpecularAmount),
                G::SpecularFresnel => Some(T::SpecularFresnel),
                G::ReflectionAmount => Some(T::ReflectionAmount),
                G::ReflectionFresnel => Some(T::ReflectionFresnel),
                G::Roughness => Some(T::Roughness),
                G::ClearcoatAmount => Some(T::ClearcoatAmount),
                G::TransparentAmount => Some(T::TransparentAmount),
                G::RefractionRoughness => Some(T::RefractionRoughness),
                G::SubsurfaceAmount => Some(T::SubsurfaceAmount),
                G::LuminousAmount => Some(T::LuminousAmount),
                _ => None,
            };
            let mut below = row(&e, BASE_MATERIAL);
            if let Some(effect) = feed {
                below = picture_over(&mut e, below, p.path(false), effect, |_| {});
            }
            add_over(&mut e, below, NewLayer::Gradient, |n| {
                let TextureSource::Gradient(g) = source(n) else {
                    panic!("a gradient")
                };
                **g = Gradient {
                    input: *input,
                    color: curve(other),
                    ..Default::default()
                };
            });
            e
        });
    }
}

// ------------------------------------------------- mesh maps, adjustments

fn mesh_maps(check: &mut Check) {
    for (name, kind) in [
        ("Weight map", VertexMapKind::Weight),
        ("Colour map", VertexMapKind::Color),
    ] {
        pair(name, check, |other| {
            let mut e = cube();
            add(&mut e, NewLayer::VertexMap, |n| {
                if let TextureSource::VertexMap { map, .. } = source(n) {
                    *map = Some(VertexMapRef {
                        name: if other { "Other" } else { "Paint" }.into(),
                        kind,
                    });
                }
            });
            e
        });
    }
    for by in VariationSource::ALL {
        pair(&format!("Variation by {}", by.label()), check, |other| {
            let mut e = cube();
            add(&mut e, NewLayer::Variation, |n| {
                if let TextureSource::Variation(v) = source(n) {
                    v.source = by;
                    v.color = curve(other);
                }
            });
            e
        });
    }
}

fn adjustments(p: &Pictures, check: &mut Check) {
    for (how, effect) in COLOUR_AND_NUMBER {
        let process = || {
            let mut e = cube();
            let below = picture(&mut e, p.path(false), effect, |_| {});
            let id = add_over(&mut e, below, NewLayer::Process, |n| set_effect(n, effect));
            (e, id)
        };
        every_setting(&format!("Process, {how}"), &process, check);
        let occlusion = || {
            let mut e = cube_by_a_box();
            let id = add(&mut e, NewLayer::Occlusion, |n| set_effect(n, effect));
            (e, id)
        };
        every_setting(&format!("Occlusion, {how}"), &occlusion, check);
    }
    let occlusion = |kind: OcclusionType| {
        let mut e = cube_by_a_box();
        let id = add(&mut e, NewLayer::Occlusion, |n| {
            if let TextureSource::Occlusion(o) = source(n) {
                o.kind = kind;
            }
        });
        (e, id)
    };
    for kind in OcclusionType::ALL {
        let (mut after, id) = occlusion(kind);
        edit(&mut after, id, |n| {
            if let TextureSource::Occlusion(o) = source(n) {
                o.distance = 0.7;
            }
        });
        check(
            &format!("Occlusion {}: Distance", kind.label()),
            occlusion(kind).0,
            after,
        );
    }
    pair("Occlusion over a picture", check, |other| {
        let mut e = cube();
        let below = picture(&mut e, p.path(false), TextureEffect::DiffuseColor, |_| {});
        add_over(&mut e, below, NewLayer::Occlusion, |n| {
            n.layer.blend = BlendMode::Multiply;
            if let TextureSource::Occlusion(o) = source(n) {
                o.distance = if other { 0.7 } else { 0.2 };
            }
        });
        e
    });
}

/// A MaterialX graph whose base colour is noise of size `scale`.
fn noise_graph(scale: f64) -> String {
    format!(
        r#"<?xml version="1.0"?>
<materialx version="1.39" colorspace="lin_rec709">
  <position name="pos" type="vector3" />
  <multiply name="dense" type="vector3">
    <input name="in1" type="vector3" nodename="pos" />
    <input name="in2" type="float" value="{scale}" />
  </multiply>
  <noise3d name="noise" type="color3">
    <input name="position" type="vector3" nodename="dense" />
  </noise3d>
  <open_pbr_surface name="s" type="surfaceshader">
    <input name="base_color" type="color3" nodename="noise" />
  </open_pbr_surface>
  <surfacematerial name="Noise" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="s" />
  </surfacematerial>
</materialx>"#
    )
}

fn node_materials(check: &mut Check) {
    for (name, opacity) in [("Node Material", 1.), ("Node Material, at 50%", 0.5)] {
        pair(name, check, |other| {
            let mut e = cube();
            let text = noise_graph(if other { 9. } else { 6. });
            let doc = materialx::doc::parse(&text).unwrap();
            let folder = std::path::Path::new("");
            let (preset, _) = materialx::import::preset(&doc, None, folder, &|_| None).unwrap();
            let graphs = preset.scene.shader_tree.node_graphs.graphs.clone();
            let tree = &mut e.scene.shader_tree;
            let id = tree.import_node_graphs(graphs, None).unwrap()[0];
            edit(&mut e, id, |n| n.layer.opacity = opacity);
            e
        });
    }
}

/// The layer the Stitch Generator makes: a dot at each end of its stitches.
fn stitch_holes(check: &mut Check) {
    pair("Stitch Holes", check, |other| {
        let mut e = cube();
        let floor = e.scene.selection.item.unwrap();
        let mut item = |mesh: Mesh| {
            e.dispatch(Command::NewMesh).unwrap();
            e.scene.active_mut().unwrap().mesh = mesh.into();
            e.scene.selection.item.unwrap()
        };
        let line = vec![DVec3::new(-0.4, 0.5, -0.1), DVec3::new(0.4, 0.5, 0.15)];
        let kind = CurveKind::Curve {
            start_control: false,
            end_control: false,
        };
        let curve = item(curve_edit::curve_mesh(line, false, kind));
        let stitch = item(Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.05), 1).unwrap());
        e.dispatch(Command::Mode(Mode::Item)).unwrap();
        for line in [
            format!("stitchPtGen.addNew source:{curve} surface:{floor} stitch:{stitch}"),
            "stitchPtGen.addEyes".into(),
        ] {
            command_line::run_line(&mut e, &line).unwrap().unwrap();
        }
        let id = row(&e, "Stitch Holes");
        edit(&mut e, id, |n| {
            if let TextureSource::StitchHoles(h) = source(n) {
                h.size = if other { 0.12 } else { 0.06 };
            }
        });
        e
    });
}

/// Which function above tests a layer. Nothing calls it with new values:
/// it is here so that a new layer type doesn't compile until someone has
/// said where it is tested.
#[allow(dead_code)]
fn tested_by(kind: &NodeKind) -> &'static str {
    match kind {
        NodeKind::Material(_) => "material_settings",
        NodeKind::Shader(_) => "shader_settings",
        NodeKind::Group(_) => "layering",
        NodeKind::NodeMaterial(_) => "node_materials",
        // They change no surface.
        NodeKind::RenderOutput(_) | NodeKind::Folder => "",
        NodeKind::Texture(t) => match &t.source {
            TextureSource::Constant { .. } => "layering",
            TextureSource::ImageMap { .. } => "picture_effects",
            TextureSource::Procedural(_) => "patterns",
            TextureSource::Gradient(_) => "gradients",
            TextureSource::VertexMap { .. } | TextureSource::Variation(_) => "mesh_maps",
            TextureSource::Process(_) | TextureSource::Occlusion(_) => "adjustments",
            TextureSource::StitchHoles(_) => "stitch_holes",
        },
    }
}
