//! Strands through Cycles: they blur as they move, forget a mesh's motion
//! that had their place before, are shared by copies, and keep their
//! material's name in clay.
#![cfg(feature = "cycles")]
use super::*;
use crate::strand_export::push_strand;

const WIDTH: usize = 64;
const HEIGHT: usize = 32;

/// One upright strand 0.2 wide, at `x`.
fn strand_at(x: f32, material: &str) -> RenderMesh {
    let mut r = RenderMesh {
        transform: Some(place(x)),
        name: "Hair".into(),
        material_name: material.into(),
        ..Default::default()
    };
    let keys = [-2.0, -0.7, 0.7, 2.0].map(|y| [0.0, y, 0.0, 0.1]);
    push_strand(&mut r, &keys);
    r
}

fn place(x: f32) -> [f32; 12] {
    [1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]
}

fn a_box() -> RenderMesh {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    scene.items.last_mut().unwrap().mesh =
        operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.4), 1)
            .unwrap()
            .into();
    scene_meshes(&scene).unwrap().remove(0)
}

fn settings() -> Settings {
    let eye = DVec3::new(0.0, 0.0, 5.0);
    let view = View::perspective(eye, DVec3::X, DVec3::Y, -DVec3::Z, 0.2);
    let mut settings = Settings::studio(WIDTH as u32, HEIGHT as u32, view);
    settings.samples = 32;
    settings.gpu = false;
    settings.denoise = false;
    settings.transparent = true;
    settings.motion = Some(CameraMotion {
        shutter: 0.5,
        position: 1,
        rolling: false,
        rolling_duration: 0.1,
        views: Vec::new(),
    });
    settings
}

/// How much of the middle row's pixels is covered, and how many at all.
fn covered(image: &Image) -> (f32, usize) {
    let row = (0..WIDTH).map(|x| image.rgba[(HEIGHT / 2 * WIDTH + x) * 4 + 3]);
    let seen: Vec<f32> = row.filter(|a| *a > 0.01).collect();
    (seen.iter().sum(), seen.len())
}

fn draw(session: &mut Session, meshes: &[RenderMesh]) -> Image {
    let control = RenderControl::default();
    session.render(meshes, &settings(), None, &control).unwrap()
}

#[test]
fn a_moving_or_bending_strand_blurs() {
    let still = covered(&draw(&mut Session::new(), &[strand_at(0.0, "")]));
    assert!(still.0 > 2.0, "the strand shows: {still:?}");
    let mut moving = strand_at(0.0, "");
    moving.motion.transforms = vec![place(-0.4), place(0.0), place(0.4)];
    let mut bending = strand_at(0.0, "");
    bending.motion.positions = [-0.4, 0.0, 0.4]
        .map(|x| bending.curve_keys.iter().map(|k| [x, k[1], k[2]]).collect())
        .to_vec();
    for (what, mesh) in [("moving", moving), ("bending", bending)] {
        let blurred = covered(&draw(&mut Session::new(), &[mesh]));
        assert!(blurred.1 >= still.1 * 2, "{what}: {blurred:?} {still:?}");
    }
}

#[test]
fn a_strand_forgets_the_motion_of_the_mesh_it_replaces() {
    let mut moving = a_box();
    moving.motion.transforms = vec![place(-0.4), place(0.0), place(0.4)];
    let mut session = Session::new();
    draw(&mut session, &[moving]);
    let after = covered(&draw(&mut session, &[strand_at(0.0, "")]));
    let fresh = covered(&draw(&mut Session::new(), &[strand_at(0.0, "")]));
    assert_eq!(after.1, fresh.1, "{after:?} {fresh:?}");
}

#[test]
fn kept_strands_draw_like_new_ones_and_copies_share_them() {
    let one = covered(&draw(&mut Session::new(), &[strand_at(0.0, "")]));
    let copies = [strand_at(-0.5, ""), strand_at(0.5, "")];
    let mut session = Session::new();
    draw(&mut session, &[strand_at(0.0, "")]);
    // The same strands again, now twice, then once under another name.
    let two = covered(&draw(&mut session, &copies));
    assert!((two.0 / one.0 - 2.0).abs() < 0.1, "{two:?} {one:?}");
    let renamed = covered(&draw(&mut session, &[strand_at(0.0, "Fur")]));
    assert!(
        (renamed.0 / one.0 - 1.0).abs() < 0.05,
        "{renamed:?} {one:?}"
    );
}

#[test]
fn clay_strands_keep_their_materials_name_in_cryptomatte() {
    use operandi_core::render_outputs::{
        CryptomatteType, OutputSettings, RenderOutput, hash_to_float, murmur3_32,
    };
    let mut output = RenderOutput {
        id: 1,
        name: "Cryptomatte".into(),
        effect: operandi_core::shader_tree::OutputEffect::Cryptomatte,
        settings: OutputSettings::default(),
        in_group: false,
    };
    output.settings.cryptomatte_type = CryptomatteType::Material;
    let mut settings = settings();
    settings.motion = None;
    settings.passes = output_passes(&[output]);
    let meshes = [strand_at(-0.5, "Hair"), strand_at(0.5, "Beard")];
    let image = render(&meshes, &settings).unwrap();
    let (_, ids) = image
        .passes
        .iter()
        .find(|(p, _)| *p == Pass::CryptoMaterial0)
        .unwrap();
    // The picture is 4 wide at the strands: 0.5 is 8 pixels.
    for (x, name) in [(24, "Hair"), (40, "Beard")] {
        let row = HEIGHT / 2 * WIDTH;
        let found: Vec<f32> = (x - 3..=x + 3).map(|x| ids[(row + x) * 4]).collect();
        let id = hash_to_float(murmur3_32(name.as_bytes()));
        assert!(found.contains(&id), "{name}: {id} not in {found:?}");
    }
}
