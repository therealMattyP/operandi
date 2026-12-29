//! Which place of the clip should sound, decided without an output so it
//! can be tested without one (spec TA-30..43 for playback, TA-50..55 for
//! scrubbing). A clip place is the slider's time less Start Time.
//!
//! TA-40..43 are Operandi's own choices: the sound jumps with the picture
//! when the range repeats or the time is changed, and is pulled back when
//! it slips. They are marked in [`Follower::frame`], so each can go alone.
use operandi_core::Scene;
use operandi_core::animation::{self, EndBehavior};
use operandi_core::time_tick::{FrameRate, Tick};

/// With Play Real Time on, sound further than this from playback's time
/// (seconds) is put back in step (TA-43).
pub(crate) const SLIP: f64 = 0.1;
/// How much of the clip one new frame plays while scrubbing (TA-50).
pub(crate) const PIECE: f64 = 0.07;

/// One moment of playback.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Moment {
    /// The clip place playback has reached, in seconds; outside the clip
    /// before Start Time and after its end.
    pub place: f64,
    /// The clip's length in seconds.
    pub length: f64,
    pub backwards: bool,
    pub real_time: bool,
    /// The range repeated, or something other than playback changed the
    /// time, the clip or Start Time since the last moment.
    pub jumped: bool,
    /// Mute is on, or playback waits for a simulation.
    pub silent: bool,
}

/// What the sound output has to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Order {
    /// What it does now is right.
    Keep,
    Start(f64),
    Stop,
}

/// Keeps the sound with playback.
#[derive(Debug, Default)]
pub(crate) struct Follower {
    /// Playback was outside the clip a moment ago.
    outside: bool,
    /// It was silent (Mute, a wait) a moment ago.
    silenced: bool,
}

impl Follower {
    /// The next moment of playback, with the sound now at `sounding`.
    pub(crate) fn frame(&mut self, m: Moment, sounding: Option<f64>) -> Order {
        let inside = if m.backwards {
            m.place > 0. && m.place <= m.length
        } else {
            (0. ..m.length).contains(&m.place)
        };
        if m.silent || !inside {
            // TA-31, TA-33, TA-43.
            self.silenced = m.silent;
            self.outside = !inside;
            return sounding.map_or(Order::Keep, |_| Order::Stop);
        }
        let entered = std::mem::take(&mut self.outside) && !m.jumped;
        let resumed = std::mem::take(&mut self.silenced);
        // TA-31: playing into the clip starts it from its beginning (its
        // end when backwards), though the picture is a little past it.
        let edge = if m.backwards { m.length } else { 0. };
        if entered && (m.place - edge).abs() <= SLIP {
            return Order::Start(edge);
        }
        // TA-40, TA-41.
        if m.jumped || entered || resumed {
            return Order::Start(m.place);
        }
        match sounding {
            // TA-43. Without Play Real Time the sound runs on (TA-37).
            Some(at) if m.real_time && (at - m.place).abs() > SLIP => Order::Start(m.place),
            Some(_) => Order::Keep,
            // The sound got to the clip's end just before the picture.
            None if m.real_time && near_end(m) => Order::Keep,
            None => Order::Start(m.place),
        }
    }

    /// Playback stopped: the next one starts afresh.
    pub(crate) fn reset(&mut self) {
        *self = Follower::default();
    }
}

/// Playback is about to leave the clip.
fn near_end(m: Moment) -> bool {
    let left = if m.backwards {
        m.place
    } else {
        m.length - m.place
    };
    left <= SLIP
}

/// Playback's time between two steps of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Reached {
    pub time: Tick,
    /// The range has repeated since the frame on screen.
    pub repeated: bool,
}

/// Whether a step of `frames` from `from` to `to` went through the end of
/// the range and round.
pub(crate) fn repeated(
    rate: FrameRate,
    from: Tick,
    frames: f64,
    backwards: bool,
    to: Tick,
) -> bool {
    to != straight_on(rate, from, frames, backwards)
}

fn straight_on(rate: FrameRate, from: Tick, frames: f64, backwards: bool) -> Tick {
    let direction = if backwards { -1. } else { 1. };
    animation::at_frames(rate, animation::frames(rate, from) + direction * frames)
}

/// The time playback has reached with `owed` frames the picture still has
/// to catch up on (TA-36): a slow picture's frame can be long past, and
/// the range can have repeated meanwhile.
pub(crate) fn reached(scene: &Scene, owed: f64, backwards: bool) -> Reached {
    let (rate, now) = (scene.time.rate, scene.time.current);
    let on = straight_on(rate, now, owed, backwards);
    if scene.animation.settings.end != EndBehavior::Repeat || owed <= 0. {
        return Reached {
            time: on,
            repeated: false,
        };
    }
    let (time, _) = animation::playback_step(scene, now, now, owed, backwards);
    Reached {
        time,
        repeated: time != on,
    }
}

/// The frame a slider at `t` has reached (between frames, the one before).
pub(crate) fn frame_reached(rate: FrameRate, t: Tick) -> i64 {
    const ROUNDING: f64 = 1e-6;
    (animation::frames(rate, t) + ROUNDING).floor() as i64
}

/// Where in the clip a scrub to `frame` sounds; `None` outside the clip
/// (TA-54).
pub(crate) fn scrub_place(rate: FrameRate, frame: i64, start: Tick, length: f64) -> Option<f64> {
    let place = (rate.tick_of(frame) - start).seconds();
    (0. ..length).contains(&place).then_some(place)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LENGTH: f64 = 4.;

    fn at(place: f64) -> Moment {
        Moment {
            place,
            length: LENGTH,
            backwards: false,
            real_time: true,
            jumped: false,
            silent: false,
        }
    }

    #[test]
    fn playback_starts_the_sound_at_the_sliders_place() {
        // TA-30: frame 36 at 24 frames a second, Start Time 0, 24 and -12.
        let rate = FrameRate::new(24, 1);
        for (start, place) in [(0, 1.5), (24, 0.5), (-12, 2.)] {
            let clip = (rate.tick_of(36) - rate.tick_of(start)).seconds();
            let order = Follower::default().frame(at(clip), None);
            assert_eq!(order, Order::Start(place));
        }
    }

    #[test]
    fn outside_the_clip_is_silent_and_playing_in_starts_at_its_edge() {
        let mut f = Follower::default();
        assert_eq!(f.frame(at(-0.01), None), Order::Keep);
        assert_eq!(f.frame(at(0.02), None), Order::Start(0.));
        assert_eq!(f.frame(at(0.04), Some(0.02)), Order::Keep);
        assert_eq!(f.frame(at(LENGTH), Some(LENGTH - 0.01)), Order::Stop);
        // A slow picture gets in late: straight to the right place.
        assert_eq!(f.frame(at(0.5), None), Order::Start(0.5));

        let back = |place| Moment {
            backwards: true,
            ..at(place)
        };
        let mut f = Follower::default();
        assert_eq!(f.frame(back(4.02), None), Order::Keep);
        assert_eq!(f.frame(back(3.98), None), Order::Start(LENGTH));
        assert_eq!(f.frame(back(0.), Some(0.02)), Order::Stop);
    }

    #[test]
    fn a_sound_that_ends_first_does_not_start_again() {
        let mut f = Follower::default();
        assert_eq!(f.frame(at(3.98), None), Order::Keep);
        assert_eq!(f.frame(at(3.), None), Order::Start(3.));
    }

    #[test]
    fn only_a_real_slip_is_put_back() {
        let mut f = Follower::default();
        assert_eq!(f.frame(at(1.), Some(0.92)), Order::Keep);
        assert_eq!(f.frame(at(1.), Some(1.08)), Order::Keep);
        assert_eq!(f.frame(at(1.), Some(0.88)), Order::Start(1.));
        assert_eq!(f.frame(at(1.), Some(1.12)), Order::Start(1.));
    }

    #[test]
    fn a_jump_moves_the_sound_however_small() {
        for real_time in [true, false] {
            let m = Moment {
                jumped: true,
                real_time,
                ..at(1.)
            };
            let order = Follower::default().frame(m, Some(1.04));
            assert_eq!(order, Order::Start(1.));
        }
    }

    #[test]
    fn mute_and_waiting_are_silent_and_carry_on_in_step() {
        let mut f = Follower::default();
        let silent = Moment {
            silent: true,
            ..at(1.)
        };
        assert_eq!(f.frame(silent, Some(1.)), Order::Stop);
        assert_eq!(f.frame(silent, None), Order::Keep);
        assert_eq!(f.frame(at(1.5), None), Order::Start(1.5));
    }

    #[test]
    fn without_real_time_the_sound_runs_on_and_starts_again() {
        // TA-37.
        let slow = |place| Moment {
            real_time: false,
            ..at(place)
        };
        let mut f = Follower::default();
        assert_eq!(f.frame(slow(1.), None), Order::Start(1.));
        assert_eq!(f.frame(slow(1.2), Some(3.)), Order::Keep);
        assert_eq!(f.frame(slow(1.5), None), Order::Start(1.5));
        assert_eq!(f.frame(slow(4.1), Some(2.)), Order::Stop);
    }

    #[test]
    fn a_scrub_sounds_only_inside_the_clip() {
        let rate = FrameRate::new(24, 1);
        // TA-04: a Start Time between frames.
        let start = animation::at_frames(rate, 10.5);
        assert_eq!(scrub_place(rate, 10, start, 1.), None);
        let place = scrub_place(rate, 11, start, 1.).unwrap();
        assert!((place - 0.5 / 24.).abs() < 1e-9);
        assert!(scrub_place(rate, 34, start, 1.).is_some());
        assert_eq!(scrub_place(rate, 35, start, 1.), None);
        assert_eq!(frame_reached(rate, start), 10);
        assert_eq!(frame_reached(rate, rate.tick_of(11)), 11);
    }

    #[test]
    fn time_goes_round_with_the_range_before_the_picture_does() {
        let mut scene = Scene::default();
        let rate = FrameRate::new(24, 1);
        scene.time.rate = rate;
        scene.animation.settings.current_range = Some((rate.tick_of(10), rate.tick_of(30)));
        scene.time.current = rate.tick_of(29);
        let time = |owed| reached(&scene, owed, false);
        let frames = |r: Reached| (animation::frames(rate, r.time) * 100.).round() / 100.;
        // The last frame lasts its whole length: 30 up to 31.
        assert_eq!((frames(time(1.5)), time(1.5).repeated), (30.5, false));
        assert_eq!((frames(time(2.25)), time(2.25).repeated), (10.25, true));
        let back = reached(&scene, 21., true);
        assert_eq!((frames(back), back.repeated), (29., true));
        // Any other end runs on until the picture gets there.
        scene.animation.settings.end = EndBehavior::Hold;
        assert!(!reached(&scene, 3., false).repeated);
    }
}
