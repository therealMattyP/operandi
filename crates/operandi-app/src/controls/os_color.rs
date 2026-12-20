//! Preferences > Defaults > Application > Use OS Color Picker for the
//! shared colour field (colour_field.rs). On (the default since #1513,
//! Jason 2026-12-16), a click opens the system colour picker: the macOS
//! Colors panel, which the field follows while it stays open, or the
//! Windows colour dialog (modal). Off, and on Linux, it opens Operandi's
//! own picker, which also handles values above 1 (HDR).
use eframe::egui::Id;
use std::cell::Cell;

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    /// The swatch the system panel is open for.
    static OWNER: Cell<Option<Id>> = const { Cell::new(None) };
    /// Windows: the colour the modal dialog picked for a field, until the
    /// field takes it.
    static PENDING: Cell<Option<(Id, [f64; 3])>> = const { Cell::new(None) };
    /// Preferences > Rendering > Affect System Color Dialog (RP-06).
    static AFFECT: Cell<bool> = const { Cell::new(true) };
}

/// RP-06 (render-prefs-2026-12-16): On (the default), the system dialog
/// gets and gives display (sRGB) values; Off, the raw linear numbers.
pub fn set_affect_dialog(on: bool) {
    AFFECT.with(|c| c.set(on));
}

/// A linear channel as the system dialog shows it (clipped to 0..1: the
/// system pickers stop at 1).
fn to_dialog(c: f64) -> f32 {
    let c = c.clamp(0., 1.);
    if AFFECT.with(Cell::get) {
        operandi_core::colour_math::linear_to_srgb(c) as f32
    } else {
        c as f32
    }
}

/// A channel the system dialog picked, back to linear.
fn from_dialog(c: f32) -> f64 {
    if AFFECT.with(Cell::get) {
        operandi_core::colour_math::srgb_to_linear(f64::from(c))
    } else {
        f64::from(c)
    }
}

pub fn set_enabled(on: bool) {
    ENABLED.with(|c| c.set(on));
    if !on && OWNER.with(|o| o.take()).is_some() {
        color_panel::close();
    }
}
fn enabled() -> bool {
    ENABLED.with(Cell::get) && system_dialog_available()
}

/// The shared colour field's click with the preference on: open the system
/// panel for field `owner` on linear `rgb`. False (nothing opened) when the
/// preference is off, so the field opens its own picker.
pub(crate) fn open_system_for(owner: Id, rgb: [f64; 3]) -> bool {
    // A colour brighter than white (HDR) opens Operandi's own picker: the
    // system pickers stop at 1 and would clip it (#1513).
    if !enabled() || rgb.iter().any(|c| *c > 1.) {
        return false;
    }
    if cfg!(target_os = "windows") {
        // Modal: the pick (if any) waits for the field's next
        // `follow_system`.
        if let SystemDialog::Picked(c) = open_dialog_for(owner, rgb) {
            PENDING.with(|p| p.set(Some((owner, c))));
        }
        return true;
    }
    let srgb = rgb.map(to_dialog);
    if color_panel::open(srgb) {
        OWNER.with(|o| o.set(Some(owner)));
        true
    } else {
        false
    }
}

/// What opening the system colour dialog from the picker's swatch did
/// (#1513, CS-01/02).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SystemDialog {
    /// macOS: the floating panel is open; the field follows it
    /// (`follow_system`) while it stays open (PROVISIONAL CSQ-2).
    Following,
    /// Windows: the modal dialog closed on this colour (linear).
    Picked([f64; 3]),
    /// Windows: the dialog was cancelled; nothing changes.
    Cancelled,
    /// No system dialog on this platform (Linux).
    Unavailable,
}

/// Whether this platform has a system colour dialog to open (CS-01).
pub(crate) const fn system_dialog_available() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}

/// CS-01: the Colour Picker's main swatch was clicked: open the system
/// colour dialog on linear `rgb` for field `owner`, whatever the Use OS
/// Color Picker preference says (that one is about fields).
pub(crate) fn open_dialog_for(owner: Id, rgb: [f64; 3]) -> SystemDialog {
    let srgb = rgb.map(to_dialog);
    if cfg!(target_os = "windows") {
        return match windows_dialog::choose(srgb) {
            Some(Some(picked)) => SystemDialog::Picked(picked.map(from_dialog)),
            Some(None) => SystemDialog::Cancelled,
            None => SystemDialog::Unavailable,
        };
    }
    if color_panel::open(srgb) {
        OWNER.with(|o| o.set(Some(owner)));
        SystemDialog::Following
    } else {
        SystemDialog::Unavailable
    }
}

/// Whether the system panel is open for `owner`.
pub(crate) fn system_open_for(owner: Id) -> bool {
    OWNER.with(Cell::get) == Some(owner)
}

/// While the system panel is open for `owner`: its colour (linear) when it
/// differs from `rgb`.
pub(crate) fn follow_system(owner: Id, rgb: [f64; 3]) -> Option<[f64; 3]> {
    if let Some((id, picked)) = PENDING.with(Cell::get)
        && id == owner
    {
        PENDING.with(|p| p.set(None));
        return (picked != rgb).then_some(picked);
    }
    if OWNER.with(Cell::get) != Some(owner) {
        return None;
    }
    match color_panel::poll() {
        Some(picked) => {
            let linear = picked.map(from_dialog);
            let now = rgb.map(to_dialog);
            picked
                .iter()
                .zip(now)
                .any(|(&p, n)| (p - n).abs() > 1. / 512.)
                .then_some(linear)
        }
        None => {
            OWNER.with(|o| o.set(None));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_panel_opens_only_with_the_preference() {
        let owner = Id::new("field");
        set_enabled(false);
        assert!(!enabled());
        assert!(!open_system_for(owner, [0.5; 3]));
        assert!(!system_open_for(owner));
        assert_eq!(follow_system(owner, [0.5; 3]), None);
        set_enabled(true);
        assert_eq!(enabled(), system_dialog_available());
        set_enabled(false);
    }

    /// RP-06: On hands the dialog display (sRGB) values and reads them
    /// back as linear; Off passes the linear numbers straight through.
    #[test]
    fn affect_system_color_dialog_chooses_srgb_or_raw_values() {
        let linear = 0.214_041_14; // sRGB 0.5
        assert!((to_dialog(linear) - 0.5).abs() < 1e-4);
        assert!((from_dialog(0.5) - linear).abs() < 1e-6);
        assert_eq!(to_dialog(2.0), 1.0, "the system pickers stop at 1");
        set_affect_dialog(false);
        assert!((to_dialog(linear) - linear as f32).abs() < 1e-7);
        assert!((from_dialog(0.5) - 0.5).abs() < 1e-7);
        set_affect_dialog(true);
    }
}

/// The system color picker (macOS NSColorPanel), used by Set Material's
/// Color swatch. It is a floating panel, not a modal: the dialog opens it
/// with a starting color and reads the panel's color back every frame while
/// the panel is visible. Colors here are the dialog's values, 0 to 1:
/// sRGB, or linear with Affect System Color Dialog off (RP-06).
#[cfg(target_os = "macos")]
mod color_panel {
    use objc2::rc::Retained;
    use objc2_app_kit::{NSColor, NSColorPanel, NSColorSpace};
    use objc2_foundation::MainThreadMarker;

    fn panel() -> Option<Retained<NSColorPanel>> {
        let mtm = MainThreadMarker::new()?;
        // SAFETY: on the main thread (checked above); the shared panel is
        // owned by AppKit and lives for the process.
        Some(unsafe { NSColorPanel::sharedColorPanel(mtm) })
    }
    fn ns_color(rgb: [f32; 3]) -> Retained<NSColor> {
        let [r, g, b] = rgb.map(|c| c.clamp(0.0, 1.0) as f64);
        // SAFETY: a plain class constructor taking finite components.
        unsafe { NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0) }
    }
    /// Shows the panel with `rgb`. False when there is no main thread.
    pub fn open(rgb: [f32; 3]) -> bool {
        let Some(panel) = panel() else {
            return false;
        };
        // SAFETY: main-thread AppKit calls on the live shared panel with
        // an owned NSColor.
        unsafe {
            panel.setShowsAlpha(false);
            panel.setContinuous(true);
            panel.setColor(&ns_color(rgb));
        }
        panel.orderFront(None);
        true
    }
    /// Moves the panel to `rgb` (after the fields changed) without showing it.
    /// Unused since Set Material moved to the shared form (its colour field
    /// drives the panel itself); kept for the next caller.
    #[allow(dead_code)]
    pub fn set(rgb: [f32; 3]) {
        if let Some(panel) = panel() {
            // SAFETY: as in `open`.
            unsafe { panel.setColor(&ns_color(rgb)) };
        }
    }
    /// The panel's color while it is on screen; `None` once it's closed.
    pub fn poll() -> Option<[f32; 3]> {
        let panel = panel()?;
        if !panel.isVisible() {
            return None;
        }
        // SAFETY: main-thread reads from the live shared panel. The color is
        // converted to sRGB first, since component accessors are only valid
        // for RGB colors; a color that can't convert reads as None.
        unsafe {
            let color = panel.color();
            let srgb = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
            Some(
                [
                    srgb.redComponent(),
                    srgb.greenComponent(),
                    srgb.blueComponent(),
                ]
                .map(|c| c as f32),
            )
        }
    }
    pub fn close() {
        if let Some(panel) = panel()
            && panel.isVisible()
        {
            panel.orderOut(None);
        }
    }
}
/// Other platforms have no native picker hooked up yet; the dialog falls
/// back to egui's own color picker.
#[cfg(not(target_os = "macos"))]
mod color_panel {
    pub fn open(_: [f32; 3]) -> bool {
        false
    }
    #[allow(dead_code)]
    pub fn set(_: [f32; 3]) {}
    pub fn poll() -> Option<[f32; 3]> {
        None
    }
    pub fn close() {}
}

/// The Windows stock colour dialog (comdlg32 `ChooseColorW`), modal (CS-03).
/// Its 16 custom colours are kept for the session, between openings
/// (PROVISIONAL CSQ-1: research Q-1 is open on whether they persist).
#[cfg(target_os = "windows")]
mod windows_dialog {
    use std::cell::Cell;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CC_ANYCOLOR, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    thread_local! {
        static CUSTOM: Cell<[u32; 16]> = const { Cell::new([0x00ff_ffff; 16]) };
    }

    /// `COLORREF` is 0x00bbggrr.
    fn colorref(rgb: [f32; 3]) -> u32 {
        let [r, g, b] = rgb.map(|c| (c.clamp(0., 1.) * 255.).round() as u32);
        r | (g << 8) | (b << 16)
    }

    /// Shows the dialog on sRGB `rgb`: `Some(Some(colour))` when confirmed,
    /// `Some(None)` when cancelled.
    pub fn choose(rgb: [f32; 3]) -> Option<Option<[f32; 3]>> {
        let mut custom = CUSTOM.with(Cell::get);
        let mut dialog = CHOOSECOLORW {
            lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
            // SAFETY: a plain query with no arguments.
            hwndOwner: unsafe { GetForegroundWindow() },
            hInstance: 0,
            rgbResult: colorref(rgb),
            lpCustColors: custom.as_mut_ptr(),
            Flags: CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR,
            lCustData: 0,
            lpfnHook: None,
            lpTemplateName: std::ptr::null(),
        };
        // SAFETY: `dialog` is fully initialised, its size field is set, and
        // `custom` (16 COLORREFs, as the API requires) outlives the call.
        let ok = unsafe { ChooseColorW(&mut dialog) } != 0;
        CUSTOM.with(|c| c.set(custom));
        let c = dialog.rgbResult;
        let channel = |shift: u32| ((c >> shift) & 0xff) as f32 / 255.;
        Some(ok.then(|| [channel(0), channel(8), channel(16)]))
    }
}
#[cfg(not(target_os = "windows"))]
mod windows_dialog {
    pub fn choose(_: [f32; 3]) -> Option<Option<[f32; 3]>> {
        None
    }
}
