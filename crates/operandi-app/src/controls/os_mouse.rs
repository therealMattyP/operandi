//! Where the mouse is on screen, asked of the system (macOS, Windows) rather than
//! taken from a window's last pointer event.
/// Where the mouse is now, in screen points from the primary screen's
/// top-left (the frame winit and egui give window positions in). Read from
/// the system rather than a window's last pointer event, so it is right
/// even when another of our windows has the keyboard.
#[cfg(target_os = "macos")]
pub fn mouse_location() -> Option<[f32; 2]> {
    use objc2_app_kit::{NSEvent, NSScreen};
    use objc2_foundation::MainThreadMarker;
    let mtm = MainThreadMarker::new()?;
    // AppKit's screen frame has its origin at the primary screen's
    // bottom-left with y up; the primary screen is the first one.
    let primary = NSScreen::screens(mtm).first_retained()?.frame();
    // SAFETY: +[NSEvent mouseLocation] takes no arguments and returns a
    // plain NSPoint; called on the main thread.
    let p = unsafe { NSEvent::mouseLocation() };
    Some([
        p.x as f32,
        (primary.origin.y + primary.size.height - p.y) as f32,
    ])
}
/// Windows: the cursor in physical pixels, divided by the scale of the
/// monitor it is on, which is the frame egui gives a window's position in
/// there (#1199: a file dropped from Explorer arrives with no pointer
/// event, so the drop point has to be asked of the system).
#[cfg(target_os = "windows")]
pub fn mouse_location() -> Option<[f32; 2]> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    // The DPI Windows calls 100 % scale.
    const BASE_DPI: f32 = 96.;
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: GetCursorPos writes one POINT through a valid pointer to a
    // local; it returns 0 on failure, when `p` is not used.
    if unsafe { GetCursorPos(&mut p) } == 0 {
        return None;
    }
    // SAFETY: MonitorFromPoint takes the point by value; with
    // MONITOR_DEFAULTTONEAREST it always returns a monitor handle.
    let monitor = unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) };
    let (mut dpi_x, mut dpi_y) = (0_u32, 0_u32);
    // SAFETY: both out pointers are valid locals; on failure (an HRESULT
    // other than 0) the scale falls back to 100 %.
    let ok = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) } == 0;
    let scale = if ok && dpi_x > 0 {
        dpi_x as f32 / BASE_DPI
    } else {
        1.
    };
    Some([p.x as f32 / scale, p.y as f32 / scale])
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn mouse_location() -> Option<[f32; 2]> {
    None
}
