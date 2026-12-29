//! The Render item's Properties (render item spec v1.2, specifications/
//! render-item-2026-11-11): clicking Render at the top of the Shader Tree
//! selects it (RI-02) and the Properties panel shows its Frame, Settings
//! and Preview tabs (RI-10). Every change is one "Render Settings" undo
//! step (RI-04); a drag on a number is one step for the whole drag.
//!
//! Built: Render Camera, Frame Width / Height, Maximum Quality, Noise
//! Threshold, the three ray depths, Maximum Radiance, the Global
//! Illumination tab (render_item_gi_ui.rs), Convergence Target and Max Render Time (Preview only). Left off until
//! built (RI-14, RI-B05/B06): User Channels and Tags tabs, Apply Preset,
//! Ray Tracing Engine, Resolution Unit / DPI, Pixel Aspect Ratio, Render
//! Region, the reference's Geometry and Displacement rows (Settings ▸
//! Geometry holds Cycles' own, render_item_geometry_ui.rs), and
//! the frame size's value presets and link (UIC-55/56, which the form
//! doesn't have yet).
use crate::form::Unit;
use crate::form::rows::{check_d, choice_d, number_d};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::render_settings::{
    FILTER_WIDTH_RANGE, MAX_DEPTH, MAX_FRAME, PANEL_MAX_SAMPLES, PixelFilter, RenderSettings,
};

/// The Render item's tabs (RI-10), top to bottom.
pub(crate) const FRAME_TAB: &str = "Frame";
pub(crate) const SETTINGS_TAB: &str = "Settings";
pub(crate) const GI_TAB: &str = "Global Illumination";
/// Speed and memory rows only Cycles has (RS-C54, RS-C56; Jason
/// 2026-12-12: a Render item tab, because they are per scene).
pub(crate) const PERFORMANCE_TAB: &str = "Performance";
pub(crate) const PREVIEW_TAB: &str = "Preview";
/// RS-T10: the Render item ends with User Channels like every Shader Tree
/// item (its channels live under `layer_channels::RENDER_ITEM_KEY`).
pub(crate) const USER_CHANNELS_TAB: &str = "User Channels";
pub(crate) const TABS: [&str; 6] = [
    FRAME_TAB,
    SETTINGS_TAB,
    GI_TAB,
    PERFORMANCE_TAB,
    PREVIEW_TAB,
    USER_CHANNELS_TAB,
];

impl Operandi {
    /// Whether the Render row is the Shader Tree's selection.
    pub(crate) fn render_item_selected(&self) -> bool {
        self.shading.render_selected
            && self.shading.selected.is_empty()
            && self.shading.environment.is_none()
    }

    /// RI-02: select the Render item (and nothing else in the tree).
    pub(crate) fn select_render_item(&mut self) {
        self.shading.selected.clear();
        self.shading.environment = None;
        self.shading.render_selected = true;
    }

    /// The rows of the Render item's `tab`.
    pub(crate) fn render_item_rows(&mut self, ui: &mut Ui, tab: &str) {
        let mut s = self.editor.scene.render.clone();
        let defaults = RenderSettings::new_scene();
        let mut changed = None::<Response>;
        let mut note = |r: Response| {
            if r.changed() {
                changed = Some(match changed.take() {
                    Some(c) => c | r,
                    None => r,
                });
            }
        };
        let mut camera_pick = None;
        ui.spacing_mut().item_spacing.y = 2.;
        // RI-11: the Name row, greyed (the Render item isn't renamed).
        // Once when several tabs are on show (PT-10).
        if !self.property_pages.shared_rows_elsewhere {
            ui.gated_ui(
                crate::unavailable::unless(false, "The Render item can't be renamed"),
                |ui| {
                    let mut name = "Render".to_owned();
                    crate::form::rows::text_d(ui, "Name", &mut name, "Render", "The Render item");
                },
            );
        }
        ui.scope(|ui| {
            // Renderer kits: with a kit's renderer the Cycles-only rows
            // stay where they are, kept, greyed (UIC-92).
            let cycles_only = crate::unavailable::unless(!s.uses_kit_renderer(), CYCLES_ONLY);
            if tab == SETTINGS_TAB {
                renderer_row(ui, &mut s, &mut note);
                let renderer = operandi_core::kit_render::renderer(&s.renderer);
                renderer_settings_rows(self, ui, &mut s, renderer, &mut note);
                let cameras = self.camera_items();
                settings_tab(ui, &mut s, &defaults, &cameras, cycles_only, &mut note);
            } else if tab == GI_TAB {
                ui.gated_ui(cycles_only, |ui| {
                    crate::render::render_item_gi_ui::global_illumination_tab(
                        ui, &mut s, &defaults, &mut note,
                    )
                });
            } else if tab == PERFORMANCE_TAB {
                ui.gated_ui(cycles_only, |ui| {
                    crate::render::render_item_cycles_ui::performance_tab(
                        ui, &mut s, &defaults, &mut note,
                    )
                });
            } else if tab == PREVIEW_TAB {
                preview_tab(ui, &mut s, &defaults, &mut note);
            } else {
                camera_pick = self.frame_tab(ui, &mut s, &defaults, &mut note);
            }
        });
        if let Some(id) = camera_pick {
            self.run(Command::SetRenderCamera(id));
        }
        self.commit_render_rows(ui, s, changed);
    }

    /// Viewport Properties edits this kit's scene values, even if the
    /// Render item has a different renderer selected for final pictures.
    pub(crate) fn live_renderer_rows(
        &mut self,
        ui: &mut Ui,
        renderer: operandi_core::kit_render::KitRenderer,
    ) {
        let mut s = self.editor.scene.render.clone();
        let mut changed = None;
        ui.label("Shared by all views and renders using this renderer.");
        renderer_settings_rows(self, ui, &mut s, Some(renderer), &mut |r| {
            if r.changed() {
                changed = Some(r);
            }
        });
        self.commit_render_rows(ui, s, changed);
    }

    fn commit_render_rows(&mut self, ui: &Ui, s: RenderSettings, changed: Option<Response>) {
        let Some(response) = changed else {
            if !ui.input(|i| i.pointer.any_down()) {
                self.shading.render_gesture = None;
            }
            return;
        };
        if s == self.editor.scene.render {
            return;
        }
        // One undo step per drag (RI-04); a typed or picked value is one.
        let dragging = response.dragged() || ui.input(|i| i.pointer.any_down());
        let gesture = match self.shading.render_gesture {
            Some(g) if dragging => g,
            _ => crate::colour_field::next_gesture(),
        };
        self.shading.render_gesture = dragging.then_some(gesture);
        let previous = self.editor.history.undo_fold.replace(gesture);
        self.run(Command::SetRenderSettings(s));
        self.editor.history.undo_fold = previous;
    }

    /// The scene's camera items (id, name), in item order.
    fn camera_items(&self) -> Vec<(u64, String)> {
        (self.editor.scene.items.iter())
            .filter(|i| i.camera.is_some())
            .map(|i| (i.id, i.name.clone()))
            .collect()
    }

    /// The Frame tab (RI-F01, RI-F03). Returns a newly picked render
    /// camera.
    fn frame_tab(
        &self,
        ui: &mut Ui,
        s: &mut RenderSettings,
        defaults: &RenderSettings,
        note: &mut impl FnMut(Response),
    ) -> Option<u64> {
        let scene = &self.editor.scene;
        let cameras = self.camera_items();
        let mut picked = None;
        crate::form::rows::section(ui, "Camera", false, |ui| {
            ui.gated_ui(
                crate::unavailable::unless(!cameras.is_empty(), "The scene has no camera"),
                |ui| {
                    let current = scene.render_camera();
                    let mut chosen = current;
                    let options: Vec<(Option<u64>, &str)> = cameras
                        .iter()
                        .map(|(id, name)| (Some(*id), name.as_str()))
                        .collect();
                    crate::form::rows::status(false);
                    let r = crate::option_row::choice(
                        ui,
                        "render-item-camera",
                        "Render Camera",
                        &mut chosen,
                        &options,
                    );
                    r.response.on_hover_text(
                        "The camera F9 renders through, and the Preview's (Render Camera). \
                         Same as Set as Render Camera in the item list",
                    );
                    if r.inner && chosen != current {
                        picked = chosen;
                    }
                },
            );
        });
        crate::form::rows::section(ui, "Frame Options", false, |ui| {
            let override_on = scene
                .render_camera()
                .and_then(|id| scene.item(id))
                .and_then(|i| i.camera.as_ref())
                .is_some_and(|c| c.resolution.enable);
            let tip = if override_on {
                " The render camera's Override Render Resolution is on, so it wins."
            } else {
                ""
            };
            note(number_d(
                ui,
                "Frame Width",
                &mut s.frame[0],
                defaults.frame[0],
                Unit::Suffix(" px"),
                1..=MAX_FRAME,
                &format!("Width of the rendered picture in pixels.{tip}"),
            ));
            note(number_d(
                ui,
                "Frame Height",
                &mut s.frame[1],
                defaults.frame[1],
                Unit::Suffix(" px"),
                1..=MAX_FRAME,
                &format!("Height of the rendered picture in pixels.{tip}"),
            ));
            crate::render::render_item_cycles_ui::transparent_background_row(ui, s, defaults, note);
        });
        picked
    }
}

/// Why a row only Cycles reads is greyed with a kit's renderer.
pub(crate) const CYCLES_ONLY: &str = "Used by Cycles";

/// Renderer kits: the Renderer choice, first in the Settings tab (a
/// dropdown, UIC-88/UIC-113). Its entries come from the one renderer
/// table built-ins and kits share (KIT-1); a renderer whose kit is
/// missing or off stays chosen, shown red like an unknown command line
/// (UIC-221), and saves back unchanged.
fn renderer_row(ui: &mut Ui, s: &mut RenderSettings, note: &mut impl FnMut(Response)) {
    use operandi_core::kit_render;
    crate::form::rows::section(ui, "Renderer", false, |ui| {
        let choices = kit_render::choices(&s.renderer);
        let missing = choices.iter().any(|c| c.missing && c.id == s.renderer);
        let options: Vec<(String, &str)> = choices
            .iter()
            .map(|c| (c.id.clone(), c.label.as_str()))
            .collect();
        let mut chosen = s.renderer.clone();
        crate::form::rows::status(s.renderer != kit_render::DEFAULT);
        let r = ui.scope(|ui| {
            if missing {
                ui.visuals_mut().override_text_color = Some(ui.visuals().error_fg_color);
            }
            crate::option_row::choice(
                ui,
                "render-item-renderer",
                "Renderer",
                &mut chosen,
                &options,
            )
        });
        let r = r.inner;
        let tip = if missing {
            format!(
                "This scene renders with {}, from a kit that isn't installed or is turned off.                  Turn the kit on, or pick another renderer",
                s.renderer
            )
        } else {
            "What renders the scene for Render (F9) and Render Range. Kits can add renderers;              the Preview always uses Cycles"
                .to_owned()
        };
        let mut response = r.response.on_hover_text(tip);
        if r.inner && chosen != s.renderer {
            s.renderer = chosen;
            response.mark_changed();
        }
        note(response);
    });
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
    ui: &mut Ui,
    s: &mut RenderSettings,
    renderer: &str,
    rows: &[operandi_core::kit_render::RendererSetting],
) -> Option<Response> {
    use operandi_core::kit_render::{self, SettingKind, SettingValue};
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

/// Hydra step H2: the chosen kit renderer's own settings, as the renderer
/// declares them (settings as data), in their own section right under the
/// Renderer choice. A switch is a check box row (UIC-50, UIC-115), a
/// whole number or a number a number field (UIC-51..53, UIC-113), text a
/// text field (UIC-113); each row has a status light against the
/// renderer's default (UIC-112) and a tooltip naming the renderer's key
/// (UIC-119). Values go into the scene through the same Render Settings
/// undo step as every other row (RI-04).
fn renderer_settings_rows(
    app: &Operandi,
    ui: &mut Ui,
    s: &mut RenderSettings,
    renderer: Option<operandi_core::kit_render::KitRenderer>,
    note: &mut impl FnMut(Response),
) {
    use operandi_core::kit_render::{self, SettingKind, SettingValue};
    let Some(renderer) = renderer else {
        return;
    };
    let mut rows = renderer.settings.as_slice();
    if rows
        .iter()
        .all(|setting| app.has_material_map(&renderer, setting))
    {
        return;
    }
    crate::form::rows::section(ui, "Renderer Settings", false, |ui| {
        while let Some((setting, rest)) = rows.split_first() {
            if let Some(response) = renderer_color_row(ui, s, &renderer.id, rows) {
                note(response);
                rows = &rows[3..];
                continue;
            }
            rows = rest;
            if app.has_material_map(&renderer, setting) {
                continue;
            }
            let current = kit_render::setting_value(s, &renderer.id, setting);
            let label = title_case(&setting.label);
            let tip = format!(
                "{}. {} setting {}; default {}",
                setting.label.trim_end_matches('.'),
                renderer.label,
                setting.key,
                setting.default
            );
            let mut changed = None;
            let r = match setting.kind {
                SettingKind::Bool => {
                    let mut on = current.flag().unwrap_or(false);
                    let default = setting.default.flag().unwrap_or(false);
                    let r = check_d(ui, &label, &mut on, default, &tip);
                    if r.changed() {
                        changed = Some(SettingValue::Bool(on));
                    }
                    r
                }
                SettingKind::Int => {
                    let mut n = current.number().unwrap_or(0.0).round() as i64;
                    let default = setting.default.number().unwrap_or(0.0).round() as i64;
                    let r = crate::form::rows::number_keyed_d(
                        ui,
                        &setting.key,
                        &label,
                        &mut n,
                        default,
                        Unit::Count,
                        -1_000_000_000..=1_000_000_000,
                        &tip,
                    );
                    if r.changed() {
                        changed = Some(SettingValue::Int(n));
                    }
                    r
                }
                SettingKind::Float => {
                    let mut n = current.number().unwrap_or(0.0);
                    let default = setting.default.number().unwrap_or(0.0);
                    let r = crate::form::rows::number_keyed_d(
                        ui,
                        &setting.key,
                        &label,
                        &mut n,
                        default,
                        Unit::Scalar,
                        -1e12..=1e12,
                        &tip,
                    );
                    if r.changed() {
                        changed = Some(SettingValue::Float(n));
                    }
                    r
                }
                SettingKind::String => {
                    let mut t = current.to_string();
                    let default = setting.default.to_string();
                    let r = crate::form::rows::text_d(ui, &label, &mut t, &default, &tip);
                    if r.changed() {
                        changed = Some(SettingValue::Text(t));
                    }
                    r
                }
            };
            if let Some(value) = changed {
                // A value of the wrong kind can't come from these fields.
                let _ = kit_render::set_setting_value(s, &renderer.id, setting, &value);
            }
            note(r);
        }
    });
}

/// The Settings tab (RI-S03, S04, S06..S08, S10, S11). `cycles_only`
/// greys the rows a kit's renderer doesn't read.
fn settings_tab(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    cameras: &[(u64, String)],
    cycles_only: Option<&str>,
    note: &mut impl FnMut(Response),
) {
    crate::form::rows::section(ui, "Sampling", false, |ui| {
        // Older scenes and scripts may hold more than the panel's range.
        let most = PANEL_MAX_SAMPLES.max(s.samples);
        note(number_d(
            ui,
            "Maximum Quality",
            &mut s.samples,
            defaults.samples,
            Unit::Count,
            1..=most,
            "Most samples each pixel gets. Low is fast and noisy, high is clean and slow",
        ));
        ui.gated_ui(cycles_only, |ui| {
            let mut percent = s.adaptive_threshold * 100.;
            let r = number_d(
                ui,
                "Noise Threshold",
                &mut percent,
                defaults.adaptive_threshold * 100.,
                Unit::Percent,
                0.0..=100.0,
                "A pixel stops sampling once its noise is below this. Higher is faster and \
                 noisier; 0 % samples every pixel to Maximum Quality",
            );
            if r.changed() {
                s.adaptive_threshold = (percent / 100.).clamp(0., 1.);
            }
            note(r);
            filter_rows(ui, s, defaults, note);
        });
    });
    ui.gated_ui(cycles_only, |ui| {
        cycles_rows(ui, s, defaults, cameras, note)
    });
}

/// RS-S05: Antialiasing Filter and Filter Width. Picking a filter sets
/// the width it starts with (Box 1 px, the others 1.5 px).
fn filter_rows(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    let before = s.pixel_filter;
    let options: Vec<(PixelFilter, &str)> =
        PixelFilter::ALL.iter().map(|&f| (f, f.label())).collect();
    note(choice_d(
        ui,
        "Antialiasing Filter",
        &mut s.pixel_filter,
        &defaults.pixel_filter,
        &options,
        "How each pixel blends its samples. Gaussian is soft and smooth, Box the \
         sharpest and most jagged, Blackman-Harris in between",
    ));
    if s.pixel_filter != before {
        s.filter_width = s.pixel_filter.default_width();
    }
    note(number_d(
        ui,
        "Filter Width",
        &mut s.filter_width,
        defaults.filter_width,
        Unit::Suffix(" px"),
        FILTER_WIDTH_RANGE,
        "How far, in pixels, each sample spreads. Wider is softer",
    ));
}

/// The Settings tab's rows only Cycles reads.
fn cycles_rows(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    cameras: &[(u64, String)],
    note: &mut impl FnMut(Response),
) {
    crate::form::rows::section(ui, "Ray Depth", false, |ui| {
        note(number_d(
            ui,
            "Diffuse Depth",
            &mut s.diffuse_depth,
            defaults.diffuse_depth,
            Unit::Count,
            0..=MAX_DEPTH,
            "Most times light bounces off matte surfaces. 0 is direct light only",
        ));
        note(number_d(
            ui,
            "Reflection Depth",
            &mut s.reflection_depth,
            defaults.reflection_depth,
            Unit::Count,
            0..=MAX_DEPTH,
            "Most mirror and glossy bounces",
        ));
        note(number_d(
            ui,
            "Refraction Depth",
            &mut s.refraction_depth,
            defaults.refraction_depth,
            Unit::Count,
            0..=MAX_DEPTH,
            "Most bounces through glass and liquids. Too low turns stacked glass black",
        ));
        crate::render::render_item_cycles_ui::ray_depth_rows(ui, s, defaults, note);
    });
    // CP-05..CP-08: between Ray Depth and Volumes.
    crate::render::render_item_geometry_ui::geometry_section(ui, s, defaults, cameras, note);
    crate::render::render_item_cycles_ui::volumes_section(ui, s, defaults, note);
    // RI-12: the rows the spec keeps under More start folded; renamed
    // Advanced Sampling (Cycles placement spec J3, Jason 2026-12-20).
    crate::form::rows::section(ui, "Advanced Sampling", true, |ui| {
        note(number_d(
            ui,
            "Maximum Radiance",
            &mut s.max_radiance,
            defaults.max_radiance,
            Unit::Scalar,
            0.0..=1e6,
            "Bounced light brighter than this is clamped, to stop fireflies. 0 is off. \
             What the camera sees directly is never clamped; keep it above 1",
        ));
        crate::render::render_item_cycles_ui::more_rows(ui, s, defaults, note);
    });
}

/// The Preview tab (RI-P01, RI-P02): when the Preview window stops. F9
/// final renders don't use either row.
fn preview_tab(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderSettings,
    note: &mut impl FnMut(Response),
) {
    crate::form::rows::section(ui, "Preview", false, |ui| {
        let mut percent = s.preview_convergence * 100.;
        let r = number_d(
            ui,
            "Convergence Target",
            &mut percent,
            defaults.preview_convergence * 100.,
            Unit::Percent,
            0.0..=100.0,
            "The Preview says Finished and stops at this share of its Samples \
             (Preview Settings). Final renders (F9) don't use it",
        );
        if r.changed() {
            s.preview_convergence = (percent / 100.).clamp(0., 1.);
        }
        note(r);
        note(number_d(
            ui,
            "Max Render Time",
            &mut s.preview_time_limit,
            defaults.preview_time_limit,
            Unit::Suffix(" min"),
            0.0..=operandi_core::render_settings::MAX_PREVIEW_MINUTES,
            "The Preview stops after this many minutes and keeps what it has. 0 is no \
             limit. Final renders (F9) don't use it",
        ));
    });
}
