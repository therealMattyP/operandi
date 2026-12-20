//! The Image Preview window (spec image-preview-2026-12-20, IP-01..09): a
//! texture shown on its own, larger, in an OS window of its own. It is
//! not the Render window: it never adds a render-history slot and never
//! opens or changes the Image Viewer (IP-02).
//!
//! Opened by double-clicking an image in the Images list, an image layer
//! row in the Shader Tree, or the Image field or its preview in
//! Properties (IP-01). Double-clicking the image already showing closes it;
//! another image swaps into the same window (IP-03).
//!
//! The picture: as stored in the file, no display transform (IP-07),
//! decoded off the UI thread, fitted and centred when it opens (IP-05).
//! Wheel zooms about the pointer, middle-drag or Alt-drag pans,
//! Shift+Alt-drag zooms, and the Pan, Zoom and Fit buttons sit in the
//! upper-right corner (IP-04).
use crate::Operandi;
use crate::image_viewer_ui::{fit_zoom, picture_rect, zoom_about};
use crate::theme::{self, ColorId};
use crate::viewport_buttons::{Glyph, paint_glyph};
use eframe::egui::{
    self, Color32, PointerButton, Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
    vec2,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Zoom limits, as screen pixels per picture pixel (as the Image Viewer).
const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 0.01..=32.0;
/// Wheel travel (points) for a factor of e in zoom.
const WHEEL_RATE: f32 = 0.0025;
/// Drag travel (points) for a factor of e in zoom (Shift+Alt or the Zoom
/// button).
const DRAG_ZOOM_RATE: f32 = 0.01;
/// The window's opening size, before the user resizes it (points).
const OPENING_SIZE: [f32; 2] = [640., 520.];
const MIN_SIZE: [f32; 2] = [240., 200.];
/// The corner buttons' size and gap from the edges (points).
const CORNER_BUTTON: f32 = 18.;
/// The Fit button is a word, not an icon (no studio icon for it), so it
/// is wider than the glyph buttons.
const FIT_BUTTON_WIDTH: f32 = 30.;
const CORNER_MARGIN: f32 = 6.;
const CORNER_GAP: f32 = 3.;

/// A decoded picture: its file size and the pixels as stored (8-bit
/// RGBA), shrunk to fit a texture if the GPU can't take it whole.
pub(crate) struct Picture {
    pub width: u32,
    pub height: u32,
    image: egui::ColorImage,
}

/// What the window holds.
#[derive(Default)]
pub(crate) enum Shown {
    #[default]
    Nothing,
    Loading(Receiver<Result<Picture, String>>),
    Ready(Picture),
    /// IP-08: why the file couldn't be shown.
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    Pan,
    Zoom { anchor: Pos2, zoom: f32, pan: Vec2 },
}

/// The corner buttons (IP-04).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Corner {
    Pan,
    Zoom,
    Fit,
}

#[derive(Default)]
pub(crate) struct ImagePreview {
    pub open: bool,
    /// The file showing.
    pub path: Option<PathBuf>,
    /// The scene image it came from, so a Replace shows the new file
    /// (IP-09).
    pub clip: Option<u64>,
    pub shown: Shown,
    texture: Option<TextureHandle>,
    /// `None`: fitted to the window (IP-05).
    zoom: Option<f32>,
    pan: Vec2,
    drag: Option<Drag>,
    /// Remembered between openings in a session (IP-06).
    size: Option<[f32; 2]>,
    position: Option<[f32; 2]>,
    focus: bool,
    /// The largest texture side the GPU takes (read each frame).
    max_side: Option<usize>,
}

impl ImagePreview {
    /// The name in the window's title (IP-05).
    pub fn title(&self, scene_name: Option<&str>) -> String {
        let name = scene_name.map(str::to_owned).or_else(|| {
            self.path
                .as_deref()
                .and_then(Path::file_name)
                .map(|n| n.to_string_lossy().into_owned())
        });
        match name {
            Some(n) => format!("Image Preview — {n}"),
            None => "Image Preview".into(),
        }
    }

    /// Read `path` again in the background (IP-09), fitted anew.
    fn load(&mut self, path: &Path) {
        let (send, receive) = channel();
        let path = path.to_path_buf();
        let max_side = self.max_side;
        std::thread::spawn(move || {
            let _ = send.send(decode(&path, max_side));
        });
        self.shown = Shown::Loading(receive);
        self.texture = None;
        self.zoom = None;
        self.pan = Vec2::ZERO;
        self.drag = None;
    }

    /// Take a finished decode. `true` once something changed.
    pub fn poll(&mut self) -> bool {
        let Shown::Loading(receive) = &self.shown else {
            return false;
        };
        self.shown = match receive.try_recv() {
            Ok(Ok(picture)) => Shown::Ready(picture),
            Ok(Err(e)) => Shown::Failed(e),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Shown::Failed("the reader stopped".into()),
        };
        self.texture = None;
        true
    }

    /// A Reload of `paths` (`clip.reload`) shows the new pixels (IP-09).
    pub fn reloaded(&mut self, paths: &[String]) {
        if let Some(path) = self.path.clone()
            && self.open
            && paths.iter().any(|p| Path::new(p) == path)
        {
            self.load(&path);
        }
    }
}

/// Read the picture as stored (IP-07); one bigger than the GPU takes is
/// shrunk to fit, keeping its shape. Errors read "Can't read <file>:
/// <reason>" (IP-08).
fn decode(path: &Path, max_side: Option<usize>) -> Result<Picture, String> {
    let name = path.display();
    let image = crate::image_decode::open(path).map_err(|e| format!("Can't read {name}: {e}"))?;
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return Err(format!("Can't read {name}: the picture is empty"));
    }
    let side = max_side.unwrap_or(usize::MAX) as u32;
    let image = if width > side || height > side {
        image.resize(side, side, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(Picture {
        width,
        height,
        image: egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
    })
}

impl Operandi {
    /// IP-01/IP-03: show the picture at `path` (scene image `clip`, if it
    /// is one) in the Image Preview; the one already showing closes it.
    pub(crate) fn show_image_preview(&mut self, path: &Path, clip: Option<u64>) {
        let p = &mut self.image_preview;
        if p.open && p.path.as_deref() == Some(path) {
            self.close_image_preview();
            return;
        }
        p.open = true;
        p.focus = true;
        p.clip = clip;
        p.path = Some(path.to_path_buf());
        p.load(path);
    }

    pub(crate) fn close_image_preview(&mut self) {
        let p = &mut self.image_preview;
        p.open = false;
        p.shown = Shown::Nothing;
        p.texture = None;
        p.drag = None;
    }

    /// The scene image's current file, when the preview shows one.
    fn preview_clip_path(&self) -> Option<PathBuf> {
        let clip = self.image_preview.clip?;
        let image = self.editor.scene.images.iter().find(|i| i.id == clip)?;
        (!image.path.is_empty()).then(|| PathBuf::from(&image.path))
    }

    /// IP-09: a Replace changed the scene image's file; show the new one.
    fn follow_replaced_clip(&mut self) {
        if let Some(now) = self.preview_clip_path()
            && self.image_preview.path.as_deref() != Some(now.as_path())
        {
            self.image_preview.path = Some(now.clone());
            self.image_preview.load(&now);
        }
    }

    /// The Image Preview's own OS window (IP-06).
    pub(crate) fn image_preview_window(&mut self, ctx: &egui::Context) {
        if !self.image_preview.open {
            return;
        }
        self.image_preview.max_side = Some(ctx.input(|i| i.max_texture_side));
        self.follow_replaced_clip();
        if self.image_preview.poll() {
            ctx.request_repaint();
        }
        if matches!(self.image_preview.shown, Shown::Loading(_)) {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
        let scene_name = self.image_preview.clip.and_then(|clip| {
            self.editor
                .scene
                .images
                .iter()
                .find(|i| i.id == clip)
                .map(|i| i.name.clone())
        });
        let p = &self.image_preview;
        let spec = crate::floating::OsWindow {
            id: egui::ViewportId::from_hash_of("operandi-image-preview"),
            title: p.title(scene_name.as_deref()),
            size: p.size.unwrap_or(OPENING_SIZE),
            position: p.position,
            min_size: MIN_SIZE,
        };
        let shown = self.os_window(ctx, spec, |app, ctx| {
            if std::mem::take(&mut app.image_preview.focus) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(theme::color(ColorId::ImageViewerBackground)))
                .show(ctx, |ui| app.image_preview.picture_ui(ui));
        });
        let p = &mut self.image_preview;
        if shown.size.is_some() {
            p.size = shown.size;
        }
        if shown.position.is_some() {
            p.position = shown.position;
        }
        if !shown.open {
            self.close_image_preview();
        }
    }
}

impl ImagePreview {
    /// The picture, its navigation and the corner buttons.
    fn picture_ui(&mut self, ui: &mut egui::Ui) {
        let area = ui.max_rect();
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        let (w, h) = match &self.shown {
            Shown::Ready(p) => (p.width, p.height),
            Shown::Failed(e) => return centred_note(ui, area, e),
            Shown::Loading(_) => return centred_note(ui, area, "Reading the picture…"),
            Shown::Nothing => return,
        };
        let ppp = ui.ctx().pixels_per_point();
        let size = [w, h];
        let mut zoom = self.zoom.unwrap_or_else(|| fit_zoom(area, size, ppp));
        if self.zoom.is_none() {
            self.pan = Vec2::ZERO;
        }
        if let Some(at) = response.hover_pos() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            let factor = (scroll * WHEEL_RATE).exp() * ui.input(|i| i.zoom_delta());
            if (factor - 1.).abs() > 1e-4 {
                zoom = self.zoom_to(area, at, zoom, zoom * factor);
            }
        }
        zoom = self.navigate(ui, area, &response, zoom);
        let corner = self.corner_buttons(ui, area, zoom);
        if let Some(z) = corner {
            zoom = z;
        }
        let shown = picture_rect(area, size, zoom, ppp, self.pan);
        let options = if zoom > 1.01 {
            TextureOptions::NEAREST
        } else {
            TextureOptions::LINEAR
        };
        if let (None, Shown::Ready(p)) = (&self.texture, &self.shown) {
            self.texture = Some(ui.ctx().load_texture(
                "operandi-image-preview",
                p.image.clone(),
                options,
            ));
        }
        if let Some(t) = &self.texture {
            let painter = ui.painter_at(area);
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.));
            painter.image(t.id(), shown, uv, Color32::WHITE);
        }
    }

    /// Zoom from `from` to `to` about `at`, kept in range; the new zoom.
    fn zoom_to(&mut self, area: Rect, at: Pos2, from: f32, to: f32) -> f32 {
        let to = to.clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
        self.pan = zoom_about(area, self.pan, at, from, to);
        self.zoom = Some(to);
        to
    }

    /// IP-04 drags on the picture: middle-drag and Alt-drag pan,
    /// Shift+Alt-drag zooms. Returns the zoom after it.
    fn navigate(&mut self, ui: &egui::Ui, area: Rect, response: &egui::Response, zoom: f32) -> f32 {
        if response.drag_started() {
            let mods = ui.input(|i| i.modifiers);
            let primary = response.dragged_by(PointerButton::Primary);
            self.drag = if response.dragged_by(PointerButton::Middle) || (primary && mods.alt) {
                if primary && mods.alt && mods.shift {
                    response.interact_pointer_pos().map(|anchor| Drag::Zoom {
                        anchor,
                        zoom,
                        pan: self.pan,
                    })
                } else {
                    Some(Drag::Pan)
                }
            } else {
                None
            };
        }
        let now = self.apply_drag(area, zoom, response);
        if response.drag_stopped() {
            self.drag = None;
        }
        now
    }

    /// Move the picture for the drag in progress; the zoom after it.
    fn apply_drag(&mut self, area: Rect, zoom: f32, response: &egui::Response) -> f32 {
        if !response.dragged() {
            return zoom;
        }
        match self.drag {
            Some(Drag::Pan) => {
                self.pan += response.drag_delta();
                // Panned, it no longer follows the window's size.
                self.zoom = Some(zoom);
                zoom
            }
            Some(Drag::Zoom {
                anchor,
                zoom: z0,
                pan: p0,
            }) => match response.interact_pointer_pos() {
                Some(now) => {
                    self.pan = p0;
                    let to = z0 * ((now.x - anchor.x) * DRAG_ZOOM_RATE).exp();
                    self.zoom_to(area, anchor, z0, to)
                }
                None => zoom,
            },
            None => zoom,
        }
    }

    /// Pan, Zoom and Fit in the upper-right corner (IP-04), in the 3D
    /// view's corner-button look. Returns the zoom when they changed it.
    fn corner_buttons(&mut self, ui: &mut egui::Ui, area: Rect, zoom: f32) -> Option<f32> {
        let mut changed = None;
        let mut right = area.right() - CORNER_MARGIN;
        for corner in [Corner::Fit, Corner::Zoom, Corner::Pan] {
            let width = if corner == Corner::Fit {
                FIT_BUTTON_WIDTH
            } else {
                CORNER_BUTTON
            };
            let rect = Rect::from_min_size(
                Pos2::new(right - width, area.top() + CORNER_MARGIN),
                vec2(width, CORNER_BUTTON),
            );
            right -= width + CORNER_GAP;
            let sense = if corner == Corner::Fit {
                Sense::click()
            } else {
                Sense::drag()
            };
            let response = ui.interact(rect, ui.id().with(("image-preview-corner", corner)), sense);
            paint_corner(ui, rect, corner, &response);
            let delta = response.drag_delta();
            match corner {
                Corner::Fit if response.clicked() => {
                    self.zoom = None;
                    self.pan = Vec2::ZERO;
                    changed = Some(fit_zoom(
                        area,
                        self.picture_size(),
                        ui.ctx().pixels_per_point(),
                    ));
                }
                Corner::Pan if response.dragged() => {
                    self.pan += delta;
                    self.zoom = Some(changed.unwrap_or(zoom));
                }
                Corner::Zoom if response.dragged() => {
                    let from = changed.unwrap_or(zoom);
                    let to = from * ((delta.x - delta.y) * DRAG_ZOOM_RATE).exp();
                    changed = Some(self.zoom_to(area, area.center() + self.pan, from, to));
                }
                _ => {}
            }
            response.on_hover_text(match corner {
                Corner::Pan => "Pan the picture (drag)",
                Corner::Zoom => "Zoom the picture (drag)",
                Corner::Fit => "Fit the picture to the window",
            });
        }
        changed
    }

    fn picture_size(&self) -> [u32; 2] {
        match &self.shown {
            Shown::Ready(p) => [p.width, p.height],
            _ => [1, 1],
        }
    }
}

/// A short line in the middle of the window (loading, IP-08 errors).
fn centred_note(ui: &egui::Ui, area: Rect, text: &str) {
    ui.painter().text(
        area.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(14.),
        ui.visuals().weak_text_color(),
    );
}

/// One corner button: the 3D view header's backing and colours. Pan and
/// Zoom draw the 3D view's own corner glyphs; Fit is a word.
fn paint_corner(ui: &egui::Ui, rect: Rect, corner: Corner, response: &egui::Response) {
    let painter = ui.painter();
    let fill = if response.is_pointer_button_down_on() {
        theme::pressed()
    } else if response.hovered() {
        theme::hover()
    } else {
        theme::viewport::header_button()
    };
    let edge = Stroke::new(1_f32, theme::viewport::header_border());
    painter.rect(rect, 3., fill, edge, egui::StrokeKind::Inside);
    let color = if response.dragged() {
        theme::viewport::header_on()
    } else if response.hovered() {
        theme::text()
    } else {
        theme::viewport::header_text()
    };
    let c = rect.center();
    match corner {
        Corner::Pan => paint_glyph(painter, c, Glyph::Pan, color),
        Corner::Zoom => paint_glyph(painter, c, Glyph::Zoom, color),
        Corner::Fit => {
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                "Fit",
                egui::FontId::proportional(11.),
                color,
            );
        }
    }
}

#[cfg(test)]
#[path = "image_preview_tests.rs"]
mod tests;
