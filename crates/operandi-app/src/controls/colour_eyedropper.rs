//! The Colour Picker's eyedropper (backup picker redesign, approved
//! mockup 2026-12-16): take a colour from anywhere in Operandi's window.
//!
//! Arming it asks for a picture of the window (`ViewportCommand::Screenshot`,
//! the same capture the bug report uses). When the picture arrives, a
//! see-through layer covers the window: it shows a crosshair and a loupe
//! swatch of the colour under the pointer. A click takes that colour; Esc
//! or a right-click cancels. It works inside Operandi's window only (no
//! screen-wide capture, which would need OS permissions).
use eframe::egui::{
    self, Color32, ColorImage, Context, Event, Id, Pos2, Sense, Stroke, ViewportCommand, vec2,
};
use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long to wait for the window picture before giving up.
const SHOT_WAIT: Duration = Duration::from_secs(2);
/// The loupe swatch's size (points) and its offset from the pointer.
const LOUPE: f32 = 36.;
const LOUPE_OFFSET: f32 = 18.;

/// Tags our screenshot so other screenshot users (bug report, MCP,
/// playblast) leave it alone.
struct EyedropShot;

enum Stage {
    Waiting(Instant),
    Picking(Arc<ColorImage>),
}

thread_local! {
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
}

/// Arm the eyedropper: ask for a picture of the window.
pub(crate) fn start(ctx: &Context) {
    STAGE.with(|s| *s.borrow_mut() = Some(Stage::Waiting(Instant::now())));
    ctx.send_viewport_cmd_to(
        egui::ViewportId::ROOT,
        ViewportCommand::Screenshot(egui::UserData::new(EyedropShot)),
    );
    ctx.request_repaint();
}

/// Whether the eyedropper is armed (the picker stays open meanwhile).
pub(crate) fn active() -> bool {
    STAGE.with(|s| s.borrow().is_some())
}

pub(crate) fn cancel() {
    STAGE.with(|s| *s.borrow_mut() = None);
}

/// One frame: take the picture when it arrives, draw the picking layer,
/// and return the screen colour clicked (sRGB, as shown).
pub(crate) fn frame(ctx: &Context) -> Option<Color32> {
    let image = match STAGE.with(|s| s.borrow_mut().take()) {
        None => return None,
        Some(Stage::Picking(image)) => image,
        Some(Stage::Waiting(since)) => {
            match arrived(ctx) {
                Some(image) => STAGE.with(|s| *s.borrow_mut() = Some(Stage::Picking(image))),
                None if since.elapsed() < SHOT_WAIT => {
                    STAGE.with(|s| *s.borrow_mut() = Some(Stage::Waiting(since)));
                    ctx.request_repaint();
                }
                None => {}
            }
            return None;
        }
    };
    let picked = picking_layer(ctx, &image);
    if picked != Pick::Done {
        STAGE.with(|s| *s.borrow_mut() = Some(Stage::Picking(image)));
    }
    match picked {
        Pick::Took(colour) => {
            cancel();
            Some(colour)
        }
        _ => None,
    }
}

fn arrived(ctx: &Context) -> Option<Arc<ColorImage>> {
    ctx.input(|i| {
        i.raw.events.iter().find_map(|e| match e {
            Event::Screenshot {
                user_data, image, ..
            } if user_data
                .data
                .as_ref()
                .is_some_and(|d| d.downcast_ref::<EyedropShot>().is_some()) =>
            {
                Some(image.clone())
            }
            _ => None,
        })
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Still,
    Took(Color32),
    Done,
}

/// The see-through layer over the whole window.
fn picking_layer(ctx: &Context, image: &ColorImage) -> Pick {
    let screen = ctx.content_rect();
    let ppp = ctx.pixels_per_point();
    let mut pick = Pick::Still;
    egui::Area::new(Id::new("colour-eyedropper"))
        .order(egui::Order::Tooltip)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let response = ui.allocate_rect(screen, Sense::click());
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            let under = response
                .hover_pos()
                .and_then(|p| pixel_at(image, p, ppp).map(|c| (p, c)));
            if let Some((p, colour)) = under {
                loupe(ui, p, colour);
                if response.clicked() {
                    pick = Pick::Took(colour);
                }
            }
            let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if response.secondary_clicked() || escape {
                pick = Pick::Done;
            }
        });
    ctx.request_repaint();
    pick
}

fn loupe(ui: &egui::Ui, p: Pos2, colour: Color32) {
    let rect = egui::Rect::from_min_size(p + vec2(LOUPE_OFFSET, LOUPE_OFFSET), vec2(LOUPE, LOUPE));
    let painter = ui.painter();
    painter.rect_filled(rect, 3., colour);
    painter.rect_stroke(
        rect,
        3.,
        Stroke::new(2_f32, Color32::WHITE),
        egui::StrokeKind::Outside,
    );
    painter.rect_stroke(
        rect.expand(2.),
        3.,
        Stroke::new(1_f32, Color32::BLACK),
        egui::StrokeKind::Outside,
    );
}

/// The window picture's pixel under `pos` (points), if inside it.
pub(crate) fn pixel_at(image: &ColorImage, pos: Pos2, pixels_per_point: f32) -> Option<Color32> {
    let [w, h] = image.size;
    let x = (pos.x * pixels_per_point).floor();
    let y = (pos.y * pixels_per_point).floor();
    if x < 0. || y < 0. {
        return None;
    }
    let (x, y) = (x as usize, y as usize);
    (x < w && y < h).then(|| image.pixels[y * w + x])
}

/// A screen colour as a field's value: shown sRGB for display-encoded
/// fields (theme colours), linear otherwise.
pub(crate) fn screen_to_value(colour: Color32, encoded: bool) -> [f64; 3] {
    let srgb = [colour.r(), colour.g(), colour.b()].map(|c| f64::from(c) / 255.);
    if encoded {
        srgb
    } else {
        srgb.map(operandi_core::colour_math::srgb_to_linear)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn pixel_at_reads_physical_pixels() {
        let mut image = ColorImage::filled([4, 2], Color32::BLACK);
        image.pixels[4 + 3] = Color32::RED;
        // At 2 pixels per point, point (1.6, 0.6) is pixel (3, 1).
        assert_eq!(pixel_at(&image, pos2(1.6, 0.6), 2.), Some(Color32::RED));
        assert_eq!(pixel_at(&image, pos2(0.2, 0.2), 2.), Some(Color32::BLACK));
        assert_eq!(pixel_at(&image, pos2(2.5, 0.2), 2.), None);
        assert_eq!(pixel_at(&image, pos2(-0.1, 0.2), 2.), None);
    }

    #[test]
    fn screen_colour_becomes_linear_unless_encoded() {
        let grey = Color32::from_rgb(188, 188, 188);
        let encoded = screen_to_value(grey, true);
        assert!((encoded[0] - 188. / 255.).abs() < 1e-9);
        let linear = screen_to_value(grey, false);
        assert!((linear[0] - 0.5).abs() < 0.01, "{linear:?}");
    }

    #[test]
    fn without_a_picture_it_gives_up() {
        let ctx = Context::default();
        start(&ctx);
        assert!(active());
        let _ = ctx.run(Default::default(), |ctx| assert!(frame(ctx).is_none()));
        assert!(active(), "still waiting for the picture");
        cancel();
        assert!(!active());
    }
}
