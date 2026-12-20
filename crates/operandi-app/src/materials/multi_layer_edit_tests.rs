//! Several selected Shader Tree layers edited at once (MLE-01..12,
//! UIC-118): "(mixed)" where they differ, one edit writes all, one undo.
use crate::tests::{box_app, draw, key, pointer};
use crate::*;
use operandi_core::procedural::ProceduralKind;
use operandi_core::shader_tree::{Channel, NewLayer, Node, NodeId, NodeKind, ShaderTreeEdit};

/// Tall enough that every row of three layers' sections fits.
const SIZE: Vec2 = vec2(1440., 2400.);
const MIXED: &str = crate::value_display::MIXED;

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

/// A new top-level layer.
fn add(a: &mut Operandi, layer: NewLayer) -> NodeId {
    a.shading.selected.clear();
    a.shading_add(layer);
    a.shading.selected[0]
}

fn layer(a: &Operandi, id: NodeId) -> Node {
    a.editor.scene.shader_tree.get(id).unwrap().clone()
}

fn edit(a: &mut Operandi, id: NodeId, f: impl FnOnce(&mut Node)) {
    let mut node = layer(a, id);
    f(&mut node);
    assert!(a.run_ok(Command::ShaderTree(ShaderTreeEdit::Replace {
        node,
        continuing: false,
    })));
}

fn select(a: &mut Operandi, ctx: &Context, ids: &[NodeId]) -> egui::FullOutput {
    a.shading.selected = ids.to_vec();
    draw(a, ctx, SIZE, vec![]);
    draw(a, ctx, SIZE, vec![])
}

/// Every text drawn this frame with its centre.
fn texts(out: &egui::FullOutput) -> Vec<(String, Pos2)> {
    fn walk(shape: &egui::Shape, out: &mut Vec<(String, Pos2)>) {
        match shape {
            egui::Shape::Text(t) => out.push((
                t.galley.text().to_owned(),
                t.pos + t.galley.rect.center().to_vec2(),
            )),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for c in &out.shapes {
        walk(&c.shape, &mut found);
    }
    found
}

/// Where row `label`'s text was drawn in Properties (the rightmost such
/// text: the tree's own columns sit to the left).
fn label_at(out: &egui::FullOutput, label: &str) -> Pos2 {
    texts(out)
        .into_iter()
        .filter(|(t, _)| t == label)
        .map(|(_, p)| p)
        .max_by(|a, b| a.x.total_cmp(&b.x))
        .unwrap_or_else(|| panic!("no {label}: {:?}", texts(out)))
}

/// The text shown in the field of row `label`: the text right of the
/// label on its line.
fn field_text(out: &egui::FullOutput, label: &str) -> (String, Pos2) {
    let at = label_at(out, label);
    texts(out)
        .into_iter()
        .filter(|(t, p)| (p.y - at.y).abs() < 4. && p.x > at.x && !t.is_empty())
        .min_by(|a, b| a.1.x.total_cmp(&b.1.x))
        .unwrap_or_else(|| panic!("no field on {label}"))
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) -> egui::FullOutput {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(
        a,
        ctx,
        SIZE,
        vec![
            pointer(at, true, Modifiers::NONE),
            pointer(at, false, Modifiers::NONE),
        ],
    );
    draw(a, ctx, SIZE, vec![])
}

/// Click a number field, replace its text with `new` and press Return.
fn type_into(a: &mut Operandi, ctx: &Context, at: Pos2, new: &str) {
    click(a, ctx, at);
    let mut events = vec![key(Key::End)];
    events.extend((0..24).map(|_| key(Key::Backspace)));
    events.push(Event::Text(new.into()));
    draw(a, ctx, SIZE, events);
    draw(a, ctx, SIZE, vec![key(Key::Enter)]);
    draw(a, ctx, SIZE, vec![]);
}

fn locator_of(a: &Operandi, id: NodeId) -> u64 {
    let NodeKind::Texture(t) = &layer(a, id).kind else {
        panic!("not a texture")
    };
    t.locator.unwrap()
}

fn repeat_u(a: &Operandi, id: NodeId) -> f64 {
    a.editor
        .scene
        .texture_locator(locator_of(a, id))
        .unwrap()
        .repeat[0]
}

#[test]
fn locator_tab_repeat_shows_mixed_and_typing_sets_both_in_one_step() {
    // MLE-08 / MLE-05, the spec's first test.
    let (mut a, ctx) = shading_app();
    let first = add(&mut a, NewLayer::ImageMap);
    let second = add(&mut a, NewLayer::ImageMap);
    let locator = locator_of(&a, second);
    assert_ne!(locator_of(&a, first), locator);
    let item = a.editor.scene.item(locator).unwrap();
    let mut settings = item.texture_locator().unwrap().clone();
    settings.repeat[0] = 3.;
    let transform = item.transform.clone();
    assert!(a.run_ok(Command::ShaderTree(ShaderTreeEdit::SetLocator {
        locator,
        settings: Box::new(settings),
        transform,
        continuing: false,
    })));
    a.shading.layer_tab = crate::shading_panel::LayerTab::TextureLocator;
    let out = select(&mut a, &ctx, &[first, second]);
    let (shown, at) = field_text(&out, "Repeat U");
    assert_eq!(shown, MIXED);
    // Repeat V is the same on both.
    assert_ne!(field_text(&out, "Repeat V").0, MIXED);
    type_into(&mut a, &ctx, at, "4");
    assert_eq!((repeat_u(&a, first), repeat_u(&a, second)), (4., 4.));
    a.run(Command::Undo);
    assert_eq!((repeat_u(&a, first), repeat_u(&a, second)), (1., 3.));
}

/// Two Image Maps and a Noise, Opacity 40 / 70 / 70 %.
fn three_layers(a: &mut Operandi) -> [NodeId; 3] {
    let image = add(a, NewLayer::ImageMap);
    let other = add(a, NewLayer::ImageMap);
    let noise = add(a, NewLayer::Procedural(ProceduralKind::Noise));
    edit(a, image, |n| n.layer.opacity = 0.4);
    edit(a, other, |n| n.layer.opacity = 0.7);
    edit(a, noise, |n| n.layer.opacity = 0.7);
    [image, other, noise]
}

#[test]
fn shared_block_once_then_a_section_per_type() {
    // MLE-02/03/04.
    let (mut a, ctx) = shading_app();
    let [image, other, noise] = three_layers(&mut a);
    let out = select(&mut a, &ctx, &[image, other, noise]);
    let drawn = texts(&out);
    let count = |want: &str| drawn.iter().filter(|(t, _)| t == want).count();
    // One Opacity row, reading (mixed); one section per type.
    assert_eq!(count("Opacity"), 1, "{drawn:?}");
    assert_eq!(field_text(&out, "Opacity").0, MIXED);
    assert!(count("Image Map") >= 1 && count("Noise") >= 1, "{drawn:?}");
    // A Noise-only row edits the Noise alone (MLE-03).
    let images = (layer(&a, image), layer(&a, other));
    let flow = label_at(&out, "Flow Noise");
    click(&mut a, &ctx, flow);
    let NodeKind::Texture(t) = &layer(&a, noise).kind else {
        panic!()
    };
    assert!(matches!(
        &t.source,
        operandi_core::shader_tree::TextureSource::Procedural(p)
            if matches!(&p.pattern, operandi_core::procedural::Pattern::Noise(n) if n.flow)
    ));
    assert_eq!((layer(&a, image), layer(&a, other)), images);
}

#[test]
fn typing_over_mixed_sets_every_layer_even_to_the_shown_layers_value() {
    // MLE-05: 40 / 70 / 70 -> typed 70 -> all 70 (the last selected
    // already had 70), one undo step.
    let (mut a, ctx) = shading_app();
    let ids = three_layers(&mut a);
    let out = select(&mut a, &ctx, &ids);
    let (_, at) = field_text(&out, "Opacity");
    type_into(&mut a, &ctx, at, "70");
    let opacity = |a: &Operandi| ids.map(|id| layer(a, id).layer.opacity);
    assert_eq!(opacity(&a), [0.7; 3]);
    a.run(Command::Undo);
    assert_eq!(opacity(&a), [0.4, 0.7, 0.7]);
}

#[test]
fn a_mixed_number_field_is_typed_only() {
    // MLE-Q2 not measured: dragging a "(mixed)" field changes nothing.
    let (mut a, ctx) = shading_app();
    let ids = three_layers(&mut a);
    let out = select(&mut a, &ctx, &ids);
    let (_, at) = field_text(&out, "Opacity");
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    for k in 1..=6 {
        let p = at + vec2(k as f32 * 15., 0.);
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    let end = at + vec2(90., 0.);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(end, false, Modifiers::NONE)],
    );
    assert_eq!(ids.map(|id| layer(&a, id).layer.opacity), [0.4, 0.7, 0.7]);
}

#[test]
fn mixed_checkbox_turns_all_on_and_mixed_popup_sets_all() {
    // MLE-07 and MLE-06.
    use operandi_core::shader_tree::BlendMode;
    let (mut a, ctx) = shading_app();
    let ids = three_layers(&mut a);
    edit(&mut a, ids[0], |n| n.layer.invert = true);
    edit(&mut a, ids[1], |n| n.layer.blend = BlendMode::Multiply);
    let out = select(&mut a, &ctx, &ids);
    click(&mut a, &ctx, label_at(&out, "Invert"));
    assert_eq!(ids.map(|id| layer(&a, id).layer.invert), [true; 3]);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let (shown, at) = field_text(&out, "Blend Mode");
    assert_eq!(shown, MIXED);
    let out = click(&mut a, &ctx, at);
    // The open list: pick Normal, the value the last selected layer has.
    let normal = texts(&out)
        .into_iter()
        .filter(|(t, p)| t == "Normal" && p.y > at.y)
        .map(|(_, p)| p)
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .expect("the Blend Mode list is open");
    click(&mut a, &ctx, normal);
    assert_eq!(
        ids.map(|id| layer(&a, id).layer.blend),
        [BlendMode::Normal; 3]
    );
}

#[test]
fn a_colour_differing_in_one_component_shows_mixed_as_a_whole() {
    // MLE-04: the swatch turns into a checker and each number reads "...".
    let (mut a, ctx) = shading_app();
    let first = add(&mut a, NewLayer::Procedural(ProceduralKind::Checker));
    let second = add(&mut a, NewLayer::Procedural(ProceduralKind::Checker));
    let out = select(&mut a, &ctx, &[first, second]);
    let dots = |out: &egui::FullOutput| texts(out).iter().filter(|(t, _)| t == "...").count();
    assert_eq!(dots(&out), 0, "the same colours show their numbers");
    edit(&mut a, first, |n| {
        if let Some((_, Channel::Color(c))) = n
            .channels()
            .into_iter()
            .find(|(_, c)| matches!(c, Channel::Color(_)))
        {
            c[0] = 0.123;
        }
    });
    let out = select(&mut a, &ctx, &[first, second]);
    assert!(dots(&out) >= 3, "{:?}", texts(&out));
}

#[test]
fn one_layer_selected_shows_no_sections_and_no_mixed() {
    // The single-layer Properties stay as they were.
    let (mut a, ctx) = shading_app();
    let [image, ..] = three_layers(&mut a);
    let out = select(&mut a, &ctx, &[image]);
    assert!(!texts(&out).iter().any(|(t, _)| t == MIXED));
    assert_ne!(field_text(&out, "Opacity").0, MIXED);
}
