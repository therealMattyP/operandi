//! What the material, texture, light and render settings calls say (AI
//! skills testing, materials and lighting list).
use operandi_mcp::Bridge;
use serde_json::{Value, json};

fn call(b: &mut Bridge, name: &str, args: Value) -> Value {
    b.call(name, &args)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn refused(b: &mut Bridge, name: &str, args: Value) -> String {
    b.call(name, &args).expect_err(name)
}

/// A box `size` metres wide with the material `Paint`; its item id.
fn painted_box(b: &mut Bridge, size: f64) -> u64 {
    call(
        b,
        "primitive_add",
        json!({"shape": "cube", "params": {"size": [size, size, size]}}),
    );
    call(
        b,
        "command_run",
        json!({"command": "poly.setMaterial", "args": {"name": "Paint"}}),
    );
    b.editor.scene.selection.item.expect("an active item")
}

fn note(answer: &Value) -> &str {
    answer["note"].as_str().unwrap_or_default()
}

#[test]
fn glass_with_no_refraction_is_named() {
    let mut b = Bridge::new();
    painted_box(&mut b, 1.);
    let glass = call(
        &mut b,
        "material_set",
        json!({"material": "Paint", "transparent_amount": 1}),
    );
    assert!(note(&glass).contains("refractive_index is 1"), "{glass}");
    let good = call(
        &mut b,
        "material_set",
        json!({"material": "Paint", "transparent_amount": 1, "refractive_index": 1.5}),
    );
    assert_eq!(note(&good), "");
}

#[test]
fn a_material_made_by_a_slip_is_named() {
    let mut b = Bridge::new();
    painted_box(&mut b, 1.);
    let slip = call(
        &mut b,
        "material_set",
        json!({"material": "Piant", "roughness": 0.2}),
    );
    assert!(note(&slip).contains("No material was called \"Piant\""));
    let right = call(
        &mut b,
        "material_set",
        json!({"material": "Paint", "roughness": 0.2}),
    );
    assert_eq!(note(&right), "");
}

#[test]
fn a_texture_that_cannot_show_says_why() {
    let mut b = Bridge::new();
    painted_box(&mut b, 0.1);
    let add = |b: &mut Bridge, mut args: Value| {
        args["material"] = json!("Paint");
        call(b, "shader_layer_add", args)
    };
    // A new texture sizes itself to the 0.1 m box.
    let fitted = add(&mut b, json!({"type": "wood"}));
    assert_eq!(note(&fitted), "");
    let id = fitted["locator"].as_u64().unwrap();
    let size = b.editor.scene.item(id).unwrap().transform.scale;
    assert!(size.distance(glam::DVec3::splat(0.01)) < 1e-9, "{size}");
    let sized = add(&mut b, json!({"type": "wood", "texture_size": 0.05}));
    assert_eq!(note(&sized), "");
    let id = sized["locator"].as_u64().expect("the locator's id");
    let locator = b.editor.scene.item(id).unwrap();
    assert_eq!(locator.transform.scale.to_array(), [0.05; 3]);
    let amount = add(
        &mut b,
        json!({"type": "noise", "texture_size": 0.05, "effect": "Diffuse Amount"}),
    );
    assert!(note(&amount).contains("does nothing on a Principled"));
    // A new box has UVs.
    let shown = add(&mut b, json!({"type": "image_map"}));
    assert_eq!(note(&shown), "");
    call(
        &mut b,
        "command_run",
        json!({"command": "operandi.uv.delete", "args": {}}),
    );
    let picture = add(&mut b, json!({"type": "image_map"}));
    assert!(note(&picture).contains("has none"), "{picture}");
    let layer = &picture["layer"];
    let why = refused(
        &mut b,
        "shader_layer_set",
        json!({"layer": layer, "texture_size": 0.05}),
    );
    assert!(why.contains("placed by UVs"), "{why}");
    call(
        &mut b,
        "command_run",
        json!({"command": "uv.unwrap", "args": {}}),
    );
    let placed = call(
        &mut b,
        "shader_layer_set",
        json!({"layer": layer, "opacity": 0.5}),
    );
    assert_eq!(note(&placed), "");
}

/// A new layer with a size is one undo step.
#[test]
fn a_sized_texture_is_one_undo_step() {
    let mut b = Bridge::new();
    painted_box(&mut b, 0.1);
    let before = b.editor.scene.clone();
    call(
        &mut b,
        "shader_layer_add",
        json!({"type": "wood", "material": "Paint", "texture_size": [0.05, 0.1, 0.2]}),
    );
    call(&mut b, "undo", json!({}));
    assert_eq!(b.editor.scene.items, before.items);
    assert_eq!(b.editor.scene.shader_tree, before.shader_tree);
}

/// The starting values the help names are a new scene's.
#[test]
fn the_render_settings_help_matches_a_new_scene() {
    use operandi_mcp::properties::RENDER_FIELDS;
    let mut b = Bridge::new();
    b.editor.scene.render = operandi_core::render_settings::RenderSettings::new_scene();
    let now = call(&mut b, "render_settings_get", json!({}));
    let about = |k: &str| RENDER_FIELDS.iter().find(|(name, _)| *name == k).unwrap().1;
    for key in [
        "samples",
        "diffuse_depth",
        "reflection_depth",
        "refraction_depth",
    ] {
        let named = format!("new scenes {}", now[key]);
        assert!(about(key).contains(&named), "{key}: {}", about(key));
    }
    let caustics = format!("{} (new scenes)", now["caustics"].as_str().unwrap());
    assert!(about("caustics").contains(&caustics), "{caustics}");
}

#[test]
fn tone_mapping_is_a_render_setting() {
    let mut b = Bridge::new();
    let set = json!({"tone_mapping": "Reinhard Luminance", "tone_amount": 0.5});
    call(&mut b, "render_settings_set", set);
    let now = call(&mut b, "render_settings_get", json!({}));
    assert_eq!(now["tone_mapping"], "Reinhard Luminance");
    assert_eq!(now["tone_amount"], 0.5);
}

/// `light_set` takes the shapes its help names.
#[test]
fn an_area_light_takes_the_shapes_in_the_help() {
    let mut b = Bridge::new();
    call(
        &mut b,
        "command_run",
        json!({"command": "item.create", "args": {"type": "light.area"}}),
    );
    for shape in ["Ellipse", "Rectangle"] {
        call(&mut b, "light_set", json!({"shape": shape}));
    }
    let fields = operandi_mcp::properties::LIGHT_FIELDS;
    let help = fields.iter().find(|(k, _)| *k == "shape").unwrap().1;
    assert!(help.starts_with("Rectangle, Ellipse"), "{help}");
}

#[test]
fn an_item_is_renamed_by_its_id() {
    let mut b = Bridge::new();
    let first = painted_box(&mut b, 1.);
    call(&mut b, "command_run", json!({"command": "mesh.new"}));
    for (item, name) in [(json!(first), "Lid"), (json!(first.to_string()), "Base")] {
        call(
            &mut b,
            "command_run",
            json!({"command": "item.name", "args": {"item": item, "name": name}}),
        );
        assert_eq!(b.editor.scene.item(first).unwrap().name, name);
    }
}

/// Groups and materials have a tag, not an effect.
#[test]
fn the_shader_tree_lists_effects_only_where_there_are_any() {
    let mut b = Bridge::new();
    painted_box(&mut b, 1.);
    let tree = call(&mut b, "shader_tree_get", json!({}));
    for row in tree["layers"].as_array().unwrap() {
        let tagged = row["type"] == "Material" || row.get("tag").is_some();
        assert_eq!(row.get("effect").is_none(), tagged, "{row}");
    }
}
