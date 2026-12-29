//! The Vertex Maps list's forms (morph maps, SPEC-MORPHS v1.1):
//!
//! - New Map… in the list's tool row (MRF-10, CLR-01): Type (Weight,
//!   Relative Morph, Absolute Morph, RGB or RGBA Map) and Name; Init Value
//!   with Value for a weight map, or Color and Alpha for a colour map
//!   (CLR-02, CLR-03), or alone for an absolute morph (MRF-10a). Runs
//!   `vertMap.new`.
//! - Apply Morph… on a morph's row menu (MRF-30): Amount in percent, into
//!   the base, or into the picked morph when one is picked. Runs
//!   `operandi.morph.apply`.
//! - Set Value… on a morph's row menu (MRF-18): one component of the picked
//!   morph on the selected points. Runs `operandi.morph.setValue`. The
//!   picked colour map's runs `operandi.colorMap.setValue` (CLR-30).
//!
//! The forms are menus that stay open while typing (#1378) and close on OK
//! or a click outside, like the Sculpt form's New Weight Map….
use crate::*;
use operandi_core::color_maps::ColorKind;
use operandi_core::morph_maps::MorphKind;
use operandi_core::statistics::MapKind;
use operandi_core::uv_maps::UvMapEdit;

/// What New Map… makes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NewMapType {
    #[default]
    Weight,
    Uv,
    Morph(MorphKind),
    Color(ColorKind),
}
impl NewMapType {
    const ALL: [NewMapType; 6] = [
        NewMapType::Weight,
        NewMapType::Uv,
        NewMapType::Morph(MorphKind::Relative),
        NewMapType::Morph(MorphKind::Absolute),
        NewMapType::Color(ColorKind::Rgb),
        NewMapType::Color(ColorKind::Rgba),
    ];
    fn label(self) -> &'static str {
        match self {
            NewMapType::Weight => "Weight Map",
            NewMapType::Uv => "UV Map",
            NewMapType::Morph(MorphKind::Relative) => "Relative Morph Map",
            NewMapType::Morph(MorphKind::Absolute) => "Absolute Morph Map",
            NewMapType::Color(kind) => kind.label(),
        }
    }
    /// What a group's "(new map)" row starts as (VML-03a); `None` for a
    /// kind this form can't make.
    pub(crate) fn of(kind: MapKind) -> Option<Self> {
        match kind {
            MapKind::Weight => Some(NewMapType::Weight),
            MapKind::Uv => Some(NewMapType::Uv),
            MapKind::Morph => Some(NewMapType::Morph(MorphKind::Relative)),
            MapKind::Color => Some(NewMapType::Color(ColorKind::Rgba)),
            MapKind::Normal | MapKind::Other => None,
        }
    }
    /// The name the form starts with (MRF-10a, WX-120, CLR-03, VML-03a).
    fn start_name(self) -> String {
        match self {
            NewMapType::Color(_) => operandi_core::color_maps::START_NAME.into(),
            NewMapType::Weight => "Weight".into(),
            NewMapType::Morph(_) => "Morph".into(),
            NewMapType::Uv => operandi_core::user_defaults::texture_map(),
        }
    }
}

/// The forms' fields (view state, not saved).
pub(crate) struct VertexMapDrafts {
    pub kind: NewMapType,
    pub name: String,
    pub init: bool,
    pub value: f64,
    /// A colour map's Init Value, its colour (linear) and an RGBA map's
    /// alpha (CLR-03).
    pub color_init: bool,
    /// An absolute morph's Init Value (MRF-10a, MRF-11).
    pub morph_init: bool,
    pub color: [f64; 3],
    pub alpha: f64,
    /// Apply Morph's Amount, in percent.
    pub amount: f64,
    /// Set Value's component (0 X, 1 Y, 2 Z) and value.
    pub axis: usize,
    pub set_value: f64,
    /// A weight map row's Edit Values forms.
    pub weight: crate::items::weight_map_forms::WeightMapDrafts,
    /// The colour map's Set Value component (0 R, 1 G, 2 B, 3 A).
    pub component: usize,
    /// Mirror's Destination map name (empty: the source itself).
    pub mirror_dest: String,
}
impl Default for VertexMapDrafts {
    fn default() -> Self {
        Self {
            kind: NewMapType::Weight,
            // WX-120: Weight, Init Value on, 1.
            name: NewMapType::Weight.start_name(),
            init: true,
            value: 1.,
            color_init: true,
            morph_init: true,
            color: operandi_core::color_maps::start_color()
                .truncate()
                .to_array(),
            alpha: 1.,
            amount: 100.,
            axis: 0,
            set_value: 0.,
            weight: Default::default(),
            component: 0,
            mirror_dest: String::new(),
        }
    }
}

impl VertexMapDrafts {
    /// New Map… as `kind`'s "(new map)" row opens it (VML-03).
    pub(crate) fn start(&mut self, kind: MapKind) {
        if let Some(kind) = NewMapType::of(kind) {
            self.kind = kind;
            self.name = kind.start_name();
        }
    }
    /// What the form's OK runs.
    pub(crate) fn new_map_command(&self) -> Command {
        match self.kind {
            NewMapType::Weight => Command::NewWeightMap {
                name: self.name.clone(),
                value: self.init.then_some(self.value),
            },
            NewMapType::Uv => Command::UvMap(UvMapEdit::New(Some(self.name.clone()))),
            NewMapType::Morph(kind) => Command::NewMorph {
                name: self.name.clone(),
                kind,
                init: self.morph_init,
            },
            NewMapType::Color(kind) => Command::NewColorMap {
                name: self.name.clone(),
                kind,
                value: self
                    .color_init
                    .then(|| glam::DVec3::from_array(self.color).extend(self.alpha)),
            },
        }
    }
}

/// A form in a menu that a click inside doesn't close (#1378).
pub(crate) fn form_config() -> egui::containers::menu::MenuConfig {
    egui::containers::menu::MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
}

/// A new colour map's Init Value rows (CLR-03): Color, and Alpha, which
/// only an RGBA map has.
fn color_init_rows(ui: &mut Ui, drafts: &mut VertexMapDrafts, kind: ColorKind) {
    use crate::unavailable::{Gate, unless};
    ui.checkbox(&mut drafts.color_init, "Init Value");
    let off = unless(
        drafts.color_init,
        "Turn on Init Value to give every point a color",
    );
    ui.gated_ui(off, |ui| {
        ui.horizontal(|ui| {
            crate::option_row::label(ui, "Color");
            let options = crate::colour_field::Options::scene();
            crate::colour_field::show(ui, &mut drafts.color, options);
        });
    });
    let no_alpha = unless(kind == ColorKind::Rgba, "An RGB map has no alpha");
    ui.gated_ui(no_alpha.or(off), |ui| {
        ui.horizontal(|ui| {
            crate::option_row::label(ui, "Alpha");
            ui.add(crate::numeric_tab::DragValue::new(&mut drafts.alpha).speed(0.01));
        });
    });
}

/// A new morph's Init Value (MRF-10a, MRF-11): an absolute morph's choice;
/// ticked and greyed for a relative one, which starts empty either way.
fn morph_init_row(ui: &mut Ui, drafts: &mut VertexMapDrafts, kind: MorphKind) {
    use crate::unavailable::{Gate, unless};
    let absolute = kind == MorphKind::Absolute;
    let off = unless(absolute, "A relative morph map always starts empty");
    let mut shown = true;
    let init = if absolute {
        &mut drafts.morph_init
    } else {
        &mut shown
    };
    ui.gated_ui(off, |ui| {
        ui.checkbox(init, "Init Value")
            .on_hover_text("Start every point at its current position; off starts the map empty");
    });
}

impl Operandi {
    /// The tool row's New Map… button (MRF-10, MRF-12); returns its
    /// popup's id.
    pub(crate) fn new_vertex_map_button(&mut self, ui: &mut Ui) -> egui::Id {
        let (r, _) = egui::containers::menu::MenuButton::new("New Map…")
            .config(form_config())
            .ui(ui, |ui| self.new_vertex_map_form(ui));
        let form = egui::Popup::default_response_id(&r);
        r.on_hover_text("vertMap.new · add a weight, UV, morph or colour map to the selected meshes; a used name gets a number");
        form
    }

    fn new_vertex_map_form(&mut self, ui: &mut Ui) {
        self.menu_owned_input = true;
        let mut drafts = std::mem::take(&mut self.vertex_maps.drafts);
        ui.horizontal(|ui| {
            crate::option_row::label(ui, "Type");
            crate::controls::dropdown::ComboBox::from_id_salt("new-vertex-map-type")
                .selected_text(drafts.kind.label())
                .show_ui(ui, |ui| {
                    for kind in NewMapType::ALL {
                        if ui
                            .add(egui::Button::selectable(drafts.kind == kind, kind.label()))
                            .clicked()
                        {
                            // A name still at the old type's start follows the type.
                            if drafts.name == drafts.kind.start_name() || drafts.name.is_empty() {
                                drafts.name = kind.start_name();
                            }
                            drafts.kind = kind;
                        }
                    }
                });
        });
        ui.horizontal(|ui| {
            crate::option_row::label(ui, "Name");
            crate::controls::field_edit::add_singleline(ui, &mut drafts.name);
        });
        if let NewMapType::Color(kind) = drafts.kind {
            color_init_rows(ui, &mut drafts, kind);
        }
        if let NewMapType::Morph(kind) = drafts.kind {
            morph_init_row(ui, &mut drafts, kind);
        }
        if drafts.kind == NewMapType::Weight {
            ui.checkbox(&mut drafts.init, "Init Value");
            use crate::unavailable::Gate;
            ui.gated_ui(
                crate::unavailable::unless(
                    drafts.init,
                    "Turn on Init Value to give every point a value",
                ),
                |ui| {
                    ui.horizontal(|ui| {
                        crate::option_row::label(ui, "Value");
                        ui.add(crate::numeric_tab::DragValue::new(&mut drafts.value).speed(0.01));
                    });
                },
            );
        }
        if ui.button("OK").clicked() {
            let cmd = drafts.new_map_command();
            if self.run_ok(cmd) {
                ui.close();
            }
        }
        self.vertex_maps.drafts = drafts;
    }

    /// A morph row's Apply Morph… (MRF-30).
    pub(crate) fn apply_morph_menu(&mut self, ui: &mut Ui, source: &str) {
        let into = self.editor.edit_morph().map(str::to_owned);
        let tip = match &into {
            Some(t) => {
                format!("operandi.morph.apply · add a share of {source} to the picked morph {t}")
            }
            None => format!("operandi.morph.apply · add a share of {source} to the base mesh"),
        };
        let (r, _) = egui::containers::menu::SubMenuButton::new("Apply Morph…")
            .config(form_config())
            .ui(ui, |ui| {
                self.menu_owned_input = true;
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Amount");
                    ui.add(
                        crate::numeric_tab::DragValue::new(&mut self.vertex_maps.drafts.amount)
                            .speed(1.)
                            .suffix(" %"),
                    );
                });
                if ui.button("OK").clicked() {
                    let cmd = Command::ApplyMorph {
                        source: source.to_owned(),
                        amount: self.vertex_maps.drafts.amount / 100.,
                    };
                    if self.run_ok(cmd) {
                        ui.close();
                    }
                }
            });
        r.on_hover_text(tip);
    }

    /// A morph or weight map row's Mirror… (MRF-34, WX-100): needs
    /// Symmetry on; the command says so when it's off.
    pub(crate) fn mirror_map_menu(&mut self, ui: &mut Ui, kind: MapKind, source: &str) {
        let weight = kind == MapKind::Weight;
        let (r, _) = egui::containers::menu::SubMenuButton::new("Mirror…")
            .config(form_config())
            .ui(ui, |ui| {
                self.menu_owned_input = true;
                let dest = &mut self.vertex_maps.drafts.mirror_dest;
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Destination");
                    crate::controls::field_edit::add_singleline(ui, dest);
                });
                if ui.button("OK").clicked() {
                    let dest = dest.trim();
                    let dest = if dest.is_empty() { source } else { dest }.to_owned();
                    let source = source.to_owned();
                    let cmd = if weight {
                        Command::MirrorWeightMap { source, dest }
                    } else {
                        Command::MirrorMorph { source, dest }
                    };
                    if self.run_ok(cmd) {
                        ui.close();
                    }
                }
            });
        r.on_hover_text(format!(
            "operandi.{}.mirror · copy {source} across the symmetry plane (selected points are the sources; empty Destination writes into {source})",
            if weight { "weightMap" } else { "morph" }
        ));
    }

    /// The picked morph's Set Value… (MRF-18).
    pub(crate) fn morph_set_value_menu(&mut self, ui: &mut Ui) {
        let (r, _) = egui::containers::menu::SubMenuButton::new("Set Value…")
            .config(form_config())
            .ui(ui, |ui| {
                self.menu_owned_input = true;
                let drafts = &mut self.vertex_maps.drafts;
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Component");
                    for (axis, label) in ["X", "Y", "Z"].into_iter().enumerate() {
                        if ui
                            .add(egui::Button::selectable(drafts.axis == axis, label))
                            .clicked()
                        {
                            drafts.axis = axis;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Value");
                    ui.add(crate::numeric_tab::DragValue::new(&mut drafts.set_value).speed(0.01));
                });
                if ui.button("OK").clicked() {
                    let cmd = Command::SetMorphValue {
                        axis: drafts.axis,
                        value: drafts.set_value,
                    };
                    if self.run_ok(cmd) {
                        ui.close();
                    }
                }
            });
        r.on_hover_text("operandi.morph.setValue · set one component of the picked morph on the selected points");
    }

    /// The picked colour map's Set Value… (CLR-30).
    pub(crate) fn color_set_value_menu(&mut self, ui: &mut Ui, kind: ColorKind) {
        let (r, _) = egui::containers::menu::SubMenuButton::new("Set Value…")
            .config(form_config())
            .ui(ui, |ui| {
                self.menu_owned_input = true;
                let drafts = &mut self.vertex_maps.drafts;
                drafts.component = drafts.component.min(kind.components() - 1);
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Component");
                    let names = ["R", "G", "B", "A"];
                    for (n, label) in names.into_iter().take(kind.components()).enumerate() {
                        if ui
                            .add(egui::Button::selectable(drafts.component == n, label))
                            .clicked()
                        {
                            drafts.component = n;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Value");
                    ui.add(crate::numeric_tab::DragValue::new(&mut drafts.set_value).speed(0.01));
                });
                if ui.button("OK").clicked() {
                    let cmd = Command::SetColorMapValue {
                        component: drafts.component,
                        value: drafts.set_value,
                    };
                    if self.run_ok(cmd) {
                        ui.close();
                    }
                }
            });
        r.on_hover_text("operandi.colorMap.setValue · set one component of the picked colour map on the selected points, edges or polygons, or on every point when nothing is selected");
    }
}
