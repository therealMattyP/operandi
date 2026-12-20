//! Pen pressure on Windows and Linux, fed into `tablet` (pen tablet
//! plan). macOS reads its pen in `native.rs`; this covers the rest.
//!
//! - **Windows:** winit already reads Windows Ink pen messages and sends
//!   each as a touch with its pressure (egui's `Event::Touch` with a
//!   `force`), and egui turns that touch into the pointer press, moves and
//!   release the tools see. So each touch with a force becomes a pen sample
//!   at the same place, and `tablet::pressure_at` matches it to its pointer
//!   event. Touches without a force (a finger, a hovering pen) are left
//!   alone.
//! - **Linux (X11, and X apps under Xwayland):** the window's pointer
//!   events carry no pressure, so `pen_x11` reads the pen device's
//!   pressure on a connection of its own. Each pointer event that happens
//!   while the pen is the device in use becomes a pen sample at that
//!   event's place, with the pen's current pressure; other pointer events
//!   are the mouse, at full pressure.
//!
//! Native Wayland windows get no pen pressure yet (they would need the
//! tablet protocol on the window's own connection).
//!
//! The approach follows TextureCraft's pen support
//! (github.com/storytold/texturecraft, MIT OR Apache-2.0), written anew.

use crate::tablet::{PenTool, Phase, Raw};
use eframe::egui;

/// What the Linux reader knows about the pen at this moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PenNow {
    /// The pen moved last (not a mouse or touchpad).
    pub active: bool,
    /// 0..1, the pressure the pen last reported.
    pub pressure: f32,
    /// The tip (or eraser) is on the tablet.
    pub contact: bool,
    /// The eraser end is in use.
    pub eraser: bool,
}

/// Feeds this frame's input to `tablet`. Call before the frame's pointer
/// events are handled (`raw_input_hook`). Not on macOS: `native.rs` feeds
/// `tablet` there (this module builds on macOS only for its tests).
#[cfg(not(target_os = "macos"))]
pub(crate) fn feed(events: &[egui::Event]) {
    #[cfg(target_os = "linux")]
    let pen = crate::input_devices::pen_x11::now();
    #[cfg(not(target_os = "linux"))]
    let pen = None;
    let near = crate::tablet::latest().in_proximity;
    for raw in translate(events, pen, near) {
        crate::tablet::record(raw);
    }
}

/// The samples for one frame's `events`. `pen`: the Linux reader's state,
/// `None` where it doesn't run. `near`: a pen was in use at the end of the
/// last frame.
pub(crate) fn translate(events: &[egui::Event], pen: Option<PenNow>, near: bool) -> Vec<Raw> {
    let mut out = Vec::new();
    let mut near = near;
    for event in events {
        match event {
            egui::Event::Touch {
                phase,
                pos,
                force: Some(force),
                ..
            } => touch(&mut out, *phase, [pos.x, pos.y], *force),
            egui::Event::PointerMoved(pos) => {
                if let Some(pen) = pen {
                    let phase = if pen.contact {
                        Phase::Drag
                    } else {
                        Phase::Hover
                    };
                    pointer(&mut out, &mut near, pen, phase, [pos.x, pos.y]);
                }
            }
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                ..
            } => {
                if let Some(pen) = pen {
                    let phase = if *pressed { Phase::Down } else { Phase::Up };
                    pointer(&mut out, &mut near, pen, phase, [pos.x, pos.y]);
                }
            }
            _ => {}
        }
    }
    out
}

/// A Windows Ink pen touch: a pen sample at the touch's place. When the
/// pen lifts, the pen leaves and the next pointer event is the mouse
/// again, at full pressure.
fn touch(out: &mut Vec<Raw>, phase: egui::TouchPhase, pos: [f32; 2], force: f32) {
    let phase = match phase {
        egui::TouchPhase::Start => {
            out.push(Raw::Proximity {
                entering: true,
                tool: PenTool::Tip,
            });
            Phase::Down
        }
        egui::TouchPhase::Move => Phase::Drag,
        egui::TouchPhase::End | egui::TouchPhase::Cancel => Phase::Up,
    };
    out.push(Raw::Point {
        pressure: force,
        tilt: [0., 0.],
        rotation: 0.,
        phase,
        timestamp: 0.,
        pos: Some(pos),
    });
    if phase == Phase::Up {
        lift(out);
    }
}

/// A Linux pointer event: the pen's when the pen is in use, else the
/// mouse's.
fn pointer(out: &mut Vec<Raw>, near: &mut bool, pen: PenNow, phase: Phase, pos: [f32; 2]) {
    if pen.active {
        if !*near {
            *near = true;
            out.push(Raw::Proximity {
                entering: true,
                tool: if pen.eraser {
                    PenTool::Eraser
                } else {
                    PenTool::Tip
                },
            });
        }
        out.push(Raw::Point {
            pressure: pen.pressure,
            tilt: [0., 0.],
            rotation: 0.,
            phase,
            timestamp: 0.,
            pos: Some(pos),
        });
        return;
    }
    if std::mem::replace(near, false) {
        lift(out);
    }
    out.push(Raw::Mouse {
        phase,
        timestamp: 0.,
        pos: Some(pos),
    });
}

/// The pen left: back to the mouse at full pressure.
fn lift(out: &mut Vec<Raw>) {
    out.push(Raw::Proximity {
        entering: false,
        tool: PenTool::Tip,
    });
    out.push(Raw::Mouse {
        phase: Phase::Hover,
        timestamp: 0.,
        pos: None,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Modifiers, PointerButton, TouchDeviceId, TouchId, TouchPhase, pos2};

    fn touch_event(phase: TouchPhase, x: f32, force: Option<f32>) -> Event {
        Event::Touch {
            device_id: TouchDeviceId(1),
            id: TouchId(7),
            phase,
            pos: pos2(x, 20.),
            force,
        }
    }

    fn points(raws: &[Raw]) -> Vec<(Phase, f32, [f32; 2])> {
        raws.iter()
            .filter_map(|r| match r {
                Raw::Point {
                    phase,
                    pressure,
                    pos: Some(pos),
                    ..
                } => Some((*phase, *pressure, *pos)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_windows_pen_stroke_carries_its_pressure_at_each_place() {
        let events = [
            touch_event(TouchPhase::Start, 10., Some(0.2)),
            touch_event(TouchPhase::Move, 12., Some(0.5)),
            touch_event(TouchPhase::End, 14., Some(0.5)),
        ];
        let raws = translate(&events, None, false);
        assert_eq!(
            points(&raws),
            [
                (Phase::Down, 0.2, [10., 20.]),
                (Phase::Drag, 0.5, [12., 20.]),
                (Phase::Up, 0.5, [14., 20.]),
            ]
        );
        assert!(matches!(
            raws.first(),
            Some(Raw::Proximity { entering: true, .. })
        ));
        assert!(
            matches!(raws.last(), Some(Raw::Mouse { pos: None, .. })),
            "after the lift the mouse is back at full pressure: {raws:?}"
        );
    }

    #[test]
    fn touches_without_pressure_are_left_alone() {
        let events = [touch_event(TouchPhase::Start, 10., None)];
        assert!(translate(&events, None, false).is_empty());
    }

    #[test]
    fn without_the_linux_reader_pointer_events_are_left_alone() {
        let events = [Event::PointerMoved(pos2(1., 2.))];
        assert!(translate(&events, None, false).is_empty());
    }

    fn press(x: f32, pressed: bool) -> Event {
        Event::PointerButton {
            pos: pos2(x, 5.),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn a_linux_pen_stroke_takes_the_pens_pressure() {
        let pen = PenNow {
            active: true,
            pressure: 0.3,
            contact: true,
            eraser: false,
        };
        let events = [press(1., true), Event::PointerMoved(pos2(2., 5.))];
        let raws = translate(&events, Some(pen), false);
        assert_eq!(
            points(&raws),
            [(Phase::Down, 0.3, [1., 5.]), (Phase::Drag, 0.3, [2., 5.])]
        );
        assert!(matches!(
            raws[0],
            Raw::Proximity {
                entering: true,
                tool: PenTool::Tip
            }
        ));
    }

    #[test]
    fn the_eraser_end_is_the_eraser() {
        let pen = PenNow {
            active: true,
            pressure: 0.6,
            contact: true,
            eraser: true,
        };
        let raws = translate(&[press(1., true)], Some(pen), false);
        assert!(matches!(
            raws[0],
            Raw::Proximity {
                entering: true,
                tool: PenTool::Eraser
            }
        ));
    }

    #[test]
    fn the_mouse_after_the_pen_is_full_pressure() {
        let mouse = PenNow::default();
        let raws = translate(&[press(1., true)], Some(mouse), true);
        assert!(matches!(
            raws[0],
            Raw::Proximity {
                entering: false,
                ..
            }
        ));
        assert!(matches!(
            raws.last(),
            Some(Raw::Mouse {
                phase: Phase::Down,
                ..
            })
        ));
        assert!(points(&raws).is_empty());
    }
}
