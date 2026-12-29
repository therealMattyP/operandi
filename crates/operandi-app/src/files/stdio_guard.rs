//! Keeps the app alive when whoever started it stops reading its output.
//!
//! A desktop launcher (seen on Omarchy) can start Operandi with stdout and
//! stderr connected to a pipe and then close its end. Every later
//! `println!`/`eprintln!` then fails with "Broken pipe", and those macros
//! panic on failure, so the first log line at startup crashed the app.
//! There are hundreds of prints across the crates (and Cycles' C++ prints
//! too), so instead of changing each one, a pipe or socket on stdout/stderr
//! is swapped for a pipe the app owns. A small thread passes the output on
//! to the original and quietly drops it once nobody is listening, so the
//! app's own writes never fail. Terminals, files and /dev/null are left as
//! they are: they don't break this way.

/// Swaps a pipe or socket on stdout/stderr for one the app owns. Call once,
/// early, and only for the GUI app: helper modes that talk over stdio
/// (the MCP helper, kit workers) must keep their real streams.
pub(crate) fn protect_stdout_and_stderr() {
    #[cfg(unix)]
    for fd in [libc::STDOUT_FILENO, libc::STDERR_FILENO] {
        unix::protect(fd);
    }
}

#[cfg(unix)]
pub(crate) mod unix {
    use std::fs::File;
    use std::io::{ErrorKind, Read, Write};
    use std::os::fd::{FromRawFd, RawFd};

    /// Read size of the forwarding thread; output is small text lines.
    const FORWARD_CHUNK: usize = 8192;

    /// True when `fd` is a pipe or socket, the kinds whose reader can go away.
    fn can_lose_its_reader(fd: RawFd) -> bool {
        // SAFETY: fstat only fills the zeroed struct we own.
        let mut info: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstat(fd, &mut info) } != 0 {
            return false;
        }
        let kind = info.st_mode & libc::S_IFMT;
        kind == libc::S_IFIFO || kind == libc::S_IFSOCK
    }

    /// Keeps the descriptor out of programs the app starts.
    fn close_on_exec(fd: RawFd) {
        // SAFETY: plain flag change on a descriptor we own.
        unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
    }

    fn close(fd: RawFd) {
        // SAFETY: closes a descriptor this module opened and still owns.
        unsafe { libc::close(fd) };
    }

    /// Puts an app-owned pipe in place of `fd` when `fd` is a pipe or
    /// socket. Returns true when it did. On any failure `fd` is left as it
    /// was.
    pub(crate) fn protect(fd: RawFd) -> bool {
        if !can_lose_its_reader(fd) {
            return false;
        }
        // SAFETY: dup/pipe/dup2 on descriptors this process owns; every
        // error path closes what was opened and leaves `fd` untouched.
        let original = unsafe { libc::dup(fd) };
        if original < 0 {
            return false;
        }
        let mut ends = [0 as RawFd; 2];
        if unsafe { libc::pipe(ends.as_mut_ptr()) } != 0 {
            close(original);
            return false;
        }
        let [read_end, write_end] = ends;
        for owned in [original, read_end, write_end] {
            close_on_exec(owned);
        }
        // SAFETY: both are open descriptors; `File` takes sole ownership of
        // each, so they close exactly once.
        let (reader, writer) =
            unsafe { (File::from_raw_fd(read_end), File::from_raw_fd(original)) };
        let started = std::thread::Builder::new()
            .name("stdio-forward".into())
            .spawn(move || forward(reader, writer));
        if started.is_err() {
            close(write_end);
            return false;
        }
        // dup2 clears close-on-exec on `fd`, so programs the app starts
        // still inherit stdout/stderr (now the app's pipe).
        let swapped = unsafe { libc::dup2(write_end, fd) } >= 0;
        close(write_end);
        swapped
    }

    /// Copies everything from `from` to `to` until `from` closes. Once `to`
    /// fails (its reader went away) the output is read and dropped, so the
    /// writers never block or fail.
    pub(crate) fn forward(mut from: impl Read, mut to: impl Write) {
        let mut chunk = [0u8; FORWARD_CHUNK];
        let mut listening = true;
        loop {
            match from.read(&mut chunk) {
                Ok(0) => return,
                Ok(n) => {
                    if listening && to.write_all(&chunk[..n]).is_err() {
                        listening = false;
                    }
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::unix::{forward, protect};
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::fd::{AsRawFd, FromRawFd, RawFd};

    fn pipe() -> (File, File) {
        let mut ends = [0 as RawFd; 2];
        assert_eq!(unsafe { libc::pipe(ends.as_mut_ptr()) }, 0);
        unsafe { (File::from_raw_fd(ends[0]), File::from_raw_fd(ends[1])) }
    }

    #[test]
    fn writes_survive_a_pipe_whose_reader_has_gone() {
        let (reader, mut writer) = pipe();
        drop(reader);
        let unprotected = writer.write_all(b"before\n").unwrap_err();
        assert_eq!(unprotected.kind(), std::io::ErrorKind::BrokenPipe);

        assert!(protect(writer.as_raw_fd()));
        for _ in 0..1000 {
            writer
                .write_all(b"log line after the reader left\n")
                .unwrap();
        }
    }

    #[test]
    fn output_still_reaches_a_reader_that_is_listening() {
        let (mut reader, mut writer) = pipe();
        assert!(protect(writer.as_raw_fd()));
        writer.write_all(b"GPU picked: Vulkan\n").unwrap();
        drop(writer);
        let mut got = String::new();
        reader.read_to_string(&mut got).unwrap();
        assert_eq!(got, "GPU picked: Vulkan\n");
    }

    #[test]
    fn files_are_left_alone() {
        let file = tempfile_in_target();
        assert!(!protect(file.as_raw_fd()));
    }

    #[test]
    fn forwarding_keeps_draining_after_the_target_fails() {
        struct Gone;
        impl Write for Gone {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let input = vec![b'x'; 100_000];
        let mut source = input.as_slice();
        forward(&mut source, Gone);
        assert!(
            source.is_empty(),
            "all output read even with nobody listening"
        );
    }

    fn tempfile_in_target() -> File {
        let path =
            std::env::temp_dir().join(format!("operandi-stdio-guard-{}", std::process::id()));
        let file = File::create(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        file
    }
}
