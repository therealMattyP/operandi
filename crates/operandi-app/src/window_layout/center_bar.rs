//! The center bar (UIC-05): one line of tool instructions at the bottom of
//! the view area, between the message line (left) and Command (right).
//! Jason, 2026-12-31: a handle's own tip stays very brief; what each mouse
//! action does goes here. Messages stay in the message line.
//!
//! The views, and any panel docked under them, end above the bar, so it
//! covers none of their labels. With a side column away the bar takes that
//! width too; too narrow for its text, it ends in "…" and hovering it shows
//! the rest.
use crate::*;

/// As high as the message line beside it.
const HEIGHT: f32 = toolbox::MESSAGE_LINE_HEIGHT;
/// Between the bar's ends and its text.
const MARGIN: f32 = 6.;

#[derive(Default)]
pub(crate) struct CenterBar {
    /// What the hovered handle does, told by the view that drew it.
    how: std::cell::RefCell<Option<String>>,
    /// That, kept on while its handle is dragged.
    held: Option<String>,
    /// The width the panes over the bar take, gathered as they draw.
    span: Option<egui::Rangef>,
    /// Where the bar was last drawn, and what it said.
    pub(crate) drawn: Option<(Rect, String)>,
}

impl CenterBar {
    /// A view says what the handle under the pointer does.
    pub(crate) fn tell(&self, how: String) {
        *self.how.borrow_mut() = Some(how);
    }

    /// The room a pane over the bar keeps: all of `rect` but the bar's row.
    pub(crate) fn make_room(&mut self, rect: Rect) -> Rect {
        let span = rect.x_range();
        self.span = Some(self.span.map_or(span, |s| {
            egui::Rangef::new(s.min.min(span.min), s.max.max(span.max))
        }));
        let bottom = (rect.bottom() - HEIGHT).max(rect.top());
        rect.with_max_y(bottom)
    }
}

impl Operandi {
    /// What to do now: the hovered (or dragged) handle's actions, else what
    /// the live tool takes; then how to finish or leave the tool, with the
    /// user's own keys (tool_exit_hint.rs). Empty with no tool on.
    pub(crate) fn tool_instructions(&self, how: Option<String>) -> String {
        let lead = how.or_else(|| {
            let live = self.editor.session.live.as_ref()?;
            Some(
                if matches!(live.tool, Tool::Bevel | Tool::TwistBevel | Tool::Extrude) {
                    "Handles edit this stage · Shift-click continues on caps"
                } else {
                    "Live tool · drag handles or edit properties"
                }
                .to_owned(),
            )
        });
        let parts: Vec<String> = lead.into_iter().chain(self.tool_exit_hint()).collect();
        parts.join(" · ")
    }

    /// Draws the bar along the bottom of `area`, under the panes that made
    /// room for it this frame.
    pub(crate) fn draw_center_bar(&mut self, ui: &mut Ui, area: Rect) {
        let told = self.center_bar.how.get_mut().take();
        if told.is_some() || self.navigation.is_none() {
            self.center_bar.held = told;
        }
        let Some(span) = self.center_bar.span.take() else {
            self.center_bar.drawn = None;
            return;
        };
        let bar = Rect::from_x_y_ranges(span, area.bottom() - HEIGHT..=area.bottom());
        let text = self.tool_instructions(self.center_bar.held.clone());
        ui.painter()
            .rect_filled(bar, 0., theme::chrome::background());
        ui.painter().hline(
            bar.x_range(),
            bar.top(),
            Stroke::new(1_f32, theme::border()),
        );
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt("center-bar")
                .max_rect(bar.shrink2(vec2(MARGIN, 1.)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.set_clip_rect(child.clip_rect().intersect(bar));
        let words = RichText::new(&text).size(11.).color(theme::weak_text());
        child.add(egui::Label::new(words).truncate());
        self.center_bar.drawn = Some((bar, text));
    }
}
