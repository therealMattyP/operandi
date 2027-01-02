//! Lessons (UIC-334), and the check that plays every one that ships.
//!
//! 1. A lesson file that doesn't read, names another app or fails its own
//!    rules is a mistake in the file: the test fails.
//! 2. A lesson a change elsewhere broke only warns, naming the step
//!    (`every_lesson_plays`), because the app then leaves it off its list.
//!    `OPERANDI_LESSONS_STRICT=1` makes that fail too.
//! 3. A person's own way through counts: real clicks, keys and drags.
//! 4. Show Me undoes itself, Skip Step goes on, and Stop Lesson gives the
//!    scene, the tool settings and the tool bar tab back.
use super::lesson::{Detail, Lesson};
use super::lesson_play::Did;
use super::lesson_ui::{PICTURE, STEP_ROW};
use super::tests::{guide_names, in_tips};
use super::ui::RECTS;
use super::*;
use crate::tests::{box_app, draw, key, pointer};

const SIZE: Vec2 = vec2(1440., 900.);

struct Test {
    a: Operandi,
    ctx: Context,
}

impl Test {
    /// The Tips panel, or with `window` the Tips window, in an app with a
    /// box of the user's own.
    fn new(window: bool) -> Test {
        let mut t = Test {
            a: box_app(),
            ctx: Context::default(),
        };
        t.a.native_panels = true;
        t.a.tips.launch_done = true;
        if !window {
            t.a.execute("operandi.panel.show kind:{Tips}");
        }
        t.frame(vec![]);
        t
    }

    fn frame(&mut self, events: Vec<Event>) {
        draw(&mut self.a, &self.ctx, SIZE, events);
    }

    /// Lets `seconds` of the app's clock pass.
    fn wait(&mut self, seconds: f64) {
        let on = self.a.tips.lessons.on.as_mut();
        if let Some(on) = on {
            on.hurry(seconds);
        }
        self.frame(vec![]);
    }

    fn click_at(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![pointer(at, true, Modifiers::NONE)]);
        self.frame(vec![pointer(at, false, Modifiers::NONE)]);
        self.frame(vec![]);
        // The page may scroll to its buttons.
        self.frame(vec![]);
        self.frame(vec![]);
    }

    fn rect(&self, name: &str) -> Option<Rect> {
        RECTS.with(|r| {
            let rects = r.borrow();
            rects.iter().find(|(n, _)| *n == name).map(|(_, r)| *r)
        })
    }

    fn click(&mut self, name: &str) {
        let rect = self.rect(name);
        self.click_at(rect.unwrap_or_else(|| panic!("no {name}")).center());
    }

    fn start(&mut self, about: &str) {
        self.a
            .execute(&format!("operandi.help.lessons about:{{{about}}}"));
        self.frame(vec![]);
        self.frame(vec![]);
        assert!(self.a.tips.lessons.on.is_some(), "{}", self.a.status);
    }

    fn press(&mut self, key: Key) {
        // A digit comes with where it sits, as the window reports it.
        let digit = crate::input::physical_digit(key);
        for pressed in [true, false] {
            let number = digit.map(|digit| crate::native::NumberKey {
                digit,
                keypad: false,
                pressed,
            });
            self.a.native_numbers = number.into_iter().collect();
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.frame(vec![]);
    }

    fn done(&self) -> usize {
        self.a
            .tips
            .lessons
            .on
            .as_ref()
            .expect("a lesson is on")
            .done
    }

    /// Clicks the row of `step`, in the list at Detailed.
    fn click_step(&mut self, step: usize) {
        self.click_at(self.row(step).center());
    }

    fn row(&self, step: usize) -> Rect {
        RECTS.with(|r| {
            let rects = r.borrow();
            let mut rows = rects.iter().filter(|(n, _)| *n == STEP_ROW);
            rows.nth(step).expect("that step has a row").1
        })
    }

    fn on(&self) -> &super::lesson_play::Playing {
        self.a.tips.lessons.on.as_ref().expect("a lesson is on")
    }

    fn polygons(&self) -> usize {
        self.a.editor.scene.active().unwrap().mesh.faces.len()
    }
}

#[test]
fn every_lesson_file_reads() {
    assert_eq!(
        Lesson::all().len(),
        Lesson::files(),
        "a lesson doesn't read"
    );
    let names = guide_names();
    let a = box_app();
    for lesson in Lesson::all() {
        let id = &lesson.id;
        assert!(!lesson.steps.is_empty(), "{id} has no steps");
        let mut words = vec![&lesson.title, &lesson.goal, &lesson.finished];
        for step in &lesson.steps {
            words.extend([&step.text, &step.why].into_iter().chain(&step.short));
            words.extend(step.hints.iter().map(|hint| &hint.say));
            assert!(!step.show.is_empty(), "{id}: nothing shows {}", step.text);
        }
        for text in words {
            for word in text.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
                assert!(!names.iter().any(|n| n == word), "{id} names {word}");
            }
            super::tip::with_keys(text, |action| {
                assert!(a.bindings.contains_key(action), "{id}: {action}");
                None
            });
        }
        // The Short level ends where the lesson does.
        let last = lesson.steps.last().unwrap();
        assert!(
            last.short.is_some(),
            "{id}: its last step has no short line"
        );
    }
}

/// What a lesson that a change elsewhere broke says: the lesson, the step
/// and what is wrong. Enough to mend it.
#[test]
fn every_lesson_plays() {
    use std::io::Write;
    let mut broken = Vec::new();
    for (i, lesson) in Lesson::all().iter().enumerate() {
        let mut a = box_app();
        let why = match lesson.unknown_command() {
            Some(line) => Some(format!("it names \"{line}\", which isn't a command")),
            None => a.try_lesson(i).err(),
        };
        if let Some(why) = why {
            broken.push(format!("assets/lessons/{}.json: {why}", lesson.id));
        }
    }
    for line in &broken {
        // Past the test harness, which keeps a passing test's words. GitHub
        // shows the line on the pull request.
        let file = "crates/operandi-app/assets/lessons/README.md";
        let _ = writeln!(
            std::io::stderr(),
            "::warning file={file},title=A lesson needs mending::{line}"
        );
    }
    let strict = std::env::var("OPERANDI_LESSONS_STRICT").is_ok_and(|v| v == "1");
    assert!(!strict || broken.is_empty(), "{broken:#?}");
}

/// The Bevel lesson ships with the player, so this one must work.
#[test]
fn the_bevel_lesson_fits_this_version() {
    let at = Lesson::all().iter().position(|l| l.id == "bevel").unwrap();
    assert_eq!(box_app().try_lesson(at), Ok(()));
}

#[test]
fn a_lesson_that_no_longer_fits_says_which_step_and_leaves_the_list() {
    let mut lesson = Lesson::clone(&Lesson::all()[0]);
    lesson.steps[2].show = vec!["Extrude".into()];
    let why = box_app().try_this_lesson(&lesson).unwrap_err();
    assert!(why.starts_with("step 3 (Start Bevel"), "{why}");
    assert!(why.contains("not Bevel"), "{why}");
    lesson.steps[2].at = "No Such Command".into();
    assert_eq!(lesson.unknown_command(), Some("No Such Command"));
    let mut a = box_app();
    a.tips.lessons.leave_out(0);
    assert_eq!(a.lesson_about(&Lesson::all()[0].about), None);
}

/// A scene that can't be made is named too, not only a step.
#[test]
fn a_scene_line_that_fails_is_named() {
    let mut lesson = Lesson::clone(&Lesson::all()[0]);
    lesson.scene.push("item.name".into());
    let mut a = box_app();
    let why = a.try_this_lesson(&lesson).unwrap_err();
    assert!(why.contains("the scene's \"item.name\""), "{why}");
}

#[test]
fn a_person_does_the_bevel_lesson_with_keys_and_the_mouse() {
    let mut t = Test::new(false);
    let own = t.a.editor.scene.clone();
    t.start("Bevel");
    assert_eq!((t.done(), t.polygons()), (0, 6));
    assert!(t.a.in_practice_scene() && !t.a.dirty());
    assert_eq!(t.a.scene_name(), "Practice");
    let digit = t.a.shortcut_binding("Polygons").unwrap().to_owned();
    assert_eq!(digit, "3");
    t.press(Key::Num3);
    assert_eq!(t.done(), 1, "{}", t.a.status);
    // From above, the cube's top is in the middle of the view.
    t.a.camera.view = crate::View::Top;
    t.a.camera.target = DVec3::ZERO;
    t.frame(vec![]);
    let middle = t.a.viewport_rect.center();
    t.click_at(middle);
    assert_eq!(t.done(), 2, "{}", t.a.status);
    t.press(Key::B);
    assert_eq!(t.done(), 3, "{}", t.a.status);
    let from = middle + vec2(60., 60.);
    t.frame(vec![Event::PointerMoved(from)]);
    t.frame(vec![pointer(from, true, Modifiers::NONE)]);
    for i in 1..=8 {
        t.frame(vec![Event::PointerMoved(from + vec2(10., -10.) * i as f32)]);
    }
    let to = from + vec2(80., -80.);
    t.frame(vec![pointer(to, false, Modifiers::NONE)]);
    t.frame(vec![]);
    assert_eq!((t.done(), t.polygons()), (4, 10), "{}", t.a.status);
    t.press(Key::Q);
    assert!(t.a.tips.lessons.on.as_ref().unwrap().finished());
    t.click("Do It Again");
    assert_eq!((t.done(), t.polygons()), (0, 6));
    for _ in 0..5 {
        t.click("Skip Step");
    }
    assert!(t.on().finished() && t.rect("Stop Lesson").is_none());
    t.click("Back to My Scene");
    assert!(t.a.tips.lessons.on.is_none());
    assert_eq!(t.a.scenes.tabs.len(), 1);
    assert!(t.a.editor.scene == own, "the user's scene is as it was");
    assert!(!t.a.in_practice_scene());
}

#[test]
fn show_me_undoes_itself_and_skip_step_goes_on() {
    let mut t = Test::new(false);
    t.start("Bevel");
    for step in 0..5 {
        assert_eq!(t.done(), step);
        let before = t.a.editor.scene.clone();
        t.click("Show Me");
        let on = t.a.tips.lessons.on.as_ref().unwrap();
        assert!(on.showing());
        let lines = on.lesson().steps[step].show.len();
        for _ in 0..=lines {
            t.wait(2.);
        }
        // The result and the ring stay, however long the person takes.
        assert!(t.on().showing() && t.a.show_where_on(), "step {step}");
        t.click("My Turn");
        assert!(!t.a.show_where_on());
        assert!(!t.on().showing() && !t.on().note.is_empty());
        assert_eq!(t.done(), step, "the step is still the person's");
        assert!(t.a.editor.scene == before, "step {step}");
        t.click("Skip Step");
        assert_eq!(t.done(), step + 1, "{}", t.a.status);
    }
    assert_eq!(t.polygons(), 10);
}

#[test]
fn show_me_goes_on_to_the_end_when_asked() {
    let mut t = Test::new(false);
    t.start("Bevel");
    let before = t.a.editor.scene.clone();
    t.click("Show Me");
    // Straight on: the buttons don't end it, as a press elsewhere does.
    t.click("Next Step");
    let step = |t: &Test| t.a.tips.lessons.on.as_ref().unwrap().step();
    assert_eq!((step(&t), t.done()), (1, 0));
    t.click("Show the Rest");
    let mut most = 0;
    for _ in 0..40 {
        t.wait(2.);
        most = most.max(t.polygons());
    }
    assert_eq!(most, 10, "the whole bevel was shown");
    assert!(t.on().showing(), "the result stays");
    t.click("My Turn");
    let on = t.a.tips.lessons.on.as_ref().unwrap();
    assert!(!on.showing() && !on.note.is_empty());
    assert_eq!(t.done(), 0);
    assert!(t.a.editor.scene == before);
}

#[test]
fn it_says_what_is_off_until_it_is_put_right() {
    let mut t = Test::new(false);
    t.start("Bevel");
    t.click("Skip Step");
    let hint = |t: &mut Test, line: &str| {
        t.a.execute(line);
        t.frame(vec![]);
        t.frame(vec![]);
        t.a.tips.lessons.on.as_ref().unwrap().hint.clone()
    };
    let side = hint(
        &mut t,
        "operandi.select.elements layer:1 type:polygon mode:set numbers:0",
    );
    assert!(
        side.as_ref().is_some_and(|h| h.contains("side")),
        "{side:?}"
    );
    let all = hint(&mut t, "Select All");
    assert!(all.as_ref().is_some_and(|h| h.contains("only")), "{all:?}");
    let right = "operandi.select.elements layer:1 type:polygon mode:set numbers:5";
    assert_eq!(hint(&mut t, right), None);
    assert_eq!(t.done(), 2);
}

#[test]
fn show_me_where_points_at_the_step() {
    let mut t = Test::new(false);
    t.start("Bevel");
    for step in 0..5 {
        t.click("Show Me Where");
        for _ in 0..40 {
            t.frame(vec![]);
            if t.a.pointing().is_some() {
                break;
            }
        }
        assert_eq!(t.a.pointing(), Some(Ok(())), "step {step}");
        t.click("Skip Step");
        assert!(!t.a.show_where_on());
    }
}

/// The Bevel lesson's second step rings the top polygon, not the whole view.
#[test]
fn a_step_marks_its_exact_spot() {
    let mut t = Test::new(false);
    t.start("Bevel");
    t.click("Skip Step");
    t.click("Show Me Where");
    for _ in 0..4 {
        t.frame(vec![]);
    }
    let found = t.a.found_where().unwrap();
    assert_eq!(found["marked"], true, "{found}");
    // Show Me rings it as well.
    t.click("Show Me");
    t.frame(vec![]);
    assert_eq!(t.a.found_where().unwrap()["marked"], true);
}

#[test]
fn a_mark_that_is_not_there_names_the_step() {
    let mark = |json: &str| Some(serde_json::from_str(json).unwrap());
    let mut lesson = Lesson::clone(&Lesson::all()[0]);
    lesson.steps[1].mark = mark(r#"{"polygon": 77}"#);
    let why = box_app().try_this_lesson(&lesson).unwrap_err();
    assert!(
        why.contains("step 2 can't mark") && why.contains("77"),
        "{why}"
    );
    lesson.steps[1].mark = None;
    lesson.steps[3].mark = mark(r#"{"handle": "Inset"}"#);
    assert_eq!(box_app().try_this_lesson(&lesson), Ok(()));
    lesson.steps[0].mark = mark(r#"{"point": 0}"#);
    let why = box_app().try_this_lesson(&lesson).unwrap_err();
    assert!(why.contains("its at must be 3D View"), "{why}");
}

/// Show Me's drag: the mesh changes while the pointer moves, then it all
/// stands still until a press.
#[test]
fn show_me_plays_the_drag_once() {
    let mut t = Test::new(false);
    t.start("Bevel");
    for _ in 0..3 {
        t.click("Skip Step");
    }
    t.click("Show Me");
    let polygons = |t: &Test| t.a.editor.scene.active().unwrap().mesh.vertices.clone();
    let mut shapes = vec![polygons(&t)];
    for _ in 0..400 {
        t.frame(vec![]);
        if shapes.last() != Some(&polygons(&t)) {
            shapes.push(polygons(&t));
        }
    }
    assert!(shapes.len() > 8, "a drag, not a jump: {}", shapes.len());
    assert!(t.on().showing());
    let (last, n) = (shapes.pop(), shapes.len());
    for _ in 0..60 {
        t.frame(vec![]);
    }
    assert_eq!(last, Some(polygons(&t)), "it played once ({n})");
}

/// The Bevel lesson at its second step, with the camera as `view` leaves it.
fn at_the_top(view: impl Fn(&mut crate::Camera)) -> Test {
    let mut t = Test::new(false);
    t.a.camera = Default::default();
    t.start("Bevel");
    t.click("Skip Step");
    view(&mut t.a.camera);
    t.frame(vec![]);
    t
}

/// Shows where the step is and gives the way time to end.
fn look(t: &mut Test) {
    t.click("Show Me Where");
    for _ in 0..60 {
        t.frame(vec![]);
    }
}

#[test]
fn the_camera_comes_to_a_spot_out_of_sight_and_goes_back_after_the_step() {
    for (what, view) in [
        ("from below", (|c| c.pitch = -0.6) as fn(&mut crate::Camera)),
        ("from right below", |c| c.pitch = -1.55),
        ("outside", |c| c.target.x += 30.),
        ("tiny", |c| c.distance *= 60.),
    ] {
        let mut t = at_the_top(view);
        let home = t.a.camera.pose();
        look(&mut t);
        assert!(t.a.camera.pose() != home, "{what}");
        let found = t.a.found_where().unwrap();
        assert_eq!(found["marked"], true, "{what}");
        let r = t.a.viewport_rect;
        let mark = crate::window_layout::lesson_mark::Mark::Polygon(5);
        let spot = t.a.mark_spot(&mark, r).unwrap().bounds();
        assert!(
            r.contains_rect(spot) && spot.width() > 40.,
            "{what}: {spot}"
        );
        let (_, face, _) = t.a.pick_face(spot.center(), r).unwrap();
        assert_eq!(face, 5, "{what}: the top is in sight");
        t.click("Skip Step");
        for _ in 0..60 {
            t.frame(vec![]);
        }
        assert_eq!(t.a.camera.pose(), home, "{what}: and back");
    }
}

#[test]
fn the_camera_stays_when_the_spot_shows_or_the_person_moves_it() {
    let mut t = at_the_top(|_| {});
    let home = t.a.camera.pose();
    look(&mut t);
    assert_eq!(t.a.camera.pose(), home, "it shows already");

    let mut t = at_the_top(|c| c.pitch = -0.6);
    look(&mut t);
    t.a.camera.yaw += 0.2;
    let theirs = t.a.camera.pose();
    t.click("Skip Step");
    for _ in 0..60 {
        t.frame(vec![]);
    }
    assert_eq!(t.a.camera.pose(), theirs);
}

/// A command with no button: the pointer goes along its menu path before the
/// step runs.
#[test]
fn a_menu_step_waits_for_the_way_there() {
    let mut lesson = Lesson::clone(&Lesson::all()[0]);
    lesson.steps[0].at = "operandi.help.tips".into();
    let mut t = Test::new(false);
    assert!(t.a.start_this(std::sync::Arc::new(lesson)).is_ok());
    t.frame(vec![]);
    t.click("Show Me");
    t.wait(1.);
    for _ in 0..30 {
        t.frame(vec![]);
    }
    assert!(t.a.menu_tour_left(&t.ctx).is_some(), "Help, then Tips");
    assert_eq!(t.a.editor.scene.selection.mode, Mode::Item);
    for _ in 0..120 {
        t.frame(vec![]);
    }
    assert_eq!(t.a.menu_tour_left(&t.ctx), None);
    assert_eq!(t.a.editor.scene.selection.mode, Mode::Polygon);
}

#[test]
fn a_mouse_is_only_for_what_a_ring_cannot_say() {
    let mouse = |json: &str| Some(serde_json::from_str(json).unwrap());
    let mut lesson = Lesson::clone(&Lesson::all()[0]);
    lesson.steps[1].mouse = mouse("{}");
    let why = box_app().try_this_lesson(&lesson).unwrap_err();
    assert!(
        why.contains("step 2 has a mouse for a plain click"),
        "{why}"
    );
    lesson.steps[1].mouse = mouse(r#"{"hold": ["Shift"]}"#);
    assert_eq!(box_app().try_this_lesson(&lesson), Ok(()));
    lesson.steps[0].mouse = mouse(r#"{"drag": "up"}"#);
    let why = box_app().try_this_lesson(&lesson).unwrap_err();
    assert!(why.contains("its at must be 3D View"), "{why}");
}

#[test]
fn a_press_ends_show_me() {
    let mut t = Test::new(false);
    t.start("Bevel");
    t.click("Show Me");
    assert_eq!(
        t.a.editor.scene.selection.mode,
        Mode::Item,
        "first the ring"
    );
    t.wait(2.);
    assert_eq!(t.a.editor.scene.selection.mode, Mode::Polygon);
    t.frame(vec![key(Key::F12)]);
    let on = t.a.tips.lessons.on.as_ref().unwrap();
    assert!(!on.showing());
    assert_eq!(t.a.editor.scene.selection.mode, Mode::Item);
}

/// The open tool, Bevel's own last values, Symmetry and the tool bar tab are
/// the user's again, and a lesson never writes the tools' memory.
#[test]
fn stopping_gives_everything_back() {
    let mut t = Test::new(false);
    t.a.execute("Toggle Symmetry");
    t.a.execute("Polygons");
    t.a.execute("Bevel");
    t.a.execute("tool.attr poly.bevel segments 4");
    t.a.category = toolbox::Category::Create;
    t.frame(vec![]);
    let (before, symmetry) = (t.a.editor.scene.clone(), t.a.editor.symmetry);
    let presets = t.a.editor.presets.clone();
    t.start("Bevel");
    assert!(t.a.editor.symmetry.axis.is_none(), "a lesson starts plain");
    for _ in 0..4 {
        t.click("Skip Step");
    }
    t.click("Stop Lesson");
    assert!(t.a.editor.scene == before);
    assert_eq!(t.a.editor.symmetry, symmetry);
    assert!(t.a.editor.presets == presets);
    assert_eq!(t.a.category, toolbox::Category::Create);
    let live = t.a.editor.session.live.as_ref();
    assert_eq!(live.map(|l| l.tool), Some(Tool::Bevel), "still open");
}

#[test]
fn another_scene_waits_for_the_lesson_and_closing_it_ends_it() {
    let mut t = Test::new(false);
    t.start("Bevel");
    t.click("Skip Step");
    assert!(t.a.switch_scene(0));
    t.frame(vec![]);
    t.frame(vec![]);
    assert!(t.rect("Show Me").is_none());
    t.click("Back to Practice");
    assert!(t.a.in_practice_scene());
    assert_eq!(t.done(), 1);
    // Nothing to save, so it closes without a question.
    t.a.execute("scene.close");
    t.frame(vec![]);
    assert!(t.a.pending.is_none());
    assert!(t.a.tips.lessons.on.is_none());
    assert_eq!(t.a.tips.view, View::Lessons);
    assert_eq!(t.a.scenes.tabs.len(), 1);
}

#[test]
fn the_window_plays_lessons_too() {
    let mut t = Test::new(true);
    t.a.execute("operandi.help.tips");
    t.frame(vec![]);
    t.click("Lessons");
    t.click("start");
    assert!(t.a.in_practice_scene());
    // Not clicks: a test draws the window over the 3D view, which would see
    // them too.
    for _ in 0..3 {
        t.a.tips.lessons.asked = Some(Did::Skip);
        t.frame(vec![]);
        t.frame(vec![]);
    }
    assert_eq!(t.done(), 3, "{}", t.a.status);
    assert!(t.a.editor.session.live.is_some());
    // Esc is the scene's: it drops the tool, and the lesson goes on.
    t.frame(vec![key(Key::Escape)]);
    t.frame(vec![]);
    assert!(t.a.editor.session.live.is_none());
    assert!(in_tips(&t.a) && t.a.tips.lessons.on.is_some());
    assert_eq!(t.done(), 2, "back at starting Bevel");
    t.a.tips.lessons.asked = Some(Did::Stop);
    t.frame(vec![]);
    assert_eq!(t.a.scenes.tabs.len(), 1);
}

/// The lesson's own level says how much it tells, until the person chooses.
#[test]
fn the_level_decides_how_much_it_says() {
    use super::lesson::Level;
    for (level, detail) in [
        (Level::Beginner, Detail::Detailed),
        (Level::Intermediate, Detail::Short),
        (Level::Advanced, Detail::Short),
    ] {
        let mut lesson = Lesson::clone(&Lesson::all()[0]);
        lesson.level = level;
        let mut t = Test::new(false);
        assert!(t.a.start_this(std::sync::Arc::new(lesson)).is_ok());
        t.frame(vec![]);
        assert_eq!(t.on().detail, detail);
        for choice in Detail::CHOICES {
            t.click(choice.label());
            assert_eq!(t.on().detail, choice);
        }
    }
    let lines = |d| Lesson::all()[0].lines(d).len();
    assert_eq!((lines(Detail::Short), lines(Detail::Detailed)), (3, 5));
}

/// At the end comes the same again with the goal alone.
#[test]
fn the_last_round_has_no_steps() {
    let mut t = Test::new(false);
    t.start("Bevel");
    for _ in 0..5 {
        t.click("Skip Step");
    }
    t.click("Try It Without Steps");
    assert_eq!((t.done(), t.on().detail), (0, Detail::Goal));
    let names: Vec<_> = RECTS.with(|r| r.borrow().iter().map(|(name, _)| *name).collect());
    assert!(
        !names.contains(&STEP_ROW) && !names.contains(&"Show Me"),
        "{names:?}"
    );
    // The person's own way through counts as before.
    for line in Lesson::all()[0].steps.iter().flat_map(|step| &step.show) {
        t.a.execute(line);
        t.frame(vec![]);
    }
    t.frame(vec![]);
    assert!(t.on().finished());
    let names: Vec<_> = RECTS.with(|r| r.borrow().iter().map(|(name, _)| *name).collect());
    assert!(names.contains(&"Do It Again") && !names.contains(&"Try It Without Steps"));
    t.click("Do It Again");
    assert_eq!(t.on().detail, Detail::Detailed);
}

#[test]
fn the_steps_come_back_when_asked_for() {
    let mut t = Test::new(false);
    t.start("Bevel");
    t.click("Skip Step");
    t.a.tips.lessons.on.as_mut().unwrap().detail = Detail::Goal;
    t.frame(vec![]);
    t.click("Show the Steps");
    assert_eq!((t.done(), t.on().detail), (1, Detail::Detailed));
}

/// Every picture is twice the size it shows at.
#[test]
fn the_lessons_pictures_fit_the_list() {
    for lesson in Lesson::all() {
        let Some(picture) = lesson.picture else {
            continue;
        };
        let png = eframe::icon_data::from_png_bytes(picture).unwrap();
        let twice = [PICTURE.x as u32 * 2, PICTURE.y as u32 * 2];
        assert_eq!([png.width, png.height], twice, "{}", lesson.id);
    }
    assert!(Lesson::all()[0].picture.is_some());
}

/// A practice scene saved as a file is the user's from then on.
#[test]
fn a_saved_practice_scene_stays() {
    let mut t = Test::new(false);
    t.start("Bevel");
    t.a.path = Some("mine.opscene".into());
    assert!(!t.a.in_practice_scene());
    t.click("Stop Lesson");
    assert_eq!(t.a.scenes.tabs.len(), 2, "the saved one is still open");
}

/// Nothing runs out of the panel, at any width.
#[test]
fn a_lesson_fits_any_width() {
    let mut a = box_app();
    a.start_this_lesson(0);
    let ctx = Context::default();
    theme::install(&ctx);
    for width in [200., 240., 320., 520.] {
        for level in [Detail::Goal, Detail::Short, Detail::Detailed] {
            a.tips.lessons.on.as_mut().unwrap().detail = level;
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
            for (name, rect) in RECTS.with(|r| r.borrow().clone()) {
                assert!(area.contains_rect(rect), "{name}, {width} wide: {rect:?}");
            }
        }
    }
}

/// The checks the Falloffs and Mesh Stack lessons need.
#[test]
fn a_falloff_and_a_mesh_stack_step_count() {
    use super::lesson::{Done, Seen};
    let done = |text: &str| serde_json::from_str::<Done>(text).unwrap();
    let (falloff, off) = (
        done(r#"{"falloff": "Linear"}"#),
        done(r#"{"falloff": "none"}"#),
    );
    let stack = done(r#"{"meshStack": ["Polygon Bevel"]}"#);
    let mut a = box_app();
    let seen = Seen::of(&a);
    assert!(falloff.missing(&seen).is_some() && stack.missing(&seen).is_some());
    assert_eq!(off.missing(&seen), None);
    a.execute("Falloff Linear");
    a.execute("meshop.create type:poly.bevel.item");
    let seen = Seen::of(&a);
    assert_eq!(falloff.missing(&seen), None, "{}", a.status);
    assert_eq!(stack.missing(&seen), None, "{}", a.status);
    assert!(off.missing(&seen).is_some());
}

/// Leonard's own lesson, in this format: two bevels in one go. It shows
/// that a second drag with Shift can be written, checked and hinted at.
#[test]
fn a_rim_and_a_recess_can_be_written() {
    let text = include_str!("rim_and_recess.json");
    let lesson: Lesson = serde_json::from_str(text).unwrap();
    assert_eq!(box_app().try_this_lesson(&lesson), Ok(()));
}

/// Going back gives the person's own scene as it was, not the rehearsal's.
#[test]
fn previous_step_brings_back_the_persons_own_scene() {
    let mut t = Test::new(false);
    t.start("Bevel");
    t.click("Previous Step");
    assert_eq!(t.done(), 0, "greyed on the first step");
    t.press(Key::Num3);
    // Something of their own, which the rehearsal doesn't have.
    t.a.execute("item.name name:{Mine} item:1");
    let own = |t: &Test| t.a.editor.scene.active().unwrap().name.clone();
    let named = own(&t);
    t.a.execute("operandi.select.elements layer:1 type:polygon mode:set numbers:5");
    t.frame(vec![]);
    assert_eq!(t.done(), 2, "{}", t.a.status);
    let two = t.a.editor.scene.clone();
    t.press(Key::B);
    t.a.execute("tool.attr poly.bevel shift 0.3");
    t.a.execute("tool.attr poly.bevel inset 0.1");
    t.frame(vec![]);
    t.frame(vec![]);
    assert_eq!((t.done(), t.polygons()), (4, 10), "{}", t.a.status);
    t.click("Previous Step");
    assert_eq!((t.done(), t.polygons()), (3, 6));
    assert!(
        t.a.editor.session.live.is_some(),
        "Bevel is open, as it was"
    );
    t.click("Previous Step");
    assert_eq!(t.done(), 2);
    assert!(t.a.editor.scene == two && own(&t) == named);
    // It is the step to do again, and doing it goes on.
    t.press(Key::B);
    assert_eq!(t.done(), 3, "{}", t.a.status);
}

#[test]
fn a_click_on_a_step_goes_there_both_ways() {
    let mut t = Test::new(false);
    t.start("Bevel");
    t.click_step(3);
    assert_eq!((t.done(), t.polygons()), (3, 6), "{}", t.a.status);
    t.click_step(3);
    assert_eq!(t.done(), 3, "the one to do stays");
    t.click_step(1);
    assert_eq!(t.done(), 1);
    assert_eq!(t.a.editor.scene.selection.mode, Mode::Polygon);
    t.click_step(4);
    assert_eq!((t.done(), t.polygons()), (4, 10));
    t.click("Skip Step");
    assert!(t.on().finished());
    t.click_step(0);
    assert_eq!((t.done(), t.polygons()), (0, 6));
    // While a step is being shown, that is undone first.
    t.click("Show Me");
    t.wait(2.);
    t.click_step(2);
    assert!(!t.on().showing());
    assert_eq!(t.done(), 2);
}

#[test]
fn the_end_leads_on_to_the_next_lesson() {
    let mut t = Test::new(false);
    t.start("Bevel");
    for _ in 0..5 {
        t.click("Skip Step");
    }
    let id = t.on().lesson().id.clone();
    t.a.tips.lessons.completed = None;
    assert_eq!(t.a.completed_lessons(), [id], "it is kept");
    let more = Lesson::all().len() > 1;
    assert_eq!(t.rect("Next Lesson").is_some(), more);
    let on = t.a.tips.lessons.on.take().unwrap();
    let next = t.a.next_lesson(&on);
    assert_eq!(next.is_some(), more);
    // With the others done too, there is none to go on to.
    t.a.tips.lessons.completed = Some(Lesson::all().iter().map(|l| l.id.clone()).collect());
    assert!(t.a.next_lesson(&on).is_none());
}

/// In a low panel the buttons come back into view when a step's words push
/// them out.
#[test]
fn the_buttons_stay_in_view() {
    let mut t = Test::new(false);
    t.start("Bevel");
    for step in 0..5 {
        t.click("Show Me");
        t.click("My Turn");
        t.frame(vec![]);
        let button = t.rect("Skip Step").unwrap();
        let page = t.a.tips.lessons.page.unwrap();
        assert!(
            page.contains_rect(button),
            "step {step}: {button:?} in {page:?}"
        );
        t.click("Skip Step");
        assert_eq!(t.done(), step + 1);
    }
}

/// The Bevel lesson without its last step, so it ends on the drag.
fn ends_on_a_drag() -> Test {
    let mut t = Test::new(false);
    let bevel = Lesson::all().iter().find(|l| l.about == "Bevel").unwrap();
    let mut lesson = Lesson::clone(bevel);
    lesson.steps.pop();
    let started = t.a.start_this(std::sync::Arc::new(lesson));
    assert!(started.is_ok(), "{}", t.a.status);
    t.frame(vec![]);
    t.frame(vec![]);
    t
}

/// The button goes down on the lit step, where it does nothing of its own, and
/// the tool's values stand in for the drag.
fn hold(t: &mut Test, down: bool) {
    let lit = t.done();
    let at = t.row(lit).center();
    t.frame(vec![
        Event::PointerMoved(at),
        pointer(at, down, Modifiers::NONE),
    ]);
}

fn bevel_to(t: &mut Test, shift: f32, inset: f32) {
    t.a.execute(&format!("tool.attr poly.bevel shift {shift}"));
    t.a.execute(&format!("tool.attr poly.bevel inset {inset}"));
    t.frame(vec![]);
}

/// Issue 3227.
#[test]
fn a_drag_past_the_goal_does_not_finish_the_lesson() {
    let mut t = ends_on_a_drag();
    for _ in 0..3 {
        t.click("Skip Step");
    }
    hold(&mut t, true);
    bevel_to(&mut t, 0.3, 0.1);
    assert!(!t.on().finished(), "the button is still down");
    bevel_to(&mut t, -0.3, 0.1);
    hold(&mut t, false);
    assert_eq!(t.done(), 3, "it went past");
    assert!(t.on().hint.as_ref().is_some_and(|h| h.contains("sinks")));
    hold(&mut t, true);
    bevel_to(&mut t, 0.3, 0.1);
    assert!(!t.on().finished());
    hold(&mut t, false);
    assert!(t.on().finished(), "let go on the goal");
}

/// A drag that did a step and then undid it again leaves the scene that
/// step began with alone.
#[test]
fn a_drag_past_a_step_keeps_where_it_began() {
    let mut t = Test::new(false);
    t.start("Bevel");
    for _ in 0..3 {
        t.click("Skip Step");
    }
    let kept = |t: &Test| {
        let own = t.on().own[3].as_ref().unwrap();
        own.scene.active().unwrap().mesh.faces.len()
    };
    assert_eq!((kept(&t), t.polygons()), (6, 6));
    hold(&mut t, true);
    bevel_to(&mut t, 0.3, 0.1);
    assert_eq!(t.done(), 4, "a tick says it is far enough");
    bevel_to(&mut t, -0.3, 0.1);
    assert_eq!(t.done(), 3);
    hold(&mut t, false);
    t.frame(vec![]);
    assert_eq!(
        (kept(&t), t.polygons()),
        (6, 10),
        "the page has: {}",
        t.done()
    );
}
