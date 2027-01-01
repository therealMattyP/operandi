//! The Viewport Properties panel (VP-10..46, BEHAVIOR-VIEWPORT-BUTTONS,
//! layout from LAYOUT-PROPERTIES-PANEL v1.2): O over a view (near the
//! pointer), the header gear (hanging under it) or View > Viewport
//! Properties opens it for that view. Unpinned it is a popover that closes
//! when the pointer leaves it; the circle in its title bar pins it as a
//! floating panel that stays, can be dragged and comes back after a
//! relaunch (VP-10..19, UIC-62/64).
//!
//! Its tabs, sections and rows are declared for the shared form component
//! in panel mode (form::panel, UIC-100..126): labels right-aligned on one
//! edge, checkboxes with their name beside the box, every choice a
//! dropdown, greyed rows kept in place. These are view settings, not
//! channels, so rows have no status light (VP-40..46).
//!
//! Every row edits the target view's own settings live (`display`, and
//! `camera` for the view type, VP-20..24). A row that also appears
//! elsewhere (the header's shading selector and Display menu) is the same
//! setting, never a copy. View settings save with the layout without undo.
//! A live kit's Options tab edits the same undoable scene settings as the
//! Render item. It is separate from the view presets.
use crate::form::{Kind, Row, Unit, Value, Values, When, panel};
use crate::popup_title::{TitleAction, title_bar};
use crate::render::cycles_view_settings::SETTINGS_HEIGHT;
use crate::unavailable::{Gate, unless};
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use view_display::{
    Background, MarkShow, Overlay, ReplicatorDisplay, ShowVertices, Style, TransparencyMode,
    WorkPlaneShow,
};

/// The panel's tabs, top to bottom on its right edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tab {
    #[default]
    Drawing,
    Visibility,
    Advanced,
    Active,
    Inactive,
    Cycles,
}
impl Tab {
    /// Tabs stored in per-view presets. Cycles settings are user preferences.
    pub const ALL: [Tab; 5] = [
        Tab::Drawing,
        Tab::Visibility,
        Tab::Active,
        Tab::Inactive,
        // Lux Options sits last, just above Cycles Options (Jason 12-19).
        Tab::Advanced,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Tab::Drawing => "Drawing and Control",
            Tab::Visibility => "Visibility",
            Tab::Advanced => "Lux Options",
            Tab::Active => "Active Meshes",
            Tab::Inactive => "Inactive Meshes",
            Tab::Cycles => "Cycles Options",
        }
    }
    fn index(self) -> usize {
        Tab::ALL
            .iter()
            .position(|&t| t == self)
            .unwrap_or(Tab::ALL.len())
    }
}

/// The panel: which view it is open for (its target), and how it shows.
#[derive(Default)]
pub struct Popover {
    /// The target view (VP-10..19): the panel edits it until it closes or O
    /// over another view retargets it.
    pub view: Option<u32>,
    pub tab: Tab,
    /// Temporary selection for the live renderer. Keep the previous
    /// built-in tab for other views, presets and the saved layout.
    kit_options: bool,
    /// Pinned: a floating panel that stays until its circle is clicked
    /// (VP-10..19).
    pub pinned: bool,
    /// The panel's top-left on screen, or with `centred` the point it is
    /// centred on. `None`: it hangs under the target view's gear (opened
    /// from the gear or the View menu).
    pub at: Option<Pos2>,
    /// Opened with O: `at` is the pointer and the panel is centred on it
    /// (#212), until it is pinned or dragged.
    pub centred: bool,
    /// Folded sections ("tab/section"), kept for the user across
    /// openings and launches.
    pub collapsed: BTreeSet<String>,
    /// Where each row, section and tab drew this frame, by key (tests and
    /// the layout check).
    pub rows: BTreeMap<String, Rect>,
    /// One Tab / All Tabs presets and the new-view default (UIC-103).
    pub presets: view_tab_presets::TabPresets,
    /// A preset name being typed in a header menu.
    pub naming: String,
    /// All Tabs ▾'s find field.
    pub find: String,
    /// The tabs ticked for "(new, selected tabs …)".
    pub chosen_tabs: Vec<Tab>,
    /// The pointer was over the panel (or within the roll-off margin)
    /// last frame: the panel owns the keys then.
    pub hovered: bool,
    /// The pointer has been over the panel since it opened: rolling off
    /// closes it only after that (a panel opened from the menu bar starts
    /// away from the pointer).
    entered: bool,
    /// The state last written to disk, so it is saved only on a change.
    saved: Option<SavedState>,
}
impl Popover {
    /// Whether the panel takes the keyboard this frame: while the pointer
    /// is over it (a pinned panel away from the pointer leaves the keys to
    /// the views, so O can retarget it).
    pub fn owns_input(&self) -> bool {
        self.view.is_some() && self.hovered
    }
}

/// What `viewport-properties.json` keeps: folded sections, the last tab,
/// and a pinned panel's view and place (VP-10..19). Older files held only the
/// folded sections and still load.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct SavedState {
    collapsed: BTreeSet<String>,
    tab: Tab,
    pinned: Option<Pinned>,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Pinned {
    view: u32,
    at: [f32; 2],
}
impl SavedState {
    fn parse(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok().or_else(|| {
            serde_json::from_str::<BTreeSet<String>>(text)
                .ok()
                .map(|collapsed| Self {
                    collapsed,
                    ..Self::default()
                })
        })
    }
}

/// Input-map action: open the panel for the view under the pointer.
pub const ACTION: &str = "Viewport Properties";

/// Input-map action (OST-01/02, no factory key): flip Orbit Selected in
/// the active view through [`TOGGLE_ORBIT_SELECTED_LINE`].
pub const TOGGLE_ORBIT_SELECTED: &str = "Toggle Orbit Selected";

/// The script line [`TOGGLE_ORBIT_SELECTED`] runs (OST-03).
pub const TOGGLE_ORBIT_SELECTED_LINE: &str = "operandi.view3d.toggle setting:orbitSelected";

/// The panel's width (points; about 400, VP-40..46).
const POPOVER_WIDTH: f32 = 400.;
/// VP-10..19: an unpinned panel closes once the pointer is this far outside.
const ROLL_OFF: f32 = 8.;
/// Space kept between the panel and the window's top and bottom edges: the
/// panel is never taller than the window less twice this (VP-40..46).
const SCREEN_MARGIN: f32 = 36.;
/// Space under the shown tab's last row.
const BOTTOM_MARGIN: f32 = 6.;

/// Row keys (also what `When` conditions name).
pub(crate) mod key {
    pub const VIEW_TYPE: &str = "view_type";
    pub const CONTROLS: &str = "controls";
    pub const INFO: &str = "info";
    pub const ITEM_MODE_WIREFRAME: &str = "item_mode_wireframe";
    pub const BACKGROUND: &str = "background";
    pub const LIGHTS: &str = "lights";
    pub const CAMERAS: &str = "cameras";
    pub const MESHES: &str = "meshes";
    pub const GRID: &str = "grid";
    pub const WORK_PLANE: &str = "work_plane";
    pub const FADED_GRID: &str = "faded_grid";
    pub const GRID_AXES: &str = "grid_axes";
    pub const LOCATORS: &str = "locators";
    pub const REPLICATORS: &str = "replicators";
    pub const TEXTURE_LOCATORS: &str = "texture_locators";
    pub const PIVOTS: &str = "pivots";
    pub const CENTERS: &str = "centers";
    pub const SCENE_LIGHTING: &str = "scene_lighting";
    pub const SELECTIONS: &str = "selections";
    pub const SELECTION_NORMALS: &str = "selection_normals";
    pub const SELECTED_FILLING: &str = "selected_filling";
    pub const SELECTED_OUTLINE: &str = "selected_outline";
    pub const BACKDROPS: &str = "backdrops";
    pub const BACKDROP_OVERLAY: &str = "backdrop_overlay";
    pub const SYMMETRY_PLANE: &str = "symmetry_plane";
    pub const GROUND_AXES: &str = "ground_axes";
    pub const PLANE_BADGE: &str = "plane_badge";
    pub const TRACKBALL: &str = "trackball";
    pub const ORBIT_SELECTED: &str = "orbit_selected";
    pub const CAMERA_ITEM: &str = "camera_item";
    pub const AMBIENT_INTENSITY: &str = "ambient_intensity";
    pub const AMBIENT_COLOR: &str = "ambient_color";
    pub const MATCAP: &str = "matcap";
    pub const MATCAP_IMAGE: &str = "matcap_image";
    pub const MATCAP_LOAD: &str = "matcap_load";
    pub const INDEPENDENT_POINT_SIZE: &str = "independent_point_size";
    pub const POINT_SIZE: &str = "point_size";
    pub const ROLLOVERS: &str = "rollovers";
    pub const SMOOTHING: &str = "smoothing";
    pub const DISPLACEMENTS: &str = "displacements";
    pub const USE_SHADER_TREE: &str = "use_shader_tree";
    pub const USE_TEXTURE: &str = "use_texture";
    pub const SHADOWS: &str = "shadows";
    pub const UV_SEAMS: &str = "uv_seams";
    pub const WEIGHTS: &str = "weights";
    pub const DISTORTION: &str = "distortion";
    pub const CHECKER: &str = "checker";
    pub const CHECKER_IMAGE: &str = "checker_image";
    pub const CHECKER_FILE: &str = "checker_file";
    pub const CHECKER_LOAD: &str = "checker_load";
    pub const EDGE_WEIGHTS: &str = "edge_weights";
    pub const ONION_SKINS: &str = "onion_skins";
    pub const SHOW_VERTICES: &str = "show_vertices";
    pub const SAME_AS_ACTIVE: &str = "inactive.same_as_active";
    pub const INVISIBLE: &str = "inactive.invisible";
    /// A group's rows: `group(true, STYLE)` is "active.style".
    pub const STYLE: &str = "style";
    pub const OVERLAY: &str = "overlay";
    pub const OPACITY: &str = "opacity";
    pub const WIRE_COLOR: &str = "wire_color";
    pub const SMOOTH_SHADE: &str = "smooth_shade";
    /// A group's Transparency Overrides rows (VP-80).
    pub const T_MODE: &str = "t_mode";
    pub const T_FRONT_COLOR: &str = "t_front_color";
    pub const T_FRONT_OPACITY: &str = "t_front_opacity";
    pub const T_BACK_COLOR: &str = "t_back_color";
    pub const T_BACK_OPACITY: &str = "t_back_opacity";
    pub const T_OVERLAY: &str = "t_overlay";
    pub const T_FLAT: &str = "t_flat";
    pub fn group(active: bool, name: &str) -> String {
        format!("{}.{name}", if active { "active" } else { "inactive" })
    }
}

impl Operandi {
    /// Open the panel for `view`, retarget it there, or close it when it is
    /// already open for that view. `pointer`: opened with O at this point
    /// (the panel goes near it); `None` (the gear, the View menu) hangs it
    /// under the view's gear.
    pub(crate) fn toggle_view_properties(&mut self, view: u32, pointer: Option<Pos2>) {
        if self.corner.properties.view == Some(view) {
            self.close_view_properties();
        } else {
            self.open_view_properties(view, pointer);
        }
    }

    /// UIC-181/182: the existing command opens the same live settings as O.
    pub(crate) fn open_cycles_view_settings(&mut self, view: u32) {
        self.open_view_properties(view, None);
        self.corner.properties.kit_options = false;
        self.corner.properties.tab = Tab::Cycles;
    }

    pub(crate) fn cycles_options_open(&self) -> bool {
        self.corner.properties.view.is_some()
            && !self.corner.properties.kit_options
            && self.corner.properties.tab == Tab::Cycles
    }

    fn view_kit_options(&self, view: u32) -> Option<operandi_core::kit_render::KitRenderer> {
        let kit = crate::storm_view::live_renderer(self.live_renderer_of(view)?)?;
        kit.settings
            .iter()
            .any(|s| !self.has_material_map(&kit, s))
            .then_some(kit)
    }

    fn open_view_properties(&mut self, view: u32, pointer: Option<Pos2>) {
        // UIC-181: one unpinned popover at a time.
        if self.snapping_options.is_some() && !self.snapping_pinned {
            self.close_snapping_options();
        }
        if self.panel_popovers.mesh_constraint.is_some()
            && !self.panel_popovers.mesh_constraint_pinned
        {
            self.close_mesh_constraint_popover();
        }
        self.close_unpinned_option_popovers();
        let kit_options = self.view_kit_options(view).is_some();
        let p = &mut self.corner.properties;
        p.kit_options = kit_options;
        match p.view {
            Some(open) if open == view => {}
            Some(_) => {
                // VP-10..19: one panel; O over another view retargets it. A
                // pinned panel stays where it is.
                p.view = Some(view);
                if !p.pinned {
                    p.at = pointer;
                    p.centred = pointer.is_some();
                    p.entered = false;
                }
            }
            None => {
                p.view = Some(view);
                p.pinned = false;
                // #212 (alexus2alexus2): centred on the pointer, so it
                // starts well inside the panel instead of by its corner.
                p.at = pointer;
                p.centred = pointer.is_some();
                p.entered = false;
                self.corner.popover_rect = None;
            }
        }
    }

    /// Close the panel (pinned or not).
    pub(crate) fn close_view_properties(&mut self) {
        let p = &mut self.corner.properties;
        p.view = None;
        p.pinned = false;
        p.at = None;
        p.centred = false;
        p.hovered = false;
        p.entered = false;
        self.corner.popover_rect = None;
    }

    /// The view type, as the header's menu sets it: `None` is Camera view.
    pub(crate) fn choose_view_type(&mut self, view: Option<View>) {
        match view {
            Some(view) => {
                self.leave_camera_view();
                self.camera.view = view;
            }
            None => self.enter_camera_view(),
        }
    }

    /// The saved panel state at launch: folds, last tab, and a pinned
    /// panel (if its view still exists). Call after `load_views`.
    pub(crate) fn load_view_properties(&mut self) {
        if let Ok(text) = std::fs::read_to_string(self.environment.paths().viewport_properties())
            && let Some(state) = SavedState::parse(&text)
        {
            let views = self.views.viewports();
            let p = &mut self.corner.properties;
            p.collapsed = state.collapsed.clone();
            p.tab = state.tab;
            if let Some(pin) = state.pinned
                && views.contains(&pin.view)
            {
                p.view = Some(pin.view);
                p.pinned = true;
                p.at = Some(pos2(pin.at[0], pin.at[1]));
            }
            p.saved = Some(state);
        }
        self.corner.properties.presets =
            view_tab_presets::TabPresets::load(&self.environment.paths().viewport_tab_presets());
    }

    fn view_properties_state(&self) -> SavedState {
        let p = &self.corner.properties;
        SavedState {
            collapsed: p.collapsed.clone(),
            tab: p.tab,
            pinned: match (p.pinned, p.view, p.at) {
                (true, Some(view), Some(at)) => Some(Pinned {
                    view,
                    at: [at.x, at.y],
                }),
                _ => None,
            },
        }
    }

    /// After every view drew: close the panel when its target view is gone
    /// (VP-10..19, even pinned), and save its state when that changed.
    pub(crate) fn view_properties_frame_end(&mut self) {
        if let Some(view) = self.corner.properties.view
            && !self.views.viewports().contains(&view)
        {
            self.close_view_properties();
        }
        let state = self.view_properties_state();
        if self.corner.properties.saved.as_ref() != Some(&state) {
            if let Ok(text) = serde_json::to_string_pretty(&state) {
                let _ = std::fs::write(self.environment.paths().viewport_properties(), text);
            }
            self.corner.properties.saved = Some(state);
        }
    }

    /// Draw the panel if it is open for the view being drawn (its camera
    /// and display are `camera` and `display` now).
    pub(crate) fn view_properties_popover(&mut self, ui: &Ui, view: u32) {
        if self.corner.properties.view != Some(view) {
            return;
        }
        let ctx = ui.ctx().clone();
        // VP-10..19: the target view gets a thin accent outline while open.
        ui.painter().rect_stroke(
            self.viewport_rect.shrink(0.5),
            CornerRadius::ZERO,
            Stroke::new(1.5_f32, theme::orange()),
            StrokeKind::Inside,
        );
        let anchor = self
            .corner
            .rects
            .get(&(view, viewport_buttons::Corner::Properties))
            .copied()
            .filter(|_| self.display.settings.drawing.controls)
            .or_else(|| {
                self.corner
                    .areas
                    .get(&view)
                    .map(|a| Rect::from_min_size(a.right_top() - vec2(18., 0.), vec2(18., 18.)))
            })
            .unwrap_or_else(|| Rect::from_min_size(self.viewport_rect.right_top(), Vec2::ZERO));
        let screen = ctx.content_rect();
        let at = self.corner.properties.at;
        let centred = self.corner.properties.centred;
        // Capped at the window's height less a margin; longer content
        // scrolls (VP-40..46). Centred, the area keeps the whole panel on
        // screen, so it may be nearly as tall as the window (#213).
        let room = match at {
            Some(_) if centred => screen.height() - 2. * SCREEN_MARGIN,
            Some(a) => screen.bottom() - a.y - 2. * SCREEN_MARGIN,
            None => screen.bottom() - anchor.bottom() - 2. * SCREEN_MARGIN,
        }
        .max(140.);
        let area = egui::Area::new(Id::new("viewport-properties"))
            .order(egui::Order::Foreground)
            .constrain_to(screen);
        // Opened with O, centred on the pointer (#212); pinned or dragged,
        // by its top-left (VP-10..19); from the gear, hanging under it.
        let area = match at {
            Some(at) if centred => area.pivot(Align2::CENTER_CENTER).fixed_pos(at),
            Some(at) => area.fixed_pos(at),
            None => area
                .pivot(Align2::RIGHT_TOP)
                .fixed_pos(anchor.right_bottom()),
        };
        let shown = area.show(&ctx, |ui| {
            egui::Frame::popup(&ctx.style())
                .fill(theme::popup_fill())
                .show(ui, |ui| self.view_properties_ui(ui, room, view))
                .inner
        });
        let rect = shown.response.rect;
        self.corner.popover_rect = Some(rect);
        let pinned = self.corner.properties.pinned;
        match shown.inner {
            TitleAction::Circle if pinned => {
                self.close_view_properties();
                return;
            }
            TitleAction::Circle => {
                // VP-10..19: pinned where it is now, a floating panel.
                let p = &mut self.corner.properties;
                p.pinned = true;
                p.at = Some(rect.min);
                p.centred = false;
            }
            TitleAction::Drag(delta) => {
                // VP-10..19: the panel drags by its title bar. An unpinned
                // one pins as it moves, so it stays where it is dropped
                // (#60, UIC-185: only a pinned popover moves).
                let p = &mut self.corner.properties;
                p.pinned = true;
                let from = if p.centred { None } else { p.at };
                p.at = Some(from.unwrap_or(rect.min) + delta);
                p.centred = false;
            }
            _ => {}
        }
        let hover = ctx.input(|i| i.pointer.hover_pos());
        let from_gear = self.corner.properties.at.is_none();
        let near = |p: Pos2| {
            rect.expand(ROLL_OFF).contains(p) || (from_gear && anchor.expand(4.).contains(p))
        };
        let p = &mut self.corner.properties;
        p.hovered = hover.is_some_and(near);
        if p.hovered {
            p.entered = true;
        }
        if pinned {
            return;
        }
        // A pop-up opened from one of its fields (a dropdown, the colour
        // picker) hangs outside it: that isn't leaving (VP-10..19).
        let child_open = egui::Popup::is_any_open(&ctx) || crate::colour_picker::is_open();
        if child_open {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.close_view_properties();
            return;
        }
        let clicked_outside = ctx.input(|i| {
            i.pointer.any_click()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|q| !rect.contains(q) && !(from_gear && anchor.contains(q)))
        });
        // UIC-181: only Force Roll-Off also closes on pointer movement.
        // A held button keeps field drags from rolling it off.
        let entered = self.corner.properties.entered;
        let rolled_off = !self.ui_preferences.click_off()
            && entered
            && !ctx.input(|i| i.pointer.any_down())
            && hover.is_some_and(|q| !near(q));
        if rolled_off || clicked_outside {
            self.close_view_properties();
        }
    }

    /// The panel's contents: title bar, header row, then the form with its
    /// tabs. `room` is the most height the form may take.
    fn view_properties_ui(&mut self, ui: &mut Ui, room: f32, view: u32) -> TitleAction {
        ui.set_width(POPOVER_WIDTH);
        ui.spacing_mut().item_spacing.y = 2.;
        self.corner.properties.rows.clear();
        // VP-10..19: "Viewport Properties: <view>" (the view type; Operandi's
        // views have no custom names yet).
        let title = format!("Viewport Properties: {}", self.camera.view_label());
        let action = title_bar(ui, &title, self.corner.properties.pinned);
        let kit = self.view_kit_options(view);
        self.corner.properties.kit_options &= kit.is_some();
        self.mode_row(ui);
        let camera =
            camera_light_ui::view_camera(&self.editor.scene).is_some() || self.camera.through;
        let (camera_ids, camera_names): (Vec<u64>, Vec<String>) = self
            .editor
            .scene
            .items
            .iter()
            .filter(|i| i.camera.is_some())
            .map(|i| (i.id, i.name.clone()))
            .unzip();
        let mut tabs = panel_tabs(camera, &camera_names);
        advanced::extend_tabs(&mut tabs);
        let cycles_tab = operandi_cycles::available().then(|| {
            tabs.push(panel::Tab::new(Tab::Cycles.label(), vec![]));
            tabs.len() - 1
        });
        let kit_tab = kit.as_ref().map(|renderer| {
            let label = crate::storm_view::short_label(renderer);
            tabs.push(panel::Tab::new(&format!("{label} Options"), vec![]));
            tabs.len() - 1
        });
        let rows = all_rows(&tabs);
        let view = (!self.camera.through).then_some(self.camera.view);
        let mut values = panel_values(&rows, &self.display.settings, view, camera);
        // Camera Item: the camera this view looks through when it was
        // chosen here (or by a script), else (Current Selection).
        let chosen = self
            .camera
            .through
            .then_some(self.camera.through_item)
            .flatten()
            .and_then(|id| camera_ids.iter().position(|&c| c == id));
        values.set(key::CAMERA_ITEM, Value::Choice(chosen.map_or(0, |i| i + 1)));
        let p = &self.corner.properties;
        let tab = if p.kit_options {
            kit_tab.unwrap_or_default()
        } else if p.tab == Tab::Cycles {
            cycles_tab.unwrap_or_default()
        } else {
            p.tab.index()
        };
        let mut state = panel::State {
            tab,
            folded: self.corner.properties.collapsed.clone(),
        };
        // As tall as the shown tab needs (and the tab strip), up to `room`.
        let content_height = if Some(state.tab) == cycles_tab || Some(state.tab) == kit_tab {
            SETTINGS_HEIGHT
        } else {
            panel::content_height(&tabs[state.tab], &state, ui.spacing().item_spacing.y)
        };
        let needed = (content_height + BOTTOM_MARGIN).max(panel::strip_length(ui, &tabs));
        let height = needed.min(room);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        let changes = panel::show_popover(
            &mut child,
            "viewport-properties",
            &tabs,
            &mut state,
            &mut values,
            &BTreeSet::new(),
            |tab, ui| {
                if Some(tab) == cycles_tab {
                    self.cycles_settings_ui(ui);
                    return true;
                }
                if Some(tab) == kit_tab
                    && let Some(renderer) = kit
                {
                    ui.push_id(renderer.id.clone(), |ui| {
                        self.live_renderer_rows(ui, renderer)
                    });
                    return true;
                }
                false
            },
        );
        self.text_editors.extend(changes.text_ids.iter().copied());
        for &(command, key) in advanced::COMMANDS {
            if let Some(&rect) = changes.rects.get(key) {
                self.help_region(rect, command);
            }
        }
        let p = &mut self.corner.properties;
        p.rows.extend(changes.rects);
        p.kit_options = Some(state.tab) == kit_tab;
        if !p.kit_options {
            p.tab = if Some(state.tab) == cycles_tab {
                Tab::Cycles
            } else {
                Tab::ALL[state.tab]
            };
        }
        p.collapsed = state.folded;
        for k in &changes.keys {
            // The matcap and Checker picture rows run their own commands
            // (UIC-164).
            let line = matcap_line(&values, k).or_else(|| checker_image::line(&values, k));
            if let Some(line) = line {
                self.execute(&line);
                continue;
            }
            if k == key::CAMERA_ITEM {
                match values
                    .choice(k)
                    .checked_sub(1)
                    .and_then(|i| camera_ids.get(i))
                {
                    Some(&id) => {
                        if let Err(error) = self.look_through(id) {
                            self.status = error;
                        }
                    }
                    None => {
                        self.camera.through_item = None;
                        self.camera.through_render = false;
                    }
                }
                continue;
            }
            // Rows with a view3d.* command run it (UIC-164/165).
            if let Some(line) = self.view3d_line(&values, k) {
                self.execute(&line);
                continue;
            }
            if let Some(view) = apply_value(&mut self.display.settings, &values, k, camera) {
                self.choose_view_type(view);
            }
        }
        action
    }

    /// The header row (UIC-103), right-aligned: Presets ▾, One Tab ▾ and
    /// All Tabs ▾. One Tab and All Tabs hold presets of the panel's values
    /// (FLAGS F11); how the tabs show (one, or all in one column) is on the
    /// O key over the popover.
    fn mode_row(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = crate::panel_presets::MENU_GAP;
                let all = self.header_menu(ui, "All Tabs ⏷", |a, ui| a.all_tabs_menu(ui));
                all.on_hover_text(
                    "Presets for every tab of this view (or chosen tabs), and the \
                     default new views start from",
                );
                let one = ui
                    .gated_ui(
                        unless(
                            !self.corner.properties.kit_options
                                && self.corner.properties.tab != Tab::Cycles,
                            if self.corner.properties.kit_options {
                                "Renderer settings are saved with the scene"
                            } else {
                                "Cycles options are saved in your preferences"
                            },
                        ),
                        |ui| self.header_menu(ui, "One Tab ⏷", |a, ui| a.one_tab_menu(ui)),
                    )
                    .inner;
                one.on_hover_text("Presets for the tab on show");
                let presets = self.header_menu(ui, "Presets ⏷", |a, ui| {
                    // VP-90: the saved viewport presets (the Display menu's),
                    // then saving and reverting.
                    a.advanced_presets(ui);
                    let saved = a.viewport_presets();
                    for preset in &saved {
                        if ui.button(&preset.name).clicked() {
                            a.apply_viewport_preset(&preset.name);
                            ui.close();
                        }
                    }
                    if !saved.is_empty() {
                        ui.separator();
                    }
                    a.add_preset_to_pie_menu(ui);
                    if ui.button("Save Preset…").clicked() {
                        a.open_save_viewport_preset();
                        a.close_view_properties();
                        ui.close();
                    }
                    let current = a.display.current(&saved).map(|p| p.name.as_str());
                    let reset = format!("Reset to {}", current.unwrap_or("Preset"));
                    if ui
                        .button(reset)
                        .on_hover_text("Puts every setting in this panel back to the preset's")
                        .clicked()
                    {
                        a.reset_view_to_preset();
                        ui.close();
                    }
                });
                presets.on_hover_text(
                    "Save this view's settings as a preset, or put them back to the current preset",
                );
            });
        });
    }

    /// One small text pop-up of the header row (a word plus ▾).
    fn header_menu(
        &mut self,
        ui: &mut Ui,
        text: &str,
        menu: impl FnOnce(&mut Self, &mut Ui),
    ) -> Response {
        let button = crate::panel_presets::menu_button(text);
        let response = egui::containers::menu::MenuButton::from_button(button)
            .ui(ui, |ui| {
                self.menu_owned_input = true;
                ui.set_min_width(190.);
                menu(self, ui);
            })
            .0;
        self.corner
            .properties
            .rows
            .insert(text.into(), response.rect);
        response
    }

    fn save_tab_presets(&mut self) {
        let path = self.environment.paths().viewport_tab_presets();
        if let Err(error) = self.corner.properties.presets.save(&path) {
            self.status = format!("Could not save the viewport presets: {error}");
        }
    }

    /// A name field inside a menu. Enter accepts the name.
    fn preset_name_field(
        &mut self,
        ui: &mut Ui,
        hint: &str,
        rename: Option<(bool, usize, &str)>,
    ) -> Option<String> {
        let draft_id = rename.map(|(one, index, _)| ui.id().with(("rename-preset", one, index)));
        let pass = ui.ctx().cumulative_pass_nr();
        // A rename draft belongs to one submenu opening. Closing the menu
        // leaves a gap in drawing it, so reopening starts from the saved name.
        let draft = draft_id.and_then(|id| {
            ui.data(|d| d.get_temp::<(String, u64)>(id))
                .filter(|(_, last)| *last + 1 >= pass)
        });
        let mut opening = draft.is_none();
        let mut draft =
            rename.map(|(_, _, name)| draft.map_or_else(|| name.to_owned(), |(text, _)| text));
        let name = draft.as_mut().unwrap_or(&mut self.corner.properties.naming);
        let response = ui.add(
            crate::controls::field_edit::singleline(name)
                .hint_text(hint)
                .id_salt("viewport-preset-name")
                .desired_width(170.),
        );
        self.text_editors.insert(response.id);
        crate::numeric_tab::register(ui, &response, Some(name));
        if draft_id.is_some() && opening {
            crate::numeric_tab::focus_and_select_on_open(&response, name, &mut opening);
        } else if !response.has_focus() && !response.lost_focus() {
            response.request_focus();
        }
        let accept = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let accepted_name = accept
            .then(|| std::mem::take(name))
            .filter(|n| !n.trim().is_empty());
        if let Some(id) = draft_id {
            if accepted_name.is_some() || ui.input(|i| i.key_pressed(Key::Escape)) {
                ui.data_mut(|d| d.remove::<(String, u64)>(id));
            } else {
                ui.data_mut(|d| d.insert_temp(id, (name.clone(), pass)));
            }
        }
        accepted_name
    }

    /// One Tab ▾: the shown tab's presets, then (new for 3D Viewport),
    /// (rename), (delete); rename and delete grey with nothing to act on.
    fn one_tab_menu(&mut self, ui: &mut Ui) {
        use view_tab_presets::TYPE_NAME;
        let tab = self.corner.properties.tab;
        let saved: Vec<(usize, String)> = self
            .corner
            .properties
            .presets
            .one_tab
            .iter()
            .enumerate()
            .filter(|(_, p)| p.holds(tab))
            .map(|(i, p)| (i, p.name.clone()))
            .collect();
        for (i, name) in &saved {
            if ui.button(name).clicked() {
                let preset = self.corner.properties.presets.one_tab[*i].clone();
                preset.apply(&mut self.display.settings);
                self.status = format!("{}: {name}", tab.label());
                ui.close();
            }
        }
        if !saved.is_empty() {
            ui.separator();
        }
        let new = format!("(new for {TYPE_NAME})");
        ui.menu_button(new, |ui| {
            if let Some(name) = self.preset_name_field(ui, "Preset name, then Enter", None) {
                let values = self.display.settings;
                self.corner
                    .properties
                    .presets
                    .add(true, &name, &[tab], values);
                self.save_tab_presets();
                ui.close();
            }
        });
        self.rename_delete_menus(ui, true, &saved);
    }

    /// (rename) and (delete) sub-menus over `saved` (index, name).
    fn rename_delete_menus(&mut self, ui: &mut Ui, one: bool, saved: &[(usize, String)]) {
        ui.gated_ui(
            crate::unavailable::unless(!saved.is_empty(), "No saved presets yet"),
            |ui| {
                ui.menu_button("(rename)", |ui| {
                    for (i, name) in saved {
                        ui.menu_button(name, |ui| {
                            if let Some(new) = self.preset_name_field(
                                ui,
                                "New name, then Enter",
                                Some((one, *i, name)),
                            ) {
                                self.corner.properties.presets.rename(one, *i, &new);
                                self.save_tab_presets();
                                ui.close();
                            }
                        });
                    }
                });
                ui.menu_button("(delete)", |ui| {
                    for (i, name) in saved {
                        if ui.button(name).clicked() {
                            self.corner.properties.presets.delete(one, *i);
                            self.save_tab_presets();
                            ui.close();
                        }
                    }
                });
            },
        );
    }

    /// All Tabs ▾: a find field, the saved presets, (new, all tabs …),
    /// (new, selected tabs …), (rename), (delete); then Load / Save
    /// Default for 3D Viewport. (The hauling defaults come with hauling.)
    fn all_tabs_menu(&mut self, ui: &mut Ui) {
        use view_tab_presets::TYPE_NAME;
        let find = ui.add(
            crate::controls::field_edit::singleline(&mut self.corner.properties.find)
                .hint_text("Find")
                .id_salt("viewport-preset-find")
                .desired_width(170.),
        );
        self.text_editors.insert(find.id);
        crate::numeric_tab::register(ui, &find, Some(&self.corner.properties.find));
        let needle = self.corner.properties.find.trim().to_lowercase();
        let saved: Vec<(usize, String)> = self
            .corner
            .properties
            .presets
            .all_tabs
            .iter()
            .enumerate()
            .filter(|(_, p)| needle.is_empty() || p.name.to_lowercase().contains(&needle))
            .map(|(i, p)| (i, p.name.clone()))
            .collect();
        for (i, name) in &saved {
            if ui.button(name).clicked() {
                let preset = self.corner.properties.presets.all_tabs[*i].clone();
                preset.apply(&mut self.display.settings);
                self.status = format!("Viewport preset: {name}");
                ui.close();
            }
        }
        ui.separator();
        ui.menu_button(format!("(new, all tabs for {TYPE_NAME})"), |ui| {
            if let Some(name) = self.preset_name_field(ui, "Preset name, then Enter", None) {
                let values = self.display.settings;
                self.corner
                    .properties
                    .presets
                    .add(false, &name, &Tab::ALL, values);
                self.save_tab_presets();
                ui.close();
            }
        });
        ui.menu_button(format!("(new, selected tabs for {TYPE_NAME})"), |ui| {
            for tab in Tab::ALL {
                let mut on = self.corner.properties.chosen_tabs.contains(&tab);
                if ui.checkbox(&mut on, tab.label()).changed() {
                    let chosen = &mut self.corner.properties.chosen_tabs;
                    chosen.retain(|&t| t != tab);
                    if on {
                        chosen.push(tab);
                    }
                }
            }
            let chosen: Vec<Tab> = Tab::ALL
                .into_iter()
                .filter(|t| self.corner.properties.chosen_tabs.contains(t))
                .collect();
            ui.gated_ui(
                crate::unavailable::unless(
                    !chosen.is_empty(),
                    "Tick at least one tab to save first",
                ),
                |ui| {
                    if let Some(name) = self.preset_name_field(ui, "Preset name, then Enter", None)
                    {
                        let values = self.display.settings;
                        self.corner
                            .properties
                            .presets
                            .add(false, &name, &chosen, values);
                        self.save_tab_presets();
                        ui.close();
                    }
                },
            );
        });
        self.rename_delete_menus(ui, false, &saved);
        ui.separator();
        let has_default = self.corner.properties.presets.default.is_some();
        if ui
            .gated(
                crate::unavailable::unless(has_default, "Save a default first"),
                Button::new(format!("Load Default for {TYPE_NAME}")),
            )
            .clicked()
        {
            if let Some(d) = self.corner.properties.presets.default {
                self.display.settings = d;
            }
            ui.close();
        }
        if ui
            .button(format!("Save Default for {TYPE_NAME}"))
            .on_hover_text("New views start with this view's settings")
            .clicked()
        {
            self.corner.properties.presets.default = Some(self.display.settings);
            self.save_tab_presets();
            self.status = "New views will start with this view's settings".into();
            ui.close();
        }
    }
}

// ------------------------------------------------- view3d.* commands

mod advanced;
mod checker_image;
#[path = "viewport_properties/morph_cage.rs"]
mod morph_cage;

#[path = "viewport_properties/rows.rs"]
mod rows;
use rows::*;

#[path = "viewport_properties/view3d.rs"]
mod view3d;
pub(crate) use view3d::*;

#[cfg(test)]
#[path = "viewport_properties/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "viewport_properties/toggle_tests.rs"]
mod toggle_tests;
