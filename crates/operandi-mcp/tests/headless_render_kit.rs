//! A headless `render` through a kit renderer (render.rs), with a stand-in
//! bundled kit whose helper writes a fixed picture: what Storm from the
//! Hydra kit does without a window, minus Hydra. Its own test program,
//! because the bundled kits folder is read once per process.
#![cfg(unix)]
use operandi_mcp::{Bridge, protocol};
use serde_json::json;
use std::path::Path;

/// The stand-in picture's size: the render asks for this size too.
const SIZE: (u32, u32) = (8, 4);

fn write_png(path: &Path, (w, h): (u32, u32)) {
    let file = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(file, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let pixels: Vec<u8> = (0..w * h).flat_map(|_| [200, 100, 50, 255]).collect();
    e.write_header().unwrap().write_image_data(&pixels).unwrap();
}

/// A bundled kits folder with kit `fake` and its renderer `quick`, and kit
/// `relief`, whose listed renderer `own` displaces surfaces itself.
fn bundled_kits(root: &Path) -> std::path::PathBuf {
    let kits = root.join("kits");
    write_kit(
        &kits.join("fake"),
        "fake",
        "name = \"quick\"\nlabel = \"Quick\"",
        "[ \"$1\" = render ] || exit 9",
    );
    write_kit(
        &kits.join("relief"),
        "relief",
        "name = \"own\"\nlabel = \"Own\"\ndiscover = true",
        r#"if [ "$1" = list ]; then
  echo '{"protocol": 2, "renderers": [{"name": "own", "label": "Own", "renderer_displacement": true}]}'
  exit 0
fi"#,
    );
    kits
}

/// Kit `id` with one `renderer`. Its helper runs `first`, then keeps the
/// scene it was sent as `sent.json` and writes the fixed picture.
fn write_kit(kit: &Path, id: &str, renderer: &str, first: &str) {
    std::fs::create_dir_all(kit).unwrap();
    std::fs::write(
        kit.join("kit.toml"),
        format!(
            r#"[kit]
id = "{id}"
name = "{id}"
version = "0.1.0"
api_version = 3
licence = "Apache-2.0"

[[renderer]]
{renderer}

[renderer.helper]
any = "run.sh"
"#
        ),
    )
    .unwrap();
    write_png(&kit.join("picture.png"), SIZE);
    let helper = kit.join("run.sh");
    std::fs::write(
        &helper,
        format!(
            "#!/bin/sh\n{first}\nhere=\"$(dirname \"$0\")\"\n\
             cp \"$2/scene.json\" \"$here/sent.json\"\n\
             cp \"$here/picture.png\" \"$3/combined.png\"\n"
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Whether the scene last sent to kit `id` leaves displacement to it.
fn left_to_the_renderer(kits: &Path, id: &str) -> bool {
    let sent = std::fs::read_to_string(kits.join(id).join("sent.json")).unwrap();
    let sent: serde_json::Value = serde_json::from_str(&sent).unwrap();
    sent["render"]["renderer_displacement"].as_bool().unwrap()
}

#[test]
fn a_kit_renderer_renders_headless_and_unknown_ones_are_named() {
    let root = std::env::temp_dir().join(format!("operandi-mcp-kit-render-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let kits = bundled_kits(&root);
    // SAFETY: this test program has this one test, so no other thread
    // reads the environment while it is set.
    unsafe { std::env::set_var("OPERANDI_BUNDLED_KITS", &kits) };
    let mut b = Bridge::new();
    let e = b
        .call("render", &json!({"renderer": "nope.nothing"}))
        .unwrap_err();
    assert!(e.contains("fake.quick") && e.contains("cycles"), "{e}");

    let out = root.join("out/shot.png");
    let message = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
        "name": "render", "arguments": {"renderer": "fake.quick", "path": out,
        "width": SIZE.0, "height": SIZE.1, "max_size": 16}}});
    let answer = protocol::handle_line(&mut b, &message.to_string()).unwrap();
    let result = &answer["result"];
    assert_eq!(result["isError"], false, "{answer}");
    let value = &result["structuredContent"];
    assert_eq!(value["renderer"], "fake.quick");
    // A new headless scene has nothing lighting it: the answer says so.
    let notes = value["notes"].to_string();
    assert!(notes.contains("no lights"), "{notes}");
    assert_eq!(
        (value["width"].clone(), value["height"].clone()),
        (json!(8), json!(4))
    );
    // The saved file and the returned image.
    assert!(out.is_file());
    assert_eq!(result["content"][1]["type"], "image");
    assert_eq!(result["content"][1]["mimeType"], "image/png");
    // Over Bridge::call (recipes): the same answer without the picture.
    let plain = b
        .call(
            "render",
            &json!({"renderer": "fake.quick", "path": out,
            "width": SIZE.0, "height": SIZE.1}),
        )
        .unwrap();
    assert_eq!(plain["path"], json!(out));
    assert!(plain["notes"].to_string().contains("no lights"));
    // With a light, no such note.
    b.call(
        "command_run",
        &json!({"command": "item.create", "args": {"type": "light.directional"}}),
    )
    .unwrap();
    let lit = b
        .call(
            "render",
            &json!({"renderer": "fake.quick", "path": out,
            "width": SIZE.0, "height": SIZE.1}),
        )
        .unwrap();
    assert!(!lit["notes"].to_string().contains("no lights"), "{lit}");
    // Only a renderer that asked to displace surfaces itself is left to.
    assert!(!left_to_the_renderer(&kits, "fake"));
    b.call(
        "render",
        &json!({"renderer": "relief.own", "path": out,
        "width": SIZE.0, "height": SIZE.1}),
    )
    .unwrap();
    assert!(left_to_the_renderer(&kits, "relief"));
    let _ = std::fs::remove_dir_all(&root);
}
