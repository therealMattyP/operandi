//! An image file's values for Mesh Stack ops that read a picture at UVs
//! (Grow Strands' Density Image and Length Image): each pixel's brightness
//! as stored, 0 to 1 for 8- and 16-bit files (white = 1), as it is for
//! float files. Read once and kept until the file changes, like Reference
//! items' files (reference_files.rs).
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// Rec. 709 weights of red, green and blue in a pixel's brightness.
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// One picture's brightness, row 0 at the top.
#[derive(Debug)]
pub(crate) struct ImageValues {
    width: usize,
    height: usize,
    values: Vec<f32>,
    /// The brightest pixel.
    most: f64,
}

impl ImageValues {
    /// From brightness values, row 0 at the top.
    pub(crate) fn new(width: usize, height: usize, values: Vec<f32>) -> ImageValues {
        let most = values.iter().copied().fold(0.0_f32, f32::max);
        ImageValues {
            width,
            height,
            values,
            most: f64::from(most),
        }
    }

    /// The brightest pixel's value.
    pub(crate) fn most(&self) -> f64 {
        self.most
    }

    /// The brightness at `uv`, blended between the four nearest pixels.
    /// UV (0, 0) is the picture's lower left; it repeats outside 0 to 1, and
    /// the edge pixels hold out to the picture's edges.
    pub(crate) fn at(&self, u: f64, v: f64) -> f64 {
        if self.width == 0 || self.height == 0 {
            return 0.0;
        }
        let x = repeat(u) * self.width as f64 - 0.5;
        let y = (1.0 - repeat(v)) * self.height as f64 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        // The edge pixels hold to the edge: a mask black on one side
        // doesn't bleed into the other.
        let px = |x: f64, y: f64| {
            let i = (x.max(0.0) as usize).min(self.width - 1);
            let j = (y.max(0.0) as usize).min(self.height - 1);
            f64::from(self.values[j * self.width + i])
        };
        let top = px(x0, y0) * (1.0 - fx) + px(x0 + 1.0, y0) * fx;
        let low = px(x0, y0 + 1.0) * (1.0 - fx) + px(x0 + 1.0, y0 + 1.0) * fx;
        top * (1.0 - fy) + low * fy
    }
}

/// `a` inside 0 to 1, repeating outside (1 itself stays 1).
fn repeat(a: f64) -> f64 {
    if (0.0..=1.0).contains(&a) {
        a
    } else {
        a.rem_euclid(1.0)
    }
}

struct Entry {
    stamp: Option<SystemTime>,
    content: Result<Arc<ImageValues>, String>,
}

fn cache() -> &'static Mutex<HashMap<PathBuf, Entry>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Entry>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn read(path: &Path) -> Result<ImageValues, String> {
    if !path.is_file() {
        return Err(format!("the image {} is missing", path.display()));
    }
    let picture = image::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let rgba = picture.into_rgba32f();
    let (width, height) = (rgba.width() as usize, rgba.height() as usize);
    let values = rgba
        .pixels()
        .map(|p| p.0[0] * LUMA[0] + p.0[1] * LUMA[1] + p.0[2] * LUMA[2])
        .collect();
    Ok(ImageValues::new(width, height, values))
}

/// The values of the image at `path`, read again when the file changed.
pub(crate) fn image_values(path: &str) -> crate::Result<Arc<ImageValues>> {
    let path = PathBuf::from(path.trim());
    let stamp = modified(&path);
    let mut kept = cache().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = kept.get(&path)
        && entry.stamp == stamp
        && stamp.is_some()
    {
        return entry.content.clone();
    }
    let content = read(&path).map(Arc::new);
    kept.insert(
        path,
        Entry {
            stamp,
            content: content.clone(),
        },
    );
    content
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_blend_between_pixels_and_repeat() {
        // Two pixels side by side: black, white.
        let image = ImageValues::new(2, 1, vec![0.0, 1.0]);
        assert_eq!(image.most(), 1.0);
        assert!((image.at(0.25, 0.5) - 0.0).abs() < 1e-9);
        assert!((image.at(0.75, 0.5) - 1.0).abs() < 1e-9);
        assert!((image.at(0.5, 0.5) - 0.5).abs() < 1e-9);
        assert!((image.at(0.0, 0.5) - 0.0).abs() < 1e-9, "the edge holds");
        assert!((image.at(1.0, 0.5) - 1.0).abs() < 1e-9, "the edge holds");
        assert!((image.at(1.75, 0.5) - 1.0).abs() < 1e-9, "repeats");
    }

    #[test]
    fn row_zero_is_the_top() {
        // Two rows: white over black.
        let image = ImageValues::new(1, 2, vec![1.0, 0.0]);
        assert!((image.at(0.5, 0.75) - 1.0).abs() < 1e-9);
        assert!((image.at(0.5, 0.25) - 0.0).abs() < 1e-9);
    }

    #[test]
    fn a_missing_image_is_an_error() {
        assert!(image_values("/no/such/picture.png").is_err());
    }
}
