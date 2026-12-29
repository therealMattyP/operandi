//! Action Center rule sheet v6, step 5: the menu table, seen from the app.
//! The toolbar menu's order and ticks, the toolbar label, and every way
//! of choosing a mode (the menu, the `action center` command and pies, a
//! workbench preset's lines, the Default Action Center preferences)
//! landing on the same centre and axis. The table itself is tested in
//! core (`action_center_modes.rs`).
use crate::defaults_preferences::{Axis, Center, DefaultsPreferences};
use crate::view::action_center_menu::{Pick, lines};
use crate::*;
use operandi_core::element_center::CenterPress;
use operandi_core::{ACTION_CENTER_MODES as MODES, AxisRule, CentreRule, NamedMode};

/// A box in Polygon mode with one polygon selected, so every mode has
/// something to stand on.
fn app() -> Operandi {
    let mut a = crate::tests::box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    a
}

fn rules(a: &Operandi) -> (Option<CentreRule>, Option<AxisRule>) {
    let c = a.editor.action_context;
    (c.centre_rule(), c.axis_rule())
}

fn mode(key: &str) -> &'static NamedMode {
    NamedMode::named(key).unwrap()
}

/// The menu's rows, top to bottom, with the tick on what is in force.
#[test]
fn the_menu_is_the_rule_sheets_in_order_with_separators() {
    let a = app();
    assert_eq!(
        a.action_center_menu_text(),
        [
            "✓ (none)",
            "Automatic",
            "Selection",
            "Selection Border",
            "Selection Center Auto Axis",
            "Element",
            "Screen",
            "Origin",
            "Parent",
            "Local",
            "Pivot",
            "Pivot Center Parent Axis",
            "―",
            "Center ▸",
            "  ✓ Automatic",
            "  Selection",
            "  Selection Border",
            "  Element",
            "  Screen",
            "  Origin",
            "  Parent",
            "  Local",
            "  Pivot",
            "  ―",
            "  Part ▸",
            "Axis ▸",
            "  Automatic",
            "  Selection",
            "  Element",
            "  Screen",
            "  Origin",
            "  Parent",
            "  Local",
            "  Pivot",
            "―",
            "Item World",
            "Item Local",
            "Item Parent",
        ]
    );
}

/// Jason 2026-12-20: the button shows one word for the centre in use;
/// the menu keeps the full names.
#[test]
fn the_toolbar_label_is_one_word_for_the_centre() {
    let mut a = app();
    assert_eq!(a.action_center_label(), "Action Center");
    for (key, label) in [
        ("automatic", "Automatic"),
        ("selection", "Selection"),
        ("selection border", "Border"),
        ("selection center auto axis", "Selection"),
        ("element", "Element"),
        ("screen", "Screen"),
        ("origin", "Origin"),
        ("parent", "Parent"),
        ("local", "Local"),
        ("pivot", "Pivot"),
        ("pivot center parent axis", "Pivot"),
        ("item world", "Pivot"),
        ("item local", "Pivot"),
        ("item parent", "Pivot"),
        ("none", "Action Center"),
    ] {
        a.choose_pick(Pick::Mode(mode(key)));
        assert_eq!(a.action_center_label(), label, "{key}");
    }
    // A mixed pair from the lists shows its centre only.
    a.choose_pick(Pick::Mode(mode("selection")));
    a.choose_pick(Pick::Axis(AxisRule::Screen));
    assert_eq!(a.action_center_label(), "Selection");
    // Every word the button can show is in its width list (UIC-330).
    let words = crate::view::action_center_menu::action_center_words();
    for m in &MODES {
        a.choose_pick(Pick::Mode(m));
        assert!(words.contains(&a.action_center_label()), "{}", m.name);
    }
}

/// Every named mode: the menu pick, the typed command (what a pie slot
/// runs), a workbench preset's lines and the pie's tick all agree on its
/// pair.
#[test]
fn every_named_mode_is_the_same_pair_however_it_is_chosen() {
    for m in &MODES {
        let pair = (Some(m.centre), Some(m.axis));
        // The menu.
        let mut menu = app();
        menu.choose_pick(Pick::Mode(m));
        assert_eq!(rules(&menu), pair, "menu: {}", m.name);
        let ticked: Vec<String> = menu
            .action_center_menu_text()
            .into_iter()
            .filter(|l| l.starts_with('✓'))
            .collect();
        assert!(ticked.contains(&format!("✓ {}", m.name)), "{ticked:?}");
        // The command, from another mode, with the phrase and with the
        // menu's own name.
        for words in [m.phrase(), m.name.to_owned()] {
            let mut typed = app();
            typed.choose_pick(Pick::Mode(mode("local")));
            typed.execute(&format!("Action Center {words}"));
            assert_eq!(rules(&typed), pair, "command: {words}: {}", typed.status);
            assert_eq!(
                typed.editor.action_context, menu.editor.action_context,
                "{words}"
            );
        }
        // A pie slot with that command shows the mode's tick.
        let slot = menu.pie_status(&format!("Action Center {}", m.phrase()));
        assert!(slot.enabled, "{}", m.name);
        assert_eq!(slot.mark, crate::pie_menu::Mark::Choice(true), "{}", m.name);
        // A workbench preset's lines put it back from (none).
        let saved = lines(&menu.editor.action_context);
        let mut restored = app();
        for line in &saved {
            restored.execute(line);
        }
        assert_eq!(rules(&restored), rules(&menu), "{saved:?}");
    }
}

#[test]
fn the_center_and_axis_lists_change_one_part_only() {
    for m in &MODES {
        for centre in CentreRule::LIST {
            let mut a = app();
            a.choose_pick(Pick::Mode(m));
            let before = a.editor.action_context;
            a.execute(&format!("Action Center {}", Pick::Centre(centre).phrase()));
            assert_eq!(rules(&a).0, Some(centre), "{}", a.status);
            assert_eq!(a.editor.action_context.axis, before.axis, "{}", m.name);
        }
        for axis in AxisRule::LIST {
            let mut a = app();
            a.choose_pick(Pick::Mode(m));
            let before = a.editor.action_context;
            a.choose_pick(Pick::Axis(axis));
            assert_eq!(rules(&a).1, Some(axis), "{}: {}", m.name, a.status);
            assert_eq!(rules(&a).0, before.centre_rule(), "{}", m.name);
        }
    }
    // The lists tick their own part.
    let mut a = app();
    a.choose_pick(Pick::Mode(mode("pivot center parent axis")));
    let text = a.action_center_menu_text();
    assert!(text.contains(&"  ✓ Pivot".to_owned()), "{text:?}");
    assert!(text.contains(&"  ✓ Parent".to_owned()), "{text:?}");
    // The two entries with that pair are both in force.
    assert!(text.contains(&"✓ Pivot Center Parent Axis".to_owned()));
    assert!(text.contains(&"✓ Item Parent".to_owned()));
    assert!(!text.contains(&"✓ Pivot".to_owned()));
}

/// The mixing rule: Element in either list makes presses pick; taking it
/// out again stops them.
#[test]
fn element_in_either_list_makes_presses_pick() {
    let mut a = app();
    a.choose_pick(Pick::Mode(mode("origin")));
    assert_eq!(a.editor.action_context.press(), CenterPress::Stay);
    a.choose_pick(Pick::Axis(AxisRule::Element));
    assert_eq!(
        rules(&a),
        (Some(CentreRule::Origin), Some(AxisRule::Element))
    );
    assert_eq!(a.editor.action_context.press(), CenterPress::Pick);
    assert!(a.status.starts_with("Element:"), "{}", a.status);
    a.choose_pick(Pick::Axis(AxisRule::Origin));
    assert_eq!(a.editor.action_context.press(), CenterPress::Stay);
    a.choose_pick(Pick::Centre(CentreRule::Element));
    assert_eq!(
        rules(&a),
        (Some(CentreRule::Element), Some(AxisRule::Origin))
    );
    assert_eq!(a.editor.action_context.press(), CenterPress::Pick);
    // The named mode is in force at once, unpicked.
    a.choose_pick(Pick::Mode(mode("element")));
    assert_eq!(a.editor.action_context, ActionContext::ELEMENT_UNPICKED);
}

/// The Default Action Center preferences list the table's rules, start a
/// session on them, and remember the last pair for Last Selected.
#[test]
fn the_preferences_start_and_remember_the_tables_rules() {
    let centres: Vec<&str> = Center::all().into_iter().map(Center::label).collect();
    assert_eq!(centres.first(), Some(&"None"));
    assert_eq!(centres.last(), Some(&"Last Selected"));
    assert_eq!(
        centres[1..centres.len() - 1],
        CentreRule::LIST.map(CentreRule::name)
    );
    let axes: Vec<&str> = Axis::all().into_iter().map(Axis::label).collect();
    assert_eq!(axes[..axes.len() - 1], AxisRule::LIST.map(AxisRule::name));
    // The factory defaults are (none).
    let mut a = app();
    a.apply_tool_defaults();
    assert_eq!(a.editor.action_context, ActionContext::default());
    // Every named mode comes back as itself through Last Selected.
    for m in &MODES {
        let mut a = app();
        a.defaults_preferences.component_center = Center::LastSelected;
        a.defaults_preferences.component_axis = Axis::LastSelected;
        a.choose_pick(Pick::Mode(m));
        let chosen = rules(&a);
        a.remember_action_context();
        // Saved by name and read back.
        let text = serde_json::to_string(&a.defaults_preferences).unwrap();
        a.defaults_preferences = serde_json::from_str::<DefaultsPreferences>(&text).unwrap();
        a.editor.action_context = ActionContext::default();
        a.apply_tool_defaults();
        assert_eq!(rules(&a), chosen, "{}", m.name);
    }
    // A fixed default: Pivot's centre with the parent's axes.
    let mut a = app();
    a.defaults_preferences.component_center = Center::Rule(CentreRule::Pivot);
    a.defaults_preferences.component_axis = Axis::Rule(AxisRule::Parent);
    a.apply_tool_defaults();
    assert!(a.editor.action_context.is(mode("pivot center parent axis")));
    // Files from before the table still read.
    let old = r#"{"version":1,"component_center":"Selection","component_axis":"World","item_center":"Origin","item_axis":"WorkPlaneXy","last_item_axis":"Selection"}"#;
    let d: DefaultsPreferences = serde_json::from_str(old).unwrap();
    assert_eq!(d.component_center, Center::Rule(CentreRule::Selection));
    assert_eq!(d.component_axis, Axis::default());
    assert_eq!(d.item_center, Center::Rule(CentreRule::Origin));
    assert_eq!(d.item_axis, Axis::WorkPlane(2));
    assert_eq!(d.last_item_axis, Axis::Rule(AxisRule::Selection));
    assert_eq!(
        d.action_context(Mode::Item).axis,
        AxisOrientation::Workplane(2)
    );
}

/// ACR-Q38 and ACR-Q49: with the work plane fixed to an upright plane, the
/// handle's arrows under (none), Automatic and Origin (and with Origin's
/// axes from the Axis list) are that plane's. With the automatic work
/// plane they are the world's whatever the view.
#[test]
fn the_handle_follows_a_work_plane_set_off_world() {
    use operandi_core::scene::Workplane;
    let world = [DVec3::X, DVec3::Y, DVec3::Z];
    // The plane's normal on Y.
    let yz = [-DVec3::Y, DVec3::X, DVec3::Z];
    let xy = [DVec3::X, DVec3::Z, -DVec3::Y];
    let arrows = |a: &mut Operandi, tool: Tool| {
        a.activate(tool);
        let out = [0, 1, 2].map(|axis| a.handle_axis(axis));
        a.run(Command::Cancel);
        out
    };
    let same = |got: [DVec3; 3], want: [DVec3; 3], what: &str| {
        for (g, w) in got.iter().zip(want) {
            assert!(g.distance(w) < 1e-9, "{what}: {got:?}");
        }
    };
    for (plane, axes) in [(1, yz), (2, xy)] {
        let mut a = app();
        a.run(Command::Workplane(Workplane {
            rotation: None,
            fixed: true,
            plane,
            center: DVec3::ZERO,
        }));
        for tool in [Tool::Move, Tool::Rotate, Tool::Scale] {
            a.choose_pick(Pick::Mode(mode("none")));
            same(arrows(&mut a, tool), axes, "(none)");
            a.choose_pick(Pick::Mode(mode("automatic")));
            same(arrows(&mut a, tool), axes, "Automatic");
            a.choose_pick(Pick::Axis(AxisRule::Origin));
            same(arrows(&mut a, tool), axes, "Automatic + Origin axis");
            a.choose_pick(Pick::Mode(mode("origin")));
            same(arrows(&mut a, tool), axes, "Origin");
        }
        // Back on the automatic plane: the world's, even with that plane
        // still named.
        a.run(Command::Workplane(Workplane {
            rotation: None,
            fixed: false,
            plane,
            center: DVec3::ZERO,
        }));
        a.choose_pick(Pick::Mode(mode("automatic")));
        same(arrows(&mut a, Tool::Move), world, "automatic work plane");
    }
}

/// Part, which the rule sheet doesn't have, keeps its phrase and its
/// place in the Center list.
#[test]
fn part_keeps_its_phrase() {
    let mut a = app();
    a.execute("Action Center Part");
    assert!(matches!(
        a.editor.action_context.center,
        CenterMode::Part(_)
    ));
    assert_eq!(a.action_center_label(), "Part");
    assert_eq!(lines(&a.editor.action_context), ["action center part"]);
    // Changing only the axis keeps the part box.
    a.choose_pick(Pick::Axis(AxisRule::Origin));
    assert!(matches!(
        a.editor.action_context.center,
        CenterMode::Part(_)
    ));
    assert_eq!(a.action_center_label(), "Part");
}
