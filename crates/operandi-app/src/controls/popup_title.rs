//! The popup title bar every pop-over shares (VP-10..19, UI bible): the
//! title centred, the pin circle at the far right (hollow = not pinned,
//! filled accent = pinned; clicking it pins, or closes a pinned one), and
//! the bar drags the popup. The drag starts anywhere on the bar, its
//! buttons too: they take only a click, let go without a drag.
use crate::theme;
use eframe::egui::{
    self, FontId, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2,
};

/// The title bar's height.
const BAR_HEIGHT: f32 = 20.;
/// How far the pin circle and the pencil sit from the bar's ends.
const BUTTON_INSET: f32 = 9.;
/// The click area of the pin circle and the pencil.
const BUTTON_SIZE: f32 = 14.;
/// The pin circle's and the pencil's outline.
const OUTLINE: f32 = 1.2;

/// What the title bar asked for this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum TitleAction {
    #[default]
    None,
    /// The circle was clicked: pin, or (pinned) close.
    Circle,
    /// The title bar was dragged by this much.
    Drag(Vec2),
}

/// The title bar (VP-10..19): the name centred, the pin circle at the far
/// right (filled accent when pinned, hollow when not; no separate close
/// button). Dragging the rest of the bar reports the drag.
pub(crate) fn title_bar(ui: &mut Ui, title: &str, pinned: bool) -> TitleAction {
    let (bar, bar_response) =
        ui.allocate_exact_size(vec2(ui.available_width(), BAR_HEIGHT), Sense::drag());
    let circle = Rect::from_center_size(
        pos2(bar.right() - BUTTON_INSET, bar.center().y),
        Vec2::splat(BUTTON_SIZE),
    );
    // The title stays clear of the circle (and centred on the bar).
    let room = (bar.width() - 2. * 22.).max(20.);
    let mut job = egui::text::LayoutJob::single_section(
        title.to_owned(),
        egui::TextFormat {
            font_id: FontId::proportional(13.),
            color: theme::text(),
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: room,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = ui.painter().layout_job(job);
    let at = bar.center() - galley.size() / 2.;
    ui.painter().galley(at, galley, theme::text());
    let response = ui
        .interact(circle, ui.id().with("popup-pin"), Sense::click())
        .on_hover_text(if pinned {
            "Close"
        } else {
            "Pin: keep this panel open as a floating panel"
        });
    let painter = ui.painter();
    if pinned {
        painter.circle_filled(circle.center(), 5.5, theme::orange());
    } else {
        let color = if response.hovered() {
            theme::text()
        } else {
            theme::weak_text()
        };
        painter.circle_stroke(circle.center(), 5.5, Stroke::new(OUTLINE, color));
    }
    if response.clicked() {
        TitleAction::Circle
    } else {
        bar_drag(ui, &bar_response).map_or(TitleAction::None, TitleAction::Drag)
    }
}

/// How far the bar was dragged this frame. A press may shake as far as a
/// click may before it counts, and then catches up with the pointer.
fn bar_drag(ui: &Ui, bar: &Response) -> Option<Vec2> {
    let moved_id = bar.id.with("moved");
    if bar.drag_started() {
        ui.data_mut(|d| d.insert_temp(moved_id, Vec2::ZERO));
    }
    if !bar.dragged() || !ui.input(|i| i.pointer.is_decidedly_dragging()) {
        return None;
    }
    let total = bar.total_drag_delta()?;
    let moved = ui.data(|d| d.get_temp(moved_id)).unwrap_or(Vec2::ZERO);
    ui.data_mut(|d| d.insert_temp(moved_id, total));
    Some(total - moved).filter(|step| *step != Vec2::ZERO)
}

/// The pencil at the title bar's left end, opposite the pin circle and
/// drawn like it: an outline, or filled accent while editing (`on`).
/// `bar_start` is the bar's top-left corner. Call it after [`title_bar`],
/// so it takes its clicks before the bar's drag.
pub(crate) fn edit_pencil(ui: &Ui, bar_start: Pos2, on: bool) -> Response {
    let centre = bar_start + vec2(BUTTON_INSET, BAR_HEIGHT / 2.);
    let area = Rect::from_center_size(centre, Vec2::splat(BUTTON_SIZE));
    let response = ui.interact(area, ui.id().with("popup-edit"), Sense::click());
    // The outline, point first: the point is at the lower left.
    let [tip, left, left_end, right_end, right] = [
        vec2(-5.5, 5.5),
        vec2(-4.5, 1.5),
        vec2(2.5, -5.5),
        vec2(5.5, -2.5),
        vec2(-1.5, 4.5),
    ]
    .map(|p| centre + p);
    let outline = vec![tip, left, left_end, right_end, right];
    let painter = ui.painter();
    if on {
        let fill = theme::orange();
        painter.add(Shape::convex_polygon(outline, fill, Stroke::NONE));
    } else {
        let color = if response.hovered() {
            theme::text()
        } else {
            theme::weak_text()
        };
        let stroke = Stroke::new(OUTLINE, color);
        painter.add(Shape::closed_line(outline, stroke));
        // Where the sharpened end starts.
        painter.line_segment([left, right], stroke);
    }
    response
}
