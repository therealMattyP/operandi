//! The Render Passes panel's List view, its drops and the CSV, Rec and
//! capture entries (pass_list_ui.rs, #2009).
use crate::Operandi;
use crate::file_chooser::Choose;
use crate::groups_ui::{GroupKey, PassPart};
use crate::pass_list_ui::PassView;
use crate::tests::{box_app, draw};
use eframe::egui::{self, Context, Pos2, Vec2, vec2};
use std::cell::RefCell;
use std::path::PathBuf;

const SIZE: Vec2 = vec2(1440., 1000.);

thread_local! {
    static ANSWER: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static ASKED: RefCell<Vec<Choose>> = const { RefCell::new(Vec::new()) };
}

/// The file panel's stand-in: answers the path the test set.
fn stand_in(request: Choose) -> Option<PathBuf> {
    ASKED.with(|a| a.borrow_mut().push(request));
    ANSWER.with(|a| a.borrow().clone())
}

fn texts(out: &egui::FullOutput) -> Vec<(String, Pos2)> {
    let mut v = Vec::new();
    for s in &out.shapes {
        if let egui::Shape::Text(t) = &s.shape {
            v.push((
                t.galley.job.text.clone(),
                t.pos + t.galley.rect.center().to_vec2(),
            ));
        }
    }
    v
}

fn at(t: &[(String, Pos2)], label: &str) -> Pos2 {
    t.iter()
        .find(|(s, _)| s == label)
        .unwrap_or_else(|| panic!("no {label:?} in {t:?}"))
        .1
}

fn click(a: &mut Operandi, ctx: &Context, pos: Pos2) {
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    draw(
        a,
        ctx,
        SIZE,
        vec![egui::Event::PointerMoved(pos), press(true), press(false)],
    );
}

/// Lets go of whatever is being dragged over `pos`.
fn release(a: &mut Operandi, ctx: &Context, pos: Pos2) {
    draw(
        a,
        ctx,
        SIZE,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
}

fn row(a: &Operandi, key: GroupKey) -> Pos2 {
    a.passes_ui
        .list
        .rects
        .iter()
        .find(|(k, _)| *k == key)
        .unwrap_or_else(|| panic!("no row {key:?}"))
        .1
        .center()
}

/// The box app with the Render Passes panel in front, showing `view`,
/// and a group "Looks" holding the box's pos.X with passes Left and Right.
fn app(view: PassView) -> (Operandi, Context, u64, u64) {
    let mut a = box_app();
    let id = a.editor.scene.active().unwrap().id;
    for line in [
        format!("operandi.passGroup.create name:Looks channels:{id}:pos.X"),
        "operandi.pass.create name:Left".into(),
        "operandi.pass.create name:Right".into(),
        format!("operandi.pass.setValue pass:Left channel:{id}:pos.X value:-3"),
    ] {
        a.execute(&line);
        assert_eq!(a.last_failure, None, "{line}: {}", a.status);
    }
    let gid = a.editor.scene.current_pass_group().unwrap().id;
    a.execute("operandi.panel.show kind:{Render Passes}");
    assert_eq!(a.last_failure, None, "{}", a.status);
    a.passes_ui.view = view;
    let ctx = Context::default();
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx, id, gid)
}

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("operandi-pass-list-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_list_shows_groups_passes_items_and_channels_without_values() {
    let (mut a, ctx, id, gid) = app(PassView::List);
    let name = a.editor.scene.item(id).unwrap().name.clone();
    a.execute(&format!(
        "operandi.passGroup.addItems group:{gid} items:{id}"
    ));
    for part in [PassPart::Passes, PassPart::Items, PassPart::Channels] {
        Operandi::pass_group_disclosure(&ctx, GroupKey::PassPart(gid, part));
    }
    draw(&mut a, &ctx, SIZE, vec![]);
    let t = texts(&draw(&mut a, &ctx, SIZE, vec![]));
    for label in [
        "List",
        "Looks",
        "Passes",
        "Left",
        "Right",
        "(add pass)",
        "Items",
        name.as_str(),
        "Channels",
        &format!("pos.X  {name}"),
    ] {
        at(&t, label);
    }
    assert!(
        !t.iter().any(|(s, _)| s == "-3"),
        "the list shows no values"
    );
    // Clicking a pass activates it, one undo step.
    let steps = a.editor.history.undo.len();
    let left = a.editor.scene.pass_group(gid).unwrap().passes[0].id;
    let pos = row(&a, GroupKey::Pass(gid, left));
    click(&mut a, &ctx, pos);
    assert_eq!(a.editor.scene.pass_group(gid).unwrap().active, Some(left));
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    // (add pass) makes a third pass.
    draw(&mut a, &ctx, SIZE, vec![]);
    let pos = row(&a, GroupKey::AddPass(gid));
    click(&mut a, &ctx, pos);
    assert_eq!(a.editor.scene.pass_group(gid).unwrap().passes.len(), 3);
}

#[test]
fn dropping_items_and_channels_on_the_list_adds_them() {
    let (mut a, ctx, id, gid) = app(PassView::List);
    // Items from the Items list, let go over the group's Items row.
    let items = row(&a, GroupKey::PassPart(gid, PassPart::Items));
    assert_eq!(a.pass_group_row_at(items), Some(gid));
    egui::DragAndDrop::set_payload(&ctx, crate::pass_group_tree_ui::ItemsDrag(vec![id]));
    release(&mut a, &ctx, items);
    assert_eq!(a.editor.scene.pass_group(gid).unwrap().items, [id]);
    assert!(!egui::DragAndDrop::has_any_payload(&ctx));
    // A channel label, let go over the group's own row.
    draw(&mut a, &ctx, SIZE, vec![]);
    let group = row(&a, GroupKey::PassGroup(gid));
    egui::DragAndDrop::set_payload(
        &ctx,
        crate::form::rows::ChannelDrag {
            channels: vec![format!("{id}:pos.Y")],
            selected: false,
        },
    );
    release(&mut a, &ctx, group);
    let texts: Vec<String> = a
        .editor
        .scene
        .pass_group(gid)
        .unwrap()
        .channels
        .iter()
        .map(|c| c.text())
        .collect();
    assert_eq!(texts, [format!("{id}:pos.X"), format!("{id}:pos.Y")]);
    // The table view takes no drops: its rows aren't the list's.
    a.passes_ui.view = PassView::Table;
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.pass_group_row_at(group), None);
}

#[test]
fn csv_export_and_import_go_through_the_file_panel_and_a_preview() {
    let (mut a, ctx, id, gid) = app(PassView::Table);
    a.chooser = Some(stand_in);
    let dir = scratch("csv");
    let path = dir.join("looks.csv");
    ANSWER.with(|x| *x.borrow_mut() = Some(path.clone()));
    a.ask_pass_csv(gid, true, false);
    let asked = ASKED.with(|x| x.borrow().clone());
    assert!(
        matches!(&asked[0], Choose::PassCsv { name: Some(n), .. } if n == "Looks.csv"),
        "{asked:?}"
    );
    let text = std::fs::read_to_string(&path).expect("exported");
    assert!(text.contains("channel,label,Left,Right"), "{text}");
    // Excel (German): semicolons.
    a.ask_pass_csv(gid, true, true);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("channel;label;Left;Right"), "{text}");
    // Import: a dry run first, nothing changes until Import.
    std::fs::write(
        &path,
        format!("channel,label,Left,Right,New\n{id}:pos.X,x,-7,2,5\n"),
    )
    .unwrap();
    let before = a.editor.scene.clone();
    a.ask_pass_csv(gid, false, false);
    assert_eq!(a.editor.scene, before, "the dry run changes nothing");
    let preview = a.passes_ui.csv_preview.clone().expect("a preview");
    let report = preview.report.clone().expect("importable");
    assert!(report.contains("3 values change"), "{report}");
    assert!(report.contains("new passes: New"), "{report}");
    draw(&mut a, &ctx, SIZE, vec![]);
    let t = texts(&draw(&mut a, &ctx, SIZE, vec![]));
    at(&t, "Import looks.csv into Looks");
    let steps = a.editor.history.undo.len();
    click(&mut a, &ctx, at(&t, "Import"));
    assert!(a.passes_ui.csv_preview.is_none());
    let g = a.editor.scene.pass_group(gid).unwrap();
    assert_eq!(g.passes.len(), 3, "New was made");
    let px = operandi_core::render_passes::ChannelAddr::item(id, "pos.X");
    assert_eq!(g.passes[0].values[&px], "-7");
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    // A file that can't be imported says why and offers no Import.
    std::fs::write(&path, "nothing,here\n").unwrap();
    a.ask_pass_csv(gid, false, false);
    let preview = a.passes_ui.csv_preview.clone().unwrap();
    assert!(preview.report.is_err());
    draw(&mut a, &ctx, SIZE, vec![]);
    let t = texts(&draw(&mut a, &ctx, SIZE, vec![]));
    click(&mut a, &ctx, at(&t, "Cancel"));
    assert!(a.passes_ui.csv_preview.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rec_in_the_toolbar_starts_and_stops_recording() {
    let (mut a, ctx, _, gid) = app(PassView::Table);
    let t = texts(&draw(&mut a, &ctx, SIZE, vec![]));
    click(&mut a, &ctx, at(&t, "⏺ Rec"));
    assert_eq!(a.editor.anim.pass_recording, Some(gid));
    draw(&mut a, &ctx, SIZE, vec![]);
    let t = texts(&draw(&mut a, &ctx, SIZE, vec![]));
    click(&mut a, &ctx, at(&t, "⏺ Rec (0)"));
    assert_eq!(a.editor.anim.pass_recording, None);
}
