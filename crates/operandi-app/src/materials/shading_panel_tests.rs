//! Shading tab (ST-1): rows, selection, eye, opacity drag, drag to parent,
//! Add Layer, delete, undo and save.
use crate::tests::{box_app, draw, key, pointer};
use crate::*;
use operandi_core::shader_tree::{NewLayer, NodeId, NodeKind};

const SIZE: Vec2 = vec2(1440., 900.);

fn shading_app() -> (Operandi, Context) {
    let mut a = box_app();
    let ctx = Context::default();
    theme::install(&ctx);
    a.upper_frame.show_page(1);
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}
fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(
        a,
        ctx,
        SIZE,
        vec![
            Event::PointerMoved(at),
            pointer(at, true, Modifiers::NONE),
            pointer(at, false, Modifiers::NONE),
        ],
    );
    draw(a, ctx, SIZE, vec![]);
}
/// Press at `from`, move in steps to `to`, release.
fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![pointer(from, true, Modifiers::NONE)]);
    for k in 1..=6 {
        let p = from + (to - from) * (k as f32 / 6.);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    draw(a, ctx, SIZE, vec![pointer(to, false, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![]);
}
fn row_order(a: &Operandi) -> Vec<String> {
    let mut rows: Vec<_> = a.shading.row_rects.iter().collect();
    rows.sort_by(|x, y| x.1[0].top().total_cmp(&y.1[0].top()));
    rows.into_iter()
        .map(|(id, _)| a.editor.scene.shader_tree.get(*id).unwrap().name.clone())
        .collect()
}

#[test]
fn st1_shading_tab_opens_with_a_click_and_keeps_its_menu() {
    let mut a = box_app();
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert!(!a.shading_tab());
    // The second tab sits 86 px in from the Items panel's left edge.
    let tab = a.scene_rect.min + vec2(86. + 43., 11.);
    // Before the fix the header strip's right-click area sat on top of the
    // tabs and swallowed this click.
    click(&mut a, &ctx, tab);
    assert!(a.shading_tab(), "the Shading tab didn't take the click");
    assert!(!a.shading.row_rects.is_empty());
    let scenes = a.scene_rect.min + vec2(43., 11.);
    click(&mut a, &ctx, scenes);
    assert!(!a.shading_tab());
}

#[test]
fn st1_default_rows_select_and_delete_with_undo() {
    let (mut a, ctx) = shading_app();
    assert_eq!(
        row_order(&a),
        [
            "Alpha Output",
            "Final Color Output",
            "Base Shader",
            "Base Material"
        ]
    );
    let before = a.editor.scene.clone();
    let name = a.shading.row_rects[&3][1].center();
    click(&mut a, &ctx, name);
    assert_eq!(a.shading.selected, vec![3]);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Backspace)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.editor.scene.shader_tree.get(3).is_none());
    // Deleting a layer never deletes the mesh.
    assert_eq!(a.editor.scene.items.len(), before.items.len());
    a.run(Command::Undo);
    assert_eq!(a.editor.scene, before);
}

#[test]
fn st1_eye_click_and_opacity_drag_are_one_step_each() {
    let (mut a, ctx) = shading_app();
    let steps = a.editor.history.undo.len();
    let eye = a.shading.row_rects[&4][0].center();
    click(&mut a, &ctx, eye);
    assert!(!a.editor.scene.shader_tree.get(4).unwrap().layer.enable);
    let cell = a.shading.row_rects[&3][3];
    drag(&mut a, &ctx, cell.center(), cell.center() - vec2(60., 0.));
    let opacity = a.editor.scene.shader_tree.get(3).unwrap().layer.opacity;
    assert!(opacity < 0.9, "opacity {opacity}");
    assert_eq!(a.editor.history.undo.len(), steps + 2);
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.shader_tree.get(3).unwrap().layer.opacity, 1.);
}

#[test]
fn st1_add_layer_drag_into_group_and_save() {
    let (mut a, ctx) = shading_app();
    a.shading_add(NewLayer::Group);
    let group = a.shading.selected[0];
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(
        row_order(&a),
        [
            "Alpha Output",
            "Final Color Output",
            "Base Shader",
            "Group",
            "Base Material"
        ]
    );
    // Drag Base Material onto the middle of the group row: it goes inside.
    let from = a.shading.row_rects[&4][1].center();
    let to = a.shading.row_rects[&group][1].center();
    drag(&mut a, &ctx, from, to);
    assert_eq!(
        a.editor.scene.shader_tree.get(4).unwrap().parent,
        Some(group)
    );
    // Add Layer with the group selected: inside it, at its top.
    a.shading.selected = vec![group];
    a.shading_add(NewLayer::Constant);
    let constant = a.shading.selected[0];
    let tree = &a.editor.scene.shader_tree;
    assert!(matches!(
        tree.get(constant).unwrap().kind,
        NodeKind::Texture(_)
    ));
    assert_eq!(
        tree.children(Some(group)).map(|n| n.id).collect::<Vec<_>>(),
        vec![constant, 4]
    );
    let p = std::env::temp_dir().join("operandi-st1-shader-tree.opscene");
    assert!(a.save(p.clone()));
    assert_eq!(persistence::load(&p).unwrap(), a.editor.scene);
    let _ = std::fs::remove_file(p);
}

/// Right edges of the given text labels in one drawn frame.
fn label_left_edges(out: &egui::FullOutput, labels: &[&str]) -> Vec<f32> {
    labels
        .iter()
        .map(|label| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.job.text == *label => Some(t.pos.x),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no {label} label"))
        })
        .collect()
}

fn label_right_edges(out: &egui::FullOutput, labels: &[&str]) -> Vec<f32> {
    labels
        .iter()
        .map(|label| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.job.text == *label => {
                        Some(t.pos.x + t.galley.size().x)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no {label} label"))
        })
        .collect()
}

#[test]
fn properties_labels_right_align_and_side_tabs_follow_the_selection() {
    let (mut a, ctx) = shading_app();
    // A shader tree layer: a tab named for its kind, then User Channels
    // (RS-T10).
    a.shading.selected = vec![1];
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(
        a.property_tabs(),
        vec!["Render Output", "User Channels", "Tags"]
    );
    a.shading.selected = vec![3];
    draw(&mut a, &ctx, SIZE, vec![]);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.property_tabs(), vec!["Shader", "User Channels", "Tags"]);
    // Labels sit flush right against one control column.
    let edges = label_right_edges(&out, &["Blend Mode", "Opacity", "Indirect Illum Type"]);
    for e in &edges {
        assert!((e - edges[0]).abs() < 1.5, "label edges {edges:?}");
    }
    // Checkbox names sit after their box, in the control column, all
    // starting at the same place.
    let names = label_left_edges(&out, &["Invert", "GL Display", "Compute Shading"]);
    for n in &names {
        assert!((n - names[0]).abs() < 1.5, "checkbox names {names:?}");
        assert!(
            *n > edges[0] + 12.,
            "checkbox name {n} not past the label column {}",
            edges[0]
        );
    }
    // The Opacity value reads from the field column's left (UIC-90), and
    // the field's arrows end just short of the side tabs (UIC-120).
    let tabs_left = a.properties_tab_rects[0].left();
    let (opacity_y, opacity_left) = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.text == "Opacity" => {
                let r = t.visual_bounding_rect();
                Some((r.center().y, r.left()))
            }
            _ => None,
        })
        .expect("Opacity label");
    // Only text in the Opacity row of this panel: a toolbox label on the
    // same line further left isn't the row's value.
    let value_right = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t)
                if t.galley.job.text != "Opacity"
                    && t.visual_bounding_rect().left() > opacity_left
                    && (t.visual_bounding_rect().center().y - opacity_y).abs() < 3. =>
            {
                Some(t.visual_bounding_rect().left())
            }
            _ => None,
        })
        .fold(f32::MAX, f32::min);
    assert!(
        value_right > edges[0] + 12. && value_right < names[0],
        "opacity value starts at {value_right}, labels end at {}, tabs at {tabs_left}",
        edges[0]
    );
    // A mesh on the Scenes tab: Mesh and Surface; Surface holds smoothing.
    a.upper_frame.show_page(0);
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![]);
    // No Physics tab: the item isn't a body (physics_ui.rs).
    let expected = vec![
        "Mesh",
        "Surface",
        "Display",
        "Assembly",
        "User Channels",
        "Tags",
    ];
    assert_eq!(a.property_tabs(), expected);
    assert_eq!(a.properties_tab_rects.len(), expected.len());
    let surface = a.properties_tab_rects[1].center();
    click(&mut a, &ctx, surface);
    assert_eq!(a.properties_tab, "Surface");
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    assert!(out.shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Text(t) if t.galley.job.text == "Smoothing")));
    assert!(!out.shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Text(t) if t.galley.job.text == "Item Transform")));
}

#[test]
fn texture_layer_reveals_its_locator_and_its_sub_tab() {
    let (mut a, ctx) = shading_app();
    a.shading_add(NewLayer::ImageMap);
    let layer = a.shading.selected[0];
    let NodeKind::Texture(t) = &a.editor.scene.shader_tree.get(layer).unwrap().kind else {
        panic!()
    };
    let locator = t.locator.expect("a new texture layer gets its locator");
    let name = |a: &Operandi, id: u64| a.editor.scene.item(id).unwrap().name.clone();
    assert_eq!(name(&a, locator), "Image Map (Texture)");
    assert!(a.editor.scene.texture_group().is_some());
    draw(&mut a, &ctx, SIZE, vec![]);
    // The small expander before the name (top-level row: one indent).
    let cell = a.shading.row_rects[&layer][1];
    click(&mut a, &ctx, pos2(cell.min.x + 54., cell.center().y));
    assert!(a.shading.locator_open.contains(&layer));
    // Clicking the revealed locator row opens the Texture Locator sub-tab.
    a.shading.selected.clear();
    click(&mut a, &ctx, pos2(cell.min.x + 90., cell.center().y + 20.));
    assert_eq!(a.shading.selected, vec![layer]);
    assert_eq!(a.properties_tab, crate::shading_panel::LOCATOR_TAB);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let texts: Vec<String> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.job.text.clone()),
            _ => None,
        })
        .collect();
    // UIC-114 (issue #6): vectors are one row per component, so Y and Z
    // can't run off the panel's edge.
    for label in [
        "Position X",
        "Rotation X",
        "Y",
        "Z",
        "Projection Type",
        "Projection Axis",
        "Size X",
        "Auto Size",
        "UV Map",
    ] {
        assert!(
            texts.iter().any(|t| t == label),
            "{label} missing: {texts:?}"
        );
    }
    // Deleting the layer deletes its unshared locator, in one undo step.
    a.shading.selected = vec![layer];
    assert!(a.shading_delete_selected());
    assert!(a.editor.scene.texture_locator(locator).is_none());
    a.run(Command::Undo);
    assert!(a.editor.scene.texture_locator(locator).is_some());
}

/// Gradient family §1: a Gradient layer shows its Input Parameter, the
/// Color strip and key list (Diffuse Color is a colour effect).
#[test]
fn gradient_layer_shows_input_strip_and_keys() {
    let (mut a, ctx) = shading_app();
    assert!(a.run_ok(Command::ShaderTree(
        operandi_core::shader_tree::ShaderTreeEdit::Add {
            layer: operandi_core::shader_tree::NewLayer::Gradient,
            selected: Some(4),
        }
    )));
    let id = a.editor.scene.shader_tree.next_id - 1;
    a.shading.selected = vec![id];
    draw(&mut a, &ctx, SIZE, vec![]);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.property_tabs()[0], "Texture");
    let texts: Vec<String> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.job.text.clone()),
            _ => None,
        })
        .collect();
    for want in ["Input Parameter", "Incidence", "Color", "Add Key"] {
        assert!(texts.iter().any(|t| t == want), "no {want}: {texts:?}");
    }
}

/// Where `want` was drawn this frame (its centre), searching nested shapes.
fn text_at(out: &egui::FullOutput, want: &str) -> Option<Pos2> {
    fn walk(shape: &egui::Shape, want: &str, found: &mut Option<Pos2>) {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == want => {
                *found = Some(t.pos + t.galley.rect.center().to_vec2())
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, want, found)),
            _ => {}
        }
    }
    let mut found = None;
    for c in &out.shapes {
        walk(&c.shape, want, &mut found);
    }
    found
}

/// GR-Q03 v2: Edit Gradient… opens the window; a preset replaces the
/// curve the effect reads in one undo step; Reverse mirrors it; closing
/// keeps the curve in Recent.
#[test]
fn edit_gradient_window_applies_presets_and_reverse() {
    let (mut a, ctx) = shading_app();
    assert!(a.run_ok(Command::ShaderTree(
        operandi_core::shader_tree::ShaderTreeEdit::Add {
            layer: operandi_core::shader_tree::NewLayer::Gradient,
            selected: Some(4),
        }
    )));
    let id = a.editor.scene.shader_tree.next_id - 1;
    let gradient = |a: &Operandi| match &a.editor.scene.shader_tree.get(id).unwrap().kind {
        NodeKind::Texture(t) => match &t.source {
            operandi_core::shader_tree::TextureSource::Gradient(g) => (**g).clone(),
            _ => panic!("not a gradient"),
        },
        _ => panic!("not a texture"),
    };
    a.shading.selected = vec![id];
    draw(&mut a, &ctx, SIZE, vec![]);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let at = text_at(&out, "Edit Gradient…").expect("the button");
    click(&mut a, &ctx, at);
    assert_eq!(a.shading.gradient_window, Some(id));
    draw(&mut a, &ctx, SIZE, vec![]);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    assert!(text_at(&out, "Distribute Evenly").is_some());
    let at = text_at(&out, "Presets ▾").expect("the Presets menu");
    click(&mut a, &ctx, at);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let at = text_at(&out, "Black to White").expect("a colour preset");
    let before = gradient(&a);
    click(&mut a, &ctx, at);
    let g = gradient(&a);
    assert_eq!(g.color.keys.len(), 2, "{:?}", g.color);
    assert_eq!(g.color.keys[0].out, [0., 0., 0., 1.]);
    // Incidence keys spanned nothing: the input's usual 0..90°.
    assert_eq!(g.color.span(), Some((0., 90.)));
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let at = text_at(&out, "Reverse").expect("Reverse");
    click(&mut a, &ctx, at);
    assert_eq!(gradient(&a).color.keys[0].out, [1., 1., 1., 1.]);
    a.run(Command::Undo);
    a.run(Command::Undo);
    assert_eq!(gradient(&a), before, "two edits, two undo steps");
    // The preset remembered the curve it replaced.
    assert_eq!(a.shading.gradient_recent.first(), Some(&before));
}

#[test]
fn textures_add_procedurals_with_their_zone_rows() {
    use operandi_core::procedural::ProceduralKind;
    let (mut a, ctx) = shading_app();
    a.shading_add(NewLayer::Procedural(ProceduralKind::Grid));
    let layer = a.shading.selected[0];
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(
        row_order(&a),
        [
            "Alpha Output",
            "Final Color Output",
            "Base Shader",
            "Grid",
            "Base Material"
        ]
    );
    a.shading.selected = vec![layer];
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let texts: Vec<String> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.job.text.clone()),
            _ => None,
        })
        .collect();
    // The rows at the top of Properties (the rest scroll).
    for label in ["Type", "Locator", "Line Value", "Line Color"] {
        assert!(texts.iter().any(|t| t == label), "{label} missing");
    }
    a.run(Command::Undo);
    assert!(a.editor.scene.shader_tree.get(layer).is_none());
}

#[test]
fn properties_rows_keep_clear_of_the_scroll_bar() {
    // Jason (2026-11-09): when the Properties list scrolled, its bar
    // covered the fields and buttons at the right edge. egui's floating
    // bar takes no width, so the rows now stop short of it.
    let (mut a, ctx) = shading_app();
    a.shading.selected = vec![3];
    draw(&mut a, &ctx, SIZE, vec![]);
    crate::ui_inventory::take_rects();
    draw(&mut a, &ctx, SIZE, vec![]);
    let rects = crate::ui_inventory::take_rects();
    assert!(!rects.is_empty());
    // The rows end where the side tabs begin (workspace.rs), less the
    // bar's room.
    let content_right = a.properties_tab_rects[0].left() - 2.;
    let room = {
        let s = &ctx.style().spacing.scroll;
        s.bar_inner_margin + s.bar_width + s.bar_outer_margin
    };
    assert!(room >= 8., "scroll bar room {room}");
    for (label, rect) in rects {
        assert!(
            rect.right() <= content_right - room + 0.5,
            "{label} ends at {}, under the scroll bar ({} to {content_right})",
            rect.right(),
            content_right - room
        );
    }
}

/// Material editing item 4: a Material's rows sit in side tabs and
/// folding sections (UIC-100..107), Name above them all (UIC-104).
#[test]
fn material_rows_sit_in_tabs_and_sections() {
    use crate::material_layout::{MATERIAL_REF_TAB, TABS};
    let (mut a, ctx) = shading_app();
    a.shading.selected = vec![4];
    a.properties_tab = "Surface".into();
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.property_tabs(), TABS.to_vec());
    let texts = |a: &mut Operandi| -> Vec<String> {
        draw(a, &ctx, SIZE, vec![])
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.job.text.clone()),
                _ => None,
            })
            .collect()
    };
    let has = |t: &[String], s: &str| t.iter().any(|x| x == s);
    // A tab the Material lacks shows the first (UIC-101).
    let t = texts(&mut a);
    for want in [
        "Name",
        "Diffuse and Specular",
        "Surface Normal",
        "Refractive Index",
        "Shading Model",
        "Reflection Type",
        "Opacity",
    ] {
        assert!(has(&t, want), "{MATERIAL_REF_TAB} lacks {want}");
    }
    assert!(!has(&t, "Absorption Distance"));
    a.properties_tab = "Transparency".into();
    let t = texts(&mut a);
    assert!(has(&t, "Name"));
    assert!(has(&t, "Absorption Distance"));
    assert!(has(&t, "Dispersion"));
    // Shown on both tabs (Jason 2026-12-14).
    assert!(has(&t, "Refractive Index"));
    assert!(!has(&t, "Use Refractive Index"));
    assert!(!has(&t, "Opacity"));
    a.properties_tab = "Tags".into();
    assert!(has(&texts(&mut a), "Add Tags"));
    // Editing a row in a section still edits the Material.
    a.properties_tab = "Rays".into();
    assert!(has(&texts(&mut a), "Reflection Rays"));
}

/// DFA-01 (Jason, 2026-12-23): a Principled material has no Diffuse Amount
/// row; the other Shading Models show it.
#[test]
fn diffuse_amount_hides_on_a_principled_material() {
    use operandi_core::shader_tree::ShadingModel;
    let (mut a, ctx) = shading_app();
    a.shading.selected = vec![4];
    a.properties_tab = crate::material_layout::MATERIAL_REF_TAB.into();
    for &model in ShadingModel::ALL {
        let tree = &mut a.editor.scene.shader_tree;
        let mut node = tree.get(4).unwrap().clone();
        let NodeKind::Material(m) = &mut node.kind else {
            panic!("expected the Base Material");
        };
        m.shading_model = model;
        tree.replace(node).unwrap();
        draw(&mut a, &ctx, SIZE, vec![]);
        let shown = drawn_texts(&draw(&mut a, &ctx, SIZE, vec![]));
        assert!(shown.iter().any(|t| t == "Diffuse Color"));
        assert_eq!(
            shown.iter().any(|t| t == "Diffuse Amount"),
            model != ShadingModel::Principled,
            "{model:?}"
        );
    }
}

/// #56 (UIC-116): an Image Map's Image field has a Browse… button on the
/// row under it, which opens the file panel for a picture straight away
/// (before, the only way was the last entry of the Image list).
#[test]
fn image_map_has_a_browse_button_under_its_image_field() {
    let (mut a, ctx) = shading_app();
    a.shading_add(NewLayer::ImageMap);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let out = if text_at(&out, "Browse…").is_some() {
        out
    } else {
        draw(&mut a, &ctx, SIZE, vec![])
    };
    let image = text_at(&out, "Image").expect("the Image row");
    let browse = text_at(&out, "Browse…").expect("a Browse… button");
    assert!(browse.y > image.y, "under the Image field");
    let answer: crate::file_chooser::HeldAnswer = Default::default();
    a.held_panel = Some(answer);
    click(&mut a, &ctx, browse);
    assert!(
        a.choosing.is_some(),
        "the picture panel is open: {}",
        a.status
    );
}

/// #56 (Jason, 2026-11-27): adding an Image Map asks for its picture at
/// once; cancelling keeps the empty layer.
#[test]
fn adding_an_image_map_asks_for_its_picture() {
    let (mut a, ctx) = shading_app();
    let answer: crate::file_chooser::HeldAnswer = Default::default();
    a.held_panel = Some(answer.clone());
    a.shading_add(NewLayer::ImageMap);
    let layer = a.shading.selected[0];
    assert!(
        a.choosing.is_some(),
        "the picture panel opened: {}",
        a.status
    );
    *answer.borrow_mut() = Some(None);
    a.poll_choice(&ctx);
    assert!(a.choosing.is_none());
    assert!(
        a.editor.scene.shader_tree.get(layer).is_some(),
        "cancel keeps the layer"
    );
    // Other layers don't ask.
    a.held_panel = Some(Default::default());
    a.shading_add(NewLayer::Gradient);
    assert!(a.choosing.is_none());
}

/// #78 (Leo): a texture's Texture Locator tab has the item transform's
/// link buttons (UIC-56) on Position, Rotation and Size, and a click
/// cycles that group's mode.
#[test]
fn texture_locator_groups_have_link_buttons() {
    let (mut a, ctx) = shading_app();
    a.shading_add(NewLayer::ImageMap);
    a.properties_tab = crate::shading_panel::LOCATOR_TAB.into();
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    for key in ["position", "rotation", "size"] {
        let rect = a
            .field_rects
            .get(&format!("locator-{key}-link"))
            .copied()
            .unwrap_or_else(|| panic!("{key}: no link button"));
        let mode = |a: &Operandi| {
            a.link_modes
                .get(&format!("locator-{key}"))
                .copied()
                .unwrap_or_default()
        };
        assert_eq!(mode(&a), crate::link_mode::LinkMode::Independent);
        click(&mut a, &ctx, rect.center());
        assert_eq!(mode(&a), crate::link_mode::LinkMode::Copy, "{key}");
    }
}

/// A box with polygon 0 tagged "original mat" (Set Material), and the
/// ids of its Material Group and `<tag> Material` layer.
fn tagged_box(a: &mut Operandi) -> (NodeId, NodeId) {
    a.run(Command::Mode(operandi_core::Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    a.run(Command::SetMaterial(operandi_core::MaterialAssignment {
        name: "original mat".into(),
        expected: None,
        material: Some(operandi_core::Material::default()),
    }));
    let id = |name: &str| {
        a.editor
            .scene
            .shader_tree
            .nodes
            .iter()
            .find(|n| n.name == name)
            .unwrap()
            .id
    };
    (id("original mat"), id("original mat Material"))
}

/// #299 (Jason's review): Rename… in the tree changes only the label; the
/// polygons keep their tag and the group keeps masking it.
#[test]
fn renaming_a_material_group_changes_only_its_label() {
    let mut a = box_app();
    let (group, _) = tagged_box(&mut a);
    a.rename_layer(group, "renamed mat".into());
    assert_eq!(
        a.editor.scene.shader_tree.get(group).unwrap().name,
        "renamed mat"
    );
    let mesh = &a.editor.scene.active().unwrap().mesh;
    assert_eq!(mesh.faces[0].material, "original mat");
    assert!(
        a.editor
            .scene
            .shader_tree
            .material_for_tag("original mat")
            .is_some()
    );
}

/// #299: Rename Material… (provisional: a Material Group's right-click
/// menu) asks for a name and renames the material everywhere, one step.
#[test]
fn rename_material_dialog_renames_the_material() {
    let (mut a, ctx) = shading_app();
    let (group, layer) = tagged_box(&mut a);
    let steps = a.editor.history.undo.len();
    a.open_rename_material("original mat".into());
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let mut typing = vec![key(Key::End)];
    typing.extend((0.."original mat".len()).map(|_| key(Key::Backspace)));
    typing.push(Event::Text("renamed mat".into()));
    draw(&mut a, &ctx, SIZE, typing);
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    }
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.shading.rename_material.is_none(), "{}", a.status);
    let mesh = &a.editor.scene.active().unwrap().mesh;
    assert_eq!(mesh.faces[0].material, "renamed mat", "{}", a.status);
    let tree = &a.editor.scene.shader_tree;
    assert_eq!(tree.get(group).unwrap().name, "renamed mat");
    assert_eq!(tree.get(layer).unwrap().name, "renamed mat Material");
    assert_eq!(a.editor.history.undo.len(), steps + 1);
}

/// #279: a light under the Shader Tree's Lights section selects that light
/// on a click (Shift extends, Ctrl toggles), as an Environment row does,
/// and its row shows selected while the light is.
#[test]
fn a_click_on_a_light_row_selects_the_light() {
    use crate::materials::shading_panel::ShaderKey;
    use crate::tree_list::{ClickHow, Selected};
    let mut a = box_app();
    a.execute("item.create light.directional");
    a.execute("item.create light.directional");
    let lights: Vec<u64> = a
        .editor
        .scene
        .items
        .iter()
        .filter(|i| i.light.is_some())
        .map(|i| i.id)
        .collect();
    assert!(lights.len() >= 2, "{lights:?}");
    a.shading.open_sections.insert("Lights");
    let row = |a: &Operandi, id: u64| {
        a.shading_tree_rows()
            .into_iter()
            .find(|r| r.key == ShaderKey::Light(id))
            .unwrap_or_else(|| panic!("no row for light {id}"))
    };
    a.run(Command::SelectItem(None));
    assert_eq!(row(&a, lights[0]).selected, Selected::No);
    a.click_light_row(lights[0], ClickHow::Only);
    assert_eq!(a.editor.scene.selected_items(), vec![lights[0]]);
    assert_eq!(row(&a, lights[0]).selected, Selected::Primary);
    a.click_light_row(lights[1], ClickHow::Toggle);
    assert_eq!(a.editor.scene.selected_items().len(), 2);
    assert_eq!(row(&a, lights[1]).selected, Selected::Yes);
    // A plain click selects that light alone.
    a.click_light_row(lights[1], ClickHow::Only);
    assert_eq!(a.editor.scene.selected_items(), vec![lights[1]]);
}

/// #279: with the Shader Tree in front, a light clicked in its Lights
/// section shows the light's own Properties tabs, as the Items list does;
/// a layer clicked after it takes Properties back.
#[test]
fn a_light_clicked_in_the_shader_tree_shows_its_properties() {
    use crate::item_common_ui::DISPLAY_TAB;
    use crate::tree_list::ClickHow;
    let mut a = box_app();
    a.execute("item.create light.directional");
    let light = a
        .editor
        .scene
        .items
        .iter()
        .find(|i| i.light.is_some())
        .unwrap()
        .id;
    a.upper_frame.show_page(1);
    assert!(a.shading_tab());
    a.click_light_row(light, ClickHow::Only);
    assert!(a.shading_light_selected());
    let tabs = a.property_tabs();
    assert!(tabs.contains(&DISPLAY_TAB), "{tabs:?}");
    a.shading.selected = vec![1];
    assert!(!a.shading_light_selected());
    assert_eq!(
        a.property_tabs(),
        vec!["Render Output", "User Channels", "Tags"]
    );
}

#[test]
fn rename_material_menu_offers_mask_only_tags_and_escape_cancels() {
    let (mut a, ctx) = shading_app();
    let id = a.editor.scene.shader_tree.next_id;
    a.run(Command::ShaderTree(ShaderTreeEdit::AddGroup {
        tag_type: operandi_core::shader_tree::TagType::Material,
        tag: "Only a mask".into(),
        selected: None,
    }));
    let before = a.editor.scene.clone();
    let steps = a.editor.history.undo.len();
    draw(&mut a, &ctx, SIZE, vec![]);
    let pos = a.shading.row_rects[&id][1].center();
    let right = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(pos), right(true)],
    );
    draw(&mut a, &ctx, SIZE, vec![right(false)]);
    let output = draw(&mut a, &ctx, SIZE, vec![]);
    click(
        &mut a,
        &ctx,
        text_at(&output, "Rename Material…").expect("material mask menu"),
    );
    assert!(a.shading.rename_material.is_some());
    draw(&mut a, &ctx, SIZE, vec![key(Key::Escape)]);
    assert!(a.shading.rename_material.is_none());
    assert_eq!(a.editor.scene, before);
    assert_eq!(a.editor.history.undo.len(), steps);
}

#[test]
fn rename_material_records_the_final_field_value_for_replay() {
    let (mut a, ctx) = shading_app();
    tagged_box(&mut a);
    let mut replay = a.editor.clone();
    a.open_rename_material("original mat".into());
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let mut events = vec![key(Key::End)];
    events.extend((0.."original mat".len()).map(|_| key(Key::Backspace)));
    let new = r#"Paint "B" {north"#;
    events.extend([Event::Text(new.into()), key(Key::Enter)]);
    draw(&mut a, &ctx, SIZE, events);
    if a.shading.rename_material.is_some() {
        draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    }
    assert!(a.shading.rename_material.is_none(), "{}", a.status);
    assert_eq!(a.editor.scene.active().unwrap().mesh.faces[0].material, new);
    let record = a.history.log.records.back().unwrap();
    assert!(record.ok, "{}", record.message);
    assert_eq!(record.source, operandi_core::Source::Menu);
    assert_eq!(
        a.editor
            .history
            .undo
            .last()
            .unwrap()
            .records
            .0
            .last()
            .unwrap()
            .line,
        record.line
    );
    operandi_core::command_line::run_line(&mut replay, &record.line)
        .unwrap()
        .unwrap();
    assert_eq!(replay.scene, a.editor.scene);
}

#[test]
fn a_busy_editor_records_a_refused_rename_as_a_failure() {
    let (mut a, _) = shading_app();
    tagged_box(&mut a);
    a.run(Command::BeginSelection);
    let before = a.editor.scene.clone();
    let err = a
        .execute_reporting(
            operandi_core::Source::Menu,
            "operandi.material.rename old:{original mat} new:Paint",
        )
        .unwrap_err();
    assert!(!err.is_empty());
    assert!(!a.history.log.records.back().unwrap().ok);
    assert_eq!(a.editor.scene, before);
}

#[test]
fn a_replacement_document_closes_the_old_material_dialog() {
    let (mut a, ctx) = shading_app();
    tagged_box(&mut a);
    a.open_rename_material("original mat".into());
    let before = a.editor.scene.clone();
    a.editor = Editor {
        scene: before.clone(),
        ..Default::default()
    };
    draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    assert!(a.shading.rename_material.is_none());
    assert_eq!(a.editor.scene, before);
    assert!(a.editor.history.undo.is_empty());
}

/// #1121: dragging Name's divider left moves the B column left (UIC-41),
/// with Effect taking the width Name gave up, instead of B staying where
/// the panel's width put it.
#[test]
fn the_blend_column_moves_left_when_names_divider_is_dragged() {
    let (mut a, ctx) = shading_app();
    let name = a.shading.tree.dividers[1];
    let before = a.shading.tree.dividers.clone();
    let y = a.shading.tree.header_y.center();
    let from = pos2(name, y);
    let to = pos2(name - 60., y);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(from, true, Modifiers::NONE)],
    );
    for step in 1..=4 {
        let at = from.lerp(to, step as f32 / 4.);
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(to, false, Modifiers::NONE)],
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    let after = &a.shading.tree.dividers;
    assert!(
        after[1] < before[1] - 40.,
        "B starts further left: {before:?} -> {after:?}"
    );
    // B and % keep their widths; Effect takes the rest.
    assert!(((after[2] - after[1]) - (before[2] - before[1])).abs() < 0.5);
    assert!(((after[3] - after[2]) - (before[3] - before[2])).abs() < 0.5);
}

/// #1123 (EC-09): Material and Group rows show a fixed "(all)" with no
/// menu, even under a group masked to one tag; texture layers keep their
/// Effect menu.
#[test]
fn material_and_group_rows_show_a_fixed_all_effect() {
    use crate::materials::shading_panel::effect_cell_text;
    let mut a = box_app();
    let (group, material) = tagged_box(&mut a);
    let tree = &a.editor.scene.shader_tree;
    for id in [group, material] {
        let node = tree.get(id).unwrap();
        assert_eq!(effect_cell_text(tree, node), ("(all)".into(), false));
    }
    let texture = tree
        .nodes
        .iter()
        .find(|n| matches!(n.kind, NodeKind::Texture(_) | NodeKind::Shader(_)))
        .unwrap();
    let (label, menu) = effect_cell_text(tree, texture);
    assert!(menu);
    assert_eq!(label, tree.effect_label(texture));
}

/// Every text drawn this frame.
fn drawn_texts(out: &egui::FullOutput) -> Vec<String> {
    out.shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.job.text.clone()),
            _ => None,
        })
        .collect()
}

/// RS-T03/T05: a Render Output shows the rows its Effect uses and hides
/// the rest; settings nothing renders (Contours, Occlusion Rays, Maximum
/// Motion, a per-output denoiser) are never shown.
#[test]
fn render_output_rows_follow_the_effect() {
    use operandi_core::shader_tree::OutputEffect;
    let tall = vec2(1440., 3000.);
    let (mut a, ctx) = shading_app();
    let final_color = a
        .editor
        .scene
        .shader_tree
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::RenderOutput(OutputEffect::FinalColor))
        .unwrap()
        .id;
    a.shading.selected = vec![final_color];
    draw(&mut a, &ctx, tall, vec![]);
    let texts = drawn_texts(&draw(&mut a, &ctx, tall, vec![]));
    let has = |t: &[String], s: &str| t.iter().any(|x| x == s);
    for row in [
        "Denoising",
        "Exposure Control",
        "Tone Map Type",
        "Vignette Amount",
        "Gamma",
    ] {
        assert!(has(&texts, row), "Final Color lacks {row}");
    }
    for row in [
        "Contours",
        "Occlusion Rays",
        "Maximum Motion",
        "Maximum Depth",
        "Cryptomatte Type",
        "Light Path Expression",
    ] {
        assert!(!has(&texts, row), "Final Color shows {row}");
    }
    let tree = &mut a.editor.scene.shader_tree;
    let k = tree.nodes.iter().position(|n| n.id == final_color).unwrap();
    tree.nodes[k].kind = NodeKind::RenderOutput(OutputEffect::Depth);
    draw(&mut a, &ctx, tall, vec![]);
    let texts = drawn_texts(&draw(&mut a, &ctx, tall, vec![]));
    assert!(has(&texts, "Maximum Depth"), "Depth lacks Maximum Depth");
    assert!(!has(&texts, "Denoising"), "only Final Color has Denoising");
}

#[test]
fn shader_file_drop_adds_images_inside_a_material_group_in_one_step() {
    use operandi_core::ShaderTreeEdit;
    use operandi_core::shader_tree::{TextureEffect, TextureSource};

    let (mut a, ctx) = shading_app();
    let group = a.editor.scene.shader_tree.next_id;
    a.run(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::Group,
        selected: None,
    }));
    let material = a.editor.scene.shader_tree.next_id;
    a.run(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::Material,
        selected: Some(group),
    }));
    a.shading.collapsed_for_test(group);
    a.shading.selected = vec![4];
    let selected_items = a.editor.scene.selection.clone();
    draw(&mut a, &ctx, SIZE, vec![]);
    let at = a.shading.row_rects[&group][1].center();
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events: vec![Event::PointerMoved(at)],
            hovered_files: vec![egui::HoveredFile::default()],
            ..Default::default()
        },
        |ctx| a.compose(ctx),
    );
    assert!(matches!(
        a.shading.file_drop,
        Some(crate::materials::shading_panel::FileDrop::Insert(drop))
            if drop.parent == Some(group) && drop.index == 0
    ));
    let dir = std::env::temp_dir().join(format!("operandi-shader-drop-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let paths: Vec<_> = ["first.png", "second.png", "skip.txt"]
        .map(|name| dir.join(name))
        .into();
    for path in &paths[..2] {
        image::RgbImage::new(2, 2).save(path).unwrap();
    }
    std::fs::write(&paths[2], "not an image").unwrap();
    let before = a.editor.scene.clone();
    let undo = a.editor.history.undo.len();
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events: vec![Event::PointerMoved(at)],
            dropped_files: paths
                .iter()
                .cloned()
                .map(|path| egui::DroppedFile {
                    path: Some(path),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        },
        |ctx| a.compose(ctx),
    );

    let scene = &a.editor.scene;
    let layers: Vec<_> = scene.shader_tree.children(Some(group)).collect();
    assert_eq!(layers.len(), 3, "{}", a.status);
    assert_eq!(layers[2].id, material);
    for (layer, path) in layers[..2].iter().zip(&paths) {
        assert!(layer.layer.enable);
        // #1743 (MIT-09): named after the picture.
        let stem = path.file_stem().unwrap().to_str().unwrap();
        assert_eq!(layer.name, format!("{stem} (Image)"));
        let NodeKind::Texture(texture) = &layer.kind else {
            panic!("expected a texture layer");
        };
        assert_eq!(texture.effect, TextureEffect::DiffuseColor);
        assert!(texture.locator.is_some());
        let TextureSource::ImageMap {
            image: Some(id), ..
        } = texture.source
        else {
            panic!("expected a linked Image Map");
        };
        assert!(scene.images.iter().any(|i| {
            i.id == id
                && i.path
                    .ends_with(path.file_name().unwrap().to_str().unwrap())
        }));
    }
    assert!(!a.shading.is_collapsed(group));
    assert_eq!(a.shading.selected, [4]);
    assert_eq!(scene.selection, selected_items);
    assert!(a.status.contains("Skipped") && a.status.contains("skip.txt"));
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    let after = a.editor.scene.clone();
    a.run(Command::Undo);
    assert_eq!(a.editor.scene, before);
    a.run(Command::Redo);
    assert_eq!(a.editor.scene, after);

    // A Material is a leaf. Its center inserts directly above it, inside
    // the enclosing group, even in the lower half of its center band.
    draw(&mut a, &ctx, SIZE, vec![]);
    let row = a.shading.row_rects[&material][1];
    let at = row.center() + vec2(0., row.height() * 0.1);
    let added = a.editor.scene.shader_tree.next_id;
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events: vec![Event::PointerMoved(at)],
            dropped_files: vec![egui::DroppedFile {
                path: Some(paths[0].clone()),
                ..Default::default()
            }],
            ..Default::default()
        },
        |ctx| a.compose(ctx),
    );
    let children: Vec<_> = a
        .editor
        .scene
        .shader_tree
        .children(Some(group))
        .map(|node| node.id)
        .collect();
    assert_eq!(children.len(), 4, "{}", a.status);
    assert_eq!(&children[2..], &[added, material]);
    std::fs::remove_dir_all(dir).unwrap();
}
