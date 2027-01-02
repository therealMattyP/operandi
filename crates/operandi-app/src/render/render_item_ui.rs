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
//! the frame size's value presets (UIC-55, which the form doesn't have
//! yet).
use crate::form::Unit;
use crate::form::rows::{choice_d, linked_edit_mode, linked_number_d, number_d};
use crate::render::frame_size_link::{self, FrameLink};
use crate::render::render_rows::RenderRows;
use crate::render::renderer_settings_ui;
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

    /// The Render item's tabs: its own, with the picked kit renderer's
    /// tabs right after Settings, where its Renderer choice is.
    pub(crate) fn render_item_tabs(&self) -> Vec<&'static str> {
        let mut tabs = TABS.to_vec();
        let after = tabs.iter().position(|t| *t == SETTINGS_TAB).unwrap_or(0) + 1;
        let kit = renderer_settings_ui::tabs(&self.editor.scene.render);
        tabs.splice(after..after, kit);
        tabs
    }

    /// The rows of the Render item's `tab`.
    pub(crate) fn render_item_rows(&mut self, ui: &mut Ui, tab: &str) {
        let mut s = self.editor.scene.render.clone();
        // The rows below borrow the app, so the link is put back after them.
        let mut link = FrameLink {
            mode: (self.link_modes.get(frame_size_link::KEY).copied()).unwrap_or_default(),
            last: self.shading.frame_link,
        };
        let defaults = RenderRows::new(self);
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
        let kit = operandi_core::kit_render::renderer(&s.renderer);
        let mut pressed = None;
        ui.spacing_mut().item_spacing.y = 2.;
        // RI-11: the Name row, greyed (the Render item isn't renamed).
        // Once when several tabs are on show (PT-10).
        if !self.property_pages.shared_rows_elsewhere {
            ui.gated_ui(
                crate::unavailable::unless(false, "The Render item can't be renamed"),
                |ui| {
                    let own = operandi_core::kit_render::render_item_name(&s.renderer);
                    let mut name = own.clone();
                    crate::form::rows::text_d(
                        ui,
                        "Name",
                        &mut name,
                        &own,
                        "The Render item. It has the name of the kit renderer picked in Settings",
                    );
                },
            );
        }
        ui.scope(|ui| {
            // Renderer kits: with a kit's renderer the Cycles-only rows
            // stay where they are, kept, greyed (UIC-92).
            let cycles_only = crate::unavailable::unless(!s.uses_kit_renderer(), CYCLES_ONLY);
            if tab == SETTINGS_TAB {
                renderer_row(ui, &mut s, &mut note);
                if let Some(renderer) = &kit {
                    let sections = renderer.shown_sections(&s, None);
                    let rows = (renderer, &sections[..]);
                    renderer_settings_ui::rows(self, ui, &mut s, rows, &mut pressed, &mut note);
                }
                let cameras = self.camera_items();
                let unused = samples_unused(&s);
                settings_tab(
                    ui,
                    &mut s,
                    &defaults,
                    &cameras,
                    cycles_only,
                    unused.as_deref(),
                    &mut note,
                );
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
            } else if let Some((renderer, sections)) = renderer_settings_ui::tab_rows(&s, tab) {
                let rows = (&renderer, &sections[..]);
                renderer_settings_ui::rows(self, ui, &mut s, rows, &mut pressed, &mut note);
            } else {
                camera_pick = self.frame_tab(ui, &mut s, &defaults, &mut link, &mut note);
            }
        });
        self.link_modes
            .insert(frame_size_link::KEY.into(), link.mode);
        self.shading.frame_link = link.last;
        if let Some(id) = camera_pick {
            self.run(Command::SetRenderCamera(id));
        }
        self.commit_render_rows(ui, s, changed);
        if let Some(renderer) = kit {
            self.renderer_row_pressed(&renderer, pressed);
        }
    }

    pub(super) fn commit_render_rows(
        &mut self,
        ui: &Ui,
        s: RenderSettings,
        changed: Option<Response>,
    ) {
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
    pub(crate) fn camera_items(&self) -> Vec<(u64, String)> {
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
        defaults: &RenderRows<'_>,
        link: &mut FrameLink,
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
                    // A shot's camera is over the channel: no keys here.
                    let in_shot = (scene.shots.active.as_ref()).is_some_and(|a| a.camera.is_some());
                    crate::form::rows::status(false);
                    if !in_shot {
                        let key = operandi_core::render_camera_channel::key();
                        self.anim_row_keys(&[key], false);
                    }
                    let shot_tip = if in_shot {
                        ". The entered shot sets it: a pick here lasts until you leave the shot"
                    } else {
                        ""
                    };
                    let r = crate::option_row::choice(
                        ui,
                        "render-item-camera",
                        "Render Camera",
                        &mut chosen,
                        &options,
                    );
                    r.response.on_hover_text(format!(
                        "The camera F9 renders through, and the Preview's (Render Camera). \
                         Same as Set as Render Camera in the item list{shot_tip}",
                    ));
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
            frame_size_rows(ui, s, defaults, tip, link, note);
            crate::render::render_item_cycles_ui::transparent_background_row(ui, s, defaults, note);
        });
        picked
    }
}

/// Frame Width and Height with their link button (UIC-56, #1479).
/// `more` ends both tooltips.
fn frame_size_rows(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderRows<'_>,
    more: &str,
    link: &mut FrameLink,
    note: &mut impl FnMut(Response),
) {
    let before = s.frame;
    let sides = [
        ("frameWidth", "Frame Width", "Width"),
        ("frameHeight", "Frame Height", "Height"),
    ];
    for (side, (channel, label, what)) in sides.into_iter().enumerate() {
        defaults.channel(channel);
        note(linked_number_d(
            ui,
            label,
            label,
            &mut s.frame[side],
            defaults.frame[side],
            Unit::Suffix(" px"),
            1..=MAX_FRAME,
            &format!("{what} of the rendered picture in pixels.{more}"),
            (side == 0).then_some(&mut link.mode),
        ));
    }
    if let Some(side) = (0..2).find(|&k| s.frame[k] != before[k]) {
        let mode = linked_edit_mode(ui, link.mode);
        s.frame = frame_size_link::linked(&mut link.last, mode, before, side, s.frame[side]);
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
                "This scene renders with {}, from a kit that isn't installed or is turned off. \
                 Turn the kit on, or pick another renderer",
                s.renderer
            )
        } else {
            "What renders the scene for Render (F9) and Render Range. Kits can add renderers; \
             one that can draw live draws the Preview too"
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

/// Why Maximum Quality is greyed: the picked kit renderer says it has
/// samples of its own (`ignores`). It keeps its value (UIC-92).
pub(crate) fn samples_unused(s: &RenderSettings) -> Option<String> {
    let renderer = operandi_core::kit_render::renderer(&s.renderer)?;
    (renderer.ignores("samples")).then(|| format!("Not used by {}", renderer.label))
}

/// Why `row`, one of Cycles' own, is greyed: the picked kit renderer
/// doesn't say it uses it (`uses`). It keeps its value (UIC-92).
pub(crate) fn cycles_row_unused(s: &RenderSettings, row: &str) -> Option<&'static str> {
    let used = !s.uses_kit_renderer()
        || operandi_core::kit_render::renderer(&s.renderer).is_some_and(|r| r.uses(row));
    (!used).then_some(CYCLES_ONLY)
}

/// The Settings tab (RI-S03, S04, S06..S08, S10, S11). `cycles_only`
/// greys the rows a kit's renderer doesn't read.
fn settings_tab(
    ui: &mut Ui,
    s: &mut RenderSettings,
    defaults: &RenderRows<'_>,
    cameras: &[(u64, String)],
    cycles_only: Option<&str>,
    samples_unused: Option<&str>,
    note: &mut impl FnMut(Response),
) {
    crate::form::rows::section(ui, "Sampling", false, |ui| {
        // Older scenes and scripts may hold more than the panel's range.
        let most = PANEL_MAX_SAMPLES.max(s.samples);
        ui.gated_ui(samples_unused, |ui| {
            defaults.channel("samples");
            note(number_d(
                ui,
                "Maximum Quality",
                &mut s.samples,
                defaults.samples,
                Unit::Count,
                1..=most,
                "Most samples each pixel gets. Low is fast and noisy, high is clean and slow",
            ));
        });
        ui.gated_ui(cycles_only, |ui| {
            let mut percent = s.adaptive_threshold * 100.;
            defaults.channel("noiseThreshold");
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
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    let before = s.pixel_filter;
    let options: Vec<(PixelFilter, &str)> =
        PixelFilter::ALL.iter().map(|&f| (f, f.label())).collect();
    defaults.channel("pixelFilter");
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
    defaults.channel("filterWidth");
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
    defaults: &RenderRows<'_>,
    cameras: &[(u64, String)],
    note: &mut impl FnMut(Response),
) {
    crate::form::rows::section(ui, "Ray Depth", false, |ui| {
        defaults.channel("diffuseDepth");
        note(number_d(
            ui,
            "Diffuse Depth",
            &mut s.diffuse_depth,
            defaults.diffuse_depth,
            Unit::Count,
            0..=MAX_DEPTH,
            "Most times light bounces off matte surfaces. 0 is direct light only",
        ));
        defaults.channel("reflectionDepth");
        note(number_d(
            ui,
            "Reflection Depth",
            &mut s.reflection_depth,
            defaults.reflection_depth,
            Unit::Count,
            0..=MAX_DEPTH,
            "Most mirror and glossy bounces",
        ));
        defaults.channel("refractionDepth");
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
        defaults.channel("maxRadiance");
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
    defaults: &RenderRows<'_>,
    note: &mut impl FnMut(Response),
) {
    crate::form::rows::section(ui, "Preview", false, |ui| {
        let mut percent = s.preview_convergence * 100.;
        defaults.channel("previewConvergence");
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
        defaults.channel("previewTimeLimit");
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
