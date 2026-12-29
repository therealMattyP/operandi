//! What a toolbox button shows in its corner while a held key swaps it
//! (UIC-27): a small picture over the icon for "Item" (a new mesh item) and
//! "Unit" (into the current mesh), so no shape needs its own Item and Unit
//! icons (Jason, 2026-12-27). Any other tag ("Opt", "Len") is drawn as text.
use crate::theme::chrome;
use crate::*;

/// A badge's side as a share of the icon it sits on: 16 points on the
/// toolbox's 32-point icons, a size the studio renders directly.
const SIDE: f32 = 0.5;
/// How much of the badge lies over the icon, as a share of the badge; the
/// rest sticks out to the right, so the shape stays readable.
const OVERLAP: f32 = 0.625;

/// The picture for a variant's `tag`, if it has one.
fn picture(tag: &str) -> Option<icons::Icon> {
    match tag {
        // The Items list's own mesh icon: that is what the click adds.
        "Item" => Some(icons::Icon::ListMesh),
        "Unit" => Some(icons::Icon::BadgeUnit),
        _ => None,
    }
}

/// Where the badge goes: the icon's top right, kept inside `cell`. A key
/// hint sits at the bottom right.
fn badge_rect(cell: Rect, icon: Rect) -> Rect {
    let side = icon.width() * SIDE;
    let left = (icon.right() - side * OVERLAP).min(cell.right() - side);
    Rect::from_min_size(pos2(left, icon.top().max(cell.top())), Vec2::splat(side))
}

/// Draws `tag` on the button at `cell`. `icon` is where its icon is; a
/// button without one gets the text, as there is nothing to badge.
pub(crate) fn paint(ui: &Ui, cell: Rect, icon: Option<Rect>, tag: &str, active: bool) {
    if let (Some(icon), Some(badge)) = (icon, picture(tag)) {
        icons::paint(ui, badge_rect(cell, icon), badge);
        return;
    }
    ui.painter().text(
        cell.left_top() + vec2(2., 1.),
        Align2::LEFT_TOP,
        tag,
        FontId::proportional(9.),
        if active {
            theme::lit::toolbox_ink()
        } else {
            chrome::text()
        },
    );
}

/// How many times `output` draws `icon`, at any size.
#[cfg(test)]
pub(crate) fn icon_count(ctx: &Context, output: &FullOutput, icon: icons::Icon) -> usize {
    let name = format!("svg-icon/{icon:?}/");
    let textures = ctx.tex_manager();
    let ids: Vec<TextureId> = textures
        .read()
        .allocated()
        .filter(|(_, meta)| meta.name.starts_with(&name))
        .map(|(id, _)| *id)
        .collect();
    fn count(shape: &egui::Shape, ids: &[TextureId]) -> usize {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().map(|s| count(s, ids)).sum(),
            shape => usize::from(ids.contains(&shape.texture_id())),
        }
    }
    output.shapes.iter().map(|s| count(&s.shape, &ids)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_badge_stays_in_its_cell_and_leaves_the_icon_readable() {
        for width in [34., 40., 60., 90.] {
            let cell = Rect::from_min_size(pos2(10., 10.), vec2(width, 34.));
            let icon = Rect::from_center_size(cell.center(), Vec2::splat(32.));
            let badge = badge_rect(cell, icon);
            assert_eq!(badge.size(), Vec2::splat(16.));
            assert!(cell.contains_rect(badge), "{width}: {badge:?}");
            assert!(badge.left() >= icon.center().x, "{width}: {badge:?}");
        }
    }

    #[test]
    fn only_item_and_unit_have_pictures() {
        assert_eq!(picture("Item"), Some(icons::Icon::ListMesh));
        assert_eq!(picture("Unit"), Some(icons::Icon::BadgeUnit));
        for tag in ["Opt", "Len", "Free"] {
            assert_eq!(picture(tag), None, "{tag} stays text");
        }
    }
}
