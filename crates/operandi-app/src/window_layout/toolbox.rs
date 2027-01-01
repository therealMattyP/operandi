//! Bounded toolbox amendment: persistent transforms, exclusive categories and
//! an extensible four-column primitive grid. No scene/model state is owned here.
use crate::*;

/// The key in `toolbox_rects` of the Compensation checkbox every Setup tab
/// shows (the one in Hierarchy goes by its label).
pub(crate) const SHARED_COMPENSATION: &str = "Shared Compensation";

/// D-08, UIC-197: the set selects toolbox forms independently of docking.
/// Picking a set never changes the layout (Jason, 2026-11-23): no view
/// opens, closes or moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToolSet {
    Model,
    Uv,
    /// Sculpting and painting (was "Paint"; the old name still reads).
    Brush,
    Setup,
    /// One form, no strip: the Animation tab (Jason, 2026-11-23).
    Animation,
    Workbench,
    Game,
}

impl ToolSet {
    /// The toolset bar's order (Jason, 2026-11-23).
    pub(crate) const ALL: &[Self] = &[
        Self::Model,
        Self::Uv,
        Self::Brush,
        Self::Setup,
        Self::Animation,
        Self::Workbench,
        Self::Game,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Model => "Model",
            Self::Uv => "UV",
            Self::Brush => "Brush",
            Self::Setup => "Setup",
            Self::Animation => "Animation",
            Self::Workbench => "Workbench",
            Self::Game => "Game",
        }
    }

    /// The set's button glyph on the mode bar (Jason, 2026-12-18): flat,
    /// single tone, tinted with the button's text colour.
    pub(crate) fn icon(self) -> crate::icons::Icon {
        use crate::icons::Icon;
        match self {
            Self::Model => Icon::ToolSetModel,
            Self::Uv => Icon::ToolSetUv,
            Self::Brush => Icon::ToolSetBrush,
            Self::Setup => Icon::ToolSetSetup,
            Self::Animation => Icon::ToolSetAnimation,
            Self::Workbench => Icon::ToolSetWorkbench,
            Self::Game => Icon::ToolSetGame,
        }
    }

    /// The set a command line or saved layout names; the old "Paint" set
    /// is Brush now.
    pub(crate) fn named(name: &str) -> Option<Self> {
        let name = name.trim();
        if name.eq_ignore_ascii_case("Paint") {
            return Some(Self::Brush);
        }
        Self::ALL
            .iter()
            .copied()
            .find(|set| set.label().eq_ignore_ascii_case(name))
    }

    /// The set's toolbox tabs, in strip order (Jason, 2026-11-23). A set
    /// with one tab draws no strip.
    pub(crate) fn tabs(self) -> Vec<Category> {
        // The Rig tab waits for the animation switch.
        let rig = crate::anim_switch::enabled().then_some(Category::Rig);
        match self {
            Self::Model => vec![
                Category::Create,
                Category::Select,
                Category::Deform,
                Category::Duplicate,
                Category::Edit,
                Category::Vertex,
                Category::Edge,
                Category::Polygon,
                Category::Topology,
                Category::Curve,
            ],
            Self::Uv => vec![Category::Uv],
            Self::Brush => vec![
                Category::Sculpt,
                Category::Paint,
                Category::VertexMaps,
                Category::PaintUtilities,
            ],
            Self::Setup => [
                Category::Setup,
                Category::Constraints,
                Category::InverseKinematics,
                Category::Weighting,
                Category::Deformers,
                Category::Controls,
            ]
            .into_iter()
            .chain(rig)
            .chain([Category::Rename])
            .collect(),
            Self::Animation => vec![Category::Animation],
            Self::Workbench => vec![Category::Workbench],
            // Presets is left out: there are no game presets yet.
            Self::Game => [Category::GameVertexMap, Category::Baking]
                .into_iter()
                .chain(rig)
                .collect(),
        }
    }

    pub(crate) fn first_category(self) -> Option<Category> {
        self.tabs().first().copied()
    }
}

impl Operandi {
    pub(crate) fn select_tool_set(&mut self, set: ToolSet) {
        self.layouts.tool_set = set;
        if let Some(first) = set.first_category() {
            self.category = first;
        }
        self.layouts.uv_tab = set == ToolSet::Uv;
    }

    /// Open toolbox tab `tab`: in the current set when it has it, else in
    /// the first set that does. False when no set has it.
    pub(crate) fn show_toolbox_tab(&mut self, tab: Category) -> bool {
        if !self.set_tabs(self.layouts.tool_set).contains(&tab) {
            let Some(set) = self.set_with_tab(tab) else {
                return false;
            };
            self.layouts.tool_set = set;
        }
        self.layouts.uv_tab = tab == Category::Uv;
        self.category = tab;
        true
    }

    /// A tab opened by setting `category` directly (a paint tool, a test)
    /// brings up the first set that has it. A set without tabs keeps its
    /// empty body.
    fn follow_tab_set(&mut self) {
        let tabs = self.set_tabs(self.layouts.tool_set);
        if tabs.is_empty() || tabs.contains(&self.category) {
            return;
        }
        if let Some(set) = self.set_with_tab(self.category) {
            self.layouts.tool_set = set;
        }
    }

    /// The tab the toolbox body draws: the current one when its set has
    /// it, else the set's first (none for a set without tabs).
    pub(crate) fn shown_category(&self) -> Option<Category> {
        let tabs = self.set_tabs(self.layouts.tool_set);
        if tabs.contains(&self.category) {
            Some(self.category)
        } else {
            tabs.first().copied()
        }
    }
}

/// The form a toolbox tab draws.
pub(crate) fn form_for(shown: Category) -> &'static str {
    use crate::toolbox_form as forms;
    match shown {
        Category::Create => forms::CREATE_FORM,
        Category::Select => forms::SELECT_FORM,
        Category::Deform => forms::DEFORM_FORM,
        Category::Sculpt => forms::SCULPT_FORM,
        Category::Duplicate => forms::DUPLICATE_FORM,
        Category::Edit => forms::EDIT_FORM,
        Category::Curve => forms::CURVE_FORM,
        Category::Topology => forms::TOPOLOGY_FORM,
        Category::Uv => forms::UV_FORM,
        Category::Rig => forms::RIG_FORM,
        Category::Vertex => forms::VERTEX_FORM,
        Category::Edge => forms::EDGE_FORM,
        Category::Polygon => forms::POLYGON_FORM,
        Category::Workbench => crate::workbench::TOOLBOX_WORKBENCH,
        Category::Setup => forms::SETUP_FORM,
        Category::Constraints => forms::CONSTRAINTS_FORM,
        Category::InverseKinematics => forms::IK_FORM,
        Category::Weighting => forms::WEIGHTING_FORM,
        Category::Deformers => forms::DEFORMERS_FORM,
        Category::Controls => forms::CONTROLS_FORM,
        Category::Rename => forms::RENAME_FORM,
        Category::GameVertexMap => forms::GAME_VERTEX_MAP_FORM,
        Category::Baking => forms::BAKING_FORM,
        Category::Animation => forms::ANIMATION_FORM,
        Category::Paint => forms::PAINT_FORM,
        Category::VertexMaps => forms::VERTEX_MAPS_FORM,
        Category::PaintUtilities => forms::PAINT_UTILITIES_FORM,
        // Its form is the app's to look up (`Operandi::tab_form`).
        Category::User(_) => "",
    }
}

/// Toolbox sizes (Jason, 2026-11-01: icons were far too small next to the
/// reference). Rows are tall enough for a near-full-height icon; grid cells
/// keep their height and draw the icon larger.
/// Default Form Icon Size (Preferences > Defaults > UI) scales these:
/// Small 0.8×, Normal (as sized above), Large 1.25×.
/// Row sizes are measured (taller toolbox rows, 2026-12-18; TBH-01..07).
/// TBH-01: a tool row is 32 pt tall and its icon fills that height.
pub(crate) fn row_height() -> f32 {
    sized(TOOL_ROW)
}
const TOOL_ROW: f32 = 32.;
/// Text-only rows outside a form's Commands section (Mesh Cleanup, New
/// Mesh, a workbench's) keep their height.
pub(crate) const TEXT_ROW_HEIGHT: f32 = 22.;
pub(crate) fn row_icon() -> f32 {
    sized(TOOL_ROW)
}
pub(crate) fn cell_height() -> f32 {
    sized(34.)
}
pub(crate) fn cell_icon() -> f32 {
    sized(32.)
}
/// TBH-02: a row's icon sits flush at its left edge.
const ROW_ICON_INSET: f32 = 0.;
/// TBH-02, TBH-04: a row's name starts this far right of its icon column
/// (35 pt into a tool row, 23 pt into a command row, at Normal).
const ROW_TEXT_GAP: f32 = 3.;
/// Where a tool row's text starts, just right of its icon.
pub(crate) fn row_text() -> f32 {
    row_icon() + ROW_TEXT_GAP
}
/// TBH-04: a command row (in a form's Commands section) is 20 pt tall,
/// with a 20 pt icon column kept even when the command has no icon.
const COMMAND_ROW: f32 = 20.;
pub(crate) fn command_row_height() -> f32 {
    sized(COMMAND_ROW)
}
pub(crate) fn command_icon() -> f32 {
    sized(COMMAND_ROW)
}
/// Where a command row's text starts, right of its icon column.
pub(crate) fn command_text() -> f32 {
    command_icon() + ROW_TEXT_GAP
}
/// A row's `side`-point icon, flush at the row's left (TBH-02) and
/// centred on it vertically.
pub(crate) fn row_icon_rect(row: Rect, side: f32) -> Rect {
    Rect::from_center_size(
        pos2(row.left() + ROW_ICON_INSET + side / 2., row.center().y),
        vec2(side, side),
    )
}
thread_local! {
    static ICON_SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.) };
}
pub(crate) fn set_icon_scale(scale: f32) {
    ICON_SCALE.with(|c| c.set(scale.clamp(0.5, 2.)));
}
fn sized(points: f32) -> f32 {
    (points * ICON_SCALE.with(std::cell::Cell::get)).round()
}
use theme::chrome;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Category {
    /// The Main tab. It was named Create until 2026-12-31 (Jason); its
    /// form's id, `toolbox.create`, stays.
    #[default]
    Create,
    /// Jason, 2026-11-04: selection commands, just below Create.
    Select,
    /// Deform presets, Push and Smooth (deform_panel.rs).
    Deform,
    /// Duplicate tab (DS-60): Lathe, Clone, Array, Radial Array, Mirror
    /// (duplicate_panel.rs).
    Duplicate,
    Polygon,
    Edge,
    Vertex,
    /// Edit tab (toolbox-panels-2026-11-06): the Slice tools for now.
    Edit,
    /// Topology tab (TOOLBOX-TOPOLOGY-CURVE TB-10, topology_tab.rs).
    Topology,
    /// Curve tab (TB-20): the curve tools and commands (curve_tab.rs,
    /// `assets/forms/toolbox.curve.json`).
    Curve,
    /// Sculpt tab (SC-100): brushes, tips, Lock Borders/Corners.
    Sculpt,
    /// UV tab (UVT-201, uv_editor.rs): Map, the transform tools, Unwrap,
    /// Pack and the island buttons; the UV layout opens at it.
    Uv,
    /// Rig tab (UIC-190..201; phases 4-6): setup, skeleton and pose,
    /// constraints, links, skin and IK (`assets/forms/toolbox.rig.json`).
    /// Shows in the Animate layout, with the animation switch on.
    Rig,
    /// The user's own workbench (layouts stage 4, LAY-82): an empty form
    /// they fill with Edit Workbench (workbench.rs).
    Workbench,
    /// The Setup set's tabs (Jason, 2026-11-23): item setup, constraints,
    /// inverse kinematics and weighting, from existing commands
    /// (`toolbox.setup*.json`).
    Setup,
    Constraints,
    InverseKinematics,
    Weighting,
    /// Adds deformers to the selected meshes (deformers_tab.rs).
    Deformers,
    /// Command regions (controls_tab.rs, CONTROLS.md).
    Controls,
    /// Renames the selected items (rename_tab.rs, RENAME.md).
    Rename,
    /// The Game set's Vertex Map and Baking tabs (`toolbox.game.*.json`).
    GameVertexMap,
    Baking,
    /// The Animation set's one form (`toolbox.animation.json`).
    Animation,
    /// Paint Tools (PNT-85).
    Paint,
    /// The Sculpt/Paint set's Vertex Map Tools tab (PNT-211).
    VertexMaps,
    /// The Sculpt/Paint set's Utilities tab (PNT-212).
    PaintUtilities,
    /// The user's own tab: the n-th of `layouts.user_tabs`
    /// (toolbox_user_tabs.rs). Not in `ALL`.
    User(u8),
}
impl Category {
    pub(crate) const ALL: [Self; 27] = [
        Self::Create,
        Self::Select,
        Self::Deform,
        Self::Duplicate,
        Self::Polygon,
        Self::Edge,
        Self::Vertex,
        Self::Edit,
        Self::Topology,
        Self::Curve,
        Self::Sculpt,
        Self::Paint,
        Self::Uv,
        Self::Rig,
        Self::Workbench,
        Self::VertexMaps,
        Self::PaintUtilities,
        Self::Setup,
        Self::Constraints,
        Self::InverseKinematics,
        Self::Weighting,
        Self::Deformers,
        Self::Controls,
        Self::Rename,
        Self::GameVertexMap,
        Self::Baking,
        Self::Animation,
    ];
    /// The tab a command line or a saved layout or order names
    /// (`operandi.toolbox.tab uv`). Main's old name, Create, still works.
    pub(crate) fn named(name: &str) -> Option<Self> {
        if name.trim().eq_ignore_ascii_case("create") {
            return Some(Self::Create);
        }
        Self::ALL
            .into_iter()
            .find(|c| c.label().eq_ignore_ascii_case(name.trim()))
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Create => "Main",
            Self::Select => "Select",
            Self::Deform => "Deform",
            Self::Duplicate => "Duplicate",
            Self::Polygon => "Polygon",
            Self::Edge => "Edge",
            Self::Vertex => "Vertex",
            Self::Edit => "Edit",
            Self::Topology => "Topology",
            Self::Curve => "Curve",
            Self::Sculpt => "Sculpt",
            Self::Uv => "UV",
            Self::Rig => "Rig",
            Self::Workbench => "Workbench",
            Self::Setup => "Setup",
            Self::Constraints => "Constraints",
            Self::InverseKinematics => "Inverse Kinematics",
            Self::Weighting => "Weighting",
            Self::Deformers => "Deformers",
            Self::Controls => "Controls",
            Self::Rename => "Rename",
            Self::GameVertexMap => "Vertex Map",
            Self::Baking => "Baking",
            Self::Animation => "Animation",
            Self::Paint => "Paint",
            Self::VertexMaps => "Vertex Maps",
            Self::PaintUtilities => "Utilities",
            // Its form names it (`Operandi::category_tab_label`).
            Self::User(_) => "Your Tab",
        }
    }
}
// PAR-014a–d: appearance choices calibrated at actual scale, not a conversion
// of the handoff's approximate screenshot pixels. Preserve the old grid band.
pub(crate) const CATEGORY_HIT_WIDTH: f32 = 22.;
/// The message line's strip under Tool Properties.
pub(crate) const MESSAGE_LINE_HEIGHT: f32 = 18.;
pub(crate) const DOCK_PANEL_INSET: f32 = 4.;
/// A docked vertical strip is as wide as its tabs plus padding, like the
/// horizontal one is one row high (Jason, 2026-11-19).
pub(crate) const VERTICAL_TOOL_TABS_WIDTH: f32 = CATEGORY_HIT_WIDTH + 2. * DOCK_PANEL_INSET;
const CATEGORY_BAND: f32 = 22.;
const CATEGORY_FONT_SIZE: f32 = crate::typography::STANDARD_SIZE;

pub(crate) struct CategoryTabs {
    entries: Vec<(Category, f32)>,
    gaps: f32,
    labels: f32,
    /// The strip's length with each tab just its label plus a little room.
    pub(crate) compact: f32,
    natural: f32,
}

impl CategoryTabs {
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The tabs, in strip order.
    pub(crate) fn entries(&self) -> impl Iterator<Item = Category> + '_ {
        self.entries.iter().map(|&(c, _)| c)
    }
}

fn category_color(active: bool) -> Color32 {
    if active {
        chrome::text()
    } else {
        chrome::disabled_text()
    }
}

/// Tabs on the right: each tab rounds its two outer (right) corners.
pub(crate) fn category_corners(_index: usize, _count: usize) -> CornerRadius {
    CornerRadius {
        ne: 3,
        se: 3,
        ..CornerRadius::ZERO
    }
}

/// Keep the native-scale glyph atlas and clockwise quarter turn. Center the ink
/// bounds (rather than ascent/descent whitespace), then snap the final origin to
/// physical pixels. No scaled galley or label texture.
pub(crate) fn category_text(
    ui: &Ui,
    label: &str,
    rect: Rect,
    color: Color32,
) -> egui::epaint::TextShape {
    let galley = ui.painter().layout_no_wrap(
        label.into(),
        FontId::proportional(CATEGORY_FONT_SIZE),
        color,
    );
    let ink = galley.mesh_bounds;
    let rotated = Rect::from_min_max(pos2(-ink.max.y, ink.min.x), pos2(-ink.min.y, ink.max.x));
    let origin = rect.center() - rotated.center().to_vec2();
    let scale = ui.ctx().pixels_per_point();
    let origin = pos2(
        (origin.x * scale).round() / scale,
        (origin.y * scale).round() / scale,
    );
    egui::epaint::TextShape::new(origin, galley, color).with_angle(std::f32::consts::FRAC_PI_2)
}

/// The size of the key on a command's button and on an icon cell.
const KEY_SIZE: f32 = 9.;
/// The least room between a tool's name and its key.
const KEY_CLEARANCE: f32 = 2.;
/// A key's distance from the button's bottom-right corner.
const KEY_CORNER: Vec2 = vec2(3., 2.);
/// The room the triangle of a button with a list takes beside the key.
const CUE_ROOM: f32 = 7.;

/// How far a key sits from the button's bottom-right corner: beside the
/// triangle when a list is behind the button (`cue`).
fn key_corner(cue: bool) -> Vec2 {
    KEY_CORNER + vec2(if cue { CUE_ROOM } else { 0. }, 0.)
}

/// A key's font: a tool row's (`tall`) is as large as its name.
fn key_font(tall: bool) -> FontId {
    FontId::proportional(if tall {
        crate::typography::STANDARD_SIZE
    } else {
        KEY_SIZE
    })
}

/// How wide `text` is drawn in `font`.
pub(crate) fn text_width(ui: &Ui, text: &str, font: &FontId) -> f32 {
    let line = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
    line.size().x
}

/// What a form's tool cell shows ([`Operandi::tool_cell`]).
pub(crate) struct ToolFace<'a> {
    pub active: bool,
    /// Accessibility name, and the drawn text of a row.
    pub label: &'a str,
    /// A corner tag ("Item", "Unit") while a variant shows.
    pub tag: Option<&'a str>,
    /// Input-map action whose binding is drawn.
    pub binding: Option<&'a str>,
}

/// How a [`CommandButton`] arranges its content.
#[derive(Clone, Copy)]
pub(crate) enum ButtonStyle {
    /// Grid cell: centred 24-point icon; shortcut in the bottom-right corner.
    Cell(icons::Icon),
    /// Row: 20-point icon at the left, then the label; shortcut at the right.
    IconRow(icons::Icon),
    /// Row with the label only; shortcut at the right.
    TextRow,
    /// A Commands-section row (TBH-04): a 20-point icon column, empty
    /// when the command has no icon, then the label; shortcut at the right.
    /// True when its accessible name carries its key too, as the plain
    /// button it was drawn as before did.
    CommandRow(Option<icons::Icon>, bool),
    /// Label centred; no shortcut.
    Centered,
    /// Row with a picture from disk at the left (a workbench button's
    /// custom icon, LAY-82), then the label; shortcut at the right.
    Picture(TextureId),
    /// [`Self::CommandRow`] with a picture from disk.
    PictureCommand(TextureId),
    /// Grid cell with a picture from disk centred (an icon-only workbench
    /// button, provisional LAY-Q54); shortcut in the bottom-right corner.
    PictureCell(TextureId),
    /// Grid cell for a button without an icon in the Compact tool bar
    /// (TMB-04): the label's initials centred; the name is in the tooltip.
    /// Provisional until every toolbox command has an icon.
    Initials,
}

impl ButtonStyle {
    /// An icon cell, not a row.
    fn is_cell(self) -> bool {
        matches!(self, Self::Cell(_) | Self::PictureCell(_) | Self::Initials)
    }
    /// Where the button at `rect` draws its icon or picture, if it has one.
    pub(crate) fn icon_rect(self, rect: Rect) -> Option<Rect> {
        match self {
            Self::Cell(_) => Some(Rect::from_center_size(
                rect.center(),
                Vec2::splat(cell_icon()),
            )),
            Self::PictureCell(_) => {
                let side = cell_icon().min(rect.height() - 4.).min(rect.width() - 4.);
                Some(Rect::from_center_size(rect.center(), Vec2::splat(side)))
            }
            Self::IconRow(_) | Self::Picture(_) => Some(row_icon_rect(rect, row_icon())),
            Self::CommandRow(Some(_), _) | Self::PictureCommand(_) => {
                Some(row_icon_rect(rect, command_icon()))
            }
            Self::CommandRow(None, _) | Self::TextRow | Self::Centered | Self::Initials => None,
        }
    }
}

/// A label's initials for an [`ButtonStyle::Initials`] cell: the first
/// letters of its first two words ("Mesh Cleanup" MC), or a single
/// word's first two letters ("Bridge" Br).
pub(crate) fn initials(label: &str) -> String {
    let words: Vec<&str> = label
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    match words.as_slice() {
        [] => String::new(),
        [word] => word.chars().take(2).collect(),
        [first, second, ..] => first
            .chars()
            .take(1)
            .chain(second.chars().take(1))
            .collect::<String>()
            .to_uppercase(),
    }
}

/// A toolbox button for anything that is not a [`Tool`] (commands, dialogs,
/// click modes and the numeric Cone/Ellipsoid/Spike/Bridge/Reduction
/// sessions). [`Operandi::toolbox_button`] draws the `Tool` buttons.
pub(crate) struct CommandButton<'a> {
    /// Key in `toolbox_rects`; tests find the button by it.
    pub key: &'a str,
    /// Drawn text (not drawn for `Cell`) and accessibility name.
    pub label: &'a str,
    pub style: ButtonStyle,
    pub size: Vec2,
    /// Lit amber while its session, dialog or click mode is open.
    pub active: bool,
    /// Greyed out and unclickable, with this reason on hover, when set.
    pub unavailable: Option<&'a str>,
    /// Input-map action whose binding is drawn on the button.
    pub shortcut: Option<&'a str>,
    /// A list is behind it: its key leaves the corner to the triangle
    /// (UIC-25), which the caller draws.
    pub cue: bool,
}

/// Paints the picture from disk of a button of look `style`; a disabled
/// one's is faded.
fn paint_picture(ui: &Ui, rect: Rect, style: ButtonStyle, texture: TextureId, enabled: bool) {
    let Some(at) = style.icon_rect(rect) else {
        return;
    };
    let tint = if enabled {
        Color32::WHITE
    } else {
        Color32::from_white_alpha(90)
    };
    egui::Image::new((texture, at.size()))
        .tint(tint)
        .paint_at(ui, at);
}

impl<'a> CommandButton<'a> {
    /// A full-width row (taller with an icon), enabled and inactive, showing the binding of
    /// the action named `key`. Adjust fields with struct update syntax.
    pub(crate) fn row(ui: &Ui, key: &'a str, label: &'a str, style: ButtonStyle) -> Self {
        Self {
            key,
            label,
            style,
            // Only rows with an icon need the taller height; a
            // Commands-section row is shorter still (TBH-04).
            size: vec2(
                ui.available_width(),
                match style {
                    ButtonStyle::IconRow(_) => row_height(),
                    ButtonStyle::CommandRow(..) | ButtonStyle::PictureCommand(_) => {
                        command_row_height()
                    }
                    _ => TEXT_ROW_HEIGHT,
                },
            ),
            active: false,
            unavailable: None,
            shortcut: Some(key),
            cue: false,
        }
    }
}

impl Operandi {
    /// Draw a [`CommandButton`] and return its response. The caller handles
    /// clicks and sets the tooltip.
    pub(crate) fn command_button(&mut self, ui: &mut Ui, button: CommandButton) -> Response {
        let enabled = button.unavailable.is_none();
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let size = self.grown_row(ui, button.size, !button.style.is_cell());
        let (rect, response) = ui.allocate_exact_size(size, sense);
        let response = crate::unavailable::explain(response, button.unavailable);
        #[cfg(test)]
        crate::ui_inventory::button("toolbox", button.key);
        self.toolbox_rects.insert(button.key.into(), rect);
        chrome::own_activation(ui, &response);
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, button.label));
        let (fill, text) = if enabled {
            (
                chrome::button_fill(&response, button.active),
                chrome::button_ink(&response, button.active),
            )
        } else {
            (chrome::control(), chrome::disabled_text())
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 2., fill);
        chrome::button_rim(ui, rect, 2., &response, enabled && button.active);
        let font = FontId::proportional(crate::typography::STANDARD_SIZE);
        let row_label = |x: f32| {
            // A longer variant label is cut, never widening the row (MB).
            let label =
                crate::button_variants::fit_label(ui, button.label, &font, rect.width() - x - 4.);
            painter.text(
                pos2(rect.left() + x, rect.center().y),
                Align2::LEFT_CENTER,
                label,
                font.clone(),
                text,
            );
        };
        // A disabled row's icon fades with its label.
        let paint_icon = if enabled {
            icons::paint
        } else {
            icons::paint_faded
        };
        // UIC-319: a row label cut with "…" shows in full in the tooltip.
        let label_x = match button.style {
            ButtonStyle::IconRow(_) | ButtonStyle::Picture(_) => Some(row_text()),
            ButtonStyle::CommandRow(..) | ButtonStyle::PictureCommand(_) => Some(command_text()),
            ButtonStyle::TextRow => Some(8.),
            _ => None,
        };
        let cut = label_x.is_some_and(|x| {
            crate::button_variants::fit_label(ui, button.label, &font, rect.width() - x - 4.)
                != button.label
        });
        crate::ui_text::note_cut(&response, cut.then_some(button.label));
        // Jason, 2026-11-29: Compact's buttons show no keys unless the
        // form asks for them.
        // The Collapsed pop-out never draws keys on its buttons: a cell
        // has no room beside its icon, nor a named row beside a long name
        // (Sylvain, 2026-11-30); they stay in the tooltips.
        let keys = !self.toolbar.drawing_popout
            && (!self.toolbar.drawing_compact || self.toolbar.compact_keys);
        // A tool's row has its key in the bottom-right corner, as large as
        // the name (Bevel's B, DForm's Ctrl+E; Jason, 2026-12-31). A short
        // command row has no room under its name: there it is in line.
        let tall = label_x.is_some() && rect.height() >= row_height();
        let key_font = key_font(tall);
        let corner = key_corner(button.cue);
        let binding = button
            .shortcut
            .filter(|_| keys)
            .and_then(|action| self.shown_chord(action))
            // As in `tool_cell`: a long key never covers the name.
            .filter(|key| {
                label_x.is_none_or(|x| {
                    let key = crate::input::display_chord(key);
                    let key = text_width(ui, &key, &key_font);
                    x + text_width(ui, button.label, &font) + key
                        < rect.width() - KEY_CLEARANCE - corner.x
                })
            });
        match button.style {
            ButtonStyle::Cell(icon) => {
                paint_icon(
                    ui,
                    cell_rect(rect, cell_icon(), icon, binding.is_some()),
                    icon,
                );
            }
            ButtonStyle::IconRow(icon) => {
                paint_icon(ui, row_icon_rect(rect, row_icon()), icon);
                row_label(row_text());
            }
            ButtonStyle::CommandRow(icon, _) => {
                if let Some(icon) = icon {
                    paint_icon(ui, row_icon_rect(rect, command_icon()), icon);
                }
                row_label(command_text());
            }
            ButtonStyle::TextRow => row_label(8.),
            ButtonStyle::Picture(texture)
            | ButtonStyle::PictureCell(texture)
            | ButtonStyle::PictureCommand(texture) => {
                paint_picture(ui, rect, button.style, texture, enabled);
                if let Some(x) = label_x {
                    row_label(x);
                }
            }
            ButtonStyle::Initials => {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    initials(button.label),
                    font,
                    text,
                );
            }
            ButtonStyle::Centered => {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    button.label,
                    font,
                    text,
                );
            }
        }
        if let Some(binding) = binding {
            // A natural or plain button drawn as a command row (TBH-04)
            // keeps its key in its name, so a screen reader still hears it.
            if matches!(button.style, ButtonStyle::CommandRow(_, true)) {
                let named = format!(
                    "{}{}",
                    button.label,
                    self.shortcut(button.shortcut.unwrap_or_default())
                );
                response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, &named));
            }
            let (at, align) = match button.style {
                ButtonStyle::Cell(_) | ButtonStyle::PictureCell(_) | ButtonStyle::Initials => {
                    (rect.right_bottom() - corner, Align2::RIGHT_BOTTOM)
                }
                _ if tall => (rect.right_bottom() - corner, Align2::RIGHT_BOTTOM),
                ButtonStyle::IconRow(_)
                | ButtonStyle::CommandRow(..)
                | ButtonStyle::TextRow
                | ButtonStyle::PictureCommand(_)
                | ButtonStyle::Picture(_) => {
                    (rect.right_center() - vec2(4., 0.), Align2::RIGHT_CENTER)
                }
                ButtonStyle::Centered => return response,
            };
            painter.text(
                at,
                align,
                crate::input::display_chord(binding),
                key_font,
                text,
            );
        }
        response
    }

    /// `size`, taller when it is a group's first or last row in the form
    /// being drawn (TBH-05; toolbox_rhythm.rs). Icon cells (`row` false)
    /// don't grow.
    fn grown_row(&mut self, ui: &Ui, size: Vec2, row: bool) -> Vec2 {
        match self.toolbar.row_grow {
            Some((layer, grow)) if row && layer == ui.layer_id() => {
                self.toolbar.row_grown = true;
                size + vec2(0., grow.total())
            }
            _ => size,
        }
    }

    pub(crate) fn toolbox_button(&mut self, ui: &mut Ui, tool: Tool, size: Vec2, icon_only: bool) {
        if self.tool_button(ui, tool, size, icon_only, None) {
            self.activate(tool);
        }
    }

    /// Draws a tool's button; true when it was clicked (the caller starts
    /// the tool). `lit` is the tool command's own answer (UIC-223) when a
    /// form draws it; `None` reads the live tool here.
    pub(crate) fn tool_button(
        &mut self,
        ui: &mut Ui,
        tool: Tool,
        size: Vec2,
        icon_only: bool,
        lit: Option<bool>,
    ) -> bool {
        let active = lit.unwrap_or_else(|| {
            self.editor
                .session
                .live
                .as_ref()
                .is_some_and(|l| l.tool == tool)
        });
        let face = ToolFace {
            active,
            label: tool.label(),
            tag: None,
            binding: Some(tool.label()),
        };
        let response = self.tool_cell(ui, tool, size, icon_only, face);
        let clicked = response.clicked();
        let tip = crate::ui_text::with_cut_text(
            &response,
            &format!(
                "{} · {}. Click again to drop. Shortcut: {}",
                tool.label(),
                tool_info::info(tool).tooltip,
                self.bindings
                    .get(tool.label())
                    .filter(|s| !s.is_empty())
                    .map(String::as_str)
                    .unwrap_or("unassigned"),
            ),
        );
        response.on_hover_text(crate::ui_text::hover_text(&tip));
        clicked
    }

    /// A tool's cell: the bordered tool button showing `face`. The caller
    /// runs the click and sets the tooltip (batch 7: a form's Cube, Sphere
    /// and Cylinder wear their held variant).
    pub(crate) fn tool_cell(
        &mut self,
        ui: &mut Ui,
        tool: Tool,
        size: Vec2,
        icon_only: bool,
        face: ToolFace,
    ) -> Response {
        let active = face.active;
        let size = self.grown_row(ui, size, !icon_only);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        #[cfg(test)]
        crate::ui_inventory::button("toolbox", tool.label());
        self.toolbox_rects.insert(tool.label().into(), rect);
        chrome::own_activation(ui, &response);
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, face.label));
        let fill = chrome::button_fill(&response, active);
        ui.painter().rect_filled(rect, 2., fill);
        ui.painter().rect_stroke(
            rect,
            2.,
            Stroke::new(1.0f32, chrome::border()),
            StrokeKind::Inside,
        );
        chrome::button_rim(ui, rect, 2., &response, active);
        // Text only (the maintainer, 2026-11-30): Compact's or the
        // Collapsed pop-out's buttons with their names alone.
        let text_only =
            !icon_only && self.toolbar.bar_icons == Some(crate::form::command_form::IconMode::Text);
        let icon_rect = if icon_only {
            Rect::from_center_size(rect.center(), vec2(cell_icon(), cell_icon()))
        } else {
            row_icon_rect(rect, row_icon())
        };
        if !text_only {
            icons::paint(ui, icon_rect, tool_info::info(tool).icon);
        }
        if let Some(tag) = face.tag {
            let badged = (!text_only).then_some(icon_rect);
            crate::button_badge::paint(ui, rect, badged, tag, active);
        }
        let text = chrome::button_ink(&response, active);
        if !icon_only {
            let x = if text_only { 8. } else { row_text() };
            // A long name is cut with "…" and shows in full in the
            // tooltip (UIC-319).
            let font = crate::typography::standard_font();
            let shown =
                crate::button_variants::fit_label(ui, face.label, &font, rect.width() - x - 4.);
            let cut = shown != face.label;
            crate::ui_text::note_cut(&response, cut.then_some(face.label));
            ui.painter().text(
                rect.left_center() + vec2(x, 0.),
                Align2::LEFT_CENTER,
                shown,
                font,
                text,
            );
        } else {
            crate::ui_text::note_cut(&response, None);
        }
        // The Collapsed pop-out draws no keys (they stay in the
        // tooltips), nor does Compact with names unless the form asks
        // (TMB-13; the maintainer, 2026-11-30).
        let named_compact =
            self.toolbar.drawing_compact && !icon_only && !self.toolbar.compact_keys;
        if let Some(binding) = face
            .binding
            .filter(|_| !self.toolbar.drawing_popout && !named_compact)
            .and_then(|action| self.bindings.get(action))
            .filter(|s| !s.is_empty())
        {
            let key = crate::input::display_chord(binding);
            let font = FontId::proportional(if icon_only {
                KEY_SIZE
            } else {
                crate::typography::STANDARD_SIZE
            });
            // Two to a row (Create's mode tools) a long key would cover
            // the name; it stays in the tooltip.
            let name = crate::typography::standard_font();
            let fits = icon_only
                || row_text() + text_width(ui, face.label, &name) + text_width(ui, &key, &font)
                    < rect.width() - KEY_CLEARANCE - KEY_CORNER.x;
            if fits {
                let at = rect.right_bottom() - KEY_CORNER;
                ui.painter().text(at, Align2::RIGHT_BOTTOM, key, font, text);
            }
        }
        chrome::focus(ui, rect, &response);
        response
    }

    pub(crate) fn toolbox(&mut self, ui: &mut Ui) {
        chrome::apply(ui);
        self.help_region(ui.max_rect(), crate::help_mode::TOOLBOX);
        self.follow_tab_set();
        if self.toolbox_collapsed(ui) {
            return;
        }
        self.toolbar.flyout = None;
        self.toolbar.flyout_rect = None;
        let mut panel = ui.max_rect().expand(4.);
        let combined = !self.layouts.mixed_dock;
        let area = ui.available_rect_before_wrap();
        let compact = self.toolbar_mode() == crate::toolbar_mode::ToolbarMode::Compact;
        // Jason, 2026-11-01: a deliberate step away from the reference layout
        // (PAR-014). The rows shared by every tab (transforms, Mesh Cleanup,
        // New Mesh) span the full width at the top; the tabs sit on the LEFT,
        // spanning only the part they switch, and look like tabs: the active
        // one joins the content, the others are darker and set back.
        // TMB-28: the Transform row, Mesh Cleanup and New Mesh show only in
        // Open; their keys work in every mode.
        let none = Rect::from_min_max(area.min, pos2(area.right(), area.top() - 4.));
        let top = if compact {
            none
        } else {
            self.shared_rows(ui, area).unwrap_or(none)
        };
        let body = Rect::from_min_max(pos2(area.left(), top.bottom() + 4.), area.max);
        // A set with one tab (or none) draws no strip (Jason, 2026-11-23).
        let categories = (self.layouts.tool_tabs_horizontal.is_none())
            .then(|| self.tool_categories(ui))
            .filter(|tabs| tabs.entries.len() > 1);
        self.tool_list_min = categories
            .as_ref()
            .map_or(tool_split::LIST_MIN_HEIGHT, |tabs| {
                tabs.compact.max(tool_split::LIST_MIN_HEIGHT)
            });
        // The tool drawer on top and Tool Properties below, each scrolling
        // on its own, split by a divider the user drags (Jason, 2026-11-08).
        // The split doesn't depend on the tab, so every tab behaves alike.
        let active = Some(self.tool_properties_title()).filter(|t| *t != "Tool Properties");
        if tool_split::activated(&mut self.tool_split_seen, active) {
            self.tool_split = tool_split::take_over(self.tool_split);
        }
        // MN-08: a maximised Tool Properties fills the column; a maximised
        // tool drawer hides it.
        use operandi_layout::Pane;
        let props_height = if !combined || self.panel_maximized == Some(Pane::Toolbox) {
            0.
        } else if self.tool_properties_open && self.panel_maximized == Some(Pane::ToolProperties) {
            body.height()
        } else if self.tool_properties_open {
            let total = (body.height() - tool_split::DIVIDER_HEIGHT).max(0.);
            self.tool_split_total = total.max(1.);
            tool_split::props_height(total, self.tool_split, self.tool_list_min)
        } else {
            // Folded: just the header, at the bottom.
            self.toolbox_rects
                .get("Tool Properties")
                .map_or(row_height(), |r| r.height())
                + ui.spacing().item_spacing.y
        };
        // Compact (Jason, 2026-11-28): the tool bar is its icon column
        // only; Tool Properties pops out beside it while a tool is active.
        // TMB-44: with a Tool Properties panel elsewhere the bar has none.
        let props_away = self.tool_properties_elsewhere();
        // Sylvain, 2026-12-02: a narrow Open bar shows Tool Properties as
        // Compact's popover too; there's no room for its fields below.
        let popover = compact || self.open_props_popover();
        let compact_here = (popover || props_away) && combined && self.panel_maximized.is_none();
        let props_height = if compact_here { 0. } else { props_height };
        let divider = if combined && self.tool_properties_open && !compact_here {
            tool_split::DIVIDER_HEIGHT
        } else {
            0.
        };
        let drawer_bottom = (body.bottom() - props_height - divider).max(body.top());
        let compact_look = self.fit_compact_column(ui);
        // The tab strip is part of the bar (Sylvain, 2026-12-02).
        let strip_width = if categories.is_some() {
            crate::toolbar_mode::INNER_STRIP_WIDTH
        } else {
            0.
        };
        let icons = self.compact_bar_width() - self.inner_strip_width() - 2. * DOCK_PANEL_INSET;
        // The bar: Compact's icon column and strip, or the whole panel.
        let column = if compact_here && compact {
            Rect::from_min_max(
                panel.min,
                pos2(
                    (body.left() + icons + DOCK_PANEL_INSET + strip_width).min(panel.right()),
                    panel.bottom(),
                ),
            )
        } else {
            panel
        };
        if combined && !self.is_floating(floating::Panel::Toolbox) && !compact_here {
            panel.max.y = drawer_bottom;
        }
        self.panel_dot(
            ui,
            crate::panel_dot::Dot::Side(floating::Panel::Toolbox),
            panel,
            Some(crate::panel_dot::header_edge(panel, 16.)),
        );
        let mut list_rect = Rect::from_min_max(body.min, pos2(body.right(), drawer_bottom));
        let props_rect =
            Rect::from_min_max(pos2(body.left(), body.bottom() - props_height), body.max);
        if compact_here && compact {
            list_rect.max.x = (body.left() + icons).min(body.right());
        }
        // TMB-06: the tabs run down the right of the tools they switch,
        // under the rows every tab shares and above Tool Properties.
        let strip = Rect::from_min_max(
            pos2(column.right() - strip_width, body.top()),
            pos2(column.right(), drawer_bottom),
        );
        // The tools keep the panel's inset from the tabs, as from its edge.
        list_rect.max.x = list_rect
            .max
            .x
            .min(strip.left() - DOCK_PANEL_INSET)
            .max(list_rect.min.x);
        // Tool Properties' pop-out, as wide as the bar is in Open.
        let popout_width = if self.layouts.mixed_dock {
            Some(
                self.toolbar
                    .popout_width
                    .unwrap_or(crate::toolbar_mode::OPEN_DEFAULT),
            )
        } else {
            compact_here.then_some(panel.width().max(crate::toolbar_mode::PROPS_MIN_BAR))
        };
        if let Some(width) = popout_width.filter(|_| popover && !props_away) {
            self.tool_properties_popout(ui, column, width);
        }
        if combined {
            for (pane, rect) in [
                (Pane::Toolbox, list_rect),
                (Pane::ToolProperties, props_rect),
            ] {
                if rect.height() > 1. {
                    self.side_panel_rects.insert(pane, rect);
                } else {
                    self.side_panel_rects.remove(&pane);
                }
            }
        }
        self.bar_tabs(ui, categories.as_ref(), strip, column);
        if combined && self.tool_properties_open && !compact_here {
            // Full width, like Tool Properties below it.
            let line = Rect::from_min_max(
                pos2(body.left(), list_rect.bottom()),
                pos2(body.right(), props_rect.top()),
            );
            ui.painter().hline(
                line.x_range(),
                line.center().y,
                Stroke::new(1.0f32, theme::border()),
            );
            // The grab reaches EDGE_GRAB either side of the line, like the
            // side panels' edges.
            self.tool_divider_rect =
                Rect::from_center_size(line.center(), vec2(line.width(), 2. * layout::EDGE_GRAB));
            self.tool_divider_layer = Some(ui.layer_id());
        }
        self.tool_list(ui, list_rect, compact, compact_look);
        if combined && !compact_here {
            self.tool_properties_panel(ui, props_rect, !self.is_floating(floating::Panel::Toolbox));
        }
    }

    /// The toolbox as an extra copy (the Panels pie's popover, a Layout
    /// menu copy): always the full Open view, whatever mode the docked
    /// bar is in (Jason, 2026-12-22: Compact or Collapsed on the left bar
    /// spoiled the floating one). The docked bar's mode and its per-frame
    /// rects are put back afterwards, so the copy can't move its strip,
    /// pop-out or flyout.
    pub(crate) fn toolbox_full(&mut self, ui: &mut Ui) {
        let mode = self.layouts.toolbar_mode;
        let t = &self.toolbar;
        let kept = (
            t.grip_width,
            t.strip_rect,
            t.popout_rect,
            t.flyout,
            t.flyout_rect,
            t.compact_fit,
        );
        self.layouts.toolbar_mode = crate::toolbar_mode::ToolbarMode::Open;
        self.toolbar.grip_width = None;
        self.toolbox(ui);
        self.layouts.toolbar_mode = mode;
        let t = &mut self.toolbar;
        (
            t.grip_width,
            t.strip_rect,
            t.popout_rect,
            t.flyout,
            t.flyout_rect,
            t.compact_fit,
        ) = kept;
    }

    /// The tool drawer: the shown tab's form in a scroll area with no
    /// scroll bar unless Tool Bar Scroll Bars is on, plus its scroll arrows.
    fn tool_list(
        &mut self,
        ui: &mut Ui,
        list_rect: Rect,
        compact: bool,
        compact_look: crate::toolbar_mode::BarButtons,
    ) {
        // A child, not a scope: a row wider than the drawer (the UV form's
        // in the column layouts, no longer masked by the tab strip's band)
        // must not widen the column frame after frame.
        self.toolbox_rects
            .insert(crate::tool_tab_cycle::DRAWER.into(), list_rect);
        let mut list = ui.new_child(UiBuilder::new().id_salt("toolbox-list").max_rect(list_rect));
        list.set_clip_rect(list.clip_rect().intersect(list_rect));
        {
            let ui = &mut list;
            // Jason, 2026-11-28: no scroll bar; the wheel, or dragging the
            // tools up and down, scrolls them, and an arrow at the top or
            // bottom shows there are more (toolbar_mode.rs). A flick keeps
            // them coasting (Jason, 2026-12-15; toolbox_flick.rs), which
            // does the drag itself, so the area takes only the wheel.
            let jump = crate::toolbar_mode::take_scroll_jump(ui);
            let flick_id = ui.id().with("toolbox-flick");
            // Tool Bar Scroll Bars (Jason, 2026-12-19; off by default)
            // adds a bar beside the tools: the drag stays off its strip.
            use crate::window_layout::toolbar_scroll_bars as bars;
            let area = ScrollArea::vertical()
                .id_salt("toolbox-body")
                .auto_shrink([false, false])
                .max_height(list_rect.height());
            let mut area = bars::configure(ui, area, egui::scroll_area::ScrollSource::MOUSE_WHEEL);
            let tools = bars::tools_rect(list_rect);
            if let Some(offset) =
                crate::window_layout::toolbox_flick::before(ui, tools, flick_id, jump)
            {
                area = area.vertical_scroll_offset(offset);
            }
            let scrolled = area.show(ui, |ui| {
                bars::leave_room(ui);
                // Every tab is a form (layouts stage 3, toolbox_form.rs):
                // each form draws its own section headers.
                // Every set has at least one tab now.
                let Some(shown) = self.shown_category() else {
                    return;
                };
                let form = self.tab_form(shown);
                // TMB-03, TMB-04: Compact draws the same form as one
                // column of icons (toolbox_form.rs).
                // TMB-15: a Compact tool shows its name sooner.
                if compact {
                    ui.style_mut().interaction.tooltip_delay = crate::toolbar_mode::tooltip_delay();
                }
                self.toolbar.drawing_compact = compact;
                self.toolbar.bar_icons = compact.then(|| compact_look.icon_mode());
                self.draw_form(ui, &form);
                self.toolbar.drawing_compact = false;
                self.toolbar.bar_icons = None;
            });
            crate::window_layout::toolbox_flick::after(ui, flick_id, &scrolled);
            self.tool_scroll_cues(ui, &scrolled);
        }
    }

    /// TMB-09: Collapsed is only the tab strip (toolbar_collapsed.rs). In
    /// the dock tree the views draw it in this column (`collapsed_float`)
    /// and the pane itself stays empty. True when Collapsed.
    fn toolbox_collapsed(&mut self, ui: &mut Ui) -> bool {
        if self.toolbar_mode() != crate::toolbar_mode::ToolbarMode::Collapsed {
            return false;
        }
        self.toolbar.strip_rect = None;
        if !self.toolbar.collapsed_column {
            self.collapsed_toolbar(ui);
        }
        true
    }

    /// The rows every tab shares (Jason, 2026-11-01; TMB-28): Transform,
    /// Move, Rotate and Scale, then Mesh Cleanup and New Mesh, across the
    /// bar's full width. As the bar narrows (Sylvain, 2026-12-02) the four
    /// wrap two to a row and the two commands stack; narrower than two
    /// icon cells they hide, as in Compact (their keys still work).
    /// The Setup set adds Compensation under them.
    /// Returns the rows' rect, or `None` when hidden.
    fn shared_rows(&mut self, ui: &mut Ui, area: Rect) -> Option<Rect> {
        let spacing = 2.;
        let fits = |per: f32| (area.width() - spacing * (per - 1.)) / per >= cell_height();
        let per = [4_usize, 2].into_iter().find(|&n| fits(n as f32))?;
        let rect = ui
            .scope_builder(UiBuilder::new().max_rect(area), |ui| {
                let width = (ui.available_width() - spacing * (per as f32 - 1.)) / per as f32;
                let transforms = [Tool::Transform, Tool::Move, Tool::Rotate, Tool::Scale];
                for row in transforms.chunks(per) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = spacing;
                        for &tool in row {
                            self.toolbox_button(ui, tool, vec2(width, cell_height()), true);
                        }
                    });
                }
                // Persistent text-only common modeling actions: side by
                // side with the four across, else one to a row.
                let side_by_side = per == 4;
                let half = if side_by_side {
                    (ui.available_width() - spacing) / 2.
                } else {
                    ui.available_width()
                };
                let mut draw = |ui: &mut Ui| {
                    ui.spacing_mut().item_spacing.x = spacing;
                    self.mesh_cleanup_button(ui, half);
                    self.new_mesh_button(ui, half);
                };
                if side_by_side {
                    ui.horizontal(|ui| draw(ui));
                } else {
                    draw(ui);
                }
                if self.layouts.tool_set == ToolSet::Setup {
                    self.compensation_check(ui);
                }
            })
            .response
            .rect;
        Some(rect)
    }

    /// Setup's Compensation checkbox, in view whichever Setup tab is open
    /// (#938, iKnut; Jason's OK 2026-12-30, TMB-28).
    fn compensation_check(&mut self, ui: &mut Ui) {
        let mut on = self.editor.rig_compensation;
        let check = ui
            .scope(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.checkbox(&mut on, "Compensation")
            })
            .inner;
        self.toolbox_rects
            .insert(SHARED_COMPENSATION.into(), check.rect);
        if check.clicked() && !self.has_modal() {
            self.execute(&format!("operandi.rig.compensation on:{on}"));
        }
        check.on_hover_text(
            "Compensation · items stay where they are when you parent, unparent or constrain them",
        );
    }

    fn mesh_cleanup_button(&mut self, ui: &mut Ui, width: f32) {
        let cleanup = CommandButton {
            size: vec2(width, TEXT_ROW_HEIGHT),
            shortcut: None,
            ..CommandButton::row(ui, "Mesh Cleanup", "Mesh Cleanup...", ButtonStyle::Centered)
        };
        let cleanup = self.command_button(ui, cleanup);
        if cleanup.clicked() && !self.has_modal() {
            self.open_mesh_cleanup();
        }
        cleanup.on_hover_text("Mesh Cleanup... · remove supported floating vertices");
    }

    fn new_mesh_button(&mut self, ui: &mut Ui, width: f32) {
        let new_mesh = CommandButton {
            size: vec2(width, TEXT_ROW_HEIGHT),
            shortcut: None,
            ..CommandButton::row(ui, "New Mesh", "New Mesh", ButtonStyle::Centered)
        };
        let new_mesh = self.command_button(ui, new_mesh);
        if new_mesh.clicked() && !self.has_modal() {
            self.new_mesh_here();
        }
        let binding = self
            .bindings
            .get("New Mesh")
            .filter(|b| !b.is_empty())
            .map(|b| format!(" · {b}"))
            .unwrap_or_default();
        new_mesh.on_hover_text(format!("New Mesh{binding}"));
    }

    /// Compact's buttons with names: the column fits the widest name in
    /// the set's tabs (the maintainer, 2026-11-30). Returns Compact's look.
    fn fit_compact_column(&mut self, ui: &Ui) -> crate::toolbar_mode::BarButtons {
        let compact_look = self
            .bar_buttons(crate::toolbar_mode::ToolbarMode::Compact)
            .unwrap_or(crate::toolbar_mode::BarButtons::Icons);
        self.toolbar.compact_fit =
            (compact_look != crate::toolbar_mode::BarButtons::Icons).then(|| {
                let forms: Vec<String> = self
                    .set_tabs(self.layouts.tool_set)
                    .into_iter()
                    .map(|tab| self.tab_form(tab))
                    .collect();
                let forms: Vec<&str> = forms.iter().map(String::as_str).collect();
                self.bar_fit_width(ui.ctx(), &forms, compact_look.icon_mode(), true)
            });
        compact_look
    }

    /// The bar's tab strip in `strip` with its grip down `column`'s right
    /// edge, or with one tab, the grip alone (TMB-06, TMB-13).
    fn bar_tabs(
        &mut self,
        ui: &mut Ui,
        categories: Option<&CategoryTabs>,
        strip: Rect,
        column: Rect,
    ) {
        if let Some(categories) = categories {
            self.tool_tab_strip(ui, categories, strip, column);
        } else {
            self.toolbar.strip_rect = None;
            let grip = Rect::from_min_max(
                pos2(
                    column.right() - crate::toolbar_mode::STRIP_EDGE_GRAB,
                    column.top(),
                ),
                column.max,
            );
            self.strip_edge(ui, grip, column);
        }
    }

    pub(crate) fn tool_categories(&self, ui: &Ui) -> CategoryTabs {
        // The set decides the tabs (Jason, 2026-11-23), in the order the
        // user dragged them to (TMB-41, tool_tab_order.rs).
        let categories = self.ordered_tabs();
        let entries: Vec<_> = categories
            .into_iter()
            .map(|category| {
                let label = ui.painter().layout_no_wrap(
                    self.category_tab_label(category),
                    FontId::proportional(CATEGORY_FONT_SIZE),
                    chrome::text(),
                );
                (category, label.size().x)
            })
            .collect();
        let gaps = 2. * entries.len().saturating_sub(1) as f32;
        let pixels = ui.ctx().pixels_per_point();
        let labels = entries.iter().map(|&(_, length)| length).sum();
        let compact = entries
            .iter()
            .map(|&(_, length)| ((length + 4.) * pixels).ceil() / pixels)
            .sum::<f32>()
            + gaps;
        let natural = entries
            .iter()
            .map(|&(_, length)| (length + 10.).max(46.))
            .sum::<f32>()
            + gaps;
        CategoryTabs {
            entries,
            gaps,
            labels,
            compact,
            natural,
        }
    }

    // UIC-100: retain the original rotated type, outline and active edge.
    pub(crate) fn vertical_tool_tabs(
        &mut self,
        ui: &mut Ui,
        tabs: Rect,
        categories: &CategoryTabs,
    ) -> bool {
        let pixels = ui.ctx().pixels_per_point();
        ui.scope_builder(UiBuilder::new().max_rect(tabs), |ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            // Tabs are at least 46 long; when that doesn't fit the strip
            // (a short tool drawer) they share whatever room is left
            // between the labels, up to 5 points at each end (Jason,
            // 2026-12-31: the names looked tight) and down to none (Linux's
            // larger UI font in the smallest window, 2026-11-14).
            let (pad, floor) = if categories.natural <= tabs.height() {
                (10., 46.)
            } else {
                let spare = tabs.height() - categories.gaps - categories.labels;
                // Less a physical pixel per tab for the rounding up below.
                let rounding = categories.entries.len() as f32 / pixels;
                (
                    ((spare - rounding) / categories.entries.len() as f32).clamp(0., 10.),
                    0.,
                )
            };
            // Collapsed with nothing popped out: no tab is open, so none
            // shows the open tab's edge (Sylvain, 2026-11-30).
            let none_open = self.toolbar_mode() == crate::toolbar_mode::ToolbarMode::Collapsed
                && self.toolbar.flyout.is_none();
            for (index, (category, length)) in categories.entries.iter().copied().enumerate() {
                let label = self.category_tab_label(category);
                let active = !none_open && self.shown_category() == Some(category);
                let height = (length + pad).max(floor);
                let scale = ui.ctx().pixels_per_point();
                let height = (height * scale).ceil() / scale;
                let (hit, response) = ui
                    .allocate_exact_size(vec2(CATEGORY_HIT_WIDTH, height), Sense::click_and_drag());
                // Flush with the panel's outer edge. The active tab reaches the
                // content edge; the others are set back from it.
                let left = tabs.right() - CATEGORY_BAND + if active { 0. } else { 3. };
                let rect =
                    Rect::from_min_max(pos2(left, hit.top()), pos2(tabs.right(), hit.bottom()));
                let corners = category_corners(index, categories.entries.len());
                let fill = if active {
                    chrome::background()
                } else if response.hovered() {
                    chrome::hover()
                } else {
                    chrome::header()
                };
                ui.painter().rect_filled(rect, corners, fill);
                // Outline the outer three sides only, so the active tab opens
                // into the content; an orange edge marks it.
                let stroke = Stroke::new(1.0f32, chrome::border());
                let (ll, t, b, r) = (
                    rect.left(),
                    rect.top() + 0.5,
                    rect.bottom() - 0.5,
                    rect.right() - 0.5,
                );
                ui.painter().line_segment([pos2(ll, t), pos2(r, t)], stroke);
                ui.painter().line_segment([pos2(r, t), pos2(r, b)], stroke);
                ui.painter().line_segment([pos2(r, b), pos2(ll, b)], stroke);
                if active {
                    ui.painter().rect_filled(
                        Rect::from_min_max(pos2(rect.right() - 2., rect.top()), rect.max),
                        CornerRadius {
                            ne: 3,
                            se: 3,
                            ..CornerRadius::ZERO
                        },
                        chrome::active(),
                    );
                }
                let text = category_text(ui, &label, rect, category_color(active));
                let ink = text.visual_bounding_rect();
                ui.painter().add(text);
                self.tool_tab_drag(ui, category, &response);
                self.category_response(ui, category, response, hit, rect, ink);
            }
            self.finish_tool_tab_drag(ui, tabs)
        })
        .inner
    }

    // D-07 assigns orientation by dock side. UIC-71 and UIC-193 give the
    // standalone strip the same grip and floating behaviour as other panels.
    pub(crate) fn tool_tabs_panel(&mut self, ui: &mut Ui, panel: Rect) {
        chrome::apply(ui);
        let area = ui.max_rect();
        self.help_region(area, crate::help_mode::TOOLBOX);
        self.panel_dot(
            ui,
            crate::panel_dot::Dot::ToolTabs,
            panel,
            Some(crate::panel_dot::header_edge(
                panel,
                CATEGORY_HIT_WIDTH + DOCK_PANEL_INSET,
            )),
        );
        self.follow_tab_set();
        let categories = self.tool_categories(ui);
        if categories.entries.len() <= 1 {
            return;
        }
        // TMB-02: always a vertical strip.
        let strip = Rect::from_min_max(
            area.min,
            pos2(
                (area.left() + CATEGORY_HIT_WIDTH).min(area.right()),
                area.bottom(),
            ),
        );
        if strip.height() < categories.compact {
            let mut child = ui.new_child(UiBuilder::new().max_rect(strip));
            child.set_clip_rect(child.clip_rect().intersect(strip));
            ScrollArea::vertical()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(&mut child, |ui| {
                    let tabs = Rect::from_min_size(
                        ui.cursor().min,
                        vec2(strip.width(), categories.compact),
                    );
                    self.vertical_tool_tabs(ui, tabs, &categories);
                });
        } else {
            self.vertical_tool_tabs(ui, strip, &categories);
        }
    }

    fn category_response(
        &mut self,
        ui: &Ui,
        category: Category,
        response: Response,
        hit: Rect,
        surface: Rect,
        ink: Rect,
    ) {
        let label = self.category_tab_label(category);
        let active = self.shown_category() == Some(category);
        self.toolbox_rects.insert(format!("Category {label}"), hit);
        self.toolbox_rects
            .insert(format!("Category {label} surface"), surface);
        self.toolbox_rects
            .insert(format!("Category {label} ink"), ink);
        chrome::own_activation(ui, &response);
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::SelectableLabel, true, active, &label)
        });
        chrome::focus(ui, surface, &response);
        if response.clicked() && self.confirm_fields() {
            self.category = category;
        }
        // Collapsed: while this tab's pop-out is open its tooltip would
        // cover the tools, so it doesn't show (Sylvain, 2026-11-30).
        if self.toolbar.flyout == Some(category) {
            return;
        }
        let keys = self.tool_tab_keys_hint();
        response.on_hover_text(format!("{label} category · changes the toolbox only{keys}"));
    }

    /// Whether the message line (the app's status text) sits in a thin
    /// strip at the bottom of Tool Properties (Jason, 2026-11-19) rather
    /// than under each view: whenever Tool Properties is docked in the main
    /// window and showing. Help text, which needs room, stays in the view.
    /// Provisional: only dock-tree layouts (every shipped layout now); an
    /// older fixed-column layout keeps the line under its views.
    pub(crate) fn message_line_in_tool_properties(&self) -> bool {
        if !self.layouts.mixed_dock || self.status.starts_with("Help:") {
            return false;
        }
        // The bottom mode bar's row always carries the message line, so the
        // views never show a second one (Jason, 2026-11-19: "Ready" twice
        // with the left column collapsed).
        if self.layouts.mode_bar_bottom {
            return true;
        }
        if self.layouts.left_collapsed {
            return false;
        }
        self.views
            .main
            .tiles
            .find_pane(&operandi_layout::Pane::ToolProperties)
            .is_some_and(|id| self.views.main.tiles.is_visible(id))
    }

    /// The thin message strip at the bottom of Tool Properties.
    pub(crate) fn message_line(&mut self, ui: &mut Ui, strip: Rect) {
        ui.painter().hline(
            strip.x_range(),
            strip.top(),
            Stroke::new(1.0f32, theme::border()),
        );
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt("message-line")
                .max_rect(strip.shrink2(vec2(4., 1.)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.set_clip_rect(child.clip_rect().intersect(strip));
        let response = child.add(
            egui::Label::new(
                RichText::new(&self.status)
                    .size(11.)
                    .color(theme::weak_text()),
            )
            .truncate(),
        );
        self.layouts.message_line_rect = Some(response.rect);
    }

    pub(crate) fn tool_properties_panel(&mut self, parent: &mut Ui, rect: Rect, docked: bool) {
        // With the mode bar at the bottom of a dock-tree layout, the
        // message line sits in that bottom row instead (views.rs).
        let in_band = self.layouts.mixed_dock && self.layouts.mode_bar_bottom;
        let rect = if docked
            && !in_band
            && self.layouts.message_line_here
            && !self.status.starts_with("Help:")
        {
            let strip = Rect::from_min_max(
                pos2(
                    rect.left(),
                    (rect.bottom() - MESSAGE_LINE_HEIGHT).max(rect.top()),
                ),
                rect.max,
            );
            self.message_line(parent, strip);
            Rect::from_min_max(rect.min, pos2(rect.right(), strip.top()))
        } else {
            rect
        };
        let parent_clip = parent.clip_rect();
        let mut child = parent.new_child(
            UiBuilder::new()
                .id_salt("tool-properties-panel")
                .max_rect(rect),
        );
        child.set_clip_rect(child.clip_rect().intersect(rect));
        let ui = &mut child;
        chrome::apply(ui);
        // UIC-71: Tool Properties has its own corner grip even in the stock
        // arrangement, where it still shares the toolbox's outer chrome.
        let title = self.tool_properties_title();
        let header = ui
            .scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                // Egui rounds the header button to its pixel grid.
                ui.set_clip_rect(parent_clip.intersect(rect.expand(1.)));
                chrome::disclosure(ui, "tool-properties", title, self.tool_properties_open)
            })
            .inner;
        if docked {
            let panel = if self.layouts.mixed_dock {
                rect.expand(DOCK_PANEL_INSET)
            } else {
                rect.expand2(vec2(DOCK_PANEL_INSET, 0.))
            };
            self.panel_dot(
                parent,
                crate::panel_dot::Dot::ToolProperties,
                panel,
                Some(crate::panel_dot::header_edge(
                    panel,
                    header.rect.bottom() - panel.top(),
                )),
            );
        }
        self.toolbox_rects
            .insert("Tool Properties".into(), header.rect);
        // Help mode (help_mode.rs): the header and an empty panel name
        // Tool Properties; the rows under it, the tool that fills them.
        self.help_region(rect, crate::help_mode::TOOL_PROPERTIES);
        let rows = Rect::from_min_max(pos2(rect.left(), header.rect.bottom()), rect.max);
        self.help_region(rows, crate::help_mode::tool_help_id(title));
        if header.clicked() && self.confirm_fields() {
            self.tool_properties_open = !self.tool_properties_open;
        }
        if self.tool_properties_open {
            ScrollArea::vertical()
                .id_salt("tool-property-body")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // GitHub #31: rows stop short of the scroll bar, as in
                    // Item Properties. The bar widens over the content
                    // when the pointer nears it and covered the fields'
                    // slide arrows on the right.
                    let room = crate::form::layout::scroll_bar_room(ui);
                    ui.set_max_width((ui.available_width() - room).max(0.));
                    crate::form::rows::scope(ui, "tool-properties", |ui| {
                        self.parameters(ui);
                        self.kit_tool_sections(ui);
                    })
                });
        }
    }
}

impl Operandi {
    /// A tab's name in the strip: a toolbox set names its own (PNT-211).
    pub(crate) fn category_tab_label(&self, c: Category) -> String {
        if let Some(label) = self.user_tab_label(c) {
            return label;
        }
        if let Some(label) = self.paint_set_label(c) {
            return label.to_owned();
        }
        c.label().to_owned()
    }
}

// Leave room for the lower-right chord beside the key diamond (UIC-23).
fn cell_rect(cell: Rect, side: f32, icon: icons::Icon, chord: bool) -> Rect {
    let centered = Rect::from_center_size(cell.center(), Vec2::splat(side));
    if chord
        && matches!(
            icon,
            icons::Icon::AnimateKeyItems
                | icons::Icon::AnimateKeyPosition
                | icons::Icon::AnimateKeyRotation
        )
    {
        let margin = 3.;
        let spare = (centered.left() - cell.left() - margin).max(0.);
        return centered.translate(vec2(-spare.min(side * 0.45), 0.));
    }
    centered
}

#[test]
fn key_diamonds_clear_shortcuts() {
    for side in [24., 32.] {
        let cell = Rect::from_min_size(Pos2::ZERO, vec2(59., 35.));
        for icon in [
            icons::Icon::AnimateKeyItems,
            icons::Icon::AnimateKeyPosition,
            icons::Icon::AnimateKeyRotation,
        ] {
            let at = cell_rect(cell, side, icon, true);
            assert!(cell.contains_rect(at));
            assert!(at.left() + side * 0.38 < 21.);
            assert_eq!(cell_rect(cell, side, icon, false).center(), cell.center());
            let narrow = Rect::from_min_size(Pos2::ZERO, Vec2::splat(side + 2.));
            assert_eq!(
                cell_rect(narrow, side, icon, true).center(),
                narrow.center()
            );
        }
    }
}
