//! A user's own toolbox tabs (toolbox_user_tabs.rs, Jason 2026-12-22):
//! any form can be a tab of a tool set, kept across restarts, or float.
use crate::layouts_tests::{data_root, frames, launch};
use crate::panel_popover::PopPanel;
use crate::toolbox::{Category, ToolSet};
use crate::*;
use std::path::Path;

fn app(root: &Path) -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = launch(root, &ctx);
    a.load_palettes();
    a.load_form_groups();
    frames(&mut a, &ctx, 2);
    (a, ctx)
}

const DYNAMIC: &str = "toolbox.dynamic";

/// Add as Toolbox Tab puts the form after the set's own tabs, opens it,
/// and the strip names it by the form's name; it is back after a restart.
#[test]
fn a_form_becomes_a_tab_and_stays_after_a_restart() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute(&format!("operandi.toolbox.addTab form:{DYNAMIC} set:Model"));
    assert!(a.last_failure.is_none(), "{}", a.status);
    let tabs = a.set_tabs(ToolSet::Model);
    assert_eq!(tabs.last(), Some(&Category::User(0)));
    assert_eq!(a.layouts.tool_set, ToolSet::Model);
    assert_eq!(a.shown_category(), Some(Category::User(0)));
    assert_eq!(a.tab_form(Category::User(0)), DYNAMIC);
    assert_eq!(a.category_tab_label(Category::User(0)), "Dynamic Toolbox");
    frames(&mut a, &ctx, 2);
    assert!(
        a.toolbox_rects.contains_key("Category Dynamic Toolbox"),
        "the strip draws it"
    );
    // Not in the other sets.
    assert!(!a.set_tabs(ToolSet::Uv).contains(&Category::User(0)));
    let (b, _) = app(&root);
    assert_eq!(b.layouts.user_tabs.len(), 1);
    assert!(b.set_tabs(ToolSet::Model).contains(&Category::User(0)));
}

/// Remove From Toolbox takes the tab off and opens the set's first tab;
/// the form itself stays.
#[test]
fn removing_a_tab_keeps_the_form() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.execute(&format!("operandi.toolbox.addTab form:{DYNAMIC}"));
    a.execute(&format!("operandi.toolbox.removeTab form:{DYNAMIC}"));
    assert!(a.layouts.user_tabs.is_empty());
    assert!(!a.is_user_tab(DYNAMIC));
    assert_eq!(a.shown_category(), a.layouts.tool_set.first_category());
    assert!(a.forms.get(DYNAMIC).is_some());
    a.last_failure = None;
    a.execute(&format!("operandi.toolbox.removeTab form:{DYNAMIC}"));
    assert!(a.status.contains("isn't one of your tabs"), "{}", a.status);
}

/// A form that isn't there, or one written inside another, is refused.
#[test]
fn only_a_whole_form_can_be_a_tab() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.execute("operandi.toolbox.addTab form:toolbox.nowhere");
    assert!(a.status.contains("no form"), "{}", a.status);
    a.execute("operandi.toolbox.addTab form:toolbox.create#1");
    assert!(a.status.contains("whole form"), "{}", a.status);
    assert!(a.layouts.user_tabs.is_empty());
}

/// The tab takes part in the set's tab order like the others, saved as
/// form:<id>.
#[test]
fn a_user_tab_can_be_reordered() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.execute(&format!("operandi.toolbox.addTab form:{DYNAMIC} set:UV"));
    let order = a.tab_order_query("set:UV order:?").unwrap();
    assert_eq!(order, format!("UV,form:{DYNAMIC}"));
    a.execute(&format!(
        "operandi.toolbox.tabOrder set:UV order:{{form:{DYNAMIC},UV}}"
    ));
    assert_eq!(
        a.ordered_tabs_for_test(ToolSet::Uv),
        vec![Category::User(0), Category::Uv]
    );
}

/// Float It opens the form beside the pointer, pinned.
#[test]
fn float_it_pins_the_form_beside_the_pointer() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.float_form(DYNAMIC);
    let open = a.panel_popovers.active.as_ref().expect("open");
    assert_eq!(open.panel, PopPanel::Form(DYNAMIC.into()));
    assert!(open.pinned);
}
