//! Helper programs started without a console window of their own.
//!
//! Operandi's Windows release build has no console (the app's main.rs,
//! files/windows_console.rs). Windows then gives every console program it
//! starts (a kit's helper, ffmpeg, `cmd /C ver`) a fresh black console
//! window that flashes up, or stays up for a whole render. Starting them
//! with `CREATE_NO_WINDOW` keeps them out of sight; their output still
//! reaches Operandi through the pipes and files it already reads. Elsewhere
//! this does nothing.

use std::process::Command;

/// Starts `command` without a console window on Windows; returns it for
/// chaining.
pub fn no_console_window(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// Win32 `CREATE_NO_WINDOW` process creation flag.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}
