//! Switching a view between viewport presets (Jason 2026-12-29):
//!
//! - every setting in Viewport Properties belongs to the preset;
//! - a setting the user changed stays when they switch presets;
//! - a setting they haven't touched follows the preset;
//! - Reset puts everything back to the current preset.
//!
//! The pies, the Display menu and the panel's Presets menu all come through
//! here. A preset the user saved is applied whole, since every value in it
//! is one they chose. Nothing here is an undo step: view display never is.
use super::advanced_view::{self, Detail};
use super::view_display::{Preset, STARTING_PRESET, Settings, Style, ViewDisplay};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The settings that make a preset what it is, so they always follow it: the
/// active meshes' Shading Style, and Materials with its light levels, which
/// tell Performance from Quality.
const ALWAYS_FOLLOW: [&str; 3] = [
    "active.style",
    "drawing.advanced.detail",
    "drawing.advanced.simple",
];
/// Lighting Source and Show Scene Lighting are two views of one choice:
/// they stay or follow together.
const LIGHTING: [&str; 2] = ["drawing.advanced.lighting", "drawing.scene_lighting"];

/// The preset a view shows, and which settings are the user's.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    pub name: String,
    /// The settings right after the switch: what differs now, the user
    /// changed since.
    shown: Settings,
    /// Settings changed before the switch, by path ("inactive.style").
    touched: BTreeSet<String>,
}

/// Each setting's value by path ("drawing.advanced.occlusion.mode").
type Flat = BTreeMap<String, Value>;

fn flat(settings: &Settings) -> Flat {
    fn walk(at: &str, value: Value, out: &mut Flat) {
        match value {
            Value::Object(map) => {
                for (key, value) in map {
                    let path = if at.is_empty() {
                        key
                    } else {
                        format!("{at}.{key}")
                    };
                    walk(&path, value, out);
                }
            }
            value => {
                out.insert(at.to_owned(), value);
            }
        }
    }
    let mut out = Flat::new();
    walk("", tree(settings), &mut out);
    out
}

/// The settings as saved. A group saving leaves out at its defaults is
/// written in full, so that changing one of its settings changes one path.
fn tree(settings: &Settings) -> Value {
    fn json(value: impl serde::Serialize) -> Value {
        serde_json::to_value(value).expect("view settings are plain data")
    }
    let mut all = json(settings);
    let advanced = &settings.drawing.advanced;
    for (group, name, value) in [
        (
            "/active",
            "transparency",
            json(settings.active.transparency),
        ),
        (
            "/inactive",
            "transparency",
            json(settings.inactive.transparency),
        ),
        ("/drawing/advanced", "occlusion", json(advanced.occlusion)),
        (
            "/drawing/advanced",
            "transparency",
            json(advanced.transparency),
        ),
        ("/drawing/advanced", "simple", json(advanced.simple)),
    ] {
        if let Some(Value::Object(map)) = all.pointer_mut(group) {
            map.insert(name.to_owned(), value);
        }
    }
    all
}

/// A view saved before Lighting Source existed has none; it means the one
/// Show Scene Lighting stood for.
fn with_lighting_source(mut settings: Settings) -> Settings {
    let drawing = &mut settings.drawing;
    let legacy = advanced_view::Lighting::legacy(drawing.scene_lighting);
    drawing.advanced.lighting.get_or_insert(legacy);
    settings
}

/// The paths whose values differ between `a` and `b`.
fn differing(a: &Flat, b: &Flat) -> BTreeSet<String> {
    a.keys()
        .chain(b.keys())
        .filter(|path| a.get(*path) != b.get(*path))
        .cloned()
        .collect()
}

/// `next` with the settings at `paths` taken from `now`.
fn keeping(next: Settings, now: &Settings, paths: &BTreeSet<String>) -> Settings {
    let from = flat(now);
    let mut merged = tree(&next);
    for path in paths {
        set(&mut merged, path, from.get(path).cloned());
    }
    // Both sides are valid settings and every value stays at its own path.
    serde_json::from_value(merged).unwrap_or(next)
}

/// Put `value` at `path`; `None` is a value saving leaves out.
fn set(root: &mut Value, path: &str, value: Option<Value>) {
    let (group, name) = path.rsplit_once('.').unwrap_or(("", path));
    let group = match group {
        "" => String::new(),
        group => format!("/{}", group.replace('.', "/")),
    };
    let Some(Value::Object(map)) = root.pointer_mut(&group) else {
        return;
    };
    match value {
        Some(value) => map.insert(name.to_owned(), value),
        None => map.remove(name),
    };
}

fn follows_always(path: &str) -> bool {
    ALWAYS_FOLLOW.iter().any(|follow| {
        path.strip_prefix(follow)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    })
}

impl Preset {
    /// Whether `settings` show this preset's look, whatever the user
    /// changed around it: its Shading Style, and for Lux its level.
    fn shows_in(&self, settings: &Settings) -> bool {
        let simple = |s: &Settings| s.drawing.advanced.detail == Detail::Simple;
        let own = self.apply_to(*settings);
        own.active.style == settings.active.style
            && (own.active.style != Style::Advanced || simple(&own) == simple(settings))
    }

    /// Whether this preset sets the setting at `path`.
    fn holds(&self, path: &str) -> bool {
        match path.split('.').next() {
            Some("active") => self.active.is_some(),
            Some("inactive") => self.inactive.is_some(),
            _ => self.drawing.is_some(),
        }
    }
}

impl ViewDisplay {
    fn applied_in<'a>(&self, presets: &'a [Preset]) -> Option<&'a Preset> {
        let name = &self.applied.as_ref()?.name;
        presets.iter().find(|p| p.name == *name)
    }

    /// The preset this view shows: the one picked last while its look is
    /// still on, else the built-in with this look. `None` for a shading
    /// style no preset has.
    pub fn current<'a>(&self, presets: &'a [Preset]) -> Option<&'a Preset> {
        self.applied_in(presets)
            .filter(|p| p.shows_in(&self.settings))
            .or_else(|| {
                presets
                    .iter()
                    .find(|p| p.built_in && p.shows_in(&self.settings))
            })
    }

    /// `current`, or the nearest thing to it for a style no preset has.
    fn base<'a>(&self, presets: &'a [Preset]) -> Option<&'a Preset> {
        self.current(presets)
            .or_else(|| self.applied_in(presets))
            .or_else(|| presets.iter().find(|p| p.name == STARTING_PRESET))
    }

    /// Whether a setting differs from the preset this view shows (the
    /// asterisk after its name).
    pub fn modified(&self, presets: &[Preset]) -> bool {
        self.current(presets)
            .is_some_and(|p| !p.matches(&with_lighting_source(self.settings)))
    }

    /// The settings that are the user's own.
    fn touched(&self, presets: &[Preset]) -> BTreeSet<String> {
        let now = flat(&self.settings);
        let mut touched = match (&self.applied, self.applied_in(presets)) {
            (Some(applied), Some(preset)) => {
                let default = flat(&preset.apply_to(applied.shown));
                let mut touched = applied.touched.clone();
                for path in differing(&now, &flat(&applied.shown)) {
                    // Changed back to the preset's value: not theirs any more.
                    if now.get(&path) == default.get(&path) {
                        touched.remove(&path);
                    } else {
                        touched.insert(path);
                    }
                }
                touched
            }
            // No preset picked yet (a new view, or one from a saved
            // layout): what isn't the preset's is the user's.
            _ => self.base(presets).map_or_else(BTreeSet::new, |preset| {
                differing(&now, &flat(&preset.apply_to(self.settings)))
            }),
        };
        touched.retain(|path| !follows_always(path));
        if LIGHTING.iter().any(|path| touched.contains(*path)) {
            touched.extend(LIGHTING.map(str::to_owned));
        }
        touched
    }

    /// Whether the inactive meshes' Shading Style is the user's choice: one
    /// they changed, or one in a preset they saved. Picking the style the
    /// built-in preset already has can't be told from leaving it alone.
    pub fn inactive_style_chosen(&self, presets: &[Preset]) -> bool {
        self.touched(presets).contains("inactive.style")
            || self
                .current(presets)
                .is_some_and(|p| !p.built_in && p.inactive.is_some())
    }

    fn settle(&mut self, name: &str, touched: BTreeSet<String>) {
        self.applied = Some(Applied {
            name: name.to_owned(),
            shown: self.settings,
            touched,
        });
    }

    /// Switch to `preset`: settings the user changed stay, the rest follow
    /// it. One they saved themselves replaces everything it holds.
    pub fn switch_to(&mut self, preset: &Preset, presets: &[Preset]) {
        self.settings = with_lighting_source(self.settings);
        let touched = self.touched(presets);
        if preset.built_in {
            let next = preset.apply_to(self.settings);
            self.settings = keeping(next, &self.settings, &touched);
            self.settle(&preset.name, touched);
        } else {
            self.take_whole(preset, touched);
        }
    }

    /// Put every setting back to the preset this view shows, and name it.
    pub fn reset(&mut self, presets: &[Preset]) -> Option<String> {
        let preset = self.base(presets)?;
        self.take_whole(preset, self.touched(presets));
        Some(preset.name.clone())
    }

    /// Take every value `preset` holds, the user's changes to them included.
    fn take_whole(&mut self, preset: &Preset, mut touched: BTreeSet<String>) {
        touched.retain(|path| !preset.holds(path));
        self.settings = preset.apply_to(self.settings);
        self.settle(&preset.name, touched);
    }

    /// Apply a Lux Options preset. What it sets isn't the user's change, so
    /// the next viewport preset still decides those settings.
    pub fn apply_lux(&mut self, lux: advanced_view::Preset, presets: &[Preset]) {
        let mut touched = self.touched(presets);
        let before = flat(&self.settings);
        lux.apply(&mut self.settings);
        for path in differing(&before, &flat(&self.settings)) {
            touched.remove(&path);
        }
        if let Some(name) = self.base(presets).map(|p| p.name.clone()) {
            self.settle(&name, touched);
        }
    }

    /// The settings were just saved as preset `name`: it is the view's look
    /// now, and the user's changes stay theirs.
    pub fn note_saved(&mut self, name: &str, presets: &[Preset]) {
        let touched = self.touched(presets);
        self.settle(name, touched);
    }

    /// The name of the preset picked last.
    pub fn applied_name(&self) -> Option<&str> {
        self.applied.as_ref().map(|a| a.name.as_str())
    }
}

impl crate::Operandi {
    /// Every viewport preset, the built-ins with the user's own Grid
    /// Visibility preference.
    pub(crate) fn viewport_presets(&self) -> Vec<Preset> {
        let mut all = self.view_presets.all();
        for preset in &mut all {
            self.fit_to_preferences(preset);
        }
        all
    }

    pub(crate) fn fit_to_preferences(&self, preset: &mut Preset) {
        if let Some(drawing) = preset.drawing.as_mut().filter(|_| preset.built_in) {
            drawing.grid = self.viewport_preferences.grid_visibility;
        }
    }

    /// Whether `preset` is the one this view shows, whatever the user
    /// changed on top of it (a pie slot's dot).
    pub(crate) fn shows_viewport_preset(&self, preset: &Preset) -> bool {
        let presets = self.viewport_presets();
        let current = self.display.current(&presets);
        current.is_some_and(|c| c.name == preset.name)
            || (!preset.built_in && preset.matches(&self.display.settings))
    }

    /// Whether this view differs from the preset it shows.
    pub(crate) fn view_differs_from_preset(&self) -> bool {
        self.display.modified(&self.viewport_presets())
    }

    /// The panel's Presets > Reset to <preset>.
    pub(crate) fn reset_view_to_preset(&mut self) {
        if let Some(name) = self.display.reset(&self.viewport_presets()) {
            self.status = format!("Viewport properties reset to {name}");
        }
    }
}

/// Carry each setting that differs between two very different views across
/// on its own and check only it changed.
#[cfg(test)]
pub(crate) fn every_path_for_tests() {
    let all = super::view_display::built_in();
    let find = |name: &str| all.iter().find(|p| p.name == name).unwrap();
    let plain = find("Performance").apply_to(Settings::default());
    let mut other = find("Quality").apply_to(Settings::default());
    other.drawing.advanced.transparency.layers = 9;
    other.drawing.advanced.color_space = advanced_view::ColorSpace::Srgb;
    other.drawing.point_size = 7.3;
    other.drawing.trackball = Some(true);
    other.inactive.transparency.mode = super::view_display::TransparencyMode::XRay;
    other.inactive.wire_color = Some([9, 8, 7]);
    for (from, to) in [(other, plain), (plain, other)] {
        let paths = differing(&flat(&from), &flat(&to));
        assert!(paths.len() > 15, "{paths:?}");
        for path in &paths {
            let one = BTreeSet::from([path.clone()]);
            let kept = keeping(to, &from, &one);
            assert_eq!(differing(&flat(&kept), &flat(&to)), one);
        }
        let everything = keeping(to, &from, &paths);
        assert_eq!(everything, from);
    }
}
