//! The pictures a height reads, sampled on the CPU as the renderer
//! samples them.
use crate::backdrop::{ImageColorspace, SceneImage};
use crate::shader_eval::{Expr, ImageLookup, extended};
use crate::shader_tree::Filtering;
use crate::texture_locator::Tiling;
use image::{DynamicImage, GenericImageView};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// One picture in memory, in its file's own number type.
#[derive(Clone, Debug)]
pub struct HeightPicture {
    pixels: Arc<DynamicImage>,
    /// Its colours are sRGB numbers to be made linear. A height reads
    /// plain numbers unless the image's Colorspace says sRGB (RP-02).
    srgb: bool,
}

/// The same picture read once: pixels aren't compared.
impl PartialEq for HeightPicture {
    fn eq(&self, other: &Self) -> bool {
        self.srgb == other.srgb && Arc::ptr_eq(&self.pixels, &other.pixels)
    }
}

/// The pictures of some heights, by their `Scene::images` id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeightPictures {
    pictures: BTreeMap<u64, HeightPicture>,
}

/// A picture file as it was when it was read.
type FileStamp = (PathBuf, Option<SystemTime>, u64);

/// The pictures the last call to [`HeightPictures::load`] read, kept so
/// that a live view doesn't read them again at every change.
static KEPT: Mutex<Vec<(FileStamp, Arc<DynamicImage>)>> = Mutex::new(Vec::new());

fn stamp(path: &Path) -> FileStamp {
    let meta = std::fs::metadata(path).ok();
    (
        path.to_owned(),
        meta.as_ref().and_then(|m| m.modified().ok()),
        meta.map_or(0, |m| m.len()),
    )
}

impl HeightPictures {
    /// Reads the pictures of `heights` among `images`; the names of those
    /// that couldn't be read come back too (they read as black).
    pub fn load<'a>(
        images: &[SceneImage],
        heights: impl IntoIterator<Item = &'a Expr>,
    ) -> (Self, Vec<String>) {
        let mut ids = Vec::new();
        for h in heights {
            h.images(&mut ids);
        }
        let mut out = Self::default();
        let mut unread = Vec::new();
        let before = std::mem::take(&mut *KEPT.lock().unwrap_or_else(|e| e.into_inner()));
        let mut kept: Vec<(FileStamp, Arc<DynamicImage>)> = Vec::new();
        for i in images.iter().filter(|i| ids.contains(&i.id)) {
            let stamp = stamp(Path::new(&i.path));
            let known = kept.iter().chain(&before).find(|(s, _)| *s == stamp);
            let pixels = match known {
                Some((_, p)) => p.clone(),
                None => match read(&stamp.0) {
                    Some(p) => Arc::new(p),
                    None => {
                        unread.push(i.name.clone());
                        continue;
                    }
                },
            };
            if !kept.iter().any(|(s, _)| *s == stamp) {
                kept.push((stamp, pixels.clone()));
            }
            out.insert(i.id, pixels, i.colorspace == ImageColorspace::Srgb);
        }
        *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = kept;
        (out, unread)
    }

    fn insert(&mut self, id: u64, pixels: Arc<DynamicImage>, srgb: bool) {
        self.pictures.insert(id, HeightPicture { pixels, srgb });
    }

    /// The picture's RGBA at a lookup's raw coordinates: clear black where
    /// the lookup's extension shows nothing, or for a picture not read.
    /// Bicubic lookups read bilinear.
    pub fn sample(&self, lookup: &ImageLookup, uv: [f64; 2]) -> [f64; 4] {
        let Some(picture) = self.pictures.get(&lookup.image) else {
            return [0.; 4];
        };
        if uv.iter().any(|v| !v.is_finite()) {
            return [0.; 4];
        }
        let Some([u, v]) = extended(uv, lookup.extension) else {
            return [0.; 4];
        };
        let (w, h) = picture.pixels.dimensions();
        // A repeating picture blends into its other side at the seam.
        let index = |i: i64, n: u32| match lookup.extension {
            Tiling::Repeat => i.rem_euclid(i64::from(n)) as u32,
            _ => i.clamp(0, i64::from(n) - 1) as u32,
        };
        let read = |x: i64, y: i64| picture.texel(index(x, w), index(y, h));
        let (x, y) = (u * f64::from(w), (1. - v) * f64::from(h));
        if lookup.filtering == Filtering::Nearest {
            return read(x.floor() as i64, y.floor() as i64);
        }
        let (x, y) = (x - 0.5, y - 0.5);
        let (i, j) = (x.floor() as i64, y.floor() as i64);
        let (s, t) = (x - x.floor(), y - y.floor());
        let top = [read(i, j), read(i + 1, j)];
        let bottom = [read(i, j + 1), read(i + 1, j + 1)];
        std::array::from_fn(|k| {
            let across = |row: [[f64; 4]; 2]| row[0][k] * (1. - s) + row[1][k] * s;
            across(top) * (1. - t) + across(bottom) * t
        })
    }
}

impl HeightPicture {
    fn texel(&self, x: u32, y: u32) -> [f64; 4] {
        // `DynamicImage::get_pixel` gives 8 bits: read the deep kinds
        // themselves, or a 16-bit height map comes out in steps.
        let deep = |v: u16| f64::from(v) / f64::from(u16::MAX);
        let mut c = match &*self.pixels {
            DynamicImage::ImageLuma16(p) => {
                let v = deep(p.get_pixel(x, y).0[0]);
                [v, v, v, 1.]
            }
            DynamicImage::ImageLumaA16(p) => {
                let [v, a] = p.get_pixel(x, y).0.map(deep);
                [v, v, v, a]
            }
            DynamicImage::ImageRgb16(p) => {
                let [r, g, b] = p.get_pixel(x, y).0.map(deep);
                [r, g, b, 1.]
            }
            DynamicImage::ImageRgba16(p) => p.get_pixel(x, y).0.map(deep),
            DynamicImage::ImageRgb32F(p) => {
                let [r, g, b] = p.get_pixel(x, y).0.map(f64::from);
                [r, g, b, 1.]
            }
            DynamicImage::ImageRgba32F(p) => p.get_pixel(x, y).0.map(f64::from),
            other => other.get_pixel(x, y).0.map(|v| f64::from(v) / 255.),
        };
        if self.srgb {
            for v in &mut c[..3] {
                *v = crate::colour_math::srgb_to_linear(*v);
            }
        }
        c
    }
}

/// The picture in `path`; `None` when it can't be read or is empty.
fn read(path: &Path) -> Option<DynamicImage> {
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    // A height map is as big as it is: what fits in memory is read.
    reader.no_limits();
    let picture = reader.decode().ok()?;
    (picture.width() > 0 && picture.height() > 0).then_some(picture)
}
