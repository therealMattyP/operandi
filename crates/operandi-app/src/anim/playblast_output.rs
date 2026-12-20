//! Playblast output (TL-71): the movie's name and its encode.
//!
//! Adapted from Playblast+ 1.2.1 (`libs/pbx/naming.py`, `encode.py`), a
//! Modo kit written by Leonard Billeke, who contributed it to
//! Operandi under GPL-3.0-or-later (docs/DEPENDENCIES.md). Only the kit's
//! own logic is carried over; nothing of Modo's.
//!
//! - Names come from a template with tokens (`<scene> <camera> <date>
//!   <time> <v>`); `<v>` is the next free version, and an existing movie is
//!   never overwritten.
//! - ffmpeg is asked which encoders it has, and the best one for the
//!   container is used: an ffmpeg without libx264 (Homebrew's minimal
//!   builds, a vendor build) still writes H.264 through VideoToolbox or
//!   Media Foundation.
//! - ffmpeg's own output goes to `<movie>.ffmpeg.log` beside the movie.
//! - A burn-in writes each frame's number into the picture with ffmpeg's
//!   `drawtext`; an ffmpeg without it writes the movie without numbers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The default name template.
pub(crate) const DEFAULT_TEMPLATE: &str = "<scene>_<camera>_v<v>";
/// ffmpeg's profile number for both supported ProRes 4444 encoders.
const PRORES_4444_PROFILE: &str = "4";

/// What a playblast writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Container {
    /// H.264 in .mp4: plays in browsers, chat apps, QuickTime, phones.
    Mp4,
    /// ProRes in .mov, for editing.
    Mov,
}

impl Container {
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4",
            Container::Mov => "mov",
        }
    }

    /// Encoders in order of preference.
    fn ladder(self) -> &'static [&'static str] {
        match self {
            Container::Mp4 => &[
                "libx264",
                "h264_videotoolbox",
                "h264_mf",
                "h264_nvenc",
                "mpeg4",
            ],
            Container::Mov => &["prores_ks", "prores", "prores_aw", "mjpeg"],
        }
    }

    /// Encoders that keep an alpha channel, in order of preference
    /// (#807): ProRes 4444, else QuickTime Animation, else PNG in a .mov.
    fn alpha_ladder(self) -> &'static [&'static str] {
        match self {
            Container::Mp4 => &[],
            Container::Mov => &["prores_ks", "prores_aw", "qtrle", "png"],
        }
    }
}

/// Characters a file name keeps; the rest become `_`.
pub(crate) fn safe(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_matches('_');
    if out.is_empty() {
        "playblast".into()
    } else {
        out.into()
    }
}

/// `_v###` at the end of `stem`: (prefix, version).
fn split_version(stem: &str) -> Option<(&str, u32)> {
    let at = stem.rfind("_v")?;
    let digits = &stem[at + 2..];
    if (2..=4).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
        Some((&stem[..at], digits.parse().ok()?))
    } else {
        None
    }
}

/// The highest `_v###` of `prefix` among the names in `folder`, plus one.
/// A frames folder (`<name>_frames`, `.<name>-frames`) counts as its name.
fn next_version(folder: &Path, prefix: &str) -> u32 {
    let mut highest = 0;
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 1;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let mut stem = name.trim_start_matches('.');
        // movie.ffmpeg.log, movie.mp4
        while let Some((s, ext)) = stem.rsplit_once('.') {
            if ext.chars().all(|c| c.is_ascii_alphanumeric()) && !ext.is_empty() {
                stem = s;
            } else {
                break;
            }
        }
        let stem = stem
            .strip_suffix("_frames")
            .or_else(|| stem.strip_suffix("-frames"))
            .unwrap_or(stem);
        if let Some((p, v)) = split_version(stem)
            && p == prefix
        {
            highest = highest.max(v);
        }
    }
    highest + 1
}

/// Whether a result named `base` is already in `folder`.
fn taken(folder: &Path, base: &str) -> bool {
    ["mp4", "mov"]
        .iter()
        .any(|ext| folder.join(format!("{base}.{ext}")).exists())
        || folder.join(format!("{base}_frames")).exists()
        || folder.join(format!(".{base}-frames")).exists()
}

/// Today's date (`YYYYMMDD`) and time (`HHMMSS`), UTC.
fn date_time() -> (String, String) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        format!("{y:04}{m:02}{d:02}"),
        format!("{:02}{:02}{:02}", rem / 3600, rem / 60 % 60, rem % 60),
    )
}

/// The base name (no folder, no extension) for a playblast in `folder`
/// from `template` (empty: [`DEFAULT_TEMPLATE`]). `<v>` becomes the next
/// free version; any name already used gets the next `_v###` instead of
/// being overwritten.
pub(crate) fn resolve_name(folder: &Path, template: &str, scene: &str, camera: &str) -> String {
    let template = template.trim();
    let template = if template.is_empty() {
        DEFAULT_TEMPLATE
    } else {
        template
    };
    // A typed file name may carry its extension.
    let template = [".mp4", ".mov", ".png"]
        .iter()
        .find_map(|e| template.strip_suffix(e))
        .unwrap_or(template);
    let (date, time) = date_time();
    let mut base = template
        .replace("<scene>", &safe(scene))
        .replace("<camera>", &safe(camera))
        .replace("<date>", &date)
        .replace("<time>", &time);
    if let Some(at) = base.find("<v>") {
        let prefix = base[..at].trim_end_matches("_v").trim_end_matches('_');
        let prefix = safe(prefix);
        base = format!("{prefix}_v{:03}", next_version(folder, &prefix));
    }
    let base = safe(&base);
    if !taken(folder, &base) {
        return base;
    }
    let (prefix, mut v) = match split_version(&base) {
        Some((p, v)) => (p.to_owned(), v + 1),
        None => (base.clone(), 2),
    };
    while taken(folder, &format!("{prefix}_v{v:03}")) {
        v += 1;
    }
    format!("{prefix}_v{v:03}")
}

/// The encoders `ffmpeg` offers (asked once per binary).
fn encoders(ffmpeg: &Path) -> Vec<String> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Vec<String>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(found) = cache.lock().ok().and_then(|c| c.get(ffmpeg).cloned()) {
        return found;
    }
    let names =
        operandi_core::kits::no_console::no_console_window(&mut std::process::Command::new(ffmpeg))
            .args(["-hide_banner", "-encoders"])
            .output()
            .map(|o| parse_encoders(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default();
    if let Ok(mut c) = cache.lock() {
        c.insert(ffmpeg.to_path_buf(), names.clone());
    }
    names
}

/// Encoder names from `ffmpeg -encoders` (lines like ` V....D libx264  …`).
pub(crate) fn parse_encoders(listing: &str) -> Vec<String> {
    listing
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let flags = words.next()?;
            let name = words.next()?;
            let ok = flags.len() == 6
                && matches!(flags.as_bytes()[0], b'V' | b'A' | b'S')
                && flags[1..]
                    .bytes()
                    .all(|b| b == b'.' || b.is_ascii_uppercase());
            ok.then(|| name.to_owned())
        })
        .collect()
}

/// The best encoder for `container` among `available`.
pub(crate) fn choose(
    container: Container,
    alpha: bool,
    available: &[String],
) -> Option<&'static str> {
    let ladder = if alpha {
        container.alpha_ladder()
    } else {
        container.ladder()
    };
    ladder
        .iter()
        .copied()
        .find(|e| available.iter().any(|a| a == e))
}

/// ~0.3 bit per pixel per frame keeps thin wireframe lines crisp:
/// 1080p at 24 fps is 15 Mbit/s.
fn bitrate_mbps(size: [u32; 2], fps: f64) -> u32 {
    let bits = f64::from(size[0]) * f64::from(size[1]) * fps * 0.3 / 1e6;
    bits.round().clamp(6., 80.) as u32
}

/// A frame-number burn-in: the movie's frame `n` (from 0) is scene frame
/// `first + n * step`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BurnIn {
    pub(crate) first: i64,
    pub(crate) step: u32,
}

impl BurnIn {
    /// The `drawtext` filter for a picture `height` pixels high: the frame
    /// number in the lower left corner on a dark box.
    fn filter(self, height: u32) -> String {
        let offset = if self.first < 0 {
            format!("-{}", self.first.unsigned_abs())
        } else {
            format!("+{}", self.first)
        };
        let size = (height / 28).max(12);
        format!(
            "drawtext=text='%{{eif\\:n*{}{offset}\\:d}}':x=16:y=h-th-16:fontsize={size}:fontcolor=white:box=1:boxcolor=black@0.55:boxborderw=6",
            self.step
        )
    }
}

/// How [`encode`] writes the movie.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EncodeOptions {
    /// The frames' size, for the bitrate and the burn-in's text size.
    pub(crate) size: [u32; 2],
    /// Keep the frames folder after a good encode.
    pub(crate) keep: bool,
    pub(crate) burn_in: Option<BurnIn>,
    /// The frames carry alpha (#807): a .mov keeps it (ProRes 4444).
    pub(crate) alpha: bool,
}

/// ffmpeg's arguments for a sequence numbered from zero. The pad makes
/// odd dimensions even for movie encoders and preserves transparent borders.
pub(crate) fn encode_args(
    pattern: &Path,
    fps: f64,
    movie: &Path,
    container: Container,
    codec: &str,
    options: EncodeOptions,
) -> Vec<std::ffi::OsString> {
    let EncodeOptions {
        size,
        burn_in,
        alpha,
        ..
    } = options;
    let rate = format!("{fps:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned();
    let mut a: Vec<std::ffi::OsString> = Vec::new();
    let mut push = |s: &str| a.push(s.into());
    for s in [
        "-y",
        "-hide_banner",
        "-framerate",
        &rate,
        "-start_number",
        "0",
        "-i",
    ] {
        push(s);
    }
    a.push(pattern.as_os_str().to_owned());
    let mut push = |s: &str| a.push(s.into());
    push("-c:v");
    push(codec);
    let bitrate = format!("{}M", bitrate_mbps(size, fps));
    let pix = match codec {
        "libx264" => {
            for s in ["-preset", "medium", "-crf", "18"] {
                push(s);
            }
            "yuv420p"
        }
        "h264_videotoolbox" | "h264_mf" | "h264_nvenc" => {
            push("-b:v");
            push(&bitrate);
            "yuv420p"
        }
        c if c.starts_with("prores") && alpha => {
            // ProRes 4444, which carries alpha.
            push("-profile:v");
            push(PRORES_4444_PROFILE);
            "yuva444p10le"
        }
        c if c.starts_with("prores") => {
            push("-profile:v");
            push("3");
            "yuv422p10le"
        }
        "qtrle" => "argb",
        "png" => "rgba",
        "mjpeg" => {
            push("-q:v");
            push("2");
            "yuvj422p"
        }
        _ => {
            push("-q:v");
            push("2");
            "yuv420p"
        }
    };
    let pad = if alpha { "black@0" } else { "black" };
    let mut filters = format!("pad=ceil(iw/2)*2:ceil(ih/2)*2:0:0:{pad}");
    if let Some(b) = burn_in {
        filters.push(',');
        filters.push_str(&b.filter(size[1]));
    }
    for s in ["-vf", &filters, "-pix_fmt", pix, "-r", &rate, "-an"] {
        push(s);
    }
    if container == Container::Mp4 {
        push("-movflags");
        push("+faststart");
    }
    a.push(movie.as_os_str().to_owned());
    a
}

/// Encodes `<name>_00000.png`.. in `frames` into `movie`. Keeps the frames
/// when `keep` (or when the encode fails), else removes their folder.
/// Returns the movie and the encoder used (with a note when a burn-in
/// was asked for and this ffmpeg can't draw text).
pub(crate) fn encode(
    ffmpeg: &Path,
    frames: &Path,
    name: &str,
    fps: f64,
    movie: &Path,
    options: EncodeOptions,
) -> std::result::Result<(PathBuf, String), String> {
    let EncodeOptions { keep, alpha, .. } = options;
    let container = match movie.extension().and_then(|e| e.to_str()) {
        Some("mov") => Container::Mov,
        _ => Container::Mp4,
    };
    let available = encoders(ffmpeg);
    let codec = choose(container, alpha, &available).ok_or_else(|| {
        format!(
            "{} has no encoder for .{}{}",
            ffmpeg.display(),
            container.extension(),
            if alpha { " with alpha" } else { "" }
        )
    })?;
    let log = movie.with_extension("ffmpeg.log");
    let mut text = String::new();
    let mut run = |burn_in: Option<BurnIn>| -> std::result::Result<bool, String> {
        let args = encode_args(
            &frames.join(format!("{name}_%05d.png")),
            fps,
            movie,
            container,
            codec,
            EncodeOptions { burn_in, ..options },
        );
        let out = operandi_core::kits::no_console::no_console_window(
            &mut std::process::Command::new(ffmpeg),
        )
        .args(&args)
        .output()
        .map_err(|e| format!("ffmpeg: {e}"))?;
        text.push_str(&format!(
            "{} {}\n\n",
            ffmpeg.display(),
            args.iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        ));
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        text.push_str("\n\n");
        Ok(out.status.success() && movie.is_file())
    };
    let mut ok = run(options.burn_in)?;
    let mut note = "";
    if !ok && options.burn_in.is_some() {
        // An ffmpeg built without drawtext (or without a font): the movie
        // without frame numbers beats no movie.
        ok = run(None)?;
        note = ", no frame numbers: this ffmpeg can't draw text";
    }
    let _ = std::fs::write(&log, text);
    if !ok {
        return Err(format!(
            "ffmpeg failed with {codec}, see {} (the frames are kept in {})",
            log.display(),
            frames.display()
        ));
    }
    if !keep {
        let _ = std::fs::remove_dir_all(frames);
    }
    Ok((movie.to_path_buf(), format!("{codec}{note}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("operandi-pbo-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_count_versions_up_and_never_overwrite() {
        let d = temp("names");
        assert_eq!(
            resolve_name(&d, "", "Shot 10", "Camera"),
            "Shot_10_Camera_v001"
        );
        std::fs::write(d.join("Shot_10_Camera_v001.mp4"), b"").unwrap();
        std::fs::create_dir_all(d.join(".Shot_10_Camera_v004-frames")).unwrap();
        assert_eq!(
            resolve_name(&d, "", "Shot 10", "Camera"),
            "Shot_10_Camera_v005"
        );
        // A fixed name is kept while free, then bumped.
        assert_eq!(resolve_name(&d, "Review", "s", "c"), "Review");
        std::fs::write(d.join("Review.mov"), b"").unwrap();
        assert_eq!(resolve_name(&d, "Review.mp4", "s", "c"), "Review_v002");
        assert_eq!(
            resolve_name(&d, "<camera>-only", "s", "Cam/1"),
            "Cam_1-only"
        );
        let dated = resolve_name(&d, "<date>_<time>", "s", "c");
        assert_eq!(dated.len(), 15, "{dated}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_encoder_ladder_picks_the_best_available() {
        let listing = " V....D libx265  x265\n V..... h264_videotoolbox VideoToolbox H.264\n V....D mpeg4  MPEG-4 part 2\n A....D aac  AAC\n------\n";
        let have = parse_encoders(listing);
        assert_eq!(
            choose(Container::Mp4, false, &have),
            Some("h264_videotoolbox")
        );
        assert_eq!(choose(Container::Mov, false, &have), None);
        let have = parse_encoders(" V....D libx264  H.264\n VF...D prores_ks ProRes\n");
        assert_eq!(choose(Container::Mp4, false, &have), Some("libx264"));
        assert_eq!(choose(Container::Mov, false, &have), Some("prores_ks"));
        // #807: alpha needs ProRes 4444 (not the prores encoder, which
        // can't write it) or another encoder that keeps alpha.
        assert_eq!(choose(Container::Mov, true, &have), Some("prores_ks"));
        let have = parse_encoders(
            " V....D prores  ProRes
 V....D qtrle  Animation
",
        );
        assert_eq!(choose(Container::Mov, true, &have), Some("qtrle"));
        assert_eq!(choose(Container::Mp4, true, &have), None);
    }

    #[test]
    fn encode_arguments_match_the_codec() {
        let s = |v: Vec<std::ffi::OsString>| {
            v.iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let options = |size, burn_in, alpha| EncodeOptions {
            size,
            keep: false,
            burn_in,
            alpha,
        };
        let p = Path::new("f/x_%05d.png");
        let mp4 = s(encode_args(
            p,
            24.,
            Path::new("x.mp4"),
            Container::Mp4,
            "h264_videotoolbox",
            options([1920, 1080], None, false),
        ));
        assert!(mp4.contains("-b:v 15M"), "{mp4}");
        assert!(mp4.contains("-movflags +faststart"), "{mp4}");
        assert!(mp4.contains("-framerate 24 "), "{mp4}");
        let mov = s(encode_args(
            p,
            23.976,
            Path::new("x.mov"),
            Container::Mov,
            "prores_ks",
            options([64, 64], Some(BurnIn { first: -3, step: 2 }), false),
        ));
        assert!(
            mov.contains("drawtext=text='%{eif\\:n*2-3\\:d}'") && mov.contains("fontsize=12"),
            "{mov}"
        );
        assert!(!mp4.contains("drawtext"), "{mp4}");
        assert!(
            mov.contains("-profile:v 3") && mov.contains("yuv422p10le"),
            "{mov}"
        );
        assert!(
            mov.contains("-framerate 23.976 ") && !mov.contains("faststart"),
            "{mov}"
        );
        // #807: ProRes 4444 with alpha, padded with transparent pixels.
        let alpha = s(encode_args(
            p,
            24.,
            Path::new("x.mov"),
            Container::Mov,
            "prores_ks",
            options([64, 64], None, true),
        ));
        assert!(
            alpha.contains("-profile:v 4")
                && alpha.contains("yuva444p10le")
                && alpha.contains(":black@0"),
            "{alpha}"
        );
    }

    #[test]
    fn retry_uses_a_new_name_when_incomplete_movie_frames_remain() {
        let dir = temp("retry");
        let previous = dir.join(".Review-frames");
        std::fs::create_dir(&previous).unwrap();
        assert_eq!(resolve_name(&dir, "Review", "s", "c"), "Review_v002");
        assert!(previous.is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn transparent_mov_encoders_preserve_alpha_and_padding() {
        let Some(ffmpeg) = crate::anim_ui::ffmpeg() else {
            eprintln!("no ffmpeg here; transparent movie encode skipped");
            return;
        };
        let available = encoders(&ffmpeg);
        let dir = temp("alpha-mov");
        let input = dir.join("frame_00000.png");
        image::RgbaImage::from_pixel(33, 21, image::Rgba([60, 130, 190, 127]))
            .save(&input)
            .unwrap();
        let options = EncodeOptions {
            size: [33, 21],
            keep: true,
            burn_in: None,
            alpha: true,
        };
        for &codec in Container::Mov.alpha_ladder() {
            if !available.iter().any(|name| name == codec) {
                continue;
            }
            let movie = dir.join(format!("{codec}.mov"));
            let encoded = std::process::Command::new(&ffmpeg)
                .args(encode_args(
                    &dir.join("frame_%05d.png"),
                    24.,
                    &movie,
                    Container::Mov,
                    codec,
                    options,
                ))
                .output()
                .unwrap();
            assert!(
                encoded.status.success(),
                "{codec}: {}",
                String::from_utf8_lossy(&encoded.stderr)
            );
            let decoded = std::process::Command::new(&ffmpeg)
                .args(["-v", "error", "-i"])
                .arg(&movie)
                .args(["-frames:v", "1", "-pix_fmt", "rgba", "-f", "rawvideo", "-"])
                .output()
                .unwrap();
            assert!(
                decoded.status.success(),
                "{codec}: {}",
                String::from_utf8_lossy(&decoded.stderr)
            );
            assert_eq!(decoded.stdout.len(), 34 * 22 * 4, "{codec}");
            let alpha_at = |x: usize, y: usize| decoded.stdout[(y * 34 + x) * 4 + 3];
            assert!(alpha_at(0, 0).abs_diff(127) <= 1, "{codec}");
            assert_eq!(alpha_at(33, 0), 0, "{codec}: right pad");
            assert_eq!(alpha_at(0, 21), 0, "{codec}: bottom pad");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
