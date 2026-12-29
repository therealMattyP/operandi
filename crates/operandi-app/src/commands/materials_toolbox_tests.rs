//! Every button of the Dynamic Toolbox's Materials tools works in
//! Materials mode, and the set shows there in place of the Polygons group
//! (Jason, 2026-12-24).
use super::items_toolbox_tests::lines;
use crate::form::command_form::{self as cf, Control, FormRef, Item};
use crate::*;

const SHIPPED: &str = "toolbox.dynamic";

fn app_with_forms() -> Operandi {
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&crate::layouts_tests::data_root(), &ctx);
    a.load_palettes();
    a
}

/// The section headers the Dynamic Toolbox draws now.
fn sections(a: &Operandi) -> Vec<String> {
    cf::plan(&a.forms, SHIPPED, a.form_level(), &|l| a.line_enabled(l))
        .into_iter()
        .filter_map(|item| match item {
            Item::Section { label, .. } => Some(label),
            _ => None,
        })
        .collect()
}

/// A cube in Materials mode with its two Red polygons selected.
fn red_region() -> Operandi {
    let mut a = Operandi::empty();
    a.execute("Cube New Unit");
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = [0, 1].into_iter().collect();
    a.execute("poly.setMaterial Red");
    a.editor.scene.selection.faces = [0].into_iter().collect();
    a.run(Command::EnterTagMode { convert: true });
    assert!(a.tag_mode_active());
    assert_eq!(a.editor.scene.selection.faces.len(), 2);
    a
}

#[test]
fn every_materials_tool_works_in_materials_mode() {
    let forms = app_with_forms();
    let lines = lines(&forms.forms.get("toolbox.materials").unwrap().controls);
    assert!(lines.len() > 18, "{lines:?}");
    for line in lines {
        let mut a = red_region();
        // Something to undo the hiding of, to paste, and to switch from.
        match line.as_str() {
            "Unhide" => a.execute("Hide Selected"),
            "Paste Selection" => a.execute("Copy Selection"),
            "operandi.select.polygonTagType type:material" => {
                a.execute("operandi.select.polygonTagType type:part")
            }
            _ => {}
        }
        let before = a.editor.scene.clone();
        a.last_failure = None;
        assert!(a.line_enabled(&line), "{line} is greyed");
        a.execute(&line);
        assert!(a.last_failure.is_none(), "{line}: {}", a.status);
        let did = a.editor.scene != before
            || a.editor.session.has_active_task()
            || a.open_dialog().is_some()
            || a.status == "Copied";
        assert!(did, "{line} did nothing: {}", a.status);
        // Outline's edges need Edges mode; nothing else leaves the mode.
        assert_eq!(a.tag_mode_active(), line != "Boundary", "{line}");
    }
}

#[test]
fn materials_mode_shows_its_own_tools_and_polygons_mode_the_polygon_ones() {
    let mut a = app_with_forms();
    let materials = [
        "Assign",
        "Click Picks By",
        "Select",
        "Show",
        "Edit",
        "Shape",
    ];
    a.execute("Cube New Unit");
    a.run(Command::Mode(Mode::Polygon));
    let polygons = sections(&a);
    assert!(polygons.iter().all(|s| !materials.contains(&s.as_str())));
    a.run(Command::EnterTagMode { convert: false });
    assert_eq!(sections(&a), materials);
    assert_eq!(
        a.edited_group(SHIPPED),
        Some(Ok(format!("{SHIPPED}#4"))),
        "the pencil edits the group that shows"
    );
    // A toolbox from before the Materials group keeps its Polygons tools
    // in Materials mode.
    let mut old = a.forms.get(SHIPPED).unwrap().clone();
    let is_materials =
        |c: &Control| matches!(&c.form, Some(FormRef::Inline(g)) if g.label == "Materials");
    old.controls.retain(|c| !is_materials(c));
    a.forms.save(old).unwrap();
    assert_eq!(sections(&a), polygons);
}
