//! Icon packs: swap the app's icons for your own (Jason, 2026-12-19).
//!
//! - A pack is a folder inside the data folder's `Icon Packs` folder. It
//!   holds pictures named by icon (`<name>.svg` or `<name>.png`, the names
//!   `Icon::slug` gives and form files use). SVG wins when both exist.
//! - Every icon the pack has replaces the built-in one; every icon it
//!   doesn't have stays built-in, so a pack can change just a few.
//! - A picture that can't be read is logged and the built-in icon is drawn,
//!   never a blank button.
//! - Preferences > Defaults > UI > Icon Pack picks the pack and saves the
//!   choice in `icon-pack.json` (settings/icon_pack_preference.rs). "New Pack from Built-in Icons" writes every
//!   built-in icon into a new pack folder as a starting point.
//! - One picture per icon: unlike the built-in rendered set, a pack has no
//!   separate dark and light outline versions. Single-tone list glyphs are
//!   tinted by the app, so draw those white.
use crate::icons::Icon;
use eframe::egui::ColorImage;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The folder of packs inside the data folder.
pub const FOLDER: &str = "Icon Packs";
/// Pictures bigger than this are skipped (and logged), not loaded.
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// The size template PNGs are copied at: the biggest installed render.
const TEMPLATE_PIXELS: u32 = 128;
/// The note written into every new pack.
const README: &str = "Operandi icon pack\n\
\n\
Each picture replaces the built-in icon with the same file name.\n\
Use SVG or PNG (PNG at 128 x 128 or bigger looks best; it is scaled to fit).\n\
Delete any picture to keep that icon built-in.\n\
Choose the pack in Preferences > Defaults > UI > Icon Pack.\n\
After editing pictures, press Reload Icon Pack in that page.\n";

/// The pack in use: its name and its pictures by icon name.
struct Active {
    name: String,
    files: BTreeMap<String, PathBuf>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
    /// Goes up whenever the pack changes, so cached icon textures redraw.
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

/// A pack name is one plain folder name: no separators, not `.`/`..`.
pub(crate) fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':'])
}

/// The packs in `folder`, sorted by name.
pub fn list(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.') && valid_name(n))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// Use pack `name` from `folder`, or the built-in icons for `None`. A
/// missing pack falls back to built-in and says so.
pub fn select(folder: &Path, name: Option<&str>) -> Result<(), String> {
    let active = match name {
        None => None,
        Some(name) if !valid_name(name) => {
            set_active(None);
            return Err(format!("\"{name}\" is not a pack folder name"));
        }
        Some(name) => match scan(&folder.join(name)) {
            Ok(files) => Some(Active {
                name: name.to_owned(),
                files,
            }),
            Err(error) => {
                set_active(None);
                return Err(format!(
                    "Icon pack \"{name}\": {error}; using built-in icons"
                ));
            }
        },
    };
    set_active(active);
    Ok(())
}

fn set_active(active: Option<Active>) {
    ACTIVE.with(|a| *a.borrow_mut() = active);
    GENERATION.with(|g| g.set(g.get() + 1));
}

/// The pictures in a pack folder by icon name; SVG over PNG.
fn scan(dir: &Path) -> std::io::Result<BTreeMap<String, PathBuf>> {
    let mut files = BTreeMap::new();
    for entry in std::fs::read_dir(dir)?.flatten() {
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        match ext.as_deref() {
            Some("svg") => {
                files.insert(stem.to_owned(), path);
            }
            Some("png") => {
                files.entry(stem.to_owned()).or_insert(path);
            }
            _ => {}
        }
    }
    Ok(files)
}

/// The pack in use, if any.
pub fn current() -> Option<String> {
    ACTIVE.with(|a| a.borrow().as_ref().map(|a| a.name.clone()))
}

/// Changes whenever the pack does (part of the icon texture cache key).
pub fn generation() -> u64 {
    GENERATION.with(Cell::get)
}

/// `icon` from the pack at `pixels` square, or `None` when no pack is in
/// use, the pack has no picture for it, or the picture can't be read
/// (logged): the built-in icon is drawn then.
pub fn rasterize(icon: Icon, pixels: u32) -> Option<Result<ColorImage, String>> {
    let path = ACTIVE.with(|a| a.borrow().as_ref()?.files.get(icon.slug()).cloned())?;
    match load(&path, pixels.max(1)) {
        Ok(image) => Some(Ok(image)),
        Err(error) => {
            crate::log_ring::log_line!("Icon pack picture {}: {error}", path.display());
            None
        }
    }
}

fn load(path: &Path, pixels: u32) -> Result<ColorImage, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_FILE_BYTES {
        return Err(format!("larger than {} MiB", MAX_FILE_BYTES / 1024 / 1024));
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let is_svg = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    if is_svg {
        svg(&bytes, pixels)
    } else {
        png(&bytes, pixels)
    }
}

/// An SVG drawn to fill `pixels` square, keeping its proportions centred.
fn svg(bytes: &[u8], pixels: u32) -> Result<ColorImage, String> {
    let tree =
        resvg::usvg::Tree::from_data(bytes, &Default::default()).map_err(|e| e.to_string())?;
    let mut pixmap =
        resvg::tiny_skia::Pixmap::new(pixels, pixels).ok_or("cannot allocate the picture")?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let scale = pixels as f32 / w.max(h);
    let dx = (pixels as f32 - w * scale) / 2.;
    let dy = (pixels as f32 - h * scale) / 2.;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy),
        &mut pixmap.as_mut(),
    );
    Ok(ColorImage::from_rgba_premultiplied(
        [pixels as usize; 2],
        pixmap.data(),
    ))
}

/// A PNG scaled to `pixels` square (not stretched: a wide picture is
/// fitted and centred on a transparent square).
fn png(bytes: &[u8], pixels: u32) -> Result<ColorImage, String> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let (w, h) = image.dimensions();
    let fitted = if w == pixels && h == pixels {
        image
    } else {
        let scale = pixels as f32 / w.max(h).max(1) as f32;
        let (fw, fh) = (
            ((w as f32 * scale).round() as u32).clamp(1, pixels),
            ((h as f32 * scale).round() as u32).clamp(1, pixels),
        );
        let small = image::imageops::resize(&image, fw, fh, image::imageops::FilterType::Triangle);
        let mut square = image::RgbaImage::new(pixels, pixels);
        image::imageops::overlay(
            &mut square,
            &small,
            i64::from((pixels - fw) / 2),
            i64::from((pixels - fh) / 2),
        );
        square
    };
    Ok(ColorImage::from_rgba_unmultiplied(
        [pixels as usize; 2],
        fitted.as_raw(),
    ))
}

/// Every icon, each once: the generator's icons and the rendered-only ones.
fn all_icons() -> impl Iterator<Item = Icon> {
    Icon::ALL
        .iter()
        .copied()
        .chain(Icon::RENDERED_ONLY.iter().map(|(icon, _)| *icon))
}

/// A new pack in `folder` named `name` (or `name 2`, ...) holding every
/// built-in icon as drawn now: the rendered PNG where there is one, else
/// the SVG. Returns the new pack's name.
pub fn write_template(folder: &Path, name: &str) -> Result<String, String> {
    let taken = list(folder);
    let name = (1..)
        .map(|n| {
            if n == 1 {
                name.to_owned()
            } else {
                format!("{name} {n}")
            }
        })
        .find(|n| !taken.iter().any(|t| t.eq_ignore_ascii_case(n)))
        .unwrap_or_else(|| name.to_owned());
    let dir = folder.join(&name);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let set = crate::rendered_icons::current_set();
    for icon in all_icons() {
        let slug = icon.slug();
        if slug.is_empty() {
            continue;
        }
        let written = if let Some(bytes) = crate::rendered_icons::png(icon, set, TEMPLATE_PIXELS) {
            std::fs::write(dir.join(format!("{slug}.png")), bytes)
        } else if let Some(svg) = icon.svg() {
            std::fs::write(dir.join(format!("{slug}.svg")), svg)
        } else {
            continue;
        };
        written.map_err(|e| format!("{slug}: {e}"))?;
    }
    std::fs::write(dir.join("README.txt"), README).map_err(|e| e.to_string())?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "operandi-icon-packs-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const RED_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##;

    fn blue_png(w: u32, h: u32) -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(w, h, image::Rgba([0, 0, 255, 255]));
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(image)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        bytes
    }

    fn centre(image: &ColorImage) -> eframe::egui::Color32 {
        let [w, h] = image.size;
        image.pixels[(h / 2) * w + w / 2]
    }

    #[test]
    fn a_pack_replaces_only_the_icons_it_has() {
        let root = temp("replace");
        let pack = root.join("Mine");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(pack.join(format!("{}.svg", Icon::Eye.slug())), RED_SVG).unwrap();
        std::fs::write(
            pack.join(format!("{}.png", Icon::AutoKey.slug())),
            blue_png(64, 64),
        )
        .unwrap();
        let before = generation();
        select(&root, Some("Mine")).unwrap();
        assert!(generation() > before, "choosing a pack redraws icons");
        assert_eq!(current().as_deref(), Some("Mine"));
        let eye = rasterize(Icon::Eye, 24).unwrap().unwrap();
        assert_eq!(eye.size, [24, 24]);
        assert_eq!(centre(&eye), eframe::egui::Color32::RED);
        let key = rasterize(Icon::AutoKey, 32).unwrap().unwrap();
        assert_eq!(key.size, [32, 32]);
        assert_eq!(centre(&key), eframe::egui::Color32::BLUE);
        // Not in the pack: built-in.
        assert!(rasterize(Icon::Play, 24).is_none());
        select(&root, None).unwrap();
        assert!(rasterize(Icon::Eye, 24).is_none());
        assert_eq!(current(), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn svg_wins_and_bad_pictures_fall_back_to_built_in() {
        let root = temp("bad");
        let pack = root.join("Mixed");
        std::fs::create_dir_all(&pack).unwrap();
        let eye = Icon::Eye.slug();
        std::fs::write(pack.join(format!("{eye}.png")), blue_png(16, 16)).unwrap();
        std::fs::write(pack.join(format!("{eye}.svg")), RED_SVG).unwrap();
        std::fs::write(
            pack.join(format!("{}.png", Icon::Play.slug())),
            b"not a png",
        )
        .unwrap();
        select(&root, Some("Mixed")).unwrap();
        let drawn = rasterize(Icon::Eye, 20).unwrap().unwrap();
        assert_eq!(centre(&drawn), eframe::egui::Color32::RED);
        assert!(rasterize(Icon::Play, 20).is_none(), "unreadable: built-in");
        select(&root, None).unwrap();
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_wide_png_is_fitted_not_stretched() {
        let image = png(&blue_png(40, 20), 20).unwrap();
        assert_eq!(image.size, [20, 20]);
        assert_eq!(image.pixels[0].a(), 0, "top row is padding");
        assert_eq!(centre(&image), eframe::egui::Color32::BLUE);
    }

    #[test]
    fn a_missing_pack_uses_built_in_icons_and_says_so() {
        let root = temp("missing");
        let error = select(&root, Some("Gone")).unwrap_err();
        assert!(
            error.contains("Gone") && error.contains("built-in"),
            "{error}"
        );
        assert_eq!(current(), None);
        assert!(select(&root, Some("../escape")).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_template_holds_every_icon_and_loads_as_a_pack() {
        let root = temp("template");
        let name = write_template(&root, "My Icons").unwrap();
        assert_eq!(name, "My Icons");
        assert_eq!(write_template(&root, "My Icons").unwrap(), "My Icons 2");
        assert_eq!(list(&root), ["My Icons", "My Icons 2"]);
        let files = scan(&root.join(&name)).unwrap();
        for icon in all_icons() {
            assert!(files.contains_key(icon.slug()), "{icon:?} missing");
        }
        assert!(root.join(&name).join("README.txt").exists());
        select(&root, Some(&name)).unwrap();
        for icon in [Icon::Eye, Icon::AutoKey, Icon::Play] {
            let image = rasterize(icon, 24).unwrap();
            assert_eq!(image.unwrap().size, [24, 24], "{icon:?}");
        }
        select(&root, None).unwrap();
        let _ = std::fs::remove_dir_all(root);
    }
}
