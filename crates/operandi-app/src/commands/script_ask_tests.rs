//! What a script asks the person (script_ask.rs): the dialogs are the
//! shared ones, the window stays live meanwhile, and Stop ends the wait.
use crate::python_ui_tests::TURN;
use crate::tests::{box_app, draw};
use crate::*;
use eframe::egui::{Event, Key, Modifiers};
use operandi_python::Outcome;

const SIZE: egui::Vec2 = egui::vec2(1400., 900.);

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn start(a: &mut Operandi, code: &str) {
    a.python.last = None;
    a.execute(&format!(
        "operandi.python.run code:{{import operandi\n{code}}}"
    ));
}

/// Draws until the script's dialog has been up for two frames (the first
/// ignores Return, UIC-85).
fn until_asked(a: &mut Operandi, ctx: &Context) {
    for _ in 0..500 {
        let _ = draw(a, ctx, SIZE, vec![]);
        if a.open_dialog().is_some() {
            let _ = draw(a, ctx, SIZE, vec![]);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("nothing was asked: {} {:?}", a.status, a.python.log);
}

fn until_done(a: &mut Operandi, ctx: &Context) -> Outcome {
    for _ in 0..500 {
        if let Some(o) = a.python.last.take() {
            return o;
        }
        let _ = draw(a, ctx, SIZE, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("the script didn't finish: {} {:?}", a.status, a.python.log);
}

/// What the script prints when `event` answers its question.
fn answered(a: &mut Operandi, ctx: &Context, code: &str, event: Key) -> String {
    start(a, code);
    until_asked(a, ctx);
    assert_eq!(a.open_dialog(), Some("script's question"));
    let _ = draw(a, ctx, SIZE, vec![key(event)]);
    let out = until_done(a, ctx);
    assert!(out.ok, "{:?}", out.error);
    assert!(a.open_dialog().is_none());
    out.output
}

#[test]
fn a_question_gives_the_button_pressed() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let ctx = Context::default();
    let mut a = box_app();
    let ask = "print(operandi.ask('Replace it?', ('Replace', 'Keep Both', 'Cancel')))";
    assert_eq!(answered(&mut a, &ctx, ask, Key::Enter), "0\n");
    assert_eq!(answered(&mut a, &ctx, ask, Key::Escape), "2\n");
    // Without a Cancel, Escape is the last button, never the default.
    let ask = "print(operandi.ask('Delete it?', ('Delete', 'Keep'), default=0))";
    assert_eq!(answered(&mut a, &ctx, ask, Key::Escape), "1\n");
    let told = "print(operandi.message('Done', title='Toy'))";
    assert_eq!(answered(&mut a, &ctx, told, Key::Escape), "None\n");
}

#[test]
fn values_come_back_and_open_as_last_accepted() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let ctx = Context::default();
    let mut a = box_app();
    let ask = "print(operandi.ask_values('Scatter', [dict(key='count', kind='count', default=5), dict(key='how', kind='choice', choices=['Even', 'Random'])]))";
    assert_eq!(
        answered(&mut a, &ctx, ask, Key::Enter),
        "{'count': 5, 'how': 0}\n"
    );
    assert_eq!(answered(&mut a, &ctx, ask, Key::Escape), "None\n");
    // Under a name of its own: a command called Scatter keeps its values.
    let rows = [
        form::Row::number("count", "Count", form::Unit::Count, 5.),
        form::Row::check("other", "Other", false),
    ];
    let mut nine = form::Values::defaults(&rows);
    nine.set("count", form::Value::Number(9.));
    a.dialog_memory.remember("Scatter", &rows, &nine);
    assert_eq!(
        answered(&mut a, &ctx, ask, Key::Enter),
        "{'count': 5, 'how': 0}\n"
    );
    a.dialog_memory.remember("script:Scatter", &rows, &nine);
    assert_eq!(
        answered(&mut a, &ctx, ask, Key::Enter),
        "{'count': 9, 'how': 0}\n"
    );
}

#[test]
fn the_file_panel_gives_the_path_or_none() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let ctx = Context::default();
    let mut a = box_app();
    let panel: crate::file_chooser::HeldAnswer = Default::default();
    a.held_panel = Some(panel.clone());
    for (code, chosen, printed) in [
        ("pick_file(filters=['*.exr'])", Some("/a/b.exr"), "/a/b.exr"),
        ("pick_file('save')", None, "None"),
        ("pick_file(multiple=True)", Some("/a/c.exr"), "['/a/c.exr']"),
    ] {
        start(&mut a, &format!("print(operandi.{code})"));
        until_asked(&mut a, &ctx);
        assert_eq!(a.open_dialog(), Some("file chooser"));
        *panel.borrow_mut() = Some(chosen.map(PathBuf::from));
        a.poll_choice(&ctx);
        let out = until_done(&mut a, &ctx);
        assert_eq!(out.output, format!("{printed}\n"), "{code} {:?}", out.error);
    }
}

#[test]
fn stop_ends_a_script_that_waits_for_an_answer() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let ctx = Context::default();
    let mut a = box_app();
    start(&mut a, "operandi.ask('Go on?')\nprint('went on')");
    until_asked(&mut a, &ctx);
    a.execute("operandi.python.stop");
    let out = until_done(&mut a, &ctx);
    assert!(out.error.is_some_and(|e| e.contains("KeyboardInterrupt")));
    assert_eq!(out.output, "");
    assert!(a.open_dialog().is_none());
}

#[test]
fn a_question_waits_for_the_open_dialog_to_close() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let ctx = Context::default();
    let mut a = box_app();
    a.open_flip_it("FlipIt");
    assert_eq!(a.open_dialog(), Some("Flip It dialog"));
    start(&mut a, "print(operandi.ask('Now?'))");
    for _ in 0..20 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(a.open_dialog(), Some("Flip It dialog"));
    let _ = draw(&mut a, &ctx, SIZE, vec![key(Key::Escape)]);
    until_asked(&mut a, &ctx);
    assert_eq!(a.open_dialog(), Some("script's question"));
    let _ = draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    assert_eq!(until_done(&mut a, &ctx).output, "0\n");
}

#[test]
fn the_status_line_shows_a_scripts_words() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let mut a = box_app();
    let what = serde_json::json!({"kind": "status", "text": "12 of 40"});
    assert_eq!(
        a.script_asks(&what),
        Ok(operandi_python::Asked::Answer(serde_json::Value::Null))
    );
    assert_eq!(a.status, "12 of 40");
}

/// Cancel in the progress window reaches the script, which takes back what
/// it did; its commands run as ever while the window is up.
#[test]
fn cancel_in_the_progress_window_undoes_the_job() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    let before = a.editor.history.undo.len();
    let job = format!(
        "import time
n = 0
with operandi.progress('Move It', total=100000) as bar:
    while not bar.cancelled:
        n += 1
        operandi.set_channel({id}, 'pos.Y', n)
        bar.step(f'Step {{n}}')
        time.sleep(0.002)
    raise operandi.Cancelled"
    );
    start(&mut a, &job);
    until_asked(&mut a, &ctx);
    assert_eq!(a.open_dialog(), Some("script's progress"));
    let y = |a: &Operandi| a.editor.scene.item(id).unwrap().transform.translation.y;
    let shown_at = y(&a);
    for _ in 0..20 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(y(&a) > shown_at, "the job goes on behind its window");
    let _ = draw(&mut a, &ctx, SIZE, vec![key(Key::Escape)]);
    let out = until_done(&mut a, &ctx);
    assert_eq!(out.canceled, Some(operandi_python::Canceled::Undone));
    assert_eq!(a.status, "Script canceled; nothing changed");
    assert_eq!(y(&a), 0.);
    assert_eq!(a.editor.history.undo.len(), before);
    assert!(a.editor.history.redo.is_empty());
    assert!(a.open_dialog().is_none());
}

#[test]
fn a_short_job_shows_no_progress() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let ctx = Context::default();
    let mut a = box_app();
    start(
        &mut a,
        "with operandi.progress('Quick', 3) as bar:\n    for _ in range(3):\n        bar.step()\nprint(operandi.ask('Next?'))",
    );
    until_asked(&mut a, &ctx);
    assert_eq!(a.open_dialog(), Some("script's question"));
    let _ = draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    assert_eq!(until_done(&mut a, &ctx).output, "0\n");
}
