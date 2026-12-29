//! Alt+Space and Alt+Shift+Space reach Operandi on Windows instead of
//! opening the window menu (Restore, Move, Size..., #2597).
//!
//! Windows opens that menu on the *character* it makes from the key press,
//! not on the press itself. So for this one press the event loop skips the
//! step that makes the character (`TranslateMessage`) and hands the press
//! straight to the window. The character can't just be thrown away later:
//! winit would keep waiting for it and never report the key.
//!
//! Only messages to Operandi's own windows pass here, so other apps keep
//! their Alt+Space. Alt+F4, Alt+Tab and the Windows key are untouched, and
//! a right-click on the title bar still opens the window menu.

/// `WM_SYSKEYDOWN`: a key pressed while Alt is held (without Ctrl).
#[cfg(any(target_os = "windows", test))]
const ALT_KEY_DOWN: u32 = 0x0104;
/// `VK_SPACE`.
#[cfg(any(target_os = "windows", test))]
const SPACE: usize = 0x20;

/// Whether this window message is the press Windows answers with the
/// window menu: Space with Alt held, with or without Shift.
#[cfg(any(target_os = "windows", test))]
fn opens_window_menu(message: u32, key: usize) -> bool {
    message == ALT_KEY_DOWN && key == SPACE
}

/// The event loop hook that keeps the window menu shut.
#[cfg(target_os = "windows")]
pub(crate) fn hook() -> eframe::EventLoopBuilderHook {
    use egui_winit::winit::platform::windows::EventLoopBuilderExtWindows;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG};
    Box::new(|builder| {
        builder.with_msg_hook(|message| {
            let message = message.cast::<MSG>();
            // SAFETY: winit passes a pointer to the MSG it just took off
            // the queue, valid and not changed during this call.
            let (kind, key) = unsafe { ((*message).message, (*message).wParam) };
            if !opens_window_menu(kind, key) {
                return false;
            }
            // SAFETY: the same MSG, on the thread that took it off the
            // queue, dispatched once: true tells winit it is handled.
            unsafe { DispatchMessageW(message) };
            true
        });
    })
}

/// Elsewhere there is nothing to hook.
#[cfg(not(target_os = "windows"))]
pub(crate) fn hook() -> eframe::EventLoopBuilderHook {
    Box::new(|_| {})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_alt_space_is_kept_from_windows() {
        const KEY_DOWN: u32 = 0x0100;
        const ALT_KEY_UP: u32 = 0x0105;
        const F4: usize = 0x73;
        const TAB: usize = 0x09;
        assert!(opens_window_menu(ALT_KEY_DOWN, SPACE));
        assert!(!opens_window_menu(KEY_DOWN, SPACE), "Space alone types");
        assert!(!opens_window_menu(ALT_KEY_UP, SPACE));
        assert!(!opens_window_menu(ALT_KEY_DOWN, F4), "Alt+F4 still closes");
        assert!(!opens_window_menu(ALT_KEY_DOWN, TAB));
    }
}
