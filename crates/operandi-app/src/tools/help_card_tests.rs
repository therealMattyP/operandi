//! The card F1 shows (help_card.rs): its words, its buttons, and how it goes.
use super::help_card::{RECTS, words_for};
use super::help_mode::*;
use crate::tests::{box_app, draw, key, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1440., 1000.);

/// An app whose next click is on `id`'s card, which shows.
fn with_card(id: &str, control: bool) -> (Operandi, Context) {
    let (mut a, ctx) = (box_app(), Context::default());
    theme::install(&ctx);
    a.native_panels = true;
    let _ = draw(&mut a, &ctx, SIZE, vec![]);
    a.show_help_card(id, Some(pos2(600., 400.)), control);
    for _ in 0..2 {
        RECTS.with(|r| r.borrow_mut().clear());
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

fn buttons() -> Vec<&'static str> {
    RECTS.with(|r| r.borrow().iter().map(|(name, _)| *name).collect())
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    let _ = draw(a, ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    let _ = draw(a, ctx, SIZE, vec![pointer(at, false, Modifiers::NONE)]);
}

fn press(a: &mut Operandi, ctx: &Context, name: &str) {
    let rects = RECTS.with(|r| r.borrow().clone());
    let (_, rect) = rects.iter().find(|(n, _)| *n == name).expect("a button");
    click(a, ctx, rect.center());
}

#[test]
fn the_words_are_the_guides_or_the_commands_own() {
    let (title, words) = words_for("Twist Bevel").unwrap();
    assert_eq!(title, "Twist Bevel");
    assert!(words.starts_with("Twist Bevel bevels polygons"), "{words}");
    // The page on report bugs is about more: whatever speaks, in words.
    let (title, words) = words_for("operandi.help.reportBug").unwrap();
    assert!(
        !title.contains('.') && !words.is_empty(),
        "{title}: {words}"
    );
    assert!(words_for(VIEW).is_some() && words_for(INTERFACE).is_some());
    assert_eq!(words_for("No Such Thing"), None);
}

/// No Markdown left over, nothing endless, nothing empty.
#[test]
fn every_command_has_words_fit_for_the_card() {
    for entry in operandi_core::command_registry::COMMANDS {
        let Some((title, words)) = words_for(entry.name) else {
            panic!("{}: no words", entry.name);
        };
        let marks = ["**", "](", "<!--", "```", "| "];
        assert!(!marks.iter().any(|m| words.contains(m)), "{title}: {words}");
        assert!(words.len() < 700, "{title}: {} long", words.len());
        assert!(!title.trim().is_empty(), "{}", entry.name);
    }
}

#[test]
fn it_opens_the_guide_page_the_lesson_or_points_at_the_button() {
    let (mut a, ctx) = with_card("Bevel", true);
    assert_eq!(buttons(), ["Start Lesson", "Open Guide Page"]);
    let delay = |ctx: &Context| ctx.style().interaction.tooltip_delay;
    assert!(delay(&ctx) > 60., "no tooltip over the card");
    press(&mut a, &ctx, "Open Guide Page");
    assert_eq!(a.opened_url.take(), Some(help_url("Bevel")));
    let _ = draw(&mut a, &ctx, SIZE, vec![]);
    assert!(delay(&ctx) < 2. && a.help_mode.card.is_none());
    assert!(!a.editor.session.has_active_task(), "Bevel didn't start");

    let (mut a, ctx) = with_card("Edge Bevel", false);
    assert_eq!(buttons(), ["Show Me Where", "Open Guide Page"]);
    press(&mut a, &ctx, "Show Me Where");
    assert!(a.show_where_on() && a.help_mode.card.is_none());

    let (mut a, ctx) = with_card("Bevel", true);
    press(&mut a, &ctx, "Start Lesson");
    for _ in 0..3 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert_eq!(a.scene_name(), "Practice", "{}", a.status);
}

#[test]
fn a_click_elsewhere_or_a_key_closes_it_and_esc_does_only_that() {
    let (mut a, ctx) = with_card(VIEW, false);
    assert_eq!(buttons(), ["Open Guide Page"]);
    let area = a.help_mode.card.as_ref().unwrap().area.unwrap();
    click(&mut a, &ctx, area.min + vec2(5., 5.));
    assert!(a.help_mode.card.is_some(), "a click on the card keeps it");
    assert!(a.editor.scene.selection.faces.is_empty());
    click(&mut a, &ctx, area.max + vec2(30., 30.));
    assert!(a.help_mode.card.is_none());

    let (mut a, ctx) = with_card("Cube", true);
    a.execute("Bevel");
    let _ = draw(&mut a, &ctx, SIZE, vec![key(Key::Escape)]);
    let _ = draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.help_mode.card.is_none());
    assert!(
        a.editor.session.has_active_task(),
        "Esc left the tool alone"
    );
    assert_eq!(a.opened_url, None);
}

#[test]
fn it_says_why_the_command_cannot_run() {
    let (mut a, ctx) = with_card("Remesh", true);
    let height = |a: &Operandi| a.help_mode.card.as_ref().unwrap().area.unwrap().height();
    let free = height(&a);
    a.execute("Polygons");
    a.execute("Bevel");
    let state = a.line_state("Remesh").unwrap();
    assert!(state.unavailable.is_some());
    a.show_help_card("Remesh", Some(pos2(600., 400.)), true);
    for _ in 0..2 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert!(height(&a) > free, "a line more, with the reason");
}
