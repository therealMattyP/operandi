//! The pointer shows what a view navigation drag does (Leo, 2026-11-28):
//! while the view is orbited, panned, zoomed, rolled or looked around, the
//! system pointer takes the shape for it ([`icon`]): a hand for orbit, a
//! four-way cross for pan, a magnifier for zoom and so on. Until 2026-12-01
//! Operandi hid the pointer and drew its own signs in the frame, which
//! trailed the mouse.
//!
//! #1144 (spec NC-20..31): the shapes are Operandi's own orbit, pan and
//! zoom pointers (`input_devices/nav_pointer.rs`), still drawn by the
//! computer (egui-winit's `operandi_cursor`); the egui icons below stay as
//! the fallback where a custom pointer can't be made.
use super::input::NavigationKind;

/// The sign a left drag would start with `mods` held, shown while the
/// pointer waits over the view with no button down (#238): holding Alt
/// shows the orbit sign before the click, Alt+Shift pan and Alt+Ctrl zoom
/// (per the navigation preset). No keys, no sign: the plain pointer stays.
pub(crate) fn waiting(
    preset: crate::preferences::NavigationPreset,
    mods: eframe::egui::Modifiers,
    button_down: bool,
) -> Option<NavigationKind> {
    if button_down || mods.is_none() {
        return None;
    }
    preset.navigation(eframe::egui::PointerButton::Primary, mods)
}

/// Shows `kind`'s navigation pointer this frame (`nav_pointer::show`),
/// with the egui icon as the fallback.
pub(crate) fn show(ctx: &eframe::egui::Context, kind: NavigationKind, dragging: bool) {
    crate::input_devices::nav_pointer::show(ctx, kind, icon(kind, dragging));
}

/// The system pointer `kind` shows: the computer draws it, so it keeps
/// up with the mouse. A sign drawn in the frame followed a frame or two
/// late, which read as a lag on every click (Leo, 2026-12-01, worse on a
/// 60 Hz screen); a test build with the system pointer felt "sehr gut".
pub(crate) fn icon(kind: NavigationKind, dragging: bool) -> eframe::egui::CursorIcon {
    use eframe::egui::CursorIcon;
    match kind {
        NavigationKind::Orbit | NavigationKind::Roll | NavigationKind::Look => {
            if dragging {
                CursorIcon::Grabbing
            } else {
                CursorIcon::Grab
            }
        }
        NavigationKind::Pan => CursorIcon::Move,
        NavigationKind::PanVertical => CursorIcon::ResizeVertical,
        NavigationKind::Zoom => CursorIcon::ZoomIn,
        NavigationKind::BoxZoom => CursorIcon::Crosshair,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #238: holding the keys over the view shows the sign before a click.
    #[test]
    fn held_keys_show_the_sign_before_the_click() {
        use crate::preferences::NavigationPreset;
        use eframe::egui::Modifiers;
        let p = NavigationPreset::Operandi;
        let alt = Modifiers::ALT;
        let ctrl = Modifiers::CTRL;
        assert_eq!(waiting(p, alt, false), Some(NavigationKind::Orbit));
        assert_eq!(
            waiting(p, alt | Modifiers::SHIFT, false),
            Some(NavigationKind::Pan)
        );
        assert_eq!(waiting(p, alt | ctrl, false), Some(NavigationKind::Zoom));
        // Alt+Cmd (macOS) orbits with momentum (orbit_throw.rs).
        assert_eq!(
            waiting(p, alt | Modifiers::MAC_CMD, false),
            Some(NavigationKind::Orbit)
        );
        assert_eq!(waiting(p, Modifiers::NONE, false), None, "no keys");
        assert_eq!(waiting(p, Modifiers::SHIFT, false), None, "Shift selects");
        assert_eq!(waiting(p, alt, true), None, "a button down is a drag");
        // Blender's preset needs the middle button: no sign on keys alone.
        assert_eq!(waiting(NavigationPreset::Blender, alt, false), None);
        assert_eq!(
            waiting(NavigationPreset::Maya, alt, false),
            Some(NavigationKind::Orbit)
        );
    }

    #[test]
    fn every_kind_has_a_system_pointer_and_a_drag_closes_the_hand() {
        use eframe::egui::CursorIcon;
        for kind in [
            NavigationKind::Orbit,
            NavigationKind::Pan,
            NavigationKind::Zoom,
            NavigationKind::Roll,
            NavigationKind::Look,
            NavigationKind::PanVertical,
            NavigationKind::BoxZoom,
        ] {
            for dragging in [false, true] {
                let icon = icon(kind, dragging);
                assert!(
                    !matches!(icon, CursorIcon::None | CursorIcon::Default),
                    "{kind:?}: the pointer says what the drag does"
                );
            }
        }
        assert_eq!(icon(NavigationKind::Orbit, false), CursorIcon::Grab);
        assert_eq!(icon(NavigationKind::Orbit, true), CursorIcon::Grabbing);
        assert_ne!(
            icon(NavigationKind::Pan, true),
            icon(NavigationKind::Zoom, true)
        );
    }
}
