//! Where the macOS Colors panel opens: next to the panel holding the colour
//! field that called it (Jason 2026-12-25). Left to itself, macOS puts it in
//! the bottom-left corner of the screen.
use eframe::egui::{Context, Pos2, Rect, Ui, Vec2, pos2};

/// Space left between the Colors panel and the panel that called it.
const GAP: f32 = 8.;
/// An area wider than this isn't a side panel (a popover's clip is the whole
/// window), so the Colors panel goes beside the field itself.
const WIDEST_PANEL: f32 = 600.;

/// What a colour field tells the system panel about where it is, in screen
/// points from the main screen's top-left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Caller {
    field: Rect,
    /// The visible part of the panel the field is in.
    panel: Rect,
}

impl Caller {
    /// The field drawn at `field` in `ui`. `None` when the window's place on
    /// screen isn't known.
    pub(crate) fn new(ui: &Ui, field: Rect) -> Option<Self> {
        let ctx = ui.ctx();
        Some(Self {
            field: on_screen(ctx, field)?,
            panel: on_screen(ctx, ui.clip_rect())?,
        })
    }

    /// Whether both fields are in the same panel (same place on screen), so a
    /// Colors panel already open for one can stay put for the other.
    pub(crate) fn same_panel(&self, other: &Self) -> bool {
        self.panel == other.panel
    }

    /// The top-left for a Colors panel of `size`: level with the field and
    /// beside its panel (right, else left), else under or over the field;
    /// always inside the screen the field is on.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn place(&self, size: Vec2, screens: &[Rect]) -> Pos2 {
        let field = self.field;
        let beside = if self.panel.width() <= WIDEST_PANEL {
            self.panel.union(field)
        } else {
            field
        };
        let Some(screen) = screens.iter().copied().min_by(|a, b| {
            let distance = |s: &Rect| s.distance_sq_to_pos(field.center());
            distance(a).total_cmp(&distance(b))
        }) else {
            return pos2(beside.right() + GAP, field.top());
        };
        let at = if beside.right() + GAP + size.x <= screen.right() {
            pos2(beside.right() + GAP, field.top())
        } else if beside.left() - GAP - size.x >= screen.left() {
            pos2(beside.left() - GAP - size.x, field.top())
        } else if field.bottom() + GAP + size.y <= screen.bottom() {
            pos2(field.left(), field.bottom() + GAP)
        } else {
            pos2(field.left(), field.top() - GAP - size.y)
        };
        // Top-left last: a panel bigger than the screen keeps its title bar on it.
        at.min(screen.max - size).max(screen.min)
    }
}

/// A rectangle of the window being drawn, in screen points. egui gives the
/// window's place in its own points, which differ from the system's when the
/// UI is zoomed.
fn on_screen(ctx: &Context, rect: Rect) -> Option<Rect> {
    let ppp = ctx.pixels_per_point();
    let (inner, native) = ctx.input(|i| {
        let v = i.viewport();
        (v.inner_rect, v.native_pixels_per_point)
    });
    let scale = ppp / native.unwrap_or(ppp);
    let origin = inner?.min.to_vec2();
    Some(Rect::from_min_max(
        ((rect.min + origin).to_vec2() * scale).to_pos2(),
        ((rect.max + origin).to_vec2() * scale).to_pos2(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, RawInput, vec2};

    const COLORS: Vec2 = vec2(230., 400.);

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }
    fn screen() -> Rect {
        rect(0., 25., 1440., 875.)
    }
    fn placed(field: Rect, panel: Rect) -> Rect {
        let at = Caller { field, panel }.place(COLORS, &[screen()]);
        Rect::from_min_size(at, COLORS)
    }

    #[test]
    fn opens_left_of_a_panel_on_the_right_edge() {
        let (field, panel) = (rect(1200., 300., 200., 20.), rect(1100., 100., 340., 800.));
        let colors = placed(field, panel);
        assert_eq!(colors.right_top(), pos2(1100. - GAP, 300.));
    }

    #[test]
    fn opens_right_of_a_panel_on_the_left_edge() {
        let (field, panel) = (rect(80., 300., 200., 20.), rect(0., 100., 300., 800.));
        assert_eq!(placed(field, panel).min, pos2(300. + GAP, 300.));
    }

    #[test]
    fn a_whole_window_clip_opens_beside_the_field() {
        let field = rect(500., 300., 200., 20.);
        assert_eq!(placed(field, screen()).min, pos2(700. + GAP, 300.));
    }

    #[test]
    fn stays_on_the_screen_near_its_bottom() {
        let field = rect(1200., 880., 200., 20.);
        let colors = placed(field, rect(1100., 100., 340., 800.));
        assert_eq!(colors.bottom(), screen().bottom());
        assert!(screen().contains_rect(colors));
    }

    #[test]
    fn a_field_too_wide_for_either_side_gets_it_above_or_below() {
        let wide = |y| placed(rect(100., y, 1300., 20.), screen());
        assert_eq!(wide(200.).top(), 220. + GAP);
        assert_eq!(wide(800.).bottom(), 800. - GAP);
    }

    #[test]
    fn opens_on_the_screen_the_field_is_on() {
        let left = rect(-1920., 0., 1920., 1080.);
        let caller = Caller {
            field: rect(-300., 300., 200., 20.),
            panel: rect(-340., 100., 340., 900.),
        };
        let at = caller.place(COLORS, &[screen(), left]);
        assert_eq!(at, pos2(-340. - GAP - COLORS.x, 300.));
    }

    /// A window at 100,50 on a Retina screen, with the UI zoomed to 150 %.
    #[test]
    fn a_zoomed_ui_still_finds_the_field_on_screen() {
        let ctx = Context::default();
        let mut input = RawInput::default();
        let view = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
        view.native_pixels_per_point = Some(2.);
        view.inner_rect = Some(rect(100. / 1.5, 50. / 1.5, 800., 600.));
        ctx.set_zoom_factor(1.5);
        let mut got = None;
        for _ in 0..2 {
            let _ = ctx.run(input.clone(), |ctx| {
                got = on_screen(ctx, rect(10., 20., 100., 20.));
            });
        }
        let got = got.unwrap();
        assert!((got.min - pos2(115., 80.)).length() < 0.01, "{got:?}");
        assert!((got.size() - vec2(150., 30.)).length() < 0.01, "{got:?}");
    }
}
