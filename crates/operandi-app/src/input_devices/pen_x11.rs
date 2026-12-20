//! The pen's pressure on Linux under X11 (and X apps under Xwayland), for
//! `pen_feed`.
//!
//! The window's pointer events (winit) carry no pressure: X reports a pen
//! as one more mouse. The pen's own slave device does carry a valuator
//! labelled "Abs Pressure", so a background thread opens a second X
//! connection and listens to the XInput2 raw events of every device:
//!
//! - raw motion from a pen device (one with a pressure valuator) makes the
//!   pen the device in use and updates its pressure; raw motion from any
//!   other pointer makes the mouse the device in use again;
//! - raw button 1 press and release from the pen give its contact;
//! - a device whose name says "eraser" (how the Wacom driver names the
//!   pen's other end) is the eraser;
//! - a change in the device list (a tablet plugged in) reads it again.
//!
//! The reader needs no new library: x11rb with XInput is already in the
//! app through winit. It starts only when `DISPLAY` is set, and stops
//! quietly if X has no XInput 2.2.
//!
//! The approach follows TextureCraft's pen support
//! (github.com/storytold/texturecraft, MIT OR Apache-2.0), written anew.

use super::pen_feed::PenNow;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xproto::ConnectionExt as _;

/// The device list, all devices (XIAllDevices).
const ALL_DEVICES: u16 = 0;
/// XInput 2.2: raw events from every device.
const XI_MAJOR: u16 = 2;
const XI_MINOR: u16 = 2;
/// The pen tip's button.
const TIP_BUTTON: u32 = 1;
/// The X server's name for a pressure valuator.
const PRESSURE_LABEL: &[u8] = b"Abs Pressure";

static RUNNING: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<PenNow> = Mutex::new(PenNow {
    active: false,
    pressure: 1.,
    contact: false,
    eraser: false,
});

/// The pen's state, or `None` when the reader isn't running.
pub(crate) fn now() -> Option<PenNow> {
    if !RUNNING.load(Ordering::Acquire) {
        return None;
    }
    Some(*STATE.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Starts the reader once, when an X display is there.
pub(crate) fn start() {
    if std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty())
        || RUNNING.swap(true, Ordering::AcqRel)
    {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("pen-x11".into())
        .spawn(|| {
            if let Err(e) = run() {
                crate::log_ring::log_line!("Pen pressure (X11) is off: {e}");
            }
            RUNNING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::Release);
    }
}

/// A pen device: where its pressure is and what range it reports.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pen {
    valuator: u16,
    min: f64,
    max: f64,
    eraser: bool,
}

type Fault = Box<dyn std::error::Error>;

fn run() -> Result<(), Fault> {
    let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
    conn.xinput_xi_query_version(XI_MAJOR, XI_MINOR)?.reply()?;
    let root = conn.setup().roots[screen].root;
    let label = conn.intern_atom(false, PRESSURE_LABEL)?.reply()?.atom;
    let mut pens = scan(&conn, label)?;
    let mask = xinput::XIEventMask::RAW_MOTION
        | xinput::XIEventMask::RAW_BUTTON_PRESS
        | xinput::XIEventMask::RAW_BUTTON_RELEASE
        | xinput::XIEventMask::HIERARCHY;
    conn.xinput_xi_select_events(
        root,
        &[xinput::EventMask {
            deviceid: ALL_DEVICES,
            mask: vec![mask],
        }],
    )?
    .check()?;
    conn.flush()?;
    crate::log_ring::log_line!("Pen pressure (X11): {} pen device(s)", pens.len());
    loop {
        match conn.wait_for_event()? {
            Event::XinputRawMotion(e) => motion(&pens, &e),
            Event::XinputRawButtonPress(e) => button(&pens, &e, true),
            Event::XinputRawButtonRelease(e) => button(&pens, &e, false),
            Event::XinputHierarchy(_) => pens = scan(&conn, label)?,
            _ => {}
        }
    }
}

/// The pointer devices with a pressure valuator.
fn scan(conn: &impl Connection, label: u32) -> Result<HashMap<u16, Pen>, Fault> {
    let reply = conn.xinput_xi_query_device(ALL_DEVICES)?.reply()?;
    let mut pens = HashMap::new();
    for info in reply.infos {
        if info.type_ != xinput::DeviceType::SLAVE_POINTER {
            continue;
        }
        for class in &info.classes {
            if let xinput::DeviceClassData::Valuator(v) = &class.data
                && v.label == label
            {
                pens.insert(
                    info.deviceid,
                    Pen {
                        valuator: v.number,
                        min: fixed(v.min),
                        max: fixed(v.max),
                        eraser: is_eraser(&info.name),
                    },
                );
            }
        }
    }
    Ok(pens)
}

fn source(e: &xinput::RawButtonPressEvent) -> u16 {
    if e.sourceid != 0 {
        e.sourceid
    } else {
        e.deviceid
    }
}

fn motion(pens: &HashMap<u16, Pen>, e: &xinput::RawMotionEvent) {
    let pen = pens.get(&source(e));
    let pressure = pen.and_then(|pen| {
        valuator(&e.valuator_mask, &e.axisvalues, pen.valuator)
            .map(|v| normalized(v, pen.min, pen.max))
    });
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    *state = moved(*state, pen.copied(), pressure);
}

fn button(pens: &HashMap<u16, Pen>, e: &xinput::RawButtonPressEvent, pressed: bool) {
    let Some(pen) = pens.get(&source(e)) else {
        return;
    };
    if e.detail != TIP_BUTTON {
        return;
    }
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    state.active = true;
    state.eraser = pen.eraser;
    state.contact = pressed;
}

/// The state after raw motion from `pen` (`None`: another pointer), with
/// the pressure it carried, if any.
fn moved(state: PenNow, pen: Option<Pen>, pressure: Option<f32>) -> PenNow {
    match pen {
        None => PenNow {
            active: false,
            contact: false,
            ..state
        },
        Some(pen) => PenNow {
            active: true,
            eraser: pen.eraser,
            pressure: pressure.unwrap_or(state.pressure),
            ..state
        },
    }
}

/// An X 32.32 fixed-point number.
fn fixed(v: xinput::Fp3232) -> f64 {
    f64::from(v.integral) + f64::from(v.frac) / 4_294_967_296.
}

/// Valuator `n`'s value in a raw event: `values` holds one entry for each
/// bit set in `mask`, lowest valuator first.
fn valuator(mask: &[u32], values: &[xinput::Fp3232], n: u16) -> Option<f64> {
    let (word, bit) = (usize::from(n) / 32, u32::from(n) % 32);
    if mask.get(word)? & (1 << bit) == 0 {
        return None;
    }
    let before: u32 = mask[..word].iter().map(|m| m.count_ones()).sum::<u32>()
        + (mask[word] & ((1 << bit) - 1)).count_ones();
    values.get(before as usize).copied().map(fixed)
}

/// `v` in `min..max` as 0..1.
fn normalized(v: f64, min: f64, max: f64) -> f32 {
    if max > min {
        ((v - min) / (max - min)).clamp(0., 1.) as f32
    } else {
        1.
    }
}

fn is_eraser(name: &[u8]) -> bool {
    String::from_utf8_lossy(name)
        .to_lowercase()
        .contains("eraser")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fp(v: f64) -> xinput::Fp3232 {
        xinput::Fp3232 {
            integral: v.floor() as i32,
            frac: ((v - v.floor()) * 4_294_967_296.) as u32,
        }
    }

    #[test]
    fn fixed_point_values_read_back() {
        assert_eq!(fixed(fp(2.5)), 2.5);
        assert_eq!(fixed(fp(-1.25)), -1.25);
    }

    #[test]
    fn a_valuator_is_found_among_the_ones_an_event_carries() {
        // Valuators 0, 1 and 2 (x, y, pressure) set: pressure is the third.
        let values = [fp(10.), fp(20.), fp(512.)];
        assert_eq!(valuator(&[0b111], &values, 2), Some(512.));
        // Only x and pressure set: pressure is the second.
        assert_eq!(valuator(&[0b101], &values, 2), Some(20.));
        assert_eq!(valuator(&[0b011], &values, 2), None, "not in this event");
        // Valuator 33 lives in the second mask word.
        let mask = [0b1, 0b10];
        assert_eq!(valuator(&mask, &values, 33), Some(20.));
    }

    #[test]
    fn pressure_maps_to_zero_to_one() {
        assert_eq!(normalized(0., 0., 2048.), 0.);
        assert_eq!(normalized(1024., 0., 2048.), 0.5);
        assert_eq!(normalized(4096., 0., 2048.), 1.);
        assert_eq!(
            normalized(5., 3., 3.),
            1.,
            "a broken range is full pressure"
        );
    }

    #[test]
    fn the_eraser_device_is_known_by_its_name() {
        assert!(is_eraser(b"Wacom Intuos Pro M Pen eraser"));
        assert!(!is_eraser(b"Wacom Intuos Pro M Pen stylus"));
    }

    #[test]
    fn the_device_that_moved_last_is_the_one_in_use() {
        let pen = Pen {
            valuator: 2,
            min: 0.,
            max: 1.,
            eraser: false,
        };
        let start = PenNow::default();
        let after_pen = moved(start, Some(pen), Some(0.4));
        assert!(after_pen.active);
        assert_eq!(after_pen.pressure, 0.4);
        let hover = moved(after_pen, Some(pen), None);
        assert_eq!(hover.pressure, 0.4, "motion without pressure keeps it");
        let mouse = moved(
            PenNow {
                contact: true,
                ..hover
            },
            None,
            None,
        );
        assert!(!mouse.active && !mouse.contact);
    }
}
