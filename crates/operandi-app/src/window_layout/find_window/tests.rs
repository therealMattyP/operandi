//! Find, as a user drives it: keys and clicks on the window it drew.
//!
//! 1. The key opens it by the pointer; the key again, Esc, a click outside
//!    and a pick close it; the pointer leaving doesn't.
//! 2. The sections and their order, per selection mode.
//! 3. Convert To: the header's count is what the command gets, and the
//!    selection and mode come back (polygons are the strict exception).
//! 4. A picked item is selected and shown in the Items list; the view moves
//!    only with Shift or the Frame button.
//! 5. Hidden and locked items are found, marked and left as they are.
//! 6. Every Shader Tree row is found with its group; a picked one is
//!    selected and shown, its panel in front.
//! 7. What kits add is found while they are on; falloffs, panels, layouts
//!    and recent files are found too.
//! 8. Selection sets, parts and vertex maps are found on every mesh; a pick
//!    selects that mesh's elements, or the map in its panel.
//! 9. A scene of 100,000 items searches within a frame or two.
use super::results::{Pick, Row, Section};
use super::ui::RECTS;
use super::*;
use crate::materials::shading_panel::ShaderKey;
use crate::panel_registry::PanelKind;
use crate::tests::{PLATFORM_CMD, box_app, draw, draw_held, key, pointer};
use glam::DVec3;
use operandi_core::shader_tree::{NewLayer, Node, NodeId, NodeKind, ShaderTree, TagMask};
use operandi_python::kit_jobs;

const SIZE: Vec2 = vec2(1440., 900.);
const AT: Pos2 = pos2(500., 200.);

struct Test {
    a: Operandi,
    ctx: Context,
}

impl Test {
    fn of(a: Operandi) -> Test {
        let mut t = Test {
            a,
            ctx: Context::default(),
        };
        t.frame(vec![]);
        t.frame(vec![Event::PointerMoved(AT)]);
        t
    }

    /// A box, in `mode`, with Find open.
    fn opened(mode: Mode) -> Test {
        let mut a = box_app();
        a.run(Command::Mode(mode));
        let mut t = Test::of(a);
        t.open();
        t
    }

    fn open(&mut self) {
        self.a.execute("find");
        self.frame(vec![]);
        assert!(self.is_open());
    }

    fn frame(&mut self, events: Vec<Event>) {
        draw(&mut self.a, &self.ctx, SIZE, events);
    }

    fn is_open(&self) -> bool {
        self.a.panel_popovers.find.open.is_some()
    }

    fn find(&self) -> &Open {
        self.a.panel_popovers.find.open.as_ref().expect("Find open")
    }

    /// Types over what is in the field.
    fn search(&mut self, text: &str) {
        let open = self.a.panel_popovers.find.open.as_mut();
        open.unwrap().text.clear();
        self.frame(vec![Event::Text(text.into())]);
        assert_eq!(self.find().text, text);
    }

    fn section(&self, title: &str) -> &Section {
        let sections = &self.find().results.sections;
        sections
            .iter()
            .find(|s| s.title == title)
            .unwrap_or_else(|| panic!("no {title} in {:?}", self.titles()))
    }

    fn titles(&self) -> Vec<&str> {
        let sections = &self.find().results.sections;
        sections.iter().map(|s| s.title.as_str()).collect()
    }

    fn row(&self, section: &str, name: &str) -> &Row {
        let rows = &self.section(section).rows;
        rows.iter()
            .find(|r| r.name == name)
            .unwrap_or_else(|| panic!("no {name} in {rows:#?}"))
    }

    fn click(&mut self, at: Pos2, modifiers: Modifiers) {
        for events in [
            vec![Event::PointerMoved(at)],
            vec![pointer(at, true, modifiers)],
            vec![pointer(at, false, modifiers)],
        ] {
            draw_held(&mut self.a, &self.ctx, SIZE, events, modifiers);
        }
    }

    /// Clicks the thing drawn as `name` ("name|type" for a row).
    fn click_on(&mut self, name: &str) {
        let at = rect(name).center();
        self.click(at, Modifiers::NONE);
    }

    /// Clicks a row of `section`; two sections can show the same name.
    fn pick(&mut self, section: &str, name: &str) {
        let pick = self.row(section, name).pick;
        let at = self.find().results.pickable().position(|r| r.pick == pick);
        let mut find = self.a.panel_popovers.find.open.take().unwrap();
        find.marked = at.expect("a row that can be picked");
        self.a.panel_popovers.find.open = Some(find);
        self.frame(vec![key(Key::Enter)]);
        self.frame(vec![]);
    }

    fn mode(&self) -> Mode {
        self.a.editor.scene.selection.mode
    }
}

fn rect(name: &str) -> Rect {
    RECTS.with(|r| {
        let r = r.borrow();
        let found = r.iter().find(|(n, _)| n == name);
        found.unwrap_or_else(|| panic!("{name} not in {r:#?}")).1
    })
}

fn chord(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// The box's top and one side selected in Polygons mode, Find open.
fn two_polygons() -> Test {
    let mut t = Test::opened(Mode::Polygon);
    t.a.editor.scene.selection.faces = vec![0].into();
    t
}

#[test]
fn it_opens_by_the_pointer_and_closes_four_ways() {
    let mut t = Test::opened(Mode::Polygon);
    assert_eq!(rect("window").min, AT);
    t.a.execute("find");
    t.frame(vec![]);
    assert!(!t.is_open(), "the command again");

    let press = |t: &mut Test| {
        let event = chord(Key::F, PLATFORM_CMD);
        draw_held(&mut t.a, &t.ctx, SIZE, vec![event], PLATFORM_CMD);
        t.frame(vec![]);
    };
    press(&mut t);
    assert!(t.is_open(), "the key");
    press(&mut t);
    assert!(!t.is_open(), "the key again, with the field focused");

    t.open();
    t.search("bev");
    t.frame(vec![key(Key::Escape)]);
    assert!(!t.is_open(), "Esc");

    t.open();
    assert_eq!(t.find().text, "", "it opens empty");
    let selection = t.a.editor.scene.selection.clone();
    let outside = rect("window").left_top() - vec2(60., 0.);
    t.click(outside, Modifiers::NONE);
    assert!(!t.is_open(), "a click outside");
    assert_eq!(t.a.editor.scene.selection, selection);
}

#[test]
fn the_pointer_leaving_never_closes_it() {
    let mut t = Test::of(box_app());
    t.a.ui_preferences.dismissal = crate::ui_preferences::Dismissal::RollOff;
    t.open();
    t.search("bev");
    let inside = rect("window").center();
    for at in [inside, pos2(20., 800.), pos2(1400., 20.)] {
        t.frame(vec![Event::PointerMoved(at)]);
        t.frame(vec![]);
    }
    assert_eq!(t.find().text, "bev");
}

#[test]
fn it_stays_on_screen_near_a_corner() {
    let mut t = Test::of(box_app());
    t.frame(vec![Event::PointerMoved(pos2(1430., 890.))]);
    t.open();
    assert!(Rect::from_min_size(Pos2::ZERO, SIZE).contains_rect(rect("window")));
}

#[test]
fn the_sections_follow_the_mode_in_a_fixed_order() {
    for (mode, own, sections) in [
        (
            Mode::Polygon,
            "Bevel",
            vec!["Commands", "Convert To Edges", "Convert To Vertices"],
        ),
        (
            Mode::Edge,
            "Edge Bevel",
            vec!["Commands", "Convert To Vertices", "Convert To Polygons"],
        ),
        (
            Mode::Vertex,
            "Vertex Bevel",
            vec!["Commands", "Convert To Edges", "Convert To Polygons"],
        ),
        (Mode::Item, "", vec!["Commands in other modes"]),
    ] {
        let mut t = Test::opened(mode);
        t.search("bev");
        assert_eq!(t.titles(), sections, "{mode:?}");
        if mode == Mode::Item {
            let row = t.row("Commands in other modes", "Edge Bevel");
            assert_eq!(row.why.as_deref(), Some("Switch to Edges mode first"));
            assert_eq!(t.find().results.pickable().count(), 0);
        } else {
            assert_eq!(t.section("Commands").rows[0].name, own);
        }
    }
}

#[test]
fn before_typing_it_offers_recent_commands_and_the_modes_own() {
    let mut t = Test::opened(Mode::Polygon);
    assert_eq!(t.titles(), ["Polygon commands"]);
    t.search("triple");
    t.pick("Commands", "Triple");
    assert!(!t.is_open(), "a pick closes it");
    t.open();
    assert_eq!(t.titles(), ["Recent", "Polygon commands"]);
    assert_eq!(t.section("Recent").rows[0].name, "Triple");
    let own = &t.section("Polygon commands").rows;
    assert!(own.iter().all(|r| r.name != "Triple"), "listed once");
}

/// DForm was Bend++, and has the tool bar place of Bend, Taper, Twist and
/// Bulge (2026-12-31): all those names find it.
#[test]
fn an_older_name_finds_a_renamed_tool() {
    let mut t = Test::opened(Mode::Polygon);
    for text in ["dform", "bend++", "bend", "taper", "twist", "bulge"] {
        t.search(text);
        t.row("Commands", "DForm");
    }
    // Edge Bevel has Edge Chamfer's place (2027-01-02).
    let mut t = Test::opened(Mode::Edge);
    t.search("edge chamfer");
    t.row("Commands", "Edge Bevel");
}

#[test]
fn a_tool_that_finds_its_edges_itself_keeps_the_polygon_selection() {
    let mut t = two_polygons();
    t.search("bev");
    assert_eq!(t.section("Convert To Edges").gives, "4 edges, the outline");
    assert_eq!(t.section("Convert To Vertices").gives, "4 points");
    let selection = t.a.editor.scene.selection.clone();
    t.pick("Convert To Edges", "Edge Bevel");
    assert!(!t.is_open());
    assert!(t.a.editor.require_idle().is_err(), "{}", t.a.status);
    assert_eq!(t.mode(), Mode::Polygon);
    t.a.execute("app.apply");
    t.a.run(Command::Drop);
    assert_eq!(t.a.editor.scene.selection.mode, selection.mode);
}

#[test]
fn a_one_click_command_runs_on_the_converted_selection_and_gives_it_back() {
    let mut t = two_polygons();
    let before = t.a.editor.scene.clone();
    t.search("edge subdivide");
    t.pick("Convert To Edges", "Edge Subdivide");
    let after = &t.a.editor.scene;
    assert_ne!(
        after.active().unwrap().mesh,
        before.active().unwrap().mesh,
        "{}",
        t.a.status
    );
    assert_eq!(after.selection.mode, Mode::Polygon);
    assert_eq!(after.selection.faces, before.selection.faces);
    assert!(t.a.panel_popovers.find.borrowed.is_none());
    t.a.execute("app.undo");
    assert!(t.a.editor.scene == before, "one undo");
}

#[test]
fn a_command_with_a_dialog_keeps_the_borrowed_selection_until_it_closes() {
    let mut t = two_polygons();
    let selection = t.a.editor.scene.selection.clone();
    t.search("vertex merge");
    t.pick("Convert To Vertices", "Vertex Merge…");
    assert!(t.a.has_modal(), "{}", t.a.status);
    assert_eq!(t.mode(), Mode::Vertex);
    t.frame(vec![key(Key::Escape)]);
    t.frame(vec![]);
    assert!(!t.a.has_modal());
    assert_eq!(t.a.editor.scene.selection, selection);
}

#[test]
fn only_whole_polygons_turn_into_polygons() {
    let mut t = Test::opened(Mode::Vertex);
    let ring = t.a.editor.scene.active().unwrap().mesh.faces[0]
        .vertices
        .clone();
    t.a.editor.scene.selection.vertices = ring[..2].to_vec().into();
    t.search("extrude");
    let row = t.row("Convert To Polygons", "Extrude");
    let why = "The selected points don't make a whole polygon";
    assert_eq!(row.why.as_deref(), Some(why));

    t.a.editor.scene.selection.vertices = ring.into();
    t.search("extrud");
    assert_eq!(t.section("Convert To Polygons").gives, "1 polygon");
    t.pick("Convert To Polygons", "Extrude");
    let selection = &t.a.editor.scene.selection;
    assert_eq!(selection.mode, Mode::Polygon);
    assert_eq!(selection.faces, vec![0]);
    assert!(t.a.editor.require_idle().is_err(), "{}", t.a.status);
}

/// The row is greyed when it gives nothing, but a selection too big to
/// count in the header isn't checked until it is picked.
#[test]
fn a_polygon_command_never_falls_back_to_the_whole_mesh() {
    let mut t = Test::opened(Mode::Vertex);
    let faces = &t.a.editor.scene.active().unwrap().mesh.faces;
    let two = faces[0].vertices[..2].to_vec();
    t.a.editor.scene.selection.vertices = two.into();
    let before = t.a.editor.scene.clone();
    t.a.run_converted("Triple", false, Mode::Polygon);
    assert!(t.a.editor.scene == before);
    assert!(t.a.status.contains("whole polygon"), "{}", t.a.status);
}

#[test]
fn with_a_tool_open_only_the_tools_that_convert_by_themselves_are_offered() {
    let mut t = two_polygons();
    t.a.activate(Tool::Bevel);
    t.a.panel_popovers.find.open = None;
    t.open();
    t.search("edge");
    let rows = &t.section("Convert To Edges").rows;
    assert!(
        rows.iter()
            .any(|r| r.why.is_none() && r.name == "Edge Bevel")
    );
    t.search("edge subdivide");
    let row = t.row("Convert To Edges", "Edge Subdivide");
    assert_eq!(row.why.as_deref(), Some(crate::unavailable::TOOL_ACTIVE));
}

/// Move is on most of the time: a polygon tool still starts from points.
#[test]
fn a_polygon_tool_starts_from_points_with_move_on() {
    let mut t = Test::opened(Mode::Vertex);
    let ring = t.a.editor.scene.active().unwrap().mesh.faces[0]
        .vertices
        .clone();
    t.a.editor.scene.selection.vertices = ring.into();
    t.a.activate(Tool::Move);
    t.a.panel_popovers.find.open = None;
    t.open();
    t.search("extrude");
    t.pick("Convert To Polygons", "Extrude");
    assert_eq!(t.mode(), Mode::Polygon);
    assert_eq!(t.a.editor.scene.selection.faces, vec![0]);
    let live = t.a.editor.session.live.as_ref().map(|l| l.tool);
    assert_eq!(live, Some(Tool::Extrude), "{}", t.a.status);
}

#[test]
fn points_give_the_edges_with_both_ends_selected() {
    let mut t = Test::opened(Mode::Vertex);
    let faces = &t.a.editor.scene.active().unwrap().mesh.faces;
    let three = faces[0].vertices[..3].to_vec();
    t.a.editor.scene.selection.vertices = three.into();
    t.search("bev");
    assert_eq!(t.section("Convert To Edges").gives, "2 edges");
}

/// The box and three more meshes far from it, one hidden, one locked.
fn four_meshes() -> Test {
    let mut a = box_app();
    let source = a.editor.scene.active().unwrap().clone();
    for (i, name) in ["Wheel Left", "Wheel Right", "Wheel Spare"]
        .iter()
        .enumerate()
    {
        a.run(Command::NewMesh);
        let item = a.editor.scene.active_mut().unwrap();
        item.name = (*name).into();
        item.mesh = source.mesh.clone();
        item.transform.translation = DVec3::new(100. * (i + 1) as f64, 0., 0.);
        item.visible = i != 1;
        if i == 2 {
            item.common.assembly.lock = operandi_core::item_common::Choice::Yes;
        }
    }
    a.run(Command::Mode(Mode::Item));
    a.run(Command::SelectItem(Some(source.id)));
    Test::of(a)
}

#[test]
fn a_picked_item_is_selected_and_shown_and_the_view_stays() {
    let mut t = four_meshes();
    t.open();
    t.search("wheel left");
    assert_eq!(t.titles(), ["Scene"]);
    let view = t.a.camera.target;
    t.click_on("Wheel Left|Mesh");
    assert!(!t.is_open());
    let item = t.a.editor.scene.active().unwrap();
    assert_eq!(item.name, "Wheel Left");
    assert_eq!(t.a.editor.scene.selected_items().len(), 1);
    assert_eq!(t.a.camera.target, view);
}

#[test]
fn shift_enter_and_the_frame_button_move_the_view_to_the_item() {
    for button in [false, true] {
        for mode in [Mode::Item, Mode::Polygon] {
            let mut t = four_meshes();
            t.a.run(Command::Mode(mode));
            t.open();
            t.search("wheel left");
            if button {
                t.click_on("Frame");
            } else {
                draw_held(
                    &mut t.a,
                    &t.ctx,
                    SIZE,
                    vec![chord(Key::Enter, Modifiers::SHIFT)],
                    Modifiers::SHIFT,
                );
            }
            assert_eq!(t.a.editor.scene.active().unwrap().name, "Wheel Left");
            t.frame(vec![]);
            let x = t.a.camera.target.x;
            assert!((x - 100.).abs() < 1., "{mode:?} {button}: at {x}");
            assert_eq!(t.mode(), mode);
        }
    }
}

#[test]
fn hidden_and_locked_items_are_found_marked_and_left_alone() {
    let mut t = four_meshes();
    let items = t.a.editor.scene.items.clone();
    t.open();
    t.search("wheel");
    assert_eq!(t.row("Scene", "Wheel Left").note, "");
    assert_eq!(t.row("Scene", "Wheel Right").note, "Hidden");
    assert_eq!(t.row("Scene", "Wheel Spare").note, "Locked");
    for name in ["Wheel Right", "Wheel Spare"] {
        t.pick("Scene", name);
        assert_eq!(t.a.editor.scene.active().unwrap().name, name);
        t.open();
        t.search("wheel");
    }
    assert!(t.a.editor.scene.items == items);
}

fn layer_mut(tree: &mut ShaderTree, id: NodeId) -> &mut Node {
    tree.nodes.iter_mut().find(|n| n.id == id).unwrap()
}

/// Two materials, each a group with its own image layer called "Dirt",
/// both groups closed.
fn painted() -> (Test, [NodeId; 2]) {
    let mut a = box_app();
    let tree = &mut a.editor.scene.shader_tree;
    let dirt = ["Body", "Wheels"].map(|name| {
        let group = tree.add(NewLayer::Group, None).unwrap();
        let node = layer_mut(tree, group);
        node.name = format!("{name} group");
        if let NodeKind::Group(g) = &mut node.kind {
            g.tag = TagMask::Name(format!("{name} paint"));
        }
        let layer = tree.add(NewLayer::ImageMap, Some(group)).unwrap();
        layer_mut(tree, layer).name = "Dirt".into();
        layer
    });
    let mut t = Test::of(a);
    for layer in dirt {
        let group = t.a.editor.scene.shader_tree.get(layer).unwrap().parent;
        t.a.shading.collapsed_for_test(group.unwrap());
    }
    (t, dirt)
}

#[test]
fn every_kind_of_shader_tree_row_is_found_with_its_group() {
    let (mut t, dirt) = painted();
    layer_mut(&mut t.a.editor.scene.shader_tree, dirt[1])
        .layer
        .enable = false;
    t.open();
    t.search("dirt");
    let rows = &t.section("Shader Tree").rows;
    let shown = rows.iter().map(|r| (r.kind.as_str(), r.note.as_str()));
    let mut shown: Vec<_> = shown.collect();
    shown.sort_unstable();
    let want = [
        ("Image Map in Body group", ""),
        ("Image Map in Wheels group", "Off"),
    ];
    assert_eq!(shown, want);
    // A group is found by its material, a layer also by its group.
    t.search("wheels paint");
    assert_eq!(t.section("Shader Tree").rows[0].name, "Wheels group");
    t.search("body dirt");
    assert_eq!(t.section("Shader Tree").rows.len(), 1);

    // Every row the tree draws, but its lights, is in Find's list.
    let s = &mut t.a.shading;
    s.open_sections.extend(["Library", "Nodes", "Environments"]);
    let found: Vec<ShaderKey> = t.find().index.shader_rows.iter().map(|r| r.key).collect();
    for layer in dirt {
        assert!(found.contains(&ShaderKey::Layer(layer)), "a closed group's");
    }
    for row in t.a.shading_tree_rows() {
        let heading = matches!(row.key, ShaderKey::Section(s) if s != "Render");
        assert!(heading || found.contains(&row.key), "{:?}", row.key);
    }
}

#[test]
fn a_picked_shader_tree_row_is_selected_and_shown() {
    let (mut t, dirt) = painted();
    t.a.shading.filter = crate::materials::shading_panel::ShadingFilter::Shader;
    assert!(!t.a.front_panel(PanelKind::ShaderTree), "behind Items");
    t.open();
    t.search("wheels dirt");
    let pick = t.section("Shader Tree").rows[0].pick;
    assert_eq!(pick, Pick::Shader(ShaderKey::Layer(dirt[1])));
    t.pick("Shader Tree", "Dirt");
    t.frame(vec![]);
    assert_eq!(t.a.shading.selected, vec![dirt[1]]);
    let shows = |t: &Test, layer| {
        let rows = t.a.shading_tree_rows();
        rows.iter().any(|r| r.key == ShaderKey::Layer(layer))
    };
    assert!(
        shows(&t, dirt[1]),
        "its group is open and the filter is off"
    );
    assert!(!shows(&t, dirt[0]), "the other group stays closed");
    assert!(t.a.front_panel(PanelKind::ShaderTree));

    // A closed right side opens again for it.
    t.a.layouts.right_collapsed = true;
    t.open();
    t.search("wheels dirt");
    t.pick("Shader Tree", "Dirt");
    assert!(!t.a.layouts.right_collapsed);

    // An item brings the Items list back to the front, but a closed list
    // stays closed.
    let name = t.a.editor.scene.active().unwrap().name.clone();
    t.open();
    t.search(&name);
    t.pick("Scene", &name);
    assert!(t.a.front_panel(PanelKind::Items));
    t.a.upper_frame.tabs.retain(|&k| k != PanelKind::Items);
    t.open();
    t.search(&name);
    t.pick("Scene", &name);
    assert!(!t.a.registry_panel_open(PanelKind::Items));
}

#[test]
fn environments_and_the_render_row_can_be_picked() {
    let mut a = box_app();
    a.run(Command::AddItem(
        operandi_core::item_list::AddItemKind::Environment,
    ));
    let mut t = Test::of(a);
    let env = t.a.editor.scene.environments().next().unwrap();
    let (id, name) = (env.id, env.name.clone());
    for (text, key) in [
        (name.as_str(), ShaderKey::Environment(id)),
        ("render settings", ShaderKey::Section("Render")),
    ] {
        t.open();
        t.a.panel_popovers.find.open.as_mut().unwrap().scope = Scope::ShaderTree;
        t.search(text);
        let row = t
            .section("Shader Tree")
            .rows
            .iter()
            .find(|r| r.pick == Pick::Shader(key));
        let row = row.expect("the row").name.clone();
        t.pick("Shader Tree", &row);
        let rows = t.a.shading_tree_rows();
        let row = rows.iter().find(|r| r.key == key).expect("shown");
        assert_eq!(row.selected, crate::tree_list::Selected::Primary, "{text}");
    }
}

#[test]
fn tab_switches_the_scope_and_the_arrows_go_round() {
    let mut t = four_meshes();
    t.open();
    t.search("wheel");
    t.frame(vec![key(Key::Tab)]);
    assert_eq!(t.find().scope, Scope::Commands);
    t.frame(vec![key(Key::Tab)]);
    assert_eq!(t.find().scope, Scope::Scene);
    assert_eq!(t.titles(), ["Scene"]);
    t.frame(vec![key(Key::Tab)]);
    assert_eq!(t.find().scope, Scope::ShaderTree);
    t.frame(vec![chord(Key::Tab, Modifiers::SHIFT)]);
    assert_eq!(t.find().scope, Scope::Scene);
    t.frame(vec![key(Key::ArrowUp)]);
    assert_eq!(t.find().marked, 2, "round the end");
    t.frame(vec![key(Key::ArrowDown)]);
    assert_eq!(t.find().marked, 0);
    t.click_on("All");
    assert_eq!(t.find().scope, Scope::All);
    t.click_on("clear");
    assert_eq!(t.find().text, "");
}

#[test]
fn enter_in_the_same_frame_takes_what_was_just_typed() {
    let mut t = four_meshes();
    t.open();
    t.frame(vec![Event::Text("wheel spare".into()), key(Key::Enter)]);
    assert_eq!(t.a.editor.scene.active().unwrap().name, "Wheel Spare");
}

#[test]
fn a_row_carries_its_buttons_line_name_and_key() {
    let mut t = Test::opened(Mode::Polygon);
    t.search("bevel");
    let row = t.row("Commands", "Bevel");
    assert_eq!((row.kind.as_str(), row.note.as_str()), ("Polygon", "B"));
    assert_ne!(row.icon, crate::tree_list::RowIcon::None);
    let commands = &t.find().commands;
    assert!(commands.len() > 500, "{}", commands.len());
    for c in commands {
        assert!(!c.name.is_empty(), "{}", c.line);
        assert!(
            !c.name.contains("...") && !c.name.contains('{'),
            "{}",
            c.name
        );
    }
}

/// The Graph Editor keeps its own Cmd+F (fit time and value) while the
/// pointer is over it.
#[test]
fn over_the_graph_editor_the_key_stays_the_graphs() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    a.execute("operandi.graph.open");
    let mut t = Test::of(a);
    t.frame(vec![]);
    let over = t.a.graph.graph_rect.unwrap().center();
    t.frame(vec![Event::PointerMoved(over)]);
    let event = chord(Key::F, PLATFORM_CMD);
    draw_held(&mut t.a, &t.ctx, SIZE, vec![event], PLATFORM_CMD);
    t.frame(vec![]);
    assert!(!t.is_open());
}

/// 100,000 items: a letter typed has its rows well inside a second even in
/// a debug build (the timing goes to the test's output).
#[test]
fn a_huge_scene_searches_at_once() {
    const ITEMS: usize = 100_000;
    let mut a = box_app();
    let mut item = a.editor.scene.active().unwrap().clone();
    item.mesh = operandi_core::Mesh::default().into();
    for i in 0..ITEMS as u64 {
        item.id = 1_000 + i;
        item.name = format!("Bolt {i:06}");
        a.editor.scene.items.push(item.clone());
    }
    let start = std::time::Instant::now();
    let index = SceneIndex::of(&a.editor.scene, 0);
    let made = start.elapsed();
    let start = std::time::Instant::now();
    let words = search::words("99 bol");
    let names = index.items.iter().map(|(_, text)| (text.as_str(), ""));
    let (count, found) = search::best(names, &words, 6);
    let searched = start.elapsed();
    println!("{ITEMS} items: list {made:?}, search {searched:?}");
    assert_eq!(found.len(), 6);
    assert!(count > 6);
    assert!((made + searched).as_secs() < 5);
}

/// Prints what Find lists, to read through: run with `--ignored`.
#[test]
#[ignore = "prints the list for a person to read"]
fn print_what_find_lists() {
    let t = Test::opened(Mode::Polygon);
    for c in &t.find().commands {
        println!(
            "{:34}{:22}{:?} {:?} {} {:?}  «{}»",
            c.name, c.place, c.modes, c.tab_mode, c.infers, c.icon, c.line
        );
    }
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon, Mode::Item] {
        for text in ["", "bev", "unbevel", "slide", "merge", "box"] {
            let mut t = Test::opened(mode);
            if !text.is_empty() {
                t.search(text);
            }
            println!("\n##### {mode:?} “{text}”");
            for s in &t.find().results.sections {
                println!("  {} [{}]", s.title, s.gives);
                for r in &s.rows {
                    println!("     {} | {} | {} | {:?}", r.name, r.kind, r.note, r.why);
                }
            }
        }
    }
}

/// Copies the example kit `id` into the Kits folder of `root` and turns it
/// on for the next launch.
fn add_example_kit(root: &std::path::Path, id: &str) {
    let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/kits")
        .join(id);
    let mut folders = vec![(from, root.join("Kits").join(id))];
    while let Some((from, to)) = folders.pop() {
        std::fs::create_dir_all(&to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().flatten() {
            let to = to.join(entry.file_name());
            if entry.path().is_dir() {
                folders.push((entry.path(), to));
            } else {
                std::fs::copy(entry.path(), to).unwrap();
            }
        }
    }
    let path = root.join("kits.toml");
    let mut state = operandi_core::kit_folder::KitState::read(&path);
    state.known.insert(id.into());
    state.enabled.insert(id.into());
    state.write(&path).unwrap();
}

#[test]
fn what_a_kit_adds_is_found_while_it_is_on() {
    // Two of the kits run Python as they turn on and off. One script runs
    // at a time in the whole test process, and any test that draws a frame
    // takes a job from the shared queue.
    #[cfg(feature = "python")]
    let _turns = crate::kits::kit_tutorial_tests::kit_table_and_python_turns();
    #[cfg(not(feature = "python"))]
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    kit_jobs::own_queue_on_this_thread();
    let root = crate::layouts_tests::data_root();
    let kits = ["block_shop", "line_up", "mesh_toys"];
    for id in kits {
        add_example_kit(&root, id);
    }
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    a.load_kits();
    crate::layouts_tests::frames(&mut a, &ctx, 3);
    let mut t = Test { a, ctx };
    t.frame(vec![Event::PointerMoved(AT)]);
    t.open();
    let from_kits = |t: &Test| -> Vec<(String, String, bool)> {
        let all = t.find().commands.iter();
        all.filter(|c| {
            ["Block Shop", "Line Up", "Mesh Toys"]
                .iter()
                .any(|k| c.place.contains(k))
                || c.name == "Line Up"
        })
        .map(|c| (c.name.clone(), c.place.clone(), c.picture.is_some()))
        .collect()
    };
    let found = from_kits(&t);
    let has = |name: &str, place: &str| found.iter().any(|(n, p, _)| n == name && p == place);
    assert!(has("New Blockout", "Block Shop"), "a button of its tab");
    assert!(has("Open Panel", "Line Up"), "its menu entry");
    assert!(has("Line Up", "Panel"), "its panel");
    assert!(
        has("Ripple", "Mesh Stack, Mesh Toys"),
        "its Mesh Stack step"
    );

    let button = found.iter().find(|(n, ..)| n == "New Blockout");
    assert!(button.unwrap().2, "with the kit's own picture");

    // A pick runs it.
    let meshes = t.a.editor.scene.items.len();
    t.search("blockout");
    t.pick("Commands", "New Blockout");
    assert_eq!(t.a.editor.scene.items.len(), meshes + 1);

    for id in kits {
        t.a.execute(&format!("operandi.kit.disable id:{id}"));
    }
    t.frame(vec![]);
    t.open();
    assert_eq!(from_kits(&t), []);
    // Their last scripts end before the next test's turn.
    let started = std::time::Instant::now();
    while t.a.python.running() || kit_jobs::waiting() {
        assert!(started.elapsed().as_secs() < 30, "{}", t.a.status);
        t.frame(vec![]);
    }
}

#[test]
fn a_kits_falloff_is_found_with_operandis_own() {
    let mut t = Test::opened(Mode::Polygon);
    // Each falloff's row sets that falloff.
    for (kind, _) in t.a.falloff_types() {
        if !t.is_open() {
            t.open();
        }
        t.search(&format!("{} falloff", kind.label()));
        t.pick("Commands", kind.label());
        let now = t.a.editor.spatial_falloff.expect("a falloff");
        assert_eq!(now.label(), kind.label());
    }
    let (_on, name) = crate::deformers::kit_falloff_tests::turn_on("find_falloff");
    t.open();
    t.search("box falloff");
    let i = t
        .find()
        .commands
        .iter()
        .position(|c| c.line == format!("Falloff {name}"));
    assert_eq!(
        t.find().commands[i.expect("listed")].place,
        "Falloff, Box Falloff"
    );
}

#[test]
fn panels_layouts_and_recent_files_have_a_section_of_their_own() {
    use super::results::WINDOWS;
    let mut a = box_app();
    a.recent_scenes = vec![
        "/scenes/Old Barn.opscene".into(),
        "/scenes/Tractor.opscene".into(),
    ];
    let mut t = Test::of(a);
    t.open();
    t.search("statistics");
    let rows = &t.section(WINDOWS).rows;
    assert_eq!(
        (rows[0].name.as_str(), rows[0].kind.as_str()),
        ("Statistics", "Panel")
    );
    assert_eq!(rows.iter().filter(|r| r.name == "Statistics").count(), 1);
    t.pick(WINDOWS, "Statistics");
    assert!(t.a.front_panel(PanelKind::Statistics));
    assert!(t.a.panel_popovers.find.recent.is_empty(), "not a command");

    t.open();
    t.search("barn");
    let row = &t.section(WINDOWS).rows[0];
    assert_eq!(
        (row.name.as_str(), row.kind.as_str()),
        ("Old Barn.opscene", "Recent Scene")
    );
    let layout = t.a.layouts.names().into_iter().next().expect("a layout");
    t.search(&layout);
    assert!(
        t.section(WINDOWS)
            .rows
            .iter()
            .any(|r| r.kind == "Layout" && r.name == layout)
    );

    // Picking an open window keeps it open.
    for _ in 0..2 {
        if !t.is_open() {
            t.open();
        }
        t.search("preset browser");
        let commands = &t.find().commands;
        let window = commands.iter().find(|c| c.place == "Window" && c.window);
        let line = window.expect("a window").line.clone();
        t.a.execute(&line);
        let hash = line
            .split("hash:")
            .nth(1)
            .unwrap()
            .split(' ')
            .next()
            .unwrap();
        assert!(t.a.palette_shown(hash), "{line}");
    }
}

#[test]
fn sets_parts_and_maps_are_found_on_their_mesh_and_selected() {
    use super::results::NAMED;
    use operandi_core::SetKind;
    use operandi_core::statistics::MapKind;
    let mut a = box_app();
    let first = a.editor.scene.selection.item.unwrap();
    a.run(Command::AddItem(
        operandi_core::item_list::AddItemKind::Mesh,
    ));
    let scene = &mut a.editor.scene;
    let cube = (*scene.item(first).unwrap().mesh).clone();
    let second = scene.selection.item.unwrap();
    assert_ne!(first, second);
    scene.item_mut(first).unwrap().name = "Wheel".into();
    scene.item_mut(second).unwrap().name = "Door".into();
    for (id, face) in [(first, 0), (second, 1)] {
        let item = scene.item_mut(id).unwrap();
        let mut mesh = cube.clone();
        mesh.faces[face].part = Some("Rim".into());
        let sets = &mut mesh.attributes;
        sets.vertex_sets.insert("Corner".into(), [0, 1, 2].into());
        sets.polygon_sets.insert("Front".into(), [2, 3].into());
        sets.point_weights
            .insert("Rust".into(), [(0, 1.0)].into_iter().collect());
        item.mesh = mesh.into();
    }
    let edge = scene.item(first).unwrap().mesh.edges()[4];
    let mesh = &mut scene.item_mut(first).unwrap().mesh;
    mesh.attributes
        .edge_sets
        .insert("Crease".into(), [edge].into());
    assert_eq!(
        operandi_core::selection_sets::set_names(mesh, SetKind::Edge),
        ["Crease"]
    );
    let mut t = Test::of(a);

    // Both meshes' rows, the selected mesh's first.
    t.open();
    t.search("rim");
    let kinds = |t: &Test| -> Vec<String> {
        t.section(NAMED)
            .rows
            .iter()
            .map(|r| r.kind.clone())
            .collect()
    };
    assert_eq!(kinds(&t), ["Part in Door", "Part in Wheel"]);

    // A pick selects the elements of that mesh alone, in their mode.
    t.search("rim wheel");
    t.pick(NAMED, "Rim");
    let picked = |t: &Test| {
        let s = &t.a.editor.scene.selection;
        (s.item, s.mode, s.component_count())
    };
    assert_eq!(picked(&t), (Some(first), Mode::Polygon, 1));
    assert_eq!(t.a.editor.scene.selection.faces, [0]);
    for (text, name, mode, count) in [
        ("crease", "Crease", Mode::Edge, 1),
        ("corner wheel", "Corner", Mode::Vertex, 3),
        ("front wheel", "Front", Mode::Polygon, 2),
    ] {
        t.open();
        t.search(text);
        t.pick(NAMED, name);
        assert_eq!(picked(&t), (Some(first), mode, count), "{text}");
    }

    // A map is picked in its panel, which comes to the front with the map's
    // group open.
    t.a.vertex_maps.closed.insert(MapKind::Weight);
    t.open();
    t.search("rust door");
    t.pick(NAMED, "Rust");
    assert_eq!(t.a.editor.scene.selection.item, Some(second));
    assert_eq!(t.a.editor.selected_weight_map.as_deref(), Some("Rust"));
    assert!(t.a.front_panel(PanelKind::VertexMaps));
    assert!(!t.a.vertex_maps.closed.contains(&MapKind::Weight));

    // Before anything is typed, the Scene tab is the items.
    t.open();
    // The search field takes the keyboard on the frame after.
    t.frame(vec![]);
    t.frame(vec![key(Key::Tab)]);
    t.frame(vec![key(Key::Tab)]);
    assert_eq!(t.titles(), ["Scene"]);
    t.search("wheel");
    assert_eq!(t.titles(), ["Scene"], "not all of its maps");
    t.search("front");
    assert_eq!(t.titles(), [NAMED]);
}
