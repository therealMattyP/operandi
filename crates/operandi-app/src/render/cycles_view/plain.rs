//! The live Cycles view with plain materials: the fast step of the
//! Ray-Traced View key. Measured by eye on the reference (2026-12-22):
//!
//! - a material's own settings and its Constant layers count; image,
//!   procedural and other texture layers are skipped, so the next layer
//!   below shows. Bump and displacement are left out;
//! - a surface is its lit diffuse colour times (1 - Transparent Amount),
//!   plus highlights, plus its glow: never see-through, never a reflection;
//! - light items and dome lights light it. The sun's shadows are hard, an
//!   area light's keep its size. Nothing bounces, glowing surfaces light
//!   nothing else and the environment is a background only.
use operandi_core::Scene;
use operandi_core::shader_tree::{NodeKind, TextureEffect, TextureSource};
use operandi_cycles::{LightShape, RenderMesh, Settings};

/// `scene` with only the layers the plain view reads.
pub(super) fn plain_scene(scene: &Scene) -> Scene {
    let mut tree = scene.shading_tree().into_owned();
    for node in &mut tree.nodes {
        match &mut node.kind {
            NodeKind::Texture(layer) => {
                node.layer.enable &= matches!(layer.source, TextureSource::Constant { .. })
                    && !matches!(
                        layer.effect,
                        TextureEffect::Displacement | TextureEffect::VectorDisplacement
                    );
            }
            // A node graph is a texture network of its own.
            NodeKind::NodeMaterial(_) => node.layer.enable = false,
            // Reflection Amount neither reflects nor dims the surface.
            NodeKind::Material(material) => material.match_specular = true,
            _ => {}
        }
    }
    let mut out = scene.clone();
    out.shader_tree = tree.into();
    // Dome lights stay; the ambient light goes with the bounced light.
    out.render.gi.ambient_intensity = 0.;
    out
}

/// Keeps glowing surfaces from lighting others; light items that render as
/// a glowing mesh still do.
pub(super) fn only_lights_light(scene: &Scene, meshes: &mut [RenderMesh]) {
    for mesh in meshes {
        if scene.item(mesh.item_id).is_none_or(|i| i.light.is_none()) {
            mesh.light_membership = Some(0);
        }
    }
}

/// Turns `settings` into the plain view's: direct light only.
pub(super) fn plain_light(settings: &mut Settings) {
    let rays = &mut settings.rays;
    rays.max_bounces = 0;
    rays.min_bounces = (0, 0);
    rays.depths = [0; 3];
    // A see-through surface shows black for what is behind it, so it is
    // its own colour, dimmed.
    rays.transparent_depth = 0;
    for environment in &mut settings.world {
        // Seen by the camera; no light, reflections or refractions from it.
        let [camera, ..] = environment.visible;
        environment.visible = [camera, false, false, false];
    }
    for light in settings.lights.iter_mut().flatten() {
        if let LightShape::Sun { angle } = &mut light.shape {
            *angle = 0.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use operandi_core::procedural::ProceduralKind;
    use operandi_core::shader_tree::{NewLayer, NodeId, ShaderTree};

    fn texture(tree: &mut ShaderTree, kind: NewLayer, effect: TextureEffect) -> NodeId {
        let id = tree.add(kind, None).unwrap();
        let node = tree.nodes.iter_mut().find(|n| n.id == id).unwrap();
        let NodeKind::Texture(layer) = &mut node.kind else {
            panic!("a texture layer");
        };
        layer.effect = effect;
        id
    }

    #[test]
    fn only_constant_layers_stay() {
        let mut scene = Scene::default();
        let tree = &mut scene.shader_tree;
        let color = TextureEffect::DiffuseColor;
        let constant = texture(tree, NewLayer::Constant, color);
        let skipped = [
            texture(tree, NewLayer::ImageMap, TextureEffect::LayerMask),
            texture(tree, NewLayer::Constant, TextureEffect::Displacement),
            texture(tree, NewLayer::ImageMap, color),
            texture(tree, NewLayer::Gradient, color),
            texture(tree, NewLayer::Procedural(ProceduralKind::Checker), color),
            texture(
                tree,
                NewLayer::Procedural(ProceduralKind::Noise),
                TextureEffect::Bump,
            ),
            tree.add(NewLayer::NodeMaterial, None).unwrap(),
        ];
        let amount = texture(tree, NewLayer::Constant, TextureEffect::DiffuseAmount);
        let off = texture(tree, NewLayer::Constant, color);
        tree.nodes
            .iter_mut()
            .find(|n| n.id == off)
            .unwrap()
            .layer
            .enable = false;

        let plain = plain_scene(&scene);
        let on = |scene: &Scene, id| scene.shader_tree.get(id).unwrap().layer.enable;
        assert!(on(&plain, constant) && on(&plain, amount));
        assert!(!on(&plain, off), "a hidden Constant stays hidden");
        for id in skipped {
            assert!(on(&scene, id) && !on(&plain, id), "layer {id}");
        }
        // The material and shader below them still render.
        assert!(on(&plain, 3) && on(&plain, 4));
    }

    #[test]
    fn light_is_direct_and_the_environment_only_a_background() {
        let eye = glam::DVec3::ZERO;
        let view = operandi_cycles::View::perspective(
            eye,
            glam::DVec3::X,
            glam::DVec3::Y,
            glam::DVec3::NEG_Z,
            0.5,
        );
        let mut scene = Scene::default();
        scene.ensure_environment().unwrap();
        let mut settings = Settings::studio(8, 8, view).with_scene_world(&scene);
        assert!(!settings.world.is_empty());
        plain_light(&mut settings);
        assert_eq!(settings.rays.max_bounces, 0);
        for environment in &settings.world {
            assert_eq!(environment.visible[1..], [false; 3]);
        }
        assert!(settings.world[0].visible[0], "still the background");
        assert_eq!(settings.rays.transparent_depth, 0);
    }

    #[test]
    fn glowing_surfaces_light_nothing_but_domes_and_lights_do() {
        use operandi_core::camera_light::{LightKind, LightSettings};
        let mut scene = Scene::default();
        scene.new_mesh().unwrap();
        let light = scene.selection.item.unwrap();
        scene.item_mut(light).unwrap().light = Some(LightSettings::new(LightKind::Dome));
        scene.render.gi.ambient_intensity = 3.;
        let plain = plain_scene(&scene);
        assert_eq!(plain.render.gi.ambient_radiance(), [0.; 3]);
        assert_ne!(operandi_cycles::scene_dome(&plain), [0.; 3]);
        let mut meshes = [light, light + 1000].map(|item_id| RenderMesh {
            item_id,
            ..RenderMesh::default()
        });
        only_lights_light(&plain, &mut meshes);
        assert_eq!(meshes[0].light_membership, None);
        assert_eq!(meshes[1].light_membership, Some(0));
    }
}
