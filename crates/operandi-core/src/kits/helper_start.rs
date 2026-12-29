//! Starting a kit's helper program, when its file is still held open.
//!
//! Linux refuses to run a program while anyone has its file open for
//! writing ("Text file busy"). Copying a kit into place opens it, and a
//! program that another thread starts at that moment holds on to the same
//! open file until it is running itself, a few milliseconds later. So a
//! helper that was only just installed can be refused once although
//! nothing is wrong with it.

use std::io::{ErrorKind, Result};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// How long a busy program file is tried again before the error is shown.
const BUSY_WAIT: Duration = Duration::from_secs(2);
/// The pause between two tries.
const BUSY_PAUSE: Duration = Duration::from_millis(10);

pub trait StartHelper {
    /// `spawn`, but a program file that is busy is tried again for a
    /// moment. Every other error comes back at once.
    fn start_helper(&mut self) -> Result<Child>;
}

impl StartHelper for Command {
    fn start_helper(&mut self) -> Result<Child> {
        let started = Instant::now();
        loop {
            match self.spawn() {
                Err(e)
                    if e.kind() == ErrorKind::ExecutableFileBusy
                        && started.elapsed() < BUSY_WAIT =>
                {
                    std::thread::sleep(BUSY_PAUSE);
                }
                result => return result,
            }
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_helper_still_being_written_starts_once_it_is_free() {
        let dir = std::env::temp_dir().join(format!("operandi-busy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let helper = dir.join("helper");
        std::fs::write(&helper, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let open = std::fs::OpenOptions::new()
            .append(true)
            .open(&helper)
            .unwrap();
        let busy = Command::new(&helper).spawn().unwrap_err();
        assert_eq!(busy.kind(), ErrorKind::ExecutableFileBusy);
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(open);
        });
        let mut child = Command::new(&helper).start_helper().unwrap();
        assert!(child.wait().unwrap().success());
        writer.join().unwrap();
        // A missing program is an error straight away.
        let missing = Command::new(dir.join("none")).start_helper().unwrap_err();
        assert_eq!(missing.kind(), ErrorKind::NotFound);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
