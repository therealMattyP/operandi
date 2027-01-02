//! Show Me Where (UIC-333): what it opens, and what ends it.
use crate::tests::{box_app, draw, key, pointer};
use crate::toolbox::Category;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// Asks for `line` and draws until it points at something or says where.
fn ask(a: &mut Operandi, ctx: &Context, line: &str) -> std::result::Result<(), String> {
    let _ = draw(a, ctx, SIZE, vec![]);
    a.show_where(line, line);
    for _ in 0..120 {
        let _ = draw(a, ctx, SIZE, vec![]);
        if let Some(found) = a.pointing() {
            return found;
        }
    }
    panic!("still looking for {line}");
}

#[test]
fn it_opens_the_tab_and_the_next_click_or_key_ends_it() {
    let (mut a, ctx) = (box_app(), Context::default());
    a.execute("Polygons");
    a.category = Category::Create;
    // On the open tab: nothing else moves.
    assert_eq!(ask(&mut a, &ctx, "Cube"), Ok(()));
    assert_eq!(a.category, Category::Create);
    // On another tab, whatever its set.
    assert_eq!(ask(&mut a, &ctx, "Edge Bevel"), Ok(()));
    assert_eq!(a.category, Category::Edge);
    assert!(a.editor.session.live.is_none(), "it only points");
    let _ = draw(&mut a, &ctx, SIZE, vec![key(Key::F12)]);
    assert!(!a.show_where_on());

    a.layouts.left_collapsed = true;
    assert_eq!(ask(&mut a, &ctx, "Edge Bevel"), Ok(()));
    assert!(!a.layouts.left_collapsed, "a collapsed tool bar opens");
    let at = a.viewport_rect.center();
    let _ = draw(&mut a, &ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    assert!(!a.show_where_on());
}

#[test]
fn the_mode_bar_and_the_3d_view_count_too() {
    let (mut a, ctx) = (box_app(), Context::default());
    let tab = a.category;
    for line in ["Polygons", "3D View", "Falloff Linear"] {
        assert_eq!(ask(&mut a, &ctx, line), Ok(()), "{line}");
        assert_eq!(a.category, tab);
    }
}

#[test]
fn a_folded_section_opens_only_when_the_button_is_in_it() {
    let (mut a, ctx) = (box_app(), Context::default());
    a.execute("Polygons");
    a.category = Category::Create;
    let _ = draw(&mut a, &ctx, SIZE, vec![]);
    let sections = a.sections_of(&a.tab_form(Category::Create));
    assert!(sections.len() > 1, "{sections:?}");
    a.create_folded.extend(sections.iter().cloned());
    let folded = a.create_folded.len();
    assert_eq!(ask(&mut a, &ctx, "Cube"), Ok(()));
    assert_eq!(a.create_folded.len(), folded - 1);
}

#[test]
fn a_command_with_no_button_gets_its_menu_and_the_tab_stays() {
    let (mut a, ctx) = (box_app(), Context::default());
    let tab = a.category;
    let said = ask(&mut a, &ctx, "operandi.help.tips").unwrap_err();
    assert!(said.ends_with("in the menus: Help > Tips"), "{said}");
    let said = ask(&mut a, &ctx, "operandi.help.lessons").unwrap_err();
    assert!(said.contains("no button"), "{said}");
    assert_eq!(a.category, tab);
}

/// Every command Find lists has a button, a menu path or a tab to name: run
/// by hand, it draws thousands of frames.
#[test]
#[ignore = "slow: every button of every tab"]
fn every_button_is_found() {
    let (mut a, ctx) = (box_app(), Context::default());
    let mut lost = Vec::new();
    // SHOW_WHERE_PART=2/4 does every fourth, from the second.
    let part = std::env::var("SHOW_WHERE_PART").unwrap_or("1/1".into());
    let (from, of) = part.split_once('/').expect("a part is from/of");
    let (from, of): (usize, usize) = (from.parse().unwrap(), of.parse().unwrap());
    for (name, line) in a.find_lines().into_iter().skip(from - 1).step_by(of) {
        if let Err(said) = ask(&mut a, &ctx, &line)
            && said.contains("Find")
        {
            lost.push(format!("{name}: {line}"));
        }
    }
    assert!(lost.is_empty(), "{}: {lost:#?}", lost.len());
}
