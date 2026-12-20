//! Colour presets (#1513, research spec color-swatches-1513 CS-10..CS-24):
//! the swatch strip along the bottom of the Colour Picker.
//!
//! - CS-21: presets are per user, on disk, shared by every scene (never in
//!   the scene file), one small file per colour in `<data>/Presets/Colors`.
//!   A file is `{"rgb": [r, g, b]}` in linear RGB, named after the preset.
//! - CS-24: Operandi's own small starter set (a grey ramp and a spread of
//!   hues) shows after the user's presets, so the strip is never empty.
//!   It is built in, so it can't be renamed or deleted.
//! - CS-13/14: Save Preset (Options tab) and the current swatch's
//!   right-click save the current colour as a new preset, no dialog.
//! - CS-18: double-click, or right-click > Load, puts a preset into the
//!   picker's colour (PROVISIONAL CSQ-3: the gesture of every preset
//!   browser; the spec's Q-3 is open).
//! - CS-17/19: presets keep the exact (HDR) value and load it as it is.
//! - CS-20: right-click > Rename or Delete (Delete removes the file; no undo).
//! - CS-15: drag the picker's New swatch onto the strip's "+" slot to save
//!   it, or onto one of your presets to replace that preset's colour
//!   (dropped on a starter swatch, it saves a new preset: the starter set
//!   is built in). Clicking "+" saves the current colour too.
//!
//! Not built yet: folders and extra paths (CS-12, CS-22), harmony Save as
//! Presets (CS-16).
use eframe::egui::{self, Color32, Sense, Stroke, Ui, vec2};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// One swatch's size in the strip (points).
const SWATCH: f32 = 18.;
/// Gap between swatches (points).
const GAP: f32 = 3.;
/// A preset file's extension.
const EXTENSION: &str = "json";

/// CS-24: Operandi's own starter set, sRGB hex (our choice, not a copy).
const STARTER: [(&str, &str); 14] = [
    ("Black", "#000000"),
    ("Dark Grey", "#404040"),
    ("Grey", "#808080"),
    ("Light Grey", "#bfbfbf"),
    ("White", "#ffffff"),
    ("Red", "#e53935"),
    ("Orange", "#fb8c00"),
    ("Yellow", "#fdd835"),
    ("Green", "#43a047"),
    ("Teal", "#00897b"),
    ("Blue", "#1e88e5"),
    ("Purple", "#8e24aa"),
    ("Pink", "#d81b60"),
    ("Brown", "#6d4c41"),
];

/// A colour being dragged out of the picker's New swatch (CS-15).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ColourDrag(pub [f64; 3]);

/// A colour preset: the user's (with its file) or a starter one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Preset {
    pub name: String,
    /// Linear RGB, exactly as saved (may be above 1).
    pub rgb: [f64; 3],
    /// The preset's file; `None` for the built-in starter set.
    pub path: Option<PathBuf>,
}

#[derive(Default)]
struct State {
    folder: Option<PathBuf>,
    /// The user's presets, read from the folder; `None` until read again.
    cached: Option<Vec<Preset>>,
    /// The preset being renamed, and the name typed so far.
    renaming: Option<(PathBuf, String)>,
    error: Option<String>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Where the user's colour presets live (set at launch).
pub(crate) fn set_folder(folder: PathBuf) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.folder = Some(folder);
        s.cached = None;
    });
}

/// Read the folder again next time (the picker opened, or a file changed).
pub(crate) fn refresh() {
    STATE.with(|s| s.borrow_mut().cached = None);
}

fn folder() -> Option<PathBuf> {
    STATE.with(|s| s.borrow().folder.clone())
}

/// The built-in starter set (CS-24).
pub(crate) fn starter() -> Vec<Preset> {
    STARTER
        .iter()
        .map(|(name, hex)| Preset {
            name: (*name).to_owned(),
            rgb: operandi_core::colour_math::parse_hex_rgb(hex, true).expect("valid hex"),
            path: None,
        })
        .collect()
}

/// The user's presets in `folder`, by name. Unreadable files are skipped.
pub(crate) fn read_folder(folder: &Path) -> Vec<Preset> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut out: Vec<Preset> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == EXTENSION))
        .filter_map(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            let rgb = parse(&text)?;
            let name = path.file_stem()?.to_string_lossy().into_owned();
            Some(Preset {
                name,
                rgb,
                path: Some(path),
            })
        })
        .collect();
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

fn parse(text: &str) -> Option<[f64; 3]> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let list = v.get("rgb")?.as_array()?;
    if list.len() != 3 {
        return None;
    }
    let mut rgb = [0.; 3];
    for (out, c) in rgb.iter_mut().zip(list) {
        *out = c.as_f64().filter(|c| c.is_finite() && *c >= 0.)?;
    }
    Some(rgb)
}

/// The user's presets (cached), then the starter set.
pub(crate) fn all() -> Vec<Preset> {
    let mut user = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.cached.is_none() {
            s.cached = Some(s.folder.as_deref().map(read_folder).unwrap_or_default());
        }
        s.cached.clone().unwrap_or_default()
    });
    user.extend(starter());
    user
}

/// A name not yet used in `folder`: "Color 1", "Color 2", ...
fn free_name(folder: &Path) -> String {
    (1..)
        .map(|n| format!("Color {n}"))
        .find(|name| !folder.join(format!("{name}.{EXTENSION}")).exists())
        .expect("some number is free")
}

/// CS-13: save `rgb` as a new preset in `folder`. Returns its name.
pub(crate) fn save_in(folder: &Path, rgb: [f64; 3]) -> Result<String, String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("Can't make {}: {e}", folder.display()))?;
    let name = free_name(folder);
    let path = folder.join(format!("{name}.{EXTENSION}"));
    let text = serde_json::json!({ "rgb": rgb }).to_string();
    std::fs::write(&path, text).map_err(|e| format!("Can't save {}: {e}", path.display()))?;
    Ok(name)
}

/// CS-15: give the preset at `path` a new colour (keeps its name).
pub(crate) fn replace(path: &Path, rgb: [f64; 3]) -> Result<(), String> {
    let text = serde_json::json!({ "rgb": rgb }).to_string();
    std::fs::write(path, text).map_err(|e| format!("Can't save {}: {e}", path.display()))
}

/// CS-20: rename the preset at `path` to `name`. Returns the new path.
pub(crate) fn rename(path: &Path, name: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\', ':']) || name.starts_with('.') {
        return Err("Give a name without / \\ or :".into());
    }
    let to = path.with_file_name(format!("{name}.{EXTENSION}"));
    if to != path && to.exists() {
        return Err(format!("A preset called {name} already exists"));
    }
    std::fs::rename(path, &to).map_err(|e| format!("Can't rename: {e}"))?;
    Ok(to)
}

/// CS-20: delete the preset at `path` (the file goes; no undo).
pub(crate) fn delete(path: &Path) -> Result<(), String> {
    std::fs::remove_file(path).map_err(|e| format!("Can't delete: {e}"))
}

/// Save the current colour as a preset (the picker's buttons).
pub(crate) fn save_current(rgb: [f64; 3]) {
    finish(save_here(rgb));
}

fn finish(result: Result<(), String>) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.error = result.err();
        s.cached = None;
    });
}

/// The strip: every preset as a swatch, then the "+" slot that saves
/// `current`. Returns the colour to load when one was activated this frame.
pub(crate) fn strip(
    ui: &mut Ui,
    fill: impl Fn([f64; 3]) -> Color32,
    current: [f64; 3],
) -> Option<[f64; 3]> {
    let mut load = None;
    ui.label("Presets");
    let presets = all();
    let width = ui.available_width().max(SWATCH);
    ui.allocate_ui(vec2(width, 0.), |ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        ui.horizontal_wrapped(|ui| {
            for preset in &presets {
                if let Some(rgb) = swatch(ui, preset, &fill) {
                    load = Some(rgb);
                }
            }
            add_slot(ui, current);
        });
    });
    rename_row(ui);
    if let Some(error) = STATE.with(|s| s.borrow().error.clone()) {
        ui.colored_label(crate::theme::error(), error);
    }
    load
}

fn swatch(ui: &mut Ui, preset: &Preset, fill: &impl Fn([f64; 3]) -> Color32) -> Option<[f64; 3]> {
    let (rect, response) = ui.allocate_exact_size(vec2(SWATCH, SWATCH), Sense::click());
    ui.painter().rect_filled(rect, 2., fill(preset.rgb));
    if let Some(dropped) = response.dnd_release_payload::<ColourDrag>() {
        finish(match &preset.path {
            Some(path) => replace(path, dropped.0),
            None => save_here(dropped.0),
        });
    }
    let dropping = response.dnd_hover_payload::<ColourDrag>().is_some();
    let stroke = if response.hovered() || dropping {
        Stroke::new(1.5_f32, crate::theme::text())
    } else {
        Stroke::new(1_f32, crate::theme::border())
    };
    ui.painter()
        .rect_stroke(rect, 2., stroke, egui::StrokeKind::Inside);
    let tip = match preset.path {
        Some(_) => format!(
            "{}\nDouble-click to load. Right-click to rename or delete. \
             Drop a color here to replace it.",
            preset.name
        ),
        None => format!("{} (starter set)\nDouble-click to load.", preset.name),
    };
    let response = response.on_hover_text(tip);
    let mut load = response.double_clicked().then_some(preset.rgb);
    response.context_menu(|ui| {
        if ui.button("Load").clicked() {
            load = Some(preset.rgb);
            ui.close();
        }
        if let Some(path) = &preset.path {
            if ui.button("Rename…").clicked() {
                let name = preset.name.clone();
                STATE.with(|s| s.borrow_mut().renaming = Some((path.clone(), name)));
                ui.close();
            }
            if ui.button("Delete").clicked() {
                finish(delete(path));
                ui.close();
            }
        }
    });
    load
}

/// The "+" slot after the presets: click saves the current colour, and a
/// colour dragged onto it is saved (CS-13, CS-15).
fn add_slot(ui: &mut Ui, current: [f64; 3]) {
    let (rect, response) = ui.allocate_exact_size(vec2(SWATCH, SWATCH), Sense::click());
    let dropping = response.dnd_hover_payload::<ColourDrag>().is_some();
    let colour = if response.hovered() || dropping {
        crate::theme::text()
    } else {
        crate::theme::border()
    };
    ui.painter().rect_stroke(
        rect,
        2.,
        Stroke::new(1_f32, colour),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "+",
        egui::FontId::proportional(SWATCH - 4.),
        colour,
    );
    let response = response.on_hover_text(
        "Save the current color as a preset. You can also drag the New swatch here.",
    );
    if let Some(dropped) = response.dnd_release_payload::<ColourDrag>() {
        save_current(dropped.0);
    } else if response.clicked() {
        save_current(current);
    }
}

fn save_here(rgb: [f64; 3]) -> Result<(), String> {
    match folder() {
        Some(folder) => save_in(&folder, rgb).map(|_| ()),
        None => Err("No preset folder".into()),
    }
}

/// The name field of a preset being renamed: Enter renames, Esc cancels.
fn rename_row(ui: &mut Ui) {
    let Some((path, mut name)) = STATE.with(|s| s.borrow().renaming.clone()) else {
        return;
    };
    let mut done = false;
    ui.horizontal(|ui| {
        ui.label("Rename");
        let edit = crate::controls::field_edit::add_singleline(ui, &mut name);
        edit.request_focus();
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            done = true;
        } else if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            finish(rename(&path, &name).map(|_| ()));
            done = true;
        }
    });
    STATE.with(|s| s.borrow_mut().renaming = (!done).then_some((path, name)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "operandi-colour-presets-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn cs24_the_starter_set_is_never_empty() {
        let starter = starter();
        assert_eq!(starter.len(), STARTER.len());
        assert!(starter.iter().all(|p| p.path.is_none()));
        assert_eq!(starter[0].rgb, [0.; 3]);
        assert_eq!(starter[4].rgb, [1.; 3]);
    }

    #[test]
    fn cs13_cs20_save_rename_delete_round_trip() {
        let dir = scratch("round-trip");
        assert!(read_folder(&dir).is_empty(), "no folder yet: nothing");
        // HDR values keep their exact value (CS-17/19).
        let first = save_in(&dir, [2.5, 0.25, 0.]).unwrap();
        let second = save_in(&dir, [0.1, 0.2, 0.3]).unwrap();
        assert_eq!((first.as_str(), second.as_str()), ("Color 1", "Color 2"));
        let read = read_folder(&dir);
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].rgb, [2.5, 0.25, 0.]);
        let path = read[0].path.clone().unwrap();
        let renamed = rename(&path, "Sunset").unwrap();
        assert!(rename(&renamed, "Color 2").is_err(), "a name already used");
        assert!(rename(&renamed, "a/b").is_err());
        let names: Vec<_> = read_folder(&dir).into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["Color 2", "Sunset"]);
        delete(&renamed).unwrap();
        assert_eq!(read_folder(&dir).len(), 1);
        // A freed name is used again.
        assert_eq!(save_in(&dir, [0.; 3]).unwrap(), "Color 1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cs15_replace_keeps_the_name_and_changes_the_colour() {
        let dir = scratch("replace");
        let name = save_in(&dir, [0.1, 0.2, 0.3]).unwrap();
        let path = dir.join(format!("{name}.{EXTENSION}"));
        replace(&path, [2., 0.5, 0.]).unwrap();
        let read = read_folder(&dir);
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].name, name);
        assert_eq!(read[0].rgb, [2., 0.5, 0.]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_files_are_skipped() {
        let dir = scratch("broken");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Bad.json"), "{\"rgb\": [1, 2]}").unwrap();
        std::fs::write(dir.join("Nan.json"), "not json").unwrap();
        std::fs::write(dir.join("Note.txt"), "{\"rgb\": [1, 1, 1]}").unwrap();
        std::fs::write(dir.join("Good.json"), "{\"rgb\": [1, 1, 1]}").unwrap();
        let read = read_folder(&dir);
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].name, "Good");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn all_lists_the_users_presets_then_the_starter_set() {
        let dir = scratch("all");
        set_folder(dir.clone());
        save_current([0.5, 0.5, 0.5]);
        let all = all();
        assert_eq!(all.len(), STARTER.len() + 1);
        assert_eq!(all[0].name, "Color 1");
        assert!(all[0].path.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
