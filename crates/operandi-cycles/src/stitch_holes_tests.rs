//! Stitch Holes in Cycles (Stitch Mesh spec STM-14): the picture shows the
//! same dots the tree's own sums give (`dot_field`).
use super::*;
use operandi_core::curves::CurveKind;
use operandi_core::shader_tree::{BlendMode, ShaderTreeEdit, TextureEffect, TextureSource};
use operandi_core::{Command, Editor, Mesh, Mode, curve_edit, shader_eval};

/// Pixels along each side of the picture.
const SIDE: usize = 96;
/// Metres across the picture, seen from 5 m above.
const ACROSS: f64 = 1.2;

/// A black 2 m square facing up with stitches along X on it, not shown, and
/// their holes 0.12 m wide.
fn scene(effect: TextureEffect) -> (Editor, u64) {
    let mut e = Editor::default();
    let mut mesh = |mesh: Mesh| {
        e.dispatch(Command::NewMesh).unwrap();
        let id = e.scene.selection.item.unwrap();
        e.scene.item_mut(id).unwrap().mesh = mesh.into();
        id
    };
    let mut top = Mesh::box_mesh(DVec3::NEG_Y, DVec3::splat(2.), 1).unwrap();
    let vertices = top.vertices.clone();
    top.faces
        .retain(|f| f.vertices.iter().all(|&v| vertices[v as usize].y > -0.1));
    let floor = mesh(top);
    let points = vec![DVec3::new(-0.4, 0., -0.1), DVec3::new(0.4, 0., 0.15)];
    let kind = CurveKind::Curve {
        start_control: false,
        end_control: false,
    };
    let curve = mesh(curve_edit::curve_mesh(points, false, kind));
    let stitch = mesh(Mesh::box_mesh(DVec3::ZERO, DVec3::new(0.02, 0.2, 0.02), 1).unwrap());
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    for line in [
        format!("stitchPtGen.addNew source:{curve} surface:{floor} stitch:{stitch}"),
        "stitchPtGen.addEyes".into(),
    ] {
        operandi_core::command_line::run_line(&mut e, &line)
            .expect("a headless command")
            .unwrap();
    }
    for item in e.scene.items.iter_mut() {
        item.visible = item.id == floor;
    }
    let tree = &mut e.scene.shader_tree;
    if let Some(NodeKind::Material(m)) = (tree.nodes.iter_mut())
        .find(|n| n.name == "Base Material")
        .map(|n| &mut n.kind)
    {
        m.diffuse_color = [0.; 3];
        m.specular_amount = 0.;
        m.luminous_color = [0.; 3];
        m.luminous_intensity = 1.;
    }
    let mut node = (tree.nodes.iter())
        .find(|n| n.name == "Stitch Holes")
        .unwrap()
        .clone();
    node.layer.opacity = 1.;
    if effect == TextureEffect::LuminousColor {
        node.layer.blend = BlendMode::Normal;
    }
    if let NodeKind::Texture(t) = &mut node.kind {
        t.effect = effect;
        if let TextureSource::StitchHoles(h) = &mut t.source {
            h.size = 0.12;
        }
    }
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Replace {
        node,
        continuing: false,
    }))
    .unwrap();
    (e, floor)
}

fn picture(scene: &Scene, sun: bool) -> Image {
    let height = 5.;
    let view = View::perspective(
        DVec3::Y * height,
        DVec3::X,
        DVec3::NEG_Z,
        DVec3::NEG_Y,
        ACROSS / 2. / height,
    );
    let mut settings = Settings::studio(SIDE as u32, SIDE as u32, view);
    if !sun {
        settings.sun_strength = 0.;
        settings.world[0].intensity = 0.;
    }
    settings.samples = 32;
    settings.gpu = false;
    settings.denoise = false;
    render(&scene_meshes(scene).unwrap(), &settings).unwrap()
}

/// Glowing dots: every pixel is as bright as the sums say there.
#[test]
fn the_render_shows_the_dots_where_the_sums_put_them() {
    let (e, floor) = scene(TextureEffect::LuminousColor);
    let image = picture(&e.scene, false);
    let frames = e.scene.locator_frames(floor);
    let surface = e.scene.shader_tree.evaluate(&shader_eval::Context {
        item: floor,
        ancestors: &[],
        material: "",
        part: None,
        sets: &[],
        locators: &frames,
    });
    let glow = surface.get(shader_eval::Ch::LuminousColor);
    let mut lit = 0;
    for row in 0..SIDE {
        for column in 0..SIDE {
            let metres = |i: usize| ((i as f64 + 0.5) / SIDE as f64 - 0.5) * ACROSS;
            let at = shader_eval::ShadingPoint {
                position: [metres(column), 0., metres(row)],
                ..Default::default()
            };
            let want = glow.eval_at(&at, &|_, _| [0.; 4])[0];
            let got = f64::from(image.rgba[(row * SIDE + column) * 4]);
            assert!(
                (got - want).abs() < 0.1,
                "row {row}, column {column}: {got}, not {want}"
            );
            lit += usize::from(want > 0.5);
        }
    }
    assert!(lit > 20, "{lit}");
}

/// The three effects the holes are for each change the picture, only there.
#[test]
fn every_effect_shows_in_the_render() {
    for effect in operandi_core::duplication::stitch_holes::EFFECTS {
        let (mut e, _) = scene(effect);
        if let Some(NodeKind::Material(m)) = (e.scene.shader_tree.nodes.iter_mut())
            .find(|n| n.name == "Base Material")
            .map(|n| &mut n.kind)
        {
            m.diffuse_color = [0.8; 3];
            m.bump_amplitude = 0.03;
            // The one shading model whose colour Diffuse Amount scales.
            m.shading_model = operandi_core::shader_tree::ShadingModel::PhysicallyBased;
        }
        let with = picture(&e.scene, true);
        operandi_core::command_line::run_line(&mut e, "stitchPtGen.remEyes")
            .expect("a headless command")
            .unwrap();
        let without = picture(&e.scene, true);
        let changed = (with.rgba.chunks(4).zip(without.rgba.chunks(4)))
            .filter(|(a, b)| (a[0] - b[0]).abs() > 0.05)
            .count();
        assert!(changed > 10, "{effect:?}: {changed}");
        assert!(changed < SIDE * SIDE / 3, "{effect:?}: {changed}");
    }
}
