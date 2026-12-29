//! This process's own memory, read from the system on every platform
//! (huge-scene guardrails G1, 2026-12-06): what it holds now and the most
//! it has held, plus a watcher that catches the peak of a short action.
//!
//! "Now" is the figure that runs out first on each system:
//! - Windows: commit charge (`PrivateUsage`), which the commit limit caps
//!   (an import of a 47-million-triangle bike stopped there, 12-06);
//! - macOS: the physical footprint, compressed memory included (what
//!   Activity Monitor and the system's memory pressure count);
//! - Linux: resident memory (`VmRSS`).
//!
//! The probes in tools/perf_big_scenes_tests.rs print these; the memory
//! readout by category (G4) and the out-of-memory notice (G5) use them too.
// The probes use it today; the app itself does from G4 and G5 on.
#![cfg_attr(not(test), allow(dead_code))]
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// One reading, in bytes; 0 where the system doesn't say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    /// What this process holds now (see the module notes for which figure).
    pub now: u64,
    /// The most `now` has been since the process started, as the system
    /// keeps it.
    pub peak: u64,
    /// Pages in physical memory now (working set / resident size).
    pub resident: u64,
}

/// What the system calls the `now` figure, for report lines.
pub const NOW_NAME: &str = if cfg!(target_os = "windows") {
    "commit"
} else if cfg!(target_os = "macos") {
    "footprint"
} else {
    "resident"
};

/// Bytes in a mebibyte, for report lines.
pub const MB: f64 = (1u64 << 20) as f64;

#[cfg(target_os = "windows")]
pub fn read() -> Reading {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut counters = PROCESS_MEMORY_COUNTERS_EX {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        PageFaultCount: 0,
        PeakWorkingSetSize: 0,
        WorkingSetSize: 0,
        QuotaPeakPagedPoolUsage: 0,
        QuotaPagedPoolUsage: 0,
        QuotaPeakNonPagedPoolUsage: 0,
        QuotaNonPagedPoolUsage: 0,
        PagefileUsage: 0,
        PeakPagefileUsage: 0,
        PrivateUsage: 0,
    };
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle that needs no
    // closing; the struct is ours, `cb` gives its true size, and the call
    // only writes into it. The EX form starts with the plain one, which is
    // the pointer type the call is declared with.
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            std::ptr::from_mut(&mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            counters.cb,
        )
    };
    if ok == 0 {
        return Reading::default();
    }
    Reading {
        now: counters.PrivateUsage as u64,
        // PeakPagefileUsage is the peak commit charge.
        peak: counters.PeakPagefileUsage as u64,
        resident: counters.WorkingSetSize as u64,
    }
}

#[cfg(target_os = "macos")]
pub fn read() -> Reading {
    // SAFETY: the struct is plain data, zero is a valid value for all of
    // it, and `proc_pid_rusage` with RUSAGE_INFO_V4 writes exactly one
    // `rusage_info_v4` into it for our own pid.
    let mut info: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        libc::proc_pid_rusage(
            std::process::id() as libc::c_int,
            libc::RUSAGE_INFO_V4,
            std::ptr::from_mut(&mut info).cast::<libc::rusage_info_t>(),
        )
    };
    if ok != 0 {
        return Reading::default();
    }
    Reading {
        now: info.ri_phys_footprint,
        peak: info.ri_lifetime_max_phys_footprint,
        resident: info.ri_resident_size,
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn read() -> Reading {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let kb = |key: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .and_then(|rest| {
                rest.trim()
                    .trim_end_matches("kB")
                    .trim()
                    .parse::<u64>()
                    .ok()
            })
            .map_or(0, |kb| kb * 1024)
    };
    let resident = kb("VmRSS:");
    Reading {
        now: resident,
        peak: kb("VmHWM:"),
        resident,
    }
}

/// How often [`PeakWatch`] reads: short enough to catch a peak that lasts
/// a few frames, and a reading costs microseconds.
const WATCH_EVERY: Duration = Duration::from_millis(10);

/// Catches the highest `now` during an action, which the system's own
/// lifetime peak can't give once an earlier action went higher. A
/// background thread reads every [`WATCH_EVERY`]; it stops when the watch
/// is dropped.
pub struct PeakWatch {
    highest: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl PeakWatch {
    pub fn start() -> Self {
        let highest = Arc::new(AtomicU64::new(read().now));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (highest, stop) = (highest.clone(), stop.clone());
            std::thread::Builder::new()
                .name("peak-memory-watch".into())
                .spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        highest.fetch_max(read().now, Ordering::Relaxed);
                        std::thread::sleep(WATCH_EVERY);
                    }
                })
                .ok()
        };
        Self {
            highest,
            stop,
            thread,
        }
    }

    /// The highest `now` since the watch started or the last `take`; the
    /// next span starts from the current reading.
    pub fn take(&self) -> u64 {
        let now = read().now;
        self.highest.swap(now, Ordering::Relaxed).max(now)
    }
}

impl Drop for PeakWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The graphics card and how it's driven, for every result line: the same
/// numbers mean different things on different cards and drivers.
pub fn card_description(info: &egui_wgpu::wgpu::AdapterInfo) -> String {
    let clean = |s: &str| s.trim().replace(' ', "_");
    format!(
        "card={} driver={} driver_info={} backend={:?} kind={:?}",
        clean(&info.name),
        clean(&info.driver),
        clean(&info.driver_info),
        info.backend,
        info.device_type
    )
}

/// How long the helper waits before handing memory back, so the frees of
/// one round of packing are all in.
#[cfg(target_os = "windows")]
const GIVE_BACK_AFTER: Duration = Duration::from_millis(200);

/// Hands memory freed a moment ago back to the system now, from a helper
/// thread; unless `OPERANDI_GIVE_BACK=0`. The Windows allocator does that
/// by itself about four seconds after a free, inside whichever call next
/// frees a large block, on that call's thread: after the idle packer let
/// go of 600 MB of open meshes, that was one 45 to 50 ms pause in a later
/// frame of the main thread (scene b on the Windows box, 2026-12-23:
/// first edit's longest frame 49 -> 67 to 86 ms, in a different step of
/// the frame each run). Elsewhere the system's allocator needs no help.
pub fn give_back_freed() {
    #[cfg(target_os = "windows")]
    {
        static BUSY: AtomicBool = AtomicBool::new(false);
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let on = *ON.get_or_init(|| std::env::var("OPERANDI_GIVE_BACK").map_or(true, |v| v != "0"));
        if !on || BUSY.swap(true, Ordering::AcqRel) {
            return;
        }
        std::thread::spawn(|| {
            std::thread::sleep(GIVE_BACK_AFTER);
            // SAFETY: mimalloc's own call (the app's allocator on Windows,
            // main.rs `GLOBAL`); it takes no pointers and may be called
            // from any thread.
            unsafe { mi_collect(true) };
            BUSY.store(false, Ordering::Release);
        });
    }
}

#[cfg(target_os = "windows")]
unsafe extern "C" {
    /// mimalloc: frees what this thread holds spare and, forced, hands
    /// every freed range back to the system at once.
    fn mi_collect(force: bool);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_process_on_every_platform() {
        let r = read();
        // A test program holds more than 1 MB and less than 1 TB.
        assert!(r.now > 1 << 20 && r.now < 1 << 40, "{r:?}");
        assert!(r.peak >= r.now / 2, "the peak is at least about now: {r:?}");
        assert!(r.resident > 0, "{r:?}");
    }

    #[test]
    fn the_watch_catches_a_short_peak() {
        let watch = PeakWatch::start();
        // 256 MB, filled so it counts, held for a few readings, then gone
        // before `take`: only the watch saw it.
        let block = vec![1u8; 256 << 20];
        let held = read().now;
        std::thread::sleep(WATCH_EVERY * 5);
        std::hint::black_box(&block);
        drop(block);
        let peak = watch.take();
        // Other tests running at once move the figure a little.
        assert!(
            peak >= held - held / 10,
            "peak {peak} should be about the {held} held with the block"
        );
    }
}
