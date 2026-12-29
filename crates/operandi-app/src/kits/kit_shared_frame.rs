//! A kit view's picture from shared memory (`shared` on a `[[view]]`,
//! docs/KITS.md "Shared frames"): a renderer writes each frame into a
//! mapped file, Operandi samples only as much of it as the view shows. An
//! 8K frame is 133 MB; read through a file and uploaded whole it took a
//! good part of a second, sampled to the view's own pixels it is a few
//! megabytes (Leo, 2026-12-17: 8K must stay smooth in the render view).
//!
//! The file, little-endian: a 64-byte header (`OPKF`, version 1 as u32,
//! the frame count `seq` as u64 at 8, the slot holding that frame as u32
//! at 16, each slot's pixel capacity in bytes as u64 at 24), then two
//! slots, each a 32-byte slot header (width, height, flags as u32 at 0, 4
//! and 8, bit 0 of flags for rows stored bottom first; the slot's own
//! `seq` as u64 at 16) and then up to the capacity of 8-bit RGBA pixels.
//! The writer fills the slot the header doesn't name (pixels, then its
//! slot header), then names it and counts up `seq`; so the slot read was
//! finished and is only written again two frames later, which the reader
//! checks after copying. The writer never shortens the file in place:
//! a bigger frame goes into a new file renamed over this one.
use eframe::egui;
use operandi_files::shared::SharedFile;

pub(crate) const MAGIC: &[u8; 4] = b"OPKF";
pub(crate) const VERSION: u32 = 1;
pub(crate) const HEADER: usize = 64;
pub(crate) const SLOT_HEADER: usize = 32;
/// Bit 0 of a slot's flags: rows bottom first (Octane's buffer).
pub(crate) const BOTTOM_UP: u32 = 1;

/// The frame a shared file holds now: where its pixels start and how
/// they lie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    pub seq: u64,
    pub width: usize,
    pub height: usize,
    pub bottom_up: bool,
    pub pixels: usize,
}

fn u32_at(f: &SharedFile, at: usize) -> Option<u32> {
    let mut b = [0u8; 4];
    f.copy(at, &mut b).then(|| u32::from_le_bytes(b))
}

fn u64_at(f: &SharedFile, at: usize) -> Option<u64> {
    let mut b = [0u8; 8];
    f.copy(at, &mut b).then(|| u64::from_le_bytes(b))
}

/// The finished frame, or `None` for anything else (another format, no
/// frame yet, a slot being written).
pub(crate) fn current(f: &SharedFile) -> Option<Frame> {
    let mut magic = [0u8; 4];
    if !f.copy(0, &mut magic) || &magic != MAGIC || u32_at(f, 4)? != VERSION {
        return None;
    }
    let seq = u64_at(f, 8)?;
    let slot = u32_at(f, 16)? as usize;
    let capacity = usize::try_from(u64_at(f, 24)?).ok()?;
    if seq == 0 || slot > 1 {
        return None;
    }
    let start = HEADER.checked_add(slot.checked_mul(SLOT_HEADER.checked_add(capacity)?)?)?;
    let width = u32_at(f, start)? as usize;
    let height = u32_at(f, start + 4)? as usize;
    let flags = u32_at(f, start + 8)?;
    let bytes = width.checked_mul(height)?.checked_mul(4)?;
    let pixels = start + SLOT_HEADER;
    if u64_at(f, start + 16)? != seq
        || width == 0
        || height == 0
        || bytes > capacity
        || pixels.checked_add(bytes)? > f.len()
    {
        return None;
    }
    Some(Frame {
        seq,
        width,
        height,
        bottom_up: flags & BOTTOM_UP != 0,
        pixels,
    })
}

/// True while `frame`'s slot hasn't been written again since it was read.
pub(crate) fn still_whole(f: &SharedFile, frame: &Frame) -> bool {
    u64_at(f, 8).is_some_and(|seq| seq < frame.seq + 2)
}

/// `part` of the frame (fractions of it, from its top left) as a picture
/// of `out` pixels; each pixel the mean of 2 x 2 samples over its share
/// of the frame. Only the two source rows an output row samples are
/// copied out, so the work follows the pixels shown, not the frame's
/// size; rows go to every core (an 8K frame to 1600 x 900: about 20 ms
/// on one 4-core test machine).
pub(crate) fn sample(
    f: &SharedFile,
    frame: &Frame,
    part: egui::Rect,
    out: [usize; 2],
) -> egui::ColorImage {
    use rayon::prelude::*;
    let (w, h) = (frame.width as f32, frame.height as f32);
    let [ow, oh] = [out[0].max(1), out[1].max(1)];
    let x0 = part.min.x.clamp(0., 1.) * w;
    let y0 = part.min.y.clamp(0., 1.) * h;
    let sx = (part.width().clamp(0., 1.) * w) / ow as f32;
    let sy = (part.height().clamp(0., 1.) * h) / oh as f32;
    let at = |v: f32, n: usize| (v.max(0.) as usize).min(n - 1);
    let xs: Vec<[usize; 2]> = (0..ow)
        .map(|i| {
            [
                at(x0 + (i as f32 + 0.25) * sx, frame.width),
                at(x0 + (i as f32 + 0.75) * sx, frame.width),
            ]
        })
        .collect();
    // the columns sampled lie in first..=last: copy only those
    let first = xs.first().map_or(0, |x| x[0]);
    let last = xs.last().map_or(0, |x| x[1]);
    let span = (last + 1 - first) * 4;
    let mut pixels = vec![egui::Color32::TRANSPARENT; ow * oh];
    pixels.par_chunks_mut(ow).enumerate().for_each(|(j, line)| {
        let mut rows = [vec![0u8; span], vec![0u8; span]];
        for (k, row) in rows.iter_mut().enumerate() {
            let y = at(y0 + (j as f32 + 0.25 + 0.5 * k as f32) * sy, frame.height);
            let stored = if frame.bottom_up {
                frame.height - 1 - y
            } else {
                y
            };
            if !f.copy(frame.pixels + (stored * frame.width + first) * 4, row) {
                row.fill(0);
            }
        }
        for (px, x2) in line.iter_mut().zip(&xs) {
            let mut sum = [0u32; 4];
            for row in &rows {
                for &x in x2 {
                    let o = (x - first) * 4;
                    for (k, s) in sum.iter_mut().enumerate() {
                        *s += u32::from(row[o + k]);
                    }
                }
            }
            let c = |k: usize| ((sum[k] + 2) / 4) as u8;
            *px = egui::Color32::from_rgba_unmultiplied(c(0), c(1), c(2), c(3));
        }
    });
    egui::ColorImage::new([ow, oh], pixels)
}

/// How many pixels to show `part` of a `size` frame with, for a view
/// where that part covers `screen` physical pixels: never more than the
/// frame has there, never more than the graphics card takes.
pub(crate) fn sample_size(
    size: [usize; 2],
    part: egui::Rect,
    screen: egui::Vec2,
    max_side: usize,
) -> [usize; 2] {
    let have = [
        (part.width().clamp(0., 1.) * size[0] as f32).ceil(),
        (part.height().clamp(0., 1.) * size[1] as f32).ceil(),
    ];
    let mut out = [
        screen.x.ceil().min(have[0]).max(1.),
        screen.y.ceil().min(have[1]).max(1.),
    ];
    let side = out[0].max(out[1]);
    if side > max_side as f32 {
        let k = max_side as f32 / side;
        out = [(out[0] * k).max(1.), (out[1] * k).max(1.)];
    }
    [out[0] as usize, out[1] as usize]
}

/// How often a view checks whether the renderer replaced the file (a
/// bigger frame) and polls for the next frame.
const REOPEN_CHECK: std::time::Duration = std::time::Duration::from_millis(500);
const FRAME_POLL: std::time::Duration = std::time::Duration::from_millis(33);

/// The file's identity: its length and which file it is, so a file
/// renamed over it is mapped anew.
fn identity(path: &std::path::Path) -> Option<(u64, u128)> {
    let meta = std::fs::metadata(path).ok()?;
    #[cfg(unix)]
    let which = u128::from(std::os::unix::fs::MetadataExt::ino(&meta));
    #[cfg(not(unix))]
    let which = meta
        .created()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    Some((meta.len(), which))
}

struct Mapped {
    file: SharedFile,
    identity: (u64, u128),
    checked: std::time::Instant,
}

/// What a view shows of a shared frame: which frame, which part of it at
/// how many pixels, and the texture holding that.
struct Shown {
    seq: u64,
    part: egui::Rect,
    out: [usize; 2],
    size: [usize; 2],
    texture: egui::TextureHandle,
}

#[derive(Default)]
struct Shared {
    mapped: Option<Mapped>,
    shown: Option<Shown>,
}

thread_local! {
    static SHARED: std::cell::RefCell<std::collections::HashMap<std::path::PathBuf, Shared>> =
        Default::default();
}

/// The picture a view shows of the shared frame at `path`: the texture,
/// the whole frame's size and the part of it the texture holds. `want`
/// says, for the frame's size, which part the view shows and at how many
/// pixels (`sample_size`). `None` while there is no finished frame.
pub(crate) fn picture(
    ctx: &egui::Context,
    path: &std::path::Path,
    want: impl FnOnce([usize; 2]) -> (egui::Rect, [usize; 2]),
) -> Option<(egui::TextureHandle, [usize; 2], egui::Rect)> {
    ctx.request_repaint_after(FRAME_POLL);
    SHARED.with(|cell| {
        let mut all = cell.borrow_mut();
        let entry = all.entry(path.to_path_buf()).or_default();
        let stale = entry
            .mapped
            .as_ref()
            .is_none_or(|m| m.checked.elapsed() >= REOPEN_CHECK);
        if stale {
            let id = identity(path);
            match (&mut entry.mapped, id) {
                (_, None) => {
                    entry.mapped = None;
                    entry.shown = None;
                }
                (Some(m), Some(id)) if m.identity == id => m.checked = std::time::Instant::now(),
                (_, Some(id)) => {
                    entry.mapped = SharedFile::open(path).ok().map(|file| Mapped {
                        file,
                        identity: id,
                        checked: std::time::Instant::now(),
                    });
                }
            }
        }
        let Some(m) = &entry.mapped else {
            return None;
        };
        let Some(frame) = current(&m.file) else {
            // the writer is between frames: keep what is shown
            return entry
                .shown
                .as_ref()
                .map(|s| (s.texture.clone(), s.size, s.part));
        };
        let size = [frame.width, frame.height];
        let (part, out) = want(size);
        let fresh = entry.shown.as_ref().is_some_and(|s| {
            s.seq == frame.seq && s.size == size && s.out == out && rect_near(s.part, part)
        });
        if !fresh {
            let image = sample(&m.file, &frame, part, out);
            if still_whole(&m.file, &frame) {
                match &mut entry.shown {
                    Some(s) => {
                        s.texture.set(image, egui::TextureOptions::LINEAR);
                        s.seq = frame.seq;
                        s.part = part;
                        s.out = out;
                        s.size = size;
                    }
                    None => {
                        let texture = ctx.load_texture(
                            format!("kit-shared-frame:{}", path.display()),
                            image,
                            egui::TextureOptions::LINEAR,
                        );
                        entry.shown = Some(Shown {
                            seq: frame.seq,
                            part,
                            out,
                            size,
                            texture,
                        });
                    }
                }
            }
        }
        entry
            .shown
            .as_ref()
            .map(|s| (s.texture.clone(), s.size, s.part))
    })
}

fn rect_near(a: egui::Rect, b: egui::Rect) -> bool {
    (a.min - b.min).length() < 1e-5 && (a.max - b.max).length() < 1e-5
}

/// Writes a shared frame file the way a renderer does (tests, and the
/// format's reference): `frames` in turn, each (width, height, RGBA rows
/// bottom first).
#[cfg(test)]
pub(crate) fn write_test_file(
    path: &std::path::Path,
    capacity: usize,
    frames: &[(usize, usize, Vec<u8>)],
) {
    use std::io::{Seek, SeekFrom, Write};
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .unwrap();
    file.set_len((HEADER + 2 * (SLOT_HEADER + capacity)) as u64)
        .unwrap();
    let mut header = vec![0u8; HEADER];
    header[..4].copy_from_slice(MAGIC);
    header[4..8].copy_from_slice(&VERSION.to_le_bytes());
    header[24..32].copy_from_slice(&(capacity as u64).to_le_bytes());
    let mut slot = 1u32;
    for (n, (w, h, rgba)) in frames.iter().enumerate() {
        slot = 1 - slot;
        let seq = n as u64 + 1;
        let start = HEADER + slot as usize * (SLOT_HEADER + capacity);
        let mut sh = vec![0u8; SLOT_HEADER];
        sh[..4].copy_from_slice(&(*w as u32).to_le_bytes());
        sh[4..8].copy_from_slice(&(*h as u32).to_le_bytes());
        sh[8..12].copy_from_slice(&BOTTOM_UP.to_le_bytes());
        sh[16..24].copy_from_slice(&seq.to_le_bytes());
        file.seek(SeekFrom::Start((start + SLOT_HEADER) as u64))
            .unwrap();
        file.write_all(rgba).unwrap();
        file.seek(SeekFrom::Start(start as u64)).unwrap();
        file.write_all(&sh).unwrap();
        header[8..16].copy_from_slice(&seq.to_le_bytes());
        header[16..20].copy_from_slice(&slot.to_le_bytes());
        file.seek(SeekFrom::Start(0)).unwrap();
        file.write_all(&header).unwrap();
    }
    file.sync_all().unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "operandi-shared-frame-{tag}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("frame.shm")
    }

    /// 4 x 2, bottom row first: bottom red, green, blue, white; top all
    /// grey 100.
    fn frame_4x2(bottom: [u8; 3]) -> Vec<u8> {
        let mut v = Vec::new();
        for c in [bottom, [0, 255, 0], [0, 0, 255], [255, 255, 255]] {
            v.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
        for _ in 0..4 {
            v.extend_from_slice(&[100, 100, 100, 255]);
        }
        v
    }

    #[test]
    fn the_newest_finished_frame_is_read_top_row_first() {
        let path = temp("read");
        write_test_file(
            &path,
            64,
            &[(4, 2, frame_4x2([255, 0, 0])), (4, 2, frame_4x2([9, 9, 9]))],
        );
        let f = SharedFile::open(&path).unwrap();
        let frame = current(&f).expect("a frame");
        assert_eq!(
            (frame.seq, frame.width, frame.height, frame.bottom_up),
            (2, 4, 2, true)
        );
        let full = egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.));
        let img = sample(&f, &frame, full, [4, 2]);
        assert_eq!(
            img.pixels[0],
            egui::Color32::from_rgb(100, 100, 100),
            "top left is the top row"
        );
        assert_eq!(
            img.pixels[4],
            egui::Color32::from_rgb(9, 9, 9),
            "bottom left: the second frame"
        );
        assert!(still_whole(&f, &frame));
        // the right half's bottom row only
        let part = egui::Rect::from_min_max(egui::pos2(0.5, 0.5), egui::pos2(1., 1.));
        let img = sample(&f, &frame, part, [2, 1]);
        assert_eq!(img.pixels[0], egui::Color32::from_rgb(0, 0, 255));
        assert_eq!(img.pixels[1], egui::Color32::WHITE);
        // halved: a mean of its share
        let img = sample(&f, &frame, full, [2, 1]);
        assert_eq!(img.size, [2, 1]);
    }

    #[test]
    fn anything_but_a_finished_frame_is_refused() {
        let path = temp("refuse");
        std::fs::write(&path, vec![0u8; 200]).unwrap();
        let f = SharedFile::open(&path).unwrap();
        assert_eq!(current(&f), None, "no magic");
        // A new file each time: a mapped one is never resized in place, and
        // Windows refuses it.
        let path = temp("refuse-whole");
        write_test_file(&path, 64, &[(4, 2, frame_4x2([1, 2, 3]))]);
        let f = SharedFile::open(&path).unwrap();
        assert!(current(&f).is_some());
        // a frame bigger than its slot
        let path = temp("refuse-small-slot");
        write_test_file(&path, 16, &[(4, 2, frame_4x2([1, 2, 3])[..16].to_vec())]);
        let f = SharedFile::open(&path).unwrap();
        assert_eq!(current(&f), None);
    }

    #[test]
    fn the_sample_size_follows_the_screen_not_the_frame() {
        let full = egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.));
        // an 8K frame fitted into a 1600 x 900 view
        assert_eq!(
            sample_size([7680, 4320], full, egui::vec2(1600., 900.), 16384),
            [1600, 900]
        );
        // zoomed in: a quarter of it at 100 %, never more than it has
        let quarter = egui::Rect::from_min_max(egui::pos2(0.25, 0.25), egui::pos2(0.5, 0.5));
        assert_eq!(
            sample_size([7680, 4320], quarter, egui::vec2(4000., 2000.), 16384),
            [1920, 1080]
        );
        assert_eq!(
            sample_size([100, 50], full, egui::vec2(400., 200.), 16384),
            [100, 50]
        );
        assert_eq!(
            sample_size([7680, 4320], full, egui::vec2(9000., 4000.), 4096),
            [4096, 2133]
        );
    }
}
