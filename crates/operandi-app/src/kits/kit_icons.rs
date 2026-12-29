//! Pictures from a kit's own folder on the kit's own buttons
//! (docs/KITS.md "Your own icons"; UIC-314). Operandi's icons still come
//! from the icon studio: a kit names those with `icon`, and its own with
//! `iconFile`, a path inside the kit. `cable.light.png` beside `cable.png`
//! is the picture the light colour schemes show.
use crate::form::command_form::{Control, FormRef};
use operandi_core::kit_manifest::check_inside;
use std::path::{Path, PathBuf};

/// Largest picture file. An icon is a few kilobytes.
const MAX_BYTES: u64 = 1024 * 1024;
/// Largest side of a PNG or JPEG. Buttons draw it at 20 points.
const MAX_SIDE: u32 = 1024;
/// How far from square a drawing may be (an SVG's size has fractions).
const SQUARE_SLACK: f32 = 0.01;

/// `file.png`'s picture for light colour schemes, `file.light.png`.
pub(crate) fn light_name(path: &Path) -> Option<PathBuf> {
    let stem = path.file_stem()?.to_str()?;
    let ext = path.extension()?.to_str()?;
    Some(path.with_file_name(format!("{stem}.light.{ext}")))
}

/// The picture to show for `path` now: the light one while the colours
/// are light and there is one.
pub(crate) fn for_colours(path: &Path, light: bool) -> PathBuf {
    light
        .then(|| light_name(path))
        .flatten()
        .filter(|p| p.is_file())
        .unwrap_or_else(|| path.to_owned())
}

/// The width and height of the picture at `path`.
fn size_of(path: &Path) -> Result<(f32, f32), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "svg" => {
            let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let tree = resvg::usvg::Tree::from_str(&text, &Default::default())
                .map_err(|e| e.to_string())?;
            Ok((tree.size().width(), tree.size().height()))
        }
        "png" | "jpg" | "jpeg" => {
            let (w, h) = image::image_dimensions(path).map_err(|e| e.to_string())?;
            if w.max(h) > MAX_SIDE {
                return Err(format!(
                    "it is {w} by {h} pixels; {MAX_SIDE} is the most, and 64 is plenty"
                ));
            }
            Ok((w as f32, h as f32))
        }
        _ => Err("it must be a .png, .jpg or .svg picture".into()),
    }
}

/// Checks one picture of the kit in `dir` and gives its full path.
fn check_picture(dir: &Path, name: &str) -> Result<PathBuf, String> {
    check_inside(name)?;
    let path = dir.join(name);
    let bytes = std::fs::metadata(&path)
        .map_err(|_| "there is no such file in the kit".to_owned())?
        .len();
    // A link in the kit folder doesn't lead out of it.
    let real = |p: &Path| p.canonicalize().map_err(|e| e.to_string());
    if !real(&path)?.starts_with(real(dir)?) {
        return Err("it must be a file inside the kit folder".into());
    }
    if bytes > MAX_BYTES {
        return Err("it is larger than 1 MB".into());
    }
    let (w, h) = size_of(&path)?;
    if (w - h).abs() > SQUARE_SLACK * w.max(h) {
        return Err(format!("it must be square, and it is {w} by {h}"));
    }
    Ok(path)
}

/// The full path of picture `name` in the kit at `dir`, once it and its
/// light twin (if there is one) are fit to show.
pub(crate) fn picture(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let checked = |name: &str| {
        check_picture(dir, name).map_err(|why| format!("the picture \"{name}\" can't show: {why}"))
    };
    let path = checked(name)?;
    if let Some(light) = light_name(Path::new(name)).filter(|p| dir.join(p).is_file()) {
        // `check_inside` wants `/` whatever the system.
        checked(&light.to_string_lossy().replace('\\', "/"))?;
    }
    Ok(path)
}

/// Turns the `iconFile` paths of a kit's form into full ones. A button
/// whose picture can't show keeps working without it; returns why.
pub(crate) fn resolve(dir: &Path, controls: &mut [Control]) -> Vec<String> {
    let mut problems = Vec::new();
    for c in controls {
        if let Some(name) = c.icon_file.take() {
            match picture(dir, &name) {
                Ok(path) => c.icon_file = Some(path.display().to_string()),
                Err(why) => problems.push(why),
            }
        }
        if let Some(FormRef::Inline(inner)) = &mut c.form {
            problems.extend(resolve(dir, &mut inner.controls));
        }
    }
    problems
}
