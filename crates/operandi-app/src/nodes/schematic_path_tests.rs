//! Level addresses, breadcrumbs, view memory and command words of the
//! unified Schematic (schematic_path.rs; NG-81, NG-82, NG-360, NG-361).
//! First drafted by a local model (qwen2.5-coder:14b) from a worked
//! example, then reviewed and mutation-checked.
use crate::nodes::schematic_path::*;

fn crumb(address: &str, label: &str) -> Crumb {
    Crumb {
        address: LevelAddress::parse(address).unwrap(),
        label: label.to_string(),
    }
}

fn label(c: Option<&Crumb>) -> Option<&str> {
    c.map(|c| c.label.as_str())
}

#[test]
fn level_addresses_split_into_domain_and_id() {
    let rig = LevelAddress::parse("rig").unwrap();
    assert_eq!((rig.domain(), rig.id(), rig.number()), ("rig", None, None));
    let material = LevelAddress::parse("material:42").unwrap();
    assert_eq!(material.domain(), "material");
    assert_eq!(material.number(), Some(42));
    let named = LevelAddress::parse("material:abc").unwrap();
    assert_eq!((named.id(), named.number()), (Some("abc"), None));
    let trimmed = LevelAddress::parse("  mtlx:7 ").unwrap();
    assert_eq!(trimmed.to_string(), "mtlx:7");
    assert_eq!(trimmed, LevelAddress::of(MTLX, 7));
    assert_eq!(LevelAddress::rig().to_string(), RIG);
}

#[test]
fn malformed_level_addresses_are_refused() {
    for bad in [
        "",
        "Rig",
        "material:",
        "material:4/x",
        "a b",
        "material:4:5",
    ] {
        assert!(LevelAddress::parse(bad).is_err(), "{bad:?} was accepted");
    }
}

#[test]
fn a_page_address_is_the_level_then_the_page() {
    let level = LevelAddress::of(MATERIAL, 3);
    assert_eq!(level.page(DEFAULT_PAGE), "material:3/Workspace");
}

#[test]
fn a_path_knows_where_it_is_and_where_up_goes() {
    let empty = LevelPath(vec![]);
    assert_eq!((label(empty.here()), label(empty.up())), (None, None));
    let top = LevelPath(vec![crumb("rig", SCENE)]);
    assert_eq!((label(top.here()), label(top.up())), (Some(SCENE), None));
    let deep = LevelPath(vec![
        crumb("rig", SCENE),
        crumb("material:4", "Wood"),
        crumb("mtlx:9", "Grain"),
    ]);
    assert_eq!(deep.text(), "Scene › Wood › Grain");
    assert_eq!(label(deep.here()), Some("Grain"));
    assert_eq!(label(deep.up()), Some("Wood"));
}

#[test]
fn view_memory_gives_back_the_view_a_page_was_left_with() {
    let mut memory = ViewMemory::default();
    assert_eq!(memory.show("rig/Workspace", ([1.0, 2.0], 1.5)), None);
    // Staying on the same page keeps the live view.
    assert_eq!(memory.show("rig/Workspace", ([1.0, 2.0], 1.5)), None);
    let mut memory = ViewMemory::default();
    assert_eq!(memory.show("a/W", ([0.0, 0.0], 1.0)), None);
    assert_eq!(memory.show("b/W", ([5.0, 6.0], 2.0)), None);
    assert_eq!(
        memory.show("a/W", ([9.0, 9.0], 3.0)),
        Some(([5.0, 6.0], 2.0))
    );
    assert_eq!(
        memory.show("b/W", ([7.0, 7.0], 0.5)),
        Some(([9.0, 9.0], 3.0))
    );
}

#[test]
fn command_words_are_read_by_name() {
    let line = "level:material:4 page:Workspace";
    assert_eq!(word_arg(line, "level").as_deref(), Some("material:4"));
    assert_eq!(word_arg(line, "page").as_deref(), Some("Workspace"));
    assert_eq!(word_arg(line, "zoom"), None);
    let braced = "page:{My Page} level:rig";
    assert_eq!(word_arg(braced, "page").as_deref(), Some("My Page"));
    assert_eq!(word_arg(braced, "level").as_deref(), Some("rig"));
    assert_eq!(
        word_arg("level:rig level:mtlx:2", "level").as_deref(),
        Some("rig")
    );
    assert_eq!(word_arg("", "level"), None);
}
