//! Viewport Properties: the view3d command (script access to the same rows) and matcaps.
use super::*;

/// The Modo `view3d.*` command for each Viewport Properties row (UIC-165,
/// specifications/command-names/MODO-NAMES-SUBSET.txt): (command, row
/// key). Group rows (`active.` / `inactive.`) take `bgmesh:1` for the
/// Inactive Meshes group (provisional: the map doesn't say what bgmesh's
/// values mean). The panel runs these commands for its row edits, and they
/// apply through `apply_value`, so the two can't disagree.
pub(crate) const VIEW3D: &[(&str, &str)] = &[
    ("view3d.controls", key::CONTROLS),
    ("view3d.showHUD", key::INFO),
    ("view3d.showWireframeItemMode", key::ITEM_MODE_WIREFRAME),
    ("view3d.bgEnvironment", key::BACKGROUND),
    ("view3d.showLights", key::LIGHTS),
    ("view3d.showCameras", key::CAMERAS),
    ("view3d.showMeshes", key::MESHES),
    ("view3d.showGrid", key::GRID),
    ("view3d.showWorkPlane", key::WORK_PLANE),
    ("view3d.fadedGrid", key::FADED_GRID),
    ("view3d.fadedGridAxes", key::GRID_AXES),
    ("view3d.showLocators", key::LOCATORS),
    ("view3d.showTextureLocators", key::TEXTURE_LOCATORS),
    // GS-44: Operandi names until the command-name map has the reference's.
    ("operandi.view3d.showPivots", key::PIVOTS),
    ("operandi.view3d.showCenters", key::CENTERS),
    ("view3d.showLightIllumination", key::SCENE_LIGHTING),
    ("view3d.showSelections", key::SELECTIONS),
    ("view3d.selectedNormals", key::SELECTION_NORMALS),
    ("view3d.fillSelected", key::SELECTED_FILLING),
    ("view3d.outlineSelected", key::SELECTED_OUTLINE),
    ("view3d.showBackdrop", key::BACKDROPS),
    // BD-77: an Operandi name until the command-name map has the
    // reference's (docs/SPECIFICATION_QUESTIONS.md BD-Q16).
    ("operandi.view3d.backdropOverlay", key::BACKDROP_OVERLAY),
    // An Operandi extra (Jason, 2026-11-14): hide the symmetry plane outline.
    ("operandi.view3d.showSymmetryPlane", key::SYMMETRY_PLANE),
    // Operandi extras, moved here from Work Plane Settings.
    ("operandi.view3d.showGroundAxes", key::GROUND_AXES),
    ("operandi.view3d.showPlaneBadge", key::PLANE_BADGE),
    ("view3d.useTrackball", key::TRACKBALL),
    ("view3d.orbitSelected", key::ORBIT_SELECTED),
    ("view3d.gnzAmbientIntensity", key::AMBIENT_INTENSITY),
    ("view3d.gnzAmbientColor", key::AMBIENT_COLOR),
    ("view3d.indPointSize", key::INDEPENDENT_POINT_SIZE),
    ("view3d.pointSize", key::POINT_SIZE),
    ("view3d.showSelectionRollover", key::ROLLOVERS),
    ("view3d.meshSmoothing", key::SMOOTHING),
    // GS-45: an Operandi name until the command-name map has the reference's.
    ("operandi.view3d.showDisplacements", key::DISPLACEMENTS),
    ("operandi.view3d.useShaderTree", key::USE_SHADER_TREE),
    ("operandi.view3d.useTexture", key::USE_TEXTURE),
    ("view3d.showGnzShadows", key::SHADOWS),
    ("view3d.showUVBounds", key::UV_SEAMS),
    ("view3d.showweights", key::WEIGHTS),
    ("view3d.showDistortion", key::DISTORTION),
    // UVT-114, an approved Operandi extra.
    ("operandi.view3d.showChecker", key::CHECKER),
    // An Operandi extra (Jason, 2026-12-22): the name map has none.
    ("operandi.view3d.showEdgeWeights", key::EDGE_WEIGHTS),
    ("operandi.view3d.showOnionSkins", key::ONION_SKINS),
    ("view3d.sameAsActive", key::SAME_AS_ACTIVE),
    ("view3d.inactiveInvisible", key::INVISIBLE),
    ("view3d.projection", key::VIEW_TYPE),
    ("view3d.shadingStyle", key::STYLE),
    ("view3d.wireframeOverlay", key::OVERLAY),
    ("view3d.wireframeAlpha", key::OPACITY),
    ("view3d.wireframeViewColor", key::WIRE_COLOR),
    ("view3d.TransparencyOverride", key::T_MODE),
    (
        "view3d.TransparencyOverrideSolidColorFront",
        key::T_FRONT_COLOR,
    ),
    (
        "view3d.TransparencyOverrideSolidAlphaFront",
        key::T_FRONT_OPACITY,
    ),
    (
        "view3d.TransparencyOverrideSolidColorBack",
        key::T_BACK_COLOR,
    ),
    (
        "view3d.TransparencyOverrideSolidAlphaBack",
        key::T_BACK_OPACITY,
    ),
    ("view3d.TransparencyOverrideOverlayMode", key::T_OVERLAY),
    ("view3d.TransparencyOverrideFlatShade", key::T_FLAT),
];

/// The active view's Viewport Properties value of check row `k` (tests).
#[cfg(test)]
pub(crate) fn row_value_for_tests(a: &Operandi, k: &str) -> bool {
    let rows = view3d_rows();
    panel_values(&rows, &a.display.settings, Some(a.camera.view), false).bool(k)
}

/// Group row names: their key is `active.<name>` or `inactive.<name>`.
const GROUPED: &[&str] = &[
    key::STYLE,
    key::OVERLAY,
    key::OPACITY,
    key::WIRE_COLOR,
    key::T_MODE,
    key::T_FRONT_COLOR,
    key::T_FRONT_OPACITY,
    key::T_BACK_COLOR,
    key::T_BACK_OPACITY,
    key::T_OVERLAY,
    key::T_FLAT,
];

/// Rows kept 0–100 in the panel that take Modo's 0–1 percent.
const PERCENT_ROWS: &[&str] = &[key::OPACITY, key::T_FRONT_OPACITY, key::T_BACK_OPACITY];

fn is_percent(name: &str) -> bool {
    PERCENT_ROWS.contains(&name) || morph_cage::PERCENT_ROWS.contains(&name)
}

/// The command for row `k` and whether it names the inactive group.
fn view3d_command(k: &str) -> Option<(&'static str, bool)> {
    let (inactive, name) = match k.split_once('.') {
        Some(("active", n)) if GROUPED.contains(&n) => (false, n),
        Some(("inactive", n)) if GROUPED.contains(&n) => (true, n),
        _ => (false, k),
    };
    VIEW3D
        .iter()
        .chain(advanced::COMMANDS)
        .chain(morph_cage::COMMANDS)
        .find(|(_, row)| *row == name)
        .map(|(c, _)| (*c, inactive))
}

/// The Viewport Properties rows (every tab, a camera listed).
fn view3d_rows() -> Vec<Row> {
    let mut tabs = panel_tabs(true, &[]);
    advanced::extend_tabs(&mut tabs);
    all_rows(&tabs)
}

/// The command a Viewport Properties row label runs, for the UIC-164 test.
#[cfg(test)]
pub(crate) fn view3d_for_label(label: &str) -> Option<&'static str> {
    let row = view3d_rows().into_iter().find(|r| r.label == label)?;
    if [key::MATCAP, key::MATCAP_IMAGE, key::MATCAP_LOAD].contains(&row.key.as_str()) {
        return Some(MATCAP_COMMAND);
    }
    if checker_image::KEYS.contains(&row.key.as_str()) {
        return Some(checker_image::COMMAND);
    }
    view3d_command(&row.key).map(|(c, _)| c)
}

/// The general on/off flip (OST-03, an Operandi extra).
pub(crate) const TOGGLE_COMMAND: &str = "operandi.view3d.toggle";

/// The name `operandi.view3d.toggle` takes for a view3d command: the part
/// after `view3d.` (`orbitSelected`, `backdropOverlay`).
fn setting_name(command: &str) -> &str {
    command.rsplit_once("view3d.").map_or(command, |(_, n)| n)
}

/// Show Grid's flip (Jason, 2026-12-20): Never goes to Always, and a
/// shown grid (Always or Inactive Work Plane) goes to Never. The new
/// choice and its label.
fn flipped_grid(current: usize) -> (Value, &'static str) {
    const ALWAYS: usize = 0;
    const NEVER: usize = 2;
    let to = if current == NEVER { ALWAYS } else { NEVER };
    (Value::Choice(to), SHOW_GRID[to].1)
}

/// The Matcap style's command (an Operandi extra; UIC-165 marks it
/// Operandi-only).
pub(crate) const MATCAP_COMMAND: &str = "operandi.view3d.matcap";

/// Command text for a value: braced when it holds a space.
pub(super) fn braced(t: &str) -> String {
    if t.contains(' ') {
        format!("{{{t}}}")
    } else {
        t.to_owned()
    }
}

/// The `operandi.view3d.matcap` line a matcap row runs, if `k` is one:
/// Matcap with the chosen name (Custom Image with the field's image, or
/// none so the file chooser asks), Matcap Image with its path, Load
/// Image… with no image so the chooser asks (UIC-162).
pub(super) fn matcap_line(values: &Values, k: &str) -> Option<String> {
    matcap_line_in(values, k, &crate::matcap::library())
}

pub(super) fn matcap_line_in(
    values: &Values,
    k: &str,
    library: &crate::matcap::Library,
) -> Option<String> {
    use crate::matcap::BUILT_IN;
    let image = values.text(key::MATCAP_IMAGE).trim().to_owned();
    let custom = |image: &str| {
        if image.is_empty() {
            format!("{MATCAP_COMMAND} name:custom")
        } else {
            format!("{MATCAP_COMMAND} name:custom image:{}", braced(image))
        }
    };
    let i = values.choice(k);
    match k {
        key::MATCAP => Some(match BUILT_IN.get(i) {
            Some((name, ..)) => format!("{MATCAP_COMMAND} name:{name}"),
            // MC-05: a library matcap is a custom image by its path.
            None => match library.get(i - BUILT_IN.len()) {
                Some(m) => custom(&m.path.display().to_string()),
                None => custom(&image),
            },
        }),
        // An empty field changes nothing.
        key::MATCAP_IMAGE => (!image.is_empty()).then(|| custom(&image)),
        key::MATCAP_LOAD => Some(custom("")),
        _ => None,
    }
}

/// A row's value as command text (choices by their label).
fn value_text(row: &Row, name: &str, value: &Value) -> String {
    let brace = |t: &str| {
        if t.contains(' ') {
            format!("{{{t}}}")
        } else {
            t.to_owned()
        }
    };
    match (value, &row.kind) {
        (Value::Bool(b), _) => b.to_string(),
        (Value::Number(n), _) if is_percent(name) => format!("{}", n / 100.),
        (Value::Number(n), _) => format!("{n}"),
        (Value::Choice(i), Kind::Choice(options) | Kind::Segments(options)) => {
            options.get(*i).map_or_else(|| i.to_string(), |o| brace(o))
        }
        (Value::Colour(c), _) => format!("{},{},{}", c[0], c[1], c[2]),
        _ => String::new(),
    }
}

/// Command text as a row value.
fn parse_value(row: &Row, name: &str, text: &str) -> std::result::Result<Value, String> {
    let label = &row.label;
    match &row.kind {
        Kind::Check => operandi_core::command_args::boolean(label, text).map(Value::Bool),
        Kind::Number { .. } if is_percent(name) => {
            operandi_core::command_names::script_percent(text).map(Value::Number)
        }
        Kind::Number { .. } => text
            .parse::<f64>()
            .map(Value::Number)
            .map_err(|_| format!("{label} takes a number, not \"{text}\"")),
        Kind::Choice(options) | Kind::Segments(options) => {
            let names: Vec<&str> = options.iter().map(String::as_str).collect();
            // Shading Style also takes a style's old name (Reflection is
            // Matcap now), so scripts keep working.
            let old = (name == key::STYLE)
                .then(|| {
                    Style::ALL.iter().position(|s| {
                        s.old_label()
                            .is_some_and(|o| o.eq_ignore_ascii_case(text.trim()))
                    })
                })
                .flatten();
            match old {
                Some(i) => Ok(Value::Choice(i)),
                None => operandi_core::command_args::choice(label, text, &names).map(Value::Choice),
            }
        }
        Kind::Colour => {
            let parts: Vec<f64> = text
                .trim_matches(|c| c == '[' || c == ']')
                .split(',')
                .map(|p| p.trim().parse::<f64>())
                .collect::<std::result::Result<_, _>>()
                .map_err(|_| format!("{label} takes r,g,b (0–1), not \"{text}\""))?;
            match parts.as_slice() {
                [r, g, b] => Ok(Value::Colour([*r, *g, *b])),
                _ => Err(format!("{label} takes r,g,b (0–1), not \"{text}\"")),
            }
        }
        _ => Err(format!("{label} can't be set by a command")),
    }
}

impl Operandi {
    /// The command line for a Viewport Properties row edit, if the row has
    /// a `view3d.*` command.
    pub(super) fn view3d_line(&self, values: &Values, k: &str) -> Option<String> {
        let (command, inactive) = view3d_command(k)?;
        let rows = view3d_rows();
        let row = rows.iter().find(|r| r.key == k)?;
        let name = k.split_once('.').map_or(k, |(_, n)| n);
        let value = values.get(k)?;
        let text = value_text(row, name, value);
        Some(if inactive {
            format!("{command} {text} bgmesh:1")
        } else {
            format!("{command} {text}")
        })
    }

    /// `operandi.view3d.matcap name:<built-in|custom> [image:<path>]
    /// [bgmesh:0|1] [all:0|1]`, or `?`: the active view's matcap. The
    /// matcap is the view's, so bgmesh changes nothing. `all:1` (MC-06,
    /// the browser's Use in All 3D Views) sets it in every 3D view and
    /// switches each to the Matcap style. `name:custom` without an image
    /// opens the file chooser; `?` only reads (UIC-163). Like the other
    /// view3d settings it is not an undo step (MC-04). False when `text`
    /// isn't this command.
    fn view3d_matcap(&mut self, text: &str) -> bool {
        use crate::matcap::{BUILT_IN, Choice};
        let Ok(args) = command::tokens(text) else {
            return false;
        };
        if !args
            .first()
            .is_some_and(|c| c.eq_ignore_ascii_case(MATCAP_COMMAND))
        {
            return false;
        }
        let usage = format!(
            "Use {MATCAP_COMMAND} name:<name|custom> [image:<path>] [bgmesh:0|1] [all:0|1], or ?"
        );
        let (mut name, mut image, mut all) = (None::<String>, None::<String>, false);
        for arg in &args[1..] {
            match arg.split_once(':') {
                Some((k, _)) if k.eq_ignore_ascii_case("bgmesh") => {}
                Some((k, v)) if k.eq_ignore_ascii_case("all") => {
                    match operandi_core::command_args::boolean("all", v) {
                        Ok(on) => all = on,
                        Err(e) => {
                            self.refuse_view3d(e);
                            return true;
                        }
                    }
                }
                Some((k, v)) if k.eq_ignore_ascii_case("name") => name = Some(v.to_owned()),
                Some((k, v)) if k.eq_ignore_ascii_case("image") => image = Some(v.to_owned()),
                None if name.is_none() => name = Some(arg.clone()),
                _ => {
                    self.refuse_view3d(usage);
                    return true;
                }
            }
        }
        let Some(name) = name else {
            self.refuse_view3d(usage);
            return true;
        };
        let current = self.display.settings.drawing.matcap;
        if name == "?" {
            self.status = match current {
                Choice::BuiltIn(_) => format!("name:{}", BUILT_IN[current.menu_index()].0),
                Choice::Custom(_) => format!(
                    "name:custom image:{}",
                    braced(&current.path().unwrap_or_default().display().to_string())
                ),
            };
            return true;
        }
        if name.eq_ignore_ascii_case("custom") {
            match image {
                Some(path) => {
                    let path = std::path::PathBuf::from(path);
                    if !path.is_file() {
                        self.refuse_view3d(format!("No image at {}", path.display()));
                        return true;
                    }
                    self.set_matcap(Choice::custom(&path), all);
                }
                None => {
                    // The missing image is asked for (UIC-162).
                    let folder = current
                        .path()
                        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                        .unwrap_or_default();
                    self.choose(
                        crate::file_chooser::Choose::Image { folder },
                        crate::file_chooser::Purpose::MatcapImage,
                    );
                }
            }
            return true;
        }
        match BUILT_IN.iter().position(|(k, label, _)| {
            k.eq_ignore_ascii_case(&name) || label.eq_ignore_ascii_case(&name)
        }) {
            Some(i) => self.set_matcap(Choice::BuiltIn(i as u8), all),
            None => {
                let names: Vec<&str> = BUILT_IN.iter().map(|(k, ..)| *k).collect();
                self.refuse_view3d(format!(
                    "No matcap {name}: use custom or one of {}",
                    names.join(", ")
                ));
            }
        }
        true
    }

    /// The line named a view setting but changed nothing: `why` is its
    /// status line and its outcome, so a script or the bridge gets an error
    /// instead of a silent success.
    pub(super) fn refuse_view3d(&mut self, why: String) {
        self.last_failure = Some(why.clone());
        self.status = why;
    }

    /// `operandi.view3d.toggle setting:<name> [bgmesh:0|1]` (OST-03):
    /// flips the on/off row whose view3d command ends in `<name>`
    /// (`orbitSelected` for `view3d.orbitSelected`), the same as clicking
    /// its check box, and says the new state (OST-04). Like the check box
    /// it is not an undo step (OST-05). A name that isn't an on/off row
    /// changes nothing and says so. False when `text` isn't this command.
    fn view3d_toggle(&mut self, text: &str) -> bool {
        let Ok(args) = command::tokens(text) else {
            return false;
        };
        if !args
            .first()
            .is_some_and(|c| c.eq_ignore_ascii_case(TOGGLE_COMMAND))
        {
            return false;
        }
        let usage = format!("Use {TOGGLE_COMMAND} setting:<name> [bgmesh:0|1]");
        let (mut name, mut inactive) = (None::<&str>, false);
        for arg in &args[1..] {
            match arg.split_once(':') {
                Some((k, v)) if k.eq_ignore_ascii_case("bgmesh") => {
                    inactive = matches!(v, "1" | "true" | "on")
                }
                Some((k, v)) if k.eq_ignore_ascii_case("setting") && name.is_none() => {
                    name = Some(v)
                }
                None if name.is_none() => name = Some(arg.as_str()),
                _ => {
                    self.refuse_view3d(usage);
                    return true;
                }
            }
        }
        let Some(name) = name else {
            self.refuse_view3d(usage);
            return true;
        };
        match self.flip_view3d_row(name, inactive) {
            Ok(status) => self.status = status,
            Err(why) => self.refuse_view3d(why),
        }
        true
    }

    /// Flip the check row named `name` (its view3d command's last part)
    /// in the active view: the new state's status line, or why nothing
    /// changed.
    fn flip_view3d_row(&mut self, name: &str, inactive: bool) -> Result<String> {
        let row_name = VIEW3D
            .iter()
            .chain(advanced::COMMANDS)
            .chain(morph_cage::COMMANDS)
            .find(|(c, _)| setting_name(c).eq_ignore_ascii_case(name))
            .map(|&(_, row)| row)
            .ok_or_else(|| format!("No Viewport Properties setting named {name}"))?;
        let k = if GROUPED.contains(&row_name) {
            key::group(!inactive, row_name)
        } else {
            row_name.to_owned()
        };
        let rows = view3d_rows();
        let row = rows
            .iter()
            .find(|r| r.key == k)
            .ok_or_else(|| format!("{name} has no such setting here"))?;
        let grid = k == key::GRID;
        if !grid && !matches!(row.kind, Kind::Check) {
            return Err(format!("{} isn't an on/off setting", row.label));
        }
        let camera =
            camera_light_ui::view_camera(&self.editor.scene).is_some() || self.camera.through;
        let view = (!self.camera.through).then_some(self.camera.view);
        let mut values = panel_values(&rows, &self.display.settings, view, camera);
        let state = if grid {
            let (value, word) = flipped_grid(values.choice(&k));
            values.set(&k, value);
            word
        } else {
            let on = !values.bool(&k);
            values.set(&k, Value::Bool(on));
            if on { "On" } else { "Off" }
        };
        if let Some(view) = apply_value(&mut self.display.settings, &values, &k, camera) {
            self.choose_view_type(view);
        }
        Ok(format!("{}: {state}", row.label))
    }

    /// Set the active view's matcap, or (`all`) every 3D view's, which
    /// also switches each to the Matcap style (MC-06).
    fn set_matcap(&mut self, choice: crate::matcap::Choice, all: bool) {
        self.display.settings.drawing.matcap = choice;
        if all {
            self.display.settings.active.style = Style::Reflection;
            for view in self.views.viewports() {
                if view == self.active_view {
                    continue;
                }
                let display = self
                    .displays
                    .entry(view)
                    .or_insert_with(|| self.display.clone());
                display.settings.drawing.matcap = choice;
                display.settings.active.style = Style::Reflection;
            }
        }
        self.status = if choice.missing() {
            format!("Matcap not found: {}", choice.label())
        } else {
            "Ready".into()
        };
    }

    /// `view3d.<name> <value|?> [bgmesh:0|1]`: one Viewport Properties
    /// setting of the active view (UIC-163/165). False when `text` isn't
    /// one. `view3d.showVertices` is the Vertex panel's (vertex_panel.rs).
    pub(crate) fn view3d_canonical(&mut self, text: &str) -> bool {
        // The Matcap style's command (an Operandi extra).
        if self.advanced_preset_command(text)
            || self.view3d_matcap(text)
            || self.view3d_checker_image(text)
            || self.view3d_toggle(text)
        {
            return true;
        }
        let Ok(args) = command::tokens(text) else {
            return false;
        };
        let Some(first) = args.first() else {
            return false;
        };
        let Some(&(command, row_name)) = VIEW3D
            .iter()
            .chain(advanced::COMMANDS)
            .chain(morph_cage::COMMANDS)
            .find(|(c, _)| c.eq_ignore_ascii_case(first))
        else {
            return false;
        };
        let mut value: Option<&str> = None;
        let mut inactive = false;
        for arg in &args[1..] {
            match arg.split_once(':') {
                Some((k, v)) if k.eq_ignore_ascii_case("bgmesh") => {
                    inactive = matches!(v, "1" | "true" | "on")
                }
                Some((_, v)) if value.is_none() => value = Some(v),
                None if value.is_none() => value = Some(arg.as_str()),
                _ => {
                    self.refuse_view3d(format!("Use {command} <value|?> [bgmesh:0|1]"));
                    return true;
                }
            }
        }
        let Some(value) = value else {
            self.refuse_view3d(format!("Use {command} <value|?> [bgmesh:0|1]"));
            return true;
        };
        let k = if GROUPED.contains(&row_name) {
            key::group(!inactive, row_name)
        } else {
            row_name.to_owned()
        };
        let camera =
            camera_light_ui::view_camera(&self.editor.scene).is_some() || self.camera.through;
        let rows = view3d_rows();
        let Some(row) = rows.iter().find(|r| r.key == k) else {
            self.refuse_view3d(format!("{command} has no such setting here"));
            return true;
        };
        let view = (!self.camera.through).then_some(self.camera.view);
        let mut values = panel_values(&rows, &self.display.settings, view, camera);
        if value == "?" {
            self.status = values
                .get(&k)
                .map(|v| value_text(row, row_name, v))
                .unwrap_or_default();
            return true;
        }
        match parse_value(row, row_name, value) {
            Ok(v) => {
                values.set(&k, v);
                if let Some(view) = apply_value(&mut self.display.settings, &values, &k, camera) {
                    self.choose_view_type(view);
                }
                self.status = "Ready".into();
            }
            Err(e) => self.refuse_view3d(e),
        }
        true
    }
}
