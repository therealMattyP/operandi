//! The virtual mouse of Show Me (UIC-334): a drawn pointer that plays a
//! drag, or a click with a key held, once while the step's commands run.
//! Only where a ring can't say it: a plain click or a button has the ring
//! alone, and a command in the menus gets its path (`show_where.rs`).
use super::lesson::Step;
use crate::window_layout::ghost_pointer::{self, ease};
use crate::window_layout::show_where;
use crate::*;
use serde::Deserialize;

/// How far a drag goes along each way, in points.
const REACH: f32 = 90.;
/// How long it takes, and how long a click is held (seconds).
const DRAG: f64 = 1.6;
const CLICK: f64 = 0.5;
/// How long it takes to go away.
const FADE: f64 = 0.6;
/// Where it comes in from.
const FROM: Vec2 = vec2(70., 90.);

/// What the hand does, as a lesson file writes it:
/// `{"drag": "up right", "hold": ["Shift"]}`.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Mouse {
    /// The way it drags; without one it clicks.
    #[serde(default)]
    drag: Option<Way>,
    /// The keys held meanwhile.
    #[serde(default)]
    hold: Vec<Held>,
    #[serde(default)]
    button: Button,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
enum Held {
    Shift,
    Ctrl,
    Alt,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Button {
    #[default]
    Left,
    Right,
    Middle,
}

/// Up, down, left or right, or two of them: "up right".
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(try_from = "String")]
struct Way(Vec2);

impl TryFrom<String> for Way {
    type Error = String;

    fn try_from(words: String) -> std::result::Result<Self, String> {
        let mut way = Vec2::ZERO;
        for word in words.split_whitespace() {
            way += match word {
                "up" => vec2(0., -1.),
                "down" => vec2(0., 1.),
                "left" => vec2(-1., 0.),
                "right" => vec2(1., 0.),
                _ => return Err(format!("a drag goes up, down, left or right, not {word}")),
            };
        }
        if way == Vec2::ZERO || way.abs().max_elem() > 1. {
            return Err(format!(
                "\"{words}\" isn't a way to drag, such as \"up right\""
            ));
        }
        Ok(Way(way))
    }
}

impl Mouse {
    /// Why a step can't have it, if it can't.
    pub(super) fn unfit(&self, step: &Step) -> Option<&'static str> {
        if step.at != show_where::VIEW {
            return Some("has a mouse, so its at must be 3D View");
        }
        let plain = self.drag.is_none() && self.hold.is_empty();
        plain.then_some("has a mouse for a plain click: give it a drag or a key to hold")
    }

    /// "Shift-drag", as the handles' tooltips put it.
    pub(super) fn words(&self) -> String {
        let keys = self.hold.iter().map(|key| match key {
            Held::Shift => "Shift",
            Held::Ctrl => "Ctrl",
            Held::Alt if cfg!(target_os = "macos") => "Option",
            Held::Alt => "Alt",
        });
        let mut words = keys.collect::<Vec<_>>().join("+");
        let button = match self.button {
            Button::Left => None,
            Button::Right => Some("right"),
            Button::Middle => Some("middle"),
        };
        let act = if self.drag.is_some() { "drag" } else { "click" };
        for word in button.into_iter().chain([act]) {
            if !words.is_empty() {
                words.push('-');
            }
            words.push_str(word);
        }
        let first = words.remove(0).to_ascii_uppercase();
        words.insert(0, first);
        words
    }

    /// How long the button is down.
    fn takes(&self) -> f64 {
        if self.drag.is_some() { DRAG } else { CLICK }
    }

    /// Between two of the step's `lines` commands, so they fill the drag.
    pub(super) fn between(&self, lines: usize) -> Option<f64> {
        self.drag.is_some().then(|| DRAG / lines.max(1) as f64)
    }
}

/// The mouse of the step Show Me is on.
pub(super) struct Moving {
    mouse: Mouse,
    /// Where it presses, on the screen.
    from: Pos2,
    /// Seconds until it presses, and when it did.
    comes: f64,
    pressed: Option<f64>,
}

impl Moving {
    /// The button goes down, if it hasn't yet.
    pub(super) fn press(&mut self, now: f64) -> bool {
        let first = self.pressed.is_none();
        self.pressed.get_or_insert(now);
        first
    }

    /// Where the tip is, whether the button is down and how much of it
    /// shows, `to_press` seconds before the press or after it.
    fn now(&self, now: f64, to_press: f64) -> Option<(Pos2, bool, f32)> {
        let Some(pressed) = self.pressed else {
            let come = ease(1. - to_press / self.comes);
            return Some((self.from + FROM * (1. - come), false, come));
        };
        let (age, takes) = (now - pressed, self.mouse.takes());
        let way = self.mouse.drag.map_or(Vec2::ZERO, |way| way.0);
        let at = self.from + way * REACH * ease(age / takes);
        let shown = 1. - ((age - takes) / FADE).max(0.) as f32;
        (shown > 0.).then_some((at, age < takes, shown))
    }
}

impl Operandi {
    /// The mouse for `step`, which its commands start `comes` seconds from
    /// now.
    pub(super) fn mouse_for(&self, step: &Step, comes: f64) -> Option<Moving> {
        let mouse = step.mouse.clone()?;
        Some(Moving {
            mouse,
            from: self.mouse_start(step),
            comes,
            pressed: None,
        })
    }

    /// Until it presses, the spot may move: the camera comes in first.
    pub(super) fn mouse_follows(&self, moving: &mut Moving, step: &Step) {
        if moving.pressed.is_none() {
            moving.from = self.mouse_start(step);
        }
    }

    fn mouse_start(&self, step: &Step) -> Pos2 {
        let r = self.viewport_rect;
        let spot = step.mark.as_ref().and_then(|mark| self.mark_spot(mark, r));
        spot.map_or(r.center(), |spot| spot.bounds().center())
    }
}

/// Draws it; gives whether it still moves.
pub(super) fn draw_mouse(ctx: &Context, view: Rect, moving: &Moving, next: f64) -> bool {
    let now = ctx.input(|i| i.time);
    let Some((at, down, shown)) = moving.now(now, next - now) else {
        return false;
    };
    let painter = show_where::painter(ctx).with_clip_rect(view);
    if moving.pressed.is_some() {
        let color = ctx.style().visuals.selection.bg_fill.gamma_multiply(shown);
        painter.line_segment([moving.from, at], Stroke::new(2_f32, color));
    }
    ghost_pointer::draw(&painter, at, down, shown);
    let words = moving.mouse.words();
    let size = ghost_pointer::label_size(&painter, &words);
    let beside = at + vec2(24., 14.);
    let most = (view.max - size - vec2(6., 6.)).max(view.min);
    ghost_pointer::label(&painter, beside.min(most), &words, true, shown);
    ctx.request_repaint();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mouse(json: &str) -> std::result::Result<Mouse, String> {
        serde_json::from_str(json).map_err(|e| e.to_string())
    }

    #[test]
    fn it_says_what_the_hand_does() {
        for (json, words) in [
            (r#"{"drag": "up right"}"#, "Drag"),
            (r#"{"drag": "left", "hold": ["Shift"]}"#, "Shift-drag"),
            (r#"{"hold": ["Ctrl", "Shift"]}"#, "Ctrl+Shift-click"),
            (r#"{"drag": "up", "button": "right"}"#, "Right-drag"),
        ] {
            assert_eq!(mouse(json).unwrap().words(), words);
        }
        for wrong in ["", "up down", "up up", "sideways"] {
            assert!(mouse(&format!(r#"{{"drag": "{wrong}"}}"#)).is_err());
        }
    }

    #[test]
    fn it_comes_presses_drags_and_goes_once() {
        let mut moving = Moving {
            mouse: mouse(r#"{"drag": "up right"}"#).unwrap(),
            from: pos2(500., 400.),
            comes: 1.,
            pressed: None,
        };
        assert_eq!(moving.now(0., 1.), Some((pos2(570., 490.), false, 0.)));
        assert_eq!(moving.now(1., 0.), Some((pos2(500., 400.), false, 1.)));
        moving.press(1.);
        let (at, down, _) = moving.now(1. + DRAG / 2., 0.).unwrap();
        assert!(down && at == pos2(545., 355.), "{at}");
        let (at, down, _) = moving.now(1. + DRAG + 0.1, 0.).unwrap();
        assert!(!down && at == pos2(590., 310.), "{at}");
        assert_eq!(moving.now(1. + DRAG + FADE, 0.), None);
    }
}
