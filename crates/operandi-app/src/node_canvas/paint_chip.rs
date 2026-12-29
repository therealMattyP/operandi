//! A frame's title chip in the card look (mockup `.frame .ft`, Sylvain
//! 2026-12-21): one pill outside the frame holding its fold mark
//! (`BoxLook::lead`), icon, title and go-in mark (`BoxLook::chip_open`).
//! It sits above the frame's top-left corner, or left of the frame at its
//! top as a column when the page flows down (`BoxLook::chip_left`). The
//! level hit-tests its parts without fonts, so the chip's length comes
//! from an estimate of the title's width, the same for drawing and
//! clicks.
use super::model::CanvasBox;
use super::style::{CardLook, PaintStyle};
use eframe::egui::epaint::TextShape;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{FontId, Painter, Rect, Shape, pos2, vec2};

/// The chip's thickness, padding, gap between parts, and text size.
const CHIP_H: f32 = 18.;
const CHIP_PAD: f32 = 7.;
const CHIP_GAP: f32 = 5.;
const CHIP_TEXT: f32 = 12.;
/// The gap between the chip and the frame's edge.
const CHIP_OUT: f32 = 4.;
/// Room a frame keeps outside its top (or left, flowing down) edge for
/// its chip, in page units: the same as the core's title room
/// (`graph_group_arrange::HEADER_H`), so Arrange leaves it free.
pub(crate) const CHIP_ROOM: f32 = CHIP_H + CHIP_OUT;
/// About how wide one character of the title reads, per point of text
/// size (an average for the UI font).
const CHAR_W: f32 = 0.58;
/// The fold mark's, icon's and go-in mark's room along the chip.
const LEAD_W: f32 = 9.;
const ICON_W: f32 = 14.;
/// Room for the open button: its square (`GO_IN_SHARE` of the chip's
/// height, as on a closed node) and a little air.
const OPEN_W: f32 = 17.;

/// A part of the chip.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ChipPart {
    Lead,
    Icon,
    Title,
    Open,
}

/// The chip's parts in order, with how long each is along the chip at
/// 100%.
fn parts(b: &CanvasBox) -> Vec<(ChipPart, f32)> {
    let mut out = Vec::new();
    if b.look.lead.is_some() {
        out.push((ChipPart::Lead, LEAD_W));
    }
    if b.icon.is_some() {
        out.push((ChipPart::Icon, ICON_W));
    }
    if !b.title.is_empty() {
        let w = b.title.chars().count() as f32 * CHIP_TEXT * CHAR_W;
        out.push((ChipPart::Title, w));
    }
    if b.look.chip_open {
        out.push((ChipPart::Open, OPEN_W));
    }
    out
}

/// Frame `b`'s chip on screen, for the frame drawn at `r`; `None` when it
/// has nothing to show.
pub(crate) fn chip_rect(b: &CanvasBox, r: Rect, zoom: f32) -> Option<Rect> {
    let parts = parts(b);
    if parts.is_empty() {
        return None;
    }
    let len = parts.iter().map(|p| p.1).sum::<f32>()
        + CHIP_GAP * (parts.len() - 1) as f32
        + 2. * CHIP_PAD;
    Some(if b.look.chip_left {
        Rect::from_min_size(
            pos2(r.left() - CHIP_ROOM * zoom, r.top()),
            vec2(CHIP_H, len) * zoom,
        )
    } else {
        Rect::from_min_size(
            pos2(r.left(), r.top() - CHIP_ROOM * zoom),
            vec2(len, CHIP_H) * zoom,
        )
    })
}

/// The chip of an open group's frame named `title` at page rect `r`: its
/// fold mark, title and go-in mark, before the frame's box exists.
pub(crate) fn frame_chip(title: &str, r: Rect, left: bool) -> Rect {
    let b = CanvasBox {
        title: title.to_owned(),
        look: super::model::BoxLook {
            lead: Some('\u{25be}'),
            chip_open: true,
            chip_left: left,
            ..Default::default()
        },
        ..Default::default()
    };
    chip_rect(&b, r, 1.).unwrap_or(r)
}

/// Each part's slot in the chip, on screen.
pub(crate) fn chip_slots(b: &CanvasBox, r: Rect, zoom: f32) -> Vec<(ChipPart, Rect)> {
    let Some(chip) = chip_rect(b, r, zoom) else {
        return Vec::new();
    };
    let mut at = CHIP_PAD * zoom;
    let mut out = Vec::new();
    for (part, len) in parts(b) {
        let len = len * zoom;
        let slot = if b.look.chip_left {
            Rect::from_min_size(chip.min + vec2(0., at), vec2(chip.width(), len))
        } else {
            Rect::from_min_size(chip.min + vec2(at, 0.), vec2(len, chip.height()))
        };
        out.push((part, slot));
        at += len + CHIP_GAP * zoom;
    }
    out
}

/// Where part `part` of frame `b`'s chip sits on screen, a little bigger
/// to be easy to hit.
pub(crate) fn chip_part_rect(b: &CanvasBox, r: Rect, zoom: f32, part: ChipPart) -> Option<Rect> {
    chip_slots(b, r, zoom)
        .into_iter()
        .find(|s| s.0 == part)
        .map(|s| s.1.expand(CHIP_GAP / 2. * zoom))
}

/// Draws frame `b`'s chip: a pill in the card's chip colour, the fold
/// mark in the mark colour, the icon, the title (turned to read upward in
/// a column) and the go-in mark.
pub(super) fn paint_chip(
    painter: &Painter,
    zoom: f32,
    p: &PaintStyle,
    card: &CardLook,
    b: &CanvasBox,
    r: Rect,
) {
    if p.title.at(zoom).is_none() {
        return;
    }
    let Some(chip) = chip_rect(b, r, zoom) else {
        return;
    };
    painter.rect_filled(chip, CHIP_H / 2. * zoom, card.chip);
    let size = CHIP_TEXT * zoom;
    for (part, slot) in chip_slots(b, r, zoom) {
        match part {
            ChipPart::Lead => {
                let mark = b.look.lead.unwrap_or('▾').to_string();
                let font = FontId::proportional(size);
                painter.text(
                    slot.center(),
                    eframe::egui::Align2::CENTER_CENTER,
                    mark,
                    font,
                    card.mark,
                );
            }
            ChipPart::Icon => {
                if let Some(i) = b.icon {
                    let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
                    let side = slot.width().min(slot.height());
                    let at = Rect::from_center_size(slot.center(), vec2(side, side));
                    painter.image(i.texture, at, uv, i.tint);
                }
            }
            ChipPart::Title => paint_title(painter, b, slot, size),
            ChipPart::Open => {
                // The same button, size and colour as on the closed node
                // (Sylvain, 2026-12-21).
                let side = CHIP_ROOM * super::geometry::GO_IN_SHARE * zoom;
                let at = Rect::from_center_size(slot.center(), vec2(side, side));
                super::paint::paint_go_in(painter, at, card.mark);
            }
        }
    }
}

/// The title in its slot, cut with "…" to fit; turned a quarter to the
/// left (reading upward) in a column.
fn paint_title(painter: &Painter, b: &CanvasBox, slot: Rect, size: f32) {
    let vertical = b.look.chip_left;
    let room = if vertical {
        slot.height()
    } else {
        slot.width()
    };
    let mut job =
        LayoutJob::simple_singleline(b.title.clone(), FontId::proportional(size), b.look.text);
    // A little slack: the slot comes from an estimate of the width.
    job.wrap = TextWrapping::truncate_at_width((room + size).max(1.));
    let g = painter.layout_job(job);
    let [w, h] = [g.size().x, g.size().y];
    if vertical {
        let pos = pos2(slot.center().x - h / 2., slot.center().y + w / 2.);
        let text = TextShape::new(pos, g, b.look.text).with_angle(-std::f32::consts::FRAC_PI_2);
        painter.add(Shape::Text(text));
    } else {
        let pos = pos2(slot.center().x - w / 2., slot.center().y - h / 2.);
        painter.galley(pos, g, b.look.text);
    }
}
