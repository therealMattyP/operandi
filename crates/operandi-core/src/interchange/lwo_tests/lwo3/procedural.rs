use super::*;

fn param3(key: &[u8; 4], value: f32) -> B {
    let mut numbers = B::default().f(value);
    if key != b"MOPC" {
        numbers = numbers.f(value).f(value);
    }
    let v = form(b"VPVL", B::default().chunk(b"    ", numbers.u16(0)));
    form(
        key,
        form(
            b"VPRM",
            B::default()
                .chunk(b"    ", B::default().u32(3).u32(0))
                .bytes(&v.0),
        ),
    )
}

pub(super) fn fixture(active: &str, nodes: B) -> (B, B) {
    let pigment = node("Color", "pigment", param3(b"COLR", 0.3));
    let mut mixer = param3(b"MBGC", 0.)
        .bytes(&param3(b"MFGC", 1.).0)
        .bytes(&param3(b"MOPC", 0.5).0)
        .chunk(b"MMOD", B::default().u32(0))
        .chunk(b"MINV", B::default().u32(0));
    if active == "proc-extra" {
        mixer = mixer.chunk(b"MREF", B::default().s("external"));
    }
    let nodes = nodes
        .bytes(&pigment.0)
        .bytes(&node("Mixer", "mix", mixer).0);
    let links = link("end", "Material", "paint", "Material")
        .bytes(
            &link(
                "mix",
                "Bg Color",
                if active == "proc-loop" {
                    "mix"
                } else {
                    "pigment"
                },
                "Color",
            )
            .0,
        )
        .bytes(&link("mix", "Opacity", "control", "Scalar").0)
        .bytes(&link("paint", "Color", "mix", "Color").0)
        .bytes(&link("paint", "Roughness", "swatch", "Green").0);
    (nodes, links)
}

fn scene(active: &str) -> Scene {
    let imported = import_bytes(
        &object(&network(active, true, Some(B(image_data())))),
        "branch",
    );
    crate::persistence::decode(&crate::persistence::encode(&imported.scene).unwrap()).unwrap()
}

#[test]
fn unrelated_channel_edit_keeps_procedural_branch() {
    let mut scene = scene("proc");
    change_maps(&mut scene, "swap");
    let raw = exported_maps(&scene, true);
    assert!(has_link(&raw, "Roughness", "swatch", "Blue"));
    assert!(has_link(&raw, "Color", "mix", "Color"));
    let internal = link("mix", "Bg Color", "pigment", "Color").0;
    assert!(raw.windows(internal.len()).any(|w| w == internal));
}

#[test]
fn replacing_the_material_input_leaves_the_mixer_intact() {
    for mode in ["color", "rgba", "constant"] {
        let constant = mode == "constant";
        let mut s = scene("proc");
        if constant {
            edit_material(&mut s, |m| m.diffuse_color = [0.1, 0.3, 0.7]);
        } else {
            change_maps(&mut s, mode);
        }
        let raw = exported_maps(&s, true);
        assert!(!has_link(&raw, "Color", "mix", "Color"));
        let internal = link("mix", "Opacity", "control", "Scalar").0;
        assert!(raw.windows(internal.len()).any(|w| w == internal));
        if constant {
            assert!(
                (input(&import_bytes(&raw, "constant").scene, Input::BaseColor) - 0.1).abs() < 1e-5
            );
        } else {
            // The fixture uses a relative path. Its resolved absolute path
            // needs a separate image when moving to a different socket.
            assert!(has_link(&raw, "Color", "Image (1)", "Color"));
            assert!(raw.windows(6).any(|w| w == b"swatch"));
            assert!(!has_link(&raw, "Roughness", "swatch", "Green"));
        }
    }
}

#[test]
fn reject_cycles_and_unrecognized_procedural_dependencies() {
    for active in ["proc-loop", "proc-extra"] {
        let raw = exported_maps(&scene(active), false);
        assert!(!raw.windows(5).any(|w| w == b"Mixer"));
    }
}
