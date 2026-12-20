//! The Channels panel's small pictures (spec v1.1, ICONS.md): the header's
//! icon buttons (CHL-130..133), the S column's state marks (CHL-160..163)
//! and the Haul column's mouse marks (CHL-181, 182).
//!
//! The header buttons are icon-studio renders (`channels-*` in
//! `assets/rendered-icons`). The S marks stay painted: they are status
//! lights (UIC-112), drawn in code like the other panels' lights. The Haul
//! column's mouse and drag marks are studio renders too (`haul-*`).
use crate::form::status::ChannelStatus;
use crate::icons::Icon;
use crate::*;

/// The header's buttons, in the reference order (CHL-130).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeaderIcon {
    Lock,
    LoadSelected,
    GroupMembers,
    AnimatedOnly,
    Transform,
    ItemChannels,
    Search,
    /// The view options menu (CHL-200).
    Gear,
}

impl HeaderIcon {
    /// The rendered picture; `lit` is the open search row's orange funnel
    /// (CHL-190).
    fn art(self, lit: bool) -> Icon {
        match self {
            Self::Lock => Icon::ChannelsLock,
            Self::LoadSelected => Icon::ChannelsLoadSelected,
            Self::GroupMembers => Icon::ChannelsGroupMembers,
            Self::AnimatedOnly => Icon::ChannelsAnimatedOnly,
            Self::Transform => Icon::ChannelsTransform,
            Self::ItemChannels => Icon::ChannelsItem,
            Self::Search if lit => Icon::ChannelsSearchOn,
            Self::Search => Icon::ChannelsSearch,
            Self::Gear => Icon::ChannelsOptions,
        }
    }

    /// CHL-133: the five load toggles carry a small grey corner square.
    fn corner_square(self) -> bool {
        matches!(
            self,
            Self::Lock
                | Self::GroupMembers
                | Self::AnimatedOnly
                | Self::Transform
                | Self::ItemChannels
        )
    }
}

/// An icon button's side, points (CHL-130: about 18).
pub(crate) const BUTTON: f32 = 18.;
/// Margin round the rendered picture inside its button, points: a 16 pt
/// picture in the 18 pt button (ICONS.md: icons about 16-18 pt).
const ART_INSET: f32 = 1.;
/// The CHL-133 corner square's side, points.
const CORNER_SQUARE: f32 = 3.;
/// The Haul mark's mouse, points tall as seen (its visible outline, not
/// the picture's square): nearly a full row, so the lit button reads
/// (Jason 2026-12-12/13: the earlier sizes were hard to make out). A
/// shorter cell shrinks it to fit.
const HAUL_MOUSE: f32 = 18.;
/// The Haul mark's drag arrow, points across as seen.
const HAUL_DRAG: f32 = 16.;
/// Gap between the mouse and the arrow, points.
const HAUL_GAP: f32 = 2.;
/// How much of its square each studio render fills, measured on the
/// 128 px renders' visible outlines: the mouse is 54 x 74 px, the arrow
/// 72 x 30 px, both centred. The pictures are drawn larger than their
/// cell by these shares so the visible part has the size asked for (the
/// rest is transparent).
const MOUSE_SEEN_HEIGHT: f32 = 74. / 128.;
const MOUSE_SEEN_WIDTH: f32 = 54. / 128.;
const DRAG_SEEN_WIDTH: f32 = 72. / 128.;
/// Space before the Haul mark's mouse, points.
const HAUL_MARGIN: f32 = 1.;
/// The on frame's width, points (CHL-132).
const ON_FRAME: f32 = 2.;
/// The S column's marks, points across (CHL-160: about 10).
const MARK: f32 = 10.;

/// An icon-only header button. `on` draws the orange frame of a toggle
/// that is on (CHL-132); `None` is a one-shot button. `why` greys it with
/// its reason (UIC-24).
pub(crate) fn icon_button(
    ui: &mut Ui,
    icon: HeaderIcon,
    on: Option<bool>,
    why: Option<&str>,
) -> Response {
    let sense = if why.is_none() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(BUTTON), sense);
    let enabled = why.is_none() && ui.is_enabled();
    if response.hovered() && enabled {
        ui.painter().rect_filled(rect, 2., theme::hover());
    }
    // CHL-190: the open search row fills the funnel instead of framing it.
    let lit = icon == HeaderIcon::Search && on == Some(true);
    let art = rect.shrink(ART_INSET);
    if enabled {
        crate::icons::paint(ui, art, icon.art(lit));
    } else {
        crate::icons::paint_faded(ui, art, icon.art(lit));
    }
    if icon.corner_square() {
        paint_corner_square(ui.painter(), art);
    }
    if on == Some(true) && !lit {
        ui.painter().rect_stroke(
            rect.shrink(ON_FRAME / 2.),
            2.,
            Stroke::new(ON_FRAME, theme::orange()),
            StrokeKind::Inside,
        );
    }
    match why {
        Some(why) => response.on_hover_text(why),
        None => response,
    }
}

/// CHL-133: the small grey square in a load toggle's lower-right corner.
fn paint_corner_square(p: &Painter, art: Rect) {
    let sq = Rect::from_min_size(
        art.right_bottom() - Vec2::splat(CORNER_SQUARE),
        Vec2::splat(CORNER_SQUARE),
    );
    p.rect_filled(sq, 0., theme::weak_text());
}

/// A cog with a hole (CHL-161), radius `r`.
pub(crate) fn paint_gear(p: &Painter, c: Pos2, r: f32, color: Color32) {
    const TEETH: usize = 6;
    for i in 0..TEETH {
        let a = i as f32 / TEETH as f32 * std::f32::consts::TAU;
        let dir = vec2(a.cos(), a.sin());
        p.line_segment(
            [c + dir * r * 0.55, c + dir * r],
            Stroke::new(r * 0.45, color),
        );
    }
    p.circle_stroke(c, r * 0.55, Stroke::new(r * 0.35, color));
}

/// Colours of the S marks (CHL-160).
mod mark {
    use super::Color32;
    pub(super) const CONSTANT: Color32 = Color32::from_rgb(150, 150, 150);
    pub(super) const ANIMATED: Color32 = Color32::from_rgb(140, 220, 120);
    pub(super) const KEY: Color32 = Color32::from_rgb(225, 60, 50);
    pub(super) const MIXED: Color32 = Color32::from_rgb(130, 190, 240);
    pub(super) const DRIVEN: Color32 = Color32::from_rgb(170, 160, 235);
    pub(super) const UNDEFINED: Color32 = Color32::from_rgb(240, 230, 150);
    pub(super) const RING: Color32 = Color32::from_rgb(200, 200, 200);
}

/// What the S column draws for a row (CHL-160..163).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StateMark {
    /// At its default: nothing (CHL-165).
    Nothing,
    /// A filled dot (constant, animated, key, mixed, undefined).
    Dot(ChannelStatus),
    /// A computed value (matrix rows, CHL-161): a lavender gear.
    Computed,
    /// Driven by a link: the gear with an arrow running into it (CHL-162).
    Driven,
    /// Drives a link: a ring with an arrow coming out (CHL-163).
    Driver,
}

impl StateMark {
    pub(crate) fn of(status: Option<ChannelStatus>) -> Self {
        match status.unwrap_or_default() {
            ChannelStatus::None => Self::Nothing,
            ChannelStatus::Driven => Self::Driven,
            ChannelStatus::Driver => Self::Driver,
            s => Self::Dot(s),
        }
    }

    /// The tooltip words (CHL-164).
    pub(crate) fn words(self) -> &'static str {
        match self {
            Self::Nothing => "Default value",
            Self::Dot(ChannelStatus::Key) => "Key at the current time",
            Self::Dot(ChannelStatus::Animated) => "Animated: no key at the current time",
            Self::Dot(ChannelStatus::Edited) => "Edited, not keyed yet",
            Self::Dot(ChannelStatus::Mixed) => "Mixed: the listed items differ",
            Self::Dot(ChannelStatus::Undefined) => "Undefined",
            Self::Dot(_) => "Constant value",
            Self::Computed => "Computed by Operandi",
            Self::Driven => "Driven by a channel link",
            Self::Driver => "Drives a channel link",
        }
    }
}

/// Draws `mark` centred at `c`; `enabled` greys it with its row.
pub(crate) fn paint_mark(p: &Painter, c: Pos2, mark: StateMark, enabled: bool) {
    let r = MARK / 2.;
    let grey = |col: Color32| {
        if enabled { col } else { theme::disabled_text() }
    };
    match mark {
        StateMark::Nothing => {}
        StateMark::Dot(status) => {
            let col = match status {
                ChannelStatus::Key => mark::KEY,
                ChannelStatus::Animated => mark::ANIMATED,
                ChannelStatus::Mixed => mark::MIXED,
                ChannelStatus::Undefined => mark::UNDEFINED,
                _ => mark::CONSTANT,
            };
            p.circle_filled(c, r - 1., grey(col));
            if status == ChannelStatus::Edited {
                // TK-41 (Operandi's own): an edit not keyed yet keeps its
                // red rim so it reads as about to be lost.
                p.circle_stroke(c, r - 1., Stroke::new(1.2_f32, grey(mark::KEY)));
            }
        }
        StateMark::Computed => paint_gear(p, c, r, grey(mark::DRIVEN)),
        StateMark::Driven => {
            paint_gear(p, c + vec2(1.5, 0.), r - 0.5, grey(mark::DRIVEN));
            paint_link_arrow(p, c + vec2(-2.5, 0.), grey(Color32::WHITE));
        }
        StateMark::Driver => {
            p.circle_stroke(
                c + vec2(-1.5, 0.),
                r - 1.5,
                Stroke::new(1.2_f32, grey(mark::RING)),
            );
            paint_link_arrow(p, c + vec2(2.5, 0.), grey(Color32::WHITE));
        }
    }
}

/// The white, dark-outlined right-pointing arrow (CHL-162, 163).
fn paint_link_arrow(p: &Painter, c: Pos2, fill: Color32) {
    let pts = vec![
        c + vec2(-3.5, -1.2),
        c + vec2(0., -1.2),
        c + vec2(0., -3.),
        c + vec2(3.5, 0.),
        c + vec2(0., 3.),
        c + vec2(0., 1.2),
        c + vec2(-3.5, 1.2),
    ];
    p.add(egui::Shape::closed_line(
        pts.clone(),
        Stroke::new(1.6_f32, Color32::from_gray(30)),
    ));
    // Two convex halves fill the arrow (shaft and head).
    p.add(egui::Shape::convex_polygon(
        pts[0..2].iter().chain(&pts[5..7]).copied().collect(),
        fill,
        Stroke::NONE,
    ));
    p.add(egui::Shape::convex_polygon(
        pts[2..5].to_vec(),
        fill,
        Stroke::NONE,
    ));
}

/// Where the Haul mark's two pictures go in cell `r`: squares drawn larger
/// than the visible art (see [`MOUSE_SEEN_HEIGHT`]) so the mouse is
/// [`HAUL_MOUSE`] tall as seen and the arrow [`HAUL_DRAG`] wide.
pub(crate) fn haul_rects(r: Rect) -> (Rect, Rect) {
    let mouse_tall = HAUL_MOUSE.min(r.height());
    let mouse_wide = mouse_tall * MOUSE_SEEN_WIDTH / MOUSE_SEEN_HEIGHT;
    let mouse_centre = pos2(r.left() + HAUL_MARGIN + mouse_wide / 2., r.center().y);
    let mouse = Rect::from_center_size(mouse_centre, Vec2::splat(mouse_tall / MOUSE_SEEN_HEIGHT));
    let drag_wide = HAUL_DRAG * mouse_tall / HAUL_MOUSE;
    let drag_centre = pos2(
        mouse_centre.x + mouse_wide / 2. + HAUL_GAP + drag_wide / 2.,
        r.center().y,
    );
    let drag = Rect::from_center_size(drag_centre, Vec2::splat(drag_wide / DRAG_SEEN_WIDTH));
    (mouse, drag)
}

/// The Haul column's mark (CHL-181..184), studio renders: a mouse with
/// `button` lit (0 left, 1 middle, 2 right; `None` = no button lit, the
/// "unassigned" look) and the drag direction beside it (`None` = any way).
/// `faint` draws the hover hint on an unassigned cell.
pub(crate) fn paint_haul(
    ui: &Ui,
    r: Rect,
    button: Option<usize>,
    vertical: Option<bool>,
    faint: bool,
) {
    let mouse = match button {
        Some(0) => Icon::HaulMouseLeft,
        Some(1) => Icon::HaulMouseMiddle,
        Some(_) => Icon::HaulMouseRight,
        None => Icon::HaulMouse,
    };
    let drag = match vertical {
        Some(false) => Icon::HaulDragSideways,
        Some(true) => Icon::HaulDragUpDown,
        None => Icon::HaulDragAny,
    };
    let (mouse_rect, drag_rect) = haul_rects(r);
    for (rect, icon) in [(mouse_rect, mouse), (drag_rect, drag)] {
        if faint {
            crate::icons::paint_faded(ui, rect, icon);
        } else {
            crate::icons::paint(ui, rect, icon);
        }
    }
}
