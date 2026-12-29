//! Shading tab: shared widgets and helpers (icons, thumbnails, channel fields).
use super::gang;
use super::*;

/// A layer's type icon (generator batch 19b, in place of letter badges).
pub(crate) fn type_icon(node: &Node) -> crate::icons::Icon {
    use crate::icons::Icon;
    match &node.kind {
        NodeKind::RenderOutput(_) => Icon::TreeOutput,
        NodeKind::Shader(_) => Icon::TreeShader,
        NodeKind::Material(_) => Icon::TreeMaterial,
        NodeKind::Group(_) => Icon::TreeGroup,
        NodeKind::Folder if node.extras.reference.is_some() => Icon::TreeReference,
        NodeKind::Folder => Icon::TreeFolder,
        NodeKind::Texture(_) => Icon::TreeTexture,
        NodeKind::NodeMaterial(_) => Icon::TreeNodeMaterial,
    }
}

/// A procedural layer's choices that aren't plain channels: its type, and
/// for Noise the number of octaves and Flow Noise.
pub(super) fn procedural_type_rows(ui: &mut Ui, p: &mut operandi_core::procedural::Procedural) {
    use operandi_core::procedural::{
        CellularType, CheckerType, DotsType, GridType, MAX_OCTAVES, MAX_SOURCES, Pattern,
    };
    match &mut p.pattern {
        Pattern::Checker { kind, .. } => {
            gang::field::<Node, _>(|n| match procedural_pattern(n)? {
                Pattern::Checker { kind, .. } => Some(kind),
                _ => None,
            });
            crate::option_row::field_row(ui, "Type", |ui| {
                enum_combo(ui, "procedural-type", CheckerType::ALL, kind, |k| k.label());
            });
        }
        Pattern::Grid { kind, .. } => {
            gang::field::<Node, _>(|n| match procedural_pattern(n)? {
                Pattern::Grid { kind, .. } => Some(kind),
                _ => None,
            });
            crate::option_row::field_row(ui, "Type", |ui| {
                enum_combo(ui, "procedural-type", GridType::ALL, kind, |k| k.label());
            });
        }
        Pattern::Dots { kind, .. } => {
            gang::field::<Node, _>(|n| match procedural_pattern(n)? {
                Pattern::Dots { kind, .. } => Some(kind),
                _ => None,
            });
            crate::option_row::field_row(ui, "Type", |ui| {
                enum_combo(ui, "procedural-type", DotsType::ALL, kind, |k| k.label());
            });
        }
        Pattern::Noise(n) => noise_rows(ui, n),
        Pattern::Cellular {
            kind, frequencies, ..
        } => {
            gang::field::<Node, _>(|n| match procedural_pattern(n)? {
                Pattern::Cellular { kind, .. } => Some(kind),
                _ => None,
            });
            crate::option_row::field_row(ui, "Type", |ui| {
                enum_combo(ui, "procedural-type", CellularType::ALL, kind, |k| {
                    k.label()
                });
            });
            gang::field::<Node, _>(|n| match procedural_pattern(n)? {
                Pattern::Cellular { frequencies, .. } => Some(frequencies),
                _ => None,
            });
            crate::option_row::field_row(ui, "Frequencies", |ui| {
                ui.add(
                    crate::numeric_tab::DragValue::new(frequencies)
                        .range(1..=MAX_OCTAVES)
                        .speed(0.05),
                );
            });
        }
        Pattern::Ripples { sources, .. } => {
            gang::field::<Node, _>(|n| match procedural_pattern(n)? {
                Pattern::Ripples { sources, .. } => Some(sources),
                _ => None,
            });
            crate::option_row::field_row(ui, "Sources", |ui| {
                ui.add(
                    crate::numeric_tab::DragValue::new(sources)
                        .range(1..=MAX_SOURCES)
                        .speed(0.1),
                );
            });
        }
        Pattern::Poisson {
            kind,
            level,
            frequencies,
            solid,
            profile_gradient,
            ..
        } => {
            gang::field::<Node, _>(|n| match procedural_pattern(n)? {
                Pattern::Poisson { kind, .. } => Some(kind),
                _ => None,
            });
            crate::option_row::field_row(ui, "Type", |ui| {
                enum_combo(ui, "procedural-type", CellularType::ALL, kind, |k| {
                    k.label()
                });
            });
            gang::field::<Node, _>(|n| match procedural_pattern(n)? {
                Pattern::Poisson { level, .. } => Some(level),
                _ => None,
            });
            crate::option_row::field_row(ui, "Level", |ui| {
                ui.add(
                    crate::numeric_tab::DragValue::new(level)
                        .range(1..=operandi_core::procedural::MAX_LEVEL)
                        .speed(0.05),
                );
            });
            gang::field::<Node, _>(|n| match procedural_pattern(n)? {
                Pattern::Poisson { frequencies, .. } => Some(frequencies),
                _ => None,
            });
            crate::option_row::field_row(ui, "Frequencies", |ui| {
                ui.add(
                    crate::numeric_tab::DragValue::new(frequencies)
                        .range(1..=MAX_OCTAVES)
                        .speed(0.05),
                );
            });
            gang::field::<Node, _>(|n| match procedural_pattern(n)? {
                Pattern::Poisson { solid, .. } => Some(solid),
                _ => None,
            });
            crate::option_row::check(ui, "Solid 3D Cells", solid);
            gang::field::<Node, _>(|n| match procedural_pattern(n)? {
                Pattern::Poisson {
                    profile_gradient, ..
                } => Some(profile_gradient),
                _ => None,
            });
            crate::option_row::check(ui, "Use Profile Gradient", profile_gradient);
        }
        Pattern::Wood { .. } | Pattern::Weave { .. } | Pattern::Gabor { .. } => {}
    }
}

/// A Noise layer's Type, Frequencies and Flow Noise.
fn noise_rows(ui: &mut Ui, n: &mut operandi_core::procedural::NoiseSettings) {
    use operandi_core::procedural::{MAX_OCTAVES, NoiseType, Pattern};
    gang::field::<Node, _>(|n| match procedural_pattern(n)? {
        Pattern::Noise(n) => Some(&mut n.kind),
        _ => None,
    });
    crate::option_row::field_row(ui, "Type", |ui| {
        enum_combo(ui, "procedural-type", NoiseType::ALL, &mut n.kind, |k| {
            k.label()
        });
    });
    ui.gated_ui(
        crate::unavailable::unless(
            n.kind != NoiseType::Simple,
            "Simple noise has one frequency; choose another Type",
        ),
        |ui| {
            gang::field::<Node, _>(|n| match procedural_pattern(n)? {
                Pattern::Noise(n) => Some(&mut n.frequencies),
                _ => None,
            });
            crate::option_row::field_row(ui, "Frequencies", |ui| {
                ui.add(
                    crate::numeric_tab::DragValue::new(&mut n.frequencies)
                        .range(1..=MAX_OCTAVES)
                        .speed(0.05),
                );
            });
        },
    );
    gang::field::<Node, _>(|n| match procedural_pattern(n)? {
        Pattern::Noise(n) => Some(&mut n.flow),
        _ => None,
    });
    crate::option_row::check(ui, "Flow Noise", &mut n.flow);
}

/// A procedural texture layer's pattern.
fn procedural_pattern(n: &mut Node) -> Option<&mut operandi_core::procedural::Pattern> {
    match &mut n.kind {
        NodeKind::Texture(t) => match &mut t.source {
            operandi_core::shader_tree::TextureSource::Procedural(p) => Some(&mut p.pattern),
            _ => None,
        },
        _ => None,
    }
}

/// The B column is narrow: blank for Normal (Q-30), else a short name.
pub(super) fn short_blend(mode: BlendMode) -> &'static str {
    match mode {
        BlendMode::Normal => "",
        BlendMode::Add => "Add",
        BlendMode::Subtract => "Sub",
        BlendMode::Difference => "Diff",
        BlendMode::NormalMultiply => "NMul",
        BlendMode::Divide => "Div",
        BlendMode::Multiply => "Mul",
        BlendMode::Screen => "Scr",
        BlendMode::Overlay => "Ovr",
        BlendMode::SoftLight => "Soft",
        BlendMode::HardLight => "Hard",
        BlendMode::Lighten => "Ltn",
        BlendMode::Darken => "Drk",
        BlendMode::ColorDodge => "Dodg",
        BlendMode::ColorBurn => "Burn",
        BlendMode::NormalMapBlend => "NMap",
    }
}

/// The Effect menu for one row; returns the edited layer when one is picked.
pub(super) fn effect_menu(
    ui: &mut Ui,
    node: &Node,
    inputs: &[operandi_core::node_graph::Exposed],
) -> Option<Node> {
    let mut edited = node.clone();
    match &mut edited.kind {
        NodeKind::Texture(t) => {
            for (section, effects) in TextureEffect::MENU {
                ui.menu_button(*section, |ui| {
                    for &e in *effects {
                        let on = t.node_input.is_none() && t.effect == e;
                        if ui.selectable_label(on, e.label()).clicked() {
                            t.effect = e;
                            t.node_input = None;
                        }
                    }
                });
            }
            // NM-13: the exposed inputs of the Node Materials below.
            if !inputs.is_empty() {
                ui.menu_button("Node Inputs", |ui| {
                    for e in inputs {
                        let on =
                            t.node_input.as_deref().map(String::as_str) == Some(e.name.as_str());
                        if ui.selectable_label(on, &e.name).clicked() {
                            t.node_input = Some(Box::new(e.name.clone()));
                        }
                    }
                });
            } else if let Some(name) = &t.node_input {
                ui.separator();
                ui.weak(format!("Drives “{name}”: no Node Material below has it"));
            }
        }
        NodeKind::Shader(s) => {
            for &e in ShaderEffect::ALL {
                if ui.selectable_label(s.effect == e, e.label()).clicked() {
                    s.effect = e;
                }
            }
        }
        NodeKind::RenderOutput(effect) => {
            for &e in OutputEffect::ALL {
                if ui.selectable_label(*effect == e, e.label()).clicked() {
                    *effect = e;
                }
            }
        }
        _ => {}
    }
    (edited != *node).then_some(edited)
}

/// A Texture Locator's Rotation Order row: all six orders (TL-Q09,
/// env-texture-locator). Changing it keeps the angles (IT-PHY-01).
pub(crate) fn rotation_order_row(ui: &mut Ui, id: &str, tr: &mut operandi_core::scene::Transform) {
    use operandi_core::scene::RotationOrder;
    let mut order = tr.rotation_order();
    crate::option_row::field_row(ui, "Rotation Order", |ui| {
        enum_combo(ui, id, &RotationOrder::ALL, &mut order, |o| o.label());
    })
    .response
    .on_hover_text("The order the three angles turn in; changing it keeps the angles");
    if order != tr.rotation_order() {
        tr.set_rotation_order(order);
    }
}

/// A dropdown over `all`. While "(mixed)" (UIC-118, MLE-04/06) it shows
/// that, ticks nothing, and any pick sets every selected layer.
pub(crate) fn enum_combo<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    all: &[T],
    value: &mut T,
    label: impl Fn(T) -> &'static str,
) {
    let (mixed, layers) = crate::value_display::take_mixed_layers();
    let shown = if mixed {
        crate::value_display::MIXED
    } else {
        label(*value)
    };
    ComboBox::from_id_salt(id)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for &v in all {
                if ui
                    .selectable_label(!mixed && *value == v, label(v))
                    .clicked()
                {
                    *value = v;
                    if mixed && layers {
                        crate::value_display::note_mixed_commit();
                    }
                }
            }
        });
}

/// A 0–100% drag field over a 0–1 value. True while a drag continues.
pub(crate) fn percent(ui: &mut Ui, value: &mut f64, low: f64) -> bool {
    let response = crate::value_display::factor(ui, value, low, 1.);
    response.dragged() && !response.drag_started()
}

/// CH-Q1: a channel's value, owned, to compare with its default.
pub(super) fn channel_value(c: &Channel<'_>) -> ChannelValue {
    match c {
        Channel::Percent(v)
        | Channel::PercentIn(v, ..)
        | Channel::Distance(v)
        | Channel::Angle(v)
        | Channel::Number(v, ..) => ChannelValue::Number(**v),
        Channel::Color(c) => ChannelValue::Vector(**c),
        Channel::Bool(b) => ChannelValue::Bool(**b),
    }
}

/// Side of an image thumbnail in the Image list and field.
pub(super) const THUMB: f32 = 24.;

/// Side of the chosen image's preview under the Image field (#1743).
pub(super) const PREVIEW: f32 = 96.;

/// The chosen image's preview: a square in the field column, as wide as
/// `PREVIEW` or the column if narrower, on a row of its own with no label.
/// An empty square while the thumbnail decodes. Double-click shows the
/// image in the Image Viewer (the caller acts on the response).
pub(super) fn image_preview_row(
    ui: &mut Ui,
    thumb: Option<&egui::TextureHandle>,
) -> egui::Response {
    let (rects, _) = crate::form::rows::frame(ui, None, "");
    let side = PREVIEW.min(rects.field.width()).max(THUMB);
    let square = Rect::from_min_size(rects.field.left_top(), vec2(side, side));
    // The row frame is one line tall; the square needs the rest.
    ui.add_space((side - rects.row.height()).max(0.));
    #[cfg(test)]
    crate::ui_inventory::row_rect("Image Preview", square);
    let response = ui
        .interact(square, ui.id().with("shader-image-preview"), Sense::click())
        .on_hover_text("Double-click to show the image in the Image Viewer");
    match thumb {
        Some(t) => paint_thumb(ui.painter(), square, t),
        None => {
            ui.painter()
                .rect_filled(square, 2., ui.visuals().extreme_bg_color);
        }
    }
    response
}

/// A picture fitted into `rect`, keeping its shape.
pub(super) fn paint_thumb(painter: &egui::Painter, rect: Rect, texture: &egui::TextureHandle) {
    let size = texture.size_vec2();
    let fit = rect.width() / size.x.max(size.y).max(1.);
    let shown = Rect::from_center_size(rect.center(), size * fit);
    painter.image(
        texture.id(),
        shown,
        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
        Color32::WHITE,
    );
}

/// One entry of the Image list: its thumbnail (or an empty square while
/// it decodes) and its name. `picture`: whether the entry has one.
pub(super) fn image_choice(
    ui: &mut Ui,
    selected: bool,
    name: &str,
    thumb: Option<&egui::TextureHandle>,
    picture: bool,
) -> egui::Response {
    let width = ui.available_width().max(180.);
    let (rect, response) = ui.allocate_exact_size(vec2(width, THUMB + 4.), Sense::click());
    let visuals = ui.visuals();
    if selected {
        ui.painter()
            .rect_filled(rect, 2., visuals.selection.bg_fill);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, 2., visuals.widgets.hovered.weak_bg_fill);
    }
    let square = Rect::from_min_size(rect.min + vec2(4., 2.), vec2(THUMB, THUMB));
    match thumb {
        Some(t) => paint_thumb(ui.painter(), square, t),
        None if picture => {
            ui.painter()
                .rect_filled(square, 2., visuals.extreme_bg_color);
        }
        None => {}
    }
    let color = if selected {
        visuals.selection.stroke.color
    } else {
        visuals.text_color()
    };
    ui.painter().text(
        pos2(square.right() + 6., rect.center().y),
        egui::Align2::LEFT_CENTER,
        name,
        egui::TextStyle::Body.resolve(ui.style()),
        color,
    );
    response
}

/// A number channel's value (None for colours and switches).
pub(super) fn channel_number(c: &Channel<'_>) -> Option<f64> {
    match channel_value(c) {
        ChannelValue::Number(v) => Some(v),
        _ => None,
    }
}

/// How a preset list shows a value: as the channel's field does.
pub(super) fn preset_format(c: &Channel<'_>) -> impl Fn(f64) -> String + use<> {
    let percent = matches!(c, Channel::Percent(_) | Channel::PercentIn(..));
    move |v: f64| {
        if percent && crate::value_display::factor_is_percent() {
            trim_number(v * 100.) + " %"
        } else {
            trim_number(v)
        }
    }
}

/// Up to four decimals, trailing zeros trimmed.
pub(super) fn trim_number(v: f64) -> String {
    let text = format!("{v:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl Operandi {
    /// A scene image's thumbnail if decoded; asks for it otherwise (the
    /// preset browser's thumbnail cache: memory, then disk).
    pub(crate) fn image_thumbnail(&mut self, path: &str) -> Option<egui::TextureHandle> {
        if path.is_empty() {
            return None;
        }
        let job = crate::preset_thumbs::Job {
            key: std::path::PathBuf::from(path),
            kind: operandi_core::preset::library::EntryKind::Image,
            set: None,
            embed: false,
        };
        self.preset_browser.thumbs.get(&job)
    }

    /// The picture file of layer `id`'s image, if it has one.
    pub(crate) fn layer_image_path(&self, id: NodeId) -> Option<std::path::PathBuf> {
        let image = self.editor.scene.shader_tree.layer_image(id)?;
        let entry = self.editor.scene.images.iter().find(|i| i.id == image)?;
        (!entry.path.is_empty()).then(|| std::path::PathBuf::from(&entry.path))
    }

    /// Write the value presets (UIC-55) to the data folder.
    pub(crate) fn save_value_presets(&mut self) {
        if let Err(e) = self
            .value_presets
            .save(&self.environment.paths().value_presets())
        {
            self.status = format!("Couldn't save the value presets: {e}");
        }
    }
}

/// Put `value` back into the channel (Reset to Default).
pub(super) fn set_channel(c: Channel<'_>, value: &ChannelValue) {
    match (c, value) {
        (
            Channel::Percent(v)
            | Channel::PercentIn(v, ..)
            | Channel::Distance(v)
            | Channel::Angle(v)
            | Channel::Number(v, ..),
            ChannelValue::Number(d),
        ) => *v = *d,
        (Channel::Color(c), ChannelValue::Vector(d)) => *c = *d,
        (Channel::Bool(b), ChannelValue::Bool(d)) => *b = *d,
        _ => {}
    }
}

/// Every channel's default, by name.
pub(super) fn channel_defaults(
    channels: Vec<(&'static str, Channel<'_>)>,
) -> Vec<(&'static str, ChannelValue)> {
    channels
        .into_iter()
        .map(|(name, c)| (name, channel_value(&c)))
        .collect()
}

/// Before a channel row: its status light against its default (UIC-112).
/// Returns the default, for a Reset to Default chosen on the row.
pub(super) fn channel_light(
    defaults: &[(&'static str, ChannelValue)],
    name: &str,
    channel: &Channel<'_>,
) -> Option<ChannelValue> {
    let default = defaults
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, v)| v.clone())?;
    crate::form::rows::status(channel_value(channel) != default);
    Some(default)
}

/// One channel's widget. True while a drag continues (folds undo steps).
/// [`channel_widget`] with the units a row's name implies (UIC-90): the
/// thin film is in micrometres.
pub(super) fn channel_widget_named(ui: &mut Ui, name: &str, channel: Channel<'_>) -> bool {
    match (name, channel) {
        ("Thin Film Thickness", Channel::Number(v, lo, hi)) => {
            let response = ui.add(
                crate::numeric_tab::DragValue::new(v)
                    .range(lo..=hi)
                    .speed(0.005)
                    .max_decimals(4)
                    .suffix(" µm"),
            );
            response.dragged() && !response.drag_started()
        }
        (_, channel) => channel_widget(ui, channel),
    }
}

pub(crate) fn channel_widget(ui: &mut Ui, channel: Channel<'_>) -> bool {
    let drag =
        |ui: &mut Ui, value: &mut f64, range: std::ops::RangeInclusive<f64>, speed, suffix| {
            let field = crate::numeric_tab::DragValue::new(value)
                .range(range)
                .speed(speed)
                .max_decimals(4);
            let response = ui.add(field.suffix(suffix));
            response.dragged() && !response.drag_started()
        };
    match channel {
        Channel::Percent(v) => percent(ui, v, 0.),
        Channel::PercentIn(v, lo, hi) => {
            let response = crate::value_display::factor(ui, v, lo, hi);
            response.dragged() && !response.drag_started()
        }
        Channel::Color(c) => {
            // Undo folds by the field's gesture (History::undo_fold).
            crate::colour_field::show(ui, c, crate::colour_field::Options::scene());
            false
        }
        // Metres, typed with units and arithmetic (UIC-52): "25 mm".
        Channel::Distance(v) => {
            let response = ui.add(
                crate::numeric_tab::DragValue::new(v)
                    .range(0.0..=1e6)
                    .speed(0.001)
                    .max_decimals(4)
                    .distance(),
            );
            response.dragged() && !response.drag_started()
        }
        Channel::Angle(v) => drag(ui, v, 0.0..=180.0, 0.5, "°"),
        Channel::Number(v, lo, hi) => drag(ui, v, lo..=hi, 0.01, ""),
        Channel::Bool(b) => {
            ui.checkbox(b, "");
            false
        }
    }
}

/// Scene image commands (UIC-160..164): `clip.addStill` (the reference
/// name map's, UIC-165) loads a picture as an image entry; `clip.reload` (old `image.reload`) re-reads a picture
/// file for the viewport (its texture and average colour); `image.list`
/// reports the scene's images, as the Image Map rows show them. Names are
/// Operandi's own (`<domain>.<verb>`): the reference name map has no entry
/// for these (VIT-Q05).
pub(crate) const IMAGE_COMMANDS: [(&str, &str); 8] = [
    (
        "clip.addStill",
        "Help: clip.addStill [filename:]<file path> loads a picture as a scene image entry without showing it anywhere (what dropping a picture outside a 3D view does, BD-60). One undo step.",
    ),
    (
        "clip.reload",
        "Help: clip.reload [image name|file path|all] (old spelling image.reload; bare reloads all) reads the picture file again (Image Map layer menu > Reload Image) and updates the viewport. Changes no scene data, so there is nothing to undo.",
    ),
    (
        crate::materials::image_sequence_ui::ADD,
        "Help: operandi.clip.addSequence filename:<file path> loads numbered picture files as one moving image; name any one of them (Images panel > Load Sequence…). One undo step.",
    ),
    (
        "operandi.clip.delete",
        "Help: operandi.clip.delete image:<image name> removes an image from the scene (Images panel > Delete). Layers, Backdrops and cameras that showed it keep their settings and show no image. One undo step.",
    ),
    (
        "operandi.clip.rename",
        "Help: operandi.clip.rename image:<image name> name:<new name> renames an image in the scene; its file keeps its own name (Images panel > Rename). Names stay unique. One undo step.",
    ),
    (
        "operandi.clip.replace",
        "Help: operandi.clip.replace image:<image name> filename:<file path> puts another picture file under everything that shows the image (Images panel > Replace…). Layers keep their settings; names made for the old picture follow the new one. One undo step.",
    ),
    (
        crate::materials::image_sequence_ui::SET,
        "Help: operandi.clip.sequence image:<image name> [first:<number>] [last:<number>] [speed:<number>] [start:<number>] [end:hold|repeat|mirror] [hold:on|off] changes an image sequence's settings; what you leave out stays. One undo step.",
    ),
    (
        "image.list",
        "Help: image.list reports the scene's images: name, file path and pixel size. No arguments.",
    ),
];

/// Node Material commands (Nodes N1). Placeholder names under
/// `operandi.*` until the command registry names them (spec, NM).
pub(crate) const NODE_COMMANDS: [(&str, &str); 3] = [
    (
        "operandi.nodeMaterial.import",
        "Help: operandi.nodeMaterial.import [filename:]<file> [layer:<id>] imports a node graph file (JSON) as Node Material layers, placed as Add Layer places one next to the layer. All or nothing: a graph with a node Operandi can't render is refused. One undo step.",
    ),
    (
        "operandi.nodeMaterial.showGraph",
        "Help: operandi.nodeMaterial.showGraph [layer:<id> | graph:<id>] shows the graph read-only in the Node View panel (docked under the views if it isn't open); bare, the selected Node Material layer's. A Material Group's layer id (or a selected group) shows that material's own MaterialX graph, the one renders use (Show as Nodes). Needs the window; changes nothing, so there is nothing to undo.",
    ),
    (
        "operandi.nodeMaterial.setDefault",
        "Help: operandi.nodeMaterial.setDefault graph:<id> input:<name> value:<v> sets a graph's shared exposed default (a number, or r,g,b with 0..1 components; value:? reads it). Layers without their own value follow. One undo step.",
    ),
];
