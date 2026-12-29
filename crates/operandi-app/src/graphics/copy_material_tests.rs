//! An Instancer's copies show the materials of the item they copy, the way
//! renders do: a group masked to that item (the material a mesh gets with
//! M in Items mode) colours its copies too. They used to stay grey.
use crate::graphics::instance_draw_tests::picture;
use crate::*;
use operandi_core::shader_tree::{GroupMask, ItemMask, NewLayer, NodeKind};

/// Orange, either on the default material or in a group masked to the
/// item that is copied; as a colour or as light the material gives off.
fn paint(a: &mut Operandi, masked: bool, luminous: bool) {
    let scene = &mut a.editor.scene;
    let copied = scene
        .items
        .iter()
        .find_map(|i| i.replicator.as_deref().map(|r| r.prototype))
        .expect("an Instancer");
    let tree = &mut scene.shader_tree;
    let material = if masked {
        let group = tree.add(NewLayer::Group, None).unwrap();
        let mut node = tree.get(group).unwrap().clone();
        node.kind = NodeKind::Group(GroupMask {
            item: ItemMask::Item(copied),
            ..Default::default()
        });
        tree.replace(node).unwrap();
        tree.add(NewLayer::Material, Some(group)).unwrap()
    } else {
        tree.material_for_tag("Default").unwrap()
    };
    let mut node = tree.get(material).unwrap().clone();
    let NodeKind::Material(m) = &mut node.kind else {
        panic!("a material")
    };
    if luminous {
        m.luminous_color = [1., 0.2, 0.];
        m.luminous_intensity = 5.;
    } else {
        m.diffuse_color = [1., 0.1, 0.];
    }
    tree.replace(node).unwrap();
}

/// How many pixels are clearly orange rather than grey.
fn orange(rgba: &[u8]) -> usize {
    rgba.chunks(4)
        .filter(|c| c[0] > c[2].saturating_add(60))
        .count()
}

#[test]
fn copies_show_the_material_masked_to_the_item_they_copy() {
    use crate::view_display::Style;
    for (style, luminous) in [
        (Style::Shaded, false),
        (Style::Advanced, false),
        (Style::Advanced, true),
    ] {
        // Drawn as one batch, and one by one.
        for instancing in [true, false] {
            let shown = |masked: bool| {
                picture(6, instancing, &|a| {
                    a.display.settings.active.style = style;
                    a.display.settings.inactive.style = style;
                    paint(a, masked, luminous);
                })
                .map(|(rgba, _)| orange(&rgba))
            };
            let (Some(on_all), Some(masked)) = (shown(false), shown(true)) else {
                return; // no graphics here
            };
            let case = format!("{style:?}, luminous {luminous}, instanced {instancing}");
            assert!(on_all > 1_000, "{case}: the scene shows {on_all}");
            assert!(
                masked.abs_diff(on_all) * 50 < on_all,
                "{case}: {masked} orange pixels, {on_all} without the mask"
            );
        }
    }
}
