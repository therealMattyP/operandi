//! The Bake Items panel (bake_items_panel.rs, bake_items_form.rs).
use crate::Operandi;
use crate::render::bake_items_panel::BakeItemsPanel;
use crate::tests::box_app;
use crate::tree_list::{ClickHow, TreeEvent};
use eframe::egui::{self, Context, Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use operandi_core::Command;
use operandi_core::bake_items::BakeRequest;

const SIZE: egui::Vec2 = vec2(420., 1100.);

fn draw(a: &mut Operandi, ctx: &Context, events: Vec<Event>) -> Vec<(String, Pos2)> {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        events,
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let area = ui.max_rect();
            a.bake_items_panel(ui, area);
        });
    });
    let mut texts = Vec::new();
    for shape in &out.shapes {
        add_texts(&shape.shape, &mut texts);
    }
    texts
}

/// The texts in `shape` with their middles.
fn add_texts(shape: &egui::Shape, texts: &mut Vec<(String, Pos2)>) {
    match shape {
        egui::Shape::Text(t) => {
            let middle = t.pos + t.galley.rect.center().to_vec2();
            texts.push((t.galley.job.text.clone(), middle));
        }
        egui::Shape::Vec(all) => all.iter().for_each(|s| add_texts(s, texts)),
        _ => {}
    }
}

fn click(a: &mut Operandi, ctx: &Context, pos: Pos2) {
    draw(a, ctx, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        let button = Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        draw(a, ctx, vec![button]);
    }
}

fn press(a: &mut Operandi, ctx: &Context, key: Key) {
    let event = Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    draw(a, ctx, vec![event]);
    draw(a, ctx, vec![]);
}

/// Types `text` into the field of the row `label`, without leaving it.
fn type_into(a: &mut Operandi, ctx: &Context, label: &str, text: &str) {
    crate::ui_inventory::take_rects();
    draw(a, ctx, vec![]);
    let field = crate::ui_inventory::take_rects()[label];
    click(a, ctx, pos2(field.left() + 20., field.center().y));
    draw(a, ctx, vec![Event::Text(text.into())]);
    draw(a, ctx, vec![]);
}

fn run(a: &mut Operandi, line: &str) {
    a.execute(line);
    assert_eq!(a.last_failure, None, "{line}: {}", a.status);
}

/// The box with one bake item, picked in the panel.
fn app(settings: &str) -> (Operandi, Context, u64) {
    let mut a = box_app();
    run(&mut a, &format!("operandi.bake.item.add {settings}"));
    let id = a.editor.scene.bake_items[0].id;
    a.bake_items.picked = vec![id];
    let ctx = Context::default();
    for _ in 0..2 {
        draw(&mut a, &ctx, vec![]);
    }
    (a, ctx, id)
}

/// The box's UV map, which has every polygon in the 0-1 square.
fn give_box_uvs(a: &mut Operandi) {
    let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
    let corners = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
    let uv = |i: usize| Some(glam::DVec2::from(corners[i % 4]));
    let map = (mesh.faces.iter())
        .map(|f| (0..f.vertices.len()).map(uv).collect())
        .collect();
    mesh.uv_maps.insert("Bake".into(), map);
}

fn ask(a: &mut Operandi, items: Vec<u64>) {
    let mut panel: Box<BakeItemsPanel> = std::mem::take(&mut a.bake_items);
    a.ask_bake(&mut panel, items);
    a.bake_items = panel;
}

#[test]
fn typing_becomes_one_undo_step_when_it_is_done_and_escape_drops_it() {
    let (mut a, ctx, id) = app("");
    let steps = a.editor.history.undo.len();
    type_into(&mut a, &ctx, "File Name", "wall");
    assert_eq!(a.editor.scene.bake_items[0].pattern, "", "still typing");
    press(&mut a, &ctx, Key::Enter);
    assert_eq!(
        a.editor.scene.bake_items[0].pattern, "",
        "Save to File is off"
    );
    run(&mut a, "operandi.bake.item.set save:true");
    let steps = steps + 1;
    type_into(&mut a, &ctx, "File Name", "wall");
    press(&mut a, &ctx, Key::Enter);
    assert_eq!(a.editor.scene.bake_items[0].pattern, "wall");
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    type_into(&mut a, &ctx, "Folder", "/nowhere");
    press(&mut a, &ctx, Key::Escape);
    assert_eq!(a.editor.scene.bake_items[0].folder, "");
    // Picking another item keeps what was typed for the first.
    run(&mut a, "operandi.bake.item.add");
    let other = a.editor.scene.bake_items[1].id;
    type_into(&mut a, &ctx, "UV Map", "Bake");
    a.bake_items.picked = vec![other];
    draw(&mut a, &ctx, vec![]);
    assert_eq!(a.editor.scene.bake_item(id).unwrap().uv_map, "Bake");
    assert_eq!(a.editor.scene.bake_item(other).unwrap().uv_map, "");
    // Cleared again by hand.
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.bake_item(id).unwrap().uv_map, "");
}

#[test]
fn browsing_bake_folder_keeps_filename() {
    let (mut a, ctx, id) = app("save:true");
    let answer: crate::file_chooser::HeldAnswer = Default::default();
    a.held_panel = Some(answer.clone());
    type_into(&mut a, &ctx, "File Name", "wall");
    let shown = draw(&mut a, &ctx, vec![]);
    let browse = shown.iter().find(|(s, _)| s == "Browse…").unwrap().1;
    click(&mut a, &ctx, browse);
    assert!(a.choosing.is_some(), "the folder panel is open");
    let folder = std::env::temp_dir();
    *answer.borrow_mut() = Some(Some(folder.clone()));
    a.poll_choice(&ctx);
    draw(&mut a, &ctx, vec![]);
    let item = a.editor.scene.bake_item(id).unwrap();
    assert_eq!(item.folder, folder.to_string_lossy());
    assert_eq!(item.pattern, "wall");

    // Browsing again and cancelling also keeps the saved settings.
    let shown = draw(&mut a, &ctx, vec![]);
    let browse = shown.iter().find(|(s, _)| s == "Browse…").unwrap().1;
    click(&mut a, &ctx, browse);
    assert!(a.choosing.is_some());
    *answer.borrow_mut() = Some(None);
    a.poll_choice(&ctx);
    draw(&mut a, &ctx, vec![]);
    let item = a.editor.scene.bake_item(id).unwrap();
    assert_eq!(item.folder, folder.to_string_lossy());
    assert_eq!(item.pattern, "wall");
}

#[test]
fn rows_are_picked_in_order_renamed_and_deleted() {
    let (mut a, ctx, first) = app("");
    run(&mut a, "operandi.bake.item.add");
    let second = a.editor.scene.bake_items[1].id;
    let mut panel = std::mem::take(&mut a.bake_items);
    for (key, how) in [(second, ClickHow::Only), (first, ClickHow::Toggle)] {
        a.bake_items_event(&mut panel, TreeEvent::Click { key, how });
    }
    assert_eq!(panel.picked, [second, first]);
    let name = "Walls".into();
    a.bake_items_event(&mut panel, TreeEvent::Rename { key: first, name });
    assert_eq!(a.editor.scene.bake_items[0].name, "Walls");
    a.bake_items = panel;
    run(&mut a, "operandi.bake.item.delete items:Walls");
    draw(&mut a, &ctx, vec![]);
    assert_eq!(a.bake_items.picked, [second]);
    let shown = draw(&mut a, &ctx, vec![]);
    let delete = shown.iter().find(|(s, _)| s == "Delete").unwrap().1;
    click(&mut a, &ctx, delete);
    assert!(a.editor.scene.bake_items.is_empty(), "{}", a.status);
}

#[test]
fn dragged_meshes_join_the_list_and_the_cross_takes_them_out() {
    let (mut a, ctx, _) = app("uvMap:Bake");
    let mesh = a.editor.scene.active_mut().unwrap().id;
    let shown = draw(&mut a, &ctx, vec![]);
    let empty = "Every mesh with the UV map";
    let list = shown.iter().find(|(s, _)| s == empty).unwrap().1;
    let payload = crate::pass_group_tree_ui::ItemsDrag(vec![mesh]);
    egui::DragAndDrop::set_payload(&ctx, payload);
    let release = Event::PointerButton {
        pos: list,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    };
    draw(&mut a, &ctx, vec![Event::PointerMoved(list), release]);
    assert_eq!(a.editor.scene.bake_items[0].targets, [mesh], "{}", a.status);
    let shown = draw(&mut a, &ctx, vec![]);
    let cross = shown.iter().find(|(s, _)| s == "×").unwrap().1;
    click(&mut a, &ctx, cross);
    assert!(a.editor.scene.bake_items[0].targets.is_empty());
}

#[test]
fn the_panel_says_what_is_wrong_and_asks_before_baking() {
    let (mut a, ctx, id) = app("name:Wall");
    let shown = draw(&mut a, &ctx, vec![]);
    let problem = "Pick the UV map to bake into";
    assert!(shown.iter().any(|(s, _)| s == problem), "{shown:?}");
    ask(&mut a, vec![id]);
    let question = a.bake_items.question.clone().unwrap();
    assert!(!question.can_bake);
    assert_eq!(
        question.text,
        format!("Wall: {problem}.\nWall won't be baked.")
    );
    assert!(a.editor.anim.bake_requests.is_empty());
    draw(&mut a, &ctx, vec![]);
    press(&mut a, &ctx, Key::Enter);
    assert_eq!(a.bake_items.question, None);
    assert!(a.editor.anim.bake_requests.is_empty(), "nothing to bake");
    // All well: no question.
    give_box_uvs(&mut a);
    run(&mut a, "operandi.bake.item.set uvMap:Bake");
    let shown = draw(&mut a, &ctx, vec![]);
    assert!(!shown.iter().any(|(s, _)| s == problem));
    ask(&mut a, vec![id]);
    assert_eq!(a.bake_items.question, None);
    assert_eq!(a.editor.anim.bake_requests.len(), 1);
}

#[test]
fn a_missing_folder_is_made_when_the_answer_is_ok() {
    let (mut a, ctx, id) = app("uvMap:Bake save:true pattern:wall");
    give_box_uvs(&mut a);
    let folder = std::env::temp_dir()
        .join(format!("operandi-bake-panel-{}", std::process::id()))
        .join("new");
    let _ = std::fs::remove_dir_all(&folder);
    a.bake_folder_chosen(id, &folder);
    ask(&mut a, vec![id]);
    let question = a.bake_items.question.clone().unwrap();
    assert!(question.can_bake);
    assert!(question.text.ends_with("Create the folder and bake?"));
    // A folder doesn't help an item that can't bake for another reason.
    run(&mut a, "operandi.bake.item.set uvMap:Gone");
    ask(&mut a, vec![id]);
    assert!(!a.bake_items.question.as_ref().unwrap().can_bake);
    run(&mut a, "operandi.bake.item.set uvMap:Bake");
    ask(&mut a, vec![id]);
    draw(&mut a, &ctx, vec![]);
    press(&mut a, &ctx, Key::Enter);
    let asked = BakeRequest::Bake {
        items: vec![id],
        create_folders: true,
    };
    assert_eq!(a.editor.anim.bake_requests, [asked]);
    a.render.baker = |_, _, _, _| Err("Not here".into());
    a.bake_frame();
    assert!(folder.is_dir(), "{}", a.status);
    std::fs::remove_dir_all(folder.parent().unwrap()).unwrap();
}

#[test]
fn the_tangent_normal_is_picked_among_the_render_outputs() {
    let (mut a, ctx, _) = app("uvMap:Bake");
    let steps = a.editor.history.undo.len();
    let at = |shown: &[(String, Pos2)], text: &str| {
        let found = shown.iter().find(|(s, _)| s.starts_with(text));
        found.unwrap_or_else(|| panic!("no {text} in {shown:?}")).1
    };
    let shown = draw(&mut a, &ctx, vec![]);
    let every = "Every enabled render output";
    at(&shown, every);
    click(&mut a, &ctx, at(&shown, "Add Render Outputs"));
    // A new popup is measured first and shown a frame later.
    draw(&mut a, &ctx, vec![]);
    let shown = draw(&mut a, &ctx, vec![]);
    click(&mut a, &ctx, at(&shown, "Tangent Normal"));
    draw(&mut a, &ctx, vec![]);
    assert!(a.editor.scene.bake_items[0].tangent_normal, "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    let shown = draw(&mut a, &ctx, vec![]);
    assert!(!shown.iter().any(|(s, _)| s == every), "it is the list now");
    click(&mut a, &ctx, at(&shown, "×"));
    draw(&mut a, &ctx, vec![]);
    assert!(!a.editor.scene.bake_items[0].tangent_normal);
}

#[test]
fn a_texture_bake_lists_textures_and_has_no_picture_settings() {
    let (mut a, ctx, _) = app("");
    let at = |shown: &[(String, Pos2)], text: &str| {
        let found = shown.iter().find(|(s, _)| s.starts_with(text));
        found.unwrap_or_else(|| panic!("no {text} in {shown:?}")).1
    };
    let image = operandi_core::paint::NewImage {
        name: Some("Bumps".into()),
        ..Default::default()
    };
    a.run(Command::Paint(
        operandi_core::paint::PaintEdit::AddTexture {
            kind: operandi_core::paint::TextureKind::Color,
            image,
            selected: None,
            item: None,
        },
    ));
    let shown = draw(&mut a, &ctx, vec![]);
    click(&mut a, &ctx, at(&shown, "Add Texture Bake Item"));
    draw(&mut a, &ctx, vec![]);
    let made = a.editor.scene.bake_items[1].clone();
    assert_eq!(made.kind, operandi_core::bake_items::BakeKind::Textures);
    assert_eq!(a.bake_items.picked, [made.id]);
    let shown = draw(&mut a, &ctx, vec![]);
    at(&shown, "Pick the textures to bake into");
    for gone in ["UV Map", "Width", "Save to File", "Add Render Outputs"] {
        assert!(!shown.iter().any(|(s, _)| s == gone), "{gone}");
    }
    click(&mut a, &ctx, at(&shown, "Add Textures"));
    draw(&mut a, &ctx, vec![]);
    let shown = draw(&mut a, &ctx, vec![]);
    click(&mut a, &ctx, at(&shown, "Bumps (Diffuse Color)"));
    draw(&mut a, &ctx, vec![]);
    let textures = &a.editor.scene.bake_items[1].textures;
    assert_eq!(textures.len(), 1, "{}", a.status);
}

/// The two kinds of bake item have studio icons, not a letter each.
#[test]
fn the_list_marks_each_kind_with_an_icon() {
    let (mut a, ctx, _) = app("");
    run(&mut a, "operandi.bake.item.add kind:textures");
    let kinds: Vec<&str> = (a.editor.scene.bake_items.iter())
        .map(|b| b.kind.word())
        .collect();
    assert_eq!(kinds, ["outputs", "textures"]);
    let texts = draw(&mut a, &ctx, vec![]);
    assert!(texts.iter().all(|(t, _)| t != "B" && t != "T"), "{texts:?}");
}
