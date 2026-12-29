//! Supplied user-admitted branding; uniform scaling only, no drawn substitutes.
//!
//! The O (rendered in Operandi, 2026-11-10) is Operandi's logo: the toolbar symbol, its hover logo,
//! the About window and the Dock/window icon.
use eframe::egui::*;

/// Dock tile (the O on a black tile): the window icon under cargo run
/// and on Linux/Windows. Inside a macOS .app the bundle's own icon is used.
pub const DOCK_ICON: &[u8] = include_bytes!("../../../../assets/branding/operandi-dock-icon.png");
/// The full logo with wordmark (1448 × 1086).
const LOGO: &[u8] = include_bytes!("../../../../assets/branding/operandi-logo.png");
/// Uniform 128px (Lanczos) derivative of OP-LOGO-APP-2 (branding-manifest.json).
const SYMBOL: &[u8] = include_bytes!("../../assets/operandi-symbol-128.png");

fn texture(ctx: &Context, full: bool) -> Option<TextureHandle> {
    let id = Id::new(if full {
        "operandi-approved-logo"
    } else {
        "operandi-approved-symbol"
    });
    if let Some(texture) = ctx.data_mut(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(texture);
    }
    let image = eframe::icon_data::from_png_bytes(if full { LOGO } else { SYMBOL }).ok()?;
    let image = ColorImage::from_rgba_unmultiplied(
        [image.width as usize, image.height as usize],
        &image.rgba,
    );
    let texture = ctx.load_texture(
        if full {
            "Operandi approved full logo"
        } else {
            "Operandi approved app symbol"
        },
        image,
        TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    Some(texture)
}
/// The full logo at `size`, for the About window (about.rs).
pub fn logo(ui: &mut Ui, size: Vec2) {
    if let Some(logo) = texture(ui.ctx(), true) {
        ui.add(Image::new(&logo).fit_to_exact_size(size));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logo_assets_decode_at_their_sizes() {
        for (bytes, size) in [
            (DOCK_ICON, (1024, 1024)),
            (LOGO, (1448, 1086)),
            (SYMBOL, (128, 128)),
        ] {
            let image = eframe::icon_data::from_png_bytes(bytes).unwrap();
            assert_eq!((image.width, image.height), size);
        }
    }
}
