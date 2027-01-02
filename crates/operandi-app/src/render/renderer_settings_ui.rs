//! A kit renderer's own settings as rows of the Render item, as the
//! renderer declares them (core `renderer_setting`): under the Renderer
//! choice, and in tabs of their own for the settings that name one. A 3D
//! view drawn by the renderer shows the same rows in Viewport Properties.
use crate::file_chooser::{Choose, Purpose, panel_start};
use crate::form::Unit;
use crate::form::rows::{
    button_with_key, check_d, choice_d, number_keyed_d, section_keyed, text_d,
};
use crate::render_item_ui::TABS;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::command_record::quote_text;
use operandi_core::kit_render::{
    self, KitRenderer, RendererButton, RendererSetting, SettingKind, SettingSection, SettingValue,
};
use operandi_core::kits::renderer_channels;
use operandi_core::render_settings::RenderSettings;
use std::collections::BTreeSet;
use std::sync::Mutex;

/// The section of the settings that name none, under the Renderer choice.
const PLAIN_SECTION: &str = "Renderer Settings";
/// The widest range of a number the renderer gives no limits.
const ANY_INT: i64 = 1_000_000_000;
const ANY_FLOAT: f64 = 1e12;

/// `text` kept for as long as the app runs: tab names and units come from
/// kits, and the form takes fixed text. Each is kept once, so this holds
/// only what the renderers picked so far declare.
fn kept(text: &str) -> &'static str {
    static KEPT: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut all = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(known) = all.get(text) {
        return known;
    }
    let new: &'static str = Box::leak(text.to_owned().into_boxed_str());
    all.insert(new);
    new
}

/// What the Render item calls `renderer`'s tab `tab`: its own name, with
/// the renderer's in front when the Render item has a tab called that.
fn tab_name(renderer: &KitRenderer, tab: &str) -> &'static str {
    if TABS.iter().any(|t| t.eq_ignore_ascii_case(tab)) {
        kept(&format!("{} {tab}", renderer.label))
    } else {
        kept(tab)
    }
}

/// The tabs the scene's kit renderer adds to the Render item.
pub(super) fn tabs(s: &RenderSettings) -> Vec<&'static str> {
    let renderer = kit_render::renderer(&s.renderer);
    renderer.map_or_else(Vec::new, |r| {
        let tabs = r.shown_tabs(s);
        tabs.into_iter().map(|tab| tab_name(&r, tab)).collect()
    })
}

/// The scene's kit renderer and its sections in the Render item's tab
/// `shown`; `None` when it adds no such tab.
pub(super) fn tab_rows(
    s: &RenderSettings,
    shown: &str,
) -> Option<(KitRenderer, Vec<SettingSection>)> {
    let renderer = kit_render::renderer(&s.renderer)?;
    let tab = renderer
        .shown_tabs(s)
        .into_iter()
        .find(|tab| tab_name(&renderer, tab) == shown)?;
    let sections = renderer.shown_sections(s, Some(tab));
    Some((renderer, sections))
}

/// A button pressed among the rows, run once the rows' own changes are in
/// the scene.
pub(super) enum Pressed {
    /// Browse… under the file setting with this key.
    Browse(String),
    /// A button of the kit: its line.
    Run(String),
}

impl Operandi {
    /// Runs the button `pressed` among `renderer`'s rows.
    pub(super) fn renderer_row_pressed(
        &mut self,
        renderer: &KitRenderer,
        pressed: Option<Pressed>,
    ) {
        match pressed {
            Some(Pressed::Run(line)) => self.execute(&line),
            Some(Pressed::Browse(key)) => self.browse_renderer_setting(renderer, &key),
            None => {}
        }
    }

    /// Browse… under file setting `key`: a file panel that starts where the
    /// path points.
    fn browse_renderer_setting(&mut self, renderer: &KitRenderer, key: &str) {
        let Some(setting) = renderer.setting(key) else {
            return;
        };
        let render = &self.editor.scene.render;
        let current = kit_render::setting_value(render, &renderer.id, setting).to_string();
        let (folder, name) = panel_start(&current);
        let request = Choose::KitFile {
            folder,
            name,
            title: title_case(&setting.label),
            extensions: setting.extensions.clone(),
            save: false,
            pick_folder: setting.folder,
        };
        let purpose = Purpose::RendererSettingFile(renderer.id.clone(), key.to_owned());
        if !self.choose(request, purpose) {
            self.status = format!("No file panel here: type the path into {}", setting.label);
        }
    }

    /// The path chosen with Browse…, through the setting's command
    /// (UIC-165). It isn't copied into the project: a colour config finds
    /// the files beside it.
    pub(crate) fn renderer_setting_file_chosen(
        &mut self,
        renderer: &str,
        key: &str,
        path: &std::path::Path,
    ) {
        let path = quote_text(&path.to_string_lossy());
        self.execute(&format!(
            "{} key:{} renderer:{renderer} value:{path}",
            operandi_core::render_renderer::SETTING,
            quote_text(key),
        ));
    }

    /// Viewport Properties edits this kit's scene values, even if the
    /// Render item has a different renderer selected for final pictures.
    pub(crate) fn live_renderer_rows(&mut self, ui: &mut Ui, renderer: KitRenderer) {
        let mut s = self.editor.scene.render.clone();
        let mut changed = None;
        let mut pressed = None;
        ui.label("Shared by all views and renders using this renderer.");
        // One page: the tabs' sections one under the other, named after both.
        let mut sections = renderer.shown_sections(&s, None);
        for tab in renderer.shown_tabs(&s) {
            sections.extend(renderer.shown_sections(&s, Some(tab)));
        }
        for section in &mut sections {
            if let (Some(tab), Some(name)) = (&section.tab, &section.name) {
                section.name = Some(format!("{tab}: {name}"));
            }
        }
        let mut note = |r: Response| {
            if r.changed() {
                changed = Some(r);
            }
        };
        rows(
            self,
            ui,
            &mut s,
            (&renderer, &sections),
            &mut pressed,
            &mut note,
        );
        self.commit_render_rows(ui, s, changed);
        self.renderer_row_pressed(&renderer, pressed);
    }
}

/// Words a Title Case label keeps small (UIC-111), unless first.
const SMALL_WORDS: [&str; 14] = [
    "a", "an", "and", "as", "by", "for", "in", "of", "on", "or", "the", "to", "when", "with",
];

/// A renderer's own label for a setting ("Step size when raymarching
/// volume") as a row label in Title Case (UIC-111): "Step Size when
/// Raymarching Volume". Words already holding capitals ("Mb") stay.
fn title_case(label: &str) -> String {
    let label = label.trim().trim_end_matches(':');
    label
        .split(' ')
        .enumerate()
        .map(|(i, w)| {
            let lower = w.to_lowercase();
            if (i > 0 && SMALL_WORDS.contains(&lower.as_str()))
                || w.chars().skip(1).any(char::is_uppercase)
            {
                return w.to_owned();
            }
            let mut c = w.chars();
            c.next()
                .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// UIC-58/59. A hint can only group three consecutive, named float
/// fields. Keep scalar rows for incomplete groups and out-of-range scenes.
fn renderer_color_row(
    app: &Operandi,
    ui: &mut Ui,
    s: &mut RenderSettings,
    renderer: &str,
    rows: &[operandi_core::kit_render::RendererSetting],
) -> Option<Response> {
    let [red, green, blue, ..] = rows else {
        return None;
    };
    let hint = red.color.as_ref()?;
    if hint.label.trim().is_empty() || green.key != hint.green || blue.key != hint.blue {
        return None;
    }
    let channels = [red, green, blue];
    let mut rgb = [0.; 3];
    let mut defaults = [0.; 3];
    for (i, channel) in channels.iter().enumerate() {
        if channel.kind != SettingKind::Float {
            return None;
        }
        rgb[i] = kit_render::setting_value(s, renderer, channel).number()?;
        defaults[i] = channel.default.number()?;
        if !(0.0..=1.0).contains(&rgb[i]) || !(0.0..=1.0).contains(&defaults[i]) {
            return None;
        }
    }
    let can_reset = rgb != defaults;
    let field = ui
        .push_id((renderer, &red.key), |ui| {
            if channels.iter().all(|c| renderer_channels::keyable(c)) {
                let names = channels.map(|c| renderer_channels::channel(renderer, c));
                app.render_row(&names.each_ref().map(String::as_str));
            }
            crate::form::rows::status(can_reset);
            crate::form::rows::row(ui, &title_case(&hint.label), |ui| {
                let options = crate::colour_field::Options::ui().with_default(defaults, can_reset);
                crate::colour_field::show(ui, &mut rgb, options)
            })
            .inner
        })
        .inner;
    if field.changed() {
        for (channel, value) in channels.into_iter().zip(rgb) {
            // All three are floats. The enclosing tab commits this copy once.
            let _ =
                kit_render::set_setting_value(s, renderer, channel, &SettingValue::Float(value));
        }
    }
    Some(field.response.on_hover_text(format!(
        "Linear RGB ({}, {}, {})",
        red.key, green.key, blue.key
    )))
}

/// `renderer`'s `sections`, each a foldable bar (UIC-105) with a row per
/// setting, then its buttons (UIC-116). Values go into the scene through
/// the same Render Settings undo step as every other row (RI-04).
pub(super) fn rows(
    app: &Operandi,
    ui: &mut Ui,
    s: &mut RenderSettings,
    (renderer, sections): (&KitRenderer, &[SettingSection]),
    pressed: &mut Option<Pressed>,
    note: &mut impl FnMut(Response),
) {
    for section in sections {
        // A setting with fields on the material has no row here.
        let settings: Vec<RendererSetting> = section
            .settings
            .iter()
            .filter(|setting| !app.has_material_map(renderer, setting))
            .cloned()
            .collect();
        if settings.is_empty() && section.buttons.is_empty() {
            continue;
        }
        let tab = section.tab.as_deref();
        let title = section.name.as_deref().or(tab).unwrap_or(PLAIN_SECTION);
        // Its own fold state: "Sampling" is a section of Cycles' too.
        let key = if title == PLAIN_SECTION {
            title.to_owned()
        } else {
            format!("{}/{}/{title}", renderer.id, tab.unwrap_or_default())
        };
        section_keyed(ui, &key, title, false, |ui| {
            let mut left = settings.as_slice();
            while let Some((setting, rest)) = left.split_first() {
                let why = renderer.greyed_out(s, setting);
                // Greyed in place (UIC-92, UIC-117); only a `shown_by` of
                // the kit hides a row, and then it isn't in `sections`.
                let colour = ui.gated_ui(why.as_deref(), |ui| {
                    if let Some(r) = renderer_color_row(app, ui, s, &renderer.id, left) {
                        note(r);
                        return true;
                    }
                    note(setting_row(app, ui, s, renderer, setting));
                    // On the row right under its field (UIC-116).
                    if setting.file && browse_button(ui, setting).clicked() {
                        *pressed = Some(Pressed::Browse(setting.key.clone()));
                    }
                    false
                });
                left = if colour.inner { &left[3..] } else { rest };
            }
            for (i, button) in section.buttons.iter().enumerate() {
                let line = app.with_items(&button.command);
                if kit_button(app, ui, s, renderer, (i, button), &line).clicked() {
                    *pressed = Some(Pressed::Run(line));
                }
            }
        });
    }
}

fn browse_button(ui: &mut Ui, setting: &RendererSetting) -> Response {
    let what = if setting.folder { "folder" } else { "file" };
    button_with_key(ui, &format!("browse:{}", setting.key), "Browse…").on_hover_text(format!(
        "Pick the {what} for {}",
        title_case(&setting.label)
    ))
}

/// A button of the kit, the `i`-th of its section: grey while its line
/// can't run or a setting rules it out.
fn kit_button(
    app: &Operandi,
    ui: &mut Ui,
    s: &RenderSettings,
    renderer: &KitRenderer,
    (i, button): (usize, &RendererButton),
    line: &str,
) -> Response {
    let why = renderer.not_enabled(s, button.enabled_by.as_ref());
    let why = why.or_else(|| match app.line_state(line) {
        Some(state) => state.unavailable,
        None => Some("This command isn't there now".into()),
    });
    let tip = button.hint.as_ref().unwrap_or(&button.command);
    ui.gated_ui(why.as_deref(), |ui| {
        button_with_key(ui, &format!("button:{i}:{}", button.label), &button.label)
            .on_hover_text(tip)
    })
    .inner
}

/// One setting's row: a switch is a check box (UIC-50, UIC-115), a list of
/// choices a drop-down (UIC-88), a number a number field in its range and
/// unit (UIC-51..53, UIC-113), text a text field (UIC-113). Each has a
/// status light against the renderer's default (UIC-112) and a tooltip
/// naming the renderer's key (UIC-119).
fn setting_row(
    app: &Operandi,
    ui: &mut Ui,
    s: &mut RenderSettings,
    renderer: &KitRenderer,
    setting: &RendererSetting,
) -> Response {
    let current = kit_render::setting_value(s, &renderer.id, setting);
    let label = title_case(&setting.label);
    let help = setting.hint.as_deref().unwrap_or(&setting.label);
    let tip = format!(
        "{}. {} setting {}; default {}",
        help.trim_end_matches('.'),
        renderer.label,
        setting.key,
        setting.text(&setting.default)
    );
    let mut value = current.clone();
    // Its own id: labels may repeat between sections.
    let response = ui
        .push_id((&renderer.id, &setting.key), |ui| {
            if renderer_channels::keyable(setting) {
                app.render_row(&[&renderer_channels::channel(&renderer.id, setting)]);
            }
            if !setting.choices.is_empty() {
                let mut options: Vec<(SettingValue, &str)> = setting
                    .choices
                    .iter()
                    .map(|c| (c.value.clone(), c.label.as_str()))
                    .collect();
                // The scene's value, which the kit doesn't offer (now).
                let kept = format!("{current} (not in the list)");
                if !setting.offers(&current) {
                    options.push((current.clone(), &kept));
                }
                return choice_d(ui, &label, &mut value, &setting.default, &options, &tip);
            }
            match setting.kind {
                SettingKind::Bool => {
                    let mut on = current.flag().unwrap_or(false);
                    let default = setting.default.flag().unwrap_or(false);
                    let r = check_d(ui, &label, &mut on, default, &tip);
                    value = SettingValue::Bool(on);
                    r
                }
                SettingKind::Int | SettingKind::Float => {
                    number_row(ui, setting, &label, &mut value, &tip)
                }
                SettingKind::String => {
                    let mut text = current.to_string();
                    let r = text_d(ui, &label, &mut text, &setting.default.to_string(), &tip);
                    value = SettingValue::Text(text);
                    r
                }
            }
        })
        .inner;
    if response.changed() {
        // The fields only make values the setting takes.
        let _ = kit_render::set_setting_value(s, &renderer.id, setting, &value);
    }
    response
}

/// A number's field. The scene and the kit hold metres, radians and
/// fractions, as in every kit field; the form shows degrees and percent.
fn number_row(
    ui: &mut Ui,
    setting: &RendererSetting,
    label: &str,
    value: &mut SettingValue,
    tip: &str,
) -> Response {
    let number = |v: &SettingValue| v.number().unwrap_or(0.);
    let key = &setting.key;
    if setting.kind == SettingKind::Int {
        let unit = match setting.unit.as_deref() {
            Some(unit) => suffix(unit),
            None => Unit::Count,
        };
        let mut n = number(value).round() as i64;
        let range = setting.min.map_or(-ANY_INT, |min| min as i64)
            ..=setting.max.map_or(ANY_INT, |max| max as i64);
        let default = number(&setting.default).round() as i64;
        let r = number_keyed_d(ui, key, label, &mut n, default, unit, range, tip);
        if r.changed() {
            *value = SettingValue::Int(n);
        }
        return r;
    }
    let (unit, shown) = match setting.unit.as_deref() {
        Some("distance") => (Unit::Distance, 1.),
        Some("angle") => (Unit::Angle, 1f64.to_degrees()),
        Some("percent") => (Unit::Percent, 100.),
        Some(unit) => (suffix(unit), 1.),
        None => (Unit::Scalar, 1.),
    };
    let low = setting.min.unwrap_or(-ANY_FLOAT);
    let high = setting.max.unwrap_or(ANY_FLOAT);
    let default = number(&setting.default);
    let mut n = number(value) * shown;
    let range = low * shown..=high * shown;
    let r = number_keyed_d(ui, key, label, &mut n, default * shown, unit, range, tip);
    if r.changed() {
        // Back in the kit's unit, a limit or the default may be a hair off.
        let n = (n / shown).clamp(low, high);
        let same = (n - default).abs() <= f64::EPSILON * default.abs().max(1.);
        *value = SettingValue::Float(if same { default } else { n });
    }
    r
}

/// A renderer's own unit, after the number: "px" shows as "8 px".
fn suffix(unit: &str) -> Unit {
    Unit::Suffix(kept(&format!(" {unit}")))
}
