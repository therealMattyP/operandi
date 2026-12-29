//! Drop-down press-drag pick (UIC-25, Jason 2026-12-19): press opens the
//! list, slide and let go picks; a plain click still opens it for a second
//! click; letting go off the list picks nothing; a scrolling panel under
//! the drop-down holds still meanwhile.
use crate::controls::dropdown::ComboBox;
use crate::*;

const SIZE: Vec2 = vec2(400., 300.);
const ENTRIES: [&str; 3] = ["Alpha", "Bravo", "Charlie"];

/// A tiny window: a tall scrolling panel with a drop-down near its top.
struct Harness {
    ctx: Context,
    picked: usize,
    button: Rect,
    rows: Vec<Rect>,
    time: f64,
    viewport: ViewportId,
    cleanup_at: Option<Pos2>,
}

impl Harness {
    fn new() -> Self {
        Self::in_viewport(ViewportId::ROOT)
    }

    fn in_viewport(viewport: ViewportId) -> Self {
        let mut h = Self {
            ctx: Context::default(),
            picked: 0,
            button: Rect::NOTHING,
            rows: Vec::new(),
            time: 0.,
            viewport,
            cleanup_at: None,
        };
        if viewport != ViewportId::ROOT {
            h.ctx.set_embed_viewports(false);
            h.ctx
                .options_mut(|o| o.max_passes = std::num::NonZeroUsize::MIN);
            Context::set_immediate_viewport_renderer(|ctx, mut viewport| {
                let raw = CHILD_INPUT.take().expect("child viewport input");
                assert_eq!(raw.viewport_id, viewport.ids.this);
                let _ = ctx.run(raw, |ctx| (viewport.viewport_ui_cb)(ctx));
            });
        }
        h.frame(vec![]);
        h.frame(vec![]);
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1. / 60.;
        let mut raw = RawInput {
            viewport_id: self.viewport,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events,
            time: Some(self.time),
            focused: true,
            ..Default::default()
        };
        raw.viewports.entry(self.viewport).or_default();
        let (mut picked, mut button, mut rows) = (self.picked, Rect::NOTHING, Vec::new());
        let mut draw = |ctx: &Context| {
            egui::CentralPanel::default().show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let shown = ComboBox::from_id_salt("test-dropdown")
                        .selected_text(ENTRIES[picked])
                        .show_ui(ui, |ui| {
                            for (i, name) in ENTRIES.iter().enumerate() {
                                let row = ui.selectable_value(&mut picked, i, *name);
                                rows.push(row.rect);
                            }
                        });
                    button = shown.response.rect;
                    // Tall enough to scroll.
                    ui.add_space(2000.);
                });
            });
        };
        if self.viewport == ViewportId::ROOT {
            let _ = self.ctx.run(raw, draw);
        } else {
            // Native immediate viewports run inside a main-window pass;
            // only the child receives the physical pointer events.
            let root = RawInput {
                viewport_id: ViewportId::ROOT,
                events: Vec::new(),
                ..raw.clone()
            };
            CHILD_INPUT.set(Some(raw));
            let _ = self.ctx.run(root, |ctx| {
                assert!(
                    !ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_released()),
                    "a render-window pick generated a main-window click"
                );
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(at) = self.cleanup_at {
                        assert!(
                            !ui.put(
                                Rect::from_center_size(at, vec2(100., 20.)),
                                egui::Button::new("Mesh Cleanup"),
                            )
                            .clicked()
                        );
                    }
                });
                ctx.show_viewport_immediate(
                    self.viewport,
                    egui::ViewportBuilder::default(),
                    |ctx, _| draw(ctx),
                );
            });
        }
        (self.picked, self.button, self.rows) = (picked, button, rows);
    }

    fn open(&self) -> bool {
        !self.rows.is_empty()
    }

    /// Presses at `at` and waits a few frames (the list lays itself out
    /// on its first frame).
    fn press(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at), button(at, true)]);
        for _ in 0..3 {
            self.frame(vec![]);
        }
    }

    fn slide(&mut self, from: Pos2, to: Pos2) {
        for step in 1..=8 {
            self.frame(vec![Event::PointerMoved(from.lerp(to, step as f32 / 8.))]);
        }
    }

    fn release(&mut self, at: Pos2) {
        self.frame(vec![button(at, false)]);
        self.frame(vec![]);
        self.frame(vec![]);
    }
}

thread_local! {
    static CHILD_INPUT: std::cell::Cell<Option<RawInput>> = const { std::cell::Cell::new(None) };
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn a_press_opens_the_list_and_letting_go_on_an_entry_picks_it() {
    let mut h = Harness::new();
    let at = h.button.center();
    h.press(at);
    assert!(h.open(), "the press opens the list before any release");
    let bravo = h.rows[1].center();
    let button = h.button;
    h.slide(at, bravo);
    assert_eq!(h.button, button, "the panel under it doesn't scroll");
    h.release(bravo);
    assert_eq!(h.picked, 1, "letting go on Bravo picks it");
    assert!(!h.open(), "and closes the list");
}

#[test]
fn a_plain_click_still_opens_the_list_for_a_second_click() {
    let mut h = Harness::new();
    let at = h.button.center();
    h.press(at);
    h.release(at);
    assert!(h.open(), "the list stays open after a click");
    let charlie = h.rows[2].center();
    h.frame(vec![Event::PointerMoved(charlie)]);
    h.frame(vec![button(charlie, true), button(charlie, false)]);
    h.frame(vec![]);
    assert_eq!(h.picked, 2);
    assert!(!h.open());
}

#[test]
fn letting_go_off_the_list_picks_nothing_and_closes_it() {
    let mut h = Harness::new();
    let at = h.button.center();
    h.press(at);
    let away = pos2(SIZE.x - 10., SIZE.y - 10.);
    h.slide(at, away);
    h.release(away);
    assert_eq!(h.picked, 0, "nothing picked");
    assert!(!h.open(), "the list closes");
}

#[test]
fn a_one_frame_click_works_as_before() {
    // Tests and accessibility clicks press and release in one frame.
    let mut h = Harness::new();
    let at = h.button.center();
    h.frame(vec![Event::PointerMoved(at)]);
    h.frame(vec![button(at, true), button(at, false)]);
    h.frame(vec![]);
    assert!(h.open());
}

/// #2252: a map picked in the floating Render window must never click a
/// main-window button at the same window-local position.
#[test]
fn floating_dropdown_pick_stays_in_its_window() {
    let mut h = Harness::in_viewport(ViewportId::from_hash_of("operandi-render-window"));
    h.press(h.button.center());
    assert!(h.open());
    let at = h.rows[1].center();
    h.slide(h.button.center(), at);
    h.cleanup_at = Some(at);
    h.frame(vec![]);
    h.frame(vec![]);
    h.release(at);
    assert_eq!(h.picked, 1, "the render-window map was picked");
    assert!(!h.open());
}

/// Every drop-down gets press-drag pick only if it is ours: the toolkit's
/// own combo box is used nowhere else in the app.
#[test]
fn no_drop_down_uses_the_toolkits_combo_box_directly() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![src];
    let mut found = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs")
                && !path.ends_with("controls/dropdown.rs")
                && !path.ends_with("controls/dropdown_tests.rs")
                && std::fs::read_to_string(&path)
                    .unwrap()
                    .contains(concat!("egui::", "ComboBox"))
            {
                found.push(path);
            }
        }
    }
    assert!(
        found.is_empty(),
        "use controls::dropdown::ComboBox in {found:?}"
    );
}

/// A form in a menu (New Map…'s shape) with a drop-down in it, a panel
/// button beside it, and a switch that takes the form away.
struct FormHarness {
    ctx: Context,
    /// The form sits in a submenu of the menu, as Edit Values > Math does.
    nested: bool,
    gone: bool,
    picked: usize,
    outside_clicks: usize,
    menu: Rect,
    button: Option<Rect>,
    rows: Vec<Rect>,
    outside: Rect,
    time: f64,
}

impl FormHarness {
    /// With the form open.
    fn new(nested: bool) -> Self {
        let mut h = Self {
            ctx: Context::default(),
            nested,
            gone: false,
            picked: 0,
            outside_clicks: 0,
            menu: Rect::NOTHING,
            button: None,
            rows: Vec::new(),
            outside: Rect::NOTHING,
            time: 0.,
        };
        h.wait();
        h.click(h.menu.center());
        if nested {
            // The submenu's button is the menu's only row.
            h.click(h.menu.left_bottom() + vec2(20., 16.));
        }
        assert!(h.button.is_some(), "the form is open");
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        use egui::containers::menu::{MenuButton, SubMenuButton};
        self.time += 1. / 60.;
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700., 500.))),
            events,
            time: Some(self.time),
            focused: true,
            ..Default::default()
        };
        self.button = None;
        self.rows.clear();
        let ctx = self.ctx.clone();
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let at = Rect::from_min_size(pos2(560., 440.), vec2(100., 24.));
                let outside = ui.put(at, egui::Button::new("Outside"));
                self.outside = outside.rect;
                self.outside_clicks += usize::from(outside.clicked());
                if self.gone {
                    return;
                }
                let config = crate::items::vertex_map_forms::form_config;
                let place = Rect::from_min_size(pos2(10., 10.), vec2(100., 24.));
                ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
                    let menu = MenuButton::new("New Map…").config(config());
                    let (r, _) = menu.ui(ui, |ui| {
                        if self.nested {
                            let sub = SubMenuButton::new("Math…").config(config());
                            sub.ui(ui, |ui| self.form(ui));
                        } else {
                            self.form(ui);
                        }
                    });
                    self.menu = r.rect;
                });
            });
        });
    }

    fn form(&mut self, ui: &mut Ui) {
        let shown = ComboBox::from_id_salt("form-dropdown")
            .selected_text(ENTRIES[self.picked])
            .show_ui(ui, |ui| {
                for (i, name) in ENTRIES.iter().enumerate() {
                    let row = ui.selectable_value(&mut self.picked, i, *name);
                    self.rows.push(row.rect);
                }
            });
        self.button = Some(shown.response.rect);
        ui.label("Name");
    }

    fn wait(&mut self) {
        for _ in 0..4 {
            self.frame(vec![]);
        }
    }

    fn press(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![button(at, true)]);
        self.wait();
    }

    /// A press and a release some frames later, as a hand makes them.
    fn click(&mut self, at: Pos2) {
        self.press(at);
        self.frame(vec![button(at, false)]);
        self.wait();
    }
}

/// Opening a drop-down inside a form in a menu closed the form, so its
/// list was never seen (New Map…'s Type, Edit Values > Math).
#[test]
fn a_drop_down_in_a_form_opens_and_picks_without_closing_the_form() {
    for nested in [false, true] {
        let mut h = FormHarness::new(nested);
        h.click(h.button.unwrap().center());
        assert!(h.button.is_some(), "the form stays open (nested: {nested})");
        assert_eq!(h.rows.len(), 3, "the list is open (nested: {nested})");
        h.click(h.rows[1].center());
        assert_eq!(h.picked, 1, "nested: {nested}");
        assert!(h.rows.is_empty(), "the pick closes the list");
        assert!(h.button.is_some(), "and leaves the form open");
        // Press, slide, let go works in a form too.
        let from = h.button.unwrap().center();
        h.press(from);
        let to = h.rows[2].center();
        for step in 1..=8 {
            let at = from.lerp(to, step as f32 / 8.);
            h.frame(vec![Event::PointerMoved(at)]);
        }
        h.frame(vec![button(to, false)]);
        h.wait();
        assert_eq!(h.picked, 2, "nested: {nested}");
        assert!(h.button.is_some(), "the form is still open");
        // A click elsewhere closes the form as before, and clicks count.
        h.click(h.outside.center());
        assert!(h.button.is_none(), "a click outside closes the form");
        let before = h.outside_clicks;
        h.click(h.outside.center());
        assert_eq!(h.outside_clicks, before + 1);
    }
}

/// A click outside with the list open closes the list, then the form.
#[test]
fn a_click_outside_an_open_list_in_a_form_never_picks() {
    let mut h = FormHarness::new(false);
    h.click(h.button.unwrap().center());
    h.click(h.outside.center());
    assert!(h.rows.is_empty());
    h.click(h.outside.center());
    assert!(h.button.is_none());
    assert_eq!(h.picked, 0);
}

/// A drop-down that goes away while the mouse is down on it used to spoil
/// every later click in the window: nothing could be pressed any more and
/// the app had to be force-quit (Jason 2026-12-29).
#[test]
fn a_drop_down_that_vanishes_mid_press_leaves_later_clicks_alone() {
    let mut h = FormHarness::new(false);
    let at = h.button.unwrap().center();
    h.press(at);
    h.gone = true;
    h.frame(vec![button(at, false)]);
    h.wait();
    for n in 1..=3 {
        h.click(h.outside.center());
        assert_eq!(h.outside_clicks, n, "click {n} reaches the button");
    }
}

/// The same when the release never arrives (the window lost the mouse).
#[test]
fn a_lost_release_after_a_drop_down_vanishes_costs_no_click() {
    let mut h = FormHarness::new(false);
    h.press(h.button.unwrap().center());
    h.gone = true;
    h.wait();
    h.click(h.outside.center());
    assert_eq!(h.outside_clicks, 1);
}

/// A form that went away with its list open opens again without the list.
#[test]
fn a_form_opens_again_without_its_old_list() {
    let mut h = FormHarness::new(false);
    h.click(h.button.unwrap().center());
    assert!(!h.rows.is_empty());
    h.gone = true;
    h.wait();
    h.gone = false;
    h.wait();
    assert!(h.button.is_none(), "the form is closed");
    h.click(h.menu.center());
    assert!(h.button.is_some());
    assert!(h.rows.is_empty(), "the list stays closed");
}
