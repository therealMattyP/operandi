//! The Tips window (UIC-334), as a user meets it.
//!
//! 1. At launch it waits for every question, and an update taken keeps it
//!    away.
//! 2. Each launch shows a tip not seen yet, newest first, then none; the
//!    arrows and arrow keys go round.
//! 3. Don't Show This Again stops it; news still shows once.
//! 4. The first launch with tips counts today's news as seen.
//! 5. Help > Tips opens every tip any time. Esc and the close button close.
//! 6. Try It opens its panel, pinned where it says, and the window stays.
//! 7. Star Us on GitHub opens the project's page, and the window stays.
//! 8. Every shipped tip has a picture of the right size, fits, and names
//!    only actions that exist and no other app.
//! 9. The panel shows the tips instead of the window, at any width.
use super::tip::{PICTURE, key_words, with_keys};
use super::ui::RECTS;
use super::*;
use crate::tests::{box_app, draw, key, pointer};

const SIZE: Vec2 = vec2(1440., 900.);

const READY: LaunchState = LaunchState {
    started: true,
    asking: false,
    checking: false,
    waited: 0.,
    updating: false,
};

struct Test {
    a: Operandi,
    ctx: Context,
}

impl Test {
    /// A launch with `tips.json` as `seen` says.
    fn launched(seen: &Tips) -> Test {
        let a = box_app();
        seen.save(&a.environment.paths().tips()).unwrap();
        Test::launch(a)
    }

    fn launch(mut a: Operandi) -> Test {
        a.native_panels = true;
        a.update_check.launched = true;
        let mut t = Test {
            a,
            ctx: Context::default(),
        };
        t.frame(vec![]);
        t.frame(vec![]);
        t
    }

    fn frame(&mut self, events: Vec<Event>) {
        draw(&mut self.a, &self.ctx, SIZE, events);
    }

    fn click(&mut self, name: &str) {
        let rect = RECTS.with(|r| {
            let rects = r.borrow();
            rects.iter().find(|(n, _)| *n == name).map(|(_, r)| *r)
        });
        let at = rect.unwrap_or_else(|| panic!("no {name}")).center();
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![pointer(at, true, Modifiers::NONE)]);
        self.frame(vec![pointer(at, false, Modifiers::NONE)]);
        self.frame(vec![]);
    }

    /// Turns the window to the tip at `place` in `Tip::all()`.
    fn turn_to(&mut self, place: usize) {
        let open = self.a.tips.open.as_mut().unwrap();
        open.at = open.pages.iter().position(|p| *p == place).unwrap();
        self.frame(vec![]);
    }

    fn seen(&self) -> Tips {
        Tips::load(&self.a.environment.paths().tips())
    }

    /// The tip showing, if the window is open.
    fn showing(&self) -> Option<&'static str> {
        let open = self.a.tips.open.as_ref()?;
        Some(Tip::all()[open.page()].id.as_str())
    }
}

fn ids() -> Vec<&'static str> {
    Tip::all().iter().map(|t| t.id.as_str()).collect()
}

fn news() -> Vec<String> {
    let news = Tip::all().iter().filter(|t| t.news);
    news.map(|t| t.id.clone()).collect()
}

fn tip(id: &str) -> &'static Tip {
    Tip::all().iter().find(|t| t.id == id).unwrap()
}

/// Someone who has seen everything up to `last`.
fn seen_all(last: &str) -> Tips {
    Tips {
        last_tip: last.into(),
        seen_news: Some(news()),
        ..Default::default()
    }
}

#[test]
fn the_launch_waits_its_turn() {
    use LaunchStep::*;
    let step = |change: fn(&mut LaunchState)| {
        let mut s = READY;
        change(&mut s);
        launch_step(s)
    };
    assert_eq!(launch_step(READY), Show);
    assert_eq!(step(|s| s.started = false), Wait);
    assert_eq!(step(|s| s.asking = true), Wait);
    assert_eq!(step(|s| s.checking = true), Wait);
    assert_eq!(
        step(|s| {
            s.checking = true;
            s.waited = UPDATE_WAIT;
        }),
        Show,
        "a slow answer doesn't hold it up"
    );
    assert_eq!(step(|s| s.updating = true), Skip);
}

#[test]
fn it_opens_after_the_recovery_question() {
    let mut a = box_app();
    a.recovery = Some(operandi_core::Scene::default());
    let mut t = Test::launch(a);
    assert_eq!(t.showing(), None, "the question is still open");
    t.a.recovery = None;
    t.frame(vec![]);
    assert_eq!(t.showing(), Some(ids()[0]));
}

/// Jason, 2026-12-31: new tips first, and nothing seen comes back.
#[test]
fn a_launch_shows_only_tips_not_seen_yet_newest_first() {
    let mut seen = seen_all("");
    let mut order = Vec::new();
    seen.seen = Some(vec![ids()[0].into()]);
    loop {
        let t = Test::launched(&seen);
        let Some(id) = t.showing() else {
            break;
        };
        assert!(!order.contains(&id), "{id} came back");
        order.push(id);
        seen = t.seen();
    }
    assert_eq!(order.len(), ids().len() - 1, "one launch each, then none");
    let days: Vec<&str> = order.iter().map(|id| tip(id).added.as_str()).collect();
    assert!(days.is_sorted_by(|a, b| a >= b), "{days:?}");
    let bends: Vec<_> = order.iter().filter(|id| id.starts_with("18-")).collect();
    assert!(
        bends.is_sorted(),
        "one day's tips keep their order: {bends:?}"
    );
    // Help > Tips still has them all, from the one seen last.
    let mut t = Test::launched(&seen);
    t.a.execute("operandi.help.tips");
    assert_eq!(t.showing(), order.last().copied());
    assert_eq!(t.a.tips.open.as_ref().unwrap().pages.len(), ids().len());
}

/// tips.json from before every tip was written down: the news it lists and
/// the round up to its last tip were seen.
#[test]
fn an_older_file_keeps_what_was_seen() {
    let last = ids()[ids().len() - 1];
    assert_eq!(Test::launched(&seen_all(last)).showing(), None);
    let mut seen = seen_all(last);
    let new = seen.seen_news.as_mut().unwrap().pop().unwrap();
    seen.last_tip = ids()[0].into();
    // Its only other unseen tips are the plain ones, which it never listed.
    let unseen = ids().into_iter().skip(1).rev();
    let unseen = unseen.filter(|id| !tip(id).news || *id == new);
    let newest = unseen.max_by_key(|id| tip(id).added.as_str());
    assert_eq!(Test::launched(&seen).showing(), newest);
}

#[test]
fn the_arrows_go_through_the_unseen_first_and_round() {
    let ids = ids();
    // Two not seen.
    let (new, old) = (ids[1], ids[0]);
    let seen = Tips {
        seen: Some(ids[2..].iter().map(|id| id.to_string()).collect()),
        ..seen_all("")
    };
    let mut t = Test::launched(&seen);
    assert_eq!(t.showing(), Some(new));
    t.click("forward");
    assert_eq!(t.showing(), Some(old));
    t.click("forward");
    assert_eq!(t.showing(), Some(ids[2]), "then the seen ones");
    t.frame(vec![key(Key::ArrowLeft)]);
    t.click("back");
    t.click("back");
    assert_eq!(t.showing(), Some(ids[ids.len() - 1]), "round the start");
    t.frame(vec![key(Key::ArrowRight)]);
    assert_eq!(t.showing(), Some(new), "round the end");
}

fn panel_app(seen: &Tips) -> Operandi {
    let mut a = box_app();
    seen.save(&a.environment.paths().tips()).unwrap();
    a.execute("operandi.panel.show kind:{Tips}");
    assert!(a.registry_panel_open(PanelKind::Tips), "{}", a.status);
    a
}

fn in_panel(t: &Test) -> &'static str {
    let open = t.a.tips.panel.as_ref().expect("the panel drew");
    Tip::all()[open.page()].id.as_str()
}

#[test]
fn the_panel_shows_the_launch_tip_and_no_window_opens() {
    let ids = ids();
    let seen = Tips {
        seen: Some(ids[1..].iter().map(|id| id.to_string()).collect()),
        ..seen_all("")
    };
    let mut t = Test::launch(panel_app(&seen));
    t.frame(vec![]);
    assert_eq!(t.showing(), None, "no window");
    assert_eq!(in_panel(&t), ids[0]);
    assert!(t.seen().seen.unwrap().contains(&ids[0].to_owned()));
    t.click("forward");
    assert_eq!(in_panel(&t), ids[1]);
    // The arrow keys are the scene's here.
    t.frame(vec![key(Key::ArrowRight)]);
    assert_eq!(in_panel(&t), ids[1]);
    t.click("hide");
    assert!(t.seen().hide);
    // Help > Tips is the panel while it's open.
    t.a.execute("operandi.help.tips");
    t.frame(vec![]);
    assert_eq!(t.showing(), None);
    assert!(t.a.front_panel(PanelKind::Tips));
}

#[test]
fn opening_the_panel_takes_over_from_the_window() {
    let mut t = Test::launched(&seen_all(""));
    t.click("forward");
    let shown = t.showing().unwrap();
    t.a.execute("operandi.panel.show kind:{Tips}");
    t.frame(vec![]);
    t.frame(vec![]);
    assert_eq!(t.showing(), None);
    assert_eq!(in_panel(&t), shown, "the same tip");
    assert_eq!(t.a.tips.panel.as_ref().unwrap().pages.len(), ids().len());
}

/// Every tip at the narrowest and wider panels: nothing runs over another
/// or out of the panel.
#[test]
fn the_panel_fits_any_width() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    for width in [200., 240., 320., 420., 520., 800.] {
        for page in 0..Tip::all().len() {
            let mut open = a.every_tip().unwrap();
            open.at = open.pages.iter().position(|p| *p == page).unwrap();
            a.tips.panel = Some(open);
            let area = Rect::from_min_size(Pos2::ZERO, vec2(width, 900.));
            for _ in 0..2 {
                let input = RawInput {
                    screen_rect: Some(area),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    let panel = CentralPanel::default().frame(Frame::NONE);
                    panel.show(ctx, |ui| a.tips_panel(ui, area));
                });
            }
            let rects = RECTS.with(|r| r.borrow().clone());
            let what = |name: &str| format!("{name}, {}, {width} wide", Tip::all()[page].id);
            for (i, (name, rect)) in rects.iter().enumerate() {
                assert!(area.contains_rect(*rect), "{}: {rect:?}", what(name));
                // "text" is measured with the title in it.
                for (other, over) in &rects[..i] {
                    let same = [*name, *other] == ["text", "title"];
                    let apart = !rect.shrink(0.5).intersects(*over);
                    assert!(same || apart, "{} over {other}", what(name));
                }
            }
        }
    }
}

#[test]
fn dont_show_this_again_stops_it_until_unticked() {
    let mut t = Test::launched(&seen_all(""));
    t.click("hide");
    assert!(t.showing().is_some(), "ticking it doesn't close the window");
    assert!(t.seen().hide);
    let next = Test::launched(&t.seen());
    assert_eq!(next.showing(), None);
    t.click("hide");
    assert!(!t.seen().hide);
    assert!(Test::launched(&t.seen()).showing().is_some());
}

#[test]
fn news_shows_once_even_when_turned_off() {
    let mut seen = seen_all("");
    seen.hide = true;
    let fresh = seen.seen_news.as_mut().unwrap().remove(0);
    let mut t = Test::launched(&seen);
    assert_eq!(t.showing(), Some(fresh.as_str()));
    let open = t.a.tips.open.as_ref().unwrap();
    assert!(open.news_only && open.pages.len() == 1);
    // Help > Tips from there: every tip.
    t.a.execute("operandi.help.tips");
    assert_eq!(t.a.tips.open.as_ref().unwrap().pages.len(), ids().len());
    assert_eq!(Test::launched(&t.seen()).showing(), None, "only once");
    // With the tips on and the others seen, the window opens on the news.
    seen.hide = false;
    let others = ids().into_iter().filter(|id| *id != fresh);
    seen.seen = Some(others.map(String::from).collect());
    let t = Test::launched(&seen);
    assert_eq!(t.showing(), Some(fresh.as_str()));
    assert!(!t.a.tips.open.as_ref().unwrap().news_only);
}

#[test]
fn the_first_launch_starts_at_the_first_tip_with_no_news_left() {
    // tips.json as a build without the Tips window left it.
    let t = Test::launched(&Tips {
        report_bug_shown: true,
        ..Default::default()
    });
    assert_eq!(t.showing(), Some(ids()[0]));
    let seen = t.seen();
    assert_eq!(seen.seen_news, Some(news()));
    assert!(seen.report_bug_shown, "the rest of the file stays");
}

#[test]
fn help_tips_opens_it_and_esc_closes_it() {
    let mut a = box_app();
    a.activate(Tool::Box);
    let mut t = Test {
        a,
        ctx: Context::default(),
    };
    t.frame(vec![]);
    assert_eq!(t.showing(), None, "no launch tip without the real app");
    t.a.execute("operandi.help.tips");
    t.frame(vec![]);
    assert!(t.showing().is_some());
    let tool = |a: &Operandi| a.editor.session.live.as_ref().map(|l| l.tool);
    assert!(tool(&t.a).is_some());
    t.frame(vec![key(Key::Escape)]);
    assert_eq!(t.showing(), None);
    assert!(tool(&t.a).is_some(), "the Esc was the window's alone");
}

#[test]
fn try_it_opens_the_panel_and_the_window_stays() {
    let mut t = Test::launched(&seen_all(""));
    let mut try_tip = |what| {
        let at = Tip::all().iter().position(|t| t.try_it == Some(what));
        t.turn_to(at.unwrap());
        t.click("try");
        assert!(t.showing().is_some());
        let pinned = t.a.option_popovers.state(OptionPopover::Symmetry);
        (t.a.find_is_open(), pinned.is_some_and(|s| s.pinned))
    };
    // Find makes room for the panel.
    assert_eq!(try_tip(TryIt::Find), (true, false));
    assert_eq!(try_tip(TryIt::Symmetry), (false, true));
}

#[test]
fn try_it_puts_the_keyboard_in_the_properties_search() {
    let tried = |ready: &dyn Fn(&mut Operandi)| {
        let mut t = Test::launched(&seen_all(""));
        ready(&mut t.a);
        let tip = |t: &Tip| t.try_it == Some(TryIt::PropertiesSearch);
        t.turn_to(Tip::all().iter().position(tip).unwrap());
        t.click("try");
        assert!(t.showing().is_some());
        t.frame(vec![]);
        t.frame(vec![Event::Text("smooth".into())]);
        t.a
    };
    let a = tried(&|_| {});
    assert_eq!(a.property_pages.search.text, "smooth");
    // The Shader Tree is up with no layer picked: the item's show instead.
    let a = tried(&|a| {
        a.bring_to_front(PanelKind::ShaderTree);
        assert!(a.property_tabs().is_empty());
    });
    assert_eq!(a.property_pages.search.text, "smooth");
    // Nothing has properties.
    let a = tried(&|a| {
        a.editor.scene.selection.item = None;
        assert!(a.property_tabs().is_empty());
    });
    assert_eq!(a.preferences_ui.search.text, "smooth");
}

#[test]
fn star_us_opens_the_project_page_and_the_window_stays() {
    let mut t = Test::launched(&seen_all(""));
    t.click("star");
    let url = t.a.opened_url.take();
    assert_eq!(url.as_deref(), Some(crate::bug_report::REPORT_REPO_URL));
    assert!(t.showing().is_some());
}

#[test]
fn what_try_it_opens_goes_beside_the_window() {
    let t = Test::launched(&seen_all(""));
    let _ = t.ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            ..Default::default()
        },
        |ctx| {
            let tips = Rect::from_min_size(pos2(420., 250.), vec2(600., 400.));
            let at = t.a.room_beside_tips(ctx, 314., Some(tips));
            assert_eq!(at, pos2(420. - TRY_GAP - 314., 250.));
            // No room for Find there: it starts at the window's edge.
            let at = t.a.room_beside_tips(ctx, 420., Some(tips));
            assert_eq!(at, pos2(TRY_GAP, 250.));
        },
    );
}

#[test]
fn keys_are_the_users_own() {
    assert_eq!(key_words("Alt+Shift+Space", true), "Option+Shift+Space");
    assert_eq!(key_words("Cmd+F", true), "Cmd+F");
    assert_eq!(key_words("Alt+Shift+Space", false), "Alt+Shift+Space");
    let mut a = box_app();
    a.bindings.insert("Find".into(), "Shift+J".into());
    let words = |a: &Operandi, text: &str| with_keys(text, |action| a.tip_key(action));
    assert_eq!(words(&a, "Find with {key:Find}"), "Find with Shift+J");
    a.bindings.insert("Find".into(), String::new());
    assert_eq!(
        words(&a, "{key:Find} finds"),
        "A key you set in the Input Map finds"
    );
}

/// With no key for Suspend Tool, the tip about holding it is left out, and
/// the next one shows instead.
#[test]
fn a_tip_about_a_key_you_have_not_set_is_left_out() {
    let mut a = box_app();
    a.bindings.insert(
        crate::input_devices::hold_keys::SUSPEND.into(),
        String::new(),
    );
    let id = |a: &Operandi| Tip::all()[a.tips.open.as_ref().unwrap().page()].id.clone();
    let seen = Tips {
        seen: Some(
            ids()
                .iter()
                .filter(|id| !["15-hold-q-to-pick", "17-analysis-button"].contains(id))
                .map(|id| id.to_string())
                .collect(),
        ),
        ..seen_all("")
    };
    seen.save(&a.environment.paths().tips()).unwrap();
    let t = Test::launch(a);
    assert_eq!(id(&t.a), "17-analysis-button");
    assert_eq!(
        t.a.tips.open.as_ref().unwrap().pages.len(),
        Tip::all().len() - 1
    );
}

/// The names scripts/guide-name-check.sh keeps out of the guide.
pub(super) fn guide_names() -> Vec<String> {
    let script = include_str!("../../../../../scripts/guide-name-check.sh");
    let line = script.lines().find_map(|l| l.strip_prefix("NAMES='"));
    let names: Vec<String> = line
        .unwrap()
        .trim_end_matches('\'')
        .split('|')
        .map(|n| n.split([' ', '(', '?']).next().unwrap().to_owned())
        .collect();
    assert!(names.iter().any(|n| n == "blender"), "{names:?}");
    names
}

/// The Tips window is open.
pub(super) fn in_tips(a: &Operandi) -> bool {
    a.tips.open.is_some()
}

/// The check on every tip that ships.
#[test]
fn every_tip_is_fit_to_ship() {
    assert_eq!(Tip::all().len(), Tip::files(), "a tip file doesn't read");
    let names = guide_names();
    let mut t = Test::launched(&seen_all(""));
    for (i, tip) in Tip::all().iter().enumerate() {
        let png = eframe::icon_data::from_png_bytes(tip.picture).unwrap();
        let twice = [PICTURE.x as u32 * 2, PICTURE.y as u32 * 2];
        assert_eq!([png.width, png.height], twice, "{}", tip.id);
        let words = format!("{} {}", tip.title, tip.text).to_lowercase();
        for word in words.split(|c: char| !c.is_alphanumeric()) {
            assert!(!names.iter().any(|n| n == word), "{} names {word}", tip.id);
        }
        // "2026-12-31": the order at launch goes by it.
        let day: Vec<usize> = tip.added.split('-').map(str::len).collect();
        let digits = tip.added.chars().all(|c| c == '-' || c.is_ascii_digit());
        assert!(day == [4, 2, 2] && digits, "{}: {}", tip.id, tip.added);
        // Every key it mentions is an Input Map action.
        for action in tip
            .keys
            .iter()
            .filter(|k| k.fixed.is_none())
            .map(|k| &k.action)
        {
            assert!(t.a.bindings.contains_key(action), "{}: {action}", tip.id);
        }
        with_keys(&words_as_written(tip), |action| {
            assert!(t.a.bindings.contains_key(action), "{}: {action}", tip.id);
            None
        });
        // It fits under the picture.
        t.turn_to(i);
        let rect = |name| RECTS.with(|r| r.borrow().iter().find(|(n, _)| *n == name).unwrap().1);
        let text = rect("text");
        assert!(
            text.height() <= super::ui::TEXT_HEIGHT - 8.,
            "{} is too long: {text:?}",
            tip.id
        );
        assert!(
            !rect("title").intersects(rect("star")),
            "{}'s title runs into the star link",
            tip.id
        );
    }
}

fn words_as_written(tip: &Tip) -> String {
    format!("{} {}", tip.title, tip.text)
}
