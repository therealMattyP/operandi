//! The pictures the Checker can show (UVT-114; rules UVC-05..18): our own,
//! made here in code, and any picture file the user picks. Each 3D view has
//! its own choice (UVC-11), held and saved like the view's matcap
//! (matcap.rs): a built-in by its key, a file by its path.
//!
//! Numbered, the one every view starts with, is drawn per pixel
//! (uv_checker.rs). The others are pixels the graphics card keeps in up to
//! `SLOTS` places (graphics/gpu/checker_pictures.rs).
use crate::uv_checker::{DARK, INK_ON_DARK, LIGHT, SQUARES, Square};
use eframe::egui;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// Pixels per side of a picture; one picture covers one UV tile.
pub const SIZE: u32 = 1024;
/// The picture at `SIZE` and its halvings down to a single pixel.
pub const LEVELS: u32 = SIZE.ilog2() + 1;
/// Pictures the graphics card holds at once: a view each in the quad
/// layout. One more takes the place of the one unused longest.
pub const SLOTS: usize = 4;

type Paint = fn(f32, f32) -> [f32; 3];

/// The pictures that come with the app: saved key, label and the colour
/// (gamma-encoded) at a point of the tile. All our own.
pub const BUILT_IN: [(&str, &str, Paint); 6] = [
    ("numbered", "Numbered", |u, v| {
        [crate::uv_checker::grey(u, v); 3]
    }),
    ("numbered_color", "Numbered Color", numbered_color),
    ("arrows", "Arrows", arrows),
    ("check", "Plain Check", |u, v| check(u, v, SQUARES)),
    ("fine_check", "Fine Check", |u, v| check(u, v, 4 * SQUARES)),
    ("lines", "Lines", lines),
];

fn check(u: f32, v: f32, squares: u32) -> [f32; 3] {
    let n = squares as f32;
    let dark = ((u * n) as u32 + (v * n) as u32).is_multiple_of(2);
    [if dark { DARK } else { LIGHT }; 3]
}

/// Numbered with a hue per column and lighter squares towards the top, so
/// a piece of the model tells which part of the tile it shows.
fn numbered_color(u: f32, v: f32) -> [f32; 3] {
    let s = Square::at(u, v);
    let (across, up) = (
        s.column as f32 / SQUARES as f32,
        s.row as f32 / (SQUARES - 1) as f32,
    );
    let value = (0.45 + 0.4 * up) * if s.dark { 0.6 } else { 1. };
    if s.ink {
        return [if value < 0.5 { INK_ON_DARK } else { 0.08 }; 3];
    }
    let rgb = egui::ecolor::rgb_from_hsv((across, 0.55, value));
    rgb.map(egui::ecolor::gamma_from_linear)
}

/// An arrow towards the top of the tile (V up) in every square: turned and
/// mirrored pieces show at once.
fn arrows(u: f32, v: f32) -> [f32; 3] {
    const SHAFT: f32 = 0.07;
    const HEAD_FROM: f32 = 0.5;
    const TIP: f32 = 0.84;
    let s = Square::at(u, v);
    let off = (s.x - 0.5).abs();
    let shaft = off < SHAFT && (0.16..HEAD_FROM).contains(&s.y);
    let head = (HEAD_FROM..TIP).contains(&s.y) && off < (TIP - s.y) * 0.8;
    // A notch on the right only: a mirrored arrow has it on the left.
    let flag = s.x > 0.5 && s.x < 0.72 && (0.2..0.3).contains(&s.y);
    match (shaft || head || flag, s.dark) {
        (true, true) => [INK_ON_DARK; 3],
        (true, false) => [crate::uv_checker::INK_ON_LIGHT; 3],
        (false, dark) => [if dark { DARK } else { LIGHT }; 3],
    }
}

/// A strong line every eighth of the tile and a thin one every 32nd.
fn lines(u: f32, v: f32) -> [f32; 3] {
    let near = |x: f32, n: f32, half: f32| (x * n - (x * n).round()).abs() / n < half;
    let on = |n: f32, half: f32| near(u, n, half) || near(v, n, half);
    let grey = if on(SQUARES as f32, 0.003) {
        0.12
    } else if on(4. * SQUARES as f32, 0.001) {
        0.45
    } else {
        LIGHT
    };
    [grey; 3]
}

/// Which picture a view's Checker shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Picture {
    /// Index into `BUILT_IN`.
    BuiltIn(u8),
    /// A file: an id into the list of paths picked so far this run.
    File(u32),
}

impl Default for Picture {
    fn default() -> Self {
        Self::BuiltIn(0)
    }
}

fn locked<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

static PATHS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Pixels made or read so far; `None` for a file that couldn't be read.
type Cache = Vec<(Picture, Option<Arc<Pixels>>)>;
static CACHE: Mutex<Cache> = Mutex::new(Vec::new());

impl Picture {
    /// The picture in the file at `path` (the same id for the same path).
    /// One that couldn't be read before is tried again.
    pub fn file(path: &Path) -> Self {
        let mut list = locked(&PATHS);
        let id = list.iter().position(|p| p == path).unwrap_or_else(|| {
            list.push(path.to_path_buf());
            list.len() - 1
        });
        let picture = Self::File(id as u32);
        locked(&CACHE).retain(|(p, pixels)| *p != picture || pixels.is_some());
        picture
    }

    pub fn path(self) -> Option<PathBuf> {
        match self {
            Self::File(id) => locked(&PATHS).get(id as usize).cloned(),
            Self::BuiltIn(_) => None,
        }
    }

    /// The built-in with this key or label.
    pub fn named(key: &str) -> Option<Self> {
        let i = BUILT_IN.iter().position(|(k, label, _)| {
            k.eq_ignore_ascii_case(key) || label.eq_ignore_ascii_case(key)
        })?;
        Some(Self::BuiltIn(i as u8))
    }

    /// Its place in the menu: the built-ins, then Custom Image.
    pub fn menu_index(self) -> usize {
        match self {
            Self::BuiltIn(i) => usize::from(i).min(BUILT_IN.len() - 1),
            Self::File(_) => BUILT_IN.len(),
        }
    }

    /// How it is saved: a built-in's key, or `file:` and the path.
    fn key(self) -> String {
        match self {
            Self::BuiltIn(_) => BUILT_IN[self.menu_index()].0.into(),
            Self::File(_) => format!("file:{}", self.path().unwrap_or_default().display()),
        }
    }

    fn from_key(key: &str) -> Self {
        match key.strip_prefix("file:") {
            Some(path) => Self::file(Path::new(path)),
            None => Self::named(key).unwrap_or_default(),
        }
    }

    /// Whether the file can't be read as a picture; Numbered shows instead.
    pub fn missing(self) -> bool {
        self.pixels().is_none()
    }

    /// Its pixels, made or read on first use; `None` for an unreadable
    /// file.
    pub fn pixels(self) -> Option<Arc<Pixels>> {
        if let Some((_, pixels)) = locked(&CACHE).iter().find(|(p, _)| *p == self) {
            return pixels.clone();
        }
        let pixels = match self {
            Self::BuiltIn(_) => Some(Pixels::painted(BUILT_IN[self.menu_index()].2)),
            Self::File(_) => self
                .path()
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|bytes| crate::matcap::decode_tile(&bytes, SIZE).ok())
                .map(|rgba| Pixels::new(&rgba)),
        }
        .map(Arc::new);
        locked(&CACHE).push((self, pixels.clone()));
        pixels
    }

    /// The place on the graphics card of a picture drawn from pixels, or
    /// `None` for the one drawn per pixel (and for a missing file).
    pub fn slot(self) -> Option<usize> {
        (self != Self::default() && !self.missing()).then(|| slots().take(self))
    }

    /// What the shader reads in `look.glass.y` while the Checker is on: 1
    /// for Numbered, 2 and up for the slots.
    pub fn shader_code(self) -> f32 {
        self.slot().map_or(1., |slot| slot as f32 + 2.)
    }
}

impl Serialize for Picture {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.key())
    }
}
impl<'de> Deserialize<'de> for Picture {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self::from_key(&String::deserialize(d)?))
    }
}

/// Which picture each place on the card belongs to, and when it was last
/// asked for. Every frame asks again for what it draws.
#[derive(Default)]
struct Slots {
    owner: [Option<Picture>; SLOTS],
    used: [u64; SLOTS],
    tick: u64,
}

fn slots() -> MutexGuard<'static, Slots> {
    static HELD: OnceLock<Mutex<Slots>> = OnceLock::new();
    locked(HELD.get_or_init(Default::default))
}

impl Slots {
    /// `picture`'s place: the one it has, a free one, or the one unused
    /// longest.
    fn take(&mut self, picture: Picture) -> usize {
        let held = self.owner.iter().position(|o| *o == Some(picture));
        let slot = held.unwrap_or_else(|| {
            (0..SLOTS)
                .min_by_key(|&s| (self.owner[s].is_some(), self.used[s]))
                .unwrap_or(0)
        });
        self.tick += 1;
        self.owner[slot] = Some(picture);
        self.used[slot] = self.tick;
        slot
    }
}

/// A picture at every size from `SIZE` down to one pixel, largest first:
/// gamma-encoded RGBA bytes, rows from the top (V = 1).
pub struct Pixels {
    pub levels: Vec<Vec<[u8; 4]>>,
}

impl Pixels {
    fn painted(paint: Paint) -> Self {
        let at = |i: u32| (i as f32 + 0.5) / SIZE as f32;
        let rgba: Vec<[u8; 4]> = (0..SIZE * SIZE)
            .map(|i| {
                let [r, g, b] =
                    paint(at(i % SIZE), 1. - at(i / SIZE)).map(|c| (c * 255.).round() as u8);
                [r, g, b, 255]
            })
            .collect();
        Self::new(&rgba)
    }

    /// `rgba` (`SIZE` a side) and its halvings, each pixel the average of
    /// the four it stands for.
    fn new(rgba: &[[u8; 4]]) -> Self {
        let mut levels = vec![rgba.to_vec()];
        for level in 1..LEVELS {
            let (above, n) = (&levels[level as usize - 1], (SIZE >> level) as usize);
            let half = (0..n * n)
                .map(|i| {
                    let (x, y) = (2 * (i % n), 2 * (i / n));
                    let four = [(0, 0), (1, 0), (0, 1), (1, 1)]
                        .map(|(dx, dy)| above[(y + dy) * 2 * n + x + dx]);
                    std::array::from_fn(|c| {
                        (four.iter().map(|p| u32::from(p[c])).sum::<u32>() / 4) as u8
                    })
                })
                .collect();
            levels.push(half);
        }
        Self { levels }
    }

    /// The picture at half its size, for the UV view.
    pub fn image(&self) -> egui::ColorImage {
        const HALF: usize = SIZE as usize / 2;
        let pixels = self.levels[1]
            .iter()
            .map(|&[r, g, b, _]| egui::Color32::from_rgb(r, g, b))
            .collect();
        egui::ColorImage::new([HALF, HALF], pixels)
    }
}

#[cfg(test)]
#[path = "checker_picture_tests.rs"]
mod tests;
